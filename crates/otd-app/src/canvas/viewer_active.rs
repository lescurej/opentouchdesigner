use egui::{CursorIcon, PointerButton, Pos2, Rect, Sense, Ui, Vec2};
use otd_core::{Family, NodeId};

use crate::app::OtdApp;
use crate::canvas::callback_embed::main_node_world_height;
use crate::canvas::chop::node_world_size;
use crate::canvas::layout::node_layout;

const TOP_ZOOM_MIN: f32 = 0.05;
const TOP_ZOOM_MAX: f32 = 64.0;

pub(crate) fn viewer_operating(ui: &Ui, viewer_on: bool, viewer_active: bool) -> bool {
    if !viewer_on {
        return false;
    }
    viewer_active || ui.input(|i| i.modifiers.alt && !i.modifiers.command && !i.modifiers.ctrl)
}

pub(crate) fn top_viewer_screen_rect(body: Rect, aspect: f32, pan: Vec2, zoom: f32) -> Rect {
    let fit = if aspect > body.width() / body.height() {
        let h = body.width() / aspect;
        Rect::from_center_size(body.center(), Vec2::new(body.width(), h))
    } else {
        let w = body.height() * aspect;
        Rect::from_center_size(body.center(), Vec2::new(w, body.height()))
    };
    let z = zoom.clamp(TOP_ZOOM_MIN, TOP_ZOOM_MAX);
    Rect::from_center_size(fit.center() + pan, fit.size() * z)
}

pub(crate) fn handle_top_viewer_input(
    app: &mut OtdApp,
    ui: &mut Ui,
    id: NodeId,
    body: Rect,
    aspect: f32,
) {
    let resp = ui.interact(
        body,
        egui::Id::new(("viewer_top", id)),
        Sense::click_and_drag(),
    );
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    if resp.double_clicked() {
        app.canvas.viewer_top_pan.remove(&id);
        app.canvas.viewer_top_zoom.remove(&id);
    }
    if resp.dragged() {
        let entry = app.canvas.viewer_top_pan.entry(id).or_default();
        *entry += resp.drag_delta();
    }
    if resp.hovered() {
        let scroll = consume_wheel_y(ui);
        if scroll.abs() > 0.0 {
            let old = app
                .canvas
                .viewer_top_zoom
                .get(&id)
                .copied()
                .unwrap_or(1.0)
                .clamp(TOP_ZOOM_MIN, TOP_ZOOM_MAX);
            let new =
                (old * (1.0 - scroll * 0.002).clamp(0.85, 1.15)).clamp(TOP_ZOOM_MIN, TOP_ZOOM_MAX);
            let pan = app.canvas.viewer_top_pan.entry(id).or_default();
            if let Some(pointer) = ui.ctx().pointer_hover_pos() {
                let fit_center = top_fit_center(body, aspect);
                let old_center = fit_center + *pan;
                let scale = new / old.max(1e-6);
                let new_center = pointer + (old_center - pointer) * scale;
                *pan = new_center - fit_center;
            }
            app.canvas.viewer_top_zoom.insert(id, new);
        }
    }
}

pub(crate) fn top_viewer_screen_rect_for(
    app: &OtdApp,
    id: NodeId,
    body: Rect,
    aspect: f32,
) -> Rect {
    let pan = app
        .canvas
        .viewer_top_pan
        .get(&id)
        .copied()
        .unwrap_or_default();
    let zoom = app.canvas.viewer_top_zoom.get(&id).copied().unwrap_or(1.0);
    top_viewer_screen_rect(body, aspect, pan, zoom)
}

pub(crate) fn apply_panel_edits(
    app: &mut OtdApp,
    edits: &[crate::app::PanelEdit],
    pointer_down: bool,
) {
    if !edits.is_empty() {
        app.edit("panel");
        for edit in edits {
            match edit {
                crate::app::PanelEdit::Value(id, value) => {
                    let _ = app
                        .graph
                        .set_param(*id, "value", otd_core::Value::Float(*value));
                }
                crate::app::PanelEdit::Text(id, text) => {
                    let _ = app
                        .graph
                        .set_param(*id, "text", otd_core::Value::Str(text.clone()));
                }
            }
        }
        app.canvas.panel_gesture = true;
    }
    finish_panel_gesture(app, pointer_down);
}

