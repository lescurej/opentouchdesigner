use otd_core::{CookContext, CookOutput, EvalContext, Graph, NodeId};

use crate::ops;

use super::super::dispatch::{Pass, PipelineRef};
use super::super::{FALLBACK_SIZE, TopEngine};
use crate::texture::TopTexture;

impl TopEngine {
    pub(crate) fn cook_feedback(
        &mut self,
        graph: &Graph,
        id: NodeId,
        node: &otd_core::Node,
        eval: &EvalContext,
    ) -> Result<CookOutput, otd_core::CookError> {
        let Some(target) = ops::feedback_target(graph, id) else {
            let format = self.resolve_format(id, node, eval, None);
            self.ensure_output(id, FALLBACK_SIZE.0, FALLBACK_SIZE.1, format);
            return Ok(CookOutput::Updated);
        };
        let inherited = self
            .nodes
            .get(target)
            .and_then(|n| n.output.as_ref())
            .map(|t| (t.key.width, t.key.height, t.key.format));
        let (width, height, inherit) =
            inherited.unwrap_or((FALLBACK_SIZE.0, FALLBACK_SIZE.1, crate::texture::TOP_FORMAT));
        let format = self.resolve_format(id, node, eval, Some(inherit));
        self.ensure_output(id, width, height, format);
        self.pending_feedback.push((id, target));
        Ok(CookOutput::Updated)
    }

    pub(crate) fn apply_feedback_snapshots(&mut self) {
        let jobs: Vec<(NodeId, TopTexture, wgpu::TextureView, wgpu::TextureFormat)> = self
            .feedback_snapshot
            .iter()
            .filter_map(|(id, snap)| {
                let out = self.nodes.get(id)?.output.as_ref()?;
                if snap.key.width != out.key.width || snap.key.height != out.key.height {
                    return None;
                }
                Some((id, snap.clone(), out.view.clone(), out.key.format))
            })
            .collect();
        for (id, snap, out_view, format) in jobs {
            let uniforms = self.uniforms(
                snap.key.width,
                snap.key.height,
                &CookContext::default(),
                ops::NO_PARAMS,
            );
            let buf = self.write_uniform(id, 0, uniforms);
            let dummy = self.dummy.clone();
            let _ = self.run_pass(Pass {
                label: "feedback apply",
                pipeline: PipelineRef::Builtin(ops::NULL),
                target: &out_view,
                uniform: &buf,
                in0: &snap.view,
                in1: &dummy,
                nearest: false,
                format,
            });
        }
    }

    pub(crate) fn hold_for_next_frame(&mut self, id: NodeId, target: NodeId) {
        let Some(src) = self
            .nodes
            .get(target)
            .and_then(|n| n.output.as_ref())
            .cloned()
        else {
            return;
        };
        let format = self.output_format(id);
        self.ensure_output(id, src.key.width, src.key.height, format);
        let snap_format = src.key.format;
        let snap = self
            .feedback_snapshot
            .get(id)
            .filter(|t| {
                t.key.width == src.key.width
                    && t.key.height == src.key.height
                    && t.key.format == snap_format
            })
            .cloned()
            .unwrap_or_else(|| {
                self.pool
                    .acquire(&self.ctx.device, src.key.width, src.key.height, snap_format)
            });
        let uniforms = self.uniforms(
            src.key.width,
            src.key.height,
            &CookContext::default(),
            ops::NO_PARAMS,
        );
        let buf = self.write_uniform(id, 0, uniforms);
        let dummy = self.dummy.clone();
        let _ = self.run_pass(Pass {
            label: "feedback hold",
            pipeline: PipelineRef::Builtin(ops::NULL),
            target: &snap.view,
            uniform: &buf,
            in0: &src.view,
            in1: &dummy,
            nearest: false,
            format: snap_format,
        });
        self.feedback_snapshot.insert(id, snap);
    }
}
