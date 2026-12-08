//! The display's interaction state machine: pure, no iced types.
//! [`handle`] turns an [`InputEvent`] into [`Action`]s; [`apply`] carries them out on the
//! [`EqState`] and, for parameter changes, through the [`ParamBackend`].
//!
//! It covers hit-testing, click selection and band creation by click, double-click
//! and Ctrl+click; dot drags ([`drag`]) and the wheel ([`wheel`]);
//! hover ([`hover`]) and selection by a band's coloured area;
//! the background press: nothing on the press, a click (create / deselect) on the release, the
//! lasso ([`lasso`]) on a drag; the right press's selection and
//! the wheel on a selection; a dot drag that goes on outside the
//! window ([`InputEvent::LeaveHeld`]); a press on the overall curve
//! dragged past the threshold, which creates a band and drags it ([`Mode::CurvePress`]);
//! the right press that opens the band or background menu
//! ([`Action::ContextMenu`]); the frequency scale's zoom, pan
//! and reset ([`zoom`], [`Mode::ScaleDrag`], [`Action::SetView`]); the shown dynamic band's
//! range handle and Free corner tabs ([`dynamics`], [`Mode::Dynamics`]). Keys
//! arrive with their tasks; the enums stay open for them.

#[cfg(test)]
mod bypass_product_tests;
pub mod clicks;
pub mod constants;
pub mod create;
pub mod drag;
pub mod dynamics;
#[cfg(test)]
mod dynamics_tests;
pub mod gain_q;
#[cfg(test)]
mod gain_q_gesture_tests;
pub mod hit;
pub mod hover;
pub mod lasso;
#[cfg(test)]
pub(crate) mod measured;
pub mod select;
pub mod wheel;
pub mod zoom;

use sauceeq_dsp::band::{BandId, BandParams};

use super::geometry::Point;
use super::layout::{FreqView, Layout};
use crate::backend::{BandParam, ParamBackend, ParamId, ParamValue};
use crate::model::state::LassoRect;
use crate::model::{EqState, Hover, apply_snapshot_through};

/// Modifier keys. `ctrl` is the platform's command key (Ctrl; Cmd on macOS).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// Shift.
    pub shift: bool,
    /// Ctrl / Cmd.
    pub ctrl: bool,
    /// Alt / Option.
    pub alt: bool,
}

/// Mouse buttons the display reacts to: Left; Right selects and opens the band or
/// background menu ([`Action::ContextMenu`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

/// Pointer input, in display pixel-index coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InputEvent {
    /// The pointer moved (with no button down it updates the hover) at `t_ms`,
    /// the display's clock as [`Scroll`](Self::Scroll)'s: a dot press that becomes a drag reads
    /// it (the dot drag's time rule, [`drag::travel_from`]).
    Move {
        pos: Point,
        mods: Modifiers,
        t_ms: u64,
    },
    /// A button went down at `t_ms` (the display's clock); `clicks` is 2 for the second press of
    /// a double-click, else 1.
    Press {
        button: Button,
        pos: Point,
        mods: Modifiers,
        clicks: u8,
        t_ms: u64,
    },
    /// A button went up.
    Release {
        button: Button,
        pos: Point,
        mods: Modifiers,
    },
    /// The wheel turned by `notches` (positive = up; a line is one notch, smooth pixels
    /// ÷ [`WHEEL_PX_PER_NOTCH`](constants::WHEEL_PX_PER_NOTCH)) at `t_ms`: whole milliseconds
    /// (truncated) since the display's first event, one clock for every event of the display
    /// (the wheel's acceleration, [`wheel::accel`]).
    Scroll {
        pos: Point,
        notches: f64,
        mods: Modifiers,
        t_ms: u64,
    },
    /// The pointer left the display with no left button held, or the held left button was
    /// released with no pointer position: whatever the left button was doing ends there
    /// ([`end_lost`]).
    Leave,
    /// The pointer left the window with the left button held. A dot drag
    /// goes on: the host keeps sending the window its moves, outside the display included, and
    /// its release while the button is held. Anything else ends as at a
    /// [`Leave`](Self::Leave), and the machine waits for the release ([`Mode::Ended`]).
    LeaveHeld,
}

/// What a position on the display is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// A band's dot.
    Node(BandId),
    /// A band's coloured area: selects like its dot, never drags it.
    Area(BandId),
    /// The overall (composite) curve.
    CompositeCurve,
    /// The empty display.
    Background,
    /// The frequency-label strip: its drag zooms and pans, its double-click resets ([`zoom`]).
    FreqScale,
    /// The range button, the output meter, the plot's last row, or off the plot.
    Control,
    /// The output meter's readout box while metering is on: its press resets
    /// the readout and the clip marks ([`Action::ResetMeter`]); otherwise a [`Target::Control`].
    MeterReadout,
}

/// Where the machine is between events.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Mode {
    /// No button down.
    #[default]
    Idle,
    /// The left button is down and has moved less than the drag threshold on both axes
    /// ([`drag::past_threshold`]); it went down at `t_ms` (the display's clock, which
    /// decides where a dot drag's travel counts from: [`drag::travel_from`]).
    PressPending {
        origin: Point,
        target: Target,
        mods: Modifiers,
        button: Button,
        t_ms: u64,
    },
    /// A press off the dots passed the drag threshold and does nothing until its release: an
    /// area, a control, an Alt press, a double-click's second press (on the scale from its press:
    /// the reset, [`zoom::reset`]), or a curve press that could create no band
    /// ([`Mode::CurvePress`]).
    Dragging { target: Target },
    /// A single left press on the overall curve without Alt:
    /// released below the drag threshold ([`drag::past_threshold`]) it is a click, which creates
    /// nothing; moved past it, it creates the band the curve zone gives at the press and drags it
    /// ([`curve_drag`]).
    CurvePress { origin: Point, mods: Modifiers },
    /// A dot drag, one host gesture until the left button is released.
    DragNode(drag::Drag),
    /// A first left press on the empty background, without Alt: nothing
    /// happened on the press. Released below the drag threshold ([`drag::past_threshold`]) it is
    /// a click and `click` is carried out at the release point (creation or
    /// deselect); moved past it, the lasso ([`lasso::allowed`]) or nothing.
    BackgroundPress {
        origin: Point,
        mods: Modifiers,
        click: BackgroundClick,
    },
    /// A lasso until the left button is released.
    Lasso(lasso::Lasso),
    /// A left press on the frequency scale (a zoom or pan
    /// drag) until its release: every move steps the drag's start rule and sets the view of the
    /// travels it holds ([`zoom::on_move`]).
    ScaleDrag(zoom::ScaleDrag),
    /// A left press on the shown dynamic band's range handle or a Free corner tab
    /// ([`dynamics`]) until its release: a click, a reset or a drag of its one parameter.
    Dynamics(dynamics::Gesture),
    /// The left button is still down, but its press ended when the pointer left the window
    /// ([`InputEvent::LeaveHeld`]): nothing until its release. No hover and no creation preview
    /// meanwhile, as while any press is held, also with the pointer on the panel, which lets the
    /// held button's moves through.
    Ended,
}

