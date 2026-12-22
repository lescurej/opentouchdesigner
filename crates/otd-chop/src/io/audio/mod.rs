pub const AUDIO_RING_MIN: u32 = 2;
pub const AUDIO_RING_MAX: u32 = 16;
pub const AUDIO_RING_DEFAULT: u32 = 2;

pub fn clamp_audio_ring_buffers(n: u32) -> u32 {
    if n == 0 {
        AUDIO_RING_DEFAULT
    } else {
        n.clamp(AUDIO_RING_MIN, AUDIO_RING_MAX)
    }
}
