use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::BufferSize;

use otd_core::indexmap::IndexMap;
use otd_core::Param;

use crate::data::{Channel, ChopData, slice_len};
use crate::ops::ChopCtx;

const DRIVERS: &[&str] = &["default", "asio", "datapath", "blackmagic", "aja"];
const FORMATS: &[&str] = &["mono", "stereo", "multichannel"];
const INPUT_TOGGLES: &[(&str, &str, &str)] = &[
    ("frontleft", "Front Left", "Input 1"),
    ("frontright", "Front Right", "Input 1"),
    ("frontcenter", "Front Center", "Input 1"),
    ("lowfrequency", "Low Frequency", "Input 1"),
    ("backleft", "Back Left", "Input 1"),
    ("backright", "Back Right", "Input 1"),
    ("frontleftcenter", "Front Left of Center", "Input 1"),
    ("frontrightcenter", "Front Right of Center", "Input 1"),
    ("backcenter", "Back Center", "Input 1"),
    ("sideleft", "Side Left", "Input 2"),
    ("sideright", "Side Right", "Input 2"),
    ("topcenter", "Top Center", "Input 2"),
    ("topfrontleft", "Top Front Left", "Input 2"),
    ("topfrontcenter", "Top Front Center", "Input 2"),
    ("topfrontright", "Top Front Right", "Input 2"),
    ("topbackleft", "Top Back Left", "Input 2"),
    ("topbackcenter", "Top Back Center", "Input 2"),
    ("topbackright", "Top Back Right", "Input 2"),
];

pub(crate) fn device_name(device: &cpal::Device) -> Option<String> {
    device.description().ok().map(|d| d.name().to_string())
}

/// Rate to open at. The project rate when the device lists it, otherwise
/// 48 kHz, otherwise the top of the device's range.
pub(crate) fn device_rate(min: u32, max: u32, want: u32) -> u32 {
    if min <= max && (min..=max).contains(&want) {
        want
    } else if min <= max && (min..=max).contains(&48_000) {
        48_000
    } else {
        max
    }
}

/// CoreAudio reports one config per discrete rate, and 44.1 kHz is first.
/// Opening that config is what moves the system clock to 44.1 kHz. Pick the
/// span that contains `want` instead of the first one with the right channels.
pub(crate) fn rate_in_spans(spans: &[(u32, u32)], want: u32) -> u32 {
    let contains = |span: &(u32, u32), rate: u32| span.0 <= rate && rate <= span.1;
    if let Some(span) = spans.iter().find(|span| contains(span, want)) {
        return device_rate(span.0, span.1, want);
    }
    if let Some(span) = spans.iter().find(|span| contains(span, 48_000)) {
        return device_rate(span.0, span.1, 48_000);
    }
    spans
        .iter()
        .max_by_key(|span| span.1)
        .map(|span| device_rate(span.0, span.1, want))
        .unwrap_or(want)
}

pub(super) fn open_rate(ranges: &[&cpal::SupportedStreamConfigRange], want: u32) -> u32 {
    let spans: Vec<(u32, u32)> = ranges
        .iter()
        .map(|range| (range.min_sample_rate(), range.max_sample_rate()))
        .collect();
    rate_in_spans(&spans, want)
}

pub(crate) fn rate_mismatch_note(wanted: f64, actual: f64) -> Option<String> {
    if (wanted - actual).abs() < 1.0 {
        None
    } else {
        Some(format!(
            "opened at {actual:.0} Hz — {wanted:.0} Hz is outside this device's range"
        ))
    }
}

fn channel_attempt_order(mut counts: Vec<u16>, want: usize) -> Vec<u16> {
    counts.sort_unstable();
    counts.dedup();
    let Some(widest) = counts.last().copied() else {
        return Vec::new();
    };
    let target = if want == usize::MAX {
        widest
    } else {
        counts
            .iter()
            .copied()
            .find(|count| *count as usize >= want)
            .unwrap_or(widest)
    };
    let mut order = vec![target];
    for count in counts.into_iter().rev() {
        if !order.contains(&count) {
            order.push(count);
        }
    }
    order
}