/// What a background click ([`Mode::BackgroundPress`]) does on its release, decided at its press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundClick {
    /// With a selection: only deselect.
    Deselect,
    /// Create the band the **release** point gives ([`create::on_background`]), made
    /// the only selection if `select`; without `select` nothing when the release point is in the
    /// clear band ([`hit::in_clear`]).
    Create { select: bool },
}

/// What the app must do.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Create a band (lowest free number) as one gesture; `select` makes it the only selection,
    /// otherwise nothing else changes (a single click adds it unselected).
    CreateBand {
        params: BandParams,
        dynamics: crate::backend::params::BandDynamics,
        select: bool,
    },
    /// [`EqState::select_only`].
    SelectOnly(BandId),
    /// [`EqState::toggle_select`].
    ToggleSelect(BandId),
    /// [`EqState::select_range`].
    SelectRange(BandId),
    /// [`EqState::clear_selection`].
    ClearSelection,
    /// Replaces the selection with these bands in this click order (the first is shown, the
    /// active band and the anchor): the lasso's live selection ([`lasso`]).
    SetSelection(Vec<BandId>),
    /// Sets [`EqState::lasso`], the rectangle drawn.
    SetLasso(Option<LassoRect>),
    /// Opens one host gesture on these parameters.
    BeginGesture(Vec<ParamId>),
    /// Adds these parameters to the open gesture, begun on the host before their first value:
    /// the wheel's Q during a dot drag ([`wheel::on_drag`]), or what a dot drag starts
    /// to move after a Ctrl change ([`drag::on_move`]). Not a new gesture: the app's
    /// undo gate keeps one undo state and the gesture's `EndGesture` ends them.
    ExtendGesture(Vec<ParamId>),
    /// Names parameters of the open gesture, begun in an earlier batch, that this batch's
    /// `SetBand`s of their bands write instead of [`CONTINUING`]'s (only the named ones), with no
    /// host begin: the slope menu's drag
    /// (`menus::Menus`), whose later moves and Escape set the slopes it began. The app's undo
    /// gate takes it only from the open gesture's owner and for parameters that gesture holds.
    ContinueGesture(Vec<ParamId>),
    /// Gives a band these values inside the open gesture; changed parameters reach the host.
    SetBand(BandId, BandParams),
    /// Gives a band these dynamics settings (clamped, `BandDynamics::clamp`) inside the open
    /// gesture: each of the nine that differs is written and reaches the host — among those a
    /// `BeginGesture` or a `ContinueGesture` of this batch named for the band; with none named,
    /// nothing (a continuing drag names its ids, so a host change to the others stays).
    SetDynamics(BandId, crate::backend::params::BandDynamics),
    /// Closes the gesture opened on these parameters.
    EndGesture(Vec<ParamId>),
    /// [`EqState::delete_bands`] as one host gesture (`Used` and `Enabled` false, ARCHITECTURE
    /// §3); the deleted bands leave the selection.
    DeleteBands(Vec<BandId>),
    /// Sets [`EqState::hover`].
    SetHover(Option<Hover>),
    /// Recomputes [`EqState::hover`] at `pos` after the actions before it changed the bands
    /// (`hover::at`; without its creation preview unless `preview`, [`Interaction`]'s rule; without
    /// its readout unless `readout`, i.e. no button is held).
    RefreshHover {
        layout: Layout,
        pos: Point,
        preview: bool,
        readout: bool,
    },
    /// Opens the right-click menu at `pos`: `band`'s menu for its dot, the
    /// background menu with `None`. Nothing in [`apply`]: the app opens it (`crate::menus::context`).
    ContextMenu { band: Option<BandId>, pos: Point },
    /// Sets [`EqState::view`], the frequency view every layout of the display is built with
    /// ([`zoom`]): UI-only, no host call, no undo state.
    SetView(FreqView),
    /// Resets the output meter's readout and clip marks.
    /// Nothing in [`apply`]: the app's meter does it; no host call, no undo state.
    ResetMeter,
    /// Opens the typed field of the band's frequency on its parameter box, its whole value
    /// selected: the second press of a double-click on the band's dot. Nothing in [`apply`]:
    /// the app opens it (`crate::entry::Place::Box`); no host call, no undo state.
    TypeFrequency(BandId),
}

/// The machine's state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Interaction {
    /// Current mode.
    pub mode: Mode,
    /// The band the last press or background click (on its release) created, if any: the second
    /// press of a double-click then creates nothing and selects it (one band per double-click).
    last_press_created: Option<BandId>,
    /// Right and Middle buttons held: no preview meanwhile (the left one is the mode).
    pub(crate) others_down: u8,
    /// Where the pointer was when the last background click created its band on the release,
    /// until the pointer moves [`GHOST_AFTER_CLICK_MOVE_PX`](constants::GHOST_AFTER_CLICK_MOVE_PX)
    /// from it, a press or a leave: no creation preview meanwhile.
    created_at: Option<Point>,
    /// Every parameter the held dot drag's host gesture has begun, in order: its `BeginGesture`'s
    /// list, then what an [`Action::ExtendGesture`] added — the wheel's Q
    /// ([`wheel::on_drag`]) or a parameter the drag starts to move after a Ctrl change (
    /// [`drag::on_move`]). Each is begun once and ended once, all at the drag's end
    /// ([`end_drag`]). Empty with no dot drag held.
    pub(crate) drag_begun: Vec<ParamId>,
    /// The `t_ms` of the last plain and the last Shift wheel notch that stepped a Q, over a band
    /// or during a dot drag, whatever band it was on: the interval the next notch of its kind
    /// accelerates by ([`wheel::accel`]).
    last_q_notch_ms: wheel::LastNotches,
    /// The selection in click order at the last left press: a double-click on a dot keeps the
    /// selection its first click narrowed ([`press`]).
    clicked_at_press: Vec<BandId>,
    /// The dynamic piece the pointer rests on with no button held ([`dynamics::grab`]'s rule).
    dyn_pointed: Option<dynamics::Grab>,
}

impl Interaction {
    /// Whether no button is held.
    fn idle(&self) -> bool {
        self.mode == Mode::Idle && self.others_down == 0
    }

