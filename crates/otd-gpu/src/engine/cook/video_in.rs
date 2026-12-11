use std::sync::Arc;

use otd_core::{CookContext, CookError, CookOutput, EvalContext, Graph, Node, NodeId};

use crate::ops::{self, MovieRead, StatusWrite};
use crate::scene::Scene;
use crate::video::Frame;

use super::super::dispatch::{Pass, PipelineRef, video_in_idle, video_in_kind};
use super::super::{NodeGpu, TopEngine, Upload, VideoInKind};

struct Decoded<'a> {
    label: &'a str,
    format: wgpu::TextureFormat,
    fallback: (u32, u32),
    frame: Option<Arc<Frame>>,
    revision: u64,
    ended: bool,
    update: bool,
}

impl TopEngine {
    pub(crate) fn cook_movie_file(
        &mut self,
        graph: &Graph,
        id: NodeId,
        ctx: &CookContext,
        eval: &EvalContext,
        scene: Option<&dyn Scene>,
        label: &str,
    ) -> Result<CookOutput, CookError> {
        let node = graph.get(id).ok_or(CookError::NoSuchNode)?;
        let format = self.resolve_format(id, node, eval, None);
        let fallback = ops::generator_size(node, eval);
        let read = {
            let mut session = ops::MovieCook {
                videos: &mut self.videos,
                soundtracks: &mut self.soundtracks,
                ui: &mut self.movie_ui,
            };
            session.read(graph, id, node, ctx, eval, scene)
        };
        match read {
            MovieRead::FallbackBlack { status } => {
                self.write_status(id, status);
                self.ensure_output(id, fallback.0, fallback.1, format);
                self.clear_to_black(id, ctx, label)
                    .map(|_| CookOutput::Updated)
            }
            MovieRead::Picture {
                frame,
                revision,
                ended,
                update,
                status,
            } => {
                self.write_status(id, status);
                self.present_decoded(
                    id,
                    ctx,
                    eval,
                    node,
                    Decoded {
                        label,
                        format,
                        fallback,
                        frame: Some(frame),
                        revision,
                        ended,
                        update,
                    },
                )
            }
        }
    }

    pub(crate) fn cook_video(
        &mut self,
        graph: &Graph,
        id: NodeId,
        ctx: &CookContext,
        eval: &EvalContext,
        label: &str,
    ) -> Result<CookOutput, CookError> {
        let node = graph.get(id).ok_or(CookError::NoSuchNode)?;
        let format = self.resolve_format(id, node, eval, None);
        let kind = video_in_kind(&node.op_type).expect("cook_video on a video TOP");
        let get = |key: &str| node.param(key).map(|p| p.eval(eval));
        let fallback = ops::generator_size(node, eval);

        let (key, file) = match kind {
            VideoInKind::Camera => ops::camera_endpoint(node, eval, fallback),
            VideoInKind::Screen => ops::screen_endpoint(node, eval, fallback),
            VideoInKind::Stream => ops::stream_endpoint(node, eval),
        };

        let active = get("active").map(|v| v.as_bool()).unwrap_or(true);
        if !active || video_in_idle(kind, &file) {
            self.release_video(id);
            self.set_node_status(id, None);
            self.ensure_output(id, fallback.0, fallback.1, format);
            return self
                .clear_to_black(id, ctx, label)
                .map(|_| CookOutput::Updated);
        }

        if self.videos.get(id).map(|s| s.key.as_str()) != Some(key.as_str()) {
            self.release_video(id);
            let opened = match kind {
                VideoInKind::Camera => ops::camera_open(key.clone(), &file, fallback, node, eval),
                VideoInKind::Screen => ops::screen_open(key.clone(), &file, fallback, node, eval),
                VideoInKind::Stream => ops::stream_open(key.clone(), &file),
            };
            match opened {
                Ok(source) => {
                    self.set_node_status(id, None);
                    self.videos.insert(id, source);
                }
                Err(e) => {
                    self.set_node_status(id, Some(e));
                    self.ensure_output(id, fallback.0, fallback.1, format);
                    return self
                        .clear_to_black(id, ctx, label)
                        .map(|_| CookOutput::Updated);
                }
            }
        }

        let update = get("updateimage").map(|v| v.as_bool()).unwrap_or(true);
        let frame = self.videos[id].advance(&file, 0).cloned();
        let revision = self.videos[id].revision;
        self.set_node_status(id, self.videos[id].problem());
        self.present_decoded(
            id,
            ctx,
            eval,
            node,
            Decoded {
                label,
                format,
                fallback,
                frame,
                revision,
                ended: false,
                update,
            },
        )
    }

