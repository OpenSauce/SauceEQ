//! Drawing the box (its block and items) on its own canvas layer.
//!
//! **Events**: the program routes the mouse through [`input::Pointer`] on
//! the box's outline and cells ([`input::target`], placed as drawn) while the box is at full
//! strength, and publishes its [`input::Event`]s as [`Message::ParamDisplay`]. Over such a box
//! its mouse interaction is `Idle`, so iced's `Stack` takes the cursor from the display beneath
//! (no hover replay there); elsewhere `None`, and every event it does not capture goes on to the
//! display. On a redraw after the box took the pointer and the pointer is now off it, it sends
//! the display a move at the pointer (as `menus::range::Shield` sends a press's point). Each
//! routed event carries the cursor's height, a clock and Shift (a value's
//! drag and wheel; Shift from the modifier events, never captured).
//!
//! **The menus' rule**: a box over the band controls
//! (`BoxLayer::OverBandControls`) lies above the range drop-down's, the right-click menus' and
//! the analyzer lists' shields, so it keeps their rule for a press on it itself, on the cells their shields read
//! ([`super::MenuCells`]): a press on the box at full strength that a menu layer above marked as
//! closing its menu publishes only the box's own `Over` (its band stays hovered), captured with
//! its release. The layers mark every press they see, so a press after the menu closed (Escape,
//! a row chosen, the focus lost), in the same batch or not, is the box's own. A box under them
//! leaves it to the shields.
//!
//! **The block** (both interiors): a rounded block w × h, r
//! [`k::CORNER_RADIUS`], in the box's ground, the band's pop tone at the box tint's α over the
//! whole outline and the menus' edge [`theme::MENU_EDGE_W`] inside the outline, over the tint and under
//! the contents ([`draw_block`]). On it the product's box (`BoxInterior::Rows3`) draws its wells
//! ([`draw_wells`]); the reference's (`BoxInterior::Tailed`) its items as laid, with
//! today's faces. Text is drawn after the geometry (iced draws a layer's text last), each role in its
//! type ([`box_text`]): the values in [`theme::PARAM_DISPLAY_FONT`] at
//! [`theme::PARAM_DISPLAY_TEXT_PX`]; the hint at that size on the reference, at
//! [`theme::HINT_TEXT_PX`] in the second ink on the product.
//!
//! **The number chip** (the product only): an 18 × 16 block at
//! `rows3::CELLS.chip`, r [`k::CELL_CORNER_RADIUS`], in the band's pop, the band's number in the
//! palette's `band_pop_text`, the outlines of [`theme::FONT_DOT`]'s static file at
//! [`theme::DOT_NUMBER_PX`] (as a dot's number), no tracking, centred on its ink across and on its
//! digit box down ([`draw_chip`]); bands 9 … 24 take the pops
//! of 1 … 8. The box shows one band, the hovered one, so the chip is that band's with several
//! selected. Every colour is multiplied by the fade α, text and icons with the block.
//!
//! **The wells** (the product only): the five wells of the button
//! row at `rows3::CELLS` and the slope well over the slope control's two press rectangles and the
//! three columns between them, each a rounded rectangle r [`k::CELL_CORNER_RADIUS`] in its
//! state's fill ([`well_look`]): at rest the palette's `well`; engaged `bar_chip_on` — the bypass
//! well while the band is bypassed, the solo well while solo is held (`Model::solo`). In each its
//! glyph of the glyph module at [`k::BOX_GLYPH_PX`], the shape button's mark at
//! [`k::BOX_MARK_SIZE`] in the band's line tone, the slope well's up-and-down mark (the two
//! chevrons at [`k::BOX_STEP_GLYPH_PX`], each [`k::BOX_STEP_MARK_SHIFT`] units off its middle),
//! the strokes [`BOX_GLYPH_STROKE`]; each glyph's box centred in its well on a whole pixel, a
//! half pixel rounded right and down (the slope well's rounding). The solo and band-menu
//! glyphs are not in the glyph module yet: those two wells carry today's faces
//! at today's sizes, in the glyph's colour.
//!
//! **While things move**: while the pointer holds a press on one of the box's
//! values or on its solo ([`input::Pointer::keeps_place`]), the layer keeps the placement the box
//! had at that press and draws and hit-tests the box there ([`super::geometry_held`], on a layout
//! whose box holds while pressed); at the release the box is placed by the rule again. A dot drag
//! is not the box's press: the box follows its node on every frame.

use std::cell::{Cell as StdCell, RefCell};
use std::f32::consts::PI;
use std::time::Instant;

use iced::alignment::Vertical;
use iced::widget::canvas::path::Arc;
use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke, Text};
use iced::widget::text::{Alignment, LineHeight};
use iced::{Color, Event, Font, Pixels, Point, Radians, Rectangle, Renderer, Size, Theme, Vector};
use iced::{mouse, window};
use sauceeq_dsp::band::BandId;

use super::constants as k;
use super::input::{self, Target};
use super::layout::{self, Anchor, Cell, Item, Role};
use super::placement::{self, Limits, Placement};
use super::rows3;
use super::{BoxOpen, Model, PlacedBox};
use crate::app::Message;
use crate::bar::draw::{ICON_STROKE, advance};
use crate::glyphs::{self, StrokeRule};
use crate::graph::draw::nodes;
use crate::graph::geometry::{self, node_pos};
use crate::graph::interaction::{InputEvent, Modifiers};
use crate::graph::layout::{DisplayRange, Layout};
use crate::panel::buttons::{POWER_BAR, POWER_RING};
use crate::panel::icons::{self, Prim};
use crate::regions::BoxInterior;
use crate::theme;

/// The box layer's canvas program: the box of the model, if any, the menus' per-press cells
/// whose closing press it keeps to ([`super::MenuCells`]; none for a box under their shields), and
/// the box's open menu ([`super::box_open`]; drawn only).
#[derive(Debug, Clone)]
pub struct ParamDisplay(
    pub Option<Model>,
    pub Option<super::MenuCells>,
    pub Option<BoxOpen>,
);

