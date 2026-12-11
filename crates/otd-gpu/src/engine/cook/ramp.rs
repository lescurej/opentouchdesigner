use otd_core::{CookContext, CookError, EvalContext, Node, NodeId};

use crate::ops;

use super::super::TopEngine;
use super::super::dispatch::{FrameTarget, Pass, PipelineRef};

impl TopEngine {
    pub(crate) fn present_ramp(
        &mut self,
        id: NodeId,
        ctx: &CookContext,
        node: &Node,
        eval: &EvalContext,
        target: FrameTarget<'_>,
    ) -> Result<(), CookError> {
        let FrameTarget {
            width,
            height,
            label: path,
        } = target;
        let lut = ops::ramp_lut(node, eval, path);
        let params = ops::spec(&node.op_type).unwrap().pack_params(node, eval);
        self.upload_pixels(
            id,
            lut.width,
            lut.height,
            wgpu::TextureFormat::Rgba8Unorm,
            &lut.pixels,
            lut.revision,
        );
        let lut_view = self.nodes[id].upload.as_ref().unwrap().view.clone();
        let out = self.nodes[id].output.as_ref().unwrap().view.clone();
        let uniforms = self.uniforms(width, height, ctx, params);
        let buf = self.write_uniform(id, 0, uniforms);
        let dummy = self.dummy.clone();
        self.run_pass(Pass {
            label: path,
            pipeline: PipelineRef::Builtin("rampTOP"),
            target: &out,
            uniform: &buf,
            in0: &dummy,
            in1: &lut_view,
            nearest: false,
            format: self.output_format(id),
        })
    }
}
