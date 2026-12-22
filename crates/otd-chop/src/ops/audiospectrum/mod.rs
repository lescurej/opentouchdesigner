mod cook;

pub const TYPE_NAME: &str = "audiospectrumCHOP";

use super::{spec_animated, ChopSpec};

pub fn spec() -> ChopSpec {
    super::on_frame_clock(    spec_animated(
        TYPE_NAME,
        "Audio Spectrum",
        &["in"],
        "FFT magnitude (amplitude) and phase (degrees); linear frequency in hertz via sample index.",
        cook::params,
        cook::cook,
    ))
}
