//! The product's one glyph module: the glyph rule
//! as code and the bar's twelve glyphs, their path data copied from the glyph sheet. The band
//! controls add their glyphs here (the several-bands mark; delete and the Gain–Q link; the down
//! and up chevrons, the slope marks, and the ten shape marks), and the lists the
//! lists' check mark.
//!
//! A [`Glyph`] is path data on a unit box. [`draw`] scales the box **uniformly** to fit the size
//! the host gives — s = min(size.w / box_w, size.h / box_h) — and centres it there by
//! ((size.w − s · box_w) / 2, (size.h − s · box_h) / 2) ([`fit`]). Coordinates, radii and
//! strokes scale with the box; a [`StrokeRule::Own`] stroke does not. Round caps and joins, one
//! flat colour, never an opacity (a dim glyph is drawn in its dim ink). The box's
//! top-left goes where the host says, half pixels kept: neither this module nor its hosts round
//!
//! Each glyph's path data is parsed once into iced [`Path`]s on its unit box (a `OnceLock` per
//! glyph, not a frame cache); a draw places them with one transform.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::OnceLock;

use iced::widget::canvas::path::lyon_path::math::Transform;
use iced::widget::canvas::{Frame, LineCap, LineJoin, Path, Stroke, path::Builder};
use iced::{Color, Point, Rectangle, Size, Vector};

/// `--sw-glyph`: a glyph's stroke, 2.2 per [`GLYPH_UNITS`] units, scaling with the
/// glyph (2.2 / 1.925 / 1.7875 / 1.65 px at 16 / 14 / 13 / 12 px).
pub const GLYPH_STROKE: f32 = 2.2;
/// The 16-unit glyph box `--sw-glyph` is stated against.
pub const GLYPH_UNITS: f32 = 16.0;
/// `--sw-glyph-own`: 2.2 px at 1: 1 in the glyph's own box, not scaled (the copy
/// arrow).
pub const OWN_STROKE: f32 = 2.2;
/// `--sw-tag-mark`: 1.6 per [`TAG_MARK_UNITS`] units (1.44 px at 9 px; 1.28 px for the
/// phase mark's 12 × 10 box drawn 10 × 8).
pub const TAG_MARK_STROKE: f32 = 1.6;
/// The 10-unit box `--sw-tag-mark` is stated against.
pub const TAG_MARK_UNITS: f32 = 10.0;
/// `--sw-sun-ray`: the sun's rays, 1.4 per [`SUN_RAY_UNITS`] units (1.4 px at 12 px,
/// 2.8 device px at scale 2).
pub const SUN_RAY: f32 = 1.4;
/// The 12-unit box `--sw-sun-ray` is stated against.
pub const SUN_RAY_UNITS: f32 = 12.0;
const _: () = assert!(
    SUN_RAY == 1.4 && SUN_RAY_UNITS == 12.0,
    "--sw-sun-ray 1.4 per 12-unit box"
);

/// A glyph: its unit box and its parts, in drawing order.
#[derive(Debug)]
pub struct Glyph {
    /// The unit box's width, units.
    pub box_w: f32,
    /// The unit box's height, units.
    pub box_h: f32,
    /// The parts, drawn in order.
    pub paths: &'static [Part],
    /// The parts parsed into iced paths on the unit box, once.
    parsed: OnceLock<Box<[Path]>>,
}

impl Glyph {
    /// A glyph of `paths` on a `box_w` × `box_h` unit box.
    pub const fn new(box_w: f32, box_h: f32, paths: &'static [Part]) -> Self {
        Self {
            box_w,
            box_h,
            paths,
            parsed: OnceLock::new(),
        }
    }

    /// Each part as an iced path on the unit box, parsed on first use.
    fn parsed(&self) -> &[Path] {
        self.parsed
            .get_or_init(|| self.paths.iter().map(|part| part.shape.path()).collect())
    }
}

/// One part of a glyph: its shape on the unit box and its paint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    /// The shape, in units.
    pub shape: Shape,
    /// How it is painted.
    pub paint: Paint,
}