/// What the box's wells show beyond its model: the target
/// pointed at and the target of the held left press — both from the layer's own state, read for
/// drawing only ([`input::Pointer::pointed`], [`input::Pointer::pressed`]) — and the box's open
/// menu, from the app ([`super::box_open`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Live {
    /// The target under the pointer while the box takes it and no press is held.
    pub pointed: Option<Target>,
    /// The target of the box's held left press; after a click on the slope well, the slope well
    /// until its menu is first drawn ([`BoxOpen::SlopeMenuComing`]).
    pub pressed: Option<Target>,
    /// The box's own menu that is open.
    pub open: Option<BoxOpen>,
}

/// The layer's cache and the model it was last drawn with; the pointer routing and the box as
/// placed for hit tests (`super::geometry`), with the model (α 1) and window size it is for (measuring
/// the width shapes text, so it is not redone on every move); Shift as the modifier events give
/// it and the clock a value's drag reads; the buttons whose release the
/// menus' rule owes ([`Shield`]); the box's placement at a held press that keeps it in place, in
/// the window size it was placed in.
#[derive(Debug, Default)]
pub struct DrawState {
    cache: canvas::Cache,
    /// The model, the held placement, the palette and the wells' live states the cache was
    /// filled in.
    drawn: StdCell<Option<Drawn>>,
    /// The pointed-at and pressed targets after the last routed event: a change asks for a redraw
    /// (a move between two cells may publish nothing that changes the model).
    seen: (Option<Target>, Option<Target>),
    pointer: input::Pointer,
    placed: RefCell<Option<Placed>>,
    held: Option<(Size, Placement)>,
    shift: bool,
    /// Ctrl (Cmd on macOS) as the modifier events give it: a solo sweep's Q.
    ctrl: bool,
    epoch: Option<Instant>,
    shield: Shield,
    /// The box's last slope-menu click was on the slope well, not the slope value: its press tint
    /// holds while that menu is coming (drawing only).
    well_click: bool,
}

/// The menus' rule on a box over their shields: the buttons whose
/// release it owes after taking their press.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Shield {
    owed: u8,
}

/// What the menus' rule does with a mouse event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shielded {
    /// Not the rule's: the box routes it.
    Route,
    /// The press that closed a menu, on the box of this band: its `Over`, captured.
    Over(BandId),
    /// The release of a press the rule took: captured, nothing else.
    Swallow,
}

impl Shield {
    /// `event` with `menus` the menus' per-press cells (none for a box under their shields) and
    /// `on` the band of the box under the pointer at full strength (`None`: off it, or no such
    /// box): what the rule does. A press is a closing one if a menu layer above marked it so
    /// (their rule 5 sends it on only then; the right-click menus' never mark a right press):
    /// both layers lie above the box, so for a press reaching it each cell holds that press's
    /// value — read here, never spent (their shields spend them).
    fn handle(
        &mut self,
        event: &mouse::Event,
        menus: Option<&super::MenuCells>,
        on: Option<BandId>,
    ) -> Shielded {
        match *event {
            mouse::Event::ButtonPressed(b) => {
                self.owed &= !button_bit(b);
                let closing = menus.is_some_and(|(range, context, list)| {
                    range.get() || context.get() || list.get()
                });
                match on {
                    Some(band) if closing => {
                        self.owed |= button_bit(b);
                        Shielded::Over(band)
                    }
                    _ => Shielded::Route,
                }
            }
            mouse::Event::ButtonReleased(b) if self.owed & button_bit(b) != 0 => {
                self.owed &= !button_bit(b);
                Shielded::Swallow
            }
            _ => Shielded::Route,
        }
    }
}

/// `b`'s bit in [`Shield::owed`].
const fn button_bit(b: mouse::Button) -> u8 {
    match b {
        mouse::Button::Left => 1,
        mouse::Button::Right => 2,
        mouse::Button::Middle => 4,
        mouse::Button::Back => 8,
        mouse::Button::Forward => 16,
        mouse::Button::Other(_) => 32,
    }
}

/// The box as placed for a model (α 1) in a window size, held at a placement or not
/// (`super::geometry_held`).
type Placed = (Model, Size, Option<Placement>, PlacedBox);

