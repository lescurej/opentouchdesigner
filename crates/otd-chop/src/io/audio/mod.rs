//! Device audio I/O: in, file, spectrum, and the sinks the audio worker drives.

mod file;
mod file_out;
mod in_device;
mod movie;
mod sinks;
mod spectrum;
mod stream;

pub(crate) use file::{AudioClip, cook_audio_file, params_audio_file, prepare_audio_file};
pub(crate) use file_out::{AudioFileRec, cook_audio_file_out, params_audio_file_out};
pub(crate) use in_device::{cook_audio_in, params_audio_in};
pub use movie::AUDIO_MOVIE;
pub(crate) use sinks::{cook_audio_sink, params_audio_out, params_reaper_out};
pub(crate) use spectrum::{cook_spectrum, params_spectrum};

pub use stream::{AUDIO_RING_DEFAULT, AUDIO_RING_MAX, AUDIO_RING_MIN, clamp_audio_ring_buffers};
#[cfg(test)]
pub(crate) use stream::{device_rate, rate_in_spans, rate_mismatch_note};
