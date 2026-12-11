use otd_core::{EvalContext, Node, NodeId};
use slotmap::SecondaryMap;

use super::encode::{self as record, Recorder};
use crate::engine::{MovieOutEdge, PendingRecord};

pub(crate) struct FrameFit {
    pub width: u32,
    pub height: u32,
    pub nearest: bool,
    pub use_fit: bool,
    pub mode: f32,
}

pub(crate) enum Note {
    Keep,
    Set(Option<String>),
}

pub(crate) fn frame_fit(node: &Node, eval: &EvalContext, input: (u32, u32)) -> FrameFit {
    let (width, height) = crate::ops::movie_output_dimensions(node, eval, input);
    FrameFit {
        width,
        height,
        nearest: crate::ops::movie_sampler_nearest(node, eval),
        use_fit: (width, height) != input,
        mode: crate::ops::movie_fit_mode(node, eval),
    }
}

fn written(recorders: &SecondaryMap<NodeId, Recorder>, id: NodeId, stills: u64) -> u64 {
    recorders.get(id).map(Recorder::frames_written).unwrap_or(0) + stills
}

pub(crate) struct Recording<'a> {
    pub(crate) edge: &'a mut MovieOutEdge,
    pub(crate) recorders: &'a mut SecondaryMap<NodeId, Recorder>,
    pub(crate) pending: &'a mut Vec<PendingRecord>,
    pub(crate) seq: &'a mut SecondaryMap<NodeId, u32>,
}

pub(crate) fn record(
    state: Recording<'_>,
    id: NodeId,
    node: &Node,
    eval: &EvalContext,
    output: Option<(u32, u32)>,
    stills: u64,
) -> Note {
    let Recording {
        edge,
        recorders,
        pending,
        seq,
    } = state;
    let text = |key: &str| {
        node.param(key)
            .map(|p| p.eval(eval).as_str())
            .unwrap_or_default()
    };
    let recording = node
        .param("record")
        .map(|p| p.eval(eval).as_bool())
        .unwrap_or(false);
    let pause = node
        .param("pause")
        .map(|p| p.eval(eval).as_bool())
        .unwrap_or(false);
    let addframe = node
        .param("addframe")
        .map(|p| p.eval(eval).as_bool())
        .unwrap_or(false);
    let record_pulse = recording && !edge.record;
    let add_pulse = addframe && !edge.addframe;
    edge.record = recording;
    edge.addframe = addframe;

    if !recording {
        return if recorders.remove(id).is_some() {
            Note::Set(None)
        } else {
            Note::Keep
        };
    }

    let Some((width, height)) = output else {
        return Note::Keep;
    };

    let mut out_type = text("type");
    if out_type.is_empty() {
        out_type = "movie".into();
    }
    let fps = node
        .param("fps")
        .map(|p| p.eval(eval).as_f32() as f64)
        .unwrap_or(60.0);
    if let Some(limit) = super::length_limit_frames(node, eval, fps) {
        let written = written(recorders, id, stills);
        if written >= limit {
            recorders.remove(id);
            return Note::Set(Some(format!("limit reached ({written} frames)")));
        }
    }

    let capture = match out_type.as_str() {
        "image" => record_pulse || add_pulse,
        "imagesequence" => {
            if pause {
                add_pulse
            } else {
                true
            }
        }
        "stopframemovie" => add_pulse,
        _ => {
            if pause {
                add_pulse
            } else {
                true
            }
        }
    };
    if !capture {
        return if recorders.contains_key(id) {
            let written = written(recorders, id, stills);
            Note::Set(Some(format!("recording (paused) — {written} frames")))
        } else {
            Note::Keep
        };
    }

    let image_type = text("imagefiletype");
    let image_type = if image_type.is_empty() {
        "png".to_string()
    } else {
        image_type
    };
    let stream = matches!(out_type.as_str(), "movie" | "stopframemovie");

    if stream {
        let path = text("file");
        let codec = match text("codec").as_str() {
            "h265" => "libx265",
            "prores" => "prores_ks",
            _ => "libx264",
        };
        let quality = node
            .param("quality")
            .map(|p| p.eval(eval).as_i64())
            .unwrap_or(75)
            .clamp(0, 100) as u32;
        let key = format!("{path}|{width}x{height}|{fps:.3}|{codec}|{quality}|{out_type}");
        if recorders.get(id).map(|r| r.key.as_str()) != Some(key.as_str()) {
            recorders.remove(id);
            match Recorder::start(key, &path, width, height, fps, quality, codec) {
                Ok(r) => {
                    recorders.insert(id, r);
                }
                Err(e) => return Note::Set(Some(e)),
            }
        }
        pending.push(PendingRecord::Stream(id));
        return if let Some(problem) = recorders.get(id).and_then(|r| r.problem()) {
            Note::Set(Some(problem))
        } else {
            let written = written(recorders, id, stills);
            Note::Set(Some(format!("recording — {written} frames")))
        };
    }

    let base_path = text("file");
    let leading = node
        .param("leadingzerosdigits")
        .map(|p| p.eval(eval).as_i64())
        .unwrap_or(4)
        .clamp(1, 12) as u32;
    let start_n = node
        .param("n")
        .map(|p| p.eval(eval).as_i64())
        .unwrap_or(1)
        .max(0) as u32;
    if !seq.contains_key(id) {
        seq.insert(id, start_n);
    }
    let index = *seq.get(id).unwrap();
    let unique = node
        .param("uniquesuff")
        .map(|p| p.eval(eval).as_bool())
        .unwrap_or(false);
    let path = if out_type.as_str() == "image" {
        let mut p = base_path.clone();
        if unique {
            p = record::sequence_path(&p, index, leading, &image_type);
        }
        p
    } else {
        record::sequence_path(&base_path, index, leading, &image_type)
    };
    pending.push(PendingRecord::Still {
        id,
        path,
        image_type,
    });
    let written = written(recorders, id, stills);
    Note::Set(Some(format!("writing — {} frames queued", written + 1)))
}