/// The layer cache's key: the model, the held placement, the palette and the wells' live states.
type Drawn = (Model, Option<Placement>, &'static theme::Palette, Live);

impl DrawState {
    /// What the pointer at `cursor` is on: the band of `model`'s box and the target there. A box
    /// below full strength (fading) is nothing.
    fn on(
        &self,
        model: Option<Model>,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<(BandId, Target)> {
        // Only at full strength (hovered, or
        // in the fade's hold); fading or gone it takes nothing.
        let model = model.filter(Model::takes_pointer)?;
        let at = cursor.position_in(bounds)?;
        let key = Model {
            alpha: 1.0,
            ..model
        };
        let size = bounds.size();
        let held = self.held_in(size);
        let mut placed = self.placed.borrow_mut();
        if placed
            .as_ref()
            .is_none_or(|p| (p.0, p.1, p.2) != (key, size, held))
        {
            *placed = Some((key, size, held, super::geometry_held(&model, size, held)));
        }
        let (.., placed) = placed.as_ref()?;
        placed.target(at).map(|t| (model.band, t))
    }

    /// The placement the box is held at in a `size` window, `None` when no press holds
    /// it or the window changed size since.
    fn held_in(&self, size: Size) -> Option<Placement> {
        self.held.filter(|(s, _)| *s == size).map(|(_, p)| p)
    }

    /// The wells' live states with the pointer at `cursor`: the target there while the
    /// box takes the pointer and no press is held, the held press's target — or the slope well,
    /// clicked, while its menu is coming — and `open`.
    fn live(
        &self,
        model: Option<Model>,
        bounds: Rectangle,
        cursor: mouse::Cursor,
        open: Option<BoxOpen>,
    ) -> Live {
        let on = self.on(model, bounds, cursor).map(|(_, t)| t);
        Live {
            pointed: self.pointer.pointed(on),
            pressed: self.pointer.pressed().or_else(|| {
                let coming = open == Some(BoxOpen::SlopeMenuComing) && self.well_click;
                coming.then_some(Target::UpDown)
            }),
            open,
        }
    }

    /// After routing an event: a press that keeps the box in place ([`input::Pointer::keeps_place`])
    /// holds it at the placement it was hit-tested at for that press (the box as placed last);
    /// once no such press is held it is free again.
    fn hold_or_free(&mut self) {
        if !self.pointer.keeps_place() {
            self.held = None;
        } else if self.held.is_none() {
            let placed = self.placed.borrow();
            self.held = placed.as_ref().map(|(_, size, _, b)| (*size, b.placement));
        }
    }

    /// What routing an event now needs beyond the event: the cursor's position, the time since
    /// the layer's first event, Shift, Ctrl, and ⌄'s and the slope menu's anchors in the box placed
    /// last (`on` places it for the pointer), the pointer
    /// in `bounds` for a box without them.
    fn context(
        &mut self,
        cursor: mouse::Cursor,
        bounds: Rectangle,
    ) -> (input::Context, input::SweepContext) {
        let now = Instant::now();
        let epoch = *self.epoch.get_or_insert(now);
        let at = cursor.position_in(bounds).unwrap_or(Point::ORIGIN);
        let placed = self.placed.borrow();
        let chevron = placed.as_ref().and_then(|(.., b)| b.menu_anchor());
        let slope = placed.as_ref().and_then(|(.., b)| b.slope_anchor());
        let sweep = input::SweepContext {
            x: cursor.position().map_or(0.0, |p| p.x),
            ctrl: self.ctrl,
        };
        let ctx = input::Context {
            y: cursor.position().map_or(0.0, |p| p.y),
            t_ms: now.saturating_duration_since(epoch).as_secs_f64() * 1000.0,
            fine: self.shift,
            menu_at: chevron.unwrap_or(at),
            slope_at: slope.unwrap_or(at),
            size: bounds.size(),
        };
        (ctx, sweep)
    }
}

impl canvas::Program<Message> for ParamDisplay {
    type State = DrawState;

    fn update(
        &self,
        state: &mut DrawState,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let event = match event {
            Event::Mouse(event) => event,
            // A value drag's fine rate (as `bar` reads Shift; never captured), and Ctrl for a solo
            // sweep's Q (as the display reads it, `command`).
            // A `ModifiersChanged` names the held modifiers, a focus change clears them.
            e if let Some(m) = crate::keys::held_after(e) => {
                state.shift = m.shift();
                state.ctrl = m.command();
                return None;
            }
            // Rev 1 item 3: the box took the pointer, and a host change moved
            // the box from under it or ✕ took the box away: the display gets a move at the
            // pointer, so its hover is not stale until the next mouse move. A move with no press
            // held reads no modifiers (`graph::interaction::handle`).
            Event::Window(window::Event::RedrawRequested(_)) => {
                let at = cursor.position_in(bounds)?;
                let on = state.on(self.0, bounds, cursor).is_some();
                if !state.pointer.hand_back(on) {
                    return None;
                }
                let pos = geometry::Point::new(f64::from(at.x), f64::from(at.y));
                // No press is held there (`hand_back`), so nothing reads the move's time (only a
                // held dot press does).
                let event = InputEvent::Move {
                    pos,
                    mods: Modifiers::default(),
                    t_ms: 0,
                };
                let size = bounds.size();
                return Some(canvas::Action::publish(Message::Interaction {
                    event,
                    size,
                }));
            }
            _ => return None,
        };
        let on = state.on(self.0, bounds, cursor);
        // The shields' rule for a press on a box above them
        // (`menus::range::Shield`'s `Landing::Box`): it only closes the menu; the box's band stays
        // hovered (INFERRED there).
        match state
            .shield
            .handle(event, self.1.as_ref(), on.map(|(band, _)| band))
        {
            Shielded::Route => {}
            Shielded::Over(band) => {
                let over = Message::ParamDisplay(input::Event::Over(band));
                return Some(canvas::Action::publish(over).and_capture());
            }
            Shielded::Swallow => return Some(canvas::Action::capture()),
        }
        let (ctx, sweep) = state.context(cursor, bounds);
        let before = state.pointer.pressed();
        let (capture, out) = state.pointer.route_with(event, on, ctx, sweep);
        if let Some(input::Event::SlopeMenu { .. }) = out {
            state.well_click = before == Some(Target::UpDown);
        }
        state.hold_or_free();
        // Part c3: the wells' pointed-at and pressed states are drawn from the layer's own state;
        // when either changed, the layer asks for a redraw (a publish always gives one).
        let live = state.live(self.0, bounds, cursor, self.2);
        let seen = (live.pointed, live.pressed);
        let changed = std::mem::replace(&mut state.seen, seen) != seen;
        let action = out.map(|e| canvas::Action::publish(Message::ParamDisplay(e)));
        let action = action.or_else(|| changed.then(canvas::Action::request_redraw));
        match (action, capture) {
            (Some(a), true) => Some(a.and_capture()),
            (None, true) => Some(canvas::Action::capture()),
            (action, false) => action,
        }
    }

    fn mouse_interaction(
        &self,
        state: &DrawState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        let on = state.on(self.0, bounds, cursor).is_some();
        if state.pointer.takes(on) {
            mouse::Interaction::Idle
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        state: &DrawState,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let held = state.held_in(bounds.size());
        let live = state.live(self.0, bounds, cursor, self.2);
        let key = self.0.map(|m| (m, held, theme::palette(), live));
        if state.drawn.replace(key) != key {
            state.cache.clear();
        }
        let Some(model) = self.0 else {
            return Vec::new();
        };
        vec![(state.cache).draw(renderer, bounds.size(), |f| {
            draw_box(f, &model, held, live);
        })]
    }
}

/// The limits the box's place reads in `layout` at `range`: the plot's top, left and right
/// edges (the layout's own `f64` edges), the 0 dB and −range rows.
#[must_use]
pub fn limits(layout: &Layout, range: DisplayRange) -> Limits {
    // The edges' casts are exact: each is the `f32` window size less whole px (the plot's
    // `PLOT_LEFT` / `PLOT_RIGHT_FROM_RIGHT` and the regions' placement fields, pinned whole in
    // `crate::regions` and `regions/tests.rs`), so the `f64` holds an `f32` value.
    Limits {
        plot_top: layout.plot_top() as f32,
        plot_left: layout.plot_left() as f32,
        plot_right: layout.plot_right() as f32,
        zero_db_y: layout.y_of_db(0.0) as f32,
        bottom_y: layout.y_of_db(-range.db()) as f32,
    }
}

/// The box's place for `model` showing `rows` in a display of `size` (the canvas fills the
/// window): the width and the value fields' press rows in the type of the model's layout
/// (`Regions::text`: the reference keeps its measure
/// whatever the product draws; in the product it is the type the box is drawn in), the node from
/// `graph::geometry`.
#[must_use]
pub(crate) fn place_box(model: &Model, size: Size, rows: &[layout::Row]) -> Placement {
    let text = &model.regions.text;
    let measure = |s: &str| advance(s, text.box_face, text.box_px);
    let (w, h) = (layout::width(rows, measure), layout::height(rows.len()));
    place_sized(model, size, w, h)
}

/// The place of `model`'s box `w` × `h` in a display of `size` by the function's rule
/// ([`placement::place`]): the node from `graph::geometry`, the limits from the
/// model's layout ([`limits`]). [`place_box`] sizes today's box; `super::rows3` the product's.
#[must_use]
pub(crate) fn place_sized(model: &Model, size: Size, w: f32, h: f32) -> Placement {
    let layout = Layout::new(size, model.regions, model.range, model.view);
    let text = &model.regions.text;
    let node = node_pos(&model.params, &layout);
    let limits = limits(&layout, model.range);
    let (x, y) = (node.x as f32, node.y as f32);
    placement::place(x, y, w, h, text.field_cap_rows, limits)
}

/// What a press at the window point `at` in a `size` window reaches on the box `shown` (the
/// layer's model, `param_display::model`): its band and the target there, `None` off the box or
/// below full strength. The widget's own press path ([`DrawState`]'s hit test, the one its events
/// route by) on a state that has placed nothing yet, so a test reaches a value field's press rows
/// as a press does.
#[must_use]
pub fn target_at(shown: Option<&Model>, size: Size, at: Point) -> Option<(BandId, Target)> {
    let bounds = Rectangle::new(Point::ORIGIN, size);
    DrawState::default().on(shown.copied(), bounds, mouse::Cursor::Available(at))
}

/// Draws `model`'s box, at `held` while a press holds it ([`super::geometry_held`]): its
/// block ([`draw_block`]), then its interior's items — the reference's as laid, the product's
/// through [`faces`].
fn draw_box(frame: &mut Frame, model: &Model, held: Option<Placement>, live: Live) {
    let placed = super::geometry_held(model, frame.size(), held);
    draw_placed(frame, &placed, model, live);
}

/// Draws `model`'s box as `placed`, its wells in `live`'s states: the block, the edge,
/// the chip and the wells each at its colour as drawn at α 1 ([`block_colour`], each region's
/// colour over it), filled once at the model's α so that at any α no two fills overlap
/// (below α 1 the block less the wells and the chip, and the edge's ring, are even-odd regions);
/// glyphs and text at α over their ground.
pub(crate) fn draw_placed(frame: &mut Frame, placed: &PlacedBox, model: &Model, live: Live) {
    let a = model.alpha;
    let index = model.band.index();
    let ground = block_colour(index);
    let interior = placed.interior;
    let (chip, wells) = match interior {
        BoxInterior::Tailed => (None, Vec::new()),
        BoxInterior::Rows3 => {
            let p = &placed.placement;
            let chip = rect(rows3::CELLS.chip.cell(p.x0, p.top, p.w));
            (Some(chip), wells(&placed.items, model, live, ground))
        }
    };
    let holes = (chip.iter().copied()).chain(wells.iter().map(|w| w.rect));
    let radii = (k::CORNER_RADIUS, k::CELL_CORNER_RADIUS);
    draw_block(frame, placed.rect(), radii, ground, holes, a);
    match interior {
        BoxInterior::Tailed => {
            for item in &placed.items {
                draw_item(frame, item, model, interior, a);
            }
        }
        BoxInterior::Rows3 => {
            if let Some(chip) = chip {
                draw_chip(frame, chip, index, ground, a);
            }
            draw_wells(frame, &wells, a);
            for item in (placed.items.iter()).filter(|i| matches!(i, Item::Text { .. })) {
                draw_item(frame, item, model, interior, a);
            }
        }
    }
}

/// The box's block colour as drawn at α 1 for the band at 0-based `index`: the band's
/// pop at the box tint's α (`param_display_tint`) over the box's ground (`param_box_bg`).
pub(crate) fn block_colour(index: usize) -> Color {
    let p = theme::palette();
    over(p.band_pop(index), p.param_display_tint, p.param_box_bg)
}

/// `top` at opacity `a` (times its own) over `under`, source-over, straight alpha.
pub(crate) fn over(top: Color, a: f32, under: Color) -> Color {
    let ta = top.a * a;
    let out = ta + under.a * (1.0 - ta);
    if out <= 0.0 {
        // Nothing on nothing: `under` as it is (wholly clear).
        return under;
    }
    let mix = |t: f32, u: f32| (t * ta + u * under.a * (1.0 - ta)) / out;
    Color {
        r: mix(top.r, under.r),
        g: mix(top.g, under.g),
        b: mix(top.b, under.b),
        a: out,
    }
}

/// A text role's type and colour in the box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BoxText {
    /// Its colour (the palette in effect).
    pub colour: Color,
    /// Its face.
    pub font: Font,
    /// Its size, px.
    pub px: f32,
    /// Its cap (digit) box's rows: the size × Nunito's cap height; the line box the text is
    /// centred in (the `graph::draw::scales` rule).
    pub rows: f32,
}

/// The type `role` is drawn in on a box of `interior`, in the palette in effect: on the
/// reference its items as they were (values and `Ctrl` one size); on the product the
/// values in `--bc-text` (the palette's `ink`), [`theme::PARAM_DISPLAY_FONT`] (Nunito 850) at
/// [`theme::PARAM_DISPLAY_TEXT_PX`], `Ctrl` in `--bc-text-2` (`ink_2`),
/// [`theme::PARAM_DISPLAY_HINT_FONT`] (Nunito 750) at [`theme::HINT_TEXT_PX`].
#[must_use]
pub(crate) fn box_text(interior: BoxInterior, role: Role) -> BoxText {
    let p = theme::palette();
    let (colour, font, px, rows) = match (interior, role) {
        (BoxInterior::Tailed, Role::Value(_)) => (
            p.param_display_value,
            theme::PARAM_DISPLAY_FONT,
            theme::PARAM_DISPLAY_TEXT_PX,
            k::CAP_ROWS,
        ),
        (BoxInterior::Tailed, Role::Ctrl) => (
            p.param_display_ctrl,
            theme::PARAM_DISPLAY_HINT_FONT,
            theme::PARAM_DISPLAY_TEXT_PX,
            k::CAP_ROWS,
        ),
        (BoxInterior::Rows3, Role::Value(_)) => (
            p.ink,
            theme::PARAM_DISPLAY_FONT,
            theme::PARAM_DISPLAY_TEXT_PX,
            k::CAP_ROWS,
        ),
        (BoxInterior::Rows3, Role::Ctrl) => (
            p.ink_2,
            theme::PARAM_DISPLAY_HINT_FONT,
            theme::HINT_TEXT_PX,
            k::HINT_CAP_ROWS,
        ),
    };
    BoxText {
        colour,
        font,
        px,
        rows,
    }
}

/// The number chip's text type: `--bc-chip-text` (the palette's `band_pop_text`),
/// [`theme::FONT_DOT`] (Nunito 900) at [`theme::DOT_NUMBER_PX`], in the palette in effect.
#[must_use]
pub(crate) fn chip_text() -> BoxText {
    BoxText {
        colour: theme::palette().band_pop_text,
        font: theme::FONT_DOT,
        px: theme::DOT_NUMBER_PX,
        rows: k::CHIP_CAP_ROWS,
    }
}

/// Band number `n`'s digits at `px` as (digit, its pen's x from the middle of the run's ink): set
/// by the static Nunito 900 file's advances with no tracking (the dots' numbers take
/// `--ls-dot`, the chip none), the middle of their ink — not of their advance box — on the
/// chip's middle, one rule with the dots' numbers (the digits' advances and ink from
/// `graph::draw::nodes::digits`). At most two digits (bands 1 … 24); the second `None` for one;
/// `None` when the file's digits are not to be had (then no number is drawn, as on a dot).
#[must_use]
pub(crate) fn chip_run(n: usize, px: f32) -> Option<[Option<(usize, f32)>; 2]> {
    let digits = nodes::digits()?;
    let glyphs = if n >= 10 {
        [Some(n / 10 % 10), Some(n % 10)]
    } else {
        [Some(n % 10), None]
    };
    let (mut pen, mut ink) = (0.0_f32, (f32::INFINITY, f32::NEG_INFINITY));
    let mut run = [None; 2];
    for (slot, d) in run.iter_mut().zip(glyphs) {
        if let Some(d) = d {
            let g = &digits.0[d];
            ink = (ink.0.min(pen + g.ink.0 * px), ink.1.max(pen + g.ink.1 * px));
            *slot = Some((d, pen));
            pen += g.advance * px;
        }
    }
    let middle = (ink.0 + ink.1) / 2.0;
    Some(run.map(|p| p.map(|(d, x)| (d, x - middle))))
}

/// The number chip of the band at 0-based `index` on the box at `p`: the block
/// at `rows3::CELLS.chip`, r [`k::CELL_CORNER_RADIUS`], in the band's pop (`--bc-chip`; bands 9 …
/// 24 take the pops of 1 … 8), and the band's number ([`chip_text`]: `band_pop_text`, Nunito
/// 900's outlines at 10 px) centred on its ink across ([`chip_run`]) and with its digit box
/// (0 … [`k::CHIP_CAP_ROWS`]) centred on the chip's middle row. The digits are the dots' own
/// ([`nodes::digits`], one pen for both), filled as outlines: exact to the
/// sub-pixel, where the text renderer puts a baseline on a whole row. The chip `chip` in its
/// colour over the block's `ground`, × `a`; the digits × `a`.
fn draw_chip(frame: &mut Frame, chip: Rectangle, index: usize, ground: Color, a: f32) {
    let block = rounded(chip, k::CELL_CORNER_RADIUS);
    let fill = over(theme::palette().band_pop(index), 1.0, ground);
    frame.fill(&block, faded(fill, a));
    let look = chip_text();
    let (Some(digits), Some(run)) = (nodes::digits(), chip_run(index + 1, look.px)) else {
        return;
    };
    let baseline = chip.center_y() + look.rows / 2.0;
    let colour = faded(look.colour, a);
    for (d, x) in run.into_iter().flatten() {
        frame.with_save(|f| {
            f.translate(Vector::new(chip.center_x() + x, baseline));
            f.scale(look.px);
            f.fill(&digits.0[d].path, colour);
        });
    }
}

/// The box's block at `outline` (w × h; the shape picker's too, `super::picker`), its corner and
/// its holes' corners `radii` (the box's [`k::CORNER_RADIUS`], [`k::CELL_CORNER_RADIUS`]), filled with the box's ground (`--bc-bg`, the palette's `param_box_bg`),
/// the band's pop tone `band` at the box tint's α (`--bc-box-tint-op`, `param_display_tint`) over
/// the whole outline, and the edge (`--mn-edge`, `menu_border`) [`theme::MENU_EDGE_W`] wide inside the
/// outline on its four sides — the outline inset by half that width, stroked — over the tint and
/// under the contents. No shadow, gradient or tail. `ground` is the block's colour as drawn at α 1
/// ([`block_colour`]).
///
/// The fade: at α 1 the block is filled whole and the edge stroked over it,
/// the wells and the chip drawn over it (opaque, so nothing shows double, and no seam shows at
/// their rounded corners). Below α 1 every region is filled once at α in its colour at α 1: the
/// block less `holes` (the wells and the chip) as one even-odd region, the edge's ring (the
/// outline less the outline inset by the edge's width) as another — no two fills overlap.
pub(super) fn draw_block(
    frame: &mut Frame,
    outline: Rectangle,
    (radius, hole_radius): (f32, f32),
    ground: Color,
    holes: impl Iterator<Item = Rectangle>,
    a: f32,
) {
    let edge_colour = over(theme::palette().menu_border, 1.0, ground);
    let w = theme::MENU_EDGE_W;
    if a >= 1.0 {
        frame.fill(&rounded(outline, radius), ground);
        let half = w / 2.0;
        let edge = rounded(inset(outline, half), radius - half);
        let stroke = Stroke::default().with_color(edge_colour).with_width(w);
        frame.stroke(&edge, stroke);
        return;
    }
    let inner = (inset(outline, w), radius - w);
    let block = Path::new(|b| {
        b.rounded_rectangle(inner.0.position(), inner.0.size(), inner.1.into());
        for h in holes {
            b.rounded_rectangle(h.position(), h.size(), hole_radius.into());
        }
    });
    let ring = Path::new(|b| {
        b.rounded_rectangle(outline.position(), outline.size(), radius.into());
        b.rounded_rectangle(inner.0.position(), inner.0.size(), inner.1.into());
    });
    for (path, colour) in [(block, ground), (ring, edge_colour)] {
        frame.fill(
            &path,
            canvas::Fill {
                style: canvas::Style::Solid(faded(colour, a)),
                rule: canvas::fill::Rule::EvenOdd,
            },
        );
    }
}

/// `r` with each side moved in by `d`.
fn inset(r: Rectangle, d: f32) -> Rectangle {
    Rectangle::new(
        Point::new(r.x + d, r.y + d),
        Size::new(r.width - 2.0 * d, r.height - 2.0 * d),
    )
}

/// The rounded rectangle `r`, radius `radius`.
pub(super) fn rounded(r: Rectangle, radius: f32) -> Path {
    Path::rounded_rectangle(r.position(), r.size(), radius.into())
}

/// The product's wells as [`wells`] gives them: each a rounded
/// rectangle r [`k::CELL_CORNER_RADIUS`] in its state's fill ([`well_state`]), its glyph
/// or mark centred in it ([`glyph_at`]); the slope well with the up-and-down mark. Every colour ×
/// `a`, each well's fill once.
fn draw_wells(frame: &mut Frame, wells: &[WellDraw], a: f32) {
    let glyph_px = Size::new(k::BOX_GLYPH_PX, k::BOX_GLYPH_PX);
    for well in wells {
        let r = well.rect;
        let (fill, glyph) = (faded(well.look.fill, a), faded(well.look.glyph, a));
        frame.fill(&rounded(r, k::CELL_CORNER_RADIUS), fill);
        let draw = |frame: &mut Frame, g: &glyphs::Glyph, size: Size, colour: Color| {
            glyphs::draw(
                frame,
                g,
                glyph_at(r, size),
                size,
                BOX_GLYPH_STROKE,
                colour,
                fill,
            );
        };
        match well.target {
            Target::Power => draw(frame, &glyphs::BYPASS, glyph_px, glyph),
            Target::Solo => draw(frame, &glyphs::SOLO, glyph_px, glyph),
            Target::Delete => draw(frame, &glyphs::DELETE, glyph_px, glyph),
            Target::Menu => draw(frame, &glyphs::BAND_MENU, glyph_px, glyph),
            Target::Icon => {
                if let Some(shape) = well.shape {
                    let (w, h) = k::BOX_MARK_SIZE;
                    let mark = glyphs::shape_mark(shape);
                    draw(frame, mark, Size::new(w, h), faded(well.look.mark, a));
                }
            }
            Target::UpDown => {
                // The up-and-down mark: 4o's chevron up over its chevron down in one box, each
                // moved `BOX_STEP_MARK_SHIFT` units of its 16 off the box's middle.
                let px = k::BOX_STEP_GLYPH_PX;
                let size = Size::new(px, px);
                let at = glyph_at(r, size);
                let shift = k::BOX_STEP_MARK_SHIFT * px / glyphs::GLYPH_UNITS;
                for (g, dy) in [
                    (&glyphs::CHEVRON_UP, -shift),
                    (&glyphs::CHEVRON_DOWN, shift),
                ] {
                    let origin = Point::new(at.x, at.y + dy);
                    glyphs::draw(frame, g, origin, size, BOX_GLYPH_STROKE, glyph, fill);
                }
            }
            Target::Value(_) | Target::Empty => {}
        }
    }
}

/// One well as drawn: its target, its rectangle, its colours at α 1 in its state, and for the
/// shape button its shape's index.
#[derive(Debug, Clone, Copy, PartialEq)]
struct WellDraw {
    target: Target,
    rect: Rectangle,
    look: WellLook,
    shape: Option<u8>,
}

/// The product's wells from the box's `items` (`rows3::geometry`), in the states `model` and
/// `live` give them ([`well_state`]), their fills over the block's `ground`: the five wells of the
/// button row, and the slope control's two rectangles with the three columns between them as one
/// slope well.
fn wells(items: &[Item], model: &Model, live: Live, ground: Color) -> Vec<WellDraw> {
    let index = model.band.index();
    let mut out = Vec::with_capacity(6);
    let mut slope: Option<Rectangle> = None;
    for item in items {
        let (target, cell, shape) = match *item {
            Item::Power(c) => (Target::Power, c, None),
            Item::Solo(c) => (Target::Solo, c, None),
            Item::Delete(c) => (Target::Delete, c, None),
            Item::Menu(c) => (Target::Menu, c, None),
            Item::Icon { shape, cell } => (Target::Icon, cell, Some(shape.index())),
            Item::UpDown(c) => {
                let r = rect(c);
                slope = Some(slope.map_or(r, |s| span(s, r)));
                continue;
            }
            Item::Text { .. } => continue,
        };
        let look = state_look(well_state(target, model, live), index, ground);
        out.push(WellDraw {
            target,
            rect: rect(cell),
            look,
            shape,
        });
    }
    if let Some(r) = slope {
        let look = state_look(well_state(Target::UpDown, model, live), index, ground);
        out.push(WellDraw {
            target: Target::UpDown,
            rect: r,
            look,
            shape: None,
        });
    }
    out
}

/// A well's look in `state` on the box of the band at `index` over the block's `ground`: its
/// state's colours ([`well_look`]), the fill over `ground` and the tint, if any, over the fill.
pub(super) fn state_look(
    (state, tint): (Well, Option<Tint>),
    index: usize,
    ground: Color,
) -> WellLook {
    let look = well_look(state, index);
    let fill = over(look.fill, 1.0, ground);
    WellLook {
        fill: tint.map_or(fill, |t| tinted(fill, t, index)),
        ..look
    }
}

/// `fill` with the hovered band's pop (`--bc-hover`, the band at `index`) laid over it at the
/// tint's opacity (`--op-well-hover` pointed at, `--op-well-press` pressed; the
/// palette's `well_hover`, `well_press`).
pub(crate) fn tinted(fill: Color, tint: Tint, index: usize) -> Color {
    let p = theme::palette();
    let op = match tint {
        Tint::Hover => p.well_hover,
        Tint::Press => p.well_press,
    };
    over(p.band_pop(index), op, fill)
}

/// A well's tint over its fill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tint {
    /// Pointed at, no press held and no menu of the box's open: `--op-well-hover`.
    Hover,
    /// Held pressed, a press that does not act at once: `--op-well-press`.
    Press,
}

/// The state of `target`'s well (the States table; the wells' rule) on `model`'s box
/// with `live`'s pointer, press and open menu:
/// - **engaged** — bypass while the band is bypassed, and from its press for as long as the press
///   is held the state that press makes ("bypass: engaged from the press"; released off
///   it, the state before: the press is gone); solo while held (`Model::solo`, or its press); the
///   band-menu well while the band menu of the band is open, however it was opened; the slope
///   well while the box's slope menu is drawn ([`BoxOpen::SlopeMenu`]); the shape button while its
///   picker is open ([`BoxOpen::Picker`]). No tint on a well
///   engaged by its menu.
/// - **pressed** (a press that does not act at once: delete, the shape button, the band-menu
///   well and the slope well until their menu is open): the press tint while that press is held;
///   the slope well's, clicked, until its menu is first drawn ([`DrawState::live`]).
///   Bypass and solo act at once: no tint, their state shows instead.
/// - **pointed at** (no press held, no menu of the box's open): the hover tint, over the engaged
///   fill too (bypassed and pointed at). The values have no well: they are not here.
/// - No dimmed state. A bypassed band's box changes only its bypass well.
#[must_use]
pub(crate) fn well_state(target: Target, model: &Model, live: Live) -> (Well, Option<Tint>) {
    let pressed = live.pressed == Some(target);
    let engaged = match target {
        Target::Power => model.params.enabled == pressed,
        Target::Solo => model.solo || pressed,
        Target::Menu => live.open == Some(BoxOpen::BandMenu),
        Target::UpDown => live.open == Some(BoxOpen::SlopeMenu),
        Target::Icon => live.open == Some(BoxOpen::Picker),
        Target::Delete | Target::Value(_) | Target::Empty => false,
    };
    let acts_at_once = matches!(target, Target::Power | Target::Solo);
    let menu_engaged = engaged && matches!(target, Target::Menu | Target::UpDown | Target::Icon);
    let pointed = live.pointed == Some(target) && live.pressed.is_none() && live.open.is_none();
    let tint = if menu_engaged {
        None
    } else if pressed && !acts_at_once {
        Some(Tint::Press)
    } else if pointed {
        Some(Tint::Hover)
    } else {
        None
    };
    let well = if engaged { Well::Engaged } else { Well::Rest };
    (well, tint)
}

/// The top-left of a glyph's `size` box centred in the well `r`, on a whole pixel: a
/// half pixel goes right and down, as the slope well's mark is rounded to (w − 28, 18).
pub(super) fn glyph_at(r: Rectangle, size: Size) -> Point {
    Point::new(
        (r.x + (r.width - size.width) / 2.0).round(),
        (r.y + (r.height - size.height) / 2.0).round(),
    )
}

/// The smallest rectangle holding `a` and `b`.
fn span(a: Rectangle, b: Rectangle) -> Rectangle {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    let (r, bottom) = (
        (a.x + a.width).max(b.x + b.width),
        (a.y + a.height).max(b.y + b.height),
    );
    Rectangle::new(Point::new(x, y), Size::new(r - x, bottom - y))
}

/// The strokes of the box's glyphs: `--sw-glyph`, 2.2 per 16 units, scaled with
/// the glyph — 1.79 px at [`k::BOX_GLYPH_PX`], 1.65 px at [`k::BOX_STEP_GLYPH_PX`].
pub(crate) const BOX_GLYPH_STROKE: StrokeRule =
    StrokeRule::PerUnits(glyphs::GLYPH_STROKE, glyphs::GLYPH_UNITS);

/// A well's state: the rest and engaged rows part c2 draws (the pointed-at and pressed
/// tints and the open menus are part c3's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Well {
    /// `--bc-well`, its glyph `--bc-glyph`, the shape mark `--bc-mark`.
    Rest,
    /// `--c-chip-on`, its glyph or mark `--c-chip-on-text`.
    Engaged,
}