/// A part's shape, in units of its glyph's box (the clauses' SVG elements).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// SVG path data, the subset the clauses use: `M L C A Z`, absolute.
    Path(&'static str),
    /// A rectangle with corner radius `rx`.
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rx: f32,
    },
    /// A circle.
    Circle { cx: f32, cy: f32, r: f32 },
}

/// A part's paint (a part marked *filled* takes the colour and no stroke).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    /// Stroked in the colour by the host's [`StrokeRule`].
    Stroke,
    /// Filled in the colour.
    Fill,
    /// Filled, then stroked, in the colour (the wedges).
    FillAndStroke,
    /// A stroke of this many units (scaled with the box) in the ground colour the host passes,
    /// drawn before the part's own paint, a fill in the colour — 4o's `--sw-multi-knockout`
    /// (the band controls' several-bands mark; no bar glyph uses it).
    KnockOut(f32),
}

/// The stroke a host draws a glyph with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StrokeRule {
    /// `width` per `units` units of the glyph's box, scaled by the fit: px = width · s, s being
    /// the px a unit (the box's units are the ones `units` counts).
    PerUnits(f32, f32),
    /// `width` px whatever the fit (`--sw-glyph-own`).
    Own(f32),
}

impl StrokeRule {
    /// The stroke's width in px at `scale` px a unit.
    pub fn width(self, scale: f32) -> f32 {
        match self {
            StrokeRule::PerUnits(width, _units) => width * scale,
            StrokeRule::Own(width) => width,
        }
    }
}

/// How a glyph's box fits a drawn size: px a unit and the centring offset (the glyph rule's table).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// px a unit, the same both ways.
    pub scale: f32,
    /// The box's top-left inside the drawn size.
    pub offset: Vector,
}

/// The uniform fit of `glyph`'s box into `size`, centred.
pub fn fit(glyph: &Glyph, size: Size) -> Fit {
    let scale = (size.width / glyph.box_w).min(size.height / glyph.box_h);
    Fit {
        scale,
        offset: Vector::new(
            (size.width - scale * glyph.box_w) / 2.0,
            (size.height - scale * glyph.box_h) / 2.0,
        ),
    }
}

/// The rectangle `glyph`'s box covers when drawn into `size` at `origin` (no rounding).
pub fn placed_box(glyph: &Glyph, origin: Point, size: Size) -> Rectangle {
    let f = fit(glyph, size);
    Rectangle::new(
        origin + f.offset,
        Size::new(f.scale * glyph.box_w, f.scale * glyph.box_h),
    )
}

/// Draws `glyph` into the `size` box whose top-left is `origin`, in `colour`, its strokes by
/// `stroke`; `ground` is the colour a [`Paint::KnockOut`] part parts with.
pub fn draw(
    frame: &mut Frame,
    glyph: &Glyph,
    origin: Point,
    size: Size,
    stroke: StrokeRule,
    colour: Color,
    ground: Color,
) {
    for op in ops(glyph, origin, size, stroke, colour, ground) {
        op.paint(frame);
    }
}

/// One paint operation of a draw, in window coordinates.
#[derive(Clone, Debug)]
pub(crate) enum Op {
    /// Fill `path` in `colour`.
    Fill { path: Path, colour: Color },
    /// Stroke `path` `width` px wide, round caps and joins, in `colour`.
    Stroke {
        path: Path,
        width: f32,
        colour: Color,
    },
}

impl Op {
    /// Paints the op into `frame` as [`draw`] paints every op: a fill, or a stroke with round
    /// caps and joins (the one paint rule; the bars' grip splits its ops by it).
    pub(crate) fn paint(self, frame: &mut Frame) {
        match self {
            Op::Fill { path, colour } => frame.fill(&path, colour),
            Op::Stroke {
                path,
                width,
                colour,
            } => frame.stroke(
                &path,
                Stroke::default()
                    .with_color(colour)
                    .with_width(width)
                    .with_line_cap(LineCap::Round)
                    .with_line_join(LineJoin::Round),
            ),
        }
    }
}

