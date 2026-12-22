use otd_core::indexmap::IndexMap;
use otd_core::Param;

use crate::data::{Channel, ChopData, slice_len, slice_times};
use crate::ops::ChopCtx;

use std::time::{Duration, Instant};

const FILE_RETRY: Duration = Duration::from_secs(1);

pub(crate) struct AudioClip {
    pub(crate) file: String,
    wav: crate::wav::Wav,
    decoded_at: f64,
}

type AudioFile = AudioClip;

pub(crate) fn params() -> IndexMap<String, Param> {
    let mut m = IndexMap::new();
    m.insert(
        "file".into(),
        Param::str("").with_label("File (.wav)").as_file_ref(),
    );
    m.insert(
        "play".into(),
        Param::menu("loop", &["loop", "once"]).with_label("Play"),
    );
    m.insert(
        "speed".into(),
        Param::float(1.0).with_label("Speed").with_range(-4.0, 4.0),
    );
    m.insert(
        "volume".into(),
        Param::float(1.0).with_label("Volume").with_range(0.0, 8.0),
    );
    m
}

/// Playback is a *function of the timeline*, not a private play head: the
/// sample at time `t` is always `wav[t * speed * rate]`. That is what makes
/// scrubbing the timeline scrub the audio, a loop range loop it, and a
/// headless render read the same samples the editor played.
pub(crate) fn prepare_audio_file(io: &mut crate::io::Io, path: &str, file: &str, rate: f64) {
    let file = file.trim();
    if file.is_empty() {
        io.audio_clips.remove(path);
        io.audio_clip_errors.remove(path);
        return;
    }
    if let Some((failed_file, _, failed_at)) = io.audio_clip_errors.get(path)
        && failed_file == file
        && failed_at.elapsed() < FILE_RETRY
    {
        return;
    }
    let project_rate = otd_core::canonical_project_sample_rate(rate);
    let stale = io.audio_clips.get(path).is_none_or(|clip| {
        clip.file != file || (clip.decoded_at > 0.0 && (clip.decoded_at - project_rate).abs() > 1.0)
    });
    if !stale {
        io.audio_clip_errors.remove(path);
        return;
    }
    if let Some(rx) = io.audio_clip_jobs.get(path) {
        match rx.recv_timeout(std::time::Duration::from_millis(0)) {
            Ok(Ok(clip)) => {
                io.audio_clip_jobs.remove(path);
                io.audio_clip_errors.remove(path);
                io.audio_clips
                    .insert(path.to_string(), std::sync::Arc::new(clip));
            }
            Ok(Err(error)) => {
                io.audio_clip_jobs.remove(path);
                io.audio_clips.remove(path);
                io.audio_clip_errors.insert(
                    path.to_string(),
                    (file.to_string(), error, Instant::now()),
                );
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                io.audio_clip_jobs.remove(path);
            }
        }
        return;
    }
    if !stale {
        io.audio_clip_errors.remove(path);
        return;
    }
    io.audio_clip_errors.remove(path);
    let resolved = match &io.base_dir {
        Some(dir) if !std::path::Path::new(file).is_absolute() => dir.join(file),
        _ => std::path::PathBuf::from(file),
    };
    let file_name = file.to_string();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = crate::wav::load_for_rate(&resolved, project_rate).map(|prepared| AudioClip {
            file: file_name,
            wav: prepared.wav,
            decoded_at: prepared.decoded_at,
        });
        let _ = tx.send(result);
    });
    io.audio_clip_jobs.insert(path.to_string(), rx);
}

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    let get = |k: &str| c.node.param(k).map(|p| p.eval(c.eval));
    let file = c
        .node
        .param("file")
        .map(|param| param.eval_text(c.eval))
        .unwrap_or_default();
    let looped = get("play").map(|v| v.as_str()).unwrap_or_default() != "once";
    let speed = get("speed").map(|v| v.as_f64()).unwrap_or(1.0);
    let volume = get("volume").map(|v| v.as_f32()).unwrap_or(1.0);
    let path = c.path.to_string();

    let silent = |c: &ChopCtx| {
        let rate = c.rate();
        let n = slice_len(rate, c.time);
        ChopData::new(vec![Channel::constant("chan1", 0.0, n)], rate, true)
    };
    if c.io.is_rt_snapshot() {
        if let Some(error) = c.io.audio_clip_error(&path) {
            c.io.note(&path, error.to_string());
            return silent(c);
        }
        let Some(clip) =
            c.io.audio_clip(&path)
                .filter(|clip| clip.file == file.trim())
        else {
            c.io.note(&path, "reading the audio file");
            return silent(c);
        };
        c.io.clear_note(&path);
        return slice_wav(&clip.wav, c.time, c.rate(), looped, speed, volume);
    }
    if file.trim().is_empty() {
        c.state.clear_slot();
        c.io.clear_note(&path);
        return silent(c);
    }

    let project_rate = otd_core::canonical_project_sample_rate(c.time.sample_rate);
    let stale = c
        .state
        .slot_mut::<AudioFile>()
        .map(|f| {
            f.file != file || (f.decoded_at > 0.0 && (f.decoded_at - project_rate).abs() > 1.0)
        })
        .unwrap_or(true);
    if let Some(rx) = c.io.audio_clip_jobs.get(&path) {
        match rx.recv_timeout(std::time::Duration::from_millis(0)) {
            Ok(Ok(clip)) => {
                c.io.audio_clip_jobs.remove(&path);
                c.io.clear_note(&path);
                c.state.insert_slot(clip);
            }
            Ok(Err(e)) => {
                c.io.audio_clip_jobs.remove(&path);
                c.io.note(&path, e);
                c.state.clear_slot();
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                c.io.note(&path, "reading the audio file");
                return silent(c);
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                c.io.audio_clip_jobs.remove(&path);
                c.io.note(&path, "audio file load stopped");
                return silent(c);
            }
        }
    } else if stale {
        let resolved = match &c.io.base_dir {
            Some(dir) if !std::path::Path::new(&file).is_absolute() => dir.join(&file),
            _ => std::path::PathBuf::from(&file),
        };
        let file_name = file.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = crate::wav::load_for_rate(&resolved, project_rate).map(|prepared| {
                AudioClip {
                    file: file_name,
                    wav: prepared.wav,
                    decoded_at: prepared.decoded_at,
                }
            });
            let _ = tx.send(result);
        });
        c.io.audio_clip_jobs.insert(path.clone(), rx);
        c.io.note(&path, "reading the audio file");
        return silent(c);
    }

    let time = c.time;
    let fallback_rate = c.rate();
    let Some(loaded) = c.state.slot_mut::<AudioFile>() else {
        return silent(c);
    };
    slice_wav(&loaded.wav, time, fallback_rate, looped, speed, volume)
}

