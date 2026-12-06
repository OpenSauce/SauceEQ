//! The editor's close ([`SauceApp::close_editor`], also run by `Drop for SauceApp`) ends every
//! drag still open, through `SauceApp::update` on a mock backend.
//!
//! The rules pinned here (issue #18):
//! - for each surface — a dot drag, a panel knob turn, the box's value drag, the bar's output-gain
//!   drag, the bar's Depth drag, the output drawer's knob and Depth drags, the slope menu's row
//!   drag — a drag held when the window closes is ended: every parameter it began gets exactly
//!   one `End`, after its last `Set`, and the call list is bracketed; the drag is one undo step,
//!   whose Undo gives back the values from before it; a second close and the drop after it send
//!   nothing more;
//! - nothing open: the close sends nothing;
//! - a drag whose values came back to where they started: its `End`s are sent, no undo step;
//! - a held ⏻ is taken back as on a release off it (`Message::PanelCancel`), no undo step;
//! - a held 🎧 is ended: its `Solo` back to false inside the gesture it opened, then its `End`.

use std::sync::Arc;
use std::time::Instant;

use iced::{Point, Size};
use sauceeq_dsp::band::{BandId, BandParams, Shape};

use super::{Message, SauceApp};
use crate::backend::{
    BandParam, BandSlot, Call, EqSnapshot, MockBackend, OutputParam, ParamBackend, ParamId,
};
use crate::bar::OutputEvent;
use crate::bar::output::Step;
use crate::graph::interaction::{Button, InputEvent, Modifiers};
use crate::hoverpanel::{Control, Input};
use crate::panel::{KnobId, PanelButton};

/// The product window's size, as the panel's and the display's messages carry it.
fn window() -> Size {
    Size::new(
        crate::window::PRODUCT_WINDOW.0,
        crate::window::PRODUCT_WINDOW.1,
    )
}

fn b0() -> BandId {
    BandId::new(0).expect("band id")
}

fn band(p: BandParam) -> ParamId {
    ParamId::Band(b0(), p)
}

const OUT_GAIN: ParamId = ParamId::Output(OutputParam::Gain);
const DEPTH: ParamId = ParamId::Output(OutputParam::GainScale);

/// An app on a mock backend whose band 1 is a Bell at 1 kHz, +6 dB, Q 1, selected; the window
/// at the product size; the call log cleared.
fn rig() -> (MockBackend, SauceApp) {
    let mut s = EqSnapshot::default();
    s.bands[0] = BandSlot {
        used: true,
        params: BandParams {
            freq_hz: 1000.0,
            gain_db: 6.0,
            q: 1.0,
            ..BandParams::default_for(Shape::Bell)
        },
        solo: false,
    };
    let mock = MockBackend::new(s);
    let backend: Arc<dyn ParamBackend> = Arc::new(mock.clone());
    let mut app = SauceApp::new(backend);
    app.update(Message::Resized(window()));
    app.state.select_only(b0());
    mock.clear_calls();
    (mock, app)
}

/// The display's input `event` at the product window, as the canvas publishes it.
fn display(app: &mut SauceApp, event: InputEvent) {
    app.update(Message::Interaction {
        event,
        size: window(),
    });
}

/// Band 1's dot pressed where it is drawn and dragged 40 px right and 30 px up, held.
fn dot_drag(app: &mut SauceApp) {
    let s = &app.state;
    let (range, view) = (s.snapshot.display_range, s.view);
    let layout = crate::graph::layout::Layout::new(window(), app.regions, range, view);
    let c = crate::graph::draw::nodes::centre(&s.snapshot.band(b0()).params, &layout);
    let at = |dx: f64, dy: f64| {
        crate::graph::geometry::Point::new(f64::from(c.x) + dx, f64::from(c.y) + dy)
    };
    let mods = Modifiers::default();
    display(
        app,
        InputEvent::Move {
            pos: at(0.0, 0.0),
            mods,
            t_ms: 0,
        },
    );
    display(
        app,
        InputEvent::Press {
            button: Button::Left,
            pos: at(0.0, 0.0),
            mods,
            clicks: 1,
            t_ms: 10,
        },
    );
    for (i, (dx, dy)) in [(10.0, -8.0), (25.0, -18.0), (40.0, -30.0)]
        .into_iter()
        .enumerate()
    {
        let t_ms = 20 + 10 * i as u64;
        display(
            app,
            InputEvent::Move {
                pos: at(dx, dy),
                mods,
                t_ms,
            },
        );
    }
}

