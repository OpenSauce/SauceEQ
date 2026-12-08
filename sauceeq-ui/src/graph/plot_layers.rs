//! The plot's three upper canvases: canvas 3, [`Edges`] — the range button (L13a) and the meter
//! with its readout block (L13b) —, canvas 4, [`Marks`] — the dots (L11a, L11b), the ghost (L11c)
//! and the creation-shape mark of a creation drag (L11d), with the dots' numbers drawn last — and
//! canvas 5, [`Readouts`] — the hover readout (L14). All lie over the band canvas
//! ([`super::Graph`]) in the plot's `Stack` ([`super::element`]), so the dots lie over every scale
//! label and over the range button, the meter groove and the readout block (a dot at
//! the plot's edges stays visible and takes the press first), and the hover readout over the dots.
//! While the range list is open its own layer, above the whole plot, draws the button (Edges
//! leaves it out), so the open button and its list lie above the dots.
//!
//! **Input (B3).** iced's `Stack` levitates the cursor for the children below any child whose
//! `mouse_interaction` is not `Interaction::None`, and the band canvas drops a press, a move or a
//! wheel without a cursor position. So neither program here overrides `Program::update` (the
//! default captures nothing) nor `Program::mouse_interaction` (the default is `None`): every event
//! reaches the band canvas as before.
//!
//! **Caches (rule C).** Each canvas keeps the display it last drew and clears its caches under
//! the band canvas's [`Cleared`] conditions, computed by the one shared function (`step`); a
//! cache keeps the field of its content: the dots `overlay`, the ghost and the creation-shape
//! mark (the drag's or the ghost's) `preview` (the mark also under its own key,
//! [`MarkLayers::sync_drag_mark`]), the range button
//! and the meter readout `labels`, the meter `meter`, the hover readout `readout`. A change of mode
//! clears every one (`step` returns [`Cleared::ALL`]). The knock-out under the
//! dots clears under `overlay` and on any label change: `labels`, or the
//! frequency labels' own condition (the band canvas's `scales`: [`scales_moved`] and the readout's
//! ramp key, [`MarkLayers::sync_ramp`]). The plates it is cut from are kept apart and placed
//! again (their texts shaped) only when a label moves: a new layout (size, range, analyzer range,
//! view) or a new ramp key ([`MarkLayers::plates`]) — a dot drag far from every label shapes none.

use std::cell::{Cell, Ref, RefCell};

use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, Path};
use iced::{Point, Rectangle, Renderer, Theme, Vector};

use super::layout::Layout;
use super::{
    Cleared, Display, DrawnIn, Graph, clear_named, draw, preview_look, scales_moved, step,
};
use crate::app::Message;
use crate::theme;

/// Canvas 4 of the plot: the knock-outs, the dots, then the ghost; the dots' numbers
/// are its text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Marks<'a>(pub Graph<'a>);

/// Canvas 3 of the plot, under the dots: the range button while its list is closed,
/// the meter's readout block and text, the meter. Its caches are a [`ReadoutLayers`]' `range` and
/// `meter`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edges<'a>(pub Graph<'a>);

/// Canvas 5 of the plot, over the dots: the hover readout. Its cache is a [`ReadoutLayers`]'
/// `readout`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Readouts<'a>(pub Graph<'a>);

