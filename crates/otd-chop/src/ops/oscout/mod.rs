mod cook;
pub(crate) use cook::OscOut;

pub const TYPE_NAME: &str = "oscoutCHOP";

use super::{spec_animated, ChopSpec};

pub fn spec() -> ChopSpec {
    super::on_frame_clock(    spec_animated(
        TYPE_NAME,
        "OSC Out",
        &["in"],
        "Sends each channel as an OSC message to the network address and port.",
        cook::params,
        cook::cook,
    ))
}
