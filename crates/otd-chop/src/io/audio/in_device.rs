use super::super::*;
use crate::ops::ChopCtx;

use super::stream::{input_stream_config, rate_mismatch_note};

pub(crate) struct AudioIn {
    _stream: cpal::Stream,
    consumer: rtrb::Consumer<f32>,
    wanted_rate: f64,
    sample_rate: f64,
    channels: usize,
    device: String,
}

const INPUT_RING_FRAMES: usize = 8192;

impl AudioIn {
    fn open(requested: &str, want_rate: f64) -> Result<AudioIn, String> {
        let host = cpal::default_host();
        let first = requested.trim().is_empty().then(|| {
            super::super::audio_input_devices()
                .into_iter()
                .next()
                .unwrap_or_default()
        });
        let requested = first.as_deref().unwrap_or(requested);
        let device = if requested.is_empty() {
            host.default_input_device()
                .ok_or("no default audio input device")?
        } else {
            host.input_devices()
                .map_err(|e| e.to_string())?
                .find(|d| device_name(d).map(|n| n == requested).unwrap_or(false))
                .ok_or_else(|| format!("no audio input device called `{requested}`"))?
        };
        let name = device_name(&device).unwrap_or_else(|| "?".to_string());
        let config = input_stream_config(&device, want_rate.round() as u32)
            .map_err(|e| format!("{name}: {e}"))?;
        let sample_rate = config.sample_rate() as f64;
        let channels = config.channels().max(1) as usize;
        let (mut producer, consumer) =
            rtrb::RingBuffer::<f32>::new(INPUT_RING_FRAMES * channels + channels);
        let stream = device
            .build_input_stream(
                config.config(),
                move |data: &[f32], _: &cpal::InputCallbackInfo| {
                    let mut rest = data;
                    while !rest.is_empty() {
                        let (written, leftover) = producer.push_partial_slice(rest);
                        if written.is_empty() {
                            break;
                        }
                        rest = leftover;
                    }
                },
                move |err| log::warn!("audio input error: {err}"),
                None,
            )
            .map_err(|e| format!("{name}: {e}"))?;
        stream.play().map_err(|e| format!("{name}: {e}"))?;

        Ok(AudioIn {
            _stream: stream,
            consumer,
            wanted_rate: want_rate,
            sample_rate,
            channels,
            device: name,
        })
    }

    fn take(&mut self, frames: usize) -> Vec<f32> {
        pull_interleaved(&mut self.consumer, frames, self.channels.max(1))
    }
}

fn pull_interleaved(
    consumer: &mut rtrb::Consumer<f32>,
    frames: usize,
    channels: usize,
) -> Vec<f32> {
    let channels = channels.max(1);
    let want = frames * channels;
    let keep = want.saturating_mul(2);
    let queued = consumer.slots();
    if queued > keep {
        let mut drop = queued - keep;
        drop -= drop % channels;
        if drop > 0
            && let Ok(chunk) = consumer.read_chunk(drop)
        {
            chunk.commit_all();
        }
    }
    let mut out = vec![0.0; want];
    let got = {
        let (filled, _) = consumer.pop_partial_slice(&mut out);
        filled.len()
    };
    if got < want {
        let pad = if got == 0 { 0.0 } else { out[got - 1] };
        out[got..].fill(pad);
    }
    out
}

pub(crate) fn params_audio_in() -> IndexMap<String, Param> {
    let mut m = IndexMap::new();
    m.insert(
        "device".into(),
        Param::select("", &[])
            .with_label("Device")
            .with_audio_input_devices(),
    );
    m.insert(
        "volume".into(),
        Param::float(1.0).with_label("Volume").with_range(0.0, 8.0),
    );
    m
}

pub(crate) fn cook_audio_in(c: &mut ChopCtx) -> ChopData {
    let requested = c
        .node
        .param("device")
        .map(|p| p.eval(c.eval).as_str())
        .unwrap_or_default();
    let volume = c
        .node
        .param("volume")
        .map(|p| p.eval(c.eval).as_f32())
        .unwrap_or(1.0);
    let path = c.path.to_string();
    let want_rate = otd_core::canonical_project_sample_rate(c.time.sample_rate);

    let needs_open = match c.state.slot_mut::<AudioIn>() {
        Some(a) => {
            let wrong_device = !requested.trim().is_empty() && a.device != requested;
            let wrong_rate = (a.wanted_rate - want_rate).abs() > 1.0;
            wrong_device || wrong_rate
        }
        None => true,
    };
    if needs_open {
        match AudioIn::open(&requested, want_rate) {
            Ok(a) => {
                let opened = a.sample_rate;
                c.state.insert_slot(a);
                match rate_mismatch_note(want_rate, opened) {
                    Some(note) => c.io.note(&path, note),
                    None => c.io.clear_note(&path),
                }
            }
            Err(e) => {
                c.io.note(&path, e);
                c.state.clear_slot();
            }
        }
    }

    let Some(audio) = c.state.slot_mut::<AudioIn>() else {
        let rate = c.rate();
        let n = slice_len(rate, c.time);
        return ChopData::new(vec![Channel::constant("chan1", 0.0, n)], rate, true);
    };
    let rate = audio.sample_rate;
    let channels = audio.channels.max(1);
    let n = slice_len(rate, c.time);
    let interleaved = audio.take(n);
    let cooked = (0..channels)
        .map(|channel| {
            let samples = (0..n)
                .map(|frame| interleaved[frame * channels + channel] * volume)
                .collect();
            Channel::new(format!("chan{}", channel + 1), samples)
        })
        .collect();
    ChopData::new(cooked, rate, true)
}

#[cfg(test)]
mod tests {
    use super::pull_interleaved;

    #[test]
    fn a_late_reader_drops_old_frames_down_to_two_blocks() {
        let channels = 2;
        let (mut producer, mut consumer) = rtrb::RingBuffer::<f32>::new(80);
        let samples: Vec<f32> = (0..40).map(|i| i as f32).collect();
        producer.push_entire_slice(&samples).unwrap();
        let got = pull_interleaved(&mut consumer, 4, channels);
        assert_eq!(got.len(), 8);
        assert_eq!(&got[..4], &[24.0, 25.0, 26.0, 27.0]);
        assert_eq!(consumer.slots(), 8);
    }
}