/// [`Marks`]' caches and the display they last drew.
#[derive(Debug, Default)]
pub struct MarkLayers {
    /// The knock-out under every dot ([`knockouts`]), drawn before every dot
    /// (K1): cleared under [`Cleared::overlay`] (with the dots), [`Cleared::labels`] (the range,
    /// which moves the gain labels, and the meter readout's text, which moves nothing here) and
    /// the frequency labels' condition ([`scales_moved`], [`Self::sync_ramp`]). A refill reads
    /// the plates kept in [`Self::plates`], so a clear that moved no label shapes no text.
    knockouts: canvas::Cache,
    /// Every scale label's plate ([`draw::scales::plates`]) and the layout and ramp key they were
    /// placed at: placed again only when either differs ([`Self::plates`]).
    plates: RefCell<Vec<draw::scales::Plate>>,
    /// The layout and ramp key [`Self::plates`] were last placed at; `None` before the first.
    plates_at: Cell<Option<(Layout, Option<f64>)>>,
    /// How many times the plates were placed (each placing shapes every label's text).
    plate_fills: Cell<u32>,
    /// The frequency labels' ramp key at the last draw ([`draw::readout::ramp_key`]), as the band
    /// canvas's `scales` cache keeps it: a label the readout hides has no plate to knock out.
    ramp: Cell<Option<f64>>,
    /// The dynamic bands' marks under the dots ([`draw::dynamics::marks`]: tabs, range handle,
    /// beads), each over its own label knock-out: cleared with the knock-outs, under
    /// [`Cleared::dim`] (the global bypass's factor) and when only the moves change
    /// ([`super::moved_only`]).
    dynamics: canvas::Cache,
    /// The dots ([`draw::dots`], L11a, L11b), the plug-in not bypassed: cleared under
    /// [`Cleared::overlay`].
    dots: canvas::Cache,
    /// The dots while the plug-in is bypassed, every one in its dimmed form,
    /// over the band canvas's dimmed L5 – L9: cleared under [`Cleared::overlay`], so the bypass flag
    /// picks a cache and clears none.
    dots_bypassed: canvas::Cache,
    /// The ghost ([`draw::preview`]'s `Look::Ghost`, L11c) and then the creation-shape mark —
    /// the creation drag's or, without one, the ghost's
    /// ([`draw::preview::draw_drag_mark`], L11d): cleared under
    /// [`Cleared::preview`] and when the mark's key changes ([`Self::sync_drag_mark`]).
    ghost: canvas::Cache,
    /// The ghost's rounded square, built once and translated ([`draw::preview::Ghost`]).
    ghost_shape: draw::preview::Ghost,
    /// The creation-shape mark at the last draw ([`draw::preview::drag_mark`], else
    /// [`draw::preview::ghost_mark`]: never both): the `ghost`
    /// cache's key beside [`Cleared::preview`] (rule C — reported by no
    /// [`Cleared`] field; [`Self::sync_drag_mark`]).
    drag_mark: Cell<Option<draw::preview::DragMark>>,
    /// The mark's block, built once and translated ([`draw::preview::MarkBlock`]).
    drag_block: draw::preview::MarkBlock,
    /// The display last drawn.
    drawn: Cell<Option<Display>>,
    /// The palette the caches were last filled in (`super::mode_changed`).
    drawn_in: DrawnIn,
}

impl MarkLayers {
    /// Clears the caches `display` changes against the last drawn one; returns the conditions.
    pub fn sync(&self, display: &Display) -> Cleared {
        let Some((last, cleared)) = step(&self.drawn, &self.drawn_in, display) else {
            return Cleared::default();
        };
        // As the band canvas's `scales`: only a change of mode returns `ALL`.
        let scales = scales_moved(&last, display) || cleared == Cleared::ALL;
        clear_named(&self.caches(&cleared, scales));
        // The handle's pointed and dragged looks follow the pointer.
        if super::moved_only(&last, display, &cleared) || last.dyn_pointer != display.dyn_pointer {
            self.dynamics.clear();
        }
        cleared
    }