pub(crate) fn finish_panel_gesture(app: &mut OtdApp, pointer_down: bool) {
    if !pointer_down && app.canvas.panel_gesture {
        app.document.history.end_gesture();
        app.canvas.panel_gesture = false;
    }
}

pub(crate) fn dat_viewer_scroll(app: &OtdApp, id: NodeId) -> Vec2 {
    app.canvas
        .viewer_dat_scroll
        .get(&id)
        .copied()
        .unwrap_or_default()
}

pub(crate) fn handle_dat_viewer_input(app: &mut OtdApp, ui: &mut Ui, id: NodeId, body: Rect) {
    let resp = ui.interact(
        body,
        egui::Id::new(("viewer_dat", id)),
        Sense::click_and_drag(),
    );
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    let scroll = app.canvas.viewer_dat_scroll.entry(id).or_default();
    if resp.dragged() {
        *scroll -= resp.drag_delta();
        scroll.x = scroll.x.max(0.0);
        scroll.y = scroll.y.max(0.0);
    }
    if resp.hovered() {
        let wheel = consume_wheel(ui);
        if wheel != Vec2::ZERO {
            scroll.y -= wheel.y;
            scroll.x -= wheel.x;
            scroll.x = scroll.x.max(0.0);
            scroll.y = scroll.y.max(0.0);
        }
    }
}

pub(crate) fn handle_sop_viewer_input(app: &mut OtdApp, ui: &mut Ui, id: NodeId, body: Rect) {
    let resp = ui.interact(
        body,
        egui::Id::new(("viewer_sop", id)),
        Sense::click_and_drag(),
    );
    let tumbling = resp.dragged_by(PointerButton::Primary) && !ui.input(|i| i.modifiers.shift);
    let tracking = resp.dragged_by(PointerButton::Secondary)
        || (resp.dragged_by(PointerButton::Primary) && ui.input(|i| i.modifiers.shift));
    let dollying = resp.dragged_by(PointerButton::Middle);
    if tumbling || tracking || dollying || resp.hovered() {
        ui.ctx().set_cursor_icon(if tracking {
            CursorIcon::AllScroll
        } else if dollying {
            CursorIcon::ZoomIn
        } else {
            CursorIcon::Grab
        });
    }
    if resp.double_clicked() {
        app.canvas
            .viewer_sop_orbit
            .insert(id, otd_gpu::OrbitCamera::reset_view());
        return;
    }
    resp.context_menu(|ui| {
        if ui.button("Home").clicked() {
            app.canvas
                .viewer_sop_orbit
                .insert(id, otd_gpu::OrbitCamera::reset_view());
            ui.close();
        }
    });
    let radius = sop_orbit_radius(app, id);
    let view = body;
    let aspect = (body.width() / body.height().max(1.0)).max(1e-3);
    let pointer = ui
        .ctx()
        .pointer_interact_pos()
        .or_else(|| ui.ctx().pointer_hover_pos())
        .unwrap_or(view.center());
    let ndc = cursor_ndc(view, pointer);
    if tumbling {
        let delta = resp.drag_delta();
        app.canvas
            .viewer_sop_orbit
            .entry(id)
            .or_default()
            .tumble(delta.x, delta.y);
    } else if tracking {
        let delta = resp.drag_delta();
        app.canvas.viewer_sop_orbit.entry(id).or_default().track(
            delta.x,
            delta.y,
            radius,
            view.height(),
            aspect,
        );
    } else if dollying {
        let delta = resp.drag_delta();
        let factor = (delta.y * 0.01).exp();
        app.canvas
            .viewer_sop_orbit
            .entry(id)
            .or_default()
            .dolly(factor, ndc, radius, aspect);
    }
    if resp.hovered() {
        let scroll = consume_wheel_y(ui);
        if scroll.abs() > 0.0 {
            let factor = (-scroll * 0.003).exp();
            app.canvas
                .viewer_sop_orbit
                .entry(id)
                .or_default()
                .dolly(factor, ndc, radius, aspect);
        }
    }
}