fn wanted_input_channels(spec: &str) -> usize {
    let spec = spec.trim();
    if spec.is_empty() || spec == "*" {
        return usize::MAX;
    }
    let mut max_n = 0usize;
    for token in spec.split(|c: char| c.is_whitespace() || c == ',') {
        if token.is_empty() {
            continue;
        }
        let mut parts = token.split('-');
        let Some(start) = parts.next().and_then(|s| s.parse::<usize>().ok()) else {
            continue;
        };
        let end = parts
            .next()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(start);
        max_n = max_n.max(start.max(end));
    }
    if max_n == 0 { usize::MAX } else { max_n }
}

pub(crate) struct AudioIn {
    _stream: cpal::Stream,
    consumer: rtrb::Consumer<f32>,
    written: Arc<AtomicU64>,
    requested: String,
    wanted_rate: f64,
    capture: usize,
    sample_rate: f64,
    channels: usize,
    warning: Option<String>,
    read: u64,
    recovers: u64,
    queued: usize,
    held: Vec<f32>,
}

const INPUT_RING_FRAMES: usize = 8192;

impl AudioIn {
    fn open(
        requested: &str,
        want_rate: f64,
        capture: usize,
        error_if_missing: bool,
    ) -> Result<AudioIn, String> {
        let host = cpal::default_host();
        let requested_key = requested.trim().to_string();
        let requested = if requested_key.is_empty() {
            crate::io::audio_input_devices()
                .into_iter()
                .next()
                .unwrap_or_default()
        } else {
            requested_key.clone()
        };
        let (device, warning) = if requested.is_empty() {
            (
                host.default_input_device()
                    .ok_or("no default audio input device")?,
                None,
            )
        } else {
            match host
                .input_devices()
                .map_err(|e| e.to_string())?
                .find(|d| device_name(d).map(|n| n == requested).unwrap_or(false))
            {
                Some(device) => (device, None),
                None if error_if_missing => {
                    return Err(format!("no audio input device called `{requested}`"));
                }
                None => {
                    let device = host
                        .default_input_device()
                        .ok_or_else(|| format!("no audio input device called `{requested}`"))?;
                    let fallback = device_name(&device).unwrap_or_else(|| "default".into());
                    (
                        device,
                        Some(format!(
                            "no audio input device called `{requested}`, using {fallback}"
                        )),
                    )
                }
            }
        };
        let name = device_name(&device).unwrap_or_else(|| "?".to_string());
        let ranges: Vec<_> = device
            .supported_input_configs()
            .map_err(|e| format!("{name}: {e}"))?
            .filter(|range| range.sample_format() == cpal::SampleFormat::F32)
            .collect();
        let counts: Vec<u16> = ranges.iter().map(|range| range.channels()).collect();
        let mut attempts = channel_attempt_order(counts, capture);
        if attempts.is_empty() {
            let supported = device
                .default_input_config()
                .map_err(|e| format!("{name}: {e}"))?;
            attempts.push(supported.channels());
        }
        let want_rate_u = want_rate.round() as u32;
        let mut last_err = format!("{name}: could not open the input");
        for count in attempts {
            let pool: Vec<_> = ranges.iter().filter(|range| range.channels() == count).collect();
            let Some(range) = (if pool.is_empty() {
                device.default_input_config().ok()
            } else {
                let rate = open_rate(&pool, want_rate_u);
                pool.iter()
                    .find(|range| range.min_sample_rate() <= rate && rate <= range.max_sample_rate())
                    .map(|range| range.with_sample_rate(rate))
            }) else {
                continue;
            };
            let sample_rate = range.sample_rate() as f64;
            let channels = range.channels().max(1) as usize;
            let mut config = range.config();
            config.buffer_size = BufferSize::Default;
            match start_input(&device, config, &name, channels, sample_rate) {
                Ok((stream, consumer, written)) => {
                    return Ok(AudioIn {
                        _stream: stream,
                        consumer,
                        written,
                        requested: requested_key,
                        wanted_rate: want_rate,
                        capture,
                        sample_rate,
                        channels,
                        warning,
                        read: 0,
                        recovers: 0,
                        queued: 0,
                        held: Vec::new(),
                    });
                }
                Err(err) => last_err = err,
            }
        }
        Err(last_err)
    }

