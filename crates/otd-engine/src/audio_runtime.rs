use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use otd_audio::AudioWorker;
use otd_chop::data::ChopData;
use otd_chop::engine::{ChannelStore, Network};
use otd_chop::io::Io;
use otd_chop::rt::plan_build::{PlanBuild, SinkKind, build_audio_plans, plan_signature};
use otd_core::{CookContext, EvalContext, Graph, NodeId};

use crate::audio_partition::AudioPartition;

#[derive(Clone, PartialEq, Debug)]
struct OutputKey {
    device: Option<String>,
    channels: usize,
    rate: u32,
    ring_buffers: u32,
}

struct Live {
    build: PlanBuild,
    bridge_seen: Vec<Option<Arc<ChopData>>>,
}

struct Lane {
    key: OutputKey,
    worker: Option<AudioWorker>,
    error: Option<String>,
    live: Option<Live>,
    underrun_burst: u64,
    underrun_until: Option<Instant>,
}

/// Frame-thread owner of the audio workers: one plan and one device per
/// output, reopened when that device's layout changes.
pub struct AudioRuntime {
    lanes: Vec<Lane>,
    signature: Option<u64>,
    tap_data: HashMap<NodeId, Arc<ChopData>>,
    tap_scratch: Vec<f32>,
    known_channels: HashMap<NodeId, usize>,
}

const UNDERRUN_NOTE_HOLD: Duration = Duration::from_secs(1);

pub(crate) fn underruns_for_display(
    burst: &mut u64,
    until: &mut Option<Instant>,
    delta: u64,
    now: Instant,
) -> u64 {
    if delta > 0 {
        *burst = burst.saturating_add(delta);
        *until = Some(now + UNDERRUN_NOTE_HOLD);
    }
    match until {
        Some(end) if now < *end => *burst,
        _ => {
            *burst = 0;
            *until = None;
            0
        }
    }
}

impl Default for AudioRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioRuntime {
    pub fn new() -> Self {
        Self {
            lanes: Vec::new(),
            signature: None,
            tap_data: HashMap::new(),
            tap_scratch: Vec::new(),
            known_channels: HashMap::new(),
        }
    }

    fn primary_worker(&self) -> Option<&AudioWorker> {
        self.lanes.iter().find_map(|lane| lane.worker.as_ref())
    }

    pub fn is_armed(&self) -> bool {
        self.lanes
            .iter()
            .any(|lane| lane.worker.is_some() && lane.live.is_some())
    }

    pub fn underruns(&self) -> u64 {
        self.primary_worker()
            .map(AudioWorker::underruns)
            .unwrap_or(0)
    }

    pub fn callback_frames(&self) -> u32 {
        self.primary_worker()
            .map(AudioWorker::callback_frames)
            .unwrap_or(0)
    }

    pub fn ring_frames(&self) -> usize {
        self.primary_worker()
            .map(AudioWorker::ring_frames)
            .unwrap_or(0)
    }

    pub fn ring_buffers(&self) -> u32 {
        self.primary_worker()
            .map(AudioWorker::ring_buffers)
            .unwrap_or(0)
    }

    pub fn max_callback_frames(&self) -> usize {
        self.primary_worker()
            .map(AudioWorker::max_callback_frames)
            .unwrap_or(0)
    }

    pub fn output_backlog_frames(&self) -> usize {
        self.primary_worker()
            .map(AudioWorker::output_backlog_frames)
            .unwrap_or(0)
    }

    pub fn tap_chop(&self, id: NodeId) -> Option<Arc<ChopData>> {
        self.tap_data.get(&id).cloned()
    }

