//! Bar drawing: on a layout whose bars are one top strip (`Capture::TopStrip`, the product),
//! that strip's ground and every item's rounded block (at rest; pressed, open, bypass on; the
//! reference's bars draw no ground) — then every [`Item`] of a layout's table
//! (`Regions::bar`): text in [`TEXT_FACE`] at the cap-height rule, SauceEQ's own 1.5 px line
//! icons and the logo (the reference) or the wordmark (the product). Positions only from
//! [`super::layout`].

use std::sync::PoisonError;

use iced::advanced::graphics::text::cosmic_text::{Buffer, Metrics};
use iced::advanced::graphics::text::{font_system, to_attributes, to_shaping};
use iced::alignment::Vertical;
use iced::widget::canvas::path::Builder;
use iced::widget::canvas::{Fill, Frame, Path, Stroke, Style, Text, fill};
use iced::widget::text::{Alignment, LineHeight, Shaping};
use iced::{Color, Font, Pixels, Point, Rectangle, Size, Vector};

use super::highlight::{Clock, Highlights};
use super::layout::{
    ANALYZER_VALUE, COPY, COPY_ARROW_BOX, COPY_GAP, Capture, Content, GLYPH_BOX, HELP, HELP_TEXT,
    Icon, Item, LIGHT_DARK_MARK, Readout, SAVE, SAVE_TEXT, SLOT_LIVE, SLOT_OTHER, TAG_MARKS,
    TEXT_ROWS, Tone, ab_segments, analyzer_insides, fit_name, grip_mark, output_insides,
    preset_name_room,
};
use super::output::{gain_scale_text, output_gain_text};
use super::{BarLook, BarState, Bars, Output, Sources, Surface, same_press};
use crate::backend::SlotLetter;
use crate::chrome;
use crate::glyphs::{
    self, GLYPH_STROKE, GLYPH_UNITS, Glyph, OWN_STROKE, SUN_RAY, SUN_RAY_UNITS, StrokeRule,
    TAG_MARK_STROKE, TAG_MARK_UNITS,
};
use crate::graph::draw::readout;
use crate::graph::draw::scales::{CAP_HEIGHT_EM, text_size};
use crate::hoverpanel::Which;
use crate::menus::window_size;
use crate::regions::Regions;
use crate::theme::{self, Mode};

/// The bars' text face, Nunito 750 (`--fw-bar`): every bar text is drawn
/// in it, the preset name included; the product's measure of the preset name reads it
/// (`Regions::PRODUCT.text.preset_face`).
pub const TEXT_FACE: Font = theme::FONT;
/// The bars' text size, px: `--fs-bar` 12 ([`TEXT_ROWS`]); the product's measure of the preset name
/// reads it (`Regions::PRODUCT.text.preset_px`).
pub const TEXT_PX: f32 = text_size(TEXT_ROWS);

/// Icon stroke width (visual-language §6).
pub const ICON_STROKE: f32 = 1.5;
/// Wordmark rows: `--fs-mark` 16 px as a rows constant, so
/// `text_size(WORDMARK_ROWS)` is 16 px; its line box from [`WORDMARK_CAP_TOP`], the drop's bottom
/// on its baseline (the rule unchanged).
pub const WORDMARK_ROWS: f32 = 16.0 * CAP_HEIGHT_EM;
/// Wordmark cap top row: the cap box centred on the tab's vertical middle (rows 4.5–35.5).
pub const WORDMARK_CAP_TOP: f32 = 12.0;
/// The wordmark's face, Fredoka 600 (`--fw-mark`).
pub const WORDMARK_FACE: Font = theme::FONT_MARK;
/// The radius of every product bar block (`--r-chip` 7).
pub const BLOCK_RADIUS: f32 = 7.0;
/// The radius of a mode tag and of the live A / B segment (`--r-seg` 5).
pub const MODE_RADIUS: f32 = 5.0;
/// The grip's pointed-at rectangle's corners: [`BLOCK_RADIUS`] on its top-left only,
/// square where it meets the window's edges.
pub const GRIP_RADIUS: iced::border::Radius = iced::border::Radius {
    top_left: BLOCK_RADIUS,
    top_right: 0.0,
    bottom_right: 0.0,
    bottom_left: 0.0,
};
const _: () = assert!(MODE_RADIUS == 5.0, "--r-seg 5");
/// A rounded rectangle of the product's drawing: its rectangle and corner radius, px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rounded {
    /// The rectangle (edges, px).
    pub rect: Rectangle,
    /// The corner radius on all four corners, px.
    pub radius: f32,
}

impl Rounded {
    /// Its path, as `Path::rounded_rectangle` lays it (the readout's plate's own).
    #[must_use]
    pub fn path(self) -> Path {
        Path::new(|b| self.add_to(b))
    }

    /// Adds its outline to `b` (one closed contour).
    pub fn add_to(self, b: &mut Builder) {
        let radius = iced::border::Radius::from(self.radius);
        b.rounded_rectangle(self.rect.position(), self.rect.size(), radius);
    }
}
/// The product's wordmark, split at its brand block: the word in `ink`, then the
/// word on the brand block.
pub const WORDMARK_TEXT: (&str, &str) = ("Sauce", "EQ");
/// The tracking after each letter of the first word, px (`--ls-mark` 0.1).
pub const WORDMARK_TRACKING: f32 = 0.1;
/// The `EQ` block from the mark's top-left (the font's plain advances): x `Sauce` 43.38 + 5 ×
/// 0.1 + `--sz-mark-gap` 3 = 46.88, `--sz-mark-pad-x` 5 + `EQ` 22.43 + 5 = 32.43 wide,
/// `--fs-mark` 16 + 2 × `--sz-mark-pad-y` 2 = 20 high, `--r-mark` 6. Never a shaper's width.
pub const WORDMARK_BLOCK: Rounded = Rounded {
    rect: Rectangle {
        x: 46.88,
        y: 0.0,
        width: 32.43,
        height: 20.0,
    },
    radius: 6.0,
};
/// The `EQ` text's inset in its block, px (`--sz-mark-pad-x` 5, `--sz-mark-pad-y` 2).
pub const WORDMARK_INSET: (f32, f32) = (5.0, 2.0);
/// The wordmark's size and line box, px (`--fs-mark` 16, line height 1).
pub const WORDMARK_PX: f32 = 16.0;
const _: () = assert!(
    BLOCK_RADIUS == 7.0 && WORDMARK_BLOCK.radius == 6.0 && WORDMARK_TRACKING == 0.1,
    "--r-chip 7 and --r-mark 6, --ls-mark 0.1"
);
const _: () = assert!(
    WORDMARK_PX + 2.0 * WORDMARK_INSET.1 == WORDMARK_BLOCK.rect.height,
    "the EQ block is the line box and its insets: 16 + 2 × 2"
);
/// The `?`'s size and line box, px (`--fs-help` 14).
pub const HELP_GLYPH: f32 = 14.0;
/// The `?`'s face, Fredoka 700 (`--fw-help`).
pub const HELP_FACE: Font = theme::FONT_HELP;
/// The analyzer mark's ink centre row in its unit box, units (the bars span rows 3 …
/// 13): the row put on the block's middle row.
pub const ANALYZER_INK_CENTRE_Y: f32 = 8.0;
const _: () = assert!(HELP_GLYPH == 14.0 && ANALYZER_INK_CENTRE_Y == 8.0);
/// Flame-drop glyph size (width, height), its bottom on the wordmark baseline.
pub const DROP_SIZE: (f32, f32) = (13.0, 19.0);
/// Gap between the glyph and the wordmark, px.
pub const DROP_GAP: f32 = 5.0;
/// The two slots' letters as the product draws them (the A / B switch's letters and
/// the slot copy's `A→B` / `B→A`), A's first.
pub const SLOT_LETTERS: [&str; 2] = ["A", "B"];
/// Each preset wedge's ink centre in its 16-unit box, units (the path's extent grown
/// by half the 2.2 stroke on every side — ‹ 5.0 … 10.4 and › 5.6 … 11.0 across, both 4.1 … 11.9
/// down): the point centred on the slot, 0.3 off the box's centre across.
pub const WEDGE_INK_CENTRE: [(f32, f32); 2] = [(7.7, 8.0), (8.3, 8.0)];

/// Colour of a tone.
#[must_use]
pub fn colour(tone: Tone) -> Color {
    match tone {
        Tone::Normal => theme::palette().bar_text,
        Tone::Dim => theme::palette().bar_text_dim,
        Tone::Modified => theme::palette().bar_text_modified,
        Tone::Disabled => theme::palette().bar_text_disabled,
        Tone::Active => theme::palette().bypass_on,
    }
}