    /// Whether the hover at `pos` may hold the creation preview: no button held (spec rule 2)
    /// and the pointer not still where a single-click creation left it.
    fn preview_at(&self, pos: Point) -> bool {
        let moved = |at: Point| at.distance(pos) >= constants::GHOST_AFTER_CLICK_MOVE_PX;
        self.idle() && self.created_at.is_none_or(moved)
    }

    /// Whether the hover may hold its readout: no button held, or only a left press on the
    /// background or the curve that has not become a drag ([`hover::readout_x`]).
    fn shows_readout(&self) -> bool {
        let press = matches!(
            self.mode,
            Mode::Idle | Mode::BackgroundPress { .. } | Mode::CurvePress { .. }
        );
        press && self.others_down == 0
    }

    /// The hover at `pos` given the buttons held: [`hover::at`], without its preview unless
    /// [`Self::preview_at`], and without its readout unless [`Self::shows_readout`].
    fn hover_at(&self, eq: &EqState, layout: &Layout, pos: Point) -> Option<Hover> {
        let hover = hover::at(eq, layout, pos)?;
        // A press on a dynamic piece's grab creates nothing: no creation preview there.
        let on_grab = pointed(eq, layout, pos).is_some();
        if self.preview_at(pos) && !on_grab {
            return Some(hover);
        }
        if !self.shows_readout() {
            return hover.while_held();
        }
        hover.without_preview()
    }

    /// What the held left press acts on (`press` decided it): its target, the background for a
    /// background press; none when no left press is held.
    fn pressed_target(&self) -> Option<Target> {
        match self.mode {
            Mode::PressPending { target, .. } => Some(target),
            Mode::BackgroundPress { .. } => Some(Target::Background),
            Mode::CurvePress { .. } => Some(Target::CompositeCurve),
            Mode::ScaleDrag(_) => Some(Target::FreqScale),
            _ => None,
        }
    }

    /// The band the held curve drag is drawing out of the summed curve:
    /// the anchor of a dot drag that [`curve_drag`] started — the band this press created
    /// (`last_press_created`, which every press takes) — and `None` otherwise: at rest, in any
    /// other mode, during a dot drag of an existing band, and after the release. A pure read
    /// (the app passes it to [`crate::graph::Display::drawn_out`]).
    #[must_use]
    pub fn drawing_out(&self) -> Option<BandId> {
        match &self.mode {
            Mode::DragNode(d) if self.last_press_created == Some(d.anchor) => Some(d.anchor),
            _ => None,
        }
    }

    /// The dynamic piece pointed at or held: the handle's pointed and dragged looks and the
    /// cursor ([`dynamics::Grab::cursor`]). A held press shows its piece; with another press
    /// held, none.
    #[must_use]
    pub fn dyn_pointer(&self) -> Option<dynamics::Pointer> {
        match &self.mode {
            Mode::Dynamics(g) => Some(dynamics::Pointer {
                grab: g.grab,
                held: true,
            }),
            Mode::Idle => self
                .dyn_pointed
                .map(|grab| dynamics::Pointer { grab, held: false }),
            _ => None,
        }
    }
}

