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
    let input = c.input(0).clone();
    let n = input.num_samples().max(1);
    let rate = if input.channels.is_empty() {
        CONTROL_RATE
    } else {
        input.sample_rate
    };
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
        let v = eval_expr(c, &expr);
        channels.push(Channel::constant(name, v, n));
    }
    if channels.is_empty() {
        return input;
    }
    ChopData::new(channels, rate, input.time_sliced)
}

fn eval_expr(c: &ChopCtx, expr: &str) -> f32 {
    let Some(src) = c.eval.channels else {
        return 0.0;
    };
    match src.eval_python(expr, c.eval, c.path) {
        Some(Ok(v)) => v.as_f32(),
        _ => 0.0,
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
