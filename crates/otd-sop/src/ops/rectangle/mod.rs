use otd_core::indexmap::IndexMap;
use otd_core::{Param, Value};

use crate::{Geometry, Point, Topology};

use super::helpers::sop_center;
use super::{SopCtx, SopSpec, spec as sop_spec};

pub(crate) fn params() -> IndexMap<String, Param> {
    params! {
        "sizex" => Param::float(1.0).with_label("Size X"),
        "sizey" => Param::float(1.0).with_label("Size Y"),
        "size" => Param::new(Value::Vec2([1.0, 1.0])).with_label("Size"),
        "orient" => Param::menu("xy", &["xy", "yz", "xz"]).with_label("Orientation"),
        "center" => Param::xyz([0.0, 0.0, 0.0]).with_label("Center"),
        "tx" => Param::float(0.0).with_label("Translate X"),
        "ty" => Param::float(0.0).with_label("Translate Y"),
        "tz" => Param::float(0.0).with_label("Translate Z"),
    }
}

pub(crate) fn cook(c: &mut SopCtx) -> Geometry {
    let mut sx = c.f("sizex");
    let mut sy = c.f("sizey");
    if (sx - 1.0).abs() < 1e-8 && (sy - 1.0).abs() < 1e-8 {
        let s = c.v4("size");
        sx = s[0];
        sy = s[1];
    }
    let o = sop_center(c);
    let hx = sx * 0.5;
    let hy = sy * 0.5;
    let corners = [(-hx, -hy), (hx, -hy), (hx, hy), (-hx, hy)];
    let orient = c.menu("orient");
    let (u, v, n) = match orient {
        1 => ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
        2 => ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        _ => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
    };
    let mut points = Vec::with_capacity(4);
    for (i, (a, b)) in corners.iter().enumerate() {
        points.push(Point {
            position: [
                o[0] + u[0] * a + v[0] * b,
                o[1] + u[1] * a + v[1] * b,
                o[2] + u[2] * a + v[2] * b,
            ],
            normal: n,
            uv: [(i == 1 || i == 2) as u8 as f32, (i >= 2) as u8 as f32],
            color: [1.0; 4],
        });
    }
    Geometry {
        points,
        indices: vec![0, 1, 2, 0, 2, 3],
        topology: Topology::Triangles,
        ..Default::default()
    }
}

pub const TYPE_NAME: &str = "rectangleSOP";

pub fn spec() -> SopSpec {
    sop_spec(
        TYPE_NAME,
        "Rectangle",
        &[],
        "A rectangle in XY, YZ or XZ.",
        params,
        cook,
    )
}
