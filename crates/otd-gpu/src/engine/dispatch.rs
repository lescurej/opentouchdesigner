use otd_core::{
    CookContext, CookError, CookOutput, Cooker, Crossings, EvalContext, Graph, Node, NodeId,
};

use crate::ops::{self, Sizing, TopCook, TopSpec};
use crate::scene::Scene;

use super::{FALLBACK_SIZE, TopEngine, VideoInKind};

pub(crate) fn video_in_kind(op_type: &str) -> Option<VideoInKind> {
    match op_type {
        ops::VIDEO_DEVICE_IN => Some(VideoInKind::Camera),
        ops::SCREEN_GRAB => Some(VideoInKind::Screen),
        ops::VIDEO_STREAM_IN => Some(VideoInKind::Stream),
        _ => None,
    }
}

pub(crate) fn video_in_idle(kind: VideoInKind, source: &str) -> bool {
    match kind {
        VideoInKind::Stream => ops::stream_idle(source),
        VideoInKind::Camera | VideoInKind::Screen => false,
    }
}

pub(crate) enum PipelineRef<'a> {
    Builtin(&'a str),
    Key(&'a str),
}

pub(crate) struct Pass<'a> {
    pub(crate) label: &'a str,
    pub(crate) pipeline: PipelineRef<'a>,
    pub(crate) target: &'a wgpu::TextureView,
    pub(crate) uniform: &'a wgpu::Buffer,
    pub(crate) in0: &'a wgpu::TextureView,
    pub(crate) in1: &'a wgpu::TextureView,
    pub(crate) nearest: bool,
    pub(crate) format: wgpu::TextureFormat,
}

struct ShaderCook<'a> {
    spec: &'a TopSpec,
    path: &'a str,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
}

pub(crate) struct FrameTarget<'a> {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) label: &'a str,
}

impl TopEngine {
    /// Cook one TOP with an explicit evaluation context.
    ///
    /// The context is passed in rather than derived from `ctx` because a
    /// parameter in Export mode has to resolve against the CHOP channels
    /// cooked this frame, and only the cross-family router knows about those.
    pub fn cook_node(
        &mut self,
        graph: &Graph,
        id: NodeId,
        ctx: &CookContext,
        eval: &EvalContext,
        scene: Option<&dyn Scene>,
        foreign: &Crossings,
    ) -> Result<(), CookError> {
        self.cook_top(graph, id, ctx, eval, scene, foreign)
            .map(|_| ())
    }
}

impl Cooker for TopEngine {
    fn extra_inputs(&self, graph: &Graph, id: NodeId) -> Vec<NodeId> {
        let Some(node) = graph.get(id) else {
            return Vec::new();
        };
        match ops::spec(&node.op_type).map(|spec| spec.cook) {
            Some(TopCook::Select) => ops::select_target(graph, id).into_iter().collect(),
            Some(TopCook::Feedback) => ops::feedback_target(graph, id).into_iter().collect(),
            Some(TopCook::Render) => ops::render_dependencies(graph, node),
            _ => Vec::new(),
        }
    }

    fn cook(
        &mut self,
        graph: &Graph,
        id: NodeId,
        ctx: &CookContext,
    ) -> Result<CookOutput, CookError> {
        // No CHOPs in sight: parameters resolve against time alone, and
        // there is no geometry to draw.
        let eval = ctx.eval_ctx();
        self.cook_top(graph, id, ctx, &eval, None, &Crossings::new())
    }
}

