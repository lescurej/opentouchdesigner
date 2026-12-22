mod cook;
pub(crate) use cook::DmxOut;

pub const TYPE_NAME: &str = "dmxoutCHOP";

use super::{spec_animated, ChopSpec};

pub fn spec() -> ChopSpec {
    super::on_frame_clock(    spec_animated(
        TYPE_NAME,
        "DMX Out",
        &["in"],
        "Sends its channels as DMX over Art-Net or sACN.",
        cook::params,
        cook::cook,
    ))
}
