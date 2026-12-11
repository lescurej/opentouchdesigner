use otd_core::{EvalContext, Node};

use super::bake;

pub(crate) struct Lut {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub revision: u64,
}

pub(crate) fn lut(node: &Node, eval: &EvalContext, path: &str) -> Lut {
    let keys = bake::gather_keyframes(node, eval, path);
    let mode = bake::interp_from_node(node, eval);
    let tension = bake::tension_from_node(node, eval);
    Lut {
        width: bake::LUT_WIDTH,
        height: 1,
        pixels: bake::bake_lut(&keys, mode, tension),
        revision: bake::revision(&keys, mode, tension),
    }
}
