//! The box takes the pointer. Pure: what a
//! point of the box is on ([`target`]) and what each mouse event does there ([`Pointer::route`]).
//! The canvas program (`draw`) feeds it iced's events and publishes its [`Event`]s.
//!
//! - While the box is at full strength (its band hovered, or in the hold after the leave)
//!   and the pointer is inside its outline, every move, press, wheel notch and the
//!   release of a press taken here is captured: the display beneath sees none of them, so it
//!   creates, selects, lassos and previews nothing. Each keeps the band hovered (a move, a notch
//!   off a value and a press that does nothing at once are [`Event::Over`]; every other event the
//!   box gives names the band too), so the box stays at full opacity. Fading (α < 1)
//!   or gone it takes nothing: the display
//!   beneath gets every event, and the box does not come back unless the display hovers its band
//!   again.
//! - A press that began elsewhere (a dot drag, a lasso, a right press on the display) is held:
//!   the box takes nothing until its release, so the display keeps getting its moves.
//! - ⏻ and ✕: a left press and a left release on the same cell is a click (a release elsewhere
//!   does nothing). 🎧: the left press solos, its release anywhere ends the solo (one let go
//!   outside the window too), and so does the next left press if that release was lost. While
//!   🎧 is held every move, wherever the pointer is, is captured and published as
//!   [`Event::SoloMove`] (the solo sweep, `super::sweep`). Moves while another press of the box
//!   is held go nowhere, and so does a press of another button (as the display ignores a right press while its own left press is
//!   held).
//! - Once the box has taken the pointer the display has not seen where it is: on a redraw with
//!   the pointer off the box (moved from under it, or gone with ✕) and no press of the box held,
//!   the display is sent a move there ([`Pointer::hand_back`]; rev 1 item 3).
//! - A value: a left press on it runs the value's
//!   [`DragLogic`] (the knob's rates, [`edit::rates`]): past its threshold every move is an
//!   [`Event::Drag`] by a normalised amount, the release (anywhere) [`Event::DragEnd`]; a press
//!   without a drag does nothing, a double-click is [`Event::Entry`]. A held value press owns every move and its release wherever the pointer
//!   and the box are, out of the window too; a move's height is the event's, never the cursor's
//!   (levitated over the panel, gone outside the window). A left press while one is held means
//!   its release was lost: [`Event::DragEnd`] first. A wheel notch on a value is an
//!   [`Event::Wheel`]; during a held press the wheel does nothing.
//! - The band menu: a left press on ⌄ is [`Event::Menu`] at ⌄'s
//!   cell's bottom-left corner ([`menu_anchor`]), on the press; its release does nothing. A right
//!   press anywhere on the box opens nothing and selects nothing
//!   (traced): it is taken and only keeps the band hovered; the box owes its release, as
//!   for every press it takes, until the pointer leaves the window, where a right or middle press
//!   ends as on the display.
//! - The slope menu: a click on the slope value (a left press
//!   that did not pass the value's drag threshold, released on the slope value) or on ⇕ (a left
//!   press and release on ⇕) is [`Event::SlopeMenu`] at [`slope_anchor`], on the release.
//! - The shape picker: a click on the shape button (a left press and release on it) is
//!   [`Event::Picker`], on the release.

use iced::{Point, Rectangle, Size, mouse};
use sauceeq_dsp::band::{BandId, BandParams};

use super::constants as k;
use super::edit;
use super::layout::{Anchor, Cell, Field, Item, Role};
use super::placement::{Placement, Side};
use crate::backend::{BandParam, ParamId};
use crate::graph::interaction::Action;
use crate::graph::layout::PIXEL_CENTRE;
use crate::widgets::drag_value::{self, DragInput, DragLogic, DragOutput};

/// What a point inside the box is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// ⏻.
    Power,
    /// 🎧.
    Solo,
    /// The recessed ✕ cell.
    Delete,
    /// A value: frequency (and its note), gain, Q, slope.
    Value(Field),
    /// The shape icon.
    Icon,
    /// ⇕.
    UpDown,
    /// ⌄.
    Menu,
    /// Anywhere else inside the outline.
    Empty,
}

/// What the box asks the app to do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// The pointer is on `band`'s box (a move, a press, a wheel notch): the band stays hovered.
    Over(BandId),
    /// A click on ⏻: toggle `band`'s bypass.
    Bypass(BandId),
    /// A click on ✕: delete `band`.
    Delete(BandId),
    /// A left press on 🎧: solo `band` while held (the app ends a solo still held first).
    SoloPress(BandId),
    /// The held 🎧 press ended: released anywhere, the pointer left the window, or a new left
    /// press came (its release was lost).
    SoloRelease,
    /// A move while `band`'s 🎧 is held, wherever the pointer is: the pointer at `at` (window
    /// px) at `t_ms`, the 🎧 press at `from` at `from_ms` (each the event's
    /// [`Context::t_ms`] in whole milliseconds, truncated), Shift (`fine`) and Ctrl / Cmd
    /// (`ctrl`) held now. The app sweeps the band with it (`super::sweep`).
    SoloMove {
        band: BandId,
        from: Point,
        from_ms: u64,
        at: Point,
        t_ms: u64,
        fine: bool,
        ctrl: bool,
    },
    /// A held press on `band`'s `field` value moved past the threshold: change it by `delta`
    /// (normalised, up positive, Shift's rate applied); `start` on the first step of the press.
    Drag {
        band: BandId,
        field: Field,
        delta: f64,
        start: bool,
    },
    /// The held value press that dragged ended: released anywhere, or a new left press came (its
    /// release was lost).
    DragEnd,
    /// Wheel `notches` (positive = up; touchpad scrolling in fractions) on `band`'s `field`
    /// value, `fine` with Shift held, at `t_ms`: the event's [`Context::t_ms`] in whole
    /// milliseconds (truncated), the clock of the undo history's notch grouping.
    Wheel {
        band: BandId,
        field: Field,
        notches: f32,
        fine: bool,
        t_ms: u64,
    },
    /// A double-click on `band`'s `field` value: typed entry (nothing yet).
    Entry { band: BandId, field: Field },
    /// A left press on ⌄ of `band`'s box: open `band`'s menu at `at` (canvas px, the window's),
    /// ⌄'s anchor ([`menu_anchor`]).
    Menu { band: BandId, at: Point },
    /// A click on the slope value or ⇕ of `band`'s box: open `band`'s slope menu with the bottom
    /// left of its outline at `at` (canvas px, the window's), beside the box ([`slope_anchor`]),
    /// or at the place a layout gives it from the box as placed in the canvas's `size` (the
    /// window's as the box layer sees it; the app may not have heard of a resize yet).
    SlopeMenu { band: BandId, at: Point, size: Size },
    /// A click (press and release on it) on the shape button of `band`'s box: open its shape
    /// picker, placed from the box as placed in the canvas's `size` (`super::picker_from`).
    Picker { band: BandId, size: Size },
}

/// What the canvas knows of a mouse event beyond the event itself.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Context {
    /// The pointer's y from the cursor (window px): where a press on a value starts its drag.
    pub y: f32,
    /// When the event came, in ms on any monotonic clock (a value's double-click, a drag's time).
    pub t_ms: f64,
    /// Shift held: the fine rate.
    pub fine: bool,
    /// ⌄'s anchor in the box under the pointer ([`menu_anchor`]): where a left press on ⌄ opens
    /// the band menu.
    pub menu_at: Point,
    /// The slope menu's anchor beside the box under the pointer ([`slope_anchor`]): where a click
    /// on its slope value or ⇕ opens the slope menu.
    pub slope_at: Point,
    /// The canvas's size, the box placed in it: what [`Event::SlopeMenu`] carries.
    pub size: Size,
}

/// What only the solo sweep reads of a mouse event beyond [`Context`] ([`Pointer::route_with`]):
/// the pointer's x from the cursor (window px; with [`Context::y`], where a press on 🎧 starts
/// its sweep) and Ctrl (Cmd on macOS) held (the sweep changes Q instead of the frequency).
/// Kept apart from [`Context`] so its other users build it as before.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SweepContext {
    /// The pointer's x (window px).
    pub x: f32,
    /// Ctrl / Cmd held.
    pub ctrl: bool,
}

/// Where the band menu ⌄ opens is anchored: the bottom-left corner of ⌄'s drawn cell in `items`
/// (canvas px; the menu's own placement adds its offset and flips it, `menus::context::Place`),
/// `None` without ⌄. SauceEQ's own placement.
#[must_use]
pub fn menu_anchor(items: &[Item]) -> Option<Point> {
    items.iter().find_map(|item| match *item {
        Item::Menu(c) => Some(Point::new(c.x.0, c.y.1 + 1.0)),
        _ => None,
    })
}

