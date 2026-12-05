//! The analyzer drawer's choice lists (#12): a press on a setting's value (Range, Resolution,
//! Speed, Tilt; `hoverpanel::controls`, which acts on the press) opens that setting's list of
//! values, the current one checked, hanging 2 px under the value (the drawer's design: left at
//! the drawer's x + 100, 132 wide, 21 px rows in the list form). Modelled on the display range's
//! drop-down ([`super::range`]), whose pieces it calls ([`Shield`], [`covers`]); its own layer sits
//! in `SauceApp::view`'s stack just above the drawers.
//!
//! **Rules.**
//! 1. A press and release on one row chooses it: the setting takes that value as one undo state
//!    (`app::analyzer_panel`), the list closes, the drawer stays open. A press on a row whose
//!    release lands elsewhere chooses nothing and the list stays open. The press that opened the
//!    list, dragged and released on a row, chooses that row the same way, as the range
//!    drop-down's (`super::range` rule 1); released on the value or off the rows it
//!    chooses nothing and the list stays open (a plain click on the value only opens it).
//! 2. A press outside the list closes it **and goes on**: on the drawer to the control under it
//!    (another value opens its own list), on the bars or the band controls to them, on the plot
//!    by the range drop-down's rule — the [`Shield`] beneath lets a press on a dot or a left press
//!    on the empty display or the overall curve through to the display, which pairs it afresh
//!    ([`super::range::take_closing_press`]), and takes any other. A second click on the drawer's
//!    trigger and a click on the other panel's trigger are such presses: the list closes with its
//!    drawer, and it is drawn and live only while its drawer is ([`AnalyzerList::shown`]).
//! 3. A re-press on the list's own value closes it and does nothing else (captured with its
//!    release). INFERRED: the design does not say.
//! 4. While it is open the keys Up / Down / Home / End / Enter / Escape are the list's, captured
//!    so no layer beneath (the display's key commands) sees them: Down / Up move a keyboard
//!    highlight (from none Down → the first row, Up → the last; wrapping at the ends, as the range
//!    drop-down's, INFERRED there), Home / End go to the first / last row, Enter chooses the lit
//!    row (none lit: nothing), Escape closes it. Other keys keep their way.
//! 5. While it is open no pointer move and no wheel goes beneath it, and it takes the cursor
//!    everywhere (the range drop-down's rule 3). The window losing focus closes it (as there;
//!    INFERRED for this list).
//!
//! INFERRED (not measured, not in the design): a right or middle press on a row is captured and
//! does nothing. The opening press's release goes on beneath (the press went to the drawer's
//! value, not to this layer), also when it chooses.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use iced::advanced::Renderer as _;
use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell};
use iced::keyboard::{self, key};
use iced::widget::canvas;
use iced::{Element, Event as IcedEvent, Length, Point, Rectangle, Renderer, Size, Vector};
use iced::{Theme, mouse, window};

use super::range::{Passed, Shield, covers};
use super::{Hover, Spot, bit};
use crate::app::Message;
use crate::backend::{AnalyzerRange, AnalyzerResolution, AnalyzerSettings, AnalyzerSpeed};
use crate::hoverpanel::Which;
use crate::hoverpanel::analyzer::AnalyzerLook;
use crate::hoverpanel::analyzer::rows::{
    RANGE_VALUES, RESOLUTION_VALUES, SPEED_VALUES, TILT_VALUES, tilt_row,
};
use crate::hoverpanel::controls::{Control, Setting};
use crate::hoverpanel::layer::panel_rect;
use crate::model::EqState;
use crate::param_display;
use crate::regions::Regions;
use crate::widgets::list::{self, ListState};
use crate::widgets::menu::{MenuActionId, MenuItem};

/// The list's left from its drawer's left, px (the drawer's design: "left = panel x + 100").
pub const LIST_LEFT: f32 = 100.0;
/// The list's top below its value's bottom, px (the design: "drops 2 px under its value").
pub const LIST_DROP: f32 = 2.0;
/// The list's width (`--sz-mn-choice-w` 132).
pub const LIST_WIDTH: f32 = list::MN_CHOICE_W;

const _: () = assert!(LIST_LEFT == 100.0 && LIST_DROP == 2.0 && LIST_WIDTH == 132.0);

/// Which setting's list is open, and a count of openings (so the layer knows a list it already
/// closed from a new one).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnalyzerList {
    open: Option<Setting>,
    serial: u64,
}