    fn take(&mut self, frames: usize, keep_frames: usize) -> Vec<f32> {
        let pulled = pull_interleaved(
            &mut self.consumer,
            frames,
            self.channels.max(1),
            keep_frames,
        );
        self.queued = pulled.queued;
        if pulled.dropped {
            self.recovers += 1;
        }
        if pulled.samples.is_empty() {
            return self.held.clone();
        }
        self.read += pulled.samples.len() as u64;
        self.held.clone_from(&pulled.samples);
        pulled.samples
    }

    fn info(&self) -> Vec<(String, f32)> {
        vec![
            ("queue_speed".into(), self.sample_rate as f32),
            ("queue_read_pos".into(), self.read as f32),
            (
                "queue_write_pos".into(),
                self.written.load(Ordering::Relaxed) as f32,
            ),
            ("queue_length".into(), self.queued as f32),
            ("queue_recovers".into(), self.recovers as f32),
        ]
    }
}

fn start_input(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    name: &str,
    channels: usize,
    rate: f64,
) -> Result<(cpal::Stream, rtrb::Consumer<f32>, Arc<AtomicU64>), String> {
    let ring = ring_frames(rate);
    let (mut producer, consumer) = rtrb::RingBuffer::<f32>::new(ring * channels + channels);
    let written = Arc::new(AtomicU64::new(0));
    let written_cb = Arc::clone(&written);
    let stream = device
        .build_input_stream(
            config,
            move |data: &[f32], _: &cpal::InputCallbackInfo| {
                let n = push_aligned(&mut producer, data, channels);
                if n > 0 {
                    written_cb.fetch_add(n as u64, Ordering::Relaxed);
                }
            },
            move |err| log::warn!("audio input error: {err}"),
            None,
        )
        .map_err(|e| format!("{name}: {e}"))?;
    stream.play().map_err(|e| format!("{name}: {e}"))?;
    Ok((stream, consumer, written))
}

fn ring_frames(rate: f64) -> usize {
    let frames = (rate.max(1.0) * 2.0).round() as usize;
    frames.clamp(INPUT_RING_FRAMES, 65_536)
}

fn push_aligned(producer: &mut rtrb::Producer<f32>, data: &[f32], channels: usize) -> usize {
    let channels = channels.max(1);
    let mut rest = &data[..data.len() - data.len() % channels];
    let mut written = 0usize;
    while !rest.is_empty() {
        let room = producer.slots() / channels * channels;
        if room == 0 {
            break;
        }
        let n = rest.len().min(room);
        let (pushed, _) = producer.push_partial_slice(&rest[..n]);
        if pushed.is_empty() {
            break;
        }
        rest = &rest[pushed.len()..];
        written += pushed.len();
    }
    written
}

struct Pulled {
    samples: Vec<f32>,
    queued: usize,
    dropped: bool,
}

fn pull_interleaved(
    consumer: &mut rtrb::Consumer<f32>,
    frames: usize,
    channels: usize,
    keep_frames: usize,
) -> Pulled {
    let channels = channels.max(1);
    let want = frames * channels;
    let queued = consumer.slots();
    let keep = keep_frames.max(frames).saturating_mul(channels);
    let mut dropped = false;
    if queued > keep {
        let mut drop = queued - keep;
        drop -= drop % channels;
        if drop > 0
            && let Ok(chunk) = consumer.read_chunk(drop)
        {
            chunk.commit_all();
            dropped = true;
        }
    }
    let available = consumer.slots();
    let take = want.min(available);
    let take = take - take % channels;
    if take == 0 {
        return Pulled {
            samples: Vec::new(),
            queued,
            dropped,
        };
    }
    let mut out = vec![0.0; take];
    let (filled, _) = consumer.pop_partial_slice(&mut out);
    let n = filled.len();
    out.truncate(n - n % channels);
    Pulled {
        samples: out,
        queued,
        dropped,
    }
}

