use super::types::{DrawItem, SceneDescription};
use crate::math::{self};
use crate::scene::{self};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitCamera {
    pub yaw: f32,
    pub pitch: f32,
    /// Multiplier on the geometry bounding radius.
    pub distance: f32,
    pub pan: [f32; 3],
}

const SOP_PREVIEW_FOV_DEG: f32 = 45.0;
const SOP_PREVIEW_FIT_MARGIN: f32 = 1.18;
pub const ORBIT_DISTANCE_MIN: f32 = 0.015;
pub const ORBIT_DISTANCE_MAX: f32 = 64.0;
const ORBIT_PITCH_LIMIT: f32 = 1.553;
const ORBIT_TUMBLE_SENS: f32 = 0.008;

impl Default for OrbitCamera {
    fn default() -> Self {
        OrbitCamera {
            yaw: 0.85,
            pitch: 0.45,
            distance: 1.0,
            pan: [0.0; 3],
        }
    }
}

impl OrbitCamera {
    /// Default tumble angles with zoom reset — pair with auto-fit distance in
    /// [`describe_sop_preview`].
    pub fn reset_view() -> Self {
        Self::default()
    }

    pub fn tumble(&mut self, dx: f32, dy: f32) {
        self.yaw += dx * ORBIT_TUMBLE_SENS;
        self.pitch =
            (self.pitch + dy * ORBIT_TUMBLE_SENS).clamp(-ORBIT_PITCH_LIMIT, ORBIT_PITCH_LIMIT);
    }

    pub fn track(&mut self, dx: f32, dy: f32, radius: f32, view_h: f32, aspect: f32) {
        let (right, up) = self.basis();
        let scale = self.world_per_pixel(radius, view_h, aspect);
        for i in 0..3 {
            self.pan[i] += (-right[i] * dx + up[i] * dy) * scale;
        }
    }

    pub fn dolly(&mut self, factor: f32, cursor_ndc: [f32; 2], radius: f32, aspect: f32) {
        let old = self.distance.clamp(ORBIT_DISTANCE_MIN, ORBIT_DISTANCE_MAX);
        let new = (old * factor).clamp(ORBIT_DISTANCE_MIN, ORBIT_DISTANCE_MAX);
        if (new - old).abs() <= f32::EPSILON {
            self.distance = new;
            return;
        }
        let s = new / old;
        let dist = camera_distance(radius, aspect, old);
        let (right, up) = self.basis();
        let half_h = (SOP_PREVIEW_FOV_DEG * 0.5).to_radians().tan() * dist;
        let half_w = half_h * aspect.max(1e-3);
        let ox = cursor_ndc[0] * half_w;
        let oy = cursor_ndc[1] * half_h;
        for i in 0..3 {
            self.pan[i] += (right[i] * ox + up[i] * oy) * (1.0 - s);
        }
        self.distance = new;
    }

    fn basis(&self) -> ([f32; 3], [f32; 3]) {
        let pitch = self.pitch.clamp(-ORBIT_PITCH_LIMIT, ORBIT_PITCH_LIMIT);
        let cp = pitch.cos();
        let offset = [cp * self.yaw.sin(), pitch.sin(), cp * self.yaw.cos()];
        let forward = [-offset[0], -offset[1], -offset[2]];
        let mut right = [-forward[2], 0.0, forward[0]];
        let len = (right[0] * right[0] + right[1] * right[1] + right[2] * right[2]).sqrt();
        if len > 1e-6 {
            right = [right[0] / len, right[1] / len, right[2] / len];
        } else {
            right = [1.0, 0.0, 0.0];
        }
        let up = [
            right[1] * forward[2] - right[2] * forward[1],
            right[2] * forward[0] - right[0] * forward[2],
            right[0] * forward[1] - right[1] * forward[0],
        ];
        (right, up)
    }

    fn world_per_pixel(&self, radius: f32, view_h: f32, aspect: f32) -> f32 {
        let dist = camera_distance(radius, aspect, self.distance);
        2.0 * (SOP_PREVIEW_FOV_DEG * 0.5).to_radians().tan() * dist / view_h.max(1.0)
    }
}

pub fn sop_preview_radius(geo: &otd_sop::Geometry) -> f32 {
    preview_framing(geo, true).1
}

pub fn sop_preview_items_radius(items: &[DrawItem]) -> f32 {
    preview_items_framing(items, true).1
}