/// Feeds `event` to the machine on the display `layout` showing `eq`.
pub fn handle(
    m: &mut Interaction,
    eq: &EqState,
    layout: &Layout,
    event: InputEvent,
) -> Vec<Action> {
    match event {
        InputEvent::Press {
            button,
            pos,
            mods,
            clicks,
            t_ms,
        } => {
            m.created_at = None;
            // Right/Middle presses never cancel a left press or drag; while one is held there is
            // no preview. A right press with no left press, drag or lasso held selects and opens
            // a menu ([`right_press`]).
            if button != Button::Left {
                let mut actions = if button == Button::Right && m.mode == Mode::Idle {
                    right_press(eq, layout, pos)
                } else {
                    Vec::new()
                };
                m.others_down = m.others_down.saturating_add(1);
                // The selection change moves no hover: the press is on a dot that is or becomes
                // selected, or off every dot.
                // A dot drag keeps its band hovered through the press, so its parameter display
                // stays (INFERRED — unmeasured).
                if !matches!(m.mode, Mode::DragNode(_)) {
                    actions.extend(set_hover(eq, m.hover_at(eq, layout, pos)));
                }
                return actions;
            }
            // A left press while one is held means its release was lost: end that press (close
            // its drag's gesture, drop its lasso), then handle this press as usual.
            let mut actions = end_lost(m);
            actions.extend(press(m, eq, layout, (pos, t_ms), mods, clicks));
            // The band the press acts on, as `press` decided (a double-click's
            // second press next to an older dot acts on the band its first press created,
            // `hit::as_selected`).
            let target = m.pressed_target().unwrap_or(Target::Background);
            let mut pressed = hover::while_pressed(eq, layout, pos, target);
            if m.shows_readout() {
                pressed = hover::with_readout(eq, layout, pos, pressed);
            }
            actions.extend(set_hover(eq, pressed));
            actions
        }
        // No button down: the hover (rule 1); a button down: the drag, as before. A move of
        // `GHOST_AFTER_CLICK_MOVE_PX` from where a click creation left the pointer ends its
        // no-preview spell.
        InputEvent::Move { pos, .. } if m.idle() => {
            if m.preview_at(pos) {
                m.created_at = None;
            }
            m.dyn_pointed = pointed(eq, layout, pos);
            set_hover(eq, m.hover_at(eq, layout, pos))
                .into_iter()
                .collect()
        }
        InputEvent::Move { pos, mods, t_ms } => match &mut m.mode {
            // Past the threshold (per axis) the drag starts, its travel counted from
            // the press or from this move by when it came ([`drag::travel_from`]); the modifiers
            // are this move's (the drag reads them live).
            Mode::PressPending {
                origin,
                target,
                t_ms: pressed_ms,
                ..
            } if drag::past_threshold(*origin, pos) => {
                let (origin, target) = (*origin, *target);
                if let Target::Node(band) = target {
                    let from = drag::travel_from((origin, *pressed_ms), (pos, t_ms));
                    let (d, actions) =
                        drag::start(eq, layout, band, (origin, from), pos, mods, eq.gain_q);
                    m.drag_begun = drag::params(&d);
                    m.mode = Mode::DragNode(d);
                    actions
                } else {
                    m.mode = Mode::Dragging { target };
                    Vec::new()
                }
            }
            // Past the threshold (per axis, as a dot press) a
            // curve press creates its band and drags it.
            Mode::CurvePress { origin, .. } if drag::past_threshold(*origin, pos) => {
                let origin = *origin;
                let actions = curve_drag(m, eq, layout, origin, pos, mods);
                // A creation drag hovers its band (no readout); one that creates nothing drops it.
                if actions.is_empty() {
                    drop_readout(eq).into_iter().collect()
                } else {
                    actions
                }
            }
            // Each move carries the modifiers held now (the display keeps
            // them from its `ModifiersChanged` events), so a change takes effect at the next move.
            Mode::DragNode(d) => drag::on_move(d, &mut m.drag_begun, layout, pos, mods),
            // Each move steps the start
            // rule F4 (`zoom.rs`): the zoom follows the travel from the press, from the first pixel
            // (h7a: ×2.00000 for 100 one-pixel steps), until the rule decides; a pan counts from
            // the move that decided it. No hover change, as in any held drag off the dots.
            Mode::ScaleDrag(d) => zoom::on_move(d, eq, pos),
            Mode::Dynamics(g) => dynamics::on_move(g, eq, layout, pos, mods),
            // Past the threshold (per axis) a
            // background press is a lasso (or nothing).
            Mode::BackgroundPress { origin, mods, .. } if drag::past_threshold(*origin, pos) => {
                let (origin, mods) = (*origin, *mods);
                if lasso::allowed(eq, mods) {
                    let (l, mut actions) = lasso::start(eq, layout, origin, pos);
                    m.mode = Mode::Lasso(l);
                    actions.extend(set_hover(eq, m.hover_at(eq, layout, pos)));
                    actions
                } else {
                    let target = Target::Background;
                    m.mode = Mode::Dragging { target };
                    drop_readout(eq).into_iter().collect()
                }
            }
            // A background or curve press below the threshold keeps the readout at the
            // pointer (no right or middle button held).
            Mode::BackgroundPress { .. } | Mode::CurvePress { .. } if m.others_down == 0 => {
                let hover = hover::with_readout(eq, layout, pos, eq.hover);
                set_hover(eq, hover).into_iter().collect()
            }
            Mode::Lasso(l) => {
                let mut actions = lasso::on_move(l, eq, layout, pos);
                // INFERRED: during the lasso the band under the pointer shows
                // its fill as a hover does (`lasso-curve-only-held`: B2's fill and box with the
                // pointer in B2's area; hover or lasso pre-highlight is UNVERIFIED).
                actions.extend(set_hover(eq, m.hover_at(eq, layout, pos)));
                actions
            }
            _ => Vec::new(),
        },
        // Only the left button's release ends its press or drag.
        // The hover is back from the band the press made or moved (`eq` already holds it).
        InputEvent::Release {
            button: Button::Left,
            pos,
            ..
        } => {
            // A dot press and a background press (as its move
            // arm) are clicks below the one per-axis threshold.
            let click = |origin: Point| !drag::past_threshold(origin, pos);
            let mut actions = match std::mem::take(&mut m.mode) {
                // An Alt click on a dot.
                Mode::PressPending {
                    origin,
                    target: Target::Node(band),
                    mods,
                    ..
                } if mods.alt && click(origin) => clicks::on_click(eq, band, mods),
                Mode::PressPending {
                    origin,
                    target: Target::Node(band) | Target::Area(band),
                    mods,
                    ..
                } if !mods.alt && click(origin) => select::on_click(eq, band, mods),
                Mode::DragNode(_) => vec![end_drag(m)],
                Mode::Dynamics(g) => dynamics::on_release(g, eq, pos),
                // A background click acts on its release
                // (measured: the selection, ring and panel stay while the
                // press is held, gone after release), and creates at the release point.
                // VERIFIED: released up to
                // 4 px from the press on each axis, the band is at the release point, both axes).
                Mode::BackgroundPress {
                    origin, click: c, ..
                } if click(origin) => {
                    let c = match c {
                        BackgroundClick::Deselect => vec![Action::ClearSelection],
                        // VERIFIED: 0
                        // bands, a single plain click 31 px below the flat curve creates nothing,
                        // 32 px and more below it creates; a Shift+click 24 px below creates
                        // nothing; a Ctrl+click and a double-click there create, selected. So a
                        // click that would add its band unselected creates nothing in the clear
                        // band (`hit::in_clear`): no action, no host call, nothing for the
                        // double-click's second press to select (it creates on its press).
                        // INFERRED: the release point decides (s1c's clicks were released where
                        // they were pressed); Ctrl+Shift as Ctrl.
                        BackgroundClick::Create { select: false }
                            if hit::in_clear(eq, layout, pos) =>
                        {
                            Vec::new()
                        }
                        BackgroundClick::Create { select } => {
                            create_action(eq, create::on_background(layout, pos), select)
                        }
                    };
                    let created = c.iter().any(|a| matches!(a, Action::CreateBand { .. }));
                    // `eq` is the state before `apply`: the band the click makes is the lowest
                    // free number; a second press of a double-click then selects it.
                    m.last_press_created = if created { eq.next_free_band() } else { None };
                    // No ghost under the pointer the click leaves (INFERRED). Also
                    // after a Ctrl / Shift+click creation (a hover test pins it).
                    // INFERRED: only a plain click was measured
                    m.created_at = created.then_some(pos);
                    c
                }
                // Measured (both repeats): a Ctrl-click on the flat drawn curve under global Bypass
                // ((664, 276), (580, 276)) creates B2 as the double click does — the zone band at
                // the pointer, 0.0 dB, Q 1, selected (`create::on_curve_double`). INFERRED: on the
                // release, at the release point (as a background click); the same on
                // the shaped curve unbypassed and with Shift (not traced).
                Mode::CurvePress { origin, mods } if mods.ctrl && click(origin) => {
                    let c = create_action(eq, create::on_curve_double(layout, pos), true);
                    let created = !c.is_empty();
                    m.last_press_created = if created { eq.next_free_band() } else { None };
                    m.created_at = created.then_some(pos);
                    c
                }
                Mode::Lasso(_) => lasso::end(),
                _ => Vec::new(),
            };
            // A click that changed or made a band may have put a dot under the pointer, and a
            // deselect changes which dot wins there: the hover once applied.
            let refresh = |a: &Action| {
                matches!(
                    a,
                    Action::SetBand(..) | Action::CreateBand { .. } | Action::ClearSelection
                )
            };
            m.dyn_pointed = pointed(eq, layout, pos);
            if actions.iter().any(refresh) {
                actions.push(refresh_hover(m, layout, pos));
            } else {
                actions.extend(set_hover(eq, m.hover_at(eq, layout, pos)));
            }
            actions
        }
        InputEvent::Release { pos, .. } => {
            m.others_down = m.others_down.saturating_sub(1);
            set_hover(eq, m.hover_at(eq, layout, pos))
                .into_iter()
                .collect()
        }
        // During a dot drag the wheel belongs to the drag, wherever the pointer is
        // ([`wheel::on_drag`]). During a lasso nothing (INFERRED). Otherwise the band
        // under the pointer; the hover follows the band the wheel changed (rev 2 item 4). The
        // display forwards a wheel off the window only while the left button is held, for the
        // drag: anything else does nothing there. Both read and update
        // the time of the last plain Q notch ([`wheel::accel`]); a wheel that reaches
        // neither leaves it.
        InputEvent::Scroll {
            pos,
            notches,
            mods,
            t_ms,
        } => match &mut m.mode {
            Mode::DragNode(d) => {
                let begun = &mut m.drag_begun;
                let turn = wheel::Turn::new(notches, mods, t_ms, &mut m.last_q_notch_ms);
                wheel::on_drag(d, begun, layout, turn)
            }
            // The scale drag ignores the wheel and goes on.
            Mode::Lasso(_) | Mode::ScaleDrag(_) | Mode::Dynamics(_) => Vec::new(),
            _ if !on_window(layout, pos) => Vec::new(),
            // INFERRED: the wheel on the frequency scale does nothing (still
            // unmeasured); a dot over the strip keeps it, as it keeps a press (`hit::hit`).
            _ if hit::hit(eq, layout, pos) == Target::FreqScale => Vec::new(),
            _ => {
                let turn = wheel::Turn::new(notches, mods, t_ms, &mut m.last_q_notch_ms);
                let mut actions = wheel::on_scroll(eq, layout, pos, turn, eq.gain_q);
                if !actions.is_empty() {
                    let (layout, preview) = (*layout, m.preview_at(pos));
                    let readout = m.shows_readout();
                    actions.push(Action::RefreshHover {
                        layout,
                        pos,
                        preview,
                        readout,
                    });
                }
                actions
            }
        },
        // VERIFIED: the pointer leaving the window does
        // not end a dot drag. Its later moves (outside the display, negative positions included)
        // keep driving it, coming back inside is more of the same drag (one gesture, one undo
        // state) and the left release ends it wherever the pointer is. The dragged band keeps its
        // hover: its box and fill show with the pointer 60 px above the window.
        // Right / Middle as at a Leave.
        // VERIFIED (zoom traces; a scale drag
        // leaving the window): neither does it end a scale drag. The inverse drag ran from (x, 678) to y 778,
        // 66 px below the 712 px window, and the view returned to the full view: the moves outside
        // keep setting the view and the release ends the drag. It
        // has no hover to keep (none during the drag, `pressed_target`). What ends it then: its
        // release anywhere, a `Leave`, the next left press, Undo / Redo. A release lost outside
        // leaves the view following the bare pointer until the next press (as a dot drag;
        // as measured).
        InputEvent::LeaveHeld if held_outside(&m.mode) => {
            m.others_down = 0;
            m.created_at = None;
            Vec::new()
        }
        // A press that leaves the display is no longer a click (a background press creates and
        // deselects nothing); a drag ends there, and a lasso, whose selection stays. With the left
        // button held (LeaveHeld) the same for everything but a dot drag and a scale drag, and the
        // machine waits for that button's release ([`Mode::Ended`]). A scale drag ended by a
        // Leave (no button held: the release came with no position) keeps its view.
        // UNVERIFIED: whether a lasso goes on outside the window (not
        // measured); it ends at the window edge.
        InputEvent::Leave | InputEvent::LeaveHeld => {
            m.others_down = 0;
            m.created_at = None;
            m.dyn_pointed = None;
            let mut actions = end_lost(m);
            if event == InputEvent::LeaveHeld {
                m.mode = Mode::Ended;
            }
            actions.extend(set_hover(eq, None));
            actions
        }
    }
}