pub(crate) fn params() -> IndexMap<String, Param> {
    let page = "Audio Device In";
    let mut m = IndexMap::new();
    m.insert(
        "active".into(),
        Param::bool(true).with_label("Active").with_page(page),
    );
    m.insert(
        "driver".into(),
        Param::menu("default", DRIVERS)
            .with_label("Driver")
            .with_page(page),
    );
    m.insert(
        "device".into(),
        Param::select("", &[])
            .with_label("Device")
            .with_page(page)
            .with_audio_input_devices(),
    );
    m.insert(
        "errormissing".into(),
        Param::bool(true)
            .with_label("Error if Missing")
            .with_page(page),
    );
    m.insert(
        "inputs".into(),
        Param::str("*").with_label("Inputs").with_page(page),
    );
    m.insert(
        "format".into(),
        Param::menu("mono", FORMATS)
            .with_label("Format")
            .with_page(page),
    );
    m.insert(
        "rate".into(),
        Param::float(0.0)
            .with_label("Rate")
            .with_range(0.0, 192_000.0)
            .with_page(page),
    );
    m.insert(
        "bufferlength".into(),
        Param::float(0.1)
            .with_label("Buffer Length")
            .with_range(0.0, 1.0)
            .with_page(page),
    );
    m.insert(
        "numchan".into(),
        Param::int(2)
            .with_label("Number of Channels")
            .with_range(1.0, 64.0)
            .with_page(page),
    );
    m.insert(
        "volume".into(),
        Param::float(1.0)
            .with_label("Volume")
            .with_range(0.0, 8.0)
            .with_page(page),
    );
    for (name, label, toggle_page) in INPUT_TOGGLES {
        let on = *name == "frontleft" || *name == "frontright";
        m.insert(
            (*name).into(),
            Param::bool(on).with_label(label).with_page(toggle_page),
        );
    }
    m
}

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    let path = c.path.to_string();
    let driver = c.s("driver");
    let format = c.s("format");
    let inputs = c.s("inputs");
    let toggles = input_toggles(c);
    let numchan = c.i("numchan").clamp(1, 64) as usize;
    let volume = c.f("volume");
    let buffer_secs = c.f("bufferlength").max(0.0);
    let project = c.rate_override.unwrap_or(c.time.sample_rate);
    let want_rate = wanted_capture_rate(c.f("rate"), project);
    let width = silence_width(&driver, &format, &toggles, numchan);

    if !c.b("active") {
        c.state.clear_slot();
        c.io.clear_note(&path);
        c.io.set_device_info(&path, idle_info());
        return silence(c, width, want_rate);
    }
    if let Some(message) = unsupported_driver(&driver) {
        c.state.clear_slot();
        c.io.note(&path, message);
        c.io.set_device_info(&path, idle_info());
        return silence(c, width, want_rate);
    }

    let requested = c
        .node
        .param("device")
        .map(|p| p.eval(c.eval).as_str())
        .unwrap_or_default();
    let error_if_missing = c.b("errormissing");
    let capture = wanted_input_channels(&inputs);
    let needs_open = match c.state.slot_mut::<AudioIn>() {
        Some(audio) => {
            audio.requested != requested.trim()
                || audio.capture != capture
                || (audio.wanted_rate - want_rate).abs() > 1.0
        }
        None => true,
    };
    if needs_open {
        match AudioIn::open(&requested, want_rate, capture, error_if_missing) {
            Ok(audio) => {
                c.state.insert_slot(audio);
            }
            Err(err) => {
                c.io.note(&path, err);
                c.state.clear_slot();
                c.io.set_device_info(&path, idle_info());
                return silence(c, width, want_rate);
            }
        }
    }

    let Some(audio) = c.state.slot_mut::<AudioIn>() else {
        c.io.set_device_info(&path, idle_info());
        return silence(c, width, want_rate);
    };
    let mut notes = Vec::new();
    if let Some(warning) = audio.warning.clone() {
        notes.push(warning);
    }
    if let Some(note) = rate_mismatch_note(want_rate, audio.sample_rate) {
        notes.push(note);
    }
    if notes.is_empty() {
        c.io.clear_note(&path);
    } else {
        c.io.note(&path, notes.join(" "));
    }
    let rate = audio.sample_rate;
    let device_channels = audio.channels.max(1);
    let n = slice_len(rate, c.time);
    let keep = (buffer_secs as f64 * rate).round() as usize;
    let interleaved = audio.take(n, keep.max(n.saturating_mul(2)));
    let info = audio.info();
    c.io.set_device_info(&path, info);
    let frames = (interleaved.len() / device_channels).max(1);
    let selected = parse_input_list(&inputs, device_channels);
    let mode = if matches!(driver.as_str(), "" | "default") {
        "each"
    } else {
        format.as_str()
    };
    let channels = shape_channels(
        &interleaved,
        device_channels,
        frames,
        &selected,
        mode,
        &toggles,
        volume,
    );
    ChopData::new(channels, rate, true)
}

