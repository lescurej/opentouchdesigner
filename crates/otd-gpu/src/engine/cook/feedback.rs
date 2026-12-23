use otd_core::{CookOutput, EvalContext, Graph, NodeId};

use crate::ops;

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
        let Some(target) = ops::feedback_target_ctx(graph, id, eval) else {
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
        let jobs: Vec<(TopTexture, TopTexture)> = self
            .feedback_snapshot
            .iter()
            .filter_map(|(id, snap)| {
                let out = self.nodes.get(id)?.output.as_ref()?;
                if snap.key.width != out.key.width || snap.key.height != out.key.height {
                    return None;
                }
                Some((snap.clone(), out.clone()))
            })
            .collect();
        for (snap, out) in jobs {
            self.copy_texture(&snap, &out);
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
        self.copy_texture(&src, &snap);
        self.feedback_snapshot.insert(id, snap);
    }

    fn copy_texture(&mut self, src: &TopTexture, dst: &TopTexture) {
        let Some(encoder) = self.encoder.as_mut() else {
            return;
        };
        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &src.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: &dst.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d {
                width: src.key.width,
                height: src.key.height,
                depth_or_array_layers: 1,
            },
        );
    }
}
