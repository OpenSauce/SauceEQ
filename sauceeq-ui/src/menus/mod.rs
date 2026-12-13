//! The band panel's shape and slope menus.
//!
//! - [`shape`], [`slope`]: each menu's frame, rows and drawing.
//! - [`Menus`]: which menu is open, as pure state; [`choose`]: the actions a row makes.
//! - [`Routing`]: the pointer rules while a menu is open, pure; [`MenuLayer`]: the iced widget.
//! - [`range`]: the display-range drop-down; [`context`]: the right-click band and background
//!   menus, both light menus on [`Routing::light`]; [`help`]: the top bar's
//!   Help menu, a third target of the right-click menu's layer.
//!
//! **Hosting.** The menus are a layer of their own, the top of `SauceApp::view`'s `Stack` (above
//! the bars), not entries of `crate::overlay`. The app hosts no `OverlayHost` yet, and its
//! [`place`](crate::overlay::place) centres an overlay on its anchor and flips it, while these
//! menus sit at fixed offsets from the panel origin P (right edge on the shape button's, the slope
//! menu's bottom row fixed whatever its length), so `place` would only get in the way. The layer
//! is always in the tree (closed, it draws and captures nothing), so its state survives.
//!
//! **Rules** (INFERRED where marked; the dismiss and shape-menu row hover are not measured):
//! 1. A click on the shape button / slope text (`Message::PanelButton`) opens its menu for the
//!    panel's shown band; one on the open menu's own control closes it.
//! 2. While a menu is open the layer takes every press. A left press and release on the same row
//!    chooses it ([`Event::Choose`]); a press outside the menu closes it ([`Event::Dismiss`]) and
//!    goes no further, nor does its release (INFERRED). That press may be on the open menu's own
//!    control (rule 1's close) or on the other control, so one menu at most is open.
//! 3. Moves pass on; over the menu the layer takes the cursor, so nothing beneath hovers there.
//!    The row under the pointer lights up ([`Hover`]): its text at the brightest level
//!    and, in the slope menu, its dot in the accent like the current row's;
//!    the shape menu's row the same, its icon bright too
//!    (INFERRED). The current row keeps its own look.
//! 4. A menu closes when the panel hides or shows another band, and the slope menu when the
//!    band's shape has no slope (Even Tilt: its slope text is dimmed and inert). The
//!    layer also closes it when the window gets too small for the panel (`placement::fits`).
//! 5. The second press of a double-click goes no further than the first (INFERRED):
//!    after a row is chosen, the next press is taken with its release when it is
//!    the second of a double-click with the choosing press, by the display's pairing
//!    ([`Pairing`]: the same button, at most [`DOUBLE_CLICK_MS`] later and at most
//!    [`DOUBLE_CLICK_MAX_PX`] away on each axis; a third press starts a new pair), and
//!    lands in the closed menu's box. After a press on the open menu's own control closed it, the
//!    same holds for a press on that control. A dismiss elsewhere arms nothing.
//!
//! [`DOUBLE_CLICK_MS`]: crate::widgets::pairing::DOUBLE_CLICK_MS
//! [`DOUBLE_CLICK_MAX_PX`]: crate::widgets::pairing::DOUBLE_CLICK_MAX_PX

pub mod analyzer;
pub mod context;
pub mod help;
pub mod presets;
pub mod range;
pub mod shape;
pub mod slope;
pub mod window_size;

#[cfg(test)]
pub(crate) mod lists_product_tests;
#[cfg(test)]
mod slope_gesture_tests;
#[cfg(test)]
pub(crate) mod tests;

use std::cell::RefCell;
use std::time::Instant;

use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell};
use iced::alignment::Vertical;
use iced::widget::canvas::{self, Frame, Path, Stroke, Text};
use iced::widget::text::{Alignment, LineHeight};
use iced::{Color, Element, Event as IcedEvent, Font, Length, Pixels, Point, Rectangle, Renderer};
use iced::{Size, Theme, keyboard, mouse, window};
use sauceeq_dsp::band::{BandId, BandParams, MAX_BANDS, Shape, Slope};

use crate::app::Message;
use crate::backend::{BandParam, ParamId};
use crate::chrome::draw::alpha;
use crate::glyphs;
use crate::graph::interaction::Action;
use crate::model::EqState;
use crate::panel::buttons::{Cells, PanelButton, hit_in};
use crate::panel::{self, shown_band};
use crate::param_display::picker::{self, PickerFrom};
use crate::regions::{ListPad, Regions};
use crate::theme;
use crate::widgets::list;
use crate::widgets::menu;
use crate::widgets::pairing::Pairing;

/// The dark outline's width: a column each side and a row above the top border.
// Outline x 442 / 529, border x 443 / 528.
pub const OUTLINE_PX: f32 = 1.0;
/// The light border's width inside the outline: a column each side, the top row (and the shape
/// menu's bottom row).
pub const BORDER_PX: f32 = 1.0;
/// The separator line above each row (the rest of the row pitch is the row).
pub const SEPARATOR_PX: f32 = 1.0;

const _: () = assert!(OUTLINE_PX == 1.0 && BORDER_PX == 1.0 && SEPARATOR_PX == 1.0);

/// A shape or slope menu's first frame this long after the frame it opened
/// on, ms …
pub const FADE_IN_DELAY_MS: u64 = 76;
/// … then fading in over this long, linear, ms.
pub const FADE_IN_MS: u64 = 180;
/// After a click on a row the menu is drawn unchanged this long, ms …
pub const FADE_OUT_DELAY_MS: u64 = 69;
/// … then fades out over this long, linear, ms.
pub const FADE_OUT_MS: u64 = 200;
const _: () = assert!(
    FADE_IN_DELAY_MS == 76 && FADE_IN_MS == 180 && FADE_OUT_DELAY_MS == 69 && FADE_OUT_MS == 200
);

/// The two menus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MenuKind {
    /// Opened from the shape button.
    Shape,
    /// Opened from the slope text.
    Slope,
}

impl MenuKind {
    /// The panel control that opens and closes it.
    #[must_use]
    pub fn control(self) -> PanelButton {
        match self {
            Self::Shape => PanelButton::Shape,
            Self::Slope => PanelButton::Slope,
        }
    }
}

/// One row's value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    /// A shape of the shape menu.
    Shape(Shape),
    /// A slope of the slope menu.
    Slope(Slope),
}

impl Item {
    /// `p` with this row chosen. A shape keeps the slope, clamped when the shape cannot hold it
    /// (`AltClick::CycleShape`'s rule, INFERRED there); a slope is clamped to the band's shape.
    #[must_use]
    pub fn apply(self, p: BandParams) -> BandParams {
        match self {
            Self::Shape(shape) => {
                let slope = shape.clamp_slope(p.slope);
                BandParams { shape, slope, ..p }
            }
            Self::Slope(slope) => BandParams {
                slope: p.shape.clamp_slope(slope),
                ..p
            },
        }
    }
}

/// One drawn row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// Its value.
    pub item: Item,
    /// The band's current value: brightest text, accent icon or dot (and the slope tab), with
    /// or without the pointer on it.
    pub current: bool,
}

/// The rows of `kind`'s menu for a band with `p`, top to bottom; `None` where the menu does not
/// open (the slope menu of a shape without slope).
#[must_use]
pub fn rows(kind: MenuKind, p: &BandParams) -> Option<Vec<Row>> {
    match kind {
        MenuKind::Shape => Some(shape::rows(p.shape)),
        MenuKind::Slope => slope::rows(p.shape, p.slope),
    }
}

/// What the layer publishes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// A row was clicked.
    Choose(Item),
    /// A press outside the menu, or a window too small for its panel (rule 4).
    Dismiss,
    /// The second press of a double-click with the press that closed the menu (rule 5: taken,
    /// nothing opened or acted on) cut the closed menu's fade-out (`Fade::cut`): nothing of it
    /// is drawn from now on.
    FadeCut,
    /// A wheel turn of this many notches (up positive) over the open slope menu: the band's
    /// slope nudges ([`slope::nudged`]); the menu stays open (#21).
    Wheel(f32),
    /// The press on the slope menu's current row, past its dead zone, is this many row pitches
    /// above the press (below negative): the band's slope follows ([`slope::dragged`]).
    Drag(f32),
    /// That drag's release: the value stays, the menu stays open.
    DragEnd,
    /// Escape during that drag: the slopes from before the press come back; the menu stays open.
    DragCancel,
}

/// What an open menu hangs from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    /// The band panel: its shape button or slope text opened it (rules 1 – 5).
    Panel,
    /// The parameter box: a click on its slope value or ⇕
    /// opened the slope menu, the bottom-left corner of its outline at this window point
    /// (`param_display::input::slope_anchor`). It has no control of its own on the panel.
    Box(Point),
    /// The parameter box of a layout whose box opens its slope menu in three places
    /// (`regions::BoxSlopeMenu::ThreePlaces`): a click on its
    /// slope value or slope well opened it from this box ([`MenuBox::from_box`]).
    BoxPlaces(FromBox),
    /// The parameter box's shape button: a click on it opened the shape menu as the box's
    /// shape picker, a grid of cells at this place (`param_display::picker`).
    Picker(PickerFrom),
}

/// The box a slope menu opens from by the three places ([`Anchor::BoxPlaces`]), window px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FromBox {
    /// The box's rectangle as placed: its left edge, top row, width and height.
    pub rect: Rectangle,
    /// The slope value's right edge (the edge after its last column; box x w − 6).
    pub value_right: f32,
}

/// Where a click on the parameter box's slope value or slope well opens the slope menu: the
/// layout's rule (`regions::BoxSlopeMenu`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BoxAnchor {
    /// Beside the box, the bottom-left corner of the menu's outline at this point
    /// ([`Anchor::Box`]).
    Beside(Point),
    /// The first of the three places that fits, from this box ([`Anchor::BoxPlaces`]).
    Places(FromBox),
}

