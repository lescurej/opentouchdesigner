use otd_core::indexmap::IndexMap;
use otd_core::{EvalContext, Param};

use crate::data::{CONTROL_RATE, Channel, ChopData};

use super::helpers::resolve_op_path;
use super::{ChopCtx, ChopSpec};

pub(crate) fn params() -> IndexMap<String, Param> {
    params! {
        "target" => Param::str("").with_label("Target").as_path_ref(),
        "reference" => Param::str("").with_label("Reference").as_path_ref(),
        "compute" => Param::menu("transform", &["transform", "measure"]).with_label("Compute"),
        "rord" => Param::menu("xyz", &["xyz", "xzy", "yxz", "yzx", "zxy", "zyx"]).with_label("Rotate Order"),
        "timeslice" => Param::bool(false).with_label("Time Slice"),
    }
}

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    let Some(target) = resolve_op_path(c, &c.s("target")) else {
        return ChopData::empty();
    };
    let t = xform(c, target);
    let values = if c.menu("compute") == 1 {
        if let Some(reference) = resolve_op_path(c, &c.s("reference")) {
            let r = xform(c, reference);
            [
                ("tx", t[0] - r[0]),
                ("ty", t[1] - r[1]),
                ("tz", t[2] - r[2]),
                ("rx", t[3] - r[3]),
                ("ry", t[4] - r[4]),
                ("rz", t[5] - r[5]),
                ("dist", {
                    let dx = t[0] - r[0];
                    let dy = t[1] - r[1];
                    let dz = t[2] - r[2];
                    (dx * dx + dy * dy + dz * dz).sqrt()
                }),
            ]
        } else {
            named(&t)
        }
    } else {
        named(&t)
    };
    let channels = values
        .into_iter()
        .map(|(name, v)| Channel::constant(name, v, 1))
        .collect();
    ChopData::new(channels, CONTROL_RATE, false)
}

fn named(t: &[f32; 6]) -> [(&'static str, f32); 7] {
    [
        ("tx", t[0]),
        ("ty", t[1]),
        ("tz", t[2]),
        ("rx", t[3]),
        ("ry", t[4]),
        ("rz", t[5]),
        ("dist", 0.0),
    ]
}

fn xform(c: &ChopCtx, id: otd_core::NodeId) -> [f32; 6] {
    let node = c.graph.node(id);
    let path = c.graph.path(id);
    let eval = EvalContext {
        channels: c.eval.channels,
        path: Some(&path),
        ..*c.eval
    };
    let f = |key: &str, fallback: &str, idx: usize| -> f32 {
        if let Some(p) = node.param(key) {
            if matches!(p.value, otd_core::Value::Float(_) | otd_core::Value::Int(_)) {
                return p.eval(&eval).as_f32();
            }
        }
        node.param(fallback)
            .map(|p| p.eval(&eval).as_vec4_f32()[idx])
            .unwrap_or(0.0)
    };
    [
        f("tx", "translate", 0),
        f("ty", "translate", 1),
        f("tz", "translate", 2),
        f("rx", "rotate", 0),
        f("ry", "rotate", 1),
        f("rz", "rotate", 2),
    ]
}

pub const TYPE_NAME: &str = "objectCHOP";

pub fn spec() -> ChopSpec {
    super::on_frame_clock(super::spec(
        TYPE_NAME,
        "Object",
        &[],
        "Transform channels of a 3D object (TouchDesigner Object CHOP).",
        params,
        cook,
    ))
}