fn slice_wav(
    wav: &crate::wav::Wav,
    time: &otd_core::CookContext,
    fallback_rate: f64,
    looped: bool,
    speed: f64,
    volume: f32,
) -> ChopData {
    if wav.samples.is_empty() {
        let n = slice_len(fallback_rate, time);
        return ChopData::new(
            vec![Channel::constant("chan1", 0.0, n)],
            fallback_rate,
            true,
        );
    }
    let channels = wav.channels.max(1);
    let frames = wav.samples.len() / channels;
    if frames == 0 {
        let n = slice_len(fallback_rate, time);
        return ChopData::new(
            vec![Channel::constant("chan1", 0.0, n)],
            fallback_rate,
            true,
        );
    }
    let len = frames as i64;
    let rate = wav.sample_rate;
    let n = slice_len(rate, time);
    let mut out_channels: Vec<Vec<f32>> = (0..channels).map(|_| Vec::with_capacity(n)).collect();
    for t in slice_times(time, n) {
        let sample_f = t * speed * rate;
        let frame = if looped {
            sample_f.rem_euclid(len as f64)
        } else if sample_f >= len as f64 {
            for ch in &mut out_channels {
                ch.push(0.0);
            }
            continue;
        } else {
            sample_f
        };
        if let Some(frame_samples) = wav.sample_at_frame(frame) {
            for (channel, sample) in out_channels.iter_mut().zip(frame_samples) {
                channel.push(sample * volume);
            }
        } else {
            for ch in &mut out_channels {
                ch.push(0.0);
            }
        }
    }
    let chop_channels: Vec<Channel> = out_channels
        .into_iter()
        .enumerate()
        .map(|(i, samples)| Channel::new(format!("chan{}", i + 1), samples))
        .collect();
    ChopData::new(chop_channels, rate, true)
}
