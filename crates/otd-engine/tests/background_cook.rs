use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use otd_core::{CookContext, Graph, NodeId, Value};
use otd_engine::{
    CookHint, GraphSync, PlaybackState, ProjectRuntime, background_cook_loop, editor_cook_roots,
};

fn patch() -> (Graph, NodeId) {
    let reg = otd_engine::registry();
    let mut graph = Graph::new();
    let root = graph.root();
    let noise = graph
        .create(root, reg.get("noiseTOP").unwrap(), Some("noise1"))
        .unwrap();
    (graph, noise)
}

fn seed(graph: &Graph, noise: NodeId) -> Value {
    graph.node(noise).param("seed").unwrap().value.clone()
}

#[test]
fn the_first_sync_gives_the_cook_thread_the_editor_graph() {
    let (mut editor, noise) = patch();
    let mut cooked = Graph::new();
    let mut sync = GraphSync::default();
    assert!(!sync.sync(&mut editor, &mut cooked));
    assert!(cooked.contains(noise));
}

#[test]
fn what_the_cook_thread_wrote_reaches_the_editor() {
    let (mut editor, noise) = patch();
    let mut cooked = Graph::new();
    let mut sync = GraphSync::default();
    sync.sync(&mut editor, &mut cooked);
    cooked.set_param(noise, "seed", Value::Float(7.0)).unwrap();
    assert!(sync.sync(&mut editor, &mut cooked));
    assert_eq!(seed(&editor, noise), Value::Float(7.0));
    assert!(!sync.sync(&mut editor, &mut cooked));
    assert_eq!(seed(&cooked, noise), Value::Float(7.0));
}

#[test]
fn an_editor_edit_reaches_the_cook_thread() {
    let (mut editor, noise) = patch();
    let mut cooked = Graph::new();
    let mut sync = GraphSync::default();
    sync.sync(&mut editor, &mut cooked);
    editor.set_param(noise, "seed", Value::Float(3.0)).unwrap();
    assert!(!sync.sync(&mut editor, &mut cooked));
    assert_eq!(seed(&cooked, noise), Value::Float(3.0));
}

#[test]
fn the_editor_wins_when_both_sides_changed() {
    let (mut editor, noise) = patch();
    let mut cooked = Graph::new();
    let mut sync = GraphSync::default();
    sync.sync(&mut editor, &mut cooked);
    editor.set_param(noise, "seed", Value::Float(3.0)).unwrap();
    cooked.set_param(noise, "seed", Value::Float(7.0)).unwrap();
    assert!(!sync.sync(&mut editor, &mut cooked));
    assert_eq!(seed(&editor, noise), Value::Float(3.0));
    assert_eq!(seed(&cooked, noise), Value::Float(3.0));
}

#[test]
fn the_cook_thread_keeps_its_graph_between_ticks() {
    let gpu = otd_gpu::gpu_or_skip!();
    let (graph, noise) = patch();
    let roots = editor_cook_roots(&graph, None);
    let runtime = Arc::new(Mutex::new(ProjectRuntime::new(
        graph,
        otd_engine::registry(),
        CookContext::default(),
        gpu,
    )));
    let stop = Arc::new(AtomicBool::new(false));
    let reports = Arc::new(Mutex::new(Vec::new()));
    let hint = Arc::new(Mutex::new(CookHint {
        roots,
        playback: PlaybackState {
            playing: true,
            ..Default::default()
        },
        ..Default::default()
    }));
    let cook = {
        let (runtime, stop, hint, reports) =
            (runtime.clone(), stop.clone(), hint.clone(), reports.clone());
        std::thread::spawn(move || {
            background_cook_loop(
                runtime,
                stop,
                Arc::new(AtomicBool::new(false)),
                hint,
                reports,
            )
        })
    };
    let ticks = |n: usize| {
        let deadline = Instant::now() + Duration::from_secs(10);
        reports.lock().unwrap().clear();
        while reports.lock().unwrap().len() < n {
            assert!(Instant::now() < deadline, "the cook thread stopped ticking");
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    ticks(2);
    runtime
        .lock()
        .unwrap()
        .graph
        .set_param(noise, "seed", Value::Float(7.0))
        .unwrap();
    ticks(3);
    stop.store(true, Ordering::Relaxed);
    cook.join().unwrap();
    let rt = runtime.lock().unwrap();
    assert_eq!(seed(&rt.graph, noise), Value::Float(7.0));
    assert!(rt.time.frame > 0);
}