fn silence(c: &ChopCtx, width: usize, rate: f64) -> ChopData {
    let n = slice_len(rate, c.time);
    let channels = (0..width.max(1))
        .map(|i| Channel::constant(format!("chan{}", i + 1), 0.0, n))
        .collect();
    ChopData::new(channels, rate, true)
}

fn idle_info() -> Vec<(String, f32)> {
    ["queue_speed", "queue_read_pos", "queue_write_pos", "queue_length", "queue_recovers"]
        .into_iter()
        .map(|name| (name.to_string(), 0.0))
        .collect()
}

fn unsupported_driver(driver: &str) -> Option<&'static str> {
    match driver {
        "" | "default" => None,
        "asio" => Some("ASIO is not available. The default driver uses CoreAudio."),
        "datapath" => Some("DataPath input is not implemented."),
        "blackmagic" => Some("Blackmagic input is not implemented."),
        "aja" => Some("AJA input is not implemented."),
        _ => Some("this audio driver is not implemented"),
    }
}

fn wanted_capture_rate(param: f32, project: f64) -> f64 {
    if param > 0.0 {
        param as f64
    } else {
        otd_core::canonical_project_sample_rate(project)
    }
}

fn input_toggles(c: &ChopCtx) -> Vec<bool> {
    INPUT_TOGGLES.iter().map(|(name, _, _)| c.b(name)).collect()
}

fn silence_width(driver: &str, format: &str, toggles: &[bool], numchan: usize) -> usize {
    match driver {
        "blackmagic" | "aja" => numchan.max(1),
        _ => match format {
            "stereo" => 2,
            "multichannel" => toggles.iter().filter(|on| **on).count().max(1),
            _ => 1,
        },
    }
}

fn parse_input_list(spec: &str, available: usize) -> Vec<usize> {
    if available == 0 {
        return Vec::new();
    }
    let spec = spec.trim();
    if spec.is_empty() || spec == "*" {
        return (0..available).collect();
    }
    let mut picked = Vec::new();
    for token in spec.split(|c: char| c.is_whitespace() || c == ',') {
        if token.is_empty() {
            continue;
        }
        let mut parts = token.split('-');
        let Some(start) = parts.next().and_then(|s| s.parse::<usize>().ok()) else {
            continue;
        };
        let end = parts
            .next()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(start);
        if parts.next().is_some() {
            continue;
        }
        let (lo, hi) = if start <= end { (start, end) } else { (end, start) };
        for n in lo..=hi {
            if (1..=available).contains(&n) {
                let index = n - 1;
                if !picked.contains(&index) {
                    picked.push(index);
                }
            }
        }
    }
    if picked.is_empty() {
        (0..available).collect()
    } else {
        picked
    }
}