fn panel_knob(app: &mut SauceApp, action: crate::knob::KnobAction) {
    app.update(Message::Panel {
        knob: KnobId::Gain,
        action,
        size: window(),
    });
}

/// The panel's Gain knob pressed and turned, held.
fn knob_turn(app: &mut SauceApp) {
    use crate::knob::KnobAction;
    panel_knob(app, KnobAction::BeginEdit);
    panel_knob(app, KnobAction::Set(0.8));
    panel_knob(app, KnobAction::Set(0.85));
}

fn box_drag_step(start: bool) -> Message {
    Message::ParamDisplay(crate::param_display::Event::Drag {
        band: b0(),
        field: crate::param_display::layout::Field::Gain,
        delta: 0.05,
        start,
    })
}

/// The box's Gain value dragged two steps, held.
fn box_drag(app: &mut SauceApp) {
    app.update(box_drag_step(true));
    app.update(box_drag_step(false));
}

/// The bar's output gain dragged from 0 dB to +3 dB, then +4 dB, held.
fn bar_gain_drag(app: &mut SauceApp) {
    app.update(Message::Output(OutputEvent::DragStart(3.0)));
    app.update(Message::Output(OutputEvent::DragTo(4.0)));
}

/// The bar's Depth dragged from 100 % to 80 %, then 70 %, held.
fn bar_depth_drag(app: &mut SauceApp) {
    app.update(Message::Output(OutputEvent::Depth(Step::Start(0.8))));
    app.update(Message::Output(OutputEvent::Depth(Step::To(0.7))));
}

fn drawer_press(app: &mut SauceApp, control: Control, pos: Point) {
    app.update(Message::Drawer(Input::Press {
        control,
        lost: None,
        at: Instant::now(),
        pos,
        mods: iced::keyboard::Modifiers::empty(),
    }));
}

fn drawer_move(app: &mut SauceApp, control: Control, pos: Point) {
    app.update(Message::Drawer(Input::Move {
        control,
        pos,
        mods: iced::keyboard::Modifiers::empty(),
    }));
}

/// The output drawer's gain knob pressed and dragged 40 px up, held.
fn drawer_knob_drag(app: &mut SauceApp) {
    drawer_press(app, Control::OutputKnob, Point::new(500.0, 300.0));
    for y in [290.0, 275.0, 260.0] {
        drawer_move(app, Control::OutputKnob, Point::new(500.0, y));
    }
}

/// The output drawer's Depth slider pressed and dragged 40 px left, held.
fn drawer_depth_drag(app: &mut SauceApp) {
    drawer_press(app, Control::Depth, Point::new(500.0, 300.0));
    for x in [490.0, 475.0, 460.0] {
        drawer_move(app, Control::Depth, Point::new(x, 300.0));
    }
}

/// The panel's slope menu opened and its current row dragged 1.5 rows, held.
fn slope_row_drag(app: &mut SauceApp) {
    let size = window();
    app.update(Message::PanelButton {
        button: PanelButton::Slope,
        size,
    });
    assert!(app.menus.kind().is_some(), "the slope menu opened");
    for rows in [0.5, 1.0, 1.5] {
        app.update(Message::Menu(crate::menus::Event::Drag(rows)));
    }
}

/// Band 1's gain nudged by a held Up arrow: the press and one repeat, held (no release).
fn arrow_hold(app: &mut SauceApp) {
    use crate::keys::{Arrow, ArrowEvent, Nudge};
    let nudge = Nudge {
        arrow: Arrow::Up,
        fine: false,
    };
    let at = Instant::now();
    for repeat in [false, true] {
        app.update(Message::Arrow(ArrowEvent::Press { nudge, repeat, at }));
    }
}

