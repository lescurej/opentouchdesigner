use otd_core::{EvalContext, Node};

pub(crate) struct ReduceStep {
    pub sw: u32,
    pub sh: u32,
    pub dw: u32,
    pub dh: u32,
    pub function: f32,
    pub last: bool,
}

pub(crate) enum AnalyzePlan {
    Black,
    Copy,
    Reduce(Vec<ReduceStep>),
}

pub(crate) fn plan(node: &Node, eval: &EvalContext, input: Option<(u32, u32)>) -> AnalyzePlan {
    let Some((mut sw, mut sh)) = input else {
        return AnalyzePlan::Black;
    };
    sw = sw.max(1);
    sh = sh.max(1);
    if sw == 1 && sh == 1 {
        return AnalyzePlan::Copy;
    }
    let function = super::pack(node, eval)[0][2];
    let mut steps = Vec::new();
    for _ in 0..24 {
        if sw <= 1 && sh <= 1 {
            break;
        }
        let dw = sw.div_ceil(2);
        let dh = sh.div_ceil(2);
        let last = dw <= 1 && dh <= 1;
        steps.push(ReduceStep {
            sw,
            sh,
            dw,
            dh,
            function,
            last,
        });
        sw = dw.max(1);
        sh = dh.max(1);
        if last {
            break;
        }
    }
    AnalyzePlan::Reduce(steps)
}
