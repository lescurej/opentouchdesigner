use egui::{Align2, Color32, Pos2, Rect, Stroke, Vec2};
use otd_chop::ChopData;
use otd_core::NodeId;

use crate::app::{ChopTrail, OtdApp};

const TRAIL_CAP: usize = 240;

use super::super::palette::channel_color;
use super::plot::*;

#[allow(clippy::too_many_arguments)]
pub(crate) fn chop_bar_cell(
    painter: &egui::Painter,
    cell: Rect,
    v: f32,
    peak: f32,
    _zoom: f32,
    bar_color: Color32,
    show_value: bool,
    show_name: Option<&str>,
) {
    if cell.width() < 2.0 || cell.height() < 2.0 {
        return;
    }
    painter.rect_filled(cell, 0.0, Color32::from_rgb(36, 38, 44));
    let show_text = cell.height() >= 7.0 && cell.width() >= 44.0;
    let font = chop_lane_label_font((cell.height() * 0.62).clamp(8.0, 15.0));
    let name_color = Color32::from_rgb(248, 248, 252);
    let value_color = Color32::from_rgb(255, 220, 120);
    let name_w = if show_text && show_name.is_some() {
        (cell.width() * 0.34).clamp(28.0, 96.0)
    } else {
        0.0
    };
    let val_w = if show_text && show_value && cell.width() >= 96.0 {
        (cell.width() * 0.22).clamp(32.0, 72.0)
    } else {
        0.0
    };
    let bar = Rect::from_min_max(
        Pos2::new(cell.min.x + name_w + 2.0, cell.min.y + 1.0),
        Pos2::new(cell.max.x - val_w - 2.0, cell.max.y - 1.0),
    );
    if bar.width() > 3.0 {
        let mid_x = bar.center().x;
        painter.line_segment(
            [Pos2::new(mid_x, bar.min.y), Pos2::new(mid_x, bar.max.y)],
            Stroke::new(1.0, Color32::from_rgb(58, 60, 66)),
        );
        let half_w = bar.width() * 0.5;
        let norm = (v / peak).clamp(-1.0, 1.0);
        let x0 = mid_x + norm.min(0.0) * half_w;
        let x1 = mid_x + norm.max(0.0) * half_w;
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(x0.min(x1), bar.min.y),
                Pos2::new(x0.max(x1), bar.max.y),
            ),
            0.0,
            bar_color,
        );
    } else {
        let t = ((v / peak).clamp(-1.0, 1.0) + 1.0) * 0.5;
        painter.rect_filled(
            Rect::from_min_max(
                cell.min,
                Pos2::new(cell.min.x + cell.width() * t, cell.max.y),
            ),
            0.0,
            bar_color,
        );
    }
    if show_text {
        if let Some(name) = show_name {
            let short: String = name.chars().take(18).collect();
            paint_chop_text(
                painter,
                Pos2::new(cell.min.x + 3.0, cell.center().y),
                Align2::LEFT_CENTER,
                short,
                font.clone(),
                name_color,
            );
        }
        if val_w > 0.0 {
            paint_chop_text(
                painter,
                Pos2::new(cell.max.x - 3.0, cell.center().y),
                Align2::RIGHT_CENTER,
                format_channel_value(v),
                font,
                value_color,
            );
        }
    }
}

fn draw_chop_single_sample(
    painter: &egui::Painter,
    data: &ChopData,
    zoom: f32,
    layout: &ChopViewLayout,
    color_base: usize,
) {
    let nc = data.channels.len();
    if nc == 0 {
        return;
    }
    let peak = chop_bipolar_peak(data, nc, 1);
    let divider = Color32::from_rgb(44, 46, 52);
    for (ci, (ch, row)) in data.channels.iter().zip(layout.hit_rows.iter()).enumerate() {
        if ci > 0 {
            painter.line_segment([row.left_top(), row.right_top()], Stroke::new(1.0, divider));
        }
        let v = ch.samples.last().copied().unwrap_or(0.0);
        chop_bar_cell(
            painter,
            *row,
            v,
            peak,
            zoom,
            channel_color(color_base + ci),
            layout.show_values,
            layout.show_labels.then_some(ch.name.as_str()),
        );
    }
}