/// Place 1 — the menu's top this far under the box's top (2 px under the
/// slope value's line), px. SauceEQ's own place.
pub const BOX_MENU_BELOW: f32 = 18.0;
/// Place 2 — the menu's bottom edge this far under the box's top (2 px above the value's
/// line), px.
pub const BOX_MENU_ABOVE: f32 = 1.0;
/// Place 3 — the menu's left edge this far right of the box's right edge (the current
/// slope tab, 15 px left of the menu while dragged, clears the box by 2 px), px.
pub const BOX_MENU_BESIDE: f32 = 17.0;
/// Place 3 on the box's left — the menu's right edge this far left of the box's left
/// edge, px.
pub const BOX_MENU_BESIDE_LEFT: f32 = 4.0;
/// What lies right of a menu beside the box with its row tooltip — the
/// tooltip's 8 px gap and its 92 px width (W − 241 for a 120-wide menu and the 4 px margin), px.
pub const BOX_MENU_TOOLTIP_ROOM: f32 = 8.0 + 92.0;
/// Every floating element keeps this far from every window edge, px.
pub const WINDOW_MARGIN: f32 = 4.0;
/// The current slope tab reaches this far left of a slope menu while dragged
/// (29 wide, its left 15 px left of the menu), so a slope menu's left edge stays ≥ 15 + 4, px.
pub const SLOPE_TAB_REACH: f32 = 15.0;

/// The open menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Open {
    /// Which one.
    pub kind: MenuKind,
    /// The band it was opened for: the panel's shown band, or the box's band.
    pub band: BandId,
    /// Counts openings, so the layer knows a menu it already closed from a new one.
    pub serial: u64,
    /// Where it hangs.
    pub anchor: Anchor,
}

/// Which menu is open (rules 1 and 4).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Menus {
    open: Option<Open>,
    serial: u64,
    /// Until when (wall clock) a fade may still be drawn: from an opening or a row's click, the
    /// fade's length ([`Menus::animating`]).
    fade_until: Option<Instant>,
    /// When the open menu opened (wall clock; [`Menus::slope_shown_beside_box`]).
    opened: Option<Instant>,
    /// The band of the box's slope menu a click on a row closed, while its fade-out may be drawn
    /// (to `fade_until`); cleared by the next menu opening ([`Menus::slope_shown_beside_box`]).
    chosen: Option<BandId>,
    /// The drag on the slope menu's current row, once live ([`Event::Drag`]).
    held: Option<Held>,
}

/// A live drag on the slope menu's current row (#21): the opening it belongs to and each band's
/// slope at the press (the bands a row's click sets, [`choose`]), so every position is read
/// from there and Escape can bring them back. Its gesture holds those bands' slopes from its
/// first [`Event::Drag`] to [`Event::DragEnd`] or [`Event::DragCancel`].
#[derive(Clone, Copy, Debug, PartialEq)]
struct Held {
    serial: u64,
    from: [Option<Slope>; MAX_BANDS],
}

impl Held {
    /// The bands it holds and their slopes at the press.
    fn bands(&self) -> impl Iterator<Item = (BandId, Slope)> + '_ {
        (self.from.iter().enumerate()).filter_map(|(i, s)| Some((BandId::try_from(i).ok()?, (*s)?)))
    }

    /// The parameters its gesture holds.
    fn ids(&self) -> Vec<ParamId> {
        (self.bands())
            .map(|(b, _)| ParamId::Band(b, BandParam::Slope))
            .collect()
    }
}

impl Menus {
    /// Whether a fade may still be drawing: the shell's frame ticks run meanwhile
    /// (`SauceApp::animating`). Counted on the wall clock from the opening or the click that
    /// closed the menu, for the fade's whole length; the layer times the drawing itself on the
    /// frame clock ([`Fade`]) and asks for its own frames until it ends, so the two never leave
    /// a fade half drawn.
    #[must_use]
    pub fn animating(&self) -> bool {
        self.animating_at(Instant::now())
    }

    /// [`Menus::animating`] at `now`.
    #[must_use]
    pub fn animating_at(&self, now: Instant) -> bool {
        self.fade_until.is_some_and(|t| now < t)
    }

    /// A fade of `delay` + `length` ms starts now ([`Menus::animating`]).
    fn fading(&mut self, delay: u64, length: u64) {
        let ms = std::time::Duration::from_millis(delay + length);
        self.fade_until = Some(Instant::now() + ms);
    }

    /// A menu opens now: its fade-in starts, a fade-out of the menu a row closed is cut (the
    /// layer draws one menu; [`Fade::see`]).
    fn opening(&mut self) {
        let now = Instant::now();
        let ms = std::time::Duration::from_millis(FADE_IN_DELAY_MS + FADE_IN_MS);
        (self.fade_until, self.opened, self.chosen) = (Some(now + ms), Some(now), None);
        self.held = None;
    }

    /// Whether `band`'s slope menu hung from the parameter box is drawn now:
    /// the box's slope well is engaged
    /// while it is ([`Menus::slope_shown_beside_box_at`]).
    #[must_use]
    pub fn slope_shown_beside_box(&self, band: BandId) -> bool {
        self.slope_shown_beside_box_at(band, Instant::now())
    }

    /// [`Menus::slope_shown_beside_box`] at `now`, on the wall clock [`Menus::animating`] keeps
    /// the frames running on: open, from its fade-in's first opacity above 0 — more than
    /// [`FADE_IN_DELAY_MS`] after the opening ([`Fade::opening`]) — on; closed by a click on a
    /// row, until its fade-out's end, [`FADE_OUT_DELAY_MS`] + [`FADE_OUT_MS`] after the click
    /// (the end of [`Menus::animating`], so the frame that sees it gone is ticked); closed any
    /// other way, or another menu opened, false at once. Read for drawing only.
    #[must_use]
    pub fn slope_shown_beside_box_at(&self, band: BandId, now: Instant) -> bool {
        match self.open {
            Some(o) => {
                let delay = std::time::Duration::from_millis(FADE_IN_DELAY_MS);
                o.kind == MenuKind::Slope
                    && o.band == band
                    && self.beside_box()
                    && self
                        .opened
                        .is_some_and(|t| now.saturating_duration_since(t) > delay)
            }
            None => self.chosen == Some(band) && self.animating_at(now),
        }
    }

    /// The open menu.
    #[must_use]
    pub fn open(&self) -> Option<Open> {
        self.open
    }

    /// Which menu is open.
    #[must_use]
    pub fn kind(&self) -> Option<MenuKind> {
        self.open.map(|o| o.kind)
    }

    /// Which menu the panel's own control opened: the panel draws that control as open.
    #[must_use]
    pub fn panel_kind(&self) -> Option<MenuKind> {
        self.open
            .filter(|o| o.anchor == Anchor::Panel)
            .map(|o| o.kind)
    }

    /// Whether the open menu hangs from the parameter box (its slope menu, [`Anchor::Box`],
    /// [`Anchor::BoxPlaces`], or its shape picker, [`Anchor::Picker`]): the app keeps the
    /// box's band hovered under it, as under the band menu its ⌄ opens, so the box stays shown.
    #[must_use]
    pub fn beside_box(&self) -> bool {
        self.open.is_some_and(|o| {
            matches!(
                o.anchor,
                Anchor::Box(_) | Anchor::BoxPlaces(_) | Anchor::Picker(_)
            )
        })
    }

    /// Whether `band`'s box has its shape picker open: its shape button is drawn engaged.
    #[must_use]
    pub fn picker_open(&self, band: BandId) -> bool {
        self.open
            .is_some_and(|o| o.band == band && matches!(o.anchor, Anchor::Picker(_)))
    }

    /// A click on the shape button of `band`'s parameter box: opens `band`'s shape picker at
    /// `from` (`param_display::picker_from`), the shape menu's rows as its cells, instead of any
    /// menu open (one menu at a time). Nothing for a band not used. Opening it changes nothing.
    /// The picker opens and closes at once: no fade either way ([`Fade::at_once`]).
    pub fn open_picker(&mut self, eq: &EqState, band: BandId, from: PickerFrom) {
        if !eq.is_used(band) {
            return;
        }
        self.serial += 1;
        self.open = Some(Open {
            kind: MenuKind::Shape,
            band,
            serial: self.serial,
            anchor: Anchor::Picker(from),
        });
        // It opens at once: no fade-in to run frames for, and a fade-out of the menu a row
        // closed is cut, as by any opening.
        (self.fade_until, self.opened, self.chosen) = (None, Some(Instant::now()), None);
        self.held = None;
    }

    /// Closes the open menu: another menu opened (one menu at a time).
    pub fn close(&mut self) {
        self.open = None;
    }

    /// A click on `kind`'s control: closes its open menu, otherwise opens it for the shown band
    /// (instead of the other menu). The slope text of a shape without slope does nothing.
    pub fn toggle(&mut self, eq: &EqState, kind: MenuKind) {
        if self.kind() == Some(kind) {
            self.open = None;
            return;
        }
        let Some(band) = shown_band(eq) else {
            return;
        };
        if rows(kind, &eq.snapshot.band(band).params).is_some() {
            self.serial += 1;
            let (serial, anchor) = (self.serial, Anchor::Panel);
            self.open = Some(Open {
                kind,
                band,
                serial,
                anchor,
            });
            self.opening();
        }
    }

    /// A click on the slope value or ⇕ of `band`'s parameter box: opens `band`'s slope menu
    /// beside the box, the bottom-left corner of its outline at `at` (window px), instead of any
    /// menu open. Nothing for a band not used or whose shape has no slope menu (Even Tilt).
    // VERIFIED (pointer traces): the band's slope
    // list with its current row marked, beside the box, also with a multi-selection.
    // INFERRED: the box's band is not selected by the click (unmeasured).
    pub fn open_beside_box(&mut self, eq: &EqState, band: BandId, at: Point) {
        self.open_from_box(eq, band, BoxAnchor::Beside(at));
    }