/// Both bars of `bars` at `window`: the items of its regions, the stateful items as its
/// [`BarState`] and [`Output`] light them, the output texts showing its output, the preset-name
/// item showing its name ([`preset_name_text`]); on the product's strip also its
/// [`BarLook`](super::BarLook) and the press `shown`. The frame is
/// rasterised at its [`Surface`]'s scale: the blocks drawn by their exact
/// coverage (the `EQ` block, the mode tags, the live A / B segment) lay their partial columns per
/// device pixel of it (iced's `canvas::Program::draw` carries no scale; the app records it). The
/// product's blocks take the pointed-at highlights `lit` ([`highlights`]).
pub fn bars(
    frame: &mut Frame,
    window: Size,
    bars: &Bars,
    shown: Option<Content>,
    lit: &Highlights,
) {
    let Bars(state, output, preset, regions, look, surface) = bars;
    let (preset, regions): (&str, &Regions) = (preset, regions);
    match regions.bar.capture {
        // The product's strip: one rectangle 0, 0, W, `rows` in the
        // bar's ground, instead of the top bar and the bottom block — opaque, square, no edge —
        // then every item's block on it (b2).
        Capture::TopStrip { rows } => {
            let strip = Size::new(window.width, rows);
            frame.fill_rectangle(Point::ORIGIN, strip, theme::palette().bar_bg);
            let steps = Steps { look: *look, shown };
            blocks(frame, regions, window, (state, output), steps, lit);
        }
        // The reference layout's bars (test equipment): no ground of their own, only
        // the items below.
        Capture::BottomStrip { .. } => {
            // The Help item while its menu is open: SauceEQ's own pressed backing under its text
            // (theme tokens). The reference's only: the product draws
            // its `?` block open instead ([`blocks`]).
            if state.help_open {
                let r = super::layout::help_rect(regions, window);
                let radius = iced::border::Radius::from(theme::BAR_ITEM_OPEN_RADIUS);
                let backing = Path::rounded_rectangle(r.position(), r.size(), radius);
                frame.fill(&backing, theme::palette().bar_item_open_fill);
            }
        }
    }
    let live = (
        output,
        preset,
        state.active_slot,
        (look.freeze, look.sources),
    );
    let strip = matches!(regions.bar.capture, Capture::TopStrip { .. });
    for item in regions.bar.items {
        // The product's grip: [`grip`], below.
        if strip && item.content == super::GRIP {
            continue;
        }
        let tone = item.tone.tone(state, output);
        draw_item(frame, regions, item, window, tone, live, *surface);
    }
    // The grip last: nothing lies under it in this frame. With the readout's plate over it, the
    // grip leaves the plate's part of its rectangle out ([`grip`]).
    if strip {
        grip(frame, window, bars, shown, lit);
    }
}

/// The product's grip of `bars` at `window` with the press `shown` and the highlights
/// `lit`: its rectangle open or pointed at ([`grip_block`]), then its mark, in the bars' own frame
/// (no clip). While the readout's plate reaches it ([`grip_plate`]) a paint the
/// plate reaches is drawn without the plate's rounded rectangle — the plate's own outline, r 4
/// (the plate's outline over the grip's): the rectangle's fill by [`grip_block`], a mark dot
/// by [`fill_without`]; every other one as without the plate.
pub fn grip(
    frame: &mut Frame,
    window: Size,
    bars: &Bars,
    shown: Option<Content>,
    lit: &Highlights,
) {
    let Bars(state, output, _, regions, look, surface) = bars;
    let plate = grip_plate(bars, window);
    let steps = Steps { look: *look, shown };
    let item = regions.bar.items.iter().find(|i| i.content == super::GRIP);
    let open = item.is_some_and(|i| steps.stepped(i, state));
    grip_block(frame, regions, window, lit, open, plate);
    // The mark's 16 box at (W − 19, H − 20), no block of its own, in [`grip_ink`].
    let r = grip_mark(window);
    let (at, size) = (r.position(), r.size());
    let ink = grip_ink(output.bypass, surface.mode);
    let stroke = StrokeRule::PerUnits(GLYPH_STROKE, GLYPH_UNITS);
    let ground = theme::palette().bar_bg;
    let outline = plate.map(|p| outline(&p.path(), surface.scale));
    for op in glyphs::ops(&glyphs::GRIP, at, size, stroke, ink, ground) {
        // The grip's ops are fills (`fix_grip_plate_cut_the_marks_ops`); a stroke is drawn whole.
        let cut = match (&op, &outline) {
            (glyphs::Op::Fill { path, .. }, Some(plate)) => Cut::of(path, plate, surface.scale),
            _ => None,
        };
        match (cut, op) {
            (Some(cut), glyphs::Op::Fill { colour, .. }) => fill_without(frame, &cut, colour),
            (_, op) => op.paint(frame),
        }
    }
}

/// The flattening tolerance of a cubic in [`outline`], logical px (no dot
/// or plate holds one): 0.01 device px at scale 2, below one level of coverage.
const CUT_TOLERANCE: f32 = 0.005;

/// A mark dot the plate reaches: the dot as a polygon and the part of it inside the plate (the
/// dot clipped to the plate's convex outline, so its edges along the dot are the dot's own).
struct Cut {
    dot: Vec<Point>,
    inside: Vec<Point>,
}

impl Cut {
    /// The cut of the filled `path` (convex: a mark dot) by `plate`'s outline at `scale`
    /// ([`outline`]); `None` where the plate does not reach it.
    fn of(path: &Path, plate: &[Point], scale: f32) -> Option<Self> {
        // A dot the plate's outline does not reach by its box needs no polygon.
        let (low, high) = bounds(plate)?;
        let (dot_low, dot_high) = bounds_of(path)?;
        let apart = dot_high.x <= low.x || dot_low.x >= high.x;
        if apart || dot_high.y <= low.y || dot_low.y >= high.y {
            return None;
        }
        let dot = outline(path, scale);
        let inside = clip_convex(&dot, plate);
        (area(&inside) > 0.0).then_some(Cut { dot, inside })
    }
}

/// Fills `cut`'s dot without its part inside the plate, in `colour`: the dot and that part as
/// one even-odd path (nothing where the plate covers the whole dot).
fn fill_without(frame: &mut Frame, cut: &Cut, colour: Color) {
    if area(&cut.inside) >= area(&cut.dot) {
        return;
    }
    let polygon = |b: &mut Builder, points: &[Point]| {
        let mut points = points.iter();
        if let Some(&first) = points.next() {
            b.move_to(first);
            points.for_each(|&p| b.line_to(p));
            b.close();
        }
    };
    let path = Path::new(|b| {
        polygon(b, &cut.dot);
        polygon(b, &cut.inside);
    });
    frame.fill(&path, even_odd(colour));
}

/// `path`'s first contour as a polygon at `scale` device px per logical px, its curves cut into
/// the chords the canvas's rasteriser (tiny-skia) draws them with: each quadratic cut at its
/// vertical extremum, then into 2^shift equal steps of t ([`raster_steps`]). So the polygon's
/// edges along a dot or along the plate's corners are the very edges the dot drawn whole and the
/// plate drawn by the display are filled by, and the cut's pixels complement theirs — exactly on
/// the tiny-skia renderer (the harness; [`raster_steps`] follows tiny-skia 0.11's private rule, and
/// the ± 1 / ± 2 tests catch a bump that moves it), within the tessellation tolerance on wgpu (the
/// plug-in window: lyon, MSAA). A cubic (none in a dot or the plate: both are laid from arcs as
/// quadratics) within [`CUT_TOLERANCE`].
fn outline(path: &Path, scale: f32) -> Vec<Point> {
    use iced::widget::canvas::path::lyon_path::Event;
    use iced::widget::canvas::path::lyon_path::geom::CubicBezierSegment;
    let point = |p: LyonPoint| Point::new(p.x, p.y);
    let mut points = Vec::new();
    for event in path.raw().iter() {
        match event {
            Event::Begin { at } => points.push(point(at)),
            Event::Line { to, .. } => points.push(point(to)),
            Event::Quadratic { from, ctrl, to } => {
                for [a, c, b] in monotonic(point(from), point(ctrl), point(to)) {
                    let n = raster_steps([a, c, b], scale);
                    let at = |t: f32| {
                        let u = 1.0 - t;
                        let w = [u * u, 2.0 * u * t, t * t];
                        Point::new(
                            w[0] * a.x + w[1] * c.x + w[2] * b.x,
                            w[0] * a.y + w[1] * c.y + w[2] * b.y,
                        )
                    };
                    points.extend((1..=n).map(|k| at(k as f32 / n as f32)));
                }
            }
            Event::Cubic {
                from,
                ctrl1,
                ctrl2,
                to,
            } => {
                let cubic = CubicBezierSegment {
                    from,
                    ctrl1,
                    ctrl2,
                    to,
                };
                cubic.for_each_flattened(CUT_TOLERANCE, &mut |s| points.push(point(s.to)));
            }
            Event::End { .. } => break,
        }
    }
    points
}

/// A lyon point (the canvas path's own).
type LyonPoint = iced::widget::canvas::path::lyon_path::math::Point;

