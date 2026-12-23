use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use otd_core::Value;

pub const LABEL_W: f32 = 128.0;
pub const MODE_W: f32 = 22.0;

const ROW_BG: Color32 = Color32::from_rgb(32, 33, 38);
const ROW_BG_ALT: Color32 = Color32::from_rgb(28, 29, 34);
const LABEL: Color32 = Color32::from_rgb(196, 198, 208);
const TRACK: Color32 = Color32::from_rgb(58, 60, 70);
const TRACK_FILL: Color32 = Color32::from_rgb(92, 148, 214);
const HANDLE: Color32 = Color32::from_rgb(236, 238, 244);
const ICON: Color32 = Color32::from_rgb(210, 212, 220);
const TOGGLE_ON: Color32 = Color32::from_rgb(78, 82, 94);
const TOGGLE_OFF: Color32 = Color32::from_rgb(42, 43, 50);

#[derive(Clone, Copy)]
pub enum Icon {
    Up,
    Down,
    Close,
    Plus,
}

pub fn param_row_height(ui: &Ui) -> f32 {
    (ui.spacing().button_padding.y * 2.0 + ui.text_style_height(&egui::TextStyle::Button))
        .max(ui.spacing().interact_size.y)
        .max(22.0)
}

pub fn param_row(ui: &mut Ui, alt: bool, add: impl FnOnce(&mut Ui)) {
    let fill = if alt { ROW_BG_ALT } else { ROW_BG };
    egui::Frame::new()
        .fill(fill)
        .inner_margin(egui::Margin::symmetric(6, 3))
        .corner_radius(3.0)
        .show(ui, |ui| {
            let width = ui.max_rect().width().min(ui.available_width());
            if width.is_finite() && width > 1.0 {
                ui.set_min_width(width);
                ui.set_max_width(width);
            }
            add(ui);
        });
    ui.add_space(2.0);
}

pub fn td_param_label(ui: &mut Ui, label: &str) {
    ui.allocate_ui_with_layout(
        egui::vec2(LABEL_W, param_row_height(ui)),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.add(egui::Label::new(RichText::new(label).color(LABEL)).truncate());
        },
    );
}

pub fn mode_button(ui: &mut Ui, expression: bool) -> egui::Response {
    let row_h = param_row_height(ui);
    let (glyph, tint) = if expression {
        ("f", Color32::from_rgb(150, 200, 255))
    } else {
        ("=", Color32::from_rgb(168, 170, 180))
    };
    ui.add(egui::Button::new(RichText::new(glyph).color(tint)).min_size([MODE_W, row_h].into()))
        .on_hover_text("Constant / Expression")
}

pub fn icon_button(ui: &mut Ui, icon: Icon, tip: &str) -> bool {
    let size = Vec2::splat(18.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hovered = response.hovered();
    let fill = if response.is_pointer_button_down_on() {
        Color32::from_rgb(70, 74, 86)
    } else if hovered {
        Color32::from_rgb(54, 56, 66)
    } else {
        Color32::from_rgb(40, 41, 48)
    };
    ui.painter().rect_filled(rect, 3.0, fill);
    paint_icon(ui, rect.shrink(4.0), icon, ICON);
    response.on_hover_text(tip).clicked()
}

fn paint_icon(ui: &Ui, rect: Rect, icon: Icon, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    let c = rect.center();
    match icon {
        Icon::Up => {
            ui.painter().line_segment(
                [
                    Pos2::new(rect.left(), c.y + 2.0),
                    Pos2::new(c.x, rect.top()),
                ],
                stroke,
            );
            ui.painter().line_segment(
                [
                    Pos2::new(c.x, rect.top()),
                    Pos2::new(rect.right(), c.y + 2.0),
                ],
                stroke,
            );
        }
        Icon::Down => {
            ui.painter().line_segment(
                [
                    Pos2::new(rect.left(), c.y - 2.0),
                    Pos2::new(c.x, rect.bottom()),
                ],
                stroke,
            );
            ui.painter().line_segment(
                [
                    Pos2::new(c.x, rect.bottom()),
                    Pos2::new(rect.right(), c.y - 2.0),
                ],
                stroke,
            );
        }
        Icon::Close => {
            ui.painter()
                .line_segment([rect.left_top(), rect.right_bottom()], stroke);
            ui.painter()
                .line_segment([rect.right_top(), rect.left_bottom()], stroke);
        }
        Icon::Plus => {
            ui.painter().line_segment(
                [Pos2::new(c.x, rect.top()), Pos2::new(c.x, rect.bottom())],
                stroke,
            );
            ui.painter().line_segment(
                [Pos2::new(rect.left(), c.y), Pos2::new(rect.right(), c.y)],
                stroke,
            );
        }
    }
}

pub fn panel_param_row(
    ui: &mut Ui,
    label: &str,
    key: &str,
    value: &mut Value,
    range: Option<(f64, f64)>,
    menu: Option<&[otd_core::SelectOption]>,
    button_value: bool,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        td_param_label(ui, label);
        if button_value {
            let mut on = value.as_f64() >= 0.5;
            if td_toggle(ui, &mut on) {
                *value = Value::Float(if on { 1.0 } else { 0.0 });
                changed = true;
            }
        } else if matches!(value, Value::Float(_) | Value::Int(_)) && range.is_some() {
            changed |= td_slider_field(ui, key, value, range);
        } else {
            changed |= value_widget_basic(ui, key, value, range, menu, false);
        }
    });
    changed
}

