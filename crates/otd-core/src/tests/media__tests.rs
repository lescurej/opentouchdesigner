use super::*;
use crate::Graph;

#[test]
fn default_movie_file_resolves_from_shipped_media_dir() {
    let graph = Graph::new();
    let path = resolve_media_path(&graph, "");
    assert!(
        path.is_file(),
        "expected {} on disk, got {}",
        MOVIE_IN_DEFAULT_FILE,
        path.display()
    );
    assert_eq!(
        path.file_name().and_then(|n| n.to_str()),
        Some(MOVIE_IN_DEFAULT_FILE)
    );
}

#[test]
fn bundled_default_image_is_a_png() {
    let bytes = bundled_default_image();
    assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G']));
}

#[test]
fn missing_custom_file_is_reported_and_the_builtin_default_is_not() {
    let graph = Graph::new();
    assert!(missing_media_message(&graph, "apple.png").is_none());
    let message = missing_media_message(&graph, "no-such-clip.mp4").unwrap();
    assert!(message.contains("no-such-clip.mp4"));
}

#[test]
fn project_relative_path_wins_over_bundled_default() {
    let dir = std::env::temp_dir().join(format!("otd-media-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let clip = dir.join("mine.png");
    std::fs::write(&clip, b"fake").unwrap();
    let mut graph = Graph::new();
    graph.set_base_dir(Some(dir.clone()));
    let path = resolve_media_path(&graph, "mine.png");
    assert_eq!(path, clip);
    let _ = std::fs::remove_dir_all(&dir);
}