/// Ends whatever the left button was doing without a click: closes a dot drag's gesture,
/// drops a lasso's rectangle (its selection stays); the machine is Idle afterwards. The app also
/// drops a press whose release was lost with it before Undo / Redo.
pub fn end_lost(m: &mut Interaction) -> Vec<Action> {
    match std::mem::take(&mut m.mode) {
        Mode::DragNode(_) => vec![end_drag(m)],
        Mode::Lasso(_) => lasso::end(),
        Mode::Dynamics(g) => dynamics::end(g),
        _ => Vec::new(),
    }
}

/// Whether the held left press in `mode` goes on while the pointer is outside the window: a dot
/// drag, a scale drag, and a dynamic piece's drag (past its threshold).
fn held_outside(mode: &Mode) -> bool {
    match mode {
        Mode::DragNode(_) | Mode::ScaleDrag(_) => true,
        Mode::Dynamics(g) => g.dragging(),
        _ => false,
    }
}

/// The dynamic piece a press at `pos` would take ([`dynamics::grab`] on the press's target): the
/// Graph's own check, which the range menu's layer and the range button's hint ask too.
pub(crate) fn pointed(eq: &EqState, layout: &Layout, pos: Point) -> Option<dynamics::Grab> {
    dynamics::grab(eq, layout, pos, hit::press_target(eq, layout, pos, 1))
}

/// The `EndGesture` of the dot drag that has left the machine: every parameter its gesture began
/// ([`Interaction::drag_begun`]: its begin list, the wheel's Q, what a Ctrl change added), each
/// ended once, in the order they were begun.
fn end_drag(m: &mut Interaction) -> Action {
    Action::EndGesture(std::mem::take(&mut m.drag_begun))
}

/// Whether `pos` lies on the window `layout` was built for (the display's bounds: the plot and
/// the bottom strip), as the display's own test for forwarding a wheel with no button held.
pub(crate) fn on_window(layout: &Layout, pos: Point) -> bool {
    let window = layout.window();
    let (width, height) = (f64::from(window.width), f64::from(window.height));
    (0.0..width).contains(&pos.x) && (0.0..height).contains(&pos.y)
}

/// [`Action::SetHover`] when `hover` differs from the current one.
fn set_hover(eq: &EqState, hover: Option<Hover>) -> Option<Action> {
    (eq.hover != hover).then_some(Action::SetHover(hover))
}

/// [`set_hover`] without the readout: a held press that became a drag drops it.
fn drop_readout(eq: &EqState) -> Option<Action> {
    set_hover(eq, eq.hover.and_then(Hover::while_held))
}

