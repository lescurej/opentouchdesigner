use otd_audio::{AudioExecutor, AudioKernel, BlockCtx};
use otd_chop::data::{Channel, ChopData};
use otd_chop::io::AUDIO_OUT;
use otd_chop::rt::bridge;
use otd_chop::rt::plan_build::{
    PlanBuild, SinkKind, build_audio_plan, build_audio_plans, plan_signature,
};
use otd_core::{CookContext, Graph, NodeId, OpRegistry, Value};
use otd_engine::audio_partition::partition_audio_domain;
use std::sync::Arc;

fn registry() -> OpRegistry {
    let mut r = OpRegistry::new();
    otd_chop::register_all(&mut r);
    r
}

fn add(graph: &mut Graph, reg: &OpRegistry, op: &str, name: &str) -> NodeId {
    let root = graph.root();
    graph
        .create(root, reg.get(op).unwrap(), Some(name))
        .unwrap()
}

fn no_counts(_: NodeId) -> Option<usize> {
    None
}

#[test]
fn diamond_chain_is_ordered_inputs_first() {
    let reg = registry();
    let mut graph = Graph::new();
    let osc = add(&mut graph, &reg, "audiooscillatorCHOP", "osc1");
    let a = add(&mut graph, &reg, "mathCHOP", "math1");
    let b = add(&mut graph, &reg, "mathCHOP", "math2");
    let merge = add(&mut graph, &reg, "mergeCHOP", "merge1");
    let out = add(&mut graph, &reg, AUDIO_OUT, "out1");
    graph.connect(osc, a, 0).unwrap();
    graph.connect(osc, b, 0).unwrap();
    graph.connect(a, merge, 0).unwrap();
    graph.connect(b, merge, 1).unwrap();
    graph.connect(merge, out, 0).unwrap();
    let part = partition_audio_domain(&graph);
    let (plan, build) = build_audio_plan(
        &graph,
        &part.sinks,
        &part.audio_nodes,
        &part.bridge_nodes,
        &no_counts,
    )
    .expect("plan");
    for (i, step) in plan.steps.iter().enumerate() {
        for input in &step.inputs {
            assert!(
                plan.steps[..i].iter().any(|s| s.output == *input),
                "step {i} reads slot {input} before it is written"
            );
        }
    }
    let merge_step = &plan.steps[plan.steps.len() - 2];
    assert_eq!(merge_step.inputs.len(), 2);
    assert_eq!(
        build.channels, 1,
        "nothing cooked yet: as wide as its input"
    );
    let cooked = |id: NodeId| (id == merge).then_some(2);
    let (_, build) = build_audio_plan(
        &graph,
        &part.sinks,
        &part.audio_nodes,
        &part.bridge_nodes,
        &cooked,
    )
    .expect("plan");
    assert_eq!(build.channels, 2, "sized to what the merge really cooked");
}

#[test]
fn oscillator_plays_at_its_frequency_at_the_device_rate() {
    let reg = registry();
    let mut graph = Graph::new();
    let osc = add(&mut graph, &reg, "audiooscillatorCHOP", "osc1");
    let out = add(&mut graph, &reg, AUDIO_OUT, "out1");
    graph.connect(osc, out, 0).unwrap();
    let part = partition_audio_domain(&graph);
    let (mut plan, _) = build_audio_plan(
        &graph,
        &part.sinks,
        &part.audio_nodes,
        &part.bridge_nodes,
        &no_counts,
    )
    .expect("plan");
    let rate = 44_100.0;
    plan.prepare(rate);
    let mut ex = AudioExecutor::new(Box::new(plan), None);
    let mut out = vec![0.0f32; rate as usize];
    ex.render(&mut out, 1);
    let crossings = out
        .windows(2)
        .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
        .count();
    assert!(
        (crossings as i64 - 880).abs() <= 4,
        "440 Hz should cross zero ~880 times per second at 44.1 kHz, got {crossings}"
    );
    let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!((peak - 0.5).abs() < 0.02, "default amplitude, got {peak}");
}

