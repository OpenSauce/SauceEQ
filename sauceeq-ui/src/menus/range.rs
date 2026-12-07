//! The display-range drop-down.
//!
//! A light menu (`widgets::menu`'s box model) hanging from the range button: "3 dB", "6 dB",
//! "12 dB", "30 dB" with a check on the current range. Its layer sits in
//! `SauceApp::view`'s stack above the graph, the panel and the bars and below the shape / slope
//! menus' layer; the graph keeps swallowing presses on the button (`graph::geometry::over_control`),
//! this layer takes them first. Its [`Shield`] sits just above the display, below the panel and the
//! bars.
//!
//! **Rules.** The menu
//! behaves as an OS popup menu:
//! 1. A left press on the button opens it, open while held; the release of a press that
//!    started on the button chooses the row it lands on ("30 dB", or a 40 px drag down
//!    → "6 dB"); released on the button or off the rows it stays open, nothing chosen.
//! 2. A press and release on one row chooses it, double-clicks follow rule 5 of `crate::menus`
//!    ([`Routing::light`]). A press outside the menu closes it and goes on to what is under it;
//!    a second press on the button leaves it open. Escape and the window
//!    losing focus (a click outside the plug-in) close it; the pointer leaving does not.
//! 3. While it is open no pointer move and no wheel goes beneath it, wherever the pointer is;
//!    it takes the cursor everywhere, so nothing beneath hovers or draws a hover.
//! 4. Down / Up move a keyboard highlight over the rows, Enter chooses it.
//! 5. Closed, the wheel over the button steps the range, none held elsewhere.
//!
//! **Two layouts**: the product draws the list in the list form
//! (`widgets::list`: 86 × 96, one well, its right edge on the button's,
//! block y 82 … 178, 21 px rows from 88) under the open button, which is drawn over the list's
//! top rows and takes the presses there (N1, [`RangePressOrder::ButtonFirst`]); the
//! reference layout keeps today's light box under the button and its press order (test
//! equipment).
//!
//! The row under the pointer is highlighted (the dark menus' [`Hover`]). A choice is
//! `Message::DisplayRange`'s one undo state (none for the current range). The INFERRED and
//! UNVERIFIED parts carry their tag at their code site.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use iced::advanced::Renderer as _;
use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell};
use iced::keyboard::{self, key};
use iced::widget::canvas::{self, Frame};
use iced::{Element, Event as IcedEvent, Length, Point, Rectangle, Renderer, Size};
use iced::{Theme, mouse, window};
use sauceeq_dsp::band::BandId;

use super::{Hover, Routing, RowEvent, Spot, route_paired};
use crate::app::Message;
use crate::backend::DisplayRange;
use crate::graph::draw::scales;
use crate::graph::geometry;
use crate::graph::interaction::{self, InputEvent, Modifiers, Target};
use crate::graph::layout::{FreqView, Layout as GraphLayout};
use crate::model::EqState;
use crate::param_display;
use crate::regions::{ListForm, ListPad, RangeList, RangeListPlace, RangePressOrder, Regions};
use crate::widgets::list::{self, ListState};
use crate::widgets::menu::{self as light, MenuActionId, MenuItem};
use crate::widgets::pairing::Pairing;

/// The widest label's ink, "12 dB" / "30 dB" x 1116–1143.
// LM §1 width table, §2.
pub const WIDEST_LABEL_INK: f32 = 28.0;
/// Widest label's ink end → outer right border (general light menus: 23).
// LM §1 width table ("range … 19").
pub const RIGHT_PAD: f32 = 19.0;
/// Rows: one per `DisplayRange`.
pub const ROWS: usize = DisplayRange::ALL.len();
/// The rows as the light-menu box model measures them, one action each (a label or a check moves
/// no item rect), so the height and the item rects are `widgets::menu`'s.
static BOX_ROWS: [MenuItem; ROWS] = [const {
    MenuItem::Action {
        label: String::new(),
        checked: false,
        enabled: true,
        id: MenuActionId(0),
    }
}; ROWS];

/// The product list's height (one well): 8 + (21 · 4 + 4) = 96.
pub const LIST_HEIGHT: f32 = 2.0 * (list::LIST_PAD + list::WELL_PAD) + ROWS as f32 * list::LIST_ROW;
/// Rows of the product list's top under the open button — the button's rows 82 … 88
/// over the block from y 82 (button y 69, 20 high).
pub const LIST_OVERLAP: f32 = 7.0;
/// The product's range list (`Regions::PRODUCT`):
/// `--sz-mn-range-w` 86 × 96 in the list form's rows and pad, its right edge on the
/// button's and its top [`LIST_OVERLAP`] above the button's bottom, the button first where it
/// covers the list (N1).
pub const LIST: RangeList = RangeList {
    size: Size::new(list::MN_RANGE_W, LIST_HEIGHT),
    row: list::LIST_ROW,
    pad: list::FORM.pad,
    place: RangeListPlace::UnderButtonRight {
        overlap: LIST_OVERLAP,
    },
    press_order: RangePressOrder::ButtonFirst,
};

// The 21 px pitch with the block at 82 and its first row at 88 lands a 40 px
// press-drag from every button row 69 … 88 in row 2 (y 109 … 129): 69 + 40 ≥ 109, 88 + 40 ≤ 129.
const _: () = assert!(LIST_HEIGHT == 96.0 && LIST_OVERLAP == 7.0 && list::LIST_ROW == 21.0);
const _: () = assert!(list::LIST_PAD + list::WELL_PAD == 6.0);

