use crate::data::{Channel, ChopData, CONTROL_RATE};
use otd_core::indexmap::IndexMap;
use otd_core::EvalContext;
use otd_core::Param;

use super::{ChopCtx, ChopSpec};

pub(crate) fn params() -> IndexMap<String, Param> {
    params! {
        "op" => Param::str("..").with_label("Operator").as_path_ref(),
        "ops" => Param::str("").with_label("Operators").as_path_ref(),
        "parameters" => Param::str("value").with_label("Parameters"),
        "name" => Param::str("v").with_label("Channel Name"),
        "renamefrom" => Param::str("").with_label("Rename From"),
        "renameto" => Param::str("").with_label("Rename To"),
        "builtin" => Param::bool(true).with_label("Built-in Parameters"),
        "custom" => Param::bool(true).with_label("Custom Parameters"),
    }
}

fn resolve_op_path(c: &ChopCtx<'_>, path: &str) -> Option<otd_core::NodeId> {
    let path = path.trim();
    if path.is_empty() {
        return None;
    }
    if path.starts_with('/') {
        c.graph.find(path)
    } else {
        c.graph.find_from(c.id, path)
    }
}

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    let watch_path = {
        let ops = c.s("ops");
        if ops.trim().is_empty() {
            c.s("op")
        } else {
            ops
        }
    };
    let watch = match resolve_op_path(c, &watch_path) {
        Some(id) => id,
        None => return ChopData::empty(),
    };
    let watch_path = c.graph.path(watch);
    let prefix = c.s("name");
    let pattern = c.s("parameters");
    let builtin = c.b("builtin");
    let custom = c.b("custom");
    let rename_from = c.s("renamefrom");
    let rename_to = c.s("renameto");
    let names: Vec<String> = c
        .graph
        .get(watch)
        .map(|node| {
            node.params
                .iter()
                .filter(|(key, param)| {
                    if param.custom && !custom {
                        return false;
                    }
                    if !param.custom && !builtin {
                        return false;
                    }
                    parameter_pattern_matches(&pattern, key)
                })
                .map(|(key, _)| key.clone())
                .collect()
        })
        .unwrap_or_default();
    let chan_names = otd_core::expand_channel_names(&prefix, names.len());
    let channels: Vec<Channel> = names
        .iter()
        .enumerate()
        .map(|(i, key)| {
            let value = c
                .graph
                .get(watch)
                .and_then(|n| n.param(key))
                .map(|p| {
                    p.eval(&EvalContext {
                        channels: c.eval.channels,
                        path: Some(&watch_path),
                        ..*c.eval
                    })
                    .as_f32()
                })
                .unwrap_or(0.0);
            let mut chan = if rename_from.trim().is_empty()
                || otd_core::pattern_matches_channel(&rename_from, key)
            {
                if rename_to.trim().is_empty() {
                    key.clone()
                } else {
                    otd_core::rename_to_at(&rename_to, i, key)
                }
            } else {
                chan_names
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| format!("{prefix}{}", i + 1))
            };
            if rename_from.trim().is_empty() && rename_to.trim().is_empty() {
                chan = chan_names.get(i).cloned().unwrap_or_else(|| key.clone());
            }
            Channel::constant(chan, value, 1)
        })
        .collect();
    ChopData::new(channels, CONTROL_RATE, false)
}

fn parameter_pattern_matches(pattern: &str, key: &str) -> bool {
    let pattern = pattern.trim();
    if pattern.is_empty() || pattern == "*" {
        return true;
    }
    pattern
        .split_whitespace()
        .any(|token| token == key || otd_core::pattern_matches_channel(token, key))
}

pub const TYPE_NAME: &str = "parameterCHOP";
pub const PARAMETER: &str = TYPE_NAME;

pub fn spec() -> ChopSpec {
    super::on_frame_clock(super::spec(
        TYPE_NAME,
        "Parameter",
        &[],
        "Another operator's parameter values as channels (does not cook that operator).",
        params,
        cook,
    ))
}