#[test]
fn parameter_edits_do_not_change_the_plan_signature_but_rewiring_does() {
    let reg = registry();
    let mut graph = Graph::new();
    let osc = add(&mut graph, &reg, "audiooscillatorCHOP", "osc1");
    let math = add(&mut graph, &reg, "mathCHOP", "math1");
    let out = add(&mut graph, &reg, AUDIO_OUT, "out1");
    graph.connect(osc, out, 0).unwrap();
    let part = partition_audio_domain(&graph);
    let before = plan_signature(
        &graph,
        &part.sinks,
        &part.audio_nodes,
        &part.bridge_nodes,
        &no_counts,
    );
    if let Some(p) = graph.node_mut(osc).params.get_mut("frequency") {
        p.value = Value::Float(220.0);
    }
    let part = partition_audio_domain(&graph);
    assert_eq!(
        before,
        plan_signature(
            &graph,
            &part.sinks,
            &part.audio_nodes,
            &part.bridge_nodes,
            &no_counts
        )
    );
    graph.connect(osc, math, 0).unwrap();
    graph.connect(math, out, 0).unwrap();
    let part = partition_audio_domain(&graph);
    assert_ne!(
        before,
        plan_signature(
            &graph,
            &part.sinks,
            &part.audio_nodes,
            &part.bridge_nodes,
            &no_counts
        )
    );
}

#[test]
fn a_parameter_edit_changes_the_sound_without_a_new_plan() {
    let reg = registry();
    let mut graph = Graph::new();
    let osc = add(&mut graph, &reg, "audiooscillatorCHOP", "osc1");
    let out = add(&mut graph, &reg, AUDIO_OUT, "out1");
    graph.connect(osc, out, 0).unwrap();
    let part = partition_audio_domain(&graph);
    let (mut plan, build) = build_audio_plan(
        &graph,
        &part.sinks,
        &part.audio_nodes,
        &part.bridge_nodes,
        &no_counts,
    )
    .expect("plan");
    plan.prepare(48_000.0);
    let mut ex = AudioExecutor::new(Box::new(plan), None);
    let mut buf = vec![0.0f32; 48_000];
    ex.render(&mut buf, 1);
    graph
        .set_param(osc, "frequency", Value::Float(220.0))
        .unwrap();
    build.share.sync_graph(&graph);
    ex.render(&mut buf, 1);
    let crossings = buf
        .windows(2)
        .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
        .count();
    assert!((crossings as i64 - 440).abs() <= 4, "got {crossings}");
}

fn slice(start: f32, frames: usize) -> ChopData {
    let samples = (0..frames).map(|i| start + i as f32).collect();
    ChopData::new(vec![Channel::new("chan1", samples)], 48_000.0, true)
}

#[test]
fn bridge_streams_frame_slices_in_order_and_holds_on_underflow() {
    let (mut feed, mut kernel) = bridge(1, 4096);
    kernel.prepare(48_000.0, 4);
    let ctx = BlockCtx {
        sample_rate: 48_000.0,
        block_len: 4,
    };
    feed.publish(&Arc::new(slice(0.0, 6)));
    let mut out = [0.0f32; 4];
    kernel.process(&ctx, &[], &mut out);
    assert_eq!(out, [0.0, 1.0, 2.0, 3.0]);
    kernel.process(&ctx, &[], &mut out);
    assert_eq!(
        out,
        [4.0, 5.0, 5.0, 5.0],
        "underflow repeats the last frame"
    );
    feed.publish(&Arc::new(slice(6.0, 4)));
    kernel.process(&ctx, &[], &mut out);
    assert_eq!(out, [6.0, 7.0, 8.0, 9.0], "no slice is played twice");
}

