mod cook;
pub(crate) use cook::MidiIn;

pub const TYPE_NAME: &str = "midiinCHOP";

use super::{spec_animated, ChopSpec};

pub fn spec() -> ChopSpec {
    super::on_frame_clock(    spec_animated(
        TYPE_NAME,
        "MIDI In",
        &[],
        "Notes, velocity, pitch bend and the controls you have moved.",
        cook::params,
        cook::cook,
    ))
}