/// The parameters begun in `calls`, in order of their first `Begin`.
fn begun(calls: &[Call]) -> Vec<ParamId> {
    let mut out = Vec::new();
    for c in calls {
        if let Call::Begin(p) = c
            && !out.contains(p)
        {
            out.push(*p);
        }
    }
    out
}

/// `open` held, then the close: every parameter the drag began (exactly `want`) gets one `End`
/// after its last `Set`, none before the close, the list is bracketed; one undo step more, whose
/// Undo gives back the state from before the drag; a second close and the drop send nothing.
#[track_caller]
fn closes_as_one_step(open: fn(&mut SauceApp), want: &[ParamId], what: &str) {
    let (mock, mut app) = rig();
    let (before, depth) = (app.state.snapshot.clone(), app.state.undo.past.len());
    open(&mut app);
    assert_ne!(
        app.state.snapshot, before,
        "{what}: the drag changed a value"
    );
    let held = mock.calls();
    assert!(
        !held.iter().any(|c| matches!(c, Call::End(_))),
        "{what}: still held before the close: {held:?}"
    );
    assert_eq!(begun(&held), want, "{what}: the parameters the drag began");

    app.close_editor();
    let calls = mock.calls();
    let closing = &calls[held.len()..];
    assert!(
        closing.iter().all(|c| matches!(c, Call::End(_))),
        "{what}: the close sends Ends alone: {closing:?}"
    );
    let ends: Vec<ParamId> = (closing.iter())
        .filter_map(|c| match c {
            Call::End(p) => Some(*p),
            _ => None,
        })
        .collect();
    let sorted = |mut v: Vec<ParamId>| {
        v.sort_by_key(|p| format!("{p:?}"));
        v
    };
    assert_eq!(
        sorted(ends.clone()),
        sorted(want.to_vec()),
        "{what}: one End per parameter begun: {closing:?}"
    );
    for p in want {
        let last_set = calls
            .iter()
            .rposition(|c| matches!(c, Call::Set(q, _) if q == p));
        let end = calls.iter().position(|c| *c == Call::End(*p));
        assert!(
            last_set.is_some() && end > last_set,
            "{what}: {p:?}'s End after its last Set: {calls:?}"
        );
    }
    mock.assert_bracketed();
    assert_eq!(
        app.state.undo.past.len(),
        depth + 1,
        "{what}: the drag is one undo step"
    );

    app.close_editor();
    assert_eq!(mock.calls(), calls, "{what}: a second close sends nothing");

    app.update(Message::Undo);
    assert_eq!(
        app.state.snapshot, before,
        "{what}: Undo gives back the values from before the drag"
    );
    assert_eq!(app.state.undo.past.len(), depth, "{what}: undone");
    mock.assert_bracketed();
    let after_undo = mock.calls();
    drop(app);
    assert_eq!(mock.calls(), after_undo, "{what}: the drop sends nothing");
}

#[test]
fn closing_ends_a_held_dot_drag() {
    closes_as_one_step(
        dot_drag,
        &[band(BandParam::Freq), band(BandParam::Gain)],
        "dot drag",
    );
}

#[test]
fn closing_ends_a_held_panel_knob_turn() {
    closes_as_one_step(knob_turn, &[band(BandParam::Gain)], "panel knob turn");
}

#[test]
fn closing_ends_a_held_box_value_drag() {
    closes_as_one_step(box_drag, &[band(BandParam::Gain)], "box value drag");
}

#[test]
fn closing_ends_a_held_bar_output_gain_drag() {
    closes_as_one_step(bar_gain_drag, &[OUT_GAIN], "bar output gain drag");
}

#[test]
fn closing_ends_a_held_bar_depth_drag() {
    closes_as_one_step(bar_depth_drag, &[DEPTH], "bar Depth drag");
}

