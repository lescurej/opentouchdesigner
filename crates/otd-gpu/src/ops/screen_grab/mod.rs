use otd_core::indexmap::IndexMap;
use otd_core::{Connector, EvalContext, Family, Node, OpDef, Param};

use super::helpers::pack_none;
use super::{NULL_SHADER, Sizing, TopCook, TopSpec};

pub const SCREEN_GRAB: &str = "screengrabTOP";
pub const TYPE_NAME: &str = SCREEN_GRAB;

fn params() -> IndexMap<String, Param> {
    params! {
        "screen" => Param::int(0).with_label("Screen Index").with_range(0.0, 8.0),
        "resw" => Param::int(1280).with_label("Requested W").with_range(1.0, 16384.0),
        "resh" => Param::int(720).with_label("Requested H").with_range(1.0, 16384.0),
        "fps" => Param::float(30.0).with_label("Requested Frame Rate").with_range(1.0, 120.0),
        "active" => Param::bool(true).with_label("Active"),
    }
}

fn rate(node: &Node, eval: &EvalContext) -> f64 {
    node.param("fps")
        .map(|p| p.eval(eval).as_f64())
        .unwrap_or(30.0)
        .clamp(1.0, 120.0)
}

pub(crate) fn endpoint(node: &Node, eval: &EvalContext, size: (u32, u32)) -> (String, String) {
    let screen = node
        .param("screen")
        .map(|p| p.eval(eval).as_i64())
        .unwrap_or(0)
        .max(0) as u32;
    let fps = rate(node, eval);
    (
        format!("screen:{screen}:{}x{}:{fps}", size.0, size.1),
        screen.to_string(),
    )
}

pub(crate) fn open(
    key: String,
    file: &str,
    size: (u32, u32),
    node: &Node,
    eval: &EvalContext,
) -> Result<crate::video::Source, String> {
    let screen = file.parse::<u32>().unwrap_or(0);
    crate::video::Source::screen(key, screen, size.0, size.1, rate(node, eval))
}

fn pack(_n: &Node, _c: &EvalContext) -> super::PackedParams {
    pack_none(_n, _c)
}

pub fn spec() -> TopSpec {
    TopSpec {
        def: OpDef {
            type_name: TYPE_NAME,
            input_families: &[],
            label: "Screen Grab",
            family: Family::Top,
            inputs: &[],
            summary: "Captures the desktop through ffmpeg.",
            time_dependent: true,
            params,
            connector: Connector::None,
        },
        shader: NULL_SHADER,
        sizing: Sizing::Params,
        two_pass: false,
        dynamic_shader: false,
        pack,
        cook: TopCook::VideoIn,
    }
}