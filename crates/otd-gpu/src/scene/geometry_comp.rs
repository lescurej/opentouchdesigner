use otd_core::{EvalContext, Family, Graph, NodeId};

use super::GEOMETRY;

pub fn is_geometry_comp(op_type: &str) -> bool {
    op_type == GEOMETRY || op_type == "geotextCOMP"
}

pub fn presented_sop(graph: &Graph, geo: NodeId) -> Option<NodeId> {
    presented_sop_ctx(graph, geo, &EvalContext::default())
}

pub fn presented_sop_ctx(graph: &Graph, geo: NodeId, ctx: &EvalContext) -> Option<NodeId> {
    let node = graph.get(geo)?;
    if node.op_type == "geotextCOMP" {
        return Some(geo);
    }
    if node.op_type != GEOMETRY {
        return None;
    }
    let cloning = node
        .param("enablecloning")
        .map(|p| p.eval(ctx).as_bool())
        .unwrap_or(false);
    if cloning {
        let clone = node
            .param("clone")
            .map(|p| p.eval(ctx).as_str())
            .unwrap_or_default();
        if !clone.trim().is_empty() {
            if let Some(src) = resolve_geo_ref(graph, geo, clone.trim()) {
                if src != geo {
                    if is_geometry_comp(&graph.node(src).op_type) {
                        return presented_sop_ctx(graph, src, ctx);
                    }
                    if graph.node(src).family == Family::Sop {
                        return Some(src);
                    }
                }
            }
        }
    }
    let raw = node
        .param("sop")
        .map(|p| p.eval(ctx).as_str())
        .unwrap_or_default();
    if !raw.trim().is_empty() {
        return resolve_geo_ref(graph, geo, raw.trim());
    }
    let sops: Vec<NodeId> = graph
        .children(geo)
        .iter()
        .copied()
        .filter(|&id| graph.node(id).family == Family::Sop)
        .collect();
    sops.iter()
        .copied()
        .find(|&id| graph.node(id).flags.render)
        .or_else(|| sops.iter().copied().find(|&id| graph.node(id).flags.viewer))
        .or_else(|| {
            graph
                .connector_ops(geo, otd_core::Connector::Out)
                .into_iter()
                .find(|&id| graph.node(id).family == Family::Sop)
        })
        .or_else(|| sops.last().copied())
}

pub fn geometry_comp_dependencies(graph: &Graph, geo: NodeId) -> Vec<NodeId> {
    geometry_comp_dependencies_ctx(graph, geo, &EvalContext::default())
}

pub fn geometry_comp_dependencies_ctx(
    graph: &Graph,
    geo: NodeId,
    ctx: &EvalContext,
) -> Vec<NodeId> {
    let mut deps = Vec::new();
    if let Some(sop) = presented_sop_ctx(graph, geo, ctx) {
        deps.push(sop);
    }
    let Some(node) = graph.get(geo) else {
        return deps;
    };
    for key in [
        "material",
        "instancechop",
        "instancetop",
        "clone",
        "lookat",
        "parentobj",
    ] {
        let path = node
            .param(key)
            .map(|p| p.eval(ctx).as_str())
            .unwrap_or_default();
        if path.trim().is_empty() {
            continue;
        }
        if let Some(id) = resolve_geo_ref(graph, geo, path.trim()) {
            if !deps.contains(&id) {
                deps.push(id);
            }
        }
    }
    for &child in graph.children(geo) {
        if graph
            .get(child)
            .is_some_and(|n| is_geometry_comp(&n.op_type))
            && !deps.contains(&child)
        {
            deps.push(child);
        }
    }
    deps
}

fn resolve_geo_ref(graph: &Graph, geo: NodeId, path: &str) -> Option<NodeId> {
    let path = path.trim().trim_start_matches("./");
    if path.starts_with('/') {
        return graph.find(path);
    }
    if !path.contains('/') && path != ".." {
        if let Some(&id) = graph
            .children(geo)
            .iter()
            .find(|&&c| graph.node(c).name == path)
        {
            return Some(id);
        }
    }
    graph.find_from(geo, path)
}
