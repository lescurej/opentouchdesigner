use otd_core::indexmap::IndexMap;
use otd_core::{Connector, EvalContext, Family, Graph, Node, NodeId, OpDef, Param};

use super::helpers::*;
use super::{NULL_SHADER, PackedParams, Sizing, TopCook, TopSpec};

pub const TYPE_NAME: &str = "selectTOP";

pub const SELECT: &str = TYPE_NAME;

pub(crate) fn target(graph: &Graph, id: NodeId) -> Option<NodeId> {
    target_ctx(graph, id, &EvalContext::default())
}

pub(crate) fn target_ctx(graph: &Graph, id: NodeId, eval: &EvalContext) -> Option<NodeId> {
    let node = graph.get(id)?;
    let path = node.param("top")?.eval(eval).as_str();
    let path = path.trim();
    if path.is_empty() {
        return None;
    }
    graph.find_from(id, path).filter(|t| *t != id)
}

fn params() -> IndexMap<String, Param> {
    merge_common(params! {
        "top" => Param::str("").with_label("TOP").as_path_ref(),
    })
}

fn pack(_n: &Node, _c: &EvalContext) -> PackedParams {
    [[0.0; 4]; 4]
}

pub fn spec() -> TopSpec {
    TopSpec {
        def: OpDef {
            type_name: TYPE_NAME,
            input_families: &[],
            label: "Select",
            family: Family::Top,
            inputs: &[],
            summary: "This frame's output of another TOP, by path.",
            time_dependent: false,
            params,
            connector: Connector::None,
        },
        shader: NULL_SHADER,
        sizing: Sizing::Referenced,
        two_pass: false,
        dynamic_shader: false,
        pack,
        cook: TopCook::Select,
    }
}