#[test]
fn bridge_holds_a_constant_source() {
    let (mut feed, mut kernel) = bridge(2, 64);
    kernel.prepare(48_000.0, 4);
    let constant = ChopData::new(
        vec![Channel::new("a", vec![0.25]), Channel::new("b", vec![0.75])],
        60.0,
        false,
    );
    feed.publish(&Arc::new(constant));
    let mut out = [0.0f32; 8];
    kernel.process(
        &BlockCtx {
            sample_rate: 48_000.0,
            block_len: 4,
        },
        &[],
        &mut out,
    );
    assert_eq!(out, [0.25, 0.75, 0.25, 0.75, 0.25, 0.75, 0.25, 0.75]);
}

#[test]
fn reaper_out_alone_compiles_a_clock_plan() {
    let reg = registry();
    let mut graph = Graph::new();
    let osc = add(&mut graph, &reg, "audiooscillatorCHOP", "osc1");
    let rep = add(&mut graph, &reg, otd_chop::io::REAPER_OUT, "reaper1");
    graph.connect(osc, rep, 0).unwrap();
    let part = partition_audio_domain(&graph);
    let (plan, build) = build_audio_plan(
        &graph,
        &part.sinks,
        &part.audio_nodes,
        &part.bridge_nodes,
        &no_counts,
    )
    .expect("plan");
    assert!(build.device.is_none());
    assert!(plan.sink_slot.is_none());
    assert_eq!(build.sinks.len(), 1);
    assert_eq!(build.taps.len(), 1);
    assert_eq!(build.taps[0].id, osc);
}

#[test]
fn device_and_reaper_render_from_one_shared_chain() {
    let reg = registry();
    let mut graph = Graph::new();
    let osc = add(&mut graph, &reg, "audiooscillatorCHOP", "osc1");
    let out = add(&mut graph, &reg, AUDIO_OUT, "out1");
    let rep = add(&mut graph, &reg, otd_chop::io::REAPER_OUT, "reaper1");
    graph.connect(osc, out, 0).unwrap();
    graph.connect(osc, rep, 0).unwrap();
    let part = partition_audio_domain(&graph);
    let (plan, build) = build_audio_plan(
        &graph,
        &part.sinks,
        &part.audio_nodes,
        &part.bridge_nodes,
        &no_counts,
    )
    .expect("plan");
    assert_eq!(build.sinks.len(), 2);
    assert_eq!(
        plan.steps.len(),
        3,
        "the oscillator renders once for both sinks"
    );
    assert!(plan.sink_slot.is_some());
}

#[test]
fn bridge_hands_a_standalone_buffer_over_whole() {
    let (mut feed, mut kernel) = bridge(1, 64);
    kernel.prepare(48_000.0, 4);
    let table = Arc::new(ChopData::new(
        vec![Channel::new("chan1", (0..512).map(|i| i as f32).collect())],
        44_100.0,
        false,
    ));
    feed.publish(&table);
    let whole = feed.link().whole().expect("wavetable crosses whole");
    assert!(Arc::ptr_eq(&whole, &table));
    feed.publish(&Arc::new(slice(0.0, 6)));
    assert!(feed.link().whole().is_none(), "a stream is not a table");
}

#[test]
fn bridge_holds_a_control_rate_slice() {
    let (mut feed, mut kernel) = bridge(1, 64);
    kernel.prepare(48_000.0, 4);
    let control = ChopData::new(vec![Channel::new("chan1", vec![0.1, 0.2, 0.3])], 60.0, true);
    feed.publish(&Arc::new(control));
    let mut out = [0.0f32; 4];
    kernel.process(
        &BlockCtx {
            sample_rate: 48_000.0,
            block_len: 4,
        },
        &[],
        &mut out,
    );
    assert_eq!(out, [0.3; 4]);
}

