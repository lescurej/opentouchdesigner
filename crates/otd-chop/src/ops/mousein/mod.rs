use otd_core::indexmap::IndexMap;
use otd_core::Param;

use crate::data::{Channel, ChopData, slice_len};

use super::{spec_animated, ChopCtx, ChopSpec};

pub const TYPE_NAME: &str = "mouseinCHOP";

pub(crate) fn params() -> IndexMap<String, Param> {
    IndexMap::new()
}

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    let rate = c.rate();
    let n = slice_len(rate, c.time);
    let s = c.io.input.clone();
    ChopData::new(
        vec![
            Channel::constant("tx", s.mouse[0], n),
            Channel::constant("ty", s.mouse[1], n),
            Channel::constant("button1", s.buttons[0] as i32 as f32, n),
            Channel::constant("button2", s.buttons[1] as i32 as f32, n),
            Channel::constant("button3", s.buttons[2] as i32 as f32, n),
            Channel::constant("wheel", s.wheel, n),
        ],
        rate,
        true,
    )
}

pub fn spec() -> ChopSpec {
    super::on_frame_clock(spec_animated(
        TYPE_NAME,
        "Mouse In",
        &[],
        "Cursor position and buttons.",
        params,
        cook,
    ))
}
