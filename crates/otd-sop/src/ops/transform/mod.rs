use otd_core::indexmap::IndexMap;
use otd_core::Param;

use crate::{Geometry, Point};

use super::{spec as sop_spec, SopCtx, SopSpec};

pub(crate) fn params() -> IndexMap<String, Param> {
    params! {
        "translate" => Param::xyz([0.0, 0.0, 0.0]).with_label("Translate"),
        "rotate" => Param::xyz([0.0, 0.0, 0.0]).with_label("Rotate (deg)"),
        "scale" => Param::xyz([1.0, 1.0, 1.0]).with_label("Scale"),
        "tx" => Param::float(0.0).with_label("Translate X"),
        "ty" => Param::float(0.0).with_label("Translate Y"),
        "tz" => Param::float(0.0).with_label("Translate Z"),
        "rx" => Param::float(0.0).with_label("Rotate X"),
        "ry" => Param::float(0.0).with_label("Rotate Y"),
        "rz" => Param::float(0.0).with_label("Rotate Z"),
        "sx" => Param::float(1.0).with_label("Scale X"),
        "sy" => Param::float(1.0).with_label("Scale Y"),
        "sz" => Param::float(1.0).with_label("Scale Z"),
        "rord" => Param::menu("xyz", &["xyz", "xzy", "yxz", "yzx", "zxy", "zyx"]).with_label("Rotate Order"),
    }
}

fn rotate_x(v: [f32; 3], deg: f32) -> [f32; 3] {
    let (s, c) = deg.to_radians().sin_cos();
    [v[0], v[1] * c - v[2] * s, v[1] * s + v[2] * c]
}

fn rotate_y(v: [f32; 3], deg: f32) -> [f32; 3] {
    let (s, c) = deg.to_radians().sin_cos();
    [v[0] * c + v[2] * s, v[1], -v[0] * s + v[2] * c]
}

fn rotate_z(v: [f32; 3], deg: f32) -> [f32; 3] {
    let (s, c) = deg.to_radians().sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]]
}

pub fn rotate_rord(v: [f32; 3], deg: [f32; 3], rord: &str) -> [f32; 3] {
    let axes = match rord {
        "xzy" => [0, 2, 1],
        "yxz" => [1, 0, 2],
        "yzx" => [1, 2, 0],
        "zxy" => [2, 0, 1],
        "zyx" => [2, 1, 0],
        _ => [0, 1, 2],
    };
    let mut p = v;
    for axis in axes {
        p = match axis {
            0 => rotate_x(p, deg[0]),
            1 => rotate_y(p, deg[1]),
            _ => rotate_z(p, deg[2]),
        };
    }
    p
}

/// Rotate a vector by XYZ Euler angles in degrees.
pub fn rotate_xyz(v: [f32; 3], deg: [f32; 3]) -> [f32; 3] {
    rotate_rord(v, deg, "xyz")
}

pub(crate) fn cook(c: &mut SopCtx) -> Geometry {
    let mut t = c.v3("translate");
    let mut r = c.v3("rotate");
    let mut s = c.v3("scale");
    if c.f("tx") != 0.0 || c.f("ty") != 0.0 || c.f("tz") != 0.0 {
        t = [c.f("tx"), c.f("ty"), c.f("tz")];
    }
    if c.f("rx") != 0.0 || c.f("ry") != 0.0 || c.f("rz") != 0.0 {
        r = [c.f("rx"), c.f("ry"), c.f("rz")];
    }
    if (c.f("sx") - 1.0).abs() > 1e-8
        || (c.f("sy") - 1.0).abs() > 1e-8
        || (c.f("sz") - 1.0).abs() > 1e-8
    {
        s = [c.f("sx"), c.f("sy"), c.f("sz")];
    }
    let rord = c.s("rord");
    c.input(0).map_points(|_, p| {
        let scaled = [
            p.position[0] * s[0],
            p.position[1] * s[1],
            p.position[2] * s[2],
        ];
        let rotated = rotate_rord(scaled, r, &rord);
        Point {
            position: [rotated[0] + t[0], rotated[1] + t[1], rotated[2] + t[2]],
            normal: rotate_rord(p.normal, r, &rord),
            ..*p
        }
    })
}
pub const TYPE_NAME: &str = "transformSOP";

pub fn spec() -> SopSpec {
    sop_spec(
        TYPE_NAME,
        "Transform",
        &["in"],
        "Translate, rotate and scale points.",
        params,
        cook,
    )
}
