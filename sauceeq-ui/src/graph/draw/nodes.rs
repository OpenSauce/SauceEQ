//! Nodes and stems, at `geometry::node_pos` snapped to the nearest
//! pixel centre with the shared `snap_line` (the node's centre is a pixel's centre).
//!
//! The dot's forms are sheet 4a's: at rest a rounded square in its
//! band's line tone; selected, a knockout disc in the plot's colour, its band's pop on
//! it as the plate, a smaller body and an ink ring; held, the same with the ring closed
//! in; bypassed, a tint of its pop; bypassed and selected (or held), the
//! selected form's disc dimmed with the tint on a plot-coloured body; dimmed by another
//! band's solo or the whole plug-in's bypass, its line tone at the one dimmed opacity, no mark.
//! Every dot carries its band's number, drawn from the outlines of the
//! static Nunito 900 file ([`Digits`]) and centred on its ink, so it stacks with its own dot
//! (knockout, plate, body, ring, number). Which form a dot takes is [`form_held`]; the
//! shapes are built once per layer draw and translated per node. The stem is 2 px with round caps,
//! its states as the clauses give them ([`stem`]). Sizes, radii and opacities are the theme's
//! (`theme::DOT_SIZE` … `theme::DASH_BYPASSED_PX`, the palette's per-mode opacities).

use std::sync::OnceLock;

use iced::advanced::graphics::text::cosmic_text::skrifa;
use iced::widget::canvas::fill::Rule;
use iced::widget::canvas::path::Builder;
use iced::widget::canvas::{Fill, Frame, Path, Style};
use iced::{Color, Point, Rectangle, Size, Vector};
use sauceeq_dsp::band::{BandParams, Shape};
use skrifa::instance::{LocationRef, Size as FontSize};
use skrifa::outline::OutlinePen;
use skrifa::{FontRef, MetadataProvider};

use super::Bands;
use super::scales::CAP_HEIGHT_EM;
use super::solo::{Dim, Solo};
use crate::chrome::geometry::snap_line;
use crate::graph::geometry::{band_db, node_pos, stem_end_y};
use crate::graph::layout::{Layout, PIXEL_CENTRE};
use crate::theme;
pub use crate::theme::{
    NODE_BYPASSED_SATURATION as BYPASSED_SATURATION, NODE_BYPASSED_VALUE as BYPASSED_VALUE,
};

/// Width of a cut or notch band's stem ([`stem_rect`]), px, from the left edge of its node's
/// pixel column.
pub const STEM_WIDTH: f32 = 1.0;
/// The stem as drawn, px (`--sw-stem`, C4.2): [`stem_rect`]'s
/// rows over two whole columns, its own column and the one left of it, with round caps.
pub const STEM_PX: f32 = 2.0;
// Bell 1 kHz disc 5×5 mean,
// bypassed / normal: S 0.453 / 0.689, V 203 / 228.
// The ratios are the measured ones to the spec's three decimals (±0.0005).
const _: () = assert!((BYPASSED_SATURATION - 0.453 / 0.689).abs() < 5e-4);
const _: () = assert!((BYPASSED_VALUE - 203.0 / 228.0).abs() < 5e-4);

/// Which of sheet 4a's forms a dot is drawn in ([`form_held`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// The 16 px body in the band's line tone, opaque; no outline, no plate.
    Rest,
    /// Knockout, plate, the 15 px body, the ring.
    Selected,
    /// As [`Form::Selected`] with the ring closed in on the body's sides.
    Held,
    /// The 16 px body as a tint of the band's pop.
    Bypassed,
    /// The knockout, the plate dimmed, the 15 px body plot-coloured under the tint,
    /// the ring.
    BypassedSelected,
    /// [`Form::BypassedSelected`]'s disc with the held ring.
    BypassedHeld,
    /// The 16 px body in the band's line tone at the one dimmed opacity; no plate, no
    /// ring, also when selected.
    Dimmed,
}

impl Form {
    /// The number's size, px: `--fs-dot-selected` in the 15 px body (selected, held, bypassed and
    /// selected or held), `--fs-dot` otherwise.
    #[must_use]
    pub const fn number_px(self) -> f32 {
        match self {
            Form::Selected | Form::Held | Form::BypassedSelected | Form::BypassedHeld => {
                theme::DOT_NUMBER_SELECTED_PX
            }
            Form::Rest | Form::Bypassed | Form::Dimmed => theme::DOT_NUMBER_PX,
        }
    }
}

/// The form of a dot that is `selected` or not, `enabled` (not bypassed) or not, and
/// `dimmed` — another band soloed or the whole plug-in bypassed — or not,
/// with no drag holding it ([`form_held`]).
#[must_use]
pub fn form(selected: bool, enabled: bool, dimmed: bool) -> Form {
    form_held(selected, false, enabled, dimmed)
}

/// The form of a dot that is `selected`, `held` (dragged past the threshold — every dot of a
/// group drag, A-15), `enabled` and `dimmed` or not. Dimmed wins over every other state
/// (dimmed: "a selected dot too"; a bypassed dot under another band's solo is dimmed as every
/// other band's, the sheet naming no exception); held over selected.
#[must_use]
pub fn form_held(selected: bool, held: bool, enabled: bool, dimmed: bool) -> Form {
    match (dimmed, held, selected, enabled) {
        (true, ..) => Form::Dimmed,
        (false, true, _, true) => Form::Held,
        (false, true, _, false) => Form::BypassedHeld,
        (false, false, false, true) => Form::Rest,
        (false, false, true, true) => Form::Selected,
        (false, false, false, false) => Form::Bypassed,
        (false, false, true, false) => Form::BypassedSelected,
    }
}