fn stroke_width(plot: Rect) -> f32 {
    (plot.height() * 0.018).clamp(1.15, 2.8)
}

fn draw_lane_curve(
    painter: &egui::Painter,
    plot: Rect,
    columns: &[(f32, f32)],
    lo: f32,
    hi: f32,
    color: Color32,
    fill: bool,
) {
    if columns.is_empty() || plot.height() < 1.0 || plot.width() < 1.0 {
        return;
    }
    let (lo, hi) = pad_value_bounds(lo, hi);
    let span = (hi - lo).max(1e-12);
    let y_of = |v: f32| plot.max.y - ((v - lo) / span).clamp(0.0, 1.0) * plot.height();
    if lo < 0.0 && hi > 0.0 {
        let y = y_of(0.0);
        painter.line_segment(
            [Pos2::new(plot.min.x, y), Pos2::new(plot.max.x, y)],
            Stroke::new(1.0, Color32::from_rgb(48, 50, 56)),
        );
    }
    let n = columns.len();
    let x_of = |i: usize| {
        if n == 1 {
            plot.center().x
        } else {
            plot.min.x + i as f32 * plot.width() / (n - 1) as f32
        }
    };
    let stroke = Stroke::new(stroke_width(plot), color);
    if fill {
        let fill_color = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 70);
        for (i, (mn, mx)) in columns.iter().enumerate() {
            let x = x_of(i);
            let x1 = if i + 1 < n { x_of(i + 1) } else { x + 1.0 };
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(x, y_of(*mx)),
                    Pos2::new(x1.max(x + 0.6), y_of(*mn)),
                ),
                0.0,
                fill_color,
            );
        }
    } else {
        for (i, (mn, mx)) in columns.iter().enumerate() {
            if (mx - mn).abs() <= span * 0.02 {
                continue;
            }
            let x = x_of(i);
            painter.line_segment([Pos2::new(x, y_of(*mn)), Pos2::new(x, y_of(*mx))], stroke);
        }
    }
    let points: Vec<Pos2> = columns
        .iter()
        .enumerate()
        .map(|(i, (mn, mx))| Pos2::new(x_of(i), y_of((*mn + *mx) * 0.5)))
        .collect();
    if points.len() >= 2 {
        painter.add(egui::Shape::line(points, stroke));
    } else if let Some(p) = points.first() {
        painter.circle_filled(*p, 2.4, color);
    }
}

fn channel_spans(data: &ChopData, plot: Rect) -> Vec<Option<LaneSpan>> {
    let px =
        (plot.width().ceil().max(2.0) as usize).min(super::viewer_limits().max_waveform_px.max(2));
    let max_scan = super::viewer_limits().max_samples_scan;
    data.channels
        .iter()
        .map(|ch| lane_span(&ch.samples, px, max_scan))
        .collect()
}