fn shape_channels(
    interleaved: &[f32],
    device_channels: usize,
    frames: usize,
    selected: &[usize],
    format: &str,
    toggles: &[bool],
    volume: f32,
) -> Vec<Channel> {
    let columns: Vec<Vec<usize>> = match format {
        "each" => {
            let columns: Vec<Vec<usize>> = selected.iter().copied().map(|channel| vec![channel]).collect();
            if columns.is_empty() { vec![Vec::new()] } else { columns }
        }
        "stereo" => vec![
            selected.first().copied().into_iter().collect(),
            selected.get(1).copied().into_iter().collect(),
        ],
        "multichannel" => {
            let on: Vec<Vec<usize>> = toggles
                .iter()
                .enumerate()
                .filter(|(_, on)| **on)
                .map(|(i, _)| selected.get(i).copied().into_iter().collect())
                .collect();
            if on.is_empty() { vec![Vec::new()] } else { on }
        }
        _ => vec![selected.to_vec()],
    };
    columns
        .into_iter()
        .enumerate()
        .map(|(index, sources)| {
            let samples = (0..frames)
                .map(|frame| {
                    if sources.is_empty() {
                        0.0
                    } else {
                        let sum: f32 = sources
                            .iter()
                            .map(|channel| {
                                frame_sample(interleaved, frame, *channel, device_channels)
                            })
                            .sum();
                        sum / sources.len() as f32 * volume
                    }
                })
                .collect();
            Channel::new(format!("chan{}", index + 1), samples)
        })
        .collect()
}