/// The dot's shapes around the origin, built once per layer draw and translated per node.
pub struct Shapes {
    /// The 16 px body ([`theme::DOT_SIZE`], [`theme::DOT_RADIUS`]).
    body: Path,
    /// The 15 px selected body ([`theme::DOT_SELECTED_SIZE`], [`theme::DOT_SELECTED_RADIUS`]).
    selected_body: Path,
    /// The knockout and plate disc ([`theme::PLATE_RADIUS`]).
    disc: Path,
    /// The ring: the two circles bounding [`theme::DOT_RING_RADIUS`] ± half
    /// [`theme::DOT_RING_WIDTH`], filled even-odd.
    ring: Path,
    /// The held ring: [`theme::DOT_RING_HELD_RADIUS`] ± half [`theme::DOT_RING_HELD_WIDTH`].
    held_ring: Path,
    /// The plate's disc less [`Self::ring`] (filled even-odd): with the ring it tiles the disc, so
    /// the mark is drawn as one group at a given opacity.
    less_ring: Path,
    /// The dot knock-out under a rest, bypassed or dimmed body: the body grown
    /// by [`theme::DOT_KO_REACH`] on every side (19 × 19, corners r 7.5). Ground paint, not a mark:
    /// no hit path reads it.
    ko_body: Path,
    /// The dot knock-out under an idle dot's plate: a disc of
    /// [`theme::PLATE_RADIUS`] + [`theme::DOT_KO_REACH`].
    ko_disc: Path,
}

impl Shapes {
    /// Builds the shapes.
    #[must_use]
    pub fn new() -> Self {
        let square = |size: f32, radius: f32| {
            let half = size / 2.0;
            let corner = Point::new(-half, -half);
            Path::rounded_rectangle(corner, Size::new(size, size), radius.into())
        };
        let ring = |radius: f32, width: f32| {
            Path::new(|b| {
                b.circle(Point::ORIGIN, radius + width / 2.0);
                b.circle(Point::ORIGIN, radius - width / 2.0);
            })
        };
        Shapes {
            body: square(theme::DOT_SIZE, theme::DOT_RADIUS),
            selected_body: square(theme::DOT_SELECTED_SIZE, theme::DOT_SELECTED_RADIUS),
            disc: Path::circle(Point::ORIGIN, theme::PLATE_RADIUS),
            ring: ring(theme::DOT_RING_RADIUS, theme::DOT_RING_WIDTH),
            held_ring: ring(theme::DOT_RING_HELD_RADIUS, theme::DOT_RING_HELD_WIDTH),
            less_ring: Path::new(|b| {
                b.circle(Point::ORIGIN, theme::PLATE_RADIUS);
                b.circle(
                    Point::ORIGIN,
                    theme::DOT_RING_RADIUS + theme::DOT_RING_WIDTH / 2.0,
                );
                b.circle(
                    Point::ORIGIN,
                    theme::DOT_RING_RADIUS - theme::DOT_RING_WIDTH / 2.0,
                );
            }),
            ko_body: square(
                theme::DOT_SIZE + 2.0 * theme::DOT_KO_REACH,
                theme::DOT_RADIUS + theme::DOT_KO_REACH,
            ),
            ko_disc: Path::circle(Point::ORIGIN, theme::PLATE_RADIUS + theme::DOT_KO_REACH),
        }
    }
}

impl Default for Shapes {
    fn default() -> Self {
        Self::new()
    }
}

/// One digit of the static Nunito 900 file, in em (x right, y down, the pen's origin on the
/// baseline at 0).
pub struct Digit {
    /// Its outline, filled non-zero (the dots' numbers and the hover box's chip).
    pub(crate) path: Path,
    /// Its advance.
    pub advance: f32,
    /// Its ink's leftmost and rightmost x (the flattened outline's).
    pub ink: (f32, f32),
    /// Its outline flattened to points (each curve in [`FLATTEN_STEPS`] steps).
    pub points: Vec<Point>,
}

/// Steps a curve of a digit's outline is flattened in, for its ink box and points.
const FLATTEN_STEPS: u16 = 16;

/// The ten digits 0 … 9 ([`digits`]).
pub struct Digits(pub [Digit; 10]);

/// Collects a glyph's outline as an iced path and its flattened points, in em.
struct EmPen {
    builder: Builder,
    points: Vec<Point>,
    last: Point,
    per_unit: f32,
}

impl EmPen {
    fn at(&self, x: f32, y: f32) -> Point {
        Point::new(x * self.per_unit, -y * self.per_unit)
    }

    fn to(&mut self, p: Point) {
        self.points.push(p);
        self.last = p;
    }

    /// The curve `at(t)` for t in (0, 1], flattened.
    fn flatten(&mut self, at: impl Fn(f32) -> Point) {
        for i in 1..=FLATTEN_STEPS {
            self.points
                .push(at(f32::from(i) / f32::from(FLATTEN_STEPS)));
        }
    }
}

