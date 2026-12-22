use super::*;

fn wait_clip(io: &mut Io, path: &str, file: &str) {
    for _ in 0..100 {
        io.prepare_audio_file(path, file, 48_000.0);
        if io.audio_clip(path).is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn wait_error(io: &mut Io, path: &str, file: &str) {
    for _ in 0..100 {
        io.prepare_audio_file(path, file, 48_000.0);
        if io.audio_clip_error(path).is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn a_prepared_audio_file_is_kept_after_the_file_disappears() {
    let dir = std::env::temp_dir().join(format!("otd-clip-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("tone.wav");
    crate::wav::write_file(&path, 48_000.0, 1, &[0.25, -0.25, 0.5, -0.5]).unwrap();
    let file = path.to_str().unwrap();
    let mut io = Io::new();
    wait_clip(&mut io, "file1", file);
    assert!(io.audio_clip("file1").is_some());
    std::fs::remove_file(&path).unwrap();
    io.prepare_audio_file("file1", file, 48_000.0);
    assert!(io.audio_clip("file1").is_some());
    assert!(io.audio_clip_error("file1").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_missing_audio_file_is_not_reloaded_on_every_prepare() {
    let mut io = Io::new();
    let file = "definitely-missing-otd-clip.wav";
    wait_error(&mut io, "node1", file);
    let first = io.audio_clip_errors.get("node1").cloned();
    assert!(first.is_some());
    io.prepare_audio_file("node1", file, 48_000.0);
    assert_eq!(io.audio_clip_errors.get("node1"), first.as_ref());
}

#[test]
fn a_failed_audio_file_is_retried_after_a_second() {
    let dir = std::env::temp_dir().join(format!("otd-retry-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("late.wav");
    let file = path.to_str().unwrap();
    let mut io = Io::new();
    wait_error(&mut io, "node1", file);
    assert!(io.audio_clip("node1").is_none());
    crate::wav::write_file(&path, 48_000.0, 1, &[0.5, -0.5]).unwrap();
    io.prepare_audio_file("node1", file, 48_000.0);
    assert!(io.audio_clip("node1").is_none());
    std::thread::sleep(std::time::Duration::from_millis(1_100));
    wait_clip(&mut io, "node1", file);
    assert!(io.audio_clip("node1").is_some());
    io.forget_audio_files_except(&std::collections::HashSet::new());
    assert!(io.audio_clip("node1").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ring_depth_defaults_to_two_buffers_and_stays_in_range() {
    assert_eq!(clamp_audio_ring_buffers(0), AUDIO_RING_DEFAULT);
    assert_eq!(clamp_audio_ring_buffers(1), AUDIO_RING_MIN);
    assert_eq!(clamp_audio_ring_buffers(4), 4);
    assert_eq!(clamp_audio_ring_buffers(5_000), AUDIO_RING_MAX);
}

#[test]
fn audio_device_menu_lists_host_devices_and_keeps_stale_selection() {
    let items = audio_device_menu_items(AudioDeviceList::Output, "Old Speakers");
    assert!(items.iter().all(|item| !item.value.is_empty()));
    assert!(items.iter().any(|item| item.value == "Old Speakers"));
    let names = audio_output_devices();
    if let Some(first) = names.first() {
        assert_eq!(
            items.first().map(|item| item.value.as_str()),
            Some(first.as_str())
        );
    }
}
