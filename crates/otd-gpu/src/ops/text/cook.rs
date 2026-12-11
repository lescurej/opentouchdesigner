use otd_core::{EvalContext, Node};

use super::raster::{self, FontCache};

pub(crate) struct Coverage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub key: String,
}

pub(crate) enum TextDraw {
    Blank {
        status: Option<String>,
    },
    Shade {
        upload: Option<Coverage>,
        clear_status: bool,
    },
}

pub(crate) fn body(eval: &EvalContext, node: &Node, top_path: &str) -> String {
    let field_ref = node
        .param("field")
        .map(|p| p.eval(eval).as_str())
        .unwrap_or_default();
    let dat_ref = node
        .param("dat")
        .map(|p| p.eval(eval).as_str())
        .unwrap_or_default();
    if let Some(net) = eval.channels {
        if !dat_ref.trim().is_empty() {
            if let Some(path) = net.resolve_operator_path(top_path, dat_ref.trim()) {
                if let Some(t) = net.dat_text(&path) {
                    return t;
                }
            }
        }
        if !field_ref.trim().is_empty() {
            if let Some(path) = net.resolve_operator_path(top_path, field_ref.trim()) {
                if let Some(v) = net.param_value(&path, "text") {
                    return v.as_str();
                }
            }
        }
    }
    node.param("text")
        .map(|p| p.eval(eval).as_str())
        .unwrap_or_default()
}

pub(crate) fn draw(
    fonts: &mut FontCache,
    previous_key: Option<&str>,
    node: &Node,
    eval: &EvalContext,
    width: u32,
    height: u32,
    label: &str,
) -> TextDraw {
    let text = |key: &str| {
        node.param(key)
            .map(|p| p.eval(eval).as_str())
            .unwrap_or_default()
    };
    let number = |key: &str, fallback: f32| {
        node.param(key)
            .map(|p| p.eval(eval).as_f32())
            .unwrap_or(fallback)
    };
    let index = |key: &str| {
        node.param(key)
            .map(|p| p.menu_index(&p.eval(eval).as_str()))
            .unwrap_or(0)
    };

    let font_path = text("font");
    let layout = raster::Layout {
        text: body(eval, node, label),
        size: number("size", 48.0).max(1.0),
        line_spacing: number("linespacing", 1.2),
        horizontal: raster::Align::from_index(index("halign")),
        vertical: raster::Align::from_index(index("valign")),
        width,
        height,
        wrap: node
            .param("wrap")
            .map(|p| p.eval(eval).as_bool())
            .unwrap_or(true),
    };
    let key = format!(
        "{font_path}|{}|{}|{}|{}|{}|{width}x{height}|{}",
        layout.text,
        layout.size,
        layout.line_spacing,
        index("halign"),
        index("valign"),
        layout.wrap
    );
    if previous_key == Some(key.as_str()) {
        return TextDraw::Shade {
            upload: None,
            clear_status: false,
        };
    }
    match fonts.get(&font_path) {
        Ok(font) => {
            let raster = raster::rasterise(font, &layout);
            TextDraw::Shade {
                upload: Some(Coverage {
                    width: raster.width,
                    height: raster.height,
                    pixels: raster.pixels,
                    key,
                }),
                clear_status: true,
            }
        }
        Err(e) => TextDraw::Blank { status: Some(e) },
    }
}
