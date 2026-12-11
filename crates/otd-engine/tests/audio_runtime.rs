use std::sync::Arc;
use std::time::{Duration, Instant};

use otd_chop::ChopData;
use otd_chop::io::{AUDIO_FILE, AUDIO_OUT, Io, REAPER_OUT};
use otd_core::{CookContext, Graph, NodeId, Value};
use otd_engine::audio_partition::partition_audio_domain;
use otd_engine::{AudioRuntime, ChannelStore};

const RATE: f64 = 48_000.0;
const LISTEN_FRAMES: usize = 9_600;

struct Rig {
    graph: Graph,
    osc: NodeId,
    out: NodeId,
    audio: AudioRuntime,
    channels: ChannelStore,
    io: Io,
    time: CookContext,
}

impl Rig {
    fn new(sink: &str) -> Self {
        let mut graph = Graph::new();
        let root = graph.root();
        let osc = graph
            .create(
                root,
                otd_engine::registry().get("audiooscillatorCHOP").unwrap(),
                Some("osc1"),
            )
            .unwrap();
        let mut rig = Rig {
            out: osc,
            graph,
            osc,
            audio: AudioRuntime::new(),
            channels: ChannelStore::new(),
            io: Io::new(),
            time: CookContext::default(),
        };
        rig.out = rig.add_silent_sink(sink, "out1");
        rig
    }

    fn add_silent_sink(&mut self, sink: &str, name: &str) -> NodeId {
        let root = self.graph.root();
        let out = self
            .graph
            .create(root, otd_engine::registry().get(sink).unwrap(), Some(name))
            .unwrap();
        self.graph
            .set_param(out, "active", Value::Bool(false))
            .unwrap();
        self.graph.connect(self.osc, out, 0).unwrap();
        out
    }

    fn status(&self, id: NodeId) -> &str {
        self.io.status_of(&self.graph.path(id)).unwrap_or_default()
    }

    fn tick(&mut self) -> Option<Arc<ChopData>> {
        let part = partition_audio_domain(&self.graph);
        self.audio.tick(
            &self.graph,
            &part,
            &self.time,
            &mut self.channels,
            &mut self.io,
            RATE,
        );
        self.time.advance(1.0 / 60.0);
        self.audio.tap_chop(self.osc)
    }

    fn heard_hz(&mut self) -> f64 {
        let mut last = self.tick();
        let mut samples = Vec::new();
        let mut rate = RATE;
        let deadline = Instant::now() + Duration::from_secs(10);
        while samples.len() < LISTEN_FRAMES {
            assert!(
                Instant::now() < deadline,
                "the audio worker produced no sound"
            );
            std::thread::sleep(Duration::from_millis(10));
            let chunk = self.tick();
            let fresh = match (&chunk, &last) {
                (Some(now), Some(before)) => !Arc::ptr_eq(now, before),
                (Some(_), None) => true,
                (None, _) => false,
            };
            if let (true, Some(data)) = (fresh, &chunk) {
                rate = data.sample_rate;
                samples.extend_from_slice(&data.channels[0].samples);
            }
            last = chunk;
        }
        let crossings = samples
            .windows(2)
            .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
            .count();
        crossings as f64 * rate / (2.0 * samples.len() as f64)
    }
}

#[test]
fn a_parameter_edit_reaches_the_audio_worker() {
    let mut rig = Rig::new(REAPER_OUT);
    let before = rig.heard_hz();
    assert!(
        (before - 440.0).abs() < 15.0,
        "default pitch, heard {before} Hz"
    );
    rig.graph
        .set_param(rig.osc, "frequency", Value::Float(220.0))
        .unwrap();
    rig.heard_hz();
    let after = rig.heard_hz();
    assert!(
        (after - 220.0).abs() < 15.0,
        "edited pitch, heard {after} Hz"
    );
}

#[test]
fn a_missing_output_device_keeps_the_worker_running_and_says_so() {
    let mut rig = Rig::new(AUDIO_OUT);
    rig.graph
        .set_param(rig.out, "device", Value::Str("No Such Interface".into()))
        .unwrap();
    let heard = rig.heard_hz();
    assert!((heard - 440.0).abs() < 15.0, "heard {heard} Hz");
    assert!(rig.audio.is_armed());
    let status = rig.status(rig.out);
    assert!(status.ends_with(": nothing is played"), "{status}");
}

#[test]
fn each_audio_device_out_opens_its_own_output() {
    let mut rig = Rig::new(AUDIO_OUT);
    let other = rig.add_silent_sink(AUDIO_OUT, "out2");
    rig.graph
        .set_param(other, "device", Value::Str("No Such Interface".into()))
        .unwrap();
    rig.tick();
    let status = rig.status(other);
    assert!(status.contains("No Such Interface"), "{status}");
    assert!(status.ends_with(": nothing is played"), "{status}");
    assert!(!status.contains("only one device"), "{status}");
    let first = rig.status(rig.out);
    assert!(!first.contains("No Such Interface"), "{first}");
    assert!(!first.contains("only one device"), "{first}");
    assert!(rig.audio.is_armed());
}

#[test]
fn the_output_ring_covers_the_callback_the_device_actually_sends() {
    let mut rig = Rig::new(AUDIO_OUT);
    rig.graph
        .set_param(rig.out, "active", Value::Bool(true))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while rig.audio.callback_frames() == 0 && Instant::now() < deadline {
        rig.tick();
        std::thread::sleep(Duration::from_millis(20));
    }
    let frames = rig.audio.callback_frames();
    if frames == 0 {
        return;
    }
    let depth = rig.audio.ring_buffers().max(1) as usize;
    let cap = frames as usize * depth;
    let mut queued = 0;
    let filled = Instant::now() + Duration::from_secs(1);
    while Instant::now() < filled {
        rig.tick();
        queued = rig.audio.output_backlog_frames();
        if queued > 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(queued > 0, "the output queue never filled");
    assert!(
        queued <= cap,
        "queued {queued} frames, callback {frames}, depth {depth}"
    );
}

#[test]
fn prepare_loads_the_file_path_from_an_expression() {
    let dir = std::env::temp_dir().join(format!("otd-expr-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let wav = dir.join("tone.wav");
    otd_chop::wav::write_file(&wav, RATE, 1, &[0.5, -0.5, 0.25, -0.25]).unwrap();
    let mut rig = Rig::new(AUDIO_OUT);
    let root = rig.graph.root();
    let file_in = rig
        .graph
        .create(
            root,
            otd_engine::registry().get(AUDIO_FILE).unwrap(),
            Some("file1"),
        )
        .unwrap();
    rig.graph
        .set_param(file_in, "file", Value::Str("missing-on-purpose.wav".into()))
        .unwrap();
    rig.graph
        .set_expression(file_in, "file", &format!("'{}'", wav.display()))
        .unwrap();
    rig.graph.disconnect(rig.out, 0).unwrap();
    rig.graph.connect(file_in, rig.out, 0).unwrap();
    rig.graph
        .set_param(rig.out, "active", Value::Bool(true))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut peak = 0.0_f32;
    while Instant::now() < deadline && peak <= 1e-4 {
        rig.tick();
        if let Some(data) = rig.audio.tap_chop(file_in) {
            peak = data.channels[0]
                .samples
                .iter()
                .map(|sample| sample.abs())
                .fold(peak, f32::max);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        peak > 1e-4,
        "expression did not load the file, status {}",
        rig.status(file_in)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_inactive_reaper_out_has_nothing_to_report() {
    let mut rig = Rig::new(REAPER_OUT);
    rig.tick();
    assert_eq!(rig.status(rig.out), "");
}