impl AnalyzerList {
    /// The setting whose list is open, whether or not its drawer is live.
    #[must_use]
    pub fn setting(self) -> Option<Setting> {
        self.open
    }

    /// Openings so far.
    #[must_use]
    pub fn serial(self) -> u64 {
        self.serial
    }

    /// The open list's setting while its drawer is `live` (rule 2): a list is drawn and takes
    /// input only on a live drawer.
    #[must_use]
    pub fn shown(self, live: bool) -> Option<Setting> {
        self.open.filter(|_| live)
    }

    /// Opens `setting`'s list (a new opening unless it is the one open).
    pub fn open(&mut self, setting: Setting) {
        if self.open != Some(setting) {
            self.serial += 1;
            self.open = Some(setting);
        }
    }

    /// Closes it.
    pub fn close(&mut self) {
        self.open = None;
    }
}

/// What the layer publishes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// A press outside the list or on its value, Escape, or the window losing focus.
    Dismiss,
    /// Row `row` of `setting`'s list was clicked or chosen with Enter.
    Choose(Setting, usize),
}

/// The number of rows of `setting`'s list (one per value).
#[must_use]
pub fn row_count(setting: Setting) -> usize {
    match setting {
        Setting::Range => RANGE_VALUES.len(),
        Setting::Resolution => RESOLUTION_VALUES.len(),
        Setting::Speed => SPEED_VALUES.len(),
        Setting::Tilt => TILT_VALUES.len(),
    }
}

/// Row `row`'s text in `setting`'s list (the value texts of the drawer's rows).
fn row_text(setting: Setting, row: usize) -> &'static str {
    let texts: &[&'static str] = match setting {
        Setting::Range => &RANGE_VALUES,
        Setting::Resolution => &RESOLUTION_VALUES,
        Setting::Speed => &SPEED_VALUES,
        Setting::Tilt => return TILT_VALUES.get(row).map_or("", |&(_, t)| t),
    };
    texts.get(row).copied().unwrap_or("")
}

/// The checked row of `setting`'s list in `look`: the current value's; none for a tilt off
/// Tilt's five values (a stored session's only; within 0.01 dB/oct of one it is that one,
/// [`tilt_row`]).
#[must_use]
pub fn checked(look: &AnalyzerLook, setting: Setting) -> Option<usize> {
    let at = |i: i32| usize::try_from(i).ok();
    match setting {
        Setting::Range => at(look.range.index()),
        Setting::Resolution => at(look.resolution.index()),
        Setting::Speed => at(look.speed.index()),
        Setting::Tilt => tilt_row(look.tilt_db_per_oct),
    }
}

/// `settings` with row `row` of `setting`'s list chosen (unchanged for a row it does not have).
pub fn choose(settings: &mut AnalyzerSettings, setting: Setting, row: usize) {
    let index = i32::try_from(row).unwrap_or(-1);
    match setting {
        Setting::Range => {
            if let Some(v) = AnalyzerRange::from_index(index) {
                settings.range = v;
            }
        }
        Setting::Resolution => {
            if let Some(v) = AnalyzerResolution::from_index(index) {
                settings.resolution = v;
            }
        }
        Setting::Speed => {
            if let Some(v) = AnalyzerSpeed::from_index(index) {
                settings.speed = v;
            }
        }
        Setting::Tilt => {
            if let Some(&(v, _)) = TILT_VALUES.get(row) {
                settings.tilt_db_per_oct = v;
            }
        }
    }
}

/// The rows of `setting`'s list, the check on `look`'s current value only.
#[must_use]
pub fn items(look: &AnalyzerLook, setting: Setting) -> Vec<MenuItem> {
    let on = checked(look, setting);
    (0..row_count(setting))
        .zip(0..)
        .map(|(i, id)| MenuItem::Action {
            label: row_text(setting, i).to_owned(),
            checked: on == Some(i),
            enabled: true,
            id: MenuActionId(id),
        })
        .collect()
}

/// Where `setting`'s open list is in a `size` window on `regions`: its value well and its outer
/// rect.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// The setting's value well (window coordinates).
    pub value: Rectangle,
    /// The list's outer rect.
    pub outer: Rectangle,
    rows: usize,
}