impl OutlinePen for EmPen {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        self.builder.move_to(p);
        self.to(p);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        self.builder.line_to(p);
        self.to(p);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        let (a, c, b) = (self.last, self.at(cx0, cy0), self.at(x, y));
        self.builder.quadratic_curve_to(c, b);
        self.flatten(|t| {
            let u = 1.0 - t;
            let w = [u * u, 2.0 * u * t, t * t];
            Point::new(
                w[0] * a.x + w[1] * c.x + w[2] * b.x,
                w[0] * a.y + w[1] * c.y + w[2] * b.y,
            )
        });
        self.last = b;
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let (a, c0, c1, b) = (
            self.last,
            self.at(cx0, cy0),
            self.at(cx1, cy1),
            self.at(x, y),
        );
        self.builder.bezier_curve_to(c0, c1, b);
        self.flatten(|t| {
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            Point::new(
                w[0] * a.x + w[1] * c0.x + w[2] * c1.x + w[3] * b.x,
                w[0] * a.y + w[1] * c0.y + w[2] * c1.y + w[3] * b.y,
            )
        });
        self.last = b;
    }

    fn close(&mut self) {
        self.builder.close();
    }
}

/// The digits of the static Nunito 900 file ([`theme::dot_face`]), read once; `None` if the file
/// does not parse (then no number is drawn).
#[must_use]
pub fn digits() -> Option<&'static Digits> {
    static DIGITS: OnceLock<Option<Digits>> = OnceLock::new();
    DIGITS
        .get_or_init(|| {
            let font = FontRef::new(theme::dot_face()).ok()?;
            let (size, location) = (FontSize::unscaled(), LocationRef::default());
            let per_unit = 1.0 / f32::from(font.metrics(size, location).units_per_em);
            let (charmap, outlines) = (font.charmap(), font.outline_glyphs());
            let metrics = font.glyph_metrics(size, location);
            let digit = |n: u8| -> Option<Digit> {
                let id = charmap.map(char::from(b'0' + n))?;
                let mut pen = EmPen {
                    builder: Builder::new(),
                    points: Vec::new(),
                    last: Point::ORIGIN,
                    per_unit,
                };
                outlines.get(id)?.draw((size, location), &mut pen).ok()?;
                let xs = pen.points.iter().map(|p| p.x);
                let ink = xs.fold((f32::INFINITY, f32::NEG_INFINITY), |(l, r), x| {
                    (l.min(x), r.max(x))
                });
                Some(Digit {
                    path: pen.builder.build(),
                    advance: metrics.advance_width(id)? * per_unit,
                    ink,
                    points: pen.points,
                })
            };
            let all: Vec<Digit> = (0..10).map(digit).collect::<Option<_>>()?;
            all.try_into().ok().map(Digits)
        })
        .as_ref()
}

/// Band number `n`'s digits at `size` px as (digit, its pen's x from the node's x), the pen's
/// origin on the baseline [`number_baseline`] below the node's centre: the glyphs set by their
/// advances with [`theme::DOT_NUMBER_TRACKING`] between them, the middle of their ink on the
/// node's x (not the advance box's middle). At most two digits (bands 1 …
/// 24); the second `None` for one.
#[must_use]
pub fn number_run(digits: &Digits, n: usize, size: f32) -> [Option<(usize, f32)>; 2] {
    let glyphs = if n >= 10 {
        [Some(n / 10 % 10), Some(n % 10)]
    } else {
        [Some(n), None]
    };
    let (mut pen, mut ink) = (0.0, (f32::INFINITY, f32::NEG_INFINITY));
    let mut pens = [None; 2];
    for (slot, d) in pens.iter_mut().zip(glyphs) {
        if let Some(d) = d {
            let g = &digits.0[d];
            ink = (
                ink.0.min(pen + g.ink.0 * size),
                ink.1.max(pen + g.ink.1 * size),
            );
            *slot = Some((d, pen));
            pen += g.advance * size + theme::DOT_NUMBER_TRACKING;
        }
    }
    let middle = (ink.0 + ink.1) / 2.0;
    pens.map(|p| p.map(|(d, x)| (d, x - middle)))
}

/// The baseline of a dot's number at `size` px, below the node's centre: its digit box (0 …
/// [`CAP_HEIGHT_EM`] em) centred [`theme::DOT_NUMBER_BELOW_CENTRE`] below it.
#[must_use]
pub fn number_baseline(size: f32) -> f32 {
    theme::DOT_NUMBER_BELOW_CENTRE + CAP_HEIGHT_EM * size / 2.0
}

/// Draws band number `n` on the dot at `centre` at `size` px in `colour` ([`number_run`]).
fn number(frame: &mut Frame, centre: Point, n: usize, size: f32, colour: Color) {
    let Some(digits) = digits() else { return };
    let baseline = centre.y + number_baseline(size);
    for (d, x) in number_run(digits, n, size).into_iter().flatten() {
        frame.with_save(|f| {
            f.translate(Vector::new(centre.x + x, baseline));
            f.scale(size);
            f.fill(&digits.0[d].path, colour);
        });
    }
}

