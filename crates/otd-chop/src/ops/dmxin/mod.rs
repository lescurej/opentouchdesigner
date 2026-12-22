mod cook;
pub(crate) use cook::DmxIn;

pub const TYPE_NAME: &str = "dmxinCHOP";

use super::{spec_animated, ChopSpec};

pub fn spec() -> ChopSpec {
    super::on_frame_clock(    spec_animated(
        TYPE_NAME,
        "DMX In",
        &[],
        "Incoming DMX over Art-Net or sACN, one channel per slot.",
        cook::params,
        cook::cook,
    ))
}
