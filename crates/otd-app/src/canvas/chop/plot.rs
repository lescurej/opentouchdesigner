use egui::{Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};
use otd_chop::ChopData;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChopViewKind {
    Bars,
    Meters,
    Lanes,
    Overlay,
    Spark,
}

pub(crate) struct ChopViewLayout {
    pub kind: ChopViewKind,
    pub plot: Rect,
    pub gutter: Rect,
    pub y_axis: Rect,
    pub x_axis: Rect,
    pub hit_rows: Vec<Rect>,
    pub show_axes: bool,
    pub show_labels: bool,
    pub show_values: bool,
}

pub(crate) fn chop_ui_font(px: f32) -> FontId {
    FontId::proportional(px.clamp(8.0, 18.0))
}

pub(crate) fn chop_axis_font(px: f32) -> FontId {
    FontId::proportional(px.clamp(8.0, 13.0))
}

pub(crate) fn chop_lane_label_font(px: f32) -> FontId {
    chop_ui_font(px)
}

fn split_rows(area: Rect, n: usize) -> Vec<Rect> {
    let n = n.max(1);
    let h = area.height() / n as f32;
    (0..n)
        .map(|i| {
            Rect::from_min_max(
                Pos2::new(area.min.x, area.min.y + i as f32 * h),
                Pos2::new(area.max.x, area.min.y + (i as f32 + 1.0) * h),
            )
        })
        .collect()
}

pub(crate) fn chop_view_layout(body: Rect, n_ch: usize, ns: usize) -> ChopViewLayout {
    let n_ch = n_ch.max(1);
    let empty = Rect::NOTHING;
    if ns <= 1 {
        let row_h = body.height() / n_ch as f32;
        let labels = row_h >= 11.0 && body.width() >= 64.0;
        return ChopViewLayout {
            kind: if labels {
                ChopViewKind::Bars
            } else {
                ChopViewKind::Meters
            },
            plot: body,
            gutter: empty,
            y_axis: empty,
            x_axis: empty,
            hit_rows: split_rows(body, n_ch),
            show_axes: false,
            show_labels: labels,
            show_values: labels && body.width() >= 96.0,
        };
    }

    if body.height() < 16.0 || body.width() < 28.0 {
        return ChopViewLayout {
            kind: ChopViewKind::Spark,
            plot: body.shrink(0.5),
            gutter: empty,
            y_axis: empty,
            x_axis: empty,
            hit_rows: split_rows(body, n_ch),
            show_axes: false,
            show_labels: false,
            show_values: false,
        };
    }

    let lane_h = body.height() / n_ch as f32;
    let stacked = n_ch == 1 || (lane_h >= 28.0 && body.width() >= 72.0);
    if stacked {
        let show_axes = n_ch == 1 && body.height() >= 40.0 && body.width() >= 80.0;
        let show_x = body.height() >= 52.0 && body.width() >= 64.0;
        let (y_axis, x_axis, mut plot) = if show_axes {
            chop_plot_layout(body, true, true)
        } else if show_x {
            chop_plot_layout(body, false, true)
        } else {
            (empty, empty, body.shrink(1.0))
        };
        let show_labels = body.width() >= 88.0 && (n_ch == 1 || lane_h >= 16.0);
        let gutter_w = if show_labels {
            (body.width() * 0.30).clamp(36.0, 108.0)
        } else {
            0.0
        };
        let gutter = if gutter_w > 0.0 {
            Rect::from_min_max(plot.min, Pos2::new(plot.min.x + gutter_w, plot.max.y))
        } else {
            empty
        };
        if gutter_w > 0.0 {
            plot.min.x += gutter_w;
        }
        return ChopViewLayout {
            kind: ChopViewKind::Lanes,
            plot,
            gutter,
            y_axis,
            x_axis,
            hit_rows: split_rows(
                if gutter_w > 0.0 {
                    Rect::from_min_max(gutter.min, plot.max)
                } else {
                    plot
                },
                n_ch,
            ),
            show_axes: show_axes || show_x,
            show_labels,
            show_values: show_labels && gutter_w >= 58.0,
        };
    }

    let show_labels = body.height() >= 26.0 && body.width() >= 78.0;
    let gutter_w = if show_labels {
        (body.width() * 0.28).clamp(32.0, 84.0)
    } else {
        0.0
    };
    let gutter = if gutter_w > 0.0 {
        Rect::from_min_max(body.min, Pos2::new(body.min.x + gutter_w, body.max.y))
    } else {
        empty
    };
    let plot = Rect::from_min_max(
        Pos2::new(body.min.x + gutter_w + 1.0, body.min.y + 1.0),
        Pos2::new(body.max.x - 1.0, body.max.y - 1.0),
    );
    ChopViewLayout {
        kind: ChopViewKind::Overlay,
        plot,
        gutter,
        y_axis: empty,
        x_axis: empty,
        hit_rows: split_rows(if gutter_w > 0.0 { gutter } else { body }, n_ch),
        show_axes: false,
        show_labels,
        show_values: show_labels && gutter_w >= 56.0,
    }
}