/// A row's label: "3 dB", "6 dB", "12 dB", "30 dB".
#[must_use]
pub fn label(range: DisplayRange) -> String {
    format!("{:.0} dB", range.db())
}

/// The rows top → bottom (`DisplayRange::ALL`'s order), the check on `current` only.
#[must_use]
pub fn items(current: DisplayRange) -> Vec<MenuItem> {
    let rows = DisplayRange::ALL.iter().zip(0..);
    rows.map(|(&r, i)| MenuItem::Action {
        label: label(r),
        checked: r == current,
        enabled: true,
        id: MenuActionId(i),
    })
    .collect()
}

/// The range button in a `size` window on `regions` (`graph::layout::Layout::range_button`,
/// right-anchored).
#[must_use]
pub fn button(size: Size, regions: &'static Regions) -> Rectangle {
    GraphLayout::new(size, regions, DisplayRange::default(), FreqView::full()).range_button()
}

/// Whether `p` is on a pixel of `r` (`graph::geometry::covers`: the `Layout` rectangles'
/// `(first, count)` convention).
pub(crate) fn covers(r: Rectangle, p: Point) -> bool {
    geometry::covers(r, geometry::Point::new(f64::from(p.x), f64::from(p.y)))
}

/// Where the open menu is: the button it hangs from, its outer rect, and the layout's rows and
/// press order for it (`Regions::lists`' `range_list`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// The range button.
    pub button: Rectangle,
    /// The menu's outer rect, border included.
    pub outer: Rectangle,
    /// Its rows and pad ([`crate::regions::Lists::range_form`]).
    form: ListForm,
    /// Which of the open list and the button a press on both reaches.
    order: RangePressOrder,
}

impl Place {
    /// The menu in a `size` window on `regions`, by its range list's place and size: `UnderButton`
    /// (the reference) its outer top-left on the open button's outline at (left, bottom + 1),
    /// 67 × 74 (x 1096–1162, y 65–138 at the reference size), flipped or shifted to
    /// stay in the window; `UnderButtonRight` (the product) its right edge on the
    /// button's and its top `overlap` above the button's bottom: 86 × 96 at x W − 94 … W − 8,
    /// y 82 … 178 under the button (W − 53, 69, 45 × 20) — x 1218 … 1304 under 1259 at
    /// 1312 × 668 —, pinned right at every width.
    #[must_use]
    pub fn new(size: Size, regions: &'static Regions) -> Self {
        let list = regions.lists.range_list;
        let button = button(size, regions);
        let outer = match list.place {
            RangeListPlace::UnderButton { outline } => {
                light::anchored_below(button.expand(outline), list.size, size)
            }
            RangeListPlace::UnderButtonRight { overlap } => Rectangle::new(
                Point::new(
                    button.x + button.width - list.size.width,
                    button.y + button.height - overlap,
                ),
                list.size,
            ),
        };
        Self {
            button,
            outer,
            form: regions.lists.range_form(),
            order: list.press_order,
        }
    }

    /// The rows' item rects top to bottom (`widgets::menu::item_rects_on` in the range list's
    /// form): on the reference x outer + 3 … outer.right − 3, 17 px from outer.top + 3
    /// (x 1099–1159, y 68 / 85 / 102 / 119 at the reference size); on the product
    /// x outer + 6, 74 wide, 21 px from outer.top + 6 (x 1224 … 1298 at 1312 × 668,
    /// y 88 / 109 / 130 / 151).
    pub fn rows(self) -> impl Iterator<Item = Rectangle> {
        light::item_rects_on(self.form, self.outer, &BOX_ROWS)
    }

    /// What window point `p` is on: a row, the menu's border and padding, the button, or outside;
    /// by the press order (`ListFirst`, the reference: the menu's box before the button;
    /// `ButtonFirst`, the product, N1: the button, drawn over the list's top rows, before it).
    #[must_use]
    pub fn spot(self, p: Point) -> Spot {
        if self.order == RangePressOrder::ButtonFirst && covers(self.button, p) {
            return Spot::Control;
        }
        if covers(self.outer, p) {
            let row = self.rows().position(|r| covers(r, p));
            return row.map_or(Spot::Frame, Spot::Row);
        }
        if covers(self.button, p) {
            Spot::Control
        } else {
            Spot::Outside
        }
    }

    /// Whether the list is in the list form (the product's, `widgets::list`), drawn under the
    /// button; else today's light box, drawn over it (the reference's).
    fn in_form(self) -> bool {
        matches!(self.form.pad, ListPad::Wells { .. })
    }
}

/// What window point `p` is on for the layer in `place`: with the menu closed the button comes
/// first (a box kept from an earlier opening never hides it); then the open menu's box, or with
/// the menu closed the last one's `last`, so rule 5's paired press still finds the menu there.
pub(crate) fn spot_in(place: Place, last: Option<Rectangle>, open: bool, p: Point) -> Spot {
    match last {
        _ if !open && covers(place.button, p) => Spot::Control,
        Some(outer) => Place { outer, ..place }.spot(p),
        None => Spot::Outside,
    }
}