/// `c` at opacity `a` (its own α replaced).
const fn at(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

/// `c` as a bypassed node showed it before the dot redesign (the measured bypass rule, kept with
/// its test): HSV saturation × [`BYPASSED_SATURATION`], value × [`BYPASSED_VALUE`]. Every channel
/// keeps its place between the lowest and highest channel, so the hue is unchanged.
#[must_use]
pub fn bypassed(c: Color) -> Color {
    let (max, min) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
    let v = max * BYPASSED_VALUE;
    let s = if max > 0.0 { (max - min) / max } else { 0.0 };
    let lo = v * (1.0 - s * BYPASSED_SATURATION);
    let map = |x: f32| {
        if max > min {
            lo + (x - min) / (max - min) * (v - lo)
        } else {
            v
        }
    };
    Color::from_rgba(map(c.r), map(c.g), map(c.b), c.a)
}

/// Canvas centre of `band`'s node: its position snapped to the nearest pixel centre.
#[must_use]
pub fn centre(band: &BandParams, layout: &Layout) -> Point {
    let p = node_pos(band, layout);
    let snap = |v: f64| snap_line((v + PIXEL_CENTRE) as f32);
    Point::new(snap(p.x), snap(p.y))
}

/// The fade values the dots are drawn from: the app's fade clock's
/// (`graph::fades::Clock::fades`). [`Fades::default`] — no band
/// leaving, no idle — is the build's "at once": a deselected dot takes the rest form in the frame of
/// its deselect, and a selected dot keeps the selected form with the pointer away.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Fades {
    /// The bands whose mark is leaving after a deselect (bit `i` band index `i`): while
    /// [`Self::mark`] is above 0 such a band, no longer selected, keeps the selected form's 15 px
    /// body and 12 px number with its mark at [`Self::mark`].
    pub leaving: u32,
    /// The leaving mark's strength: 1 at the fade's start … 0 at its end, where the dot takes the
    /// rest form in one step ("at the mark's fade's end").
    pub mark: f32,
    /// The pointer-away fade of every selected dot: 0 the selected form … 1
    /// the idle form, on its one t.
    pub idle: f32,
}

/// How far one dot's mark has faded ([`node`]): `mark` the deselect fade's strength (1 full … 0),
/// `idle` the pointer-away fade (0 selected … 1 idle). Read by the selected forms only; a held
/// dot's mark is always full.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// Knockout, plate and ring as one group at this opacity.
    pub mark: f32,
    /// Ring and knockout at 1 − `idle` of their strength, the plate from `--op-plate`
    /// toward `--op-plate-idle` by `idle`.
    pub idle: f32,
}

impl Look {
    /// The selected form as sheet 4a draws it at rest: the mark at full strength, not idle.
    pub const FULL: Look = Look {
        mark: 1.0,
        idle: 0.0,
    };

    /// Band `index`'s look under `fades`, `selected` and `held` or not ([`Fades`]): a leaving
    /// band's mark at [`Fades::mark`]; a selected band, not held, at [`Fades::idle`].
    #[must_use]
    pub fn of(fades: &Fades, index: usize, selected: bool, held: bool) -> Look {
        let leaving = fades.leaving & (1 << index) != 0;
        match (held, selected, leaving) {
            (true, ..) => Look::FULL,
            (false, true, _) => Look {
                mark: 1.0,
                idle: fades.idle.clamp(0.0, 1.0),
            },
            (false, false, true) => Look {
                mark: fades.mark.clamp(0.0, 1.0),
                idle: 0.0,
            },
            (false, false, false) => Look::FULL,
        }
    }
}

impl Fades {
    /// Whether band `index`, no longer selected, still shows the selected form: its mark is
    /// leaving and has not reached its end ("at the mark's fade's end … the rest form in
    /// one step").
    #[must_use]
    pub fn leaving(&self, index: usize) -> bool {
        self.leaving & (1 << index) != 0 && self.mark > 0.0
    }
}

/// `top` (its own α) over the opaque `ground`, a channel at a time.
fn over(top: Color, ground: Color) -> Color {
    let mix = |t: f32, g: f32| top.a * t + (1.0 - top.a) * g;
    Color::from_rgb(
        mix(top.r, ground.r),
        mix(top.g, ground.g),
        mix(top.b, ground.b),
    )
}