pub(crate) fn format_channel_value(v: f32) -> String {
    format_axis_number(v)
}

pub(crate) fn paint_chop_text(
    painter: &egui::Painter,
    pos: Pos2,
    align: Align2,
    text: impl AsRef<str>,
    font: FontId,
    fg: Color32,
) {
    let text = text.as_ref();
    let shadow = Color32::from_rgba_unmultiplied(0, 0, 0, 200);
    for (dx, dy) in [(1.0, 1.0), (1.0, 0.0), (0.0, 1.0)] {
        painter.text(pos + Vec2::new(dx, dy), align, text, font.clone(), shadow);
    }
    painter.text(pos, align, text, font, fg);
}

pub(crate) fn format_axis_number(v: f32) -> String {
    if !v.is_finite() {
        return "?".into();
    }
    let av = v.abs();
    if av >= 1000.0 || (av > 0.0 && av < 0.001) {
        format!("{v:.2e}")
    } else if av >= 100.0 {
        format!("{v:.0}")
    } else if (v - v.round()).abs() < 1e-3 {
        format!("{}", v.round() as i64)
    } else if av <= 2.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    }
}

pub(crate) fn format_x_sample_index(i: usize) -> String {
    format!("{i}i")
}

pub(crate) fn nice_step(raw: f32) -> f32 {
    if !raw.is_finite() || raw <= 0.0 {
        return 1.0;
    }
    let exp = raw.log10().floor();
    let base = 10f32.powf(exp);
    let frac = raw / base;
    let nice_frac = if frac <= 1.0 {
        1.0
    } else if frac <= 2.0 {
        2.0
    } else if frac <= 5.0 {
        5.0
    } else {
        10.0
    };
    nice_frac * base
}

pub(crate) fn nice_value_ticks(lo: f32, hi: f32, max_ticks: usize) -> Vec<f32> {
    if !lo.is_finite() || !hi.is_finite() {
        return vec![0.0];
    }
    let span = (hi - lo).max(1e-12);
    let step = nice_step(span / max_ticks.max(2) as f32);
    let start = (lo / step).floor() * step;
    let mut ticks = Vec::new();
    let mut v = start;
    let end = hi + step * 0.001;
    while v <= end {
        if v >= lo - step * 0.001 && v <= hi + step * 0.001 {
            ticks.push(v);
        }
        v += step;
        if ticks.len() > max_ticks + 2 {
            break;
        }
    }
    if ticks.is_empty() {
        ticks.push(lo);
        if (hi - lo).abs() > 1e-6 {
            ticks.push(hi);
        }
    }
    ticks.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    ticks.dedup_by(|a, b| (*a - *b).abs() < step * 0.01);
    ticks
}

pub(crate) fn sample_index_ticks(ns: usize, max_ticks: usize) -> Vec<usize> {
    if ns == 0 {
        return Vec::new();
    }
    let last = ns.saturating_sub(1);
    if last == 0 {
        return vec![0];
    }
    let step_f = nice_step(last as f32 / max_ticks.max(2) as f32);
    let step = step_f.round().max(1.0) as usize;
    let mut out = Vec::new();
    let mut i = 0;
    while i <= last {
        out.push(i);
        i = i.saturating_add(step);
        if step == 0 {
            break;
        }
    }
    if out.last() != Some(&last) {
        out.push(last);
    }
    out.sort_unstable();
    out.dedup();
    out
}

pub(crate) fn x_plot_x(plot: Rect, index: usize, last: usize) -> f32 {
    let t = index as f32 / last.max(1) as f32;
    plot.min.x + t * plot.width()
}

pub(crate) fn chop_plot_layout(body: Rect, y_axis: bool, x_axis: bool) -> (Rect, Rect, Rect) {
    let left = if y_axis {
        (body.width() * 0.16).clamp(24.0, 42.0)
    } else {
        3.0
    };
    let bottom = if x_axis {
        (body.height() * 0.12).clamp(11.0, 18.0)
    } else {
        0.0
    };
    let y_rect = Rect::from_min_max(body.min, Pos2::new(body.min.x + left, body.max.y - bottom));
    let x_rect = Rect::from_min_max(Pos2::new(body.min.x + left, body.max.y - bottom), body.max);
    let plot = Rect::from_min_max(
        Pos2::new(body.min.x + left, body.min.y),
        Pos2::new(body.max.x, body.max.y - bottom),
    );
    (y_rect, x_rect, plot)
}

