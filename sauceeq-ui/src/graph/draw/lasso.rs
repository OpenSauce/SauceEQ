//! The lasso rectangle:
//! drawn over every band layer (fills, curves) and under the dots and the panel, bars
//! and menus, which lie above it. It changes with every pointer move, so it has no cache of its
//! own and touches none of the band layers' caches (`graph::Layers`).
//!
//! - **Form.** A rectangle with its corners at the press point and the pointer: the
//!   edge's centre line runs through both points' pixels (their centres, through the shared
//!   `snap_line`), [`theme::LASSO_EDGE_PX`] wide in `--c-lasso` (= `--c-brand`, the palette's
//!   `brand`); the interior inside that centre line is `--c-lasso` at the palette's
//!   `lasso_fill_op`, flat; the corners are round, [`theme::LASSO_RADIUS`] on the centre line,
//!   at most half the shorter side.
//! - **One axis.** Press and pointer on one column or one row (the other ≥ 5 px away, the
//!   function's threshold): the edge alone, a line [`theme::LASSO_EDGE_PX`] wide from the press
//!   point to the pointer with square ends at those points, no interior.
//! - **Inside the plot by geometry** (tiny-skia's
//!   `Frame::with_clip` does not clip): every polygon is cut to `layout.plot()` before it is
//!   filled, so nothing is drawn past the plot's edges.
//! - **States.** No rectangle on the state (absent, below the threshold, released):
//!   nothing is drawn; the rectangle's points are the lasso logic's (clamped to the plot by
//!   `graph::interaction::lasso`).

use std::f32::consts::FRAC_PI_2;

use iced::widget::canvas::{Fill, Frame, Geometry, Path, fill::Rule};
use iced::{Color, Point, Rectangle, Renderer, Size};

use crate::chrome::geometry::snap_line;
use crate::graph::layout::{Layout, PIXEL_CENTRE};
use crate::model::state::LassoRect;
use crate::theme::{self, Palette};

/// The rounded corners are flattened to within this distance of the true arc, px.
const ARC_TOLERANCE: f32 = 0.05;

/// The lasso `rect` as one geometry over a `size` canvas.
#[must_use]
pub fn geometry(renderer: &Renderer, size: Size, layout: &Layout, rect: LassoRect) -> Geometry {
    let mut frame = Frame::new(renderer, size);
    draw(&mut frame, layout, rect);
    frame.into_geometry()
}

/// `--c-lasso` in palette `p`: `--c-brand`.
#[must_use]
pub fn colour(p: &Palette) -> Color {
    p.brand
}

/// Draws the lasso `rect` into `frame`, cut to the plot.
pub fn draw(frame: &mut Frame, layout: &Layout, rect: LassoRect) {
    let p = theme::palette();
    let edge = colour(p);
    let shape = Shape::new(rect, layout.plot());
    if let Some(interior) = &shape.interior {
        let fill = Color {
            a: edge.a * p.lasso_fill_op,
            ..edge
        };
        frame.fill(&polygon_path(&[interior]), fill);
    }
    let contours: Vec<&[Point]> = shape.edge.iter().map(Vec::as_slice).collect();
    let ring = Fill {
        style: edge.into(),
        rule: Rule::EvenOdd,
    };
    frame.fill(&polygon_path(&contours), ring);
}

/// The lasso's polygons in canvas coordinates, each already cut to the plot.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    /// The interior: the rounded rectangle on the edge's centre line. `None` for a one-axis drag.
    pub interior: Option<Vec<Point>>,
    /// The edge, filled even-odd: its outer contour, then (a two-axis drag wider and taller than
    /// the edge) its inner one. A one-axis drag: the line's rectangle alone. Empty: nothing.
    pub edge: Vec<Vec<Point>>,
}

impl Shape {
    /// The lasso `rect` (pixel-index coordinates) on a plot `plot` (canvas coordinates).
    #[must_use]
    pub fn new(rect: LassoRect, plot: Rectangle) -> Self {
        let (_, centre) = boxes(rect);
        let (l, t) = (centre.x, centre.y);
        let (r, b) = (l + centre.width, t + centre.height);
        let h = theme::LASSO_EDGE_PX / 2.0;
        let cut = |points: Vec<Point>| clip_to(points, plot);
        if l == r && t == b {
            return Shape {
                interior: None,
                edge: Vec::new(),
            };
        }
        if l == r || t == b {
            // The line from the press point to the pointer, square ends at those points.
            let line = cut(rounded_rect(l - h, t - h, r + h, b + h, 0.0));
            return Shape {
                interior: None,
                edge: vec![line].into_iter().filter(|c| c.len() >= 3).collect(),
            };
        }
        let radius = theme::LASSO_RADIUS.min((r - l) / 2.0).min((b - t) / 2.0);
        let interior = cut(rounded_rect(l, t, r, b, radius));
        let outer = cut(rounded_rect(l - h, t - h, r + h, b + h, radius + h));
        let inner = (r - l > 2.0 * h && b - t > 2.0 * h).then(|| {
            cut(rounded_rect(
                l + h,
                t + h,
                r - h,
                b - h,
                (radius - h).max(0.0),
            ))
        });
        let edge = [Some(outer), inner]
            .into_iter()
            .flatten()
            .filter(|c| c.len() >= 3)
            .collect();
        Shape {
            interior: Some(interior).filter(|c| c.len() >= 3),
            edge,
        }
    }
}