pub fn sop_preview_item(geo: std::sync::Arc<otd_sop::Geometry>) -> DrawItem {
    DrawItem {
        geometry: geo,
        model: math::IDENTITY,
        instances: vec![scene::Instance::default()],
        base_color: [1.0, 1.0, 1.0, 1.0],
        material: [0.35, 48.0, 0.0, 0.0],
        color_map: None,
        shading: scene::Shading::Phong,
        wireframe: false,
    }
}

fn camera_distance(radius: f32, aspect: f32, distance: f32) -> f32 {
    let base = fit_distance(radius, aspect, SOP_PREVIEW_FOV_DEG);
    (base * distance.clamp(ORBIT_DISTANCE_MIN, ORBIT_DISTANCE_MAX)).max(1e-4)
}

/// Cache key for a SOP preview render.
pub fn sop_preview_cache_key(
    geo_stamp: u64,
    orbit: &OrbitCamera,
    wireframe: bool,
    orthographic: bool,
    show_axes: bool,
) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut h = DefaultHasher::new();
    geo_stamp.hash(&mut h);
    orbit.yaw.to_bits().hash(&mut h);
    orbit.pitch.to_bits().hash(&mut h);
    orbit.distance.to_bits().hash(&mut h);
    for v in orbit.pan {
        v.to_bits().hash(&mut h);
    }
    wireframe.hash(&mut h);
    orthographic.hash(&mut h);
    show_axes.hash(&mut h);
    h.finish()
}

fn framing(geo: &otd_sop::Geometry) -> ([f32; 3], f32) {
    let (lo, hi) = geo.bounds();
    let center = [
        (lo[0] + hi[0]) * 0.5,
        (lo[1] + hi[1]) * 0.5,
        (lo[2] + hi[2]) * 0.5,
    ];
    let ext = [
        (hi[0] - lo[0]).max(1e-4),
        (hi[1] - lo[1]).max(1e-4),
        (hi[2] - lo[2]).max(1e-4),
    ];
    // Half the AABB diagonal — conservative for any orbit angle.
    let radius = 0.5 * (ext[0] * ext[0] + ext[1] * ext[1] + ext[2] * ext[2]).sqrt();
    (center, radius.max(1e-4))
}

fn item_bounds(item: &DrawItem) -> ([f32; 3], [f32; 3]) {
    let (lo, hi) = item.geometry.bounds();
    let corners = [
        [lo[0], lo[1], lo[2]],
        [hi[0], lo[1], lo[2]],
        [lo[0], hi[1], lo[2]],
        [hi[0], hi[1], lo[2]],
        [lo[0], lo[1], hi[2]],
        [hi[0], lo[1], hi[2]],
        [lo[0], hi[1], hi[2]],
        [hi[0], hi[1], hi[2]],
    ];
    let default = [scene::Instance::default()];
    let instances = if item.instances.is_empty() {
        default.as_slice()
    } else {
        item.instances.as_slice()
    };
    let mut out_lo = [f32::INFINITY; 3];
    let mut out_hi = [f32::NEG_INFINITY; 3];
    for inst in instances {
        let model = math::mul(
            item.model,
            math::trs(inst.translate, inst.rotate, inst.scale),
        );
        for corner in corners {
            let p = math::transform_point(model, corner);
            for i in 0..3 {
                out_lo[i] = out_lo[i].min(p[i]);
                out_hi[i] = out_hi[i].max(p[i]);
            }
        }
    }
    if !out_lo[0].is_finite() {
        return (lo, hi);
    }
    (out_lo, out_hi)
}

fn items_bounds(items: &[DrawItem]) -> ([f32; 3], [f32; 3]) {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for item in items {
        if item.geometry.points.is_empty() {
            continue;
        }
        let (a, b) = item_bounds(item);
        for i in 0..3 {
            lo[i] = lo[i].min(a[i]);
            hi[i] = hi[i].max(b[i]);
        }
    }
    if !lo[0].is_finite() {
        return ([0.0; 3], [0.0; 3]);
    }
    (lo, hi)
}