    /// Every cache of this canvas, by name, with whether `cleared` (and `scales`: the frequency
    /// labels moved, [`scales_moved`]) clears it — rule C's map. Triggers outside it, as for the
    /// band canvas's `scales`: the knock-outs and the dynamic marks also clear when the readout's
    /// ramp key changes ([`Self::sync_ramp`]), the dynamic marks when only the moves change.
    pub(crate) fn caches(
        &self,
        cleared: &Cleared,
        scales: bool,
    ) -> [(&'static str, &canvas::Cache, bool); 5] {
        let knockouts = cleared.overlay || cleared.labels || scales;
        [
            ("dynamics", &self.dynamics, knockouts || cleared.dim),
            ("dots", &self.dots, cleared.overlay),
            ("dots_bypassed", &self.dots_bypassed, cleared.overlay),
            // Also cleared by `sync_ramp` (the labels' ramp beside the readout), outside this map.
            ("knockouts", &self.knockouts, knockouts),
            ("ghost", &self.ghost, cleared.preview),
        ]
    }

    /// Records the creation-shape mark of this draw ([`draw::preview::drag_mark`], else the
    /// ghost's [`draw::preview::ghost_mark`]: its place and shape, `None` with neither) and
    /// clears the `ghost` cache alone when it differs
    /// from the last one: the mark goes in the frame [`Display::drawn_out`] turns `None` (the drawn-out
    /// moment as built: the release), a frame whose bands and preview may not change, and it moves
    /// below the node when a hover box comes above it (a hover change no condition reports); the
    /// ghost's mark takes its side from the hovered band's box, which the key follows too.
    /// Not a [`Cleared`] condition (rule C). Returns whether it cleared.
    pub(crate) fn sync_drag_mark(&self, key: Option<draw::preview::DragMark>) -> bool {
        let changed = self.drag_mark.replace(key) != key;
        if changed {
            self.ghost.clear();
        }
        changed
    }

    /// Records the frequency labels' ramp key of this draw ([`draw::readout::ramp_key`]) and
    /// clears the knock-outs when it differs from the last one — the band canvas's
    /// `Layers::sync_ramp` for the same labels (a label the readout hides loses its plate, so its
    /// knock-out goes). Returns whether it cleared.
    fn sync_ramp(&self, key: Option<f64>) -> bool {
        let changed = self.ramp.replace(key) != key;
        if changed {
            self.knockouts.clear();
            self.dynamics.clear();
        }
        changed
    }

    /// The scale labels' plates on `layout` with the readout at `readout_x` (ramp key `key`,
    /// [`draw::readout::ramp_key`]), placed again only when the layout or the key differs from
    /// the last placing — rule C's label condition; the knock-outs' own clears (`overlay`,
    /// `labels`) reuse them.
    fn plates(
        &self,
        layout: &Layout,
        readout_x: Option<f64>,
        key: Option<f64>,
    ) -> Ref<'_, [draw::scales::Plate]> {
        if self.plates_at.get() != Some((*layout, key)) {
            let mut plates = self.plates.borrow_mut();
            plates.clear();
            plates.extend(draw::scales::plates(layout, readout_x));
            self.plates_at.set(Some((*layout, key)));
            self.plate_fills.set(self.plate_fills.get() + 1);
        }
        Ref::map(self.plates.borrow(), Vec::as_slice)
    }
}

/// How far inside a plate's edge the knock-out starts, px: one pixel, so the knock-out's
/// anti-aliased edge never falls on a pixel the plate's own edge covers only in part (filling
/// `--c-plot` there again would show the plate's edge harder than the plate alone does). No ink
/// lies that close to a plate's edge: [`theme::LABEL_PAD`] beside the text, ≥ 2.4 rows above
/// and below its digits.
const KNOCKOUT_INSET_PX: f32 = 1.0;
const _: () = assert!(KNOCKOUT_INSET_PX < theme::LABEL_PAD);
// And above and below the ink: gain and analyzer digits centred on their plates, frequency digits
// `FREQ_BASELINE_ABOVE_PLOT_BOTTOM` above the plate's bottom.
const _: () = {
    use draw::scales::{DB_LABEL_ROWS, FREQ_BASELINE_ABOVE_PLOT_BOTTOM, FREQ_LABEL_ROWS};
    let (h, base) = (theme::LABEL_H, FREQ_BASELINE_ABOVE_PLOT_BOTTOM);
    assert!((h - DB_LABEL_ROWS) / 2.0 > KNOCKOUT_INSET_PX);
    assert!((h - draw::scales::GRAY_LABEL_ROWS) / 2.0 > KNOCKOUT_INSET_PX);
    assert!(base > KNOCKOUT_INSET_PX && h - base - FREQ_LABEL_ROWS > KNOCKOUT_INSET_PX);
};

/// The largest distance, px, between the knock-out's disc or a plate's corner and the polygon
/// that stands for it (chords inside the curve).
const KNOCKOUT_FLATTEN_PX: f32 = 0.01;