/// The pixels the lasso `rect` spans, from the press point's pixel to the pointer's (their
/// canvas edges), and the edge's centre-line box through those pixels' centres, in canvas
/// coordinates. A pixel-index point goes to its pixel through the shared `snap_line`.
#[must_use]
pub fn boxes(rect: LassoRect) -> (Rectangle, Rectangle) {
    let (left, top, right, bottom) = rect.bounds();
    let centre = |v: f64| snap_line((v + PIXEL_CENTRE) as f32);
    let (l, t, r, b) = (centre(left), centre(top), centre(right), centre(bottom));
    let half = PIXEL_CENTRE as f32;
    let pixels = Rectangle::new(
        Point::new(l - half, t - half),
        Size::new(r - l + 2.0 * half, b - t + 2.0 * half),
    );
    let centre_line = Rectangle::new(Point::new(l, t), Size::new(r - l, b - t));
    (pixels, centre_line)
}

/// The rectangle `l`, `t`, `r`, `b` with corners of `radius`, clockwise on screen (y down), its
/// arcs flattened to within [`ARC_TOLERANCE`].
fn rounded_rect(l: f32, t: f32, r: f32, b: f32, radius: f32) -> Vec<Point> {
    let steps = if radius > ARC_TOLERANCE {
        let per = (1.0 - ARC_TOLERANCE / radius).acos() * 2.0;
        (FRAC_PI_2 / per).ceil().max(1.0) as usize
    } else {
        0
    };
    let corners = [
        (l + radius, t + radius, 2.0 * FRAC_PI_2),
        (r - radius, t + radius, 3.0 * FRAC_PI_2),
        (r - radius, b - radius, 0.0),
        (l + radius, b - radius, FRAC_PI_2),
    ];
    let mut points = Vec::with_capacity(4 * (steps + 1));
    for (cx, cy, from) in corners {
        for i in 0..=steps {
            let a = from + FRAC_PI_2 * i as f32 / steps.max(1) as f32;
            points.push(Point::new(cx + radius * a.cos(), cy + radius * a.sin()));
            if steps == 0 {
                break;
            }
        }
    }
    points
}

/// The convex polygon `points` cut to `plot` (Sutherland–Hodgman, one side at a time).
fn clip_to(points: Vec<Point>, plot: Rectangle) -> Vec<Point> {
    let (x0, y0) = (plot.x, plot.y);
    let (x1, y1) = (plot.x + plot.width, plot.y + plot.height);
    // (is the side's coordinate x?, the side, keep what lies at or above it?)
    let sides = [
        (true, x0, true),
        (true, x1, false),
        (false, y0, true),
        (false, y1, false),
    ];
    let mut out = points;
    for (is_x, edge, keep_above) in sides {
        let axis = |p: Point| if is_x { p.x } else { p.y };
        let inside = |p: Point| {
            if keep_above {
                axis(p) >= edge
            } else {
                axis(p) <= edge
            }
        };
        // Where the segment `a` → `b` meets the side: on it exactly.
        let crossing = |a: Point, b: Point| {
            let t = (edge - axis(a)) / (axis(b) - axis(a));
            if is_x {
                Point::new(edge, a.y + (b.y - a.y) * t)
            } else {
                Point::new(a.x + (b.x - a.x) * t, edge)
            }
        };
        let input = std::mem::take(&mut out);
        let Some(&last) = input.last() else {
            break;
        };
        let mut prev = last;
        for p in input {
            match (inside(prev), inside(p)) {
                (true, true) => out.push(p),
                (true, false) => out.push(crossing(prev, p)),
                (false, true) => {
                    out.push(crossing(prev, p));
                    out.push(p);
                }
                (false, false) => {}
            }
            prev = p;
        }
    }
    out
}

/// One path of closed polygons.
fn polygon_path(contours: &[&[Point]]) -> Path {
    Path::new(|builder| {
        for contour in contours {
            let mut points = contour.iter();
            if let Some(&first) = points.next() {
                builder.move_to(first);
                for &p in points {
                    builder.line_to(p);
                }
                builder.close();
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lasso's geometry: press (592, 90), pointer
    /// (859, 352) → interior pixels x 592–859, y 90–352 (canvas 592..860, 90..353), whichever
    /// corner the drag started from; a fractional pointer lands on its pixel. The border's place
    /// is [`lasso_outline_runs_one_pixel_outside_the_corners`]'s.
    #[test]
    fn interior_and_border_pixels() {
        let (l, t, r, b) = (592.0, 90.0, 859.0, 352.0);
        let corners = [
            (l, t, r, b),
            (r, b, l, t),
            (r, t, l, b),
            (l + 0.4, t - 0.4, r, b),
        ];
        for (x0, y0, x1, y1) in corners {
            let (fill, _) = boxes(LassoRect { x0, y0, x1, y1 });
            let edges = |r: Rectangle| (r.x, r.y, r.x + r.width, r.y + r.height);
            assert_eq!(edges(fill), (592.0, 90.0, 860.0, 353.0), "({x0}, {y0})");
        }
    }
}

#[cfg(test)]
#[path = "lasso/ds_tests.rs"]
mod ds_tests;
