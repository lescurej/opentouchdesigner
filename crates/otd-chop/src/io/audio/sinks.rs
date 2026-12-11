use super::super::*;
use crate::ops::ChopCtx;

pub(crate) fn params_audio_out() -> IndexMap<String, Param> {
    let mut m = IndexMap::new();
    m.insert(
        "device".into(),
        Param::select("", &[])
            .with_label("Device")
            .with_audio_output_devices(),
    );
    m.insert(
        "volume".into(),
        Param::float(1.0).with_label("Volume").with_range(0.0, 2.0),
    );
    m.insert("active".into(), Param::bool(true).with_label("Active"));
    m
}

pub(crate) fn params_reaper_out() -> IndexMap<String, Param> {
    let mut m = IndexMap::new();
    m.insert("active".into(), Param::bool(true).with_label("Active"));
    m.insert(
        "netaddress".into(),
        Param::str("127.0.0.1").with_label("Network Address"),
    );
    m.insert(
        "identifier".into(),
        Param::str("default").with_label("Identifier"),
    );
    m
}

pub(crate) fn cook_audio_sink(c: &mut ChopCtx) -> ChopData {
    let input = c.input(0).clone();
    if input.num_channels() == 0 {
        c.io.clear_note(c.path);
    } else if !c.io.rt_audio_armed() {
        c.io.note(c.path, "the audio worker is not running: nothing is sent");
    }
    input
}
