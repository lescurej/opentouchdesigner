//! Texture allocation and recycling.
//!
//! PLAN.md §3 asks for "a transient texture pool keyed by (size, format)".
//! The wrinkle the plan doesn't spell out: because the cook engine *memoizes*,
//! a TOP's output has to survive for as long as its cache is valid — a static
//! branch cooks on frame 1 and is still being read on frame 10000. So node
//! outputs are retained, and the pool exists to recycle allocations when a
//! node is resized, deleted, or when a multi-pass operator wants scratch.

use std::collections::HashMap;

use wgpu::{Device, Texture, TextureFormat, TextureFormatFeatureFlags, TextureUsages, TextureView};

/// TouchDesigner's default. `useinput` with nothing to inherit lands here.
pub const TOP_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

/// Features a TOP pixel format needs beyond wgpu's defaults. Request the
/// subset the adapter actually has; a missing one falls back to 8-bit fixed
/// rather than failing device creation.
pub fn optional_top_features(adapter: &wgpu::Adapter) -> wgpu::Features {
    let wanted = wgpu::Features::TEXTURE_FORMAT_16BIT_NORM
        | wgpu::Features::FLOAT32_FILTERABLE
        | wgpu::Features::RG11B10UFLOAT_RENDERABLE;
    adapter.features() & wanted
}

/// Menu value from the Common page `format` parameter.
///
/// `rgb16float` has no distinct GPU format, so it stores `Rgba16Float` and
/// keeps the alpha channel.
pub fn format_from_menu(menu: &str, inherit: Option<TextureFormat>) -> TextureFormat {
    match menu {
        "rgba8fixed" => TextureFormat::Rgba8Unorm,
        "srgba8fixed" => TextureFormat::Rgba8UnormSrgb,
        "rgba16float" | "rgb16float" => TextureFormat::Rgba16Float,
        "rgba32float" => TextureFormat::Rgba32Float,
        "rgb10a2fixed" => TextureFormat::Rgb10a2Unorm,
        "rgba16fixed" => TextureFormat::Rgba16Unorm,
        "rgba11float" => TextureFormat::Rg11b10Ufloat,
        _ => inherit.unwrap_or(TOP_FORMAT),
    }
}

/// A format this device can render into and sample with a linear filter.
/// Anything else becomes 8-bit fixed, which every backend can do.
pub fn usable_top_format(device: &Device, format: TextureFormat) -> TextureFormat {
    if top_format_supported(device, format) {
        format
    } else {
        TOP_FORMAT
    }
}

pub fn top_format_supported(device: &Device, format: TextureFormat) -> bool {
    let features = device.features();
    if !features.contains(format.required_features()) {
        return false;
    }
    let caps = format.guaranteed_format_features(features);
    caps.allowed_usages
        .contains(TextureUsages::RENDER_ATTACHMENT)
        && caps.flags.contains(TextureFormatFeatureFlags::FILTERABLE)
}

pub fn bytes_per_pixel(format: TextureFormat) -> u64 {
    match format.block_copy_size(None) {
        Some(size) => size as u64,
        None => 4,
    }
}

pub fn format_tag(format: TextureFormat) -> &'static str {
    match format {
        TextureFormat::Rgba8Unorm => "rgba8",
        TextureFormat::Rgba8UnormSrgb => "srgba8",
        TextureFormat::Rgba16Float => "rgba16f",
        TextureFormat::Rgba32Float => "rgba32f",
        TextureFormat::Rgb10a2Unorm => "rgb10a2",
        TextureFormat::Rgba16Unorm => "rgba16",
        TextureFormat::Rg11b10Ufloat => "rg11b10",
        _ => "other",
    }
}

pub fn format_label(format: TextureFormat) -> &'static str {
    match format {
        TextureFormat::Rgba8Unorm => "8-bit fixed",
        TextureFormat::Rgba8UnormSrgb => "8-bit sRGB",
        TextureFormat::Rgba16Float => "16-bit float",
        TextureFormat::Rgba32Float => "32-bit float",
        TextureFormat::Rgb10a2Unorm => "10-bit RGB, 2-bit alpha",
        TextureFormat::Rgba16Unorm => "16-bit fixed",
        TextureFormat::Rg11b10Ufloat => "11-bit float",
        _ => "this pixel format",
    }
}

pub const MAX_DIMENSION: u32 = 16384;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TexKey {
    pub width: u32,
    pub height: u32,
    pub format: TextureFormat,
}

/// A texture plus its default view. Views are created once, not per frame.
#[derive(Debug, Clone)]
pub struct TopTexture {
    pub texture: Texture,
    pub view: TextureView,
    pub key: TexKey,
    /// Bumped every time the underlying texture object is replaced, so the
    /// editor knows when to re-register it with egui.
    pub generation: u64,
}

#[derive(Default)]
pub struct TexturePool {
    free: HashMap<TexKey, Vec<TopTexture>>,
    generation: u64,
    pub created: u64,
    pub reused: u64,
}

impl TexturePool {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn acquire(
        &mut self,
        device: &Device,
        width: u32,
        height: u32,
        format: TextureFormat,
    ) -> TopTexture {
        let key = TexKey {
            width: width.clamp(1, MAX_DIMENSION),
            height: height.clamp(1, MAX_DIMENSION),
            format,
        };
        if let Some(t) = self.free.get_mut(&key).and_then(|v| v.pop()) {
            self.reused += 1;
            return t;
        }
        self.generation += 1;
        self.created += 1;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("otd top"),
            size: wgpu::Extent3d {
                width: key.width,
                height: key.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: key.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        TopTexture {
            texture,
            view,
            key,
            generation: self.generation,
        }
    }

    pub fn release(&mut self, tex: TopTexture) {
        let bucket = self.free.entry(tex.key).or_default();
        // Cap the free list so a resolution sweep doesn't pin VRAM forever.
        if bucket.len() < 8 {
            bucket.push(tex);
        }
    }

    /// Total bytes held by the free list — reported by the performance panel.
    pub fn pooled_bytes(&self) -> u64 {
        self.free
            .iter()
            .map(|(k, v)| {
                let bpp = bytes_per_pixel(k.format);
                k.width as u64 * k.height as u64 * bpp * v.len() as u64
            })
            .sum()
    }

    pub fn clear(&mut self) {
        self.free.clear();
    }
}
