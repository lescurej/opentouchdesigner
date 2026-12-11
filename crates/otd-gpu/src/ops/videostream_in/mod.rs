use otd_core::indexmap::IndexMap;
use otd_core::{Connector, EvalContext, Family, Node, OpDef, Param};

use super::helpers::pack_none;
use super::{NULL_SHADER, Sizing, TopCook, TopSpec};

pub const VIDEO_STREAM_IN: &str = "videostreaminTOP";
pub const TYPE_NAME: &str = VIDEO_STREAM_IN;

fn params() -> IndexMap<String, Param> {
    params! {
        "url" => Param::str("").with_label("URL"),
        "active" => Param::bool(true).with_label("Active"),
    }
}

pub(crate) fn idle(url: &str) -> bool {
    url.trim().is_empty()
}

pub(crate) fn endpoint(node: &Node, eval: &EvalContext) -> (String, String) {
    let url = node
        .param("url")
        .map(|p| p.eval(eval).as_str())
        .unwrap_or_default();
    (format!("stream:{url}"), url)
}

pub(crate) fn open(key: String, url: &str) -> Result<crate::video::Source, String> {
    crate::video::Source::stream(key, url)
}

fn pack(_n: &Node, _c: &EvalContext) -> super::PackedParams {
    pack_none(_n, _c)
}

pub fn spec() -> TopSpec {
    TopSpec {
        def: OpDef {
            type_name: TYPE_NAME,
            input_families: &[],
            label: "Video Stream In",
            family: Family::Top,
            inputs: &[],
            summary: "Reads a network stream (RTSP, HTTP, HLS) through ffmpeg.",
            time_dependent: true,
            params,
            connector: Connector::None,
        },
        shader: NULL_SHADER,
        sizing: Sizing::Params,
        two_pass: false,
        dynamic_shader: false,
        pack,
        cook: TopCook::VideoIn,
    }
}