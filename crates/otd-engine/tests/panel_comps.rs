use otd_core::{CookContext, CookEngine, Graph, NodeId, Value};
use otd_engine::{Engines, panel_templates, registry};
use otd_gpu::{gpu_or_skip, read_pixels_rgba8};

fn child_named(graph: &Graph, parent: NodeId, name: &str) -> NodeId {
    graph
        .children(parent)
        .iter()
        .copied()
        .find(|id| graph.node(*id).name == name)
        .unwrap_or_else(|| panic!("missing {name}"))
}

fn view_top(graph: &Graph, comp: NodeId) -> NodeId {
    if let Some(id) = graph
        .children(comp)
        .iter()
        .copied()
        .find(|id| graph.node(*id).name == "view1")
    {
        return id;
    }
    child_named(graph, comp, "out1")
}

fn cook_pixels(
    engines: &mut Engines,
    cook: &mut CookEngine,
    graph: &Graph,
    gpu: &otd_gpu::GpuContext,
    root: NodeId,
) -> Vec<u8> {
    let time = CookContext::default();
    engines.begin_frame();
    cook.cook_frame(graph, &[root], &time, engines).unwrap();
    engines.end_frame(graph);
    let tex = engines.top.output(graph, root).expect("output").clone();
    read_pixels_rgba8(gpu, &tex).unwrap().2
}

fn lit_count(px: &[u8]) -> usize {
    px.chunks(4)
        .filter(|p| p[0] > 40 || p[1] > 40 || p[2] > 40)
        .count()
}

fn mean_rgb(px: &[u8]) -> [f32; 3] {
    let n = (px.len() / 4).max(1) as f32;
    let mut s = [0.0f32; 3];
    for p in px.chunks(4) {
        s[0] += p[0] as f32;
        s[1] += p[1] as f32;
        s[2] += p[2] as f32;
    }
    [s[0] / n, s[1] / n, s[2] / n]
}

fn left_vs_right(px: &[u8], w: u32) -> (f32, f32) {
    let h = (px.len() as u32 / 4) / w.max(1);
    let mut left = 0.0f32;
    let mut right = 0.0f32;
    let mut ln = 0.0f32;
    let mut rn = 0.0f32;
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let v = px[i] as f32 + px[i + 1] as f32 + px[i + 2] as f32;
            if x < w / 2 {
                left += v;
                ln += 1.0;
            } else {
                right += v;
                rn += 1.0;
            }
        }
    }
    (left / ln.max(1.0), right / rn.max(1.0))
}

fn install(graph: &mut Graph, op: &str, name: &str) -> NodeId {
    let reg = registry();
    let id = graph
        .create(graph.root(), reg.get(op).unwrap(), Some(name))
        .unwrap();
    panel_templates::install_if_panel(graph, &reg, id, op);
    id
}

#[test]
fn text_comp_draws_default_text_and_updates_when_edited() {
    let gpu = gpu_or_skip!();
    let mut graph = Graph::new();
    let text = install(&mut graph, "textCOMP", "text1");
    let mut engines = Engines::new(gpu.clone());
    let mut cook = CookEngine::new();
    let out = view_top(&graph, text);
    let first = cook_pixels(&mut engines, &mut cook, &graph, &gpu, out);
    assert!(
        lit_count(&first) > 200,
        "default Text COMP should draw readable glyphs, lit={}",
        lit_count(&first)
    );
    graph
        .set_param(text, "text", Value::Str("Hello".into()))
        .unwrap();
    let edited = cook_pixels(&mut engines, &mut cook, &graph, &gpu, out);
    assert_ne!(first, edited);
}

#[test]
fn button_comp_changes_look_when_value_turns_on() {
    let gpu = gpu_or_skip!();
    let mut graph = Graph::new();
    let button = install(&mut graph, "buttonCOMP", "button1");
    let mut engines = Engines::new(gpu.clone());
    let mut cook = CookEngine::new();
    let out = view_top(&graph, button);
    let off = cook_pixels(&mut engines, &mut cook, &graph, &gpu, out);
    graph.set_param(button, "value", Value::Float(1.0)).unwrap();
    let on = cook_pixels(&mut engines, &mut cook, &graph, &gpu, out);
    assert_ne!(off, on, "button on state must change the cooked panel");
    let off_mean = mean_rgb(&off);
    let on_mean = mean_rgb(&on);
    assert!(
        on_mean[1] > off_mean[1] + 8.0,
        "on state should read greener, off={off_mean:?} on={on_mean:?}"
    );
}