    /// A click on the slope value or slope well of `band`'s parameter box: opens `band`'s slope
    /// menu at `anchor` — beside the box at a point ([`Menus::open_beside_box`]), or in the first
    /// of the three places from the box — instead of any menu
    /// open. Nothing for a band not used or whose shape has no slope menu (Even Tilt).
    pub fn open_from_box(&mut self, eq: &EqState, band: BandId, anchor: BoxAnchor) {
        let p = eq.snapshot.band(band).params;
        if !eq.is_used(band) || rows(MenuKind::Slope, &p).is_none() {
            return;
        }
        self.serial += 1;
        self.open = Some(Open {
            kind: MenuKind::Slope,
            band,
            serial: self.serial,
            anchor: match anchor {
                BoxAnchor::Beside(at) => Anchor::Box(at),
                BoxAnchor::Places(from) => Anchor::BoxPlaces(from),
            },
        });
        self.opening();
    }

    /// The layer's `event`: closes the menu; a chosen row of the open menu's kind becomes its
    /// actions on the band the menu was opened for ([`choose`]).
    /// A cut fade-out ([`Event::FadeCut`]) ends what [`Menus::animating`] and
    /// [`Menus::slope_shown_beside_box`] read for the closed menu, at once; with a menu open (a
    /// stale message) it does nothing.
    ///
    /// The slope menu's wheel and drag (#21) leave it open: [`Event::Wheel`] is one gesture
    /// per wheel event, [`Event::Drag`] … [`Event::DragEnd`] one gesture, [`Event::DragCancel`]
    /// sets the slopes back and ends it (so it records nothing).
    pub fn on_event(&mut self, eq: &EqState, event: Event) -> Vec<Action> {
        match event {
            Event::Wheel(notches) => return self.wheel(eq, notches),
            Event::Drag(rows) => return self.drag(eq, rows),
            Event::DragEnd => return self.end_drag(eq, false),
            Event::DragCancel => return self.end_drag(eq, true),
            _ => {}
        }
        if event == Event::FadeCut {
            if self.open.is_none() {
                (self.fade_until, self.chosen) = (None, None);
            }
            return Vec::new();
        }
        let Some(open) = self.open.take() else {
            return Vec::new();
        };
        if matches!(event, Event::Choose(_)) && matches!(open.anchor, Anchor::Picker(_)) {
            // The picker closes at once, with no fade-out.
            (self.fade_until, self.chosen) = (None, None);
        } else if matches!(event, Event::Choose(_)) {
            self.fading(FADE_OUT_DELAY_MS, FADE_OUT_MS);
            let boxed = matches!(open.anchor, Anchor::Box(_) | Anchor::BoxPlaces(_));
            self.chosen = (open.kind == MenuKind::Slope && boxed).then_some(open.band);
        }
        match (open.kind, event) {
            (MenuKind::Shape, Event::Choose(item @ Item::Shape(_)))
            | (MenuKind::Slope, Event::Choose(item @ Item::Slope(_))) => {
                choose(eq, open.band, item)
            }
            _ => Vec::new(),
        }
    }

    /// The open slope menu, `None` with no slope menu open.
    fn slope_menu(&self) -> Option<Open> {
        self.open.filter(|o| o.kind == MenuKind::Slope)
    }

    /// [`Event::Wheel`]: each of [`targets`]' bands nudged by `notches` ([`slope::nudged`]), in
    /// one host gesture on the slopes that change; nothing during a drag, at a clamp, or with no
    /// slope menu open.
    fn wheel(&self, eq: &EqState, notches: f32) -> Vec<Action> {
        let Some(open) = self.slope_menu().filter(|_| self.held.is_none()) else {
            return Vec::new();
        };
        let sets: Vec<(BandId, BandParams)> = (targets(eq, open.band))
            .map(|b| (b, eq.snapshot.band(b).params))
            .filter(|(_, p)| rows(MenuKind::Slope, p).is_some())
            .map(|(b, p)| (b, p, slope::nudged(p.shape, p.slope, notches)))
            .filter(|&(_, p, to)| to != p.slope)
            .map(|(b, p, slope)| (b, BandParams { slope, ..p }))
            .collect();
        if sets.is_empty() {
            return Vec::new();
        }
        let ids: Vec<ParamId> = (sets.iter())
            .map(|&(b, _)| ParamId::Band(b, BandParam::Slope))
            .collect();
        let mut actions = vec![Action::BeginGesture(ids.clone())];
        actions.extend(sets.into_iter().map(|(b, p)| Action::SetBand(b, p)));
        actions.push(Action::EndGesture(ids));
        actions
    }

    /// [`Event::Drag`]: the first one of an opening holds [`targets`]' slopes and begins their
    /// gesture; each sets every held band's slope `rows_up` row pitches from its slope at the
    /// press ([`slope::dragged`]) where it differs. Nothing with no slope menu open.
    fn drag(&mut self, eq: &EqState, rows_up: f32) -> Vec<Action> {
        let Some(open) = self.slope_menu() else {
            return Vec::new();
        };
        let mut actions = Vec::new();
        let held = match self.held.filter(|h| h.serial == open.serial) {
            // A later batch of the gesture names the slopes it began, so its sets write them
            // (`Action::ContinueGesture`).
            Some(held) => {
                actions.push(Action::ContinueGesture(held.ids()));
                held
            }
            None => {
                let mut from = [None; MAX_BANDS];
                for b in targets(eq, open.band) {
                    let p = eq.snapshot.band(b).params;
                    if rows(MenuKind::Slope, &p).is_some() {
                        from[b.index()] = Some(p.slope);
                    }
                }
                let held = Held {
                    serial: open.serial,
                    from,
                };
                actions.push(Action::BeginGesture(held.ids()));
                self.held = Some(held);
                held
            }
        };
        for (b, from) in held.bands() {
            let p = eq.snapshot.band(b).params;
            let slope = slope::dragged(p.shape, from, rows_up);
            if eq.is_used(b) && slope != p.slope {
                actions.push(Action::SetBand(b, BandParams { slope, ..p }));
            }
        }
        actions
    }

    /// [`Event::DragEnd`] (`cancel` false) or [`Event::DragCancel`]: ends the drag's gesture,
    /// first setting each band back to its slope at the press when cancelled. Nothing with no
    /// drag held.
    fn end_drag(&mut self, eq: &EqState, cancel: bool) -> Vec<Action> {
        let Some(held) = self.held.take() else {
            return Vec::new();
        };
        // A later batch of the gesture: Escape's restore writes the slopes it began.
        let mut actions = vec![Action::ContinueGesture(held.ids())];
        for (b, from) in held.bands().filter(|_| cancel) {
            let p = eq.snapshot.band(b).params;
            if eq.is_used(b) && p.slope != from {
                actions.push(Action::SetBand(b, BandParams { slope: from, ..p }));
            }
        }
        actions.push(Action::EndGesture(held.ids()));
        actions
    }

    /// Whether the open menu takes the pointer at `p` in a `size` window on `regions` over `eq`
    /// (rule 3: the layers beneath get no hover there).
    #[must_use]
    pub fn takes_cursor(
        &self,
        eq: &EqState,
        size: Size,
        regions: &'static Regions,
        p: Point,
    ) -> bool {
        let Some(m) = Model::of(eq, regions, self) else {
            return false;
        };
        m.place(size)
            .is_some_and(|pl| pl.spot(p).on_menu() || on_slope_tab(&m, pl, p))
    }

    /// Rule 4: closes the menu once the panel hides or shows another band (the box's menu: once
    /// its band is no longer used), or the slope menu's band has no slope any more (the guard that
    /// keeps [`choose`]'s band the shown one). A window too small for the panel is the layer's to
    /// see: it sends [`Event::Dismiss`].
    pub fn close_if_stale(&mut self, eq: &EqState) {
        let Some(open) = self.open else {
            return;
        };
        let p = eq.snapshot.band(open.band).params;
        let gone = match open.anchor {
            Anchor::Panel => shown_band(eq) != Some(open.band),
            // Not fixed here: a host restore that switches the
            // parameter box off leaves an open slope menu beside an invisible box.
            Anchor::Box(_) | Anchor::BoxPlaces(_) | Anchor::Picker(_) => !eq.is_used(open.band),
        };
        if gone || rows(open.kind, &p).is_none() {
            self.open = None;
        }
    }
}

/// `item` chosen from the menu opened for `band`: `band` first, then, if `band` is selected,
/// every other selected used band (the bands a knob turn moves, `panel::gesture`, the menu's band
/// in the shown band's place; the panel's band is always selected), takes it ([`Item::apply`]) in
/// one host gesture on the parameters that change (the `Action`s of the Ctrl+Alt / Alt+Shift dot
/// clicks, `graph::interaction::clicks`). Nothing when nothing changes (the band's current row on
/// a single selection), or when `band` is not used.
///
/// A row is compared with the stored value, not the displayed one (INFERRED): the row a slope
/// just off a list value marks (12.04 shows as "12" and marks the 12 row, [`slope::rows`]) snaps
/// the slope to the row's exact value, one gesture and so one undo state; only a stored value
/// equal to the row's changes nothing and records nothing.
// The multi-selection rule INFERRED (the knobs' and ⏻'s rule).
// INFERRED: a row of the box's slope menu (unmeasured: not traced)
// as the panel's, by the box's own band-or-selection rule
// (`param_display::edit::bands`): a box band outside the selection takes it alone.
#[must_use]
pub fn choose(eq: &EqState, band: BandId, item: Item) -> Vec<Action> {
    let (mut ids, mut sets) = (Vec::new(), Vec::new());
    for b in targets(eq, band) {
        let from = eq.snapshot.band(b).params;
        let to = item.apply(from);
        let changed = [
            (BandParam::Shape, from.shape != to.shape),
            (BandParam::Slope, from.slope != to.slope),
        ];
        let changed: Vec<ParamId> = changed
            .into_iter()
            .filter_map(|(p, c)| c.then_some(ParamId::Band(b, p)))
            .collect();
        if !changed.is_empty() {
            ids.extend(changed);
            sets.push(Action::SetBand(b, to));
        }
    }
    if sets.is_empty() {
        return Vec::new();
    }
    let mut actions = vec![Action::BeginGesture(ids.clone())];
    actions.extend(sets);
    actions.push(Action::EndGesture(ids));
    actions
}

