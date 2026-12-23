//! Small charts for the profile and match details pages.
//!
//! - [`plot`]: lines, dots, filled areas and shaded x ranges drawn on a
//!   gpui `canvas` with paths. Axis labels are plain elements laid out
//!   around it by [`framed`], spaced evenly to match the grid lines.
//! - [`bar_chart`]: bars above and below a middle line (win probability,
//!   team gold lead), built from divs.

use gpui::{
    AnyElement, Background, Bounds, Div, PathBuilder, Pixels, Point, Rgba, div, fill,
    linear_color_stop, linear_gradient, point, prelude::*, px,
};

use crate::theme;

/// One line (or row of dots) of a plot, in data coordinates.
#[derive(Debug, Clone)]
pub struct Line {
    /// Points, x ascending.
    pub points: Vec<(f64, f64)>,
    /// Stroke or dot color.
    pub color: Rgba,
    /// Stroke width; 0 draws no line.
    pub width: f32,
    /// Fill between the line and the bottom of the plot.
    pub area: Option<Background>,
    /// Dot diameter; 0 draws no dots.
    pub dot: f32,
    /// Draw the stroke as short dashes.
    pub dashed: bool,
}

impl Line {
    /// A plain stroked line.
    pub fn stroke(points: Vec<(f64, f64)>, color: Rgba, width: f32) -> Line {
        Line {
            points,
            color,
            width,
            area: None,
            dot: 0.0,
            dashed: false,
        }
    }
}

/// A shaded x range of a plot.
#[derive(Debug, Clone, Copy)]
pub struct Band {
    /// Start, in data x.
    pub from: f64,
    /// End, in data x.
    pub to: f64,
    /// Fill.
    pub fill: Background,
}

/// Look of a plot's horizontal grid lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grid {
    /// 1px dashes.
    Dashed,
    /// Solid 2px lines.
    Solid,
}

/// What to draw and the data ranges that map to the plot's edges.
#[derive(Debug, Clone)]
pub struct Plot {
    /// Lines, drawn in order.
    pub lines: Vec<Line>,
    /// Shaded ranges, drawn first.
    pub bands: Vec<Band>,
    /// Data x at the left and right edges.
    pub x: (f64, f64),
    /// Data y at the bottom and top edges.
    pub y: (f64, f64),
    /// Horizontal grid lines (evenly spaced, edges included); 0 for none.
    pub grid_rows: usize,
    /// Look of the grid lines.
    pub grid: Grid,
    /// Draws the x axis with a tick at each of these data x values, and a
    /// tick left of every grid line. Empty for no axis.
    pub ticks: Vec<f64>,
    /// Vertical dashed marker lines at these data x values.
    pub markers: Vec<f64>,
}

/// Space between the lowest grid line and the x axis.
const AXIS_GAP: Pixels = px(4.);

fn to_px(bounds: Bounds<Pixels>, plot: &Plot, (x, y): (f64, f64)) -> Point<Pixels> {
    let w = f64::from(bounds.size.width);
    let h = f64::from(bounds.size.height);
    let fx = if plot.x.1 > plot.x.0 {
        (x - plot.x.0) / (plot.x.1 - plot.x.0)
    } else {
        0.0
    };
    let fy = if plot.y.1 > plot.y.0 {
        (y - plot.y.0) / (plot.y.1 - plot.y.0)
    } else {
        0.0
    };
    point(
        bounds.origin.x + px((fx * w) as f32),
        bounds.origin.y + px(((1.0 - fy.clamp(-0.05, 1.05)) * h) as f32),
    )
}