pub(crate) fn home_hovered_sop_viewer(app: &mut OtdApp, ui: &Ui) -> bool {
    let id = ui
        .ctx()
        .pointer_hover_pos()
        .and_then(|pointer| hovered_operating_sop(app, ui, pointer))
        .or_else(|| selected_sop_viewer(app));
    let Some(id) = id else {
        return false;
    };
    app.canvas
        .viewer_sop_orbit
        .insert(id, otd_gpu::OrbitCamera::reset_view());
    true
}

fn selected_sop_viewer(app: &OtdApp) -> Option<NodeId> {
    let id = app.canvas.selected?;
    if !app.graph.contains(id) {
        return None;
    }
    let node = app.graph.node(id);
    let sop = node.family == Family::Sop || otd_gpu::scene::is_geometry_comp(&node.op_type);
    if sop && node.flags.viewer {
        Some(id)
    } else {
        None
    }
}

fn hovered_operating_sop(app: &OtdApp, ui: &Ui, pointer: Pos2) -> Option<NodeId> {
    if !app.canvas.canvas_rect.contains(pointer) {
        return None;
    }
    for &id in &app.canvas.visible {
        if !app.graph.contains(id) {
            continue;
        }
        let node = app.graph.node(id);
        let sop = node.family == Family::Sop || otd_gpu::scene::is_geometry_comp(&node.op_type);
        if !sop || !viewer_operating(ui, node.flags.viewer, node.flags.viewer_active) {
            continue;
        }
        if node_body_rect(app, id).is_some_and(|body| body.contains(pointer)) {
            return Some(id);
        }
    }
    None
}

fn node_body_rect(app: &OtdApp, id: NodeId) -> Option<Rect> {
    if !app.graph.contains(id) {
        return None;
    }
    let origin = app.canvas.canvas_rect.min;
    let p = app.graph.node(id).pos;
    let zoom = app.canvas.view.zoom;
    let min = app.canvas.view.to_screen(origin, Vec2::new(p[0], p[1]));
    let size = node_world_size(app, id) * zoom;
    let rect = Rect::from_min_size(min, size);
    let main_h = main_node_world_height(app, id) * zoom;
    let main_rect = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, rect.min.y + main_h));
    let body = node_layout(main_rect, zoom).body;
    Some(if app.graph.node(id).family == Family::Chop {
        body
    } else {
        body.shrink2(Vec2::new(1.0, 1.0))
    })
}

fn sop_orbit_radius(app: &OtdApp, id: NodeId) -> f32 {
    let mut rt = app.engine_rt();
    let items = rt.engines.preview_draw_items(&app.graph, id);
    if items.is_empty() {
        1.0
    } else {
        otd_gpu::sop_preview_items_radius(&items)
    }
}

fn cursor_ndc(view: Rect, pointer: Pos2) -> [f32; 2] {
    let hx = (view.width() * 0.5).max(1.0);
    let hy = (view.height() * 0.5).max(1.0);
    [
        (pointer.x - view.center().x) / hx,
        (view.center().y - pointer.y) / hy,
    ]
}

fn top_fit_center(body: Rect, aspect: f32) -> egui::Pos2 {
    let _ = aspect;
    body.center()
}

fn consume_wheel_y(ui: &Ui) -> f32 {
    consume_wheel(ui).y
}

fn consume_wheel(ui: &Ui) -> Vec2 {
    ui.input_mut(|i| {
        let wheel = i.smooth_scroll_delta;
        if wheel != Vec2::ZERO {
            i.smooth_scroll_delta = Vec2::ZERO;
        }
        wheel
    })
}

pub(crate) fn prune_viewer_state(app: &mut OtdApp) {
    app.canvas
        .viewer_top_pan
        .retain(|id, _| app.graph.contains(*id));
    app.canvas
        .viewer_top_zoom
        .retain(|id, _| app.graph.contains(*id));
    app.canvas
        .viewer_dat_scroll
        .retain(|id, _| app.graph.contains(*id));
    app.canvas
        .viewer_sop_orbit
        .retain(|id, _| app.graph.contains(*id));
    app.canvas
        .chop_trails
        .retain(|id, _| app.graph.contains(*id));
    app.canvas
        .chop_channel_scroll
        .retain(|id, _| app.graph.contains(*id));
}