/// The bands a row of the menu opened for `band` sets ([`choose`]), and the slope menu's wheel
/// and drag move: `band` first, then, if `band` is selected, every other selected used band;
/// none when `band` is not used.
fn targets(eq: &EqState, band: BandId) -> impl Iterator<Item = BandId> + '_ {
    let used = eq.is_used(band);
    let others = eq.selection.bands().iter().copied();
    let others = others.filter(move |&b| b != band && eq.is_used(b) && eq.selection.contains(band));
    std::iter::once(band).chain(others).filter(move |_| used)
}

/// A menu's box in panel-local cells (dx from P, dy from the panel's top border row): the dark
/// outline columns, the line under the last row, the row count and the row pitch. The rows stack
/// upward from that line at the pitch (today's [`ROW_PITCH`]), so it stays where it is whatever
/// the count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuBox {
    /// First and last outline column.
    pub outline: (f32, f32),
    /// The line under the last row.
    pub bottom: f32,
    /// How many rows.
    pub rows: usize,
    /// From one row's top to the next one's: a row and the line above it (the layout's
    /// `Regions::lists.dark_frames.row_pitch`; today's [`ROW_PITCH`]).
    pub pitch: f32,
    /// How the rows sit in it.
    pub form: FrameForm,
}

/// How a dark menu's box lays out its rows ([`frame_on`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FrameForm {
    /// Today's: a [`OUTLINE_PX`] outline, a [`BORDER_PX`] border inside it and
    /// a [`SEPARATOR_PX`] line above each row, [`MenuBox::bottom`] the line under the last row
    /// (the reference layout's: positions for replaying pointer traces).
    Outlined,
    /// The list form: the block, its one
    /// well `block` px inside it, the rows `well` px inside the well, one after the other at the
    /// pitch with no line between; [`MenuBox::bottom`] the block's last row. Pitch · rows +
    /// 2 · (block + well) high.
    Block {
        /// From the block's edge to its well, px.
        block: f32,
        /// From the well's edge to the rows, px.
        well: f32,
    },
}

/// Where a point is relative to the open menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// Outside its box (and off its control).
    Outside,
    /// On its outline or border, no row.
    Frame,
    /// On row `n` (its line above included; the last row takes the bottom line).
    Row(usize),
    /// Outside its box, on its own control (the shape button / slope text).
    Control,
}

impl Spot {
    /// On the menu's box (a row or the frame).
    #[must_use]
    pub fn on_menu(self) -> bool {
        matches!(self, Self::Frame | Self::Row(_))
    }
}

impl MenuBox {
    /// The top light-border row ([`FrameForm::Outlined`]); the block's first row
    /// ([`FrameForm::Block`]).
    #[must_use]
    pub fn top(self) -> f32 {
        let rows = self.pitch * self.rows as f32;
        match self.form {
            FrameForm::Outlined => self.bottom - rows,
            FrameForm::Block { block, well } => self.bottom + 1.0 - rows - 2.0 * (block + well),
        }
    }

    /// The light-border columns, just inside the outline ([`FrameForm::Outlined`]).
    #[must_use]
    pub fn border(self) -> (f32, f32) {
        (self.outline.0 + OUTLINE_PX, self.outline.1 - OUTLINE_PX)
    }

    /// From the box's edge to its rows, and to its well, px.
    fn insets(self) -> (f32, f32) {
        match self.form {
            FrameForm::Outlined => (OUTLINE_PX + BORDER_PX, OUTLINE_PX),
            FrameForm::Block { block, well } => (block + well, block),
        }
    }

    /// Row `i`'s cells (inclusive: the last is `first + rows − 1`): today's 20 px interior under
    /// its separator ([`FrameForm::Outlined`]), the whole row of the list form, as high as the
    /// pitch ([`FrameForm::Block`]).
    #[must_use]
    pub fn row(self, i: usize) -> Cells {
        let inset = self.insets().0;
        let (x0, x1) = (self.outline.0 + inset, self.outline.1 - inset);
        let (y0, height) = match self.form {
            FrameForm::Outlined => (self.top() + BORDER_PX, self.pitch - SEPARATOR_PX),
            FrameForm::Block { .. } => (self.top() + inset, self.pitch),
        };
        let y0 = y0 + self.pitch * i as f32;
        Cells {
            dx: (x0, x1),
            dy: (y0, y0 + height - 1.0),
        }
    }

    /// The well's cells: the block less its pad ([`FrameForm::Block`]); inside the outline
    /// ([`FrameForm::Outlined`]).
    #[must_use]
    pub fn well(self) -> Cells {
        let (b, i) = (self.outline_box(), self.insets().1);
        Cells {
            dx: (b.dx.0 + i, b.dx.1 - i),
            dy: (b.dy.0 + i, b.dy.1 - i),
        }
    }

    /// The whole box, outline included.
    #[must_use]
    pub fn outline_box(self) -> Cells {
        let top = match self.form {
            FrameForm::Outlined => self.top() - OUTLINE_PX,
            FrameForm::Block { .. } => self.top(),
        };
        Cells {
            dx: self.outline,
            dy: (top, self.bottom),
        }
    }

    /// What cell (`dx`, `dy`) is.
    #[must_use]
    pub fn spot(self, dx: f32, dy: f32) -> Spot {
        let (dx, dy) = (dx.floor(), dy.floor());
        if !self.outline_box().contains(dx, dy) {
            return Spot::Outside;
        }
        if let FrameForm::Block { .. } = self.form {
            // The rows' cells are the rows; the pad around them is the frame.
            let (first, last) = (self.row(0), self.row(self.rows - 1));
            let rows = Cells {
                dx: first.dx,
                dy: (first.dy.0, last.dy.1),
            };
            if !rows.contains(dx, dy) {
                return Spot::Frame;
            }
            let i = ((dy - first.dy.0) / self.pitch) as usize;
            return Spot::Row(i.min(self.rows - 1));
        }
        let (x0, x1) = self.border();
        if dx <= x0 || dx >= x1 || dy <= self.top() {
            return Spot::Frame;
        }
        let i = ((dy - self.top()) / self.pitch) as usize;
        Spot::Row(i.min(self.rows - 1))
    }

    /// The window position of the panel origin for this menu: P and the panel's top border row,
    /// moved down as far as needed to keep the outline inside the window (INFERRED).
    #[must_use]
    pub fn origin(self, panel: Point) -> Point {
        let lowest = -self.outline_box().dy.0;
        Point::new(panel.x, panel.y.max(lowest))
    }

    /// The window position of the origin for this menu hung from the panel origin `panel` in a
    /// `size` window: at the panel origin while its outline's top row stays
    /// [`WINDOW_MARGIN`] or more inside the window; otherwise, with a `beside` place (the
    /// outline's first column and bottom row, panel-local), there, moved up or down only as far
    /// as the margin needs at the top and the bottom; without one, moved down as
    /// [`MenuBox::origin`] does (today's).
    #[must_use]
    pub fn hung(self, panel: Point, beside: Option<(f32, f32)>, size: Size) -> Point {
        let top = self.outline_box().dy.0;
        let fits = panel.y + top >= WINDOW_MARGIN;
        match beside {
            Some((x, bottom)) if !fits => {
                let lowest = WINDOW_MARGIN - top;
                let highest = size.height - 1.0 - WINDOW_MARGIN - self.bottom;
                let y = (panel.y + bottom - self.bottom).min(highest).max(lowest);
                Point::new(panel.x + x - self.outline.0, y)
            }
            _ => self.origin(panel),
        }
    }

    /// The window position of the origin that puts the bottom-left corner of the outline (its
    /// first column, the line under the last row) at `at` ([`Anchor::Box`]), moved left and down
    /// as far as needed to keep the outline inside a `size` window. SauceEQ's own placement.
    #[must_use]
    pub fn beside(self, at: Point, size: Size) -> Point {
        let x = (at.x - self.outline.0).min(size.width - 1.0 - self.outline.1);
        let y = (at.y - self.bottom).max(-self.outline_box().dy.0);
        Point::new(x, y)
    }

    /// The window position of the origin that puts the menu at the first of the three
    /// places from the box `from` that fits a `size` window (the
    /// menu's extent its [`MenuBox::outline_box`], h_m its height):
    /// 1. **under** the slope value — right edge at the value's right edge, top = box top +
    ///    [`BOX_MENU_BELOW`] — while its bottom stays ≤ H − [`WINDOW_MARGIN`];
    /// 2. **over** it — the same right edge, bottom = box top + [`BOX_MENU_ABOVE`] — while its top
    ///    stays ≥ [`WINDOW_MARGIN`];
    /// 3. **beside the box** — left = the box's right edge + [`BOX_MENU_BESIDE`], or, when the
    ///    menu with its row tooltip ([`BOX_MENU_TOOLTIP_ROOM`]) would pass W − [`WINDOW_MARGIN`],
    ///    right edge = the box's left edge − [`BOX_MENU_BESIDE_LEFT`]; top level with the box's
    ///    top, moved up only as far as H − [`WINDOW_MARGIN`] needs (never above the margin).
    ///
    /// Then the window margin: the left edge ≥ [`SLOPE_TAB_REACH`] + [`WINDOW_MARGIN`] (the dragged tab
    /// inside) and the right edge ≤ W − [`WINDOW_MARGIN`], moving along x only. SauceEQ's own
    /// places; the menu covers the box's lower rows in place 1 and its top row in place
    /// 2, never the value's line.
    #[must_use]
    pub fn from_box(self, from: FromBox, size: Size) -> Point {
        let b = self.outline_box();
        let (w_m, h_m) = (b.dx.1 - b.dx.0 + 1.0, b.dy.1 - b.dy.0 + 1.0);
        let (r, m) = (from.rect, WINDOW_MARGIN);
        let (left, top) = if r.y + BOX_MENU_BELOW + h_m <= size.height - m {
            (from.value_right - w_m, r.y + BOX_MENU_BELOW)
        } else if r.y + BOX_MENU_ABOVE - h_m >= m {
            (from.value_right - w_m, r.y + BOX_MENU_ABOVE - h_m)
        } else {
            let right_side = r.x + r.width + BOX_MENU_BESIDE;
            let fits_right = right_side + w_m + BOX_MENU_TOOLTIP_ROOM <= size.width - m;
            let left = if fits_right {
                right_side
            } else {
                r.x - BOX_MENU_BESIDE_LEFT - w_m
            };
            (left, r.y.min(size.height - m - h_m).max(m))
        };
        let left = left.min(size.width - m - w_m).max(SLOPE_TAB_REACH + m);
        Point::new(left - b.dx.0, top - b.dy.0)
    }
}