/// The quadratic `a`, `c`, `b` as the rasteriser takes it: cut at its vertical extremum where
/// one lies inside it (tiny-skia's `chop_quad_at_y_extrema`, the extremum's y laid on both
/// halves), else whole.
fn monotonic(a: Point, c: Point, b: Point) -> impl Iterator<Item = [Point; 3]> {
    let denom = a.y - 2.0 * c.y + b.y;
    let t = (a.y - c.y) / denom;
    let halves = if denom != 0.0 && t > 0.0 && t < 1.0 {
        let (ac, cb) = (lerp(a, c, t), lerp(c, b, t));
        let mid = lerp(ac, cb, t);
        let (ac, cb) = (Point::new(ac.x, mid.y), Point::new(cb.x, mid.y));
        [Some([a, ac, mid]), Some([mid, cb, b])]
    } else {
        [Some([a, c, b]), None]
    };
    halves.into_iter().flatten()
}

/// The point a share `t` of the way from `p` to `q`.
fn lerp(p: Point, q: Point, t: f32) -> Point {
    Point::new(p.x + (q.x - p.x) * t, p.y + (q.y - p.y) * t)
}

/// The box of `points`: its least and greatest corner; `None` for no points.
fn bounds(points: &[Point]) -> Option<(Point, Point)> {
    let first = *points.first()?;
    Some(points.iter().fold((first, first), |(low, high), p| {
        let low = Point::new(low.x.min(p.x), low.y.min(p.y));
        (low, Point::new(high.x.max(p.x), high.y.max(p.y)))
    }))
}

/// The box of `path`'s points, control points included (so it holds the path); `None` for an
/// empty path.
fn bounds_of(path: &Path) -> Option<(Point, Point)> {
    use iced::widget::canvas::path::lyon_path::Event;
    let point = |p: LyonPoint| Point::new(p.x, p.y);
    let mut found: Option<(Point, Point)> = None;
    let mut add = |p: LyonPoint| {
        let p = point(p);
        found = Some(match found {
            None => (p, p),
            Some((low, high)) => (
                Point::new(low.x.min(p.x), low.y.min(p.y)),
                Point::new(high.x.max(p.x), high.y.max(p.y)),
            ),
        });
    };
    for event in path.raw().iter() {
        match event {
            Event::Begin { at } => add(at),
            Event::Line { to, .. } => add(to),
            Event::Quadratic { ctrl, to, .. } => [ctrl, to].into_iter().for_each(&mut add),
            Event::Cubic {
                ctrl1, ctrl2, to, ..
            } => [ctrl1, ctrl2, to].into_iter().for_each(&mut add),
            Event::End { .. } => {}
        }
    }
    found
}

/// The steps tiny-skia's antialiased fill cuts the monotonic quadratic `q` into at `scale`
/// (`QuadraticEdge::new2` with `diff_to_shift`): the control point's offset from the chord's
/// middle, in 1/64 of a 4× supersampled device pixel, measured `max + min / 2`, gives the shift;
/// 2^shift steps, 2 … 64. A rasteriser rule, not a look value.
fn raster_steps(q: [Point; 3], scale: f32) -> u32 {
    /// The supersampling shift (4×) and the 1/64 fixed point of tiny-skia's edges.
    const SHIFT_AA: i32 = 2;
    let unit = (1 << (SHIFT_AA + 6)) as f32 * scale;
    let fixed = |v: f32| (v * unit) as i32;
    let (x, y) = (q.map(|p| fixed(p.x)), q.map(|p| fixed(p.y)));
    let dx = ((x[1] << 1) - x[0] - x[2]) >> 2;
    let dy = ((y[1] << 1) - y[0] - y[2]) >> 2;
    let (dx, dy) = (dx.abs(), dy.abs());
    let cheap = dx.max(dy) + (dx.min(dy) >> 1);
    let dist = (cheap + (1 << 4)) >> (3 + SHIFT_AA);
    let shift = (32 - dist.leading_zeros() as i32) >> 1;
    1 << shift.clamp(1, 6)
}

/// The absolute area of `polygon`.
fn area(polygon: &[Point]) -> f32 {
    signed_area(polygon).abs()
}

/// The shoelace area of `polygon` (positive clockwise on the canvas, y down).
fn signed_area(polygon: &[Point]) -> f32 {
    let n = polygon.len();
    let twice: f32 = (0..n)
        .map(|i| {
            let (p, q) = (polygon[i], polygon[(i + 1) % n]);
            p.x * q.y - q.x * p.y
        })
        .sum();
    twice / 2.0
}

/// `subject` clipped to the convex polygon `clip` (Sutherland–Hodgman): the part of `subject`
/// inside `clip`, empty where they do not meet.
fn clip_convex(subject: &[Point], clip: &[Point]) -> Vec<Point> {
    let orient = signed_area(clip).signum();
    // Two buffers, swapped per edge: the polygon so far and the one this edge leaves.
    let mut out = subject.to_vec();
    let mut input = Vec::with_capacity(out.len() * 2);
    for (i, &a) in clip.iter().enumerate() {
        let b = clip[(i + 1) % clip.len()];
        if out.is_empty() {
            break;
        }
        if a == b {
            continue;
        }
        let side = |p: Point| orient * ((b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x));
        std::mem::swap(&mut input, &mut out);
        out.clear();
        for (j, &p) in input.iter().enumerate() {
            let q = input[(j + 1) % input.len()];
            let (sp, sq) = (side(p), side(q));
            if sp >= 0.0 {
                out.push(p);
            }
            if (sp >= 0.0) != (sq >= 0.0) {
                let t = sp / (sp - sq);
                out.push(Point::new(p.x + t * (q.x - p.x), p.y + t * (q.y - p.y)));
            }
        }
    }
    out
}

/// The hover readout's plate while it reaches the grip of `bars` at `window`: its
/// rectangle ([`BarLook::plate`], canvas px, unsnapped) and
/// the corner radius the readout draws it with ([`readout::PLATE_RADIUS`], `--r-label`). `None`
/// on the reference layout, with no plate, or with one that does not reach the grip.
#[must_use]
pub fn grip_plate(bars: &Bars, window: Size) -> Option<Rounded> {
    let Bars(_, _, _, regions, look, _) = bars;
    if !matches!(regions.bar.capture, Capture::TopStrip { .. }) {
        return None;
    }
    let rect = look.plate?;
    let grip = window_size::grip(regions, window)?;
    let radius = readout::PLATE_RADIUS;
    rect.intersection(&grip).map(|_| Rounded { rect, radius })
}

/// What the product's blocks show beyond [`BarState`]: the open panel
/// and freeze ([`BarLook`]) and the press shown ([`super::BarsState::shown`]).
#[derive(Debug, Clone, Copy)]
struct Steps {
    look: BarLook,
    shown: Option<Content>,
}

impl Steps {
    /// Whether `item`'s block is drawn pressed or open: the press shown is
    /// its own, its panel is open (the analyzer value, the output readouts), `?`'s menu is open,
    /// it is the grip and its own size list is open, it is `Save` and the save field is open, or
    /// it is the preset name and its list is open.
    fn stepped(self, item: &Item, state: &BarState) -> bool {
        let pressed = self.shown.is_some_and(|s| same_press(s, item.content));
        let panel = match item.content {
            c if c == ANALYZER_VALUE => Some(Which::Analyzer),
            Content::Readout(_) => Some(Which::Output),
            _ => None,
        };
        let open = panel.is_some() && panel == self.look.panel;
        let grip = item.content == super::GRIP && self.look.grip_open;
        let save = item.content == SAVE && self.look.save_open;
        let name = item.content == Content::PresetName && self.look.presets_open;
        let help = item.content == HELP && state.help_open;
        pressed || open || grip || save || name || help
    }
}

/// The highlights `bars` draw from `clock` with the press `shown`:
/// on the product's strip, per block, the α of its item's entry (the two
/// readouts one entry, [`super::OUTPUT_BUTTON`]; the grip's rectangle, part B) — none on the
/// mark, on a dim item, on one drawn pressed or open (pressed and open
/// win). The one place the skip rules are read, so the bars' cache key holds only what is drawn.
#[must_use]
pub fn highlights(bars: &Bars, shown: Option<Content>, clock: &Clock) -> Highlights {
    let Bars(state, output, _, regions, look, _) = bars;
    if !matches!(regions.bar.capture, Capture::TopStrip { .. }) {
        return Highlights::NONE;
    }
    let steps = Steps { look: *look, shown };
    let drawn = |key: Content| {
        let item = regions
            .bar
            .items
            .iter()
            .find(|i| same_press(i.content, key));
        item.is_some_and(|item| {
            let blockless = item.content == Content::Logo;
            let dim = item.tone.tone(state, output) == Tone::Disabled;
            !blockless && !dim && !steps.stepped(item, state)
        })
    };
    Highlights::from_lit(clock.lit().filter(|&(key, _)| drawn(key)))
}

