use otd_core::indexmap::IndexMap;
use otd_core::{Connector, EvalContext, Family, Node, OpDef, Param};

use super::{NULL_SHADER, PackedParams, Sizing, TopCook, TopSpec};

pub const TYPE_NAME: &str = "videodeviceinTOP";
pub const VIDEO_DEVICE_IN: &str = TYPE_NAME;

fn params() -> IndexMap<String, Param> {
    params! {
        "device" => Param::str("").with_label("Device (blank = default)"),
        // Requested, not commanded: a camera only does the modes it does, so
        // these are negotiated to the nearest one the device reports.
        "resw" => Param::int(1280).with_label("Requested W").with_range(1.0, 16384.0),
        "resh" => Param::int(720).with_label("Requested H").with_range(1.0, 16384.0),
        "fps" => Param::float(30.0).with_label("Requested Frame Rate").with_range(1.0, 240.0),
        "active" => Param::bool(true).with_label("Active"),
    }
}


fn pack(_n: &Node, _c: &EvalContext) -> PackedParams {
    [[0.0; 4]; 4]
}

fn rate(node: &Node, eval: &EvalContext) -> f64 {
    node.param("fps")
        .map(|p| p.eval(eval).as_f64())
        .unwrap_or(30.0)
        .clamp(1.0, 240.0)
}

pub(crate) fn endpoint(node: &Node, eval: &EvalContext, size: (u32, u32)) -> (String, String) {
    let device = node
        .param("device")
        .map(|p| p.eval(eval).as_str())
        .unwrap_or_default();
    let fps = rate(node, eval);
    (
        format!("camera:{device}:{}x{}:{fps}", size.0, size.1),
        device,
    )
}

pub(crate) fn open(
    key: String,
    device: &str,
    size: (u32, u32),
    node: &Node,
    eval: &EvalContext,
) -> Result<crate::video::Source, String> {
    crate::video::Source::camera(key, device, size.0, size.1, rate(node, eval))
}


pub fn spec() -> TopSpec {
    TopSpec {
        def: OpDef {
            type_name: TYPE_NAME,
            input_families: &[],
            label: "Video Device In",
            family: Family::Top,
            inputs: &[],
            summary: "Frames from a camera or capture device.",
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