fn draw_chop_lanes(
    painter: &egui::Painter,
    data: &ChopData,
    layout: &ChopViewLayout,
    spans: &[Option<LaneSpan>],
    color_base: usize,
) {
    painter.rect_filled(layout.plot, 0.0, Color32::from_rgb(18, 19, 22));
    let ns = displayed_sample_count(data);
    let last = ns.saturating_sub(1);
    if layout.show_axes && layout.y_axis.width() > 1.0 {
        if let Some(span) = spans.first().and_then(|s| s.as_ref()) {
            let (lo, hi) = pad_value_bounds(span.lo, span.hi);
            let y_ticks = nice_value_ticks(lo, hi, 5);
            let max_x_ticks = ((layout.plot.width() / 42.0).floor() as usize).clamp(3, 10);
            let x_indices = sample_index_ticks(ns, max_x_ticks);
            draw_chop_plot_grid(painter, layout.plot, &y_ticks, &x_indices, last, lo, hi);
            draw_chop_y_axis(
                painter,
                layout.y_axis,
                layout.plot,
                lo,
                hi,
                (layout.y_axis.width() * 0.28).clamp(8.0, 12.0),
            );
        }
    } else if layout.x_axis.height() > 1.0 {
        let max_x_ticks = ((layout.plot.width() / 42.0).floor() as usize).clamp(3, 10);
        let x_indices = sample_index_ticks(ns, max_x_ticks);
        draw_chop_plot_grid(painter, layout.plot, &[], &x_indices, last, 0.0, 1.0);
    }
    if layout.x_axis.height() > 1.0 {
        draw_chop_x_axis(
            painter,
            layout.x_axis,
            layout.plot,
            ns,
            (layout.x_axis.height() * 0.62).clamp(8.0, 12.0),
        );
    }

    let n = data.channels.len().max(1);
    let lane_h = layout.plot.height() / n as f32;
    let divider = Color32::from_rgb(44, 46, 52);
    for (ci, ch) in data.channels.iter().enumerate() {
        let lane = Rect::from_min_max(
            Pos2::new(layout.plot.min.x, layout.plot.min.y + ci as f32 * lane_h),
            Pos2::new(
                layout.plot.max.x,
                layout.plot.min.y + (ci as f32 + 1.0) * lane_h,
            ),
        );
        if ci > 0 {
            painter.line_segment(
                [lane.left_top(), lane.right_top()],
                Stroke::new(1.0, divider),
            );
        }
        if let Some(span) = spans.get(ci).and_then(|s| s.as_ref()) {
            let inset = if lane.height() >= 6.0 { 1.0 } else { 0.0 };
            draw_lane_curve(
                painter,
                lane.shrink2(Vec2::new(0.0, inset)),
                &span.columns,
                span.lo,
                span.hi,
                channel_color(color_base + ci),
                lane.height() < 28.0,
            );
        }
        if layout.show_labels && layout.gutter.width() > 1.0 {
            let gutter = Rect::from_min_max(
                Pos2::new(layout.gutter.min.x, lane.min.y),
                Pos2::new(layout.gutter.max.x, lane.max.y),
            );
            painter.rect_filled(gutter, 0.0, Color32::from_rgb(16, 17, 20));
            painter.rect_filled(
                Rect::from_min_max(gutter.min, Pos2::new(gutter.min.x + 3.0, gutter.max.y)),
                0.0,
                channel_color(color_base + ci),
            );
            if lane_h >= 8.0 {
                let font = chop_lane_label_font((lane_h * 0.48).clamp(8.0, 15.0));
                let name: String = ch.name.chars().take(16).collect();
                paint_chop_text(
                    painter,
                    Pos2::new(gutter.min.x + 6.0, gutter.center().y),
                    Align2::LEFT_CENTER,
                    name,
                    font.clone(),
                    Color32::from_rgb(248, 248, 252),
                );
                if layout.show_values {
                    let last_v = ch.samples.last().copied().unwrap_or(0.0);
                    paint_chop_text(
                        painter,
                        Pos2::new(gutter.max.x - 4.0, gutter.center().y),
                        Align2::RIGHT_CENTER,
                        format_channel_value(last_v),
                        font,
                        Color32::from_rgb(255, 220, 120),
                    );
                }
            }
        }
    }
}