/// Every product item's block at `window`: [`Item::block_rect`],
/// radius [`BLOCK_RADIUS`], no edge — `bar_chip` at rest; a dim item's (undo, redo,
/// Copy with nothing to do) `bar_chip` at [`theme::DIM`] over the ground, whatever its press;
/// the engaged bypass block `brand`, `brand_press` while pressed;
/// a block pressed or open `bar_item_open_fill` (the `?` block while its
/// menu is open, the analyzer and output buttons while their panel is). The mark draws no block,
/// the grip none; the two readouts share one block, drawn once. Pointed at:
/// the block's rest fill mixed towards `chip_hover`
/// (`brand_hover` for the engaged bypass) by its α in `lit`, one fill of the block's own shape
/// (review condition A-8: no second rounded fill over the first). The grip: [`grip`].
fn blocks(
    frame: &mut Frame,
    regions: &Regions,
    window: Size,
    (state, output): (&BarState, &Output),
    steps: Steps,
    lit: &Highlights,
) {
    let p = theme::palette();
    let mut last: Option<Rectangle> = None;
    for item in regions.bar.items {
        if matches!(item.content, Content::Logo | Content::Icon(Icon::Resize)) {
            continue;
        }
        let block = item.block_rect(window);
        if last == Some(block) {
            continue;
        }
        last = Some(block);
        let stepped = steps.stepped(item, state);
        let tone = item.tone.tone(state, output);
        let rest = match tone {
            Tone::Disabled => Color {
                a: theme::DIM,
                ..p.bar_chip
            },
            Tone::Active if stepped => p.brand_press,
            Tone::Active => p.brand,
            _ if stepped => p.bar_item_open_fill,
            _ => p.bar_chip,
        };
        let hover = match tone {
            Tone::Active => p.brand_hover,
            _ => p.chip_hover,
        };
        let alpha = lit.alpha(|key| same_press(key, item.content));
        let fill = match alpha {
            a if a > 0.0 => chrome::draw::mix(rest, hover, a),
            _ => rest,
        };
        let radius = iced::border::Radius::from(BLOCK_RADIUS);
        frame.fill(
            &Path::rounded_rectangle(block.position(), block.size(), radius),
            fill,
        );
    }
}

/// The grip's corner rectangle ([`window_size::grip`]), rounded [`GRIP_RADIUS`]: `open`
/// (pressed, or its size list open) in `bar_item_open_fill`; else in `chip_hover`
/// at its α in `lit` over what lies beneath (no block at rest, so
/// nothing at α 0). Open wins: [`highlights`] drops its α then.
///
/// With `plate` (the readout's plate over it, [`grip_plate`]) the fill is one even-odd fill of
/// the rectangle and the plate's path clamped to the rectangle ([`add_clamped`]), in the bars'
/// own frame, no clip (a clip mask is not antialiased, so at the fractional
/// `Scaling ▸` steps it cut the fill's half-covered top row and left column). Inside the rectangle
/// the hole's edge is the plate's own path — its lines and the very quadratics of its corner arcs
/// — so the fill stops at the plate's outline, its antialiased pixels the complement of the
/// plate's; where the plate passes the rectangle's left (or right)
/// edge the hole's edge lies on that edge, and the two coincident edges cancel. Exact on the
/// tiny-skia renderer (the harness); within the tessellation tolerance on wgpu (the plug-in
/// window). It needs the plate below the rectangle's rounded corner: the plate's top `H − inset −
/// top_above_plot_bottom` (H − 14) at or under the corner's foot `round(H) − 22 + 7`, which holds at
/// every window size with 0.5 px to spare (`fix_grip_plate_cut_below_the_grips_corner` sweeps it).
fn grip_block(
    frame: &mut Frame,
    regions: &Regions,
    window: Size,
    lit: &Highlights,
    open: bool,
    plate: Option<Rounded>,
) {
    let alpha = lit.alpha(|key| key == super::GRIP);
    let shown = open || alpha > 0.0;
    let Some(rect) = window_size::grip(regions, window).filter(|_| shown) else {
        return;
    };
    let p = theme::palette();
    let colour = match open {
        true => p.bar_item_open_fill,
        false => Color {
            a: p.chip_hover.a * alpha,
            ..p.chip_hover
        },
    };
    let Some(plate) = plate else {
        let path = Path::rounded_rectangle(rect.position(), rect.size(), GRIP_RADIUS);
        frame.fill(&path, colour);
        return;
    };
    let path = Path::new(|b| {
        b.rounded_rectangle(rect.position(), rect.size(), GRIP_RADIUS);
        add_clamped(b, &plate.path(), rect);
    });
    frame.fill(&path, even_odd(colour));
}

/// Adds `path` (one closed contour, convex, as the plate's rounded rectangle) clamped to `rect`
/// to `b`: its outline where it lies inside `rect` — lines as lines, a
/// quadratic inside whole as itself (the same points the plate is drawn with, so the rasteriser
/// lays the same edges), one crossing a side cut there — and where it leaves `rect` the side it
/// left by, each point clamped to it (a convex outline outside one side clamps onto that side,
/// monotonically). A point within [`ON_SIDE`] of a side lies on it, so the hole's edge along a
/// side carries the side's own coordinate and cancels the rectangle's edge under even-odd.
fn add_clamped(b: &mut Builder, path: &Path, rect: Rectangle) {
    use iced::widget::canvas::path::lyon_path::Event;
    use iced::widget::canvas::path::lyon_path::geom::CubicBezierSegment;
    let point = |p: LyonPoint| Point::new(p.x, p.y);
    let clamped = Clamped::new(rect);
    for event in path.raw().iter() {
        match event {
            Event::Begin { at } => b.move_to(clamped.clamp(point(at))),
            Event::Line { from, to } => {
                let (a, c) = (point(from), point(to));
                clamped.segment(b, [a, lerp(a, c, 0.5), c], false);
            }
            Event::Quadratic { from, ctrl, to } => {
                clamped.segment(b, [point(from), point(ctrl), point(to)], true);
            }
            Event::Cubic {
                from,
                ctrl1,
                ctrl2,
                to,
            } => {
                let cubic = CubicBezierSegment {
                    from,
                    ctrl1,
                    ctrl2,
                    to,
                };
                cubic.for_each_flattened(CUT_TOLERANCE, &mut |s| {
                    let (a, c) = (point(s.from), point(s.to));
                    clamped.segment(b, [a, lerp(a, c, 0.5), c], false);
                });
            }
            Event::End { .. } => {
                b.close();
                break;
            }
        }
    }
}

/// How near a side a point lies on it in [`add_clamped`], px: float noise in a crossing.
const ON_SIDE: f32 = 1e-3;

/// A rectangle's sides, for [`add_clamped`].
struct Clamped {
    xs: [f32; 2],
    ys: [f32; 2],
}

impl Clamped {
    /// `rect`'s sides, as `Path::rounded_rectangle` lays them (`x + width`, `y + height`).
    fn new(rect: Rectangle) -> Self {
        Clamped {
            xs: [rect.x, rect.x + rect.width],
            ys: [rect.y, rect.y + rect.height],
        }
    }

    /// `v` clamped to `sides`, laid on a side within [`ON_SIDE`].
    fn axis(v: f32, sides: [f32; 2]) -> f32 {
        let v = v.clamp(sides[0], sides[1]);
        let near = sides.into_iter().find(|s| (v - s).abs() <= ON_SIDE);
        near.unwrap_or(v)
    }

    /// `p` clamped to the rectangle.
    fn clamp(&self, p: Point) -> Point {
        Point::new(Self::axis(p.x, self.xs), Self::axis(p.y, self.ys))
    }

    /// Whether `p` lies in the rectangle (its sides in).
    fn holds(&self, p: Point) -> bool {
        let [x0, x1] = self.xs;
        let [y0, y1] = self.ys;
        (x0..=x1).contains(&p.x) && (y0..=y1).contains(&p.y)
    }

    /// Adds the segment `q` (a quadratic `[from, ctrl, to]`; a line with its middle as `ctrl`
    /// where `curve` is false) from the builder's current point, clamped: cut where it crosses a
    /// side, each piece inside added as itself (a quadratic inside whole keeps its own points),
    /// each piece outside as a line to its end clamped.
    fn segment(&self, b: &mut Builder, q: [Point; 3], curve: bool) {
        let mut ts = [0.0_f32; 10];
        let mut n = 0;
        ts[n] = 0.0;
        n += 1;
        for (axis, sides) in [(0, self.xs), (1, self.ys)] {
            let coord = |p: Point| if axis == 0 { p.x } else { p.y };
            for side in sides {
                for t in crossings(q.map(coord), side) {
                    ts[n] = t;
                    n += 1;
                }
            }
        }
        ts[n] = 1.0;
        n += 1;
        let ts = &mut ts[..n];
        ts.sort_by(f32::total_cmp);
        if self.holds(q[0]) && self.holds(q[1]) && self.holds(q[2]) {
            self.add_piece(b, q, curve, true);
            return;
        }
        for pair in ts.windows(2) {
            let (t0, t1) = (pair[0], pair[1]);
            if t1 - t0 <= f32::EPSILON {
                continue;
            }
            let piece = sub_quadratic(q, t0, t1);
            let inside = self.holds(quadratic_at(q, (t0 + t1) / 2.0));
            self.add_piece(b, piece, curve, inside);
        }
    }