/// The spot a mouse `event` on `spot` acts on: a press on the closed button (`open` false) where
/// `display_takes` says a band dot or the range handle's grab lies is not the button's but the
/// display's — [`Spot::Outside`], so it goes on to the display, which takes the dot first
/// (`interaction::hit`) and the handle over the button; both are above the closed button. Every
/// other event keeps `spot`: the wheel over the button steps the range whatever lies under it,
/// and with the list open the button and the list are above the dots.
pub(crate) fn press_spot(
    event: &IcedEvent,
    spot: Spot,
    open: bool,
    display_takes: impl FnOnce() -> bool,
) -> Spot {
    let press = matches!(event, IcedEvent::Mouse(mouse::Event::ButtonPressed(_)));
    match spot {
        Spot::Control if press && !open && display_takes() => Spot::Outside,
        _ => spot,
    }
}

/// What the layer publishes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// A left press on the closed menu's button.
    Open,
    /// A press outside the menu, Escape, or the window losing focus.
    Dismiss,
    /// A row was clicked, released on after a press on the button, or chosen with Enter.
    Choose(DisplayRange),
    /// Whole wheel notches over the closed button, up positive ([`wheel_step`] each, at most one
    /// per row).
    Step(i32),
}

/// Whether the drop-down is open, and a count of its openings (so the layer knows a menu it
/// already closed from a new one).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RangeMenu {
    open: bool,
    serial: u64,
}

impl RangeMenu {
    /// Whether it is open.
    #[must_use]
    pub fn is_open(self) -> bool {
        self.open
    }

    /// Openings so far.
    #[must_use]
    pub fn serial(self) -> u64 {
        self.serial
    }

    /// Opens it (a new opening unless already open).
    pub fn open(&mut self) {
        if !self.open {
            self.serial += 1;
            self.open = true;
        }
    }

    /// Closes it.
    pub fn close(&mut self) {
        self.open = false;
    }

    /// Whether the open menu takes the pointer at `p` in a `size` window: anywhere in it (rule 3;
    /// With the drop-down open the display shows no hover on a dot), so the layers
    /// beneath get no hover.
    #[must_use]
    pub fn takes_cursor(self, size: Size, p: Point) -> bool {
        self.open && covers(Rectangle::with_size(size), p)
    }
}

/// The keyboard highlight's next row (rule 4): from none Down goes to the first row and Up to the
/// last; from a row one row on, wrapping at the ends.
// INFERRED: the wrap at the ends is not measured (Down, Down, Enter from none is). The
// Win32 popup-menu reading; keyboard navigation is UNVERIFIED and nothing says
// anything about wrapping.
fn key_step(from: Option<usize>, down: bool) -> usize {
    match (from, down) {
        (None, true) => 0,
        (None, false) => ROWS - 1,
        (Some(row), true) => (row + 1) % ROWS,
        (Some(row), false) => (row + ROWS - 1) % ROWS,
    }
}

/// `range` stepped one wheel notch over the closed button (rule 5): `up` to the next smaller
/// range, down to the next larger, stopping at 3 and 30 dB.
// One notch up 12 → 6 dB, one notch down 6 → 12 dB. The stops at
// the ends are INFERRED (not shot).
#[must_use]
pub fn wheel_step(range: DisplayRange, up: bool) -> DisplayRange {
    let all = DisplayRange::ALL;
    let at = all.iter().position(|&r| r == range).unwrap_or(0);
    let to = if up {
        at.saturating_sub(1)
    } else {
        (at + 1).min(all.len() - 1)
    };
    all[to]
}

/// What a press at `p` in a `size` window on `regions` over `eq` is on: the display's own hit
/// test at the chosen range, as `Message::Interaction` uses it, in the view the display shows
/// (`EqState::view`: a zoomed view's dots are where they are drawn).
pub(crate) fn hit(eq: &EqState, size: Size, regions: &'static Regions, p: Point) -> Target {
    let layout = GraphLayout::new(size, regions, eq.snapshot.display_range, eq.view);
    let at = geometry::Point::new(f64::from(p.x), f64::from(p.y));
    interaction::hit::hit(eq, &layout, at)
}

/// Whether a press at `p` in a `size` window on `regions` over `eq` lands on a dot ([`hit`]).
fn on_dot(eq: &EqState, size: Size, regions: &'static Regions, p: Point) -> bool {
    matches!(hit(eq, size, regions, p), Target::Node(_))
}

/// Whether a press at `p` in a `size` window on `regions` over `eq` belongs to the display
/// beneath the closed button: a dot ([`hit`]) or the range handle's grab (the handle wins
/// over the button), by the Graph's own check ([`interaction::pointed`]).
fn display_takes(eq: &EqState, size: Size, regions: &'static Regions, p: Point) -> bool {
    let layout = GraphLayout::new(size, regions, eq.snapshot.display_range, eq.view);
    let at = geometry::Point::new(f64::from(p.x), f64::from(p.y));
    on_dot(eq, size, regions, p) || interaction::pointed(eq, &layout, at).is_some()
}

/// Where a press that closed a menu lands, for the [`Shield`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Landing {
    /// On the parameter box of this band, shown at full strength (over a dot too).
    Box(BandId),
    /// On a dot the box does not cover.
    Dot,
    /// Anywhere else beneath the shield.
    Display,
}

