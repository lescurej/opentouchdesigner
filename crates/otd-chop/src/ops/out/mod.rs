use otd_core::indexmap::IndexMap;
use otd_core::{Connector, Param};

use super::{cook_null, ChopSpec};

pub const TYPE_NAME: &str = "outCHOP";

pub(crate) fn params() -> IndexMap<String, Param> {
    params! {
        "label" => Param::str("").with_label("Label"),
        "timeslice" => Param::bool(false).with_label("Time Slice").with_page("Common"),
    }
}

pub fn spec() -> ChopSpec {
    super::connector_spec(
        TYPE_NAME,
        "Out",
        &["in"],
        "This component's channel output.",
        Connector::Out,
        params,
        cook_null,
    )
}