/// Where a menu is in the window: its box at its origin, and the panel origin P its control's hit
/// rect is measured from. The layer keeps the last one after the menu closes (rule 5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Which menu (so which control).
    pub kind: MenuKind,
    /// Its box.
    pub frame: MenuBox,
    /// The origin its box is drawn from ([`MenuBox::origin`], [`MenuBox::beside`]).
    pub origin: Point,
    /// The panel origin P; `None` for the box's menu ([`Anchor::Box`]), which has no control.
    pub panel: Option<Point>,
    /// The layout the panel hangs on: its control's press cell is that layout's
    /// ([`Regions::panel_cells`]).
    pub regions: &'static Regions,
    /// The box's shape picker ([`Anchor::Picker`]): its cells are the rows, its control the
    /// box's shape button (`param_display::picker::spot`); `None` for every other menu.
    pub picker: Option<PickerFrom>,
}

impl Place {
    /// What window point `p` is on this menu.
    #[must_use]
    pub fn spot(self, p: Point) -> Spot {
        if let Some(from) = self.picker {
            return picker::spot(from, self.frame.rows, p);
        }
        let cells = self.regions.panel_cells;
        let control = |pp: Point| hit_in(cells, p, pp.x, pp.y) == Some(self.kind.control());
        match self.frame.spot(p.x - self.origin.x, p.y - self.origin.y) {
            Spot::Outside if self.panel.is_some_and(control) => Spot::Control,
            spot => spot,
        }
    }
}

/// The frame of `kind`'s menu with `rows` rows at `regions`' anchor
/// ([`Regions::panel_shape_menu`], [`Regions::panel_slope_menu`]) and of its frame
/// size (`Regions::lists.dark_frames`): the outline from the anchor's first column over
/// the frame's width, the rows at the frame's pitch (`regions.rs` holds the anchor's last column
/// on that width in both layouts). A layout whose lists take the list form (`ListPad::Wells`, the
/// product's) lays these two out in it too — the one form, a block with one
/// well ([`FrameForm::Block`]); today's box ([`FrameForm::Outlined`]) otherwise.
#[must_use]
pub fn frame_on(kind: MenuKind, rows: usize, regions: &Regions) -> MenuBox {
    let frames = regions.lists.dark_frames;
    let (anchor, width) = match kind {
        MenuKind::Shape => (regions.panel_shape_menu, frames.shape_width),
        MenuKind::Slope => (regions.panel_slope_menu, frames.slope_width),
    };
    let form = match regions.lists.pad {
        ListPad::Border { .. } => FrameForm::Outlined,
        ListPad::Wells { block, well } => FrameForm::Block { block, well },
    };
    let first = anchor.outline.0;
    MenuBox {
        outline: (first, first + width - 1.0),
        bottom: anchor.bottom,
        rows,
        pitch: frames.row_pitch,
        form,
    }
}

/// What the layer shows: the open menu, its rows and the panel it hangs from.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    /// Which menu, and its opening.
    pub open: Open,
    /// The panel (its origin and accent) for a menu of [`Anchor::Panel`]; `None` for the box's.
    pub panel: Option<panel::Model>,
    /// Top to bottom.
    pub rows: Vec<Row>,
    /// The band's slope now, a list value or one in between: the slope menu's tab sits on it and
    /// the dragged tab reads it ([`slope::draw`]).
    pub slope: Slope,
    /// The layout the panel hangs on (the app's: `SauceApp::regions`).
    pub regions: &'static Regions,
}

impl Model {
    /// The model of `menus` over `eq` on `regions`; `None` with no menu open, no panel for the
    /// panel's menu, or the box's menu's band no longer used.
    #[must_use]
    pub fn of(eq: &EqState, regions: &'static Regions, menus: &Menus) -> Option<Self> {
        let open = menus.open()?;
        if open.anchor != Anchor::Panel {
            let p = eq.snapshot.band(open.band).params;
            let rows = rows(open.kind, &p).filter(|_| eq.is_used(open.band))?;
            return Some(Self {
                open,
                panel: None,
                rows,
                slope: p.slope,
                regions,
            });
        }
        let panel = panel::Model::of(eq)?;
        let rows = rows(open.kind, &panel.shown)?;
        let slope = panel.shown.slope;
        let panel = Some(panel);
        Some(Self {
            open,
            panel,
            rows,
            slope,
            regions,
        })
    }

    /// The frame.
    #[must_use]
    pub fn frame(&self) -> MenuBox {
        frame_on(self.open.kind, self.rows.len(), self.regions)
    }

    /// The panel origin the menu is drawn from in a `size` window ([`MenuBox::origin`]).
    #[must_use]
    pub fn origin(&self, size: Size) -> Option<Point> {
        self.place(size).map(|p| p.origin)
    }

    /// Where the menu is in a `size` window; `None` when its panel does not fit.
    #[must_use]
    pub fn place(&self, size: Size) -> Option<Place> {
        let (kind, frame, regions) = (self.open.kind, self.frame(), self.regions);
        let (beside, picker) = match self.open.anchor {
            Anchor::Box(at) => (Some(frame.beside(at, size)), None),
            Anchor::BoxPlaces(from) => (Some(frame.from_box(from, size)), None),
            // Placed by the box when it opened (`param_display::picker::place`).
            Anchor::Picker(from) => (Some(from.rect.position()), Some(from)),
            Anchor::Panel => (None, None),
        };
        if let Some(origin) = beside {
            let panel = None;
            return Some(Place {
                kind,
                frame,
                origin,
                panel,
                regions,
                picker,
            });
        }
        let panel = panel::widget::origin(self.panel.as_ref()?, size, regions)?;
        let anchor = match kind {
            MenuKind::Shape => regions.panel_shape_menu,
            MenuKind::Slope => regions.panel_slope_menu,
        };
        Some(Place {
            kind,
            frame,
            origin: frame.hung(panel, anchor.beside, size),
            panel: Some(panel),
            regions,
            picker: None,
        })
    }
}

/// What the press that closed the menu leaves for the next press (rule 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Armed {
    /// A row was chosen: a paired press in the closed menu's box goes no further.
    Box,
    /// A press on the open menu's own control closed it: a paired press on that control goes no
    /// further.
    Control,
}

/// The mouse buttons the layer owes the release of, the row the left press landed on, and what
/// the press that closed the menu left armed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Routing {
    owed: u8,
    pressed: Option<usize>,
    /// The serial of the menu this layer closed itself (a press later in the same event batch
    /// must find it closed, before the app rebuilds the view).
    closed: Option<u64>,
    /// Rule 5, for the next press only.
    armed: Option<Armed>,
    /// The range drop-down's press rules ([`Routing::light`]); the dark menus never set it.
    light: bool,
}

pub(crate) const fn bit(b: mouse::Button) -> u8 {
    match b {
        mouse::Button::Left => 1,
        mouse::Button::Right => 2,
        mouse::Button::Middle => 4,
        _ => 0,
    }
}

impl Routing {
    /// The range drop-down's routing, rules 2, 3 and 5 except for two presses
    /// while it is open: a press outside the menu closes it and goes on to what is under it, its
    /// release too (neither captured nor owed; measured: a press on a dot closes it and selects
    /// the band), and a press on its button leaves it open, captured with its release
    /// (open after the second press; whether it should close and reopen is UNVERIFIED). The dark
    /// menus keep [`Routing::default`] (their press outside is consumed).
    #[must_use]
    pub fn light() -> Self {
        Self {
            light: true,
            ..Self::default()
        }
    }

    /// `event` with the menu of `serial` open (`None`: closed) and the pointer at `spot` (on the
    /// open menu, or on the menu last open once it closed); `paired`: a press that is the second
    /// of a double-click with the previous press (rule 5). What the layer publishes (a chosen row
    /// index or a dismiss) and whether it captures the event.
    pub fn route(
        &mut self,
        event: &mouse::Event,
        serial: Option<u64>,
        spot: Spot,
        paired: bool,
    ) -> (Option<RowEvent>, bool) {
        use mouse::Event as E;
        let open = serial.filter(|&s| self.closed != Some(s));
        match *event {
            E::ButtonPressed(b) => {
                // A new press means an owed release was lost.
                self.owed &= !bit(b);
                let armed = self.armed.take();
                let Some(serial) = open else {
                    // Rule 5: the second press of the double-click that closed the menu.
                    let again = match armed {
                        Some(Armed::Box) => spot.on_menu(),
                        Some(Armed::Control) => spot == Spot::Control,
                        None => false,
                    };
                    let swallow = paired && again;
                    if swallow {
                        self.owed |= bit(b);
                    }
                    return (None, swallow);
                };
                self.owed |= bit(b);
                // A left press anywhere but on a row forgets the row an earlier one landed on
                // (its release lost), so a release back there chooses nothing.
                if b == mouse::Button::Left {
                    self.pressed = None;
                }
                match spot {
                    Spot::Outside if self.light => {
                        self.owed &= !bit(b);
                        self.closed = Some(serial);
                        (Some(RowEvent::Dismiss), false)
                    }
                    Spot::Control if self.light => (None, true),
                    Spot::Outside | Spot::Control => {
                        self.closed = Some(serial);
                        self.armed = (spot == Spot::Control).then_some(Armed::Control);
                        (Some(RowEvent::Dismiss), true)
                    }
                    Spot::Row(row) if b == mouse::Button::Left => {
                        self.pressed = Some(row);
                        (None, true)
                    }
                    _ => (None, true),
                }
            }
            E::ButtonReleased(b) => {
                let owed = self.owed & bit(b) != 0;
                self.owed &= !bit(b);
                let pressed = if b == mouse::Button::Left {
                    self.pressed.take()
                } else {
                    None
                };
                match (open, pressed, spot) {
                    (Some(serial), Some(row), Spot::Row(at)) if row == at => {
                        (self.closed, self.armed) = (Some(serial), Some(Armed::Box));
                        (Some(RowEvent::Choose(row)), owed)
                    }
                    _ => (None, owed),
                }
            }
            E::WheelScrolled { .. } => (None, open.is_some() && spot.on_menu()),
            E::CursorLeft => {
                self.pressed = None;
                (None, false)
            }
            E::CursorMoved { .. } | E::CursorEntered => (None, false),
        }
    }

