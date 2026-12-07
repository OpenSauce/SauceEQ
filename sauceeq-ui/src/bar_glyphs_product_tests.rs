//! The bar glyphs design slice's product tests (revision 3, with the
//! revision 4 coverage note). Part a — the glyph module and the bar's twelve glyphs: the glyph
//! rule, the three glyph strokes and one test per glyph clause. Expected
//! values are the clauses' numbers; part a draws nothing on the product yet (no render changes).

use iced::widget::canvas::path::lyon_path::PathEvent;
use iced::{Color, Point, Rectangle, Size};

use crate::glyphs::{
    self, ANALYZER, AUTO_GAIN, BYPASS, CHEVRON_LEFT, CHEVRON_RIGHT, COPY_ARROW, FREEZE, GRIP,
    Glyph, METERING, Op, PHASE, Paint, Part, Shape, StrokeRule, WEDGE_LEFT, WEDGE_RIGHT,
};

const TOL: f32 = 1e-4;
const INK: Color = Color::from_rgb(1.0, 0.0, 0.0);
const GROUND: Color = Color::from_rgb(0.0, 0.0, 1.0);

/// The three strokes as the clauses name them, written out so a wrong
/// constant in `glyphs` fails here rather than following itself.
const SW_GLYPH: StrokeRule = StrokeRule::PerUnits(2.2, 16.0);
const SW_OWN: StrokeRule = StrokeRule::Own(2.2);
const SW_TAG: StrokeRule = StrokeRule::PerUnits(1.6, 10.0);

fn close(a: f32, b: f32, what: &str) {
    assert!((a - b).abs() < TOL, "{what}: {a} vs {b}");
}

fn close_rect(r: Rectangle, x0: f32, y0: f32, x1: f32, y1: f32, what: &str) {
    close(r.x, x0, &format!("{what}: left"));
    close(r.y, y0, &format!("{what}: top"));
    close(r.x + r.width, x1, &format!("{what}: right"));
    close(r.y + r.height, y1, &format!("{what}: bottom"));
}

fn ops(glyph: &Glyph, origin: Point, size: Size, rule: StrokeRule) -> Vec<Op> {
    glyphs::ops(glyph, origin, size, rule, INK, GROUND).collect()
}

/// Every point a path's events name (ends and control points).
fn points(path: &iced::widget::canvas::Path) -> Vec<Point> {
    let mut out = Vec::new();
    for event in path.raw().iter() {
        let pts: Vec<_> = match event {
            PathEvent::Begin { at } => vec![at],
            PathEvent::Line { to, .. } => vec![to],
            PathEvent::Quadratic { ctrl, to, .. } => vec![ctrl, to],
            PathEvent::Cubic {
                ctrl1, ctrl2, to, ..
            } => vec![ctrl1, ctrl2, to],
            PathEvent::End { .. } => vec![],
        };
        out.extend(pts.into_iter().map(|p| Point::new(p.x, p.y)));
    }
    out
}

/// The ink box of a draw: each path's points, grown by half its stroke where stroked (exact
/// for straight edges with round joins and for rounded rectangles, the cases the tests read).
fn ink(ops: &[Op]) -> Rectangle {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for op in ops {
        let (path, grow) = match op {
            Op::Fill { path, .. } => (path, 0.0),
            Op::Stroke { path, width, .. } => (path, width / 2.0),
        };
        for p in points(path) {
            (x0, y0) = (x0.min(p.x - grow), y0.min(p.y - grow));
            (x1, y1) = (x1.max(p.x + grow), y1.max(p.y + grow));
        }
    }
    Rectangle::new(Point::new(x0, y0), Size::new(x1 - x0, y1 - y0))
}

fn stroke_widths(ops: &[Op]) -> Vec<f32> {
    ops.iter()
        .filter_map(|op| match op {
            Op::Stroke { width, .. } => Some(*width),
            Op::Fill { .. } => None,
        })
        .collect()
}

/// The glyph rule: uniform fit, centring offset, the three stroke rules, no
/// rounding, and a knock-out part's ground ring under its own paint.
#[test]
fn the_glyph_rule() {
    // A 16-unit glyph at 16 / 14 / 13 / 12 px: scale 1 / 0.875 / 0.8125 / 0.75, offset 0,
    // stroke 2.2 / 1.925 / 1.7875 / 1.65.
    for (px, scale, stroke) in [
        (16.0, 1.0, 2.2),
        (14.0, 0.875, 1.925),
        (13.0, 0.8125, 1.7875),
        (12.0, 0.75, 1.65),
    ] {
        let size = Size::new(px, px);
        let f = glyphs::fit(&CHEVRON_LEFT, size);
        close(f.scale, scale, &format!("scale at {px} px"));
        close(f.offset.x, 0.0, &format!("offset x at {px} px"));
        close(f.offset.y, 0.0, &format!("offset y at {px} px"));
        let widths = stroke_widths(&ops(&CHEVRON_LEFT, Point::ORIGIN, size, SW_GLYPH));
        assert_eq!(widths.len(), 1);
        close(widths[0], stroke, &format!("--sw-glyph at {px} px"));
        // The chevron's own points scale with the box: (5.5, 8) lands at 5.5 s, 8 s.
        let tip = ink(&ops(
            &CHEVRON_LEFT,
            Point::ORIGIN,
            size,
            StrokeRule::Own(0.0),
        ));
        close(tip.x, 5.5 * scale, &format!("the tip at {px} px"));
        close(tip.y, 3.5 * scale, &format!("the top end at {px} px"));
    }

    // An own-box glyph keeps 2.2 px at any box.
    for size in [
        Size::new(10.0, 8.0),
        Size::new(20.0, 16.0),
        Size::new(5.0, 4.0),
    ] {
        let widths = stroke_widths(&ops(&COPY_ARROW, Point::ORIGIN, size, SW_OWN));
        assert!(!widths.is_empty());
        widths
            .iter()
            .for_each(|&w| close(w, 2.2, &format!("--sw-glyph-own at {size:?}")));
    }

    // The tag rule: 1.44 px at 9 px (a 10-unit box), 1.28 px for the phase box at 10 × 8.
    let at_9 = ops(&AUTO_GAIN, Point::ORIGIN, Size::new(9.0, 9.0), SW_TAG);
    close(
        glyphs::fit(&AUTO_GAIN, Size::new(9.0, 9.0)).scale,
        0.9,
        "tag scale",
    );
    stroke_widths(&at_9)
        .iter()
        .for_each(|&w| close(w, 1.44, "--sw-tag-mark at 9 px"));
    let phase = ops(&PHASE, Point::ORIGIN, Size::new(10.0, 8.0), SW_TAG);
    stroke_widths(&phase)
        .iter()
        .for_each(|&w| close(w, 1.28, "--sw-tag-mark on the phase box"));

    // The fit is uniform: PHASE drawn into 10 × 8 covers x 0.2 … 9.8 × y 0 … 8 (0.8 both ways).
    let f = glyphs::fit(&PHASE, Size::new(10.0, 8.0));
    close(f.scale, 0.8, "the phase box's scale");
    let placed = glyphs::placed_box(&PHASE, Point::ORIGIN, Size::new(10.0, 8.0));
    close_rect(placed, 0.2, 0.0, 9.8, 8.0, "PHASE in 10 × 8");
    // Its path spans x 1 … 11 and y ≈ 1.85 … 8.15 units: x 0.2 + 0.8 … 0.2 + 8.8 drawn.
    let line = ink(&ops(
        &PHASE,
        Point::ORIGIN,
        Size::new(10.0, 8.0),
        StrokeRule::Own(0.0),
    ));
    close(line.x, 1.0, "the wave's start");
    close(line.x + line.width, 9.0, "the wave's end");
    // A 20 × 12 box into 14 × 9: scale 0.7, covers x 0 … 14 × y 0.3 … 8.7.
    static SHAPE_SMALL: Glyph = Glyph::new(
        20.0,
        12.0,
        &[Part {
            shape: Shape::Rect {
                x: 0.0,
                y: 0.0,
                w: 20.0,
                h: 12.0,
                rx: 0.0,
            },
            paint: Paint::Fill,
        }],
    );
    close(
        glyphs::fit(&SHAPE_SMALL, Size::new(14.0, 9.0)).scale,
        0.7,
        "20 × 12 → 14 × 9",
    );
    let placed = glyphs::placed_box(&SHAPE_SMALL, Point::ORIGIN, Size::new(14.0, 9.0));
    close_rect(placed, 0.0, 0.3, 14.0, 8.7, "20 × 12 in 14 × 9");
    let drawn = ink(&ops(
        &SHAPE_SMALL,
        Point::ORIGIN,
        Size::new(14.0, 9.0),
        SW_GLYPH,
    ));
    close_rect(drawn, 0.0, 0.3, 14.0, 8.7, "its drawn fill");

    // The top-left goes where the host says, half pixels kept (no rounding).
    let placed = glyphs::placed_box(&PHASE, Point::new(128.5, 4.5), Size::new(10.0, 8.0));
    close_rect(
        placed,
        128.7,
        4.5,
        138.3,
        12.5,
        "PHASE at a half-pixel origin",
    );

    // A knock-out part: the ground-coloured ring first (its width scaled with the box), then the
    // part's own fill in the glyph's colour.
    static KNOCK: Glyph = Glyph::new(
        30.0,
        26.0,
        &[Part {
            shape: Shape::Rect {
                x: 13.0,
                y: 9.0,
                w: 15.0,
                h: 15.0,
                rx: 5.0,
            },
            paint: Paint::KnockOut(2.5),
        }],
    );
    for (size, ring) in [(Size::new(30.0, 26.0), 2.5), (Size::new(15.0, 13.0), 1.25)] {
        let drawn = ops(&KNOCK, Point::ORIGIN, size, SW_GLYPH);
        assert_eq!(drawn.len(), 2, "a knock-out part paints twice");
        match &drawn[0] {
            Op::Stroke { width, colour, .. } => {
                close(*width, ring, "the knock-out ring");
                assert_eq!(*colour, GROUND, "the ring is the ground's colour");
            }
            Op::Fill { .. } => panic!("the ring comes first"),
        }
        match &drawn[1] {
            Op::Fill { colour, .. } => assert_eq!(*colour, INK, "then the part's own fill"),
            Op::Stroke { .. } => panic!("the part's own paint is a fill"),
        }
    }

    // Filled and stroked: the fill, then the stroke, both in the glyph's colour; filled parts
    // take no stroke; one colour throughout.
    let wedge = ops(&WEDGE_LEFT, Point::ORIGIN, Size::new(16.0, 16.0), SW_GLYPH);
    assert!(matches!(
        wedge.as_slice(),
        [Op::Fill { .. }, Op::Stroke { .. }]
    ));
    let grip = ops(&GRIP, Point::ORIGIN, Size::new(16.0, 16.0), SW_GLYPH);
    assert!(grip.iter().all(|op| matches!(op, Op::Fill { .. })));
    for op in wedge.iter().chain(&grip) {
        let colour = match op {
            Op::Fill { colour, .. } | Op::Stroke { colour, .. } => *colour,
        };
        assert_eq!(colour, INK, "one flat colour");
    }
}

/// The bar's glyph strokes: `--sw-glyph` 2.2 per 16 units, `--sw-glyph-own` 2.2 px,
/// `--sw-tag-mark` 1.6 per 10 units → the module's constants.
#[test]
fn the_bars_glyph_strokes() {
    close(glyphs::GLYPH_STROKE, 2.2, "--sw-glyph");
    close(glyphs::GLYPH_UNITS, 16.0, "--sw-glyph's box");
    close(glyphs::OWN_STROKE, 2.2, "--sw-glyph-own");
    close(glyphs::TAG_MARK_STROKE, 1.6, "--sw-tag-mark");
    close(glyphs::TAG_MARK_UNITS, 10.0, "--sw-tag-mark's box");
    assert_eq!(
        StrokeRule::PerUnits(glyphs::GLYPH_STROKE, glyphs::GLYPH_UNITS),
        SW_GLYPH
    );
    assert_eq!(StrokeRule::Own(glyphs::OWN_STROKE), SW_OWN);
    assert_eq!(
        StrokeRule::PerUnits(glyphs::TAG_MARK_STROKE, glyphs::TAG_MARK_UNITS),
        SW_TAG
    );
}

/// One glyph clause: its box, parts (shape, paint) as the clause writes them, the size and
/// stroke it is drawn at, and the ink box 4f states at that size (x0, y0, x1, y1 from `origin`).
struct Clause<'a> {
    id: &'static str,
    glyph: &'static Glyph,
    box_w: f32,
    box_h: f32,
    parts: &'a [Part],
    origin: Point,
    drawn: Size,
    rule: StrokeRule,
    ink: Option<(f32, f32, f32, f32)>,
}

const fn path(data: &'static str, paint: Paint) -> Part {
    Part {
        shape: Shape::Path(data),
        paint,
    }
}

const fn circle(cx: f32, cy: f32, r: f32) -> Part {
    Part {
        shape: Shape::Circle { cx, cy, r },
        paint: Paint::Fill,
    }
}

const fn rect(x: f32, y: f32, w: f32, h: f32, rx: f32) -> Part {
    Part {
        shape: Shape::Rect { x, y, w, h, rx },
        paint: Paint::Fill,
    }
}

/// The shared check: box and parts equal the clause's; every part parses and is painted once
/// (twice when filled and stroked); strokes by the clause's rule; the stated ink box holds.
fn check(c: Clause<'_>) {
    close(c.glyph.box_w, c.box_w, &format!("{}: box width", c.id));
    close(c.glyph.box_h, c.box_h, &format!("{}: box height", c.id));
    assert_eq!(c.glyph.paths, c.parts, "{}: parts", c.id);
    let drawn = ops(c.glyph, c.origin, c.drawn, c.rule);
    let expected: usize = c
        .parts
        .iter()
        .map(|p| match p.paint {
            Paint::Stroke | Paint::Fill => 1,
            Paint::FillAndStroke | Paint::KnockOut(_) => 2,
        })
        .sum();
    assert_eq!(drawn.len(), expected, "{}: paint operations", c.id);
    for op in &drawn {
        let path = match op {
            Op::Fill { path, .. } | Op::Stroke { path, .. } => path,
        };
        assert!(points(path).len() >= 2, "{}: a part parsed empty", c.id);
    }
    let width = c.rule.width(glyphs::fit(c.glyph, c.drawn).scale);
    stroke_widths(&drawn)
        .iter()
        .for_each(|&w| close(w, width, &format!("{}: stroke", c.id)));
    if let Some((x0, y0, x1, y1)) = c.ink {
        let o = c.origin;
        close_rect(
            ink(&drawn),
            o.x + x0,
            o.y + y0,
            o.x + x1,
            o.y + y1,
            &format!("{}: ink", c.id),
        );
    }
}

const AT_16: Size = Size::new(16.0, 16.0);
const TAG: Size = Size::new(9.0, 9.0);

/// Chevron left, drawn 16 px for undo. Undo's ink begins 8.4 px right of
/// its block's x 128 — the 16 box centred in the 24 block at x 132, its ink from 4.4 (5.5 − 1.1).
#[test]
fn chevron_left() {
    check(Clause {
        id: "chevron left",
        glyph: &CHEVRON_LEFT,
        box_w: 16.0,
        box_h: 16.0,
        parts: &[path("M10 3.5 L5.5 8 L10 12.5", Paint::Stroke)],
        origin: Point::new(128.0 + (24.0 - 16.0) / 2.0, 0.0),
        drawn: AT_16,
        rule: SW_GLYPH,
        ink: Some((4.4, 2.4, 11.1, 13.6)),
    });
    let at = ops(&CHEVRON_LEFT, Point::new(132.0, 0.0), AT_16, SW_GLYPH);
    close(ink(&at).x, 128.0 + 8.4, "undo's ink from x 128 + 8.4");
}

/// Chevron right, drawn 16 px for redo.
#[test]
fn chevron_right() {
    check(Clause {
        id: "chevron right",
        glyph: &CHEVRON_RIGHT,
        box_w: 16.0,
        box_h: 16.0,
        parts: &[path("M6 3.5 L10.5 8 L6 12.5", Paint::Stroke)],
        origin: Point::ORIGIN,
        drawn: AT_16,
        rule: SW_GLYPH,
        ink: Some((4.9, 2.4, 11.6, 13.6)),
    });
}

/// Wedge left, filled and stroked: the ink 5.4 × 7.8 at 16 px (the triangle
/// x 6.1 … 9.3 × y 5.2 … 10.8 grown by 1.1).
#[test]
fn wedge_left() {
    check(Clause {
        id: "wedge left",
        glyph: &WEDGE_LEFT,
        box_w: 16.0,
        box_h: 16.0,
        parts: &[path("M9.3 5.2 L6.1 8 L9.3 10.8 Z", Paint::FillAndStroke)],
        origin: Point::ORIGIN,
        drawn: AT_16,
        rule: SW_GLYPH,
        ink: Some((5.0, 4.1, 10.4, 11.9)),
    });
    let box_ = ink(&ops(&WEDGE_LEFT, Point::ORIGIN, AT_16, SW_GLYPH));
    close(box_.width, 5.4, "ink width");
    close(box_.height, 7.8, "ink height");
}

/// Wedge right, as wedge left: ink 5.4 × 7.8 at 16 px.
#[test]
fn wedge_right() {
    check(Clause {
        id: "wedge right",
        glyph: &WEDGE_RIGHT,
        box_w: 16.0,
        box_h: 16.0,
        parts: &[path("M6.7 5.2 L9.9 8 L6.7 10.8 Z", Paint::FillAndStroke)],
        origin: Point::ORIGIN,
        drawn: AT_16,
        rule: SW_GLYPH,
        ink: Some((5.6, 4.1, 11.0, 11.9)),
    });
    let box_ = ink(&ops(&WEDGE_RIGHT, Point::ORIGIN, AT_16, SW_GLYPH));
    close(box_.width, 5.4, "ink width");
    close(box_.height, 7.8, "ink height");
}

/// Bypass: the arc and its arrowhead stroked, the dot r 1.9 filled.
#[test]
fn bypass_glyph() {
    check(Clause {
        id: "bypass glyph",
        glyph: &BYPASS,
        box_w: 16.0,
        box_h: 16.0,
        parts: &[
            path("M2.6 11 C3.6 4.2 11.6 3.6 13.2 9.6", Paint::Stroke),
            path("M10.4 9.2 L13.3 10.2 L14.6 7.4", Paint::Stroke),
            circle(8.0, 12.4, 1.9),
        ],
        origin: Point::ORIGIN,
        drawn: AT_16,
        rule: SW_GLYPH,
        ink: None,
    });
    // The arc is one cubic from (2.6, 11) to (13.2, 9.6) through the clause's controls.
    let drawn = ops(&BYPASS, Point::ORIGIN, AT_16, SW_GLYPH);
    let Op::Stroke { path: arc, .. } = &drawn[0] else {
        panic!("the arc is stroked")
    };
    let pts = points(arc);
    let want = [(2.6, 11.0), (3.6, 4.2), (11.6, 3.6), (13.2, 9.6)];
    assert_eq!(pts.len(), want.len(), "one cubic");
    for (p, (x, y)) in pts.iter().zip(want) {
        close(p.x, x, "the arc's x");
        close(p.y, y, "the arc's y");
    }
}

/// Grip: three dots r 1.7 at (13, 5), (13, 10), (8, 10), filled; 16 px.
#[test]
fn grip_glyph() {
    check(Clause {
        id: "grip glyph",
        glyph: &GRIP,
        box_w: 16.0,
        box_h: 16.0,
        parts: &[
            circle(13.0, 5.0, 1.7),
            circle(13.0, 10.0, 1.7),
            circle(8.0, 10.0, 1.7),
        ],
        origin: Point::ORIGIN,
        drawn: AT_16,
        rule: SW_GLYPH,
        ink: None,
    });
}

/// Analyzer: three filled bars, box 16 × 14.8571 at 0.875 px a unit (14 × 13);
/// Its rows 2.625 … 11.375 in the 14 × 13 box (before the host's 0.5 px centring).
#[test]
fn analyzer_glyph() {
    check(Clause {
        id: "analyzer glyph",
        glyph: &ANALYZER,
        box_w: 16.0,
        box_h: 14.8571,
        parts: &[
            rect(2.0, 7.0, 3.0, 6.0, 1.5),
            rect(6.5, 3.0, 3.0, 10.0, 1.5),
            rect(11.0, 5.5, 3.0, 7.5, 1.5),
        ],
        origin: Point::new(868.0, 6.0),
        drawn: Size::new(14.0, 13.0),
        rule: SW_GLYPH,
        ink: Some((1.75, 2.625, 12.25, 11.375)),
    });
    close(
        glyphs::fit(&ANALYZER, Size::new(14.0, 13.0)).scale,
        0.875,
        "0.875 px a unit",
    );
}

/// Metering mark: two filled bars, 10 × 10 at 9 px (0.9 px a unit).
#[test]
fn metering_mark() {
    check(Clause {
        id: "metering glyph",
        glyph: &METERING,
        box_w: 10.0,
        box_h: 10.0,
        parts: &[rect(1.5, 3.0, 2.6, 6.0, 1.2), rect(5.9, 1.0, 2.6, 8.0, 1.2)],
        origin: Point::ORIGIN,
        drawn: TAG,
        rule: SW_TAG,
        ink: Some((1.35, 0.9, 7.65, 8.1)),
    });
}

/// Auto Gain mark: the arc (r 3.4, large, clockwise) and its arrowhead, stroked by
/// `--sw-tag-mark` (1.44 px at 9 px). The arc's centre is the one of the two r 3.4 circles
/// through its ends that keeps the long way inside the box: (4.9403, 5.0784) units.
#[test]
fn auto_gain_mark() {
    check(Clause {
        id: "auto gain glyph",
        glyph: &AUTO_GAIN,
        box_w: 10.0,
        box_h: 10.0,
        parts: &[
            path("M8.3 5.6 A3.4 3.4 0 1 1 6.9 2.3", Paint::Stroke),
            path("M5.3 1.2 L7.3 2.4 L6.3 4.4", Paint::Stroke),
        ],
        origin: Point::ORIGIN,
        drawn: TAG,
        rule: SW_TAG,
        ink: None,
    });
    let drawn = ops(&AUTO_GAIN, Point::ORIGIN, Size::new(10.0, 10.0), SW_TAG);
    let Op::Stroke { path: arc, .. } = &drawn[0] else {
        panic!("the arc is stroked")
    };
    let pts = points(arc);
    // Begin, then cubics (ctrl1, ctrl2, to): every 3rd point after the first is on the circle.
    let ends: Vec<Point> = std::iter::once(pts[0])
        .chain(pts[1..].chunks(3).map(|c| c[2]))
        .collect();
    assert!(
        ends.len() >= 4,
        "a large arc: three quarter-turn pieces or more"
    );
    close(ends[0].x, 8.3, "the arc's start x");
    close(ends[0].y, 5.6, "the arc's start y");
    close(ends[ends.len() - 1].x, 6.9, "the arc's end x");
    close(ends[ends.len() - 1].y, 2.3, "the arc's end y");
    let centre = Point::new(4.940_251, 5.078_378);
    for p in &ends {
        assert!(
            (p.distance(centre) - 3.4).abs() < 1e-3,
            "on the r 3.4 circle: {p:?}"
        );
    }
}

/// Phase-invert mark: one wave period, 12 × 10 drawn 10 × 8 (0.8, x offset 0.2),
/// stroked by `--sw-tag-mark` (1.28 px).
#[test]
fn phase_mark_glyph() {
    check(Clause {
        id: "phase glyph",
        glyph: &PHASE,
        box_w: 12.0,
        box_h: 10.0,
        parts: &[path(
            "M1 5 C2.5 0.8 4.5 0.8 6 5 C7.5 9.2 9.5 9.2 11 5",
            Paint::Stroke,
        )],
        origin: Point::ORIGIN,
        drawn: Size::new(10.0, 8.0),
        rule: SW_TAG,
        ink: None,
    });
}

/// Freeze mark: two full filled bars, 10 × 10 at 9 px.
#[test]
fn freeze_mark() {
    check(Clause {
        id: "freeze glyph",
        glyph: &FREEZE,
        box_w: 10.0,
        box_h: 10.0,
        parts: &[rect(1.5, 1.0, 2.6, 8.0, 1.2), rect(5.9, 1.0, 2.6, 8.0, 1.2)],
        origin: Point::ORIGIN,
        drawn: TAG,
        rule: SW_TAG,
        ink: Some((1.35, 0.9, 7.65, 8.1)),
    });
}

/// Slot-copy arrow: 10 × 8, stroked 2.2 px at 1 : 1 (`--sw-glyph-own`).
#[test]
fn copy_arrow() {
    check(Clause {
        id: "copy arrow",
        glyph: &COPY_ARROW,
        box_w: 10.0,
        box_h: 8.0,
        parts: &[path("M1 4 L8.6 4 M5.8 1.2 L8.6 4 L5.8 6.8", Paint::Stroke)],
        origin: Point::ORIGIN,
        drawn: Size::new(10.0, 8.0),
        rule: SW_OWN,
        ink: Some((-0.1, 0.1, 9.7, 7.9)),
    });
}

/// Part b1 — the item rule, the ground, the dim block, `?` open, the wordmark (the slice's
/// revision 3, "Part b1"). Every pixel is read on the product (`SauceApp::new`, the scenes'
/// layout), in both palettes, at the probe pixel O of each block (revision 3, audit R8) unless the
/// test names another probe's derivation. Expected values are the clauses' numbers and colours,
/// written out here.
mod part_b1 {
    use std::sync::Arc;
    use std::time::Instant;

    use iced::advanced::clipboard;
    use iced::advanced::renderer::{Headless, Style};
    use iced::theme::Base;
    use iced::{Color, Event, Pixels, Point, Rectangle, Renderer, Size, Theme, mouse, window};
    use iced_test::runtime::UserInterface;
    use iced_test::runtime::user_interface::Cache;

    use crate::app::{Message, SauceApp};
    use crate::backend::{EqSnapshot, MockBackend};
    use crate::bar::draw::{
        BLOCK_RADIUS, TEXT_FACE, TEXT_PX, WORDMARK_BLOCK, WORDMARK_INSET, WORDMARK_PX,
        WORDMARK_TEXT, WORDMARK_TRACKING, advance,
    };
    use crate::bar::layout::{BLOCK_ROWS, Content, HELP, Icon, Item, Tone};
    use crate::bar::{BarState, Output};
    use crate::menus::context::{Laid, Place};
    use crate::menus::help;
    use crate::regions::Regions;
    use crate::scenes;
    use crate::theme::ds2_tests::contrast;
    use crate::theme::{self, Mode, Palette};

    /// The reference window, 1187 × 712: the clauses' numbers are written at it.
    const REF: Size = Size::new(1187.0, 712.0);
    const MODES: [Mode; 2] = [Mode::Dark, Mode::Light];

    /// `#RRGGBB` as a colour (the clauses' tables).
    fn hex(v: u32) -> Color {
        let c = |s: u32| ((v >> s) & 0xFF) as u8;
        Color::from_rgb8(c(16), c(8), c(0))
    }

    /// `mode`'s palette.
    fn pal(mode: Mode) -> Palette {
        theme::in_mode(mode, || *theme::palette())
    }

    /// `top` at opacity `a` over the opaque `under`.
    fn over(top: Color, a: f32, under: Color) -> Color {
        let m = |t: f32, u: f32| t * a + u * (1.0 - a);
        Color::from_rgb(m(top.r, under.r), m(top.g, under.g), m(top.b, under.b))
    }

    fn levels(c: Color) -> [i32; 3] {
        [c.r, c.g, c.b].map(|v| (v * 255.0).round() as i32)
    }

    fn luma(c: [i32; 3]) -> f32 {
        0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32
    }

    /// The product app drawn headless (tiny-skia, as shipped) at a scale, its widget cache kept
    /// from frame to frame as the shell keeps it — so the frame after a change is the one the
    /// bar's canvas cache gives.
    struct Shell {
        app: SauceApp,
        mode: Mode,
        renderer: Renderer,
        cache: Cache,
        cursor: mouse::Cursor,
        scale: f32,
        /// The instant each frame is drawn at: fixed unless a test moves it (a review
        /// condition: a harness line, so no highlight moves between frames).
        clock: Instant,
    }

    /// One drawn frame: physical pixels, `scale` per logical px.
    struct Shot {
        width: u32,
        rgba: Vec<u8>,
    }

    impl Shot {
        fn at(&self, x: u32, y: u32) -> [i32; 3] {
            let i = ((y * self.width + x) * 4) as usize;
            [0, 1, 2].map(|k| i32::from(self.rgba[i + k]))
        }
    }

