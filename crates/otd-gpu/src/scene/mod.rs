//! The 3D scene: Geometry, Camera and Light components, materials, and the
//! instance data that feeds the renderer.
//!
//! PLAN.md Phase 4 names "instancing from CHOP/DAT/TOP sources (texture-based
//! instancing = the signature TD trick)" as the thing to get right. Both
//! paths are here and both end in the same place — a per-instance transform
//! the vertex shader applies:
//!
//!  * **From a CHOP**: each *sample* is an instance. A Pattern CHOP of 2000
//!    samples is 2000 instances, and the channels are named by parameter.
//!  * **From a TOP**: the texture is read in the vertex shader by instance
//!    index. Nothing comes back to the CPU, which is the whole point — a
//!    feedback loop can compute a million positions and none of them cross
//!    the bus.

use otd_sop::Geometry;

/// What the renderer needs from the rest of the network.
///
/// Implemented by the cross-family engine; `otd-gpu` never looks up a path
/// itself.
pub trait Scene {
    /// The geometry a SOP (or a component wrapping one) is presenting.
    fn geometry(&self, path: &str) -> Option<&Geometry>;
    fn geometry_arc(&self, path: &str) -> Option<std::sync::Arc<Geometry>> {
        self.geometry(path).map(|g| std::sync::Arc::new(g.clone()))
    }
    /// A CHOP's channels, by name, with all their samples.
    fn channels(&self, path: &str) -> Option<Vec<(String, std::sync::Arc<Vec<f32>>)>>;
    fn top_pixels(&self, _path: &str) -> Option<(u32, u32, std::sync::Arc<Vec<f32>>)> {
        None
    }
}

mod defs;
mod geometry_comp;
mod helpers;
mod instance;
mod params;

pub use defs::{
    CAMERA, CONSTANT_MAT, GEOMETRY, LIGHT, PBR, PHONG, POINT_SPRITE, Shading, WIREFRAME, defs,
    register_all,
};
pub use geometry_comp::{
    geometry_comp_dependencies, geometry_comp_dependencies_ctx, is_geometry_comp, presented_sop,
    presented_sop_ctx,
};
pub use helpers::{
    b, f, menu, s, v3, v4, xform_pivot, xform_rord, xform_rotate, xform_scale, xform_translate,
};
pub use instance::{Instance, instances};