/// [`slope_anchor`] `gap` px right of the box (a layout's `BoxSlopeMenu::BesideBox`).
#[must_use]
pub fn slope_anchor_beside(p: &Placement, items: &[Item], gap: f32) -> Option<Point> {
    items.iter().find_map(|item| match *item {
        Item::UpDown(c) => Some(Point::new(p.right() + gap, c.y.1 + 1.0)),
        _ => None,
    })
}

/// Whether `at` (canvas px) is inside the outline of the box at `p`: the box plus its pointer.
#[must_use]
pub fn contains(p: &Placement, at: Point) -> bool {
    let inside = at.x >= p.x0 && at.x < p.x0 + p.w && at.y >= p.top && at.y < p.top + p.h;
    let Some(c) = p.pointer.map(|c| c + PIXEL_CENTRE as f32) else {
        return inside;
    };
    // How far beyond the near edge `at` is.
    let d = match p.side {
        Side::Above => at.y - (p.top + p.h),
        Side::Below => p.top - at.y,
    };
    let half = k::POINTER_HALF_BASE * (1.0 - d / k::POINTER_HEIGHT);
    inside || ((0.0..k::POINTER_HEIGHT).contains(&d) && (at.x - c).abs() <= half)
}

/// One target's press area in window px: the columns `x.0 ≤ x < x.1` and rows `y.0 ≤ y < y.1`
/// (`param_display::PlacedBox::targets`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PressArea {
    /// What a press here is on.
    pub target: Target,
    /// Its first column and the column past its last.
    pub x: (f32, f32),
    /// Its first row and the row past its last.
    pub y: (f32, f32),
}

impl PressArea {
    /// The inclusive cell `c` grown by `pad` px on each side, for `target`.
    fn grown(target: Target, c: Cell, pad: f32) -> Self {
        let edges = |(a, b): (f32, f32)| (a - pad, b + 1.0 + pad);
        PressArea {
            target,
            x: edges(c.x),
            y: edges(c.y),
        }
    }

    /// Whether `at` is in it.
    #[must_use]
    pub fn holds(&self, at: Point) -> bool {
        let within = |v: f32, (a, b): (f32, f32)| v >= a && v < b;
        within(at.x, self.x) && within(at.y, self.y)
    }

    /// It as a rectangle.
    #[must_use]
    pub fn rect(&self) -> Rectangle {
        let (x, y) = (self.x.0, self.y.0);
        Rectangle::new(Point::new(x, y), Size::new(self.x.1 - x, self.y.1 - y))
    }
}

/// The press areas of the box at `p` holding `items` (`layout::items` at `p`), the first holding
/// a point taking it (today's box, a layout's `BoxInterior::Tailed`): the ✕ cell is the recessed
/// cell from its divider to the outline; ⏻, 🎧, the icon, ⇕ and ⌄ their drawn cells grown by
/// [`k::BUTTON_HIT_PAD`]; a value its cap rows (grown the same) from the text column's left edge
/// to its last ink column — the cap rows of the placement's layout
/// ([`Placement::field_cap_rows`]). Everywhere else inside
/// the outline ([`contains`]) is [`Target::Empty`].
#[must_use]
pub fn press_areas(p: &Placement, items: &[Item]) -> Vec<PressArea> {
    let r = p.right();
    // INFERRED: the whole recessed cell is the button.
    let delete = Cell {
        x: (r - k::CELL_DIVIDER + 1.0, r),
        y: (p.top, p.top + k::CELL_BEVEL_Y - 1.0),
    };
    let pad = k::BUTTON_HIT_PAD;
    let cells = items.iter().filter_map(|item| {
        let (cell, target) = match *item {
            Item::Power(c) => (c, Target::Power),
            Item::Solo(c) => (c, Target::Solo),
            Item::Icon { cell, .. } => (cell, Target::Icon),
            Item::UpDown(c) => (c, Target::UpDown),
            Item::Menu(c) => (c, Target::Menu),
            Item::Text {
                anchor: Anchor::Right(last),
                cap_top,
                role: Role::Value(field),
                ..
            } => {
                let x = (p.x0 + k::WIDTH_LEFT, last);
                let y = (cap_top, cap_top + p.field_cap_rows - 1.0);
                (Cell { x, y }, Target::Value(field))
            }
            Item::Delete(_) | Item::Text { .. } => return None,
        };
        Some(PressArea::grown(target, cell, pad))
    });
    std::iter::once(PressArea::grown(Target::Delete, delete, 0.0))
        .chain(cells)
        .collect()
}

/// What `at` is on among `areas` (a box's [`press_areas`]) when `inside` its outline: the first
/// area holding it, else [`Target::Empty`]; `None` outside.
#[must_use]
pub fn target_in(areas: &[PressArea], inside: bool, at: Point) -> Option<Target> {
    let hit = areas.iter().find(|a| a.holds(at)).map(|a| a.target);
    inside.then(|| hit.unwrap_or(Target::Empty))
}

/// What `at` is on in the box at `p` holding `items` (`layout::items` at `p`), `None` outside
/// its outline ([`contains`]): the first of its [`press_areas`] holding it, else
/// [`Target::Empty`].
#[must_use]
pub fn target(p: &Placement, items: &[Item], at: Point) -> Option<Target> {
    target_in(&press_areas(p, items), contains(p, at), at)
}

/// `b`'s bit in [`Pointer`]'s button sets.
const fn bit(b: mouse::Button) -> u8 {
    match b {
        mouse::Button::Left => 1,
        mouse::Button::Right => 2,
        mouse::Button::Middle => 4,
        _ => 0,
    }
}

/// The buttons the box took (it owes their release) and those that went past it, the left press
/// it took, whether that press holds 🎧 (its band, point and time: the sweep's press), and whether the box took the last mouse event (so the
/// display beneath has not seen where the pointer is). For a value press: its [`DragLogic`] and
/// the value it belongs to (kept after the release, for a double-click on the same value), and
/// the time of its last press or move.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Pointer {
    taken: u8,
    passed: u8,
    pressed: Option<(BandId, Target)>,
    solo: Option<(BandId, Point, u64)>,
    holds: bool,
    logic: DragLogic,
    logic_on: Option<(BandId, Field)>,
    last_ms: f64,
    /// The slope value's wheel remainder ([`edit::SlopeCarry`], keyed by the band).
    slope_carry: edit::SlopeCarry<BandId>,
}

impl Pointer {
    /// Whether the box takes the pointer when it is `on` the box: no press that began elsewhere
    /// is held. (The layer's mouse interaction: `Idle` then, so the display loses the cursor.)
    #[must_use]
    pub fn takes(&self, on: bool) -> bool {
        on && self.passed == 0
    }

    /// On a redraw, with the pointer in the window and `on` the box or not: whether the display
    /// must be sent a move at the pointer. It must when the box took the last mouse event and the
    /// pointer is no longer on it (the box moved from under it, or went with its band) and no
    /// press is held, the box's or another's (the move carries no modifiers); once, until the box
    /// takes the pointer again.
    pub fn hand_back(&mut self, on: bool) -> bool {
        let send = self.holds && !on && self.taken == 0 && self.passed == 0;
        self.holds &= !send;
        send
    }

    /// Whether a press on the box that keeps it in place is held ("While things move"):
    /// one of its values (its drag) or its solo.
    /// The box layer holds the box where it was at that press until its release.
    #[must_use]
    pub fn keeps_place(&self) -> bool {
        self.solo.is_some() || self.logic.is_pressed()
    }

    /// The target of the box's held left press, if one is held (its
    /// pressed rows): read for drawing only, never a routing decision.
    #[must_use]
    pub fn pressed(&self) -> Option<Target> {
        self.pressed
            .filter(|_| self.taken & bit(mouse::Button::Left) != 0)
            .map(|(_, target)| target)
    }

    /// What the box draws as pointed at with the pointer `on` its `target` (the states:
    /// "no press held"): `on`, while no press is held — the box's or one that began elsewhere.
    /// Read for drawing only, never a routing decision.
    #[must_use]
    pub fn pointed(&self, on: Option<Target>) -> Option<Target> {
        on.filter(|_| self.taken == 0 && self.passed == 0)
    }

    /// Routes `event` with the pointer `on` the box of a band (`None`: off the box, no box drawn,
    /// or the box below full strength) and what `ctx` adds: whether it is captured, and what the
    /// app must do.
    pub fn route(
        &mut self,
        event: &mouse::Event,
        on: Option<(BandId, Target)>,
        ctx: Context,
    ) -> (bool, Option<Event>) {
        self.route_with(event, on, ctx, SweepContext::default())
    }

    /// [`Pointer::route`], with what the solo sweep reads (`sweep`): the box layer's routing.
    pub fn route_with(
        &mut self,
        event: &mouse::Event,
        on: Option<(BandId, Target)>,
        ctx: Context,
        sweep: SweepContext,
    ) -> (bool, Option<Event>) {
        let routed = self.dispatch(event, on, ctx, sweep);
        // An event the box does not capture goes on to the display, which then knows the pointer.
        self.holds = routed.0;
        routed
    }