fn preview_items_framing(items: &[DrawItem], include_axes: bool) -> ([f32; 3], f32, f32) {
    let (mut lo, mut hi) = items_bounds(items);
    let ext = [
        (hi[0] - lo[0]).max(1e-4),
        (hi[1] - lo[1]).max(1e-4),
        (hi[2] - lo[2]).max(1e-4),
    ];
    let mesh_radius = 0.5 * (ext[0] * ext[0] + ext[1] * ext[1] + ext[2] * ext[2]).sqrt();
    let axis_span = axis_display_span(mesh_radius);
    if include_axes {
        lo[0] = lo[0].min(0.0);
        lo[1] = lo[1].min(0.0);
        lo[2] = lo[2].min(0.0);
        hi[0] = hi[0].max(axis_span);
        hi[1] = hi[1].max(axis_span);
        hi[2] = hi[2].max(axis_span);
    }
    let center = [
        (lo[0] + hi[0]) * 0.5,
        (lo[1] + hi[1]) * 0.5,
        (lo[2] + hi[2]) * 0.5,
    ];
    let ext = [
        (hi[0] - lo[0]).max(1e-4),
        (hi[1] - lo[1]).max(1e-4),
        (hi[2] - lo[2]).max(1e-4),
    ];
    let radius = 0.5 * (ext[0] * ext[0] + ext[1] * ext[1] + ext[2] * ext[2]).sqrt();
    (center, radius.max(1e-4), axis_span)
}

/// Mesh bounds merged with the world axes (origin → +X/+Y/+Z) for camera framing.
fn preview_framing(geo: &otd_sop::Geometry, include_axes: bool) -> ([f32; 3], f32, f32) {
    let (_, mesh_radius) = framing(geo);
    let axis_span = axis_display_span(mesh_radius);
    if !include_axes {
        let (center, radius) = framing(geo);
        return (center, radius, axis_span);
    }
    let (mut lo, mut hi) = geo.bounds();
    lo[0] = lo[0].min(0.0);
    lo[1] = lo[1].min(0.0);
    lo[2] = lo[2].min(0.0);
    hi[0] = hi[0].max(axis_span);
    hi[1] = hi[1].max(axis_span);
    hi[2] = hi[2].max(axis_span);
    let center = [
        (lo[0] + hi[0]) * 0.5,
        (lo[1] + hi[1]) * 0.5,
        (lo[2] + hi[2]) * 0.5,
    ];
    let ext = [
        (hi[0] - lo[0]).max(1e-4),
        (hi[1] - lo[1]).max(1e-4),
        (hi[2] - lo[2]).max(1e-4),
    ];
    let radius = 0.5 * (ext[0] * ext[0] + ext[1] * ext[1] + ext[2] * ext[2]).sqrt();
    (center, radius.max(1e-4), axis_span)
}

/// Camera distance so a bounding sphere fits in a perspective frustum.
pub(crate) fn fit_distance(bounding_radius: f32, aspect: f32, fov_deg: f32) -> f32 {
    let r = bounding_radius.max(1e-4);
    let aspect = aspect.max(1e-3);
    let v_half = (fov_deg * 0.5).to_radians();
    let d_vert = r / v_half.sin();
    let h_half = (v_half.tan() * aspect).atan();
    let d_horiz = r / h_half.sin();
    SOP_PREVIEW_FIT_MARGIN * d_vert.max(d_horiz)
}

fn orbit_eye(center: [f32; 3], radius: f32, aspect: f32, orbit: &OrbitCamera) -> ([f32; 3], f32) {
    let pitch = orbit.pitch.clamp(-ORBIT_PITCH_LIMIT, ORBIT_PITCH_LIMIT);
    let d = camera_distance(radius, aspect, orbit.distance);
    let cp = pitch.cos();
    let target = [
        center[0] + orbit.pan[0],
        center[1] + orbit.pan[1],
        center[2] + orbit.pan[2],
    ];
    let eye = [
        target[0] + d * cp * orbit.yaw.sin(),
        target[1] + d * pitch.sin(),
        target[2] + d * cp * orbit.yaw.cos(),
    ];
    (eye, d)
}

fn axis_display_span(radius: f32) -> f32 {
    (radius * 1.25).ceil().max(1.0)
}

fn axis_helper_arc(span: f32) -> std::sync::Arc<otd_sop::Geometry> {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<(u32, std::sync::Arc<otd_sop::Geometry>)>> = OnceLock::new();
    let key = span.to_bits();
    let cache = CACHE.get_or_init(|| {
        Mutex::new((
            u32::MAX,
            std::sync::Arc::new(axis_helper_geometry(span.max(1e-3))),
        ))
    });
    let mut slot = cache.lock().expect("axis helper cache");
    if slot.0 != key {
        *slot = (key, std::sync::Arc::new(axis_helper_geometry(span)));
    }
    slot.1.clone()
}

