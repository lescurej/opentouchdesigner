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

fn object_xyz(c: &ChopCtx, key: &str) -> [f32; 3] {
    let Some(id) = resolve_op_path(c, &c.s(key)) else {
        return [0.0; 3];
    };
    let node = c.graph.node(id);
    let axis = |name: &str, fallback: &str, idx: usize| {
        node.param(name)
            .or_else(|| node.param(fallback))
            .map(|p| {
                if matches!(p.value, otd_core::Value::Float(_) | otd_core::Value::Int(_)) {
                    p.eval(c.eval).as_f32()
                } else {
                    p.eval(c.eval).as_vec4_f32()[idx]
                }
            })
            .unwrap_or(0.0)
    };
    [
        axis("tx", "translate", 0),
        axis("ty", "translate", 1),
        axis("tz", "translate", 2),
    ]
}

pub(crate) fn cook(c: &mut ChopCtx) -> ChopData {
    let input = c.input(0);
    let listener = object_xyz(c, "listenerobject");
    let source = object_xyz(c, "source0object");
    let dx = source[0] - listener[0];
    let dy = source[1] - listener[1];
    let dz = source[2] - listener[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    let atten = 1.0 / (1.0 + dist / 10.0);
    let pan = (dx / 10.0).clamp(-1.0, 1.0);
    let left_g = ((1.0 - pan) * 0.5).sqrt() * atten;
    let right_g = ((1.0 + pan) * 0.5).sqrt() * atten;
    let rear = ((-dz / 10.0).clamp(0.0, 1.0) * 0.5 + 0.5) * atten;
    let format = c.s("outputformat");
    let n = input
        .channels
        .first()
        .map(|ch| ch.as_slice().len())
        .unwrap_or(1)
        .max(1);
    let mix = |gain: f32| -> Vec<f32> {
        (0..n)
            .map(|i| {
                let mut s = 0.0;
                for ch in &input.channels {
                    s += ch.as_slice().get(i).copied().unwrap_or(0.0);
                }
                s * gain
            })
            .collect()
    };
    let mut channels = vec![
        Channel::new("left", mix(left_g)),
        Channel::new("right", mix(right_g)),
    ];
    if format != "stereo" {
        channels.push(Channel::new("leftrear", mix(left_g * rear)));
        channels.push(Channel::new("rightrear", mix(right_g * rear)));
    }
    if format == "surround" {
        let center = (1.0 - pan.abs()) * atten;
        channels.push(Channel::new("center", mix(center)));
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
