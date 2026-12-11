use otd_core::{CookContext, CookError, EvalContext, Graph, NodeId};

use crate::ops::{self};

use super::super::dispatch::{Pass, PipelineRef};
use super::super::{FALLBACK_SIZE, TopEngine};

impl TopEngine {
    pub(crate) fn clear_to_black(
        &mut self,
        id: NodeId,
        ctx: &CookContext,
        label: &str,
    ) -> Result<(), CookError> {
        let (w, h) = {
            let out = self.nodes[id].output.as_ref().unwrap();
            (out.key.width, out.key.height)
        };
        let out = self.nodes[id].output.as_ref().unwrap().view.clone();
        let uniforms = self.uniforms(w, h, ctx, ops::NO_PARAMS);
        let buf = self.write_uniform(id, 0, uniforms);
        let dummy = self.dummy.clone();
        self.run_pass(Pass {
            label,
            pipeline: PipelineRef::Builtin(ops::NULL),
            target: &out,
            uniform: &buf,
            in0: &dummy,
            in1: &dummy,
            nearest: false,
            format: self.output_format(id),
        })
    }
    pub(crate) fn blit_from(
        &mut self,
        graph: &Graph,
        id: NodeId,
        source: Option<NodeId>,
        ctx: &CookContext,
        eval: &EvalContext,
        label: &str,
    ) -> Result<(), CookError> {
        let src = source
            .filter(|s| *s != id)
            .and_then(|s| self.output(graph, s))
            .cloned();
        let Some(node) = graph.get(id) else {
            return Err(CookError::NoSuchNode);
        };
        let Some(src) = src else {
            // Nothing to read yet: keep a black frame so downstream operators
            // still have something to sample.
            let format = self.resolve_format(id, node, eval, None);
            self.ensure_output(id, FALLBACK_SIZE.0, FALLBACK_SIZE.1, format);
            return Ok(());
        };
        let format = self.resolve_format(id, node, eval, Some(src.key.format));
        self.ensure_output(id, src.key.width, src.key.height, format);
        let out = self.nodes[id].output.as_ref().unwrap().view.clone();
        let uniforms = self.uniforms(src.key.width, src.key.height, ctx, ops::NO_PARAMS);
        let buf = self.write_uniform(id, 0, uniforms);
        let dummy = self.dummy.clone();
        self.run_pass(Pass {
            label,
            pipeline: PipelineRef::Builtin(ops::NULL),
            target: &out,
            uniform: &buf,
            in0: &src.view,
            in1: &dummy,
            nearest: false,
            format,
        })
    }
}