/// World-origin RGB axes for the SOP viewer (X red, Y green, Z blue).
fn axis_helper_geometry(span: f32) -> otd_sop::Geometry {
    use otd_sop::{Point, Topology};
    let s = span.max(1e-3);
    let pt = |x: f32, y: f32, z: f32, color: [f32; 4]| Point {
        position: [x, y, z],
        normal: [0.0, 1.0, 0.0],
        uv: [0.0, 0.0],
        color,
    };
    let points = vec![
        pt(0.0, 0.0, 0.0, [1.0, 0.35, 0.35, 1.0]),
        pt(s, 0.0, 0.0, [1.0, 0.35, 0.35, 1.0]),
        pt(0.0, 0.0, 0.0, [0.35, 1.0, 0.4, 1.0]),
        pt(0.0, s, 0.0, [0.35, 1.0, 0.4, 1.0]),
        pt(0.0, 0.0, 0.0, [0.4, 0.55, 1.0, 1.0]),
        pt(0.0, 0.0, s, [0.4, 0.55, 1.0, 1.0]),
    ];
    otd_sop::Geometry {
        points,
        indices: vec![0, 1, 2, 3, 4, 5],
        topology: Topology::Lines,
        ..Default::default()
    }
}

/// Build a one-mesh scene for the SOP network viewer.
pub fn describe_sop_preview(
    geo: std::sync::Arc<otd_sop::Geometry>,
    aspect: f32,
    orbit: &OrbitCamera,
    wireframe: bool,
    orthographic: bool,
    show_axes: bool,
) -> SceneDescription {
    describe_sop_preview_items(
        vec![sop_preview_item(geo)],
        aspect,
        orbit,
        wireframe,
        orthographic,
        show_axes,
    )
}

pub fn describe_sop_preview_items(
    mut items: Vec<DrawItem>,
    aspect: f32,
    orbit: &OrbitCamera,
    wireframe: bool,
    orthographic: bool,
    show_axes: bool,
) -> SceneDescription {
    let (center, radius, axis_span) = preview_items_framing(&items, show_axes);
    let aspect = aspect.max(1e-3);
    let (eye, cam_dist) = orbit_eye(center, radius, aspect, orbit);
    let target = [
        center[0] + orbit.pan[0],
        center[1] + orbit.pan[1],
        center[2] + orbit.pan[2],
    ];
    let view = math::look_at(eye, target, [0.0, 1.0, 0.0]);
    let near = (cam_dist * 0.002).max(radius * 1e-4).max(1e-5);
    let pan_len =
        (orbit.pan[0] * orbit.pan[0] + orbit.pan[1] * orbit.pan[1] + orbit.pan[2] * orbit.pan[2])
            .sqrt();
    let far = (cam_dist + radius * 8.0 + pan_len + 10.0).max(near + 1.0);
    let zoom = orbit.distance.clamp(ORBIT_DISTANCE_MIN, ORBIT_DISTANCE_MAX);
    let projection = if orthographic {
        let height = radius * 2.0 * SOP_PREVIEW_FIT_MARGIN * zoom;
        math::orthographic(height, aspect, near, far)
    } else {
        math::perspective(SOP_PREVIEW_FOV_DEG, aspect, near, far)
    };

    if show_axes {
        items.push(DrawItem {
            geometry: axis_helper_arc(axis_span),
            model: math::IDENTITY,
            instances: vec![scene::Instance::default()],
            base_color: [1.0, 1.0, 1.0, 1.0],
            // Constant MAT: material.z is emit — must be 1 or lines render black.
            material: [0.0, 0.0, 1.0, 0.0],
            color_map: None,
            shading: scene::Shading::Constant,
            wireframe: false,
        });
    }

    SceneDescription {
        items,
        view_proj: math::mul(projection, view),
        camera_pos: eye,
        camera_right: [view[0][0], view[1][0], view[2][0]],
        camera_up: [view[0][1], view[1][1], view[2][1]],
        light_dir: [0.35, 0.75, 0.55, 1.0],
        light_color: [1.0, 1.0, 1.0, 1.0],
        background: [0.11, 0.12, 0.14, 1.0],
        ambient: 0.22,
        depth: false,
        depth_near: near,
        depth_far: far,
        cull: Some(wgpu::Face::Back),
        wireframe,
    }
}