fn frame_sample(interleaved: &[f32], frame: usize, channel: usize, channels: usize) -> f32 {
    let channels = channels.max(1);
    interleaved
        .get(frame * channels + channel)
        .copied()
        .unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::{
        channel_attempt_order, device_rate, parse_input_list, pull_interleaved, push_aligned,
        rate_in_spans,
        rate_mismatch_note, shape_channels, wanted_capture_rate, wanted_input_channels,
    };

    #[test]
    fn a_late_reader_drops_old_frames_down_to_two_blocks() {
        let channels = 2;
        let (mut producer, mut consumer) = rtrb::RingBuffer::<f32>::new(80);
        let samples: Vec<f32> = (0..40).map(|i| i as f32).collect();
        producer.push_entire_slice(&samples).unwrap();
        let got = pull_interleaved(&mut consumer, 4, channels, 8);
        assert!(got.dropped);
        assert_eq!(got.queued, 40);
        assert_eq!(got.samples.len(), 8);
        assert_eq!(&got.samples[..4], &[24.0, 25.0, 26.0, 27.0]);
        assert_eq!(consumer.slots(), 8);
    }

    #[test]
    fn audio_inside_the_keep_window_is_not_skipped() {
        let (mut producer, mut consumer) = rtrb::RingBuffer::<f32>::new(200);
        let samples: Vec<f32> = (0..80).map(|i| i as f32).collect();
        producer.push_entire_slice(&samples).unwrap();
        let got = pull_interleaved(&mut consumer, 4, 2, 40);
        assert!(!got.dropped);
        assert_eq!(&got.samples[..4], &[0.0, 1.0, 2.0, 3.0]);
    }

    #[test]
    fn a_short_queue_is_not_held_out_to_the_slice() {
        let (mut producer, mut consumer) = rtrb::RingBuffer::<f32>::new(80);
        let samples: Vec<f32> = (0..5).map(|i| i as f32).collect();
        producer.push_entire_slice(&samples).unwrap();
        let got = pull_interleaved(&mut consumer, 8, 2, 16);
        assert!(!got.dropped);
        assert_eq!(got.samples, vec![0.0, 1.0, 2.0, 3.0]);
        assert_eq!(consumer.slots(), 1);
    }

    #[test]
    fn a_full_ring_drops_whole_frames_only() {
        let (mut producer, mut consumer) = rtrb::RingBuffer::<f32>::new(10);
        let first: Vec<f32> = (0..12).map(|i| i as f32).collect();
        assert_eq!(push_aligned(&mut producer, &first, 4), 8);
        assert_eq!(push_aligned(&mut producer, &[0.0, 1.0, 2.0, 3.0], 4), 0);
        let mut out = [0.0; 8];
        let (filled, _) = consumer.pop_partial_slice(&mut out);
        assert_eq!(filled, &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]);
        let next: Vec<f32> = (10..16).map(|i| i as f32).collect();
        assert_eq!(push_aligned(&mut producer, &next, 4), 4);
        let mut out = [0.0; 4];
        let (filled, _) = consumer.pop_partial_slice(&mut out);
        assert_eq!(filled, &[10.0, 11.0, 12.0, 13.0]);
    }

    #[test]
    fn the_device_opens_at_the_project_rate_when_it_can() {
        assert_eq!(device_rate(44_100, 192_000, 44_100), 44_100);
        assert_eq!(device_rate(44_100, 192_000, 96_000), 96_000);
        assert_eq!(device_rate(44_100, 192_000, 192_000), 192_000);
        assert_eq!(device_rate(48_000, 48_000, 44_100), 48_000);
        assert_eq!(device_rate(96_000, 96_000, 48_000), 96_000);
        assert!(rate_mismatch_note(96_000.0, 48_000.0).is_some());
        assert!(rate_mismatch_note(48_000.0, 48_000.0).is_none());
        assert_eq!(wanted_capture_rate(0.0, 44_100.0), 44_100.0);
        assert_eq!(wanted_capture_rate(0.0, 12_000.0), 48_000.0);
        assert_eq!(wanted_capture_rate(96_000.0, 48_000.0), 96_000.0);
    }

    #[test]
    fn a_device_that_lists_44100_first_still_opens_at_the_project_rate() {
        let spans = [(44_100, 44_100), (48_000, 48_000), (96_000, 96_000)];
        assert_eq!(rate_in_spans(&spans, 48_000), 48_000);
        assert_eq!(rate_in_spans(&spans, 96_000), 96_000);
        assert_eq!(rate_in_spans(&spans, 44_100), 44_100);
        assert_eq!(rate_in_spans(&spans, 192_000), 48_000);
    }

    #[test]
    fn inputs_are_one_based_and_format_shapes_the_channels() {
        assert_eq!(parse_input_list("*", 4), vec![0, 1, 2, 3]);
        assert_eq!(parse_input_list("1-2 4", 4), vec![0, 1, 3]);
        let interleaved = [1.0, 3.0, 1.0, 3.0];
        let each = shape_channels(&interleaved, 2, 2, &[0, 1], "each", &[], 1.0);
        assert_eq!(each.len(), 2);
        assert_eq!(each[0].as_slice(), &[1.0, 1.0]);
        assert_eq!(each[1].as_slice(), &[3.0, 3.0]);
        assert_eq!(wanted_input_channels("*"), usize::MAX);
        assert_eq!(wanted_input_channels("1-64"), 64);
        assert_eq!(channel_attempt_order(vec![2, 64], usize::MAX), vec![64, 2]);
        assert_eq!(channel_attempt_order(vec![2, 64], 8), vec![64, 2]);
        assert_eq!(channel_attempt_order(vec![2, 64], 2), vec![2, 64]);
        let wide: Vec<f32> = (0..64).map(|i| i as f32).collect();
        let selected: Vec<usize> = (0..64).collect();
        let all = shape_channels(&wide, 64, 1, &selected, "each", &[], 1.0);
        assert_eq!(all.len(), 64);
        assert_eq!(all[0].as_slice(), &[0.0]);
        assert_eq!(all[63].name, "chan64");
        assert_eq!(all[63].as_slice(), &[63.0]);
        let mono = shape_channels(&interleaved, 2, 2, &[0, 1], "mono", &[], 1.0);
        assert_eq!(mono.len(), 1);
        assert_eq!(mono[0].as_slice(), &[2.0, 2.0]);
        let stereo = shape_channels(&interleaved, 2, 2, &[0, 1], "stereo", &[], 0.5);
        assert_eq!(stereo[0].as_slice(), &[0.5, 0.5]);
        assert_eq!(stereo[1].as_slice(), &[1.5, 1.5]);
        let mut toggles = vec![false; 4];
        toggles[0] = true;
        toggles[2] = true;
        let multi = shape_channels(&interleaved, 2, 2, &[0, 1], "multichannel", &toggles, 1.0);
        assert_eq!(multi.len(), 2);
        assert_eq!(multi[0].name, "chan1");
        assert_eq!(multi[0].as_slice(), &[1.0, 1.0]);
        assert_eq!(multi[1].as_slice(), &[0.0, 0.0]);
    }
}
