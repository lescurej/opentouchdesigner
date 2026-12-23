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
    c.input(0).clone()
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