    /// Rule 4: the menu of `serial` can no longer show (its panel does not fit the window).
    /// `true` the first time, when the layer must close it; later events find it closed.
    pub fn hide(&mut self, serial: u64) -> bool {
        if self.closed == Some(serial) {
            return false;
        }
        (self.closed, self.pressed, self.armed) = (Some(serial), None, None);
        true
    }

    /// Whether the menu of `serial` is open as far as the layer knows.
    #[must_use]
    pub fn is_open(&self, serial: u64) -> bool {
        self.closed != Some(serial)
    }

    /// The row the held left press landed on, if one is held: the shape picker draws that cell
    /// pressed. Read for drawing only.
    #[must_use]
    pub fn pressed_row(&self) -> Option<usize> {
        self.pressed
    }
}

/// [`Routing::route`]'s output: a row index, mapped to its [`Item`] by the layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowEvent {
    /// Row `n` was clicked.
    Choose(usize),
    /// A press outside.
    Dismiss,
}

/// The lit row of an open menu, kept in a menu layer's widget state. The dark layer
/// ([`MenuLayer`]) and the range drop-down's ([`range`]) both use it, so their
/// row hover cannot differ. A move lights the row under the pointer; the pointer leaving the
/// window darkens it until the next move (a host that sends no move after leaving keeps the last
/// position in the cursor); a frame drawn for any other reason (the
/// menu opened, closed or moved under a still pointer) lights the row under the pointer then.
/// The row belongs to one opening, so a menu closed and opened again starts unlit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hover {
    /// The opening's serial and the row under the pointer.
    at: Option<(u64, usize)>,
    /// The pointer has left the window since the last move.
    left: bool,
}

impl Hover {
    /// The lit row of the menu opening `serial`.
    #[must_use]
    pub fn row(self, serial: u64) -> Option<usize> {
        self.lit().filter(|&(s, _)| s == serial).map(|(_, row)| row)
    }

    fn lit(self) -> Option<(u64, usize)> {
        self.at.filter(|_| !self.left)
    }

    /// `event` with `under` the open menu's serial and its row under the pointer (`None`: no menu
    /// open, the pointer off its rows, or no pointer). `true` when a pointer event changed the lit
    /// row: the layer must ask for a frame, the shell drawing only frames someone asks for (a
    /// redraw's change is drawn by that frame).
    pub fn update(&mut self, event: &IcedEvent, under: Option<(u64, usize)>) -> bool {
        let before = self.lit();
        match event {
            IcedEvent::Mouse(mouse::Event::CursorMoved { .. }) => {
                (self.at, self.left) = (under, false);
            }
            IcedEvent::Mouse(mouse::Event::CursorLeft) => self.left = true,
            IcedEvent::Window(window::Event::RedrawRequested(_)) => {
                if !self.left {
                    self.at = under;
                }
                return false;
            }
            _ => return false,
        }
        self.lit() != before
    }
}

/// Where a fade stands: waiting for the first frame after the change, or running from that
/// frame's instant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Since {
    /// The change has not been drawn yet.
    Pending,
    /// Since the frame (`RedrawRequested`) that first drew the change.
    Frame(Instant),
}

/// The fades of the shape and slope menus, one opacity per menu, on the frame clock (the
/// `RedrawRequested` instants). **Drawing only:**
/// the menu's model and routing open and close as they always did — a fading-in menu takes its
/// presses from its first event, a fading-out one is closed and takes none ([`Routing`],
/// [`Menus`] never read it).
///
/// - **In:** a menu the layer sees open with a serial it had not seen is drawn from the first
///   frame after it opened (in the shell, the frame of the opening press's own pass): nothing for
///   [`FADE_IN_DELAY_MS`], then up over [`FADE_IN_MS`], linear.
/// - **Out:** a menu closed by a click on a row ([`Fade::clicked`]) is drawn as it last was,
///   unchanged for [`FADE_OUT_DELAY_MS`] from the first frame after the click, then down over
///   [`FADE_OUT_MS`]. Any other closing — Escape, a press outside, rule 4 — draws nothing on the
///   next frame; so does the second press of a double-click on a row ([`Fade::cut`]) and another
///   menu opening.
/// - The fade-in is the press's ([`Fade::pressed`]): a menu that opens with no mouse
///   button event since the last frame — already open when the layer is built (a scene's or a
///   test's fresh interface), or opened by the app's messages alone — is drawn settled.
/// - The box's shape picker has neither: it is drawn whole from the first frame it is open and
///   not at all from the first frame after it closed ([`Fade::at_once`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fade {
    /// The layer has seen its first event.
    seen: bool,
    /// A mouse button was pressed or released since the last frame.
    input: bool,
    /// The serial of the menu last seen open.
    shown: Option<u64>,
    /// Its fade-in, while it runs.
    entering: Option<Since>,
    /// The fade-out of the menu a row's click closed, while it runs.
    leaving: Option<Since>,
    /// The last frame's instant: the drawing's clock.
    at: Option<Instant>,
}

/// `elapsed` past `delay` as a share of `length`, clamped to 0 … 1 (linear).
fn ramp(elapsed: std::time::Duration, delay: u64, length: u64) -> f32 {
    let ms = elapsed.as_secs_f32() * 1000.0;
    ((ms - delay as f32) / length as f32).clamp(0.0, 1.0)
}

impl Fade {
    /// Every event: the open menu's serial (`None`: none open, or closed by the routing).
    pub fn see(&mut self, open: Option<u64>) {
        if !self.seen {
            (self.seen, self.shown) = (true, open);
            return;
        }
        if open == self.shown {
            return;
        }
        self.shown = open;
        self.entering = open.filter(|_| self.input).map(|_| Since::Pending);
        if open.is_some() {
            self.leaving = None;
        }
    }

    /// A mouse button was pressed or released: a menu it opens fades in.
    pub fn pressed(&mut self) {
        self.input = true;
    }

    /// The open menu opens at once, with no fade-in (the box's shape picker): called on every
    /// event after [`Fade::see`] while it is open.
    pub fn at_once(&mut self) {
        self.entering = None;
    }

    /// The open menu was closed by a click on a row: it fades out.
    pub fn clicked(&mut self) {
        self.leaving = Some(Since::Pending);
    }

    /// The fade-out ends at once (the second press of a double-click on its row).
    pub fn cut(&mut self) {
        self.leaving = None;
    }

    /// A frame at `now`: pending fades start, ended ones are dropped.
    pub fn frame(&mut self, now: Instant) {
        (self.at, self.input) = (Some(now), false);
        for since in [&mut self.entering, &mut self.leaving] {
            if *since == Some(Since::Pending) {
                *since = Some(Since::Frame(now));
            }
        }
        if self.entering.is_some() && self.opening() >= 1.0 {
            self.entering = None;
        }
        if self.leaving.is_some() && self.closing().is_none() {
            self.leaving = None;
        }
    }

    /// The open menu's opacity at the last frame (1: settled).
    #[must_use]
    pub fn opening(&self) -> f32 {
        match (self.entering, self.at) {
            (None, _) => 1.0,
            (Some(Since::Frame(t)), Some(now)) => ramp(
                now.saturating_duration_since(t),
                FADE_IN_DELAY_MS,
                FADE_IN_MS,
            ),
            _ => 0.0,
        }
    }

    /// The closed menu's opacity at the last frame while it fades out; `None`: nothing to draw.
    #[must_use]
    pub fn closing(&self) -> Option<f32> {
        let o = match (self.leaving?, self.at) {
            (Since::Frame(t), Some(now)) => {
                let gone = ramp(
                    now.saturating_duration_since(t),
                    FADE_OUT_DELAY_MS,
                    FADE_OUT_MS,
                );
                1.0 - gone
            }
            _ => 1.0,
        };
        (o > 0.0).then_some(o)
    }

    /// Whether a fade runs: the layer asks for frames until it ends.
    #[must_use]
    pub fn animating(&self) -> bool {
        self.entering.is_some() || self.leaving.is_some()
    }
}

/// Rule 5's pairing, then [`Routing::route`], for both menu layers: a mouse `event` with the
/// pointer at `at` (`None`: no pointer) and on `spot`, the menu of `serial` open. The display's
/// pairing (`graph::Graph::update`): a press is a double-click's second when the layer's
/// [`Pairing`] pairs it with the press before; a third quick press starts a new pair.
pub(crate) fn route_paired(
    routing: &mut Routing,
    pairing: &mut Pairing,
    event: &mouse::Event,
    at: Option<Point>,
    serial: Option<u64>,
    spot: Spot,
) -> (Option<RowEvent>, bool) {
    let paired = match (event, at) {
        (mouse::Event::ButtonPressed(b), Some(p)) => pairing.press(*b, p, Instant::now()),
        _ => false,
    };
    routing.route(event, serial, spot, paired)
}

