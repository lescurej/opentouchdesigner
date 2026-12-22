mod device;

pub const TYPE_NAME: &str = "audiodeviceinCHOP";

use super::{spec_animated, ChopSpec};

pub fn spec() -> ChopSpec {
    spec_animated(
        TYPE_NAME,
        "Audio Device In",
        &[],
        "Samples from an audio input. Every selected channel is its own output.",
        device::params,
        device::cook,
    )
}
