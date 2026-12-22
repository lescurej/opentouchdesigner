use otd_core::indexmap::IndexMap;
use otd_core::Param;

use crate::data::{Channel, ChopData, slice_len};

use super::{spec_animated, ChopCtx, ChopSpec};

pub const TYPE_NAME: &str = "keyboardinCHOP";

pub(crate) fn params() -> IndexMap<String, Param> {
    let mut m = IndexMap::new();
    m.insert(
        "keys".into(),
        Param::str("1 a s d f").with_label("Keys (space separated)"),
    );
    m
}

fn keyboard_channel(key: &str) -> String {
    let k = key.trim().to_ascii_lowercase();
    if k.starts_with('k') && k.len() > 1 {
        k
    } else {
        format!("k{k}")
    }
}

fn egui_key_token(name: &str) -> String {
    if let Some(rest) = name.strip_prefix("num") {
        if rest.len() == 1 && rest.chars().all(|c| c.is_ascii_digit()) {
            return rest.to_string();
        }
    }
    name.to_string()
}

fn key_held(held: &[String], token: &str) -> bool {
    let token = token.trim().to_ascii_lowercase();
    held.iter().any(|h| {
        let h = h.to_ascii_lowercase();
        h == token || egui_key_token(&h) == token
    })
}

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    let rate = c.rate();
    let n = slice_len(rate, c.time);
    let keys = c
        .node
        .param("keys")
        .map(|p| p.eval(c.eval).as_str())
        .unwrap_or_default();
    let held = c.io.input.keys.clone();
    let channels: Vec<Channel> = keys
        .split_whitespace()
        .map(|k| {
            let down = key_held(&held, k);
            Channel::constant(keyboard_channel(k), down as i32 as f32, n)
        })
        .collect();
    let channels = if channels.is_empty() {
        vec![Channel::constant("chan1", 0.0, n)]
    } else {
        channels
    };
    ChopData::new(channels, rate, true)
}

pub fn spec() -> ChopSpec {
    super::on_frame_clock(spec_animated(
        TYPE_NAME,
        "Keyboard In",
        &[],
        "One channel per named key, 1 while held.",
        params,
        cook,
    ))
}