/// Where a press at `p` in a `size` window on `regions` lands over `eq` with the parameter box
/// `shown` (the box layer's model): the box first, which is stacked over the display and takes a
/// press on it ([`param_display::box_at`], the box's own place and full-strength rule), then a
/// dot ([`on_dot`]), then the display.
pub(crate) fn landing(
    eq: &EqState,
    shown: Option<&param_display::Model>,
    size: Size,
    regions: &'static Regions,
    p: Point,
) -> Landing {
    match param_display::box_at(shown, size, p) {
        Some(band) => Landing::Box(band),
        None if on_dot(eq, size, regions, p) => Landing::Dot,
        None => Landing::Display,
    }
}

/// What the layer shows.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Model {
    menu: RangeMenu,
    range: DisplayRange,
    regions: &'static Regions,
}

/// The range layer: always in the tree; closed, it takes only presses and the wheel on the button
/// (a press on a dot there is the dot's, [`press_spot`]).
pub struct RangeLayer<'a> {
    model: Model,
    /// The bands, for a press on a dot over the closed button ([`press_spot`]).
    eq: &'a EqState,
    /// Set for each press: whether it closed the menu and goes on ([`Shield`]).
    passed: Rc<Cell<bool>>,
}

/// A read-only look at a menu layer's per-press cell: whether the press the layer saw last
/// closed its menu and goes on beneath ([`RangeLayer`], `menus::context`'s layer). The layer
/// writes it on every press it sees; its shield spends it, a layer between them (the parameter
/// box over the band controls) only reads it — for a press that reaches it, the layer
/// above has already written that press's value (iced's `Stack` hands events down from the top).
#[derive(Debug, Clone)]
pub struct Passed(Rc<Cell<bool>>);

impl Passed {
    /// A look at `cell`.
    #[must_use]
    pub fn new(cell: &Rc<Cell<bool>>) -> Self {
        Self(Rc::clone(cell))
    }

    /// Whether the last press the layer saw closed its menu and goes on (never spent here).
    #[must_use]
    pub fn get(&self) -> bool {
        self.0.get()
    }
}

/// The layer for `menu` over `eq` on `regions` (its chosen range, checked; its bands, for the
/// shield), filling the window, its [`Shield`], for the stack just above the display, which
/// also reads the parameter box `shown` (`SauceApp::param_display`), and a [`Passed`] look at the
/// cell the shield reads, for a box between them. All are built together: the shield learns from
/// the layer, press by press, whether the press closed the menu.
#[must_use]
pub fn view<'a>(
    menu: RangeMenu,
    eq: &'a EqState,
    regions: &'static Regions,
    shown: Option<param_display::Model>,
) -> (Element<'a, Message>, Element<'a, Message>, Passed) {
    let passed = Rc::new(Cell::new(false));
    let look = Passed::new(&passed);
    let range = eq.snapshot.display_range;
    let layer = RangeLayer {
        model: Model {
            menu,
            range,
            regions,
        },
        eq,
        passed: Rc::clone(&passed),
    };
    (
        Element::new(layer),
        Element::new(Shield::new(eq, regions, shown, passed)),
        look,
    )
}

/// Widget state: the open-menu routing, the opening this layer asked for and the app has not
/// shown yet, whether the left press held started on the button (rule 1), where the menu last was
/// (rule 5), the double-click pairing, the lit row, the keyboard highlight, the buttons held from
/// presses that went past the layer, whether the event being handled is a release that goes on
/// beneath (read by `mouse_interaction`), the wheel's notches not stepped yet, the cache and what
/// it drew.
#[derive(Default)]
struct State {
    routing: Routing,
    opening: Option<u64>,
    owed_open: bool,
    last: Option<Rectangle>,
    pairing: Pairing,
    hover: Hover,
    keyed: Option<(u64, usize)>,
    held: u8,
    passing: bool,
    notches: f32,
    cache: canvas::Cache,
    /// What the cache drew: the model, the lit row, the window size and the palette it was filled
    /// in.
    drawn: RefCell<Option<Drawn>>,
}