/// The knock-out under every dot:
/// for each used band, the disc of radius `--r-plate` ([`theme::PLATE_RADIUS`]) on its node
/// ([`draw::nodes::centre`]) intersected with each of `plates`, the scale labels' plates as drawn
/// now ([`draw::scales::plates`], kept by [`MarkLayers::plates`]), filled in
/// `--c-plot`. A label lies on its opaque `--c-plot` plate, so the fill leaves exactly what the
/// plate shows without the label's ink; outside the plates nothing is filled, and a label the
/// disc covers only in part keeps the rest of its ink. Drawn the same in every state of the dot,
/// bypassed or not: it reads only the used bands' nodes, never a dot's form, its fades or the
/// held marks.
pub(crate) fn knockouts(
    frame: &mut Frame,
    layout: &Layout,
    bands: &draw::Bands,
    plates: &[draw::scales::Plate],
) {
    if plates.is_empty() {
        return;
    }
    let colour = theme::palette().display_bg_mid;
    for (_, band, _) in bands.used() {
        let centre = draw::nodes::centre(band, layout);
        for plate in plates {
            if let Some(path) = knockout(centre, theme::PLATE_RADIUS, plate) {
                frame.fill(&path, colour);
            }
        }
    }
}

/// The disc of `radius` about `centre` intersected with `plate` inset by [`KNOCKOUT_INSET_PX`]
/// (its corners concentric), as one convex polygon; `None` where they do not meet.
fn knockout(centre: Point, radius: f32, plate: &draw::scales::Plate) -> Option<Path> {
    let i = KNOCKOUT_INSET_PX;
    let r = plate.rect;
    let (left, top, right, bottom) = (r.x + i, r.y + i, r.x + r.width - i, r.y + r.height - i);
    let apart = centre.x + radius <= left
        || centre.x - radius >= right
        || centre.y + radius <= top
        || centre.y - radius >= bottom;
    if apart || right <= left || bottom <= top {
        return None;
    }
    let corner = (plate.radius - i).clamp(0.0, (right - left).min(bottom - top) / 2.0);
    // The plate's outline, clockwise on screen (y down): every interior point lies on the
    // non-negative side of each edge (`side`).
    let mut outline = Vec::new();
    let quarter = steps(corner, std::f32::consts::FRAC_PI_2);
    for (k, (cx, cy)) in [
        (right - corner, top + corner),
        (right - corner, bottom - corner),
        (left + corner, bottom - corner),
        (left + corner, top + corner),
    ]
    .into_iter()
    .enumerate()
    {
        let start = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::FRAC_PI_2;
        for s in 0..=quarter {
            let a = start + std::f32::consts::FRAC_PI_2 * s as f32 / quarter as f32;
            outline.push(Point::new(cx + corner * a.cos(), cy + corner * a.sin()));
        }
    }
    let n = steps(radius, std::f32::consts::TAU);
    let mut poly: Vec<Point> = (0..n)
        .map(|s| {
            let a = std::f32::consts::TAU * s as f32 / n as f32;
            centre + Vector::new(radius * a.cos(), radius * a.sin())
        })
        .collect();
    for k in 0..outline.len() {
        let (a, b) = (outline[k], outline[(k + 1) % outline.len()]);
        if a.distance(b) > f32::EPSILON {
            poly = clip(&poly, a, b);
        }
        if poly.len() < 3 {
            return None;
        }
    }
    Some(Path::new(|p| {
        p.move_to(poly[0]);
        for &q in &poly[1..] {
            p.line_to(q);
        }
        p.close();
    }))
}

/// The number of chords that stand for an arc of `angle` radians and `radius` px within
/// [`KNOCKOUT_FLATTEN_PX`] (at least one).
fn steps(radius: f32, angle: f32) -> usize {
    if radius <= KNOCKOUT_FLATTEN_PX {
        return 1;
    }
    let per_chord = 2.0 * (1.0 - KNOCKOUT_FLATTEN_PX / radius).acos();
    ((angle / per_chord).ceil() as usize).max(1)
}