/// Draws the dot of band `index` at `centre` in `form` (sheet 4a; [`Form`]) with `look` (its
/// fades), its parts bottom to top — knockout, plate, body, ring, number — in palette
/// `p`. The ring is `--c-ring` = `--c-ink` (the palette's `ink`), the knockout and the
/// bypassed-and-selected body `--c-dot-knockout` = `--c-plot` (the palette's `display_bg_mid`, the
/// plot's ground). The number is `--band-m-on` — `--c-plot` in both modes
/// (light white, dark the ground's near-black; `theme::DOT_TEXT` = `PLOT`) — on the line-toned body,
/// `--band-m-line` on a bypassed one, `--c-dot-ink-dim` on a dimmed one.
///
/// **The dot knock-out**: first, under a rest, bypassed or dimmed body,
/// [`Shapes::ko_body`] in `--c-dot-knockout` at the palette's `dot_ko_alpha`; with the pointer away
/// (`look.idle` above 0, the mark full) [`Shapes::ko_disc`] at `dot_ko_alpha` × `idle` under the
/// knockout disc. Ground paint, not a mark: it takes no input.
///
/// **Deselecting** (`look.mark` below 1): the mark — knockout, plate and ring — as one
/// group at `look.mark`: the plate's disc less the ring in the plate-over-knockout colour, the ring
/// in `--c-ring`, each at that opacity, the body and number as selected. **Pointer away** (
/// `look.idle` above 0): the ring and the knockout at 1 − `idle` of their strength, the plate from
/// `--op-plate` toward [`theme::PLATE_IDLE_ALPHA`] by `idle`; at 1 the idle form — no ring, no
/// knockout, the plate at `--op-plate-idle`. A bypassed and selected dot takes the same two fades
/// from its own plate (`--op-plate` × `--op-dim`; the "held / away variants").
pub fn node(
    frame: &mut Frame,
    shapes: &Shapes,
    p: &theme::Palette,
    (centre, index): (Point, usize),
    form: Form,
    look: Look,
) {
    let (line, pop, plot) = (p.band_colour(index), p.band_pop(index), p.display_bg_mid);
    let ring = |a: f32| Fill {
        style: Style::Solid(at(p.ink, a)),
        rule: Rule::EvenOdd,
    };
    let held = matches!(form, Form::Held | Form::BypassedHeld);
    let look = if held { Look::FULL } else { look };
    // The dot knock-out: `--c-dot-knockout` = `--c-plot` at `--op-dot-ko`,
    // the first fill; light draws it too, at 0.285, the same paths as dark.
    let ko = p.dot_ko_alpha;
    frame.with_save(|f| {
        f.translate(Vector::new(centre.x, centre.y));
        if ko > 0.0 && matches!(form, Form::Rest | Form::Bypassed | Form::Dimmed) {
            f.fill(&shapes.ko_body, at(plot, ko));
        }
        match form {
            Form::Rest => f.fill(&shapes.body, line),
            Form::Bypassed => f.fill(&shapes.body, at(pop, p.dot_bypassed_alpha)),
            Form::Dimmed => f.fill(&shapes.body, at(line, theme::DIM)),
            Form::Selected | Form::Held | Form::BypassedSelected | Form::BypassedHeld => {
                let bypassed = matches!(form, Form::BypassedSelected | Form::BypassedHeld);
                let plate = match bypassed {
                    true => p.plate_alpha * theme::DIM,
                    false => p.plate_alpha,
                };
                if look.mark < 1.0 {
                    let group = Fill {
                        style: Style::Solid(at(over(at(pop, plate), plot), look.mark)),
                        rule: Rule::EvenOdd,
                    };
                    f.fill(&shapes.less_ring, group);
                    f.fill(&shapes.ring, ring(look.mark));
                } else {
                    let idle = look.idle;
                    if ko > 0.0 && idle > 0.0 {
                        f.fill(&shapes.ko_disc, at(plot, ko * idle));
                    }
                    if idle < 1.0 {
                        f.fill(&shapes.disc, at(plot, 1.0 - idle));
                    }
                    let a = plate + (theme::PLATE_IDLE_ALPHA - plate) * idle;
                    f.fill(&shapes.disc, at(pop, a));
                }
                match bypassed {
                    true => {
                        f.fill(&shapes.selected_body, plot);
                        f.fill(&shapes.selected_body, at(pop, p.dot_bypassed_alpha));
                    }
                    false => f.fill(&shapes.selected_body, line),
                }
                match (held, look.mark < 1.0 || look.idle >= 1.0) {
                    (true, _) => f.fill(&shapes.held_ring, ring(1.0)),
                    (false, false) => f.fill(&shapes.ring, ring(1.0 - look.idle)),
                    (false, true) => {}
                }
            }
        }
    });
    let colour = match form {
        Form::Rest | Form::Selected | Form::Held => plot,
        Form::Bypassed | Form::BypassedSelected | Form::BypassedHeld => line,
        Form::Dimmed => p.dot_ink_dim,
    };
    number(frame, centre, index + 1, form.number_px(), colour);
}

/// The canvas rectangle of a cut, Notch or tilt `band`'s 1 px stem: in its node's
/// column, from the row under the node's centre (hidden under the node) to the row before the
/// band's own curve at the node's frequency ([`stem_end`], rounded to its row and kept within one
/// row above the plot and its bottom), on whichever side the curve lies. `None` for shapes
/// without a stem and for a stem of no length (a flat curve through the node). The Notch's
/// bottom end is UNVERIFIED (to the curve here).
// [CNM item 3] 1 px wide, straight at the node's x; top hidden under the
// node; ends at the band's own curve; a node raised above its curve (create-drag-25k) has its
// stem running down to it.
#[must_use]
pub fn stem_rect(band: &BandParams, layout: &Layout) -> Option<Rectangle> {
    stem_rect_at(band, layout, 1.0)
}

/// [`stem_rect`] under Depth `scale`: the node on `band`'s own gain, the end on its curve as
/// drawn ([`heard`](crate::graph::geometry::heard), as the curves: `draw::Bands::drawn`).
#[must_use]
pub fn stem_rect_at(band: &BandParams, layout: &Layout, scale: f64) -> Option<Rectangle> {
    let curve = stem_end(&crate::graph::geometry::heard(band, scale), layout)?;
    let centre = centre(band, layout);
    let (plot_top, bottom) = (layout.plot_top(), layout.plot_bottom());
    // `max` then `min`, not `clamp`: a canvas shorter than the bottom strip has bottom < top − 1.
    let curve = curve.round().max(plot_top - 1.0).min(bottom);
    let node = f64::from(centre.y) - PIXEL_CENTRE;
    let (top, end) = if curve > node {
        (node + 1.0, curve)
    } else {
        (curve + 1.0, node)
    };
    (end > top).then(|| {
        let origin = Point::new(centre.x - 0.5, top as f32);
        Rectangle::new(origin, Size::new(STEM_WIDTH, (end - top) as f32))
    })
}

