use egui::{Color32, RichText};
use otd_core::Value;

use crate::app::OtdApp;
use crate::inspector::{param_row_height, td_param_label};

pub(crate) fn file_row(app: &mut OtdApp, ui: &mut egui::Ui, id: otd_core::NodeId, key: &str) {
    let node = app.graph.node(id);
    let param = &node.params[key];
    let label = if param.label.is_empty() {
        key.to_string()
    } else {
        param.label.clone()
    };
    let mut path = param.value.as_str();
    let op_type = node.op_type.clone();
    let mut browse = false;

    ui.horizontal(|ui| {
        td_param_label(ui, &label);
        let browse_w = 72.0;
        let path_w = (ui.available_width() - browse_w - 6.0).max(48.0);
        let response = ui.add(
            egui::TextEdit::singleline(&mut path)
                .desired_width(path_w)
                .min_size(egui::vec2(path_w, param_row_height(ui)))
                .hint_text("path, or drop a file"),
        );
        if response.changed() {
            app.edit(&format!("file:{id:?}"));
            let _ = app.graph.set_param(id, key, Value::Str(path.clone()));
        }
        browse = ui
            .add(egui::Button::new("Browse").min_size([browse_w, param_row_height(ui)].into()))
            .clicked();
    });
    if browse {
        if let Some(p) = crate::media::pick_for(&op_type, key) {
            app.edit(&format!("file:{id:?}"));
            let picked = crate::media::stored_path(app, &p);
            let _ = app.graph.set_param(id, key, Value::Str(picked));
            path = app.graph.node(id).params[key].value.as_str();
        }
    }

    if let Some(dir) = app.graph.base_dir() {
        ui.horizontal(|ui| {
            ui.add_space(crate::inspector::LABEL_W + 8.0);
            ui.label(
                RichText::new(format!("relative to {}", dir.display()))
                    .weak()
                    .small(),
            );
        });
    }
    if let Some(message) = otd_core::media::missing_media_message(&app.graph, path.trim()) {
        ui.horizontal(|ui| {
            ui.add_space(crate::inspector::LABEL_W + 8.0);
            ui.label(
                RichText::new(message)
                    .small()
                    .color(Color32::from_rgb(230, 130, 130)),
            );
        });
    }
}
