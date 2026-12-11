use std::f64::consts::TAU;

use otd_audio::{BLOCK_FRAMES, LinearResampler};

fn convert(from_rate: f64, to_rate: f64, tone_hz: f64, blocks: usize) -> Vec<f32> {
    let mut resampler = LinearResampler::new(from_rate, to_rate, 2);
    let mut out = Vec::new();
    for block in 0..blocks {
        let input: Vec<f32> = (0..BLOCK_FRAMES)
            .flat_map(|i| {
                let t = (block * BLOCK_FRAMES + i) as f64 / from_rate;
                let s = (TAU * tone_hz * t).sin() as f32;
                [s, -s]
            })
            .collect();
        let before = out.len();
        resampler.process(&input, &mut out);
        assert!((out.len() - before) / 2 <= resampler.max_output_frames(BLOCK_FRAMES));
    }
    out
}

fn assert_plays_the_same_tone(from_rate: f64, to_rate: f64) {
    let blocks = 200;
    let out = convert(from_rate, to_rate, 440.0, blocks);
    let frames = out.len() / 2;
    let expected = (blocks * BLOCK_FRAMES) as f64 * to_rate / from_rate;
    assert!((frames as f64 - expected).abs() <= 2.0, "{frames} frames");
    for (i, frame) in out.chunks(2).enumerate() {
        let want = (TAU * 440.0 * i as f64 / to_rate).sin() as f32;
        assert!((frame[0] - want).abs() < 0.01, "frame {i}: {}", frame[0]);
        assert_eq!(frame[1], -frame[0]);
    }
}

#[test]
fn a_project_at_48k_plays_at_pitch_on_a_44k_device() {
    assert_plays_the_same_tone(48_000.0, 44_100.0);
}

#[test]
fn a_project_at_44k_plays_at_pitch_on_a_96k_device() {
    assert_plays_the_same_tone(44_100.0, 96_000.0);
}