    /// Adds `piece` from the builder's current point: inside, as itself (its ends on a side laid
    /// there); outside, as a line to its end clamped.
    fn add_piece(&self, b: &mut Builder, piece: [Point; 3], curve: bool, inside: bool) {
        let to = self.clamp(piece[2]);
        match (inside, curve) {
            (true, true) => b.quadratic_curve_to(piece[1], to),
            _ => b.line_to(to),
        }
    }
}

/// The parameters in (0, 1) at which the quadratic with coordinates `c` (one axis) takes `v`.
fn crossings(c: [f32; 3], v: f32) -> impl Iterator<Item = f32> {
    // c(t) = a t² + b t + c0 − v.
    let (a, b, c0) = (c[0] - 2.0 * c[1] + c[2], 2.0 * (c[1] - c[0]), c[0] - v);
    let roots = if a.abs() <= f32::EPSILON * (c[0].abs() + c[2].abs() + 1.0) {
        [(b != 0.0).then(|| -c0 / b), None]
    } else {
        let disc = b * b - 4.0 * a * c0;
        match disc {
            d if d < 0.0 => [None, None],
            d => {
                let root = d.sqrt();
                [Some((-b - root) / (2.0 * a)), Some((-b + root) / (2.0 * a))]
            }
        }
    };
    roots.into_iter().flatten().filter(|t| *t > 0.0 && *t < 1.0)
}

/// The point at `t` on the quadratic `q`.
fn quadratic_at(q: [Point; 3], t: f32) -> Point {
    lerp(lerp(q[0], q[1], t), lerp(q[1], q[2], t), t)
}

/// The part of the quadratic `q` from `t0` to `t1` as a quadratic (the whole one's own points for
/// 0 … 1).
fn sub_quadratic(q: [Point; 3], t0: f32, t1: f32) -> [Point; 3] {
    if t0 == 0.0 && t1 == 1.0 {
        return q;
    }
    // The control point: the tangents at t0 and t1 meet there; the blossom q(t0, t1).
    let ctrl = lerp(lerp(q[0], q[1], t0), lerp(q[1], q[2], t0), t1);
    [quadratic_at(q, t0), ctrl, quadratic_at(q, t1)]
}

/// A solid fill of `colour` by the even-odd rule (a path and a hole inside it).
fn even_odd(colour: Color) -> Fill {
    Fill {
        style: Style::Solid(colour),
        rule: fill::Rule::EvenOdd,
    }
}

/// A mode tag in its fixed `slot` (the analyzer's 14 × 13, the output's 13 × 13):
/// a `bar_chip_on` block of radius [`MODE_RADIUS`], the same on every step of its item. Returns the
/// ink its mark is drawn in, `bar_chip_on_text` (the marks: part c2). `scale`: the frame's device
/// pixels per logical pixel ([`bars`]).
pub fn tag(frame: &mut Frame, slot: Rectangle, scale: f32) -> Color {
    let p = theme::palette();
    fill_rounded_exact(frame, slot, MODE_RADIUS, p.bar_chip_on, scale);
    p.bar_chip_on_text
}

/// The live A / B segment `rect` (20 × 15): a `bar_chip_on` block of radius
/// [`MODE_RADIUS`], the same on every step of its item. Returns its letter's ink,
/// `bar_chip_on_text` (the switch: part c1). `scale`: the frame's device pixels per logical pixel
/// ([`bars`]).
pub fn segment(frame: &mut Frame, rect: Rectangle, scale: f32) -> Color {
    let p = theme::palette();
    fill_rounded_exact(frame, rect, MODE_RADIUS, p.bar_chip_on, scale);
    p.bar_chip_on_text
}

/// The product's wordmark with the mark's top-left at `at`: `Sauce` in `ink` from
/// `at.x`, [`WORDMARK_TRACKING`] after each letter, then [`WORDMARK_BLOCK`] in `brand` with `EQ` in
/// `brand_on` inset [`WORDMARK_INSET`]; Fredoka 600 at [`WORDMARK_PX`], each word's line box
/// centred on the block's rows (one baseline). Letters are placed by their plain advances, so no
/// shaper's kerning moves them, and the block's place never follows a measure. `scale`: the
/// frame's device pixels per logical pixel ([`bars`]).
pub(crate) fn wordmark(frame: &mut Frame, at: Point, scale: f32) {
    let p = theme::palette();
    let (first, second) = WORDMARK_TEXT;
    let b = WORDMARK_BLOCK;
    let block = Rectangle::new(at + Vector::new(b.rect.x, b.rect.y), b.rect.size());
    let centre_y = block.y + WORDMARK_INSET.1 + WORDMARK_PX / 2.0;
    let letters = |frame: &mut Frame, word: &str, x: f32, tracking: f32, color: Color| {
        let mut x = x;
        let mut buf = [0u8; 4];
        for ch in word.chars() {
            let letter: &str = ch.encode_utf8(&mut buf);
            put_text(
                frame,
                Text {
                    content: letter.to_owned(),
                    position: Point::new(x, centre_y),
                    color,
                    size: Pixels(WORDMARK_PX),
                    line_height: LineHeight::Absolute(Pixels(WORDMARK_PX)),
                    font: WORDMARK_FACE,
                    align_x: Alignment::Left,
                    align_y: Vertical::Center,
                    ..Text::default()
                },
            );
            x += advance(letter, WORDMARK_FACE, WORDMARK_PX) + tracking;
        }
    };
    letters(frame, first, at.x, WORDMARK_TRACKING, p.ink);
    fill_rounded_exact(frame, block, b.radius, p.brand, scale);
    letters(frame, second, block.x + WORDMARK_INSET.0, 0.0, p.brand_on);
}

/// `r` rounded by `radius` in `c`, its straight vertical sides blended by their exact coverage
/// where they fall inside a device pixel column (the `EQ` block's x 54.88 and 87.31):
/// the renderer's anti-aliasing samples a column at quarter pixels (tiny-skia's supersampling),
/// so a side at 54.88 would cover column 54 by 0 and one at 87.31 column 87 by a quarter. The
/// core is drawn with those sides moved to the whole device column inside them (the arcs where
/// they are; the joins move under a quarter pixel, below the sampling), and each side's partial
/// column is one device column (1 / `scale` logical px) at its coverage, alone on the ground: no
/// pixel is painted twice. At scale 2 the `EQ` block's sides at 109.76 and 174.62 device px fill
/// device columns 109 and 174 by 24 % and 62 %, and columns 108 and 175 not at all.
fn fill_rounded_exact(frame: &mut Frame, r: Rectangle, radius: f32, c: Color, scale: f32) {
    let (left, right) = (r.x, r.x + r.width);
    let column = 1.0 / scale;
    let (inner_l, inner_r) = (
        (left * scale).ceil() / scale,
        (right * scale).floor() / scale,
    );
    let (top, bottom) = (r.y, r.y + r.height);
    let (arc_top, arc_bottom) = (top + radius, bottom - radius);
    let core = Path::new(|b| {
        let p = Point::new;
        b.move_to(p(left + radius, top));
        b.arc_to(p(right, top), p(right, arc_top), radius);
        b.line_to(p(inner_r, arc_top));
        b.line_to(p(inner_r, arc_bottom));
        b.line_to(p(right, arc_bottom));
        b.arc_to(p(right, bottom), p(right - radius, bottom), radius);
        b.arc_to(p(left, bottom), p(left, arc_bottom), radius);
        b.line_to(p(inner_l, arc_bottom));
        b.line_to(p(inner_l, arc_top));
        b.line_to(p(left, arc_top));
        b.arc_to(p(left, top), p(left + radius, top), radius);
        b.close();
    });
    frame.fill(&core, c);
    let rows = Size::new(column, arc_bottom - arc_top);
    let sides = [
        (inner_l - column, (inner_l - left) * scale),
        (inner_r, (right - inner_r) * scale),
    ];
    for (x, share) in sides {
        if share > 0.0 {
            let strip = Color {
                a: c.a * share,
                ..c
            };
            frame.fill_rectangle(Point::new(x, arc_top), rows, strip);
        }
    }
}