/// A well's colours: its fill, its glyph and its shape mark.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct WellLook {
    /// The well's fill.
    pub fill: Color,
    /// Its glyph.
    pub glyph: Color,
    /// The shape button's mark.
    pub mark: Color,
}

/// The colours of a well in `state` on the box of the band at 0-based `index`, in the palette in
/// effect: at rest the palette's `well`, `ink_2` and the band's line
/// tone (`band_colour`); engaged `bar_chip_on` and `bar_chip_on_text`.
#[must_use]
pub(crate) fn well_look(state: Well, index: usize) -> WellLook {
    let p = theme::palette();
    match state {
        Well::Rest => WellLook {
            fill: p.well,
            glyph: p.ink_2,
            mark: p.band_colour(index),
        },
        Well::Engaged => WellLook {
            fill: p.bar_chip_on,
            glyph: p.bar_chip_on_text,
            mark: p.bar_chip_on_text,
        },
    }
}

/// `c` with its opacity times `a`.
pub(super) fn faded(c: Color, a: f32) -> Color {
    Color { a: c.a * a, ..c }
}

/// The pixel edges of an inclusive cell.
fn rect(c: Cell) -> Rectangle {
    Rectangle::new(
        Point::new(c.x.0, c.y.0),
        iced::Size::new(c.x.1 - c.x.0 + 1.0, c.y.1 - c.y.0 + 1.0),
    )
}