/// Whether `event` is a press of Escape ([`MenuLayer`]'s close; as the light menus read it).
fn is_escape(event: &IcedEvent) -> bool {
    matches!(
        event,
        IcedEvent::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Escape),
            ..
        })
    )
}

/// A wheel event's notches, up positive: a line is a notch, pixels by the display's
/// `WHEEL_PX_PER_NOTCH` (the range drop-down's rule).
fn wheel_notches(delta: mouse::ScrollDelta) -> f32 {
    match delta {
        mouse::ScrollDelta::Lines { y, .. } => y,
        mouse::ScrollDelta::Pixels { y, .. } => {
            y / crate::graph::interaction::constants::WHEEL_PX_PER_NOTCH as f32
        }
    }
}

/// Whether `at` is on the slope menu `m`'s tab at rest placed at `pl` (#81): its rest
/// rectangle ([`slope::rest_tab`]), on a step and between steps. Inside it the tab comes before
/// the row beneath it and before "a press outside closes the menu": the layer reads the spot as
/// the pad, a left press starts the drag, the pointer marks no row and shows the drag cursor.
/// `false` for any other menu.
fn on_slope_tab(m: &Model, pl: Place, at: Point) -> bool {
    m.open.kind == MenuKind::Slope && slope::rest_tab(m, pl.origin).is_some_and(|t| t.contains(at))
}

/// The drag on the open slope menu's current row (`menu`, `None` with no slope menu open) for
/// the pointer `event` at `at` (#21): a move of a held press past the dead zone publishes the
/// travel ([`Event::Drag`]) and is taken (`true`); the left release of a live drag publishes
/// [`Event::DragEnd`] and forgets the pressed row, so it chooses nothing; a new press ends a
/// live drag whose release was lost. The press that starts a drag is the layer's, after routing.
fn on_slope_drag(
    state: &mut State,
    menu: Option<&Model>,
    event: &mouse::Event,
    at: Option<Point>,
    shell: &mut Shell<'_, Message>,
) -> bool {
    match event {
        mouse::Event::ButtonPressed(_) => {
            if state.drag.take().is_some_and(slope::RowDrag::live) {
                shell.publish(Message::Menu(Event::DragEnd));
            }
            false
        }
        mouse::Event::CursorMoved { .. } => {
            state.quiet = false;
            let (Some(d), Some(m), Some(p)) = (state.drag.as_mut(), menu, at) else {
                return false;
            };
            let Some(rows) = d.moved(p.y, m.frame().pitch) else {
                return false;
            };
            shell.publish(Message::Menu(Event::Drag(rows)));
            // The dragged tab follows the pointer, a clamped slope or not.
            shell.request_redraw();
            true
        }
        mouse::Event::ButtonReleased(mouse::Button::Left) => {
            if state.drag.take().is_some_and(slope::RowDrag::live) {
                state.routing.pressed = None;
                state.quiet = true;
                shell.publish(Message::Menu(Event::DragEnd));
            }
            false
        }
        _ => false,
    }
}

/// The menu layer: closed, it draws and captures nothing.
pub struct MenuLayer {
    model: Option<Model>,
    /// The box a slope menu it opened hangs from ([`typed_slope`]).
    typed_slope: Option<crate::param_display::Model>,
}

