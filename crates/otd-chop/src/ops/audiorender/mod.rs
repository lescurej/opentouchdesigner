use otd_core::indexmap::IndexMap;
use otd_core::Param;

use crate::data::{Channel, ChopData};

use super::helpers::resolve_op_path;
use super::{ChopCtx, ChopSpec};

pub(crate) fn params() -> IndexMap<String, Param> {
    params! {
        "outputformat" => Param::menu("stereo", &["stereo", "quad", "surround"]).with_label("Output Format"),
        "listenerobject" => Param::str("").with_label("Listener Object").as_path_ref(),
        "source0object" => Param::str("").with_label("Source 0 Object").as_path_ref(),
        "timeslice" => Param::bool(true).with_label("Time Slice"),
    }
}

fn object_tx(c: &ChopCtx, key: &str) -> f32 {
    let Some(id) = resolve_op_path(c, &c.s(key)) else {
        return 0.0;
    };
    let node = c.graph.node(id);
    node.param("tx")
        .or_else(|| node.param("translate"))
        .map(|p| {
            if matches!(p.value, otd_core::Value::Float(_) | otd_core::Value::Int(_)) {
                p.eval(c.eval).as_f32()
            } else {
                p.eval(c.eval).as_vec4_f32()[0]
            }
        })
        .unwrap_or(0.0)
}

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    let input = c.input(0);
    let listener = object_tx(c, "listenerobject");
    let source = object_tx(c, "source0object");
    let pan = ((source - listener) / 10.0).clamp(-1.0, 1.0);
    let left_g = ((1.0 - pan) * 0.5).sqrt();
    let right_g = ((1.0 + pan) * 0.5).sqrt();
    let format = c.s("outputformat");
    let src = input
        .channels
        .first()
        .map(|ch| ch.as_slice().to_vec())
        .unwrap_or_else(|| vec![0.0]);
    let mut channels = vec![
        Channel::new("left", src.iter().map(|s| s * left_g).collect()),
        Channel::new("right", src.iter().map(|s| s * right_g).collect()),
    ];
    if format != "stereo" {
        channels.push(Channel::new("leftrear", src.iter().map(|s| s * left_g * 0.5).collect()));
        channels.push(Channel::new(
            "rightrear",
            src.iter().map(|s| s * right_g * 0.5).collect(),
        ));
    }
    if format == "surround" {
        channels.push(Channel::constant("center", 0.0, src.len().max(1)));
    }
    ChopData::new(channels, input.sample_rate, input.time_sliced)
}

pub const TYPE_NAME: &str = "audiorenderCHOP";

pub fn spec() -> ChopSpec {
    super::spec_animated(
        TYPE_NAME,
        "Audio Render",
        &["in"],
        "Pan the input from the source object to the listener.",
        params,
        cook,
    )
}