fn device_plans(second_device: &str) -> Vec<(f32, PlanBuild)> {
    let reg = registry();
    let mut graph = Graph::new();
    let a = add(&mut graph, &reg, "constantCHOP", "const1");
    let b = add(&mut graph, &reg, "constantCHOP", "const2");
    let out1 = add(&mut graph, &reg, AUDIO_OUT, "out1");
    let out2 = add(&mut graph, &reg, AUDIO_OUT, "out2");
    graph.set_param(a, "value0", Value::Float(0.25)).unwrap();
    graph.set_param(b, "value0", Value::Float(0.5)).unwrap();
    graph.connect(a, out1, 0).unwrap();
    graph.connect(b, out2, 0).unwrap();
    graph.set_param(out2, "volume", Value::Float(0.5)).unwrap();
    graph
        .set_param(out2, "device", Value::Str(second_device.into()))
        .unwrap();
    let part = partition_audio_domain(&graph);
    assert_eq!(part.sinks, [out1, out2]);
    assert!(part.bridge_nodes.is_empty());
    build_audio_plans(
        &graph,
        &part.sinks,
        &part.audio_nodes,
        &part.bridge_nodes,
        &no_counts,
    )
    .into_iter()
    .map(|(mut plan, build)| {
        plan.prepare(48_000.0);
        let mut ex = AudioExecutor::new(Box::new(plan), None);
        let mut out = [0.0f32; 64];
        ex.render(&mut out, 1);
        assert!(out.iter().all(|sample| *sample == out[0]));
        (out[0], build)
    })
    .collect()
}

#[test]
fn audio_device_outs_on_the_same_device_are_mixed() {
    let plans = device_plans("");
    assert_eq!(plans.len(), 1);
    assert_eq!(plans[0].0, 0.25 + 0.5 * 0.5);
    assert!(
        plans[0]
            .1
            .sinks
            .iter()
            .all(|sink| matches!(sink.kind, SinkKind::Device { .. }))
    );
}

#[test]
fn one_plan_keeps_a_second_device_out_of_its_mix() {
    let reg = registry();
    let mut graph = Graph::new();
    let a = add(&mut graph, &reg, "constantCHOP", "const1");
    let out1 = add(&mut graph, &reg, AUDIO_OUT, "out1");
    let out2 = add(&mut graph, &reg, AUDIO_OUT, "out2");
    graph.connect(a, out1, 0).unwrap();
    graph.connect(a, out2, 0).unwrap();
    graph
        .set_param(out2, "device", Value::Str("Some Other Interface".into()))
        .unwrap();
    let part = partition_audio_domain(&graph);
    let (_, build) = build_audio_plan(
        &graph,
        &part.sinks,
        &part.audio_nodes,
        &part.bridge_nodes,
        &no_counts,
    )
    .expect("plan");
    assert!(matches!(build.sinks[1].kind, SinkKind::OtherDevice));
}

#[test]
fn a_reaper_out_shares_the_first_device_clock() {
    let reg = registry();
    let mut graph = Graph::new();
    let osc = add(&mut graph, &reg, "audiooscillatorCHOP", "osc1");
    let out1 = add(&mut graph, &reg, AUDIO_OUT, "out1");
    let out2 = add(&mut graph, &reg, AUDIO_OUT, "out2");
    let rep = add(&mut graph, &reg, otd_chop::io::REAPER_OUT, "reaper1");
    graph.connect(osc, out1, 0).unwrap();
    graph.connect(osc, out2, 0).unwrap();
    graph.connect(osc, rep, 0).unwrap();
    graph
        .set_param(out2, "device", Value::Str("Some Other Interface".into()))
        .unwrap();
    let part = partition_audio_domain(&graph);
    let plans = build_audio_plans(
        &graph,
        &part.sinks,
        &part.audio_nodes,
        &part.bridge_nodes,
        &no_counts,
    );
    assert_eq!(plans.len(), 2);
    assert!(
        plans[0]
            .1
            .sinks
            .iter()
            .any(|sink| matches!(sink.kind, SinkKind::Reaper(_)))
    );
    assert!(
        plans[1]
            .1
            .sinks
            .iter()
            .all(|sink| matches!(sink.kind, SinkKind::Device { .. }))
    );
}

