use otd_core::{EvalContext, Node, Value};

fn val(node: &Node, ctx: &EvalContext, key: &str) -> Value {
    node.param(key)
        .map(|p| p.eval(ctx))
        .unwrap_or(Value::Float(0.0))
}

pub fn f(node: &Node, ctx: &EvalContext, key: &str) -> f32 {
    val(node, ctx, key).as_f32()
}

pub fn b(node: &Node, ctx: &EvalContext, key: &str) -> bool {
    val(node, ctx, key).as_bool()
}

pub fn s(node: &Node, ctx: &EvalContext, key: &str) -> String {
    val(node, ctx, key).as_str()
}

pub fn v3(node: &Node, ctx: &EvalContext, key: &str) -> [f32; 3] {
    let v = val(node, ctx, key).as_vec4_f32();
    [v[0], v[1], v[2]]
}

fn scalar_or_vec(
    node: &Node,
    ctx: &EvalContext,
    scalar: [&str; 3],
    vec: &str,
    default: [f32; 3],
) -> [f32; 3] {
    if node.params.contains_key(scalar[0])
        && matches!(
            node.param(scalar[0]).map(|p| &p.value),
            Some(otd_core::Value::Float(_) | otd_core::Value::Int(_))
        )
    {
        let s = [
            f(node, ctx, scalar[0]),
            f(node, ctx, scalar[1]),
            f(node, ctx, scalar[2]),
        ];
        if s != default || !node.params.contains_key(vec) {
            return s;
        }
        let v = v3(node, ctx, vec);
        if v != default {
            return v;
        }
        return s;
    }
    if node.params.contains_key(vec) {
        v3(node, ctx, vec)
    } else {
        default
    }
}

pub fn xform_translate(node: &Node, ctx: &EvalContext) -> [f32; 3] {
    scalar_or_vec(node, ctx, ["tx", "ty", "tz"], "translate", [0.0, 0.0, 0.0])
}

pub fn xform_rotate(node: &Node, ctx: &EvalContext) -> [f32; 3] {
    scalar_or_vec(node, ctx, ["rx", "ry", "rz"], "rotate", [0.0, 0.0, 0.0])
}

pub fn xform_scale(node: &Node, ctx: &EvalContext) -> [f32; 3] {
    scalar_or_vec(node, ctx, ["sx", "sy", "sz"], "scale", [1.0, 1.0, 1.0])
}

pub fn xform_pivot(node: &Node, ctx: &EvalContext) -> [f32; 3] {
    [f(node, ctx, "px"), f(node, ctx, "py"), f(node, ctx, "pz")]
}

pub fn xform_rord(node: &Node, ctx: &EvalContext) -> String {
    let rord = s(node, ctx, "rord");
    if rord.trim().is_empty() {
        "xyz".into()
    } else {
        rord
    }
}

pub fn v4(node: &Node, ctx: &EvalContext, key: &str) -> [f32; 4] {
    val(node, ctx, key).as_vec4_f32()
}

pub fn menu(node: &Node, ctx: &EvalContext, key: &str) -> usize {
    let Some(p) = node.param(key) else { return 0 };
    let chosen = p.eval(ctx).as_str();
    p.menu_index(&chosen)
}