    fn write_status(&mut self, id: NodeId, status: StatusWrite) {
        if let StatusWrite::Set(text) = status {
            self.set_node_status(id, text);
        }
    }

    fn present_decoded(
        &mut self,
        id: NodeId,
        ctx: &CookContext,
        eval: &EvalContext,
        node: &Node,
        decoded: Decoded<'_>,
    ) -> Result<CookOutput, CookError> {
        let Decoded {
            label,
            format,
            fallback,
            frame,
            revision,
            ended,
            update,
        } = decoded;
        let Some(frame) = frame else {
            self.ensure_output(id, fallback.0, fallback.1, format);
            return self
                .clear_to_black(id, ctx, label)
                .map(|_| CookOutput::Updated);
        };

        let out_size = ops::movie_output_dimensions(node, eval, (frame.width, frame.height));
        if ended {
            self.ensure_output(id, out_size.0, out_size.1, format);
            return self
                .clear_to_black(id, ctx, label)
                .map(|_| CookOutput::Updated);
        }

        let same_frame = self.nodes[id]
            .upload
            .as_ref()
            .is_some_and(|u| u.revision == revision)
            && self.nodes[id].output.is_some();
        if same_frame {
            return Ok(CookOutput::Unchanged);
        }

        if update || self.nodes[id].upload.is_none() {
            self.upload_frame(id, &frame, revision);
        }

        if self.nodes[id].upload.is_none() {
            self.ensure_output(id, out_size.0, out_size.1, format);
            return self
                .clear_to_black(id, ctx, label)
                .map(|_| CookOutput::Updated);
        }

        self.ensure_output(id, out_size.0, out_size.1, format);
        let source_view = self.nodes[id].upload.as_ref().unwrap().view.clone();
        let out = self.nodes[id].output.as_ref().unwrap().view.clone();
        let nearest = ops::movie_sampler_nearest(node, eval);
        let use_fit = out_size != (frame.width, frame.height);
        let params = if use_fit {
            let mut p = ops::NO_PARAMS;
            p[0][0] = ops::movie_fit_mode(node, eval);
            p
        } else {
            ops::NO_PARAMS
        };
        let uniforms = self.uniforms(out_size.0, out_size.1, ctx, params);
        let buf = self.write_uniform(id, 0, uniforms);
        let dummy = self.dummy.clone();
        let pipeline = if use_fit {
            PipelineRef::Builtin("fitTOP")
        } else {
            PipelineRef::Builtin(ops::NULL)
        };
        self.run_pass(Pass {
            label,
            pipeline,
            target: &out,
            uniform: &buf,
            in0: &source_view,
            in1: &dummy,
            nearest,
            format,
        })
        .map(|_| CookOutput::Updated)
    }

    pub(crate) fn upload_frame(&mut self, id: NodeId, frame: &crate::video::Frame, revision: u64) {
        self.upload_pixels(
            id,
            frame.width,
            frame.height,
            wgpu::TextureFormat::Rgba8Unorm,
            &frame.pixels,
            revision,
        );
    }
    pub(crate) fn upload_pixels(
        &mut self,
        id: NodeId,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
        bytes: &[u8],
        revision: u64,
    ) {
        let (width, height) = (width.max(1), height.max(1));
        if !self.nodes.contains_key(id) {
            self.nodes.insert(id, NodeGpu::default());
        }
        let reusable = self
            .nodes
            .get(id)
            .and_then(|entry| {
                entry
                    .upload
                    .as_ref()
                    .map(|u| u.width == width && u.height == height && u.format == format)
            })
            .unwrap_or(false);
        if reusable
            && revision != u64::MAX
            && self.nodes[id]
                .upload
                .as_ref()
                .is_some_and(|u| u.revision == revision)
        {
            return;
        }
        if !reusable {
            let texture = self.ctx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("otd upload"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            self.nodes[id].upload = Some(Upload {
                texture,
                view,
                width,
                height,
                format,
                revision: u64::MAX,
            });
        }
        let bytes_per_texel = format.block_copy_size(None).unwrap_or(4);
        let upload = self.nodes[id].upload.as_mut().unwrap();
        upload.revision = revision;
        self.ctx.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &upload.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * bytes_per_texel),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
    }
}