/// The plot as an element that fills its parent. Give the parent a size.
pub fn plot(plot: Plot) -> AnyElement {
    gpui::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            for band in &plot.bands {
                let a = to_px(bounds, &plot, (band.from, plot.y.1));
                let b = to_px(bounds, &plot, (band.to, plot.y.0));
                window.paint_quad(fill(Bounds::from_corners(a, b), band.fill));
            }
            if plot.grid_rows > 1 {
                for i in 0..plot.grid_rows {
                    let y = bounds.origin.y
                        + bounds.size.height * (i as f32 / (plot.grid_rows - 1) as f32);
                    let (mut grid, color) = match plot.grid {
                        Grid::Dashed => (
                            PathBuilder::stroke(px(1.)).dash_array(&[px(5.), px(5.)]),
                            theme::SHADE5,
                        ),
                        Grid::Solid => (PathBuilder::stroke(px(2.)), theme::TITLE_FIELD),
                    };
                    grid.move_to(point(bounds.origin.x, y));
                    grid.line_to(point(bounds.origin.x + bounds.size.width, y));
                    if let Ok(path) = grid.build() {
                        window.paint_path(path, color);
                    }
                    if !plot.ticks.is_empty() {
                        let tick = Bounds::from_corners(
                            point(bounds.origin.x - px(4.), y - px(1.)),
                            point(bounds.origin.x, y + px(1.)),
                        );
                        window.paint_quad(fill(tick, theme::SHADE4));
                    }
                }
            }
            if !plot.ticks.is_empty() {
                let base = bounds.origin.y + bounds.size.height + AXIS_GAP;
                let axis = Bounds::from_corners(
                    point(bounds.origin.x, base),
                    point(bounds.origin.x + bounds.size.width, base + px(1.)),
                );
                window.paint_quad(fill(axis, theme::SHADE5));
                for &x in &plot.ticks {
                    let x = to_px(bounds, &plot, (x, plot.y.0)).x;
                    let tick = Bounds::from_corners(
                        point(x - px(1.), base),
                        point(x + px(1.), base + px(4.)),
                    );
                    window.paint_quad(fill(tick, theme::SHADE4));
                }
            }
            for &x in &plot.markers {
                let top = to_px(bounds, &plot, (x, plot.y.1));
                let bottom = to_px(bounds, &plot, (x, plot.y.0));
                let mut marker = PathBuilder::stroke(px(1.)).dash_array(&[px(3.), px(3.)]);
                marker.move_to(top);
                marker.line_to(bottom);
                if let Ok(path) = marker.build() {
                    window.paint_path(path, theme::SHADE3);
                }
            }
            for line in &plot.lines {
                if line.points.len() < 2 && line.dot == 0.0 {
                    continue;
                }
                let pts: Vec<Point<Pixels>> = line
                    .points
                    .iter()
                    .map(|&p| to_px(bounds, &plot, p))
                    .collect();
                if let (Some(area), Some(first), Some(last)) = (line.area, pts.first(), pts.last())
                {
                    let base = bounds.origin.y + bounds.size.height;
                    let mut shape = PathBuilder::fill();
                    shape.move_to(point(first.x, base));
                    for p in &pts {
                        shape.line_to(*p);
                    }
                    shape.line_to(point(last.x, base));
                    shape.close();
                    if let Ok(path) = shape.build() {
                        window.paint_path(path, area);
                    }
                }
                if line.width > 0.0 && pts.len() > 1 {
                    let mut stroke = PathBuilder::stroke(px(line.width));
                    if line.dashed {
                        stroke = stroke.dash_array(&[px(3.), px(3.)]);
                    }
                    stroke.move_to(pts[0]);
                    for p in &pts[1..] {
                        stroke.line_to(*p);
                    }
                    if let Ok(path) = stroke.build() {
                        window.paint_path(path, line.color);
                    }
                }
                if line.dot > 0.0 {
                    let r = px(line.dot / 2.0);
                    for p in &pts {
                        let mut dot = PathBuilder::fill();
                        dot.move_to(point(p.x + r, p.y));
                        dot.arc_to(point(r, r), px(0.), false, false, point(p.x - r, p.y));
                        dot.arc_to(point(r, r), px(0.), false, false, point(p.x + r, p.y));
                        dot.close();
                        if let Ok(path) = dot.build() {
                            window.paint_path(path, line.color);
                        }
                    }
                }
            }
        },
    )
    .size_full()
    .into_any_element()
}

/// A plot with y labels on the left (top to bottom) and x labels under it
/// (left to right), each spread evenly along the edge. `style` sets the
/// text style of the labels.
pub fn framed(
    chart: AnyElement,
    y_labels: Vec<String>,
    x_labels: Vec<String>,
    height: Pixels,
    label_width: Pixels,
    style: fn(Div) -> Div,
) -> Div {
    let label = |text: String| style(div()).child(text);
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .flex()
                .h(height)
                .child(
                    div()
                        .w(label_width)
                        .flex_none()
                        .flex()
                        .flex_col()
                        .justify_between()
                        .items_end()
                        .pr(px(6.))
                        .mt(px(-6.))
                        .mb(px(-6.))
                        .children(y_labels.into_iter().map(label)),
                )
                .child(div().flex_1().h_full().child(chart)),
        )
        .child(
            div()
                .flex()
                .justify_between()
                .pl(label_width)
                .children(x_labels.into_iter().map(label)),
        )
}

