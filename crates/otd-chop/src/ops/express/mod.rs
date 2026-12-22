use otd_core::indexmap::IndexMap;
use otd_core::Param;

use crate::data::{CONTROL_RATE, Channel, ChopData};

use super::{ChopCtx, ChopSpec};

pub(crate) fn params() -> IndexMap<String, Param> {
    let mut m = params! {
        "limitexpr" => Param::bool(false).with_label("Limit Expression"),
    };
    for i in 0..8 {
        m.insert(
            format!("expr{i}expr"),
            Param::str("").with_label(&format!("Expression {i}")),
        );
        m.insert(
            format!("expr{i}name"),
            Param::str("").with_label(&format!("Channel Name {i}")),
        );
    }
    m
}

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    let input = c.input(0);
    let n = input.num_samples().max(1);
    let rate = if input.channels.is_empty() {
        CONTROL_RATE
    } else {
        input.sample_rate
    };
    let src = input.channels.first().map(|ch| ch.as_slice()).unwrap_or(&[]);
    let (lo, hi) = if src.is_empty() {
        (0.0, 0.0)
    } else {
        (
            src.iter().copied().fold(f32::INFINITY, f32::min),
            src.iter().copied().fold(f32::NEG_INFINITY, f32::max),
        )
    };
    let limit = c.b("limitexpr");
    let mut channels = Vec::new();
    for i in 0..8 {
        let expr = c.s(&format!("expr{i}expr"));
        if expr.trim().is_empty() {
            continue;
        }
        let mut name = c.s(&format!("expr{i}name"));
        if name.trim().is_empty() {
            name = format!("chan{i}");
        }
        let uses_val = expr.contains("me.inputVal");
        let cooked = if uses_val {
            expr.replace("me.inputVal", "inputVal")
        } else {
            expr
        };
        let mut samples = Vec::with_capacity(n);
        if uses_val {
            for s in 0..n {
                let input_val = src.get(s).copied().unwrap_or(0.0) as f64;
                let mut v = eval_expr(c, &cooked, &[("inputVal", input_val)]);
                if limit && !src.is_empty() {
                    v = v.clamp(lo, hi);
                }
                samples.push(v);
            }
        } else {
            let mut v = eval_expr(c, &cooked, &[]);
            if limit && !src.is_empty() {
                v = v.clamp(lo, hi);
            }
            samples.resize(n, v);
        }
        channels.push(Channel::new(name, samples));
    }
    if channels.is_empty() {
        return input.clone();
    }
    ChopData::new(channels, rate, input.time_sliced)
}

fn eval_expr(c: &ChopCtx, expr: &str, locals: &[(&str, f64)]) -> f32 {
    let Some(src) = c.eval.channels else {
        return expr.parse().unwrap_or(0.0);
    };
    match src.eval_python_locals(expr, c.eval, c.path, locals) {
        Some(Ok(v)) => v.as_f32(),
        _ => expr.parse().unwrap_or(0.0),
    }
}

pub const TYPE_NAME: &str = "expressCHOP";

pub fn spec() -> ChopSpec {
    super::spec_animated(
        TYPE_NAME,
        "Express",
        &["in"],
        "Evaluate a Python expression per sample (TouchDesigner Express CHOP).",
        params,
        cook,
    )
}