    impl Shell {
        fn new(mut app: SauceApp, mode: Mode, scale: f32) -> Self {
            theme::load_fonts();
            // Told the window it is built at, as the editor tells it (`Scene::app`).
            app.update(crate::app::Message::Resized(REF));
            let renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
                theme::FONT,
                Pixels(16.0),
                Some("tiny-skia"),
            ))
            .expect("headless tiny-skia renderer");
            Shell {
                // Told its scale as the plug-in editor tells it.
                app: app.with_mode(mode).with_scale(scale),
                mode,
                renderer,
                cache: Cache::default(),
                cursor: mouse::Cursor::Unavailable,
                scale,
                clock: crate::bar::highlight::fixed_instant(),
            }
        }

        /// The product app, fresh.
        fn product(mode: Mode, scale: f32) -> Self {
            let app = SauceApp::new(Arc::new(MockBackend::new(EqSnapshot::default())));
            Self::new(app, mode, scale)
        }

        fn send(&mut self, event: Event) {
            if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
                self.cursor = mouse::Cursor::Available(position);
            }
            let cache = std::mem::take(&mut self.cache);
            let messages = theme::in_mode(self.mode, || {
                let mut ui = UserInterface::build(self.app.view(), REF, cache, &mut self.renderer);
                let mut messages = Vec::new();
                let r = &mut self.renderer;
                let _ = ui.update(
                    &[event],
                    self.cursor,
                    r,
                    &mut clipboard::Null,
                    &mut messages,
                );
                self.cache = ui.into_cache();
                messages
            });
            for message in messages {
                self.app.update(message);
            }
        }

        fn move_to(&mut self, p: Point) {
            self.send(Event::Mouse(mouse::Event::CursorMoved { position: p }));
        }

        fn press(&mut self) {
            self.send(Event::Mouse(mouse::Event::ButtonPressed(
                mouse::Button::Left,
            )));
        }

        fn release(&mut self) {
            self.send(Event::Mouse(mouse::Event::ButtonReleased(
                mouse::Button::Left,
            )));
        }

        fn key(&mut self, named: iced::keyboard::key::Named) {
            use iced::keyboard::{self, key};
            let k = keyboard::Key::Named(named);
            self.send(Event::Keyboard(keyboard::Event::KeyPressed {
                key: k.clone(),
                modified_key: k,
                physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
                location: keyboard::Location::Standard,
                modifiers: keyboard::Modifiers::empty(),
                text: None,
                repeat: false,
            }));
        }

        /// The shell's draw: one redraw pass on the live interface, draw, screenshot.
        fn frame(&mut self) -> Shot {
            let cache = std::mem::take(&mut self.cache);
            let (scale, cursor) = (self.scale, self.cursor);
            let width = (REF.width * scale).round() as u32;
            let height = (REF.height * scale).round() as u32;
            let rgba = theme::in_mode(self.mode, || {
                let mut ui = UserInterface::build(self.app.view(), REF, cache, &mut self.renderer);
                let redraw = [Event::Window(window::Event::RedrawRequested(self.clock))];
                let mut messages = Vec::new();
                let r = &mut self.renderer;
                let _ = ui.update(&redraw, cursor, r, &mut clipboard::Null, &mut messages);
                let theme = Theme::Dark;
                let base = theme.base();
                let style = Style {
                    text_color: base.text_color,
                };
                ui.draw(&mut self.renderer, &theme, &style, cursor);
                let size = Size::new(width, height);
                let rgba = self.renderer.screenshot(size, scale, base.background_color);
                self.cache = ui.into_cache();
                rgba
            });
            assert_eq!(rgba.len(), (width * height * 4) as usize);
            Shot { width, rgba }
        }
    }

    /// The product's bar items (table B1).
    fn items() -> &'static [Item] {
        Regions::PRODUCT.bar.items
    }

    /// The first product item showing `content`.
    fn item(content: Content) -> &'static Item {
        items()
            .iter()
            .find(|i| i.content == content)
            .expect("an item")
    }

    /// The items that draw a block (every one but the mark and the grip), each block
    /// once (the two readouts share theirs).
    fn blocked() -> Vec<&'static Item> {
        let mut out: Vec<&'static Item> = Vec::new();
        for it in items() {
            let none = matches!(it.content, Content::Logo | Content::Icon(Icon::Resize));
            if !none && out.last().is_none_or(|l| l.block != it.block) {
                out.push(it);
            }
        }
        out
    }

    /// The probe pixel O of `r` at `scale` (revision 3, audit R8): the pixel holding
    /// (r.x + r.w / 2, r.y + 1.5) — (⌊r.x + r.w / 2⌋, r.y + 1) at scale 1, (⌊2 r.x + r.w⌋,
    /// 2 r.y + 3) at scale 2.
    fn probe_o(r: Rectangle, scale: f32) -> (u32, u32) {
        let x = (scale * (r.x + r.width / 2.0)).floor();
        let y = (scale * (r.y + 1.5)).floor();
        (x as u32, y as u32)
    }

    fn assert_near(got: [i32; 3], want: Color, tol: i32, what: &str) {
        let w = levels(want);
        let ok = got.iter().zip(w).all(|(g, w)| (g - w).abs() <= tol);
        assert!(ok, "{what}: {got:?}, want {w:?} ± {tol}");
    }

    /// The tone `app` draws `it` in.
    fn tone_of(app: &SauceApp, it: &Item) -> Tone {
        let state: BarState = app.bar_state();
        it.tone.tone(&state, &Output::default())
    }

    /// Rows 0 – 2 are the ground at every column; rows 22 – 24 at every column but the
    /// `EQ` block's (its rows 3 … 23 reach row 22); row 25 is the plot's.
    #[test]
    fn the_bars_ground() {
        for mode in MODES {
            let p = pal(mode);
            let f = Shell::product(mode, 1.0).frame();
            let eq = 54..=87;
            for x in 0..1187 {
                for y in [0, 1, 2, 22, 23, 24] {
                    if y == 22 && eq.contains(&x) {
                        continue;
                    }
                    let what = format!("{mode:?} ground at ({x}, {y})");
                    assert_near(f.at(x, y), p.bar_bg, 0, &what);
                }
            }
            let plot = (0..1187)
                .filter(|&x| f.at(x, 25) != levels(p.bar_bg))
                .count();
            assert!(
                plot > 1000,
                "{mode:?}: row 25 is the plot's ({plot} columns)"
            );
        }
    }

    /// The rows of an `A`'s ink with coverage ≥ 50 % (the slice's caps rule):
    /// the live `A` of the A/B item, in `bar_chip_on_text` on its `bar_chip_on` segment (part
    /// c1: the letter centred on the segment, found through the layout), its columns its
    /// advance box; the centre of those rows' edges, physical px.
    fn caps_centre(f: &Shot, scale: f32, p: &Palette) -> f32 {
        let ab = item(Content::AB);
        let block = ab.block_rect(REF);
        let segment = crate::bar::layout::ab_segments(block)[0];
        let half = advance("A", TEXT_FACE, TEXT_PX) / 2.0;
        let (left, right) = (segment.center_x() - half, segment.center_x() + half);
        let (chip, ink) = (
            luma(levels(p.bar_chip_on)),
            luma(levels(p.bar_chip_on_text)),
        );
        let cols = (scale * left).floor() as u32..(scale * right).ceil() as u32;
        let rows = (scale * segment.y) as u32..(scale * (segment.y + segment.height)) as u32;
        let inked: Vec<u32> = rows
            .filter(|&y| {
                cols.clone()
                    .any(|x| (luma(f.at(x, y)) - chip) / (ink - chip) >= 0.5)
            })
            .collect();
        let (first, last) = (inked[0], inked[inked.len() - 1]);
        assert_eq!(inked.len() as u32, last - first + 1, "one run of rows");
        (first + last + 1) as f32 / 2.0
    }

    /// Each block's O is `bar_chip` (lit items; the dim ones have their own test), each
    /// rounded corner's outermost pixel the ground, and a text's caps centred on row 12.5
    /// ([12.25, 12.75] at scale 1, [24.5, 25.5] at scale 2).
    #[test]
    fn an_item_at_rest() {
        for mode in MODES {
            let p = pal(mode);
            // Undo lit (created) and redo lit (undone): every block lit in one of the two.
            for scene in [scenes::bar_undo(false), scenes::bar_undo(true)] {
                let app = scene.app();
                let lit: Vec<&Item> = blocked()
                    .into_iter()
                    .filter(|it| tone_of(&app, it) != Tone::Disabled)
                    .collect();
                let f = Shell::new(app, mode, 1.0).frame();
                for it in lit {
                    let (x, y) = probe_o(it.block_rect(REF), 1.0);
                    let what = format!("{mode:?} {:?} O", it.content);
                    assert_near(f.at(x, y), p.bar_chip, 1, &what);
                }
                for it in blocked() {
                    let b = it.block_rect(REF);
                    let (x0, y0) = (b.x as u32, b.y as u32);
                    let (x1, y1) = ((b.x + b.width) as u32 - 1, (b.y + b.height) as u32 - 1);
                    for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
                        let what = format!("{mode:?} {:?} corner ({x}, {y})", it.content);
                        assert_near(f.at(x, y), p.bar_bg, 1, &what);
                    }
                }
            }
            // The slice asks [12.25, 12.75] at scale 1. The renderer puts a glyph's baseline on a
            // whole physical pixel and the A's half-covered rows are 8 at scale 1, so their
            // centre lies on a row line: 12.0 or 13.0 whatever the cap row (measured over 8 …
            // 10.5 in eighths) — the nearest to 12.5 any cap row gives (reported: the spec's
            // bound is out of reach; text_cap_top 9.0 gives 13.0 and 25.5).
            let centres = [1.0, 2.0].map(|scale| {
                let f = Shell::product(mode, scale).frame();
                caps_centre(&f, scale, &p)
            });
            let ok = (12.0..=13.0).contains(&centres[0]) && (24.5..=25.5).contains(&centres[1]);
            assert!(
                ok,
                "{mode:?}: the A's caps centred on {centres:?} at scales 1 and 2, want \
                 12.5 ± 0.5 and [24.5, 25.5]"
            );
        }
    }

    /// A fresh instance's undo, redo and Copy are dim — each O `bar_chip` at 0.38 over
    /// `bar_bg` (± 1 level) — and undo's glyph inks a pixel in `ink_3` at full strength.
    #[test]
    fn dim_the_faint_block() {
        for mode in MODES {
            let p = pal(mode);
            let faint = over(p.bar_chip, 0.38, p.bar_bg);
            let mut shell = Shell::product(mode, 1.0);
            let f = shell.frame();
            let dim = [
                Content::Icon(Icon::Undo),
                Content::Icon(Icon::Redo),
                Content::Text("Copy"),
            ];
            for content in dim {
                let it = item(content);
                assert_eq!(tone_of(&shell.app, it), Tone::Disabled, "{content:?} dim");
                let (x, y) = probe_o(it.block_rect(REF), 1.0);
                assert_near(f.at(x, y), faint, 1, &format!("{mode:?} {content:?} O"));
            }
            let undo = item(Content::Icon(Icon::Undo)).rect(REF);
            let ink3 = levels(p.ink_3);
            let xs = undo.x as u32..(undo.x + undo.width) as u32;
            let ys = undo.y as u32..(undo.y + undo.height) as u32;
            let full = xs
                .flat_map(|x| ys.clone().map(move |y| (x, y)))
                .filter(|&(x, y)| f.at(x, y).iter().zip(ink3).all(|(g, w)| (g - w).abs() <= 1))
                .count();
            assert!(full >= 1, "{mode:?}: undo's glyph in ink_3 ({full} px)");
        }
    }

    /// The `?` case, through the product app: a press on `?` opens the menu, and the `?`
    /// block's O (1170, 4 at 1187: above the `?` ink) and the corner probe (help_rect.x + 7,
    /// help_rect.y + 2: the press rect is the block) = (1164, 5) are `bar_item_open_fill` from the press's frame, the menu
    /// open with the pointer on a row; Escape closes it and both are `bar_chip` in the next frame.
    #[test]
    fn bar_item_open() {
        for mode in MODES {
            let p = pal(mode);
            let mut shell = Shell::product(mode, 1.0);
            let regions = shell.app.regions();
            let help = crate::bar::layout::help_rect(regions, REF);
            let o = probe_o(item(HELP).block_rect(REF), 1.0);
            let corner = ((help.x + 7.0) as u32, (help.y + 2.0) as u32);
            assert_eq!((o, corner), ((1170, 4), (1164, 5)), "the slice's probes");
            let rest = shell.frame();
            for (x, y) in [o, corner] {
                let what = format!("{mode:?} rest ({x}, {y})");
                assert_near(rest.at(x, y), p.bar_chip, 1, &what);
            }
            shell.move_to(Point::new(help.center_x(), help.center_y()));
            shell.press();
            assert!(shell.app.bar_state().help_open, "open on the press");
            let pressed = shell.frame();
            shell.release();
            let open = shell.app.context_menu().current().expect("open").target;
            let rows = crate::menus::context::items::rows(shell.app.state(), open);
            let laid = Laid::on(&rows, regions);
            let outer = help::place(laid.size(), regions, REF);
            let row = Place { outer, sub: None }.rows(&laid)[0];
            shell.move_to(Point::new(row.center_x(), row.center_y()));
            assert!(shell.app.bar_state().help_open, "still open, on a row");
            let open = shell.frame();
            for f in [&pressed, &open] {
                for (x, y) in [o, corner] {
                    let what = format!("{mode:?} open ({x}, {y})");
                    assert_near(f.at(x, y), p.bar_item_open_fill, 1, &what);
                }
            }
            shell.key(iced::keyboard::key::Named::Escape);
            assert!(!shell.app.bar_state().help_open, "closed by Escape");
            let closed = shell.frame();
            for (x, y) in [o, corner] {
                let what = format!("{mode:?} closed ({x}, {y})");
                assert_near(closed.at(x, y), p.bar_chip, 1, &what);
            }
        }
    }

    /// Undo lit after a change, dim in the frame after the
    /// undo, lit again in the frame after the redo (redo the other way) — each new block at its
    /// O, no frame between.
    #[test]
    fn undo_items_light_at_once() {
        for mode in MODES {
            let p = pal(mode);
            let faint = over(p.bar_chip, 0.38, p.bar_bg);
            let mut shell = Shell::new(scenes::bar_undo(false).app(), mode, 1.0);
            let undo = probe_o(item(Content::Icon(Icon::Undo)).block_rect(REF), 1.0);
            let redo = probe_o(item(Content::Icon(Icon::Redo)).block_rect(REF), 1.0);
            let steps = [
                (None, p.bar_chip, faint, "created"),
                (Some(Message::Undo), faint, p.bar_chip, "undone"),
                (Some(Message::Redo), p.bar_chip, faint, "redone"),
            ];
            for (message, u, r, what) in steps {
                if let Some(m) = message {
                    shell.app.update(m);
                }
                let f = shell.frame();
                assert_near(
                    f.at(undo.0, undo.1),
                    u,
                    1,
                    &format!("{mode:?} {what}: undo"),
                );
                assert_near(
                    f.at(redo.0, redo.1),
                    r,
                    1,
                    &format!("{mode:?} {what}: redo"),
                );
            }
            // The copy's dim / lit (lit after the first change, still lit after undoing
            // to the start) and the name's tone (`ink_2` after the first change, `ink`
            // again when undone to the start), from a fresh instance: the first frame after the
            // change and the first after the Undo, no frame between.
            let copy = probe_o(item(Content::Text("Copy")).block_rect(REF), 1.0);
            let (xs, ys) = part_c1::cells(item(Content::PresetName).block_rect(REF));
            let mut shell = Shell::product(mode, 1.0);
            type Change = fn(&mut SauceApp);
            let steps: [(Change, Color, Color, &str); 3] = [
                (|_| {}, faint, p.ink, "fresh"),
                (create_1k_mid, p.bar_chip, p.ink_2, "changed"),
                (
                    |a| a.update(Message::Undo),
                    p.bar_chip,
                    p.ink,
                    "undone to the start",
                ),
            ];
            for (change, lit, name, what) in steps {
                change(&mut shell.app);
                let f = shell.frame();
                assert_near(
                    f.at(copy.0, copy.1),
                    lit,
                    1,
                    &format!("{mode:?} {what}: Copy"),
                );
                let got = part_c1::holds(&f, xs.clone(), ys.clone(), name, 2);
                let over = part_c1::past(&f, xs.clone(), ys.clone(), p.bar_chip, name);
                assert!(got && !over, "{mode:?} {what}: the name's ink");
            }
        }
    }

    /// A Bell created at `scenes::CREATE_1K_MID` by a double-click through the app's display
    /// input, as the `bar-undo-available` scene creates it, the pointer then leaving.
    fn create_1k_mid(app: &mut SauceApp) {
        use crate::graph::interaction::{Button, InputEvent, Modifiers};
        let p = scenes::on_plot(&Regions::PRODUCT, scenes::CREATE_1K_MID);
        let pos = crate::graph::geometry::Point::new(f64::from(p.x), f64::from(p.y));
        let (button, mods) = (Button::Left, Modifiers::default());
        for clicks in [1, 2] {
            let press = InputEvent::Press {
                button,
                pos,
                mods,
                clicks,
                t_ms: 0,
            };
            for event in [press, InputEvent::Release { button, pos, mods }] {
                app.update(Message::Interaction { event, size: REF });
            }
        }
        let event = InputEvent::Leave;
        app.update(Message::Interaction { event, size: REF });
    }

    /// The box (first column, last column, first row, last row) of the pixels of `f` in
    /// `xs` × `ys` that `keep` takes.
    fn ink_box(
        f: &Shot,
        xs: std::ops::Range<u32>,
        ys: std::ops::Range<u32>,
        keep: impl Fn([i32; 3]) -> bool,
    ) -> Option<(u32, u32, u32, u32)> {
        let mut b: Option<(u32, u32, u32, u32)> = None;
        for x in xs {
            for y in ys.clone() {
                if keep(f.at(x, y)) {
                    b = Some(b.map_or((x, x, y, y), |(a, c, d, e)| {
                        (a.min(x), c.max(x), d.min(y), e.max(y))
                    }));
                }
            }
        }
        b
    }

    /// Whether `a` differs from `b` by more than `tol` levels on some channel.
    fn differs(a: [i32; 3], b: Color, tol: i32) -> bool {
        a.iter().zip(levels(b)).any(|(g, w)| (g - w).abs() > tol)
    }

    /// The mark's box 8, 3, 81, 20 on the ground with no block (its O, (48, 4), reads
    /// `bar_bg`); its ink inside x 8 … 87.31 (columns 8 … 87); nothing else in x 88 … 127 (undo at
    /// 128), nothing left of 8.
    #[test]
    fn the_product_mark() {
        let mark = item(Content::Logo);
        let want = Rectangle::new(Point::new(8.0, 3.0), Size::new(81.0, 20.0));
        assert_eq!(mark.block, want);
        for mode in MODES {
            let p = pal(mode);
            let f = Shell::product(mode, 1.0).frame();
            let (x, y) = probe_o(mark.block_rect(REF), 1.0);
            assert_eq!((x, y), (48, 4));
            assert_near(f.at(x, y), p.bar_bg, 0, &format!("{mode:?} the mark's O"));
            // The light / dark button's block (96 … 119) lies between
            // the mark and undo: the probe ends at its left edge, and its gap to undo is probed
            // on its own.
            let light_dark = item(Content::Icon(Icon::LightDark)).block_rect(REF);
            let (ld_left, ld_right) = (
                light_dark.x as u32,
                (light_dark.x + light_dark.width) as u32,
            );
            let undo = item(Content::Icon(Icon::Undo)).block_rect(REF).x as u32;
            let ink = ink_box(&f, 0..ld_left, 0..25, |c| differs(c, p.bar_bg, 0));
            let (x0, x1, ..) = ink.expect("the mark is drawn");
            assert!(
                x0 >= 8 && x1 <= 87,
                "{mode:?}: the mark's ink in 8 … 87: {ink:?}"
            );
            let gap = ink_box(&f, ld_right..undo, 0..25, |c| differs(c, p.bar_bg, 0));
            assert_eq!(gap, None, "{mode:?}: nothing between the button and undo");
        }
    }

    /// The share of the pixel column `px` (edges px … px + 1) the span `a … b` covers.
    fn cover(px: f32, a: f32, b: f32) -> f32 {
        (b.min(px + 1.0) - a.max(px)).clamp(0.0, 1.0)
    }

    /// The `EQ` block 54.88 … 87.31 × 3 … 23 in `brand`, read off the `EQ` ink (its
    /// advance box x 59.88 … 82.31 on the line box rows 5 … 21): columns 55 … 57 and 85 … 86 at
    /// full `brand` and columns 54 and 87 blended by their coverage, 12 % and 31 % (± 2 levels),
    /// on its straight sides' rows 9 … 16; rows 3 and 22 at full `brand`, rows 2 and 23 not, on
    /// its straight top's and bottom's columns 61 … 80; `EQ` in `brand_on` inside its advance box;
    /// `Sauce` in `ink` from x 8, ending before 52.
    #[test]
    fn the_wordmark() {
        let (left, right) = (54.88, 87.31);
        assert!((cover(54.0, left, right) - 0.12).abs() < 1e-4);
        assert!((cover(87.0, left, right) - 0.31).abs() < 1e-4);
        for mode in MODES {
            let p = pal(mode);
            let f = Shell::product(mode, 1.0).frame();
            for y in 9..=16 {
                for x in [55, 56, 57, 85, 86] {
                    let what = format!("{mode:?} side ({x}, {y})");
                    assert_near(f.at(x, y), p.brand, 1, &what);
                }
                for x in [54, 87] {
                    let want = over(p.brand, cover(x as f32, left, right), p.bar_bg);
                    assert_near(f.at(x, y), want, 2, &format!("{mode:?} edge ({x}, {y})"));
                }
            }
            // Rows 4 and 21 too: off the line box 5 … 21's rows 5 … 20, so the `EQ` ink is
            // looked for on those rows only, between the corners' arcs (columns 58 … 84).
            for x in 61..=80 {
                for y in [3, 4, 21, 22] {
                    assert_near(f.at(x, y), p.brand, 1, &format!("{mode:?} row ({x}, {y})"));
                }
                for y in [2, 23] {
                    assert_near(f.at(x, y), p.bar_bg, 0, &format!("{mode:?} off ({x}, {y})"));
                }
            }
            let eq = ink_box(&f, 58..85, 5..21, |c| differs(c, p.brand, 1));
            let (x0, x1, y0, y1) = eq.expect("EQ is drawn");
            assert!(
                x0 >= 59 && x1 <= 82 && y0 >= 5 && y1 <= 20,
                "{mode:?} EQ ink {eq:?}"
            );
            let on = ink_box(&f, 55..87, 3..23, |c| !differs(c, p.brand_on, 1));
            assert!(on.is_some(), "{mode:?}: EQ in brand_on");
            let sauce = ink_box(&f, 0..54, 0..25, |c| differs(c, p.bar_bg, 0));
            let (x0, x1, ..) = sauce.expect("Sauce is drawn");
            assert!(x0 >= 8 && x1 < 52, "{mode:?} Sauce ink {sauce:?}");
            let full = ink_box(&f, 8..52, 3..23, |c| !differs(c, p.ink, 1));
            assert!(full.is_some(), "{mode:?}: Sauce in ink");
        }
    }

    /// The mark 79.31 × 20 on rows 3 … 23 (whole rows 3 … 22), each word's line box on
    /// rows 5 … 21 — both words' ink inside it — on one baseline (the `S`'s and the `E`'s lowest
    /// half-covered rows within a pixel); `Sauce` tracked 0.1 px after each letter.
    #[test]
    fn the_wordmarks_row_and_tracking() {
        let b = WORDMARK_BLOCK.rect;
        let mark = item(Content::Logo).block;
        let (x0, x1) = (mark.x, mark.x + b.x + b.width);
        assert!(
            (x0 - 8.0).abs() < 1e-4 && (x1 - 87.31).abs() < 1e-4,
            "x 8 … 87.31"
        );
        assert!(
            (x1 - x0 - 79.31).abs() < 1e-4 && b.height == 20.0,
            "79.31 × 20"
        );
        assert_eq!((mark.y + b.y, mark.y + b.y + b.height), (3.0, 23.0));
        assert_eq!(WORDMARK_TRACKING, 0.1);
        let line = mark.y + b.y + WORDMARK_INSET.1;
        assert_eq!(
            (line, line + WORDMARK_PX),
            (5.0, 21.0),
            "the line box 5 … 21"
        );
        for mode in MODES {
            let p = pal(mode);
            let f = Shell::product(mode, 1.0).frame();
            let half = |c: [i32; 3], on: Color, ground: Color| {
                let (g, i) = (luma(levels(ground)), luma(levels(on)));
                (luma(c) - g) / (i - g) >= 0.5
            };
            let s = ink_box(&f, 8..19, 3..23, |c| half(c, p.ink, p.bar_bg));
            let e = ink_box(&f, 59..71, 3..23, |c| half(c, p.brand_on, p.brand));
            let ((.., s0, s1), (.., e0, e1)) = (s.expect("S"), e.expect("E"));
            assert!(
                s0 >= 5 && s1 <= 20 && e0 >= 5 && e1 <= 20,
                "{mode:?} S {s:?} E {e:?}"
            );
            assert!(
                s1.abs_diff(e1) <= 1,
                "{mode:?}: one baseline, S {s1} E {e1}"
            );
        }
    }

    /// The seven fields b1 adds and the bar's other roles, both modes,
    /// as the clause's table gives them; `--c-chip-press` is `bar_item_open_fill`.
    #[test]
    fn the_bars_roles() {
        type Row = (&'static str, fn(&Palette) -> Color, u32, u32);
        let rows: [Row; 12] = [
            ("--c-bar", |p| p.bar_bg, 0xF4F1F7, 0x131313),
            ("--c-chip", |p| p.bar_chip, 0xE8E3EE, 0x1F1F1F),
            ("--c-chip-hover", |p| p.chip_hover, 0xDDD6E6, 0x2A2A2A),
            (
                "--c-chip-press",
                |p| p.bar_item_open_fill,
                0xD2CADD,
                0x353535,
            ),
            ("--c-chip-on", |p| p.bar_chip_on, 0x1D1524, 0xF2F2F2),
            (
                "--c-chip-on-text",
                |p| p.bar_chip_on_text,
                0xFFFFFF,
                0x0B0B0B,
            ),
            ("--c-ink", |p| p.ink, 0x1D1524, 0xF2F2F2),
            ("--c-ink-3", |p| p.ink_3, 0x7F768A, 0x727272),
            ("--c-brand", |p| p.brand, 0xE0107A, 0xFF5CAA),
            ("--c-brand-hover", |p| p.brand_hover, 0xC5116E, 0xD84F91),
            ("--c-brand-press", |p| p.brand_press, 0xAD1164, 0xB7447B),
            ("--c-brand-on", |p| p.brand_on, 0xFFFFFF, 0x0B0B0B),
        ];
        let (light, dark) = (pal(Mode::Light), pal(Mode::Dark));
        for (token, field, l, d) in rows {
            assert_eq!(levels(field(&light)), levels(hex(l)), "{token} light");
            assert_eq!(levels(field(&dark)), levels(hex(d)), "{token} dark");
        }
        let named = [
            (theme::CHIP_HOVER, 0x2A2A2A),
            (theme::BRAND_HOVER, 0xD84F91),
            (theme::BRAND_PRESS, 0xB7447B),
        ];
        for (c, v) in named {
            assert_eq!(levels(c), levels(hex(v)), "the constant #{v:06X}");
        }
        assert_eq!(theme::DIM, 0.38, "--op-dim");
    }

    /// Every bar pair's contrast from both palettes as the clause's
    /// table writes it (± 0.01 where it gives two decimals, ± 0.05 where one); the faint block is
    /// `--c-chip` at `--op-dim` 0.38 over `--c-bar`.
    #[test]
    fn the_bars_pairs() {
        type Pair = (&'static str, fn(&Palette) -> (Color, Color), f64, f64, f64);
        fn faint(p: &Palette) -> Color {
            over(p.bar_chip, 0.38, p.bar_bg)
        }
        let pairs: [Pair; 20] = [
            ("ink / chip", |p| (p.ink, p.bar_chip), 14.05, 14.72, 0.01),
            ("ink / bar", |p| (p.ink, p.bar_bg), 15.84, 16.60, 0.01),
            ("ink-2 / chip", |p| (p.ink_2, p.bar_chip), 5.67, 7.69, 0.01),
            (
                "ink-2 / chip-press",
                |p| (p.ink_2, p.bar_item_open_fill),
                4.50,
                5.72,
                0.01,
            ),
            (
                "chip-on-text / chip-on",
                |p| (p.bar_chip_on_text, p.bar_chip_on),
                17.72,
                17.58,
                0.01,
            ),
            (
                "chip-on / chip",
                |p| (p.bar_chip_on, p.bar_chip),
                14.05,
                14.72,
                0.01,
            ),
            (
                "brand-on / brand",
                |p| (p.brand_on, p.brand),
                4.64,
                6.90,
                0.01,
            ),
            ("brand / bar", |p| (p.brand, p.bar_bg), 4.15, 6.51, 0.01),
            ("ink-3 / chip", |p| (p.ink_3, p.bar_chip), 3.43, 3.43, 0.01),
            ("ink-3 / bar", |p| (p.ink_3, p.bar_bg), 3.86, 3.86, 0.01),
            ("chip / bar", |p| (p.bar_chip, p.bar_bg), 1.13, 1.13, 0.01),
            (
                "ink / chip-hover",
                |p| (p.ink, p.chip_hover),
                12.5,
                12.8,
                0.05,
            ),
            (
                "ink / chip-press",
                |p| (p.ink, p.bar_item_open_fill),
                11.2,
                11.0,
                0.05,
            ),
            (
                "chip-hover / bar",
                |p| (p.chip_hover, p.bar_bg),
                1.3,
                1.3,
                0.05,
            ),
            (
                "brand-on / brand-hover",
                |p| (p.brand_on, p.brand_hover),
                5.71,
                5.11,
                0.01,
            ),
            (
                "brand-on / brand-press",
                |p| (p.brand_on, p.brand_press),
                6.91,
                3.87,
                0.01,
            ),
            (
                "brand-hover / bar",
                |p| (p.brand_hover, p.bar_bg),
                5.10,
                4.82,
                0.01,
            ),
            (
                "brand-press / bar",
                |p| (p.brand_press, p.bar_bg),
                6.17,
                3.65,
                0.01,
            ),
            (
                "ink-3 / the faint block",
                |p| (p.ink_3, faint(p)),
                3.69,
                3.71,
                0.01,
            ),
            (
                "the faint block / bar",
                |p| (faint(p), p.bar_bg),
                1.05,
                1.04,
                0.01,
            ),
        ];
        for (mode, light) in [(Mode::Light, true), (Mode::Dark, false)] {
            let p = pal(mode);
            for (name, pair, l, d, tol) in pairs {
                let (a, b) = pair(&p);
                let want = if light { l } else { d };
                let got = contrast(a, b);
                assert!(
                    (got - want).abs() <= tol,
                    "{mode:?} {name}: {got:.3}, want {want}"
                );
            }
        }
    }

    /// `--fs-mark` 16 in Fredoka 600, `--ls-mark` 0.1 after each
    /// letter of `Sauce` (none in `EQ`); the bar's text Nunito 750 at `--fs-bar` 12.
    #[test]
    fn the_bars_mark_and_help_type() {
        use iced::font::{Family, Weight};
        let mark = crate::bar::draw::WORDMARK_FACE;
        let fredoka = (Family::Name("Fredoka"), Weight::Semibold);
        assert_eq!((mark.family, mark.weight), fredoka);
        assert_eq!((WORDMARK_PX, WORDMARK_TRACKING), (16.0, 0.1));
        assert_eq!(WORDMARK_TEXT, ("Sauce", "EQ"));
        assert_eq!(TEXT_FACE.family, Family::Name("Nunito 750"));
        assert!((TEXT_PX - 12.0).abs() < 1e-4, "--fs-bar 12: {TEXT_PX}");
        // The `?` half (part c2): `--fs-help` 14 in Fredoka 700.
        let help = crate::bar::draw::HELP_FACE;
        assert_eq!(
            (help.family, help.weight),
            (Family::Name("Fredoka"), Weight::Bold)
        );
        assert_eq!(crate::bar::draw::HELP_GLYPH, 14.0);
    }

    /// The share of pixel (px, py) inside the rounded rectangle `r` of radius `rad`, by 16 × 16
    /// samples.
    fn rounded_cover(r: Rectangle, rad: f32, px: f32, py: f32) -> f32 {
        let n = 16;
        let inside = |x: f32, y: f32| {
            let cx = x.clamp(r.x + rad, r.x + r.width - rad);
            let cy = y.clamp(r.y + rad, r.y + r.height - rad);
            r.contains(Point::new(x, y)) && (x - cx).powi(2) + (y - cy).powi(2) <= rad * rad
        };
        let mut hits = 0;
        for i in 0..n {
            for j in 0..n {
                let x = px + (i as f32 + 0.5) / n as f32;
                let y = py + (j as f32 + 0.5) / n as f32;
                hits += i32::from(inside(x, y));
            }
        }
        hits as f32 / (n * n) as f32
    }

    /// `--r-chip` 7 on every item block, `--r-mark` 6 on the `EQ` block
    /// — the constants, and the corners as drawn: each pixel of a top-left corner's 7 × 7 square
    /// covered as a radius-7 corner (the `?` block, drawn open for its contrast) or a radius-6
    /// one (`EQ`) covers it, within 0.15.
    #[test]
    fn the_bars_radii() {
        assert_eq!((BLOCK_RADIUS, WORDMARK_BLOCK.radius), (7.0, 6.0));
        let mark = item(Content::Logo).block;
        let eq = Rectangle::new(
            Point::new(
                mark.x + WORDMARK_BLOCK.rect.x,
                mark.y + WORDMARK_BLOCK.rect.y,
            ),
            WORDMARK_BLOCK.rect.size(),
        );
        for mode in MODES {
            let p = pal(mode);
            let mut shell = Shell::product(mode, 1.0);
            let help = crate::bar::layout::help_rect(shell.app.regions(), REF);
            shell.move_to(Point::new(help.center_x(), help.center_y()));
            shell.press();
            let f = shell.frame();
            let cases = [
                (item(HELP).block_rect(REF), 7.0, p.bar_item_open_fill),
                (eq, 6.0, p.brand),
            ];
            for (r, rad, fill) in cases {
                let (g, i) = (luma(levels(p.bar_bg)), luma(levels(fill)));
                // The corner's square: the radius's whole pixels from the block's top-left pixel
                // (the `EQ` ink starts at column 60, past the r 6 square 54 … 59).
                let (x0, y0) = (r.x.floor() as u32, r.y as u32);
                let n = rad as u32;
                for dx in 0..n {
                    for dy in 0..n {
                        let (x, y) = (x0 + dx, y0 + dy);
                        let want = rounded_cover(r, rad, x as f32, y as f32);
                        let got = (luma(f.at(x, y)) - g) / (i - g);
                        assert!(
                            (got - want).abs() <= 0.15,
                            "{mode:?} r {rad} at ({x}, {y}): {got:.2}, want {want:.2}"
                        );
                    }
                }
            }
        }
    }

    /// The bar 25; every item block on y 3, h 19
    /// (`BLOCK_ROWS` 3 … 21); the preset arrows' blocks 22 wide, abutting the name's (gap 0) at
    /// 1187 and at 920; the mark's gap 3, pad y 2, pad x 5 — the `EQ` block from x 54.88,
    /// 32.43 × 20.
    #[test]
    fn the_bars_sizes() {
        use crate::bar::layout::Capture;
        let strip = Regions::PRODUCT.bar.capture;
        assert!(matches!(strip, Capture::TopStrip { rows } if rows == 25.0));
        assert_eq!(BLOCK_ROWS, (3.0, 21.0));
        for it in blocked() {
            let rows = (it.block.y, it.block.height);
            assert_eq!(rows, (3.0, 19.0), "{:?}", it.content);
        }
        for w in [1187.0, 920.0] {
            let window = Size::new(w, 712.0);
            let prev = item(Content::Icon(Icon::Previous)).block_rect(window);
            let name = item(Content::PresetName).block_rect(window);
            let next = item(Content::Icon(Icon::Next)).block_rect(window);
            assert_eq!((prev.width, next.width), (22.0, 22.0), "at {w}");
            assert_eq!(prev.x + prev.width, name.x, "‹ abuts the name at {w}");
            assert_eq!(name.x + name.width, next.x, "› abuts the name at {w}");
        }
        let b = WORDMARK_BLOCK.rect;
        let sauce = 43.38 + 5.0 * 0.1;
        assert!(
            (b.x - (sauce + 3.0)).abs() < 1e-4,
            "gap 3 after Sauce's 43.88"
        );
        assert!((b.width - (5.0 + 22.43 + 5.0)).abs() < 1e-4, "pad x 5");
        let pads = (b.height, WORDMARK_INSET);
        assert_eq!(pads, (16.0 + 2.0 * 2.0, (5.0, 2.0)), "pad y 2, pad x 5");
        assert!((item(Content::Logo).block.x + b.x - 54.88).abs() < 1e-4);
    }

    /// Part b2 — pressed, open, a mode on (the pressed step), on
    /// part b1's `Shell` (the product `SauceApp` drawn headless, its widget cache kept).
    mod part_b2 {
        use std::sync::Arc;

        use iced::advanced::clipboard;
        use iced::advanced::renderer::{Headless, Style};
        use iced::keyboard::{self, Modifiers};
        use iced::theme::Base;
        use iced::widget::canvas::{self, Canvas, Frame, Geometry};
        use iced::window::RedrawRequest;
        use iced::{Element, Event, Pixels, Point, Rectangle, Renderer, Theme, mouse};
        use iced_test::runtime::UserInterface;
        use iced_test::runtime::user_interface::Cache;

        use super::{
            MODES, REF, Shell, Shot, assert_near, item, over, pal, probe_o, scenes, theme,
        };
        use crate::app::{Message, SauceApp};
        use crate::backend::{
            AnalyzerParam, EqSnapshot, MockBackend, OutputParam, ParamId, ParamValue,
        };
        use crate::bar::draw;
        use crate::bar::layout::{
            ANALYZER_VALUE, Content, Icon, Readout, analyzer_insides, output_insides,
            output_trigger,
        };
        use crate::bar::{Bars, OUTPUT_BUTTON};
        use crate::bar_glyphs_product_tests::b2_routing::Drive;
        use crate::hoverpanel::{Phase, Which};
        use crate::theme::Mode;

        /// The product app's bars as `SauceApp::view` builds them.
        fn bars_of(app: &SauceApp) -> Bars {
            let name: Arc<str> = Arc::from(app.preset_label());
            let (state, output, look) = (app.bar_state(), app.bar_output(), app.bar_look());
            Bars(state, output, name, app.regions(), look, app.bar_surface())
        }

        /// Part b1's `Shell` and, beside it, `Bars::update` driven with the same events on the
        /// bars the app builds (re-read before each event): the action each event returns and
        /// the press the bar shows. **Every event whose shown press differs from the one before
        /// returns a message or `RedrawRequest::NextFrame`** (the plugin redraws on nothing else).
        struct Both {
            shell: Shell,
            drive: Drive,
        }

        impl Both {
            fn new(shell: Shell) -> Self {
                let drive = Drive::new(bars_of(&shell.app));
                Both { shell, drive }
            }
            fn send(&mut self, event: Event) {
                let before = self.drive.state.shown();
                self.drive.bars = bars_of(&self.shell.app);
                self.drive.send(event.clone());
                self.shell.send(event);
                let after = self.drive.state.shown();
                if after != before {
                    let redraw = *self.drive.redraws.last().expect("an event");
                    let message = self.drive.last().0.is_some();
                    assert!(
                        message || redraw == RedrawRequest::NextFrame,
                        "{before:?} → {after:?} with {redraw:?} and no message"
                    );
                }
            }
            fn to(&mut self, p: Point) {
                self.send(Event::Mouse(mouse::Event::CursorMoved { position: p }));
            }
            fn press(&mut self) {
                let b = mouse::Button::Left;
                self.send(Event::Mouse(mouse::Event::ButtonPressed(b)));
            }
            fn release(&mut self) {
                let b = mouse::Button::Left;
                self.send(Event::Mouse(mouse::Event::ButtonReleased(b)));
            }
            fn click(&mut self, p: Point) {
                self.to(p);
                self.press();
                self.release();
            }
            fn modifiers(&mut self, m: Modifiers) {
                self.send(Event::Keyboard(keyboard::Event::ModifiersChanged(m)));
            }
            fn shown(&self) -> Option<Content> {
                self.drive.state.shown()
            }
            /// The colour at the O of `content`'s block in the next frame.
            fn o(&mut self, content: Content) -> [i32; 3] {
                let (x, y) = probe_o(item(content).block_rect(REF), 1.0);
                self.shell.frame().at(x, y)
            }
        }

        /// The centre of `content`'s press box ([`crate::bar::layout::Item::hit_rect`]).
        fn on(content: Content) -> Point {
            item(content).hit_rect(REF).center()
        }

        /// The state renders for the built audit (`BAR_RENDER_DIR` set, with the `render`
        /// feature: `b2-<name>-<mode>.png`); nothing otherwise.
        fn save(f: &Shot, name: &str, mode: Mode) {
            #[cfg(feature = "render")]
            if let Some(dir) = std::env::var_os("BAR_RENDER_DIR") {
                use crate::scenes::render::{Rendered, encode_png, write_png};
                let image = Rendered {
                    width: f.width,
                    height: (f.rgba.len() / 4) as u32 / f.width,
                    rgba: f.rgba.clone(),
                };
                let png = encode_png(&image).expect("encode");
                let file = format!("b2-{name}-{mode:?}.png").to_lowercase();
                write_png(&std::path::Path::new(&dir).join(file), &png).expect("write");
            }
            #[cfg(not(feature = "render"))]
            let _ = (f, name, mode);
        }

        const UNDO: Content = Content::Icon(Icon::Undo);

        /// `Save` through the product `SauceApp`: a press on it draws its block
        /// `bar_item_open_fill` and publishes nothing; moved off its block with the press held →
        /// `bar_chip` at once, released there → nothing published; a press on it released on it →
        /// `SavePreset` (on the release, as the arrows); with `Flat` loaded that opens the save
        /// field, the block drawn open until Escape closes it, then back at rest. With nothing
        /// to undo, redo or copy (a fresh app) it takes the press: never dim. Both modes.
        #[test]
        fn the_save_button_pressed_and_released() {
            const SAVE: Content = crate::bar::layout::SAVE;
            for mode in MODES {
                let p = pal(mode);
                let m = format!("{mode:?}");
                let mut b = Both::new(Shell::product(mode, 1.0));
                assert!(!b.shell.app.bar_state().can_undo, "{m}: fresh");
                assert_near(b.o(SAVE), p.bar_chip, 1, &format!("{m}: at rest"));
                b.to(on(SAVE));
                b.press();
                assert_eq!(
                    b.drive.last(),
                    (None, true),
                    "{m}: the press publishes nothing"
                );
                assert_eq!(b.shown(), Some(SAVE), "{m}: pressed");
                assert_near(b.o(SAVE), p.bar_item_open_fill, 1, &format!("{m}: pressed"));
                // Off its block (one column left of it, on the ground between › and `Save`).
                let block = item(SAVE).block_rect(REF);
                b.to(Point::new(block.x - 0.5, block.center_y()));
                assert_eq!(b.shown(), None, "{m}: moved off");
                assert_near(b.o(SAVE), p.bar_chip, 1, &format!("{m}: moved off"));
                b.release();
                assert_eq!(
                    b.drive.last(),
                    (None, true),
                    "{m}: released off it: nothing"
                );
                b.to(on(SAVE));
                b.press();
                b.release();
                assert_eq!(
                    b.drive.last(),
                    (Some("SavePreset"), true),
                    "{m}: released on it"
                );
                assert_eq!(b.shown(), None);
                // `Flat` loaded: the click opened the save field, `Save` drawn open
                // until Escape closes the field.
                assert!(b.shell.app.save_field().is_some(), "{m}: the save field");
                let open = format!("{m}: the save field open");
                assert_near(b.o(SAVE), p.bar_item_open_fill, 1, &open);
                b.shell.key(iced::keyboard::key::Named::Escape);
                assert_near(b.o(SAVE), p.bar_chip, 1, &format!("{m}: released"));
            }
        }

        /// Through the product `SauceApp`: a press on lit undo draws its
        /// block `bar_item_open_fill` (the press publishes nothing: `NextFrame` with `Captured`);
        /// moved off its press area with the press held → `bar_chip` in the next frame, back on
        /// → pressed, released on it → undo acts; a press on the dim undo → drawn dim; a press on
        /// the output trigger's outer column (x 954, the output block's) →
        /// pressed; the output gain dragged 40 px up
        /// and out of the bar → pressed until the release; the Ctrl reset → pressed while held;
        /// a press on the grip's mark and on the name → no pressed shade. Each block colour at
        /// its O, both modes.
        #[test]
        fn bar_item_pressed() {
            for mode in MODES {
                let p = pal(mode);
                let faint = over(p.bar_chip, 0.38, p.bar_bg);
                let mut b = Both::new(Shell::new(scenes::bar_undo(false).app(), mode, 1.0));
                assert!(b.shell.app.bar_state().can_undo, "undo lit");
                let m = format!("{mode:?}");
                b.to(on(UNDO));
                b.press();
                let first = (b.drive.last(), *b.drive.redraws.last().expect("an event"));
                assert_eq!(
                    first,
                    ((None, true), RedrawRequest::NextFrame),
                    "{m}: the press"
                );
                assert_eq!(b.shown(), Some(UNDO));
                save(&b.shell.frame(), "undo-pressed", mode);
                assert_near(b.o(UNDO), p.bar_item_open_fill, 1, &format!("{m}: pressed"));
                // Off its press area (its block): the step goes at once.
                let hit = item(UNDO).hit_rect(REF);
                b.to(Point::new(hit.x - 1.5, hit.center_y()));
                assert_eq!(b.shown(), None);
                assert_near(b.o(UNDO), p.bar_chip, 1, &format!("{m}: moved off"));
                b.to(on(UNDO));
                assert_near(b.o(UNDO), p.bar_item_open_fill, 1, &format!("{m}: back on"));
                b.release();
                assert_eq!(b.drive.last(), (Some("Undo"), true), "{m}: undo acts");
                assert!(!b.shell.app.bar_state().can_undo, "{m}: undone, undo dim");
                assert_near(b.o(UNDO), faint, 1, &format!("{m}: released, dim"));
                b.press();
                assert_eq!(b.shown(), None, "{m}: a dim item takes no press look");
                assert_near(b.o(UNDO), faint, 1, &format!("{m}: dim, pressed"));
                b.release();

                // The output trigger's outer column.
                let trigger = output_trigger(b.shell.app.regions(), REF);
                assert_eq!(trigger.x, 954.0, "the slice's outer column");
                let out = Content::Readout(Readout::GainScale);
                b.to(Point::new(trigger.x + 0.5, trigger.center_y()));
                b.press();
                assert_eq!(b.shown(), Some(OUTPUT_BUTTON));
                assert_near(b.o(out), p.bar_item_open_fill, 1, &format!("{m}: x 954"));
                b.release();
                // Released there it is the output button's click (the column is on its press
                // area): its panel open, the block drawn open; a second
                // click closes it, the block at rest.
                let open = format!("{m}: x 954 released, the panel open");
                assert_near(b.o(out), p.bar_item_open_fill, 1, &open);
                // A separate click, not the second of a double-click (which opens a field).
                crate::smoke_tests::past_double_click_window();
                b.press();
                b.release();
                assert_near(b.o(out), p.bar_chip, 1, &format!("{m}: x 954 released"));

                // The output gain dragged 40 px up, out of the bar and the window.
                let gain = on(Content::Readout(Readout::OutputGain));
                b.to(gain);
                b.press();
                for dy in [10.0, 40.0] {
                    b.to(Point::new(gain.x, gain.y - dy));
                    assert_eq!(b.shown(), Some(OUTPUT_BUTTON), "{m}: dragged {dy} px");
                    save(&b.shell.frame(), &format!("output-dragged-{dy}"), mode);
                    assert_near(b.o(out), p.bar_item_open_fill, 1, &format!("{m}: {dy} px"));
                }
                b.release();
                assert_eq!(b.drive.last(), (Some("Output(DragEnd)"), true));
                assert_near(b.o(out), p.bar_chip, 1, &format!("{m}: drag released"));

                // The Ctrl reset acts on the press, which shows pressed while held.
                b.modifiers(Modifiers::COMMAND);
                b.to(gain);
                b.press();
                assert_eq!(b.drive.last(), (Some("Output(Reset)"), true));
                assert_near(
                    b.o(out),
                    p.bar_item_open_fill,
                    1,
                    &format!("{m}: reset held"),
                );
                b.release();
                b.modifiers(Modifiers::empty());

                // The grip's mark: pressed, its corner rectangle in the open fill (part f;
                // the grip takes the size list's press); the name: a
                // press, no pressed shade.
                let grip = item(Content::Icon(Icon::Resize)).hit_rect(REF);
                b.to(grip.center());
                b.press();
                assert_eq!(b.shown(), Some(crate::bar::GRIP), "{m}: the grip");
                let after = b.shell.frame();
                let corner = crate::menus::window_size::grip(b.shell.app.regions(), REF);
                let corner = corner.expect("a grip");
                let inside = after.at(corner.x as u32 + 2, corner.y as u32 + 18);
                assert_near(
                    inside,
                    p.bar_item_open_fill,
                    1,
                    &format!("{m}: grip pressed"),
                );
                b.release();
                b.to(on(Content::PresetName));
                b.press();
                assert_eq!(b.shown(), Some(Content::PresetName), "{m}: the name");
                let name = Content::PresetName;
                assert_near(
                    b.o(name),
                    p.bar_item_open_fill,
                    1,
                    &format!("{m}: the name pressed"),
                );
                b.release();
            }
        }

        /// The panel cases (`?` is b1's `bar_item_open`), through the product `SauceApp`:
        /// a click on the analyzer trigger draws the analyzer button `bar_item_open_fill` from
        /// the frame after (`sticky`), the output button at rest; a click on the output trigger
        /// swaps them in one frame; its second click closes it — fading out, its button
        /// at rest. Each at its block's O, both modes.
        #[test]
        fn open_the_panels() {
            for mode in MODES {
                let p = pal(mode);
                let m = format!("{mode:?}");
                let mut b = Both::new(Shell::product(mode, 1.0));
                let (anlz, out) = (ANALYZER_VALUE, Content::Readout(Readout::OutputGain));
                let away = Point::new(REF.width / 2.0, REF.height / 2.0);
                let frame = |b: &mut Both, name: &str| {
                    let f = b.shell.frame();
                    save(&f, name, mode);
                    let at = |c: Content| {
                        let (x, y) = probe_o(item(c).block_rect(REF), 1.0);
                        f.at(x, y)
                    };
                    (at(anlz), at(out))
                };
                let (a, o) = frame(&mut b, "panels-rest");
                assert_near(a, p.bar_chip, 1, &format!("{m}: analyzer at rest"));
                assert_near(o, p.bar_chip, 1, &format!("{m}: output at rest"));

                b.click(on(anlz));
                b.to(away);
                assert_eq!(b.shell.app.bar_look().panel, Some(Which::Analyzer));
                let (a, o) = frame(&mut b, "analyzer-open");
                assert_near(a, p.bar_item_open_fill, 1, &format!("{m}: analyzer open"));
                assert_near(o, p.bar_chip, 1, &format!("{m}: output at rest"));

                let trigger = output_trigger(b.shell.app.regions(), REF);
                b.click(trigger.center());
                b.to(away);
                let panels = b.shell.app.hover.panels();
                assert!(panels.sticky(Which::Output) && !panels.sticky(Which::Analyzer));
                let (a, o) = frame(&mut b, "output-open");
                assert_near(
                    a,
                    p.bar_chip,
                    1,
                    &format!("{m}: analyzer closed by the swap"),
                );
                assert_near(o, p.bar_item_open_fill, 1, &format!("{m}: output open"));

                // A separate click, not the second of a double-click (which opens a field).
                crate::smoke_tests::past_double_click_window();
                b.click(trigger.center());
                b.to(away);
                let phase = b.shell.app.hover.panels().phase(Which::Output);
                assert_eq!(phase, Phase::Disappearing, "{m}: fading out");
                assert_eq!(b.shell.app.bar_look().panel, None);
                let (a, o) = frame(&mut b, "output-closing");
                assert_near(a, p.bar_chip, 1, &format!("{m}: analyzer at rest"));
                assert_near(o, p.bar_chip, 1, &format!("{m}: output fading, at rest"));
            }
        }

        /// The tag's three forms on a test canvas: a tag in the analyzer's 14 × 13 slot
        /// and one in an output 13 × 13 slot (868 … 882 and 1053 … 1066, rows 6 …
        /// 19), the live segment 20 × 15 (x + 2 of the A/B block, rows 5 … 20), all
        /// on a `bar_chip` block.
        struct Forms;

        const TAG_14: Rectangle = Rectangle {
            x: 868.0,
            y: 6.0,
            width: 14.0,
            height: 13.0,
        };
        const TAG_13: Rectangle = Rectangle {
            x: 1053.0,
            y: 6.0,
            width: 13.0,
            height: 13.0,
        };
        const SEGMENT: Rectangle = Rectangle {
            x: 660.0,
            y: 5.0,
            width: 20.0,
            height: 15.0,
        };

        impl canvas::Program<Message> for Forms {
            type State = ();
            fn draw(
                &self,
                (): &(),
                renderer: &Renderer,
                _theme: &Theme,
                bounds: Rectangle,
                _cursor: mouse::Cursor,
            ) -> Vec<Geometry> {
                let mut frame = Frame::new(renderer, bounds.size());
                let ground = Rectangle::new(Point::new(650.0, 3.0), iced::Size::new(450.0, 19.0));
                frame.fill_rectangle(ground.position(), ground.size(), theme::palette().bar_chip);
                let inks = [
                    draw::tag(&mut frame, TAG_14, 1.0),
                    draw::tag(&mut frame, TAG_13, 1.0),
                    draw::segment(&mut frame, SEGMENT, 1.0),
                ];
                let want = theme::palette().bar_chip_on_text;
                assert!(inks.iter().all(|&c| c == want), "the marks' ink");
                vec![frame.into_geometry()]
            }
        }

        /// `root` drawn headless in `mode` at 1187 × 712, scale 1.
        fn render_forms(root: Element<'_, Message>, mode: Mode) -> Shot {
            theme::load_fonts();
            let mut renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
                theme::FONT,
                Pixels(16.0),
                Some("tiny-skia"),
            ))
            .expect("headless tiny-skia renderer");
            let rgba = theme::in_mode(mode, || {
                let mut ui = UserInterface::build(root, REF, Cache::default(), &mut renderer);
                let mut messages = Vec::new();
                let cursor = mouse::Cursor::Unavailable;
                let redraw = [Event::Window(iced::window::Event::RedrawRequested(
                    std::time::Instant::now(),
                ))];
                let r = &mut renderer;
                let _ = ui.update(&redraw, cursor, r, &mut clipboard::Null, &mut messages);
                let theme = Theme::Dark;
                let base = theme.base();
                let style = Style {
                    text_color: base.text_color,
                };
                ui.draw(&mut renderer, &theme, &style, cursor);
                let size = iced::Size::new(REF.width as u32, REF.height as u32);
                renderer.screenshot(size, 1.0, base.background_color)
            });
            Shot {
                width: REF.width as u32,
                rgba,
            }
        }

        /// The tag's slot and the live segment `bar_chip_on`
        /// (radius 5: `draw::MODE_RADIUS`) with their marks' ink `bar_chip_on_text`; the engaged
        /// bypass block `brand` (the product with bypass on, pointer away), and pressed
        /// `brand_press` (the b2 step). Each colour at its rect's O, both modes.
        #[test]
        fn a_mode_shown_at_rest() {
            assert_eq!(draw::MODE_RADIUS, 5.0, "--r-seg 5");
            for mode in MODES {
                let p = pal(mode);
                let m = format!("{mode:?}");
                let forms: Element<'_, Message> = Canvas::new(Forms)
                    .width(iced::Length::Fill)
                    .height(iced::Length::Fill)
                    .into();
                let f = render_forms(forms, mode);
                save(&f, "mode-forms", mode);
                for (r, what) in [(TAG_14, "tag 14"), (TAG_13, "tag 13"), (SEGMENT, "segment")] {
                    let (x, y) = probe_o(r, 1.0);
                    assert_near(f.at(x, y), p.bar_chip_on, 1, &format!("{m}: {what}"));
                }

                let bypass = Content::Icon(Icon::Bypass);
                let mut b = Both::new(Shell::new(scenes::bypassed_set5().app(), mode, 1.0));
                assert!(b.shell.app.bar_output().bypass, "bypass on");
                assert_near(b.o(bypass), p.brand, 1, &format!("{m}: bypass on"));
                b.to(on(bypass));
                b.press();
                save(&b.shell.frame(), "bypass-on-pressed", mode);
                assert_near(b.o(bypass), p.brand_press, 1, &format!("{m}: on, pressed"));
                let hit = item(bypass).hit_rect(REF);
                b.to(Point::new(hit.x - 1.5, hit.center_y()));
                assert_near(b.o(bypass), p.brand, 1, &format!("{m}: on, moved off"));
                b.to(on(bypass));
                b.release();
                assert!(
                    !b.shell.app.bar_output().bypass,
                    "{m}: the click turned it off"
                );
                assert_near(b.o(bypass), p.bar_chip, 1, &format!("{m}: off"));
            }
        }

        /// Pressed, open and engaged — the first frame
        /// after each change shows the new state at its O, in and out, both modes.
        #[test]
        fn the_bar_does_not_animate() {
            for mode in MODES {
                let p = pal(mode);
                let m = format!("{mode:?}");
                // `Shell::product`'s app, its backend kept for the marks' host changes below.
                let backend = Arc::new(MockBackend::new(EqSnapshot::default()));
                let app = SauceApp::new(backend.clone());
                let mut b = Both::new(Shell::new(app, mode, 1.0));
                let away = Point::new(REF.width / 2.0, REF.height / 2.0);
                let ab = Content::AB;
                // Pressed, then released.
                b.to(on(ab));
                b.press();
                assert_near(b.o(ab), p.bar_item_open_fill, 1, &format!("{m}: pressed"));
                b.release();
                assert_near(b.o(ab), p.bar_chip, 1, &format!("{m}: released"));
                // Open, then closed.
                b.click(on(ANALYZER_VALUE));
                b.to(away);
                let open = p.bar_item_open_fill;
                assert_near(b.o(ANALYZER_VALUE), open, 1, &format!("{m}: open"));
                b.click(on(ANALYZER_VALUE));
                b.to(away);
                assert_near(b.o(ANALYZER_VALUE), p.bar_chip, 1, &format!("{m}: closed"));
                // Engaged, then off.
                let bypass = Content::Icon(Icon::Bypass);
                b.click(on(bypass));
                b.to(away);
                assert!(b.shell.app.bar_output().bypass, "{m}: engaged");
                assert_near(b.o(bypass), p.brand, 1, &format!("{m}: engaged"));
                b.click(on(bypass));
                b.to(away);
                assert_near(b.o(bypass), p.bar_chip, 1, &format!("{m}: off"));
                // The marks (engaged / off, the bar half): each flag — freeze, phase
                // invert, Auto Gain, metering — changed on this instance through the app's one
                // path for it (the host's change, then `HostChanged`; no control of the product
                // sets them yet), on and back: in the next frame its tag's slot O is
                // `bar_chip_on` exactly while it is on, `bar_chip` while off, and every other
                // tag's slot keeps its state.
                let gain = item(Content::Readout(Readout::OutputGain)).block_rect(REF);
                let [phase, auto, metering] = output_insides(gain).2;
                let freeze = analyzer_insides(item(ANALYZER_VALUE).block_rect(REF)).0;
                let flags = [
                    (ParamId::Analyzer(AnalyzerParam::Freeze), freeze, "freeze"),
                    (ParamId::Output(OutputParam::PhaseInvert), phase, "phase"),
                    (ParamId::Output(OutputParam::AutoGain), auto, "Auto Gain"),
                    (ParamId::Output(OutputParam::Metering), metering, "metering"),
                ];
                let read = |s: &EqSnapshot| {
                    let o = &s.output;
                    [s.analyzer.freeze, o.phase_invert, o.auto_gain, o.metering]
                };
                let mut on = read(&backend.snapshot());
                assert_eq!(
                    on,
                    [false, false, false, true],
                    "{m}: a fresh instance's modes"
                );
                for (i, (id, _, name)) in flags.into_iter().enumerate() {
                    for _ in 0..2 {
                        on[i] = !on[i];
                        assert!(backend.host_set(id, ParamValue::Bool(on[i])), "{m}: {name}");
                        b.shell.app.update(Message::HostChanged);
                        let f = b.shell.frame();
                        for (k, (_, slot, tag)) in flags.into_iter().enumerate() {
                            let want = if on[k] { p.bar_chip_on } else { p.bar_chip };
                            let (x, y) = probe_o(slot, 1.0);
                            let what = format!("{m}: {name} {}, the {tag} slot", on[i]);
                            assert_near(f.at(x, y), want, 1, &what);
                        }
                    }
                }
            }
        }

        /// The press areas ("the one area its press acts on"): the output button's is
        /// its whole trigger (outer columns included), the preset name's its box, every other
        /// item's its press box; a point off every area holds none.
        #[test]
        fn bar_press_areas() {
            use crate::bar::press_at;
            let regions = &crate::regions::Regions::PRODUCT;
            let t = output_trigger(regions, REF);
            for x in [t.x + 0.5, t.center_x(), t.x + t.width - 0.5] {
                let p = Point::new(x, t.center_y());
                assert_eq!(press_at(regions, REF, p, 0.0), Some(OUTPUT_BUTTON), "x {x}");
            }
            for c in [
                UNDO,
                Content::AB,
                ANALYZER_VALUE,
                Content::Icon(Icon::Bypass),
            ] {
                assert_eq!(press_at(regions, REF, on(c), 0.0), Some(c));
            }
            let name = on(Content::PresetName);
            assert_eq!(press_at(regions, REF, name, 0.0), Some(Content::PresetName));
            let block = item(UNDO).block_rect(REF);
            let gap = Point::new(block.x - 2.0, block.center_y());
            assert_eq!(
                press_at(regions, REF, gap, 0.0),
                None,
                "the strip between blocks"
            );
        }
    }

    /// Part c1 — the left group and the preset group (the slot copy,
    /// the segment and arrow rows), on part b1's helpers.
    mod part_c1 {
        use std::sync::Arc;

        use iced::advanced::clipboard;
        use iced::advanced::graphics::core::event;
        use iced::advanced::renderer::{Headless, Style};
        use iced::theme::Base;
        use iced::widget::canvas::{self, Canvas};
        use iced::{Color, Element, Event, Pixels, Point, Rectangle, Renderer, Size, Theme, mouse};
        use iced_test::runtime::UserInterface;
        use iced_test::runtime::user_interface::Cache;

        use super::{
            MODES, REF, Shell, Shot, assert_near, differs, ink_box, item, levels, luma, over, pal,
            probe_o, rounded_cover, scenes, theme,
        };
        use crate::app::Message;
        use crate::backend::SlotLetter;
        use crate::bar::draw::{
            TEXT_FACE, TEXT_PX, WEDGE_INK_CENTRE, advance, chevron_origin, preset_name_text,
            preset_name_width, slot_copy, wedge_origin,
        };
        use crate::bar::layout::{
            AB_SEGMENT, COPY, COPY_ARROW_BOX, COPY_GAP, Content, GLYPH_BOX, Icon, SAVE,
            SEGMENT_INSET, ab_segments, fit_name, on_preset_name, preset_group, preset_name_room,
        };
        use crate::bar::{BarLook, BarState, Bars, BarsState, Output, Surface};
        use crate::glyphs::{self, GLYPH_STROKE, GLYPH_UNITS, Glyph, OWN_STROKE, Op, StrokeRule};
        use crate::regions::Regions;
        use crate::theme::{Mode, Palette};

        const UNDO: Content = Content::Icon(Icon::Undo);
        const REDO: Content = Content::Icon(Icon::Redo);
        const PREVIOUS: Content = Content::Icon(Icon::Previous);
        const NEXT: Content = Content::Icon(Icon::Next);
        /// The slice's two example names (127.67 and 190.00 px by
        /// plain advances).
        const SHORT: &str = "Vocal air and presence";
        const LONG: &str = "Vocal air and presence, warm mix";
        /// The four widths the test names, with their n (180, 180, 179, 85).
        const WIDTHS: [(f32, f32); 4] = [
            (1187.0, 180.0),
            (1015.0, 180.0),
            (1014.0, 179.0),
            (920.0, 85.0),
        ];

        fn window(w: f32) -> Size {
            Size::new(w, REF.height)
        }

        /// The product's bars with `state` and the preset `name`.
        fn bars(state: BarState, name: &str) -> Bars {
            let name: Arc<str> = Arc::from(name);
            Bars(
                state,
                Output::default(),
                name,
                &Regions::PRODUCT,
                BarLook::default(),
                Surface::default(),
            )
        }

        /// A lit state (something to undo and redo, Copy lit) with `slot` live.
        fn lit(slot: SlotLetter) -> BarState {
            BarState {
                can_undo: true,
                can_redo: true,
                copy_lit: true,
                active_slot: slot,
                ..BarState::default()
            }
        }

        /// The product's bar canvas alone, drawn headless (tiny-skia) in `mode` at `size`,
        /// scale 1.
        pub(super) fn shot_of_bar(b: Bars, size: Size, mode: Mode) -> Shot {
            let root: Element<'_, Message> = Canvas::new(b)
                .width(iced::Length::Fill)
                .height(iced::Length::Fill)
                .into();
            shot_of(root, size, mode)
        }

        /// `root` drawn headless (tiny-skia) in `mode` at `size`, scale 1.
        pub(super) fn shot_of<M>(root: Element<'_, M>, size: Size, mode: Mode) -> Shot {
            shot_at(root, size, mode, 1.0)
        }

        /// `root` drawn headless (tiny-skia) in `mode` at `size`, rasterised at `scale` device
        /// pixels per logical pixel.
        pub(super) fn shot_at<M>(root: Element<'_, M>, size: Size, mode: Mode, scale: f32) -> Shot {
            theme::load_fonts();
            let mut renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
                theme::FONT,
                Pixels(16.0),
                Some("tiny-skia"),
            ))
            .expect("headless tiny-skia renderer");
            let rgba = theme::in_mode(mode, || {
                let mut ui = UserInterface::build(root, size, Cache::default(), &mut renderer);
                let mut messages = Vec::new();
                let cursor = mouse::Cursor::Unavailable;
                let redraw = [Event::Window(iced::window::Event::RedrawRequested(
                    std::time::Instant::now(),
                ))];
                let r = &mut renderer;
                let _ = ui.update(&redraw, cursor, r, &mut clipboard::Null, &mut messages);
                let theme = Theme::Dark;
                let base = theme.base();
                let style = Style {
                    text_color: base.text_color,
                };
                ui.draw(&mut renderer, &theme, &style, cursor);
                let (w, h) = (size.width * scale, size.height * scale);
                let px = iced::Size::new(w.round() as u32, h.round() as u32);
                renderer.screenshot(px, scale, base.background_color)
            });
            Shot {
                width: (size.width * scale).round() as u32,
                rgba,
            }
        }

        /// The `EQ` block at scale 2 on `f`, a frame of the product's bars at 1187 × 712 rasterised at
        /// scale 2 in the palette `p`: the `EQ` block's sides 54.88 and 87.31 are device x 109.76
        /// and 174.62, so on its straight sides' device rows 18 … 33 device column 108 is the
        /// ground, 109 `brand` at 24 %, 110 … 115 and 168 … 173 (clear of the `EQ` ink, advance
        /// box 119.76 … 164.62) full `brand`, 174 `brand` at 62 %, 175 the ground (± 2 levels on
        /// the blends, as at scale 1). One device column per side, never a 2-px ramp.
        fn eq_block_at_scale_2(f: &Shot, p: &Palette, what: &str) {
            let (left, right) = (2.0 * 54.88_f32, 2.0 * 87.31_f32);
            let cover = |px: f32| (right.min(px + 1.0) - left.max(px)).clamp(0.0, 1.0);
            assert!((cover(109.0) - 0.24).abs() < 1e-3 && (cover(174.0) - 0.62).abs() < 1e-3);
            assert!(cover(108.0) == 0.0 && cover(175.0) == 0.0);
            for y in 18..=33 {
                let at = |x: u32| f.at(x, y);
                let m = format!("{what} row {y}");
                assert_near(at(108), p.bar_bg, 0, &format!("{m}: column 108"));
                let left = over(p.brand, 0.24, p.bar_bg);
                assert_near(at(109), left, 2, &format!("{m}: 109"));
                for x in (110..=115).chain(168..=173) {
                    assert_near(at(x), p.brand, 1, &format!("{m}: column {x}"));
                }
                let right = over(p.brand, 0.62, p.bar_bg);
                assert_near(at(174), right, 2, &format!("{m}: 174"));
                assert_near(at(175), p.bar_bg, 0, &format!("{m}: column 175"));
            }
        }

        /// The `EQ` block at scale 2 (a built audit's finding): the
        /// bars' canvas told scale 2 by its [`Surface`] draws the `EQ` block as
        /// [`eq_block_at_scale_2`] says; both modes.
        #[test]
        fn the_eq_block_at_scale_2() {
            for mode in MODES {
                let name: Arc<str> = Arc::from(crate::preset::BUILT_IN);
                let (state, output) = (BarState::default(), Output::default());
                let surface = Surface { mode, scale: 2.0 };
                let look = BarLook::default();
                let bars = Bars(state, output, name, &Regions::PRODUCT, look, surface);
                let root: Element<'_, Message> = Canvas::new(bars)
                    .width(iced::Length::Fill)
                    .height(iced::Length::Fill)
                    .into();
                let f = shot_at(root, REF, mode, 2.0);
                eq_block_at_scale_2(&f, &pal(mode), &format!("{mode:?}"));
            }
        }

        /// Scale 2 through the app — a product `SauceApp` told scale 2
        /// (`with_scale`, as the plug-in editor and the render harness tell it) and its whole
        /// view rasterised at 2 — the `EQ` block's edge columns are [`eq_block_at_scale_2`]'s;
        /// both modes. The same app left at scale 1 does not draw them (the scale reaches the
        /// bar only through the app).
        #[test]
        fn the_eq_block_at_scale_2_through_the_app() {
            for mode in MODES {
                let p = pal(mode);
                let f = Shell::product(mode, 2.0).frame();
                eq_block_at_scale_2(&f, &p, &format!("{mode:?} app"));
                let mut unscaled = Shell::product(mode, 2.0);
                unscaled.app.set_scale(1.0);
                let f = unscaled.frame();
                let missed = (18..=33).any(|y| {
                    let d = |x: u32, want: Color| {
                        let (got, want) = (f.at(x, y), levels(want));
                        (0..3).map(|k| (got[k] - want[k]).abs()).max().unwrap_or(0)
                    };
                    d(109, over(p.brand, 0.24, p.bar_bg)) > 2 || d(108, p.bar_bg) > 0
                });
                assert!(missed, "{mode:?}: the scale-1 app drew the scale-2 columns");
            }
        }

        /// Where `got` lies from `from` (0) to `to` (1), by luma.
        pub(super) fn share(got: [i32; 3], from: Color, to: Color) -> f32 {
            let (a, b) = (luma(levels(from)), luma(levels(to)));
            (luma(got) - a) / (b - a)
        }

        /// The ink box (exact, before rasterising) of `glyph` drawn as the bar draws it.
        pub(super) fn glyph_ink(
            glyph: &Glyph,
            origin: Point,
            size: Size,
            rule: StrokeRule,
        ) -> Rectangle {
            let ops: Vec<Op> =
                glyphs::ops(glyph, origin, size, rule, Color::WHITE, Color::BLACK).collect();
            crate::bar_glyphs_product_tests::ink(&ops)
        }

        /// Whether some pixel of `f` in `xs` × `ys` is `want` within `tol` levels.
        pub(super) fn holds(
            f: &Shot,
            xs: std::ops::Range<u32>,
            ys: std::ops::Range<u32>,
            want: Color,
            tol: i32,
        ) -> bool {
            xs.flat_map(|x| ys.clone().map(move |y| (x, y)))
                .any(|(x, y)| !differs(f.at(x, y), want, tol))
        }

        /// Whether some pixel of `f` in `xs` × `ys` lies past `to` on the way from `from` (a
        /// share over 1.1).
        pub(super) fn past(
            f: &Shot,
            xs: std::ops::Range<u32>,
            ys: std::ops::Range<u32>,
            from: Color,
            to: Color,
        ) -> bool {
            xs.flat_map(|x| ys.clone().map(move |y| (x, y)))
                .any(|(x, y)| share(f.at(x, y), from, to) > 1.1)
        }

        /// The columns and rows of `r`'s pixels.
        pub(super) fn cells(r: Rectangle) -> (std::ops::Range<u32>, std::ops::Range<u32>) {
            (
                r.x as u32..(r.x + r.width) as u32,
                r.y as u32..(r.y + r.height) as u32,
            )
        }

        /// Undo's and redo's chevron boxes 132 … 148 and 160 … 176 on rows 4.5 … 20.5
        /// (centred on the blocks 128 … 152 and 156 … 180), undo's ink from x 136.4;
        /// drawn lit in `ink` (a pixel at full strength, the leftmost inked column 136) and dim in
        /// `ink_3` on the faint block (a pixel at full strength, none past it).
        #[test]
        fn bar_undo_and_redo_items() {
            let glyph = Size::new(GLYPH_BOX, GLYPH_BOX);
            let rule = StrokeRule::PerUnits(GLYPH_STROKE, GLYPH_UNITS);
            let u = chevron_origin(item(UNDO).block_rect(REF));
            let r = chevron_origin(item(REDO).block_rect(REF));
            assert_eq!((u, r), (Point::new(132.0, 4.5), Point::new(160.0, 4.5)));
            let ink = glyph_ink(&glyphs::CHEVRON_LEFT, u, glyph, rule);
            assert!((ink.x - 136.4).abs() < 0.01, "undo's ink from {}", ink.x);
            for mode in MODES {
                let p = pal(mode);
                let m = format!("{mode:?}");
                let on = shot_of_bar(bars(lit(SlotLetter::A), "Flat"), REF, mode);
                let off = shot_of_bar(bars(BarState::default(), "Flat"), REF, mode);
                let faint = over(p.bar_chip, theme::DIM, p.bar_bg);
                for c in [UNDO, REDO] {
                    let (xs, ys) = cells(item(c).block_rect(REF));
                    let lit_ink = holds(&on, xs.clone(), ys.clone(), p.ink, 2);
                    assert!(lit_ink, "{m} {c:?} lit in ink");
                    let dim_ink = holds(&off, xs.clone(), ys.clone(), p.ink_3, 2);
                    assert!(dim_ink, "{m} {c:?} dim in ink_3");
                    let over_dim = past(&off, xs, ys, faint, p.ink_3);
                    assert!(!over_dim, "{m} {c:?}: dim, nothing past ink_3");
                }
                let (xs, ys) = cells(item(UNDO).block_rect(REF));
                let keep = |c: [i32; 3]| share(c, p.bar_chip, p.ink) > 0.1;
                let (x0, ..) = ink_box(&on, xs, ys, keep).expect("undo's ink");
                assert_eq!(x0, 136, "{m}: undo's leftmost inked column");
            }
        }

        /// Each arrow's block its slot (‹ 372 … 394, › 574 … 596; at 920 200 … 222,
        /// 307 … 329); the wedge's ink box centred on the slot (380.3 … 385.7 and 582.3 … 587.7
        /// × 8.6 … 16.4; at 920 208.3 … 213.7 and 315.3 … 320.7); B1's press boxes kept (380 –
        /// 385, 582 – 586). Drawn, fresh and lit alike: the slot's O `bar_chip`; the wedge's ink
        /// (≥ 10 % toward `ink`) inside 380 … 385 × 8 … 16 and nowhere else in the slot, `ink`
        /// reached; the seam columns 393 / 394 `bar_chip` (± 1) on rows 9 … 15 and on rows 8 …
        /// 16 the r 7 corners' coverage (± 0.15, ≥ 0.7), with the default name, whose text ends
        /// ≥ 2 px inside its block.
        #[test]
        fn the_preset_arrows() {
            let glyph = Size::new(GLYPH_BOX, GLYPH_BOX);
            let rule = StrokeRule::PerUnits(GLYPH_STROKE, GLYPH_UNITS);
            assert_eq!(WEDGE_INK_CENTRE, [(7.7, 8.0), (8.3, 8.0)]);
            let cases = [
                (1187.0, (372.0, 574.0), (380.3, 582.3)),
                (920.0, (200.0, 307.0), (208.3, 315.3)),
            ];
            for (w, (l, n), (il, inn)) in cases {
                let win = window(w);
                for (c, x, ix, wedge, next) in [
                    (PREVIOUS, l, il, &glyphs::WEDGE_LEFT, false),
                    (NEXT, n, inn, &glyphs::WEDGE_RIGHT, true),
                ] {
                    let slot = item(c).block_rect(win);
                    let want = Rectangle::new(Point::new(x, 3.0), Size::new(22.0, 19.0));
                    assert_eq!(slot, want, "{c:?} slot at {w}");
                    let ink = glyph_ink(wedge, wedge_origin(slot, next), glyph, rule);
                    let got = [ink.x, ink.x + ink.width, ink.y, ink.y + ink.height];
                    let exp = [ix, ix + 5.4, 8.6, 16.4];
                    let ok = got.iter().zip(exp).all(|(g, e)| (g - e).abs() < 0.01);
                    assert!(ok, "{c:?} ink at {w}: {got:?}, want {exp:?}");
                }
            }
            let press = |c: Content| item(c).rect(REF);
            let b1 = |x: f32, w: f32| Rectangle::new(Point::new(x, 8.0), Size::new(w, 8.0));
            assert_eq!(
                (press(PREVIOUS), press(NEXT)),
                (b1(380.0, 6.0), b1(582.0, 5.0))
            );
            let name = item(Content::PresetName).block_rect(REF);
            let text = advance(crate::preset::BUILT_IN, TEXT_FACE, TEXT_PX);
            assert!(
                text / 2.0 <= name.width / 2.0 - 2.0,
                "the default name inside"
            );
            for mode in MODES {
                let p = pal(mode);
                let m = format!("{mode:?}");
                for state in [BarState::default(), lit(SlotLetter::B)] {
                    let f = shot_of_bar(bars(state, crate::preset::BUILT_IN), REF, mode);
                    for (c, cols) in [(PREVIOUS, 380..386), (NEXT, 582..588)] {
                        let slot = item(c).block_rect(REF);
                        let (ox, oy) = probe_o(slot, 1.0);
                        assert_near(f.at(ox, oy), p.bar_chip, 1, &format!("{m} {c:?} O"));
                        let (xs, ys) = cells(slot);
                        let keep = |c: [i32; 3]| share(c, p.bar_chip, p.ink) >= 0.1;
                        let b = ink_box(&f, xs.clone(), ys, keep).expect("the wedge");
                        let inside = cols.contains(&b.0) && cols.contains(&b.1);
                        assert!(inside && b.2 >= 8 && b.3 <= 16, "{m} {c:?} ink {b:?}");
                        assert!(holds(&f, xs, 8..17, p.ink, 2), "{m} {c:?} in ink");
                    }
                    let prev = item(PREVIOUS).block_rect(REF);
                    for y in 8..=16u32 {
                        for (x, r) in [(393u32, prev), (394, name)] {
                            let what = format!("{m} seam ({x}, {y})");
                            if (9..=15).contains(&y) {
                                assert_near(f.at(x, y), p.bar_chip, 1, &what);
                            }
                            let got = share(f.at(x, y), p.bar_bg, p.bar_chip);
                            let want = rounded_cover(r, 7.0, x as f32, y as f32);
                            let ok = (got - want).abs() <= 0.15 && got >= 0.7;
                            assert!(ok, "{what}: {got:.2}, want {want:.2}");
                        }
                    }
                }
            }
        }

        /// The name's block g + 22 … g + 22 + n (394 … 574; at 920 222 …
        /// 307); the name cut at n with the product's measure (each drawn string `fit_name`'s;
        /// `Vocal air and presence` whole at 1187, 1015 and 1014, `…, warm mix` cut at all three
        /// to `Vocal air and presence, warm…`; both `Vocal air and…` at 920), centred on the block
        /// (484, 264.5; the drawn columns' middle within 1 px); `ink` normal, `ink_2` modified, a
        /// pointer on it changing nothing; no ink of the name outside the block's columns at any
        /// of the four widths, also for a name cut to within 1 px of n.
        #[test]
        fn the_preset_name() {
            theme::load_fonts();
            let product = &Regions::PRODUCT;
            let t = &product.text;
            let measure = |s: &str| advance(s, t.preset_face, t.preset_px);
            assert_eq!(
                (t.preset_face, t.preset_px),
                (TEXT_FACE, TEXT_PX),
                "one measure"
            );
            for (w, n) in WIDTHS {
                let win = window(w);
                assert_eq!(preset_group(win).0, n, "n at {w}");
                let block = item(Content::PresetName).block_rect(win);
                assert_eq!(preset_name_room(product, win), (block.x, block.x + n));
                for name in [SHORT, LONG] {
                    let drawn = preset_name_text(name, product, win);
                    assert_eq!(drawn, fit_name(name, n, measure), "{name} at {w}");
                    assert!(measure(&drawn) <= n, "{name} at {w} inside n");
                }
                let short = preset_name_text(SHORT, product, win);
                let long = preset_name_text(LONG, product, win);
                let want = if w > 1000.0 {
                    (SHORT, "Vocal air and presence, warm\u{2026}")
                } else {
                    ("Vocal air and\u{2026}", "Vocal air and\u{2026}")
                };
                assert_eq!((&*short, &*long), want, "at {w}");
            }
            let at = |w: f32| item(Content::PresetName).block_rect(window(w));
            assert_eq!((at(1187.0).x, at(1187.0).center_x()), (394.0, 484.0));
            assert_eq!((at(920.0).x, at(920.0).center_x()), (222.0, 264.5));
            // A name cut to within 1 px of n: the first width (920 … 1187) where the long
            // name's cut lands there.
            let close = (920..=1187)
                .map(|w| w as f32)
                .find(|&w| {
                    let n = preset_group(window(w)).0;
                    let cut = preset_name_text(LONG, product, window(w));
                    cut != LONG && measure(&cut) > n - 1.0
                })
                .expect("a width cutting the long name within 1 px of n");
            println!("the long name cut within 1 px of n at W {close}");
            for mode in MODES {
                let p = pal(mode);
                let m = format!("{mode:?}");
                let widths = WIDTHS.map(|(w, _)| w);
                for w in widths.into_iter().chain([close]) {
                    let win = window(w);
                    let block = item(Content::PresetName).block_rect(win);
                    let empty = shot_of_bar(bars(BarState::default(), ""), win, mode);
                    for name in [SHORT, LONG] {
                        let f = shot_of_bar(bars(BarState::default(), name), win, mode);
                        let changed: Vec<(u32, u32)> = (0..w as u32)
                            .flat_map(|x| (0..25).map(move |y| (x, y)))
                            .filter(|&(x, y)| f.at(x, y) != empty.at(x, y))
                            .collect();
                        assert!(!changed.is_empty(), "{m} {name} at {w} drawn");
                        let (lo, hi) = (block.x as u32, (block.x + block.width) as u32);
                        let out: Vec<_> = (changed.iter())
                            .filter(|(x, _)| *x < lo || *x >= hi)
                            .collect();
                        assert!(
                            out.is_empty(),
                            "{m} {name} at {w}: outside {lo} … {hi}: {out:?}"
                        );
                        let (x0, x1) = (changed.iter())
                            .fold((u32::MAX, 0), |(a, b), (x, _)| (a.min(*x), b.max(*x)));
                        let mid = (x0 + x1 + 1) as f32 / 2.0;
                        let centred = (mid - block.center_x()).abs() <= 1.0;
                        assert!(centred, "{m} {name} at {w}: centred on {mid}");
                    }
                }
                // Tones: normal `ink` reached, modified `ink_2` reached and nothing past it.
                let (xs, ys) = cells(item(Content::PresetName).block_rect(REF));
                for (modified, want) in [(false, p.ink), (true, p.ink_2)] {
                    let state = BarState {
                        differs_from_preset: modified,
                        ..BarState::default()
                    };
                    let f = shot_of_bar(bars(state, SHORT), REF, mode);
                    let got = holds(&f, xs.clone(), ys.clone(), want, 2);
                    let over = past(&f, xs.clone(), ys.clone(), p.bar_chip, want);
                    assert!(got && !over, "{m} modified {modified}: the name's ink");
                }
                // The pointer on the name changes nothing (normal: undone; modified: created).
                for undone in [false, true] {
                    let mut shell = Shell::new(scenes::bar_undo(undone).app(), mode, 1.0);
                    let rest = shell.frame();
                    shell.move_to(item(Content::PresetName).hit_rect(REF).center());
                    let on = shell.frame();
                    let same =
                        (xs.clone()).all(|x| ys.clone().all(|y| rest.at(x, y) == on.at(x, y)));
                    assert!(same, "{m} undone {undone}: the pointer on the name");
                }
            }
        }

        /// Q-F5's fallback: for the long example name at 1187 and 920, after a
        /// press `held.name_width` (read off `BarsState`'s `Debug`: its fields are the bar's own)
        /// equals the drawn n-cut text's width, and `on_preset_name` takes exactly the item's box
        /// plus those columns centred on the item's press box — 483.5 at 1187, 264.5 at 920 — as
        /// main's rule gives; a press 1 px outside them is not the name's.
        #[test]
        fn the_name_s_press_follows_the_drawn_text() {
            theme::load_fonts();
            let product = &Regions::PRODUCT;
            let t = &product.text;
            let measure = |s: &str| advance(s, t.preset_face, t.preset_px);
            for (w, centre) in [(1187.0, 483.5), (920.0, 264.5)] {
                let win = window(w);
                let drawn = preset_name_text(LONG, product, win);
                assert_ne!(drawn, LONG, "cut at {w}");
                let width = measure(&drawn);
                assert_eq!(preset_name_width(LONG, product, win), width, "at {w}");
                let name = item(Content::PresetName);
                assert_eq!(
                    name.rect(win).center_x(),
                    centre,
                    "the press box's centre at {w}"
                );
                // The press through the bar: the width it records.
                let b = bars(BarState::default(), LONG);
                let mut state = BarsState::default();
                let bounds = Rectangle::with_size(win);
                let at = name.hit_rect(win).center();
                let cursor = mouse::Cursor::Available(at);
                let moved = mouse::Event::CursorMoved { position: at };
                let pressed = mouse::Event::ButtonPressed(mouse::Button::Left);
                let mut status = None;
                for e in [moved, pressed] {
                    let e = canvas::Event::Mouse(e);
                    let action =
                        canvas::Program::<Message>::update(&b, &mut state, &e, bounds, cursor);
                    status = action.map(|a| a.into_inner().2);
                }
                assert_eq!(status, Some(event::Status::Captured), "at {w}: the press");
                let debug = format!("{state:?}");
                let held = &debug[debug.find("held: Held").expect("held")..];
                let held = &held[..held.find('}').expect("Held's end")];
                let recorded = format!("name_width: {width:?}");
                assert!(held.contains(&recorded), "at {w}: {held}, want {recorded}");
                // The press rule over the drawn columns, on the item's rows; the whole block
                // presses, the first column past it does not.
                let hit = name.hit_rect(win);
                let y = hit.center_y();
                let (x0, x1) = (centre - width / 2.0, centre + width / 2.0);
                let on = |x: f32| on_preset_name(product, win, Point::new(x, y), width);
                assert!(on(x0 + 0.25) && on(x1 - 0.25), "at {w}: the drawn columns");
                assert!(
                    on(hit.x + 0.5) && on(hit.x + hit.width - 0.5),
                    "at {w}: the box"
                );
                let block = name.block_rect(win);
                assert_eq!(
                    (hit.x, hit.width),
                    (block.x, block.width),
                    "at {w}: the block"
                );
                assert!(
                    !on(block.x - 0.5) && !on(block.x + block.width + 0.5),
                    "at {w}: 1 px outside"
                );
            }
        }

        /// The block 658 … 704; the segments 20 × 15 at x + 2 and x + 24 on rows 5 … 20
        /// (660 … 680, 682 … 702); the live one `bar_chip_on` with its letter in
        /// `bar_chip_on_text`, the other no segment and its letter `ink_2`; each letter centred on
        /// its segment (A on 670, B on 692; the ink's middle within 0.5) — A live and B live
        /// mirror; pressed, the block `bar_item_open_fill` and the segment kept `bar_chip_on`.
        #[test]
        fn the_ab_switch() {
            let block = item(Content::AB).block_rect(REF);
            let seg = |x: f32| Rectangle::new(Point::new(x, 5.0), Size::new(20.0, 15.0));
            let want = Rectangle::new(Point::new(658.0, 3.0), Size::new(46.0, 19.0));
            assert_eq!(block, want);
            let segs = ab_segments(block);
            assert_eq!(segs, [seg(660.0), seg(682.0)]);
            let cols = |r: Rectangle| r.x as u32 + 3..(r.x + r.width) as u32 - 3;
            for mode in MODES {
                let p = pal(mode);
                let m = format!("{mode:?}");
                for (slot, live, other) in [(SlotLetter::A, 0, 1), (SlotLetter::B, 1, 0)] {
                    let f = shot_of_bar(bars(lit(slot), "Flat"), REF, mode);
                    let (sl, so) = (segs[live], segs[other]);
                    let (lx, ly) = probe_o(sl, 1.0);
                    let what = format!("{m} {slot:?}");
                    assert_near(f.at(lx, ly), p.bar_chip_on, 1, &format!("{what}: live"));
                    let (ox, oy) = probe_o(so, 1.0);
                    assert_near(f.at(ox, oy), p.bar_chip, 1, &format!("{what}: no segment"));
                    let letters = [
                        (sl, p.bar_chip_on, p.bar_chip_on_text),
                        (so, p.bar_chip, p.ink_2),
                    ];
                    for (r, ground, ink) in letters {
                        assert!(holds(&f, cols(r), 7..19, ink, 2), "{what}: {ink:?} letter");
                        let keep = |c: [i32; 3]| share(c, ground, ink) >= 0.5;
                        let (x0, x1, ..) = ink_box(&f, cols(r), 7..19, keep).expect("a letter");
                        let mid = (x0 + x1 + 1) as f32 / 2.0;
                        let on = (mid - r.center_x()).abs() <= 0.5;
                        assert!(on, "{what}: letter on {mid}, segment {}", r.center_x());
                    }
                }
                let mut shell = Shell::product(mode, 1.0);
                shell.move_to(item(Content::AB).hit_rect(REF).center());
                shell.press();
                let f = shell.frame();
                let (bx, by) = probe_o(block, 1.0);
                let open = p.bar_item_open_fill;
                assert_near(f.at(bx, by), open, 1, &format!("{m}: pressed block"));
                let (sx, sy) = probe_o(segs[0], 1.0);
                assert_near(
                    f.at(sx, sy),
                    p.bar_chip_on,
                    1,
                    &format!("{m}: pressed segment"),
                );
            }
        }

        /// `A→B` while A is live (`A` 714.36 … 723.35, the arrow 724.35 … 734.35, `B`
        /// 735.35 … 743.64), `B→A` while B is (`B` 714.36 … 722.65, the arrow 723.65 … 733.65, `A`
        /// 734.65 … 743.64) — widths from the shipped type (`A` 8.99, `B` 8.29), the arrow's box on
        /// rows 8.5 … 16.5; drawn lit in `ink`, dim in `ink_3` on the faint block (nothing past
        /// it); the arrow's ink, clear of the letters, on rows 8 … 16 only.
        #[test]
        fn the_slot_copy() {
            theme::load_fonts();
            let near = |a: f32, b: f32| (a - b).abs() < 0.01;
            let (wa, wb) = (
                advance("A", TEXT_FACE, TEXT_PX),
                advance("B", TEXT_FACE, TEXT_PX),
            );
            assert!(near(wa, 8.99) && near(wb, 8.29), "A {wa}, B {wb}");
            let block = item(COPY).block_rect(REF);
            let want = Rectangle::new(Point::new(708.0, 3.0), Size::new(42.0, 19.0));
            assert_eq!(block, want);
            for (slot, first, arrow, second) in [
                (SlotLetter::A, 714.36, 724.35, 735.35),
                (SlotLetter::B, 714.36, 723.65, 734.65),
            ] {
                let t = slot_copy(block, slot);
                let a = t.arrow;
                let got = [
                    t.first.1,
                    a.x,
                    a.x + a.width,
                    t.second.1,
                    a.y,
                    a.y + a.height,
                ];
                let exp = [first, arrow, arrow + 10.0, second, 8.5, 16.5];
                let ok = got.iter().zip(exp).all(|(g, e)| near(*g, e));
                assert!(ok, "{slot:?}: {got:?}, want {exp:?}");
                let end = t.second.1 + advance(t.second.0, TEXT_FACE, TEXT_PX);
                assert!(near(end, 743.64), "{slot:?} ends at {end}");
            }
            for mode in MODES {
                let p = pal(mode);
                let m = format!("{mode:?}");
                let (xs, ys) = cells(block);
                let on = shot_of_bar(bars(lit(SlotLetter::A), "Flat"), REF, mode);
                assert!(
                    holds(&on, xs.clone(), ys.clone(), p.ink, 2),
                    "{m}: lit in ink"
                );
                let off = shot_of_bar(bars(BarState::default(), "Flat"), REF, mode);
                let dim = holds(&off, xs.clone(), ys.clone(), p.ink_3, 2);
                assert!(dim, "{m}: dim in ink_3");
                let faint = over(p.bar_chip, theme::DIM, p.bar_bg);
                assert!(
                    !past(&off, xs, ys, faint, p.ink_3),
                    "{m}: dim, nothing past"
                );
                let keep = |c: [i32; 3]| share(c, p.bar_chip, p.ink) >= 0.1;
                let (.., y0, y1) = ink_box(&on, 727..733, 3..22, keep).expect("the arrow");
                assert!(y0 >= 8 && y1 <= 16, "{m}: the arrow's rows {y0} … {y1}");
            }
        }

        /// The slot copy's text follows `active_slot` — `A→B` / `B→A` — and the
        /// `Copy` word is not drawn on the product (its key kept): the arrow's shaft is a run of
        /// ≥ 6 inked columns on the box's middle row (no letter of `Copy` has one); the first
        /// letter is `B` (a stem: one column inked on ≥ 7 rows) only while B is live.
        #[test]
        fn the_copy_text_follows_the_live_slot() {
            theme::load_fonts();
            assert_eq!(COPY, Content::Text("Copy"), "the key kept");
            let block = item(COPY).block_rect(REF);
            let a = slot_copy(block, SlotLetter::A);
            let b = slot_copy(block, SlotLetter::B);
            let texts = (a.first.0, a.second.0, b.first.0, b.second.0);
            assert_eq!(texts, ("A", "B", "B", "A"));
            for mode in MODES {
                let p = pal(mode);
                let m = format!("{mode:?}");
                for (slot, t) in [(SlotLetter::A, a), (SlotLetter::B, b)] {
                    let f = shot_of_bar(bars(lit(slot), "Flat"), REF, mode);
                    let inked = |x: u32, y: u32| share(f.at(x, y), p.bar_chip, p.ink) >= 0.5;
                    let row = 12;
                    let shaft = (t.arrow.x.ceil() as u32..(t.arrow.x + t.arrow.width) as u32)
                        .filter(|&x| inked(x, row))
                        .count();
                    assert!(
                        shaft >= 6,
                        "{m} {slot:?}: the arrow's shaft ({shaft} columns)"
                    );
                    let first = t.first.1 as u32..(t.first.1 + 4.0) as u32;
                    let stem = first
                        .clone()
                        .any(|x| (3..22).filter(|&y| inked(x, y)).count() >= 7);
                    assert_eq!(
                        stem,
                        slot == SlotLetter::B,
                        "{m} {slot:?}: the first letter"
                    );
                }
            }
        }

        /// `Save`'s block 602, 3, 42, 19 at 1187 (g + 50 + n) drawn on its rectangle: its O
        /// `bar_chip`, the ground on the columns either side of it (601 and 644, rows 3 … 21), at
        /// 1187, 1015 (430 … 471) and 920 (335 … 376), both modes; with nothing to undo, redo or
        /// copy and the name dimmed too — never the faint block.
        #[test]
        fn save_drawn_on_its_block() {
            let dimmed = BarState {
                differs_from_preset: true,
                ..BarState::default()
            };
            for mode in MODES {
                let p = pal(mode);
                for (w, x0) in [(1187.0, 602.0), (1015.0, 430.0), (920.0, 335.0)] {
                    let block = item(SAVE).block_rect(window(w));
                    let want = Rectangle::new(Point::new(x0, 3.0), Size::new(42.0, 19.0));
                    assert_eq!(block, want, "at {w}");
                    for state in [lit(SlotLetter::A), dimmed] {
                        let f = shot_of_bar(bars(state, "Low"), window(w), mode);
                        let m = format!("{mode:?} at {w}, {state:?}");
                        let (x, y) = probe_o(block, 1.0);
                        assert_near(f.at(x, y), p.bar_chip, 1, &format!("{m}: the O"));
                        for y in 3..22 {
                            for x in [x0 as u32 - 1, x0 as u32 + 42] {
                                let at = format!("{m}: ({x}, {y})");
                                assert_near(f.at(x, y), p.bar_bg, 1, &at);
                            }
                        }
                    }
                }
            }
        }

        /// `Save` at rest: the text `Save` drawn once, in the bar's face at 12 px, centred on its
        /// block's centre column (623 at 1187, 717 at 1312), in `ink` — in every state (never
        /// dim: also with nothing to undo, redo or copy and the name dimmed); its ink inside the
        /// block (measured 610 … 635 × 8 … 16, ± 1), centred on column 623 within 1 px.
        #[test]
        fn the_save_button() {
            theme::load_fonts();
            let dimmed = BarState {
                differs_from_preset: true,
                ..BarState::default()
            };
            for mode in MODES {
                let p = pal(mode);
                for (w, centre) in [(1187.0, 623.0), (1312.0, 717.0)] {
                    for state in [lit(SlotLetter::B), dimmed] {
                        let m = format!("{mode:?} at {w}, {state:?}");
                        let mut shots = Vec::new();
                        let drawn = crate::bar::draw::drawn_texts::capture(|| {
                            shots.push(shot_of_bar(bars(state, "Low"), window(w), mode));
                        });
                        let saves: Vec<_> = drawn.iter().filter(|d| d.content == "Save").collect();
                        assert_eq!(saves.len(), 1, "{m}: drawn once");
                        let d = saves[0];
                        assert_eq!((d.font, d.size), (TEXT_FACE, TEXT_PX), "{m}: the face");
                        assert_eq!(d.at.x, centre, "{m}: centred on the block");
                        assert_eq!(d.align_x, iced::widget::text::Alignment::Center, "{m}");
                        assert_eq!(d.color, p.ink, "{m}: ink, never dim");
                        if w == 1187.0 {
                            let keep = |c: [i32; 3]| share(c, p.bar_chip, p.ink) >= 0.5;
                            let (x0, x1, y0, y1) =
                                ink_box(&shots[0], 598..648, 0..25, keep).expect("the text");
                            let cols = (609..=611).contains(&x0) && (634..=636).contains(&x1);
                            assert!(cols, "{m}: columns {x0} … {x1}, measured 610 … 635");
                            let mid = (x0 + x1 + 1) as f32 / 2.0;
                            assert!((mid - 623.0).abs() <= 1.0, "{m}: centred at {mid}");
                            assert!(y0 >= 6 && y1 <= 18, "{m}: rows {y0} … {y1}");
                        }
                    }
                }
            }
        }

        /// The button's wording is `Save` — the only text drawn on its block, whichever slot is
        /// live and whatever preset is loaded (`Flat` too).
        #[test]
        fn the_save_wording() {
            theme::load_fonts();
            assert_eq!(SAVE, Content::Text("Save"));
            let block = item(SAVE).block_rect(REF);
            for (state, name) in [
                (lit(SlotLetter::A), "Flat"),
                (lit(SlotLetter::B), "Low"),
                (BarState::default(), LONG),
            ] {
                let drawn = crate::bar::draw::drawn_texts::capture(|| {
                    let _ = shot_of_bar(bars(state, name), REF, Mode::Dark);
                });
                let on: Vec<&str> = (drawn.iter())
                    .filter(|d| d.at.x >= block.x && d.at.x <= block.x + block.width)
                    .map(|d| d.content.as_str())
                    .collect();
                assert_eq!(on, ["Save"], "{state:?}, {name}");
            }
        }

        /// The segment 20 × 15, inset 2 (A's at x + 2, B's at x + 24, 2 to
        /// the block's right edge); the arrow block 22, gap 0 (part b1's
        /// `the_bars_sizes`); the copy gap 1 and the arrow 10 × 8 (letter, 1, arrow, 1,
        /// letter), its own stroke 2.2; the glyph 16.
        #[test]
        fn the_segment_and_copy_sizes() {
            theme::load_fonts();
            assert_eq!((AB_SEGMENT, SEGMENT_INSET), (Size::new(20.0, 15.0), 2.0));
            let sizes = (COPY_GAP, COPY_ARROW_BOX, GLYPH_BOX);
            assert_eq!(sizes, (1.0, Size::new(10.0, 8.0), 16.0));
            let block = item(Content::AB).block_rect(REF);
            let [sa, sb] = ab_segments(block);
            let insets = (sa.x - block.x, sb.x - block.x, sa.y - block.y);
            assert_eq!(insets, (2.0, 24.0, 2.0));
            let right = block.x + block.width - (sb.x + sb.width);
            assert_eq!(right, 2.0, "inset 2 on the right");
            let copy = item(COPY).block_rect(REF);
            for slot in [SlotLetter::A, SlotLetter::B] {
                let t = slot_copy(copy, slot);
                let w1 = advance(t.first.0, TEXT_FACE, TEXT_PX);
                let before = t.arrow.x - (t.first.1 + w1);
                let after = t.second.1 - (t.arrow.x + t.arrow.width);
                assert!((before - 1.0).abs() < 1e-4, "{slot:?}: gap 1 before");
                assert!((after - 1.0).abs() < 1e-4, "{slot:?}: gap 1 after");
                assert_eq!(t.arrow.size(), Size::new(10.0, 8.0));
            }
            assert_eq!(
                StrokeRule::Own(OWN_STROKE).width(1.0),
                2.2,
                "--sw-glyph-own"
            );
        }

        /// The renders for the built audit (`BAR_RENDER_DIR` set, with the `render` feature,
        /// `c1-<name>-<mode>.png`): `bar-undo-available` and `bar-redo-available` at scale 2, and
        /// states no scene shows (B live with the long name at 1187 and at 920); nothing
        /// otherwise.
        #[test]
        fn bar_c1_renders() {
            #[cfg(feature = "render")]
            if let Some(dir) = std::env::var_os("BAR_RENDER_DIR") {
                use crate::scenes::render::{Rendered, encode_png, write_png};
                let dir = std::path::PathBuf::from(dir);
                let save = |f: &Shot, name: &str| {
                    let image = Rendered {
                        width: f.width,
                        height: (f.rgba.len() / 4) as u32 / f.width,
                        rgba: f.rgba.clone(),
                    };
                    let png = encode_png(&image).expect("encode");
                    let file = format!("c1-{name}.png").to_lowercase();
                    write_png(&dir.join(file), &png).expect("write");
                };
                for mode in MODES {
                    for (undone, id) in
                        [(false, "bar-undo-available"), (true, "bar-redo-available")]
                    {
                        let mut shell = Shell::new(scenes::bar_undo(undone).app(), mode, 2.0);
                        save(&shell.frame(), &format!("{id}-x2-{mode:?}"));
                    }
                    for w in [1187.0, 920.0] {
                        let f = shot_of_bar(bars(lit(SlotLetter::B), LONG), window(w), mode);
                        save(&f, &format!("b-live-long-{w}-{mode:?}"));
                    }
                }
            }
        }
    }

    /// Part c2 — the right group, `?`, the grip's mark, the bar's type, the scene `bar-states`
    /// (the function checks of the output items
    /// and the analyzer's marks on the product). Every expected place is the clause's literal.
    mod part_c2 {
        use std::sync::Arc;

        use iced::widget::canvas;
        use iced::widget::text::Alignment;
        use iced::{Color, Point, Rectangle, Size};

        use super::part_c1::{glyph_ink, share, shot_of, shot_of_bar};
        use super::{MODES, REF, Shell, Shot, assert_near, blocked, item, over, pal, probe_o};
        use crate::app::{Message, SauceApp};
        use crate::backend::{EqSnapshot, MockBackend};
        use crate::bar::draw::drawn_texts::{self, Drawn};
        use crate::bar::draw::{HELP_FACE, TEXT_FACE, WORDMARK_FACE};
        use iced::Font;
        use iced::font::Weight;

        /// The bar's three faces: Nunito 750, Fredoka 700 (`?`), Fredoka 600
        /// (the wordmark).
        const NUNITO_750: Font = Font::with_name("Nunito 750");
        const FREDOKA_700: Font = Font {
            weight: Weight::Bold,
            ..Font::with_name("Fredoka")
        };
        const FREDOKA_600: Font = Font {
            weight: Weight::Semibold,
            ..Font::with_name("Fredoka")
        };
        use crate::bar::layout::{
            ANALYZER_VALUE, Content, Icon, Readout, Tone, analyzer_insides, output_insides,
        };
        use crate::bar::{BarLook, BarState, Bars, Output, Surface};
        use crate::glyphs::{self, Glyph, StrokeRule};
        use crate::regions::Regions;
        use crate::scenes::bar_states;
        use crate::theme::ds2_tests::contrast;
        use crate::theme::{self, Mode};

        const SW_GLYPH: StrokeRule = StrokeRule::PerUnits(2.2, 16.0);
        const SW_TAG: StrokeRule = StrokeRule::PerUnits(1.6, 10.0);
        const BYPASS: Content = Content::Icon(Icon::Bypass);
        /// The output slots at 1187: phase invert, Auto Gain, metering, rows 6 … 19.
        const SLOTS: [f32; 3] = [1053.0, 1068.0, 1083.0];

        fn bars(state: BarState, output: Output, look: BarLook) -> Bars {
            Bars(
                state,
                output,
                Arc::from("Flat"),
                &Regions::PRODUCT,
                look,
                Surface::default(),
            )
        }

        fn shot(output: Output, look: BarLook, mode: Mode) -> Shot {
            shot_of_bar(bars(BarState::default(), output, look), REF, mode)
        }

        fn rect(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
            Rectangle::new(Point::new(x, y), Size::new(w, h))
        }

        fn slot(x: f32) -> Rectangle {
            rect(x, 6.0, 13.0, 13.0)
        }

        /// The centre of the ink in the whole pixels of `r`, from `ground` to `ink`: each edge
        /// column's or row's peak share sets where the ink starts or ends inside it.
        fn ink_centre(f: &Shot, r: Rectangle, ground: Color, ink: Color) -> Point {
            let (x0, y0) = (r.x.floor() as u32, r.y.floor() as u32);
            let (x1, y1) = (
                (r.x + r.width).ceil() as u32,
                (r.y + r.height).ceil() as u32,
            );
            let at = |x: u32, y: u32| share(f.at(x, y), ground, ink).clamp(0.0, 1.0);
            let col = |x: u32| (y0..y1).map(|y| at(x, y)).fold(0.0, f32::max);
            let row = |y: u32| (x0..x1).map(|x| at(x, y)).fold(0.0, f32::max);
            let extent = |peaks: Vec<(u32, f32)>| {
                let inked: Vec<_> = peaks.into_iter().filter(|p| p.1 > 0.03).collect();
                let (first, last) = (inked[0], inked[inked.len() - 1]);
                (first.0 as f32 + 1.0 - first.1 + last.0 as f32 + last.1) / 2.0
            };
            Point::new(
                extent((x0..x1).map(|x| (x, col(x))).collect()),
                extent((y0..y1).map(|y| (y, row(y))).collect()),
            )
        }

        /// One glyph alone on its ground, its box at the clause's origin (the reference a bar
        /// render is measured against).
        #[derive(Debug)]
        struct Lone {
            mark: (&'static Glyph, Point, Size, StrokeRule),
            inks: (Color, Color),
        }

        impl canvas::Program<Message> for Lone {
            type State = ();

            fn draw(
                &self,
                _: &(),
                renderer: &iced::Renderer,
                _: &iced::Theme,
                bounds: Rectangle,
                _: iced::mouse::Cursor,
            ) -> Vec<canvas::Geometry> {
                let mut frame = canvas::Frame::new(renderer, bounds.size());
                let (glyph, origin, size, rule) = self.mark;
                frame.fill_rectangle(Point::ORIGIN, bounds.size(), self.inks.0);
                glyphs::draw(
                    &mut frame,
                    glyph,
                    origin,
                    size,
                    rule,
                    self.inks.1,
                    self.inks.0,
                );
                vec![frame.into_geometry()]
            }
        }

        /// The bar's drawing `f` shows `mark` (glyph, the clause's literal origin, size, stroke)
        /// in `ink` on `ground` where the clause puts it: its ink's centre in `within` lies on the
        /// centre of the same glyph drawn alone at that origin (± 0.02 px), and its ink's extent
        /// lies inside the glyph's exact ink box there.
        fn mark_at(
            f: &Shot,
            mark: (&'static Glyph, Point, Size, StrokeRule),
            (ground, ink): (Color, Color),
            within: Rectangle,
            what: &str,
        ) {
            let lone = Lone {
                mark,
                inks: (ground, ink),
            };
            let root: iced::Element<'_, Message> = canvas::Canvas::new(lone)
                .width(iced::Length::Fill)
                .height(iced::Length::Fill)
                .into();
            let size = Size::new(
                within.x + within.width + 2.0,
                within.y + within.height + 2.0,
            );
            let alone = shot_of(root, size, Mode::Dark);
            let want = ink_centre(&alone, within, ground, ink);
            let got = ink_centre(f, within, ground, ink);
            let d = (got.x - want.x).abs().max((got.y - want.y).abs());
            assert!(d <= 0.02, "{what}: ink centre {got:?}, want {want:?}");
            let (glyph, origin, size, rule) = mark;
            let exact = glyph_ink(glyph, origin, size, rule).expand(0.5);
            assert!(exact.contains(got), "{what}: {got:?} inside {exact:?}");
        }

        /// The texts drawn while `f` runs.
        fn texts(f: impl FnOnce()) -> Vec<Drawn> {
            drawn_texts::capture(f)
        }

        /// Every block of table B1 is drawn on its rectangle — each block's O
        /// its own colour (dim `bar_chip` at 0.38 over the ground for a fresh undo, redo and
        /// Copy; `bar_chip` for the rest) and the mark's O the ground, at 1187, 1015 and 920 ×
        /// 712 and 384, both modes. The grip has its own test.
        #[test]
        fn every_item_drawn_on_its_block() {
            let (state, output) = (BarState::default(), Output::default());
            for mode in MODES {
                let p = pal(mode);
                for w in [1187.0, 1015.0, 920.0] {
                    for h in [712.0, 384.0] {
                        let window = Size::new(w, h);
                        let b = bars(state, output, BarLook::default());
                        let f = shot_of_bar(b, window, mode);
                        let m = format!("{mode:?} {w} × {h}");
                        for it in blocked() {
                            let want = match it.tone.tone(&state, &output) {
                                Tone::Disabled => over(p.bar_chip, theme::DIM, p.bar_bg),
                                _ => p.bar_chip,
                            };
                            let (x, y) = probe_o(it.block_rect(window), 1.0);
                            assert_near(f.at(x, y), want, 1, &format!("{m}: {:?}", it.content));
                        }
                        let (x, y) = probe_o(item(Content::Logo).block_rect(window), 1.0);
                        assert_near(f.at(x, y), p.bar_bg, 1, &format!("{m}: the mark's O"));
                    }
                }
            }
        }

        /// The analyzer's slot 868 … 882 × 6 … 19 and text box 887 … 940;
        /// the output's `100%` to 993, the gain from 999, slots 1053 / 1068 / 1083 × 6 … 19
        /// (13 × 13); 267 px further left at 920 (both groups pinned right). Every state keeps
        /// every block; a slot is empty while its mode is off (its O the block's `bar_chip`).
        #[test]
        fn bar_block_insides() {
            for (w, dx) in [(1187.0, 0.0), (920.0, -267.0)] {
                let window = Size::new(w, 712.0);
                let (slot_a, text) = analyzer_insides(item(ANALYZER_VALUE).block_rect(window));
                assert_eq!(slot_a, rect(868.0 + dx, 6.0, 14.0, 13.0), "at {w}");
                assert_eq!((text.x, text.width), (887.0 + dx, 53.0), "at {w}");
                let out = item(Content::Readout(Readout::GainScale)).block_rect(window);
                let (right, left, slots) = output_insides(out);
                assert_eq!((right, left), (993.0 + dx, 999.0 + dx), "at {w}");
                for (s, x) in slots.iter().zip(SLOTS) {
                    assert_eq!(*s, slot(x + dx), "at {w}");
                }
            }
            for mode in MODES {
                let p = pal(mode);
                let none = Output {
                    metering: false,
                    ..Output::default()
                };
                let f = shot(none, BarLook::default(), mode);
                for x in SLOTS {
                    let (px, py) = probe_o(slot(x), 1.0);
                    assert_near(f.at(px, py), p.bar_chip, 1, &format!("{mode:?}: {x} empty"));
                }
            }
        }

        /// The analyzer mark in `ink_2` in its 14 × 13 slot at x 868, its ink centred
        /// on row 12.5 (box at 868, 5.5: rows 8.125 … 16.875, columns 869.75 … 880.25); with
        /// freeze on the freeze tag (`bar_chip_on`) with `FREEZE` 9 × 9 at x + 2.5, y + 2; the
        /// source text the build gives centred in 887 … 940 (913.5) in `ink`.
        #[test]
        fn the_analyzer_button() {
            let size = Size::new(14.0, 13.0);
            let tag = Size::new(9.0, 9.0);
            let within = rect(866.0, 4.0, 18.0, 17.0);
            for mode in MODES {
                let p = pal(mode);
                let m = format!("{mode:?}");
                let mut drawn = Vec::new();
                let rest = texts(|| drawn.push(shot(Output::default(), BarLook::default(), mode)));
                let f = &drawn[0];
                let mark = (&glyphs::ANALYZER, Point::new(868.0, 5.5), size, SW_GLYPH);
                mark_at(f, mark, (p.bar_chip, p.ink_2), within, &m);
                assert!(
                    (869..=880)
                        .any(|x| (9..16).any(|y| { !super::differs(f.at(x, y), p.ink_2, 1) }))
                );
                let source = rest
                    .iter()
                    .find(|t| t.content == "Pre+Post")
                    .expect("the text");
                assert_eq!(
                    Content::Text("Pre+Post"),
                    ANALYZER_VALUE,
                    "the build's text"
                );
                assert_eq!((source.at.x, source.align_x), (913.5, Alignment::Center));
                assert_eq!(source.color, p.ink, "{m}: the text's ink");

                let frozen = BarLook {
                    freeze: true,
                    ..BarLook::default()
                };
                let f = shot(Output::default(), frozen, mode);
                let (x, y) = probe_o(rect(868.0, 6.0, 14.0, 13.0), 1.0);
                assert_near(
                    f.at(x, y),
                    p.bar_chip_on,
                    1,
                    &format!("{m}: the freeze tag"),
                );
                let mark = (&glyphs::FREEZE, Point::new(870.5, 8.0), tag, SW_TAG);
                let inks = (p.bar_chip_on, p.bar_chip_on_text);
                mark_at(&f, mark, inks, rect(871.0, 8.0, 9.0, 9.0), &m);
            }
        }

        /// `100%` right-aligned to 993 and the gain left-aligned from 999 in `ink`;
        /// a fresh instance's third slot (metering) filled; each flag alone fills its own slot
        /// only, its mark centred exactly — `PHASE` 10 × 8 at x + 1.5, y + 2.5, `AUTO_GAIN` and
        /// `METERING` 9 × 9 at x + 2, y + 2 — in `bar_chip_on_text` on `bar_chip_on`.
        #[test]
        fn the_output_button() {
            let (tag, phase) = (Size::new(9.0, 9.0), Size::new(10.0, 8.0));
            for mode in MODES {
                let p = pal(mode);
                let mut drawn = Vec::new();
                let t = texts(|| drawn.push(shot(Output::default(), BarLook::default(), mode)));
                let at = |s: &str| t.iter().find(|d| d.content == s).expect(s).clone();
                let (scale, gain) = (at("100%"), at("0.0 dB"));
                assert_eq!((scale.at.x, scale.align_x), (993.0, Alignment::Right));
                assert_eq!((gain.at.x, gain.align_x), (999.0, Alignment::Left));
                assert_eq!((scale.color, gain.color), (p.ink, p.ink));
                let base = Output {
                    metering: false,
                    ..Output::default()
                };
                let cases = [
                    ("fresh", Output::default(), 2),
                    (
                        "phase",
                        Output {
                            phase_invert: true,
                            ..base
                        },
                        0,
                    ),
                    (
                        "auto gain",
                        Output {
                            auto_gain: true,
                            ..base
                        },
                        1,
                    ),
                    (
                        "metering",
                        Output {
                            metering: true,
                            ..base
                        },
                        2,
                    ),
                ];
                let marks: [(&'static Glyph, Point, Size); 3] = [
                    (&glyphs::PHASE, Point::new(1054.5, 8.5), phase),
                    (&glyphs::AUTO_GAIN, Point::new(1070.0, 8.0), tag),
                    (&glyphs::METERING, Point::new(1085.0, 8.0), tag),
                ];
                for (what, output, on) in cases {
                    let f = if what == "fresh" {
                        drawn.remove(0)
                    } else {
                        shot(output, BarLook::default(), mode)
                    };
                    for (i, x) in SLOTS.into_iter().enumerate() {
                        let want = if i == on { p.bar_chip_on } else { p.bar_chip };
                        let (px, py) = probe_o(slot(x), 1.0);
                        assert_near(f.at(px, py), want, 1, &format!("{mode:?} {what}: {x}"));
                    }
                    let (glyph, origin, size) = marks[on];
                    let inks = (p.bar_chip_on, p.bar_chip_on_text);
                    // Inside the tag (clear of its r 5 corners): the phase mark reaches x + 1.86 … x + 11.14.
                    let within = match on {
                        0 => rect(SLOTS[0] + 1.0, 7.0, 11.0, 11.0),
                        _ => rect(SLOTS[on] + 2.0, 8.0, 9.0, 9.0),
                    };
                    let mark = (glyph, origin, size, SW_TAG);
                    mark_at(&f, mark, inks, within, &format!("{mode:?} {what}"));
                }
            }
        }

        /// Off — the block `bar_chip`, the bypass glyph's 16 box at 1120, 4.5 in
        /// `ink_2`; on — the block `brand`, the glyph `brand_on`; both modes.
        #[test]
        fn the_global_bypass() {
            let size = Size::new(16.0, 16.0);
            let block = item(BYPASS).block_rect(REF);
            for mode in MODES {
                let p = pal(mode);
                let on = Output {
                    bypass: true,
                    ..Output::default()
                };
                for (output, fill, ink) in [
                    (Output::default(), p.bar_chip, p.ink_2),
                    (on, p.brand, p.brand_on),
                ] {
                    let f = shot(output, BarLook::default(), mode);
                    let m = format!("{mode:?} bypass {}", output.bypass);
                    let (x, y) = probe_o(block, 1.0);
                    assert_near(f.at(x, y), fill, 1, &m);
                    let mark = (&glyphs::BYPASS, Point::new(1120.0, 4.5), size, SW_GLYPH);
                    mark_at(&f, mark, (fill, ink), rect(1117.0, 5.0, 22.0, 16.0), &m);
                    let full =
                        (1118..1138).any(|x| (6..20).any(|y| !super::differs(f.at(x, y), ink, 2)));
                    assert!(full, "{m}: the glyph at full strength");
                }
            }
        }

        /// `?` in Fredoka 700 at 14 px, `ink`, its line box centred on the block
        /// (1170, 12.5); its ink rows (coverage ≥ 50 %) are 7 … 16.
        #[test]
        fn the_help_button() {
            let help = item(crate::bar::layout::HELP).block_rect(REF);
            for mode in MODES {
                let p = pal(mode);
                let mut drawn = Vec::new();
                let t = texts(|| drawn.push(shot(Output::default(), BarLook::default(), mode)));
                let q: Vec<&Drawn> = t.iter().filter(|d| d.content == "?").collect();
                assert_eq!(q.len(), 1, "one `?`");
                assert_eq!(
                    (q[0].font, q[0].size, q[0].color),
                    (FREDOKA_700, 14.0, p.ink)
                );
                assert_eq!(q[0].at, Point::new(1170.0, 12.5));
                assert_eq!(q[0].at, help.center());
                let f = &drawn[0];
                // The stem and the dot leave a gap row between them; the ink spans 7 … 16.
                let inked =
                    |y: u32| (1160..1181).any(|x| share(f.at(x, y), p.bar_chip, p.ink) >= 0.5);
                let rows: Vec<u32> = (3..22).filter(|&y| inked(y)).collect();
                let span = (rows[0], rows[rows.len() - 1]);
                assert_eq!(span, (7, 16), "{mode:?}: the `?` ink rows {rows:?}");
            }
        }

        /// No block — the grip's rectangle W − 21 … W × H − 22 … H shows what
        /// lies under the bar's canvas — and the mark's 16 box at (W − 19, H − 20) in `ink_2`:
        /// (1168, 692) at 1187 × 712, (901, 364) at 920 × 384.
        #[test]
        fn the_grip_at_rest() {
            let size = Size::new(16.0, 16.0);
            for mode in MODES {
                let p = pal(mode);
                for (w, h, x, y) in [(1187.0, 712.0, 1168.0, 692.0), (920.0, 384.0, 901.0, 364.0)] {
                    let b = bars(BarState::default(), Output::default(), BarLook::default());
                    let f = shot_of_bar(b, Size::new(w, h), mode);
                    let under = f.at(w as u32 - 30, h as u32 - 11);
                    let m = format!("{mode:?} {w} × {h}");
                    for (cx, cy) in [
                        (w - 20.0, h - 21.0),
                        (w - 1.0, h - 1.0),
                        (w - 20.0, h - 1.0),
                    ] {
                        assert_eq!(
                            f.at(cx as u32, cy as u32),
                            under,
                            "{m}: no block at {cx}, {cy}"
                        );
                    }
                    let ground = Color::from_rgb8(under[0] as u8, under[1] as u8, under[2] as u8);
                    let mark = (&glyphs::GRIP, Point::new(x, y), size, SW_GLYPH);
                    mark_at(&f, mark, (ground, p.ink_2), rect(x, y, 16.0, 16.0), &m);
                    assert_near(f.at(x as u32 + 13, y as u32 + 5), p.ink_2, 2, &m);
                }
            }
        }

        /// The grip, b: through the app, the grip's mark over the plot — at rest and while
        /// global bypass dims it, from the first frame after the click — is `ink_2`, but `ink`
        /// (`L_INK` 1D 15 24) while bypassed in light mode; dark mode stays `ink_2`. Each lies at
        /// ≥ 3 : 1 against the plot beside the grip (x W − 30, y H − 11).
        #[test]
        fn the_grip_over_the_bypassed_plot() {
            assert_eq!(pal(Mode::Light).ink, Color::from_rgb8(0x1D, 0x15, 0x24));
            let on_bypass = item(BYPASS).hit_rect(REF).center();
            let (x, y) = (1168.0, 692.0);
            for mode in MODES {
                let p = pal(mode);
                let (app, _backend) = app_on(EqSnapshot::default());
                let mut s = Shell::new(app, mode, 1.0);
                for bypassed in [false, true] {
                    if bypassed {
                        s.move_to(on_bypass);
                        s.press();
                        s.release();
                        s.move_to(Point::new(600.0, 400.0));
                    }
                    let f = s.frame();
                    let m = format!("{mode:?} bypassed {bypassed}");
                    let want = match (mode, bypassed) {
                        (Mode::Light, true) => p.ink,
                        _ => p.ink_2,
                    };
                    let got = f.at(x as u32 + 13, y as u32 + 5);
                    assert_near(got, want, 2, &m);
                    let mark = (
                        &glyphs::GRIP,
                        Point::new(x, y),
                        Size::new(16.0, 16.0),
                        SW_GLYPH,
                    );
                    let plot = f.at(REF.width as u32 - 30, REF.height as u32 - 11);
                    let plot = Color::from_rgb8(plot[0] as u8, plot[1] as u8, plot[2] as u8);
                    mark_at(&f, mark, (plot, want), rect(x, y, 16.0, 16.0), &m);
                    let ink = Color::from_rgb8(got[0] as u8, got[1] as u8, got[2] as u8);
                    let ratio = contrast(ink, plot);
                    assert!(
                        ratio >= 3.0,
                        "{m}: the mark at {ratio:.2} : 1 over {plot:?}"
                    );
                }
            }
        }

        /// Every text the product bar draws, in every strip of `bar-states` (each state
        /// the bar can hold), is Nunito 750 at 12 px — but the `?` (Fredoka 700, 14) and the
        /// wordmark's letters `SauceEQ` (Fredoka 600, 16); no other face or size.
        #[test]
        fn the_bars_type() {
            let faces = (TEXT_FACE, HELP_FACE, WORDMARK_FACE);
            assert_eq!(faces, (NUNITO_750, FREDOKA_700, FREDOKA_600));
            let t = texts(|| {
                shot_of(bar_states::widgets_demo(), bar_states::SIZE, Mode::Dark);
            });
            let strips = bar_states::STRIPS;
            let (mut mark, mut helps, mut bar) = (String::new(), 0, 0);
            for d in &t {
                match (d.font, d.size) {
                    (f, 12.0) if f == NUNITO_750 => bar += 1,
                    (f, 14.0) if f == FREDOKA_700 && d.content == "?" => helps += 1,
                    (f, 16.0) if f == FREDOKA_600 => mark.push_str(&d.content),
                    _ => panic!("{d:?}: not the bar's type"),
                }
            }
            assert_eq!(
                mark,
                "SauceEQ".repeat(strips),
                "the wordmark in every strip"
            );
            assert_eq!(helps, strips, "one `?` a strip");
            assert!(bar >= 6 * strips, "the bar's texts: {bar}");
        }

        /// The product app on a mock backend holding `snapshot`, and the backend.
        fn app_on(snapshot: EqSnapshot) -> (SauceApp, Arc<MockBackend>) {
            let backend = Arc::new(MockBackend::new(snapshot));
            (SauceApp::new(backend.clone()), backend)
        }

        /// The bypass block shows on and off in the first frame after
        /// the click, and after the host's change; both modes.
        #[test]
        fn the_bypass_item_at_once() {
            let o = probe_o(item(BYPASS).block_rect(REF), 1.0);
            let on_bypass = item(BYPASS).hit_rect(REF).center();
            for mode in MODES {
                let p = pal(mode);
                let (app, backend) = app_on(EqSnapshot::default());
                let mut s = Shell::new(app, mode, 1.0);
                assert_near(s.frame().at(o.0, o.1), p.bar_chip, 1, "off");
                s.move_to(on_bypass);
                s.press();
                s.release();
                s.move_to(Point::new(600.0, 400.0));
                assert_near(s.frame().at(o.0, o.1), p.brand, 1, "on with the click");
                let mut off = backend.snapshot();
                off.output.bypass = false;
                backend.host_replace(off);
                s.app.update(Message::HostChanged);
                assert_near(s.frame().at(o.0, o.1), p.bar_chip, 1, "off with the host");
                let mut on = backend.snapshot();
                on.output.bypass = true;
                backend.host_replace(on);
                s.app.update(Message::HostChanged);
                assert_near(s.frame().at(o.0, o.1), p.brand, 1, "on with the host");
            }
        }

        /// The analyzer's marks on the product (c2's function checks):
        /// through the app, each mark is drawn exactly while its flag is on in the state — phase
        /// invert, Auto Gain and metering in their slots, freeze as the analyzer's tag — and the
        /// analyzer's text is the one the build gives (`Pre+Post`).
        #[test]
        fn the_bars_marks_follow_the_flags() {
            let p = pal(Mode::Dark);
            let analyzer = probe_o(rect(868.0, 6.0, 14.0, 13.0), 1.0);
            for case in 0..5 {
                let mut snap = EqSnapshot::default();
                snap.output.metering = false;
                match case {
                    1 => snap.output.phase_invert = true,
                    2 => snap.output.auto_gain = true,
                    3 => snap.output.metering = true,
                    4 => snap.analyzer.freeze = true,
                    _ => {}
                }
                let (app, _backend) = app_on(snap);
                let mut s = Shell::new(app, Mode::Dark, 1.0);
                let mut drawn = Vec::new();
                let t = texts(|| drawn.push(s.frame()));
                let f = &drawn[0];
                for (i, x) in SLOTS.into_iter().enumerate() {
                    let want = if case == i + 1 {
                        p.bar_chip_on
                    } else {
                        p.bar_chip
                    };
                    let (px, py) = probe_o(slot(x), 1.0);
                    assert_near(f.at(px, py), want, 1, &format!("case {case}: slot {i}"));
                }
                let tag = if case == 4 { p.bar_chip_on } else { p.bar_chip };
                assert_near(
                    f.at(analyzer.0, analyzer.1),
                    tag,
                    1,
                    &format!("case {case}"),
                );
                assert!(
                    t.iter().any(|d| d.content == "Pre+Post"),
                    "case {case}: the analyzer's mark"
                );
            }
        }

        /// The renders for the built audit (`BAR_RENDER_DIR` set, with the `render` feature,
        /// `c2-<name>.png`): `bar-states`, `output-meter-falling` and `bypassed-set5` at scale
        /// 2, both modes; nothing otherwise.
        #[test]
        fn bar_c2_renders() {
            #[cfg(feature = "render")]
            if let Some(dir) = std::env::var_os("BAR_RENDER_DIR") {
                use crate::scenes::render::{Backend, encode_png, render_in, write_png};
                let dir = std::path::PathBuf::from(dir);
                let scenes = [
                    bar_states::bar_states(),
                    crate::scenes::output_meter_falling(),
                    crate::scenes::bypassed_set5(),
                ];
                for mode in MODES {
                    for scene in &scenes {
                        let x2 = crate::scenes::Scene {
                            scale: 2.0,
                            ..scene.clone()
                        };
                        let image = render_in(&x2, Backend::TinySkia, mode).expect("render");
                        let png = encode_png(&image).expect("encode");
                        let file = format!("c2-{}-x2-{mode:?}.png", scene.id).to_lowercase();
                        write_png(&dir.join(file), &png).expect("write");
                    }
                }
            }
        }
    }

    /// Part d (the bar hover, part A; the A-09): the
    /// pointed-at highlight through `Bars::update` (`Drive`, frames at a synthetic clock) and the
    /// product app (`Shell`, its frames at a clock the test moves). Times are the provisional
    /// 100 / 200 / 200 ms, written here as literals.
    mod part_d {
        use std::time::{Duration, Instant};

        use iced::Point;
        use iced::window::RedrawRequest::{self, At, NextFrame, Wait};

        use super::{MODES, REF, Shell, Shot, assert_near, blocked, item, over, pal, probe_o};
        use super::{scenes, theme, tone_of};
        use crate::app::Message;
        use crate::bar::draw::highlights;
        use crate::bar::highlight::{LIGHT_UNDER_COVER, LIGHT_UNDER_FOREIGN_PRESS};
        use crate::bar::layout::{ANALYZER_VALUE, Content, HELP, Icon, Tone};
        use crate::bar::{BarLook, BarState, Output};
        use crate::bar_glyphs_product_tests::b2_routing::{Drive, bars};
        use crate::hoverpanel::Which;
        use crate::menus::context::{Laid, Place};
        use crate::menus::help;

        const UNDO: Content = Content::Icon(Icon::Undo);
        const REDO: Content = Content::Icon(Icon::Redo);
        const BYPASS: Content = Content::Icon(Icon::Bypass);

        fn ms(n: u64) -> Duration {
            Duration::from_millis(n)
        }
        fn on(c: Content) -> Point {
            item(c).hit_rect(REF).center()
        }
        /// The window's centre: on the plot, no item.
        fn centre() -> Point {
            Point::new(REF.width / 2.0, REF.height / 2.0)
        }
        fn lit() -> BarState {
            let (can_undo, can_redo, copy_lit) = (true, true, true);
            BarState {
                can_undo,
                can_redo,
                copy_lit,
                ..BarState::default()
            }
        }
        /// `c`'s α to 1e-4 (the f32 ratio of two durations).
        fn alpha(d: &Drive, c: Content) -> f32 {
            (d.state.clock().alpha(c) * 1e4).round() / 1e4
        }
        fn asked(d: &Drive) -> RedrawRequest {
            *d.redraws.last().expect("an event")
        }
        /// Every item lit, the pointer on `c` from `t0`: full at 100 ms.
        fn lit_on(c: Content, t0: Instant) -> Drive {
            let mut d = Drive::new(bars(lit()));
            d.to(on(c));
            d.frame(t0);
            d.frame(t0 + ms(100));
            assert_eq!(alpha(&d, c), 1.0, "{c:?} full");
            d
        }
        /// The frame `ms` later than the shell's last.
        fn after(s: &mut Shell, n: u64) -> Shot {
            s.clock += ms(n);
            s.frame()
        }
        fn at_o(f: &Shot, c: Content) -> [i32; 3] {
            let (x, y) = probe_o(item(c).block_rect(REF), 1.0);
            f.at(x, y)
        }
        fn undo_lit(mode: theme::Mode) -> Shell {
            Shell::new(scenes::bar_undo(false).app(), mode, 1.0)
        }

        /// α 0 (the stamping frame) → the rest block; α 1 → `chip_hover` exactly;
        /// pressed → the open fill; a dim undo → none; bypass on → `brand_hover`. Both modes.
        #[test]
        fn bar_item_pointed_at() {
            for mode in MODES {
                let (p, m) = (pal(mode), format!("{mode:?}"));
                let mut s = undo_lit(mode);
                s.move_to(on(UNDO));
                assert_near(at_o(&s.frame(), UNDO), p.bar_chip, 1, &format!("{m}: α 0"));
                let full = after(&mut s, 100);
                assert_near(at_o(&full, UNDO), p.chip_hover, 1, &format!("{m}: α 1"));
                s.press();
                let pressed = s.frame();
                assert_near(at_o(&pressed, UNDO), p.bar_item_open_fill, 1, &m);
                s.release();
                assert!(!s.app.bar_state().can_undo, "{m}: undone, undo dim");
                let faint = over(p.bar_chip, 0.38, p.bar_bg);
                assert_near(
                    at_o(&after(&mut s, 300), UNDO),
                    faint,
                    1,
                    &format!("{m}: dim"),
                );
                s.move_to(on(BYPASS));
                s.press();
                s.release();
                assert!(s.app.bar_output().bypass, "{m}: bypass on");
                s.frame();
                let on_full = after(&mut s, 100);
                assert_near(
                    at_o(&on_full, BYPASS),
                    p.brand_hover,
                    1,
                    &format!("{m}: on"),
                );
            }
        }

        /// The highlight's times on the task's clock: in over 0.10 s, held 0.20 s after the leave, out over
        /// 0.20 s, linear; NextFrame while arriving or fading, `At` the hold's end, then idle.
        #[test]
        fn the_highlights_times() {
            let t0 = Instant::now();
            let mut d = Drive::new(bars(lit()));
            d.to(on(UNDO));
            assert_eq!(asked(&d), NextFrame, "a change to stamp");
            let steps = [(0, 0.0, NextFrame), (50, 0.5, NextFrame), (100, 1.0, Wait)];
            for (t, a, ask) in steps {
                d.frame(t0 + ms(t));
                assert_eq!((alpha(&d, UNDO), asked(&d)), (a, ask), "in, {t} ms");
            }
            d.to(centre());
            assert_eq!(asked(&d), NextFrame, "the leave to stamp");
            let t1 = t0 + ms(250);
            let steps = [
                (0, 1.0, At(t1 + ms(200))),
                (200, 1.0, NextFrame),
                (300, 0.5, NextFrame),
                (400, 0.0, Wait),
            ];
            for (t, a, ask) in steps {
                d.frame(t1 + ms(t));
                assert_eq!((alpha(&d, UNDO), asked(&d)), (a, ask), "out, {t} ms");
            }
        }

        /// Every item's highlight lies on its own block — every pixel α 1 changes
        /// is inside the block, and a lit item changes some (a dim one none).
        #[test]
        fn lies_on_the_items_block() {
            let mut s = undo_lit(theme::Mode::Dark);
            for it in blocked() {
                let b = it.block_rect(REF);
                s.move_to(b.center());
                let (rest, full) = (s.frame(), after(&mut s, 100));
                let (x0, y0) = (b.x.floor() as u32, b.y.floor() as u32);
                let (x1, y1) = (
                    (b.x + b.width).ceil() as u32,
                    (b.y + b.height).ceil() as u32,
                );
                let mut changed = 0;
                let (w, h) = (REF.width as u32, REF.height as u32);
                for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
                    if rest.at(x, y) != full.at(x, y) {
                        let inside = (x0..x1).contains(&x) && (y0..y1).contains(&y);
                        assert!(inside, "{:?}: ({x}, {y}) outside its block", it.content);
                        changed += 1;
                    }
                }
                let dim = tone_of(&s.app, it) == Tone::Disabled;
                assert_eq!(changed > 0, !dim, "{:?}: lit unless dim", it.content);
                s.move_to(centre());
                s.frame();
                after(&mut s, 400);
            }
        }

        /// A press dragged off: the press step goes at once, the highlight holds 0.20 s then
        /// fades; back on it arrives again from the α reached.
        #[test]
        fn press_dragged_off() {
            let t0 = Instant::now();
            let mut d = lit_on(UNDO, t0);
            d.mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left));
            let hit = item(UNDO).hit_rect(REF);
            d.to(Point::new(hit.x - 1.5, hit.center_y()));
            assert_eq!(d.state.shown(), None, "the press step gone at once");
            for (t, a) in [(100, 1.0), (300, 1.0), (400, 0.5)] {
                d.frame(t0 + ms(t));
                assert_eq!(alpha(&d, UNDO), a, "dragged off, {t} ms");
            }
            d.to(on(UNDO));
            d.frame(t0 + ms(400));
            d.frame(t0 + ms(425));
            assert_eq!(alpha(&d, UNDO), 0.75, "back on: from 0.5, rising");
        }

        /// A press on undo dragged onto redo: redo stays dark (A-4, INFERRED H8).
        #[test]
        fn press_dragged_onto_another_item() {
            let t0 = Instant::now();
            let mut d = lit_on(UNDO, t0);
            d.mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left));
            d.to(on(REDO));
            for t in [100, 200, 300] {
                d.frame(t0 + ms(t));
            }
            assert_eq!(alpha(&d, REDO) > 0.0, LIGHT_UNDER_FOREIGN_PRESS, "redo");
        }

        /// Pressed wins over pointed at: a pressed item's drawn α is 0 (its block the press
        /// step), the engaged bypass's too (`brand_press`); released on it, α 1 again.
        #[test]
        fn pressed_wins() {
            let t0 = Instant::now();
            for (output, c) in [(Output::default(), UNDO), (bypassed(), BYPASS)] {
                let mut d = lit_on(c, t0);
                d.bars.1 = output;
                let drawn = |d: &Drive| highlights(&d.bars, d.state.shown(), d.state.clock());
                d.mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left));
                assert_eq!(drawn(&d).alpha(|k| k == c), 0.0, "{c:?} pressed");
                d.mouse(iced::mouse::Event::ButtonReleased(
                    iced::mouse::Button::Left,
                ));
                assert_eq!(drawn(&d).alpha(|k| k == c), 1.0, "{c:?} released on it");
            }
        }
        fn bypassed() -> Output {
            Output {
                bypass: true,
                ..Output::default()
            }
        }

        /// Open wins: the analyzer button with its panel open and `?` with its menu open draw no
        /// highlight; closed with the pointer still on them, pointed at (α 1).
        #[test]
        fn open_wins() {
            let t0 = Instant::now();
            let open = BarLook {
                panel: Some(Which::Analyzer),
                ..BarLook::default()
            };
            let help = BarState {
                help_open: true,
                ..lit()
            };
            for (c, look, state) in [
                (ANALYZER_VALUE, open, lit()),
                (HELP, BarLook::default(), help),
            ] {
                let mut d = lit_on(c, t0);
                (d.bars.0, d.bars.4) = (state, look);
                let drawn = highlights(&d.bars, d.state.shown(), d.state.clock());
                assert_eq!(drawn.alpha(|k| k == c), 0.0, "{c:?} open");
                (d.bars.0, d.bars.4) = (lit(), BarLook::default());
                let drawn = highlights(&d.bars, d.state.shown(), d.state.clock());
                assert_eq!(drawn.alpha(|k| k == c), 1.0, "{c:?} closed");
            }
        }

        fn open_help(s: &mut Shell) {
            s.move_to(on(HELP));
            s.press();
            s.release();
            assert!(s.app.bar_state().help_open, "the Help menu open");
        }
        fn open_range(s: &mut Shell) {
            let place = crate::menus::range::Place::new(REF, s.app.regions());
            s.move_to(place.button.center());
            s.press();
            s.release();
            assert!(s.app.range_menu().is_open(), "the drop-down open");
        }
        fn open_entry(s: &mut Shell) {
            s.move_to(centre());
            let band = s.app.state().used_bands()[0];
            s.app.state_mut().select_only(band);
            s.app.update(Message::Panel {
                knob: crate::panel::KnobId::Freq,
                action: crate::knob::KnobAction::RequestTextEntry,
                size: REF,
            });
            assert!(s.app.entry().is_some(), "a typed field open");
        }
        /// With the layer `open` opened, the pointer on lit undo for 0.30 s: undo stays at rest.
        fn dark_under(open: fn(&mut Shell), cover: bool) {
            let mut s = undo_lit(theme::Mode::Dark);
            open(&mut s);
            s.move_to(on(UNDO));
            s.frame();
            let p = pal(theme::Mode::Dark);
            let want = if cover { p.chip_hover } else { p.bar_chip };
            assert_near(
                at_o(&after(&mut s, 300), UNDO),
                want,
                1,
                "undo under the layer",
            );
        }

        /// Under the Help menu (the right-click layer takes every move while open): off its rows
        /// on undo, nothing lights (its rows lie below the strip, over no item).
        #[test]
        fn under_help_menu() {
            dark_under(open_help, false);
        }

        /// Under the range drop-down (it takes every move while open): nothing lights.
        #[test]
        fn under_range_dropdown() {
            dark_under(open_range, false);
        }

        /// Under a typed field (its outside press is consumed; A-5, INFERRED H9): nothing lights.
        #[test]
        fn under_entry_field() {
            dark_under(open_entry, LIGHT_UNDER_COVER);
        }

        fn open_shape(s: &mut Shell) {
            s.move_to(centre());
            let band = s.app.state().used_bands()[0];
            s.app.state_mut().select_only(band);
            let button = crate::panel::PanelButton::Shape;
            s.app.update(Message::PanelButton { button, size: REF });
            let shape = Some(crate::menus::MenuKind::Shape);
            assert_eq!(s.app.menus().kind(), shape, "the shape menu open");
        }

        /// Under a band panel's shape menu (its moves off the rows go on to the bars; its
        /// outside press is consumed, A-5): nothing lights (review C1).
        #[test]
        fn under_shape_menu() {
            dark_under(open_shape, LIGHT_UNDER_COVER);
        }

        /// The first row of the open Help menu, as its layer lays it out on the product.
        fn help_row(s: &Shell) -> Point {
            let open = s.app.context_menu().current().expect("open").target;
            let rows = crate::menus::context::items::rows(s.app.state(), open);
            let laid = Laid::on(&rows, s.app.regions());
            let outer = help::place(laid.size(), s.app.regions(), REF);
            Place { outer, sub: None }.rows(&laid)[0].center()
        }
        fn click(s: &mut Shell, p: Point) {
            s.move_to(p);
            s.press();
            s.release();
        }
        /// `c` is at rest on the frame after a close and on every frame after it (no fade-in).
        fn dark_after_close(s: &mut Shell, c: Content, m: &str) {
            let p = pal(theme::Mode::Dark);
            let next = s.frame();
            assert_near(at_o(&next, c), p.bar_chip, 1, &format!("{m}: next frame"));
            for t in [50, 100, 300] {
                let f = after(s, t);
                assert_near(at_o(&f, c), p.bar_chip, 1, &format!("{m}: +{t} ms"));
            }
        }

        /// Review C2: `?` lit, its menu opened by a click on it, a row chosen with the pointer off
        /// `?` (the right-click layer took every move): after the close `?` is at rest on the
        /// next frame and goes through no fade-in.
        #[test]
        fn no_stale_light_after_a_help_row() {
            let mut s = undo_lit(theme::Mode::Dark);
            s.move_to(on(HELP));
            s.frame();
            let p = pal(theme::Mode::Dark);
            assert_near(at_o(&after(&mut s, 100), HELP), p.chip_hover, 1, "lit");
            s.press();
            s.release();
            assert!(s.app.bar_state().help_open, "the Help menu open");
            s.frame();
            let row = help_row(&s);
            click(&mut s, row);
            assert!(!s.app.bar_state().help_open, "a row chose and closed it");
            dark_after_close(&mut s, HELP, "after a Help row");
        }

        /// The pointer still on `?` when its menu closes (Escape): lit at once, as before.
        #[test]
        fn help_closed_under_the_pointer_stays_lit() {
            let mut s = undo_lit(theme::Mode::Dark);
            s.move_to(on(HELP));
            s.frame();
            after(&mut s, 100);
            s.press();
            s.release();
            s.frame();
            after(&mut s, 500);
            s.key(iced::keyboard::key::Named::Escape);
            assert!(!s.app.bar_state().help_open, "Escape closed it");
            let p = pal(theme::Mode::Dark);
            assert_near(
                at_o(&s.frame(), HELP),
                p.chip_hover,
                1,
                "lit on the next frame",
            );
            assert_near(
                at_o(&after(&mut s, 300), HELP),
                p.chip_hover,
                1,
                "still lit",
            );
        }

        /// Review C2, the right-click layer's other menus and the range list. A right press on
        /// the bar opens no menu, so the background menu opens on the plot; the pointer crosses
        /// undo under it (the layer takes every move) and leaves for a row; Escape closes it —
        /// undo is at rest on the next frame and after. Undo lit when the range list opens (by
        /// message: no move reaches the bars), the pointer leaves for a row under it, the row
        /// chosen — undo is at rest on the next frame and after.
        #[test]
        fn no_stale_light_after_a_right_click_menu_or_the_range_list() {
            let p = pal(theme::Mode::Dark);
            let mut s = undo_lit(theme::Mode::Dark);
            s.move_to(centre());
            let right = iced::mouse::Button::Right;
            s.send(iced::Event::Mouse(iced::mouse::Event::ButtonPressed(right)));
            s.send(iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                right,
            )));
            assert!(s.app.context_menu().current().is_some(), "a menu open");
            s.frame();
            s.move_to(on(UNDO));
            s.frame();
            assert_near(
                at_o(&after(&mut s, 100), UNDO),
                p.bar_chip,
                1,
                "dark under it",
            );
            s.move_to(centre());
            after(&mut s, 100);
            s.key(iced::keyboard::key::Named::Escape);
            assert!(s.app.context_menu().current().is_none(), "Escape closed it");
            dark_after_close(&mut s, UNDO, "after a right-click menu");

            let mut s = undo_lit(theme::Mode::Dark);
            s.move_to(on(UNDO));
            s.frame();
            assert_near(at_o(&after(&mut s, 100), UNDO), p.chip_hover, 1, "lit");
            s.app
                .update(Message::RangeMenu(crate::menus::range::Event::Open));
            assert!(s.app.range_menu().is_open(), "the range list open");
            s.frame();
            let place = crate::menus::range::Place::new(REF, s.app.regions());
            let row = place.rows().next().expect("a row").center();
            s.move_to(row);
            after(&mut s, 500);
            s.press();
            s.release();
            assert!(!s.app.range_menu().is_open(), "a row chose and closed it");
            dark_after_close(&mut s, UNDO, "after the range list");
        }

        /// A highlight left as a layer opens holds and fades out under it: the frames reach the
        /// bars with the Help menu, the drop-down or a typed field open.
        #[test]
        fn fade_completes_under_open_layers() {
            let p = pal(theme::Mode::Dark);
            for open in [open_help, open_range, open_entry] {
                let mut s = undo_lit(theme::Mode::Dark);
                s.move_to(on(UNDO));
                s.frame();
                after(&mut s, 100);
                open(&mut s);
                s.frame();
                assert_near(at_o(&after(&mut s, 200), UNDO), p.chip_hover, 1, "held");
                assert_near(at_o(&after(&mut s, 200), UNDO), p.bar_chip, 1, "faded");
            }
        }

        /// A display drag crossing the bar lights nothing (A-4, INFERRED H8); released over undo,
        /// undo lights.
        #[test]
        fn display_drag_lights_nothing() {
            let t0 = Instant::now();
            let mut d = Drive::new(bars(lit()));
            d.to(centre());
            d.mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left));
            assert_eq!(d.last(), (None, false), "the display's press");
            d.to(on(UNDO));
            for t in [0, 100, 200] {
                d.frame(t0 + ms(t));
            }
            assert_eq!(alpha(&d, UNDO) > 0.0, LIGHT_UNDER_FOREIGN_PRESS, "undo");
        }

        /// The drag released over undo: undo arrives from that release.
        #[test]
        fn lights_after_the_drag_ends() {
            let t0 = Instant::now();
            let mut d = Drive::new(bars(lit()));
            d.to(centre());
            d.mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left));
            d.to(on(UNDO));
            d.frame(t0);
            d.mouse(iced::mouse::Event::ButtonReleased(
                iced::mouse::Button::Left,
            ));
            assert_eq!(asked(&d), NextFrame, "the arrival to stamp");
            d.frame(t0 + ms(10));
            d.frame(t0 + ms(110));
            assert_eq!(alpha(&d, UNDO), 1.0, "lit 0.10 s after the release");
        }

        /// A click on undo mid-arrival publishes (its action asks no frame: the message's redraw
        /// does); the next frame resumes the chain.
        #[test]
        fn publish_then_frames_continue() {
            let t0 = Instant::now();
            let mut d = Drive::new(bars(lit()));
            d.to(on(UNDO));
            d.frame(t0);
            d.frame(t0 + ms(30));
            d.mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left));
            d.mouse(iced::mouse::Event::ButtonReleased(
                iced::mouse::Button::Left,
            ));
            assert_eq!((d.last(), asked(&d)), ((Some("Undo"), true), Wait));
            d.frame(t0 + ms(60));
            assert_eq!(
                (alpha(&d, UNDO), asked(&d)),
                (0.6, NextFrame),
                "the chain resumes"
            );
        }

        /// Moves inside an item already full, and moves on no item with no entry live, ask for
        /// nothing (A-2); a fade's last frame, a further frame and a move over the strip off the
        /// items ask for nothing either (A-3).
        #[test]
        fn moves_on_one_item_request_nothing() {
            let t0 = Instant::now();
            let mut d = lit_on(UNDO, t0);
            let hit = item(UNDO).hit_rect(REF);
            for dx in [-3.0, 0.0, 3.0] {
                d.to(Point::new(hit.center_x() + dx, hit.center_y()));
                assert_eq!((d.last(), asked(&d)), ((None, false), Wait), "on undo {dx}");
            }
            let ground = Point::new(hit.x - 1.5, hit.center_y());
            d.to(ground);
            for t in [100, 300] {
                d.frame(t0 + ms(t));
            }
            d.frame(t0 + ms(500));
            assert_eq!(asked(&d), Wait, "the fade's last frame");
            d.frame(t0 + ms(516));
            assert_eq!(asked(&d), Wait, "a further frame");
            d.to(Point::new(ground.x, ground.y + 1.0));
            assert_eq!(
                (d.last(), asked(&d)),
                ((None, false), Wait),
                "the strip, no item"
            );
            d.to(centre());
            assert_eq!((d.last(), asked(&d)), ((None, false), Wait), "the plot");
        }

        /// Part B: the grip's highlight.
        mod grip {
            use std::time::Instant;

            use iced::{Color, Point, Rectangle};

            use super::super::{MODES, REF, Shell, Shot, assert_near, over, pal};
            use super::{HELP, UNDO, after, alpha, at_o, centre, lit, ms, on, undo_lit};
            use crate::bar::GRIP;
            use crate::bar::layout::grip_mark;
            use crate::bar_glyphs_product_tests::b2_routing::{Drive, bars};
            use crate::menus::context::{Laid, Place, Target};
            use crate::menus::window_size;
            use crate::theme::Mode;

            /// The grip's corner rectangle on the product.
            fn rect(s: &Shell) -> Rectangle {
                window_size::grip(s.app.regions(), REF).expect("a grip")
            }
            /// A point of the corner zone beside the mark's box (review condition 13: the zone
            /// counts, not only the mark's kept press box).
            fn beside_the_mark(s: &Shell) -> Point {
                let r = rect(s);
                Point::new(r.x + r.width - 1.5, r.y + r.height - 1.5)
            }
            /// Device pixel `(dx, dy)` from the rectangle's top-left, at scale 1.
            fn px(f: &Shot, r: Rectangle, (dx, dy): (f32, f32)) -> [i32; 3] {
                f.at((r.x + dx) as u32, (r.y + dy) as u32)
            }
            fn colour([r, g, b]: [i32; 3]) -> Color {
                Color::from_rgb8(r as u8, g as u8, b as u8)
            }
            /// Inside the rectangle, clear of the mark and of the rounded corner.
            const IN: (f32, f32) = (2.0, 18.0);
            /// The corner pixels: top-left (rounded 7: outside the fill), top-right, bottom-right
            /// and bottom-left (square).
            const CORNERS: [(f32, f32); 4] = [(0.0, 0.0), (20.0, 0.0), (20.0, 21.0), (0.0, 21.0)];
            /// Just outside the rectangle, left of it and above it.
            const OUTSIDE: [(f32, f32); 2] = [(-1.0, 10.0), (10.0, -1.0)];

            /// Pointed at, the grip's rectangle W − 21 … W × H − 22 … H is
            /// `chip_hover` exactly at α 1, laid at its α over what lies beneath (α 0.5), nothing
            /// at α 0; rounded 7 on its top-left corner only; nothing outside it; the mark drawn
            /// over it in `ink_2`. Both modes. Its α and requests are `?`'s, frame for frame, on
            /// the same pointer path.
            #[test]
            fn the_grip_pointed_at() {
                for mode in MODES {
                    let (p, m) = (pal(mode), format!("{mode:?}"));
                    let mut s = undo_lit(mode);
                    let r = rect(&s);
                    assert_eq!(
                        r,
                        Rectangle::new(Point::new(1166.0, 690.0), iced::Size::new(21.0, 22.0))
                    );
                    let before = s.frame();
                    s.move_to(beside_the_mark(&s));
                    let rest = s.frame();
                    for at in CORNERS.into_iter().chain([IN]).chain(OUTSIDE) {
                        assert_eq!(px(&rest, r, at), px(&before, r, at), "{m}: α 0 {at:?}");
                    }
                    let half = after(&mut s, 50);
                    let want = over(p.chip_hover, 0.5, colour(px(&rest, r, IN)));
                    assert_near(px(&half, r, IN), want, 1, &format!("{m}: α 0.5"));
                    let full = after(&mut s, 50);
                    assert_near(px(&full, r, IN), p.chip_hover, 1, &format!("{m}: α 1"));
                    let [tl, tr, br, bl] = CORNERS;
                    assert_eq!(px(&full, r, tl), px(&rest, r, tl), "{m}: top-left rounded");
                    for at in [tr, br, bl] {
                        assert_near(px(&full, r, at), p.chip_hover, 1, &format!("{m}: {at:?}"));
                    }
                    for at in OUTSIDE {
                        assert_eq!(px(&full, r, at), px(&rest, r, at), "{m}: outside {at:?}");
                    }
                    let (w, h) = (REF.width as u32, REF.height as u32);
                    for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
                        let inside = r.contains(Point::new(x as f32 + 0.5, y as f32 + 0.5));
                        let same = rest.at(x, y) == full.at(x, y);
                        assert!(same || inside, "{m}: ({x}, {y}) changed outside the grip");
                    }
                    // The mark's first dot, (13, 5) r 1.7 in its 16 box, covers this pixel whole.
                    let mark = grip_mark(REF);
                    let (x, y) = ((mark.x + 12.0) as u32, (mark.y + 4.0) as u32);
                    assert_near(full.at(x, y), p.ink_2, 1, &format!("{m}: the mark over it"));
                }
                let t0 = Instant::now();
                let (mut g, mut h) = (Drive::new(bars(lit())), Drive::new(bars(lit())));
                g.to(Point::new(REF.width - 1.5, REF.height - 1.5));
                h.to(on(HELP));
                for t in [0, 30, 60, 100, 140, 400, 600, 650, 700, 800, 850, 900] {
                    if t == 140 {
                        g.to(centre());
                        h.to(centre());
                    }
                    g.frame(t0 + ms(t));
                    h.frame(t0 + ms(t));
                    assert_eq!(alpha(&g, GRIP), alpha(&h, HELP), "{t} ms");
                    assert_eq!(g.redraws.last(), h.redraws.last(), "{t} ms: the request");
                }
                assert_eq!(alpha(&g, GRIP), 0.0, "faded");
            }

            /// The open size list's first row's centre.
            fn a_row(s: &Shell) -> Point {
                let open = s.app.context_menu().current().map(|o| o.target);
                let Some(Target::WindowSize(lists)) = open else {
                    panic!("the size list is open");
                };
                let rows = window_size::rows(&lists);
                let laid = Laid::on(&rows, s.app.regions());
                let outer = window_size::place(laid.size(), s.app.regions(), REF);
                Place { outer, sub: None }.rows(&laid)[0].center()
            }

            /// Review condition 14 (the note's L4): the grip pressed opens its size list and the
            /// grip stays pointed at while the pointer stays on it; the pointer entering the list
            /// (the layer levitates the cursor) is a leave — held 0.2 s, out over 0.2 s; back on
            /// the grip under the list nothing lights; the list closed with the pointer on the
            /// grip, it lights again; then undo lights (the grip's press is no foreign press).
            #[test]
            fn the_grip_into_size_list() {
                let p = pal(Mode::Dark);
                let mut s = undo_lit(Mode::Dark);
                let r = rect(&s);
                let rest = px(&s.frame(), r, IN);
                let open = p.bar_item_open_fill;
                assert!(super::super::differs(rest, open, 8), "the open fill shows");
                let g = beside_the_mark(&s);
                s.move_to(g);
                s.frame();
                assert_near(px(&after(&mut s, 100), r, IN), p.chip_hover, 1, "lit");
                s.press();
                s.release();
                let row = a_row(&s);
                // While its list is open the grip is drawn open, over its highlight (part
                // f: open wins over pointed at); the keep shows once the list closes.
                for t in [0, 300, 500] {
                    let f = after(&mut s, t);
                    assert_near(px(&f, r, IN), open, 1, &format!("list open, +{t}"));
                }
                s.move_to(row);
                for (t, a) in [(0, 1.0), (200, 1.0), (100, 0.5), (100, 0.0)] {
                    let f = after(&mut s, t);
                    assert_near(px(&f, r, IN), open, 1, &format!("into the list, α {a}"));
                }
                s.move_to(g);
                s.frame();
                let back = after(&mut s, 100);
                assert_near(px(&back, r, IN), open, 0, "back under the list: open");
                s.key(iced::keyboard::key::Named::Escape);
                assert!(s.app.context_menu().current().is_none(), "Escape closed it");
                s.frame();
                assert_near(px(&after(&mut s, 100), r, IN), p.chip_hover, 1, "lit again");
                s.move_to(on(UNDO));
                s.frame();
                let undo = after(&mut s, 100);
                assert_near(at_o(&undo, UNDO), p.chip_hover, 1, "undo lights");
            }

            /// The note's look question L2, rendered for the orchestrator (`V1_BARHOVER_RENDER_DIR`
            /// set, with the `render` feature; nothing otherwise): the pointer on the grip beside
            /// its mark, the grip lit (α 1) over whatever the display draws for that pointer —
            /// the window's bottom-right 240 × 120 at scale 2, each mode.
            #[test]
            #[ignore = "a render hook: `--ignored`, the `render` feature and V1_BARHOVER_RENDER_DIR"]
            fn v1_barhover_b_l2_renders() {
                #[cfg(feature = "render")]
                if let Some(dir) = std::env::var_os("V1_BARHOVER_RENDER_DIR") {
                    use crate::scenes::render::{Rendered, encode_png, write_png};
                    for mode in MODES {
                        let mut s = Shell::new(super::scenes::bar_undo(false).app(), mode, 2.0);
                        s.move_to(beside_the_mark(&s));
                        s.frame();
                        let f = after(&mut s, 100);
                        let (w, h) = (480, 240);
                        let (x0, y0) = (f.width - w, (f.rgba.len() as u32 / 4) / f.width - h);
                        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
                        for y in y0..y0 + h {
                            let i = ((y * f.width + x0) * 4) as usize;
                            rgba.extend_from_slice(&f.rgba[i..i + (w * 4) as usize]);
                        }
                        let png = encode_png(&Rendered {
                            width: w,
                            height: h,
                            rgba,
                        })
                        .expect("encode");
                        let file = format!("bar-hover-b-l2-{mode:?}.png").to_lowercase();
                        write_png(&std::path::Path::new(&dir).join(file), &png).expect("write");
                    }
                }
            }
        }

        /// The highlight's rules as measured by pointer traces: H4, H9's second
        /// half, and H8 / H5 / H7 for the grip as well as an item; the grip's keep ending with its
        /// list (the grip review's m1).
        mod traced_lights {
            use std::sync::Arc;
            use std::time::Instant;

            use iced::Point;
            use iced::mouse::{Button, Event as Mouse};
            use iced::window::RedrawRequest::Wait;

            use super::super::{REF, Shell, assert_near, over, pal};
            use super::{Drive, bars, highlights, open_help};
            use super::{UNDO, after, at_o, centre, lit, ms, on, open_entry, undo_lit};
            use crate::app::{Message, SauceApp};
            use crate::backend::MockBackend;
            use crate::bar::layout::Content;
            use crate::bar::{BarState, GRIP, OUTPUT_BUTTON};
            use crate::layout_product_tests::{bell, with_bands};
            use crate::menus::window_size;
            use crate::theme::Mode;
            use crate::widgets::entry_logic::EntryEvent;

            /// `c`'s highlight as the bars draw it (after the skip rules: a dim item none).
            fn drawn(d: &Drive, c: Content) -> f32 {
                highlights(&d.bars, d.state.shown(), d.state.clock()).alpha(|k| k == c)
            }
            /// A point of the grip's corner zone beside its mark.
            fn grip_point() -> Point {
                Point::new(REF.width - 1.5, REF.height - 1.5)
            }
            /// The pointer on `c` at `at` from `t0`, `c` drawn at α 1 at 100 ms.
            fn full_on(c: Content, at: Point, t0: Instant) -> Drive {
                let mut d = Drive::new(bars(lit()));
                d.to(at);
                d.frame(t0);
                d.frame(t0 + ms(100));
                assert_eq!(drawn(&d, c), 1.0, "{c:?} full");
                d
            }
            /// A 10-move glide from `a` to `b` (the harness's glides).
            fn glide(d: &mut Drive, a: Point, b: Point) {
                for i in 1..=10 {
                    let t = i as f32 / 10.0;
                    d.to(Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t));
                }
            }

            /// H4 (`traced_lights-h4-typed`): the history at its oldest state (undo dim), a band's FREQ
            /// field open, the pointer onto the dim undo — no box; the typed "2000" committed with
            /// the pointer resting: undo turns lit and gets **no box** (on the next frame, 0.1 s
            /// and ≈ 1.3 s on); a 1 px move down and back — the box (α 1 0.1 s later).
            #[test]
            fn lit_under_a_resting_pointer_waits_for_a_move() {
                let p = pal(Mode::Dark);
                let backend = Arc::new(MockBackend::new(with_bands(&[bell(0.0)])));
                let mut s = Shell::new(SauceApp::new(backend), Mode::Dark, 1.0);
                assert!(!s.app.bar_state().can_undo, "the oldest state: undo dim");
                open_entry(&mut s);
                s.move_to(on(UNDO));
                s.frame();
                let faint = over(p.bar_chip, 0.38, p.bar_bg);
                assert_near(at_o(&after(&mut s, 300), UNDO), faint, 1, "on the dim undo");
                let field = s.app.entry().expect("the field").session().field();
                let commit = EntryEvent::Commit(field, "2000".into());
                s.app
                    .update(Message::Entry(crate::entry::Event::Field(commit)));
                assert!(s.app.entry().is_none(), "Return closed the field");
                assert!(s.app.bar_state().can_undo, "the commit made undo available");
                let next = s.frame();
                assert_near(at_o(&next, UNDO), p.bar_chip, 1, "lit, no box: next frame");
                for t in [100, 1200] {
                    let f = after(&mut s, t);
                    assert_near(at_o(&f, UNDO), p.bar_chip, 1, &format!("no box, +{t} ms"));
                }
                let u = on(UNDO);
                s.move_to(Point::new(u.x, u.y + 1.0));
                s.move_to(u);
                s.frame();
                let moved = after(&mut s, 100);
                assert_near(at_o(&moved, UNDO), p.chip_hover, 1, "moved: the box");
            }

            /// H4 on the bars alone: the pointer resting on a dim undo, undo turned lit with no
            /// mouse event (an edit by a key) — no highlight on any frame; a 1 px move and back —
            /// it arrives (α 1 0.1 s after the move's first frame). The same after undo was
            /// clicked dim under the pointer (`traced_lights-h4-dimundo`'s presses) and turned lit again.
            #[test]
            fn lights_on_the_bars() {
                let t0 = Instant::now();
                let u = on(UNDO);
                let mut dim = Drive::new(bars(BarState::default()));
                dim.to(u);
                dim.frame(t0);
                let mut clicked = full_on(UNDO, u, t0);
                clicked.mouse(Mouse::ButtonPressed(Button::Left));
                clicked.mouse(Mouse::ButtonReleased(Button::Left));
                assert_eq!(clicked.last().0, Some("Undo"), "the click undid");
                clicked.bars.0.can_undo = false;
                clicked.frame(t0 + ms(150));
                for (d, m) in [(&mut dim, "dim"), (&mut clicked, "clicked dim")] {
                    d.frame(t0 + ms(200));
                    assert_eq!(drawn(d, UNDO), 0.0, "{m}: dim, nothing");
                    d.bars.0.can_undo = true;
                    for t in [210, 300, 500, 1500] {
                        d.frame(t0 + ms(t));
                        assert_eq!(drawn(d, UNDO), 0.0, "{m}: lit, resting, {t} ms");
                    }
                    d.to(Point::new(u.x, u.y + 1.0));
                    d.to(u);
                    d.frame(t0 + ms(1600));
                    d.frame(t0 + ms(1700));
                    assert_eq!(drawn(d, UNDO), 1.0, "{m}: moved, full 0.1 s later");
                }
            }

            /// H9, second half (`traced_lights-h9-menu`): the Help menu open, the pointer onto undo or onto
            /// the output button under it — nothing; Escape with the pointer still there — the
            /// item gets its box with no move (α 1 0.1 s after the frame that follows the close).
            #[test]
            fn the_menu_closed_lights_the_item_under_the_pointer() {
                let p = pal(Mode::Dark);
                for c in [UNDO, OUTPUT_BUTTON] {
                    let mut s = undo_lit(Mode::Dark);
                    open_help(&mut s);
                    s.frame();
                    s.move_to(on(c));
                    s.frame();
                    let m = format!("{c:?}");
                    assert_near(at_o(&after(&mut s, 300), c), p.bar_chip, 1, &m);
                    s.key(iced::keyboard::key::Named::Escape);
                    assert!(!s.app.bar_state().help_open, "{m}: Escape closed it");
                    s.frame();
                    let lit = after(&mut s, 100);
                    assert_near(
                        at_o(&lit, c),
                        p.chip_hover,
                        1,
                        &format!("{m}: lit, no move"),
                    );
                }
            }

            /// H8 (`traced_lights-h8-drag`) for the grip as for an item: a press on the plot glided onto
            /// undo or the grip lights nothing there (0.5 s and 1.5 s on), nor after the glide
            /// back and the release on the plot.
            #[test]
            fn display_drag_lights_neither_item_nor_grip() {
                let t0 = Instant::now();
                for (c, at) in [(UNDO, on(UNDO)), (GRIP, grip_point())] {
                    let mut d = Drive::new(bars(lit()));
                    d.to(centre());
                    d.mouse(Mouse::ButtonPressed(Button::Left));
                    glide(&mut d, centre(), at);
                    for t in [0, 100, 500, 1500] {
                        d.frame(t0 + ms(t));
                        assert_eq!(d.state.clock().alpha(c), 0.0, "{c:?}: {t} ms");
                    }
                    glide(&mut d, at, centre());
                    d.mouse(Mouse::ButtonReleased(Button::Left));
                    d.frame(t0 + ms(1600));
                    d.frame(t0 + ms(1700));
                    assert_eq!(d.state.clock().alpha(c), 0.0, "{c:?}: released on the plot");
                }
            }

            /// H5 (`traced_lights-h5-press`) for the grip as for an item: lit, pressed, glided off to the
            /// empty display with the button held — no box ≈ 1.5 s after the leave; released
            /// there: no box, and nothing published (the press on undo did not undo).
            #[test]
            fn press_dragged_off_leaves_no_box() {
                let t0 = Instant::now();
                let display = Point::new(489.0, 150.0);
                for (c, at) in [(UNDO, on(UNDO)), (GRIP, grip_point())] {
                    let mut d = full_on(c, at, t0);
                    d.mouse(Mouse::ButtonPressed(Button::Left));
                    glide(&mut d, at, display);
                    d.frame(t0 + ms(200));
                    d.frame(t0 + ms(1700));
                    assert_eq!(drawn(&d, c), 0.0, "{c:?}: held off, 1.5 s");
                    d.mouse(Mouse::ButtonReleased(Button::Left));
                    assert_eq!(d.last().0, None, "{c:?}: the release off it");
                    d.frame(t0 + ms(1800));
                    assert_eq!(drawn(&d, c), 0.0, "{c:?}: released off it");
                }
            }

            /// H7 (`traced_lights-h3-top`, `traced_lights-h3-bottom`) for the grip as for an item: the pointer
            /// leaving the window upward or to the right — no box ≈ 1.5 s after, with the window's
            /// leave or with only the move out; no frame asked at rest.
            #[test]
            fn leaving_the_window_leaves_no_box() {
                let t0 = Instant::now();
                let (g, u) = (grip_point(), on(UNDO));
                let cases = [
                    (UNDO, u, Point::new(u.x, -1.0)),
                    (GRIP, g, Point::new(REF.width + 1.0, g.y)),
                ];
                for (c, at, out) in cases {
                    for leave in [false, true] {
                        let mut d = full_on(c, at, t0);
                        d.to(out);
                        if leave {
                            d.mouse(Mouse::CursorLeft);
                        }
                        d.frame(t0 + ms(200));
                        d.frame(t0 + ms(1700));
                        let m = format!("{c:?}, the leave {leave}");
                        assert_eq!(d.state.clock().alpha(c), 0.0, "{m}: 1.5 s after");
                        assert_eq!(d.redraws.last(), Some(&Wait), "{m}: at rest");
                    }
                }
            }

            /// The grip review's m1: the grip's keep ends with its list. Pressed, its size list
            /// open over the resting pointer — lit; the list closed by Escape with the pointer
            /// still on the grip — lit (pointed at); then a layer that levitates the cursor opens
            /// over the resting pointer (the range list, by message) — the grip holds 0.2 s and
            /// fades out over 0.2 s, as any item left under a layer: the keep does not outlive
            /// its list.
            #[test]
            fn grip_keep_ends_with_its_list() {
                let p = pal(Mode::Dark);
                let mut s = undo_lit(Mode::Dark);
                let r = window_size::grip(s.app.regions(), REF).expect("a grip");
                let (x, y) = (r.x as u32 + 2, r.y as u32 + 18);
                let [r0, g0, b0] = s.frame().at(x, y);
                let rest = iced::Color::from_rgb8(r0 as u8, g0 as u8, b0 as u8);
                s.move_to(Point::new(r.x + r.width - 1.5, r.y + r.height - 1.5));
                s.frame();
                assert_near(after(&mut s, 100).at(x, y), p.chip_hover, 1, "lit");
                s.press();
                s.release();
                assert!(
                    s.app.context_menu().current().is_some(),
                    "the size list open"
                );
                // Open wins over the kept highlight while the list is open.
                for t in [0, 300] {
                    let f = after(&mut s, t);
                    let open = p.bar_item_open_fill;
                    assert_near(f.at(x, y), open, 1, &format!("kept, +{t} ms"));
                }
                s.key(iced::keyboard::key::Named::Escape);
                assert!(s.app.context_menu().current().is_none(), "Escape closed it");
                for t in [0, 300] {
                    let f = after(&mut s, t);
                    assert_near(f.at(x, y), p.chip_hover, 1, &format!("pointed, +{t} ms"));
                }
                s.app
                    .update(Message::RangeMenu(crate::menus::range::Event::Open));
                assert!(s.app.range_menu().is_open(), "the range list open");
                s.frame();
                let held = after(&mut s, 200);
                assert_near(held.at(x, y), p.chip_hover, 1, "held 0.2 s");
                let faded = after(&mut s, 200);
                assert_near(faded.at(x, y), rest, 0, "faded under the range list");
            }

            /// The grip pressed with a frame before its release, as in the plug-in (the press's
            /// message redraws first): the size list open; returns the shell, the grip's probe
            /// pixel and its rest colour.
            fn grip_slow_click() -> (Shell, (u32, u32), iced::Color) {
                let mut s = undo_lit(Mode::Dark);
                let r = window_size::grip(s.app.regions(), REF).expect("a grip");
                let (x, y) = (r.x as u32 + 2, r.y as u32 + 18);
                let [r0, g0, b0] = s.frame().at(x, y);
                let rest = iced::Color::from_rgb8(r0 as u8, g0 as u8, b0 as u8);
                s.move_to(Point::new(r.x + r.width - 1.5, r.y + r.height - 1.5));
                s.frame();
                let lit = pal(Mode::Dark).chip_hover;
                assert_near(after(&mut s, 100).at(x, y), lit, 1, "lit");
                s.press();
                after(&mut s, 50);
                s.release();
                assert!(s.app.context_menu().current().is_some(), "list open");
                (s, (x, y), rest)
            }

            /// Review (rev1) blocker: the release passed on beneath the size list after a frame
            /// does not end the grip's keep — kept at + 0 / + 300 / + 500 ms. The open fill
            /// covers the highlight while the list is open, so the keep is read
            /// where it shows: the list closed by Escape after + 500 ms (past a layer's 0.2 s
            /// hold and 0.2 s fade), the grip is lit at + 0 ms — its highlight never faded
            /// (a broken keep fades it under the list).
            #[test]
            fn grip_keep_survives_a_slow_click() {
                let (mut s, (x, y), _) = grip_slow_click();
                for t in [0, 300, 200] {
                    let f = after(&mut s, t);
                    let m = format!("slow click kept, +{t} ms");
                    assert_near(f.at(x, y), pal(Mode::Dark).bar_item_open_fill, 1, &m);
                }
                s.key(iced::keyboard::key::Named::Escape);
                assert!(s.app.context_menu().current().is_none(), "Escape closed it");
                let lit = pal(Mode::Dark).chip_hover;
                assert_near(
                    after(&mut s, 0).at(x, y),
                    lit,
                    1,
                    "kept at the close, +0 ms",
                );
            }

            /// Review (rev1) C1: after the slow click, Escape closes the list — lit (pointed
            /// at); the range list opened over the resting pointer then fades the grip (held
            /// 0.2 s, out by 0.4 s): the release exception does not re-open m1.
            #[test]
            fn slow_click_then_escape_ends_the_keep() {
                let (mut s, (x, y), rest) = grip_slow_click();
                let lit = pal(Mode::Dark).chip_hover;
                // Open while the list is open.
                let open = pal(Mode::Dark).bar_item_open_fill;
                for t in [0, 300] {
                    assert_near(
                        after(&mut s, t).at(x, y),
                        open,
                        1,
                        &format!("kept, +{t} ms"),
                    );
                }
                s.key(iced::keyboard::key::Named::Escape);
                assert!(s.app.context_menu().current().is_none(), "Escape closed it");
                for t in [0, 300] {
                    let m = format!("pointed, +{t} ms");
                    assert_near(after(&mut s, t).at(x, y), lit, 1, &m);
                }
                s.app
                    .update(Message::RangeMenu(crate::menus::range::Event::Open));
                assert!(s.app.range_menu().is_open(), "the range list open");
                s.frame();
                assert_near(after(&mut s, 200).at(x, y), lit, 1, "held 0.2 s");
                let faded = after(&mut s, 200);
                assert_near(faded.at(x, y), rest, 0, "faded under the range list");
            }
        }
    }

    /// The window size in help, part C: part f (the grip pressed and with its size list open)
    /// and the hover readout's plate over the grip.
    mod part_f {
        use std::sync::Arc;

        use iced::mouse::{self, Button};
        use iced::widget::{Canvas, canvas};
        use iced::{Length, Point, Rectangle};

        use crate::app::Message;

        use super::part_c1::{shot_at, shot_of, shot_of_bar};
        use super::{MODES, REF, Shell, Shot, assert_near, item, pal, probe_o};
        use crate::bar::draw::{GRIP_RADIUS, grip_plate};
        use crate::bar::highlight::Highlights;
        use crate::bar::layout::{Content, HELP, grip_mark};
        use crate::bar::{BarLook, BarState, Bars, GRIP, Output, Surface};
        use crate::bar_glyphs_product_tests::b2_routing::{Drive, bars};
        use crate::menus::context::{Laid, Target, items, place_in_app};
        use crate::menus::window_size;
        use crate::regions::Regions;
        use crate::scenes::bar_states::Strip;
        use crate::theme::Mode;

        /// The rectangle W − 21 … W × H − 22 … H at 1187 × 712.
        const GRIP_RECT: Rectangle = Rectangle {
            x: 1166.0,
            y: 690.0,
            width: 21.0,
            height: 22.0,
        };
        /// Inside the rectangle, clear of the mark and of the rounded corner.
        const IN: (u32, u32) = (1168, 708);
        /// The rectangle's top-left pixel (rounded 7: outside the fill) and its three square
        /// corners' pixels.
        const TOP_LEFT: (u32, u32) = (1166, 690);
        const SQUARE: [(u32, u32); 3] = [(1186, 690), (1186, 711), (1166, 711)];
        /// The readout's x of the built audit (W − 42): its plate reaches the grip's mark.
        const OVER: f32 = 1187.0 - 42.0;

        fn grip_rect() -> Rectangle {
            let r = window_size::grip(&Regions::PRODUCT, REF).expect("a grip");
            assert_eq!(r, GRIP_RECT, "the grip's rectangle");
            r
        }

        /// Every pixel `(x, y)` of a 1187 × 712 shot whose centre lies in `r`.
        fn pixels(r: Rectangle) -> impl Iterator<Item = (u32, u32)> {
            let w = REF.width as u32;
            (0..REF.height as u32)
                .flat_map(move |y| (0..w).map(move |x| (x, y)))
                .filter(move |&(x, y)| r.contains(Point::new(x as f32 + 0.5, y as f32 + 0.5)))
        }

        /// The product's bars with `look`, drawn with the press `shown` and no highlight, alone.
        fn strip(look: BarLook, shown: Option<Content>, mode: Mode) -> Shot {
            let bars = Bars(
                BarState::default(),
                Output::default(),
                Arc::from(""),
                &Regions::PRODUCT,
                look,
                Surface { mode, scale: 1.0 },
            );
            let s = Strip {
                bars,
                shown,
                width: REF.width,
                lit: Highlights::NONE,
                bottom: false,
            };
            let root = Canvas::new(s).width(Length::Fill).height(Length::Fill);
            shot_of(root.into(), REF, mode)
        }

        /// Pressed, and with its size list open, the grip's rectangle
        /// is `bar_item_open_fill` (`--c-chip-press`) — rounded 7 on its top-left corner only,
        /// square on the window's edges — with the mark unchanged over it in `ink_2`; nothing
        /// outside the rectangle changes. Both modes.
        #[test]
        fn the_grip_pressed_and_open() {
            let r = grip_rect();
            let open = BarLook {
                grip_open: true,
                ..BarLook::default()
            };
            for mode in MODES {
                let p = pal(mode);
                let rest = strip(BarLook::default(), None, mode);
                let cases = [
                    ("pressed", BarLook::default(), Some(GRIP)),
                    ("open", open, None),
                ];
                for (name, look, shown) in cases {
                    let f = strip(look, shown, mode);
                    let m = format!("{mode:?} {name}");
                    assert_near(f.at(IN.0, IN.1), p.bar_item_open_fill, 1, &m);
                    for (x, y) in SQUARE {
                        assert_near(f.at(x, y), p.bar_item_open_fill, 1, &format!("{m} {x}"));
                    }
                    let (x, y) = TOP_LEFT;
                    assert_eq!(f.at(x, y), rest.at(x, y), "{m}: top-left rounded");
                    // The mark's first dot, (13, 5) r 1.7 in its 16 box, covers this pixel whole.
                    let mark = grip_mark(REF);
                    let (x, y) = ((mark.x + 12.0) as u32, (mark.y + 4.0) as u32);
                    assert_near(f.at(x, y), p.ink_2, 1, &format!("{m}: the mark over it"));
                    for (x, y) in pixels(Rectangle::with_size(REF)) {
                        let inside = r.contains(Point::new(x as f32 + 0.5, y as f32 + 0.5));
                        let same = f.at(x, y) == rest.at(x, y);
                        assert!(same || inside, "{m}: ({x}, {y}) changed outside the grip");
                    }
                }
            }
        }

        /// Part f, the press area (b2's rule): a press in the grip's corner zone (beside
        /// its mark) shows the grip pressed while held there, not while held off it, and not
        /// after the release; the press still publishes the size list's opening and is
        /// captured (routing as before), and the grip's highlight is not drawn while pressed.
        #[test]
        fn the_grip_pressed_on_its_press_area() {
            let r = grip_rect();
            let beside = Point::new(r.x + r.width - 1.5, r.y + r.height - 1.5);
            let off = Point::new(r.x - 2.0, beside.y);
            let mut d = Drive::new(bars(BarState::default()));
            d.to(beside);
            d.mouse(mouse::Event::ButtonPressed(Button::Left));
            assert_eq!(d.last(), (Some("OpenWindowSize(Grip)"), true), "the press");
            assert_eq!(d.state.shown(), Some(GRIP), "pressed beside the mark");
            let lit = crate::bar::draw::highlights(&d.bars, d.state.shown(), d.state.clock());
            assert_eq!(
                lit.alpha(|k| k == GRIP),
                0.0,
                "pressed wins over pointed at"
            );
            d.to(off);
            assert_eq!(d.state.shown(), None, "held off the corner");
            d.to(beside);
            assert_eq!(d.state.shown(), Some(GRIP), "back on it");
            d.mouse(mouse::Event::ButtonReleased(Button::Left));
            assert_eq!(
                d.last(),
                (None, true),
                "the release: captured, nothing chosen"
            );
            assert_eq!(d.state.shown(), None, "released");
        }

        /// Review condition C-2, both ways: through the app, the grip is drawn open while its own
        /// size list (`Target::WindowSize`) is open, and `?` is not; with the `?` path's size
        /// list open (`Target::Help`) `?` is drawn open and the grip is not.
        #[test]
        fn the_grip_open_for_its_own_list_only() {
            let r = grip_rect();
            let mode = Mode::Dark;
            let p = pal(mode);
            let help_o = probe_o(item(HELP).block_rect(REF), 1.0);
            // The grip's list.
            let mut s = Shell::product(mode, 1.0);
            let rest = s.frame();
            s.move_to(Point::new(r.x + r.width - 1.5, r.y + r.height - 1.5));
            s.press();
            s.release();
            let target = s.app.context_menu().current().map(|o| o.target);
            assert!(matches!(target, Some(Target::WindowSize(_))), "{target:?}");
            assert!(s.app.bar_look().grip_open && !s.app.bar_state().help_open);
            let f = s.frame();
            assert_near(
                f.at(IN.0, IN.1),
                p.bar_item_open_fill,
                1,
                "the grip's list: grip",
            );
            assert_near(
                f.at(help_o.0, help_o.1),
                p.bar_chip,
                1,
                "the grip's list: `?`",
            );
            // The `?` path with its size list open.
            let mut s = Shell::product(mode, 1.0);
            s.move_to(crate::bar::layout::help_rect(s.app.regions(), REF).center());
            s.press();
            s.release();
            let target = s.app.context_menu().current().expect("`?` open").target;
            assert!(matches!(target, Target::Help(Some(_))), "{target:?}");
            let rows = items::rows(s.app.state(), target);
            let laid = Laid::on(&rows, s.app.regions());
            let at = rows.iter().position(|r| r.submenu().is_some());
            let at = at.expect("`Window size ▸`");
            let place = place_in_app(&s.app, &laid, Some(at), REF);
            let before = s.frame();
            s.move_to(place.rows(&laid)[at].center());
            let f = s.frame();
            let first = place.sub_rows(&laid)[0];
            let drawn = pixels(first).filter(|&(x, y)| f.at(x, y) != before.at(x, y));
            assert!(drawn.count() >= 20, "the size list drawn at {first:?}");
            assert!(s.app.bar_state().help_open && !s.app.bar_look().grip_open);
            assert_eq!(
                f.at(IN.0, IN.1),
                rest.at(IN.0, IN.1),
                "the `?` path: grip at rest"
            );
            let m = "the `?` path: `?`";
            assert_near(f.at(help_o.0, help_o.1), p.bar_item_open_fill, 1, m);
        }

        /// Through the app: with the pointer at
        /// x W − 42 the readout's plate reaches the grip and every pixel of it over the grip's
        /// rectangle equals the plate drawn alone (the display without the bars) — where the
        /// grip's mark would otherwise lie; at x W − 120 the plate does not reach the grip and
        /// the bars are told none. Both modes.
        #[test]
        fn fix_readout_over_grip_the_plate_whole() {
            let r = grip_rect();
            for mode in MODES {
                let mut s = Shell::product(mode, 1.0);
                s.move_to(Point::new(OVER, 400.0));
                let plate = s.app.bar_look().plate.expect("the plate reaches the grip");
                let f = s.frame();
                let meter = crate::meter::MeterDraw::default();
                let graph = crate::graph::view(s.app.state(), s.app.regions(), None, meter);
                let alone = shot_of(graph, REF, mode);
                let cut = plate.intersection(&r).expect("over the grip");
                let bare = shot_of_bar(bars(BarState::default()), REF, mode);
                let ground = bare.at(1150, 700);
                let mut marked = 0;
                for (x, y) in pixels(cut) {
                    let m = format!("{mode:?}: ({x}, {y}) on the plate");
                    assert_eq!(f.at(x, y), alone.at(x, y), "{m}");
                    marked += usize::from(bare.at(x, y) != ground);
                }
                assert!(
                    marked >= 4,
                    "{mode:?}: the mark lies under the plate ({marked} px)"
                );
                s.move_to(Point::new(REF.width - 120.0, 400.0));
                assert_eq!(s.app.bar_look().plate, None, "{mode:?}: x W − 120");
            }
        }

        /// The readout's plate at x W − 42 (the readout test's edges 1112.25 …
        /// 1175.25, H − 14 … H) and its corner radius (`--r-label` 4).
        const PLATE: (Rectangle, f32) = (
            Rectangle {
                x: 1112.25,
                y: 698.0,
                width: 63.0,
                height: 14.0,
            },
            4.0,
        );

        /// The signed distance of `p` from [`PLATE`]'s rounded outline (negative inside).
        fn plate_distance(p: Point) -> f32 {
            rounded_distance(PLATE.0, PLATE.1, p)
        }

        /// The signed distance of `p` from the outline of `rect` rounded `r` (negative inside).
        fn rounded_distance(rect: Rectangle, r: f32, p: Point) -> f32 {
            let c = rect.center();
            let (hx, hy) = (rect.width / 2.0 - r, rect.height / 2.0 - r);
            let (qx, qy) = ((p.x - c.x).abs() - hx, (p.y - c.y).abs() - hy);
            qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
        }

        fn ms(n: u64) -> std::time::Duration {
            std::time::Duration::from_millis(n)
        }

        /// The display alone (no bars) as the shell's app draws it, at `scale`.
        fn display_alone(s: &Shell, mode: Mode, scale: f32) -> Shot {
            let meter = crate::meter::MeterDraw::default();
            let graph = crate::graph::view(s.app.state(), s.app.regions(), None, meter);
            shot_at(graph, REF, mode, scale)
        }

        /// The bars alone: told the plate at
        /// x W − 42 ([`PLATE`]), the grip — at rest and open — draws no pixel wholly inside the
        /// plate's rounded outline (the canvas's ground shows), every pixel wholly outside it as
        /// without the plate (± 1 level on at most 16 pixels: the cut dot's rim, below) and every
        /// pixel off the grip exactly so; told one 78 px further
        /// left (it does not reach the grip), every pixel as without it. Both modes.
        #[test]
        fn fix_readout_over_grip_the_grip_leaves_the_plate_out() {
            let r = grip_rect();
            let mut s = Shell::product(Mode::Dark, 1.0);
            s.move_to(Point::new(OVER, 400.0));
            let plate = s.app.bar_look().plate.expect("the plate at W − 42");
            assert_eq!(plate, PLATE.0, "the readout's plate at x W − 42");
            let left = Rectangle {
                x: plate.x - 78.0,
                ..plate
            };
            let half_diagonal = std::f32::consts::FRAC_1_SQRT_2;
            for mode in MODES {
                for grip_open in [false, true] {
                    let look = |plate| BarLook {
                        grip_open,
                        plate,
                        ..BarLook::default()
                    };
                    let shot = |plate| {
                        let mut b = bars(BarState::default());
                        b.4 = look(plate);
                        b.5.mode = mode;
                        (shot_of_bar(b.clone(), REF, mode), b)
                    };
                    let (without, _) = shot(None);
                    let (with, b) = shot(Some(plate));
                    let m = format!("{mode:?} open {grip_open}");
                    let told = grip_plate(&b, REF).map(|p| (p.rect, p.radius));
                    assert_eq!(told, Some(PLATE), "{m}: the plate's outline");
                    let ground = without.at(1150, 700);
                    let (mut cut, mut rounded) = (0, 0);
                    for (x, y) in pixels(Rectangle::with_size(REF)) {
                        let c = Point::new(x as f32 + 0.5, y as f32 + 0.5);
                        let d = plate_distance(c);
                        let (got, want) = (with.at(x, y), without.at(x, y));
                        if !r.contains(c) {
                            assert_eq!(got, want, "{m}: ({x}, {y}) off the grip");
                        } else if d <= -half_diagonal {
                            assert_eq!(got, ground, "{m}: ({x}, {y}) on the plate");
                            cut += 1;
                        } else if d >= half_diagonal {
                            let near = got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 1);
                            assert!(near, "{m}: ({x}, {y}) {got:?} {want:?}");
                            rounded += usize::from(got != want);
                        }
                    }
                    assert!(cut > 0, "{m}: the plate over the grip");
                    // What may round one level: the rim of the dot the plate cuts (r 1.7, a 16-gon
                    // at scale 1, one edge pixel per chord). Its polygon lies on tiny-skia's own
                    // chords ([`fix_grip_plate_cut_the_dot_beside_the_arc`]), in floats where the
                    // rasteriser steps in fixed point. Measured 0 (no clip mask since rev 1).
                    assert!(rounded <= 16, "{m}: {rounded} px of the cut dot's rim");
                    let (far, b) = shot(Some(left));
                    assert_eq!(grip_plate(&b, REF), None, "{m}: 78 px left: not reached");
                    for (x, y) in pixels(r) {
                        assert_eq!(far.at(x, y), without.at(x, y), "{m}: ({x}, {y}) 78 px left");
                    }
                }
            }
        }

        /// [`PLATE`] alone, black on white, as the readout draws it (`Path::rounded_rectangle`,
        /// `graph::draw::readout::draw`): what the plate covers of each pixel, read from a shot.
        #[derive(Debug)]
        struct PlateAlone;

        impl canvas::Program<Message> for PlateAlone {
            type State = ();

            fn draw(
                &self,
                _: &(),
                renderer: &iced::Renderer,
                _: &iced::Theme,
                bounds: Rectangle,
                _: iced::mouse::Cursor,
            ) -> Vec<canvas::Geometry> {
                let mut frame = canvas::Frame::new(renderer, bounds.size());
                frame.fill_rectangle(Point::ORIGIN, bounds.size(), iced::Color::WHITE);
                let (rect, r) = PLATE;
                let radius = iced::border::Radius::from(r);
                let path = canvas::Path::rounded_rectangle(rect.position(), rect.size(), radius);
                frame.fill(&path, iced::Color::BLACK);
                vec![frame.into_geometry()]
            }
        }

        /// Through the app at
        /// scale 1 and 2, both modes: the readout at x W − 42 cuts the grip's middle-left dot
        /// (centre (1176, 702), r 1.7) by the plate's r 4 outline, not by its box grown to device
        /// pixels. Each probe `(device x, device y, k)` lies wholly in the dot; `k` is the share of
        /// it off the plate — beside the plate's straight edge 1175.25 (k 0.75 at scale 1, 0.5 at
        /// scale 2), beside its top-right arc (centre (1171.25, 702), the plate in the pixel
        /// ∫ (√(16 − t²) − 3.75) dt: k 0.792 at scale 1, 0.647 at scale 2), inside the plate
        /// (k 0). The frame is the display alone moved towards the dot's ink (the frame at the
        /// dot's centre) by the share the plate **as drawn** leaves ([`PlateAlone`]), ± 2 levels:
        /// the ink stops at the plate's drawn edge, no gap and no overlap. Beside the straight
        /// edge that share is `k` (± 0.01); beside the arc within 0.12 of it (the rasteriser lays
        /// the r 4 corner as chords up to 0.08 px inside the arc at scale 1, 0.154 device px at
        /// scale 2). Inside the plate the frame is the display alone, exactly.
        #[test]
        fn fix_grip_plate_cut_the_dot_beside_the_arc() {
            /// A probe pixel, its share `k` off the true outline, and how far the plate as drawn
            /// may leave from it.
            type Probe = (u32, u32, f32, f32);
            let probes: [(f32, [Probe; 3]); 2] = [
                (
                    1.0,
                    [
                        (1175, 702, 0.75, 0.01),
                        (1175, 701, 0.792, 0.12),
                        (1174, 702, 0.0, 0.0),
                    ],
                ),
                (
                    2.0,
                    [
                        (2350, 1404, 0.5, 0.01),
                        (2350, 1402, 0.647, 0.12),
                        (2349, 1404, 0.0, 0.0),
                    ],
                ),
            ];
            for mode in MODES {
                for (scale, probes) in probes {
                    let mut s = Shell::product(mode, scale);
                    s.move_to(Point::new(OVER, 400.0));
                    let f = s.frame();
                    let alone = display_alone(&s, mode, scale);
                    let plate = Canvas::new(PlateAlone)
                        .width(Length::Fill)
                        .height(Length::Fill);
                    let plate = shot_at(plate.into(), REF, mode, scale);
                    let centre = ((1176.0 * scale) as u32, (702.0 * scale) as u32);
                    let full = f.at(centre.0, centre.1);
                    let ground = alone.at(centre.0, centre.1);
                    for (x, y, k, leave) in probes {
                        let (got, under) = (f.at(x, y), alone.at(x, y));
                        let m = format!("{mode:?} × {scale}: ({x}, {y}) k {k}");
                        if k == 0.0 {
                            assert_eq!(plate.at(x, y), [0, 0, 0], "{m}: wholly on the plate");
                            assert_eq!(got, under, "{m}: inside the plate");
                            continue;
                        }
                        let off = plate.at(x, y)[0] as f32 / 255.0;
                        assert!((off - k).abs() <= leave, "{m}: the plate leaves {off}");
                        let want: [f32; 3] = std::array::from_fn(|i| {
                            under[i] as f32 + off * (full[i] - ground[i]) as f32
                        });
                        let near = got
                            .iter()
                            .zip(want)
                            .all(|(g, w)| (*g as f32 - w).abs() <= 2.0);
                        assert!(
                            near,
                            "{m}: {got:?}, want {want:?} ± 2 (off the plate {off})"
                        );
                    }
                }
            }
        }

        /// The plate's cut over a filled grip (its pointed-at hold: held 0.20 s after
        /// the pointer leaves it), through the app at scale 1 and 2, both modes: the plate's
        /// top-right corner reads rounded — a pixel in the plate's box but wholly outside its r 4
        /// arc (scale 1 (1174, 698), scale 2 (2348, 1396)) holds the grip's fill as with the
        /// plate away (± 1), a pixel wholly inside the arc (scale 1 (1172, 699), scale 2
        /// (2344, 1398)) the display alone, exactly.
        #[test]
        fn fix_grip_plate_cut_the_corner_over_a_filled_grip() {
            let probes = [
                (1.0, (1174, 698), (1172, 699)),
                (2.0, (2348, 1396), (2344, 1398)),
            ];
            for mode in MODES {
                for (scale, out, inside) in probes {
                    let m = format!("{mode:?} × {scale}");
                    let mut s = Shell::product(mode, scale);
                    s.move_to(Point::new(IN.0 as f32 + 0.5, IN.1 as f32 + 0.5));
                    s.frame();
                    s.clock += ms(100);
                    s.frame();
                    s.move_to(Point::new(REF.width - 120.0, 400.0));
                    s.clock += ms(20);
                    let away = s.frame();
                    s.move_to(Point::new(OVER, 400.0));
                    s.clock += ms(20);
                    let f = s.frame();
                    assert!(
                        s.app.bar_look().plate.is_some(),
                        "{m}: the plate over the grip"
                    );
                    let alone = display_alone(&s, mode, scale);
                    let (got, want) = (f.at(out.0, out.1), away.at(out.0, out.1));
                    assert_ne!(want, alone.at(out.0, out.1), "{m}: the grip filled, held");
                    let near = got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 1);
                    assert!(near, "{m}: {out:?} {got:?}, the fill {want:?} ± 1");
                    let at = |shot: &Shot| shot.at(inside.0, inside.1);
                    assert_eq!(at(&f), at(&alone), "{m}: {inside:?} inside the plate");
                }
            }
        }

        /// The grip filled (its hold), the
        /// plate at x W − 42 against the plate away, through the app at scales 1, 1.25, 1.75 and
        /// 2, both modes. At 1.25 and 1.75 the grip's rectangle lands on half device pixels
        /// (1166 × 1.25 = 1457.5, 690 × 1.25 = 862.5), where a clip mask (not antialiased) dropped
        /// the fill's half-covered top row and left column: the review measured (1475, 862) at
        /// 1.25 and (2065, 1207) at 1.75 go from the fill to the ground. Every device pixel over
        /// the grip wholly outside the plate holds the frame with the plate away, ± 1 level (the
        /// cut dots' polygons against the dots' quadratics); every one wholly inside it the
        /// display alone, exactly; the review's two pixels hold the fill.
        #[test]
        fn fix_small_48_rev1_the_grip_whole_at_fractional_scales() {
            let r = grip_rect();
            let probes = [(1.25, Some((1475, 862))), (1.75, Some((2065, 1207)))];
            let probes = [(1.0, None), probes[0], probes[1], (2.0, None)];
            for mode in MODES {
                for (scale, probe) in probes {
                    let m = format!("{mode:?} × {scale}");
                    let mut s = Shell::product(mode, scale);
                    s.move_to(Point::new(IN.0 as f32 + 0.5, IN.1 as f32 + 0.5));
                    s.frame();
                    s.clock += ms(100);
                    s.frame();
                    s.move_to(Point::new(REF.width - 120.0, 400.0));
                    s.clock += ms(20);
                    let away = s.frame();
                    s.move_to(Point::new(OVER, 400.0));
                    s.clock += ms(20);
                    let f = s.frame();
                    assert_eq!(s.app.bar_look().plate, Some(PLATE.0), "{m}: the plate");
                    let alone = display_alone(&s, mode, scale);
                    if let Some((x, y)) = probe {
                        let (got, want) = (f.at(x, y), away.at(x, y));
                        assert_ne!(want, alone.at(x, y), "{m}: ({x}, {y}) the fill, held");
                        let near = got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 1);
                        assert!(near, "{m}: ({x}, {y}) {got:?}, the fill {want:?} ± 1");
                    }
                    let half = std::f32::consts::FRAC_1_SQRT_2 / scale;
                    let x0 = (r.x * scale).floor() as u32;
                    // The shot's own edge (1187 × 1.75 = 2077.25 rounds to 2077 columns).
                    let height = f.rgba.len() as u32 / 4 / f.width;
                    let x1 = (((r.x + r.width) * scale).ceil() as u32).min(f.width);
                    let y0 = (r.y * scale).floor() as u32;
                    let y1 = (((r.y + r.height) * scale).ceil() as u32).min(height);
                    let (mut outside, mut inside) = (0, 0);
                    for y in y0..y1 {
                        for x in x0..x1 {
                            let c = Point::new((x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale);
                            let d = plate_distance(c);
                            let (got, want) = (f.at(x, y), away.at(x, y));
                            if d >= half {
                                let near = got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 1);
                                assert!(near, "{m}: ({x}, {y}) {got:?}, plate away {want:?}");
                                outside += 1;
                            } else if d <= -half {
                                assert_eq!(got, alone.at(x, y), "{m}: ({x}, {y}) on the plate");
                                inside += 1;
                            }
                        }
                    }
                    assert!(outside > 0 && inside > 0, "{m}: {outside} out, {inside} in");
                }
            }
        }

        /// The grip's hole is the plate clamped to the grip's rectangle for
        /// any plate that reaches it, H − 14 … H as the readout lays it: its right arc across the
        /// rectangle's left edge (right edge 1168), past the window's right edge (1190: the right
        /// arcs across it; 1200: wholly past it), and a plate 12 wide wholly inside the
        /// rectangle (all four arcs kept). The bars alone, the grip open, scales 1 and 1.25: every
        /// device pixel of the grip wholly inside the plate is the canvas's ground, every one
        /// wholly outside it as without the plate (± 1), and every pixel wholly off the grip
        /// exactly so.
        #[test]
        fn fix_small_48_rev1_the_hole_for_any_plate() {
            let r = grip_rect();
            let plate = |right: f32, width: f32| Rectangle {
                x: right - width,
                y: 698.0,
                width,
                height: 14.0,
            };
            let plates = [
                plate(1168.0, 63.0),
                plate(1190.0, 63.0),
                plate(1200.0, 63.0),
                plate(1182.0, 12.0),
            ];
            let mode = Mode::Dark;
            for scale in [1.0, 1.25] {
                let shot = |plate| {
                    let mut b = bars(BarState::default());
                    b.4 = BarLook {
                        grip_open: true,
                        plate,
                        ..BarLook::default()
                    };
                    b.5.mode = mode;
                    b.5.scale = scale;
                    let root = Canvas::new(b.clone())
                        .width(Length::Fill)
                        .height(Length::Fill);
                    (shot_at(root.into(), REF, mode, scale), b)
                };
                let (without, _) = shot(None);
                let at = |v: f32| (v * scale) as u32;
                let ground = without.at(at(1150.0), at(700.0));
                let height = without.rgba.len() as u32 / 4 / without.width;
                for rect in plates {
                    let m = format!("× {scale}, plate {rect:?}");
                    let (with, b) = shot(Some(rect));
                    let told = grip_plate(&b, REF).map(|p| (p.rect, p.radius));
                    assert_eq!(told, Some((rect, PLATE.1)), "{m}: reaches the grip");
                    let half = std::f32::consts::FRAC_1_SQRT_2 / scale;
                    let (mut inside, mut outside) = (0, 0);
                    for (x, y) in (0..height).flat_map(|y| (0..without.width).map(move |x| (x, y)))
                    {
                        let px = Rectangle {
                            x: x as f32 / scale,
                            y: y as f32 / scale,
                            width: 1.0 / scale,
                            height: 1.0 / scale,
                        };
                        let (got, want) = (with.at(x, y), without.at(x, y));
                        let d = rounded_distance(rect, PLATE.1, px.center());
                        if !px.intersects(&r) {
                            assert_eq!(got, want, "{m}: ({x}, {y}) off the grip");
                        } else if d <= -half {
                            assert_eq!(got, ground, "{m}: ({x}, {y}) on the plate");
                            inside += 1;
                        } else if d >= half {
                            let near = got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 1);
                            assert!(near, "{m}: ({x}, {y}) {got:?} {want:?}");
                            outside += 1;
                        }
                    }
                    assert!(inside > 0 && outside > 0, "{m}: {inside} in, {outside} out");
                }
            }
        }

        /// The cut is laid for fills — the grip's mark is three filled dots,
        /// no stroke.
        #[test]
        fn fix_grip_plate_cut_the_marks_ops() {
            use crate::glyphs::{GLYPH_STROKE, GLYPH_UNITS, GRIP, Op, StrokeRule, ops};
            let stroke = StrokeRule::PerUnits(GLYPH_STROKE, GLYPH_UNITS);
            let size = iced::Size::new(16.0, 16.0);
            let (ink, ground) = (iced::Color::BLACK, iced::Color::WHITE);
            let all: Vec<Op> = ops(&GRIP, Point::ORIGIN, size, stroke, ink, ground).collect();
            assert_eq!(all.len(), 3, "three dots");
            assert!(
                all.iter().all(|op| matches!(op, Op::Fill { .. })),
                "fills only"
            );
        }

        /// The grip's even-odd fill with the plate is exact while the plate
        /// lies below the rectangle's rounded corner — its top H − 14 (698 at 1187 × 712) at or
        /// under the arc's foot H − 22 + 7 (697). At every window size (a review's
        /// finding): heights 552 … 1600 in steps of 1/8 px, the plate as the display places
        /// it for the pointer at x W − 42 (`readout::place` on the app's layout) and the grip's
        /// rectangle on the rounded window — at least 0.5 px to spare (22 − 7 − 14 less the
        /// rounding's half pixel), exactly 0.5 where H ends in .5.
        #[test]
        fn fix_grip_plate_cut_below_the_grips_corner() {
            let mut s = Shell::product(Mode::Dark, 1.0);
            s.move_to(Point::new(OVER, 400.0));
            let plate = s.app.bar_look().plate.expect("the plate");
            assert_eq!(plate.y, 698.0, "the plate's top H − 14");
            let foot = grip_rect().y + GRIP_RADIUS.top_left;
            assert_eq!(foot, 697.0, "the grip's arc's foot H − 22 + 7");
            assert!(plate.y >= foot);
            let (regions, state) = (s.app.regions(), s.app.state());
            let mut least = f32::INFINITY;
            for step in 0..=(1600 - 552) * 8 {
                let window = iced::Size::new(REF.width, 552.0 + step as f32 / 8.0);
                let range = state.drawn_range();
                let layout = crate::graph::layout::Layout::new(window, regions, range, state.view);
                let x = f64::from(window.width) - 42.0;
                let (_, _, plate) = crate::graph::draw::readout::place(&layout, x).expect("plate");
                let grip = crate::menus::window_size::grip(regions, window).expect("grip");
                let spare = plate.y - (grip.y + GRIP_RADIUS.top_left);
                assert!(spare >= 0.5, "{window:?}: {spare} px under the foot");
                least = least.min(spare);
            }
            assert_eq!(least, 0.5, "the least room, where H ends in .5");
        }

        /// The window's bottom-right 240 × 120 of `f` (at scale 2: 480 × 240 device px) written
        /// to `dir/file` as a PNG.
        #[cfg(feature = "render")]
        fn write_corner(f: &Shot, dir: &std::ffi::OsStr, file: &str) {
            use crate::scenes::render::{Rendered, encode_png, write_png};
            let (w, h) = (480, 240);
            let (x0, y0) = (f.width - w, (f.rgba.len() as u32 / 4) / f.width - h);
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for y in y0..y0 + h {
                let i = ((y * f.width + x0) * 4) as usize;
                rgba.extend_from_slice(&f.rgba[i..i + (w * 4) as usize]);
            }
            let image = Rendered {
                width: w,
                height: h,
                rgba,
            };
            let png = encode_png(&image).expect("encode");
            let path = std::path::Path::new(dir).join(file.to_lowercase());
            write_png(&path, &png).expect("write");
        }

        /// The renders of the plate over the grip (`FS48_RENDER_DIR` set, with the `render`
        /// feature; nothing otherwise): the pointer at x W − 42, y 400, the readout's plate over
        /// the grip at rest, then over the grip filled (its hold: the pointer on the grip 100 ms,
        /// then at the readout 20 ms later) — the window's bottom-right 240 × 120 at scale 2,
        /// each mode.
        #[test]
        #[ignore = "a render hook: `--ignored`, the `render` feature and FS48_RENDER_DIR"]
        fn fix_small_48_renders() {
            #[cfg(feature = "render")]
            if let Some(dir) = std::env::var_os("FS48_RENDER_DIR") {
                for mode in MODES {
                    let mut s = Shell::product(mode, 2.0);
                    s.move_to(Point::new(OVER, 400.0));
                    let file = format!("fix-small-48-readout-over-grip-{mode:?}.png");
                    write_corner(&s.frame(), &dir, &file);
                    let mut s = Shell::product(mode, 2.0);
                    s.move_to(Point::new(IN.0 as f32 + 0.5, IN.1 as f32 + 0.5));
                    s.frame();
                    s.clock += ms(100);
                    s.frame();
                    s.move_to(Point::new(OVER, 400.0));
                    s.clock += ms(20);
                    let file = format!("fix-small-48-readout-over-filled-grip-{mode:?}.png");
                    write_corner(&s.frame(), &dir, &file);
                }
            }
        }

        /// The renders for the built audit (`WSIH_C_RENDER_DIR` set, with the `render` feature;
        /// nothing otherwise): the pointer at x W − 42, y 400, the readout's plate over the grip —
        /// the window's bottom-right 240 × 120 at scale 2, each mode.
        #[test]
        #[ignore = "a render hook: `--ignored`, the `render` feature and WSIH_C_RENDER_DIR"]
        fn window_size_in_help_c_renders() {
            #[cfg(feature = "render")]
            if let Some(dir) = std::env::var_os("WSIH_C_RENDER_DIR") {
                use crate::scenes::render::{Rendered, encode_png, write_png};
                for mode in MODES {
                    let mut s = Shell::product(mode, 2.0);
                    s.move_to(Point::new(OVER, 400.0));
                    let f = s.frame();
                    let (w, h) = (480, 240);
                    let (x0, y0) = (f.width - w, (f.rgba.len() as u32 / 4) / f.width - h);
                    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
                    for y in y0..y0 + h {
                        let i = ((y * f.width + x0) * 4) as usize;
                        rgba.extend_from_slice(&f.rgba[i..i + (w * 4) as usize]);
                    }
                    let image = Rendered {
                        width: w,
                        height: h,
                        rgba,
                    };
                    let png = encode_png(&image).expect("encode");
                    let file = format!("window-size-in-help-c-readout-over-grip-{mode:?}.png");
                    let path = std::path::Path::new(&dir).join(file.to_lowercase());
                    write_png(&path, &png).expect("write");
                }
            }
        }
    }
}