#[test]
fn closing_ends_a_held_drawer_knob_drag() {
    closes_as_one_step(drawer_knob_drag, &[OUT_GAIN], "drawer knob drag");
}

#[test]
fn closing_ends_a_held_drawer_depth_drag() {
    closes_as_one_step(drawer_depth_drag, &[DEPTH], "drawer Depth drag");
}

#[test]
fn closing_ends_a_held_slope_menu_row_drag() {
    closes_as_one_step(
        slope_row_drag,
        &[band(BandParam::Slope)],
        "slope menu row drag",
    );
}

#[test]
fn closing_ends_a_held_arrow() {
    closes_as_one_step(arrow_hold, &[band(BandParam::Gain)], "arrow hold");
}

// The close ends the arrow hold itself, not only its host gesture: the hold is no longer active,
// and its gesture ended once.
#[test]
fn closing_drops_the_arrow_hold() {
    let (mock, mut app) = rig();
    arrow_hold(&mut app);
    assert!(app.arrows.active(), "held");
    app.close_editor();
    assert!(!app.arrows.active(), "the hold ended by the close");
    let calls = mock.calls();
    let gain = band(BandParam::Gain);
    let ends = calls.iter().filter(|c| **c == Call::End(gain)).count();
    assert_eq!(ends, 1, "the arrow gesture ended once: {calls:?}");
    mock.assert_bracketed();
}

#[test]
fn closing_with_nothing_open_sends_nothing() {
    let (mock, mut app) = rig();
    let depth = app.state.undo.past.len();
    app.close_editor();
    assert_eq!(mock.calls(), [], "nothing open: nothing sent");
    assert_eq!(app.state.undo.past.len(), depth);
    drop(app);
    assert_eq!(mock.calls(), [], "the drop sends nothing either");
}

// A finished drag leaves nothing open: the close after it sends nothing and keeps its one step.
#[test]
fn closing_after_a_finished_drag_sends_nothing() {
    let (mock, mut app) = rig();
    bar_gain_drag(&mut app);
    app.update(Message::Output(OutputEvent::DragEnd));
    let (calls, depth) = (mock.calls(), app.state.undo.past.len());
    assert_eq!(depth, 1, "the drag's step");
    app.close_editor();
    drop(app);
    assert_eq!(mock.calls(), calls, "nothing more sent");
}

// The bar's output gain dragged to +3 dB and back to 0 dB, held: the close ends it (one End),
// and leaves no undo step (the gate's rule for a gesture back at its start).
#[test]
fn closing_a_drag_back_at_its_start_ends_it_and_leaves_no_step() {
    let (mock, mut app) = rig();
    let (before, depth) = (app.state.snapshot.clone(), app.state.undo.past.len());
    app.update(Message::Output(OutputEvent::DragStart(3.0)));
    app.update(Message::Output(OutputEvent::DragTo(0.0)));
    assert_eq!(app.state.snapshot, before, "back at 0 dB");
    let held = mock.calls().len();
    app.close_editor();
    assert_eq!(mock.calls()[held..], [Call::End(OUT_GAIN)], "its End alone");
    mock.assert_bracketed();
    assert_eq!(app.state.undo.past.len(), depth, "no undo step");
    let calls = mock.calls();
    drop(app);
    assert_eq!(mock.calls(), calls, "the drop sends nothing");
}