/// The part of the convex polygon `poly` on the non-negative side of the line `a` → `b`
/// (Sutherland–Hodgman, one edge).
fn clip(poly: &[Point], a: Point, b: Point) -> Vec<Point> {
    let side = |p: Point| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    let mut out = Vec::with_capacity(poly.len() + 1);
    for (k, &p) in poly.iter().enumerate() {
        let q = poly[(k + 1) % poly.len()];
        let (sp, sq) = (side(p), side(q));
        if sp >= 0.0 {
            out.push(p);
        }
        if (sp >= 0.0) != (sq >= 0.0) {
            out.push(p + (q - p) * (sp / (sp - sq)));
        }
    }
    out
}

/// Whether a hover box shows above the node of the band `display` draws out (the
/// creation drag's mark then goes below the node): the box shows for the hovered band
/// (`param_display::model` with the band hovered: at once, full strength), placed by its layout's
/// rule (`param_display::geometry`); `false` while no band is drawn out, while
/// another is hovered, and with the Help menu's box switched off ([`Display::param_box`]).
pub(crate) fn box_above(display: &Display, layout: &Layout) -> bool {
    let Some(band) = display.drawn_out else {
        return false;
    };
    let hovered = display.hover.and_then(|h| h.band) == Some(band);
    let placed = hovered.then(|| placed_box(display, layout, band)).flatten();
    placed.is_some_and(|p| p.side == crate::param_display::placement::Side::Above)
}

/// The band whose hover box the marks canvas takes as drawn now: the hovered band (the box shows
/// at once with the hover, `param_display::state::Visibility::shown`). The box a leave holds and
/// fades (up to 1.265 s after it) is the app's (`SauceApp::param_display`) and does not reach the
/// graph's [`Display`]: until it does, the held box is not read here.
pub(crate) fn drawn_box(display: &Display) -> Option<sauceeq_dsp::band::BandId> {
    display.hover.and_then(|h| h.band)
}

/// The creation-shape mark `display` draws on `layout`, and the `ghost` cache's key beside
/// [`Cleared::preview`] ([`MarkLayers::sync_drag_mark`]): the creation drag's
/// ([`draw::preview::drag_mark`]) or, without one, the ghost's ([`draw::preview::ghost_mark`]) —
/// a press ends the ghost, so never both. `boxed`: the band whose hover box is drawn now, at any
/// strength above 0 (hold and fade included; `None` with no box): the ghost's mark goes below the
/// ghost while the ghost's row is below that box's middle row ([`ghost_box_middle`]). The box is
/// placed only while a ghost shows.
pub(crate) fn mark_key(
    display: &Display,
    layout: &Layout,
    boxed: Option<sauceeq_dsp::band::BandId>,
) -> Option<draw::preview::DragMark> {
    let above = box_above(display, layout);
    let drag = draw::preview::drag_mark(layout, &display.bands, display.drawn_out, above);
    drag.or_else(|| {
        let look = preview_look(display, layout, true)?;
        let middle = ghost_box_middle(display, layout, boxed);
        draw::preview::ghost_mark(layout, Some(look), middle)
    })
}

/// The middle row of the hover box of `boxed` while one shows (the ghost's mark then goes below
/// the ghost while the ghost's row is below it), placed as [`box_above`] places it —
/// `param_display::geometry` at full strength; `None` with no box, a band not used, and with the
/// Help menu's box switched off.
pub(crate) fn ghost_box_middle(
    display: &Display,
    layout: &Layout,
    boxed: Option<sauceeq_dsp::band::BandId>,
) -> Option<f32> {
    let p = placed_box(display, layout, boxed?)?;
    Some((p.top + p.bottom()) / 2.0)
}

/// The hover box of `band` as placed (`param_display::geometry`, at full strength — its place
/// does not follow its opacity), if it can show: `band` used, [`Display::param_box`] on.
fn placed_box(
    display: &Display,
    layout: &Layout,
    band: sauceeq_dsp::band::BandId,
) -> Option<crate::param_display::placement::Placement> {
    let slot = &display.bands.slots[band.index()];
    if !display.param_box || !slot.used {
        return None;
    }
    let model = crate::param_display::Model {
        band,
        params: slot.params,
        solo: slot.solo,
        alpha: 1.0,
        // The product's box has no note row (`param_display::rows3`): the piano setting does not
        // move it.
        piano: false,
        range: display.range,
        view: display.view,
        regions: layout.regions(),
    };
    Some(crate::param_display::geometry(&model, layout.window()).placement)
}

