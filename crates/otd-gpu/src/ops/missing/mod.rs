use otd_core::{Connector, Family, OpDef};

use super::helpers::{pack_none, params_none};
use super::{NULL_SHADER, Sizing, TopCook, TopSpec};

pub const TYPE_NAME: &str = otd_core::MISSING_TOP;

fn params() -> otd_core::indexmap::IndexMap<String, otd_core::Param> {
    let mut m = params_none();
    m.insert(
        otd_core::ORIGINAL_TYPE_PARAM.into(),
        otd_core::Param::str("").with_label("Missing Operator Type"),
    );
    m
}

pub fn spec() -> TopSpec {
    TopSpec {
        def: OpDef {
            type_name: TYPE_NAME,
            input_families: &[],
            label: "Missing",
            family: Family::Top,
            inputs: &["in"],
            summary: "Placeholder for an unknown or removed TOP.",
            time_dependent: false,
            params,
            connector: Connector::None,
        },
        shader: NULL_SHADER,
        sizing: Sizing::Input0,
        two_pass: false,
        dynamic_shader: false,
        pack: pack_none,
        cook: TopCook::Shader,
    }
}
