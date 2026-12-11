use otd_chop::io::AUDIO_OUT;
use otd_core::{Graph, NodeId, OpRegistry, Value};

fn registry() -> OpRegistry {
    let mut r = OpRegistry::new();
    otd_chop::register_all(&mut r);
    r
}

fn oscillator_and_device() -> (Graph, NodeId, NodeId) {
    let reg = registry();
    let mut graph = Graph::new();
    let root = graph.root();
    let osc = graph
        .create(root, reg.get("audiooscillatorCHOP").unwrap(), Some("osc1"))
        .unwrap();
    let out = graph
        .create(root, reg.get(AUDIO_OUT).unwrap(), Some("out1"))
        .unwrap();
    (graph, osc, out)
}

#[test]
fn content_signature_changes_when_wired() {
    let (mut graph, osc, out) = oscillator_and_device();
    let before = graph.content_signature();
    graph.connect(osc, out, 0).unwrap();
    assert_ne!(before, graph.content_signature());
}

#[test]
fn content_signature_changes_when_a_parameter_is_edited() {
    let (mut graph, osc, _) = oscillator_and_device();
    let before = graph.content_signature();
    graph
        .set_param(osc, "frequency", Value::Float(220.0))
        .unwrap();
    assert_ne!(before, graph.content_signature());
}

#[test]
fn content_signature_changes_when_a_node_is_created_or_removed() {
    let (mut graph, _, _) = oscillator_and_device();
    let reg = registry();
    let root = graph.root();
    let before = graph.content_signature();
    let math = graph
        .create(root, reg.get("mathCHOP").unwrap(), Some("math1"))
        .unwrap();
    let grown = graph.content_signature();
    assert_ne!(before, grown);
    graph.remove(math).unwrap();
    assert_ne!(grown, graph.content_signature());
}

#[test]
fn content_signature_changes_when_a_node_is_renamed() {
    let (mut graph, osc, _) = oscillator_and_device();
    let before = graph.content_signature();
    graph.node_mut_quiet(osc).name = "tone".into();
    assert_ne!(before, graph.content_signature());
}

#[test]
fn content_signature_ignores_a_node_moved_on_the_canvas() {
    let (mut graph, osc, _) = oscillator_and_device();
    let before = graph.content_signature();
    graph.node_mut_quiet(osc).pos = [120.0, 40.0];
    assert_eq!(before, graph.content_signature());
}

#[test]
fn content_signature_survives_a_clone() {
    let (graph, _, _) = oscillator_and_device();
    assert_eq!(graph.content_signature(), graph.clone().content_signature());
}
