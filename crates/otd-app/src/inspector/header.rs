use egui::{Align, Color32, Layout, RichText, Ui};
use otd_core::NodeId;

use crate::app::OtdApp;

use super::labels::op_display_label;

pub fn inspector_header_title(app: &OtdApp, id: NodeId) -> String {
    op_display_label(app, id)
}

pub fn header_bar(app: &mut OtdApp, ui: &mut Ui, id: NodeId) {
    let family = app.graph.node(id).family;
    let c = family.color();
    let base = Color32::from_rgb(c[0], c[1], c[2]);
    let header_bg = base.gamma_multiply(0.42);
    let name_bg = base.gamma_multiply(0.58);
    let title = inspector_header_title(app, id);
    let mut name = app.graph.node(id).name.clone();

    egui::Frame::new()
        .fill(header_bg)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), 28.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.label(
                        RichText::new(&title)
                            .strong()
                            .color(Color32::from_rgb(244, 245, 248)),
                    );
                    ui.add_space(8.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let reset_w = 58.0;
                        if ui
                            .add(egui::Button::new("Reset").min_size([reset_w, 22.0].into()))
                            .clicked()
                        {
                            app.reset_node_params(id);
                        }
                        let name_w = (ui.available_width() - 12.0).max(48.0);
                        egui::Frame::new()
                            .fill(name_bg)
                            .inner_margin(egui::Margin::symmetric(6, 2))
                            .corner_radius(3.0)
                            .show(ui, |ui| {
                                let rename = ui.add(
                                    egui::TextEdit::singleline(&mut name)
                                        .desired_width(name_w)
                                        .frame(egui::Frame::NONE),
                                );
                                if rename.changed() {
                                    app.try_set_node_name(id, &name);
                                }
                                if rename.lost_focus() {
                                    app.document.history.end_gesture();
                                }
                            });
                    });
                },
            );
        });
}