/// `item` of `regions` in `tone`; `output` and `preset` give the live texts, `slot` the live A/B
/// letter, `analyzer` the analyzer's freeze (its tag on the product) and its sources (the
/// value's text), in a window of `surface`.
fn draw_item(
    frame: &mut Frame,
    regions: &Regions,
    item: &Item,
    window: Size,
    tone: Tone,
    (output, preset, slot, analyzer): (&Output, &str, SlotLetter, (bool, Sources)),
    surface: Surface,
) {
    let scale = surface.scale;
    let r = item.rect(window);
    // The product's one strip: the mark centred on its block, the readouts aligned.
    let strip = matches!(regions.bar.capture, Capture::TopStrip { .. });
    // On the strip the engaged bypass glyph is `brand_on` on its `brand` block.
    let c = match tone {
        Tone::Active if strip => theme::palette().brand_on,
        _ => colour(tone),
    };
    let top = item.cap_top(&regions.bar, window);
    let ink = (top, product_ink(tone));
    if strip && left_or_preset(frame, (regions, item, window), ink, (preset, slot), surface) {
        return;
    }
    if strip
        && right_group(
            frame,
            (item, window),
            (top, tone),
            (output, analyzer),
            surface,
        )
    {
        return;
    }
    let centre = r.x + r.width / 2.0;
    match item.content {
        Content::Logo if strip => wordmark(frame, item.block_rect(window).position(), scale),
        Content::Logo => logo(frame, chrome::constants::LOGO_TAB_AXIS, WORDMARK_CAP_TOP),
        // The analyzer value names the sources on.
        Content::Text(_) if item.content == ANALYZER_VALUE => {
            text(frame, analyzer.1.text(), centre, Alignment::Center, top, c);
        }
        Content::Text(s) => text(frame, s, centre, Alignment::Center, top, c),
        Content::PresetName => {
            let shown = preset_name_text(preset, regions, window);
            text(frame, &shown, centre, Alignment::Center, top, c);
        }
        Content::Readout(readout) => {
            let s = match readout {
                Readout::GainScale => gain_scale_text(output.gain_scale),
                Readout::OutputGain => output_gain_text(output.gain_db),
            };
            // On the strip `100%` ends on its box's right edge (993 at
            // 1187) and the gain starts on its box's left edge (999), 6 px apart at any value.
            let at = match (strip, readout) {
                (false, _) => (centre, Alignment::Center),
                (true, Readout::GainScale) => (r.x + r.width, Alignment::Right),
                (true, Readout::OutputGain) => (r.x, Alignment::Left),
            };
            text(frame, &s, at.0, at.1, top, c);
        }
        Content::AB => {
            // Advance boxes laid end to end, "A/B" centred; the slash goes with the live letter:
            // "A/" + "B" with A live, "A" + "/B" with B live. Measured in the face `text` draws.
            let (face, size) = (TEXT_FACE, TEXT_PX);
            let width = advance("A/", face, size) + advance("B", face, size);
            let left = centre - width / 2.0;
            let (first, second, tones) = match slot {
                SlotLetter::A => ("A/", "B", (SLOT_LIVE, SLOT_OTHER)),
                SlotLetter::B => ("A", "/B", (SLOT_OTHER, SLOT_LIVE)),
            };
            text(frame, first, left, Alignment::Left, top, colour(tones.0));
            let at = left + advance(first, face, size);
            text(frame, second, at, Alignment::Left, top, colour(tones.1));
        }
        Content::Icon(icon) => draw_icon(frame, icon, r, c),
    }
}

/// The ink the product's strip draws a `tone` in (the palette's roles): lit
/// `ink`, the dim label and a modified name `ink_2`, a dim item `ink_3` (on its faint block),
/// the engaged bypass glyph `brand_on`.
fn product_ink(tone: Tone) -> Color {
    let p = theme::palette();
    match tone {
        Tone::Normal => p.ink,
        Tone::Dim | Tone::Modified => p.ink_2,
        Tone::Disabled => p.ink_3,
        Tone::Active => p.brand_on,
    }
}

/// The product's left group and preset group (with the light / dark button),
/// `item` of `regions` in `window` with its text's cap top and its tone's ink
/// `(top, c)`; `preset` the name, `slot` the live slot, in a window of `surface`. Returns whether
/// `item` is one of them (drawn here); the other items are drawn by [`draw_item`].
fn left_or_preset(
    frame: &mut Frame,
    (regions, item, window): (&Regions, &Item, Size),
    (top, c): (f32, Color),
    (preset, slot): (&str, SlotLetter),
    surface: Surface,
) -> bool {
    let Surface { mode, scale } = surface;
    let p = theme::palette();
    let block = item.block_rect(window);
    let glyph_box = Size::new(GLYPH_BOX, GLYPH_BOX);
    let glyph_stroke = StrokeRule::PerUnits(GLYPH_STROKE, GLYPH_UNITS);
    match item.content {
        // The mark's 12 box centred on the block — (102, 6.5) on 96 … 119 × 3 … 21 —
        // in `ink_2` on every step, the moon while light, the sun while dark; the
        // sun's ray caps 0.1 px past the box, unclipped. The block's fills are [`blocks`]'.
        Content::Icon(Icon::LightDark) => {
            let (glyph, stroke) = light_dark_mark(mode);
            let size = Size::new(LIGHT_DARK_MARK, LIGHT_DARK_MARK);
            let at = centred(block, size);
            glyphs::draw(frame, glyph, at, size, stroke, p.ink_2, p.bar_chip);
        }
        // The chevron's 16 box centred on the block, lit `ink`, dim `ink_3`.
        Content::Icon(icon @ (Icon::Undo | Icon::Redo)) => {
            let glyph: &Glyph = match icon {
                Icon::Undo => &glyphs::CHEVRON_LEFT,
                _ => &glyphs::CHEVRON_RIGHT,
            };
            let at = chevron_origin(block);
            glyphs::draw(frame, glyph, at, glyph_box, glyph_stroke, c, p.bar_chip);
        }
        // The wedge's ink box centred on its slot, `ink` in every state.
        Content::Icon(icon @ (Icon::Previous | Icon::Next)) => {
            let next = icon == Icon::Next;
            let glyph: &Glyph = if next {
                &glyphs::WEDGE_RIGHT
            } else {
                &glyphs::WEDGE_LEFT
            };
            let at = wedge_origin(block, next);
            glyphs::draw(frame, glyph, at, glyph_box, glyph_stroke, p.ink, p.bar_chip);
        }
        // Cut at the block's width n, centred on the block, drawn inside a clip
        // to its columns (a side bearing never inks an arrow's slot).
        Content::PresetName => {
            let shown = preset_name_text(preset, regions, window);
            frame.with_clip(block, |f| {
                text(f, &shown, block.center_x(), Alignment::Center, top, c);
            });
        }
        // The live slot's segment `bar_chip_on` with its letter `bar_chip_on_text`, the
        // other no segment and its letter `ink_2`; each letter centred on its segment.
        Content::AB => {
            let live = usize::from(slot == SlotLetter::B);
            for (i, (seg, letter)) in ab_segments(block).into_iter().zip(SLOT_LETTERS).enumerate() {
                let ink = if i == live {
                    segment(frame, seg, scale)
                } else {
                    p.ink_2
                };
                text(frame, letter, seg.center_x(), Alignment::Center, top, ink);
            }
        }
        // `Save` centred on its block in the tone's ink: `ink`, never dim.
        c_ if c_ == SAVE => text(
            frame,
            SAVE_TEXT,
            block.center_x(),
            Alignment::Center,
            top,
            c,
        ),
        // `A→B` / `B→A` in the tone's ink, its key `Copy` not drawn.
        c_ if c_ == COPY => {
            let t = slot_copy(block, slot);
            text(frame, t.first.0, t.first.1, Alignment::Left, top, c);
            let own = StrokeRule::Own(OWN_STROKE);
            let arrow = &glyphs::COPY_ARROW;
            glyphs::draw(
                frame,
                arrow,
                t.arrow.position(),
                t.arrow.size(),
                own,
                c,
                p.bar_chip,
            );
            text(frame, t.second.0, t.second.1, Alignment::Left, top, c);
        }
        _ => return false,
    }
    true
}