/// Where `band`'s stem ends: its own curve at its frequency, for the shapes whose node is off that
/// curve — a cut or a Notch ([`stem_end_y`]) and a Tilt Shelf or an Even Tilt, whose node sits at
/// (f, gain) and whose curve crosses 0 dB at f ("on a
/// band-colour stem above the curve"); `None` for the shapes without one.
fn stem_end(band: &BandParams, layout: &Layout) -> Option<f64> {
    match band.shape {
        Shape::TiltShelf | Shape::FlatTilt => Some(layout.y_of_db(band_db(band, band.freq_hz))),
        _ => stem_end_y(band, layout),
    }
}

/// The pieces of `band`'s stem as drawn: [`stem_rect`]'s rows, [`STEM_PX`] wide ending at its
/// right edge (columns c − 1 and c). Solid, one piece; `dashed`, the parts of the dashes
/// ([`theme::DASH_BYPASSED_PX`], counted from the node's centre along the stem, each with its
/// round caps — half the width beyond each end of its "on" length, as a stroke's) that fall
/// inside those rows. [`stem`] draws each with round ends.
/// `scale`: Depth ([`stem_rect_at`]).
#[must_use]
pub fn stem_pieces(
    band: &BandParams,
    layout: &Layout,
    (dashed, scale): (bool, f64),
) -> Vec<Rectangle> {
    let Some(r) = stem_rect_at(band, layout, scale) else {
        return Vec::new();
    };
    let x = r.x + STEM_WIDTH - STEM_PX;
    let piece = |top: f32, bottom: f32| {
        Rectangle::new(Point::new(x, top), Size::new(STEM_PX, bottom - top))
    };
    if !dashed {
        return vec![piece(r.y, r.y + r.height)];
    }
    let cap = STEM_PX / 2.0;
    let [on, off] = theme::DASH_BYPASSED_PX;
    let from = centre(band, layout).y;
    let down = r.y >= from;
    let (near, far) = if down {
        (r.y - from, r.y + r.height - from)
    } else {
        (from - (r.y + r.height), from - r.y)
    };
    let mut pieces = Vec::new();
    let mut start = 0.0_f32;
    while start - cap < far {
        let (a, b) = ((start - cap).max(near), (start + on + cap).min(far));
        if b > a {
            let (top, bottom) = if down {
                (from + a, from + b)
            } else {
                (from - b, from - a)
            };
            pieces.push(piece(top, bottom));
        }
        start += on + off;
    }
    pieces
}

/// Draws band `index`'s stem ([`stem_pieces`]), each piece a rounded rectangle whose ends are
/// the stroke's round caps (radius half the width, less on a piece shorter than the width):
/// `--band-m-line` at `--op-stem` (the palette's `node_stem_alpha`), solid, selected
/// or held alike; bypassed at `--op-dim`, dashed `--dash-bypassed`; `dimmed` by another band's
/// solo at `--op-dim`, solid. Under the whole plug-in's bypass the stem keeps these
/// and its α takes `k`, the global bypass's factor (1, or [`theme::DIM`] while bypassed: the bypass group
/// per item, each member of L5 – L9 at its own α × 0.38). `scale`: Depth, which moves the stem's
/// end on the band's curve and not its node ([`stem_rect_at`]).
pub fn stem(
    frame: &mut Frame,
    p: &theme::Palette,
    layout: &Layout,
    (band, index, scale): (&BandParams, usize, f64),
    (dimmed, k): (bool, f32),
) {
    let alpha = if !band.enabled || dimmed {
        theme::DIM
    } else {
        p.node_stem_alpha
    } * k;
    let pieces = stem_pieces(band, layout, (!band.enabled, scale));
    if pieces.is_empty() {
        return;
    }
    let path = Path::new(|b| {
        for r in &pieces {
            let radius = (STEM_PX / 2.0).min(r.height / 2.0);
            b.rounded_rectangle(r.position(), r.size(), radius.into());
        }
    });
    frame.fill(&path, at(p.band_colour(index), alpha));
}

/// The overlay layer with the plug-in not bypassed, no dot held and no fade running: [`draw_in`].
pub fn draw(frame: &mut Frame, layout: &Layout, bands: &Bands) {
    draw_in(frame, layout, bands, (0, Fades::default()), false);
}

/// The overlay layer in the thread's palette: [`draw_with`].
pub fn draw_in(
    frame: &mut Frame,
    layout: &Layout,
    bands: &Bands,
    marks: (u32, Fades),
    bypassed: bool,
) {
    draw_with(frame, theme::palette(), layout, bands, marks, bypassed);
}

/// The overlay layer in palette `p`: every stem in band order (L9), then the
/// dots that are neither selected, held nor leaving in band order (L11a), then the selected, held
/// and leaving ones in band order over them (L11b). `marks`: the bands a dot drag holds,
/// bit `i` band index `i` (every dot of a group drag, A-15), and the fade values
/// ([`Fades`]: a leaving mark; the pointer-away fade). A dot is dimmed
/// ([`Form::Dimmed`]) while another band is soloed ([`Dim`]) or while the whole plug-in
/// is `bypassed`; the soloed band's dot keeps its form.
pub fn draw_with(
    frame: &mut Frame,
    p: &theme::Palette,
    layout: &Layout,
    bands: &Bands,
    (held, fades): (u32, Fades),
    bypassed: bool,
) {
    stems_with(frame, p, layout, bands, 1.0);
    dots_with(frame, p, layout, bands, (held, fades), (bypassed, false));
}