impl Place {
    /// `setting`'s list on the analyzer drawer in a `size` window on `regions`: left at the
    /// drawer's x + [`LIST_LEFT`], top [`LIST_DROP`] under the value, [`LIST_WIDTH`] wide, as
    /// high as its rows in the list form (`widgets::list::FORM`). `None` on a layout without
    /// drawer controls.
    #[must_use]
    pub fn new(setting: Setting, size: Size, regions: &Regions) -> Option<Self> {
        let value = Control::Setting(setting).rect(regions, size)?;
        let drawer = panel_rect(Which::Analyzer, regions, size);
        let rows = row_count(setting);
        let pad = 2.0 * (list::LIST_PAD + list::WELL_PAD);
        let height = pad + rows as f32 * list::LIST_ROW;
        let outer = Rectangle::new(
            Point::new(drawer.x + LIST_LEFT, value.y + value.height + LIST_DROP),
            Size::new(LIST_WIDTH, height),
        );
        Some(Self { value, outer, rows })
    }

    /// The rows' rects top to bottom (`widgets::menu::item_rects_on` in the list form).
    pub fn rows(self) -> impl Iterator<Item = Rectangle> {
        let n = self.rows;
        (0..n).scan(self.outer.y + list::FORM.pad.inset(), move |y, _| {
            let inset = list::FORM.pad.inset();
            let r = Rectangle::new(
                Point::new(self.outer.x + inset, *y),
                Size::new(self.outer.width - 2.0 * inset, list::LIST_ROW),
            );
            *y += list::LIST_ROW;
            Some(r)
        })
    }

    /// What window point `p` is on: a row, the list's pad, its own value (rule 3), or outside.
    #[must_use]
    pub fn spot(self, p: Point) -> Spot {
        if covers(self.outer, p) {
            let row = self.rows().position(|r| covers(r, p));
            return row.map_or(Spot::Frame, Spot::Row);
        }
        if covers(self.value, p) {
            Spot::Control
        } else {
            Spot::Outside
        }
    }
}

/// The keyboard highlight's next row in a list of `rows` (rule 4).
fn key_step(from: Option<usize>, named: key::Named, rows: usize) -> Option<usize> {
    let last = rows.checked_sub(1)?;
    Some(match (named, from) {
        (key::Named::Home, _) => 0,
        (key::Named::End, _) => last,
        (key::Named::ArrowDown, None) => 0,
        (key::Named::ArrowUp, None) => last,
        (key::Named::ArrowDown, Some(r)) => (r + 1) % rows,
        (key::Named::ArrowUp, Some(r)) => (r + rows - 1) % rows,
        _ => return from,
    })
}

/// What the layer shows: the open list (its setting and opening) on a live drawer, the values it
/// checks, the layout.
#[derive(Clone, Debug, PartialEq)]
struct Model {
    shown: Option<(Setting, u64)>,
    /// Openings so far ([`AnalyzerList::serial`]), shown or not.
    serial: u64,
    look: AnalyzerLook,
    regions: &'static Regions,
}

/// The analyzer lists' layer: always in the tree; with no list shown it takes nothing.
pub struct ListLayer {
    model: Model,
    /// Set for each press: whether it closed the list and goes on ([`Shield`]).
    passed: Rc<Cell<bool>>,
}

/// The layer for `list` (shown only while its drawer is `live`) over the drawer's `look` on
/// `regions`, filling the window, its [`Shield`] over `eq` and the parameter box `shown_box`,
/// for the stack among the menus' shields (the range drop-down's own, reused: it learns from this
/// layer, press by press, whether the press closed the list), and a [`Passed`] look at the cell
/// the shield reads, for a box between them (`param_display::MenuCells`).
#[must_use]
pub fn view<'a>(
    list: AnalyzerList,
    live: bool,
    look: AnalyzerLook,
    eq: &'a EqState,
    regions: &'static Regions,
    shown_box: Option<param_display::Model>,
) -> (Element<'a, Message>, Element<'a, Message>, Passed) {
    let passed = Rc::new(Cell::new(false));
    let look_passed = Passed::new(&passed);
    let shown = list.shown(live).map(|s| (s, list.serial()));
    let layer = ListLayer {
        model: Model {
            shown,
            serial: list.serial(),
            look,
            regions,
        },
        passed: Rc::clone(&passed),
    };
    (
        Element::new(layer),
        Element::new(Shield::new(eq, regions, shown_box, passed)),
        look_passed,
    )
}

