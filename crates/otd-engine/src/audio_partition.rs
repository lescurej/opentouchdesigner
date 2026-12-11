use std::collections::HashSet;

use otd_chop::rt::wiring::{rt_inputs, rt_sinks, runs_on_worker};
use otd_core::{Graph, NodeId};

#[derive(Clone, Debug, Default)]
pub struct AudioPartition {
    /// Terminals the worker drives, clock owner first.
    pub sinks: Vec<NodeId>,
    /// Sinks plus every operator the worker runs for them.
    pub audio_nodes: HashSet<NodeId>,
    /// Frame-cooked producers the worker receives through a bridge.
    pub bridge_nodes: HashSet<NodeId>,
}

pub fn partition_audio_domain(graph: &Graph) -> AudioPartition {
    let sinks = rt_sinks(graph);
    let mut audio_nodes: HashSet<NodeId> = sinks.iter().copied().collect();
    let mut bridge_nodes = HashSet::new();
    let mut stack = sinks.clone();
    while let Some(id) = stack.pop() {
        for (_, up) in rt_inputs(graph, id) {
            if !runs_on_worker(graph, up) {
                bridge_nodes.insert(up);
            } else if audio_nodes.insert(up) {
                stack.push(up);
            }
        }
    }
    AudioPartition {
        sinks,
        audio_nodes,
        bridge_nodes,
    }
}

pub fn skip_frame_chop_cook(part: &AudioPartition, rt_armed: bool, id: NodeId) -> bool {
    rt_armed && part.audio_nodes.contains(&id) && !part.sinks.contains(&id)
}
