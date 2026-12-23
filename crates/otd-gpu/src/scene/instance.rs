use otd_core::{EvalContext, Node};

use super::helpers::{b, f, s};

fn instance_chan(node: &Node, ctx: &EvalContext, primary: &str, legacy: &str) -> String {
    let a = s(node, ctx, primary);
    if !a.trim().is_empty() {
        return a;
    }
    match node.param(legacy).map(|p| &p.value) {
        Some(otd_core::Value::Str(_) | otd_core::Value::Select(_)) => s(node, ctx, legacy),
        _ => String::new(),
    }
}

/// One instance, in the layout the instance vertex buffer wants.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Instance {
    pub translate: [f32; 3],
    pub scale: [f32; 3],
    pub rotate: [f32; 3],
    pub color: [f32; 4],
}

impl Default for Instance {
    fn default() -> Self {
        Instance {
            translate: [0.0; 3],
            scale: [1.0; 3],
            rotate: [0.0; 3],
            color: [1.0; 4],
        }
    }
}

use super::Scene;

/// Build the instance list for a Geometry COMP.
///
/// Returns a single identity instance when instancing is off, so the render
/// path has one shape rather than two.
pub fn instances(node: &Node, ctx: &EvalContext, scene: &dyn Scene) -> Vec<Instance> {
    if !b(node, ctx, "instancing") {
        return vec![Instance::default()];
    }
    let path = s(node, ctx, "instancechop");
    if path.trim().is_empty() {
        return instances_from_top(node, ctx, scene);
    }
    let Some(channels) = scene.channels(path.trim()) else {
        return instances_from_top(node, ctx, scene);
    };

    let pick = |name: &str| -> Option<&[f32]> {
        if name.trim().is_empty() {
            return None;
        }
        channels
            .iter()
            .find(|(n, _)| n == name.trim())
            .map(|(_, v)| v.as_slice())
    };

    // Each sample is an instance, so the count is the longest channel that is
    // actually referenced.
    let names = [
        instance_chan(node, ctx, "instancetx", "tx"),
        instance_chan(node, ctx, "instancety", "ty"),
        instance_chan(node, ctx, "instancetz", "tz"),
        instance_chan(node, ctx, "instancesx", "sx"),
        instance_chan(node, ctx, "instancesy", "sy"),
        instance_chan(node, ctx, "instancesz", "sz"),
        instance_chan(node, ctx, "instancerx", "rx"),
        instance_chan(node, ctx, "instancery", "ry"),
        instance_chan(node, ctx, "instancerz", "rz"),
        s(node, ctx, "cr"),
        s(node, ctx, "cg"),
        s(node, ctx, "cb"),
        s(node, ctx, "ca"),
    ];
    let count = names
        .iter()
        .filter_map(|n| pick(n))
        .map(|c| c.len())
        .max()
        .unwrap_or(0);
    if count == 0 {
        return vec![Instance::default()];
    }

    let sample = |channel: Option<&[f32]>, i: usize, default: f32| -> f32 {
        match channel {
            // A single-sample channel broadcasts to every instance, which is
            // what makes "one LFO scales all of them" work.
            Some(c) if !c.is_empty() => c[i.min(c.len() - 1)],
            _ => default,
        }
    };
    let chans: Vec<Option<&[f32]>> = names.iter().map(|n| pick(n)).collect();
    let uniform_scale = f(node, ctx, "instancescale");
    let premult = b(node, ctx, "instancecolorpremult");

    (0..count.min(1 << 20))
        .map(|i| {
            let mut color = [
                sample(chans[9], i, 1.0),
                sample(chans[10], i, 1.0),
                sample(chans[11], i, 1.0),
                sample(chans[12], i, 1.0),
            ];
            if premult {
                color[0] *= color[3];
                color[1] *= color[3];
                color[2] *= color[3];
            }
            Instance {
                translate: [
                    sample(chans[0], i, 0.0),
                    sample(chans[1], i, 0.0),
                    sample(chans[2], i, 0.0),
                ],
                scale: [
                    sample(chans[3], i, 1.0) * uniform_scale,
                    sample(chans[4], i, 1.0) * uniform_scale,
                    sample(chans[5], i, 1.0) * uniform_scale,
                ],
                rotate: [
                    sample(chans[6], i, 0.0),
                    sample(chans[7], i, 0.0),
                    sample(chans[8], i, 0.0),
                ],
                color,
            }
        })
        .collect()
}

fn instances_from_top(node: &Node, ctx: &EvalContext, scene: &dyn Scene) -> Vec<Instance> {
    let path = s(node, ctx, "instancetop");
    let Some((width, height, rgba)) = scene.top_pixels(path.trim()) else {
        return vec![Instance::default()];
    };
    let pixels = (width as usize).saturating_mul(height as usize);
    if pixels == 0 || rgba.len() < pixels * 4 {
        return vec![Instance::default()];
    }
    let count = (node
        .param("instancecount")
        .map(|p| p.eval(ctx).as_i64())
        .unwrap_or(pixels as i64)
        .clamp(1, 1 << 20) as usize)
        .min(pixels);
    let uniform_scale = f(node, ctx, "instancescale");
    let premult = b(node, ctx, "instancecolorpremult");
    (0..count)
        .map(|i| {
            let o = i * 4;
            let mut color = [rgba[o], rgba[o + 1], rgba[o + 2], rgba[o + 3]];
            if premult {
                color[0] *= color[3];
                color[1] *= color[3];
                color[2] *= color[3];
            }
            Instance {
                translate: [rgba[o], rgba[o + 1], rgba[o + 2]],
                scale: [uniform_scale; 3],
                rotate: [0.0; 3],
                color,
            }
        })
        .collect()
}