/// The caches of [`Edges`] and [`Readouts`] and the display they last drew: one type for both
/// canvases, each with its own state in the widget tree, each filling only its own caches
/// (`range` and `meter` in [`Edges`], `readout` in [`Readouts`]; the other ones stay empty).
#[derive(Debug, Default)]
pub struct ReadoutLayers {
    /// The range button's block and value and the meter's readout text
    /// ([`draw::scales::range_button`], `draw_meter_readout`; L13a and L13b's text): cleared under
    /// [`Cleared::labels`] and when the button's key ([`Self::button`]) changes.
    range: canvas::Cache,
    /// The range button's key beside the range (rule C — reported by no
    /// [`Cleared`] field): (pointed at, its list open); `None` before the first draw.
    button: Cell<Option<(bool, bool)>>,
    /// The meter: its groove, lit parts and hold mark ([`draw::scales::draw_meter`]; L13b):
    /// cleared under [`Cleared::meter`].
    meter: canvas::Cache,
    /// The hover readout ([`draw::readout`], L14): cleared under [`Cleared::readout`].
    readout: canvas::Cache,
    /// The display last drawn.
    drawn: Cell<Option<Display>>,
    /// The palette the caches were last filled in (`super::mode_changed`).
    drawn_in: DrawnIn,
}

impl ReadoutLayers {
    /// Clears the caches `display` changes against the last drawn one; returns the conditions.
    pub fn sync(&self, display: &Display) -> Cleared {
        let Some((_, cleared)) = step(&self.drawn, &self.drawn_in, display) else {
            return Cleared::default();
        };
        clear_named(&self.caches(&cleared));
        cleared
    }

    /// Clears the `range` cache when the button's key — (pointed at, its list open) — differs from
    /// the last drawn one; returns whether it did (not a [`Cleared`] condition).
    pub(crate) fn sync_button(&self, key: (bool, bool)) -> bool {
        let changed = self
            .button
            .replace(Some(key))
            .is_some_and(|last| last != key);
        if changed {
            self.range.clear();
        }
        changed
    }

    /// Every cache of this canvas, by name, with whether `cleared` clears it (rule C's map).
    pub(crate) fn caches(&self, cleared: &Cleared) -> [(&'static str, &canvas::Cache, bool); 3] {
        [
            ("range", &self.range, cleared.labels),
            ("meter", &self.meter, cleared.meter),
            ("readout", &self.readout, cleared.readout),
        ]
    }
}

/// The layout `graph` is drawn on at `bounds`.
fn layout_of(graph: &Graph<'_>, bounds: Rectangle) -> Layout {
    let d = &graph.display;
    Layout::new(bounds.size(), graph.regions, d.range, d.view).with_analyzer_range(d.analyzer_range)
}

impl canvas::Program<Message> for Marks<'_> {
    type State = MarkLayers;