pub(crate) fn draw_chop_plot_grid(
    painter: &egui::Painter,
    plot: Rect,
    y_ticks: &[f32],
    x_indices: &[usize],
    last: usize,
    lo: f32,
    hi: f32,
) {
    let grid = Color32::from_rgb(48, 50, 56);
    let span = (hi - lo).max(1e-12);
    for &v in y_ticks {
        let t = ((v - lo) / span).clamp(0.0, 1.0);
        let y = plot.max.y - t * plot.height();
        painter.line_segment(
            [Pos2::new(plot.min.x, y), Pos2::new(plot.max.x, y)],
            Stroke::new(1.0, grid),
        );
    }
    for &i in x_indices {
        let x = x_plot_x(plot, i, last);
        painter.line_segment(
            [Pos2::new(x, plot.min.y), Pos2::new(x, plot.max.y)],
            Stroke::new(1.0, grid),
        );
    }
}

pub(crate) fn draw_chop_y_axis(
    painter: &egui::Painter,
    axis: Rect,
    plot: Rect,
    lo: f32,
    hi: f32,
    font_px: f32,
) {
    let font = chop_axis_font(font_px);
    let color = Color32::from_rgb(130, 132, 140);
    let tick = Color32::from_rgb(58, 60, 66);
    let values = nice_value_ticks(lo, hi, 5);
    let span = (hi - lo).max(1e-12);
    for v in values {
        let t = ((v - lo) / span).clamp(0.0, 1.0);
        let y = plot.min.y + (1.0 - t) * plot.height();
        painter.line_segment(
            [Pos2::new(axis.max.x - 3.0, y), Pos2::new(axis.max.x, y)],
            Stroke::new(1.0, tick),
        );
        painter.text(
            Pos2::new(axis.max.x - 4.0, y),
            Align2::RIGHT_CENTER,
            format_axis_number(v),
            font.clone(),
            color,
        );
    }
}

pub(crate) fn draw_chop_x_axis(
    painter: &egui::Painter,
    axis: Rect,
    plot: Rect,
    ns: usize,
    font_px: f32,
) {
    if ns == 0 {
        return;
    }
    let font = chop_axis_font(font_px);
    let color = Color32::from_rgb(130, 132, 140);
    let tick = Color32::from_rgb(58, 60, 66);
    let last = ns.saturating_sub(1);
    let max_ticks = ((plot.width() / 42.0).floor() as usize).clamp(3, 10);
    let indices = sample_index_ticks(ns, max_ticks);
    for i in indices {
        if i >= ns {
            continue;
        }
        let x = x_plot_x(plot, i, last);
        painter.line_segment(
            [Pos2::new(x, axis.min.y), Pos2::new(x, axis.min.y + 3.0)],
            Stroke::new(1.0, tick),
        );
        let label = format_x_sample_index(i);
        let align = if i == 0 {
            Align2::LEFT_TOP
        } else if i >= last {
            Align2::RIGHT_TOP
        } else {
            Align2::CENTER_TOP
        };
        painter.text(
            Pos2::new(x, axis.min.y + 2.0),
            align,
            label,
            font.clone(),
            color,
        );
    }
}

pub(crate) fn displayed_sample_count(data: &ChopData) -> usize {
    data.num_samples()
        .min(super::viewer_limits().max_samples_scan)
}

pub(crate) fn pad_value_bounds(min_v: f32, max_v: f32) -> (f32, f32) {
    if !min_v.is_finite() || !max_v.is_finite() {
        return (-1.0, 1.0);
    }
    if (max_v - min_v).abs() < 1e-12 {
        let c = min_v;
        let pad = c.abs().max(1.0) * 0.05 + 0.01;
        return (c - pad, c + pad);
    }
    let pad = (max_v - min_v) * 0.08;
    (min_v - pad, max_v + pad)
}

pub(crate) type ColumnExtent = (f32, f32);

pub(crate) struct LaneSpan {
    pub lo: f32,
    pub hi: f32,
    pub columns: Vec<ColumnExtent>,
}

