use otd_core::indexmap::IndexMap;
use otd_core::{Connector, EvalContext, Family, Node, OpDef, Param};

use super::helpers::*;
use super::{PackedParams, Sizing, TopCook, TopSpec};

pub const TYPE_NAME: &str = "switchTOP";

pub(crate) fn input_index(node: &Node, eval: &EvalContext) -> Option<usize> {
    if node.op_type != TYPE_NAME {
        return None;
    }
    Some(
        node.param("index")
            .map(|p| p.eval(eval).as_f64().floor().max(0.0) as usize)
            .unwrap_or(0),
    )
}

pub(crate) fn output_size<F>(
    node: &Node,
    eval: &EvalContext,
    fallback: (u32, u32),
    input_at: F,
) -> Option<(u32, u32)>
where
    F: Fn(usize) -> Option<(u32, u32)>,
{
    if node.op_type != TYPE_NAME {
        return None;
    }
    let mode = node
        .param("outputresolution")
        .map(|p| p.eval(eval).as_str())
        .unwrap_or_else(|| "useinput".into());
    if matches!(mode.as_str(), "custom" | "fit" | "limit") {
        Some(super::helpers::filter_output_dimensions(node, eval, input_at).unwrap_or(fallback))
    } else {
        let index = input_index(node, eval).unwrap_or(0);
        Some(input_at(index).or_else(|| input_at(0)).unwrap_or(fallback))
    }
}

fn params() -> IndexMap<String, Param> {
    merge_common(params! {
        "index" => Param::float(0.0).with_label("Index").with_range(0.0, 31.0),
        "blend" => Param::bool(false).with_label("Blend"),
    })
}

fn pack(n: &Node, c: &EvalContext) -> PackedParams {
    [
        [f(n, c, "index"), b(n, c, "blend"), 0.0, 0.0],
        [0.0; 4],
        [0.0; 4],
        [0.0; 4],
    ]
}

pub fn spec() -> TopSpec {
    TopSpec {
        def: OpDef {
            type_name: TYPE_NAME,
            input_families: &[],
            label: "Switch",
            family: Family::Top,
            inputs: &["in1", "in2", "in3", "in4"],
            summary: "Select one of its inputs by index, optionally blending.",
            time_dependent: false,
            params,
            connector: Connector::None,
        },
        shader: include_str!("shader.wgsl"),
        sizing: Sizing::Input0,
        two_pass: false,
        dynamic_shader: false,
        pack,
        cook: TopCook::Shader,
    }
}
