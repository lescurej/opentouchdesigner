mod cook;
pub(crate) use cook::MidiOut;

pub const TYPE_NAME: &str = "midioutCHOP";

use super::{spec_animated, ChopSpec};

pub fn spec() -> ChopSpec {
    super::on_frame_clock(    spec_animated(
        TYPE_NAME,
        "MIDI Out",
        &["in"],
        "Sends `nNN` channels as notes and `ccNN` channels as controls.",
        cook::params,
        cook::cook,
    ))
}