/// One bar of [`bar_chart`].
#[derive(Debug, Clone)]
pub struct Bar {
    /// Label under the middle line (a time).
    pub label: String,
    /// Height as a share of the half height, -1 to 1. Positive bars rise.
    pub value: f32,
}

/// Bars above (`up` color) and below (`down` color) a middle line, with
/// `top_note` over the tallest positive bar and `bottom_note` under the
/// lowest negative one. `half` is the height of each half.
pub fn bar_chart(
    bars: &[Bar],
    up: Rgba,
    down: Rgba,
    half: Pixels,
    top_note: Option<String>,
    bottom_note: Option<String>,
) -> Div {
    let max_i = (0..bars.len()).max_by(|&a, &b| bars[a].value.total_cmp(&bars[b].value));
    let min_i = (0..bars.len()).min_by(|&a, &b| bars[a].value.total_cmp(&bars[b].value));
    let note = |text: String, color: Rgba| {
        div()
            .h(px(16.))
            .flex()
            .justify_center()
            .whitespace_nowrap()
            .text_size(theme::META)
            .font_weight(theme::BOLD)
            .text_color(color)
            .child(text)
    };
    let cap = |color: Rgba| div().flex_none().h(px(3.)).rounded(px(1.5)).bg(color);
    // Stronger at the cap than at the middle line.
    let body = |color: Rgba, cap_angle: f32| {
        div().flex_1().bg(linear_gradient(
            cap_angle,
            linear_color_stop(theme::alpha(color, 0.25), 0.),
            linear_color_stop(theme::alpha(color, 0.11), 1.),
        ))
    };
    // A label needs about 28px; long games label every second minute.
    let label_step = bars.len() / 36 + 1;
    div()
        .flex()
        .w_full()
        .gap(px(1.))
        .children(bars.iter().enumerate().map(|(i, bar)| {
            let v = bar.value.clamp(-1.0, 1.0);
            let up_h = half * v.max(0.0);
            let down_h = half * (-v).max(0.0);
            let top = div()
                .h(half)
                .flex()
                .flex_col()
                .justify_end()
                .when(Some(i) == max_i && v > 0.0, |d| {
                    d.children(top_note.clone().map(|t| note(t, up)))
                })
                .when(v > 0.0, |d| {
                    d.child(
                        div()
                            .h(up_h)
                            .flex()
                            .flex_col()
                            .child(cap(up))
                            .child(body(up, 180.)),
                    )
                });
            let bottom = div()
                .h(half)
                .flex()
                .flex_col()
                .when(v < 0.0, |d| {
                    d.child(
                        div()
                            .h(down_h)
                            .flex()
                            .flex_col()
                            .child(body(down, 0.))
                            .child(cap(down)),
                    )
                })
                .when(Some(i) == min_i && v < 0.0, |d| {
                    d.children(bottom_note.clone().map(|t| note(t, down)))
                });
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(top)
                .child(
                    div()
                        .h(px(16.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .whitespace_nowrap()
                        .text_size(theme::MICRO)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT_HINT)
                        .when(i % label_step == 0, |d| d.child(bar.label.clone())),
                )
                .child(bottom)
        }))
}

/// Grid lines behind a [`bar_chart`]: `rows` evenly spaced 1px lines over
/// `height`.
pub fn grid(rows: usize, height: Pixels) -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(height)
        .flex()
        .flex_col()
        .justify_between()
        .children((0..rows).map(|_| div().h(px(1.)).bg(theme::alpha(theme::SHADE5, 0.5))))
}

/// Round data range ends: (0, a "nice" maximum above `max`) and the step.
pub fn nice_max(max: f64, steps: usize) -> (f64, f64) {
    let raw = (max.max(1.0)) / steps as f64;
    let magnitude = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0]
        .iter()
        .map(|m| m * magnitude)
        .find(|s| *s >= raw)
        .unwrap_or(10.0 * magnitude);
    (step * steps as f64, step)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nice_maximums() {
        assert_eq!(nice_max(132.0, 7), (140.0, 20.0));
        assert_eq!(nice_max(24_000.0, 5), (25_000.0, 5_000.0));
        assert_eq!(nice_max(0.0, 4), (1.0, 0.25));
    }
}