/// 🎧's colour: lit while the band's Solo is on (the button is held), else the idle level.
// The button's held state (user hands-on 2026-11-13); the look is SauceEQ's own.
fn solo_colour(solo: bool) -> Color {
    if solo {
        theme::palette().param_display_solo_on
    } else {
        theme::palette().param_display_solo
    }
}

/// One item of the box of `interior`, faded by `a`.
fn draw_item(frame: &mut Frame, item: &Item, model: &Model, interior: BoxInterior, a: f32) {
    let draw = |frame: &mut Frame, prims: &[Prim], colour: Color| {
        icons::draw(frame, prims, faded(colour, a));
    };
    match item {
        Item::Power(c) => {
            // `panel::icons::power` is drawn in the panel's cells: shift its origin so its ink
            // (POWER_RING columns, POWER_BAR's first row) starts at this cell.
            let o = Point::new(c.x.0 - POWER_RING.dx.0, c.y.0 - POWER_BAR.dy.0);
            let colour = if model.params.enabled {
                theme::palette().param_display_power_on
            } else {
                theme::palette().param_display_power_bypassed_placeholder
            };
            draw(frame, &icons::power(o), colour);
        }
        Item::Solo(c) => draw_headphones(frame, rect(*c), faded(solo_colour(model.solo), a)),
        Item::Delete(c) => draw(
            frame,
            &cross(rect(*c)),
            theme::palette().param_display_delete,
        ),
        Item::Icon { shape, cell } => {
            let at = Point::new(cell.x.0, cell.y.0);
            draw(
                frame,
                &icons::shape(*shape, at),
                theme::palette().param_display_icon,
            );
        }
        Item::UpDown(c) => draw(
            frame,
            &up_down(rect(*c)),
            theme::palette().param_display_updown,
        ),
        Item::Menu(c) => draw(
            frame,
            &chevron_down(rect(*c)),
            theme::palette().param_display_menu,
        ),
        Item::Text {
            text,
            anchor,
            cap_top,
            role,
        } => {
            let (x, align_x) = match *anchor {
                // The advance box's right edge on the right edge of the last ink column.
                Anchor::Right(col) => (col + 1.0, Alignment::Right),
                Anchor::Left(col) => (col, Alignment::Left),
            };
            let look = box_text(interior, *role);
            // The `graph::draw::scales` rule: line height = cap height, so the cap box is the
            // line box and the baseline lands on a whole pixel. The line box's top is given as
            // it is (`Vertical::Top` at the whole row `cap_top`), not as a centre the renderer
            // halves back: the glyphs' row is truncated (cosmic-text), so `cap_top + rows / 2 −
            // rows / 2` landing a hair under `cap_top` put a line one row higher at some box
            // positions and frame translations.
            frame.fill_text(Text {
                content: text.clone(),
                position: Point::new(x, *cap_top),
                color: faded(look.colour, a),
                size: Pixels(look.px),
                line_height: LineHeight::Absolute(Pixels(look.rows)),
                font: look.font,
                align_x,
                align_y: Vertical::Top,
                ..Text::default()
            });
        }
    }
}