/// The product's right group, `?` and the grip, `item` in `window` with
/// its text's cap top and its tone; `output` the output section, `analyzer` the analyzer's freeze
/// and its sources; in a window of `surface`. Returns whether `item` is one of them (drawn here).
/// Every mark is a glyph in its slot; a slot whose mode is off draws nothing.
fn right_group(
    frame: &mut Frame,
    (item, window): (&Item, Size),
    (top, tone): (f32, Tone),
    (output, (freeze, sources)): (&Output, (bool, Sources)),
    surface: Surface,
) -> bool {
    let scale = surface.scale;
    let p = theme::palette();
    let block = item.block_rect(window);
    let glyph_stroke = StrokeRule::PerUnits(GLYPH_STROKE, GLYPH_UNITS);
    let tag_stroke = StrokeRule::PerUnits(TAG_MARK_STROKE, TAG_MARK_UNITS);
    let (tag_mark, phase_mark) = TAG_MARKS;
    match item.content {
        // The analyzer mark in `ink_2`, its ink centred on the block's middle row, or
        // the freeze tag while freeze is on; the text of the sources on centred in its box.
        Content::Text(_) if item.content == ANALYZER_VALUE => {
            let (slot, text_box) = analyzer_insides(block);
            if freeze {
                let ink = tag(frame, slot, scale);
                let at = centred(slot, tag_mark);
                let mark = &glyphs::FREEZE;
                glyphs::draw(frame, mark, at, tag_mark, tag_stroke, ink, p.bar_chip_on);
            } else {
                let fit = glyphs::fit(&glyphs::ANALYZER, slot.size());
                let y = block.center_y() - fit.offset.y - fit.scale * ANALYZER_INK_CENTRE_Y;
                let at = Point::new(slot.x, y);
                let mark = &glyphs::ANALYZER;
                glyphs::draw(
                    frame,
                    mark,
                    at,
                    slot.size(),
                    glyph_stroke,
                    p.ink_2,
                    p.bar_chip,
                );
            }
            text(
                frame,
                sources.text(),
                text_box.center_x(),
                Alignment::Center,
                top,
                p.ink,
            );
        }
        // `100%` right-aligned to its box, the gain left-aligned from its
        // box, both `ink`, the strings the output gives; the gain's item draws the three slots —
        // phase invert, Auto Gain, metering — each a tag while its mode is on.
        Content::Readout(Readout::GainScale) => {
            let (scale_right, _, _) = output_insides(block);
            let s = gain_scale_text(output.gain_scale);
            text(frame, &s, scale_right, Alignment::Right, top, p.ink);
        }
        Content::Readout(Readout::OutputGain) => {
            let (_, gain_left, slots) = output_insides(block);
            let s = output_gain_text(output.gain_db);
            text(frame, &s, gain_left, Alignment::Left, top, p.ink);
            let marks: [(bool, &Glyph, Size); 3] = [
                (output.phase_invert, &glyphs::PHASE, phase_mark),
                (output.auto_gain, &glyphs::AUTO_GAIN, tag_mark),
                (output.metering, &glyphs::METERING, tag_mark),
            ];
            for (slot, (on, mark, size)) in slots.into_iter().zip(marks) {
                if on {
                    let ink = tag(frame, slot, scale);
                    let at = centred(slot, size);
                    glyphs::draw(frame, mark, at, size, tag_stroke, ink, p.bar_chip_on);
                }
            }
        }
        // The bypass glyph's 16 box centred on the block; off `ink_2`, on `brand_on`.
        Content::Icon(Icon::Bypass) => {
            let (ink, ground) = match tone {
                Tone::Active => (p.brand_on, p.brand),
                _ => (p.ink_2, p.bar_chip),
            };
            let at = chevron_origin(block);
            let size = Size::new(GLYPH_BOX, GLYPH_BOX);
            glyphs::draw(frame, &glyphs::BYPASS, at, size, glyph_stroke, ink, ground);
        }
        // `?` in Fredoka 700 at 14 px, `ink`, its line box centred on the block.
        c if c == HELP => put_text(
            frame,
            Text {
                content: HELP_TEXT.to_owned(),
                position: block.center(),
                color: p.ink,
                size: Pixels(HELP_GLYPH),
                line_height: LineHeight::Absolute(Pixels(HELP_GLYPH)),
                font: HELP_FACE,
                align_x: Alignment::Center,
                align_y: Vertical::Center,
                ..Text::default()
            },
        ),
        _ => return false,
    }
    true
}

/// The grip's mark ink: `ink_2`; while global bypass (`bypass`) dims the plot in light
/// `mode`, `ink` (`ink_2` over the dimmed light plot is under the 3: 1 floor). Drawn
/// with the bypass, in the same frame.
fn grip_ink(bypass: bool, mode: Mode) -> Color {
    let p = theme::palette();
    if bypass && mode == Mode::Light {
        p.ink
    } else {
        p.ink_2
    }
}

/// The light / dark button's mark in a window of `mode` and the stroke its rays take:
/// the moon while light (filled: no stroke drawn), the sun while dark
/// (its rays `--sw-sun-ray` per 12 units).
pub(crate) fn light_dark_mark(mode: Mode) -> (&'static Glyph, StrokeRule) {
    let glyph = match mode {
        Mode::Light => &glyphs::MOON,
        Mode::Dark => &glyphs::SUN,
    };
    (glyph, StrokeRule::PerUnits(SUN_RAY, SUN_RAY_UNITS))
}

/// The top-left of a `size` box centred exactly on `slot` (the marks; half
/// pixels kept).
fn centred(slot: Rectangle, size: Size) -> Point {
    Point::new(
        slot.x + (slot.width - size.width) / 2.0,
        slot.y + (slot.height - size.height) / 2.0,
    )
}

/// Where a 16 × 16 glyph box goes on `block`: centred on it, half pixels kept
/// — 132, 4.5 for undo's 128 … 152 × 3 … 22, 1120, 4.5 on the bypass block.
#[must_use]
pub fn chevron_origin(block: Rectangle) -> Point {
    let c = block.center();
    Point::new(c.x - GLYPH_BOX / 2.0, c.y - GLYPH_BOX / 2.0)
}

/// Where a preset wedge's box (16 × 16) goes on its `slot` (the arrow's block): its ink centre
/// ([`WEDGE_INK_CENTRE`]) on the slot's centre — ‹ 375.3, 4.5 on 372 … 394 × 3 … 22.
#[must_use]
pub fn wedge_origin(slot: Rectangle, next: bool) -> Point {
    let (ux, uy) = WEDGE_INK_CENTRE[usize::from(next)];
    let scale = GLYPH_BOX / GLYPH_UNITS;
    let c = slot.center();
    Point::new(c.x - scale * ux, c.y - scale * uy)
}

/// The slot copy's text in its block: the first letter's left edge, the arrow's box
/// and the second letter's left edge — letter, [`COPY_GAP`], [`COPY_ARROW_BOX`], [`COPY_GAP`],
/// letter, centred as one on the block, the arrow's box on the block's middle row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CopyText {
    /// The first letter and its left edge, px.
    pub first: (&'static str, f32),
    /// The arrow's box.
    pub arrow: Rectangle,
    /// The second letter and its left edge, px.
    pub second: (&'static str, f32),
}

/// The slot copy's text in `block` with `slot` live: `A→B` while A is
/// live, `B→A` while B is; each letter by its advance in [`TEXT_FACE`] at [`TEXT_PX`].
#[must_use]
pub fn slot_copy(block: Rectangle, slot: SlotLetter) -> CopyText {
    let [a, b] = SLOT_LETTERS;
    let (first, second) = match slot {
        SlotLetter::A => (a, b),
        SlotLetter::B => (b, a),
    };
    let (w1, w2) = (
        advance(first, TEXT_FACE, TEXT_PX),
        advance(second, TEXT_FACE, TEXT_PX),
    );
    let total = w1 + COPY_GAP + COPY_ARROW_BOX.width + COPY_GAP + w2;
    let left = block.center_x() - total / 2.0;
    let arrow_x = left + w1 + COPY_GAP;
    let arrow_y = block.center_y() - COPY_ARROW_BOX.height / 2.0;
    CopyText {
        first: (first, left),
        arrow: Rectangle::new(Point::new(arrow_x, arrow_y), COPY_ARROW_BOX),
        second: (second, arrow_x + COPY_ARROW_BOX.width + COPY_GAP),
    }
}

/// `name` as the preset-name item of `regions` draws it in `window`: [`fit_name`] to
/// [`preset_name_room`] — on the product its block's width n, measured in the regions' type,
/// on the reference the interim span, measured as drawn
/// ([`advance`] in [`TEXT_FACE`] at [`TEXT_PX`]).
#[must_use]
pub fn preset_name_text<'a>(
    name: &'a str,
    regions: &Regions,
    window: Size,
) -> std::borrow::Cow<'a, str> {
    let (left, right) = preset_name_room(regions, window);
    match regions.bar.capture {
        Capture::TopStrip { .. } => {
            let t = &regions.text;
            fit_name(name, right - left, |s| {
                advance(s, t.preset_face, t.preset_px)
            })
        }
        Capture::BottomStrip { .. } => {
            fit_name(name, right - left, |s| advance(s, TEXT_FACE, TEXT_PX))
        }
    }
}

/// The width of `name` as a press on the preset name of `regions` reaches in `window`, px
/// ([`super::layout::on_preset_name`]): cut to [`preset_name_room`] (the product: n, the drawn
/// text) and measured in the regions' type (`TextMeasure::preset_face` /
/// `preset_px`), which the product's drawing shares.
#[must_use]
pub fn preset_name_width(name: &str, regions: &Regions, window: Size) -> f32 {
    let t = &regions.text;
    let measure = |s: &str| advance(s, t.preset_face, t.preset_px);
    let (left, right) = preset_name_room(regions, window);
    measure(&fit_name(name, right - left, measure))
}

/// `content` in [`TEXT_FACE`] with [`TEXT_ROWS`]-row caps from `cap_top`, anchored at `x`.
fn text(frame: &mut Frame, content: &str, x: f32, align: Alignment, cap_top: f32, c: Color) {
    styled(frame, content, (x, align), cap_top, TEXT_ROWS, TEXT_FACE, c);
}

