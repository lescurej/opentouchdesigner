use otd_core::{CookContext, CookError, CookOutput, EvalContext, Graph, Node, NodeId};

use crate::ops::{self, AnalyzePlan};

use super::super::TopEngine;
use super::super::dispatch::{Pass, PipelineRef};

impl TopEngine {
    pub(crate) fn present_analyze(
        &mut self,
        graph: &Graph,
        id: NodeId,
        ctx: &CookContext,
        eval: &EvalContext,
        node: &Node,
        path: &str,
    ) -> Result<CookOutput, CookError> {
        let format = self.resolve_format(id, node, eval, self.input_format(graph, id, 0));
        let plan = ops::analyze_plan(node, eval, self.input_size(graph, id, 0));
        match plan {
            AnalyzePlan::Black => {
                self.ensure_output(id, 1, 1, format);
                self.clear_to_black(id, ctx, path)
                    .map(|_| CookOutput::Updated)
            }
            AnalyzePlan::Copy => {
                self.ensure_output(id, 1, 1, format);
                let out = self.nodes[id].output.as_ref().unwrap().view.clone();
                let src = self.input_view(graph, id, 0);
                let dummy = self.dummy.clone();
                let uniforms = self.uniforms(1, 1, ctx, ops::NO_PARAMS);
                let buf = self.write_uniform(id, 0, uniforms);
                self.run_pass(Pass {
                    label: path,
                    pipeline: PipelineRef::Builtin(ops::NULL),
                    target: &out,
                    uniform: &buf,
                    in0: &src,
                    in1: &dummy,
                    nearest: true,
                    format,
                })
                .map(|_| CookOutput::Updated)
            }
            AnalyzePlan::Reduce(steps) => {
                self.ensure_output(id, 1, 1, format);
                let out = self.nodes[id].output.as_ref().unwrap().view.clone();
                let dummy = self.dummy.clone();
                let mut src = self.input_view(graph, id, 0);
                for (slot, step) in steps.iter().enumerate() {
                    let last = step.last;
                    let target = if last {
                        out.clone()
                    } else {
                        let tex = self.pool.acquire(
                            &self.ctx.device,
                            step.dw.max(1),
                            step.dh.max(1),
                            format,
                        );
                        let view = tex.view.clone();
                        self.scratch.push(tex);
                        view
                    };
                    let mut params = ops::NO_PARAMS;
                    params[0] = [step.sw as f32, step.sh as f32, step.function, 0.0];
                    let uniforms = self.uniforms(step.dw.max(1), step.dh.max(1), ctx, params);
                    let buf = self.write_uniform(id, slot, uniforms);
                    self.run_pass(Pass {
                        label: path,
                        pipeline: PipelineRef::Builtin("analyzeTOP"),
                        target: &target,
                        uniform: &buf,
                        in0: &src,
                        in1: &dummy,
                        nearest: true,
                        format,
                    })?;
                    if !last {
                        src = target;
                    }
                }
                Ok(CookOutput::Updated)
            }
        }
    }
}
