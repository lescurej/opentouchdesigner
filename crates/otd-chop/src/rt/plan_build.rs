use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use otd_audio::{
    AudioKernel, AudioPlan, BLOCK_FRAMES, ControlPort, MAX_STEP_INPUTS, PlanStep, PlanTap,
    tap_channel,
};
use otd_core::{Graph, NodeId};

use crate::io::AUDIO_OUT;

use super::bridge::{BridgeFeed, BridgeLink, bridge};
use super::channel_names::ChannelNames;
use super::cook_kernel::{CookWrapKernel, KernelInput, SinkGainKernel};
use super::frame_share::FrameShare;
use super::tap::NodeTap;
use super::wiring::{rt_inputs, rt_source};
use crate::ops::reaperout::{ReaperFeed, ReaperSinkKernel};

const BRIDGE_CAPACITY_FRAMES: usize = BLOCK_FRAMES * 64;
const TAP_CAPACITY_FRAMES: usize = BLOCK_FRAMES * 256;

pub enum SinkKind {
    Device { volume: Arc<ControlPort> },
    OtherDevice,
    Reaper(ReaperFeed),
}

pub struct SinkBuild {
    pub id: NodeId,
    pub kind: SinkKind,
}

pub struct PlanBuild {
    pub sinks: Vec<SinkBuild>,
    /// Output layout of the clock: the device's, or the first stream's.
    pub channels: usize,
    pub device: Option<String>,
    pub taps: Vec<NodeTap>,
    pub bridges: Vec<(NodeId, BridgeFeed)>,
    pub share: Arc<FrameShare>,
}

impl PlanBuild {
    /// Channels the worker last cooked for `id`, once it has cooked a block.
    pub fn produced_channels(&self, id: NodeId) -> Option<usize> {
        self.taps
            .iter()
            .find(|tap| tap.id == id)
            .map(|tap| tap.names.count())
            .filter(|c| *c > 0)
    }
}

/// One plan per output device. Outs aimed at the same device share a plan and
/// are mixed. Reaper Outs ride the first device's clock; with no device out
/// they get a plan of their own.
pub fn build_audio_plans(
    graph: &Graph,
    sinks: &[NodeId],
    audio_nodes: &HashSet<NodeId>,
    bridge_nodes: &HashSet<NodeId>,
    channel_count: &dyn Fn(NodeId) -> Option<usize>,
) -> Vec<(AudioPlan, PlanBuild)> {
    sink_groups(graph, sinks)
        .iter()
        .filter_map(|group| {
            build_audio_plan(graph, group, audio_nodes, bridge_nodes, channel_count)
        })
        .collect()
}

fn output_device_name(graph: &Graph, id: NodeId) -> Option<String> {
    let node = graph.get(id)?;
    if node.op_type != AUDIO_OUT {
        return None;
    }
    let raw = node
        .params
        .get("device")
        .map(|param| param.value.as_str())
        .unwrap_or_default();
    Some(otd_audio::resolve_output_device_name(&raw))
}

fn sink_groups(graph: &Graph, sinks: &[NodeId]) -> Vec<Vec<NodeId>> {
    let mut tagged = Vec::with_capacity(sinks.len());
    let mut devices = Vec::new();
    for id in sinks {
        let device = output_device_name(graph, *id);
        if let Some(name) = &device
            && !devices.iter().any(|known| known == name)
        {
            devices.push(name.clone());
        }
        tagged.push((*id, device));
    }
    if devices.is_empty() {
        return vec![tagged.into_iter().map(|(id, _)| id).collect()];
    }
    devices
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            tagged
                .iter()
                .filter_map(|(id, device)| match device {
                    Some(found) if found == &name => Some(*id),
                    None if index == 0 => Some(*id),
                    _ => None,
                })
                .collect()
        })
        .collect()
}