/// Part b2's routing guard (the slice's "Part b2", Q-F4; `on_mouse` and `Held` are not edited):
/// committed on b2's parent and passing there, then kept passing unedited by b2's code.
mod b2_routing {
    use std::sync::Arc;

    use iced::advanced::graphics::core::event;
    use iced::keyboard::{self, Modifiers};
    use iced::mouse::{self, Button, ScrollDelta};
    use iced::widget::canvas::{self, Event};
    use iced::{Point, Rectangle, Size};

    use crate::app::Message;
    use crate::bar::layout::{Content, Icon, Press, Readout, output_trigger};
    use crate::bar::{BarLook, BarState, Bars, BarsState, Output, Surface};
    use crate::regions::Regions;

    const REF: Size = Size::new(1187.0, 712.0);

    /// The product's bars showing `state` (the only place this module builds a [`Bars`]; b2 added
    /// its fifth field, the look, at rest).
    pub(super) fn bars(state: BarState) -> Bars {
        let name: Arc<str> = Arc::from(crate::preset::BUILT_IN);
        Bars(
            state,
            Output::default(),
            name,
            &Regions::PRODUCT,
            BarLook::default(),
            Surface::default(),
        )
    }

    /// `Bars::update` driven one event at a time, the cursor following the events as the shell's.
    pub(super) struct Drive {
        pub(super) bars: Bars,
        pub(super) state: BarsState,
        cursor: mouse::Cursor,
        /// Per event: the published message (a panel click without its instant) and whether the
        /// event was captured — never the redraw request.
        log: Vec<(Option<String>, bool)>,
        /// Per event: the redraw request (read by part b2's own tests, not by the guard).
        pub(super) redraws: Vec<iced::window::RedrawRequest>,
    }