    /// [`Pointer::route`]'s rules.
    fn dispatch(
        &mut self,
        event: &mouse::Event,
        on: Option<(BandId, Target)>,
        ctx: Context,
        sweep: SweepContext,
    ) -> (bool, Option<Event>) {
        use mouse::Event as E;
        match *event {
            E::ButtonPressed(b) => {
                // A new press of a button means its earlier release was lost.
                (self.taken, self.passed) = (self.taken & !bit(b), self.passed & !bit(b));
                if b != mouse::Button::Left && self.taken & bit(mouse::Button::Left) != 0 {
                    // Another button while a left press of the box (⏻, ✕, 🎧, a value) is held
                    // goes nowhere, on the box or off it (rev 1 item 4), as the display ignores a
                    // right press while its own left press is held; its release is owed.
                    self.taken |= bit(b);
                    return (true, None);
                }
                let left = b == mouse::Button::Left;
                let lost_solo = left && self.solo.take().is_some();
                // INFERRED (an open check): a value drag whose release was lost ends at
                // the next left press, before that press acts (as a lost 🎧 release).
                let lost_drag = left && self.end_value_press();
                let lost = if lost_solo {
                    Some(Event::SoloRelease)
                } else {
                    lost_drag.then_some(Event::DragEnd)
                };
                let Some((band, target)) = on.filter(|_| self.passed == 0) else {
                    self.passed |= bit(b);
                    if left {
                        (self.pressed, self.logic_on) = (None, None);
                    }
                    return (false, lost);
                };
                self.taken |= bit(b);
                if !left {
                    // VERIFIED (traced: a right press and
                    // release on B2's frequency value open no menu and change no value;
                    // and with B1 selected the panel stays on band 1): a right
                    // press on the box does nothing but keep its band hovered, as a middle press.
                    // Taken, so the display beneath neither selects nor opens a menu; its release
                    // is owed either way.
                    // INFERRED: only the frequency value was pressed; every other
                    // place on the box the same.
                    return (true, Some(Event::Over(band)));
                }
                self.pressed = Some((band, target));
                let entry = match target {
                    Target::Value(field) => self.press_value(band, field, ctx),
                    _ => {
                        self.logic_on = None;
                        false
                    }
                };
                let event = match (target, lost) {
                    // Solo while held; its moves sweep the band (`Event::SoloMove`). A
                    // value drag still held is closed by the app (any box event but a drag step).
                    (Target::Solo, _) => {
                        let at = Point::new(sweep.x, ctx.y);
                        self.solo = Some((band, at, whole_ms(ctx.t_ms)));
                        Event::SoloPress(band)
                    }
                    // ⌄ opens the band menu; INFERRED (press,
                    // not release; unmeasured). As 🎧, the app ends a solo or a
                    // value drag still held (its release lost) first. Its release does nothing.
                    (Target::Menu, _) => Event::Menu {
                        band,
                        at: ctx.menu_at,
                    },
                    (_, Some(lost)) => lost,
                    // Double-click to type (typing: `crate::entry`);
                    // its window the knob's, INFERRED (`edit::rates`).
                    (Target::Value(field), None) if entry => Event::Entry { band, field },
                    // A value's drag starts past the threshold (the moves); ⏻ / ✕ act on their
                    // click, and so do the slope value and ⇕ (the slope menu): on the release on
                    // the same place.
                    (Target::Value(_) | Target::Power | Target::Delete, None) => Event::Over(band),
                    // The press only keeps the band hovered: the shape button and ⇕ act on the
                    // release on them.
                    (Target::Icon | Target::UpDown | Target::Empty, None) => Event::Over(band),
                };
                (true, Some(event))
            }
            E::ButtonReleased(b) => {
                let taken = self.taken & bit(b) != 0;
                (self.taken, self.passed) = (self.taken & !bit(b), self.passed & !bit(b));
                if b != mouse::Button::Left {
                    return (taken, None);
                }
                let pressed = self.pressed.take();
                if self.solo.take().is_some() {
                    return (taken, Some(Event::SoloRelease));
                }
                // A click: released on the place it was pressed on.
                let clicked = pressed.filter(|&p| on == Some(p));
                // VERIFIED (pointer traces): a click
                // on the box's slope text or on its ⇕ opens the slope menu beside the box, with a
                // multi-selection too. A click, so the value's drag and wheel keep working: a
                // press on the slope value that passed its drag threshold (the drag logic's) is a
                // drag, ended by its release wherever it is, and opens nothing.
                // INFERRED: on the release, as the panel's slope text (the shots
                // were taken after the click).
                let slope_menu = |band| {
                    Some(Event::SlopeMenu {
                        band,
                        at: ctx.slope_at,
                        size: ctx.size,
                    })
                };
                if self.logic.is_pressed() {
                    // Released anywhere: the drag ends; a press without one does nothing, but on
                    // the slope value, released there, it opens the slope menu.
                    if self.end_value_press() {
                        return (taken, Some(Event::DragEnd));
                    }
                    return match clicked {
                        Some((band, Target::Value(Field::Slope))) => (taken, slope_menu(band)),
                        _ => (taken, None),
                    };
                }
                let event = match clicked {
                    Some((band, Target::Power)) => Some(Event::Bypass(band)),
                    Some((band, Target::Delete)) => Some(Event::Delete(band)),
                    Some((band, Target::UpDown)) => slope_menu(band),
                    // A click on the shape button opens the shape picker,
                    // as ⇕ its slope menu: on the release on it, so the button shows its press
                    // tint until the picker is open.
                    Some((band, Target::Icon)) => Some(Event::Picker {
                        band,
                        size: ctx.size,
                    }),
                    _ => None,
                };
                (taken, event)
            }
            // INFERRED (an open check), as a dot drag: a held value press
            // owns every move, wherever the pointer is (also outside the window); its height is
            // the event's, not the cursor's.
            E::CursorMoved { position } if self.logic.is_pressed() => {
                (true, self.move_value(position.y, ctx))
            }
            // Issue #37: while 🎧 is held, every move (on the box, off it, outside the window) is
            // the solo sweep's, captured, its position the event's.
            E::CursorMoved { position } if let Some((band, from, from_ms)) = self.solo => {
                let event = Event::SoloMove {
                    band,
                    from,
                    from_ms,
                    at: position,
                    t_ms: whole_ms(ctx.t_ms),
                    fine: ctx.fine,
                    ctrl: sweep.ctrl,
                };
                (true, Some(event))
            }
            // The wheel during a held press does nothing; on a value drag INFERRED
            // (an open check), as the knob (the drag owns the gesture). A left press that went
            // past the box while it holds another button (a right press on it, then a dot drag:
            // issue #34) owns its own moves and wheel: they go on to the display; the box still
            // owes only that button's release.
            E::CursorMoved { .. } | E::WheelScrolled { .. }
                if self.taken != 0 && self.passed & bit(mouse::Button::Left) == 0 =>
            {
                (true, None)
            }
            E::WheelScrolled { delta } => match on {
                Some((band, Target::Value(field))) if self.passed == 0 => {
                    (true, Some(self.wheel_value(band, field, delta, ctx)))
                }
                // A wheel elsewhere drops the slope value's remainder (another target).
                Some((band, _)) if self.passed == 0 => {
                    self.slope_carry.clear();
                    (true, Some(Event::Over(band)))
                }
                _ => {
                    self.slope_carry.clear();
                    (false, None)
                }
            },
            E::CursorMoved { .. } => match on {
                Some((band, _)) if self.passed == 0 => (true, Some(Event::Over(band))),
                _ => (false, None),
            },
            // The display keeps a dot drag through the leave; Right / Middle presses
            // end there, as on the display, those the box took too (their release may never come,
            // and a press still owed would swallow every move and notch):
            // a release that comes later is not taken and goes on, and the display, which
            // never saw that press, drops it. A value drag, ⌄ and 🎧 go on, as a dot drag (their
            // later moves and release still come: the shell delivers a release let go outside
            // the window when the pointer comes back, issue #32); a release lost all the same
            // ends them at the next left press.
            E::CursorLeft => {
                let left = bit(mouse::Button::Left);
                (self.taken, self.passed) = (self.taken & left, self.passed & left);
                (false, None)
            }
            E::CursorEntered => (false, None),
        }
    }

    /// A left press on `band`'s `field` value at `ctx`: fed to the value's logic (a fresh one if
    /// the last press was on another value). Whether it completes a double-click.
    fn press_value(&mut self, band: BandId, field: Field, ctx: Context) -> bool {
        if self.logic_on != Some((band, field)) {
            (self.logic, self.logic_on) = (DragLogic::default(), Some((band, field)));
        }
        self.last_ms = ctx.t_ms;
        let press = DragInput::Press {
            y: ctx.y,
            t_ms: ctx.t_ms,
        };
        let out = self.logic.handle(press, &edit::rates());
        out.contains(&DragOutput::RequestEntry)
    }