/// Compiles every sink and the operators feeding them into one plan, so a
/// Reaper Out and an Audio Device Out share one clock and one render.
/// Audio Device Outs on the clock owner's device are mixed; one on another
/// device keeps its chain on the worker and plays nothing.
/// `channel_count` reports what the frame engine last cooked for a node, so
/// slots are sized to the real channel layout rather than a guess: a node
/// never cooked yet starts as wide as its widest input.
pub fn build_audio_plan(
    graph: &Graph,
    sinks: &[NodeId],
    audio_nodes: &HashSet<NodeId>,
    bridge_nodes: &HashSet<NodeId>,
    channel_count: &dyn Fn(NodeId) -> Option<usize>,
) -> Option<(AudioPlan, PlanBuild)> {
    let fed: Vec<(NodeId, NodeId)> = sinks
        .iter()
        .filter_map(|sink| rt_source(graph, *sink, 0).map(|src| (*sink, src)))
        .collect();
    let starts: Vec<NodeId> = fed.iter().map(|(_, src)| *src).collect();
    let order = topo_order(graph, &starts, audio_nodes, bridge_nodes)?;
    let share = FrameShare::new(graph);
    let mut kernels: Vec<Box<dyn AudioKernel>> = Vec::new();
    let mut steps = Vec::new();
    let mut slot_channels = Vec::new();
    let mut slot_for: HashMap<NodeId, usize> = HashMap::new();
    let mut links: HashMap<NodeId, BridgeLink> = HashMap::new();
    let mut bridges = Vec::new();
    let mut names_for: HashMap<NodeId, Arc<ChannelNames>> = HashMap::new();
    let mut plan_taps = Vec::new();
    let mut taps = Vec::new();

    for id in order {
        let wired: Vec<(usize, NodeId, usize)> = rt_inputs(graph, id)
            .into_iter()
            .filter_map(|(pos, up)| slot_for.get(&up).map(|slot| (pos, up, *slot)))
            .take(MAX_STEP_INPUTS)
            .collect();
        let channels = channel_count(id)
            .filter(|c| *c > 0)
            .or_else(|| wired.iter().map(|(_, _, slot)| slot_channels[*slot]).max())
            .unwrap_or(1);
        let slot = slot_channels.len();
        let kernel: Box<dyn AudioKernel> = if bridge_nodes.contains(&id) {
            let (feed, kernel) = bridge(channels, BRIDGE_CAPACITY_FRAMES);
            links.insert(id, feed.link());
            names_for.insert(id, feed.names());
            bridges.push((id, feed));
            Box::new(kernel)
        } else {
            let wiring = wired
                .iter()
                .map(|(position, up, _)| KernelInput {
                    position: *position,
                    bridge: links.get(up).cloned(),
                    names: names_for[up].clone(),
                })
                .collect();
            let names = Arc::new(ChannelNames::default());
            let (writer, reader) = tap_channel(TAP_CAPACITY_FRAMES * channels);
            plan_taps.push(PlanTap { slot, writer });
            taps.push(NodeTap {
                id,
                channels,
                names: names.clone(),
                reader,
            });
            names_for.insert(id, names.clone());
            Box::new(CookWrapKernel::build(
                graph,
                id,
                share.clone(),
                wiring,
                names,
            )?)
        };
        slot_channels.push(channels);
        steps.push(PlanStep {
            kernel: kernels.len(),
            inputs: wired.iter().map(|(_, _, slot)| *slot).collect(),
            output: slot,
        });
        kernels.push(kernel);
        slot_for.insert(id, slot);
    }

    let mut device = None;
    let mut device_slot = None;
    let mut built = Vec::new();
    for (sink, src) in &fed {
        let src_slot = *slot_for.get(src)?;
        let mut inputs = vec![src_slot];
        let mut channels = slot_channels[src_slot];
        let node = graph.node(*sink);
        let (kernel, kind): (Box<dyn AudioKernel>, SinkKind) = if node.op_type == AUDIO_OUT {
            let name = output_device_name(graph, *sink).unwrap_or_default();
            if *device.get_or_insert_with(|| name.clone()) != name {
                built.push(SinkBuild {
                    id: *sink,
                    kind: SinkKind::OtherDevice,
                });
                continue;
            }
            if let Some(mixed) = device_slot {
                inputs.push(mixed);
                channels = channels.max(slot_channels[mixed]);
            }
            device_slot = Some(slot_channels.len());
            let volume = Arc::new(ControlPort::new(
                node.params
                    .get("volume")
                    .map(|p| p.value.as_f32())
                    .unwrap_or(1.0),
            ));
            let gain = SinkGainKernel {
                volume: volume.clone(),
            };
            (Box::new(gain), SinkKind::Device { volume })
        } else {
            let (feed, slot) = ReaperFeed::new();
            (
                Box::new(ReaperSinkKernel::new(slot, channels)),
                SinkKind::Reaper(feed),
            )
        };
        steps.push(PlanStep {
            kernel: kernels.len(),
            inputs,
            output: slot_channels.len(),
        });
        slot_channels.push(channels);
        kernels.push(kernel);
        built.push(SinkBuild { id: *sink, kind });
    }

    let channels = slot_channels[device_slot.or(slot_for.get(&fed.first()?.1).copied())?];
    let mut plan = AudioPlan::new(BLOCK_FRAMES, slot_channels, kernels, steps);
    plan.sink_slot = device_slot;
    plan.taps = plan_taps;
    Some((
        plan,
        PlanBuild {
            sinks: built,
            channels,
            device,
            taps,
            bridges,
            share,
        },
    ))
}