    fn draw(
        &self,
        layers: &MarkLayers,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let size = bounds.size();
        let display = &self.0.display;
        let layout = layout_of(&self.0, bounds);
        layers.sync(display);
        let readout_x = display.hover.and_then(|h| h.readout_x);
        let key = draw::readout::ramp_key(&layout, readout_x);
        layers.sync_ramp(key);
        let look = preview_look(display, &layout, true);
        let mark = mark_key(display, &layout, drawn_box(display));
        layers.sync_drag_mark(mark);
        let marks = (display.held, display.fades);
        let (bypassed, size_list) = (display.bypassed, display.size_list);
        let dots = match bypassed {
            false => &layers.dots,
            true => &layers.dots_bypassed,
        };
        // Every knock-out before every dot (K1): one drawn after an earlier dot would paint over it.
        vec![
            layers.knockouts.draw(renderer, size, |f| {
                let plates = layers.plates(&layout, readout_x, key);
                knockouts(f, &layout, &display.bands, &plates);
            }),
            // The dynamic marks in the nodes' layer, under the dots, each over its own knock-out.
            layers.dynamics.draw(renderer, size, |f| {
                let plates = layers.plates(&layout, readout_x, key);
                let colour = theme::palette().display_bg_mid;
                draw::dynamics::discs(&layout, &display.bands, |centre, radius| {
                    for plate in plates.iter() {
                        if let Some(path) = knockout(centre, radius, plate) {
                            f.fill(&path, colour);
                        }
                    }
                });
                let k = super::bypass_factor(bypassed);
                let state = piece_states(display.dyn_pointer);
                draw::dynamics::marks(f, &layout, &display.bands, state, k);
            }),
            dots.draw(renderer, size, |f| {
                draw::dots(f, &layout, &display.bands, marks, (bypassed, size_list));
            }),
            layers.ghost.draw(renderer, size, |f| {
                draw::preview::draw_ghost(f, &layout, look, &layers.ghost_shape);
                draw::preview::draw_drag_mark(f, mark, &layers.drag_block);
            }),
        ]
    }
}

impl canvas::Program<Message> for Edges<'_> {
    type State = ReadoutLayers;

    fn draw(
        &self,
        layers: &ReadoutLayers,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let size = bounds.size();
        let display = &self.0.display;
        let layout = layout_of(&self.0, bounds);
        layers.sync(display);
        // Pointed at while the draw cursor is on the button's press rectangle, on no dot and off
        // the range handle's grab (both take the press there, `menus::range::press_spot`; no
        // state of its own); while its list is open the list's layer draws it.
        let button = layout.range_button();
        let pointed = cursor.position_in(bounds).is_some_and(|p| {
            use crate::graph::interaction::{Target, dynamics, hit};
            let at = crate::graph::geometry::Point::new(f64::from(p.x), f64::from(p.y));
            let bands = &display.bands;
            crate::graph::geometry::covers(button, at)
                && !hit::any_dot_at(&bands.slots, &layout, at)
                && dynamics::grab_in(bands, &layout, at, Target::Control).is_none()
        });
        let open = display.range_open;
        layers.sync_button((pointed, open));
        vec![
            layers.range.draw(renderer, size, |f| {
                if !open {
                    let look = match pointed {
                        true => draw::scales::RangeButtonLook::Pointed,
                        false => draw::scales::RangeButtonLook::Rest,
                    };
                    let text = draw::scales::range_text(&layout);
                    draw::scales::range_button(f, button, look, &text);
                }
                draw::scales::draw_meter_readout(f, &layout, &display.meter);
            }),
            layers.meter.draw(renderer, size, |f| {
                draw::scales::draw_meter(f, &layout, &display.meter);
            }),
        ]
    }
}

impl canvas::Program<Message> for Readouts<'_> {
    type State = ReadoutLayers;

    fn draw(
        &self,
        layers: &ReadoutLayers,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let size = bounds.size();
        let display = &self.0.display;
        let layout = layout_of(&self.0, bounds);
        layers.sync(display);
        vec![layers.readout.draw(renderer, size, |f| {
            if let Some(x) = display.hover.and_then(|h| h.readout_x) {
                draw::readout::draw(f, &layout, x);
            }
        })]
    }
}

/// The handle's and the tabs' looks for the dynamic piece pointed at or held: dragged while a
/// press holds it, pointed at while the pointer rests on it, else at rest.
fn piece_states(
    pointer: Option<super::interaction::dynamics::Pointer>,
) -> draw::dynamics::PieceStates {
    use super::interaction::dynamics::Grab;
    use draw::dynamics::HandleState;
    let mut states = draw::dynamics::PieceStates::default();
    if let Some(p) = pointer {
        let state = if p.held {
            HandleState::Dragged
        } else {
            HandleState::Pointed
        };
        match p.grab {
            Grab::Range(_) => states.handle = state,
            Grab::Corner { low, .. } => states.tabs[usize::from(!low)] = state,
        }
    }
    states
}

#[cfg(test)]
pub(crate) mod ds_tests;

#[cfg(test)]
mod product_tests;