/// The paint operations [`draw`] performs, in order (what is drawn, for the tests too).
pub(crate) fn ops(
    glyph: &Glyph,
    origin: Point,
    size: Size,
    stroke: StrokeRule,
    colour: Color,
    ground: Color,
) -> impl Iterator<Item = Op> + '_ {
    let f = fit(glyph, size);
    let place = Transform::scale(f.scale, f.scale)
        .then_translate((origin.x + f.offset.x, origin.y + f.offset.y).into());
    let width = stroke.width(f.scale);
    glyph
        .paths
        .iter()
        .zip(glyph.parsed())
        .flat_map(move |(part, unit)| {
            let path = unit.transform(&place);
            let fill = || Op::Fill {
                path: path.clone(),
                colour,
            };
            let line = |width, colour| Op::Stroke {
                path: path.clone(),
                width,
                colour,
            };
            let (first, second) = match part.paint {
                Paint::Stroke => (line(width, colour), None),
                Paint::Fill => (fill(), None),
                Paint::FillAndStroke => (fill(), Some(line(width, colour))),
                Paint::KnockOut(units) => (line(units * f.scale, ground), Some(fill())),
            };
            std::iter::once(first).chain(second)
        })
}

impl Shape {
    /// The shape as an iced path on the unit box.
    fn path(self) -> Path {
        match self {
            Shape::Path(data) => Path::new(|b| svg_path(b, data)),
            Shape::Rect { x, y, w, h, rx } => Path::new(|b| {
                b.rounded_rectangle(Point::new(x, y), Size::new(w, h), rx.into());
            }),
            Shape::Circle { cx, cy, r } => Path::circle(Point::new(cx, cy), r),
        }
    }
}

/// Builds SVG path data (`M L C A Z`, absolute; a repeated command may omit its letter, `M`
/// repeating as `L`) into `b`. The data is the clauses' constants: malformed data is a
/// programming error (every glyph is parsed by the tests).
fn svg_path(b: &mut Builder, data: &str) {
    let mut tokens = Tokens::new(data);
    let (mut current, mut start) = (Point::ORIGIN, Point::ORIGIN);
    let mut command = None;
    while let Some(letter) = tokens.command(command) {
        match letter {
            'M' => {
                current = tokens.point();
                start = current;
                b.move_to(current);
                command = Some('L');
                continue;
            }
            'L' => {
                current = tokens.point();
                b.line_to(current);
            }
            'C' => {
                let (c1, c2) = (tokens.point(), tokens.point());
                current = tokens.point();
                b.bezier_curve_to(c1, c2, current);
            }
            'A' => {
                let (rx, ry, rotation) = (tokens.number(), tokens.number(), tokens.number());
                let (large, sweep) = (tokens.number() != 0.0, tokens.number() != 0.0);
                let to = tokens.point();
                arc(b, current, to, rx, ry, rotation, large, sweep);
                current = to;
            }
            'Z' => {
                b.close();
                current = start;
            }
            other => panic!("glyph path data: unsupported command {other:?} in {data:?}"),
        }
        command = Some(letter);
    }
}

/// The tokens of SVG path data: command letters and numbers, split on spaces and commas.
struct Tokens<'a> {
    rest: std::iter::Peekable<std::str::Split<'a, [char; 2]>>,
    /// A number joined to its command letter (`M10`), read before the next token.
    pending: Option<&'a str>,
    data: &'a str,
}

impl<'a> Tokens<'a> {
    fn new(data: &'a str) -> Self {
        Self {
            rest: data.split([' ', ',']).peekable(),
            pending: None,
            data,
        }
    }

    fn skip_empty(&mut self) {
        while self.rest.peek().is_some_and(|t| t.is_empty()) {
            self.rest.next();
        }
    }

    /// The next command: an explicit letter (its number, if joined, left as the next token),
    /// or `repeat` when the next token is a number; `None` at the end.
    fn command(&mut self, repeat: Option<char>) -> Option<char> {
        self.skip_empty();
        let token = *self.rest.peek()?;
        let letter = token.chars().next()?;
        if !letter.is_ascii_alphabetic() {
            return Some(repeat.unwrap_or_else(|| panic!("glyph path data: {:?}", self.data)));
        }
        self.rest.next();
        let tail = &token[letter.len_utf8()..];
        if !tail.is_empty() {
            self.pending = Some(tail);
        }
        Some(letter)
    }