    pub fn tick(
        &mut self,
        graph: &Graph,
        partition: &AudioPartition,
        time: &CookContext,
        channels: &mut ChannelStore,
        chop_io: &mut Io,
        sample_rate: f64,
    ) {
        if partition.sinks.is_empty() {
            self.stop();
            return;
        }
        self.learn_channels(partition, channels);
        let known = &self.known_channels;
        let count = |id: NodeId| known.get(&id).copied();
        let signature = plan_signature(
            graph,
            &partition.sinks,
            &partition.audio_nodes,
            &partition.bridge_nodes,
            &count,
        );
        let ring_buffers = chop_io.audio_ring_buffers();
        let ring_changed = self
            .lanes
            .iter()
            .any(|lane| lane.key.ring_buffers != ring_buffers);
        if self.signature != Some(signature) || ring_changed {
            self.recompile(graph, partition, sample_rate, ring_buffers);
            self.signature = Some(signature);
        }
        if self.lanes.is_empty() {
            return;
        }
        prepare_audio_files(graph, partition, time, channels, chop_io, sample_rate);
        let published = Arc::new(channels.clone());
        let now = Instant::now();
        for lane in &mut self.lanes {
            let underrun_delta = lane
                .worker
                .as_ref()
                .map(AudioWorker::take_underruns)
                .unwrap_or(0);
            let underruns = underruns_for_display(
                &mut lane.underrun_burst,
                &mut lane.underrun_until,
                underrun_delta,
                now,
            );
            let error = lane.error.clone();
            let Some(live) = lane.live.as_mut() else {
                continue;
            };
            let share = &live.build.share;
            share.sync_graph(graph);
            share.publish_time(time);
            share.publish_io(chop_io);
            share.publish_channels(Arc::clone(&published));
            for ((id, feed), seen) in live.build.bridges.iter_mut().zip(&mut live.bridge_seen) {
                let Some(data) = channels.arc(*id) else {
                    continue;
                };
                if seen.as_ref().is_some_and(|s| Arc::ptr_eq(s, &data)) {
                    continue;
                }
                feed.publish(&data);
                *seen = Some(data);
            }
            sync_sinks(
                graph,
                time,
                channels,
                chop_io,
                &mut live.build,
                &SinkStatus {
                    output_error: error.as_deref(),
                    underruns,
                },
            );
        }
        let mut worker_notes = HashMap::new();
        for lane in &self.lanes {
            if let Some(live) = &lane.live {
                worker_notes.extend(live.build.share.notes());
            }
        }
        for id in &partition.audio_nodes {
            if partition.sinks.contains(id) {
                continue;
            }
            let path = graph.path(*id);
            match worker_notes.get(&path) {
                Some(text) => chop_io.note(&path, text.clone()),
                None => chop_io.clear_note(&path),
            }
        }
        self.drain_taps(channels);
        for lane in &mut self.lanes {
            if let Some(worker) = lane.worker.as_mut() {
                worker.collect_retired();
            }
        }
    }

    /// Channel layouts the plan is sized to: what the frame cook produced, and
    /// over it what the worker really cooked. Kept across recompiles so a
    /// fresh plan that has not rendered yet does not trigger another one.
    fn learn_channels(&mut self, partition: &AudioPartition, channels: &ChannelStore) {
        for id in partition.audio_nodes.iter().chain(&partition.bridge_nodes) {
            let worker = self.lanes.iter().find_map(|lane| {
                lane.live
                    .as_ref()
                    .and_then(|live| live.build.produced_channels(*id))
            });
            let frame = channels
                .get(*id)
                .map(ChopData::num_channels)
                .filter(|c| *c > 0);
            if let Some(count) = worker.or(frame) {
                self.known_channels.insert(*id, count);
            }
        }
    }

    fn recompile(
        &mut self,
        graph: &Graph,
        partition: &AudioPartition,
        sample_rate: f64,
        ring_buffers: u32,
    ) {
        let plans = {
            let known = &self.known_channels;
            let count = |id: NodeId| known.get(&id).copied();
            build_audio_plans(
                graph,
                &partition.sinks,
                &partition.audio_nodes,
                &partition.bridge_nodes,
                &count,
            )
        };
        if plans.is_empty() {
            self.stop();
            return;
        }
        let rate = otd_core::canonical_project_sample_rate(sample_rate);
        let mut pool = std::mem::take(&mut self.lanes);
        let mut next = Vec::with_capacity(plans.len());
        for (mut plan, build) in plans {
            let key = OutputKey {
                device: build.device.clone(),
                channels: build.channels,
                rate: rate.round() as u32,
                ring_buffers,
            };
            let mut lane = if let Some(index) = pool.iter().position(|lane| lane.key == key) {
                pool.swap_remove(index)
            } else {
                match open_lane(&key, rate) {
                    Some(lane) => lane,
                    None => continue,
                }
            };
            let Some(worker) = lane.worker.as_mut() else {
                continue;
            };
            plan.prepare(worker.sample_rate());
            if let Err(plan) = worker.publish(Box::new(plan)) {
                log::warn!("audio runtime: plan queue full, dropping {plan:?}");
                next.push(lane);
                continue;
            }
            lane.live = Some(Live {
                bridge_seen: vec![None; build.bridges.len()],
                build,
            });
            next.push(lane);
        }
        self.tap_data.clear();
        self.lanes = next;
    }

    fn drain_taps(&mut self, channels: &mut ChannelStore) {
        let AudioRuntime {
            lanes,
            tap_data,
            tap_scratch,
            ..
        } = self;
        for lane in lanes {
            let Some(rate) = lane.worker.as_ref().map(|worker| worker.sample_rate()) else {
                continue;
            };
            let Some(live) = lane.live.as_mut() else {
                continue;
            };
            for tap in &mut live.build.taps {
                if let Some(data) = tap.drain(tap_scratch, rate) {
                    tap_data.insert(tap.id, Arc::new(data));
                }
                if let Some(data) = tap_data.get(&tap.id) {
                    channels.insert(tap.id, data.clone());
                }
            }
        }
    }

    pub fn stop(&mut self) {
        self.lanes.clear();
        self.tap_data.clear();
        self.signature = None;
    }
}