    impl Drive {
        pub(super) fn new(bars: Bars) -> Self {
            Drive {
                bars,
                state: BarsState::default(),
                cursor: mouse::Cursor::Unavailable,
                log: Vec::new(),
                redraws: Vec::new(),
            }
        }
        pub(super) fn send(&mut self, event: Event) {
            match event {
                Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    self.cursor = mouse::Cursor::Available(position);
                }
                Event::Mouse(mouse::Event::CursorLeft) => self.cursor = mouse::Cursor::Unavailable,
                _ => {}
            }
            let bounds = Rectangle::with_size(REF);
            let action = canvas::Program::<Message>::update(
                &self.bars,
                &mut self.state,
                &event,
                bounds,
                self.cursor,
            );
            let (entry, redraw) =
                action.map_or(((None, false), iced::window::RedrawRequest::Wait), |a| {
                    let (message, redraw, status) = a.into_inner();
                    let captured = status == event::Status::Captured;
                    ((message.map(describe), captured), redraw)
                });
            self.log.push(entry);
            self.redraws.push(redraw);
        }
        /// The last event's entry: its message and whether it was captured.
        pub(super) fn last(&self) -> (Option<&str>, bool) {
            let (m, c) = self.log.last().expect("an event");
            (m.as_deref(), *c)
        }
        pub(super) fn mouse(&mut self, e: mouse::Event) {
            self.send(Event::Mouse(e));
        }
        pub(super) fn to(&mut self, p: Point) {
            self.mouse(mouse::Event::CursorMoved { position: p });
        }
        fn click(&mut self, p: Point) {
            self.to(p);
            self.mouse(mouse::Event::ButtonPressed(Button::Left));
            self.mouse(mouse::Event::ButtonReleased(Button::Left));
        }
        fn modifiers(&mut self, m: Modifiers) {
            self.send(Event::Keyboard(keyboard::Event::ModifiersChanged(m)));
        }
        fn wheel(&mut self) {
            let delta = ScrollDelta::Lines { x: 0.0, y: 1.0 };
            self.mouse(mouse::Event::WheelScrolled { delta });
        }
        /// A frame at `at` (the shell's redraw pass; the synthetic clock).
        pub(super) fn frame(&mut self, at: std::time::Instant) {
            self.send(Event::Window(iced::window::Event::RedrawRequested(at)));
        }
    }

    fn describe(m: Message) -> String {
        match m {
            Message::HoverPanel(crate::hoverpanel::Event::Click { which, .. }) => {
                format!("Panel({which:?})")
            }
            other => format!("{other:?}"),
        }
    }

    /// One sequence over every press box of table B1 (its centre), the output trigger's outer
    /// columns, a press moved off, the output drag (Shift for part, out of the bar and the
    /// window, released outside), the Ctrl reset, wheels, a right press, a leave with a press
    /// held and a press on the display; undo lit, redo and Copy dim. Every point is the
    /// product layout's; the expected list is what `on_mouse` gives at b2's parent.
    #[test]
    fn bar_routing_unchanged() {
        crate::theme::load_fonts();
        let state = BarState {
            can_undo: true,
            ..BarState::default()
        };
        let regions = &Regions::PRODUCT;
        let mut d = Drive::new(bars(state));
        let centre = |r: Rectangle| r.center();
        let press_boxes: Vec<Point> = (regions.bar.items.iter())
            .filter(|i| i.press != Press::None)
            .map(|i| centre(i.hit_rect(REF)))
            .collect();
        for &p in &press_boxes {
            d.click(p);
        }
        let trigger = output_trigger(regions, REF);
        let y = trigger.center_y();
        d.click(Point::new(trigger.x + 0.5, y));
        d.click(Point::new(trigger.x + trigger.width - 0.5, y));
        let item = |c: Content| (regions.bar.items.iter()).find(|i| i.content == c);
        let hit = |c: Content| centre(item(c).expect("an item").hit_rect(REF));
        let (undo, redo) = (
            hit(Content::Icon(Icon::Undo)),
            hit(Content::Icon(Icon::Redo)),
        );
        // A press moved off its item and back, released on another: no click.
        d.to(undo);
        d.mouse(mouse::Event::ButtonPressed(Button::Left));
        d.to(redo);
        d.to(undo);
        d.to(redo);
        d.mouse(mouse::Event::ButtonReleased(Button::Left));
        // The output drag.
        let gain = hit(Content::Readout(Readout::OutputGain));
        let up = |px: f32| Point::new(gain.x, gain.y - px);
        d.to(gain);
        d.wheel();
        d.mouse(mouse::Event::ButtonPressed(Button::Left));
        d.to(up(2.0));
        d.to(up(10.0));
        d.wheel();
        d.modifiers(Modifiers::SHIFT);
        d.to(up(20.0));
        d.modifiers(Modifiers::empty());
        d.to(Point::new(gain.x, gain.y + 300.0));
        d.mouse(mouse::Event::CursorLeft);
        d.to(up(100.0));
        d.mouse(mouse::Event::ButtonReleased(Button::Left));
        // The Ctrl reset, and a Ctrl press on 100%.
        d.modifiers(Modifiers::COMMAND);
        d.click(gain);
        d.click(hit(Content::Readout(Readout::GainScale)));
        d.modifiers(Modifiers::empty());
        // A right press on undo, a leave with a left press held, a press on the display.
        d.to(undo);
        d.mouse(mouse::Event::ButtonPressed(Button::Right));
        d.mouse(mouse::Event::ButtonReleased(Button::Right));
        d.mouse(mouse::Event::ButtonPressed(Button::Left));
        d.mouse(mouse::Event::CursorLeft);
        d.to(undo);
        d.mouse(mouse::Event::ButtonReleased(Button::Left));
        d.click(Point::new(undo.x, undo.y + 300.0));
        d.wheel();

        let got: Vec<(Option<&str>, bool)> =
            (d.log.iter()).map(|(m, c)| (m.as_deref(), *c)).collect();
        // N: nothing published, not captured; C: captured, nothing published; p: published and
        // captured.
        const N: (Option<&str>, bool) = (None, false);
        const C: (Option<&str>, bool) = (None, true);
        const fn p(m: &'static str) -> (Option<&'static str>, bool) {
            (Some(m), true)
        }
        #[rustfmt::skip] // One row per gesture, as the sequence above.
        let want = [
            // Each press box: move, press, release (table B1's order, the mark skipped; the light /
            // dark button first).
            N, C, p("FlipMode"),
            N, C, p("Undo"),
            N, C, C, // redo, dim
            N, C, p("PreviousPreset"),
            N, p("OpenPresets"), C, // the preset name
            N, C, p("NextPreset"),
            N, C, p("SavePreset"),
            N, C, p("SwitchSlot"),
            N, C, C, // Copy, dim
            N, C, p("Panel(Analyzer)"),
            N, C, p("Panel(Output)"),
            N, C, p("Panel(Output)"),
            N, C, p("Output(ToggleBypass)"),
            N, p("OpenHelp"), C,
            N, p("OpenWindowSize(Grip)"), C, // the grip's mark: the size list
            // The trigger's outer columns: on the output block's press areas since
            // A click.
            N, C, p("Panel(Output)"),
            N, C, p("Panel(Output)"),
            // Undo pressed, moved off and back and off, released on redo.
            N, C, N, N, N, C,
            // The output drag.
            N, N, C, C, p("Output(DragStart(1.0))"), C, N, p("Output(DragTo(1.1))"), N,
            p("Output(DragTo(-30.9))"), N, p("Output(DragTo(9.1))"), p("Output(DragEnd)"),
            // Ctrl: the reset; 100%.
            N, N, p("Output(Reset)"), C, N, p("Output(Depth(Reset))"), C, N,
            // Right press; a left press, the leave, its release.
            N, C, C, C, N, N, N,
            // The display; a wheel.
            N, N, N,
            N,
        ];
        assert_eq!(got, want, "{} events", got.len());
        assert_eq!(d.last(), N, "the last wheel passes through");
    }
}
