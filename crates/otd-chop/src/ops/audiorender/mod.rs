use otd_core::indexmap::IndexMap;
use otd_core::Param;

use crate::data::ChopData;

use super::{ChopCtx, ChopSpec};

pub(crate) fn params() -> IndexMap<String, Param> {
    params! {
        "outputformat" => Param::menu("stereo", &["stereo", "quad", "surround"]).with_label("Output Format"),
        "listenerobject" => Param::str("").with_label("Listener Object").as_path_ref(),
        "source0object" => Param::str("").with_label("Source 0 Object").as_path_ref(),
        "timeslice" => Param::bool(true).with_label("Time Slice"),
    }
}

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    c.input(0).clone()
}

pub const TYPE_NAME: &str = "audiorenderCHOP";

pub fn spec() -> ChopSpec {
    super::spec_animated(
        TYPE_NAME,
        "Audio Render",
        &["in"],
        "Pass-through stand-in for TouchDesigner Audio Render. Spatialisation is not applied.",
        params,
        cook,
    )
}