pub fn td_toggle(ui: &mut Ui, value: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if toggle_half(ui, "Off", !*value) && *value {
            *value = false;
            changed = true;
        }
        if toggle_half(ui, "On", *value) && !*value {
            *value = true;
            changed = true;
        }
    });
    changed
}

fn toggle_half(ui: &mut Ui, label: &str, selected: bool) -> bool {
    let row_h = param_row_height(ui);
    let fill = if selected { TOGGLE_ON } else { TOGGLE_OFF };
    let text = if selected {
        Color32::from_rgb(240, 242, 248)
    } else {
        Color32::from_rgb(150, 152, 162)
    };
    ui.add(
        egui::Button::new(RichText::new(label).color(text))
            .fill(fill)
            .min_size([36.0, row_h].into())
            .corner_radius(3.0),
    )
    .clicked()
}

pub fn td_slider_field(
    ui: &mut Ui,
    key: &str,
    value: &mut Value,
    range: Option<(f64, f64)>,
) -> bool {
    match value {
        Value::Float(v) => {
            let mut changed = ui
                .add(
                    egui::DragValue::new(v)
                        .speed(0.01)
                        .max_decimals(4)
                        .min_decimals(2),
                )
                .changed();
            if let Some((lo, hi)) = range {
                changed |= td_slider(ui, v, lo, hi);
            }
            changed
        }
        Value::Int(v) => {
            let mut n = *v as f64;
            let mut changed = ui.add(egui::DragValue::new(v).speed(1.0)).changed();
            if changed {
                n = *v as f64;
            }
            if let Some((lo, hi)) = range {
                if td_slider(ui, &mut n, lo, hi) {
                    *v = n.round() as i64;
                    changed = true;
                }
            }
            let _ = key;
            changed
        }
        _ => value_widget_basic(ui, key, value, range, None, false),
    }
}

fn td_slider(ui: &mut Ui, value: &mut f64, lo: f64, hi: f64) -> bool {
    let height = param_row_height(ui);
    let width = ui.available_width().min(ui.max_rect().width()).max(48.0);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, height), Sense::click_and_drag());
    let track = Rect::from_center_size(rect.center(), Vec2::new(rect.width() - 10.0, 5.0));
    let span = (hi - lo).abs().max(f64::EPSILON);
    let mut t = ((*value - lo) / span).clamp(0.0, 1.0) as f32;
    let mut changed = false;
    if response.dragged() || response.clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            t = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
            let next = lo + f64::from(t) * (hi - lo);
            if (next - *value).abs() > f64::EPSILON {
                *value = next;
                changed = true;
            }
        }
    }
    ui.painter().rect_filled(track, 2.5, TRACK);
    let fill_w = track.width() * t;
    if fill_w > 0.5 {
        ui.painter().rect_filled(
            Rect::from_min_size(track.min, Vec2::new(fill_w, track.height())),
            2.5,
            TRACK_FILL,
        );
    }
    let handle = Pos2::new(track.left() + fill_w, track.center().y);
    ui.painter().circle_filled(handle, 6.0, HANDLE);
    ui.painter()
        .circle_stroke(handle, 6.0, Stroke::new(1.0, Color32::from_rgb(20, 22, 28)));
    changed
}

fn drag_components(ui: &mut Ui, values: &mut [f64]) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        let n = values.len().max(1) as f32;
        let w = ((ui.available_width() - 8.0 * (n - 1.0)) / n).clamp(36.0, 88.0);
        for c in values.iter_mut() {
            changed |= ui
                .add_sized(
                    [w, param_row_height(ui)],
                    egui::DragValue::new(c).speed(0.01).max_decimals(4),
                )
                .changed();
        }
    });
    changed
}

