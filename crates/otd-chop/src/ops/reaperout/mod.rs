mod protocol;
mod sink;

use otd_core::indexmap::IndexMap;
use otd_core::Param;

pub(crate) use sink::{ReaperFeed, ReaperSinkKernel};

use super::shared::audio_sink;
use super::{mark_rt_audio_sink, spec_animated, ChopSpec, RT_AUDIO_SINK_REAPER};

pub const TYPE_NAME: &str = "reaperoutCHOP";

pub(crate) fn params() -> IndexMap<String, Param> {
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

pub fn spec() -> ChopSpec {
    mark_rt_audio_sink(
        spec_animated(
            TYPE_NAME,
            "Reaper Out",
            &["in"],
            "Sends its input as ReaStream UDP audio (float32) for the Reaper ReaStream plugin.",
            params,
            audio_sink::cook,
        ),
        RT_AUDIO_SINK_REAPER,
    )
}