impl TopEngine {
    pub fn cook_top(
        &mut self,
        graph: &Graph,
        id: NodeId,
        ctx: &CookContext,
        eval: &EvalContext,
        scene: Option<&dyn Scene>,
        foreign: &Crossings,
    ) -> Result<CookOutput, CookError> {
        let node = graph.get(id).ok_or(CookError::NoSuchNode)?;
        let path = graph.path(id);
        // Parameters are evaluated knowing where they live, so `parent.x`
        // resolves against the right component.
        let eval = &EvalContext {
            path: Some(&path),
            ..*eval
        };

        // COMPs hold sub-networks; they have no texture of their own yet.
        if node.family != otd_core::Family::Top {
            return Ok(CookOutput::Updated);
        }

        let spec = ops::spec(&node.op_type)
            .ok_or_else(|| CookError::op(&path, format!("unknown TOP `{}`", node.op_type)))?;
        // ---- An In operator presents whatever is wired to its component from
        // outside. Nothing else in the engine has to know about components.
        if node.connector == otd_core::Connector::In {
            let source = graph.connector_source(id);
            return self
                .blit_from(graph, id, source, ctx, eval, &path)
                .map(|_| CookOutput::Updated);
        }

        match spec.cook {
            TopCook::Feedback => return self.cook_feedback(graph, id, node, eval),
            TopCook::Analyze => {
                return self.present_analyze(graph, id, ctx, eval, node, &path);
            }
            TopCook::Select => {
                return self
                    .blit_from(
                        graph,
                        id,
                        ops::select_target_ctx(graph, id, eval),
                        ctx,
                        eval,
                        &path,
                    )
                    .map(|_| CookOutput::Updated);
            }
            TopCook::ChopToTop => {
                let channels = foreign
                    .first()
                    .and_then(|c| c.as_ref())
                    .and_then(|c| c.as_channels());
                return self
                    .present_chop(id, ctx, eval, node, channels, &path)
                    .map(|_| CookOutput::Updated);
            }
            TopCook::MovieIn => return self.cook_movie_file(graph, id, ctx, eval, scene, &path),
            TopCook::VideoIn => return self.cook_video(graph, id, ctx, eval, &path),
            TopCook::MovieOut => {
                return self
                    .cook_movie_out_top(graph, id, ctx, eval, node, &path)
                    .map(|_| CookOutput::Updated);
            }
            TopCook::Cache
                if ops::cache_holds(node, eval)
                    && self.nodes.get(id).is_some_and(|n| n.output.is_some()) =>
            {
                return Ok(CookOutput::Unchanged);
            }
            TopCook::Cache | TopCook::Shader | TopCook::Ramp | TopCook::Text | TopCook::Render => {}
        }

        let (width, height, inherit) = self.resolve_extent(spec, graph, id, node, eval);
        let format = self.resolve_format(id, node, eval, inherit);
        self.ensure_output(id, width, height, format);

        match spec.cook {
            TopCook::Ramp => self
                .present_ramp(
                    id,
                    ctx,
                    node,
                    eval,
                    FrameTarget {
                        width,
                        height,
                        label: &path,
                    },
                )
                .map(|_| CookOutput::Updated),
            TopCook::Text => {
                self.present_text(
                    id,
                    ctx,
                    eval,
                    node,
                    FrameTarget {
                        width,
                        height,
                        label: &path,
                    },
                )?;
                Ok(CookOutput::Updated)
            }
            TopCook::Render => self
                .cook_render(graph, id, ctx, eval, scene, width, height)
                .map(|_| CookOutput::Updated),
            TopCook::Shader | TopCook::Cache => self.cook_shader(
                graph,
                id,
                ctx,
                eval,
                node,
                ShaderCook {
                    spec,
                    path: &path,
                    width,
                    height,
                    format,
                },
            ),
            TopCook::Feedback
            | TopCook::Analyze
            | TopCook::Select
            | TopCook::ChopToTop
            | TopCook::MovieIn
            | TopCook::VideoIn
            | TopCook::MovieOut => Ok(CookOutput::Updated),
        }
    }

    fn resolve_extent(
        &self,
        spec: &TopSpec,
        graph: &Graph,
        id: NodeId,
        node: &Node,
        eval: &EvalContext,
    ) -> (u32, u32, Option<wgpu::TextureFormat>) {
        let (width, height) = if let Some(size) =
            ops::switch_output_size(node, eval, FALLBACK_SIZE, |idx| {
                self.input_size(graph, id, idx)
            }) {
            size
        } else {
            match spec.sizing {
                Sizing::Params => ops::generator_size(node, eval),
                Sizing::Input0 => {
                    ops::filter_output_dimensions(node, eval, |idx| self.input_size(graph, id, idx))
                        .unwrap_or(FALLBACK_SIZE)
                }
                Sizing::Input0OrParams => self
                    .input_size(graph, id, 0)
                    .unwrap_or_else(|| ops::generator_size(node, eval)),
                Sizing::Referenced => FALLBACK_SIZE,
            }
        };
        let inherit = if let Some(index) = ops::switch_input_index(node, eval) {
            self.input_format(graph, id, index)
                .or_else(|| self.input_format(graph, id, 0))
        } else {
            self.input_format(graph, id, 0)
        };
        (width, height, inherit)
    }

