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
    let ops = {
        let listed = c.s("ops");
        if listed.trim().is_empty() {
            c.s("op")
        } else {
            listed
        }
    };
    let watches: Vec<otd_core::NodeId> = ops
        .split_whitespace()
        .filter_map(|path| resolve_op_path(c, path))
        .collect();
    if watches.is_empty() {
        return ChopData::empty();
    }
    let prefix = c.s("name");
    let pattern = c.s("parameters");
    let builtin = c.b("builtin");
    let custom = c.b("custom");
    let rename_from = c.s("renamefrom");
    let rename_to = c.s("renameto");
    let rename = !rename_from.trim().is_empty() || !rename_to.trim().is_empty();
    let mut picked: Vec<(otd_core::NodeId, String, f32)> = Vec::new();
    for watch in watches {
        let watch_path = c.graph.path(watch);
        let Some(node) = c.graph.get(watch) else {
            continue;
        };
        for (key, param) in node.params.iter() {
            if param.custom && !custom {
                continue;
            }
            if !param.custom && !builtin {
                continue;
            }
            if !parameter_pattern_matches(&pattern, key) {
                continue;
            }
            let value = param
                .eval(&EvalContext {
                    channels: c.eval.channels,
                    path: Some(&watch_path),
                    ..*c.eval
                })
                .as_f32();
            picked.push((watch, key.clone(), value));
        }
    }
    let fallback = otd_core::expand_channel_names(&prefix, picked.len());
    let channels: Vec<Channel> = picked
        .iter()
        .enumerate()
        .map(|(i, (_, key, value))| {
            let chan = channel_name(
                key,
                i,
                &prefix,
                &fallback,
                rename,
                &rename_from,
                &rename_to,
            );
            Channel::constant(chan, *value, 1)
        })
        .collect();
    ChopData::new(channels, CONTROL_RATE, false)
}

fn channel_name(
    key: &str,
    index: usize,
    prefix: &str,
    fallback: &[String],
    rename: bool,
    rename_from: &str,
    rename_to: &str,
) -> String {
    if rename {
        let matched = rename_from.trim().is_empty()
            || key == rename_from.trim()
            || otd_core::pattern_matches_channel(rename_from, key);
        if matched {
            if rename_to.trim().is_empty() {
                return key.to_string();
            }
            return otd_core::rename_to_at(rename_to, index, key);
        }
        return key.to_string();
    }
    if prefix.trim().is_empty() {
        return key.to_string();
    }
    fallback
        .get(index)
        .cloned()
        .unwrap_or_else(|| format!("{prefix}{}", index + 1))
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