/// The stems of [`draw_with`] alone (L9), in palette `p`, each one's α × `k` (the global bypass's
/// factor, [`stem`]): while the whole plug-in is bypassed they are members of the bypass group's L5 – L9
/// and the dots take their own dimmed form ([`dots_in`]), so the product draws the overlay in
/// these two parts. [`draw_with`] passes 1 (its stems as with bypass off). Each stem ends on its
/// band's curve under the bands' Depth ([`stem`]).
pub fn stems_with(frame: &mut Frame, p: &theme::Palette, layout: &Layout, bands: &Bands, k: f32) {
    let dim = Dim::of(Solo::of(bands).as_ref());
    for (index, band, _) in bands.used() {
        let scale = bands.gain_scale;
        stem(frame, p, layout, (band, index, scale), (dim.dims(index), k));
    }
}

/// [`stems_with`] in the thread's palette.
pub fn stems_in(frame: &mut Frame, layout: &Layout, bands: &Bands, k: f32) {
    stems_with(frame, theme::palette(), layout, bands, k);
}

/// [`dots_with`] in the thread's palette.
pub fn dots_in(
    frame: &mut Frame,
    layout: &Layout,
    bands: &Bands,
    marks: (u32, Fades),
    under: (bool, bool),
) {
    dots_with(frame, theme::palette(), layout, bands, marks, under);
}

/// The dots of [`draw_with`] alone (L11a, L11b), in palette `p`, `under` the whole plug-in's
/// bypass and the window size list, each open or not (`(bypassed, size_list)`). While the whole
/// plug-in is `bypassed` every dot takes the dimmed form and is drawn over the dimmed
/// members of L5 – L9, with no veil over it ("the dots take the dimmed form"):
/// its number `--c-ink-2` at full strength. While the window size list is
/// open (`size_list`) every dot draws as if not selected ([`dot_form`]); the paint order stays.
pub fn dots_with(
    frame: &mut Frame,
    p: &theme::Palette,
    layout: &Layout,
    bands: &Bands,
    (held, fades): (u32, Fades),
    (bypassed, size_list): (bool, bool),
) {
    let dim = Dim::of(Solo::of(bands).as_ref());
    let shapes = Shapes::new();
    let is_held = |index: usize| held & (1 << index) != 0;
    let marked = |(i, _, selected): &(usize, &BandParams, bool)| {
        *selected || is_held(*i) || fades.leaving(*i)
    };
    for on_top in [false, true] {
        for (index, band, selected) in bands.used().filter(|b| marked(b) == on_top) {
            let dimmed = bypassed || dim.dims(index);
            let dot = (index, selected, is_held(index));
            let (form, look) = dot_form(&fades, dot, (band.enabled, dimmed), size_list);
            node(frame, &shapes, p, (centre(band, layout), index), form, look);
        }
    }
}

/// The drawn form and look of band `index`'s dot, `selected` and `held` or not, `enabled` and
/// `dimmed` or not, under `fades`, with the window size list open (`size_list`) or not.
///
/// With the list open the dot draws as if not selected — [`Form::Rest`] / [`Form::Bypassed`] and
/// the unselected look ([`Look::FULL`]) — whatever its selection, and a leaving mark is not drawn
/// either: with B1 selected and its Resize menu open no ring shows on B1, the ring's
/// pixels reading as the unselected dot's, while the panel stays the selected state's
/// (measured after a resize,
/// both repeats). The selection itself is unchanged. Held and
/// dimmed forms are as with the list closed (no dot drag runs while it is open: a press that
/// starts one closes the list first). However the list was opened (the grip, or `?` →
/// `Window size ▸`), the rule is the same.
#[must_use]
pub fn dot_form(
    fades: &Fades,
    (index, selected, held): (usize, bool, bool),
    (enabled, dimmed): (bool, bool),
    size_list: bool,
) -> (Form, Look) {
    if size_list {
        return (form_held(false, held, enabled, dimmed), Look::FULL);
    }
    let shown = selected || fades.leaving(index);
    let form = form_held(shown, held, enabled, dimmed);
    (form, Look::of(fades, index, selected, held))
}

#[cfg(test)]
#[path = "dots_product_tests.rs"]
mod dots_product_tests;