fn draw_chop_overlay(
    painter: &egui::Painter,
    data: &ChopData,
    layout: &ChopViewLayout,
    spans: &[Option<LaneSpan>],
    color_base: usize,
) {
    painter.rect_filled(layout.plot, 0.0, Color32::from_rgb(18, 19, 22));
    let indices: Vec<usize> = (0..data.channels.len()).collect();
    let ns = displayed_sample_count(data);
    let (lo, hi) = chop_value_bounds_channels(data, &indices, ns);
    let fill = data.channels.len() <= 4 && layout.kind != ChopViewKind::Spark;
    for (ci, span) in spans.iter().enumerate() {
        if let Some(span) = span {
            draw_lane_curve(
                painter,
                layout.plot,
                &span.columns,
                lo,
                hi,
                channel_color(color_base + ci),
                fill,
            );
        }
    }
    if layout.show_labels && layout.gutter.width() > 1.0 {
        painter.rect_filled(layout.gutter, 0.0, Color32::from_rgb(16, 17, 20));
        let n = data.channels.len().max(1);
        let row_h = layout.gutter.height() / n as f32;
        let font = chop_lane_label_font((row_h * 0.72).clamp(8.0, 13.0));
        for (ci, ch) in data.channels.iter().enumerate() {
            let row = Rect::from_min_max(
                Pos2::new(layout.gutter.min.x, layout.gutter.min.y + ci as f32 * row_h),
                Pos2::new(
                    layout.gutter.max.x,
                    layout.gutter.min.y + (ci as f32 + 1.0) * row_h,
                ),
            );
            painter.rect_filled(
                Rect::from_min_max(row.min, Pos2::new(row.min.x + 3.0, row.max.y)),
                0.0,
                channel_color(color_base + ci),
            );
            if row_h >= 8.0 {
                let name: String = ch.name.chars().take(12).collect();
                paint_chop_text(
                    painter,
                    Pos2::new(row.min.x + 6.0, row.center().y),
                    Align2::LEFT_CENTER,
                    name,
                    font.clone(),
                    Color32::from_rgb(248, 248, 252),
                );
                if layout.show_values && row_h >= 13.0 {
                    let last_v = ch.samples.last().copied().unwrap_or(0.0);
                    paint_chop_text(
                        painter,
                        Pos2::new(row.max.x - 3.0, row.center().y),
                        Align2::RIGHT_CENTER,
                        format_channel_value(last_v),
                        font.clone(),
                        Color32::from_rgb(255, 220, 120),
                    );
                }
            }
        }
    }
}

fn draw_chop_multisample(
    painter: &egui::Painter,
    data: &ChopData,
    layout: &ChopViewLayout,
    color_base: usize,
) {
    if data.channels.is_empty() || data.num_samples() < 2 {
        return;
    }
    let spans = channel_spans(data, layout.plot);
    match layout.kind {
        ChopViewKind::Lanes => draw_chop_lanes(painter, data, layout, &spans, color_base),
        ChopViewKind::Spark => draw_chop_overlay(painter, data, layout, &spans, color_base),
        ChopViewKind::Bars | ChopViewKind::Meters => {}
    }
}

fn trail_chop_data(app: &mut OtdApp, id: NodeId, data: &ChopData) -> std::sync::Arc<ChopData> {
    let frame = app.time.frame;
    let trail = app.canvas.chop_trails.entry(id).or_insert(ChopTrail {
        frame: i64::MIN,
        channels: Vec::new(),
        painted: None,
    });
    let names: Vec<String> = data.channels.iter().map(|ch| ch.name.clone()).collect();
    let same = trail.channels.len() == names.len()
        && trail
            .channels
            .iter()
            .zip(names.iter())
            .all(|(ch, name)| ch.0 == *name);
    if !same {
        trail.channels = names
            .into_iter()
            .map(|name| (name, std::sync::Arc::new(Vec::new())))
            .collect();
        trail.frame = i64::MIN;
        trail.painted = None;
    }
    if trail.frame != frame {
        trail.frame = frame;
        for (i, ch) in data.channels.iter().enumerate() {
            let buf = std::sync::Arc::make_mut(&mut trail.channels[i].1);
            buf.extend(ch.samples.iter().copied());
            if buf.len() > TRAIL_CAP {
                let drop = buf.len() - TRAIL_CAP;
                buf.drain(..drop);
            }
        }
        let channels = trail
            .channels
            .iter()
            .map(|(name, samples)| otd_chop::Channel::shared(name.clone(), samples.clone()))
            .collect();
        trail.painted = Some(std::sync::Arc::new(ChopData::new(
            channels,
            data.sample_rate,
            false,
        )));
    }
    trail
        .painted
        .clone()
        .unwrap_or_else(|| std::sync::Arc::new(ChopData::new(Vec::new(), data.sample_rate, false)))
}