/// What the list's cache drew ([`State::drawn`]).
type Drawn = (Model, Option<usize>, Size, &'static crate::theme::Palette);

impl State {
    /// The lit row of the menu opening `serial`: the keyboard's, else the pointer's.
    fn lit(&self, serial: u64) -> Option<usize> {
        let keyed = self.keyed.filter(|&(s, _)| s == serial);
        keyed.map(|(_, row)| row).or_else(|| self.hover.row(serial))
    }
}

/// `b`'s bit in [`State::held`] and [`ShieldState::owed`].
const fn bit(b: mouse::Button) -> u8 {
    match b {
        mouse::Button::Left => 1,
        mouse::Button::Right => 2,
        mouse::Button::Middle => 4,
        _ => 0,
    }
}

/// The notches of a wheel `delta` (a line is a notch; pixels as the display counts them).
fn notches(delta: mouse::ScrollDelta) -> f32 {
    match delta {
        mouse::ScrollDelta::Lines { y, .. } => y,
        mouse::ScrollDelta::Pixels { y, .. } => {
            y / interaction::constants::WHEEL_PX_PER_NOTCH as f32
        }
    }
}

/// A key `named` pressed with the menu of `serial` open; whether the layer takes it (rule 4;
/// other keys keep their way).
fn on_key(
    state: &mut State,
    shell: &mut Shell<'_, Message>,
    serial: u64,
    named: key::Named,
) -> bool {
    match named {
        // Escape closes it, range unchanged.
        key::Named::Escape => {
            let hid = state.routing.hide(serial);
            if hid {
                shell.publish(Message::RangeMenu(Event::Dismiss));
            }
            hid
        }
        // Down, Down, Enter from 12 dB, the pointer on the button and
        // no row lit, chose 6 dB (rows 3 / 6 / 12 / 30 dB from the top). Letters and other keys
        // with the menu open are UNVERIFIED and keep their way.
        key::Named::ArrowDown | key::Named::ArrowUp => {
            let down = named == key::Named::ArrowDown;
            state.keyed = Some((serial, key_step(state.lit(serial), down)));
            true
        }
        key::Named::Enter => {
            if let Some(row) = state.lit(serial)
                && state.routing.hide(serial)
            {
                let range = DisplayRange::ALL[row];
                shell.publish(Message::RangeMenu(Event::Choose(range)));
            }
            true
        }
        _ => false,
    }
}

impl RangeLayer<'_> {
    /// A mouse `event` with the pointer `at` on `spot`, the menu of `serial` as far as the layer
    /// knows, `open` if the routing has not closed it, `next` the serial an opening would get.
    fn on_mouse(
        &self,
        state: &mut State,
        shell: &mut Shell<'_, Message>,
        event: &mouse::Event,
        (at, spot): (Option<Point>, Spot),
        (serial, open, next): (Option<u64>, Option<u64>, u64),
    ) {
        let (routing, pairing) = (&mut state.routing, &mut state.pairing);
        let (out, mut capture) = route_paired(routing, pairing, event, at, serial, spot);
        let mut passed = false;
        match out {
            Some(RowEvent::Choose(row)) => {
                let range = DisplayRange::ALL[row];
                shell.publish(Message::RangeMenu(Event::Choose(range)));
            }
            // The press outside that closed it goes on.
            Some(RowEvent::Dismiss) => {
                passed = !capture;
                shell.publish(Message::RangeMenu(Event::Dismiss));
            }
            None => {}
        }
        match *event {
            mouse::Event::ButtonPressed(b) => {
                self.passed.set(passed);
                if b == mouse::Button::Left {
                    state.owed_open = false;
                    match open {
                        // Open after a second press on the button
                        // (it stays open here; a close-and-reopen is UNVERIFIED). Its release
                        // chooses as the opening press's does.
                        Some(_) if spot == Spot::Control => state.owed_open = true,
                        // It opens on the press, open while held.
                        None if spot == Spot::Control && !capture => {
                            state.opening = Some(next);
                            state.owed_open = true;
                            shell.publish(Message::RangeMenu(Event::Open));
                            capture = true;
                        }
                        _ => {}
                    }
                }
                // A press that went past the layer holds its button down there (rule 5).
                state.held = match capture {
                    true => state.held & !bit(b),
                    false => state.held | bit(b),
                };
            }
            mouse::Event::ButtonReleased(b) => {
                state.held &= !bit(b);
                if b == mouse::Button::Left && std::mem::take(&mut state.owed_open) {
                    capture = true;
                    // Released on "30 dB" → 30 dB; a 40 px
                    // drag down from the button, released at y 94 on "6 dB" → 6 dB. Released on
                    // the button it stays open, and off the rows too (INFERRED).
                    if let (Some(s), Spot::Row(row)) = (open, spot)
                        && state.routing.hide(s)
                    {
                        let range = DisplayRange::ALL[row];
                        shell.publish(Message::RangeMenu(Event::Choose(range)));
                    }
                }
            }
            mouse::Event::WheelScrolled { delta } => {
                // A notch over B2's dot with the drop-down open left
                // Q 1.000. Closed, a notch over the button steps the range
                // without opening the menu; nothing beneath takes it. While a press that went past
                // the layer is held (a dot drag) the wheel stays its holder's. With a
                // shape / slope menu open (its layer, above this one, takes the wheel over its own
                // box only) the wheel over the closed button still steps the range: UNVERIFIED.
                if open.is_some() {
                    capture = true;
                } else if spot == Spot::Control && state.held == 0 {
                    capture = true;
                    state.notches += notches(delta);
                    let whole = state.notches.trunc();
                    state.notches -= whole;
                    // Whole notches only (a line delta is one), the rest kept for the next event.
                    let whole = whole as i32;
                    if whole != 0 {
                        shell.publish(Message::RangeMenu(Event::Step(whole)));
                    }
                } else {
                    state.notches = 0.0;
                }
            }
            // No hover feedback beneath the open drop-down.
            mouse::Event::CursorMoved { .. } => capture |= open.is_some(),
            // A right or middle press ends at the window's edge, as on the display.
            mouse::Event::CursorLeft => state.held &= bit(mouse::Button::Left),
            mouse::Event::CursorEntered => {}
        }
        // A release the layer does not take (a button held from before the menu opened) goes on
        // with the cursor (`mouse_interaction`), so the display ends that press: with no cursor
        // it would keep counting the button as held, and show no hover once the menu closes
        // The app keeps the hover off while the menu is open.
        state.passing = matches!(event, mouse::Event::ButtonReleased(_)) && !capture;
        if capture {
            shell.capture_event();
        }
    }
}