/// What a right press at `pos` does, the machine Idle: the
/// selection, then the menu it opens ([`Action::ContextMenu`]). On an unselected dot that band
/// alone and its band menu; on a selected dot the selection as it is and that band's menu; on the
/// background none selected and the background menu; on a band's area or the overall curve the
/// selection as it is and the background menu; on the frequency scale, a control or a bottom
/// corner nothing. Like a left click's selection it records no undo state (it changes
/// no parameter).
// VERIFIED (the right-click selected B2, nothing selected before, and
// its band menu opened; the right-click off every band
// deselected B2 and the background menu opened). With a modifier held: UNVERIFIED, the same as
// without. Press vs release: INFERRED, the range drop-down's press; untraced.
// INFERRED: a dot that is already selected keeps the whole selection — the manual ("copy
// any band or selection of bands by right-clicking on a curve dot") needs it to survive → sweep S2.
// INFERRED: a band's area and the overall curve open the background menu and keep the
// selection (not captured) → sweep S2.
fn right_press(eq: &EqState, layout: &Layout, pos: Point) -> Vec<Action> {
    // The grip's corner takes every press as a control
    // (`hit::in_corner`; the bottom-left one is gone): a right press there opens and
    // selects nothing, a dot beneath included.
    if hit::in_corner(layout, pos) {
        return Vec::new();
    }
    let menu = |band| Action::ContextMenu { band, pos };
    match hit::hit(eq, layout, pos) {
        Target::Node(band) => band_menu(eq, band, pos),
        Target::Background if !eq.selection.is_empty() => {
            vec![Action::ClearSelection, menu(None)]
        }
        Target::Background | Target::Area(_) | Target::CompositeCurve => vec![menu(None)],
        Target::FreqScale | Target::Control | Target::MeterReadout => Vec::new(),
    }
}

/// [`right_press`] on `band`'s dot: that band alone if it is not selected, else the selection as
/// it is, then its band menu at `pos`. The parameter box's ⌄ and right press open the menu by
/// this rule too.
#[must_use]
pub fn band_menu(eq: &EqState, band: BandId, pos: Point) -> Vec<Action> {
    let menu = Action::ContextMenu {
        band: Some(band),
        pos,
    };
    if eq.selection.contains(band) {
        vec![menu]
    } else {
        vec![Action::SelectOnly(band), menu]
    }
}

/// A double-click on `band`'s dot whose first click left `band` the only selection (a plain click
/// on a selected dot, [`select::on_click`]) while the selection at its first press, `before` in
/// click order, held `band` and others: that selection back, in its click order (the shown band
/// first), so a typed value applies to it as from the band controls. Nothing otherwise.
fn keep_selection(eq: &EqState, before: &[BandId], band: BandId) -> Vec<Action> {
    let before: Vec<BandId> = before.iter().copied().filter(|&b| eq.is_used(b)).collect();
    if !before.contains(&band) || eq.selection.clicked() == before.as_slice() {
        return Vec::new();
    }
    let mut actions = vec![Action::SelectOnly(before[0])];
    actions.extend(before[1..].iter().map(|&b| Action::ToggleSelect(b)));
    actions
}

/// Whether a single background click with `mods` deselects rather than creates: a
/// selection, no Ctrl (Ctrl creates) and no Alt (Alt: nothing).
fn click_deselects(eq: &EqState, mods: Modifiers) -> bool {
    !mods.ctrl && !mods.alt && !eq.selection.is_empty()
}

/// The hover recomputed at `pos` after a click's actions changed the bands or the selection (a
/// dot may be under the pointer now, or another dot wins there), as the machine `m` allows it.
fn refresh_hover(m: &Interaction, layout: &Layout, pos: Point) -> Action {
    Action::RefreshHover {
        layout: *layout,
        pos,
        preview: m.preview_at(pos),
        readout: m.idle(),
    }
}

/// A left press at `pos`, the machine Idle.
fn press(
    m: &mut Interaction,
    eq: &EqState,
    layout: &Layout,
    (pos, t_ms): (Point, u64),
    mods: Modifiers,
    clicks: u8,
) -> Vec<Action> {
    let first_created = m.last_press_created.take();
    let clicked_before =
        std::mem::replace(&mut m.clicked_at_press, eq.selection.clicked().to_vec());
    // A double-click's second press in a band area acts as on the background, and its release
    // selects nothing (`hit::press_target`).
    let target = hit::press_target(eq, layout, pos, clicks);
    let double = clicks >= 2;
    if let Some(band) = first_created.filter(|_| double) {
        return second_press(m, eq, layout, (pos, t_ms), mods, band, target);
    }
    // The shown dynamic band's handle or a corner tab over the summed curve, an area or the
    // background takes the press ([`dynamics`]); its click acts on `target`.
    if let Some(grab) = dynamics::grab(eq, layout, pos, target) {
        let (g, actions) = dynamics::press(eq, grab, pos, (target, mods, clicks));
        m.mode = Mode::Dynamics(g);
        return actions;
    }
    // The second press of a double-click on a dot opens the band's frequency field on its box,
    // the whole value selected; that press then drags nothing, and its release selects
    // nothing more. With Alt the double-click stays two Alt clicks ([`clicks`]).
    if let Target::Node(band) = target
        && double
        && !mods.alt
    {
        m.mode = Mode::Dragging { target };
        let mut actions = keep_selection(eq, &clicked_before, band);
        actions.push(Action::TypeFrequency(band));
        return actions;
    }
    // A press on the frequency scale is its drag; the
    // second press of a double-click there returns the full view. Neither changes the selection.
    // INFERRED: with any modifier the same (unmeasured); the second press's own drag
    // does nothing (as a double-click's second press on the curve).
    if target == Target::FreqScale {
        if double {
            m.mode = Mode::Dragging { target };
            return zoom::reset(eq);
        }
        m.mode = Mode::ScaleDrag(zoom::start(layout, pos));
        return Vec::new();
    }
    // A press on the readout resets it and the clip marks (clips §4);
    // the press then does nothing until its release, as on a control. INFERRED: with any
    // modifier and on a double-click's second press the same (unmeasured) — except when the
    // double-click's first press created a band: the `second_press` branch above wins, its second
    // press selects that band and resets nothing (`app/meter_tests.rs`).
    if target == Target::MeterReadout {
        m.mode = Mode::PressPending {
            origin: pos,
            target,
            mods,
            button: Button::Left,
            t_ms,
        };
        return vec![Action::ResetMeter];
    }
    // Alt (+Shift) creation is dynamic/spectral (extended): never a normal band. Alt
    // on a dot: a constrained drag, or on release a click ([`clicks`]), so the press
    // selects nothing. Either way the press is held (its moves are no hover moves).
    m.mode = Mode::PressPending {
        origin: pos,
        target,
        mods,
        button: Button::Left,
        t_ms,
    };
    if mods.alt {
        return Vec::new();
    }
    let deselect = !double && click_deselects(eq, mods);
    // A plain single click adds its band unselected (measured,
    // on an empty display too). A double-click whose first press created
    // nothing (it deselected, or selected a band area) selects its band.
    // VERIFIED: a Shift+click with nothing selected adds the
    // band a plain click adds, unselected; with a selection a Shift+click only deselects, as a
    // plain click (`deselect`; INFERRED, unmeasured → harness).
    // UNVERIFIED — a Ctrl (or Ctrl+Shift) creation selects the new band (§1, §5).
    let select = double || mods.ctrl;
    // A first press on the background does nothing yet.
    // Its click (with a selection it only deselects; otherwise, or with
    // Ctrl, it creates, at the release point) waits for the release; a drag is the
    // lasso (measured: no band while
    // held).
    if target == Target::Background && !double {
        let click = if deselect {
            BackgroundClick::Deselect
        } else {
            BackgroundClick::Create { select }
        };
        m.mode = Mode::BackgroundPress {
            origin: pos,
            mods,
            click,
        };
        return Vec::new();
    }
    // A single press on the overall curve waits for a drag, which creates
    // ([`curve_drag`]); its click creates nothing (measured). A double-click's
    // second press creates on the press (below) and its drag does nothing.
    if target == Target::CompositeCurve && !double {
        m.mode = Mode::CurvePress { origin: pos, mods };
    }
    let actions = match target {
        // A band's coloured area selects as its dot does (a drag from it: nothing).
        Target::Node(band) | Target::Area(band) => select::on_press(eq, band, mods),
        // The second press of a double-click whose first created nothing
        // creates on the press, the new band the only selection (unchanged).
        Target::Background => create_action(eq, create::on_background(layout, pos), select),
        // On the curve only a double-click creates. A single click with a
        // selection deselects as on the background (INFERRED).
        Target::CompositeCurve if deselect => vec![Action::ClearSelection],
        Target::CompositeCurve if double => {
            create_action(eq, create::on_curve_double(layout, pos), select)
        }
        _ => Vec::new(),
    };
    // `eq` is the state before `apply`: the band a creation makes is the lowest free number.
    let created = actions
        .iter()
        .any(|a| matches!(a, Action::CreateBand { .. }));
    m.last_press_created = if created { eq.next_free_band() } else { None };
    actions
}