/// Half the icon stroke: the inset that keeps the ink inside its box.
const E: f32 = ICON_STROKE / 2.0;

/// 🎧: a headband arc over the cell's width and two ear cups filling its bottom corners
/// (SauceEQ's own drawing).
fn draw_headphones(frame: &mut Frame, r: Rectangle, colour: Color) {
    let radius = r.width / 2.0;
    let band = Path::new(|b| {
        b.arc(Arc {
            center: Point::new(r.center_x(), r.y + radius),
            radius: radius - E,
            start_angle: Radians(PI),
            end_angle: Radians(2.0 * PI),
        });
    });
    let stroke = Stroke::default().with_color(colour).with_width(ICON_STROKE);
    frame.stroke(&band, stroke);
    let (w, h) = k::SOLO_CUP;
    let y = r.y + r.height - h;
    for x in [r.x, r.x + r.width - w] {
        let cup = Path::rounded_rectangle(
            Point::new(x, y),
            iced::Size::new(w, h),
            k::SOLO_CUP_RADIUS.into(),
        );
        frame.fill(&cup, colour);
    }
}

/// ✕: two 45° strokes corner to corner of `r`.
fn cross(r: Rectangle) -> Vec<Prim> {
    let d = E * std::f32::consts::FRAC_1_SQRT_2;
    let (l, t, rr, b) = (r.x + d, r.y + d, r.x + r.width - d, r.y + r.height - d);
    vec![
        Prim::Line(vec![Point::new(l, t), Point::new(rr, b)]),
        Prim::Line(vec![Point::new(rr, t), Point::new(l, b)]),
    ]
}

/// A chevron across `r`'s width, its apex at `apex` and its ends at `ends`.
fn chevron(r: Rectangle, ends: f32, apex: f32) -> Prim {
    Prim::Line(vec![
        Point::new(r.x + E, ends),
        Point::new(r.center_x(), apex),
        Point::new(r.x + r.width - E, ends),
    ])
}

/// ⌄: one chevron pointing down, filling `r`.
fn chevron_down(r: Rectangle) -> Vec<Prim> {
    vec![chevron(r, r.y + E, r.y + r.height - E)]
}

/// ⇕: a chevron up over a chevron down, filling `r`.
fn up_down(r: Rectangle) -> Vec<Prim> {
    let arm = r.width / 2.0 - E;
    vec![
        chevron(r, r.y + E + arm, r.y + E),
        chevron(r, r.y + r.height - E - arm, r.y + r.height - E),
    ]
}
