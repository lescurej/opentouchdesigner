use otd_core::indexmap::IndexMap;
use otd_core::{EvalContext, Param};

use crate::data::{Channel, ChopData, CONTROL_RATE};

use super::helpers::resolve_op_path;
use super::{ChopCtx, ChopSpec};

pub(crate) fn params() -> IndexMap<String, Param> {
    params! {
        "target" => Param::str("").with_label("Target").as_path_ref(),
        "reference" => Param::str("").with_label("Reference").as_path_ref(),
        "compute" => Param::menu("transform", &["transform", "measure"]).with_label("Compute"),
        "rord" => Param::menu("xyz", &["xyz", "xzy", "yxz", "yzx", "zxy", "zyx"]).with_label("Rotate Order"),
        "timeslice" => Param::bool(false).with_label("Time Slice"),
        "exportmethod" => Param::menu("off", &["off", "datname", "channelname"]).with_label("Export Method"),
    }
}

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    let Some(target) = resolve_op_path(c, &c.s("target")) else {
        return ChopData::empty();
    };
    let mut t = xform(c, target);
    apply_rord(&mut t, &c.s("rord"));
    let values = if c.menu("compute") == 1 {
        let Some(reference) = resolve_op_path(c, &c.s("reference")) else {
            return ChopData::empty();
        };
        let mut r = xform(c, reference);
        apply_rord(&mut r, &c.s("rord"));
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
    };
    let channels = values
        .into_iter()
        .map(|(name, v)| Channel::constant(name, v, 1))
        .collect();
    ChopData::new(channels, CONTROL_RATE, c.b("timeslice"))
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

fn apply_rord(t: &mut [f32; 6], rord: &str) {
    if rord == "xyz" || rord.is_empty() {
        return;
    }
    let (rx, ry, rz) = (t[3].to_radians(), t[4].to_radians(), t[5].to_radians());
    let (sx, cx) = rx.sin_cos();
    let (sy, cy) = ry.sin_cos();
    let (sz, cz) = rz.sin_cos();
    let m = [
        [cy * cz, -cy * sz, sy],
        [sx * sy * cz + cx * sz, -sx * sy * sz + cx * cz, -sx * cy],
        [-cx * sy * cz + sx * sz, cx * sy * sz + sx * cz, cx * cy],
    ];
    let (nx, ny, nz) = match rord {
        "xzy" => (m[2][1].atan2(m[2][2]), (-m[2][0]).asin(), m[1][0].atan2(m[0][0])),
        "yxz" => ((-m[1][2]).asin(), m[0][2].atan2(m[2][2]), m[1][0].atan2(m[1][1])),
        "yzx" => (m[2][1].atan2(m[1][1]), m[0][2].atan2(m[0][0]), (-m[0][1]).asin()),
        "zxy" => ((-m[2][1]).asin(), m[2][0].atan2(m[2][2]), m[0][1].atan2(m[1][1])),
        "zyx" => (m[2][1].atan2(m[2][2]), (-m[2][0]).asin(), m[1][0].atan2(m[0][0])),
        _ => return,
    };
    t[3] = nx.to_degrees();
    t[4] = ny.to_degrees();
    t[5] = nz.to_degrees();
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