// A held ⏻ (band 1 bypassed while held) is taken back on the close exactly as on a release off
// it: the same calls (its `Enabled` set back inside the press's gesture, then its End), band 1
// enabled again, no undo step and the history as before the press.
#[test]
fn closing_takes_a_held_bypass_back_as_a_release_off_it() {
    let press = |app: &mut SauceApp| {
        app.update(Message::PanelPress {
            button: PanelButton::Bypass,
            size: window(),
        });
        assert!(
            !app.state.snapshot.bands[0].params.enabled,
            "held: bypassed"
        );
    };
    let (mock, mut app) = rig();
    let (before, depth) = (app.state.snapshot.clone(), app.state.undo.past.len());
    press(&mut app);
    app.close_editor();
    let closed = mock.calls();

    let (off_mock, mut off) = rig();
    press(&mut off);
    off.update(Message::PanelCancel {
        button: PanelButton::Bypass,
    });
    assert_eq!(closed, off_mock.calls(), "the calls of a release off ⏻");
    assert_eq!(app.state.snapshot, off.state.snapshot);
    assert_eq!(app.state.snapshot, before, "band 1 enabled again");
    assert!(
        closed.contains(&Call::End(band(BandParam::Enabled))),
        "{closed:?}"
    );
    mock.assert_bracketed();
    assert_eq!(app.state.undo.past.len(), depth, "no undo step");
    assert_eq!(app.state.undo.future.len(), 0, "the history as before");
    // Its later release sends nothing.
    app.update(Message::PanelButton {
        button: PanelButton::Bypass,
        size: window(),
    });
    assert_eq!(mock.calls(), closed, "the later release sends nothing");
    drop(app);
    assert_eq!(mock.calls(), closed, "the drop sends nothing");
}

// A held 🎧 (the box's solo) is ended on the close: band 1's Solo back to false inside the
// gesture its press opened, then its End; no undo step; the later release sends nothing.
#[test]
fn closing_ends_a_held_solo() {
    let solo = band(BandParam::Solo);
    let (mock, mut app) = rig();
    let depth = app.state.undo.past.len();
    app.update(Message::ParamDisplay(
        crate::param_display::Event::SoloPress(b0()),
    ));
    assert!(app.state.snapshot.bands[0].solo, "held: soloed");
    let held = mock.calls().len();
    app.close_editor();
    let calls = mock.calls();
    assert_eq!(
        calls[held..],
        [
            Call::Set(solo, crate::backend::ParamValue::Bool(false)),
            Call::End(solo)
        ],
        "solo cleared, then its End"
    );
    assert!(!app.state.snapshot.bands[0].solo, "solo cleared");
    mock.assert_bracketed();
    assert_eq!(app.state.undo.past.len(), depth, "no undo step");
    app.update(Message::ParamDisplay(
        crate::param_display::Event::SoloRelease,
    ));
    assert_eq!(mock.calls(), calls, "the later release sends nothing");
    drop(app);
    assert_eq!(mock.calls(), calls, "the drop sends nothing");
}

/// The mock, with `end_edit` panicking on `panics_on` (on every parameter when `None`), as the
/// plug-in's host context does when its instance is gone (it unwraps a dead `Weak`).
struct PanickingEnd {
    mock: MockBackend,
    panics_on: Option<ParamId>,
}

impl ParamBackend for PanickingEnd {
    fn read_all(&self) -> EqSnapshot {
        self.mock.read_all()
    }
    fn generation(&self) -> u64 {
        self.mock.generation()
    }
    fn begin_edit(&self, p: ParamId) {
        self.mock.begin_edit(p);
    }
    fn set(&self, p: ParamId, v: crate::backend::ParamValue) {
        self.mock.set(p, v);
    }
    fn end_edit(&self, p: ParamId) {
        assert!(
            self.panics_on.is_some_and(|q| q != p),
            "end_edit({p:?}): the instance is gone"
        );
        self.mock.end_edit(p);
    }
    fn window_state(&self) -> crate::window::WindowState {
        self.mock.window_state()
    }
    fn choose_step(&self, scaling: crate::window::Scaling) -> bool {
        self.mock.choose_step(scaling)
    }
    fn choose_size(&self, size: crate::window::UiSize) -> crate::window::WindowState {
        self.mock.choose_size(size)
    }
    fn monitor_size(&self) -> Option<crate::window::PhysicalSize> {
        self.mock.monitor_size()
    }
    fn preset_name(&self) -> Option<String> {
        self.mock.preset_name()
    }
    fn set_preset_name(&self, name: Option<&str>) {
        self.mock.set_preset_name(name);
    }
    fn preset_name_port(&self) -> Arc<dyn crate::backend::PresetNamePort> {
        self.mock.preset_name_port()
    }
    fn display_switches(&self) -> crate::backend::DisplaySwitches {
        self.mock.display_switches()
    }
    fn set_display_switches(&self, switches: crate::backend::DisplaySwitches) {
        self.mock.set_display_switches(switches);
    }
    fn ab_slots(&self) -> crate::backend::AbSlots {
        self.mock.ab_slots()
    }
    fn set_ab_slots(&self, slots: &crate::backend::AbSlots) {
        self.mock.set_ab_slots(slots);
    }
    fn pending_switch(&self) -> Option<crate::backend::PendingSwitch> {
        self.mock.pending_switch()
    }
    fn set_pending_switch(&self, record: Option<&crate::backend::PendingSwitch>) {
        self.mock.set_pending_switch(record);
    }
    fn writes_pending(&self) -> bool {
        self.mock.writes_pending()
    }
    fn newest_set(&self) -> u64 {
        self.mock.newest_set()
    }
    fn set_outcome(&self, set: u64) -> crate::backend::SetOutcome {
        self.mock.set_outcome(set)
    }
    fn take_output_peaks(&self) -> [f32; 2] {
        self.mock.take_output_peaks()
    }
    fn gain_q(&self) -> bool {
        self.mock.gain_q()
    }
    fn set_gain_q(&self, on: bool) {
        self.mock.set_gain_q(on);
    }
}