    fn cook_shader(
        &mut self,
        graph: &Graph,
        id: NodeId,
        ctx: &CookContext,
        eval: &EvalContext,
        node: &Node,
        cook: ShaderCook<'_>,
    ) -> Result<CookOutput, CookError> {
        let ShaderCook {
            spec,
            path,
            width,
            height,
            format,
        } = cook;
        let mut pipeline_key: Option<String> = None;
        if spec.dynamic_shader {
            let (source, is_glsl) = ops::shader_source(node, eval);
            let format_tag = format!(":{}", crate::texture::format_tag(format));
            match self.user_pipeline(&source, is_glsl, format) {
                Ok(key) => {
                    let entry = self.ensure_node_mut(id)?;
                    entry.shader_error = None;
                    entry.shader_key = Some(key.clone());
                    pipeline_key = Some(key);
                }
                Err(e) => {
                    let entry = self.ensure_node_mut(id)?;
                    entry.shader_error = Some(e);
                    // Hold the last shader that worked, so an edit in progress
                    // does not black out a running patch.
                    pipeline_key = entry
                        .shader_key
                        .clone()
                        .filter(|key| key.ends_with(&format_tag));
                    if pipeline_key.is_none() {
                        return Ok(CookOutput::Updated);
                    }
                }
            }
        }

        let params = spec.pack_params(node, eval);
        let base = self.uniforms(width, height, ctx, params);
        let nearest = node
            .param("filter")
            .map(|p| p.eval(eval).as_str() == "nearest")
            .unwrap_or(false)
            || ops::movie_sampler_nearest(node, eval);

        let in0 = self.input_view(graph, id, 0);
        let in1 = self.input_view(graph, id, 1);
        let out = self.nodes[id].output.as_ref().unwrap().view.clone();
        let type_name = spec.def.type_name;

        if spec.two_pass {
            // Horizontal into scratch, vertical into the output.
            let scratch = self.pool.acquire(&self.ctx.device, width, height, format);
            let scratch_view = scratch.view.clone();
            self.scratch.push(scratch);
            let dummy = self.dummy.clone();

            let mut first = base;
            first.params[0][1] = 0.0;
            let buf0 = self.write_uniform(id, 0, first);
            self.run_pass(Pass {
                label: path,
                pipeline: PipelineRef::Builtin(type_name),
                target: &scratch_view,
                uniform: &buf0,
                in0: &in0,
                in1: &dummy,
                nearest,
                format,
            })?;

            let mut second = base;
            second.params[0][1] = 1.0;
            let buf1 = self.write_uniform(id, 1, second);
            self.run_pass(Pass {
                label: path,
                pipeline: PipelineRef::Builtin(type_name),
                target: &out,
                uniform: &buf1,
                in0: &scratch_view,
                in1: &dummy,
                nearest,
                format,
            })
        } else {
            let buf = self.write_uniform(id, 0, base);
            let pipeline = match &pipeline_key {
                Some(key) => PipelineRef::Key(key.as_str()),
                None => PipelineRef::Builtin(type_name),
            };
            self.table_override = pipeline_key
                .as_ref()
                .and_then(|key| self.const_tables.get(key).cloned());
            let ran = self.run_pass(Pass {
                label: path,
                pipeline,
                target: &out,
                uniform: &buf,
                in0: &in0,
                in1: &in1,
                nearest,
                format,
            });
            let passes = node
                .param("isfpasses")
                .map(|p| p.eval(eval).as_i64())
                .unwrap_or(1)
                .max(1) as usize;
            if ran.is_ok() && passes > 1 {
                if let Some(key) = pipeline_key.clone() {
                    let (source, is_glsl) = ops::shader_source(node, eval);
                    let mut prev = out.clone();
                    for pass_i in 1..passes {
                        let rewritten = source.replace(
                            "#define PASSINDEX 0",
                            &format!("#define PASSINDEX {pass_i}"),
                        );
                        let pass_key = self
                            .user_pipeline(&rewritten, is_glsl, format)
                            .unwrap_or_else(|_| key.clone());
                        let scratch = self.pool.acquire(&self.ctx.device, width, height, format);
                        let scratch_view = scratch.view.clone();
                        let buf = self.write_uniform(id, pass_i, base);
                        let last = pass_i + 1 == passes;
                        let _ = self.run_pass(Pass {
                            label: path,
                            pipeline: PipelineRef::Key(&pass_key),
                            target: if last { &out } else { &scratch_view },
                            uniform: &buf,
                            in0: &prev,
                            in1: &in1,
                            nearest,
                            format,
                        });
                        if !last {
                            prev = scratch_view;
                        }
                        self.scratch.push(scratch);
                    }
                }
            }
            self.table_override = None;
            ran
        }
        .map(|_| CookOutput::Updated)
    }
}