/// Changes only when the compiled plan would differ: operators, wiring,
/// channel layouts and the output device. Parameter edits do not recompile;
/// the kernels read them from the republished graph.
pub fn plan_signature(
    graph: &Graph,
    sinks: &[NodeId],
    audio_nodes: &HashSet<NodeId>,
    bridge_nodes: &HashSet<NodeId>,
    channel_count: &dyn Fn(NodeId) -> Option<usize>,
) -> u64 {
    let mut h = DefaultHasher::new();
    sinks.hash(&mut h);
    let mut ids: Vec<NodeId> = audio_nodes.iter().chain(bridge_nodes).copied().collect();
    ids.sort();
    ids.dedup();
    for id in ids {
        let Some(node) = graph.get(id) else {
            continue;
        };
        id.hash(&mut h);
        node.op_type.hash(&mut h);
        bridge_nodes.contains(&id).hash(&mut h);
        rt_inputs(graph, id).hash(&mut h);
        channel_count(id).filter(|c| *c > 0).hash(&mut h);
        if node.op_type == AUDIO_OUT
            && let Some(p) = node.params.get("device")
        {
            otd_audio::resolve_output_device_name(&p.value.as_str()).hash(&mut h);
        }
    }
    h.finish()
}

/// Post-order DFS: every node comes after all of its inputs. Bridges are
/// leaves — their upstream belongs to the frame cook.
fn topo_order(
    graph: &Graph,
    starts: &[NodeId],
    audio_nodes: &HashSet<NodeId>,
    bridge_nodes: &HashSet<NodeId>,
) -> Option<Vec<NodeId>> {
    let mut order = Vec::new();
    let mut done = HashSet::new();
    let mut on_path = HashSet::new();
    let mut stack: Vec<(NodeId, bool)> = starts.iter().rev().map(|s| (*s, false)).collect();
    while let Some((id, expanded)) = stack.pop() {
        if expanded {
            on_path.remove(&id);
            if done.insert(id) {
                order.push(id);
            }
            continue;
        }
        if done.contains(&id) {
            continue;
        }
        let is_bridge = bridge_nodes.contains(&id);
        if !is_bridge && !audio_nodes.contains(&id) {
            return None;
        }
        if !on_path.insert(id) {
            return None;
        }
        stack.push((id, true));
        if is_bridge {
            continue;
        }
        for (_, up) in rt_inputs(graph, id).into_iter().rev() {
            if !done.contains(&up) {
                stack.push((up, false));
            }
        }
    }
    Some(order)
}