impl Widget<Message, Theme, Renderer> for RangeLayer<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            routing: Routing::light(),
            ..State::default()
        })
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
        // For this event only: a release that goes on sets it again (`on_mouse`), and the
        // `RedrawRequested` the shell sends before each draw clears it.
        state.passing = false;
        let size = match event {
            IcedEvent::Window(window::Event::Resized(size)) => *size,
            _ => layout.bounds().size(),
        };
        let menu = self.model.menu;
        // The menu as far as this layer knows: the one it asked for in this batch (after closing
        // the app's in the same batch), or the app's.
        let next = menu.serial() + 1;
        let asked = state.opening.filter(|&s| s == next);
        let serial = asked.or(menu.is_open().then_some(menu.serial()));
        let place = Place::new(size, self.model.regions);
        if serial.is_some() {
            state.last = Some(place.outer);
        }
        let open = serial.filter(|&s| state.routing.is_open(s));
        let at = cursor.position_in(layout.bounds());
        let spot = at.map_or(Spot::Outside, |p| {
            spot_in(place, state.last, serial.is_some(), p)
        });
        let spot = press_spot(event, spot, serial.is_some(), || {
            at.is_some_and(|p| display_takes(self.eq, size, self.model.regions, p))
        });
        // The row under the pointer is highlighted (VERIFIED); off
        // the rows, or with the pointer gone, none is (INFERRED).
        let under = match (open, spot) {
            (Some(s), Spot::Row(i)) => Some((s, i)),
            _ => None,
        };
        let lit = open.and_then(|s| state.lit(s));
        let mut redraw = state.hover.update(event, under);
        // Rule 4: the pointer moving onto a row takes the highlight over.
        if matches!(event, IcedEvent::Mouse(mouse::Event::CursorMoved { .. })) && under.is_some() {
            state.keyed = None;
        }
        match event {
            IcedEvent::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(named),
                ..
            }) => {
                if let Some(s) = open
                    && on_key(state, shell, s, *named)
                {
                    shell.capture_event();
                }
            }
            // A click outside the plug-in (Ardour's toolbar) closes
            // the popup, range unchanged; here the window losing the keyboard focus.
            IcedEvent::Window(window::Event::Unfocused) => {
                if let Some(s) = open
                    && state.routing.hide(s)
                {
                    shell.publish(Message::RangeMenu(Event::Dismiss));
                }
            }
            IcedEvent::Mouse(event) => {
                self.on_mouse(state, shell, event, (at, spot), (serial, open, next));
            }
            _ => {}
        }
        // A key or a move that changed the lit row asks for a frame (a redraw draws its own).
        let pointer = matches!(event, IcedEvent::Mouse(_) | IcedEvent::Keyboard(_));
        redraw |= pointer && open.is_some_and(|s| state.lit(s) != lit);
        if redraw {
            shell.request_redraw();
        }
    }

    /// `Idle` anywhere while the menu is open (rule 3), so the layers beneath lose the cursor
    /// ([`RangeMenu::takes_cursor`]); `None` when closed, once the routing closed it (a press
    /// outside that goes on finds the cursor beneath), and for a release that goes on.
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        let menu = self.model.menu;
        let open = menu.is_open() && state.routing.is_open(menu.serial()) && !state.passing;
        let at = cursor.position_in(layout.bounds());
        if open && at.is_some_and(|p| menu.takes_cursor(layout.bounds().size(), p)) {
            mouse::Interaction::Idle
        } else {
            mouse::Interaction::None
        }
    }

    /// The open menu with the row `update` last lit (the keyboard's, else the pointer's).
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
        let m = self.model;
        if !m.menu.is_open() {
            return;
        }
        let bounds = layout.bounds();
        let size = bounds.size();
        let place = Place::new(size, m.regions);
        let state = tree.state.downcast_ref::<State>();
        let hovered = state.lit(m.menu.serial());
        let key = (m, hovered, size, crate::theme::palette());
        if *state.drawn.borrow() != Some(key) {
            state.cache.clear();
            *state.drawn.borrow_mut() = Some(key);
        }
        let geometry = state.cache.draw(renderer, size, |f| {
            let rows = items(m.range);
            if place.in_form() {
                // The list first, then the button over its top rows (its
                // pressed look).
                let shown = ListState {
                    lit: hovered,
                    ..ListState::default()
                };
                list::draw_list(f, place.form, place.outer, &rows, shown);
                draw_open_button(f, place.button, size, m.regions, m.range);
            } else {
                draw_open_button(f, place.button, size, m.regions, m.range);
                light::draw_box_on(f, place.form, place.outer, &rows, hovered);
            }
        });
        renderer.with_translation(iced::Vector::new(bounds.x, bounds.y), |renderer| {
            renderer.draw_geometry(geometry);
        });
    }
}

