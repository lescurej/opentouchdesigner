use otd_core::indexmap::IndexMap;
use otd_core::Param;

use super::shared::audio_sink;
use super::{mark_rt_audio_sink, spec_animated, ChopSpec, RT_AUDIO_SINK_DEVICE};

pub const TYPE_NAME: &str = "audiodeviceoutCHOP";

pub(crate) fn params() -> IndexMap<String, Param> {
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

pub fn spec() -> ChopSpec {
    mark_rt_audio_sink(
        spec_animated(
            TYPE_NAME,
            "Audio Device Out",
            &["in"],
            "Plays its input on an audio output; each CHOP channel maps to the matching device channel.",
            params,
            audio_sink::cook,
        ),
        RT_AUDIO_SINK_DEVICE,
    )
}