/// The layer for `menus` over `eq` on `regions`, filling the window.
#[must_use]
pub fn view(eq: &EqState, regions: &'static Regions, menus: &Menus) -> Element<'static, Message> {
    Element::new(MenuLayer {
        model: Model::of(eq, regions, menus),
        typed_slope: typed_slope(eq, regions, menus),
    })
}

/// The parameter box whose slope menu is open (opened from the box's slope value or slope well),
/// at full strength: the second press of a double-click on its slope value closes the menu its
/// first click opened and goes on to the box, which opens the slope's typed field
/// ([`MenuLayer`]'s update). `None` for any other menu or none.
fn typed_slope(
    eq: &EqState,
    regions: &'static Regions,
    menus: &Menus,
) -> Option<crate::param_display::Model> {
    let open = menus.open()?;
    let from_box = matches!(open.anchor, Anchor::Box(_) | Anchor::BoxPlaces(_));
    if open.kind != MenuKind::Slope || !from_box {
        return None;
    }
    crate::param_display::model_of(eq, regions, open.band)
}

/// Whether the left press at `at` in a `size` window lies on the slope value of the box `shown`
/// ([`typed_slope`]).
fn on_box_slope_value(
    shown: Option<&crate::param_display::Model>,
    size: Size,
    at: Option<Point>,
) -> bool {
    use crate::param_display::input::Target;
    use crate::param_display::layout::Field;
    let (Some(m), Some(p)) = (shown, at) else {
        return false;
    };
    let area = crate::param_display::geometry(m, size).area_of(Target::Value(Field::Slope));
    area.is_some_and(|r| r.contains(p))
}

/// Widget state: routing, where the menu is (kept once it closes), the double-click pairing,
/// the lit row, the fade and the menu a click closed, the cache and what it drew.
#[derive(Default)]
struct State {
    routing: Routing,
    place: Option<Place>,
    pairing: Pairing,
    hover: Hover,
    /// The row of the held left press after the last event ([`Routing::pressed_row`]).
    pressed: Option<usize>,
    /// A held left press on the slope menu's current row, its nearest row or its tab at rest
    /// ([`slope::RowDrag`], #21, #81).
    drag: Option<slope::RowDrag>,
    /// A live slope drag was released and the pointer has not moved since: no row is drawn under
    /// the pointer until it does.
    quiet: bool,
    fade: Fade,
    /// The menu a click on a row closed, as it was drawn then: its model, origin and lit row,
    /// drawn while [`Fade::closing`] lasts.
    left: Option<(Model, Point, Option<usize>, Option<usize>)>,
    cache: canvas::Cache,
    /// What the cache drew: the menu, its origin, the lit row, the palette it was filled in
    /// (the state outlives a closed menu, so a reopened one checks the mode) and
    /// the fade's opacity (a frame per step of a fade).
    drawn: RefCell<Option<Drawn>>,
}

/// What a menu's cache drew ([`State::drawn`]): the menu, its origin, the lit row, the pressed
/// row, the palette, the fade's opacity and the live slope drag's pointer y.
type Drawn = (
    Model,
    Point,
    Option<usize>,
    Option<usize>,
    &'static theme::Palette,
    f32,
    Option<f32>,
);

impl Widget<Message, Theme, Renderer> for MenuLayer {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &IcedEvent,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        // A resize carries the new size (the layout may still have the old one).
        let size = match event {
            IcedEvent::Window(window::Event::Resized(size)) => *size,
            _ => layout.bounds().size(),
        };
        // Rule 4: a menu whose panel no longer fits the window is not drawn, takes nothing and
        // closes.
        let place = self.model.as_ref().and_then(|m| m.place(size));
        if let Some(m) = &self.model
            && place.is_none()
            && state.routing.hide(m.open.serial)
        {
            shell.publish(Message::Menu(Event::Dismiss));
        }
        let at = cursor.position_in(layout.bounds());
        let serial = place.and(self.model.as_ref()).map(|m| m.open.serial);
        // Rule 3: the row under the pointer of the menu still open.
        let open = serial.filter(|&s| state.routing.is_open(s));
        // The fade (drawing only): the press that opens a menu, what is open, the frame clock.
        if let IcedEvent::Mouse(mouse::Event::ButtonPressed(_) | mouse::Event::ButtonReleased(_)) =
            event
        {
            state.fade.pressed();
        }
        state.fade.see(open);
        // The box's shape picker opens and closes at once: no fade either way.
        let picker =
            (self.model.as_ref()).is_some_and(|m| matches!(m.open.anchor, Anchor::Picker(_)));
        if picker {
            state.fade.at_once();
        }
        if let IcedEvent::Window(window::Event::RedrawRequested(now)) = event {
            state.fade.frame(*now);
            if state.fade.animating() {
                shell.request_redraw();
            }
        }
        let under = open
            .zip(place.zip(at))
            .filter(|(_, (pl, p))| !(self.model.as_ref()).is_some_and(|m| on_slope_tab(m, *pl, *p)))
            .and_then(|(s, (pl, p))| match pl.spot(p) {
                Spot::Row(row) => Some((s, row)),
                _ => None,
            });
        if state.hover.update(event, under) {
            shell.request_redraw();
        }
        // A drag whose menu closed under it (rule 4, a key) ends there, its value kept.
        if let Some(d) = state.drag
            && open != Some(d.serial)
        {
            state.drag = None;
            if d.live() {
                shell.publish(Message::Menu(Event::DragEnd));
            }
        }
        // Escape during the drag on the current row puts the slope back and ends the drag; the
        // menu stays open, and the held press's release chooses nothing.
        if is_escape(event)
            && let Some(d) = state.drag.filter(|d| d.live())
            && open == Some(d.serial)
        {
            state.drag = None;
            state.routing.pressed = None;
            shell.publish(Message::Menu(Event::DragCancel));
            shell.capture_event();
            return;
        }
        // Escape closes the open menu with no change, taken here.
        // VERIFIED (pointer traces) for the box's
        // slope menu and for the shape menu.
        // INFERRED: the panel's slope menu the same (not measured).
        if is_escape(event)
            && let Some(serial) = open
            && state.routing.hide(serial)
        {
            shell.publish(Message::Menu(Event::Dismiss));
            shell.capture_event();
            return;
        }
        let IcedEvent::Mouse(event) = event else {
            return;
        };
        // With no menu the last place stays, for rule 5's paired press.
        if self.model.is_some() {
            state.place = place;
        }
        let slope_menu = (self.model.as_ref())
            .filter(|m| m.open.kind == MenuKind::Slope && open == Some(m.open.serial));
        // The open slope menu's tab at rest is one target, on a step and between steps (#81): every
        // mouse event inside it is on the pad, before the row beneath and the outside.
        let on_tab = (slope_menu.zip(state.place).zip(at))
            .is_some_and(|((m, pl), p)| on_slope_tab(m, pl, p));
        let spot = match state.place.zip(at) {
            _ if on_tab => Spot::Frame,
            Some((pl, p)) => pl.spot(p),
            None => Spot::Outside,
        };
        let lit = serial.and_then(|s| state.hover.row(s));
        if on_slope_drag(state, slope_menu, event, at, shell) {
            shell.capture_event();
        }
        // The wheel over the open slope menu nudges its band's slope (#21); the menu stays open.
        if let (mouse::Event::WheelScrolled { delta }, Some(_)) = (event, slope_menu)
            && spot.on_menu()
        {
            shell.publish(Message::Menu(Event::Wheel(wheel_notches(*delta))));
        }
        // The second press of a double-click on the box's slope value (paired with
        // the press whose click opened this slope menu, by the shared rule) closes the menu and
        // goes on, uncaptured and its release not owed, to the box: its double-click there
        // opens the slope's typed field.
        let left = matches!(event, mouse::Event::ButtonPressed(mouse::Button::Left));
        let paired = match (event, at) {
            (mouse::Event::ButtonPressed(b), Some(p)) => state.pairing.press(*b, p, Instant::now()),
            _ => false,
        };
        if left
            && paired
            && let Some(s) = open
            && on_box_slope_value(self.typed_slope.as_ref(), size, at)
            && state.routing.hide(s)
        {
            state.routing.owed &= !bit(mouse::Button::Left);
            shell.publish(Message::Menu(Event::Dismiss));
            return;
        }
        let (out, capture) = state.routing.route(event, serial, spot, paired);
        // A row's click closes the menu with a fade-out of it as drawn; the second press of a
        // double-click on that row (rule 5: taken, the menu closed) ends the fade at once, and
        // says so, so the app's reading of the fade ends in the same frame (`Event::FadeCut`).
        // The picker's cell closes it at once: nothing of it is drawn after.
        if let (Some(RowEvent::Choose(_)), Some(m), Some(pl)) = (out, &self.model, place)
            && !picker
        {
            state.left = Some((m.clone(), pl.origin, lit, None));
            state.fade.clicked();
        }
        let cut = capture && open.is_none() && matches!(event, mouse::Event::ButtonPressed(_));
        if cut {
            state.fade.cut();
        }
        // The picker draws its held cell pressed: a change of it is a new frame.
        // A left press on the slope menu's row nearest the slope (its current row on a listed
        // slope) or on its tab at rest may become its drag.
        let nearest = |m: &Model, row: usize| slope::nearest(&m.rows, m.slope) == Some(row);
        if let (mouse::Event::ButtonPressed(mouse::Button::Left), Some(m), None, Some(p)) =
            (event, slope_menu, out, at)
            && (on_tab || matches!(spot, Spot::Row(row) if nearest(m, row)))
        {
            state.drag = Some(slope::RowDrag::new(m.open.serial, p.y));
        }
        let pressed = state.routing.pressed_row();
        if pressed != std::mem::replace(&mut state.pressed, pressed) {
            shell.request_redraw();
        }
        let item = |row: usize| self.model.as_ref().map(|m| m.rows[row].item);
        let message = match out {
            Some(RowEvent::Choose(row)) => item(row).map(Event::Choose),
            Some(RowEvent::Dismiss) => Some(Event::Dismiss),
            None => cut.then_some(Event::FadeCut),
        };
        if let Some(event) = message {
            shell.publish(Message::Menu(event));
        }
        if capture {
            shell.capture_event();
        }
    }

    /// The drag cursor on the slope menu's tab at rest and wherever the pointer is during a live
    /// drag from the menu (#81, as `drag_value`'s); `Idle` over the rest of the open menu, so the
    /// layers beneath lose the cursor there; `None` elsewhere.
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        let size = layout.bounds().size();
        let open = self
            .model
            .as_ref()
            .filter(|m| state.routing.is_open(m.open.serial));
        let place = open.and_then(|m| m.place(size));
        let at = cursor.position_in(layout.bounds());
        let dragging =
            (state.drag.zip(open)).is_some_and(|(d, m)| d.live() && d.serial == m.open.serial);
        let tab = (open.zip(place).zip(at)).is_some_and(|((m, pl), p)| on_slope_tab(m, pl, p));
        if dragging || tab {
            mouse::Interaction::ResizingVertically
        } else if place.zip(at).is_some_and(|(pl, p)| pl.spot(p).on_menu()) {
            mouse::Interaction::Idle
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let state = tree.state.downcast_ref::<State>();
        // The open menu at its fade-in's opacity, else the menu a click closed while it fades
        // out ([`Fade`]).
        let (m, o, lit, pressed, opacity, dragged) =
            match (&self.model, &state.left, state.fade.closing()) {
                (Some(m), ..) => {
                    let Some(o) = m.origin(bounds.size()) else {
                        return;
                    };
                    let lit = state.hover.row(m.open.serial).filter(|_| !state.quiet);
                    let pressed = state.routing.pressed_row();
                    // A live drag in the slope menu: its tab follows the pointer's y.
                    let dragged = (state.drag.filter(|d| d.serial == m.open.serial))
                        .and_then(slope::RowDrag::tab_y);
                    (m, o, lit, pressed, state.fade.opening(), dragged)
                }
                (None, Some((m, o, lit, pressed)), Some(opacity)) => {
                    (m, *o, *lit, *pressed, opacity, None)
                }
                _ => return,
            };
        if opacity <= 0.0 {
            return;
        }
        let palette = theme::palette();
        let same = matches!(
            &*state.drawn.borrow(),
            Some((dm, dp, dl, dpr, dpal, da, dd))
                if dm == m && *dp == o && *dl == lit && *dpr == pressed && *dpal == palette
                    && *da == opacity && *dd == dragged
        );
        if !same {
            state.cache.clear();
            let drawn = (m.clone(), o, lit, pressed, palette, opacity, dragged);
            *state.drawn.borrow_mut() = Some(drawn);
        }
        let geometry = state.cache.draw(renderer, bounds.size(), |f| {
            let o = o + iced::Vector::new(bounds.x, bounds.y);
            let ink = Ink(opacity);
            // The box's shape picker: its own block and cells (`param_display::picker`).
            if let Anchor::Picker(from) = m.open.anchor {
                let rect = Rectangle::new(o, from.rect.size());
                let band = m.open.band.index();
                picker::draw(f, rect, band, &m.rows, lit, pressed, opacity);
                return;
            }
            draw_block(f, o, m.frame(), ink);
            match m.open.kind {
                MenuKind::Shape => shape::draw(f, o, m, lit, ink),
                MenuKind::Slope => {
                    let dragged = dragged.map(|y| y + bounds.y);
                    slope::draw(f, o, m, lit, ink, dragged);
                }
            }
        });
        renderer.draw_geometry(geometry);
    }
}

/// A fade's opacity on every colour of a menu (block, well, rows, tab
/// and marks together; per colour within the fade).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink(pub f32);

impl Ink {
    /// `c` at the fade's opacity.
    #[must_use]
    pub fn of(self, c: Color) -> Color {
        alpha(c, c.a * self.0)
    }
}

/// A row's text `s` in `font`, from `x`, its `--fs-menu` line box centred on the row `r`
/// (y 4 … 17 of the 21).
pub(crate) fn row_text(f: &mut Frame, s: &str, x: f32, r: Rectangle, font: Font, colour: Color) {
    let line = list::TEXT_LINE;
    let top = r.y + (r.height - line) / 2.0;
    f.fill_text(Text {
        content: s.to_owned(),
        position: Point::new(x, top + line / 2.0),
        color: colour,
        size: Pixels(menu::TEXT_SIZE),
        line_height: LineHeight::Absolute(Pixels(line)),
        font,
        align_x: Alignment::Left,
        align_y: Vertical::Center,
        ..Text::default()
    });
}

/// `glyph` in the box `at` in `colour`, its strokes by `stroke`, parting with the well.
pub(crate) fn row_glyph(
    f: &mut Frame,
    glyph: &glyphs::Glyph,
    at: Rectangle,
    stroke: glyphs::StrokeRule,
    colour: Color,
    ink: Ink,
) {
    let ground = ink.of(theme::palette().well);
    glyphs::draw(f, glyph, at.position(), at.size(), stroke, colour, ground);
}

/// Row `i`'s rectangle of the box `b` at the origin `o`.
pub(crate) fn row_rect(b: MenuBox, o: Point, i: usize) -> Rectangle {
    b.row(i).rect(o.x, o.y)
}

/// The block of the box `b` at the origin `o` and its one well, in the list form:
/// the block with corner `--r-box` in `--mn-block`, its `--mn-edge` drawn inside it, the well of
/// `--c-well` with corner `--r-btn`; no shadow, no gradient, no line between the rows.
fn draw_block(f: &mut Frame, o: Point, b: MenuBox, ink: Ink) {
    let p = theme::palette();
    let outer = b.outline_box().rect(o.x, o.y);
    let block = Path::rounded_rectangle(outer.position(), outer.size(), list::BLOCK_RADIUS.into());
    f.fill(&block, ink.of(p.menu_bg));
    let (w, half) = (theme::MENU_EDGE_W, theme::MENU_EDGE_W / 2.0);
    let edge = Path::rounded_rectangle(
        Point::new(outer.x + half, outer.y + half),
        Size::new(outer.width - w, outer.height - w),
        (list::BLOCK_RADIUS - half).into(),
    );
    let stroke = Stroke::default().with_color(ink.of(p.menu_border));
    f.stroke(&edge, stroke.with_width(w));
    let well = b.well().rect(o.x, o.y);
    let well = Path::rounded_rectangle(well.position(), well.size(), list::WELL_RADIUS.into());
    f.fill(&well, ink.of(p.well));
}
