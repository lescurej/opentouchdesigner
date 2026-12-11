use super::*;

fn pull(op: &str, rate: f64, dt: f64, slices: usize) -> Vec<f32> {
    let mut p = Patch::new();
    p.time.sample_rate = rate;
    let id = p.add(op, "op1");
    p.set(id, "rate", Value::Float(rate));
    if op == "noiseCHOP" {
        p.set(id, "timeslice", Value::Bool(true));
    }
    let mut out = Vec::new();
    p.time.time = dt;
    p.time.abs_time = dt;
    for _ in 0..slices {
        p.time.dt = dt;
        p.cook
            .cook_frame(&p.graph, &[id], &p.time, &mut p.host)
            .unwrap();
        p.host.end_frame();
        out.extend_from_slice(&p.data(id).channels[0].samples);
        p.time.advance(dt);
    }
    out
}

#[test]
fn one_slice_matches_several_slices() {
    let rate = 48_000.0;
    let dt = 128.0 / rate;
    for op in ["audiooscillatorCHOP", "lfoCHOP", "noiseCHOP"] {
        let whole = pull(op, rate, dt * 4.0, 1);
        let parts = pull(op, rate, dt, 4);
        assert_eq!(whole.len(), parts.len(), "{op}");
        for (i, (a, b)) in whole.iter().zip(&parts).enumerate() {
            assert!(
                (a - b).abs() < 1e-4,
                "{op} sample {i}: one slice {a}, four slices {b}"
            );
        }
    }
}

#[test]
fn a_lag_of_a_step_does_not_care_how_the_slice_is_cut() {
    let rate = 48_000.0;
    let dt = 64.0 / rate;
    let run = |slices: usize, dt: f64| {
        let mut p = Patch::new();
        p.time.sample_rate = rate;
        p.time.dt = dt;
        let src = p.add("constantCHOP", "const1");
        p.set(src, "rate", Value::Float(rate));
        p.set(src, "value0", Value::Float(1.0));
        let lag = p.add("lagCHOP", "lag1");
        p.set(lag, "lagup", Value::Float(0.01));
        p.set(lag, "lagdown", Value::Float(0.01));
        p.graph.connect(src, lag, 0).unwrap();
        let mut out = Vec::new();
        for _ in 0..slices {
            p.time.dt = dt;
            p.cook
                .cook_frame(&p.graph, &[lag], &p.time, &mut p.host)
                .unwrap();
            p.host.end_frame();
            out.extend_from_slice(&p.data(lag).channels[0].samples);
            p.time.advance(dt);
        }
        out
    };
    let whole = run(1, dt * 4.0);
    let parts = run(4, dt);
    assert_eq!(whole.len(), parts.len());
    for (i, (a, b)) in whole.iter().zip(&parts).enumerate() {
        assert!((a - b).abs() < 1e-5, "sample {i}: {a} vs {b}");
    }
}

#[test]
fn the_frame_clock_is_the_exception() {
    assert!(ops::cooks_on_audio_worker("audiooscillatorCHOP"));
    assert!(ops::cooks_on_audio_worker("delayCHOP"));
    assert!(ops::cooks_on_audio_worker("audiofileinCHOP"));
    assert!(ops::cooks_on_audio_worker("audiodeviceinCHOP"));
    assert!(!ops::cooks_on_audio_worker("audiospectrumCHOP"));
    assert!(!ops::cooks_on_audio_worker("noiseCHOP"));
    assert!(!ops::cooks_on_audio_worker("resampleCHOP"));
    assert!(!ops::cooks_on_audio_worker("feedbackCHOP"));
    assert!(!ops::cooks_on_audio_worker("audiomovieCHOP"));
    assert!(!ops::cooks_on_audio_worker("midiinCHOP"));
    assert!(!ops::cooks_on_audio_worker("keyboardinCHOP"));
    assert!(!ops::cooks_on_audio_worker("toptochopCHOP"));
    assert!(!ops::cooks_on_audio_worker("waveCHOP"));
    assert!(!ops::cooks_on_audio_worker("patternCHOP"));
}
