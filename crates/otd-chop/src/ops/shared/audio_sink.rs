use crate::data::ChopData;
use crate::ops::ChopCtx;

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    let input = c.input(0).clone();
    if input.num_channels() == 0 {
        c.io.clear_note(c.path);
    } else if !c.io.rt_audio_armed() {
        c.io.note(c.path, "the audio worker is not running: nothing is sent");
    }
    input
}
