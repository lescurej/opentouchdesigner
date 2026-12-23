//! The Render TOP's pipeline: depth buffer, instanced draw, one light.
//!
//! Kept apart from the 2D `TopEngine` because it is a genuinely different
//! pipeline — vertex buffers, a depth attachment, a cull mode — and mixing
//! the two would make both harder to read. The engine owns one of these and
//! calls it for `renderTOP` nodes.

mod material;
mod preview;
mod renderer;
mod scene;
mod types;

pub use material::Surface;
#[cfg(test)]
pub(crate) use preview::fit_distance;
pub use preview::{
    OrbitCamera, describe_sop_preview, describe_sop_preview_items, sop_preview_cache_key,
    sop_preview_item, sop_preview_items_radius, sop_preview_radius,
};
pub use renderer::{Renderer, depth_texture};
pub use scene::{describe, preview_geometry, preview_items};
pub use types::{DEPTH_FORMAT, DrawItem, SceneDescription};

#[cfg(test)]
#[path = "../tests/render3d__tests.rs"]
mod tests;
