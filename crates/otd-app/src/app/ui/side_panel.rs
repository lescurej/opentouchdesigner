use super::*;

const INSPECTOR_MIN: f32 = 320.0;

impl OtdApp {
    pub(super) fn side_panel(&mut self, ui: &mut egui::Ui) {
        let mut expanded = self.show_params_panel;
        let frame = egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin {
            left: 0,
            right: 0,
            top: 6,
            bottom: 0,
        });
        let max_width = (ui.ctx().content_rect().width() - 240.0).max(INSPECTOR_MIN);
        self.inspector_width = self.inspector_width.clamp(INSPECTOR_MIN, max_width);
        let shown = egui::Panel::right("params")
            .exact_size(self.inspector_width)
            .frame(frame)
            .show_collapsible(ui, &mut expanded, |ui| {
                let width = ui.max_rect().width();
                if width.is_finite() && width > 1.0 {
                    ui.set_max_width(width);
                }
                crate::ui_palette::fill_editors(ui);
                crate::params::show(self, ui);
            });
        if expanded {
            if let Some(inner) = &shown {
                let rect = inner.response.rect;
                let handle = egui::Rect::from_min_max(
                    egui::pos2(rect.left(), rect.top()),
                    egui::pos2(rect.left() + 8.0, rect.bottom()),
                );
                let resize =
                    ui.interact(handle, ui.id().with("params_resize"), egui::Sense::drag());
                if resize.dragged() {
                    if let Some(pos) = resize.interact_pointer_pos() {
                        self.inspector_width =
                            (rect.right() - pos.x).clamp(INSPECTOR_MIN, max_width);
                    }
                }
                if resize.hovered() || resize.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }
            }
        }
        self.show_params_panel = expanded;
        self.params_panel_rect = shown
            .map(|r| r.response.rect)
            .unwrap_or(egui::Rect::NOTHING);
    }
}