/// The light menus' shield (the drop-down's rule 2, the right-click menus' rule 5): a layer just
/// above the display and the parameter box, below the panel and the bars, so a press that closed
/// the menu reaches it only where neither of them took it. It lets that press through to the
/// display on a dot the box shown at full strength does not cover ([`landing`]), and a left press
/// on a target of [`DELIVERED`] too, for every light menu: the display then has that press, its
/// moves and its release by its own path, as with no menu open. It takes any other such press,
/// and its release.
// A press on B2's dot with the drop-down open closes it and selects
// B2; a press on the empty display at (400, 300) closes it, no band is created there (the
// display's own click creates none 24 px below the flat curve, `hit::in_clear`), and the x-axis
// readout of x 400 shows at once (the press's point goes to the display as a move first, the
// hover, as with no menu the pointer's moves to it would).
// VERIFIED (by pointer traces, each shot against its no-menu control):
// with the `?` menu or the range list open, a press on the empty display or on the overall curve
// closes the menu and does in that same press exactly what it does with no menu — a held click
// deselects (on the empty display and on the curve) or creates unselected, a Ctrl+click
// creates the only selection, a curve drag creates and drags, a lasso draws and selects, a
// double click creates.
// INFERRED: a press in an unselected band's coloured area off its dot,
// with nothing selected and `?` open: closed, nothing selected, nothing created, = the no-menu
// control. A band's area stays the shield's: it only closes the menu, which is that outcome
// (SauceEQ's own area press selects, which the no-menu control contradicts).
// INFERRED: a double click on the frequency scale in
// a ×2 view with `?` open (the full view in 2 traces of 10, ×2 kept in 8, not decided): the scale stays the
// shield's, so the press only closes the menu and the view is kept. The meter readout, a control
// and the box (unmeasured) stay the shield's; so does a middle press (only left presses are
// measured).
// VERIFIED (by pointer traces, each shot against its no-menu control): with the
// window-size (Resize) list, a band's
// menu or the background menu open, a held press on the empty display closes the menu and acts as
// with no menu — B1 deselected under each of the three, a drag lassos and
// selects (the size list, the background menu). So every light menu delivers the same set.
// UNVERIFIED for these three openers (the same rule, measured for `?` / the range
// list): a double click and a creating click there, and a press on the overall curve.
pub struct Shield<'a> {
    eq: &'a EqState,
    /// The app's layout: the display's hit test beneath the shield reads it.
    regions: &'static Regions,
    /// The parameter box as the box layer shows it.
    shown: Option<param_display::Model>,
    /// Written by the [`RangeLayer`] for each press before the shield sees it.
    passed: Rc<Cell<bool>>,
}

/// The display targets on which a left press that closed a light menu goes on to the display
/// ([`Shield`]): the empty display and the overall curve (traced for `?`, the range
/// list, the window-size list, the band menus and the background menu).
pub const DELIVERED: &[Target] = &[Target::Background, Target::CompositeCurve];

thread_local! {
    /// Whether the press being dispatched closed a light menu and goes on to the display
    /// ([`take_closing_press`]).
    static CLOSING: Cell<bool> = const { Cell::new(false) };
}

/// Whether the press being dispatched closed a light menu and a shield let it through to the
/// display, taken: the display starts a new double-click pair with it (`graph`'s
/// `ButtonPressed`), as the press that opened the menu, which the display never saw, came between
/// it and any press before.
///
/// The bit lives for one press: a shield sets it only for a press it lets through, the display is
/// the next layer down that takes such a press (a parameter box between them lies off it,
/// [`landing`]), and the display takes the bit at every press it sees; one window's dispatch never
/// interleaves with another's on a thread.
#[must_use]
pub fn take_closing_press() -> bool {
    CLOSING.with(Cell::take)
}

/// Arms the display's fresh pair for a press a layer above took whole (the delete confirm's
/// presses, `bar::confirm`): the display's next press starts a new double-click pair, so it never
/// pairs with a press made before the taken one. Unlike a shield's bit for the press it lets
/// through, this one waits for the display's next press, which takes it ([`take_closing_press`]);
/// a press taken by another layer in between is no reason to pair either.
pub(crate) fn arm_fresh_pair() {
    CLOSING.with(|c| c.set(true));
}

impl<'a> Shield<'a> {
    /// A shield over `eq` on `regions` and the parameter box `shown` that takes each press whose
    /// `passed` its layer set (the right-click menus' layer has one of its own,
    /// this widget) unless it lets it through: on a dot, or a left press on a target in
    /// [`DELIVERED`].
    pub(super) fn new(
        eq: &'a EqState,
        regions: &'static Regions,
        shown: Option<param_display::Model>,
        passed: Rc<Cell<bool>>,
    ) -> Self {
        Self {
            eq,
            regions,
            shown,
            passed,
        }
    }
}

/// The shield's state: the buttons whose release it owes.
#[derive(Debug, Default)]
struct ShieldState {
    owed: u8,
}