pub(crate) fn chop_visible_window(n_ch: usize, height: f32, scroll: usize) -> (usize, usize) {
    let n_ch = n_ch.max(1);
    let fit = ((height / 6.0).floor() as usize).max(1);
    if n_ch <= fit {
        return (0, n_ch);
    }
    let start = scroll.min(n_ch - fit);
    (start, fit)
}

pub(crate) fn draw_chop_body(app: &mut OtdApp, ui: &egui::Ui, id: NodeId, body: Rect, zoom: f32) {
    let source = if let Some(data) = app.snapshot_chop(id) {
        data
    } else {
        let rt = app.engine_rt();
        let Some(data) = rt.engines.chop_data_arc(id) else {
            return;
        };
        data
    };
    let data = if !source.time_sliced && source.num_samples() > 1 {
        source
    } else {
        trail_chop_data(app, id, &source)
    };
    if data.channels.len() > 1
        && chop_visible_window(data.channels.len(), body.height(), 0).1 < data.channels.len()
    {
        let scroll = app
            .canvas
            .chop_channel_scroll
            .get(&id)
            .copied()
            .unwrap_or(0);
        let (start, count) = chop_visible_window(data.channels.len(), body.height(), scroll);
        if count < data.channels.len()
            && ui
                .ctx()
                .pointer_hover_pos()
                .is_some_and(|p| body.contains(p))
        {
            let wheel = ui.input_mut(|i| {
                let y = i.smooth_scroll_delta.y;
                if y.abs() > 0.0 {
                    i.smooth_scroll_delta = egui::Vec2::ZERO;
                }
                y
            });
            if wheel.abs() > 0.0 {
                let next = if wheel > 0.0 {
                    start.saturating_sub(1)
                } else {
                    (start + 1).min(data.channels.len().saturating_sub(count))
                };
                app.canvas.chop_channel_scroll.insert(id, next);
            }
        }
        let start = app
            .canvas
            .chop_channel_scroll
            .get(&id)
            .copied()
            .unwrap_or(0);
        let (start, count) = chop_visible_window(data.channels.len(), body.height(), start);
        let view = ChopData::new(
            data.channels[start..start + count].to_vec(),
            data.sample_rate,
            data.time_sliced,
        );
        paint_chop_data(ui, &view, body, zoom, start, data.channels.len());
        return;
    }
    paint_chop_data(ui, &data, body, zoom, 0, data.channels.len());
}

fn paint_chop_data(
    ui: &egui::Ui,
    data: &ChopData,
    body: Rect,
    zoom: f32,
    color_base: usize,
    total: usize,
) {
    if data.channels.is_empty() {
        return;
    }
    let painter = ui.painter_at(body);
    let ns = displayed_sample_count(data);
    let layout = chop_view_layout(body, data.channels.len(), ns);
    if ns <= 1 {
        draw_chop_single_sample(&painter, data, zoom, &layout, color_base);
    } else {
        draw_chop_multisample(&painter, data, &layout, color_base);
    }
    if total > data.channels.len() {
        painter.text(
            body.right_top() + egui::Vec2::new(-4.0, 3.0),
            egui::Align2::RIGHT_TOP,
            format!(
                "{}-{} / {}",
                color_base + 1,
                color_base + data.channels.len(),
                total
            ),
            chop_ui_font(10.0),
            Color32::from_rgb(180, 184, 196),
        );
    }
}