/// Text whose cap box is `rows` tall from row `top` (the `graph::draw::scales` rule: line
/// height = cap height, centred, so the baseline lands on a whole pixel).
fn styled(
    frame: &mut Frame,
    content: &str,
    (x, align_x): (f32, Alignment),
    top: f32,
    rows: f32,
    font: Font,
    color: Color,
) {
    put_text(
        frame,
        Text {
            content: content.to_owned(),
            position: Point::new(x, top + rows / 2.0),
            color,
            size: Pixels(text_size(rows)),
            line_height: LineHeight::Absolute(Pixels(rows)),
            font,
            align_x,
            align_y: Vertical::Center,
            ..Text::default()
        },
    );
}

/// Every text the bars draw goes through here (one place for the bar's type; under test
/// `drawn_texts` reads each one back).
fn put_text(frame: &mut Frame, t: Text) {
    #[cfg(test)]
    drawn_texts::record(&t);
    frame.fill_text(t);
}

/// Advance width of `content` as the canvas shapes it (iced's font system and shaping).
#[must_use]
pub fn advance(content: &str, font: Font, size: f32) -> f32 {
    let mut system = font_system()
        .write()
        .unwrap_or_else(PoisonError::into_inner);
    let raw = system.raw();
    let mut buffer = Buffer::new(raw, Metrics::new(size, size));
    buffer.set_size(raw, None, None);
    let shaping = to_shaping(Shaping::default(), content);
    buffer.set_text(raw, content, &to_attributes(font), shaping, None);
    buffer.shape_until_scroll(raw, false);
    buffer
        .layout_runs()
        .map(|run| run.line_w)
        .fold(0.0, f32::max)
}

/// SauceEQ's mark centred on the column `axis`, the wordmark's caps from row `cap_top`: the flame
/// drop in `accent`, its bottom on the wordmark's baseline, then "SauceEQ" in [`WORDMARK_FACE`]
/// (visual-language §6).
fn logo(frame: &mut Frame, axis: f32, cap_top: f32) {
    let word = advance("SauceEQ", WORDMARK_FACE, text_size(WORDMARK_ROWS));
    let (dw, dh) = DROP_SIZE;
    let left = (axis - (dw + DROP_GAP + word) / 2.0).round();
    let baseline = cap_top + WORDMARK_ROWS;
    frame.fill(
        &flame_drop(Point::new(left, baseline - dh)),
        theme::palette().accent,
    );
    let x = (left + dw + DROP_GAP, Alignment::Left);
    let (top, rows, font) = (cap_top, WORDMARK_ROWS, WORDMARK_FACE);
    styled(
        frame,
        "SauceEQ",
        x,
        top,
        rows,
        font,
        theme::palette().bar_text,
    );
}

/// A drop whose tip leans right like a flame, in a [`DROP_SIZE`] box at `o`.
fn flame_drop(o: Point) -> Path {
    let p = |x: f32, y: f32| o + Vector::new(x, y);
    Path::new(|b| {
        b.move_to(p(8.0, 0.0));
        b.bezier_curve_to(p(9.0, 4.0), p(13.0, 7.0), p(13.0, 12.5));
        b.bezier_curve_to(p(13.0, 16.1), p(10.1, 19.0), p(6.5, 19.0));
        b.bezier_curve_to(p(2.9, 19.0), p(0.0, 16.1), p(0.0, 12.5));
        b.bezier_curve_to(p(0.0, 8.5), p(3.5, 6.5), p(5.0, 3.5));
        b.bezier_curve_to(p(5.8, 2.0), p(6.5, 1.2), p(8.0, 0.0));
        b.close();
    })
}

/// `icon` filling the ink box `r` (strokes inset by half their width, so the ink stays inside).
fn draw_icon(frame: &mut Frame, icon: Icon, r: Rectangle, c: Color) {
    let p = |x: f32, y: f32| Point::new(r.x + x, r.y + y);
    let (w, h) = (r.width, r.height);
    let e = ICON_STROKE / 2.0;
    let stroke = Stroke::default().with_color(c).with_width(ICON_STROKE);
    match icon {
        Icon::Undo | Icon::Redo => {
            // Filled head on the left, arc up, over and down on the right (mirrored for redo).
            let m = |x: f32, y: f32| match icon {
                Icon::Undo => p(x, y),
                _ => p(w - x, y),
            };
            frame.fill(
                &Path::new(|b| {
                    b.move_to(m(0.0, 4.0));
                    b.line_to(m(4.5, 0.5));
                    b.line_to(m(4.5, h));
                    b.close();
                }),
                c,
            );
            let arc = Path::new(|b| {
                b.move_to(m(4.0, 3.75));
                b.bezier_curve_to(m(5.5, 1.5), m(7.0, e), m(8.5, e));
                b.bezier_curve_to(m(10.5, e), m(w - e, 2.5), m(w - e, 4.5));
                b.line_to(m(w - e, h));
            });
            frame.stroke(&arc, stroke);
        }
        Icon::Chevron | Icon::Previous | Icon::Next => {
            // A V opening up (⌄), or opening right (‹) / left (›).
            let pts = match icon {
                Icon::Chevron => [p(e, e), p(w / 2.0, h - e), p(w - e, e)],
                Icon::Previous => [p(w - e, e), p(e, h / 2.0), p(w - e, h - e)],
                _ => [p(e, e), p(w - e, h / 2.0), p(e, h - e)],
            };
            let v = Path::new(|b| {
                b.move_to(pts[0]);
                b.line_to(pts[1]);
                b.line_to(pts[2]);
            });
            frame.stroke(&v, stroke);
        }
        Icon::Dot => frame.fill(
            &Path::circle(p(w / 2.0, h / 2.0), w / 2.0),
            theme::palette().band_colour(0),
        ),
        Icon::Character => {
            // A soft-saturation transfer curve: flat, rising, flat.
            let s = Path::new(|b| {
                b.move_to(p(e, h - e));
                b.line_to(p(w * 0.2, h - e));
                b.bezier_curve_to(p(w * 0.5, h - e), p(w * 0.5, e), p(w * 0.8, e));
                b.line_to(p(w - e, e));
            });
            frame.stroke(&s, stroke);
        }
        Icon::Bypass => {
            // Power symbol: ring open at the top, stem through the gap.
            let (cx, cy, rad) = (w / 2.0, h - w / 2.0, w / 2.0 - e);
            let ring = Path::new(|b| {
                b.arc(iced::widget::canvas::path::Arc {
                    center: p(cx, cy),
                    radius: rad,
                    start_angle: iced::Radians(-std::f32::consts::FRAC_PI_3),
                    end_angle: iced::Radians(4.0 * std::f32::consts::FRAC_PI_3),
                });
            });
            frame.stroke(&ring, stroke);
            frame.stroke(&Path::line(p(cx, e), p(cx, cy)), stroke);
        }
        // The reference layout has no light / dark button (an addition): nothing to draw,
        // and no panic should a layout ever hold one.
        Icon::LightDark => {}
        Icon::Resize => {
            // Diagonal double arrow, NW ↔ SE.
            let head = 4.0;
            frame.stroke(&Path::line(p(1.5, 1.5), p(w - 1.5, h - 1.5)), stroke);
            for (tip, dir) in [(p(0.0, 0.0), 1.0), (p(w, h), -1.0)] {
                let tri = Path::new(|b| {
                    b.move_to(tip);
                    b.line_to(tip + Vector::new(head * dir, 0.0));
                    b.line_to(tip + Vector::new(0.0, head * dir));
                    b.close();
                });
                frame.fill(&tri, c);
            }
        }
    }
}

/// The texts the bars draw on this thread while [`drawn_texts::capture`] runs (for the bar-text test).
#[cfg(test)]
pub(crate) mod drawn_texts {
    use std::cell::RefCell;

    use iced::widget::canvas::Text;
    use iced::widget::text::Alignment;
    use iced::{Color, Font, Point};

    /// One drawn text: its string, face, size (px), anchor, horizontal alignment and colour.
    #[derive(Debug, Clone, PartialEq)]
    pub(crate) struct Drawn {
        pub content: String,
        pub font: Font,
        pub size: f32,
        pub at: Point,
        pub align_x: Alignment,
        pub color: Color,
    }

    thread_local! {
        static LOG: RefCell<Option<Vec<Drawn>>> = const { RefCell::new(None) };
    }

    pub(super) fn record(t: &Text) {
        LOG.with(|log| {
            if let Some(v) = log.borrow_mut().as_mut() {
                v.push(Drawn {
                    content: t.content.clone(),
                    font: t.font,
                    size: t.size.0,
                    at: t.position,
                    align_x: t.align_x,
                    color: t.color,
                });
            }
        });
    }

    /// Runs `f` and returns every text the bars drew meanwhile, in drawing order.
    pub(crate) fn capture(f: impl FnOnce()) -> Vec<Drawn> {
        LOG.with(|log| *log.borrow_mut() = Some(Vec::new()));
        f();
        LOG.with(|log| log.borrow_mut().take().unwrap_or_default())
    }
}