pub(crate) fn lane_span(samples: &[f32], columns: usize, max_scan: usize) -> Option<LaneSpan> {
    let n = samples.len();
    if n == 0 || columns == 0 {
        return None;
    }
    let cols = columns.min(n).max(1);
    let step = (n / max_scan.max(cols)).max(1);
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
    let mut out = Vec::with_capacity(cols);
    for c in 0..cols {
        let start = c * n / cols;
        let end = if c + 1 == cols {
            n
        } else {
            ((c + 1) * n / cols).max(start + 1)
        };
        let mut cmin = f32::INFINITY;
        let mut cmax = f32::NEG_INFINITY;
        let mut i = start;
        while i < end {
            let v = samples[i];
            if v.is_finite() {
                cmin = cmin.min(v);
                cmax = cmax.max(v);
            }
            i = i.saturating_add(step);
        }
        let v = samples[end - 1];
        if v.is_finite() {
            cmin = cmin.min(v);
            cmax = cmax.max(v);
        }
        if !cmin.is_finite() {
            cmin = 0.0;
            cmax = 0.0;
        }
        lo = lo.min(cmin);
        hi = hi.max(cmax);
        out.push((cmin, cmax));
    }
    if !lo.is_finite() {
        return None;
    }
    Some(LaneSpan {
        lo,
        hi,
        columns: out,
    })
}

pub(crate) fn chop_bipolar_peak(data: &ChopData, channels: usize, samples: usize) -> f32 {
    let indices: Vec<usize> = (0..channels.min(data.channels.len())).collect();
    if samples <= 1 {
        let mut peak = 1e-6f32;
        for &ci in &indices {
            if let Some(v) = data
                .channels
                .get(ci)
                .and_then(|ch| ch.samples.last().copied())
            {
                if v.is_finite() {
                    peak = peak.max(v.abs());
                }
            }
        }
        return peak;
    }
    let (lo, hi) = chop_value_bounds_channels(data, &indices, samples);
    lo.abs().max(hi.abs()).max(1e-6)
}

pub(crate) fn chop_value_bounds_channels(
    data: &ChopData,
    channel_indices: &[usize],
    sample_count: usize,
) -> (f32, f32) {
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    let n = sample_count.min(displayed_sample_count(data));
    for &ci in channel_indices {
        let Some(ch) = data.channels.get(ci) else {
            continue;
        };
        for &v in ch.samples.iter().take(n) {
            if v.is_finite() {
                min_v = min_v.min(v);
                max_v = max_v.max(v);
            }
        }
    }
    pad_value_bounds(min_v, max_v)
}

#[cfg(test)]
mod tests {
    use super::{ChopViewKind, chop_view_layout, lane_span};
    use egui::{Pos2, Rect};

    #[test]
    fn lane_span_keeps_each_end_of_a_long_buffer() {
        let mut samples = vec![0.0; 10_000];
        samples[0] = -5.0;
        samples[9_999] = 8.0;
        let span = lane_span(&samples, 8, 64).unwrap();
        assert!((span.lo - -5.0).abs() < 1e-5);
        assert!((span.hi - 8.0).abs() < 1e-5);
        assert!(span.columns.first().unwrap().0 <= -5.0 + 1e-5);
        assert!(span.columns.last().unwrap().1 >= 8.0 - 1e-5);
    }

    fn body(w: f32, h: f32) -> Rect {
        Rect::from_min_size(Pos2::ZERO, egui::vec2(w, h))
    }

    #[test]
    fn tiny_chop_viewer_keeps_a_spark_trace() {
        let layout = chop_view_layout(body(40.0, 12.0), 4, 128);
        assert_eq!(layout.kind, ChopViewKind::Spark);
        assert!(!layout.show_labels);
    }

    #[test]
    fn crowded_channels_overlay_instead_of_collapsing_lanes() {
        let layout = chop_view_layout(body(160.0, 90.0), 8, 128);
        assert_eq!(layout.kind, ChopViewKind::Overlay);
        assert_eq!(layout.hit_rows.len(), 8);
    }

    #[test]
    fn roomy_chop_viewer_uses_labeled_lanes() {
        let layout = chop_view_layout(body(320.0, 220.0), 3, 128);
        assert_eq!(layout.kind, ChopViewKind::Lanes);
        assert!(layout.show_labels);
        assert!(layout.plot.min.x > layout.gutter.min.x);
    }

    #[test]
    fn overlay_keeps_channel_names_in_a_gutter() {
        let layout = chop_view_layout(body(160.0, 90.0), 8, 128);
        assert_eq!(layout.kind, ChopViewKind::Overlay);
        assert!(layout.show_labels);
        assert!(layout.gutter.width() > 1.0);
        assert!(layout.plot.min.x >= layout.gutter.max.x);
    }

    #[test]
    fn short_single_sample_rows_become_meters() {
        let layout = chop_view_layout(body(80.0, 24.0), 6, 1);
        assert_eq!(layout.kind, ChopViewKind::Meters);
    }
}
