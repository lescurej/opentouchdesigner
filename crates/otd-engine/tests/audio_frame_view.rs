use std::sync::Arc;
use std::time::Duration;

use otd_chop::ChopData;
use otd_chop::io::REAPER_OUT;
use otd_core::{CookContext, Graph, NodeId, Value};
use otd_engine::{FrameConfig, PlaybackState, ProjectRuntime, editor_cook_roots};
use otd_gpu::GpuContext;
use otd_gpu::gpu_or_skip;

struct Rig {
    rt: ProjectRuntime,
    playback: PlaybackState,
    source: NodeId,
    math: NodeId,
    null: NodeId,
    analyze: NodeId,
}

impl Rig {
    fn new(gpu: GpuContext, source_op: &str) -> Self {
        let reg = otd_engine::registry();
        let mut graph = Graph::new();
        let root = graph.root();
        let mut add = |op: &str, name: &str, viewer: bool| {
            let id = graph
                .create(root, reg.get(op).unwrap(), Some(name))
                .unwrap();
            graph.node_mut(id).flags.viewer = viewer;
            id
        };
        let source = add(source_op, "source1", false);
        let math = add("mathCHOP", "math1", true);
        let null = add("nullCHOP", "null1", false);
        let out = add(REAPER_OUT, "reaper1", false);
        let analyze = add("analyzeCHOP", "analyze1", true);
        graph.set_param(math, "gain", Value::Float(0.5)).unwrap();
        graph.set_param(out, "active", Value::Bool(false)).unwrap();
        graph.connect(source, math, 0).unwrap();
        graph.connect(math, null, 0).unwrap();
        graph.connect(null, out, 0).unwrap();
        graph.connect(source, analyze, 0).unwrap();
        Rig {
            rt: ProjectRuntime::new(graph, reg, CookContext::default(), gpu),
            playback: PlaybackState {
                playing: true,
                ..Default::default()
            },
            source,
            math,
            null,
            analyze,
        }
    }

    fn oscillator(gpu: GpuContext) -> Self {
        Self::new(gpu, "audiooscillatorCHOP")
    }

    fn play(&mut self) {
        for _ in 0..30 {
            let roots = editor_cook_roots(&self.rt.graph, None);
            self.rt.tick_frame(
                FrameConfig {
                    dt: 1.0 / 60.0,
                    roots,
                    ..Default::default()
                },
                &mut self.playback,
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(self.rt.engines.audio_rt.is_armed(), "the audio worker runs");
    }

    fn shown(&self, id: NodeId) -> Arc<ChopData> {
        self.rt.engines.channels.arc(id).expect("cooked channels")
    }

    fn played(&self, id: NodeId) -> Arc<ChopData> {
        self.rt
            .engines
            .audio_rt
            .tap_chop(id)
            .expect("tapped channels")
    }
}

fn peak(data: &ChopData) -> f32 {
    data.channels[0]
        .as_slice()
        .iter()
        .fold(0.0, |m, s| m.max(s.abs()))
}

#[test]
fn a_viewed_operator_shows_the_signal_the_worker_plays() {
    let mut rig = Rig::oscillator(gpu_or_skip!());
    rig.play();
    let shown = rig.shown(rig.math);
    assert!(Arc::ptr_eq(&shown, &rig.played(rig.math)));
    assert!((peak(&shown) - 0.25).abs() < 0.02, "got {}", peak(&shown));
}

#[test]
fn a_frame_operator_reads_the_signal_the_worker_plays() {
    let mut rig = Rig::oscillator(gpu_or_skip!());
    rig.play();
    assert!(Arc::ptr_eq(&rig.shown(rig.source), &rig.played(rig.source)));
    let read = rig.shown(rig.analyze);
    assert_eq!(read.num_channels(), 1, "analyze cooked from the oscillator");
}

#[test]
fn an_operator_nothing_looks_at_is_still_readable_from_the_frame_side() {
    let mut rig = Rig::oscillator(gpu_or_skip!());
    rig.play();
    assert!(Arc::ptr_eq(&rig.shown(rig.null), &rig.played(rig.null)));
}

#[test]
fn channel_names_survive_the_worker() {
    let mut rig = Rig::new(gpu_or_skip!(), "constantCHOP");
    let source = rig.source;
    rig.rt
        .graph
        .set_param(source, "name0", Value::Str("level".into()))
        .unwrap();
    rig.rt
        .graph
        .set_param(source, "value0", Value::Float(0.6))
        .unwrap();
    rig.play();
    let shown = rig.shown(rig.null);
    assert_eq!(shown.names(), vec!["level"]);
    assert!((shown.channels[0].last() - 0.3).abs() < 1e-3);
}