/// Widget state: the opening this layer closed itself (later events of the same batch find it
/// closed), the row a left press landed on, the openings so far when the held left press went on
/// beneath (a list opened since is that press's: rule 1's drag), the buttons whose release it
/// owes, the lit row (pointer and keyboard), whether the event being handled goes on beneath
/// (read by `mouse_interaction`), the cache and what it drew.
#[derive(Default)]
struct State {
    closed: Option<u64>,
    pressed: Option<usize>,
    went_on: Option<u64>,
    owed: u8,
    hover: Hover,
    keyed: Option<(u64, usize)>,
    passing: bool,
    cache: canvas::Cache,
    drawn: RefCell<Option<Drawn>>,
}

/// What the cache drew: the model, the lit row, the window size and the palette.
type Drawn = (Model, Option<usize>, Size, &'static crate::theme::Palette);

impl State {
    /// The lit row of the list opening `serial`: the keyboard's, else the pointer's.
    fn lit(&self, serial: u64) -> Option<usize> {
        let keyed = self.keyed.filter(|&(s, _)| s == serial);
        keyed.map(|(_, row)| row).or_else(|| self.hover.row(serial))
    }

    /// Closes the opening `serial` as far as the layer knows; `true` the first time.
    fn close(&mut self, serial: u64) -> bool {
        if self.closed == Some(serial) {
            return false;
        }
        (self.closed, self.pressed) = (Some(serial), None);
        true
    }
}

fn publish(shell: &mut Shell<'_, Message>, event: Event) {
    shell.publish(Message::AnalyzerList(event));
}

impl ListLayer {
    /// A key `named` with `setting`'s list (opening `serial`) open; whether the layer takes it.
    fn on_key(
        state: &mut State,
        shell: &mut Shell<'_, Message>,
        (setting, serial): (Setting, u64),
        named: key::Named,
    ) -> bool {
        match named {
            key::Named::Escape => {
                if state.close(serial) {
                    publish(shell, Event::Dismiss);
                }
                true
            }
            key::Named::ArrowDown | key::Named::ArrowUp | key::Named::Home | key::Named::End => {
                let to = key_step(state.lit(serial), named, row_count(setting));
                state.keyed = to.map(|row| (serial, row));
                true
            }
            key::Named::Enter => {
                if let Some(row) = state.lit(serial)
                    && state.close(serial)
                {
                    publish(shell, Event::Choose(setting, row));
                }
                true
            }
            _ => false,
        }
    }

    /// A mouse `event` on `spot` with `setting`'s list (opening `serial`) open (`None`: closed,
    /// or closed by this layer in this batch). Whether the layer captures it.
    fn on_mouse(
        &self,
        state: &mut State,
        shell: &mut Shell<'_, Message>,
        event: &mouse::Event,
        spot: Spot,
        open: Option<(Setting, u64)>,
    ) -> bool {
        match *event {
            mouse::Event::ButtonPressed(b) => {
                // A new press means an owed release was lost.
                state.owed &= !bit(b);
                let mut passed = false;
                let capture = match open {
                    None => false,
                    Some((_, serial)) => match spot {
                        // Rule 2: closed, and the press goes on (the shield reads `passed`).
                        Spot::Outside => {
                            state.close(serial);
                            publish(shell, Event::Dismiss);
                            passed = true;
                            false
                        }
                        // Rule 3: closed, nothing else.
                        Spot::Control => {
                            state.close(serial);
                            publish(shell, Event::Dismiss);
                            true
                        }
                        Spot::Row(row) => {
                            if b == mouse::Button::Left {
                                state.pressed = Some(row);
                            }
                            true
                        }
                        Spot::Frame => {
                            if b == mouse::Button::Left {
                                state.pressed = None;
                            }
                            true
                        }
                    },
                };
                self.passed.set(passed);
                if capture {
                    state.owed |= bit(b);
                }
                if b == mouse::Button::Left {
                    state.went_on = (!capture).then_some(self.model.serial);
                }
                capture
            }
            mouse::Event::ButtonReleased(b) => {
                let owed = state.owed & bit(b) != 0;
                state.owed &= !bit(b);
                let (pressed, went_on) = match b {
                    mouse::Button::Left => (state.pressed.take(), state.went_on.take()),
                    _ => (None, None),
                };
                // Rule 1: a press and release on one row chooses it; so does the release on a
                // row of the press that opened the list (an opening since that press went on).
                let opened_by_it = |serial| went_on.is_some_and(|before| serial > before);
                let chosen = match (open, spot) {
                    (Some((setting, serial)), Spot::Row(at))
                        if pressed == Some(at) || opened_by_it(serial) =>
                    {
                        Some((setting, serial, at))
                    }
                    _ => None,
                };
                if let Some((setting, serial, row)) = chosen
                    && state.close(serial)
                {
                    publish(shell, Event::Choose(setting, row));
                }
                owed
            }
            mouse::Event::CursorLeft => {
                state.pressed = None;
                false
            }
            // Rule 5.
            mouse::Event::CursorMoved { .. } | mouse::Event::WheelScrolled { .. } => open.is_some(),
            mouse::Event::CursorEntered => false,
        }
    }
}

impl Widget<Message, Theme, Renderer> for ListLayer {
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
        state.passing = false;
        let size = match event {
            IcedEvent::Window(window::Event::Resized(size)) => *size,
            _ => layout.bounds().size(),
        };
        let shown = self.model.shown;
        let open = shown.filter(|&(_, serial)| state.closed != Some(serial));
        let place = open.and_then(|(s, _)| Place::new(s, size, self.model.regions));
        let open = open.filter(|_| place.is_some());
        let at = cursor.position_in(layout.bounds());
        let spot = match (place, at) {
            (Some(place), Some(p)) => place.spot(p),
            _ => Spot::Outside,
        };
        let under = match (open, spot) {
            (Some((_, serial)), Spot::Row(row)) => Some((serial, row)),
            _ => None,
        };
        let lit = open.and_then(|(_, serial)| state.lit(serial));
        let mut redraw = state.hover.update(event, under);
        if matches!(event, IcedEvent::Mouse(mouse::Event::CursorMoved { .. })) && under.is_some() {
            state.keyed = None;
        }
        match event {
            IcedEvent::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(named),
                ..
            }) => {
                if let Some(open) = open
                    && Self::on_key(state, shell, open, *named)
                {
                    shell.capture_event();
                }
            }
            IcedEvent::Window(window::Event::Unfocused) => {
                if let Some((_, serial)) = open
                    && state.close(serial)
                {
                    publish(shell, Event::Dismiss);
                }
            }
            IcedEvent::Mouse(m) => {
                let capture = self.on_mouse(state, shell, m, spot, open);
                // A press or release that goes on finds the cursor beneath.
                state.passing = !capture;
                if capture {
                    shell.capture_event();
                }
            }
            _ => {}
        }
        let pointer = matches!(event, IcedEvent::Mouse(_) | IcedEvent::Keyboard(_));
        let now = open.and_then(|(_, serial)| state.lit(serial));
        redraw |= pointer && open.is_some() && now != lit;
        if redraw {
            shell.request_redraw();
        }
    }

    /// `Idle` anywhere while a list is open (rule 5), so the layers beneath lose the cursor;
    /// `None` with none open, once this layer closed it, and for an event that goes on.
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        let open = self
            .model
            .shown
            .is_some_and(|(_, serial)| state.closed != Some(serial));
        if open && !state.passing && cursor.position_in(layout.bounds()).is_some() {
            mouse::Interaction::Idle
        } else {
            mouse::Interaction::None
        }
    }

    /// The open list, its current value checked, the lit row marked.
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
        let Some((setting, serial)) = self.model.shown else {
            return;
        };
        let bounds = layout.bounds();
        let size = bounds.size();
        let Some(place) = Place::new(setting, size, self.model.regions) else {
            return;
        };
        let state = tree.state.downcast_ref::<State>();
        let lit = state.lit(serial);
        let key = (self.model.clone(), lit, size, crate::theme::palette());
        if state.drawn.borrow().as_ref() != Some(&key) {
            state.cache.clear();
            *state.drawn.borrow_mut() = Some(key);
        }
        let geometry = state.cache.draw(renderer, size, |f| {
            let rows = items(&self.model.look, setting);
            let shown = ListState {
                lit,
                ..ListState::default()
            };
            list::draw_list(f, list::FORM, place.outer, &rows, shown);
        });
        renderer.with_translation(Vector::new(bounds.x, bounds.y), |renderer| {
            renderer.draw_geometry(geometry);
        });
    }
}