    fn number(&mut self) -> f32 {
        let token = self.pending.take().or_else(|| {
            self.skip_empty();
            self.rest.next()
        });
        token
            .and_then(|t| t.parse().ok())
            .unwrap_or_else(|| panic!("glyph path data: a number missing in {:?}", self.data))
    }

    fn point(&mut self) -> Point {
        Point::new(self.number(), self.number())
    }
}

/// SVG's elliptical arc from `from` to `to` (endpoint form, SVG 1.1 F.6.5), as cubic Béziers of
/// at most a quarter turn each, continuing the current subpath.
#[allow(clippy::too_many_arguments)] // SVG's arc arguments, one for one.
fn arc(
    b: &mut Builder,
    from: Point,
    to: Point,
    rx: f32,
    ry: f32,
    rotation_deg: f32,
    large: bool,
    sweep: bool,
) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if from == to {
        return;
    }
    if rx == 0.0 || ry == 0.0 {
        b.line_to(to);
        return;
    }
    let (sin, cos) = rotation_deg.to_radians().sin_cos();
    let (dx, dy) = ((from.x - to.x) / 2.0, (from.y - to.y) / 2.0);
    let (x1, y1) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    let grow = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if grow > 1.0 {
        (rx, ry) = (rx * grow.sqrt(), ry * grow.sqrt());
    }
    let (rx2, ry2, x12, y12) = (rx * rx, ry * ry, x1 * x1, y1 * y1);
    let num = (rx2 * ry2 - rx2 * y12 - ry2 * x12).max(0.0);
    let mut root = (num / (rx2 * y12 + ry2 * x12)).sqrt();
    if large == sweep {
        root = -root;
    }
    let (cx1, cy1) = (root * rx * y1 / ry, -root * ry * x1 / rx);
    let centre = Point::new(
        cos * cx1 - sin * cy1 + (from.x + to.x) / 2.0,
        sin * cx1 + cos * cy1 + (from.y + to.y) / 2.0,
    );
    let angle = |ux: f32, uy: f32| uy.atan2(ux);
    let start = angle((x1 - cx1) / rx, (y1 - cy1) / ry);
    let mut delta = angle((-x1 - cx1) / rx, (-y1 - cy1) / ry) - start;
    if sweep && delta < 0.0 {
        delta += TAU;
    } else if !sweep && delta > 0.0 {
        delta -= TAU;
    }
    let at = |t: f32| {
        let (s, c) = t.sin_cos();
        Point::new(
            centre.x + cos * rx * c - sin * ry * s,
            centre.y + sin * rx * c + cos * ry * s,
        )
    };
    let tangent = |t: f32| {
        let (s, c) = t.sin_cos();
        Vector::new(-cos * rx * s - sin * ry * c, -sin * rx * s + cos * ry * c)
    };
    let pieces = (delta.abs() / FRAC_PI_2).ceil().max(1.0);
    let step = delta / pieces;
    let k = 4.0 / 3.0 * (step / 4.0).tan();
    let mut t = start;
    for i in 0..pieces as usize {
        let next = start + step * (i + 1) as f32;
        let end = if i + 1 == pieces as usize {
            to
        } else {
            at(next)
        };
        b.bezier_curve_to(at(t) + tangent(t) * k, end - tangent(next) * k, end);
        t = next;
    }
}

// The bar's twelve glyphs: box, paint and path data as their clauses give them.

/// Chevron left (undo, previous band): 16 × 16, stroked by `--sw-glyph`.
pub static CHEVRON_LEFT: Glyph = Glyph::new(16.0, 16.0, &[stroked("M10 3.5 L5.5 8 L10 12.5")]);

/// Chevron right (redo, next band, a submenu row): 16 × 16, stroked by `--sw-glyph`.
pub static CHEVRON_RIGHT: Glyph = Glyph::new(16.0, 16.0, &[stroked("M6 3.5 L10.5 8 L6 12.5")]);

/// Chevron down (a button that opens a list: the shape well): 16 × 16, stroked by
/// `--sw-glyph`.
pub static CHEVRON_DOWN: Glyph = Glyph::new(16.0, 16.0, &[stroked("M5 6.5 L8 9.5 L11 6.5")]);

