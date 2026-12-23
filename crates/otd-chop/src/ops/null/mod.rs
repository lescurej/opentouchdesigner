use crate::data::ChopData;

use super::{spec_audio_worker as chop_spec, ChopCtx, ChopSpec, NULL};
use otd_core::indexmap::IndexMap;
use otd_core::Param;

pub(crate) fn params() -> IndexMap<String, Param> {
    params! {
        "exportmethod" => Param::menu("off", &["off", "datname", "channelname"]).with_label("Export Method"),
        "timeslice" => Param::bool(false).with_label("Time Slice").with_page("Common"),
    }
}

pub const TYPE_NAME: &str = NULL;

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    let input = c.input(0);
    let rename = c.menu("exportmethod") == 2 && input.channels.iter().any(|ch| ch.name.is_empty());
    if !c.b("timeslice") && !rename {
        return input.clone();
    }
    let mut data = input.clone();
    if c.b("timeslice") {
        data.time_sliced = true;
    }
    if rename {
        for (i, ch) in data.channels.iter_mut().enumerate() {
            if ch.name.is_empty() {
                ch.name = format!("chan{}", i + 1);
            }
        }
    }
    data
}

pub fn spec() -> ChopSpec {
    chop_spec(
        TYPE_NAME,
        "Null",
        &["in"],
        "Pass-through. A stable name to export from.",
        params,
        cook,
    )
}
