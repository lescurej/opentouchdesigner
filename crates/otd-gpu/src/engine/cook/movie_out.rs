use otd_core::{CookContext, CookError, EvalContext, Graph, NodeId};

use crate::ops::{self, MovieNote};

use super::super::dispatch::{Pass, PipelineRef};
use super::super::{FALLBACK_SIZE, MovieOutEdge, TopEngine};

impl TopEngine {
    pub(crate) fn cook_movie_out_top(
        &mut self,
        graph: &Graph,
        id: NodeId,
        ctx: &CookContext,
        eval: &EvalContext,
        node: &otd_core::Node,
        label: &str,
    ) -> Result<(), CookError> {
        let input_size = self.input_size(graph, id, 0).unwrap_or(FALLBACK_SIZE);
        let fit = ops::movie_frame_fit(node, eval, input_size);
        let format = self.resolve_format(id, node, eval, self.input_format(graph, id, 0));
        self.ensure_output(id, fit.width, fit.height, format);
        let in0 = self.input_view(graph, id, 0);
        let out = self.nodes[id].output.as_ref().unwrap().view.clone();
        let mut params = ops::NO_PARAMS;
        if fit.use_fit {
            params[0][0] = fit.mode;
        }
        let uniforms = self.uniforms(fit.width, fit.height, ctx, params);
        let buf = self.write_uniform(id, 0, uniforms);
        let dummy = self.dummy.clone();
        let pipeline = if fit.use_fit {
            PipelineRef::Builtin("fitTOP")
        } else {
            PipelineRef::Builtin(ops::NULL)
        };
        self.run_pass(Pass {
            label,
            pipeline,
            target: &out,
            uniform: &buf,
            in0: &in0,
            in1: &dummy,
            nearest: fit.nearest,
            format,
        })?;
        let output = self
            .nodes
            .get(id)
            .and_then(|n| n.output.as_ref().map(|t| (t.key.width, t.key.height)));
        let stills = self.movie_out_stills.get(id).copied().unwrap_or(0);
        if !self.movie_out_edge.contains_key(id) {
            self.movie_out_edge.insert(id, MovieOutEdge::default());
        }
        let note = {
            let engine = &mut *self;
            ops::movie_record(
                ops::MovieRecording {
                    edge: engine.movie_out_edge.get_mut(id).unwrap(),
                    recorders: &mut engine.recorders,
                    pending: &mut engine.pending_records,
                    seq: &mut engine.movie_out_seq,
                },
                id,
                node,
                eval,
                output,
                stills,
            )
        };
        if let MovieNote::Set(status) = note {
            self.set_node_status(id, status);
        }
        Ok(())
    }
}