/// The curve press at `origin` passed the drag threshold at `pos` with `mods` held.
/// In one action batch: the band the curve zone gives at the
/// pointer of this event, with the Q law of the bands in use ([`create::on_curve_drag`]),
/// is created as the only selection, its dot drag starts with the full
/// travel from the press ([`drag::start_created`]), and it is hovered; the machine is then in that
/// dot drag, which goes on as any other (release = its `EndGesture`). The new band, selected and
/// hovered, with its curve, dot, panel and parameter display, is the "small preview" (no drawing
/// of its own). With Alt held now (Alt creation is extended, never a normal band; a
/// press with Alt never becomes a curve press), or all 24 bands used, nothing happens
/// until the release.
// VERIFIED: press on the flat curve, 60 px up →
// the curve-zone shape at the pointer, +3.24 dB (High Cut: Q 1.490), only selection after release.
// VERIFIED (the frequency law of the curve drag):
// created at this event's pointer, 0 dB, then moved by
// the travel from the press, so its x is the pointer x plus the x travel at this event.
// On an older version (video): the band exists, selected, from the first frame of the
// drag, the earlier selection dropped; during the drag UNVERIFIED.
// INFERRED: from the threshold the new band shows as a hovered, dragged dot (its
// parameter display and fill), as on the older version; a sweep would settle it.
// INFERRED: the creation and its drag are one undo state (this batch opens the
// gesture in the app's `UndoGate`, the release closes it); the measured count is still open.
// Ctrl / Shift are read at the threshold, as a dot drag reads them (`drag::start`), and live
// afterwards as in any dot drag, Alt too ([`drag::on_move`]).
// INFERRED: a modifier pressed or released during a creation drag acts as
// during a dot drag (only dot drags measured) → H1.
// UNVERIFIED: with 24 bands nothing happens, as for a click.
fn curve_drag(
    m: &mut Interaction,
    eq: &EqState,
    layout: &Layout,
    origin: Point,
    pos: Point,
    mods: Modifiers,
) -> Vec<Action> {
    let free = eq.next_free_band().filter(|_| !mods.alt);
    let Some(band) = free else {
        let target = Target::CompositeCurve;
        m.mode = Mode::Dragging { target };
        return Vec::new();
    };
    let freqs = eq.used_bands().into_iter();
    let freqs = freqs.map(|b| eq.snapshot.band(b).params.freq_hz);
    let params = create::on_curve_drag(layout, pos.x, freqs);
    let (d, start) = drag::start_created(layout, band, params, origin, pos, mods, eq.gain_q);
    m.drag_begun = drag::params(&d);
    m.mode = Mode::DragNode(d);
    // A paired press right after the release acts on this band, as after a click's creation: it
    // creates no second band (INFERRED — unmeasured).
    m.last_press_created = Some(band);
    let mut actions = vec![Action::CreateBand {
        params,
        dynamics: crate::backend::params::BandDynamics::default(),
        select: true,
    }];
    actions.extend(start);
    actions.push(Action::SetHover(Some(Hover::band(band))));
    actions
}

/// The second press of a double-click whose first press created `band`, at `pos` on `target`.
///
/// The first press was a single press and added `band` unselected; the
/// second creates nothing and makes `band` the only selection, which opens the panel
/// (measured: ring and panel 0.9 s after the
/// double-click; §5: the earlier selection is dropped). The press is then hit-tested with
/// `band` selected, as when the first press selected it: on `band`'s dot it is `band`'s even
/// where another dot is nearer, so its release and a drag act on `band`; elsewhere it keeps its
/// target, and on another dot it selects that band as any press on an unselected dot does.
fn second_press(
    m: &mut Interaction,
    eq: &EqState,
    layout: &Layout,
    (pos, t_ms): (Point, u64),
    mods: Modifiers,
    band: BandId,
    target: Target,
) -> Vec<Action> {
    let target = hit::as_selected(eq, layout, pos, band, target);
    m.mode = Mode::PressPending {
        origin: pos,
        target,
        mods,
        button: Button::Left,
        t_ms,
    };
    let mut actions = vec![Action::SelectOnly(band)];
    if let Target::Node(other) = target
        && other != band
        && !mods.alt
    {
        actions.extend(select::on_press(eq, other, mods));
    }
    actions
}

/// Creation of `params`, made the only selection if `select` ([`press`] decides by gesture);
/// nothing when all 24 bands exist.
fn create_action(eq: &EqState, params: BandParams, select: bool) -> Vec<Action> {
    // UNVERIFIED — what a 25th band does is unknown:
    // nothing happens.
    if eq.next_free_band().is_none() {
        return Vec::new();
    }
    vec![Action::CreateBand {
        params,
        dynamics: crate::backend::params::BandDynamics::default(),
        select,
    }]
}