/// Chevron up (the slope well's up-and-down mark's upper half):
/// 16 × 16, stroked by `--sw-glyph`.
pub static CHEVRON_UP: Glyph = Glyph::new(16.0, 16.0, &[stroked("M5 9.5 L8 6.5 L11 9.5")]);

/// Check mark (the checked row of a list, drawn 14 px in its check column): 16 × 16,
/// stroked by `--sw-glyph` (moved here from `widgets::list` in b′).
pub static CHECK: Glyph = Glyph::new(16.0, 16.0, &[stroked("M3.4 8.6 L6.6 11.6 L12.6 4.6")]);

/// Wedge left (previous preset): 16 × 16, filled and stroked by `--sw-glyph`.
pub static WEDGE_LEFT: Glyph = Glyph::new(
    16.0,
    16.0,
    &[Part {
        shape: Shape::Path("M9.3 5.2 L6.1 8 L9.3 10.8 Z"),
        paint: Paint::FillAndStroke,
    }],
);

/// Wedge right (next preset): 16 × 16, filled and stroked by `--sw-glyph`.
pub static WEDGE_RIGHT: Glyph = Glyph::new(
    16.0,
    16.0,
    &[Part {
        shape: Shape::Path("M6.7 5.2 L9.9 8 L6.7 10.8 Z"),
        paint: Paint::FillAndStroke,
    }],
);

/// Bypass (an arc with its arrowhead over a dot): 16 × 16, stroked by `--sw-glyph`,
/// the dot filled.
pub static BYPASS: Glyph = Glyph::new(
    16.0,
    16.0,
    &[
        stroked("M2.6 11 C3.6 4.2 11.6 3.6 13.2 9.6"),
        stroked("M10.4 9.2 L13.3 10.2 L14.6 7.4"),
        dot(8.0, 12.4, 1.9),
    ],
);

/// Solo (a dot and two arcs): 16 × 16, the arcs stroked by `--sw-glyph`, the dot
/// filled.
pub static SOLO: Glyph = Glyph::new(
    16.0,
    16.0,
    &[
        dot(5.2, 8.0, 2.4),
        stroked("M9.2 5.2 A3.6 3.6 0 0 1 9.2 10.8"),
        stroked("M11.6 3.2 A6.4 6.4 0 0 1 11.6 12.8"),
    ],
);

/// Delete (a cross): 16 × 16, stroked by `--sw-glyph`.
pub static DELETE: Glyph = Glyph::new(
    16.0,
    16.0,
    &[stroked("M4.6 4.6 L11.4 11.4 M11.4 4.6 L4.6 11.4")],
);

/// Band menu (three dots): 16 × 16, the dots filled.
pub static BAND_MENU: Glyph = Glyph::new(
    16.0,
    16.0,
    &[dot(3.6, 8.0, 1.6), dot(8.0, 8.0, 1.6), dot(12.4, 8.0, 1.6)],
);

/// Gain–Q link (two overlapping rounded rectangles): 16 × 16, stroked by
/// `--sw-glyph`, no fill.
pub static LINK: Glyph = Glyph::new(
    16.0,
    16.0,
    &[
        outlined(1.8, 5.4, 7.4, 5.2, 2.6),
        outlined(6.8, 5.4, 7.4, 5.2, 2.6),
    ],
);

/// Resize grip (three dots in a corner): 16 × 16, the dots filled.
pub static GRIP: Glyph = Glyph::new(
    16.0,
    16.0,
    &[
        dot(13.0, 5.0, 1.7),
        dot(13.0, 10.0, 1.7),
        dot(8.0, 10.0, 1.7),
    ],
);

/// Key (a ring and its bit: the band controls' no-sidechain notice): 16 × 16, stroked by
/// `--sw-glyph`, no fill.
pub static KEY: Glyph = Glyph::new(
    16.0,
    16.0,
    &[ring(5.2, 8.0, 2.6), stroked("M7.8 8 L14 8 M12 8 L12 10.8")],
);