/// The rows' rects of `place` as `widgets::menu` lays the list form out (for the tests: the
/// layer's own row walk must agree with it).
#[cfg(test)]
pub(crate) fn menu_rows(place: Place, setting: Setting) -> Vec<Rectangle> {
    let look = AnalyzerLook::default();
    let items = items(&look, setting);
    crate::widgets::menu::item_rects_on(list::FORM, place.outer, &items).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenes::REFERENCE_SIZE;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
        Rectangle::new(Point::new(x, y), Size::new(w, h))
    }

    // The design's list place: 2 px under the value, left = drawer x + 100, 132 wide, 21 px rows
    // from the block's 6 px pad (812 … 944 at the reference width 1187: drawer x 712).
    #[test]
    fn list_place_under_each_value() {
        let regions = &Regions::PRODUCT;
        let drawer = panel_rect(Which::Analyzer, regions, REFERENCE_SIZE);
        assert_eq!(drawer.x, 712.0, "the drawer at the reference width");
        for (setting, top, rows) in [
            (Setting::Range, 42.0, 3),
            (Setting::Resolution, 72.0, 4),
            (Setting::Speed, 102.0, 5),
            (Setting::Tilt, 132.0, 5),
        ] {
            let place = Place::new(setting, REFERENCE_SIZE, regions).expect("product");
            let y = drawer.y + top + 26.0 + 2.0;
            let h = 12.0 + 21.0 * rows as f32;
            assert_eq!(place.outer, rect(812.0, y, 132.0, h), "{setting:?}");
            let walked: Vec<Rectangle> = place.rows().collect();
            assert_eq!(walked, menu_rows(place, setting), "{setting:?} rows");
            assert_eq!(walked[0], rect(818.0, y + 6.0, 120.0, 21.0));
        }
    }

    // Rule 4's keys: Home / End to the ends, Down / Up from none to the first / last, wrapping.
    #[test]
    fn list_key_steps() {
        use key::Named::{ArrowDown, ArrowUp, End, Home};
        assert_eq!(key_step(None, ArrowDown, 3), Some(0));
        assert_eq!(key_step(None, ArrowUp, 3), Some(2));
        assert_eq!(key_step(Some(2), ArrowDown, 3), Some(0), "wraps down");
        assert_eq!(key_step(Some(0), ArrowUp, 5), Some(4), "wraps up");
        assert_eq!(key_step(Some(3), Home, 5), Some(0));
        assert_eq!(key_step(None, End, 5), Some(4));
    }

    // The rows and their texts; the check on the current value; none for an odd tilt; a choice
    // writes the row's value, an odd tilt only when a row is chosen.
    #[test]
    fn list_rows_checks_and_choices() {
        let look = AnalyzerLook::default();
        let labels = |s| -> Vec<String> {
            items(&look, s)
                .iter()
                .filter_map(|i| i.label().map(str::to_owned))
                .collect()
        };
        assert_eq!(labels(Setting::Range), ["60 dB", "90 dB", "120 dB"]);
        assert_eq!(
            labels(Setting::Speed),
            ["Very slow", "Slow", "Medium", "Fast", "Very fast"]
        );
        assert_eq!(
            labels(Setting::Tilt),
            [
                "0 dB/oct",
                "1.5 dB/oct",
                "3 dB/oct",
                "4.5 dB/oct",
                "6 dB/oct"
            ]
        );
        let look = AnalyzerLook {
            range: AnalyzerRange::Db120,
            tilt_db_per_oct: 2.0,
            ..AnalyzerLook::default()
        };
        assert_eq!(checked(&look, Setting::Range), Some(2));
        assert_eq!(checked(&look, Setting::Tilt), None, "odd tilt: no row");
        let mut a = AnalyzerSettings::default();
        choose(&mut a, Setting::Tilt, 1);
        assert_eq!(a.tilt_db_per_oct, 1.5);
        choose(&mut a, Setting::Resolution, 3);
        assert_eq!(a.resolution, AnalyzerResolution::Maximum);
        let before = a.clone();
        choose(&mut a, Setting::Range, 9);
        assert_eq!(a, before, "no such row: unchanged");
    }

    // A list opens a new opening only for a new setting; shown only on a live drawer.
    #[test]
    fn list_openings_and_liveness() {
        let mut l = AnalyzerList::default();
        l.open(Setting::Speed);
        l.open(Setting::Speed);
        assert_eq!((l.setting(), l.serial()), (Some(Setting::Speed), 1));
        assert_eq!(l.shown(false), None, "drawer not live: not shown");
        l.open(Setting::Tilt);
        assert_eq!((l.shown(true), l.serial()), (Some(Setting::Tilt), 2));
        l.close();
        assert_eq!(l.shown(true), None);
    }
}
