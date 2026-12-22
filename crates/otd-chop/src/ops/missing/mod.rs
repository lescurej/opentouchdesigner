use crate::data::ChopData;

use super::helpers::params_missing;
use super::{ChopCtx, ChopSpec};

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    c.input(0).clone()
}

pub const TYPE_NAME: &str = otd_core::MISSING_CHOP;

pub fn spec() -> ChopSpec {
    super::spec(
        TYPE_NAME,
        "Missing",
        &["in"],
        "Placeholder for an unknown or removed CHOP.",
        params_missing,
        cook,
    )
}
