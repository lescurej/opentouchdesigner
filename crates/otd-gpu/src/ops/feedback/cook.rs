use otd_core::{EvalContext, Graph, NodeId};

pub(crate) fn target(graph: &Graph, id: NodeId) -> Option<NodeId> {
    target_ctx(graph, id, &EvalContext::default())
}

pub(crate) fn target_ctx(graph: &Graph, id: NodeId, eval: &EvalContext) -> Option<NodeId> {
    let node = graph.get(id)?;
    let path = node.param("target")?.eval(eval).as_str();
    let path = path.trim();
    if path.is_empty() {
        return None;
    }
    let found = graph.find_from(id, path).filter(|t| *t != id)?;
    otd_core::cook::resolve_bypass(graph, found)
}
