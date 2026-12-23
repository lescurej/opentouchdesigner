use super::*;

const INSPECTOR_WIDTH: f32 = 400.0;

impl OtdApp {
    pub(super) fn side_panel(&mut self, ui: &mut egui::Ui) {
        let mut expanded = self.show_params_panel;
        let shown = egui::Panel::right("inspector")
            .default_size(INSPECTOR_WIDTH)
            .min_size(320.0)
            .max_size(720.0)
            .resizable(true)
            .show_collapsible(ui, &mut expanded, |ui| {
                let width = ui.available_width();
                if width.is_finite() && width > 1.0 {
                    ui.set_max_width(width);
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let inner = ui.available_width();
                        if inner.is_finite() && inner > 1.0 {
                            ui.set_max_width(inner);
                        }
                        crate::ui_palette::fill_editors(ui);
                        crate::params::show(self, ui);
                    });
            });
        self.show_params_panel = expanded;
        self.params_panel_rect = shown
            .map(|r| r.response.rect)
            .unwrap_or(egui::Rect::NOTHING);
    }
}
