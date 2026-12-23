use otd_core::indexmap::IndexMap;
use otd_core::{Connector, EvalContext, Family, Graph, Node, NodeId, OpDef, Param};

use super::helpers::*;
use super::{Sizing, TopCook, TopSpec, NULL_SHADER};

pub const TYPE_NAME: &str = "renderTOP";

pub fn dependencies(graph: &Graph, node: &Node) -> Vec<NodeId> {
    dependencies_ctx(graph, node, &EvalContext::default())
}

pub fn dependencies_ctx(graph: &Graph, node: &Node, eval: &EvalContext) -> Vec<NodeId> {
    let Some(id) = graph
        .walk()
        .into_iter()
        .find(|&id| std::ptr::eq(graph.node(id), node))
    else {
        return Vec::new();
    };
    dependencies_for_ctx(graph, id, eval)
}

pub fn dependencies_for_ctx(
    graph: &Graph,
    id: NodeId,
    eval: &EvalContext,
) -> Vec<NodeId> {
    let node = graph.node(id);
    let root = node
        .param("geometry")
        .map(|p| p.eval(eval).as_str())
        .unwrap_or_default();
    let start = if root.trim().is_empty() {
        Some(graph.root())
    } else {
        graph
            .find(root.trim())
            .or_else(|| graph.find_from(id, root.trim()))
    };
    let Some(start) = start else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let mut stack = vec![start];
    while let Some(cur) = stack.pop() {
        let Some(n) = graph.get(cur) else { continue };
        if n.op_type == crate::scene::GEOMETRY || n.op_type == "geotextCOMP" {
            found.push(cur);
        }
        stack.extend(n.children.iter().copied());
    }
    found
}

fn params_render() -> IndexMap<String, Param> {
    with_res(params! {
        "geometry" => Param::str("").with_label("Geometry").as_path_ref(),
        "camera" => Param::str("").with_label("Camera").as_path_ref(),
        "light" => Param::str("").with_label("Light").as_path_ref(),
        "background" => Param::rgba([0.0, 0.0, 0.0, 1.0]).with_label("Background"),
        "ambient" => Param::float(0.12).with_label("Ambient").with_range(0.0, 1.0),
        "wireframe" => Param::bool(false).with_label("Wireframe"),
        "cull" => Param::menu("back", &["back", "front", "none"]).with_label("Cull"),
        "output" => Param::menu("color", &["color", "depth"]).with_label("Output"),
        "depthnear" => Param::float(0.1).with_label("Depth Near").with_range(0.0, 1000.0),
        "depthfar" => Param::float(20.0).with_label("Depth Far").with_range(0.01, 10000.0),
    })
}

pub fn spec() -> TopSpec {
    TopSpec {
        def: OpDef {
            type_name: TYPE_NAME,
            input_families: &[],
            label: "Render",
            family: Family::Top,
            inputs: &[],
            summary: "Draws the 3D scene referenced by Geometry, Camera and Light.",
            time_dependent: true,
            params: params_render,
            connector: Connector::None,
        },
        shader: NULL_SHADER,
        sizing: Sizing::Params,
        two_pass: false,
        dynamic_shader: false,
        pack: pack_none,
        cook: TopCook::Render,
    }
}
