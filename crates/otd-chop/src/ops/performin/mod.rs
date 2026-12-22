use otd_core::indexmap::IndexMap;
use otd_core::Param;

use crate::data::{Channel, ChopData, slice_len};

use super::{spec_animated, ChopCtx, ChopSpec};

pub const TYPE_NAME: &str = "performinCHOP";

pub(crate) fn params() -> IndexMap<String, Param> {
    IndexMap::new()
}

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    let rate = c.rate();
    let n = slice_len(rate, c.time);
    let p = c.io.perform_panel;
    ChopData::new(
        vec![
            Channel::constant("u", p.u, n),
            Channel::constant("v", p.v, n),
            Channel::constant("lbutton", p.lbutton as i32 as f32, n),
            Channel::constant("click", p.click as i32 as f32, n),
            Channel::constant("release", p.release as i32 as f32, n),
            Channel::constant("wheel", p.wheel, n),
            Channel::constant("inside", p.inside as i32 as f32, n),
        ],
        rate,
        true,
    )
}

pub fn spec() -> ChopSpec {
    super::on_frame_clock(spec_animated(
        TYPE_NAME,
        "Perform In",
        &[],
        "Perform panel pointer: u, v, lbutton, click, release, wheel, inside.",
        params,
        cook,
    ))
}