/// Analyzer (three level bars): 16 × 14.8571 (the 16-unit grid at 14 px cut to the
/// 13 px slot), the bars filled.
pub static ANALYZER: Glyph = Glyph::new(
    16.0,
    14.8571,
    &[
        bar(2.0, 7.0, 3.0, 6.0, 1.5),
        bar(6.5, 3.0, 3.0, 10.0, 1.5),
        bar(11.0, 5.5, 3.0, 7.5, 1.5),
    ],
);

/// Metering mark (two level bars): 10 × 10, filled.
pub static METERING: Glyph = Glyph::new(
    10.0,
    10.0,
    &[bar(1.5, 3.0, 2.6, 6.0, 1.2), bar(5.9, 1.0, 2.6, 8.0, 1.2)],
);

/// Auto Gain mark (an open circle with its arrowhead): 10 × 10, stroked by
/// `--sw-tag-mark`.
pub static AUTO_GAIN: Glyph = Glyph::new(
    10.0,
    10.0,
    &[
        stroked("M8.3 5.6 A3.4 3.4 0 1 1 6.9 2.3"),
        stroked("M5.3 1.2 L7.3 2.4 L6.3 4.4"),
    ],
);

/// Phase-invert mark (one wave period): 12 × 10, stroked by `--sw-tag-mark`.
pub static PHASE: Glyph = Glyph::new(
    12.0,
    10.0,
    &[stroked("M1 5 C2.5 0.8 4.5 0.8 6 5 C7.5 9.2 9.5 9.2 11 5")],
);

/// Freeze mark (a held pair of bars): 10 × 10, filled.
pub static FREEZE: Glyph = Glyph::new(
    10.0,
    10.0,
    &[bar(1.5, 1.0, 2.6, 8.0, 1.2), bar(5.9, 1.0, 2.6, 8.0, 1.2)],
);

/// Slot-copy arrow: 10 × 8, stroked by `--sw-glyph-own` at 1 : 1.
pub static COPY_ARROW: Glyph = Glyph::new(
    10.0,
    8.0,
    &[stroked("M1 4 L8.6 4 M5.8 1.2 L8.6 4 L5.8 6.8")],
);

/// Moon (the light / dark button in light mode): 12 × 12, filled, no stroke (rev-ld).
pub static MOON: Glyph = Glyph::new(
    12.0,
    12.0,
    &[filled(
        "M7.6 1.3 A4.9 4.9 0 1 0 10.9 8.2 A4 4 0 0 1 7.6 1.3 Z",
    )],
);

/// Sun (the light / dark button in dark mode): 12 × 12, the disc filled, the eight rays
/// stroked by `--sw-sun-ray` ([`SUN_RAY`] per [`SUN_RAY_UNITS`]), round caps, unclipped (their caps
/// reach 0.1 unit past the box, rev-ld).
pub static SUN: Glyph = Glyph::new(
    12.0,
    12.0,
    &[
        dot(6.0, 6.0, 2.5),
        stroked("M10.10 6.00 L11.40 6.00"),
        stroked("M8.90 8.90 L9.82 9.82"),
        stroked("M6.00 10.10 L6.00 11.40"),
        stroked("M3.10 8.90 L2.18 9.82"),
        stroked("M1.90 6.00 L0.60 6.00"),
        stroked("M3.10 3.10 L2.18 2.18"),
        stroked("M6.00 1.90 L6.00 0.60"),
        stroked("M8.90 3.10 L9.82 2.18"),
    ],
);

