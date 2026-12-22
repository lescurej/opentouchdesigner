mod cook;
pub(crate) use cook::{AudioClip, prepare_audio_file};

pub const TYPE_NAME: &str = "audiofileinCHOP";

use super::{spec_animated, ChopSpec};

pub fn spec() -> ChopSpec {
    spec_animated(
        TYPE_NAME,
        "Audio File In",
        &[],
        "Plays an audio file, following the timeline.",
        cook::params,
        cook::cook,
    )
}
