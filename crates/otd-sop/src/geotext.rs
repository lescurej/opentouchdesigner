use std::sync::OnceLock;

use fontdue::{Font, FontSettings};

use crate::{Geometry, Point, Topology};

const SYSTEM_FONTS: &[&str] = &[
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/System/Library/Fonts/Helvetica.ttc",
    "/Library/Fonts/Arial.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "C:\\Windows\\Fonts\\arial.ttf",
];

pub fn cook_geometry(text: &str, scale: f32, aligny: &str, alignymode: &str) -> Geometry {
    let mut geo = font_geometry(text, scale).unwrap_or_else(|| placeholder_geometry(text, scale));
    if geo.points.is_empty() {
        return geo;
    }
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for p in &geo.points {
        min_y = min_y.min(p.position[1]);
        max_y = max_y.max(p.position[1]);
    }
    let dy = if alignymode == "origin" {
        match aligny {
            "bottom" => 0.0,
            "top" => -(max_y - min_y),
            "center" => -(max_y - min_y) * 0.5,
            _ => 0.0,
        }
    } else {
        match aligny {
            "bottom" => -min_y,
            "top" => -max_y,
            "center" => -(min_y + max_y) * 0.5,
            _ => 0.0,
        }
    };
    if dy != 0.0 {
        for p in &mut geo.points {
            p.position[1] += dy;
        }
    }
    geo
}

fn default_font() -> Option<&'static Font> {
    static FONT: OnceLock<Option<Font>> = OnceLock::new();
    FONT.get_or_init(|| {
        for path in SYSTEM_FONTS {
            if let Ok(bytes) = std::fs::read(path) {
                if let Ok(font) = Font::from_bytes(bytes, FontSettings::default()) {
                    return Some(font);
                }
            }
        }
        None
    })
    .as_ref()
}

fn font_geometry(text: &str, scale: f32) -> Option<Geometry> {
    let font = default_font()?;
    let scale = scale.max(0.01);
    let size = (scale * 32.0).clamp(8.0, 256.0);
    let depth = scale * 0.04;
    let unit = scale / size;
    let mut points = Vec::new();
    let mut indices = Vec::new();
    let mut x = 0.0f32;
    for ch in text.chars() {
        if ch == '\n' {
            continue;
        }
        let (metrics, bitmap) = font.rasterize(ch, size);
        if ch.is_whitespace() {
            x += metrics.advance_width * unit;
            continue;
        }
        let origin_x = x + metrics.xmin as f32 * unit;
        let origin_y = metrics.ymin as f32 * unit;
        for row in 0..metrics.height {
            for col in 0..metrics.width {
                let cover = bitmap[row * metrics.width + col];
                if cover < 128 {
                    continue;
                }
                let px = origin_x + col as f32 * unit;
                let py = origin_y + (metrics.height - 1 - row) as f32 * unit;
                push_box(
                    &mut points,
                    &mut indices,
                    px,
                    py,
                    unit,
                    unit,
                    depth,
                );
            }
        }
        x += metrics.advance_width * unit;
    }
    if points.is_empty() {
        return None;
    }
    Some(Geometry {
        points,
        indices,
        topology: Topology::Triangles,
        ..Default::default()
    })
}

fn push_box(
    points: &mut Vec<Point>,
    indices: &mut Vec<u32>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    depth: f32,
) {
    let base = points.len() as u32;
    let hz = depth * 0.5;
    let corners = [
        [x, y, -hz],
        [x + w, y, -hz],
        [x + w, y + h, -hz],
        [x, y + h, -hz],
        [x, y, hz],
        [x + w, y, hz],
        [x + w, y + h, hz],
        [x, y + h, hz],
    ];
    for c in corners {
        points.push(Point {
            position: c,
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
}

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
        push_box(
            &mut points,
            &mut indices,
            x,
            0.0,
            unit * 0.9,
            unit * 2.0,
            unit * 0.3,
        );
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
