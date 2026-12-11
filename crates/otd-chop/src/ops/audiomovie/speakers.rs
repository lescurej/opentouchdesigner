/// ffmpeg / WAV order: left, right, center, LFE, back left, back right,
/// side left, side right.
pub(crate) fn channel_names(n: usize) -> Vec<String> {
    const NAMED: [&str; 8] = [
        "left",
        "right",
        "center",
        "lfe",
        "backleft",
        "backright",
        "sideleft",
        "sideright",
    ];
    match n {
        1 => vec!["chan1".into()],
        2 => vec!["left".into(), "right".into()],
        6 | 8 => NAMED[..n].iter().map(|s| (*s).to_string()).collect(),
        _ => (1..=n).map(|i| format!("chan{i}")).collect(),
    }
}