#[test]
fn each_output_device_plays_its_own_stream() {
    let plans = device_plans("Some Other Interface");
    assert_eq!(plans.len(), 2);
    assert_eq!(plans[0].0, 0.25);
    assert_eq!(plans[1].0, 0.5 * 0.5);
    assert_eq!(
        plans[0].1.device.as_deref(),
        Some(otd_audio::resolve_output_device_name("").as_str())
    );
    assert_eq!(plans[1].1.device.as_deref(), Some("Some Other Interface"));
    assert!(plans.iter().all(|(_, build)| {
        build
            .sinks
            .iter()
            .all(|sink| matches!(sink.kind, SinkKind::Device { .. }))
    }));
}

#[test]
fn an_empty_device_and_its_resolved_name_are_the_same_output() {
    let name = otd_audio::resolve_output_device_name("");
    if name.is_empty() {
        return;
    }
    let plans = device_plans(&name);
    assert_eq!(plans.len(), 1);
    assert_eq!(plans[0].0, 0.25 + 0.5 * 0.5);
    assert!(
        plans[0]
            .1
            .sinks
            .iter()
            .all(|sink| matches!(sink.kind, SinkKind::Device { .. }))
    );
}

fn assert_not_silent(samples: &[f32], label: &str) {
    let peak = samples
        .iter()
        .map(|sample| sample.abs())
        .fold(0.0_f32, f32::max);
    assert!(peak > 1e-4, "{label} peak {peak}");
}

fn render_blocks(op: &str, time_slice: Option<bool>, block: usize, times: usize) -> Vec<f32> {
    let reg = registry();
    let mut graph = Graph::new();
    let src = add(&mut graph, &reg, op, "src");
    if let Some(on) = time_slice {
        graph.set_param(src, "timeslice", Value::Bool(on)).unwrap();
    }
    if op != "constantCHOP" {
        let _ = graph.set_param(src, "rate", Value::Float(48_000.0));
    }
    let out = add(&mut graph, &reg, AUDIO_OUT, "out1");
    graph.connect(src, out, 0).unwrap();
    let part = partition_audio_domain(&graph);
    let (mut plan, build) = build_audio_plan(
        &graph,
        &part.sinks,
        &part.audio_nodes,
        &part.bridge_nodes,
        &no_counts,
    )
    .expect(op);
    let end = block as f64 / 48_000.0;
    build.share.publish_time(&CookContext {
        time: end,
        abs_time: end,
        dt: end,
        sample_rate: 48_000.0,
        ..CookContext::default()
    });
    plan.prepare(48_000.0);
    let mut executor = AudioExecutor::new(Box::new(plan), None);
    let mut heard = Vec::new();
    for _ in 0..times {
        let mut chunk = vec![0.0; block];
        executor.render(&mut chunk, 1);
        heard.extend(chunk);
    }
    heard
}

#[test]
fn the_worker_cook_matches_across_block_sizes() {
    for op in ["audiooscillatorCHOP", "lfoCHOP"] {
        let whole = render_blocks(op, None, 256, 1);
        let parts = render_blocks(op, None, 128, 2);
        assert_not_silent(&whole, op);
        assert_not_silent(&parts, op);
        assert_eq!(whole.len(), parts.len(), "{op}");
        for (i, (a, b)) in whole.iter().zip(&parts).enumerate() {
            assert!((a - b).abs() < 1e-3, "{op} sample {i}: {a} vs {b}");
        }
    }
}