    /// Ends a held value press (its release): whether it was dragging.
    fn end_value_press(&mut self) -> bool {
        if !self.logic.is_pressed() {
            return false;
        }
        let out = self.logic.handle(DragInput::Release, &edit::rates());
        out.contains(&DragOutput::EndEdit)
    }

    /// A move to height `y` while a value press is held: its drag step, if any.
    fn move_value(&mut self, y: f32, ctx: Context) -> Option<Event> {
        let (band, field) = self.logic_on?;
        let dt_s = (ctx.t_ms - self.last_ms).max(0.0) / 1000.0;
        self.last_ms = ctx.t_ms;
        let fine = ctx.fine;
        let rates = edit::rates();
        let out = self.logic.handle(DragInput::Move { y, dt_s, fine }, &rates);
        let start = out.contains(&DragOutput::BeginEdit);
        out.into_iter().find_map(|o| match o {
            DragOutput::Set { delta, fine } => Some(Event::Drag {
                band,
                field,
                delta: drag_value::normalised_delta(delta, fine, &rates),
                start,
            }),
            _ => None,
        })
    }

    /// A wheel turn by `delta` on `band`'s `field` value: its notches (the logic's rule: none for
    /// a horizontal or empty scroll, which only keeps the band hovered). On the slope value only
    /// the whole steps its remainder makes ([`edit::SlopeCarry`]: a fraction carried, per band and
    /// per plain / Shift); a turn that makes none only keeps the band hovered, so it reaches no
    /// host and no undo state. A turn on another value drops the remainder.
    fn wheel_value(
        &mut self,
        band: BandId,
        field: Field,
        delta: mouse::ScrollDelta,
        ctx: Context,
    ) -> Event {
        let rates = edit::rates();
        let notches = drag_value::notches(delta, &rates);
        let fine = ctx.fine;
        let out = self
            .logic
            .handle(DragInput::Wheel { notches, fine }, &rates);
        if out.is_empty() {
            return Event::Over(band);
        }
        let notches = if field == Field::Slope {
            self.slope_carry.steps(band, notches, fine)
        } else {
            self.slope_carry.clear();
            notches
        };
        if notches == 0.0 {
            return Event::Over(band);
        }
        // Truncated, as the display's `t_ms` (a negative or NaN time saturates to 0).
        let t_ms = ctx.t_ms as u64;
        Event::Wheel {
            band,
            field,
            notches,
            fine,
            t_ms,
        }
    }
}

/// A [`Context::t_ms`] in whole milliseconds: truncated, as the display's `t_ms` (a negative or
/// NaN time saturates to 0).
fn whole_ms(t_ms: f64) -> u64 {
    t_ms as u64
}

/// A click on ⏻ of `band`: its `Enabled` toggled, one gesture; that band only, also inside a
/// multi-selection.
// UNVERIFIED: band vs selection.
#[must_use]
pub fn bypass(params: &BandParams, band: BandId) -> Vec<Action> {
    let ids = vec![ParamId::Band(band, BandParam::Enabled)];
    let enabled = !params.enabled;
    vec![
        Action::BeginGesture(ids.clone()),
        Action::SetBand(band, BandParams { enabled, ..*params }),
        Action::EndGesture(ids),
    ]
}

/// The box's targets and routing rules. Cells are those of `layout`'s gain-shape test (box at x0
/// 600, top 88, W 129, R 728).
#[cfg(test)]
mod tests {
    use sauceeq_dsp::band::Shape;

    use super::*;

    fn b(i: u8) -> BandId {
        BandId::new(i).expect("band id")
    }

    const LEFT: mouse::Button = mouse::Button::Left;
    const RIGHT: mouse::Button = mouse::Button::Right;

    impl Pointer {
        /// [`Pointer::route`] with no time, Shift or press height (rules that read none).
        fn r(&mut self, e: &mouse::Event, on: Option<(BandId, Target)>) -> (bool, Option<Event>) {
            self.route(e, on, Context::default())
        }
    }

    fn press(b: mouse::Button) -> mouse::Event {
        mouse::Event::ButtonPressed(b)
    }

    fn release(b: mouse::Button) -> mouse::Event {
        mouse::Event::ButtonReleased(b)
    }