/// The slope marks, one stroke per slope, in the slope list's order: Brickwall, 96, 72, 48,
/// 36, 30, 24, 18, 12, 6, 0 dB/oct — each on a 14 × 13 box, a line from (2.5, 11), 10.5 units
/// long, at 90° for Brickwall and 90° × (1 − e^(−slope / 30)) otherwise, stroked by
/// `--sw-glyph-own` ([`OWN_STROKE`] at 1: 1). Defined here; drawn by the slope menu's
/// slope rows ([`slope_mark`]).
pub static SLOPE_MARKS: [Glyph; 11] = [
    Glyph::new(14.0, 13.0, &[stroked("M2.5 11 L2.50 0.50")]),
    Glyph::new(14.0, 13.0, &[stroked("M2.5 11 L3.17 0.52")]),
    Glyph::new(14.0, 13.0, &[stroked("M2.5 11 L3.99 0.61")]),
    Glyph::new(14.0, 13.0, &[stroked("M2.5 11 L5.77 1.02")]),
    Glyph::new(14.0, 13.0, &[stroked("M2.5 11 L7.28 1.65")]),
    Glyph::new(14.0, 13.0, &[stroked("M2.5 11 L8.24 2.20")]),
    Glyph::new(14.0, 13.0, &[stroked("M2.5 11 L9.31 3.01")]),
    Glyph::new(14.0, 13.0, &[stroked("M2.5 11 L10.47 4.17")]),
    Glyph::new(14.0, 13.0, &[stroked("M2.5 11 L11.62 5.80")]),
    Glyph::new(14.0, 13.0, &[stroked("M2.5 11 L12.58 8.05")]),
    Glyph::new(14.0, 13.0, &[stroked("M2.5 11 L13.00 11.00")]),
];

/// The slopes of [`SLOPE_MARKS`], in its order: `None` is Brickwall, else dB/oct.
pub const SLOPE_MARK_SLOPES: [Option<f32>; 11] = [
    None,
    Some(96.0),
    Some(72.0),
    Some(48.0),
    Some(36.0),
    Some(30.0),
    Some(24.0),
    Some(18.0),
    Some(12.0),
    Some(6.0),
    Some(0.0),
];

/// The slope mark of `slope`: `None` for Brickwall, else dB/oct; `None` for a slope
/// with no mark (a slope between the list's steps).
#[must_use]
pub fn slope_mark(slope: Option<f32>) -> Option<&'static Glyph> {
    let i = SLOPE_MARK_SLOPES.iter().position(|&s| s == slope)?;
    Some(&SLOPE_MARKS[i])
}

/// `--sw-multi-knockout`: the several-bands mark's parting ring, 2.5 per its 30 × 26
/// box, in the number block's colour ([`MULTI`]).
pub const MULTI_KNOCKOUT: f32 = 2.5;

/// Several-bands mark (two offset rounded squares): 30 × 26, filled; the front square
/// also ringed by [`MULTI_KNOCKOUT`] in the ground's colour, parting the two.
pub static MULTI: Glyph = Glyph::new(
    30.0,
    26.0,
    &[
        bar(2.0, 2.0, 15.0, 15.0, 5.0),
        Part {
            shape: Shape::Rect {
                x: 13.0,
                y: 9.0,
                w: 15.0,
                h: 15.0,
                rx: 5.0,
            },
            paint: Paint::KnockOut(MULTI_KNOCKOUT),
        },
    ],
);

/// The shape marks, one per shape, in the shape list's order: Bell, Low
/// Shelf, Low Cut, High Shelf, High Cut, Notch, Band Pass, Tilt Shelf, Even Tilt, All Pass — each
/// a solid silhouette of its response on a 20 × 12 box, filled, no stroke. One
/// set serves every host, in its host's colour; drawn at 20 × 12 (the shape well) or 14 × 9.
pub static SHAPE_MARKS: [Glyph; 10] = [
    // Bell.
    Glyph::new(
        20.0,
        12.0,
        &[filled("M0 12 C5 12 6.2 1.5 10 1.5 C13.8 1.5 15 12 20 12 Z")],
    ),
    // Low Shelf.
    Glyph::new(
        20.0,
        12.0,
        &[filled(
            "M0 12 L0 2.5 L6.5 2.5 C10 2.5 10 8.5 13.5 8.5 L20 8.5 L20 12 Z",
        )],
    ),
    // Low Cut.
    Glyph::new(
        20.0,
        12.0,
        &[filled("M1.5 12 C3.5 5 6 2 10 2 L20 2 L20 12 Z")],
    ),
    // High Shelf.
    Glyph::new(
        20.0,
        12.0,
        &[filled(
            "M0 12 L0 8.5 L6.5 8.5 C10 8.5 10 2.5 13.5 2.5 L20 2.5 L20 12 Z",
        )],
    ),
    // High Cut.
    Glyph::new(
        20.0,
        12.0,
        &[filled("M18.5 12 C16.5 5 14 2 10 2 L0 2 L0 12 Z")],
    ),
    // Notch.
    Glyph::new(
        20.0,
        12.0,
        &[filled(
            "M0 12 L0 4 L7 4 C8.6 4 9.1 11.6 10 11.6 C10.9 11.6 11.4 4 13 4 L20 4 L20 12 Z",
        )],
    ),
    // Band Pass.
    Glyph::new(
        20.0,
        12.0,
        &[filled(
            "M3.5 12 C5.8 12 6.6 2.5 8.8 2.5 L11.2 2.5 C13.4 2.5 14.2 12 16.5 12 Z",
        )],
    ),
    // Tilt Shelf.
    Glyph::new(
        20.0,
        12.0,
        &[filled("M0 12 L0 10.5 L4 10.5 L16 1.5 L20 1.5 L20 12 Z")],
    ),
    // Even Tilt.
    Glyph::new(20.0, 12.0, &[filled("M0 12 L0 8.5 L20 4 L20 12 Z")]),
    // All Pass.
    Glyph::new(20.0, 12.0, &[filled("M0 12 L0 6 L20 6 L20 12 Z")]),
];

