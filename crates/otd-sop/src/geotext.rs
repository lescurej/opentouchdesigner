//! Placeholder 3D text geometry until full font extrusion lands.

use crate::{Geometry, Point, Topology};

/// Build viewer / render mesh for a Geo Text COMP from evaluated parameters.
pub fn cook_geometry(text: &str, scale: f32, aligny: &str) -> Geometry {
    let mut geo = placeholder_geometry(text, scale);
    if geo.points.is_empty() {
        return geo;
    }
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for p in &geo.points {
        min_y = min_y.min(p.position[1]);
        max_y = max_y.max(p.position[1]);
    }
    let dy = match aligny {
        "bottom" => -min_y,
        "top" => -max_y,
        "center" => -(min_y + max_y) * 0.5,
        _ => 0.0,
    };
    if dy != 0.0 {
        for p in &mut geo.points {
            p.position[1] += dy;
        }
    }
    geo
}

/// A horizontal row of boxes, one per non-space character — enough to place and light 3D text.
pub fn placeholder_geometry(text: &str, scale: f32) -> Geometry {
    let scale = scale.max(0.01);
    let unit = scale * 0.02;
    let mut points = Vec::new();
    let mut indices = Vec::new();
    let mut x = 0.0f32;
    for ch in text.chars() {
        if ch.is_whitespace() {
            x += unit * 0.5;
            continue;
        }
        let hx = unit * 0.45;
        let hy = unit;
        let hz = unit * 0.15;
        let cx = x + hx;
        let base = points.len() as u32;
        let corners = [
            [-hx, -hy, -hz],
            [hx, -hy, -hz],
            [hx, hy, -hz],
            [-hx, hy, -hz],
            [-hx, -hy, hz],
            [hx, -hy, hz],
            [hx, hy, hz],
            [-hx, hy, hz],
        ];
        for c in corners {
            points.push(Point {
                position: [cx + c[0], c[1], c[2]],
                ..Point::default()
            });
        }
        for face in [
            [0, 1, 2, 3],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [2, 3, 7, 6],
            [0, 3, 7, 4],
            [1, 2, 6, 5],
        ] {
            indices.extend([base + face[0], base + face[1], base + face[2]]);
            indices.extend([base + face[0], base + face[2], base + face[3]]);
        }
        x += unit * 1.05;
    }
    if points.is_empty() {
        return Geometry::default();
    }
    Geometry {
        points,
        indices,
        topology: Topology::Triangles,
        ..Default::default()
    }
}