    const MOVED: mouse::Event = mouse::Event::CursorMoved {
        position: Point::ORIGIN,
    };
    const WHEEL: mouse::Event = mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
    };

    /// Moves, presses (left, right), wheel notches and the releases of presses taken
    /// on the box are captured and keep the band hovered (a right press opens nothing there,
    /// as measured); off the box nothing is captured.
    #[test]
    fn everything_on_the_box_is_captured() {
        let mut p = Pointer::default();
        let on = Some((b(0), Target::Empty));
        let over = Some(Event::Over(b(0)));
        for e in [MOVED, WHEEL, press(LEFT)] {
            assert_eq!(p.r(&e, on), (true, over), "{e:?}");
        }
        assert_eq!(p.r(&release(LEFT), on), (true, None));
        assert_eq!(p.r(&press(RIGHT), on), (true, over));
        assert_eq!(p.r(&release(RIGHT), None), (true, None), "owed");
        for e in [MOVED, WHEEL, press(LEFT), release(LEFT)] {
            assert_eq!(p.r(&e, None), (false, None), "off: {e:?}");
        }
        assert!(p.takes(true) && !p.takes(false));
    }

    /// A press that began off the box (a dot drag, a lasso) is held through it: the
    /// box takes nothing, a press of another button included, until the release.
    #[test]
    fn a_press_from_elsewhere_passes_over_the_box() {
        let mut p = Pointer::default();
        let on = Some((b(1), Target::Value(Field::Gain)));
        assert_eq!(p.r(&press(LEFT), None), (false, None));
        assert!(!p.takes(true));
        for e in [MOVED, WHEEL, press(RIGHT), release(RIGHT), release(LEFT)] {
            assert_eq!(p.r(&e, on), (false, None), "{e:?}");
        }
        assert!(p.takes(true));
        assert_eq!(p.r(&MOVED, on), (true, Some(Event::Over(b(1)))));
        // A left press held through the pointer leaving the window still passes.
        p.r(&press(LEFT), None);
        p.r(&mouse::Event::CursorLeft, None);
        assert_eq!(p.r(&MOVED, on), (false, None));
    }

    /// Issue #34 case 1: a right press held on the box, then a left press off it (a dot drag):
    /// the box takes the right press's moves until the left press, then lets that drag's moves
    /// and wheel through (wherever the pointer is, on the box too); the right release is still
    /// owed. After the left release a move on the box is captured again (the right press held).
    #[test]
    fn row_34_1_a_left_drag_past_a_held_right_press_gets_its_moves() {
        let mut p = Pointer::default();
        let on = Some((b(1), Target::Value(Field::Freq)));
        assert_eq!(p.r(&press(RIGHT), on), (true, Some(Event::Over(b(1)))));
        assert_eq!(p.r(&MOVED, None), (true, None), "the right press: held");
        assert_eq!(p.r(&press(LEFT), None), (false, None), "the dot's press");
        for at in [None, on] {
            for e in [MOVED, WHEEL] {
                assert_eq!(p.r(&e, at), (false, None), "the drag's {e:?} at {at:?}");
            }
        }
        assert_eq!(p.r(&release(RIGHT), None), (true, None), "owed");
        assert_eq!(p.r(&MOVED, None), (false, None), "the drag goes on");
        assert_eq!(p.r(&release(LEFT), None), (false, None), "not the box's");
        // Held the other way round: the right press last, the left one ended.
        p.r(&press(RIGHT), on);
        p.r(&press(LEFT), None);
        p.r(&release(LEFT), None);
        assert_eq!(p.r(&MOVED, None), (true, None), "the right press alone");
        p.r(&release(RIGHT), None);
        assert_eq!(p.r(&MOVED, on), (true, Some(Event::Over(b(1)))), "free");
    }

    /// ⏻ / ✕ click on their release on the same cell; a release off it, or on the
    /// other button, does nothing; moves while held go nowhere.
    #[test]
    fn power_and_delete_click_on_release() {
        let mut p = Pointer::default();
        let power = Some((b(2), Target::Power));
        let delete = Some((b(2), Target::Delete));
        p.r(&press(LEFT), power);
        assert_eq!(p.r(&MOVED, None), (true, None), "held: nothing");
        assert_eq!(
            p.r(&release(LEFT), power),
            (true, Some(Event::Bypass(b(2))))
        );
        p.r(&press(LEFT), delete);
        assert_eq!(
            p.r(&release(LEFT), delete),
            (true, Some(Event::Delete(b(2))))
        );
        for off in [None, power, Some((b(2), Target::Empty))] {
            p.r(&press(LEFT), delete);
            assert_eq!(p.r(&release(LEFT), off), (true, None), "{off:?}");
        }
    }

    /// 🎧 solos on its press; the release anywhere (after the pointer left the window too) or a
    /// new left press (the release lost) ends it; the pointer leaving the window does not. A
    /// move while held is captured and is the sweep's (issue #37: [`Event::SoloMove`]).
    #[test]
    fn solo_while_held() {
        let mut p = Pointer::default();
        let solo = Some((b(3), Target::Solo));
        let pressed = (true, Some(Event::SoloPress(b(3))));
        let ended = Some(Event::SoloRelease);
        assert_eq!(p.r(&press(LEFT), solo), pressed);
        let swept = matches!(p.r(&MOVED, None), (true, Some(Event::SoloMove { .. })));
        assert!(swept, "a move is the sweep's");
        assert_eq!(p.r(&release(LEFT), None), (true, ended), "released off");
        p.r(&press(LEFT), solo);
        let left = p.r(&mouse::Event::CursorLeft, None);
        assert_eq!(left, (false, None), "left the window: still held");
        assert_eq!(p.r(&release(LEFT), None), (true, ended), "released outside");
        p.r(&press(LEFT), solo);
        p.r(&mouse::Event::CursorLeft, None);
        let next = p.r(&press(LEFT), None);
        assert_eq!(next, (false, ended), "lost outside: the next press");
        p.r(&release(LEFT), None);
        p.r(&press(LEFT), solo);
        assert_eq!(p.r(&press(LEFT), None), (false, ended), "lost release");
        p.r(&press(LEFT), solo);
        assert_eq!(p.r(&press(LEFT), solo), pressed, "again on 🎧");
    }

    /// Issue #37: while 🎧 is held every move — on the box, off it, after the pointer left the
    /// window — is captured and published as [`Event::SoloMove`] with the press's point (the
    /// sweep context's x, the context's y) and time, the move's position and time (whole ms),
    /// Shift and Ctrl as held at that move; after the release (or a lost one ended by the next
    /// press) a move is routed as before: `Over` on the box, not captured off it.
    #[test]
    fn a_move_while_solo_is_held_is_the_sweeps() {
        let mut p = Pointer::default();
        let solo = Some((b(3), Target::Solo));
        let at = |t_ms: f64, fine: bool| Context {
            y: 70.0,
            t_ms,
            fine,
            ..Context::default()
        };
        let x = |ctrl: bool| SweepContext { x: 103.0, ctrl };
        let to = |x: f32, y: f32| mouse::Event::CursorMoved {
            position: Point::new(x, y),
        };
        let pressed = p.route_with(&press(LEFT), solo, at(1000.7, false), x(false));
        assert_eq!(pressed, (true, Some(Event::SoloPress(b(3)))));
        let swept = |at: Point, t_ms: u64, fine: bool, ctrl: bool| {
            let from = Point::new(103.0, 70.0);
            let band = b(3);
            let from_ms = 1000;
            let event = Event::SoloMove {
                band,
                from,
                from_ms,
                at,
                t_ms,
                fine,
                ctrl,
            };
            (true, Some(event))
        };
        let moved = p.route_with(&to(106.0, 70.0), solo, at(1010.2, false), x(false));
        assert_eq!(moved, swept(Point::new(106.0, 70.0), 1010, false, false));
        let off = p.route_with(&to(400.0, 20.0), None, at(1020.0, true), x(true));
        assert_eq!(off, swept(Point::new(400.0, 20.0), 1020, true, true), "off");
        p.route(&mouse::Event::CursorLeft, None, at(1030.0, false));
        let out = p.route_with(&to(-50.0, 20.0), None, at(1040.0, false), x(true));
        let want = swept(Point::new(-50.0, 20.0), 1040, false, true);
        assert_eq!(out, want, "outside");
        assert!(p.keeps_place(), "the box stays where it was");
        assert_eq!(p.r(&release(LEFT), None), (true, Some(Event::SoloRelease)));
        assert!(!p.keeps_place());
        assert_eq!(p.r(&to(106.0, 70.0), solo), (true, Some(Event::Over(b(3)))));
        assert_eq!(p.r(&to(400.0, 20.0), None), (false, None), "released");
        // A lost release: the next press ends the solo, and later moves are routed as before.
        p.route_with(&press(LEFT), solo, at(2000.0, false), x(false));
        assert_eq!(p.r(&press(LEFT), None), (false, Some(Event::SoloRelease)));
        assert_eq!(p.r(&to(400.0, 20.0), None), (false, None), "lost");
    }

    /// While 🎧 or ⏻ is held, a right press off the box (or
    /// on it) goes nowhere and its release is owed; the held press ends as before.
    #[test]
    fn a_right_press_while_a_button_is_held_goes_nowhere() {
        let mut p = Pointer::default();
        let solo = Some((b(3), Target::Solo));
        let power = Some((b(3), Target::Power));
        p.r(&press(LEFT), solo);
        for on in [None, solo] {
            assert_eq!(p.r(&press(RIGHT), on), (true, None), "{on:?}");
            assert_eq!(p.r(&release(RIGHT), None), (true, None), "owed");
        }
        let ended = (true, Some(Event::SoloRelease));
        assert_eq!(p.r(&release(LEFT), None), ended);
        p.r(&press(LEFT), power);
        assert_eq!(p.r(&press(RIGHT), None), (true, None));
        assert_eq!(p.r(&release(RIGHT), None), (true, None));
        let click = (true, Some(Event::Bypass(b(3))));
        assert_eq!(p.r(&release(LEFT), power), click);
        // Nothing held: a right press off the box passes, as before.
        assert_eq!(p.r(&press(RIGHT), None), (false, None));
    }

    /// After the box took the pointer, a redraw with the pointer off it
    /// hands the pointer back to the display once; not while it is still on the box, not after
    /// an event the display saw, not while a press of the box is held (and after its release off
    /// the box, yes).
    #[test]
    fn the_display_gets_the_pointer_back_on_a_redraw() {
        let mut p = Pointer::default();
        let on = Some((b(0), Target::Empty));
        assert!(!p.hand_back(false), "nothing taken yet");
        p.r(&MOVED, on);
        assert!(!p.hand_back(true), "still on the box");
        assert!(p.hand_back(false), "moved from under the pointer, or gone");
        assert!(!p.hand_back(false), "once");
        p.r(&MOVED, on);
        p.r(&MOVED, None);
        assert!(!p.hand_back(false), "the display saw the move off the box");
        p.r(&MOVED, on);
        p.r(&mouse::Event::CursorLeft, None);
        assert!(!p.hand_back(false), "the display saw the leave");
        p.r(&press(LEFT), Some((b(0), Target::Solo)));
        p.r(&MOVED, None);
        assert!(!p.hand_back(false), "🎧 held off the box");
        p.r(&release(LEFT), None);
        assert!(p.hand_back(false), "released off the box");
        // A right press on the box held, then a left press elsewhere (passed to the display):
        // after the right release nothing is handed back while that left press is held.
        p.r(&press(RIGHT), Some((b(0), Target::Empty)));
        p.r(&press(LEFT), None);
        p.r(&release(RIGHT), None);
        assert!(!p.hand_back(false), "a press of the display held");
    }

    /// ⏻ toggles `Enabled` of that band only, one bracketed gesture.
    #[test]
    fn bypass_actions() {
        let on = BandParams::default_for(Shape::Bell);
        let id = vec![ParamId::Band(b(4), BandParam::Enabled)];
        let off = BandParams {
            enabled: false,
            ..on
        };
        let want = [
            Action::BeginGesture(id.clone()),
            Action::SetBand(b(4), off),
            Action::EndGesture(id),
        ];
        assert_eq!(bypass(&on, b(4)), want);
        assert!(matches!(bypass(&off, b(4))[1], Action::SetBand(_, p) if p.enabled));
    }

    // ---- Values -------------------------------------------------------

    /// Band 1.
    const B0: BandId = match BandId::new(0) {
        Some(b) => b,
        None => panic!("band 1"),
    };

    /// Band 1's gain value under the pointer.
    const GAIN: Option<(BandId, Target)> = Some((B0, Target::Value(Field::Gain)));

    /// A move to height `y` (the event's position; the cursor plays no part).
    fn to(y: f32) -> mouse::Event {
        mouse::Event::CursorMoved {
            position: Point::new(650.0, y),
        }
    }

    /// The context of an event at `t_ms`, the cursor at height `y`.
    fn ctx_at(y: f32, t_ms: f64) -> Context {
        Context {
            y,
            t_ms,
            ..Context::default()
        }
    }

    fn drag(delta: f64, start: bool) -> Option<Event> {
        let (band, field) = (B0, Field::Gain);
        Some(Event::Drag {
            band,
            field,
            delta,
            start,
        })
    }

    /// The laws INFERRED (the knob's): a press on a value, 2 px → nothing;
    /// 10 px up → a drag of 0.05 (10 / 200 px) from the press; 10 more → 0.05; the release (off
    /// the box) → its end. Every event is captured. A press and a release with no drag → nothing.
    #[test]
    fn a_value_drag_and_its_end() {
        let mut p = Pointer::default();
        let over = (true, Some(Event::Over(B0)));
        assert_eq!(p.route(&press(LEFT), GAIN, ctx_at(118.0, 0.0)), over);
        assert_eq!(
            p.route(&to(116.0), None, ctx_at(0.0, 10.0)),
            (true, None),
            "2 px"
        );
        assert_eq!(
            p.route(&to(108.0), None, ctx_at(0.0, 20.0)),
            (true, drag(0.05, true))
        );
        assert_eq!(
            p.route(&to(98.0), None, ctx_at(0.0, 30.0)),
            (true, drag(0.05, false))
        );
        assert_eq!(
            p.route(&to(108.0), GAIN, ctx_at(0.0, 40.0)),
            (true, drag(-0.05, false)),
            "down is negative"
        );
        let end = (true, Some(Event::DragEnd));
        assert_eq!(p.route(&release(LEFT), None, ctx_at(0.0, 50.0)), end);
        // A click (press and release, 2 px between): nothing at all, 500 ms later (no double).
        assert_eq!(p.route(&press(LEFT), GAIN, ctx_at(118.0, 600.0)), over);
        assert_eq!(p.route(&to(120.0), GAIN, ctx_at(0.0, 610.0)), (true, None));
        assert_eq!(
            p.route(&release(LEFT), GAIN, ctx_at(0.0, 620.0)),
            (true, None)
        );
    }

    /// With Shift each step is a tenth (10 px → 0.005).
    #[test]
    fn shift_is_the_fine_rate() {
        let mut p = Pointer::default();
        let fine = Context {
            fine: true,
            ..ctx_at(0.0, 10.0)
        };
        p.route(&press(LEFT), GAIN, ctx_at(118.0, 0.0));
        let (captured, got) = p.route(&to(108.0), None, fine);
        let Some(Event::Drag { delta, start, .. }) = got else {
            panic!("{got:?}");
        };
        assert!(
            captured && start && (delta - 0.005).abs() < 1e-15,
            "{delta}"
        );
    }

    /// Double-click to type: a second press on the same value within
    /// the double-click window → `Entry`, and the moves of that press drag nothing; a second
    /// press on another value is a press.
    #[test]
    fn a_double_click_asks_for_entry() {
        let mut p = Pointer::default();
        let entry = Some(Event::Entry {
            band: B0,
            field: Field::Gain,
        });
        p.route(&press(LEFT), GAIN, ctx_at(118.0, 0.0));
        p.route(&release(LEFT), GAIN, ctx_at(118.0, 60.0));
        assert_eq!(
            p.route(&press(LEFT), GAIN, ctx_at(118.0, 120.0)),
            (true, entry)
        );
        assert_eq!(
            p.route(&to(80.0), None, ctx_at(0.0, 130.0)),
            (true, None),
            "no drag"
        );
        assert_eq!(
            p.route(&release(LEFT), None, ctx_at(0.0, 140.0)),
            (true, None)
        );
        let q = Some((B0, Target::Value(Field::Q)));
        p.route(&press(LEFT), GAIN, ctx_at(118.0, 1000.0));
        p.route(&release(LEFT), GAIN, ctx_at(118.0, 1060.0));
        let over = (true, Some(Event::Over(B0)));
        assert_eq!(
            p.route(&press(LEFT), q, ctx_at(135.0, 1120.0)),
            over,
            "another value"
        );
    }

    /// The wheel during a held value press (pending or dragging) does nothing.
    #[test]
    fn the_wheel_during_a_value_press_is_swallowed() {
        let mut p = Pointer::default();
        p.route(&press(LEFT), GAIN, ctx_at(118.0, 0.0));
        assert_eq!(
            p.route(&WHEEL, GAIN, ctx_at(0.0, 5.0)),
            (true, None),
            "pending"
        );
        p.route(&to(100.0), GAIN, ctx_at(0.0, 10.0));
        assert_eq!(
            p.route(&WHEEL, GAIN, ctx_at(0.0, 20.0)),
            (true, None),
            "dragging"
        );
        let end = (true, Some(Event::DragEnd));
        assert_eq!(p.route(&release(LEFT), GAIN, ctx_at(0.0, 30.0)), end);
    }

    /// The drag survives the pointer leaving the window (moves outside it
    /// still drag); the release then ends it.
    #[test]
    fn a_value_drag_goes_on_outside_the_window() {
        let mut p = Pointer::default();
        p.route(&press(LEFT), GAIN, ctx_at(118.0, 0.0));
        p.route(&to(108.0), GAIN, ctx_at(0.0, 10.0));
        let left = mouse::Event::CursorLeft;
        assert_eq!(p.route(&left, None, ctx_at(0.0, 20.0)), (false, None));
        assert_eq!(
            p.route(&to(-92.0), None, ctx_at(0.0, 30.0)),
            (true, drag(1.0, false)),
            "200 px above"
        );
        let end = (true, Some(Event::DragEnd));
        assert_eq!(p.route(&release(LEFT), None, ctx_at(0.0, 40.0)), end);
    }

    /// INFERRED: a lost release ends the drag at the next left press: off the
    /// box → `DragEnd`, not captured (the display gets the press, and its moves and release);
    /// on an empty spot of the box → `DragEnd`, captured; on 🎧 → its solo (the app ends the
    /// drag first, as on any box event but a drag step).
    #[test]
    fn a_lost_release_ends_the_drag_at_the_next_press() {
        let held = |p: &mut Pointer| {
            p.route(&press(LEFT), GAIN, ctx_at(118.0, 0.0));
            p.route(&to(100.0), GAIN, ctx_at(0.0, 10.0));
        };
        let mut p = Pointer::default();
        held(&mut p);
        let end = Some(Event::DragEnd);
        assert_eq!(
            p.route(&press(LEFT), None, ctx_at(400.0, 20.0)),
            (false, end)
        );
        assert_eq!(p.route(&to(380.0), None, ctx_at(0.0, 30.0)), (false, None));
        assert_eq!(
            p.route(&release(LEFT), GAIN, ctx_at(0.0, 40.0)),
            (false, None)
        );
        held(&mut p);
        let empty = Some((B0, Target::Empty));
        assert_eq!(
            p.route(&press(LEFT), empty, ctx_at(120.0, 50.0)),
            (true, end)
        );
        assert_eq!(
            p.route(&release(LEFT), empty, ctx_at(0.0, 60.0)),
            (true, None)
        );
        held(&mut p);
        let solo = Some((B0, Target::Solo));
        let pressed = (true, Some(Event::SoloPress(B0)));
        assert_eq!(p.route(&press(LEFT), solo, ctx_at(103.0, 70.0)), pressed);
        // No value drag: the move is the held 🎧's sweep (issue #37), not a `Drag`.
        let moved = p.route(&to(80.0), None, ctx_at(0.0, 80.0));
        let swept = matches!(moved, (true, Some(Event::SoloMove { .. })));
        assert!(swept, "no drag: {moved:?}");
    }

    /// A wheel notch on a value → `Wheel` on that value (Shift: fine), captured; 20 px
    /// of touchpad scrolling is one notch; a horizontal scroll only keeps the band hovered. The
    /// event carries its time in whole ms, truncated.
    #[test]
    fn a_wheel_notch_on_a_value() {
        let mut p = Pointer::default();
        let wheel = |notches, fine, t_ms| {
            let (band, field) = (B0, Field::Gain);
            let e = Event::Wheel {
                band,
                field,
                notches,
                fine,
                t_ms,
            };
            (true, Some(e))
        };
        assert_eq!(
            p.route(&WHEEL, GAIN, ctx_at(0.0, 0.0)),
            wheel(1.0, false, 0)
        );
        let shift = Context {
            fine: true,
            ..ctx_at(0.0, 0.0)
        };
        assert_eq!(p.route(&WHEEL, GAIN, shift), wheel(1.0, true, 0));
        let late = p.route(&WHEEL, GAIN, ctx_at(0.0, 1_525.999));
        assert_eq!(late, wheel(1.0, false, 1_525), "1525.999 ms is 1525");
        let pixels = |x, y| mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Pixels { x, y },
        };
        let down = p.route(&pixels(0.0, -20.0), GAIN, ctx_at(0.0, 0.0));
        assert_eq!(down, wheel(-1.0, false, 0), "20 px of touchpad");
        let over = (true, Some(Event::Over(B0)));
        assert_eq!(p.route(&pixels(30.0, 0.0), GAIN, ctx_at(0.0, 0.0)), over);
    }

    /// #31: on the slope value a touchpad's fractions add up: eight 0.125-notch turns send one
    /// whole notch at the eighth and only keep the band hovered before (nothing reaches the
    /// host or the undo history); Shift carries its own; +0.5 then −0.5 sends nothing; half a
    /// notch on B0 does not carry to B1, nor back; a wheel on another value drops it; 2.5 px of
    /// touchpad (the box's 20 px a notch) is an eighth.
    #[test]
    fn row_31_slope_value_wheel_adds_fractions() {
        let mut p = Pointer::default();
        let slope = |band| Some((band, Target::Value(Field::Slope)));
        let lines = |y| mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0.0, y },
        };
        let pixels = |y| mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Pixels { x: 0.0, y },
        };
        let over = |band| (true, Some(Event::Over(band)));
        let step = |band, notches, fine| {
            let field = Field::Slope;
            let t_ms = 0;
            let e = Event::Wheel {
                band,
                field,
                notches,
                fine,
                t_ms,
            };
            (true, Some(e))
        };
        let shift = Context {
            fine: true,
            ..ctx_at(0.0, 0.0)
        };
        let plain = ctx_at(0.0, 0.0);
        for i in 0..7 {
            let got = p.route(&lines(0.125), slope(B0), plain);
            assert_eq!(got, over(B0), "turn {}", i + 1);
        }
        assert_eq!(
            p.route(&lines(0.125), slope(B0), plain),
            step(B0, 1.0, false)
        );
        for _ in 0..7 {
            assert_eq!(p.route(&pixels(2.5), slope(B0), shift), over(B0));
        }
        let eighth = p.route(&pixels(2.5), slope(B0), shift);
        assert_eq!(eighth, step(B0, 1.0, true), "Shift's own eighths");
        for y in [0.5, -0.5, 0.5] {
            assert_eq!(p.route(&lines(y), slope(B0), plain), over(B0), "{y}");
        }
        let b1 = b(1);
        assert_eq!(
            p.route(&lines(0.5), slope(b1), plain),
            over(b1),
            "B0's half"
        );
        assert_eq!(
            p.route(&lines(0.5), slope(B0), plain),
            over(B0),
            "B1's half"
        );
        assert_eq!(p.route(&lines(0.5), GAIN, plain), step_gain(0.5));
        assert_eq!(p.route(&lines(0.5), slope(B0), plain), over(B0), "dropped");
        assert_eq!(p.route(&lines(0.5), slope(B0), plain), step(B0, 1.0, false));
        // A wheel off the box drops it too.
        assert_eq!(p.route(&lines(0.5), slope(B0), plain), over(B0));
        assert_eq!(p.route(&lines(0.5), None, plain), (false, None));
        assert_eq!(
            p.route(&lines(0.5), slope(B0), plain),
            over(B0),
            "off the box"
        );
    }

    /// The gain value's proportional wheel: `notches` as they come.
    fn step_gain(notches: f32) -> (bool, Option<Event>) {
        let (band, field, fine, t_ms) = (B0, Field::Gain, false, 0);
        let e = Event::Wheel {
            band,
            field,
            notches,
            fine,
            t_ms,
        };
        (true, Some(e))
    }

    // ---- The band menu ---------------------------------------

    /// ⌄'s anchor in the gain-shape box (cell 713…720 / 133…137): its cell's left column, the row
    /// under its last one.
    const CHEVRON: Point = Point::new(713.0, 138.0);
    /// A slope menu anchor ([`slope_anchor`]'s place is checked in its own test).
    const SLOPE_AT: Point = Point::new(733.0, 138.0);

    /// The context of a press with ⌄'s anchor at [`CHEVRON`] and the slope menu's at
    /// [`SLOPE_AT`].
    fn menu_ctx() -> Context {
        Context {
            menu_at: CHEVRON,
            slope_at: SLOPE_AT,
            ..Context::default()
        }
    }

    fn menu(at: Point) -> Option<Event> {
        Some(Event::Menu { band: B0, at })
    }

    /// ⌄ opens the band menu (on the press INFERRED): a
    /// left press on ⌄ is the band menu at ⌄'s anchor, captured; its release, on ⌄, off the box or
    /// elsewhere on it, gives nothing more and is captured (the box took the press).
    #[test]
    fn a_left_press_on_the_chevron_opens_the_band_menu() {
        let chevron = Some((B0, Target::Menu));
        for off in [chevron, None, Some((B0, Target::Empty)), GAIN] {
            let mut p = Pointer::default();
            let down = p.route(&press(LEFT), chevron, menu_ctx());
            assert_eq!(down, (true, menu(CHEVRON)), "{off:?}");
            let up = p.route(&release(LEFT), off, menu_ctx());
            assert_eq!(up, (true, None), "released on {off:?}");
            assert_eq!((p.taken, p.passed), (0, 0), "{off:?}");
        }
    }

    /// Pointer traces (a right press and release on B2's frequency value open
    /// no menu and change nothing; with B1 selected the panel stays on band
    /// 1): a right press on every kind of target of a full-strength box only keeps the band
    /// hovered, as a middle press does — captured (the display beneath does not get it), its
    /// release owed and taken, no menu.
    // INFERRED: measured on the frequency value only; every other target the same.
    #[test]
    fn a_right_press_on_the_box_opens_nothing() {
        use Field::{Freq, Gain, Q, Slope};
        let targets = [
            Target::Power,
            Target::Solo,
            Target::Delete,
            Target::Value(Freq),
            Target::Value(Gain),
            Target::Value(Q),
            Target::Value(Slope),
            Target::Icon,
            Target::UpDown,
            Target::Menu,
            Target::Empty,
        ];
        let over = (true, Some(Event::Over(B0)));
        for t in targets {
            for off in [Some((B0, t)), None] {
                let mut p = Pointer::default();
                let on = Some((B0, t));
                assert_eq!(p.route(&press(RIGHT), on, menu_ctx()), over, "{t:?}");
                let up = p.route(&release(RIGHT), off, menu_ctx());
                assert_eq!(up, (true, None), "{t:?} released on {off:?}");
                assert_eq!((p.taken, p.passed), (0, 0), "{t:?}");
            }
        }
        let mut p = Pointer::default();
        let middle = mouse::Button::Middle;
        let on = Some((B0, Target::Menu));
        assert_eq!(p.route(&press(middle), on, menu_ctx()), over);
    }

    /// The slope value of band 1's box under the pointer.
    const SLOPE: Option<(BandId, Target)> = Some((B0, Target::Value(Field::Slope)));
    /// Band 1's ⇕ under the pointer.
    const UPDOWN: Option<(BandId, Target)> = Some((B0, Target::UpDown));

    /// [`menu_ctx`] at `t_ms`, the cursor at height `y`.
    fn slope_ctx(y: f32, t_ms: f64) -> Context {
        Context {
            y,
            t_ms,
            ..menu_ctx()
        }
    }

    /// Pointer traces (a click on the box's slope text (650, 243) opens a
    /// slope menu beside the box; a click on its ⇕ (686, 243) the same menu): a left press on
    /// the slope value or on ⇕ keeps the band hovered; its release there, the pointer 2 px from
    /// the press (below the value's 3 px drag threshold), is the slope menu at the anchor. Both
    /// captured; nothing owed afterwards.
    #[test]
    fn a_click_on_the_slope_value_or_its_updown_opens_the_slope_menu() {
        let over = (true, Some(Event::Over(B0)));
        let opens = (
            true,
            Some(Event::SlopeMenu {
                band: B0,
                at: SLOPE_AT,
                size: Size::ZERO,
            }),
        );
        for on in [SLOPE, UPDOWN] {
            let mut p = Pointer::default();
            let down = p.route(&press(LEFT), on, slope_ctx(243.0, 0.0));
            assert_eq!(down, over, "{on:?}");
            let moved = p.route(&to(241.0), on, slope_ctx(241.0, 40.0));
            assert_eq!(moved, (true, None), "{on:?}: 2 px");
            let up = p.route(&release(LEFT), on, slope_ctx(241.0, 90.0));
            assert_eq!(up, opens, "{on:?}");
            assert_eq!((p.taken, p.passed), (0, 0), "{on:?}");
        }
    }

    /// Only a click opens the slope menu. A press on the slope
    /// value moved 10 px (past the value's 3 px threshold) is the value's drag — its steps, then
    /// its end at the release on the value — and opens nothing; a press on the slope value or ⇕
    /// released off the box or on another place of it opens nothing; a click on any other place
    /// (the other values, the empty box) opens nothing, and one on the icon (the shape button)
    /// opens its shape picker; a wheel notch on the slope value is still the value's notch.
    #[test]
    fn only_a_click_opens_the_slope_menu() {
        let mut p = Pointer::default();
        p.route(&press(LEFT), SLOPE, slope_ctx(243.0, 0.0));
        let (taken, step) = p.route(&to(233.0), SLOPE, slope_ctx(233.0, 40.0));
        let drag = |e: &Event| {
            matches!(
                e,
                Event::Drag {
                    field: Field::Slope,
                    start: true,
                    ..
                }
            )
        };
        assert!(taken && step.as_ref().is_some_and(drag), "{step:?}");
        let up = p.route(&release(LEFT), SLOPE, slope_ctx(233.0, 90.0));
        assert_eq!(up, (true, Some(Event::DragEnd)), "a drag");
        let elsewhere = [
            None,
            Some((B0, Target::Empty)),
            Some((B0, Target::Value(Field::Q))),
        ];
        for on in [SLOPE, UPDOWN] {
            for off in elsewhere {
                let mut p = Pointer::default();
                p.route(&press(LEFT), on, slope_ctx(243.0, 0.0));
                let up = p.route(&release(LEFT), off, slope_ctx(243.0, 90.0));
                assert_eq!(up, (true, None), "{on:?} released on {off:?}");
            }
        }
        let others = [
            Target::Value(Field::Freq),
            Target::Value(Field::Q),
            Target::Icon,
            Target::Empty,
        ];
        for t in others {
            let mut p = Pointer::default();
            let on = Some((B0, t));
            p.route(&press(LEFT), on, slope_ctx(243.0, 0.0));
            let ctx = slope_ctx(243.0, 90.0);
            let up = p.route(&release(LEFT), on, ctx);
            let picker = Event::Picker {
                band: B0,
                size: ctx.size,
            };
            let opens = (t == Target::Icon).then_some(picker);
            assert_eq!(up, (true, opens), "{t:?}");
        }
        let mut p = Pointer::default();
        let (_, notch) = p.route(&WHEEL, SLOPE, slope_ctx(243.0, 0.0));
        let wheel = |e: &Event| {
            matches!(
                e,
                Event::Wheel {
                    field: Field::Slope,
                    ..
                }
            )
        };
        assert!(notch.as_ref().is_some_and(wheel), "{notch:?}");
    }

    /// A fading box (the draw layer gives `None` below α 1)
    /// opens no menu: neither press is captured nor gives an event, so the display gets both.
    #[test]
    fn a_fading_box_opens_no_menu() {
        let mut p = Pointer::default();
        for b in [LEFT, RIGHT] {
            assert_eq!(p.route(&press(b), None, menu_ctx()), (false, None), "{b:?}");
            assert_eq!(
                p.route(&release(b), None, menu_ctx()),
                (false, None),
                "{b:?}"
            );
        }
        assert_eq!((p.taken, p.passed), (0, 0));
    }

    /// The taken / passed bits balance for a left press on ⌄ and a right
    /// press on the box, with each other and with presses off the box, in every order of presses
    /// and releases: afterwards nothing is owed or held, and a right press on the box is taken
    /// again (opening nothing). On the way: a right press while ⌄ is held goes
    /// nowhere (rev 1 item 4), on the box or off it; a left press on ⌄ while a right press of the
    /// box is held opens the menu; a press that began off the box makes the box take nothing until
    /// its release; a right press the box took ends at the window's edge, so its later release is
    /// not taken.
    #[test]
    fn the_taken_and_passed_bits_balance_in_every_order() {
        let chevron = Some((B0, Target::Menu));
        let value = Some((B0, Target::Value(Field::Freq)));
        let over = Some(Event::Over(B0));
        let (l_down, l_up) = (press(LEFT), release(LEFT));
        let (r_down, r_up) = (press(RIGHT), release(RIGHT));
        type Step = (
            mouse::Event,
            Option<(BandId, Target)>,
            (bool, Option<Event>),
        );
        let sequences: [(&str, Vec<Step>); 12] = [
            (
                "⌄, right on the box, right up, left up",
                vec![
                    (l_down, chevron, (true, menu(CHEVRON))),
                    (r_down, value, (true, None)),
                    (r_up, value, (true, None)),
                    (l_up, chevron, (true, None)),
                ],
            ),
            (
                "⌄, right on the box, left up, right up",
                vec![
                    (l_down, chevron, (true, menu(CHEVRON))),
                    (r_down, value, (true, None)),
                    (l_up, None, (true, None)),
                    (r_up, None, (true, None)),
                ],
            ),
            (
                "⌄, right off the box, right up, left up",
                vec![
                    (l_down, chevron, (true, menu(CHEVRON))),
                    (r_down, None, (true, None)),
                    (r_up, None, (true, None)),
                    (l_up, None, (true, None)),
                ],
            ),
            (
                "⌄, right off the box, left up, right up",
                vec![
                    (l_down, chevron, (true, menu(CHEVRON))),
                    (r_down, None, (true, None)),
                    (l_up, chevron, (true, None)),
                    (r_up, None, (true, None)),
                ],
            ),
            // A right press on the box opens nothing (traced), so ⌄ still
            // opens the band menu while it is held.
            (
                "right on the box, ⌄, right up, left up",
                vec![
                    (r_down, value, (true, over)),
                    (l_down, chevron, (true, menu(CHEVRON))),
                    (r_up, None, (true, None)),
                    (l_up, None, (true, None)),
                ],
            ),
            (
                "right on the box, ⌄, left up, right up",
                vec![
                    (r_down, value, (true, over)),
                    (l_down, chevron, (true, menu(CHEVRON))),
                    (l_up, chevron, (true, None)),
                    (r_up, chevron, (true, None)),
                ],
            ),
            (
                "right on the box, left off it, right up, left up",
                vec![
                    (r_down, value, (true, over)),
                    (l_down, None, (false, None)),
                    (r_up, None, (true, None)),
                    (l_up, chevron, (false, None)),
                ],
            ),
            (
                "left off the box, right on it, left up, right up",
                vec![
                    (l_down, None, (false, None)),
                    (r_down, value, (false, None)),
                    (l_up, value, (false, None)),
                    (r_up, value, (false, None)),
                ],
            ),
            (
                "right off the box, ⌄, right up, left up",
                vec![
                    (r_down, None, (false, None)),
                    (l_down, chevron, (false, None)),
                    (r_up, chevron, (false, None)),
                    (l_up, chevron, (false, None)),
                ],
            ),
            (
                "⌄, the window's edge, left up off the window",
                vec![
                    (l_down, chevron, (true, menu(CHEVRON))),
                    (mouse::Event::CursorLeft, None, (false, None)),
                    (l_up, None, (true, None)),
                ],
            ),
            (
                "right on the box, the window's edge, right up",
                vec![
                    (r_down, value, (true, over)),
                    (mouse::Event::CursorLeft, None, (false, None)),
                    (r_up, value, (false, None)),
                ],
            ),
            (
                "⌄, right off the box, the window's edge, right up, left up",
                vec![
                    (l_down, chevron, (true, menu(CHEVRON))),
                    (r_down, None, (true, None)),
                    (mouse::Event::CursorLeft, None, (false, None)),
                    (r_up, None, (false, None)),
                    (l_up, None, (true, None)),
                ],
            ),
        ];
        for (name, steps) in sequences {
            let mut p = Pointer::default();
            for (i, (event, on, want)) in steps.into_iter().enumerate() {
                assert_eq!(p.route(&event, on, menu_ctx()), want, "{name}: step {i}");
            }
            assert_eq!((p.taken, p.passed), (0, 0), "{name}: balanced");
            assert!(p.takes(true), "{name}");
            let again = p.route(&r_down, value, menu_ctx());
            assert_eq!(again, (true, over), "{name}: a right press again");
            p.route(&r_up, None, menu_ctx());
        }
    }

    /// A right or middle press the box
    /// took ends at the window's edge, as on the display. After `CursorLeft` the box owes nothing:
    /// with the release lost, moves and wheel notches off the box go on (not captured), a move on
    /// the box is the box's again, and a release that comes later is not taken. A left press the
    /// box took (⌄) goes on through the leave: its moves stay the box's, its release is owed.
    #[test]
    fn a_right_or_middle_press_of_the_box_ends_at_the_windows_edge() {
        let left_window = mouse::Event::CursorLeft;
        let value = Some((B0, Target::Value(Field::Freq)));
        for b in [RIGHT, mouse::Button::Middle] {
            let mut p = Pointer::default();
            assert!(p.route(&press(b), value, menu_ctx()).0, "{b:?}: taken");
            assert_eq!(p.route(&left_window, None, menu_ctx()), (false, None));
            assert_eq!((p.taken, p.passed), (0, 0), "{b:?}: nothing owed");
            assert_eq!(p.route(&MOVED, None, menu_ctx()), (false, None), "{b:?}");
            assert_eq!(p.route(&WHEEL, None, menu_ctx()), (false, None), "{b:?}");
            let over = (true, Some(Event::Over(B0)));
            assert_eq!(
                p.route(&MOVED, value, menu_ctx()),
                over,
                "{b:?}: on the box"
            );
            let late = p.route(&release(b), value, menu_ctx());
            assert_eq!(late, (false, None), "{b:?}: the late release");
            assert_eq!((p.taken, p.passed), (0, 0), "{b:?}");
        }
        let mut p = Pointer::default();
        p.route(&press(LEFT), Some((B0, Target::Menu)), menu_ctx());
        p.route(&left_window, None, menu_ctx());
        assert_eq!(p.route(&MOVED, None, menu_ctx()), (true, None), "⌄ held");
        assert_eq!(p.route(&release(LEFT), None, menu_ctx()), (true, None));
        assert_eq!((p.taken, p.passed), (0, 0));
    }
}