#[test]
fn button_comp_label_edit_redraws_interior_text() {
    let gpu = gpu_or_skip!();
    let mut graph = Graph::new();
    let button = install(&mut graph, "buttonCOMP", "button1");
    let mut engines = Engines::new(gpu.clone());
    let mut cook = CookEngine::new();
    let out = view_top(&graph, button);
    let before = cook_pixels(&mut engines, &mut cook, &graph, &gpu, out);
    graph
        .set_param(button, "label", Value::Str("Go".into()))
        .unwrap();
    let after = cook_pixels(&mut engines, &mut cook, &graph, &gpu, out);
    assert_ne!(before, after);
}

#[test]
fn slider_comp_fill_follows_value() {
    let gpu = gpu_or_skip!();
    let mut graph = Graph::new();
    let slider = install(&mut graph, "sliderCOMP", "slider1");
    let mut engines = Engines::new(gpu.clone());
    let mut cook = CookEngine::new();
    let out = view_top(&graph, slider);
    graph.set_param(slider, "value", Value::Float(0.2)).unwrap();
    let low = cook_pixels(&mut engines, &mut cook, &graph, &gpu, out);
    let (low_l, low_r) = left_vs_right(&low, 640);
    graph.set_param(slider, "value", Value::Float(0.9)).unwrap();
    let high = cook_pixels(&mut engines, &mut cook, &graph, &gpu, out);
    let (high_l, high_r) = left_vs_right(&high, 640);
    assert!(
        low_l > low_r + 20.0,
        "low slider should fill the left more than the right, left={low_l} right={low_r}"
    );
    assert!(
        high_r > low_r + 20.0,
        "raising the slider should fill more of the right side, low_r={low_r} high_r={high_r}"
    );
    assert!(high_l > 0.0 && high_r > 0.0);
}

#[test]
fn field_comp_text_edit_redraws_interior() {
    let gpu = gpu_or_skip!();
    let mut graph = Graph::new();
    let field = install(&mut graph, "fieldCOMP", "field1");
    graph
        .set_param(field, "text", Value::Str("Typed".into()))
        .unwrap();
    let mut engines = Engines::new(gpu.clone());
    let mut cook = CookEngine::new();
    let out = view_top(&graph, field);
    let first = cook_pixels(&mut engines, &mut cook, &graph, &gpu, out);
    assert!(
        lit_count(&first) > 200,
        "field text should be visible, lit={}",
        lit_count(&first)
    );
    graph
        .set_param(field, "text", Value::Str("Changed".into()))
        .unwrap();
    let edited = cook_pixels(&mut engines, &mut cook, &graph, &gpu, out);
    assert_ne!(first, edited, "editing Field text must recook nested text");
}

#[test]
fn slider_comp_chop_output_follows_value() {
    let gpu = gpu_or_skip!();
    let mut graph = Graph::new();
    let slider = install(&mut graph, "sliderCOMP", "slider1");
    graph
        .set_param(slider, "value", Value::Float(0.73))
        .unwrap();
    let out = child_named(&graph, slider, "out1");
    let mut engines = Engines::new(gpu);
    let mut cook = CookEngine::new();
    let time = CookContext::default();
    engines.begin_frame();
    cook.cook_frame(&graph, &[out], &time, &mut engines)
        .unwrap();
    engines.end_frame(&graph);
    let value = engines
        .chop_data(out)
        .and_then(|d| d.value("v"))
        .expect("slider CHOP output");
    assert!((value - 0.73).abs() < 1e-4, "slider out={value}");
}

#[test]
fn field_comp_dat_output_follows_text() {
    let gpu = gpu_or_skip!();
    let mut graph = Graph::new();
    let field = install(&mut graph, "fieldCOMP", "field1");
    graph
        .set_param(field, "text", Value::Str("Hello".into()))
        .unwrap();
    let out = child_named(&graph, field, "out1");
    let mut engines = Engines::new(gpu);
    let mut cook = CookEngine::new();
    let time = CookContext::default();
    engines.begin_frame();
    cook.cook_frame(&graph, &[out], &time, &mut engines)
        .unwrap();
    engines.end_frame(&graph);
    let text = engines.dat_data(out).expect("field DAT output").as_text();
    assert_eq!(text, "Hello");
}