/// Carries out `actions` in order. Each creation reaches the host as one gesture (begin every
/// changed parameter → set → end, ARCHITECTURE §6), a drag, wheel step or click as the gesture
/// its Begin/End actions bracket; selection is UI-only. Undo states are the caller's (the app's
/// `UndoGate` records what each call changed).
pub fn apply(actions: &[Action], eq: &mut EqState, backend: &dyn ParamBackend) {
    // Parameters a gesture opened in this batch: what its `SetBand`s may change.
    let mut open: Vec<ParamId> = Vec::new();
    for action in actions.iter().cloned() {
        match action {
            Action::CreateBand {
                params,
                dynamics,
                select,
            } => {
                let before = eq.snapshot.clone();
                if let Some(band) = eq.create_band_with(params, dynamics) {
                    apply_snapshot_through(backend, &before, &eq.snapshot);
                    if select {
                        eq.select_only(band);
                    }
                }
            }
            Action::SelectOnly(band) => eq.select_only(band),
            Action::ToggleSelect(band) => eq.toggle_select(band),
            Action::SelectRange(band) => eq.select_range(band),
            Action::ClearSelection => eq.clear_selection(),
            Action::SetSelection(mut clicked) => {
                clicked.retain(|&b| eq.is_used(b));
                eq.selection.set_clicked(&clicked);
                eq.active_band = clicked.first().copied();
            }
            Action::SetLasso(rect) => eq.lasso = rect,
            Action::BeginGesture(ids) => {
                ids.iter().for_each(|&p| backend.begin_edit(p));
                open.extend(ids);
            }
            // An extension joins a gesture opened in an earlier batch (a dot drag's): begun on the
            // host, it narrows nothing, so the batch's `SetBand` still writes every field that
            // gesture moves ([`CONTINUING`]) — a move that turns on Ctrl also moves the frequency.
            Action::ExtendGesture(ids) => ids.iter().for_each(|&p| backend.begin_edit(p)),
            // Already begun on the host: names what this batch's `SetBand`s of those bands write.
            Action::ContinueGesture(ids) => open.extend(ids),
            Action::SetBand(band, to) => set_band(eq, backend, band, &to, &open),
            Action::SetDynamics(band, to) => set_dynamics(eq, backend, band, to, &open),
            Action::EndGesture(ids) => {
                open.retain(|p| !ids.contains(p));
                ids.into_iter().for_each(|p| backend.end_edit(p));
            }
            Action::DeleteBands(bands) => {
                let before = eq.snapshot.clone();
                eq.delete_bands(&bands);
                apply_snapshot_through(backend, &before, &eq.snapshot);
            }
            Action::SetHover(hover) => eq.hover = hover,
            Action::RefreshHover {
                layout,
                pos,
                preview,
                readout,
            } => {
                let hover = hover::at(eq, &layout, pos);
                let preview = preview && pointed(eq, &layout, pos).is_none();
                eq.hover = match (preview, readout) {
                    (true, _) => hover,
                    (false, true) => hover.and_then(Hover::without_preview),
                    (false, false) => hover.and_then(Hover::while_held),
                };
            }
            // The app opens the menu (`crate::menus::context::opening`).
            Action::ContextMenu { .. } | Action::ResetMeter | Action::TypeFrequency(_) => {}
            Action::SetView(view) => eq.view = view,
        }
    }
}

/// [`Action::SetDynamics`]: each of `band`'s ten dynamics ids whose value in `to` (clamped)
/// differs from the current one is written and sent — among the ids of `band` this batch named
/// (`open`: its `BeginGesture` or `ContinueGesture`); none when it named none of them, so nothing
/// is sent outside a gesture and a host change to an id the gesture does not hold stays.
fn set_dynamics(
    eq: &mut EqState,
    backend: &dyn ParamBackend,
    band: BandId,
    to: crate::backend::params::BandDynamics,
    open: &[ParamId],
) {
    let to = to.clamp();
    let named = |bp: BandParam| open.contains(&ParamId::Band(band, bp));
    let values = [
        (BandParam::Dynamic, ParamValue::Bool(to.on)),
        (BandParam::Auto, ParamValue::Bool(to.auto)),
        (BandParam::Range, ParamValue::Float(to.range_db)),
        (BandParam::Threshold, ParamValue::Float(to.threshold_db)),
        (BandParam::Attack, ParamValue::Float(to.attack_pct)),
        (BandParam::Release, ParamValue::Float(to.release_pct)),
        (BandParam::DetFree, ParamValue::Bool(to.free)),
        (BandParam::DetLow, ParamValue::Float(to.low_hz)),
        (BandParam::DetHigh, ParamValue::Float(to.high_hz)),
        (BandParam::Sidechain, ParamValue::Bool(to.sidechain)),
    ];
    for (bp, new) in values.into_iter().filter(|&(bp, _)| named(bp)) {
        let p = ParamId::Band(band, bp);
        if !eq.snapshot.get(p).same_as(new) && eq.snapshot.set(p, new) {
            backend.set(p, new);
        }
    }
}

/// What a `SetBand` of a gesture opened in an earlier batch may change: such a gesture is a dot
/// drag or a knob turn (`drag::params`), which only move frequency, gain and Q.
const CONTINUING: [BandParam; 3] = [BandParam::Freq, BandParam::Gain, BandParam::Q];

/// [`Action::SetBand`]: each field of `to` that differs (bit for bit) from `band`'s current
/// value is written and sent, among the fields of `band` a `BeginGesture` of this batch opened
/// (`open`; with none, [`CONTINUING`], also after an `ExtendGesture`). Every other field keeps
/// its current value, so a host change to it during the gesture stays and nothing
/// is sent outside a gesture.
fn set_band(
    eq: &mut EqState,
    backend: &dyn ParamBackend,
    band: BandId,
    to: &BandParams,
    open: &[ParamId],
) {
    let named: Vec<BandParam> = open
        .iter()
        .filter_map(|&p| match p {
            ParamId::Band(b, bp) if b == band => Some(bp),
            _ => None,
        })
        .collect();
    let fields: &[BandParam] = if named.is_empty() {
        &CONTINUING
    } else {
        &named
    };
    let values = [
        (BandParam::Enabled, ParamValue::Bool(to.enabled)),
        (BandParam::Shape, ParamValue::Shape(to.shape)),
        (BandParam::Slope, ParamValue::Slope(to.slope)),
        (BandParam::Freq, ParamValue::Float(to.freq_hz)),
        (BandParam::Gain, ParamValue::Float(to.gain_db)),
        (BandParam::Q, ParamValue::Float(to.q)),
    ];
    for (bp, new) in values.into_iter().filter(|(bp, _)| fields.contains(bp)) {
        let p = ParamId::Band(band, bp);
        if !eq.snapshot.get(p).same_as(new) && eq.snapshot.set(p, new) {
            backend.set(p, new);
        }
    }
}