/// [`rig`]'s snapshot under an app over [`PanickingEnd`], band 1 selected, the call log cleared.
fn panicking_rig(panics_on: Option<ParamId>) -> (MockBackend, SauceApp) {
    let (mock, app) = rig();
    drop(app);
    let backend = PanickingEnd {
        mock: mock.clone(),
        panics_on,
    };
    let mut app = SauceApp::new(Arc::new(backend));
    app.update(Message::Resized(window()));
    app.state.select_only(b0());
    mock.clear_calls();
    (mock, app)
}

/// A knob turn and a 🎧 held together.
fn knob_and_solo(app: &mut SauceApp) {
    knob_turn(app);
    let press = crate::param_display::Event::SoloPress(b0());
    app.update(Message::ParamDisplay(press));
}

// The plug-in's instance gone while its editor is open: every `end_edit` panics. Dropping the app
// with a knob turn and a 🎧 held lets no panic escape (the test thread goes on), and what the close
// sent before the panic stands: the solo's Set back to false (its End is the call that panics).
#[test]
fn a_panicking_end_edit_does_not_escape_the_drop() {
    let (mock, mut app) = panicking_rig(None);
    knob_and_solo(&mut app);
    let held = mock.calls().len();
    drop(app);
    let off = Call::Set(
        band(BandParam::Solo),
        crate::backend::ParamValue::Bool(false),
    );
    assert_eq!(mock.calls()[held..], [off], "up to the panicking End");
}

// `end_edit` panics on the knob's Gain only: the 🎧 held beside the turn is ended first by the
// close (its Set and End), then the gate's End on Gain panics inside the drop, and nothing escapes.
#[test]
fn the_ends_before_a_panicking_one_stand() {
    let gain = band(BandParam::Gain);
    let (mock, mut app) = panicking_rig(Some(gain));
    knob_and_solo(&mut app);
    let held = mock.calls().len();
    drop(app);
    let solo = band(BandParam::Solo);
    let off = Call::Set(solo, crate::backend::ParamValue::Bool(false));
    assert_eq!(
        mock.calls()[held..],
        [off, Call::End(solo)],
        "the solo ended; the Gain End panicked"
    );
}

// An app dropped while its thread already unwinds sends nothing (a second panic would abort): a
// knob turn held, then a panic with the app on the stack.
#[test]
fn a_drop_during_an_unwind_sends_nothing() {
    let (mock, mut app) = rig();
    knob_turn(&mut app);
    let held = mock.calls();
    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _app = app;
        panic!("unwinding with the app held");
    }));
    assert!(unwound.is_err(), "the panic ran");
    assert_eq!(mock.calls(), held, "nothing sent during the unwind");
}
