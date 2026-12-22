mod cook;
pub(crate) use cook::AudioFileRec;

pub const TYPE_NAME: &str = "audiofileoutCHOP";

use super::{spec_animated, ChopSpec};

pub fn spec() -> ChopSpec {
    super::on_frame_clock(    spec_animated(
        TYPE_NAME,
        "Audio File Out",
        &["in"],
        "Records its input to a WAV file while Record is on. Passes the audio through.",
        cook::params,
        cook::cook,
    ))
}
