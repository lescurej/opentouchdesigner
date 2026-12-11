use otd_core::{CookContext, Graph, NodeId, Value};
use otd_engine::{FrameConfig, PlaybackState, ProjectRuntime, editor_cook_roots};

fn patch() -> (Graph, NodeId, NodeId) {
    let reg = otd_engine::registry();
    let mut graph = Graph::new();
    let root = graph.root();
    let noise = graph
        .create(root, reg.get("noiseTOP").unwrap(), Some("noise1"))
        .unwrap();
    let level = graph
        .create(root, reg.get("levelTOP").unwrap(), Some("level1"))
        .unwrap();
    graph.connect(noise, level, 0).unwrap();
    (graph, noise, level)
}

fn shared(a: &Graph, b: &Graph, id: NodeId) -> bool {
    std::ptr::eq(a.node(id), b.node(id))
}

#[test]
fn a_clone_shares_every_node() {
    let (graph, noise, level) = patch();
    let copy = graph.clone();
    assert!(shared(&graph, &copy, noise));
    assert!(shared(&graph, &copy, level));
    assert!(shared(&graph, &copy, graph.root()));
}

#[test]
fn writing_to_a_clone_copies_that_node_and_leaves_the_original_alone() {
    let (graph, noise, level) = patch();
    let before = graph.node(noise).param("seed").unwrap().value.clone();
    let mut copy = graph.clone();
    copy.set_param(noise, "seed", Value::Float(42.0)).unwrap();
    assert!(!shared(&graph, &copy, noise));
    assert!(shared(&graph, &copy, level));
    assert_eq!(graph.node(noise).param("seed").unwrap().value, before);
    assert_eq!(
        copy.node(noise).param("seed").unwrap().value,
        Value::Float(42.0)
    );
    assert_ne!(graph.content_signature(), copy.content_signature());
}

#[test]
fn removing_a_node_only_copies_the_nodes_it_was_wired_to() {
    let (mut graph, noise, level) = patch();
    let reg = otd_engine::registry();
    let other = graph
        .create(graph.root(), reg.get("noiseTOP").unwrap(), Some("noise2"))
        .unwrap();
    let mut copy = graph.clone();
    copy.remove(noise).unwrap();
    assert!(graph.contains(noise));
    assert_eq!(graph.node(level).inputs[0], Some(noise));
    assert_eq!(copy.node(level).inputs[0], None);
    assert!(shared(&graph, &copy, other));
}

#[test]
fn a_frame_that_edits_nothing_copies_no_node() {
    let gpu = otd_gpu::gpu_or_skip!();
    let (graph, _) = otd_engine::demo::lfo_driven(&otd_engine::registry());
    let mut rt = ProjectRuntime::new(
        graph.clone(),
        otd_engine::registry(),
        CookContext::default(),
        gpu,
    );
    let mut playback = PlaybackState {
        playing: true,
        ..Default::default()
    };
    for _ in 0..3 {
        let roots = editor_cook_roots(&rt.graph, None);
        rt.tick_frame(
            FrameConfig {
                dt: 1.0 / 60.0,
                roots,
                ..Default::default()
            },
            &mut playback,
        );
    }
    let copied: Vec<String> = graph
        .ids()
        .filter(|id| !rt.graph.contains(*id) || !shared(&graph, &rt.graph, *id))
        .map(|id| graph.path(id))
        .collect();
    assert!(copied.is_empty(), "the cook wrote to {copied:?}");
}
