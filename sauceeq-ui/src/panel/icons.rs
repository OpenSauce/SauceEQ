//! The panel's icons: SauceEQ's own 1.5 px line icons (visual-language §6,
//! [`ICON_STROKE`]) in PB's glyph boxes ([`super::buttons`]): ⏻, the stereo rings and dot and
//! the ten shape glyphs (✕, the nav chevrons, the gear and the scissors went with the old band
//! controls' look). An icon is a list of [`Prim`]s in window coordinates.
//! Butt caps and mitre joins (iced's defaults); strokes are inset by half their width so the ink
//! fills the box.

use std::f32::consts::{FRAC_PI_2, TAU};

use iced::widget::canvas::{Frame, Path, Stroke, path::Arc};
use iced::{Color, Point, Radians, Rectangle};
use sauceeq_dsp::band::Shape;

use super::buttons::{self as b, Cells};
use crate::bar::draw::ICON_STROKE;

/// Half the stroke: the inset that keeps the ink inside a box.
const E: f32 = ICON_STROKE / 2.0;

/// One drawing primitive.
#[derive(Clone, Debug, PartialEq)]
pub enum Prim {
    /// An open polyline, stroked.
    Line(Vec<Point>),
    /// An arc about `centre` from `a0` to `a1` (radians, clockwise on screen), stroked.
    Arc {
        centre: Point,
        radius: f32,
        a0: f32,
        a1: f32,
    },
    /// A filled disc.
    Disc { centre: Point, radius: f32 },
}

fn ring(centre: Point, radius: f32) -> Prim {
    Prim::Arc {
        centre,
        radius,
        a0: 0.0,
        a1: TAU,
    }
}

/// A box's pixel edges for the panel at `o` (left border column, top border row).
fn rect(c: Cells, o: Point) -> Rectangle {
    c.rect(o.x, o.y)
}

/// ⏻: a ring open at the top over the four middle columns, the bar through the gap.
#[must_use]
pub fn power(o: Point) -> Vec<Prim> {
    let r = rect(b::POWER_RING, o);
    let (centre, radius) = (r.center(), r.width / 2.0 - E);
    let gap = (2.0 / radius).asin();
    let bar = rect(b::POWER_BAR, o);
    let x = bar.center_x();
    vec![
        Prim::Arc {
            centre,
            radius,
            a0: -FRAC_PI_2 + gap,
            a1: 3.0 * FRAC_PI_2 - gap,
        },
        Prim::Line(vec![
            Point::new(x, bar.y),
            Point::new(x, bar.y + bar.height),
        ]),
    ]
}

/// Stereo: two overlapping rings; the dot is [`stereo_dot`].
#[must_use]
pub fn stereo(o: Point) -> Vec<Prim> {
    let r = rect(b::STEREO_RINGS, o);
    let radius = r.height / 2.0 - E;
    let y = r.center_y();
    let xs = [r.x + r.height / 2.0, r.x + r.width - r.height / 2.0];
    xs.map(|x| ring(Point::new(x, y), radius)).into()
}

/// The stereo dot.
#[must_use]
pub fn stereo_dot(o: Point) -> Prim {
    let r = rect(b::STEREO_DOT, o);
    Prim::Disc {
        centre: r.center(),
        radius: r.width / 2.0,
    }
}

/// Icon width of `shape` (11–14 px); all are 8 px tall.
#[must_use]
pub fn shape_width(shape: Shape) -> f32 {
    use Shape::*;
    match shape {
        FlatTilt => 11.0,
        LowShelf | LowCut | HighCut | AllPass => 12.0,
        HighShelf | Notch => 13.0,
        Bell | BandPass | TiltShelf => 14.0,
    }
}

/// `shape`'s glyph: a polyline in its unit box (y down), SauceEQ's own drawing of the response.
fn shape_points(shape: Shape) -> &'static [(f32, f32)] {
    use Shape::*;
    match shape {
        Bell => &[(0.0, 1.0), (0.5, 0.0), (1.0, 1.0)],
        LowShelf => &[(0.0, 0.0), (0.3, 0.0), (0.7, 1.0), (1.0, 1.0)],
        LowCut => &[(0.0, 1.0), (0.45, 0.0), (1.0, 0.0)],
        HighShelf => &[(0.0, 1.0), (0.3, 1.0), (0.7, 0.0), (1.0, 0.0)],
        HighCut => &[(0.0, 0.0), (0.55, 0.0), (1.0, 1.0)],
        Notch => &[(0.0, 0.0), (0.35, 0.0), (0.5, 1.0), (0.65, 0.0), (1.0, 0.0)],
        BandPass => &[(0.0, 1.0), (0.3, 0.8), (0.5, 0.0), (0.7, 0.8), (1.0, 1.0)],
        TiltShelf => &[(0.0, 0.8), (0.25, 0.8), (0.75, 0.2), (1.0, 0.2)],
        FlatTilt => &[(0.0, 1.0), (1.0, 0.0)],
        AllPass => &[
            (0.0, 0.5),
            (0.3, 0.5),
            (0.45, 0.0),
            (0.55, 1.0),
            (0.7, 0.5),
            (1.0, 0.5),
        ],
    }
}

/// `shape`'s glyph in the [`shape_width`] × 8 box whose top-left is `at`.
#[must_use]
pub fn shape(shape: Shape, at: Point) -> Vec<Prim> {
    let (w, h) = (shape_width(shape), 8.0);
    let p = |&(x, y): &(f32, f32)| {
        Point::new(at.x + E + x * (w - 2.0 * E), at.y + E + y * (h - 2.0 * E))
    };
    vec![Prim::Line(shape_points(shape).iter().map(p).collect())]
}

/// Paints `prims` in `colour`.
pub fn draw(frame: &mut Frame, prims: &[Prim], colour: Color) {
    let stroke = Stroke::default().with_color(colour).with_width(ICON_STROKE);
    for prim in prims {
        match prim {
            Prim::Line(line) => {
                let path = Path::new(|p| {
                    p.move_to(line[0]);
                    line[1..].iter().for_each(|&q| p.line_to(q));
                });
                frame.stroke(&path, stroke);
            }
            &Prim::Arc {
                centre,
                radius,
                a0,
                a1,
            } if (a1 - a0) >= TAU => {
                frame.stroke(&Path::circle(centre, radius), stroke);
            }
            &Prim::Arc {
                centre,
                radius,
                a0,
                a1,
            } => {
                let (start_angle, end_angle) = (Radians(a0), Radians(a1));
                let arc = Arc {
                    center: centre,
                    radius,
                    start_angle,
                    end_angle,
                };
                frame.stroke(&Path::new(|p| p.arc(arc)), stroke);
            }
            &Prim::Disc { centre, radius } => frame.fill(&Path::circle(centre, radius), colour),
        }
    }
}

/// The Dynamic switch's glyph `dyn` (SauceEQ's own): a hump under a level bar, 16 × 16 units,
/// both parts stroked by the glyph rule (`--sw-glyph`, round caps).
pub static DYN: crate::glyphs::Glyph = crate::glyphs::Glyph::new(
    16.0,
    16.0,
    &[
        dyn_part("M1.8 12.6 C4.6 12.6 5.6 7.2 8 7.2 C10.4 7.2 11.4 12.6 14.2 12.6"),
        dyn_part("M4.6 3.2 L11.4 3.2"),
    ],
);

/// A stroked part of [`DYN`].
const fn dyn_part(data: &'static str) -> crate::glyphs::Part {
    crate::glyphs::Part {
        shape: crate::glyphs::Shape::Path(data),
        paint: crate::glyphs::Paint::Stroke,
    }
}
