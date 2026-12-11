use otd_core::{CookContext, CookError, EvalContext, Node, NodeId};

use crate::ops::{self, TextDraw};

use super::super::TopEngine;
use super::super::dispatch::{FrameTarget, Pass, PipelineRef};

impl TopEngine {
    pub(crate) fn present_text(
        &mut self,
        id: NodeId,
        ctx: &CookContext,
        eval: &EvalContext,
        node: &Node,
        target: FrameTarget<'_>,
    ) -> Result<(), CookError> {
        let FrameTarget {
            width,
            height,
            label,
        } = target;
        let previous = self.text_keys.get(id).cloned();
        let draw = ops::text_draw(
            &mut self.fonts,
            previous.as_deref(),
            node,
            eval,
            width,
            height,
            label,
        );
        match draw {
            TextDraw::Blank { status } => {
                self.text_keys.remove(id);
                self.set_node_status(id, status);
                self.clear_to_black(id, ctx, label)
            }
            TextDraw::Shade {
                upload,
                clear_status,
            } => {
                if let Some(coverage) = upload {
                    self.upload_pixels(
                        id,
                        coverage.width,
                        coverage.height,
                        wgpu::TextureFormat::Rgba8Unorm,
                        &coverage.pixels,
                        u64::MAX,
                    );
                    self.text_keys.insert(id, coverage.key);
                }
                if clear_status {
                    self.set_node_status(id, None);
                }
                let Some(source_view) = self.nodes[id].upload.as_ref().map(|u| u.view.clone())
                else {
                    return self.clear_to_black(id, ctx, label);
                };
                let params = ops::spec(&node.op_type).unwrap().pack_params(node, eval);
                let out = self.nodes[id].output.as_ref().unwrap().view.clone();
                let uniforms = self.uniforms(width, height, ctx, params);
                let buf = self.write_uniform(id, 0, uniforms);
                let dummy = self.dummy.clone();
                self.run_pass(Pass {
                    label,
                    pipeline: PipelineRef::Builtin(ops::TEXT),
                    target: &out,
                    uniform: &buf,
                    in0: &source_view,
                    in1: &dummy,
                    nearest: false,
                    format: self.output_format(id),
                })
            }
        }
    }
}
