mod advance;
mod ffmpeg;
mod open;
mod playback;
mod reader;
#[cfg(test)]
mod test_util;

pub(crate) use ffmpeg::spawn_ffmpeg;
pub(crate) use reader::{FIRST_FRAME_GRACE, QUEUE_DEPTH, Reader, SEEK_AHEAD_LIMIT};
pub use reader::{MovieDecodeBackend, Source};

#[cfg(test)]
pub(crate) use test_util::{test_source, test_source_with_reader};
