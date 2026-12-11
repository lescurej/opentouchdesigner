use super::*;

fn tone() -> MovieTransport {
    MovieTransport::from_pcm(Arc::new(MoviePcm::new(
        48_000.0,
        1,
        (0..48_000).map(|i| (i as f32).sin()).collect(),
    )))
}

fn frame() -> CookContext {
    CookContext {
        dt: 0.01,
        ..Default::default()
    }
}

#[test]
fn a_slice_carries_one_channel_per_soundtrack_channel() {
    let mut t = MovieTransport::from_pcm(Arc::new(MoviePcm::new(48_000.0, 2, vec![0.25, -0.5])));
    t.sync(0.0, 1.0, false, 1.0);
    let slice = t.slice(&frame());
    assert_eq!(slice.names(), ["left", "right"]);
    assert!((slice.channels[0].samples[0] - 0.25).abs() < 1e-5);
    assert!((slice.channels[1].samples[0] + 0.5).abs() < 1e-5);
}

#[test]
fn steady_playback_does_not_reseek_every_frame() {
    let mut t = tone();
    t.sync(0.0, 1.0, true, 1.0);
    t.slice(&frame());
    let pos = t.pos;
    assert!((pos - 480.0).abs() < 1.0, "a slice walks the file, pos={pos}");
    t.sync(0.016, 1.0, true, 1.0);
    assert!(
        (t.pos - pos).abs() < 1.0,
        "a frame step must not snap the read head, pos {}",
        t.pos
    );
    assert!(t.playing);
}

#[test]
fn a_held_playhead_stops_the_read_head_once() {
    let mut t = tone();
    t.sync(1.0, 1.0, true, 1.0);
    let at = t.pos;
    t.sync(1.0, 1.0, true, 1.0);
    t.sync(1.0, 1.0, true, 1.0);
    assert!((t.pos - at).abs() < 1.0);
    assert!(!t.playing, "cue hold must not keep advancing");
}

#[test]
fn a_real_seek_moves_the_read_head() {
    let mut t = tone();
    t.sync(0.0, 1.0, true, 1.0);
    t.slice(&frame());
    t.sync(0.5, 1.0, true, 1.0);
    assert!(
        (t.pos - 0.5 * 48_000.0).abs() < 2.0,
        "cue jump seeks, pos {}",
        t.pos
    );
}