#[cfg(test)]
#[path = "size_list_dots_tests.rs"]
pub(crate) mod size_list_dots_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "render")]
    use crate::graph::layout::FreqView;

    /// A dot dimmed by solo is the same dot, weaker. Three
    /// frames of `solo-bell-1k` (B1 Bell 1 kHz +6 dB soloed and selected, B2 Bell 200 Hz −4 dB):
    /// **on** (the scene), **off** (Solo off, same selection) and **R** (on with B2's slot not
    /// used: B2's dot, curve and part of the composite gone; B1's solo picture and the grid
    /// unchanged). P is B2's dot's own pixel off its curve: in the ±8 box around B2's centre
    /// ([`centre`] on the scene's layout; today (438, 350)) the nearest pixel (ties: smaller row,
    /// then smaller column) that in **off** lies in the finder window of B2's palette colour
    /// (every channel in [c − 10, halfway to white + 10]) and lies at least 3 rows beyond both
    /// B2's curve row and the composite's row at its column, on the side of B2's node away from
    /// the 0 dB line. Every curve and fill lies on the other side of P, so a frame without B2's
    /// dot shows at P only the display under it, which R shows (today P = (438, 353)). Asserted:
    /// P exists (B2's dot is drawn without solo); with solo P is darker than without (direction
    /// only); and P differs from R (the dimmed dot is drawn, not removed). The ring stack's
    /// colours this test held before are in
    /// [`dimmed_node_rings_are_the_stacked_node`].
    #[test]
    #[cfg_attr(
        not(feature = "render"),
        ignore = "reads renders: needs the render feature"
    )]
    fn dimmed_node_rings_are_the_stacked_node() {
        #[cfg(feature = "render")]
        solo_dims_b2_s_dot_in_place();
    }

    /// [`dimmed_node_rings_are_the_stacked_node`]'s body (the render feature).
    #[cfg(feature = "render")]
    fn solo_dims_b2_s_dot_in_place() {
        use crate::graph::geometry::{band_db, composite_db_at};
        use crate::scenes::render::{Rendered, render};
        use crate::scenes::{solo_bell_1k, solo_bell_1k_snapshot};

        let px = |img: &Rendered, (x, y): (i32, i32)| {
            let i = ((y as u32 * img.width + x as u32) * 4) as usize;
            [0, 1, 2].map(|c| i32::from(img.rgba[i + c]))
        };
        let luma = |img: &Rendered, p| {
            let [r, g, b] = px(img, p).map(f64::from);
            0.299 * r + 0.587 * g + 0.114 * b
        };
        let scene = solo_bell_1k();
        let mut solo_off = solo_bell_1k();
        solo_off.state.snapshot = solo_bell_1k_snapshot(false);
        let mut no_b2 = solo_bell_1k();
        no_b2.state.snapshot.bands[1].used = false;
        let [on, off, r] = [&scene, &solo_off, &no_b2].map(|s| render(s).expect("render"));

        let range = scene.state.snapshot.display_range;
        let layout = Layout::new(scene.size, scene.regions, range, FreqView::full());
        let snapshot = solo_bell_1k_snapshot(false);
        let b2 = snapshot.bands[1].params;
        let c = centre(&b2, &layout);
        let (cx, cy) = (c.x.floor() as i32, c.y.floor() as i32);
        // The finder window of B2's palette colour: [c − 10, halfway to white + 10].
        let ch = |k: Color| {
            let [r, g, b, _] = k.into_rgba8();
            [r, g, b].map(i32::from)
        };
        let colour = theme::palette().band_colour(1);
        let half = |v: f32| v + (1.0 - v) * 0.5;
        let lo = ch(colour);
        let hi = ch(Color::from_rgb(
            half(colour.r),
            half(colour.g),
            half(colour.b),
        ));
        let on_body = |p| {
            let q = px(&off, p);
            (0..3).all(|i| q[i] >= lo[i] - 10 && q[i] <= hi[i] + 10)
        };
        // At least 3 rows beyond B2's curve and the composite, away from the 0 dB line.
        let row_of = |db: f64| (layout.y_of_db(db) + 0.5).floor() as i32;
        let below = f64::from(c.y) > layout.y_of_db(0.0);
        let off_curves = |(x, y): (i32, i32)| {
            let column = f64::from(x);
            let curve = row_of(band_db(&b2, layout.freq_of_x(column)));
            let composite = row_of(composite_db_at(&snapshot, &layout, column));
            if below {
                y >= curve.max(composite) + 3
            } else {
                y <= curve.min(composite) - 3
            }
        };
        let p = (-8..=8)
            .flat_map(|dy| (-8..=8).map(move |dx| (dx, dy)))
            .map(|(dx, dy)| (cx + dx, cy + dy))
            .filter(|&p| on_body(p) && off_curves(p))
            .min_by_key(|&(x, y)| ((x - cx).pow(2) + (y - cy).pow(2), y, x))
            .expect("B2's dot is drawn without solo: a body pixel off the curves in its box");
        let (a, b, without) = (luma(&on, p), luma(&off, p), luma(&r, p));
        assert!(
            a < b - 2.0,
            "{p:?}: B2's dot dimmed: luma {a:.1} with Solo, {b:.1} without"
        );
        assert!(
            (a - without).abs() > 2.0,
            "{p:?}: B2's dot drawn, not removed: luma {a:.1} with Solo, {without:.1} without B2"
        );
    }

    /// The bypass colour rule (S × 0.453/0.689, V × 203/228, hue kept), worked by
    /// hand for the input (63, 184, 175) (an earlier band 1 colour, written as a
    /// literal input; the theme tests pin the palette): V 184 → 163.8; S 121/184 =
    /// 0.6576 → 0.4321, so the lowest channel is 163.8 × 0.5679 = 93.0; blue keeps its place
    /// (112/121 of the way): 93.0 + 0.9256 × 70.8 = 158.5. A grey only darkens (V); black stays
    /// black. ±1 per channel.
    #[test]
    fn bypassed_disc_colour() {
        let ch = |c: Color| [c.r, c.g, c.b].map(|v| v * 255.0);
        let cases = [
            (Color::from_rgb8(63, 184, 175), [93.0, 163.8, 158.5]),
            (Color::from_rgb8(100, 100, 100), [89.0, 89.0, 89.0]),
            (Color::BLACK, [0.0, 0.0, 0.0]),
        ];
        for (colour, want) in cases {
            let got = ch(bypassed(colour));
            let ok = (0..3).all(|i| (got[i] - want[i]).abs() <= 1.0);
            assert!(ok, "{:?} → {got:?}, want {want:?}", ch(colour));
        }
    }
}
