use std::path::Path;
use std::sync::Arc;

use otd_core::{CookContext, EvalContext, Graph, Node, NodeId};
use slotmap::SecondaryMap;

use crate::scene::Scene;
use crate::video::{Frame, MovieAudioHandle, Source};

use super::playback;

#[derive(Default)]
pub(crate) struct MovieUiEdge {
    reload: bool,
    cue_pulse: bool,
    cue: bool,
    last_playmode: String,
}

pub(crate) enum StatusWrite {
    Keep,
    Set(Option<String>),
}

pub(crate) enum MovieRead {
    FallbackBlack {
        status: StatusWrite,
    },
    Picture {
        frame: Arc<Frame>,
        revision: u64,
        ended: bool,
        update: bool,
        status: StatusWrite,
    },
}

pub(crate) struct MovieCook<'a> {
    pub videos: &'a mut SecondaryMap<NodeId, Source>,
    pub soundtracks: &'a mut SecondaryMap<NodeId, MovieAudioHandle>,
    pub ui: &'a mut SecondaryMap<NodeId, MovieUiEdge>,
}

impl MovieCook<'_> {
    pub(crate) fn read(
        &mut self,
        graph: &Graph,
        id: NodeId,
        node: &Node,
        ctx: &CookContext,
        eval: &EvalContext,
        scene: Option<&dyn Scene>,
    ) -> MovieRead {
        let get = |key: &str| node.param(key).map(|p| p.eval(eval));
        let file = get("file").map(|v| v.as_str()).unwrap_or_default();
        let resolved = otd_core::media::resolve_media_path(graph, &file)
            .display()
            .to_string();
        let key = format!("file:{resolved}");
        let active = get("active").map(|v| v.as_bool()).unwrap_or(true);
        let playmode = get("playmode")
            .map(|v| v.as_str())
            .unwrap_or_else(|| "sequential".into());

        let always = get("alwaysloadinitial")
            .map(|v| v.as_bool())
            .unwrap_or(true);
        let playing = get("play").map(|v| v.as_bool()).unwrap_or(true);
        if !always && playmode == "sequential" && !playing && self.videos.get(id).is_none() {
            return MovieRead::FallbackBlack {
                status: StatusWrite::Keep,
            };
        }
        if !active || resolved.trim().is_empty() {
            self.release(id);
            return MovieRead::FallbackBlack {
                status: StatusWrite::Set(None),
            };
        }

        let reload_now = get("reload").map(|v| v.as_bool()).unwrap_or(false);
        let was = self.ui.get(id).map(|e| e.reload).unwrap_or(false);
        if reload_now && !was {
            self.release(id);
        }
        self.edge(id).reload = reload_now;

        if self.videos.get(id).map(|s| s.key.as_str()) != Some(key.as_str()) {
            self.release(id);
            match open_file(node, eval, key, &resolved, &file, &playmode) {
                Ok(source) => {
                    self.videos.insert(id, source);
                }
                Err(e) => {
                    return MovieRead::FallbackBlack {
                        status: StatusWrite::Set(Some(e)),
                    };
                }
            }
        }

        if let Some(source) = self.videos.get_mut(id) {
            let (hw, pre, cpus) = playback::movie_decode_tuning(node, eval);
            source.set_decode_tuning(hw, playback::movie_preread_frames(&playmode, pre), cpus);
        }
        if self.videos.contains_key(id) && Path::new(&resolved).is_file() {
            self.attach(id, &resolved);
        }

        let speed = get("speed").map(|v| v.as_f64()).unwrap_or(1.0);
        let interp = get("interp").map(|v| v.as_bool()).unwrap_or(false);
        let extend_left = get("extendleft")
            .map(|v| v.as_str())
            .unwrap_or_else(|| "hold".into());
        let extend_right = get("extendright")
            .map(|v| v.as_str())
            .unwrap_or_else(|| "cycle".into());
        let step = get("stepsize").map(|v| v.as_i64()).unwrap_or(1).max(1);

        let mut reset_sequential_playback = false;
        let fps = self
            .videos
            .get(id)
            .map(|s| playback::movie_effective_fps(node, eval, &s.info))
            .unwrap_or_else(|| {
                node.param("rate")
                    .map(|p| p.eval(eval).as_f64())
                    .unwrap_or(60.0)
                    .max(1e-6)
            });
        let length = self
            .videos
            .get(id)
            .map(|s| playback::movie_length_frames(&s.info, fps))
            .unwrap_or(1);
        let cue_index = playback::movie_cue_frame(node, eval, fps, length);

        let cue_now = get("cue").map(|v| v.as_bool()).unwrap_or(false);
        let cue_pulse = get("cuepulse").map(|v| v.as_bool()).unwrap_or(false);
        let hold_at_cue = cue_now;

        let edge = self.edge(id);
        let pulse_rise = cue_pulse && !edge.cue_pulse;
        let cue_release = edge.cue && !cue_now;
        let jump_to_cue = hold_at_cue || pulse_rise || cue_release;
        edge.cue = cue_now;
        edge.cue_pulse = cue_pulse;
        if edge.last_playmode.is_empty() {
            edge.last_playmode = playmode.clone();
        } else if edge.last_playmode != playmode {
            reset_sequential_playback = playmode == "sequential";
            edge.last_playmode = playmode.clone();
        }
        if reset_sequential_playback {
            if let Some(s) = self.videos.get_mut(id) {
                s.reset_sequential_playback();
            }
        }

        let playback_active = playing && !hold_at_cue;
        if let Some(source) = self.videos.get_mut(id) {
            source.set_snap_index(playmode.as_str() == "specify");
            source.set_movie_playing(playback_active);
            source.playback_speed = speed;
        }

        let (wanted, ended) = {
            let source = &mut self.videos[id];
            if source.info.fps <= 0.0 {
                (0, false)
            } else {
                let fps = playback::movie_effective_fps(node, eval, &source.info);
                let length = (source.info.duration * fps).round().max(1.0) as i64;
                let (trim_start, trim_end) = playback::movie_trim_range(node, eval, fps, length);
                let raw = if jump_to_cue {
                    let idx = cue_index;
                    if playmode == "sequential" {
                        source.cue_sequential_to(idx, ctx.abs_time);
                    } else {
                        source.seek_playhead_to(idx);
                    }
                    idx
                } else {
                    match playmode.as_str() {
                        "specify" => {
                            let idx = playback::movie_specify_index(node, eval, fps, length);
                            source.seek_playhead_to(idx);
                            idx
                        }
                        "sequential" => {
                            let dt = source.sequential_wall_dt(ctx.abs_time, ctx.dt.max(0.0), 0.25);
                            source.wanted_index_sequential(
                                eval.time,
                                dt,
                                speed,
                                playback_active,
                                interp,
                                fps,
                            )
                        }
                        "timecodeop" => {
                            let locked = source.wanted_index_locked(eval.time, speed, fps, interp);
                            let idx = playback::movie_timecode_index(
                                node, eval, scene, fps, length, locked,
                            );
                            source.seek_playhead_to(idx);
                            idx
                        }
                        "locked" => source.wanted_index_locked(eval.time, speed, fps, interp),
                        _ => source.wanted_index_locked(eval.time, speed, fps, interp),
                    }
                };
                let stepped = if step > 1 { (raw / step) * step } else { raw };
                playback::movie_map_index(stepped, trim_start, trim_end, &extend_left, &extend_right)
            }
        };

        if let Some(source) = self.videos.get_mut(id) {
            let fps = if source.info.fps > 0.0 {
                playback::movie_effective_fps(node, eval, &source.info)
            } else {
                1.0
            };
            let length = if source.info.fps > 0.0 {
                (source.info.duration * fps).round().max(1.0) as i64
            } else {
                1
            };
            source.set_playback_report(wanted, length, fps, ended);
        }

        let frame = self.videos[id].advance(&resolved, wanted).cloned();
        let revision = self.videos[id].revision;
        let problem = self.videos[id].problem();
        let Some(frame) = frame else {
            return MovieRead::FallbackBlack {
                status: StatusWrite::Set(problem),
            };
        };
        let update = get("updateimage").map(|v| v.as_bool()).unwrap_or(true);
        MovieRead::Picture {
            frame,
            revision,
            ended,
            update,
            status: StatusWrite::Set(problem),
        }
    }

    fn edge(&mut self, id: NodeId) -> &mut MovieUiEdge {
        if !self.ui.contains_key(id) {
            self.ui.insert(id, MovieUiEdge::default());
        }
        self.ui.get_mut(id).unwrap()
    }

    fn release(&mut self, id: NodeId) {
        self.videos.remove(id);
        self.soundtracks.remove(id);
    }

    fn attach(&mut self, id: NodeId, path: &str) {
        if self.soundtracks.get(id).is_some_and(|s| s.path == path) {
            return;
        }
        self.soundtracks
            .insert(id, crate::video::spawn_movie_audio(path.to_string()));
    }
}

fn open_file(
    node: &Node,
    eval: &EvalContext,
    key: String,
    file: &str,
    requested: &str,
    playmode: &str,
) -> Result<Source, String> {
    if !Path::new(file).is_file() && otd_core::media::is_builtin_default(requested) {
        return Ok(Source::still_bundled(key));
    }
    if crate::video::is_still(file) {
        return Ok(Source::still(key, Path::new(file)));
    }
    match crate::video::probe(file) {
        Some(info) => {
            let start = playback::movie_open_start_index(node, eval, &info).max(0);
            let mut source = Source::file(key, file, info, start)?;
            let (hw, pre, cpus) = playback::movie_decode_tuning(node, eval);
            source.set_decode_tuning(hw, playback::movie_preread_frames(playmode, pre), cpus);
            Ok(source)
        }
        None if !Path::new(file).exists() => Err(format!("no file at {file}")),
        None if !crate::video::tools_installed() => Err(format!(
            "could not read {file} — {}",
            crate::video::missing_ffmpeg()
        )),
        None => Err(format!(
            "could not read {file} — not a video ffmpeg can decode"
        )),
    }
}