fn open_lane(key: &OutputKey, sample_rate: f64) -> Option<Lane> {
    let device = key.device.as_deref().unwrap_or("");
    let (started, error) =
        match AudioWorker::start_device(device, key.channels, sample_rate, key.ring_buffers) {
            Ok(worker) => (Ok(worker), None),
            Err(error) => {
                log::warn!("audio runtime: no output device ({error}), using a timer");
                (
                    AudioWorker::start_clock(sample_rate, key.channels),
                    Some(error),
                )
            }
        };
    match started {
        Ok(worker) => Some(Lane {
            key: key.clone(),
            worker: Some(worker),
            error,
            live: None,
            underrun_burst: 0,
            underrun_until: None,
        }),
        Err(error) => {
            log::warn!("audio runtime: {error}");
            None
        }
    }
}

fn prepare_audio_files(
    graph: &Graph,
    partition: &AudioPartition,
    time: &CookContext,
    channels: &ChannelStore,
    chop_io: &mut Io,
    sample_rate: f64,
) {
    let net = Network::new(graph, channels);
    let mut live_files = HashSet::new();
    for id in &partition.audio_nodes {
        let Some(node) = graph.get(*id) else {
            continue;
        };
        if node.op_type != otd_chop::io::AUDIO_FILE {
            continue;
        }
        let path = graph.path(*id);
        live_files.insert(path.clone());
        let (t, abs, frame) = graph.local_clock_at(*id, time);
        let eval = EvalContext {
            frame,
            time: t,
            abs_time: abs,
            fps: time.fps,
            channels: Some(&net),
            path: Some(&path),
            locals: &[],
        };
        let file = node
            .params
            .get("file")
            .map(|param| param.eval_text(&eval))
            .unwrap_or_default();
        chop_io.prepare_audio_file(&path, &file, sample_rate);
    }
    chop_io.forget_audio_files_except(&live_files);
}

struct SinkStatus<'a> {
    output_error: Option<&'a str>,
    underruns: u64,
}

fn device_status_note(output_error: Option<&str>, active: bool, underruns: u64) -> Option<String> {
    match output_error {
        Some(error) => Some(format!("{error}: nothing is played")),
        None if !active => Some("audio output inactive".to_string()),
        None if underruns > 0 => Some(format!(
            "{underruns} audio underrun{}",
            if underruns == 1 { "" } else { "s" }
        )),
        None => None,
    }
}

fn sync_sinks(
    graph: &Graph,
    time: &CookContext,
    channels: &ChannelStore,
    chop_io: &mut Io,
    build: &mut PlanBuild,
    status: &SinkStatus<'_>,
) {
    let output_error = status.output_error;
    let underruns = status.underruns;
    let net = Network::new(graph, channels);
    let rate = otd_core::canonical_project_sample_rate(time.sample_rate)
        .round()
        .max(1.0) as u32;
    let device = build.device.as_deref().filter(|name| !name.is_empty());
    for sink in &mut build.sinks {
        let Some(node) = graph.get(sink.id) else {
            continue;
        };
        let path = graph.path(sink.id);
        let (t, abs, frame) = graph.local_clock_at(sink.id, time);
        let eval = EvalContext {
            frame,
            time: t,
            abs_time: abs,
            fps: time.fps,
            channels: Some(&net),
            path: Some(&path),
            locals: &[],
        };
        let param = |key: &str, fallback: &str| {
            node.params
                .get(key)
                .map(|p| p.eval(&eval).as_str().to_string())
                .unwrap_or_else(|| fallback.to_string())
        };
        let active = node
            .params
            .get("active")
            .is_none_or(|p| p.eval(&eval).as_bool());
        let note = match &mut sink.kind {
            SinkKind::Device { volume } => {
                let v = node
                    .params
                    .get("volume")
                    .map(|p| p.eval(&eval).as_f32())
                    .unwrap_or(1.0);
                volume.set(if active { v } else { 0.0 });
                device_status_note(output_error, active, underruns)
            }
            SinkKind::OtherDevice => Some(format!(
                "not played: `{}` is the output in use, and only one device plays at a time",
                device.unwrap_or("(default)")
            )),
            SinkKind::Reaper(feed) => {
                let host = param("netaddress", "127.0.0.1");
                let identifier = param("identifier", "default");
                feed.sync(&host, &identifier, rate, active)
                    .map(str::to_string)
            }
        };
        match note {
            Some(note) => chop_io.note(&path, note),
            None => chop_io.clear_note(&path),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn an_underrun_is_named_on_the_device_and_clears_when_it_stops() {
        assert_eq!(
            device_status_note(None, true, 3).as_deref(),
            Some("3 audio underruns")
        );
        assert_eq!(device_status_note(None, true, 0), None);
        assert_eq!(
            device_status_note(None, false, 3).as_deref(),
            Some("audio output inactive")
        );
    }

    #[test]
    fn underrun_notes_hold_for_one_second() {
        let mut burst = 0;
        let mut until = None;
        let t0 = Instant::now();
        assert_eq!(underruns_for_display(&mut burst, &mut until, 2, t0), 2);
        assert_eq!(underruns_for_display(&mut burst, &mut until, 0, t0), 2);
        assert_eq!(
            underruns_for_display(&mut burst, &mut until, 0, t0 + Duration::from_secs(1)),
            0
        );
    }
}