pub fn value_widget_basic(
    ui: &mut Ui,
    key: &str,
    value: &mut Value,
    range: Option<(f64, f64)>,
    menu: Option<&[otd_core::SelectOption]>,
    refresh_live_devices: bool,
) -> bool {
    if let Some(items) = menu {
        let mut current = value.as_str();
        let mut changed = false;
        let shown = items
            .iter()
            .find(|item| current == item.value || current == item.option)
            .map(|item| {
                if item.option.is_empty() {
                    item.value.clone()
                } else {
                    item.option.clone()
                }
            })
            .unwrap_or_else(|| current.clone());
        let width = ui.available_width().min(ui.max_rect().width()).max(40.0);
        let button_padding = ui.spacing().button_padding;
        let height = param_row_height(ui);
        let mut response = None;
        ui.allocate_ui_with_layout(
            egui::vec2(width, height),
            egui::Layout::left_to_right(egui::Align::Min),
            |ui| {
                response = Some(
                    egui::ComboBox::from_id_salt(key)
                        .selected_text(shown)
                        .width(width)
                        .popup_style(egui::style::StyleModifier::from(
                            move |style: &mut egui::Style| {
                                style.spacing.menu_margin = egui::Margin::ZERO;
                                style.spacing.item_spacing.y = 0.0;
                                style.spacing.button_padding = button_padding;
                                style.wrap_mode = Some(egui::TextWrapMode::Extend);
                            },
                        ))
                        .show_ui(ui, |ui| {
                            ui.with_layout(
                                egui::Layout::top_down_justified(egui::Align::Min),
                                |ui| {
                                    for item in items {
                                        let label = if item.option.is_empty() {
                                            item.value.as_str()
                                        } else {
                                            item.option.as_str()
                                        };
                                        let hit = current == item.value || current == item.option;
                                        if ui.selectable_label(hit, label).clicked() {
                                            current = item.value.clone();
                                            changed = true;
                                        }
                                    }
                                },
                            );
                        }),
                );
            },
        );
        let response = response.expect("combo box");
        if refresh_live_devices && response.response.clicked() {
            otd_chop::io::refresh_audio_device_lists();
        }
        if changed {
            *value = match value {
                Value::Select(_) => Value::Select(current),
                _ => Value::Str(current),
            };
        }
        return changed;
    }

    match value {
        Value::Float(v) => match range {
            Some(_) => td_slider_field(ui, key, value, range),
            None => ui.add(egui::DragValue::new(v).speed(0.01)).changed(),
        },
        Value::Int(v) => match range {
            Some(_) => td_slider_field(ui, key, value, range),
            None => ui.add(egui::DragValue::new(v).speed(1.0)).changed(),
        },
        Value::Bool(v) => td_toggle(ui, v),
        Value::Str(v) => ui
            .add(egui::TextEdit::singleline(v).desired_width(ui.available_width().max(40.0)))
            .changed(),
        Value::Select(v) => ui
            .add(egui::TextEdit::singleline(v).desired_width(ui.available_width().max(40.0)))
            .changed(),
        Value::Vec2(v) => drag_components(ui, v),
        Value::Vec3(v) => drag_components(ui, v),
        Value::Vec4(v) => {
            if key.contains("color") {
                let mut rgba = [v[0] as f32, v[1] as f32, v[2] as f32, v[3] as f32];
                if ui.color_edit_button_rgba_unmultiplied(&mut rgba).changed() {
                    *v = [
                        rgba[0] as f64,
                        rgba[1] as f64,
                        rgba[2] as f64,
                        rgba[3] as f64,
                    ];
                    return true;
                }
                false
            } else {
                drag_components(ui, v)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use otd_core::SelectOption;

    fn texts(output: &egui::FullOutput) -> Vec<(String, egui::Pos2)> {
        fn walk(shape: &egui::Shape, out: &mut Vec<(String, egui::Pos2)>) {
            match shape {
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        walk(shape, out);
                    }
                }
                egui::Shape::Text(text) => {
                    out.push((text.galley.text().to_owned(), text.pos));
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for clipped in &output.shapes {
            walk(&clipped.shape, &mut out);
        }
        out
    }

    fn input() -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 600.0),
            )),
            ..Default::default()
        }
    }

    fn paint_row(
        ctx: &egui::Context,
        value: &mut Value,
        menu: &[SelectOption],
        input: egui::RawInput,
    ) -> egui::FullOutput {
        ctx.run_ui(input, |ui| {
            ui.set_max_width(400.0);
            crate::ui_palette::fill_editors(ui);
            ui.horizontal(|ui| {
                let row_h = param_row_height(ui);
                ui.allocate_ui_with_layout(
                    egui::vec2(LABEL_W, row_h),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.label("Function");
                    },
                );
                ui.add(egui::Button::new("=").min_size([MODE_W, row_h].into()));
                let remain = ui.available_width();
                ui.spacing_mut().text_edit_width = remain.max(36.0);
                value_widget_basic(ui, "function", value, None, Some(menu), false);
            });
        })
    }

    fn text_pos(output: &egui::FullOutput, label: &str) -> egui::Pos2 {
        texts(output)
            .into_iter()
            .find(|(text, _)| text == label)
            .map(|(_, pos)| pos)
            .unwrap_or_else(|| panic!("missing text {label}"))
    }

    #[test]
    fn ranged_float_aligns_with_the_row_label() {
        let ctx = egui::Context::default();
        crate::ui_palette::apply(
            &ctx,
            crate::settings::UiPalette::Classic,
            crate::settings::UiTheme::Dark,
            None,
        );
        let mut value = Value::Float(60.0);
        let paint = |value: &mut Value| {
            ctx.run_ui(input(), |ui| {
                ui.set_max_width(400.0);
                crate::ui_palette::fill_editors(ui);
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.horizontal(|ui| {
                    let row_h = param_row_height(ui);
                    ui.allocate_ui_with_layout(
                        egui::vec2(LABEL_W, row_h),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            ui.label("Sample Rate");
                        },
                    );
                    ui.add(egui::Button::new("=").min_size([MODE_W, row_h].into()));
                    td_slider_field(ui, "rate", value, Some((1.0, 240.0)));
                });
            })
        };
        let _ = paint(&mut value);
        let output = paint(&mut value);
        let label = text_pos(&output, "Sample Rate");
        let equals = text_pos(&output, "=");
        let float = texts(&output)
            .into_iter()
            .find(|(text, _)| text.contains("60"))
            .map(|(_, pos)| pos)
            .expect("float");
        assert!((label.y - equals.y).abs() < 0.6);
        assert!((label.y - float.y).abs() < 1.2);
        assert!((equals.y - float.y).abs() < 1.2);
    }

    #[test]
    fn select_options_align_with_the_closed_value() {
        let ctx = egui::Context::default();
        crate::ui_palette::apply(
            &ctx,
            crate::settings::UiPalette::Classic,
            crate::settings::UiTheme::Dark,
            None,
        );
        let menu = [
            SelectOption::same("average"),
            SelectOption::same("minimum"),
            SelectOption::same("maximum"),
        ];
        let mut value = Value::Select("average".into());
        let closed = paint_row(&ctx, &mut value, &menu, input());
        let closed_value = text_pos(&closed, "average");
        let equals = text_pos(&closed, "=");
        assert!((closed_value.y - equals.y).abs() < 0.6);

        let numeric_ctx = egui::Context::default();
        crate::ui_palette::apply(
            &numeric_ctx,
            crate::settings::UiPalette::Classic,
            crate::settings::UiTheme::Dark,
            None,
        );
        let mut number = Value::Float(1.0);
        let numeric = numeric_ctx.run_ui(input(), |ui| {
            ui.set_max_width(400.0);
            crate::ui_palette::fill_editors(ui);
            ui.horizontal(|ui| {
                let row_h = param_row_height(ui);
                ui.allocate_ui_with_layout(
                    egui::vec2(LABEL_W, row_h),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.label("Period");
                    },
                );
                ui.add(egui::Button::new("=").min_size([MODE_W, row_h].into()));
                value_widget_basic(ui, "period", &mut number, None, None, false);
            });
        });
        let numeric_value = text_pos(&numeric, "1.00");
        assert!((closed_value.x - numeric_value.x).abs() < 0.6);
        assert!((closed_value.y - numeric_value.y).abs() < 0.6);

        let click = closed_value + egui::vec2(8.0, 6.0);
        let mut press = input();
        press.events.push(egui::Event::PointerMoved(click));
        press.events.push(egui::Event::PointerButton {
            pos: click,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        let _ = paint_row(&ctx, &mut value, &menu, press);
        let mut release = input();
        release.events.push(egui::Event::PointerMoved(click));
        release.events.push(egui::Event::PointerButton {
            pos: click,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        let _ = paint_row(&ctx, &mut value, &menu, release);
        let open = paint_row(&ctx, &mut value, &menu, input());
        let option_xs: Vec<f32> = ["average", "minimum", "maximum"]
            .into_iter()
            .map(|label| {
                texts(&open)
                    .into_iter()
                    .filter(|(text, pos)| text == label && pos.y > closed_value.y + 8.0)
                    .map(|(_, pos)| pos.x)
                    .next()
                    .unwrap_or_else(|| panic!("missing option {label}"))
            })
            .collect();
        assert!(option_xs
            .windows(2)
            .all(|pair| (pair[0] - pair[1]).abs() < 0.6));
        assert!((option_xs[0] - closed_value.x).abs() < 1.0);
    }
}
