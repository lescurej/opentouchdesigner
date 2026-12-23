use otd_core::indexmap::IndexMap;
use otd_core::Param;

use crate::{Geometry, Point, Topology};

use super::helpers::sop_center;
use super::{spec as sop_spec, SopCtx, SopSpec};

pub(crate) fn params() -> IndexMap<String, Param> {
    params! {
        "size" => Param::xyz([1.0, 1.0, 1.0]).with_label("Size"),
        "sizex" => Param::float(1.0).with_label("Size X"),
        "sizey" => Param::float(1.0).with_label("Size Y"),
        "sizez" => Param::float(1.0).with_label("Size Z"),
        "center" => Param::xyz([0.0, 0.0, 0.0]).with_label("Center"),
        "tx" => Param::float(0.0).with_label("Translate X"),
        "ty" => Param::float(0.0).with_label("Translate Y"),
        "tz" => Param::float(0.0).with_label("Translate Z"),
        "modifybounds" => Param::bool(false).with_label("Modify Bounds"),
    }
}

pub(crate) fn box_geometry(size: [f32; 3], center: [f32; 3]) -> Geometry {
    let (hx, hy, hz) = (size[0] * 0.5, size[1] * 0.5, size[2] * 0.5);
    let o = center;

    // (normal, u axis, v axis) per face.
    let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
        ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
    ];

    let mut points = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    for (n, u, v) in faces {
        let base = points.len() as u32;
        let centre = [n[0] * hx, n[1] * hy, n[2] * hz];
        for (du, dv, uu, vv) in [
            (-1.0f32, -1.0f32, 0.0f32, 0.0f32),
            (1.0, -1.0, 1.0, 0.0),
            (1.0, 1.0, 1.0, 1.0),
            (-1.0, 1.0, 0.0, 1.0),
        ] {
            points.push(Point {
                position: [
                    o[0] + centre[0] + u[0] * du * hx + v[0] * dv * hx,
                    o[1] + centre[1] + u[1] * du * hy + v[1] * dv * hy,
                    o[2] + centre[2] + u[2] * du * hz + v[2] * dv * hz,
                ],
                normal: n,
                uv: [uu, vv],
                color: [1.0; 4],
            });
        }
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    Geometry {
        points,
        indices,
        topology: Topology::Triangles,
        ..Default::default()
    }
}

/// The six faces, each as two triangles with a flat normal.
pub(crate) fn cook(c: &mut SopCtx) -> Geometry {
    if c.b("modifybounds") {
        let input = c.input(0);
        if !input.points.is_empty() {
            let (lo, hi) = input.bounds();
            let size = [
                (hi[0] - lo[0]).max(1e-4),
                (hi[1] - lo[1]).max(1e-4),
                (hi[2] - lo[2]).max(1e-4),
            ];
            let center = [
                (lo[0] + hi[0]) * 0.5,
                (lo[1] + hi[1]) * 0.5,
                (lo[2] + hi[2]) * 0.5,
            ];
            return box_geometry(size, center);
        }
    }
    let mut size = c.v3("size");
    if (c.f("sizex") - 1.0).abs() > 1e-8
        || (c.f("sizey") - 1.0).abs() > 1e-8
        || (c.f("sizez") - 1.0).abs() > 1e-8
    {
        size = [c.f("sizex"), c.f("sizey"), c.f("sizez")];
    }
    box_geometry(size, sop_center(c))
}
pub const TYPE_NAME: &str = "boxSOP";

pub fn spec() -> SopSpec {
    sop_spec(
        TYPE_NAME,
        "Box",
        &["in"],
        "A box with flat-shaded faces.",
        params,
        cook,
    )
}