#[test]
fn a_lag_on_the_worker_matches_across_block_sizes() {
    let reg = registry();
    let mut graph = Graph::new();
    let src = add(&mut graph, &reg, "constantCHOP", "const1");
    graph
        .set_param(src, "rate", Value::Float(48_000.0))
        .unwrap();
    graph.set_param(src, "value0", Value::Float(1.0)).unwrap();
    let lag = add(&mut graph, &reg, "lagCHOP", "lag1");
    graph.set_param(lag, "lagup", Value::Float(0.01)).unwrap();
    graph.set_param(lag, "lagdown", Value::Float(0.01)).unwrap();
    graph.connect(src, lag, 0).unwrap();
    let out = add(&mut graph, &reg, AUDIO_OUT, "out1");
    graph.connect(lag, out, 0).unwrap();
    let render = |block: usize, times: usize| {
        let part = partition_audio_domain(&graph);
        let (mut plan, build) = build_audio_plan(
            &graph,
            &part.sinks,
            &part.audio_nodes,
            &part.bridge_nodes,
            &no_counts,
        )
        .unwrap();
        let end = block as f64 / 48_000.0;
        build.share.publish_time(&CookContext {
            time: end,
            abs_time: end,
            dt: end,
            sample_rate: 48_000.0,
            ..CookContext::default()
        });
        plan.prepare(48_000.0);
        let mut executor = AudioExecutor::new(Box::new(plan), None);
        let mut heard = Vec::new();
        for _ in 0..times {
            let mut chunk = vec![0.0; block];
            executor.render(&mut chunk, 1);
            heard.extend(chunk);
        }
        heard
    };
    let whole = render(256, 1);
    let parts = render(128, 2);
    assert_not_silent(&whole, "lag");
    assert_not_silent(&parts, "lag");
    assert_eq!(whole.len(), parts.len());
    for (i, (a, b)) in whole.iter().zip(&parts).enumerate() {
        assert!((a - b).abs() < 1e-3, "lag sample {i}: {a} vs {b}");
    }
}

#[test]
fn time_sliced_noise_runs_on_the_worker_and_a_table_does_not() {
    let reg = registry();
    let mut graph = Graph::new();
    let noise = add(&mut graph, &reg, "noiseCHOP", "noise1");
    let out = add(&mut graph, &reg, AUDIO_OUT, "out1");
    graph.connect(noise, out, 0).unwrap();
    let table = partition_audio_domain(&graph);
    assert!(table.bridge_nodes.contains(&noise));
    assert!(!table.audio_nodes.contains(&noise));
    graph
        .set_param(noise, "timeslice", Value::Bool(true))
        .unwrap();
    let sliced = partition_audio_domain(&graph);
    assert!(sliced.audio_nodes.contains(&noise));
    assert!(!sliced.bridge_nodes.contains(&noise));
    let whole = render_blocks("noiseCHOP", Some(true), 256, 1);
    let parts = render_blocks("noiseCHOP", Some(true), 128, 2);
    assert_not_silent(&whole, "noise");
    assert_not_silent(&parts, "noise");
    for (i, (a, b)) in whole.iter().zip(&parts).enumerate() {
        assert!((a - b).abs() < 1e-4, "noise sample {i}: {a} vs {b}");
    }
}

#[test]
fn a_mono_out_and_a_stereo_out_mix_on_every_channel() {
    let reg = registry();
    let mut graph = Graph::new();
    let mono = add(&mut graph, &reg, "constantCHOP", "const1");
    let stereo = add(&mut graph, &reg, "constantCHOP", "const2");
    let out1 = add(&mut graph, &reg, AUDIO_OUT, "out1");
    let out2 = add(&mut graph, &reg, AUDIO_OUT, "out2");
    graph.set_param(mono, "value0", Value::Float(0.1)).unwrap();
    graph.set_param(stereo, "rows", Value::Int(2)).unwrap();
    graph
        .set_param(stereo, "value0", Value::Float(0.2))
        .unwrap();
    graph
        .set_param(stereo, "value1", Value::Float(0.4))
        .unwrap();
    graph.connect(mono, out1, 0).unwrap();
    graph.connect(stereo, out2, 0).unwrap();
    let part = partition_audio_domain(&graph);
    let widths = |id: NodeId| Some(if id == stereo { 2 } else { 1 });
    let (mut plan, build) = build_audio_plan(
        &graph,
        &part.sinks,
        &part.audio_nodes,
        &part.bridge_nodes,
        &widths,
    )
    .expect("plan");
    assert_eq!(build.channels, 2);
    plan.prepare(48_000.0);
    let mut ex = AudioExecutor::new(Box::new(plan), None);
    let mut out = [0.0f32; 8];
    ex.render(&mut out, 2);
    for frame in out.chunks(2) {
        assert!((frame[0] - 0.3).abs() < 1e-6 && (frame[1] - 0.5).abs() < 1e-6);
    }
}
