use otd_core::indexmap::IndexMap;
use otd_core::{Connector, Param};

use crate::data::ChopData;

use super::{ChopCtx, ChopSpec};

pub const TYPE_NAME: &str = "inCHOP";

pub(crate) fn params() -> IndexMap<String, Param> {
    params! {
        "label" => Param::str("").with_label("Label"),
        "channames" => Param::str("*").with_label("Channel Names"),
        "timeslice" => Param::bool(false).with_label("Time Slice").with_page("Common"),
    }
}

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    let input = c.input(0);
    let names = c.s("channames");
    let filter = !names.trim().is_empty() && names.trim() != "*";
    if !filter && !c.b("timeslice") {
        return input.clone();
    }
    let mut data = input.clone();
    if filter {
        data.channels
            .retain(|ch| otd_core::pattern_matches_channel(&names, &ch.name));
    }
    if c.b("timeslice") {
        data.time_sliced = true;
    }
    data
}

pub fn spec() -> ChopSpec {
    super::connector_spec(
        TYPE_NAME,
        "In",
        &[],
        "A channel input on this component's node.",
        Connector::In,
        params,
        cook,
    )
}