impl Widget<Message, Theme, Renderer> for Shield<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<ShieldState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(ShieldState::default())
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
        let state = tree.state.downcast_mut::<ShieldState>();
        let bounds = layout.bounds();
        match event {
            IcedEvent::Mouse(mouse::Event::ButtonPressed(b)) => {
                state.owed &= !bit(*b);
                let passed = self.passed.replace(false);
                let Some(p) = cursor.position_in(bounds).filter(|_| passed) else {
                    return;
                };
                let size = bounds.size();
                let message = match landing(self.eq, self.shown.as_ref(), size, self.regions, p) {
                    // The display takes it, a new pair
                    // ([`take_closing_press`]).
                    Landing::Dot => {
                        CLOSING.with(|c| c.set(true));
                        return;
                    }
                    // INFERRED: the hover the closing press leaves on the box is
                    // unmeasured. The box's own: its band stays hovered, as a move on
                    // the box gives (`param_display::input`), not the display's hover beneath it.
                    Landing::Box(band) => Message::ParamDisplay(param_display::Event::Over(band)),
                    // The press point goes to the display as a move first (the x-axis
                    // readout shows at once), with no modifiers (a move with no left press held
                    // reads none, `graph::interaction::handle`) and no time (only a held dot press
                    // reads it). A left press on a delivered target then goes on to the
                    // display (published after this move in the same dispatch: the display is
                    // below); any other is taken here.
                    Landing::Display => {
                        let event = InputEvent::Move {
                            pos: geometry::Point::new(f64::from(p.x), f64::from(p.y)),
                            mods: Modifiers::default(),
                            t_ms: 0,
                        };
                        let hover = Message::Interaction { event, size };
                        let left = *b == mouse::Button::Left;
                        let target = hit(self.eq, size, self.regions, p);
                        if left && DELIVERED.contains(&target) {
                            CLOSING.with(|c| c.set(true));
                            shell.publish(hover);
                            return;
                        }
                        hover
                    }
                };
                state.owed |= bit(*b);
                shell.capture_event();
                shell.publish(message);
            }
            IcedEvent::Mouse(mouse::Event::ButtonReleased(b)) if state.owed & bit(*b) != 0 => {
                state.owed &= !bit(*b);
                shell.capture_event();
            }
            _ => {}
        }
    }

    /// Nothing: the shield only routes.
    fn draw(
        &self,
        _tree: &Tree,
        _renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
    }
}

/// The range button `b` pressed, while its list is open, in a `size` window on `regions` at
/// `range`: the graph's own drawing ([`scales::range_button`]) in its pressed look,
/// drawn by the list's layer over the list's top rows — canvas 4 draws no button while the list
/// is open — its value the graph's text in the same place as closed.
fn draw_open_button(
    f: &mut Frame,
    b: Rectangle,
    size: Size,
    regions: &'static Regions,
    range: DisplayRange,
) {
    let layout = GraphLayout::new(size, regions, range, FreqView::full());
    let text = scales::range_text(&layout);
    scales::range_button(f, b, scales::RangeButtonLook::Pressed, &text);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const REF: Size = Size::new(1187.0, 712.0);

    // Man:eqdisplay "3 dB, 6 dB, 12 dB or 30 dB"; LM §2: top →
    // bottom 3, 6, 12, 30 dB, the check on the current range only.
    #[test]
    fn rows_and_check() {
        let labels: Vec<String> = items(DisplayRange::Db12)
            .iter()
            .filter_map(|i| i.label().map(str::to_owned))
            .collect();
        assert_eq!(labels, ["3 dB", "6 dB", "12 dB", "30 dB"]);
        for &current in DisplayRange::ALL {
            let checked: Vec<bool> = items(current)
                .iter()
                .map(|i| matches!(i, MenuItem::Action { checked: true, .. }))
                .collect();
            let want: Vec<bool> = DisplayRange::ALL.iter().map(|&r| r == current).collect();
            assert_eq!(checked, want, "{current:?}");
        }
    }

    // With the drop-down open no hover on B2's dot: open, it takes the
    // pointer anywhere in the window (it took it over the menu only before).
    #[test]
    fn open_counts_openings_and_takes_the_cursor_anywhere() {
        let mut m = RangeMenu::default();
        assert!(!m.takes_cursor(REF, Point::new(1125.0, 94.0)));
        m.open();
        m.open();
        assert_eq!((m.is_open(), m.serial()), (true, 1));
        assert!(m.takes_cursor(REF, Point::new(1125.0, 94.0)));
        assert!(m.takes_cursor(REF, Point::new(1097.0, 137.0)), "padding");
        assert!(m.takes_cursor(REF, Point::new(1119.0, 54.0)), "button");
        assert!(m.takes_cursor(REF, Point::new(400.0, 300.0)), "display");
        assert!(
            !m.takes_cursor(REF, Point::new(1187.0, 300.0)),
            "off window"
        );
        m.close();
        assert!(!m.takes_cursor(REF, Point::new(400.0, 300.0)), "closed");
        m.open();
        assert_eq!(m.serial(), 2);
    }

    // Down, Down from no lit row lands on "6 dB", the second row: from none
    // Down → row 0, Up → row 3; the ends wrap (INFERRED, the spec's Win32 reading).
    #[test]
    fn key_steps() {
        assert_eq!(key_step(key_step(None, true).into(), true), 1, "Down twice");
        assert_eq!(key_step(None, false), 3);
        assert_eq!(key_step(Some(3), true), 0, "wraps down");
        assert_eq!(key_step(Some(0), false), 3, "wraps up");
        assert_eq!(key_step(Some(2), false), 1);
    }

    // One notch up 12 → 6 dB, one notch down 6 → 12 dB; the stops at 3 and
    // 30 dB INFERRED.
    #[test]
    fn wheel_steps() {
        use DisplayRange::*;
        assert_eq!(wheel_step(Db12, true), Db6, "wheel up");
        assert_eq!(wheel_step(Db6, false), Db12, "wheel down");
        assert_eq!(wheel_step(Db3, true), Db3);
        assert_eq!(wheel_step(Db30, false), Db30);
        assert_eq!(wheel_step(Db12, false), Db30);
        assert_eq!(wheel_step(Db6, true), Db3);
    }
}
