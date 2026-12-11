use otd_core::{ChannelView, CookContext, CookError, EvalContext, Node, NodeId};

use crate::ops::{self, ChopPicture};

use super::super::TopEngine;
use super::super::dispatch::{Pass, PipelineRef};

impl TopEngine {
    pub(crate) fn present_chop(
        &mut self,
        id: NodeId,
        ctx: &CookContext,
        eval: &EvalContext,
        node: &Node,
        channels: Option<ChannelView<'_>>,
        label: &str,
    ) -> Result<(), CookError> {
        let format = self.resolve_format(id, node, eval, None);
        match ops::chop_picture(node, eval, channels) {
            ChopPicture::Empty => {
                self.ensure_output(id, 1, 1, format);
                self.clear_to_black(id, ctx, label)
            }
            ChopPicture::Texels {
                width,
                height,
                bytes,
            } => {
                self.upload_pixels(
                    id,
                    width,
                    height,
                    wgpu::TextureFormat::Rgba16Float,
                    &bytes,
                    u64::MAX,
                );
                self.ensure_output(id, width, height, format);
                let source_view = self.nodes[id].upload.as_ref().unwrap().view.clone();
                let out = self.nodes[id].output.as_ref().unwrap().view.clone();
                let uniforms = self.uniforms(width, height, ctx, ops::NO_PARAMS);
                let buf = self.write_uniform(id, 0, uniforms);
                let dummy = self.dummy.clone();
                self.run_pass(Pass {
                    label,
                    pipeline: PipelineRef::Builtin(ops::NULL),
                    target: &out,
                    uniform: &buf,
                    in0: &source_view,
                    in1: &dummy,
                    nearest: true,
                    format,
                })
            }
        }
    }
}