/// The shape mark at `index` in the shape list's order (`sauceeq_dsp::band::Shape::index`).
#[must_use]
pub fn shape_mark(index: u8) -> &'static Glyph {
    &SHAPE_MARKS[usize::from(index)]
}

const fn filled(data: &'static str) -> Part {
    Part {
        shape: Shape::Path(data),
        paint: Paint::Fill,
    }
}

const fn stroked(data: &'static str) -> Part {
    Part {
        shape: Shape::Path(data),
        paint: Paint::Stroke,
    }
}

const fn outlined(x: f32, y: f32, w: f32, h: f32, rx: f32) -> Part {
    Part {
        shape: Shape::Rect { x, y, w, h, rx },
        paint: Paint::Stroke,
    }
}

const fn dot(cx: f32, cy: f32, r: f32) -> Part {
    Part {
        shape: Shape::Circle { cx, cy, r },
        paint: Paint::Fill,
    }
}

const fn bar(x: f32, y: f32, w: f32, h: f32, rx: f32) -> Part {
    Part {
        shape: Shape::Rect { x, y, w, h, rx },
        paint: Paint::Fill,
    }
}

const fn ring(cx: f32, cy: f32, r: f32) -> Part {
    Part {
        shape: Shape::Circle { cx, cy, r },
        paint: Paint::Stroke,
    }
}

#[cfg(test)]
mod key_tests {
    use super::*;

    /// `key` is the sheet's path on a 16-unit box: a stroked ring at (5.2, 8) r 2.6 and the
    /// stroked bit from (7.8, 8) to (14, 8) with its tooth down to (12, 10.8); drawn 14 px, its
    /// two strokes are 1.925 px and nothing is filled.
    #[test]
    fn key_is_the_sheets_path() {
        assert_eq!((KEY.box_w, KEY.box_h), (16.0, 16.0));
        let circle = Shape::Circle {
            cx: 5.2,
            cy: 8.0,
            r: 2.6,
        };
        let bit = Shape::Path("M7.8 8 L14 8 M12 8 L12 10.8");
        let shapes: Vec<(Shape, Paint)> = KEY.paths.iter().map(|p| (p.shape, p.paint)).collect();
        assert_eq!(shapes, [(circle, Paint::Stroke), (bit, Paint::Stroke)]);
        let rule = StrokeRule::PerUnits(GLYPH_STROKE, GLYPH_UNITS);
        let size = Size::new(14.0, 14.0);
        let drawn: Vec<Op> = ops(
            &KEY,
            Point::new(0.0, 0.0),
            size,
            rule,
            Color::WHITE,
            Color::BLACK,
        )
        .collect();
        assert_eq!(drawn.len(), 2);
        for op in drawn {
            match op {
                Op::Stroke { width, .. } => assert!((width - 1.925).abs() < 1e-6, "{width}"),
                Op::Fill { .. } => panic!("key has no fill"),
            }
        }
    }
}
