//! A preset load and the undo history, through `SauceApp::update` on a mock backend and a preset
//! store in a directory of its own ([`TempStore`]).
//!
//! The rules pinned here:
//! - a load is one bracketed host gesture and one undo state; that state carries the name change,
//!   so Undo of a load brings back the name and its tone from before the load and Redo the loaded
//!   name at the normal tone; the session's (the backend's) name follows on each step;
//! - a load's state is never extended or joined by a later gesture or wheel notch;
//! - everything open (an open gesture, a held press, a typed field) closes before a load writes
//!   or marks, also when the preset already is the state (then nothing is recorded); the same
//!   before a restored session's name is adopted, so no mark lands on an open gesture's state; a
//!   held ⏻ is then ended, not taken back, so the restored values stay;
//! - a save is no undo state, but it rewrites the marks the history holds for its name; a
//!   restored session forgets them all;
//! - the name shows at the normal tone exactly when the state is that preset's file, dimmed
//!   exactly when it is not, after any order of load, edit, Save, Save as, Undo, Redo, A/B
//!   switch and restore (`the_tone_says_whether_the_state_is_the_shown_presets_file`).

use std::sync::Arc;

use iced::Size;
use sauceeq_dsp::band::{BandId, BandParams, Shape};

use super::{Defaulted, Message, SauceApp, Saved};
use crate::backend::{
    BandParam, BandSlot, Call, DisplayRange, EqSnapshot, MockBackend, OutputParam, ParamBackend,
    ParamId, SetOutcome, SlotLetter,
};
use crate::preset::tests::TempStore;
use crate::preset::{BUILT_IN, Preset};

const LOW: &str = "Low";
const HIGH: &str = "High";

/// The product window's size, as the panel's messages carry it.
fn window() -> Size {
    Size::new(
        crate::window::PRODUCT_WINDOW.0,
        crate::window::PRODUCT_WINDOW.1,
    )
}

fn b0() -> BandId {
    BandId::new(0).expect("band id")
}

/// `EqSnapshot::default()` with band 1 a Bell at `freq_hz`, `gain_db`, Q 1.
fn with_bell(freq_hz: f64, gain_db: f64) -> EqSnapshot {
    let mut s = EqSnapshot::default();
    s.bands[0] = BandSlot {
        used: true,
        params: BandParams {
            freq_hz,
            gain_db,
            q: 1.0,
            ..BandParams::default_for(Shape::Bell)
        },
        solo: false,
    };
    s
}

/// The instance's start: band 1 a Bell at 1 kHz, +6 dB.
fn start() -> EqSnapshot {
    with_bell(1000.0, 6.0)
}

/// A store holding `Low` (Bell 200 Hz, −3 dB) and `High` (Bell 5 kHz, +2 dB), an app on it over
/// a mock backend at [`start`], no name loaded (`Flat` shown), the call log cleared.
fn rig() -> (TempStore, Arc<MockBackend>, SauceApp) {
    let temp = stocked();
    let mock = Arc::new(MockBackend::new(start()));
    let backend: Arc<dyn ParamBackend> = mock.clone();
    let app = SauceApp::new(backend).with_presets(temp.store.clone());
    mock.clear_calls();
    (temp, mock, app)
}

/// A store holding `Low` (Bell 200 Hz, −3 dB) and `High` (Bell 5 kHz, +2 dB).
fn stocked() -> TempStore {
    let temp = TempStore::new("load-undo");
    let save = |name, s: EqSnapshot| temp.store.save(name, &Preset::of(&s)).expect("save");
    save(LOW, with_bell(200.0, -3.0));
    save(HIGH, with_bell(5000.0, 2.0));
    temp
}

/// What the bar and the session show: the name on the bar, whether it is dimmed, the backend's
/// name.
fn shown(app: &SauceApp, mock: &MockBackend) -> (String, bool, Option<String>) {
    (
        app.preset_label().to_owned(),
        app.state.undo.differs_from_preset(),
        mock.preset_name(),
    )
}

fn name(label: &str, dimmed: bool, session: Option<&str>) -> (String, bool, Option<String>) {
    (label.to_owned(), dimmed, session.map(str::to_owned))
}

/// Whether the live state holds the stored preset `name`.
fn holds(temp: &TempStore, app: &SauceApp, name: &str) -> bool {
    let p = temp.store.load(name).expect("stored");
    p.is_in(&app.state.snapshot)
}

/// One edit: the display range to 30 dB (one undo state, no preset parameter).
fn edit(app: &mut SauceApp) {
    app.update(Message::DisplayRange(DisplayRange::Db30));
}

/// `Save` and its write waited for (the write runs off the UI thread, `SauceApp::settle_saves`):
/// what the save did, or what its write did when it returned.
fn save_now(app: &mut SauceApp) -> Saved {
    match app.save_preset() {
        Saved::Queued => {
            let done = app.settle_saves();
            assert_eq!(done.len(), 1, "one write: {done:?}");
            done.into_iter().next().expect("the write")
        }
        other => other,
    }
}

/// What a save leaves, as the save path will do it: everything open closed, the live state
/// written as `name`, the position marked as the preset's and every mark the history holds for
/// `name` rewritten (`UndoStack::mark_saved`), the name set on the bar and in the session; no
/// undo state, no host call.
fn save_as(temp: &TempStore, app: &mut SauceApp, name: &str) {
    app.close_for_command();
    let p = Preset::of(&app.state.snapshot);
    temp.store.save(name, &p).expect("save");
    app.state.undo.mark_saved(name);
    app.backend.set_preset_name(Some(name));
    app.show_preset_name(Some(name));
}

#[test]
fn a_load_is_one_bracketed_gesture_and_one_undo_state() {
    let (temp, mock, mut app) = rig();
    app.load_named(LOW);
    assert!(holds(&temp, &app, LOW));
    assert_eq!(app.state.undo.past.len(), 1);
    assert!(app.state.undo.past[0].is_load());
    assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)));
    assert!(!mock.calls().is_empty());
    mock.assert_bracketed();
}

#[test]
fn undo_of_a_load_brings_back_the_name_and_tone_from_before_and_redo_the_loaded_name() {
    // From the start (no name, not dimmed).
    let (temp, mock, mut app) = rig();
    app.load_named(LOW);
    app.update(Message::Undo);
    assert_eq!(shown(&app, &mock), name(BUILT_IN, false, None), "Undo");
    assert_eq!(app.state.snapshot, start());
    app.update(Message::Redo);
    assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)), "Redo");
    assert!(holds(&temp, &app, LOW));
    mock.assert_bracketed();

    // From an edited state (dimmed before the load).
    let (_temp, mock, mut app) = rig();
    edit(&mut app);
    assert_eq!(shown(&app, &mock), name(BUILT_IN, true, None), "edited");
    app.load_named(LOW);
    assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)), "loaded");
    let steps = [
        (Message::Undo, name(BUILT_IN, true, None)),
        (Message::Undo, name(BUILT_IN, false, None)),
        (Message::Redo, name(BUILT_IN, true, None)),
        (Message::Redo, name(LOW, false, Some(LOW))),
    ];
    for (n, (step, want)) in steps.into_iter().enumerate() {
        app.update(step);
        assert_eq!(shown(&app, &mock), want, "step {n}");
    }
    mock.assert_bracketed();
}

#[test]
fn undo_and_redo_step_the_name_through_two_loads() {
    let (_temp, mock, mut app) = rig();
    app.load_named(HIGH);
    app.update(Message::NextPreset);
    assert_eq!(
        shown(&app, &mock),
        name(LOW, false, Some(LOW)),
        "› after High"
    );
    let steps = [
        (Message::Undo, name(HIGH, false, Some(HIGH))),
        (Message::Undo, name(BUILT_IN, false, None)),
        (Message::Redo, name(HIGH, false, Some(HIGH))),
        (Message::Redo, name(LOW, false, Some(LOW))),
    ];
    for (n, (step, want)) in steps.into_iter().enumerate() {
        app.update(step);
        assert_eq!(shown(&app, &mock), want, "step {n}");
    }
    mock.assert_bracketed();
}

// A save as a new name after a load: the save is no undo state and the history holds no mark for
// the new name, so Undo of the load sets the name and the mark from before the load, Redo of it
// the loaded name with the mark at the load's position, and after the last Redo the loaded name
// shows dimmed on a state that is the saved file's.
#[test]
fn undo_and_redo_across_a_save_made_after_a_load() {
    let (temp, mock, mut app) = rig();
    app.load_named(LOW);
    edit(&mut app);
    mock.clear_calls();
    save_as(&temp, &mut app, "Mine");
    assert_eq!(mock.calls(), [], "a save makes no host call");
    assert_eq!(app.state.undo.past.len(), 2, "a save records no state");
    assert_eq!(
        shown(&app, &mock),
        name("Mine", false, Some("Mine")),
        "saved"
    );
    let steps = [
        (Message::Undo, name("Mine", true, Some("Mine"))),
        (Message::Undo, name(BUILT_IN, false, None)),
        (Message::Redo, name(LOW, false, Some(LOW))),
        (Message::Redo, name(LOW, true, Some(LOW))),
    ];
    for (n, (step, want)) in steps.into_iter().enumerate() {
        app.update(step);
        assert_eq!(shown(&app, &mock), want, "step {n}");
    }
    assert!(holds(&temp, &app, "Mine"), "the state is the saved file's");
    mock.assert_bracketed();
}

/// A wheel notch on band 1's gain in the parameter box at `t_ms`.
fn notch(t_ms: u64) -> Message {
    Message::ParamDisplay(crate::param_display::Event::Wheel {
        band: b0(),
        field: crate::param_display::layout::Field::Gain,
        notches: 1.0,
        fine: false,
        t_ms,
    })
}

#[test]
fn a_wheel_notch_after_a_load_is_a_state_of_its_own() {
    let (temp, mock, mut app) = rig();
    app.load_named(LOW);
    app.update(notch(0));
    assert_eq!(app.state.undo.past.len(), 2, "load, then a notch");
    assert!(app.state.undo.past[0].is_load() && !app.state.undo.past[1].is_load());
    app.update(Message::Undo);
    assert!(holds(&temp, &app, LOW));
    assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)));

    // A burst open before the load: the notch 10 ms after the load joins neither.
    let (_temp, mock, mut app) = rig();
    app.update(notch(0));
    app.load_named(LOW);
    app.update(notch(10));
    assert_eq!(app.state.undo.past.len(), 3, "notch, load, notch");
    assert!(app.state.undo.past[1].is_load());
    mock.assert_bracketed();
}

/// The index in `calls` of the first `Begin` at or after `from`.
fn first_begin(calls: &[Call], from: usize) -> Option<usize> {
    (calls.iter().skip(from))
        .position(|c| matches!(c, Call::Begin(_)))
        .map(|i| i + from)
}

/// A load of `Low` while `open` holds something open, then `more` (the open thing's next
/// event, which must do nothing): the open gesture's ends come before the load's first write,
/// the history holds `states` states with the load's on top, the name is `Low` at the normal tone
/// throughout, and every host call is bracketed.
fn load_during(open: impl FnOnce(&mut SauceApp, Size), more: Message, states: usize, what: &str) {
    let (temp, mock, mut app) = rig();
    let size = app.window;
    app.state.select_only(b0());
    open(&mut app, size);
    let before = mock.calls().len();
    app.load_named(LOW);
    let calls = mock.calls();
    let load = first_begin(&calls, before).expect("the load writes");
    let open_after_load = (calls[load..].iter()).any(|c| {
        matches!(c, Call::End(p) if calls[..load].iter().filter(|d| **d == Call::Begin(*p)).count()
            > calls[..load].iter().filter(|d| **d == Call::End(*p)).count())
    });
    assert!(
        !open_after_load,
        "{what}: a gesture ended after the load's first write"
    );
    mock.assert_bracketed();
    let check = |app: &SauceApp, at: &str| {
        assert!(holds(&temp, app, LOW), "{what}, {at}: the state is Low's");
        assert_eq!(app.state.undo.past.len(), states, "{what}, {at}: states");
        assert!(
            app.state.undo.past.last().is_some_and(|e| e.is_load()),
            "{what}, {at}"
        );
        assert_eq!(
            shown(app, &mock),
            name(LOW, false, Some(LOW)),
            "{what}, {at}"
        );
    };
    check(&app, "after the load");
    mock.clear_calls();
    app.update(more);
    assert_eq!(mock.calls(), [], "{what}: its next event writes nothing");
    check(&app, "after its next event");
}

#[test]
fn a_load_during_a_knob_turn_closes_the_turn_first() {
    use crate::knob::KnobAction;
    use crate::panel::KnobId;
    let knob = |action, size| Message::Panel {
        knob: KnobId::Gain,
        action,
        size,
    };
    let size = window();
    load_during(
        |app, size| {
            app.update(knob(KnobAction::BeginEdit, size));
            app.update(knob(KnobAction::Set(0.8), size));
            assert_eq!(app.state.undo.past.len(), 1, "the turn's state");
        },
        knob(KnobAction::Set(0.9), size),
        2,
        "knob turn",
    );
}

#[test]
fn a_load_during_a_held_bypass_takes_the_press_back_first() {
    use crate::panel::PanelButton;
    let size = window();
    load_during(
        |app, size| {
            app.update(Message::PanelPress {
                button: PanelButton::Bypass,
                size,
            });
            assert!(!app.state.snapshot.bands[0].params.enabled, "held");
        },
        Message::PanelButton {
            button: PanelButton::Bypass,
            size,
        },
        1,
        "held bypass",
    );
}

#[test]
fn a_load_during_the_bar_gain_drag_ends_the_drag_first() {
    use crate::bar::OutputEvent;
    load_during(
        |app, _| {
            app.update(Message::Output(OutputEvent::DragStart(3.0)));
            app.update(Message::Output(OutputEvent::DragTo(4.0)));
        },
        Message::Output(OutputEvent::DragTo(5.0)),
        2,
        "bar gain drag",
    );
}

#[test]
fn a_load_during_a_box_value_drag_ends_the_drag_first() {
    let drag = |start| {
        Message::ParamDisplay(crate::param_display::Event::Drag {
            band: b0(),
            field: crate::param_display::layout::Field::Gain,
            delta: 0.05,
            start,
        })
    };
    load_during(
        |app, _| app.update(drag(true)),
        drag(false),
        2,
        "box value drag",
    );
}

#[test]
fn a_load_with_a_typed_field_open_closes_it_unapplied() {
    use crate::widgets::entry_logic::{EntryEvent, FieldId};
    load_during(
        |app, size| {
            app.update(Message::Panel {
                knob: crate::panel::KnobId::Gain,
                action: crate::knob::KnobAction::RequestTextEntry,
                size,
            });
            assert!(app.entry().is_some(), "the field opened");
            app.update(Message::Entry(crate::entry::Event::Input("12".into())));
        },
        Message::Entry(crate::entry::Event::Field(EntryEvent::Commit(
            FieldId::Gain,
            "12".into(),
        ))),
        1,
        "typed field",
    );
}

// Loading the preset the state already is, while a gesture is open whose values are back at
// the preset's: the gesture is closed first (its state, back at its start, dropped), and only
// then is the position marked; the gesture's later values write nothing, so the name never shows
// at the normal tone over an EQ that differs.
#[test]
fn a_load_of_the_preset_the_state_already_is_closes_open_gestures_before_the_mark() {
    use crate::bar::OutputEvent;
    let gain = ParamId::Output(OutputParam::Gain);
    let (temp, mock, mut app) = rig();
    app.load_named(LOW);
    app.update(Message::Output(OutputEvent::DragStart(3.0)));
    app.update(Message::Output(OutputEvent::DragTo(0.0)));
    assert!(holds(&temp, &app, LOW), "the drag is back at Low's 0 dB");
    let from = mock.calls().len();
    app.load_named(LOW);
    assert_eq!(
        mock.calls()[from..],
        [Call::End(gain)],
        "the drag ended, nothing else"
    );
    assert_eq!(
        app.state.undo.past.len(),
        1,
        "no state recorded, the drag's dropped"
    );
    assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)));
    app.update(Message::Output(OutputEvent::DragTo(5.0)));
    app.update(Message::Output(OutputEvent::DragEnd));
    assert_eq!(
        mock.calls()[from..],
        [Call::End(gain)],
        "the drag's later values write nothing"
    );
    assert!(holds(&temp, &app, LOW));
    assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)));
    mock.assert_bracketed();
}

/// Band 1's `Enabled`.
fn enabled_1() -> ParamId {
    ParamId::Band(b0(), BandParam::Enabled)
}

/// ⏻ held on band 1 (bypassed while held), then a session naming `Low` restored with band 1's
/// `Enabled` at `restored_on`, with the length of the call log before the restore is seen.
fn restore_during_held_bypass(restored_on: bool) -> (TempStore, Arc<MockBackend>, SauceApp, usize) {
    use crate::panel::PanelButton;
    let (temp, mock, mut app) = rig();
    let size = app.window;
    app.state.select_only(b0());
    app.update(Message::PanelPress {
        button: PanelButton::Bypass,
        size,
    });
    assert!(!mock.snapshot().bands[0].params.enabled, "held: bypassed");
    let mut restored = mock.snapshot();
    restored.bands[0].params.enabled = restored_on;
    mock.host_replace(restored);
    mock.host_set_preset_name(Some(LOW));
    let from = mock.calls().len();
    app.update(Message::HostChanged);
    (temp, mock, app, from)
}

// A session is restored while ⏻ is held: the press ends without its take-back, so the UI writes
// nothing over the restored session (only the gesture's end), and the release after it sends
// nothing. The restored session has the band on, as before the press: the press's state goes.
#[test]
fn a_session_restored_during_a_held_bypass_keeps_the_restored_values() {
    use crate::panel::PanelButton;
    let (_temp, mock, mut app, from) = restore_during_held_bypass(true);
    assert_eq!(
        mock.calls()[from..],
        [Call::End(enabled_1())],
        "only the end"
    );
    assert!(mock.snapshot().bands[0].params.enabled, "the host's value");
    assert!(app.state.snapshot.bands[0].params.enabled);
    assert_eq!(shown(&app, &mock), name(LOW, true, Some(LOW)), "adopted");
    assert_eq!(app.state.undo.past.len(), 0, "back at its start: no state");
    app.update(Message::PanelButton {
        button: PanelButton::Bypass,
        size: app.window,
    });
    assert_eq!(
        mock.calls()[from..],
        [Call::End(enabled_1())],
        "the release sends nothing"
    );
    assert_eq!(shown(&app, &mock), name(LOW, true, Some(LOW)), "after it");
    mock.assert_bracketed();
}

// The same with the band bypassed in the restored session: still nothing written, the press's
// state kept (its values are the session's), the release off ⏻ sends nothing.
#[test]
fn a_session_restored_bypassed_during_a_held_bypass_keeps_the_press_state() {
    use crate::panel::PanelButton;
    let (_temp, mock, mut app, from) = restore_during_held_bypass(false);
    assert_eq!(
        mock.calls()[from..],
        [Call::End(enabled_1())],
        "only the end"
    );
    assert!(!mock.snapshot().bands[0].params.enabled, "the host's value");
    assert!(!app.state.snapshot.bands[0].params.enabled);
    assert_eq!(shown(&app, &mock), name(LOW, true, Some(LOW)), "adopted");
    assert_eq!(app.state.undo.past.len(), 1, "the press's state");
    app.update(Message::PanelCancel {
        button: PanelButton::Bypass,
    });
    assert_eq!(
        mock.calls()[from..],
        [Call::End(enabled_1())],
        "the release sends nothing"
    );
    assert_eq!(shown(&app, &mock), name(LOW, true, Some(LOW)), "after it");
    mock.assert_bracketed();
}

// With nothing open, loading the preset the state already is sends nothing and leaves the
// history as it is; the name is set (here from `High` to `Low`, both holding the same state).
#[test]
fn a_load_of_the_preset_the_state_already_is_records_nothing() {
    let (temp, mock, mut app) = rig();
    app.load_named(LOW);
    temp.store
        .save(HIGH, &Preset::of(&app.state.snapshot))
        .expect("save");
    app.load_named(HIGH);
    mock.clear_calls();
    let before = app.state.undo.clone();
    app.load_named(LOW);
    assert_eq!(mock.calls(), []);
    assert_eq!(app.state.undo, before);
    assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)));
}

// While the host is behind, a load does nothing: no host call, no state, the name as it was.
#[test]
fn a_load_is_refused_while_the_host_is_behind() {
    let (_temp, mock, mut app) = rig();
    mock.set_writes_pending(true);
    app.load_named(LOW);
    assert_eq!(mock.calls(), []);
    assert_eq!(app.state.undo.past.len(), 0);
    assert_eq!(app.state.snapshot, start());
    assert_eq!(shown(&app, &mock), name(BUILT_IN, false, None));
}

/// One step of a sequence the tone rule is checked over.
#[derive(Clone, Copy, Debug)]
enum Step {
    /// A load of the stored preset.
    Load(&'static str),
    /// A wheel edit of band 1's gain by this many notches (a state of its own, a preset
    /// parameter).
    Edit(f32),
    /// A save of the live state as this name (onto the loaded name, or a Save as).
    Save(&'static str),
    Undo,
    Redo,
    /// A/B.
    Switch,
    /// The host restores a session naming this preset, on the live state with the output gain
    /// at +3 dB (a parameter no load or edit here changes).
    Restore(&'static str),
}

/// What the bar shows after a step: the label, dimmed, the session's name.
type Shown = (&'static str, bool, Option<&'static str>);

/// Whether the live state is the file of the preset the bar shows: the stored preset, or with
/// no name loaded the state the instance started in ([`start`]).
fn is_shown_file(temp: &TempStore, app: &SauceApp, mock: &MockBackend) -> bool {
    if mock.preset_name().is_none() {
        Preset::of(&start()).is_in(&app.state.snapshot)
    } else {
        holds(temp, app, app.preset_label())
    }
}

/// Runs `steps` from the rig's start: after each, the bar shows the expected label, tone and
/// session name, and the tone is the rule's (normal exactly when the state is the shown
/// preset's file, compared by value); every host call is bracketed.
fn run(what: &str, steps: &[(Step, Shown)]) {
    let (temp, mock, mut app) = rig();
    let mut t_ms = 0;
    for (n, &(step, (label, dimmed, session))) in steps.iter().enumerate() {
        match step {
            Step::Load(p) => app.load_named(p),
            Step::Edit(notches) => {
                t_ms += 10_000;
                app.update(Message::ParamDisplay(crate::param_display::Event::Wheel {
                    band: b0(),
                    field: crate::param_display::layout::Field::Gain,
                    notches,
                    fine: false,
                    t_ms,
                }));
            }
            Step::Save(p) => save_as(&temp, &mut app, p),
            Step::Undo => app.update(Message::Undo),
            Step::Redo => app.update(Message::Redo),
            Step::Switch => app.update(Message::SwitchSlot),
            Step::Restore(p) => {
                let mut restored = mock.snapshot();
                restored.output.gain_db = 3.0;
                mock.host_replace(restored);
                mock.host_set_preset_name(Some(p));
                app.update(Message::HostChanged);
            }
        }
        let at = format!("{what}, step {n} ({step:?})");
        assert_eq!(shown(&app, &mock), name(label, dimmed, session), "{at}");
        assert_eq!(dimmed, !is_shown_file(&temp, &app, &mock), "{at}: the rule");
    }
    mock.assert_bracketed();
}

#[test]
fn the_tone_says_whether_the_state_is_the_shown_presets_file() {
    use Step::{Edit, Load, Redo, Restore, Save, Switch, Undo};
    const FLAT: Shown = (BUILT_IN, false, None);
    let low = |dimmed| (LOW, dimmed, Some(LOW));
    let mine = |dimmed| ("Mine", dimmed, Some("Mine"));
    let sequences: [(&str, Vec<(Step, Shown)>); 6] = [
        (
            "save onto the loaded name",
            vec![
                (Load(LOW), low(false)),
                (Edit(1.0), low(true)),
                (Save(LOW), low(false)),
                (Undo, low(true)),
                (Undo, FLAT),
                (Redo, low(true)),
                (Redo, low(false)),
            ],
        ),
        (
            "save as another name",
            vec![
                (Load(LOW), low(false)),
                (Edit(1.0), low(true)),
                (Save("Mine"), mine(false)),
                (Undo, mine(true)),
                (Undo, FLAT),
                (Redo, low(false)),
                (Redo, low(true)),
            ],
        ),
        (
            "a save below the top of the history, then Redo",
            vec![
                (Load(LOW), low(false)),
                (Edit(1.0), low(true)),
                (Edit(1.0), low(true)),
                (Undo, low(true)),
                (Save(LOW), low(false)),
                (Redo, low(true)),
                (Undo, low(false)),
                (Undo, low(true)),
                (Undo, FLAT),
                (Redo, low(true)),
                (Redo, low(false)),
            ],
        ),
        (
            "a save, Undo, a new edit",
            vec![
                (Load(LOW), low(false)),
                (Edit(1.0), low(true)),
                (Save(LOW), low(false)),
                (Undo, low(true)),
                (Edit(-1.0), low(true)),
                (Undo, low(true)),
                (Undo, FLAT),
                (Redo, low(true)),
                (Redo, low(true)),
            ],
        ),
        (
            "a restore between a load and an Undo",
            vec![
                (Load(LOW), low(false)),
                (Restore(HIGH), (HIGH, true, Some(HIGH))),
                (Undo, (BUILT_IN, true, None)),
                (Redo, low(true)),
            ],
        ),
        (
            "a save onto the loaded name in the other slot",
            vec![
                (Load(LOW), low(false)),
                (Switch, low(true)),
                (Save(LOW), low(false)),
                (Switch, low(true)),
                (Undo, low(false)),
                (Undo, low(true)),
                (Undo, FLAT),
                (Redo, low(true)),
                (Redo, low(false)),
                (Redo, low(true)),
            ],
        ),
    ];
    for (what, steps) in &sequences {
        run(what, steps);
    }
}

// Undo and Redo of loads across A/B switches: a switch carries no name, so each load step brings
// its names and tones back. `Low` loaded in A, A/B, `High` loaded in B, A/B back to A.
#[test]
fn undo_and_redo_of_loads_across_ab_switches_show_their_names() {
    use Step::{Load, Redo, Switch, Undo};
    let low = |dimmed| (LOW, dimmed, Some(LOW));
    let high = |dimmed| (HIGH, dimmed, Some(HIGH));
    run(
        "loads across switches",
        &[
            (Load(LOW), low(false)),
            (Switch, low(true)),
            (Load(HIGH), high(false)),
            (Switch, high(true)),
            (Undo, high(false)),
            (Undo, low(true)),
            (Undo, low(false)),
            (Undo, (BUILT_IN, false, None)),
            (Redo, low(false)),
            (Redo, low(true)),
            (Redo, high(false)),
            (Redo, high(true)),
        ],
    );
}

// A restore between a load and its Undo: the history's marks are forgotten, so the Undo shows the
// name from before the load dimmed (the state is the restored session with the load's own
// parameters back, not the start), and Redo shows the loaded name dimmed.
#[test]
fn undo_of_a_load_across_a_restored_session_shows_the_name_before_dimmed() {
    use Step::{Load, Redo, Restore, Undo};
    run(
        "restore",
        &[
            (Load(LOW), (LOW, false, Some(LOW))),
            (Restore(HIGH), (HIGH, true, Some(HIGH))),
            (Undo, (BUILT_IN, true, None)),
            (Redo, (LOW, true, Some(LOW))),
        ],
    );
}

// Load, A/B, Undo of the switch, Undo of the load (a load's step is not held back while the
// switch's writes are pending); the host then ignores the switch's Undo: the rollback redoes the
// load and the switch, and the bar shows the load's name with the tone of the slot entered.
#[test]
fn a_rollback_that_redoes_a_load_shows_its_name() {
    let (temp, mock, mut app) = rig();
    app.load_named(LOW);
    app.update(Message::SwitchSlot);
    app.update(Message::Undo);
    assert_eq!(app.state.ab.active, SlotLetter::A, "the switch undone");
    mock.set_writes_pending(true);
    app.update(Message::Undo);
    assert_eq!(
        shown(&app, &mock),
        name(BUILT_IN, false, None),
        "the load undone"
    );
    assert_eq!(app.state.undo.future.len(), 2, "switch, load");
    mock.set_writes_pending(false);
    mock.set_host_outcome(SetOutcome::Ignored);
    app.update(Message::HostChanged);
    assert_eq!(app.state.ab.active, SlotLetter::B, "the switch redone");
    assert_eq!(
        (app.state.undo.past.len(), app.state.undo.future.len()),
        (2, 0)
    );
    assert_eq!(
        shown(&app, &mock),
        name(LOW, true, Some(LOW)),
        "rolled back"
    );
    assert!(!holds(&temp, &app, LOW), "the entered slot is not Low's");
    mock.assert_bracketed();
}

// The bar's `Save` (`Message::SavePreset`, `SauceApp::save_preset`).

/// The rig with `Low` loaded and band 1's gain one wheel notch up (a preset parameter: the state
/// is no longer `Low`'s file), the call log cleared.
fn loaded_and_edited() -> (TempStore, Arc<MockBackend>, SauceApp) {
    let (temp, mock, mut app) = rig();
    app.load_named(LOW);
    app.update(notch(0));
    assert_eq!(shown(&app, &mock), name(LOW, true, Some(LOW)), "edited");
    assert!(!holds(&temp, &app, LOW));
    mock.clear_calls();
    (temp, mock, app)
}

/// [`untouched`]'s observables.
type Untouched = (
    EqSnapshot,
    usize,
    usize,
    crate::bar::BarState,
    (String, bool, Option<String>),
);

/// What a save must leave alone: the snapshot, the history's depth both ways, Copy's lit
/// state, the bar's name, tone and session name.
fn untouched(app: &SauceApp, mock: &MockBackend) -> Untouched {
    (
        app.state.snapshot.clone(),
        app.state.undo.past.len(),
        app.state.undo.future.len(),
        app.bar_state(),
        shown(app, mock),
    )
}

/// The preset file `name` as the store reads it.
fn stored(temp: &TempStore, name: &str) -> Preset {
    temp.store.load(name).expect("stored")
}

/// `Save` with a saved preset loaded writes `Preset::of` the live slot over its file, with no
/// question (the file existed), then marks the position as the preset's: the name at the normal
/// tone, the session's name the preset's. No undo state, no parameter change, no host call.
#[test]
fn save_writes_the_live_state_over_the_loaded_preset_and_marks_it() {
    let (temp, mock, mut app) = loaded_and_edited();
    let (snapshot, past, future) = (
        app.state.snapshot.clone(),
        app.state.undo.past.len(),
        app.state.undo.future.len(),
    );
    app.update(Message::SavePreset);
    app.settle_saves();
    assert_eq!(
        stored(&temp, LOW),
        Preset::of(&app.state.snapshot),
        "the file"
    );
    assert_eq!(app.state.snapshot, snapshot, "no parameter change");
    assert_eq!(
        (app.state.undo.past.len(), app.state.undo.future.len()),
        (past, future),
        "no undo state"
    );
    assert_eq!(mock.calls(), [], "no host call");
    assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)));
    assert_eq!(
        temp.store.list().names,
        [BUILT_IN, HIGH, LOW],
        "no other file"
    );
}

/// A save whose loaded preset's file has gone writes the file again under that name.
#[test]
fn save_with_the_loaded_presets_file_gone_writes_it_again() {
    let (temp, mock, mut app) = loaded_and_edited();
    std::fs::remove_file(temp.store.dir().join("Low.json")).expect("remove");
    assert_eq!(save_now(&mut app), Saved::Written(LOW.to_owned()));
    assert_eq!(stored(&temp, LOW), Preset::of(&app.state.snapshot));
    assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)));
    assert_eq!(mock.calls(), []);
}

/// Undo after a save steps the state back as usual; the name stays the saved one and dims (the
/// state is no longer the file's); Redo brings back the saved state at the normal tone.
#[test]
fn undo_after_a_save_dims_the_saved_name_and_redo_restores_its_tone() {
    let (temp, mock, mut app) = loaded_and_edited();
    app.update(Message::SavePreset);
    app.settle_saves();
    app.update(Message::Undo);
    assert_eq!(shown(&app, &mock), name(LOW, true, Some(LOW)), "Undo");
    assert!(!holds(&temp, &app, LOW));
    app.update(Message::Redo);
    assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)), "Redo");
    assert!(holds(&temp, &app, LOW));
    mock.assert_bracketed();
}

/// The store's folder made unwritable (a file stands where the folder is): `Save` changes
/// nothing — the mark, the dimmed name, the session's name, the history and the state stay —
/// and the error goes to stderr once: not again while it repeats; again after a save that
/// wrote.
#[test]
fn a_failed_save_changes_nothing_and_reports_once() {
    let (temp, mock, mut app) = loaded_and_edited();
    let dir = temp.store.dir().to_owned();
    let low = std::fs::read(dir.join("Low.json")).expect("Low's file");
    let block_dir = || {
        std::fs::remove_dir_all(&dir).expect("remove the folder");
        std::fs::write(&dir, b"").expect("a file in its place");
    };
    let free_dir = || {
        std::fs::remove_file(&dir).expect("remove the file");
        std::fs::create_dir_all(&dir).expect("the folder");
        std::fs::write(dir.join("Low.json"), &low).expect("Low back");
    };
    block_dir();
    let before = untouched(&app, &mock);
    assert_eq!(save_now(&mut app), Saved::Failed { reported: true });
    assert_eq!(untouched(&app, &mock), before, "nothing changes");
    assert_eq!(
        shown(&app, &mock),
        name(LOW, true, Some(LOW)),
        "still dimmed"
    );
    assert_eq!(
        save_now(&mut app),
        Saved::Failed { reported: false },
        "once"
    );
    app.update(Message::SavePreset);
    app.settle_saves();
    assert_eq!(untouched(&app, &mock), before, "through the message");
    assert_eq!(mock.calls(), []);
    free_dir();
    assert_eq!(save_now(&mut app), Saved::Written(LOW.to_owned()));
    assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)));
    block_dir();
    assert_eq!(
        save_now(&mut app),
        Saved::Failed { reported: true },
        "after a write"
    );
    free_dir();
}

/// A loaded name the save rule refuses — a hand-made file the list takes under its wider rule
/// (`Mix vocals.`, `CON`) — opens the save field instead: nothing is written and nothing changes.
#[test]
fn save_with_a_loaded_name_a_save_refuses_opens_the_save_field() {
    for hand_made in ["Mix vocals.", "CON"] {
        let (temp, mock, mut app) = rig();
        let dir = temp.store.dir().to_owned();
        let file = dir.join(format!("{hand_made}.json"));
        std::fs::copy(dir.join("Low.json"), &file).expect("a hand-made file");
        app.load_named(hand_made);
        app.update(notch(0));
        assert_eq!(shown(&app, &mock), name(hand_made, true, Some(hand_made)));
        let on_disk = std::fs::read(&file).expect("the file");
        mock.clear_calls();
        let before = untouched(&app, &mock);
        assert_eq!(save_now(&mut app), Saved::ToField, "{hand_made}");
        app.update(Message::SavePreset);
        app.settle_saves();
        assert_eq!(
            untouched(&app, &mock),
            before,
            "{hand_made}: nothing changes"
        );
        assert_eq!(
            std::fs::read(&file).expect("the file"),
            on_disk,
            "{hand_made}"
        );
        assert_eq!(mock.calls(), []);
    }
}

/// `Save` while the host has not taken every write: the save reads the UI's snapshot and sends
/// nothing, so it still writes and marks.
#[test]
fn save_while_the_host_is_behind_still_writes() {
    let (temp, mock, mut app) = loaded_and_edited();
    mock.set_writes_pending(true);
    app.update(Message::SavePreset);
    app.settle_saves();
    assert_eq!(stored(&temp, LOW), Preset::of(&app.state.snapshot));
    assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)));
    assert_eq!(mock.calls(), []);
}

/// The mark uses the name the store wrote under, never the loaded string: `Low` loaded, edited,
/// then the loaded name spelled `low` (as a case-blind file system loads `Low.json` under
/// it); `Save` writes over `Low.json` and shows `Low`. Undo, Undo, Redo: the name is dimmed
/// exactly when the state is not the file's (the load's Redo lands on the state before the
/// edit, which the file no longer holds).
#[test]
fn a_save_marks_under_the_files_spelling() {
    let (temp, mock, mut app) = loaded_and_edited();
    app.preset_label = Arc::from("low");
    assert_eq!(save_now(&mut app), Saved::Written(LOW.to_owned()));
    assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)), "saved");
    assert_eq!(temp.store.list().names, [BUILT_IN, HIGH, LOW], "one file");
    let steps = [
        (Message::Undo, name(LOW, true, Some(LOW))),
        (Message::Undo, name(BUILT_IN, false, None)),
        (Message::Redo, name(LOW, true, Some(LOW))),
    ];
    for (n, (step, want)) in steps.into_iter().enumerate() {
        app.update(step);
        assert_eq!(shown(&app, &mock), want, "step {n}");
        assert_eq!(
            want.1,
            !is_shown_file(&temp, &app, &mock),
            "step {n}: the rule"
        );
    }
}

/// `Save` during a knob turn (a lost release) closes the turn first: its end is the only host
/// call, the file holds the turned value, the turn's next value writes nothing, and the name
/// shows at the normal tone.
#[test]
fn a_save_during_a_knob_turn_closes_the_turn_first() {
    use crate::knob::KnobAction;
    use crate::panel::KnobId;
    let knob = |action| Message::Panel {
        knob: KnobId::Gain,
        action,
        size: window(),
    };
    let (temp, mock, mut app) = rig();
    app.load_named(LOW);
    app.state.select_only(b0());
    app.update(knob(KnobAction::BeginEdit));
    app.update(knob(KnobAction::Set(0.8)));
    mock.clear_calls();
    app.update(Message::SavePreset);
    app.settle_saves();
    let calls = mock.calls();
    assert!(
        !calls.is_empty() && calls.iter().all(|c| matches!(c, Call::End(_))),
        "only the turn's end: {calls:?}"
    );
    assert_eq!(stored(&temp, LOW), Preset::of(&app.state.snapshot));
    mock.clear_calls();
    app.update(knob(KnobAction::Set(0.9)));
    assert_eq!(mock.calls(), [], "the turn's next value writes nothing");
    assert!(holds(&temp, &app, LOW));
    assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)));
}

// The save's write off the UI thread: the click takes the state and the name, a
// worker thread writes, the result is applied when it returns (`SauceApp::poll_saves`).

/// A write that blocks until the test releases it: each write tells `entered` its name and the
/// state it writes, waits for one token on `release` (at most 10 s), then writes through the
/// store (or fails with `fail` set).
struct Gate {
    entered: std::sync::mpsc::Receiver<(String, Preset)>,
    release: std::sync::mpsc::Sender<()>,
}

impl Gate {
    fn on(app: &mut SauceApp, fail: bool) -> Gate {
        use std::sync::mpsc::channel;
        let (tell, entered) = channel();
        let (release, wait) = channel::<()>();
        let wait = std::sync::Mutex::new(wait);
        app.set_preset_writer(Arc::new(move |store, name, preset| {
            tell.send((name.to_owned(), preset.clone())).expect("told");
            let token = wait.lock().expect("the gate").recv_timeout(SECONDS_10);
            token.expect("released within 10 s");
            if fail {
                return Err(crate::preset::PresetError::Io(
                    std::io::ErrorKind::PermissionDenied,
                    "refused".to_owned(),
                ));
            }
            store.save_under(name, preset)
        }));
        Gate { entered, release }
    }

    /// The next write's name and state, once its thread is inside the write.
    fn entered(&self) -> (String, Preset) {
        self.entered
            .recv_timeout(SECONDS_10)
            .expect("a write began")
    }

    fn release(&self) {
        self.release.send(()).expect("released");
    }
}

const SECONDS_10: std::time::Duration = std::time::Duration::from_secs(10);

/// The UI's update returns while the write is still blocked on the disk: nothing is marked or
/// named yet, a frame tick finds no result (and the frames keep coming while the write is in
/// flight); once the write returns, the next tick applies it as the synchronous save did.
#[test]
fn v02_save_lag_the_update_returns_before_the_write_completes() {
    let (temp, mock, mut app) = loaded_and_edited();
    let gate = Gate::on(&mut app, false);
    let click = Preset::of(&app.state.snapshot);
    app.update(Message::SavePreset);
    assert_eq!(gate.entered(), (LOW.to_owned(), click.clone()), "writing");
    assert_eq!(shown(&app, &mock), name(LOW, true, Some(LOW)), "not yet");
    assert!(!holds(&temp, &app, LOW), "the file not yet written");
    assert!(app.animating(), "frame ticks while the write is in flight");
    app.update(Message::Tick(std::time::Instant::now()));
    assert_eq!(app.poll_saves(), [], "no result while blocked");
    assert_eq!(shown(&app, &mock), name(LOW, true, Some(LOW)));
    gate.release();
    // The write returns on its own thread; a tick applies it (bounded: 10 s).
    let until = std::time::Instant::now() + SECONDS_10;
    while app.animating() && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(1));
        app.update(Message::Tick(std::time::Instant::now()));
    }
    assert!(!app.animating(), "applied by a tick");
    assert_eq!(stored(&temp, LOW), click);
    assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)), "marked");
    assert_eq!(mock.calls(), [], "no host call");
}

/// An edit made while the write runs: the file holds the click's state, so the name dims (the
/// current state is not the file's), and Undo back to the click's state shows it at the normal
/// tone; Redo dims it again.
#[test]
fn v02_save_lag_an_edit_during_the_write_keeps_the_preset_modified() {
    let (temp, mock, mut app) = loaded_and_edited();
    let gate = Gate::on(&mut app, false);
    let click = Preset::of(&app.state.snapshot);
    app.update(Message::SavePreset);
    gate.entered();
    app.update(notch(10_000));
    assert_ne!(Preset::of(&app.state.snapshot), click, "edited");
    gate.release();
    assert_eq!(app.settle_saves(), [Saved::Written(LOW.to_owned())]);
    assert_eq!(stored(&temp, LOW), click, "the click's state written");
    assert_eq!(shown(&app, &mock), name(LOW, true, Some(LOW)), "modified");
    app.update(Message::Undo);
    assert_eq!(Preset::of(&app.state.snapshot), click);
    assert_eq!(
        shown(&app, &mock),
        name(LOW, false, Some(LOW)),
        "the file's"
    );
    app.update(Message::Redo);
    assert_eq!(shown(&app, &mock), name(LOW, true, Some(LOW)), "Redo");
}

/// An Undo below the click's state and a new edit during the write: the click's state has left
/// the history, so no state is marked as the file's — the name stays dimmed after the write, and
/// after an Undo too.
#[test]
fn v02_save_lag_a_click_state_dropped_during_the_write_marks_nothing() {
    let (temp, mock, mut app) = loaded_and_edited();
    let gate = Gate::on(&mut app, false);
    let click = Preset::of(&app.state.snapshot);
    app.update(Message::SavePreset);
    gate.entered();
    app.update(Message::Undo);
    app.update(Message::DisplayRange(DisplayRange::Db30));
    gate.release();
    assert_eq!(app.settle_saves(), [Saved::Written(LOW.to_owned())]);
    assert_eq!(stored(&temp, LOW), click);
    assert_eq!(shown(&app, &mock), name(LOW, true, Some(LOW)), "modified");
    app.update(Message::Undo);
    assert_eq!(
        shown(&app, &mock),
        name(LOW, true, Some(LOW)),
        "not the file's"
    );
}

/// Two saves in a row: the second click queues behind the first write (it starts only after the
/// first returned and was applied), the writes run in click order with each click's state, and
/// the file ends with the second's; the name ends at the normal tone (the second click's state is
/// the current one).
#[test]
fn v02_save_lag_two_saves_in_a_row_write_in_order() {
    let (temp, mock, mut app) = loaded_and_edited();
    let gate = Gate::on(&mut app, false);
    let first = Preset::of(&app.state.snapshot);
    app.update(Message::SavePreset);
    assert_eq!(gate.entered(), (LOW.to_owned(), first.clone()));
    app.update(notch(10_000));
    let second = Preset::of(&app.state.snapshot);
    assert_ne!(first, second);
    app.update(Message::SavePreset);
    assert!(
        (gate
            .entered
            .recv_timeout(std::time::Duration::from_millis(100)))
        .is_err(),
        "the second write waits for the first"
    );
    gate.release();
    gate.release();
    let done = app.settle_saves();
    assert_eq!(gate.entered(), (LOW.to_owned(), second.clone()), "then");
    assert_eq!(done, [LOW, LOW].map(|n| Saved::Written(n.to_owned())));
    assert_eq!(stored(&temp, LOW), second);
    assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)));
    app.update(Message::Undo);
    assert_eq!(Preset::of(&app.state.snapshot), first);
    assert_eq!(
        shown(&app, &mock),
        name(LOW, true, Some(LOW)),
        "file holds the second"
    );
}

/// A failed write, applied when it returns: nothing changes (the mark, the dimmed name, the
/// session's name, the history), text 10 shows under the name; through the save field the field
/// stays open while its write runs, its text wholly selected, taking no event, and the failure
/// shows in it with the field still open (P-30).
#[test]
fn v02_save_lag_a_failed_write_is_applied_when_it_returns() {
    use crate::bar::message::Failure;
    use crate::entry::save::SaveField;
    use crate::widgets::entry_logic::EntryEvent;
    let (_temp, mock, mut app) = loaded_and_edited();
    let gate = Gate::on(&mut app, true);
    let before = untouched(&app, &mock);
    app.update(Message::SavePreset);
    gate.entered();
    assert_eq!(app.failure(), None, "not before the write returns");
    gate.release();
    assert_eq!(app.settle_saves(), [Saved::Failed { reported: true }]);
    assert_eq!(untouched(&app, &mock), before);
    assert_eq!(shown(&app, &mock), name(LOW, true, Some(LOW)));
    assert_eq!(app.failure(), Some(Failure::SaveFailed));
    // The field: Enter keeps it open, selected again, deaf while the write runs; the failure
    // shows in it, never closed.
    app.update(Message::OpenSaveField);
    let opened = app.save_field().cloned().expect("open");
    let enter = crate::entry::save::Event::Field(EntryEvent::Commit(SaveField, LOW.to_owned()));
    app.update(Message::SaveField(enter.clone()));
    gate.entered();
    let writing = app.save_field().cloned().expect("open while writing");
    assert_eq!(writing.session().text(), opened.session().text());
    assert_ne!(
        writing.session().generation(),
        opened.session().generation(),
        "its text selected again"
    );
    for ignored in [
        crate::entry::save::Event::Input("typed".to_owned()),
        enter,
        crate::entry::save::Event::Away,
        crate::entry::save::Event::Field(EntryEvent::Cancel(SaveField)),
    ] {
        app.update(Message::SaveField(ignored));
        assert_eq!(app.save_field(), Some(&writing), "no event while writing");
    }
    gate.release();
    assert_eq!(app.settle_saves(), [Saved::Failed { reported: false }]);
    let field = app.save_field().expect("still open");
    assert_eq!(field.failure(), Some(Failure::SaveFailed));
    assert_eq!(field.session().text(), opened.session().text());
    assert_eq!(untouched(&app, &mock), before);
    assert!(
        (gate
            .entered
            .recv_timeout(std::time::Duration::from_millis(100)))
        .is_err(),
        "the Enter while writing wrote nothing"
    );
}

// The save off the UI thread, continued: which name a save writes and shows, the editor closed during a write,
// the field open while its write runs.

/// The save field's Enter on the typed `name` (the field opened on the loaded name first).
fn save_as_in_field(app: &mut SauceApp, name: &str) {
    use crate::entry::save::{Event, SaveField};
    use crate::widgets::entry_logic::EntryEvent;
    app.update(Message::OpenSaveField);
    app.update(Message::SaveField(Event::Input(name.to_owned())));
    let enter = Event::Field(EntryEvent::Commit(SaveField, name.to_owned()));
    app.update(Message::SaveField(enter));
}

/// Ruling 1: a `Save` takes its name when its write starts. `Save as X`, then `Save` while X's
/// write is in flight: both writes go to X (the second with the second click's state), `Low`'s
/// file is untouched, X is shown at the normal tone and is the session's name — as when the
/// writes ran on the click.
#[test]
fn v02_save_lag_rev1_save_as_then_save_in_flight_both_write_the_typed_name() {
    let (temp, mock, mut app) = loaded_and_edited();
    let low = stored(&temp, LOW);
    let gate = Gate::on(&mut app, false);
    let first = Preset::of(&app.state.snapshot);
    save_as_in_field(&mut app, "X");
    assert_eq!(gate.entered(), ("X".to_owned(), first.clone()));
    app.update(notch(10_000));
    let second = Preset::of(&app.state.snapshot);
    assert_ne!(first, second);
    assert_eq!(app.preset_label(), LOW, "X not yet written");
    app.update(Message::SavePreset);
    gate.release();
    assert_eq!(gate.entered(), ("X".to_owned(), second.clone()), "to X");
    gate.release();
    let written = app.settle_saves();
    assert_eq!(written, ["X", "X"].map(|n| Saved::Written(n.to_owned())));
    assert_eq!(stored(&temp, "X"), second);
    assert_eq!(stored(&temp, LOW), low, "Low untouched");
    assert_eq!(shown(&app, &mock), name("X", false, Some("X")));
}

/// Ruling 1: a preset loaded while a `Save`'s write runs. The file is written with the click's
/// state, and nothing else changes: the loaded name stays on the bar at the normal tone, the
/// session keeps the loaded name, no message; Undo of the load brings back `Low` dimmed (no
/// position was marked as the written file).
#[test]
fn v02_save_lag_rev1_a_load_during_the_write_keeps_the_loaded_name() {
    let (temp, mock, mut app) = loaded_and_edited();
    let gate = Gate::on(&mut app, false);
    let click = Preset::of(&app.state.snapshot);
    app.update(Message::SavePreset);
    assert_eq!(gate.entered(), (LOW.to_owned(), click.clone()));
    app.load_named(HIGH);
    assert_eq!(shown(&app, &mock), name(HIGH, false, Some(HIGH)));
    gate.release();
    assert_eq!(app.settle_saves(), [Saved::Written(LOW.to_owned())]);
    assert_eq!(stored(&temp, LOW), click, "written");
    assert_eq!(shown(&app, &mock), name(HIGH, false, Some(HIGH)), "kept");
    assert_eq!(app.failure(), None);
    app.update(Message::Undo);
    assert_eq!(Preset::of(&app.state.snapshot), click);
    assert_eq!(shown(&app, &mock), name(LOW, true, Some(LOW)), "no mark");
}

/// Ruling 2: the editor closed while a `Save` writes and a `Save as X` waits behind it. The close
/// does not wait; after it both writes complete in click order, each with its click's state, and
/// the session's name becomes X.
#[test]
fn v02_save_lag_rev1_writes_outlive_the_editor() {
    let (temp, mock, mut app) = loaded_and_edited();
    let gate = Gate::on(&mut app, false);
    let first = Preset::of(&app.state.snapshot);
    app.update(Message::SavePreset);
    assert_eq!(gate.entered(), (LOW.to_owned(), first.clone()));
    app.update(notch(10_000));
    let second = Preset::of(&app.state.snapshot);
    save_as_in_field(&mut app, "X");
    let closing = std::time::Instant::now();
    drop(app);
    assert!(
        closing.elapsed() < std::time::Duration::from_secs(1),
        "the close does not wait for the write"
    );
    gate.release();
    assert_eq!(gate.entered(), ("X".to_owned(), second.clone()), "then X");
    gate.release();
    // The worker finishes on its own (bounded: 10 s).
    let until = std::time::Instant::now() + SECONDS_10;
    while mock.preset_name().as_deref() != Some("X") && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(
        mock.preset_name().as_deref(),
        Some("X"),
        "the session's name"
    );
    assert_eq!(stored(&temp, LOW), first);
    assert_eq!(stored(&temp, "X"), second);
}

/// Ruling 3: the save field's Enter keeps the field open (its text selected, no event taken)
/// while its write runs; the written result closes it and shows the name.
#[test]
fn v02_save_lag_rev1_the_field_stays_open_while_its_write_runs() {
    use crate::entry::save::{Event, SaveField};
    use crate::widgets::entry_logic::EntryEvent;
    let (temp, mock, mut app) = loaded_and_edited();
    let gate = Gate::on(&mut app, false);
    let click = Preset::of(&app.state.snapshot);
    save_as_in_field(&mut app, "X");
    gate.entered();
    let writing = app.save_field().cloned().expect("open while writing");
    let escape = Event::Field(EntryEvent::Cancel(SaveField));
    app.update(Message::SaveField(escape));
    assert_eq!(app.save_field(), Some(&writing), "Escape ignored");
    gate.release();
    assert_eq!(app.settle_saves(), [Saved::Written("X".to_owned())]);
    assert!(app.save_field().is_none(), "closed by the write");
    assert_eq!(stored(&temp, "X"), click);
    assert_eq!(shown(&app, &mock), name("X", false, Some("X")));
}

/// A write whose thread ends without a result (it panicked) is a failed write.
#[test]
fn v02_save_lag_a_write_that_never_returns_a_result_fails() {
    let (_temp, mock, mut app) = loaded_and_edited();
    app.set_preset_writer(Arc::new(|_, _, _| panic!("the write's thread ends")));
    let before = untouched(&app, &mock);
    assert_eq!(save_now(&mut app), Saved::Failed { reported: true });
    assert_eq!(untouched(&app, &mock), before);
}

/// Waits (at most 10 s) until `done` holds, then says whether it does.
fn within_10_s(done: impl Fn() -> bool) -> bool {
    let until = std::time::Instant::now() + SECONDS_10;
    while !done() && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    done()
}

/// Revision 2, item 1: the save worker holds the instance's name handle, never the window's
/// backend. The editor closed while a `Save as X` writes: the window's backend goes with it at
/// once, on the closing thread (only the test's handle is left: in the plug-in its `Drop` releases
/// a held solo and writes the window's keys there); the write still lands after the close and
/// the session's name becomes X.
#[test]
fn v02_save_lag_rev2_the_window_backend_drops_at_the_close() {
    let (temp, mock, mut app) = loaded_and_edited();
    let gate = Gate::on(&mut app, false);
    let click = Preset::of(&app.state.snapshot);
    save_as_in_field(&mut app, "X");
    assert_eq!(gate.entered(), ("X".to_owned(), click.clone()));
    drop(app);
    assert_eq!(
        Arc::strong_count(&mock),
        1,
        "the window's backend dropped at the close"
    );
    assert_eq!(mock.preset_name().as_deref(), Some(LOW), "not yet");
    gate.release();
    assert!(
        within_10_s(|| mock.preset_name().as_deref() == Some("X")),
        "the session's name"
    );
    assert_eq!(stored(&temp, "X"), click);
}

/// Revision 2, item 2: a write that panics is a failed write — stderr once and text 10 with the
/// window there — and the queue runs on: the next save writes.
#[test]
fn v02_save_lag_rev2_a_panicking_write_fails_and_later_saves_run() {
    use crate::bar::message::Failure;
    use std::sync::atomic::{AtomicBool, Ordering};
    let (temp, mock, mut app) = loaded_and_edited();
    let panicked = AtomicBool::new(false);
    app.set_preset_writer(Arc::new(move |store, name, preset| {
        assert!(
            panicked.swap(true, Ordering::Relaxed),
            "the first write panics"
        );
        store.save_under(name, preset)
    }));
    let before = untouched(&app, &mock);
    assert_eq!(save_now(&mut app), Saved::Failed { reported: true });
    assert_eq!(untouched(&app, &mock), before);
    assert_eq!(app.failure(), Some(Failure::SaveFailed), "text 10");
    assert_eq!(
        save_now(&mut app),
        Saved::Written(LOW.to_owned()),
        "the next save"
    );
    assert!(holds(&temp, &app, LOW));
    assert_eq!(
        (app.failure(), shown(&app, &mock)),
        (None, name(LOW, false, Some(LOW)))
    );
}

/// A name handle whose first `set_preset_name` panics, then sets the mock's name.
struct PanicsOnce {
    port: Arc<dyn crate::backend::PresetNamePort>,
    panicked: std::sync::atomic::AtomicBool,
}

impl crate::backend::PresetNamePort for PanicsOnce {
    fn preset_name(&self) -> Option<String> {
        self.port.preset_name()
    }

    fn set_preset_name(&self, name: Option<&str>) {
        let first = !self
            .panicked
            .swap(true, std::sync::atomic::Ordering::Relaxed);
        assert!(!first, "the first name set panics");
        self.port.set_preset_name(name);
    }
}

/// Revision 2, item 2: the name handle panics on a write returned after the close. That result's
/// name is lost (stderr once), the queue runs on: the `Save` queued behind it writes and names
/// the session.
#[test]
fn v02_save_lag_rev2_a_panicking_name_handle_leaves_the_queue_running() {
    let (temp, mock, mut app) = loaded_and_edited();
    app.set_preset_name_port(Arc::new(PanicsOnce {
        port: mock.preset_name_port(),
        panicked: std::sync::atomic::AtomicBool::new(false),
    }));
    let gate = Gate::on(&mut app, false);
    save_as_in_field(&mut app, "X");
    gate.entered();
    app.update(notch(10_000));
    let second = Preset::of(&app.state.snapshot);
    app.update(Message::SavePreset);
    drop(app);
    gate.release();
    assert_eq!(
        gate.entered(),
        ("X".to_owned(), second.clone()),
        "the queue runs on"
    );
    gate.release();
    assert!(
        within_10_s(|| mock.preset_name().as_deref() == Some("X")),
        "the session's name"
    );
    assert_eq!(stored(&temp, "X"), second);
}

/// Revision 2, item 3: `Save` of Low, then Low loaded again while its write runs. The load reads
/// the file as the save leaves it: the click's state, Low at the normal tone over what the file
/// holds (as when the save ran on the click).
#[test]
fn v02_save_lag_rev2_reloading_the_preset_being_saved_reads_the_saved_file() {
    let (temp, mock, mut app) = loaded_and_edited();
    let gate = Gate::on(&mut app, false);
    let click = Preset::of(&app.state.snapshot);
    app.update(Message::SavePreset);
    assert_eq!(gate.entered(), (LOW.to_owned(), click.clone()));
    let release = gate.release.clone();
    let releaser = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(50));
        release.send(()).expect("released");
    });
    app.load_named(LOW);
    releaser.join().expect("the releaser");
    assert_eq!(stored(&temp, LOW), click, "written");
    assert_eq!(
        Preset::of(&app.state.snapshot),
        click,
        "the saved state loaded"
    );
    assert!(holds(&temp, &app, LOW));
    assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)));
    assert_eq!(app.settle_saves(), [], "applied before the load");
}

// The save field (`Message::OpenSaveField`, `entry::save`, `SauceApp::on_save_field`): P-22 –
// P-26, P-30, P-32 from the field, through iced's `UserInterface` on the product layout where a
// press or a key is the point (`smoke_tests::Rig`), else through `SauceApp::update`.

mod save_field {
    use iced::event::Status::Captured;
    use iced::keyboard::{self, key};
    use iced::{Event, Point, mouse};
    use iced_test::runtime::UserInterface;

    use super::*;
    use crate::bar::layout::{Content, ITEMS, Icon, SAVE};
    use crate::entry::save::{self, SaveField};
    use crate::regions::Regions;
    use crate::scenes::REFERENCE_SIZE;
    use crate::smoke_tests::Rig;
    use crate::smoke_tests::typed_entry::{char_key, named, send_status, type_text};
    use crate::widgets::text_entry::{Mark, Shown};

    /// The product rig ([`Rig`], 1187 × 712) on a backend at [`start`] and a [`stocked`] store,
    /// `Flat` loaded, the call log cleared.
    pub(super) fn ui_rig() -> (TempStore, Rig) {
        let temp = stocked();
        let mut rig = Rig::with_regions(start(), &Regions::PRODUCT);
        let backend: Arc<dyn ParamBackend> = Arc::new(rig.mock.clone());
        let app = SauceApp::with_regions(backend, &Regions::PRODUCT);
        rig.app = app.with_presets(temp.store.clone());
        rig.app.update(Message::Resized(REFERENCE_SIZE));
        rig.mock.clear_calls();
        (temp, rig)
    }

    /// The centre of the product bar item showing `content`, at the rig's window
    /// (`bar::layout::ITEMS`).
    fn item(content: Content) -> Point {
        let item = ITEMS.iter().find(|i| i.content == content).expect("item");
        item.block_rect(REFERENCE_SIZE).center()
    }

    /// A left press and its release at `p`, each one shell iteration; both statuses.
    fn click(rig: &mut Rig, p: Point) -> [iced::event::Status; 2] {
        rig.move_to(p.x, p.y);
        let left = mouse::Button::Left;
        let press = send_status(rig, Event::Mouse(mouse::Event::ButtonPressed(left))).0;
        let release = send_status(rig, Event::Mouse(mouse::Event::ButtonReleased(left))).0;
        [press, release]
    }

    /// The bar's `Save` clicked.
    fn click_save(rig: &mut Rig) {
        click(rig, item(SAVE));
    }

    /// The open save field's text.
    fn text(app: &SauceApp) -> Option<String> {
        app.save_field().map(|f| f.session().text().to_owned())
    }

    /// The open field as drawn ([`Shown`]: its text and its caret or selection), read through
    /// the live widget tree.
    pub(super) fn drawn(rig: &mut Rig) -> Option<Shown> {
        use iced::advanced::widget::{Id, Operation};
        struct Find(Option<Shown>);
        impl Operation for Find {
            fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
                operate(self);
            }
            fn custom(
                &mut self,
                _: Option<&Id>,
                _: iced::Rectangle,
                state: &mut dyn std::any::Any,
            ) {
                if let Some(s) = state.downcast_ref::<Shown>() {
                    self.0 = Some(s.clone());
                }
            }
        }
        let cache = std::mem::take(&mut rig.cache);
        let mut ui = UserInterface::build(rig.app.view(), REFERENCE_SIZE, cache, &mut rig.renderer);
        let mut find = Find(None);
        ui.operate(&rig.renderer, &mut find);
        rig.cache = ui.into_cache();
        find.0
    }

    /// The field drawn with `text` wholly selected (an empty text: the caret at the start).
    pub(super) fn selected(text: &str) -> Shown {
        let n = text.chars().count();
        let mark = if n == 0 {
            Mark::Caret(0)
        } else {
            Mark::Selection(0, n)
        };
        Shown {
            text: text.to_owned(),
            mark,
        }
    }

    /// The stored files' names, in the list's order.
    fn files(temp: &TempStore) -> Vec<String> {
        temp.store
            .list()
            .names
            .iter()
            .map(|n| n.to_string())
            .collect()
    }

    /// Band 1's gain one wheel notch up: the state is no longer the loaded preset's.
    fn edited(rig: &mut Rig) {
        rig.app.update(notch(0));
        rig.mock.clear_calls();
    }

    /// P-22, P-23: `Save` with `Flat` loaded opens the field in the preset name's rectangle,
    /// empty, the caret at the start (its placeholder is the layer's: `ds_v02_l11_placeholder`);
    /// `Save` drawn open, the keyboard taken. Opening writes nothing, records nothing and calls
    /// nothing.
    #[test]
    fn p22_p23_save_with_flat_loaded_opens_an_empty_field_over_the_name() {
        let (temp, mut rig) = ui_rig();
        edited(&mut rig);
        let before = untouched(&rig.app, &rig.mock);
        click_save(&mut rig);
        assert_eq!(text(&rig.app).as_deref(), Some(""), "open, empty");
        assert_eq!(
            drawn(&mut rig),
            Some(selected("")),
            "the caret at the start"
        );
        let name = ITEMS.iter().find(|i| i.content == Content::PresetName);
        let block = name.expect("name").block_rect(REFERENCE_SIZE);
        assert_eq!(save::rect(&Regions::PRODUCT, REFERENCE_SIZE), Some(block));
        assert_eq!(
            (block.x, block.y, block.width, block.height),
            (394.0, 3.0, 180.0, 19.0),
            "g + 22, 3, n × 19 (g 372, n 180 at 1187)"
        );
        assert!(rig.app.keyboard_taken());
        assert!(rig.app.bar_look().save_open && rig.app.bar_look().covered);
        assert_eq!(untouched(&rig.app, &rig.mock), before);
        assert_eq!(rig.mock.calls(), []);
        assert_eq!(files(&temp), [BUILT_IN, HIGH, LOW], "nothing written");
    }

    /// The save field's placeholder as the layer draws it, read through the live widget tree.
    fn placeholder(rig: &mut Rig) -> Option<crate::entry::layer::PlaceholderShown> {
        placeholder_in(rig).map(|(shown, _)| shown)
    }

    /// [`placeholder`] with the field's rectangle it is placed in.
    fn placeholder_in(
        rig: &mut Rig,
    ) -> Option<(crate::entry::layer::PlaceholderShown, iced::Rectangle)> {
        use crate::entry::layer::PlaceholderShown;
        use iced::advanced::widget::{Id, Operation};
        struct Find(Option<(PlaceholderShown, iced::Rectangle)>);
        impl Operation for Find {
            fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
                operate(self);
            }
            fn custom(
                &mut self,
                _: Option<&Id>,
                field: iced::Rectangle,
                state: &mut dyn std::any::Any,
            ) {
                if let Some(s) = state.downcast_ref::<PlaceholderShown>() {
                    self.0 = Some((*s, field));
                }
            }
        }
        let cache = std::mem::take(&mut rig.cache);
        let mut ui = UserInterface::build(rig.app.view(), REFERENCE_SIZE, cache, &mut rig.renderer);
        let mut find = Find(None);
        ui.operate(&rig.renderer, &mut find);
        rig.cache = ui.into_cache();
        find.0
    }

    /// L-11 (`ds_v02_l11_placeholder`): the field opened with `Flat` loaded draws `Preset name`
    /// at x 11.5 in the field (394 + 11.5 at 1187), on the field's text line; a typed `D` hides
    /// it; Backspace shows it again; the field opened on a loaded name (`Low`, wholly selected)
    /// shows none. Enter on the empty field saves nothing. The empty field's caret stands at
    /// the text's start, x 8 … 10 in the field (402 … 404 at 1187), so the placeholder
    /// keeps one caret gap (1.5) after it and a whole pixel column (x 10 in the field) stays
    /// clear between them (rev. 1, the built audit's L-11 finding: the caret was at 9.5 … 11.5).
    #[test]
    fn ds_v02_l11_placeholder() {
        use crate::widgets::text_entry::{FieldKind, MarkAt, place};
        let (temp, mut rig) = ui_rig();
        click_save(&mut rig);
        let (shown, field) = placeholder_in(&mut rig).expect("drawn while empty");
        assert_eq!(shown.text, "Preset name");
        let look = FieldKind::Save.look();
        let line = look.line_px();
        assert_eq!(
            shown.at,
            Point::new(394.0 + 11.5, 3.0 + 19.0 / 2.0 - line / 2.0)
        );
        let pad = look.padding(field.height);
        let room = iced::Rectangle {
            x: field.x + pad.left,
            width: field.width - pad.left - pad.right,
            ..field
        };
        let empty = MarkAt::Caret {
            x: 0.0,
            at_end: true,
        };
        let caret = place(&look, field, room, 0.0, 0.0, empty).caret;
        let caret = caret.expect("the empty field's caret");
        let right = caret.x + caret.width;
        assert_eq!(
            (caret.x, right),
            (394.0 + 8.0, 394.0 + 10.0),
            "at the start"
        );
        assert_eq!(shown.at.x - right, 1.5, "one caret gap to the placeholder");
        assert!(
            right.ceil() < shown.at.x.floor(),
            "a clear column between them"
        );
        type_text(&mut rig, "D");
        assert_eq!(text(&rig.app).as_deref(), Some("D"));
        assert_eq!(placeholder(&mut rig), None, "gone with the first character");
        named(&mut rig, key::Named::Backspace);
        assert_eq!(text(&rig.app).as_deref(), Some(""));
        assert_eq!(placeholder(&mut rig), Some(shown), "back when emptied");
        named(&mut rig, key::Named::Enter);
        assert_eq!(
            files(&temp),
            [BUILT_IN, HIGH, LOW],
            "not text: nothing saved"
        );
        named(&mut rig, key::Named::Escape);
        rig.app.load_named(LOW);
        rig.app.update(Message::OpenSaveField);
        assert_eq!(drawn(&mut rig), Some(selected(LOW)));
        assert_eq!(placeholder(&mut rig), None, "opened on a name");
    }

    /// P-23 with C10: a loaded name the save rule refuses (a hand-made `Mix vocals..json`) opens
    /// the field on that name, wholly selected.
    #[test]
    fn p23_a_refused_loaded_name_opens_the_field_on_it_selected() {
        let (temp, mut rig) = ui_rig();
        let dir = temp.store.dir().to_owned();
        std::fs::copy(dir.join("Low.json"), dir.join("Mix vocals..json")).expect("hand-made");
        rig.app.load_named("Mix vocals.");
        click_save(&mut rig);
        assert_eq!(text(&rig.app).as_deref(), Some("Mix vocals."));
        assert_eq!(drawn(&mut rig), Some(selected("Mix vocals.")));
    }

    /// P-24, P-27 from the field: a name typed, Enter: the live slot written as that file, the
    /// field closed, the name at the normal tone, the session's name set (review finding 1, the
    /// field's path); no undo state, no host call — also while the host is behind (C12).
    #[test]
    fn p24_enter_writes_the_typed_name_and_marks_it() {
        let (temp, mut rig) = ui_rig();
        edited(&mut rig);
        let undo = &rig.app.state.undo;
        let (past, future) = (undo.past.len(), undo.future.len());
        assert_eq!(shown(&rig.app, &rig.mock), name(BUILT_IN, true, None));
        click_save(&mut rig);
        type_text(&mut rig, "Vocal");
        rig.mock.set_writes_pending(true);
        assert_eq!(named(&mut rig, key::Named::Enter), Captured);
        rig.app.settle_saves();
        assert_eq!(rig.app.save_field(), None, "closed");
        assert_eq!(stored(&temp, "Vocal"), Preset::of(&rig.app.state.snapshot));
        let saved = name("Vocal", false, Some("Vocal"));
        assert_eq!(shown(&rig.app, &rig.mock), saved);
        let undo = &rig.app.state.undo;
        let depth = (undo.past.len(), undo.future.len());
        assert_eq!(depth, (past, future), "no undo state");
        assert_eq!(rig.mock.calls(), [], "no host call");
        assert!(!rig.app.bar_look().save_open && !rig.app.keyboard_taken());
    }

    /// P-26: the field opened on the loaded preset's name (`Save as` on a saved preset), Enter on
    /// the unchanged name saves over it, as `Save` does.
    #[test]
    fn p26_enter_on_the_unchanged_loaded_name_saves_over_it() {
        let (temp, mut rig) = ui_rig();
        rig.app.load_named(LOW);
        edited(&mut rig);
        rig.app.update(Message::OpenSaveField);
        assert_eq!(drawn(&mut rig), Some(selected(LOW)));
        assert_eq!(named(&mut rig, key::Named::Enter), Captured);
        rig.app.settle_saves();
        assert_eq!(rig.app.save_field(), None);
        assert_eq!(stored(&temp, LOW), Preset::of(&rig.app.state.snapshot));
        assert_eq!(shown(&rig.app, &rig.mock), name(LOW, false, Some(LOW)));
        assert_eq!(files(&temp), [BUILT_IN, HIGH, LOW]);
        assert_eq!(rig.mock.calls(), []);
    }

    /// P-24: Escape closes the field with nothing written; the mark and the dimmed name stay.
    /// The key goes nowhere else (captured).
    #[test]
    fn p24_escape_closes_the_field_and_writes_nothing() {
        let (temp, mut rig) = ui_rig();
        edited(&mut rig);
        let before = untouched(&rig.app, &rig.mock);
        click_save(&mut rig);
        type_text(&mut rig, "Vocal");
        assert_eq!(named(&mut rig, key::Named::Escape), Captured);
        assert_eq!(rig.app.save_field(), None);
        assert_eq!(untouched(&rig.app, &rig.mock), before);
        assert_eq!(files(&temp), [BUILT_IN, HIGH, LOW]);
        assert_eq!(rig.mock.calls(), []);
    }

    /// P-24: a click away on the plot closes the field with nothing written; the press and its
    /// release are taken by the field's layer, so no band is made there.
    #[test]
    fn p24_a_click_away_on_the_plot_closes_the_field_and_writes_nothing() {
        let (temp, mut rig) = ui_rig();
        edited(&mut rig);
        let before = untouched(&rig.app, &rig.mock);
        click_save(&mut rig);
        type_text(&mut rig, "Vocal");
        let plot = Point::new(REFERENCE_SIZE.width / 2.0, REFERENCE_SIZE.height / 2.0);
        assert_eq!(click(&mut rig, plot), [Captured; 2]);
        assert_eq!(rig.app.save_field(), None);
        assert_eq!(
            untouched(&rig.app, &rig.mock),
            before,
            "no band, nothing marked"
        );
        assert_eq!(files(&temp), [BUILT_IN, HIGH, LOW]);
        assert_eq!(rig.mock.calls(), []);
    }

    /// P-24: a click away on the bar's other items cancels the field and the item does not act
    /// on that press: ‹ and › load nothing, A/B switches nothing, `Save` saves nothing. The
    /// field's layer lies above the bars and takes the press and its release, so the bars see
    /// neither. The next click on A/B switches again.
    #[test]
    fn p24_a_click_away_on_a_bar_item_cancels_and_the_item_does_not_act() {
        for content in [
            Content::Icon(Icon::Previous),
            Content::Icon(Icon::Next),
            Content::AB,
            SAVE,
        ] {
            let (temp, mut rig) = ui_rig();
            edited(&mut rig);
            let before = untouched(&rig.app, &rig.mock);
            let slot = rig.app.state.ab.active;
            click_save(&mut rig);
            assert!(rig.app.save_field().is_some(), "{content:?}: open");
            let got = click(&mut rig, item(content));
            assert_eq!(got, [Captured; 2], "{content:?}: both taken");
            assert_eq!(rig.app.save_field(), None, "{content:?}: cancelled");
            assert_eq!(untouched(&rig.app, &rig.mock), before, "{content:?}");
            assert_eq!(rig.app.state.ab.active, slot, "{content:?}: no switch");
            assert_eq!(files(&temp), [BUILT_IN, HIGH, LOW], "{content:?}");
            assert_eq!(rig.mock.calls(), [], "{content:?}");
            if content == Content::AB {
                click(&mut rig, item(content));
                assert_ne!(rig.app.state.ab.active, slot, "the next click switches");
            }
        }
    }

    /// P-24: Tab (and Shift+Tab) does nothing: the field stays open on its text, not selected
    /// again, and the key goes nowhere else.
    #[test]
    fn p24_tab_does_nothing() {
        let (_temp, mut rig) = ui_rig();
        click_save(&mut rig);
        type_text(&mut rig, "ab");
        let generation = rig.app.save_field().map(|f| f.session().generation());
        for modifiers in [keyboard::Modifiers::empty(), keyboard::Modifiers::SHIFT] {
            let tab = keyboard::Key::Named(key::Named::Tab);
            let event = Event::Keyboard(keyboard::Event::KeyPressed {
                key: tab.clone(),
                modified_key: tab,
                physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
                location: keyboard::Location::Standard,
                modifiers,
                text: None,
                repeat: false,
            });
            let (status, messages) = send_status(&mut rig, event);
            assert_eq!((status, messages), (Captured, vec![]), "{modifiers:?}");
        }
        assert_eq!(text(&rig.app).as_deref(), Some("ab"));
        let now = rig.app.save_field().map(|f| f.session().generation());
        assert_eq!(now, generation, "not selected again");
        assert_eq!(drawn(&mut rig).map(|s| s.mark), Some(Mark::Caret(2)));
    }

    /// P-24: with the field open every key goes to it: Ctrl+Z and the platform's command+Z
    /// (Cmd on macOS, Ctrl elsewhere) neither type nor undo (the field's chord rule and the
    /// shortcut gate, `keyboard_taken`), and a shortcut that reaches the app does nothing.
    #[test]
    fn p24_keys_go_to_the_field_and_shortcuts_do_nothing() {
        let (_temp, mut rig) = ui_rig();
        edited(&mut rig);
        let before = untouched(&rig.app, &rig.mock);
        click_save(&mut rig);
        type_text(&mut rig, "a");
        for modifiers in [keyboard::Modifiers::CTRL, keyboard::Modifiers::COMMAND] {
            let (status, messages) = send_status(&mut rig, char_key("z", modifiers));
            assert_eq!((status, messages), (Captured, vec![]), "{modifiers:?}");
            assert_eq!(text(&rig.app).as_deref(), Some("a"), "{modifiers:?}");
        }
        rig.app.update(Message::Key(crate::keys::KeyCommand::Undo));
        assert_eq!(text(&rig.app).as_deref(), Some("a"), "nothing typed");
        assert_eq!(untouched(&rig.app, &rig.mock), before, "nothing undone");
        assert!(rig.app.save_field().is_some(), "still open");
    }

    /// P-25: a name the save rule refuses (P-31) keeps the field open with the typed text wholly
    /// selected; nothing is written or marked. An empty field (`Flat` loaded) and `flat` too.
    #[test]
    fn p25_a_refused_name_keeps_the_field_open_selected() {
        for typed in ["a/b", "flat", ""] {
            let (temp, mut rig) = ui_rig();
            edited(&mut rig);
            let before = untouched(&rig.app, &rig.mock);
            click_save(&mut rig);
            type_text(&mut rig, typed);
            assert_eq!(named(&mut rig, key::Named::Enter), Captured);
            assert_eq!(text(&rig.app).as_deref(), Some(typed), "{typed:?}: open");
            assert_eq!(
                drawn(&mut rig),
                Some(selected(typed)),
                "{typed:?}: selected"
            );
            assert_eq!(untouched(&rig.app, &rig.mock), before, "{typed:?}");
            assert_eq!(files(&temp), [BUILT_IN, HIGH, LOW], "{typed:?}");
            assert!(rig.app.keyboard_taken());
        }
    }

    /// P-30 from the field: a failed write (a file stands where the folder is) keeps the field
    /// open with the typed text wholly selected; the mark, the dimmed name and the session's name
    /// stay; the error is reported once (not again on a second Enter).
    #[test]
    fn p30_a_failed_write_keeps_the_field_open_selected() {
        let (temp, mut rig) = ui_rig();
        rig.app.load_named(LOW);
        edited(&mut rig);
        let dir = temp.store.dir().to_owned();
        std::fs::remove_dir_all(&dir).expect("remove the folder");
        std::fs::write(&dir, b"").expect("a file in its place");
        let before = untouched(&rig.app, &rig.mock);
        rig.app.update(Message::OpenSaveField);
        // Typed over the selected `Low`: the caret at the end before the Enter.
        type_text(&mut rig, "Vocal");
        assert_eq!(drawn(&mut rig).map(|s| s.mark), Some(Mark::Caret(5)));
        assert_eq!(named(&mut rig, key::Named::Enter), Captured);
        rig.app.settle_saves();
        assert_eq!(drawn(&mut rig), Some(selected("Vocal")), "open, selected");
        assert_eq!(untouched(&rig.app, &rig.mock), before);
        assert_eq!(shown(&rig.app, &rig.mock), name(LOW, true, Some(LOW)));
        let reported = rig.app.save_error.clone();
        assert!(reported.is_some(), "reported");
        named(&mut rig, key::Named::Enter);
        rig.app.settle_saves();
        assert_eq!(rig.app.save_error, reported, "the same error: not again");
        assert!(rig.app.save_field().is_some());
        assert_eq!(rig.mock.calls(), []);
        std::fs::remove_file(&dir).expect("remove the file");
    }

    /// P-32 from the field: `low` typed while `Low.json` exists writes over that file under its
    /// spelling (no question, Q2; no second file) and marks and shows `Low`.
    #[test]
    fn p32_a_case_different_name_writes_over_the_file_under_its_spelling() {
        let (temp, mut rig) = ui_rig();
        edited(&mut rig);
        click_save(&mut rig);
        type_text(&mut rig, "low");
        named(&mut rig, key::Named::Enter);
        rig.app.settle_saves();
        assert_eq!(rig.app.save_field(), None);
        assert_eq!(files(&temp), [BUILT_IN, HIGH, LOW], "one file");
        assert_eq!(stored(&temp, LOW), Preset::of(&rig.app.state.snapshot));
        assert_eq!(shown(&rig.app, &rig.mock), name(LOW, false, Some(LOW)));
    }

    /// `close_for_command` closes the field (Undo / Redo, A/B, Copy, a load), nothing written;
    /// a ‹ › step through its message closes it too.
    #[test]
    fn close_for_command_closes_the_save_field() {
        let (temp, mock, mut app) = rig();
        app.update(Message::OpenSaveField);
        assert!(app.save_field().is_some());
        app.close_for_command();
        assert_eq!(app.save_field(), None);
        app.update(Message::OpenSaveField);
        app.update(Message::NextPreset);
        assert_eq!(app.save_field(), None, "a step");
        assert_eq!(files(&temp), [BUILT_IN, HIGH, LOW]);
        mock.assert_bracketed();
    }

    /// PR-4 review finding 2: opening the field closes every open press and gesture first, as
    /// `Save` does: during a knob turn its end is the only host call and the turn's next value
    /// writes nothing.
    #[test]
    fn opening_the_field_closes_a_knob_turn_first() {
        use crate::knob::KnobAction;
        use crate::panel::KnobId;
        let knob = |action| Message::Panel {
            knob: KnobId::Gain,
            action,
            size: window(),
        };
        let (_temp, mock, mut app) = rig();
        app.state.select_only(b0());
        app.update(knob(KnobAction::BeginEdit));
        app.update(knob(KnobAction::Set(0.8)));
        mock.clear_calls();
        app.update(Message::OpenSaveField);
        let calls = mock.calls();
        assert!(
            !calls.is_empty() && calls.iter().all(|c| matches!(c, Call::End(_))),
            "only the turn's end: {calls:?}"
        );
        mock.clear_calls();
        app.update(knob(KnobAction::Set(0.9)));
        assert_eq!(mock.calls(), [], "the turn's next value writes nothing");
        assert!(app.save_field().is_some());
    }

    /// The owner alone: Enter on an unchanged opening name saves it (P-26), on an unchanged
    /// empty one stays open selected again (P-25), on a padded name saves it trimmed; Escape's
    /// cancel, a focus loss and a late click-away close (P-24); Tab stays and types nothing.
    #[test]
    fn the_owner_maps_each_event() {
        use crate::widgets::entry_logic::{Direction, EntryEvent};
        let commit = |t: &str| save::Event::Field(EntryEvent::Commit(SaveField, t.to_owned()));
        let mut open = save::Open::new(Some(LOW));
        let saved = save::handle(&mut open, &commit(LOW));
        assert_eq!(saved, save::Then::Save(LOW.to_owned()));
        let mut open = save::Open::new(None);
        let generation = open.session().generation();
        assert_eq!(save::handle(&mut open, &commit("")), save::Then::Stay);
        assert_ne!(open.session().generation(), generation, "selected again");
        let padded = save::handle(&mut open, &commit("  Vocal "));
        assert_eq!(padded, save::Then::Save("Vocal".to_owned()), "trimmed");
        let closing = [
            save::Event::Field(EntryEvent::Cancel(SaveField)),
            save::Event::Field(EntryEvent::FocusLost(SaveField, "Vocal".to_owned())),
            save::Event::Away,
        ];
        for event in closing {
            let mut open = save::Open::new(Some(LOW));
            assert_eq!(
                save::handle(&mut open, &event),
                save::Then::Close,
                "{event:?}"
            );
        }
        let tab = EntryEvent::Step(SaveField, Direction::Forward, "x".to_owned());
        let mut open = save::Open::new(Some(LOW));
        assert_eq!(
            save::handle(&mut open, &save::Event::Field(tab)),
            save::Then::Stay
        );
        assert_eq!(open.session().text(), LOW, "Tab types nothing");
    }

    /// PR-4 review finding 1: `Save` sets the backend's (the session's) name to the name the
    /// store wrote under: label and session name `low`, file `Low.json` → `Low` in both.
    #[test]
    fn save_sets_the_sessions_name_to_the_files_spelling() {
        let (_temp, mock, mut app) = loaded_and_edited();
        app.preset_label = Arc::from("low");
        mock.set_preset_name(Some("low"));
        app.update(Message::SavePreset);
        app.settle_saves();
        assert_eq!(mock.preset_name().as_deref(), Some(LOW));
        assert_eq!(app.preset_label(), LOW);
    }

    /// `Save` is drawn open (`bar_item_open_fill`) while the save field is open, and at
    /// rest (`bar_chip`) again once it closes (the pointer away from the bar, so no item lights).
    #[test]
    fn save_is_drawn_open_while_the_field_is_open() {
        use crate::smoke_tests::W;
        let (_temp, mut rig) = ui_rig();
        let save = ITEMS.iter().find(|i| i.content == SAVE).expect("Save");
        let block = save.block_rect(REFERENCE_SIZE);
        // Inside the block's straight left part: clear of its text and its rounded corners.
        let (x, y) = ((block.x + 3.0) as u32, block.center_y() as u32);
        let at = |rig: &mut Rig| {
            let frame = rig.frame();
            let i = ((y * W + x) * 4) as usize;
            [frame[i], frame[i + 1], frame[i + 2]]
        };
        let rgb = |c: iced::Color| {
            let [r, g, b, _] = c.into_rgba8();
            [r, g, b]
        };
        let near =
            |got: [u8; 3], want: [u8; 3]| got.iter().zip(want).all(|(&g, w)| g.abs_diff(w) <= 1);
        click_save(&mut rig);
        let plot = Point::new(REFERENCE_SIZE.width / 2.0, REFERENCE_SIZE.height / 2.0);
        rig.move_to(plot.x, plot.y);
        let open = at(&mut rig);
        let p = crate::theme::palette();
        assert!(near(open, rgb(p.bar_item_open_fill)), "open: {open:?}");
        named(&mut rig, key::Named::Escape);
        let rest = at(&mut rig);
        assert!(near(rest, rgb(p.bar_chip)), "at rest: {rest:?}");
        assert_ne!(rgb(p.bar_chip), rgb(p.bar_item_open_fill));
    }

    /// PR-4 review finding 4: a press on `Save` released over a neighbour (› or A/B) does
    /// nothing, nor does a press on a neighbour released over `Save`.
    #[test]
    fn a_press_moved_between_save_and_a_neighbour_does_nothing() {
        let next = Content::Icon(Icon::Next);
        let pairs = [
            (SAVE, next),
            (SAVE, Content::AB),
            (next, SAVE),
            (Content::AB, SAVE),
        ];
        for (from, to) in pairs {
            let (temp, mut rig) = ui_rig();
            rig.app.load_named(LOW);
            edited(&mut rig);
            let on_disk = stored(&temp, LOW);
            let before = untouched(&rig.app, &rig.mock);
            let (a, b) = (item(from), item(to));
            rig.move_to(a.x, a.y);
            rig.press();
            rig.move_to(b.x, b.y);
            rig.release();
            let what = format!("{from:?} → {to:?}");
            assert_eq!(untouched(&rig.app, &rig.mock), before, "{what}");
            assert_eq!(stored(&temp, LOW), on_disk, "{what}: nothing saved");
            assert_eq!(rig.app.save_field(), None, "{what}: no field");
            assert_eq!(rig.mock.calls(), [], "{what}");
        }
    }
}

// The preset list (`Message::OpenPresets`, `menus::presets`, `SauceApp::take_preset_choice`):
// P-1 – P-17, P-20, P-22 — through iced's `UserInterface` on the product layout where a press or
// a key is the point (`smoke_tests::Rig`), else through `SauceApp::update`.

mod list {
    use iced::{Point, Rectangle, mouse};

    use super::*;
    use crate::bar::layout::{Content, HELP, ITEMS};
    use crate::menus::context::{self, Command, Laid, Row, Target, place_in_app};
    use crate::menus::presets;
    use crate::regions::Regions;
    use crate::scenes::REFERENCE_SIZE;
    use crate::smoke_tests::{Rig, key_press};

    /// The product rig ([`Rig`], 1187 × 712) on a backend at [`start`] and the store `temp`,
    /// `Flat` loaded, the call log cleared.
    fn ui_rig_on(temp: &TempStore) -> Rig {
        let mut rig = Rig::with_regions(start(), &Regions::PRODUCT);
        let backend: Arc<dyn ParamBackend> = Arc::new(rig.mock.clone());
        let app = SauceApp::with_regions(backend, &Regions::PRODUCT);
        rig.app = app.with_presets(temp.store.clone());
        rig.app.update(Message::Resized(REFERENCE_SIZE));
        rig.mock.clear_calls();
        rig
    }

    /// [`ui_rig_on`] a [`stocked`] store (`High`, `Low`).
    fn ui_rig() -> (TempStore, Rig) {
        let temp = stocked();
        let rig = ui_rig_on(&temp);
        (temp, rig)
    }

    /// The centre of the preset name's block at the rig's window (`bar::layout::ITEMS`).
    fn name_at() -> Point {
        let item = ITEMS.iter().find(|i| i.content == Content::PresetName);
        item.expect("the name").block_rect(REFERENCE_SIZE).center()
    }

    /// Whether the preset list is open.
    fn is_open(app: &SauceApp) -> bool {
        app.context_menu()
            .current()
            .is_some_and(|o| o.target == Target::Presets)
    }

    /// The open list's rows as the app's view builds them.
    fn rows_of(app: &SauceApp) -> Vec<Row> {
        app.listed().rows()
    }

    /// The open list laid out as its layer lays it out at `window`, its tag where the app's
    /// view puts it.
    fn laid_in(app: &SauceApp, window: iced::Size) -> Laid {
        let tagged = Some(app.listed().tagged_row());
        Laid::presets(&rows_of(app), &Regions::PRODUCT, window, tagged)
    }

    /// The open list laid out as its layer lays it out at the rig's window.
    fn laid(app: &SauceApp) -> Laid {
        laid_in(app, REFERENCE_SIZE)
    }

    /// The row of the open list labelled `label`.
    fn row_index(app: &SauceApp, label: &str) -> usize {
        let rows = rows_of(app);
        let at = rows.iter().position(|r| r.label() == Some(label));
        at.unwrap_or_else(|| panic!("no row {label}: {rows:?}"))
    }

    /// The rect of the open list's row `label`, where the layer places it.
    fn row_rect(app: &SauceApp, label: &str) -> Rectangle {
        let laid = laid(app);
        let place = place_in_app(app, &laid, None, REFERENCE_SIZE);
        let row = row_index(app, label);
        place.row_rect(&laid, row).expect("the row is in a column")
    }

    fn at(rig: &mut Rig, p: Point) {
        rig.move_to(p.x, p.y);
    }

    /// A left click at `p`.
    fn click(rig: &mut Rig, p: Point) {
        at(rig, p);
        rig.press();
        rig.release();
    }

    /// The list opened by a left click on the name (open from the press).
    fn open_list(rig: &mut Rig) {
        at(rig, name_at());
        rig.press();
        assert!(is_open(&rig.app), "open on the press");
        rig.release();
        assert!(is_open(&rig.app), "its release chooses nothing");
    }

    /// The pointer to the centre of the open list's row `label`.
    fn to_row(rig: &mut Rig, label: &str) {
        let r = row_rect(&rig.app, label);
        at(rig, r.center());
    }

    /// A left click on the open list's row `label`.
    fn click_row(rig: &mut Rig, label: &str) {
        let r = row_rect(&rig.app, label);
        click(rig, r.center());
    }

    /// The list opened and the row `label` clicked.
    fn pick_by_click(rig: &mut Rig, label: &str) {
        open_list(rig);
        click_row(rig, label);
    }

    /// Through `update`: the list opened and the row `label` chosen.
    fn pick(app: &mut SauceApp, label: &str) {
        app.update(Message::OpenPresets);
        let open = app.context_menu().current().expect("open");
        let command = rows_of(app)[row_index(app, label)].command();
        let command = command.expect("a row that can be chosen");
        let choose = context::Event::Choose(open.serial, command);
        app.update(Message::ContextMenu(choose));
    }

    /// P-1, P-10, P-11: a left press on the name opens the list on the press, the name drawn
    /// open; that press released on a row chooses nothing; a right press on the name opens
    /// nothing. Opening writes, records and calls nothing.
    #[test]
    fn p1_p11_the_name_opens_the_list_on_the_press_and_a_right_press_does_nothing() {
        let (_temp, mut rig) = ui_rig();
        at(&mut rig, name_at());
        rig.send(mouse::Event::ButtonPressed(mouse::Button::Right));
        rig.send(mouse::Event::ButtonReleased(mouse::Button::Right));
        assert!(rig.app.context_menu().current().is_none(), "right: inert");
        rig.press();
        assert!(is_open(&rig.app), "open on the press");
        assert!(rig.app.bar_look().presets_open, "the name drawn open");
        to_row(&mut rig, HIGH);
        rig.release();
        assert!(is_open(&rig.app), "the opening release chooses nothing");
        assert_eq!(rig.app.preset_label(), BUILT_IN);
        assert_eq!(rig.mock.calls(), []);
        assert_eq!(rig.app.state.undo.past.len(), 0);
        key_press(&mut rig, iced::keyboard::key::Named::Escape);
        assert!(!is_open(&rig.app), "Escape closes it");
        assert!(!rig.app.bar_look().presets_open);
    }

    /// P-3: the saved presets by name without regard to case, then by bytes; `Flat` first and
    /// the two actions last. Two spellings of one name are two files only on a case-sensitive
    /// file system; on a case-blind one (APFS's default, NTFS) the second write keeps the first
    /// file and its spelling, so the list has the one row (P-32: one preset).
    #[test]
    fn p3_the_order_is_case_blind_then_by_bytes() {
        let temp = TempStore::new("list-order");
        // Written as files: a save would take `Alpha` as `alpha`'s spelling (P-32).
        let text = crate::preset::file::write(&Preset::of(&start()));
        temp.put("alpha.json", &text);
        let case_blind = temp.store.dir().join("Alpha.json").exists();
        for n in ["beta", "Alpha", "Gamma"] {
            temp.put(&format!("{n}.json"), &text);
        }
        let backend = Arc::new(MockBackend::new(start()));
        let mut app = SauceApp::new(backend).with_presets(temp.store.clone());
        app.update(Message::OpenPresets);
        let labels: Vec<_> = (rows_of(&app).iter())
            .map(|r| r.label().map(str::to_owned))
            .collect();
        let s = |l: &str| Some(l.to_owned());
        let names: &[Option<String>] = if case_blind {
            &[s("alpha"), s("beta"), s("Gamma")]
        } else {
            &[s("Alpha"), s("alpha"), s("beta"), s("Gamma")]
        };
        let mut want = vec![s("Flat"), None];
        want.extend_from_slice(names);
        // `Rename` and `Delete` after the three actions (E-1: each shown once its act exists).
        want.extend([
            None,
            s("Save"),
            s("Save as"),
            s("Set as default"),
            s("Rename"),
            s("Delete"),
        ]);
        assert_eq!(labels, want, "case-blind file system: {case_blind}");
    }

    /// P-4: a name wider than its row's room (134 px at 180) shows its longest fitting start
    /// and `…`; the pick still loads the whole name.
    #[test]
    fn p4_a_long_name_is_cut_and_still_picked_whole() {
        let temp = stocked();
        let long = "Wide ".repeat(12);
        let long = long.trim_end();
        let p = Preset::of(&with_bell(300.0, 4.0));
        temp.store.save(long, &p).expect("save");
        let mut rig = ui_rig_on(&temp);
        open_list(&mut rig);
        let laid = laid(&rig.app);
        let row = row_index(&rig.app, long);
        let shown = laid.items[row].label().expect("a label").to_owned();
        assert!(
            shown.ends_with('\u{2026}') && shown.len() < long.len(),
            "{shown}"
        );
        let t = Regions::PRODUCT.text;
        let width = crate::widgets::menu::label_width_in(&shown, t.menu_face, t.menu_px);
        assert!(width <= 134.0, "{width}");
        click_row(&mut rig, long);
        assert_eq!(rig.app.preset_label(), long);
    }

    /// P-5, the list's column rule with five action rows (E-2): past 25 saved presets at
    /// 1187 × 712 further columns of 32 open right of the first, 2 px apart, from y 23; a row
    /// there is picked as any other. At 920 × 384 the first column holds 9, a further column 16,
    /// at x 362, then 502.
    #[test]
    fn p5_further_columns_at_712_and_384() {
        let temp = TempStore::new("list-columns");
        for i in 0..61 {
            let p = Preset::of(&with_bell(100.0 + f64::from(i), 1.0));
            temp.store.save(&format!("p{i:02}"), &p).expect("save");
        }
        let mut rig = ui_rig_on(&temp);
        open_list(&mut rig);
        let laid = laid(&rig.app);
        let size = iced::Size::new;
        assert_eq!(
            laid.size(),
            size(180.0, 679.0),
            "25 in the first (E-2): y 23 … 702"
        );
        let column = |x, height| Rectangle::new(Point::new(x, 23.0), size(180.0, height));
        assert_eq!(
            laid.further_columns(),
            [column(576.0, 684.0), column(758.0, 96.0)]
        );
        let y = |label| row_rect(&rig.app, label).y;
        assert_eq!(y("p24"), 37.0 + 21.0 * 25.0, "the first column's last");
        assert_eq!(y("Save"), 66.0 + 21.0 * 25.0);
        assert_eq!(y("Set as default"), 108.0 + 21.0 * 25.0);
        assert_eq!(y("Rename"), 129.0 + 21.0 * 25.0);
        assert_eq!(y("Delete"), 150.0 + 21.0 * 25.0);
        let p25 = Rectangle::new(Point::new(582.0, 29.0), size(168.0, 21.0));
        assert_eq!(row_rect(&rig.app, "p25"), p25);
        click_row(&mut rig, "p60");
        assert_eq!(rig.app.preset_label(), "p60", "a further column's row");
        assert!(!is_open(&rig.app));
        // At 920 × 384: 9 + 16 + 4 presets.
        let entries: Vec<_> = (0..29)
            .map(|i| crate::preset::store::Entry {
                name: format!("p{i:02}"),
                unreadable: None,
            })
            .collect();
        let rows = presets::rows(&entries, BUILT_IN, false);
        let small = Laid::presets(&rows, &Regions::PRODUCT, size(920.0, 384.0), Some(0));
        assert_eq!(small.size(), size(138.0, 343.0), "y 23 … 366");
        let column = |x, height| Rectangle::new(Point::new(x, 23.0), size(138.0, height));
        assert_eq!(
            small.further_columns(),
            [column(362.0, 348.0), column(502.0, 96.0)]
        );
    }

    /// One shell iteration for `event` with the interface built at `window`: [`Rig::send`]'s
    /// loop (which builds at the reference window) at another window size.
    fn send_in(rig: &mut Rig, window: iced::Size, event: mouse::Event) {
        use iced::advanced::clipboard;
        use iced_test::runtime::UserInterface;
        if let mouse::Event::CursorMoved { position } = event {
            rig.cursor = mouse::Cursor::Available(position);
        }
        let cache = std::mem::take(&mut rig.cache);
        let mut ui = UserInterface::build(rig.app.view(), window, cache, &mut rig.renderer);
        let mut messages = Vec::new();
        let events = [iced::Event::Mouse(event)];
        let r = &mut rig.renderer;
        let _ = ui.update(&events, rig.cursor, r, &mut clipboard::Null, &mut messages);
        rig.cache = ui.into_cache();
        for message in messages {
            rig.app.update(message);
        }
    }

    /// A left click at `p` in a `window` window ([`send_in`]).
    fn click_in(rig: &mut Rig, window: iced::Size, p: Point) {
        let left = mouse::Button::Left;
        send_in(rig, window, mouse::Event::CursorMoved { position: p });
        send_in(rig, window, mouse::Event::ButtonPressed(left));
        send_in(rig, window, mouse::Event::ButtonReleased(left));
    }

    /// The review's blocker on P-5: at the largest window (`window_size::SIZES[3]`,
    /// 1968 × 1002) a list of 300 presets places row 300 (`p298`: `Flat`, a separator, then
    /// `p000` …) in a further column; a click on it loads it, and the list is closed for the app
    /// and for its layer — the keyboard is free, the name drawn closed, and the next opening
    /// picks row 301 the same way. (With 256 rows per box row 300 read as a submenu row.)
    #[test]
    fn p5_a_row_past_255_is_picked_at_the_largest_window() {
        let temp = TempStore::new("list-wide");
        for i in 0..300 {
            let p = Preset::of(&with_bell(100.0 + f64::from(i), 1.0));
            temp.store.save(&format!("p{i:03}"), &p).expect("save");
        }
        let window = iced::Size::new(1968.0, 1002.0);
        let largest = crate::menus::window_size::SIZES[3];
        assert_eq!((largest.width, largest.height), (1968.0, 1002.0));
        let mut rig = ui_rig_on(&temp);
        rig.app.update(Message::Resized(window));
        let name = ITEMS.iter().find(|i| i.content == Content::PresetName);
        let name = name.expect("the name").block_rect(window).center();
        for (label, row) in [("p298", 300), ("p299", 301)] {
            rig.mock.clear_calls();
            click_in(&mut rig, window, name);
            assert!(is_open(&rig.app), "opened by the name");
            assert_eq!(row_index(&rig.app, label), row);
            let laid = laid_in(&rig.app, window);
            let place = place_in_app(&rig.app, &laid, None, window);
            let r = place.row_rect(&laid, row).expect("the row is in a column");
            assert!(
                laid.further_columns()
                    .iter()
                    .any(|c| c.contains(r.center())),
                "{label}: a further column's row"
            );
            click_in(&mut rig, window, r.center());
            assert_eq!(rig.app.preset_label(), label, "picked");
            assert!(holds(&temp, &rig.app, label));
            rig.mock.assert_bracketed();
            assert!(!is_open(&rig.app), "the app closed the list");
            assert!(!rig.app.keyboard_taken());
            assert!(!rig.app.bar_look().presets_open);
        }
        assert_eq!(rig.app.state.undo.past.len(), 2);
    }

    /// Rule 7 on a further column: the first click of a double-click on `p60` (the second
    /// further column's top row, over the display) picks it and closes the list; the second
    /// press and release there reach nothing beneath — no band, no host call, no undo state.
    #[test]
    fn rule_7_the_second_press_on_a_further_column_row_reaches_nothing() {
        let temp = TempStore::new("list-rule7");
        for i in 0..61 {
            let p = Preset::of(&with_bell(100.0 + f64::from(i), 1.0));
            temp.store.save(&format!("p{i:02}"), &p).expect("save");
        }
        let mut rig = ui_rig_on(&temp);
        open_list(&mut rig);
        let p = row_rect(&rig.app, "p60").center();
        assert!(
            laid(&rig.app).further_columns()[1].contains(p),
            "the second further column"
        );
        let start = std::time::Instant::now();
        click(&mut rig, p);
        assert_eq!(rig.app.preset_label(), "p60");
        assert!(!is_open(&rig.app));
        let bands = rig.app.state.snapshot.bands;
        let undo = rig.app.state.undo.past.len();
        rig.mock.clear_calls();
        rig.press();
        rig.release();
        let took = start.elapsed().as_secs_f64() * 1000.0;
        assert!(took < crate::widgets::pairing::DOUBLE_CLICK_MS, "{took} ms");
        assert_eq!(rig.mock.calls(), [], "nothing reached the display");
        assert_eq!(rig.app.state.snapshot.bands, bands, "no band");
        assert_eq!(rig.app.state.undo.past.len(), undo);
        assert!(rig.app.context_menu().current().is_none());
    }

    /// P-6: the loaded preset's row carries the check, also while the name is dimmed; no other
    /// row does.
    #[test]
    fn p6_the_loaded_preset_is_checked_also_when_dimmed() {
        let (_temp, _mock, mut app) = rig();
        app.load_named(LOW);
        app.update(notch(0));
        assert!(app.state.undo.differs_from_preset(), "dimmed");
        app.update(Message::OpenPresets);
        let checked: Vec<_> = (rows_of(&app).iter())
            .filter(|r| matches!(r, Row::Action { checked: true, .. }))
            .map(|r| r.label().map(str::to_owned))
            .collect();
        assert_eq!(checked, [Some(LOW.to_owned())]);
    }

    /// P-7: the listing is read at each opening: a file saved on disk between two openings is
    /// listed at the second, never at the first.
    #[test]
    fn p7_a_file_added_between_openings_appears() {
        let (temp, _mock, mut app) = rig();
        app.update(Message::OpenPresets);
        assert_eq!(app.preset_list().len(), 2);
        temp.store
            .save("Middle", &Preset::of(&start()))
            .expect("save");
        assert_eq!(app.preset_list().len(), 2, "not read again while open");
        app.update(Message::OpenPresets);
        let names: Vec<_> = app.preset_list().iter().map(|e| e.name.clone()).collect();
        assert_eq!(names, [HIGH, LOW, "Middle"]);
    }

    /// P-8, P-34, P-42: a file that does not read (broken text, a newer format, over 64 KiB) is
    /// listed greyed in its place; a click on it chooses nothing and the list stays open.
    #[test]
    fn p8_greyed_rows_are_listed_and_cannot_be_picked() {
        let temp = stocked();
        temp.put("Broken.json", "{");
        temp.put("Future.json", "{\"format\": 2}");
        temp.put("Huge.json", &" ".repeat(64 * 1024 + 1));
        let mut rig = ui_rig_on(&temp);
        open_list(&mut rig);
        let greyed: Vec<_> = (rows_of(&rig.app).iter())
            .filter(|r| matches!(r, Row::Action { enabled: false, .. }))
            .map(|r| r.label().map(str::to_owned))
            .collect();
        let s = |l: &str| Some(l.to_owned());
        // And `Rename` and `Delete`: greyed with `Flat` loaded (E-2).
        let edits = [s("Rename"), s("Delete")];
        assert_eq!(
            greyed,
            [
                s("Broken"),
                s("Future"),
                s("Huge"),
                edits[0].clone(),
                edits[1].clone()
            ]
        );
        assert_eq!(row_index(&rig.app, "Broken"), 2, "in its place");
        click_row(&mut rig, "Future");
        assert!(is_open(&rig.app), "nothing chosen");
        assert_eq!(rig.app.preset_label(), BUILT_IN);
        assert_eq!(rig.mock.calls(), []);
    }

    /// P-9: a press on the name while the list is open closes it and opens it again (a new
    /// opening, net open); a press outside closes it and goes on (on `?` the Help menu opens in
    /// that press).
    #[test]
    fn p9_close_rules_and_the_name_press_reopens() {
        let (_temp, mut rig) = ui_rig();
        open_list(&mut rig);
        let first = rig.app.context_menu().current().map(|o| o.serial);
        open_list(&mut rig);
        let second = rig.app.context_menu().current().map(|o| o.serial);
        assert_ne!(first, second, "closed and opened again");
        let help = ITEMS.iter().find(|i| i.content == HELP).expect("?");
        click(&mut rig, help.block_rect(REFERENCE_SIZE).center());
        let open = rig.app.context_menu().current().map(|o| o.target);
        assert!(matches!(open, Some(Target::Help(_))), "{open:?}");
        assert!(!rig.app.bar_look().presets_open);
        assert_eq!(rig.mock.calls(), []);
    }

    /// P-10: a row acts on a press and its release on that same row; a press on one row
    /// released on another chooses nothing.
    #[test]
    fn p10_press_and_release_on_the_same_row_only() {
        let (_temp, mut rig) = ui_rig();
        open_list(&mut rig);
        to_row(&mut rig, HIGH);
        rig.press();
        to_row(&mut rig, LOW);
        rig.release();
        assert!(is_open(&rig.app), "nothing chosen");
        assert_eq!(rig.mock.calls(), []);
        click_row(&mut rig, LOW);
        assert_eq!(rig.app.preset_label(), LOW);
    }

    /// P-12: a pick is a load: the list closes, one bracketed host gesture over the changed
    /// parameters, one undo state carrying the name; nothing selected or hovered.
    #[test]
    fn p12_a_pick_is_one_undo_state_and_one_bracketed_gesture() {
        let (temp, mut rig) = ui_rig();
        rig.app.state.select_only(b0());
        pick_by_click(&mut rig, HIGH);
        assert!(!is_open(&rig.app));
        assert!(holds(&temp, &rig.app, HIGH));
        assert_eq!(rig.app.state.undo.past.len(), 1);
        assert!(rig.app.state.undo.past[0].is_load());
        assert_eq!(shown(&rig.app, &rig.mock), name(HIGH, false, Some(HIGH)));
        assert!(!rig.mock.calls().is_empty());
        rig.mock.assert_bracketed();
        assert!(rig.app.state.selection.is_empty() && rig.app.state.hover.is_none());
        // `Flat` (`Command::Preset(0)`, the one row not read from the listing): the same load
        // as ‹ › reaching it (`load_named`), the session given the name.
        rig.mock.clear_calls();
        pick_by_click(&mut rig, BUILT_IN);
        assert!(!is_open(&rig.app));
        assert!(
            Preset::default().is_in(&rig.app.state.snapshot),
            "Flat's state"
        );
        assert_eq!(rig.app.state.undo.past.len(), 2);
        assert!(rig.app.state.undo.past[1].is_load());
        assert_eq!(
            shown(&rig.app, &rig.mock),
            name(BUILT_IN, false, Some(BUILT_IN))
        );
        assert!(!rig.mock.calls().is_empty());
        rig.mock.assert_bracketed();
    }

    /// P-13: picking the preset that already is the state, during an open gesture: the gesture
    /// ends first, then the name only — nothing recorded, nothing else sent.
    #[test]
    fn p13_the_same_state_pick_closes_the_gesture_and_records_nothing() {
        use crate::bar::OutputEvent;
        let gain = ParamId::Output(OutputParam::Gain);
        let (temp, mock, mut app) = rig();
        app.load_named(LOW);
        app.update(Message::Output(OutputEvent::DragStart(3.0)));
        app.update(Message::Output(OutputEvent::DragTo(0.0)));
        let from = mock.calls().len();
        pick(&mut app, LOW);
        assert_eq!(
            mock.calls()[from..],
            [Call::End(gain)],
            "the drag ended only"
        );
        assert_eq!(app.state.undo.past.len(), 1, "no state recorded");
        assert!(holds(&temp, &app, LOW));
        assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)));
        assert!(!is_open(&app));
        mock.assert_bracketed();
    }

    /// P-14: picking the loaded preset while dimmed reloads it, one undo state; Undo brings the
    /// changes back (dimmed), Redo the preset again.
    #[test]
    fn p14_a_dimmed_reload_is_one_state_and_undo_brings_the_changes_back() {
        let (temp, mock, mut app) = rig();
        app.load_named(LOW);
        app.update(notch(0));
        let edited = app.state.snapshot.clone();
        let states = app.state.undo.past.len();
        mock.clear_calls();
        pick(&mut app, LOW);
        assert!(holds(&temp, &app, LOW));
        assert_eq!(app.state.undo.past.len(), states + 1);
        assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)));
        mock.assert_bracketed();
        app.update(Message::Undo);
        assert_eq!(app.state.snapshot, edited, "the changes back");
        assert_eq!(shown(&app, &mock), name(LOW, true, Some(LOW)));
        app.update(Message::Redo);
        assert!(holds(&temp, &app, LOW));
        assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)));
    }

    /// P-15: a pick writes the live slot only: the other slot and the letter stay; one history
    /// entry, so Copy lights.
    #[test]
    fn p15_the_other_slot_is_untouched() {
        let (temp, _mock, mut app) = rig();
        app.update(Message::SwitchSlot);
        let (letter, other) = (app.state.ab.active, app.state.ab.other.clone());
        pick(&mut app, HIGH);
        assert!(holds(&temp, &app, HIGH));
        assert_eq!(app.state.ab.active, letter);
        assert_eq!(app.state.ab.other, other);
        assert!(app.state.copy_lit(), "a history entry: Copy lights");
    }

    /// P-16: while the host is behind a pick does nothing; the list closes.
    #[test]
    fn p16_a_pick_while_the_host_is_behind_does_nothing_and_closes() {
        let (_temp, mock, mut app) = rig();
        mock.set_writes_pending(true);
        pick(&mut app, HIGH);
        assert!(!is_open(&app));
        assert_eq!(mock.calls(), []);
        assert_eq!(app.state.undo.past.len(), 0);
        assert_eq!(app.state.snapshot, start());
        assert_eq!(shown(&app, &mock), name(BUILT_IN, false, None));
    }

    /// P-17: a file gone since the list opened: nothing changes, the list closes, the error is
    /// kept (stderr once).
    #[test]
    fn p17_a_file_gone_since_the_opening_changes_nothing() {
        let (temp, mock, mut app) = rig();
        app.update(Message::OpenPresets);
        let open = app.context_menu().current().expect("open");
        let command = rows_of(&app)[row_index(&app, HIGH)].command().expect("row");
        temp.store.delete(HIGH).expect("delete");
        let choose = context::Event::Choose(open.serial, command);
        app.update(Message::ContextMenu(choose));
        assert!(!is_open(&app));
        assert_eq!(mock.calls(), []);
        assert_eq!(app.state.undo.past.len(), 0);
        assert_eq!(app.state.snapshot, start());
        assert_eq!(app.preset_error, Some(crate::preset::PresetError::NotFound));
        assert_eq!(shown(&app, &mock), name(BUILT_IN, false, None));
    }

    /// P-20: the list's `Save` is the bar's: never greyed; with `Flat` loaded it opens the save
    /// field; else it writes over the loaded preset, no undo state, no host call.
    #[test]
    fn p20_the_save_row_is_the_bar_button() {
        let (temp, mock, mut app) = rig();
        app.update(Message::OpenPresets);
        let save = &rows_of(&app)[row_index(&app, presets::SAVE)];
        assert_eq!(save.command(), Some(Command::SavePreset), "never greyed");
        pick(&mut app, presets::SAVE);
        assert!(app.save_field().is_some(), "Flat: the save field");
        assert!(!is_open(&app));
        app.load_named(LOW);
        assert!(app.save_field().is_none(), "the load closed it");
        app.update(notch(0));
        let states = app.state.undo.past.len();
        mock.clear_calls();
        pick(&mut app, presets::SAVE);
        app.settle_saves();
        assert!(holds(&temp, &app, LOW), "the file holds the edit");
        assert_eq!(app.state.undo.past.len(), states, "no undo state");
        assert_eq!(mock.calls(), []);
        assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)));
    }

    /// P-22: `Save as` opens the save field on the loaded name, whatever is loaded.
    #[test]
    fn p22_the_save_as_row_opens_the_field_on_the_loaded_name() {
        let (_temp, mock, mut app) = rig();
        app.load_named(LOW);
        mock.clear_calls();
        pick(&mut app, presets::SAVE_AS);
        assert!(!is_open(&app));
        let text = app.save_field().map(|f| f.session().text().to_owned());
        assert_eq!(text.as_deref(), Some(LOW));
        assert_eq!(mock.calls(), []);
    }

    /// The default marker's file (beside the store's folder).
    fn marker(temp: &TempStore) -> std::path::PathBuf {
        let dir = temp.store.dir();
        dir.with_file_name(crate::preset::store::DEFAULT_MARKER)
    }

    /// The marker's text; `None` with no marker.
    fn marker_text(temp: &TempStore) -> Option<String> {
        std::fs::read_to_string(marker(temp)).ok()
    }

    /// `Set as default` chosen from the list: the list closes; no undo state, no host call.
    fn pick_set_default(app: &mut SauceApp, mock: &MockBackend) {
        let states = (app.state.undo.past.len(), app.state.undo.future.len());
        mock.clear_calls();
        pick(app, presets::SET_DEFAULT);
        assert!(!is_open(app), "the list closes");
        let after = (app.state.undo.past.len(), app.state.undo.future.len());
        assert_eq!(after, states, "no undo state");
        assert_eq!(mock.calls(), [], "no host call");
    }

    /// P-35: `Set as default` writes the marker naming the loaded preset; on the preset that
    /// already is the default it writes nothing (no toggle: a hand-written marker keeps its
    /// text); with `Flat` loaded it removes the marker, and with none there it writes nothing.
    #[test]
    fn p35_set_as_default_writes_removes_or_keeps_the_marker() {
        let (temp, mock, mut app) = rig();
        app.load_named(LOW);
        pick_set_default(&mut app, &mock);
        assert_eq!(marker_text(&temp).as_deref(), Some("Low\n"), "written");
        assert_eq!(temp.store.default_name().as_deref(), Some(LOW));
        std::fs::write(marker(&temp), "Low\nkept\n").expect("a hand-written marker");
        pick_set_default(&mut app, &mock);
        assert_eq!(
            marker_text(&temp).as_deref(),
            Some("Low\nkept\n"),
            "unchanged"
        );
        assert_eq!(app.set_default_preset(), Defaulted::Unchanged);
        app.load_named(HIGH);
        pick_set_default(&mut app, &mock);
        assert_eq!(
            marker_text(&temp).as_deref(),
            Some("High\n"),
            "another preset"
        );
        app.load_named(BUILT_IN);
        pick_set_default(&mut app, &mock);
        assert_eq!(marker_text(&temp), None, "Flat: removed");
        assert_eq!(temp.store.default_name(), None);
        assert_eq!(app.set_default_preset(), Defaulted::Cleared);
        assert_eq!(marker_text(&temp), None, "none to remove: nothing written");
        assert_eq!(shown(&app, &mock), name(BUILT_IN, false, Some(BUILT_IN)));
    }

    /// P-36 (Q1): while the name is dimmed `Set as default` is greyed: a click on it chooses
    /// nothing and the list stays open, nothing is written; after a save it is enabled and
    /// writes.
    #[test]
    fn p36_set_as_default_is_greyed_while_dimmed_and_enabled_after_a_save() {
        let (temp, mut rig) = ui_rig();
        rig.app.load_named(LOW);
        rig.app.update(notch(0));
        assert!(rig.app.state.undo.differs_from_preset(), "dimmed");
        open_list(&mut rig);
        let row = &rows_of(&rig.app)[row_index(&rig.app, presets::SET_DEFAULT)];
        assert!(matches!(row, Row::Action { enabled: false, .. }), "{row:?}");
        click_row(&mut rig, presets::SET_DEFAULT);
        assert!(is_open(&rig.app), "nothing chosen");
        assert_eq!(marker_text(&temp), None, "nothing written");
        assert_eq!(rig.app.set_default_preset(), Defaulted::Dimmed);
        assert_eq!(marker_text(&temp), None);
        rig.app.update(Message::SavePreset);
        rig.app.settle_saves();
        assert!(!rig.app.state.undo.differs_from_preset(), "saved");
        open_list(&mut rig);
        let row = &rows_of(&rig.app)[row_index(&rig.app, presets::SET_DEFAULT)];
        assert_eq!(row.command(), Some(Command::SetDefault), "enabled");
        click_row(&mut rig, presets::SET_DEFAULT);
        assert!(!is_open(&rig.app));
        assert_eq!(marker_text(&temp).as_deref(), Some("Low\n"));
    }

    /// `Set as default` on the open list is greyed: a click on it chooses nothing, the list stays
    /// open, nothing is written; the app's own check agrees ([`Defaulted::NoFile`]).
    fn assert_set_default_greyed_for_its_file(temp: &TempStore, rig: &mut Rig) {
        assert!(!rig.app.state.undo.differs_from_preset(), "not dimmed");
        open_list(rig);
        let row = &rows_of(&rig.app)[row_index(&rig.app, presets::SET_DEFAULT)];
        assert!(matches!(row, Row::Action { enabled: false, .. }), "{row:?}");
        click_row(rig, presets::SET_DEFAULT);
        assert!(is_open(&rig.app), "nothing chosen");
        assert_eq!(marker_text(temp), None, "nothing written");
        assert_eq!(rig.app.set_default_preset(), Defaulted::NoFile);
        assert_eq!(marker_text(temp), None);
    }

    /// P-35 (rev. 1): the loaded preset's file gone, the name not dimmed: `Set as default` is
    /// greyed (no file to point at). Gone after the list opened (the row still enabled): the
    /// click closes the list and writes nothing.
    #[test]
    fn p35_set_as_default_is_greyed_while_the_loaded_file_is_gone() {
        let (temp, mut rig) = ui_rig();
        rig.app.load_named(LOW);
        open_list(&mut rig);
        let row = &rows_of(&rig.app)[row_index(&rig.app, presets::SET_DEFAULT)];
        assert_eq!(row.command(), Some(Command::SetDefault), "listed: enabled");
        temp.store.delete(LOW).expect("delete");
        click_row(&mut rig, presets::SET_DEFAULT);
        assert!(!is_open(&rig.app), "chosen: the list closes");
        assert_eq!(
            marker_text(&temp),
            None,
            "gone since the opening: nothing written"
        );
        assert_set_default_greyed_for_its_file(&temp, &mut rig);
    }

    /// P-35 (rev. 1): the loaded preset's file greyed (it no longer reads), the name not dimmed:
    /// `Set as default` is greyed.
    #[test]
    fn p35_set_as_default_is_greyed_while_the_loaded_file_is_greyed() {
        let (temp, mut rig) = ui_rig();
        rig.app.load_named(LOW);
        temp.put("Low.json", "{");
        assert_set_default_greyed_for_its_file(&temp, &mut rig);
    }

    /// Review C9: a `Set as default` that cannot be written (a folder stands where the marker
    /// goes) changes nothing — the marker's place, the state, the history, the name — and goes to
    /// stderr once: not again while it repeats; again after one that wrote.
    #[test]
    fn c9_a_failed_set_as_default_changes_nothing_and_reports_once() {
        let (temp, mock, mut app) = rig();
        app.load_named(LOW);
        let m = marker(&temp);
        let block = || std::fs::create_dir_all(m.join("inside")).expect("a folder in its place");
        block();
        mock.clear_calls();
        let before = untouched(&app, &mock);
        assert_eq!(
            app.set_default_preset(),
            Defaulted::Failed { reported: true }
        );
        assert_eq!(untouched(&app, &mock), before, "nothing changes");
        assert!(m.join("inside").is_dir(), "the folder untouched");
        pick_set_default(&mut app, &mock);
        assert_eq!(
            app.set_default_preset(),
            Defaulted::Failed { reported: false },
            "once"
        );
        assert_eq!(untouched(&app, &mock), before, "through the list");
        std::fs::remove_dir_all(&m).expect("free the marker's place");
        assert_eq!(app.set_default_preset(), Defaulted::Set);
        assert_eq!(marker_text(&temp).as_deref(), Some("Low\n"));
        std::fs::remove_file(&m).expect("the marker");
        block();
        app.load_named(HIGH);
        assert_eq!(
            app.set_default_preset(),
            Defaulted::Failed { reported: true },
            "after a write"
        );
        std::fs::remove_dir_all(&m).expect("free the marker's place");
    }

    /// The label of the row the open list tags `Default`.
    fn tagged_label(app: &SauceApp) -> Option<String> {
        let rows = rows_of(app);
        rows[app.listed().tagged_row()].label().map(str::to_owned)
    }

    /// L-10 (`ds_v02_l10_default_tag`), P-37: the tag on exactly one row — the marker's preset
    /// while it is listed and reads (`Lead vocal air`); `Flat` with no marker, a marker naming a
    /// greyed file or a removed one; read at each opening. The tagged row's text is cut at
    /// w − 89 (91 at 180: `Lead vocal air and breath` → `Lead vocal ai…`, board `g2-tag-cut`);
    /// untagged the same name keeps w − 46 (134), and `Lead vocal air` shows whole either way.
    #[test]
    fn ds_v02_l10_default_tag() {
        let temp = stocked();
        let air = "Lead vocal air";
        let breath = "Lead vocal air and breath";
        temp.store.save(air, &Preset::of(&start())).expect("save");
        temp.store
            .save(breath, &Preset::of(&start()))
            .expect("save");
        temp.put("Broken.json", "{");
        let mock = Arc::new(MockBackend::new(start()));
        let backend: Arc<dyn ParamBackend> = mock.clone();
        let mut app = SauceApp::new(backend).with_presets(temp.store.clone());
        let open = |app: &mut SauceApp| {
            app.update(Message::OpenPresets);
            tagged_label(app)
        };
        assert_eq!(open(&mut app).as_deref(), Some(BUILT_IN), "no marker");
        let shown = |app: &SauceApp, label: &str| {
            let laid = laid(app);
            let shown = laid.items[row_index(app, label)].label().map(str::to_owned);
            shown.expect("a label")
        };
        let t = Regions::PRODUCT.text;
        let width = |s: &str| crate::widgets::menu::label_width_in(s, t.menu_face, t.menu_px);
        assert_eq!(shown(&app, air), air, "untagged: whole");
        let untagged = shown(&app, breath);
        assert!(untagged.ends_with('\u{2026}'), "cut at 134: {untagged}");
        assert!(
            width(&untagged) <= 134.0 && width(&untagged) > 91.0,
            "{untagged}"
        );
        temp.store.set_default(Some(air)).expect("set");
        assert_eq!(open(&mut app).as_deref(), Some(air), "the marker's preset");
        assert_eq!(shown(&app, air), air, "tagged, still whole");
        temp.store.set_default(Some(breath)).expect("set");
        assert_eq!(open(&mut app).as_deref(), Some(breath));
        assert_eq!(shown(&app, breath), "Lead vocal ai\u{2026}", "w − 89");
        assert_eq!(shown(&app, air), air);
        temp.store.set_default(Some("Broken")).expect("set");
        assert_eq!(open(&mut app).as_deref(), Some(BUILT_IN), "greyed: Flat");
        temp.store.set_default(Some(LOW)).expect("set");
        assert_eq!(open(&mut app).as_deref(), Some(LOW));
        std::fs::remove_file(temp.store.dir().join("Low.json")).expect("remove Low");
        assert_eq!(open(&mut app).as_deref(), Some(BUILT_IN), "removed: Flat");
        temp.store.set_default(Some(BUILT_IN)).expect("set");
        assert_eq!(
            open(&mut app).as_deref(),
            Some(BUILT_IN),
            "a marker naming Flat"
        );
    }

    /// P-8: ‹ › skip a greyed entry both ways (the listing read again at each click); a loaded
    /// preset whose file no longer reads steps from its place.
    #[test]
    fn p8_steps_skip_a_greyed_entry_both_ways() {
        let (temp, mock, mut app) = rig();
        temp.put("Icy.json", "{");
        app.load_named(HIGH);
        app.update(Message::NextPreset);
        assert_eq!(app.preset_label(), LOW, "› over Icy");
        app.update(Message::PreviousPreset);
        assert_eq!(app.preset_label(), HIGH, "‹ over Icy");
        app.load_named(LOW);
        temp.put("Low.json", "{");
        app.update(Message::PreviousPreset);
        assert_eq!(app.preset_label(), HIGH, "from Low's place, over Icy");
        app.update(Message::NextPreset);
        assert_eq!(app.preset_label(), BUILT_IN, "over Icy and Low, wrapping");
        assert_eq!(shown(&app, &mock), name(BUILT_IN, false, Some(BUILT_IN)));
    }
}

// Rename (the preset-edit design's E-3 – E-5, approach §2.2 / §2.4, review B3 / N4 / N5; issue #10
// part 3): the list's `Rename` opens the save field on the loaded name, its Enter renames the
// file through `SauceApp::rename_preset`.

mod rename {
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::bar::message::Failure;
    use crate::entry::save::{Event, Purpose, SaveField};
    use crate::menus::context::{self, Command};
    use crate::preset::store::NameRule;
    use crate::regions::Regions;
    use crate::widgets::entry_logic::EntryEvent;

    /// [`rig`] with `Low` loaded, the call log cleared.
    pub(super) fn low_loaded() -> (TempStore, Arc<MockBackend>, SauceApp) {
        let (temp, mock, mut app) = rig();
        app.load_named(LOW);
        mock.clear_calls();
        (temp, mock, app)
    }

    /// Through `update`: the list opened and its `Rename` row chosen (it must be enabled).
    fn choose_rename(app: &mut SauceApp) {
        app.update(Message::OpenPresets);
        let open = app.context_menu().current().expect("the list");
        let rows = app.listed().rows();
        let row = rows.iter().find(|r| r.label() == Some("Rename"));
        let command = row.and_then(context::Row::command);
        assert_eq!(command, Some(Command::RenamePreset), "enabled: {rows:?}");
        let choose = context::Event::Choose(open.serial, Command::RenamePreset);
        app.update(Message::ContextMenu(choose));
    }

    /// The open field's text typed as `text`.
    fn type_in(app: &mut SauceApp, text: &str) {
        app.update(Message::SaveField(Event::Input(text.to_owned())));
    }

    /// Enter in the open field.
    fn enter(app: &mut SauceApp) {
        let text = app.save_field().expect("open").session().text().to_owned();
        let commit = EntryEvent::Commit(SaveField, text);
        app.update(Message::SaveField(Event::Field(commit)));
    }

    /// `Rename` chosen, `text` typed, Enter.
    fn rename_to(app: &mut SauceApp, text: &str) {
        choose_rename(app);
        type_in(app, text);
        enter(app);
    }

    /// The presets folder's files with their modified times, by name.
    pub(super) fn folder(temp: &TempStore) -> Vec<(String, SystemTime)> {
        let mut files: Vec<_> = std::fs::read_dir(temp.store.dir())
            .expect("the folder")
            .map(|e| {
                let e = e.expect("an entry");
                let modified = e.metadata().and_then(|m| m.modified()).expect("mtime");
                (e.file_name().to_string_lossy().into_owned(), modified)
            })
            .collect();
        files.sort();
        files
    }

    /// The presets folder's file names, sorted.
    pub(super) fn names(temp: &TempStore) -> Vec<String> {
        folder(temp).into_iter().map(|(n, _)| n).collect()
    }

    /// The open field's text and failure message.
    fn field(app: &SauceApp) -> Option<(String, Option<Failure>)> {
        let f = app.save_field()?;
        Some((f.session().text().to_owned(), f.failure()))
    }

    /// Escape in the open field (the layer's cancel).
    fn escape(app: &mut SauceApp) {
        let cancel = EntryEvent::Cancel(SaveField);
        app.update(Message::SaveField(Event::Field(cancel)));
    }

    /// E-3 / N5: with `Low` loaded, `Rename` opens the field over the name — (488, 3, 180, 19)
    /// at 1312 × 668 — on `Low` wholly selected (drawn so: no caret), forgetting a pending field
    /// write and the bar's message; `Save` stays at rest (`save_open` false) where `Save as`'s
    /// field draws it open. With `Flat` loaded nothing opens.
    #[test]
    fn ds_v03_e3_rename_field() {
        let (_temp, mut rig) = super::save_field::ui_rig();
        rig.app.load_named(LOW);
        rig.app.save_field_job = Some(7);
        rig.app.failure = Some(Failure::LoadFailed);
        rig.mock.clear_calls();
        choose_rename(&mut rig.app);
        let open = rig.app.save_field().expect("open");
        let old = LOW.to_owned();
        assert_eq!(open.purpose(), &Purpose::Rename { old });
        assert_eq!(open.session().text(), LOW);
        assert_eq!(
            rig.app.save_field_job, None,
            "N5: the pending write forgotten"
        );
        assert_eq!(rig.app.failure(), None, "N5: the message gone");
        assert_eq!(
            super::save_field::drawn(&mut rig),
            Some(super::save_field::selected(LOW)),
            "wholly selected"
        );
        let look = rig.app.bar_look();
        assert!(!look.save_open && look.covered, "Save at rest");
        assert!(rig.app.keyboard_taken());
        let at = crate::entry::save::rect(&Regions::PRODUCT, Size::new(1312.0, 668.0));
        let at = at.map(|r| (r.x, r.y, r.width, r.height));
        assert_eq!(at, Some((488.0, 3.0, 180.0, 19.0)));
        assert_eq!(rig.mock.calls(), [], "opening calls nothing");
        rig.app.update(Message::OpenSaveField);
        assert!(rig.app.bar_look().save_open, "Save as: Save drawn open");
        let open = rig.app.save_field().expect("open");
        assert_eq!(open.purpose(), &Purpose::SaveAs);

        let (_temp, _mock, mut app) = super::rig();
        app.update(Message::OpenPresets);
        let open = app.context_menu().current().expect("the list");
        let choose = context::Event::Choose(open.serial, Command::RenamePreset);
        app.update(Message::ContextMenu(choose));
        assert_eq!(app.save_field(), None, "Flat: nothing opens");
    }

    /// E-3, answers 3: Enter on the unchanged name — untouched, typed away and back, padded
    /// with spaces — closes the field with nothing written (files and modified times as they
    /// were), no message, the name and its tone as they were; Escape after an edit the same.
    #[test]
    fn ds_v03_e3_rename_unchanged() {
        let (temp, mock, mut app) = low_loaded();
        edit(&mut app);
        mock.clear_calls();
        let before = (folder(&temp), shown(&app, &mock));
        assert!(before.1.1, "dimmed");
        let generation = app.saves.generation;
        for typed in [None, Some(LOW), Some("  Low  ")] {
            choose_rename(&mut app);
            if let Some(typed) = typed {
                type_in(&mut app, "Lo");
                type_in(&mut app, typed);
            }
            enter(&mut app);
            // Review N-1: the app's own unchanged-name check, not the store's no-op rename.
            assert_eq!(app.saves.generation, generation, "{typed:?}: no rename");
            assert_eq!(app.save_field(), None, "{typed:?}: closed");
            assert_eq!((folder(&temp), shown(&app, &mock)), before, "{typed:?}");
            assert_eq!(app.failure(), None, "{typed:?}: no message");
        }
        choose_rename(&mut app);
        type_in(&mut app, "Lower");
        escape(&mut app);
        assert_eq!(app.save_field(), None, "Escape closes");
        assert_eq!((folder(&temp), shown(&app, &mock)), before);
        assert_eq!(mock.calls(), []);
    }

    /// E-4 (the rename's refusal texts): each refusal keeps the field open on the typed text, wholly selected
    /// again, with its text; a typed key hides it; nothing is written. A case-only change of its
    /// own name renames with no message.
    #[test]
    fn ds_v03_e4_rename_message() {
        use NameRule as R;
        let (long, emoji) = ("x".repeat(65), "\u{1F600}".repeat(51));
        let cases: [(&str, Failure, &str); 10] = [
            (
                "   ",
                Failure::RenameRefused(R::Empty),
                "Not renamed. The name is empty.",
            ),
            (
                &long,
                Failure::RenameRefused(R::TooManyChars),
                "Not renamed. A name has 64 characters at most.",
            ),
            (
                &emoji,
                Failure::RenameRefused(R::TooManyBytes),
                "Not renamed. The name is too long for a file.",
            ),
            (
                "a/b",
                Failure::RenameRefused(R::ReservedChar),
                "Not renamed. No / \\ : * ? \" < > | in a name.",
            ),
            (
                "a\u{1}b",
                Failure::RenameRefused(R::ControlChar),
                "Not renamed. No control characters in a name.",
            ),
            (
                ".x",
                Failure::RenameRefused(R::LeadingDot),
                "Not renamed. A name cannot start with a full stop.",
            ),
            (
                "x.",
                Failure::RenameRefused(R::TrailingDot),
                "Not renamed. A name cannot end with a full stop.",
            ),
            (
                "flat",
                Failure::RenameRefused(R::Flat),
                "Not renamed. Flat is the built-in preset\u{2019}s name.",
            ),
            (
                "CON",
                Failure::RenameRefused(R::DeviceName),
                "Not renamed. Windows keeps this name for itself.",
            ),
            (
                "high",
                Failure::RenameClash,
                "Not renamed. Another preset has this name.",
            ),
        ];
        let (temp, mock, mut app) = low_loaded();
        let before = folder(&temp);
        for (typed, failure, text) in cases {
            choose_rename(&mut app);
            type_in(&mut app, typed);
            let generation = app.save_field().expect("open").session().generation();
            enter(&mut app);
            let open = app.save_field().expect("kept open");
            assert_ne!(
                open.session().generation(),
                generation,
                "{typed:?}: reselected"
            );
            assert_eq!(
                field(&app),
                Some((typed.to_owned(), Some(failure))),
                "{typed:?}"
            );
            assert_eq!(failure.text(), text);
            // Review N-3: the message under the field at the slice's place (488, 26).
            let block = app.message_layer().named_block(Size::new(1312.0, 668.0));
            let at = block.map(|(b, t)| (b.x, b.y, t));
            assert_eq!(at, Some((488.0, 26.0, text)), "{typed:?}: its place");
            assert_eq!(folder(&temp), before, "{typed:?}: nothing written");
            type_in(&mut app, "k");
            assert_eq!(field(&app), Some(("k".to_owned(), None)), "a key hides it");
            escape(&mut app);
        }
        // .26: the loaded preset's file gone since the opening.
        choose_rename(&mut app);
        std::fs::remove_file(temp.store.dir().join("Low.json")).expect("gone");
        type_in(&mut app, "Low room");
        enter(&mut app);
        let gone = Some(("Low room".to_owned(), Some(Failure::RenameGone)));
        assert_eq!(field(&app), gone);
        let text = "Not renamed. The preset\u{2019}s file is gone.";
        assert_eq!(Failure::RenameGone.text(), text);
        assert_eq!(mock.calls(), []);
        // .27: any other failure (here: no preset folder).
        let (temp, mock, mut app) = low_loaded();
        choose_rename(&mut app);
        app.presets = None;
        type_in(&mut app, "Low room");
        enter(&mut app);
        let failed = Some(("Low room".to_owned(), Some(Failure::RenameFailed)));
        assert_eq!(field(&app), failed);
        let text = "Not renamed. The preset\u{2019}s file cannot be renamed.";
        assert_eq!(Failure::RenameFailed.text(), text);
        assert_eq!(names(&temp), ["High.json", "Low.json"]);
        assert_eq!(mock.calls(), []);
        // A case-only change of its own name: renamed, closed, no message.
        let (temp, _mock, mut app) = low_loaded();
        rename_to(&mut app, "low");
        assert_eq!((app.save_field(), app.failure()), (None, None));
        assert_eq!(names(&temp), ["High.json", "low.json"]);
        assert_eq!(app.preset_label(), "low");
    }

    /// E-5: after `Low` → `Low room` the bar and the session name `Low room` at the tone it had
    /// (normal; and dimmed when it was); the list next opened holds it in its sorted place,
    /// checked. No undo state, no host call.
    #[test]
    fn ds_v03_e5_after_rename() {
        let (temp, mock, mut app) = low_loaded();
        let states = app.state.undo.past.len();
        rename_to(&mut app, "Low room");
        assert_eq!(app.save_field(), None);
        assert_eq!(
            shown(&app, &mock),
            name("Low room", false, Some("Low room"))
        );
        assert_eq!(names(&temp), ["High.json", "Low room.json"]);
        app.update(Message::OpenPresets);
        let rows = app.listed().rows();
        let checked: Vec<_> = (rows.iter())
            .filter(|r| matches!(r, context::Row::Action { checked: true, .. }))
            .map(|r| r.label().map(str::to_owned))
            .collect();
        assert_eq!(checked, [Some("Low room".to_owned())]);
        let labels: Vec<_> = rows.iter().take(4).map(context::Row::label).collect();
        assert_eq!(labels, [Some(BUILT_IN), None, Some(HIGH), Some("Low room")]);
        assert_eq!(app.state.undo.past.len(), states, "no undo state");
        assert_eq!(mock.calls(), []);
        // A dimmed name stays dimmed.
        edit(&mut app);
        rename_to(&mut app, "Low end");
        assert_eq!(shown(&app, &mock), name("Low end", true, Some("Low end")));
    }

    /// The default follows a rename: the marker names `Low room`, the list's tag moves with it,
    /// no message.
    #[test]
    fn rename_keeps_the_default() {
        let (temp, _mock, mut app) = low_loaded();
        assert_eq!(app.set_default_preset(), Defaulted::Set);
        rename_to(&mut app, "Low room");
        assert_eq!(temp.store.default_name().as_deref(), Some("Low room"));
        assert_eq!(app.failure(), None);
        app.update(Message::OpenPresets);
        let rows = app.listed().rows();
        let tagged = app.listed().tagged_row();
        assert_eq!(rows[tagged].label(), Some("Low room"));
    }

    /// The marker-not-moved message: the file renamed but the marker not moved (its folder read-only):
    /// the field closes, the new name shows, and `Not set as default. …` under it. Skipped where
    /// the mode is not enforced (root).
    #[cfg(unix)]
    #[test]
    fn rename_says_when_the_default_did_not_follow() {
        use std::os::unix::fs::PermissionsExt;
        let (temp, mock, mut app) = low_loaded();
        assert_eq!(app.set_default_preset(), Defaulted::Set);
        let root = temp.store.dir().parent().expect("root").to_path_buf();
        let mode = |m| std::fs::set_permissions(&root, std::fs::Permissions::from_mode(m));
        mode(0o555).expect("read-only");
        rename_to(&mut app, "Low room");
        // Stderr once across the marker's writers (PE-3 review): the same error again from
        // `Set as default` is not written again.
        let again = app.set_default_preset();
        mode(0o755).expect("writable");
        if temp.store.default_name().as_deref() == Some("Low room") {
            eprintln!("read-only folder not enforced for this user: case skipped");
            return;
        }
        assert_eq!(again, Defaulted::Failed { reported: false });
        assert_eq!(app.reported.len(), 1, "{:?}", app.reported);
        let line = "sauceeq: preset \"Low room\" not set as default: preset file error: ";
        assert!(app.reported[0].starts_with(line), "{:?}", app.reported);
        assert_eq!(app.save_field(), None, "closed: the rename was done");
        assert_eq!(
            shown(&app, &mock),
            name("Low room", false, Some("Low room"))
        );
        assert_eq!(app.failure(), Some(Failure::DefaultFailed));
        let text = "Not set as default. The preset folder cannot be written to.";
        assert_eq!(Failure::DefaultFailed.text(), text);
        assert_eq!(names(&temp), ["High.json", "Low room.json"]);
    }

    /// Approach §2.2 "Saves first": a `Save` clicked before the rename lands first, under the
    /// old name, and the rename then moves that file — never a later write re-creating `Low`.
    #[test]
    fn rename_waits_for_earlier_saves() {
        let (temp, _mock, mut app) = low_loaded();
        app.set_preset_writer(Arc::new(|store, name, preset| {
            std::thread::sleep(Duration::from_millis(300));
            store.save_under(name, preset)
        }));
        edit(&mut app);
        app.update(Message::SavePreset);
        rename_to(&mut app, "Low room");
        assert!(!app.saves.busy());
        assert_eq!(
            names(&temp),
            ["High.json", "Low room.json"],
            "no Low re-created"
        );
        let p = temp.store.load("Low room").expect("stored");
        assert!(p.is_in(&app.state.snapshot), "the save's state, moved");
        assert_eq!(app.preset_label(), "Low room");
    }

    /// The `chain` case (approach §2.2): `Save as Drum bus`, renamed `Drum room`, then `Save`:
    /// the write goes to `Drum room` (the rename's new load generation), `Drum bus` is not
    /// re-created.
    #[test]
    fn save_after_rename_writes_the_new_name() {
        let (temp, mock, mut app) = low_loaded();
        save_as_in_field(&mut app, "Drum bus");
        app.settle_saves();
        assert_eq!(app.preset_label(), "Drum bus");
        rename_to(&mut app, "Drum room");
        edit(&mut app);
        assert_eq!(save_now(&mut app), Saved::Written("Drum room".to_owned()));
        assert_eq!(names(&temp), ["Drum room.json", "High.json", "Low.json"]);
        assert!(holds(&temp, &app, "Drum room"));
        assert_eq!(
            shown(&app, &mock),
            name("Drum room", false, Some("Drum room"))
        );
    }

    /// Answers 2: Undo / Redo across a rename show the new name. `Low`, then `High` loaded, Undo
    /// (`Low`), `Low` → `Low room`; Redo shows `High`, Undo `Low room` at the normal tone, Undo
    /// `Flat`, Redo `Low room` again — never `Low`, whose file is gone.
    #[test]
    fn undo_after_rename_shows_the_new_name() {
        let (temp, mock, mut app) = low_loaded();
        app.load_named(HIGH);
        app.update(Message::Undo);
        assert_eq!(app.preset_label(), LOW);
        rename_to(&mut app, "Low room");
        let steps = [
            (Message::Redo, name(HIGH, false, Some(HIGH))),
            (Message::Undo, name("Low room", false, Some("Low room"))),
            (Message::Undo, name(BUILT_IN, false, None)),
            (Message::Redo, name("Low room", false, Some("Low room"))),
        ];
        for (n, (step, want)) in steps.into_iter().enumerate() {
            app.update(step);
            assert_eq!(shown(&app, &mock), want, "step {n}");
        }
        assert!(holds(&temp, &app, "Low room"));
    }

    /// Approach §2.2: a rename does not wait for the host: while its writes are pending it
    /// renames all the same and calls nothing.
    #[test]
    fn rename_while_the_host_is_behind() {
        let (temp, mock, mut app) = low_loaded();
        mock.set_writes_pending(true);
        assert!(app.host_behind());
        rename_to(&mut app, "Low room");
        assert_eq!(names(&temp), ["High.json", "Low room.json"]);
        assert_eq!(
            shown(&app, &mock),
            name("Low room", false, Some("Low room"))
        );
        assert_eq!(mock.calls(), []);
    }

    /// A host restore naming another preset closes Rename's field, nothing written;
    /// one naming the field's preset leaves it open.
    #[test]
    fn a_host_restore_closes_the_rename_field() {
        let (temp, mock, mut app) = low_loaded();
        let before = folder(&temp);
        let restore = |app: &mut SauceApp, name| {
            mock.host_replace(mock.snapshot());
            mock.host_set_preset_name(Some(name));
            app.update(Message::HostChanged);
        };
        choose_rename(&mut app);
        type_in(&mut app, "Low room");
        restore(&mut app, LOW);
        let kept = Some(("Low room".to_owned(), None));
        assert_eq!(field(&app), kept, "the same preset: open");
        restore(&mut app, HIGH);
        assert_eq!(app.save_field(), None, "another preset: closed");
        assert_eq!(folder(&temp), before, "nothing written");
        assert_eq!(app.preset_label(), HIGH);
    }

    /// Review B3: a save still writing after the wait — the rename touches nothing: the field
    /// stays open with the rename-failed message, `Low` untouched; once released, `Low` gets the save's bytes.
    #[test]
    fn rename_refused_while_a_save_still_writes() {
        let (temp, _mock, mut app) = low_loaded();
        let gate = super::Gate::on(&mut app, false);
        app.set_save_wait(Duration::from_millis(50));
        let on_disk = stored(&temp, LOW);
        edit(&mut app);
        app.update(Message::SavePreset);
        gate.entered();
        rename_to(&mut app, "Low room");
        let failed = Some(("Low room".to_owned(), Some(Failure::RenameFailed)));
        assert_eq!(field(&app), failed, "kept open");
        assert_eq!(names(&temp), ["High.json", "Low.json"]);
        assert_eq!(stored(&temp, LOW), on_disk, "untouched");
        assert_eq!(app.preset_label(), LOW);
        gate.release();
        app.set_save_wait(Duration::from_secs(10));
        app.settle_saves();
        assert_eq!(stored(&temp, LOW), Preset::of(&app.state.snapshot));
        assert_eq!(names(&temp), ["High.json", "Low.json"]);
    }

    /// Review B3: the "still the loaded name" check comes after the settle. `Save as Kick` is in
    /// flight when `Rename` opens on `Low`; at Enter the settled save makes `Kick` the loaded
    /// name, so the field closes and nothing is renamed.
    #[test]
    fn rename_checks_the_name_after_settling() {
        let (temp, mock, mut app) = low_loaded();
        let gate = super::Gate::on(&mut app, false);
        save_as_in_field(&mut app, "Kick");
        gate.entered();
        choose_rename(&mut app);
        assert_eq!(app.save_field().map(|f| f.session().text()), Some(LOW));
        type_in(&mut app, "Low room");
        gate.release();
        enter(&mut app);
        assert_eq!(app.save_field(), None, "closed");
        assert_eq!(names(&temp), ["High.json", "Kick.json", "Low.json"]);
        assert_eq!(shown(&app, &mock), name("Kick", false, Some("Kick")));
        assert_eq!(app.failure(), None);
    }

    /// Stderr once (PE-3 review N-2 and its open question): a failed rename (`Failed`, `Gone`)
    /// writes one line, with the error's Display; the same failure again writes nothing; a
    /// rename that is done clears it, so the next failure is written again.
    #[test]
    fn rename_failure_reports_once() {
        let (temp, _mock, mut app) = low_loaded();
        let low = temp.store.dir().join("Low.json");
        // The list is read with the folder there (`Rename` enabled); the act then meets none.
        for _ in 0..2 {
            choose_rename(&mut app);
            let store = app.presets.take();
            type_in(&mut app, "Low room");
            enter(&mut app);
            assert_eq!(field(&app).and_then(|f| f.1), Some(Failure::RenameFailed));
            enter(&mut app);
            escape(&mut app);
            app.presets = store;
        }
        let failed = "sauceeq: preset \"Low\" not renamed to \"Low room\": preset file error: no preset folder";
        assert_eq!(app.reported, [failed], "once");
        let bytes = std::fs::read(&low).expect("Low");
        choose_rename(&mut app);
        std::fs::remove_file(&low).expect("gone");
        type_in(&mut app, "Low room");
        enter(&mut app);
        assert_eq!(field(&app).and_then(|f| f.1), Some(Failure::RenameGone));
        enter(&mut app);
        escape(&mut app);
        let gone = "sauceeq: preset \"Low\" not renamed to \"Low room\": its file is gone";
        assert_eq!(app.reported, [failed, gone], "another error: written once");
        std::fs::write(&low, bytes).expect("back");
        rename_to(&mut app, "Low room");
        assert_eq!(app.preset_label(), "Low room", "done");
        choose_rename(&mut app);
        std::fs::remove_file(temp.store.dir().join("Low room.json")).expect("gone");
        type_in(&mut app, "Low end");
        enter(&mut app);
        escape(&mut app);
        let again = "sauceeq: preset \"Low room\" not renamed to \"Low end\": its file is gone";
        assert_eq!(app.reported, [failed, gone, again], "after a done one");
    }
}

/// Delete's act (approach §2.2 "Delete", slice E-12, review B3, answers 2 and 4): the loaded
/// preset's one file removed, tested directly (no control reaches the act until PE-5b).
mod delete {
    use std::time::Duration;

    use super::rename::{folder, low_loaded, names};
    use super::*;
    use crate::app::Deleted;
    #[cfg(unix)]
    use crate::bar::message::Failure;
    use crate::menus::context;

    /// The default marker's file (beside the store's folder).
    fn marker(temp: &TempStore) -> std::path::PathBuf {
        let dir = temp.store.dir();
        dir.with_file_name(crate::preset::store::DEFAULT_MARKER)
    }

    /// Every file's bytes, by name: the folder and the marker beside it.
    fn bytes(temp: &TempStore) -> Vec<(String, Vec<u8>)> {
        let mut files: Vec<_> = folder(temp)
            .into_iter()
            .map(|(n, _)| {
                let b = std::fs::read(temp.store.dir().join(&n)).expect("reads");
                (n, b)
            })
            .collect();
        files.push((
            "marker".to_owned(),
            std::fs::read(marker(temp)).unwrap_or_default(),
        ));
        files
    }

    /// The list opened again (read from disk, P-7): each row's label and whether it is
    /// enabled, the checked rows' labels, the tagged row's label.
    fn reopened(app: &mut SauceApp) -> (Vec<(String, bool)>, Vec<String>, String) {
        app.update(Message::OpenPresets);
        let rows = app.listed().rows();
        let label = |r: &context::Row| r.label().unwrap_or_default().to_owned();
        let all = (rows.iter())
            .filter(|r| r.label().is_some())
            .map(|r| (label(r), r.command().is_some()))
            .collect();
        let checked = (rows.iter())
            .filter(|r| matches!(r, context::Row::Action { checked: true, .. }))
            .map(label)
            .collect();
        let tagged = label(&rows[app.listed().tagged_row()]);
        let open = app.context_menu().current().expect("the list");
        app.update(Message::ContextMenu(context::Event::Dismiss(open.serial)));
        (all, checked, tagged)
    }

    /// Whether the reopened list's row `label` is enabled (`None`: not listed).
    fn enabled(rows: &[(String, bool)], label: &str) -> Option<bool> {
        rows.iter().find(|(l, _)| l == label).map(|&(_, e)| e)
    }

    /// E-12 after a delete: with `Low` loaded, its delete removes `Low.json` only; the name
    /// keeps its text in the modified tone (`ink_2`: the state dimmed), the session's name kept,
    /// no message, no undo state, no host call. The list opened again holds no `Low`, no row
    /// checked, `Set as default` and `Rename` greyed, `Save` and `Save as` enabled, the tag where
    /// it was; the default deleted → the tag on `Flat`, the marker gone.
    #[test]
    fn ds_v03_e12_after_delete() {
        let (temp, mock, mut app) = low_loaded();
        let states = (app.state.undo.past.len(), app.state.undo.future.len());
        assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)));
        assert_eq!(app.delete_preset(LOW), Deleted::Done { gone_before: false });
        assert_eq!(names(&temp), ["High.json"]);
        assert_eq!(shown(&app, &mock), name(LOW, true, Some(LOW)), "dimmed");
        assert_eq!(app.failure(), None);
        let after = (app.state.undo.past.len(), app.state.undo.future.len());
        assert_eq!(after, states, "no undo state");
        assert_eq!(mock.calls(), []);
        let (rows, checked, tagged) = reopened(&mut app);
        assert_eq!(enabled(&rows, LOW), None, "not listed");
        assert_eq!(enabled(&rows, HIGH), Some(true));
        assert_eq!(checked, Vec::<String>::new(), "no row checked");
        for (row, want) in [
            ("Set as default", false),
            ("Rename", false),
            ("Save", true),
            ("Save as", true),
        ] {
            assert_eq!(enabled(&rows, row), Some(want), "{row}");
        }
        assert_eq!(tagged, BUILT_IN, "no marker: Flat");

        // The default deleted: the marker removed, the tag on `Flat`.
        let (temp, _mock, mut app) = low_loaded();
        app.load_named(HIGH);
        assert_eq!(app.set_default_preset(), Defaulted::Set);
        let (_, _, tagged) = reopened(&mut app);
        assert_eq!(tagged, HIGH);
        assert_eq!(
            app.delete_preset(HIGH),
            Deleted::Done { gone_before: false }
        );
        assert_eq!(names(&temp), ["Low.json"]);
        assert!(!marker(&temp).exists(), "the marker removed");
        let (rows, checked, tagged) = reopened(&mut app);
        assert_eq!((enabled(&rows, HIGH), checked.len()), (None, 0));
        assert_eq!(tagged, BUILT_IN);
        assert_eq!(app.reported, Vec::<String>::new(), "nothing on stderr");
    }

    /// E-12 / F-4: the file of `Low` (the default) removed outside the plug-in before the act:
    /// the delete ends as a done one — no message, the name dimmed, the marker removed, the
    /// same list as after a delete.
    #[test]
    fn ds_v03_e12_already_gone() {
        let (temp, mock, mut app) = low_loaded();
        assert_eq!(app.set_default_preset(), Defaulted::Set);
        std::fs::remove_file(temp.store.dir().join("Low.json")).expect("gone");
        assert_eq!(app.delete_preset(LOW), Deleted::Done { gone_before: true });
        assert_eq!(app.failure(), None, "no message");
        assert_eq!(shown(&app, &mock), name(LOW, true, Some(LOW)));
        assert!(!marker(&temp).exists(), "the marker removed");
        assert_eq!(names(&temp), ["High.json"]);
        let (rows, checked, tagged) = reopened(&mut app);
        assert_eq!((enabled(&rows, LOW), checked.len()), (None, 0));
        assert_eq!(enabled(&rows, "Set as default"), Some(false));
        assert_eq!(tagged, BUILT_IN);
        assert_eq!(app.reported, Vec::<String>::new());
    }

    /// E-12, the delete-failed message: a delete that cannot remove the file (its folder read-only; skipped
    /// where the mode is not enforced) changes nothing but the message — every file's bytes,
    /// the name and its tone, the history — and shows `Not deleted. …` under the name at
    /// (488, 26); stderr once with the error's Display.
    #[cfg(unix)]
    #[test]
    fn delete_failure_says_why() {
        use std::os::unix::fs::PermissionsExt;
        let (temp, mock, mut app) = low_loaded();
        let before = (bytes(&temp), shown(&app, &mock), app.state.undo.past.len());
        let dir = temp.store.dir().to_path_buf();
        let mode = |m| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(m));
        mode(0o555).expect("read-only");
        let done = app.delete_preset(LOW);
        mode(0o755).expect("writable");
        if done != Deleted::Failed {
            eprintln!("read-only folder not enforced for this user: case skipped");
            return;
        }
        let after = (bytes(&temp), shown(&app, &mock), app.state.undo.past.len());
        assert_eq!(after, before, "nothing changed");
        assert_eq!(app.failure(), Some(Failure::DeleteFailed));
        let text = "Not deleted. The preset\u{2019}s file cannot be deleted.";
        let block = app.message_layer().named_block(Size::new(1312.0, 668.0));
        let at = block.map(|(b, t)| (b.x, b.y, t));
        assert_eq!(at, Some((488.0, 26.0, text)), "its place");
        let line = "sauceeq: preset \"Low\" not deleted: preset file error: ";
        assert_eq!(app.reported.len(), 1, "{:?}", app.reported);
        assert!(app.reported[0].starts_with(line), "{:?}", app.reported);
        assert_eq!(mock.calls(), []);
    }

    /// Stderr once for a delete: the same failure again writes nothing; a done delete clears
    /// it, so the next failure is written again. A marker not removed after a done delete
    /// (answers 4): no message, one line, not again for the same error on the next delete.
    #[cfg(unix)]
    #[test]
    fn delete_failure_reports_once() {
        use std::os::unix::fs::PermissionsExt;
        let (temp, _mock, mut app) = low_loaded();
        let store = app.presets.take();
        assert_eq!(app.delete_preset(LOW), Deleted::Failed);
        assert_eq!(app.delete_preset(LOW), Deleted::Failed);
        let failed = "sauceeq: preset \"Low\" not deleted: preset file error: no preset folder";
        assert_eq!(app.reported, [failed], "once");
        app.presets = store;
        assert_eq!(app.delete_preset(LOW), Deleted::Done { gone_before: false });
        assert_eq!(app.failure(), None, "the message gone");
        app.presets = None;
        assert_eq!(app.delete_preset(LOW), Deleted::Failed);
        assert_eq!(app.reported, [failed, failed], "after a done one");

        // The marker not removed: the file deleted, no message, stderr once.
        let (temp2, _mock, mut app) = low_loaded();
        drop(temp);
        assert_eq!(app.set_default_preset(), Defaulted::Set);
        let root = temp2.store.dir().parent().expect("root").to_path_buf();
        let mode = |m| std::fs::set_permissions(&root, std::fs::Permissions::from_mode(m));
        mode(0o555).expect("read-only");
        let done = app.delete_preset(LOW);
        let saved = save_now(&mut app);
        let again = app.delete_preset(LOW);
        mode(0o755).expect("writable");
        if !marker(&temp2).exists() {
            eprintln!("read-only folder not enforced for this user: case skipped");
            return;
        }
        let deleted = Deleted::Done { gone_before: false };
        assert_eq!(
            (done, again.clone()),
            (deleted.clone(), deleted),
            "both deleted"
        );
        assert_eq!(
            saved,
            Saved::Written(LOW.to_owned()),
            "written back between"
        );
        assert_eq!(names(&temp2), ["High.json"], "the file deleted");
        assert_eq!(app.failure(), None, "no message");
        let line = "sauceeq: preset \"Low\" deleted; the default marker not removed: ";
        assert_eq!(app.reported.len(), 1, "once: {:?}", app.reported);
        assert!(app.reported[0].starts_with(line), "{:?}", app.reported);
    }

    /// Approach §2.2 "Saves first": a `Save` clicked before the delete lands first, and the
    /// delete then removes that file — never a later write re-creating `Low`.
    #[test]
    fn delete_waits_for_earlier_saves() {
        let (temp, _mock, mut app) = low_loaded();
        app.set_preset_writer(Arc::new(|store, name, preset| {
            std::thread::sleep(Duration::from_millis(300));
            store.save_under(name, preset)
        }));
        edit(&mut app);
        app.update(Message::SavePreset);
        assert!(app.saves.busy(), "the save in flight");
        assert_eq!(app.delete_preset(LOW), Deleted::Done { gone_before: false });
        assert!(!app.saves.busy());
        assert_eq!(app.settle_saves(), [], "nothing left to land");
        assert_eq!(names(&temp), ["High.json"], "no Low re-created");
        assert!(app.state.undo.differs_from_preset(), "dimmed");
    }

    /// Review B3: a save still writing after the wait — the delete touches nothing (`Busy`, no
    /// message): `Low` untouched; once released, `Low` gets the save's bytes.
    #[test]
    fn delete_refused_while_a_save_still_writes() {
        let (temp, mock, mut app) = low_loaded();
        let gate = super::Gate::on(&mut app, false);
        app.set_save_wait(Duration::from_millis(50));
        let on_disk = bytes(&temp);
        edit(&mut app);
        app.update(Message::SavePreset);
        gate.entered();
        let before = shown(&app, &mock);
        assert_eq!(app.delete_preset(LOW), Deleted::Busy);
        assert_eq!(bytes(&temp), on_disk, "untouched");
        assert_eq!(shown(&app, &mock), before);
        assert_eq!(app.failure(), None);
        gate.release();
        app.set_save_wait(Duration::from_secs(10));
        app.settle_saves();
        assert_eq!(stored(&temp, LOW), Preset::of(&app.state.snapshot));
        assert_eq!(names(&temp), ["High.json", "Low.json"]);
    }

    /// Approach §2.2: the act takes the name it deletes; not the loaded name letter for letter
    /// (another preset, a case variant, `Flat`) → nothing; and the check comes after the settle
    /// (review B3): `Save as Kick` in flight when the delete of `Low` was asked, the settled save
    /// makes `Kick` the loaded name, so nothing is deleted.
    #[test]
    fn delete_does_nothing_for_a_name_no_longer_loaded() {
        let (temp, mock, mut app) = low_loaded();
        let before = (folder(&temp), bytes(&temp), shown(&app, &mock));
        for other in [HIGH, "low", "LOW", BUILT_IN, ""] {
            assert_eq!(app.delete_preset(other), Deleted::NotLoaded, "{other:?}");
            let after = (folder(&temp), bytes(&temp), shown(&app, &mock));
            assert_eq!(after, before, "{other:?}");
        }
        let (_temp, _mock, mut flat) = super::rig();
        assert_eq!(flat.delete_preset(BUILT_IN), Deleted::NotLoaded, "Flat");

        let gate = super::Gate::on(&mut app, false);
        save_as_in_field(&mut app, "Kick");
        gate.entered();
        assert_eq!(app.preset_label(), LOW, "asked while Low is loaded");
        gate.release();
        assert_eq!(app.delete_preset(LOW), Deleted::NotLoaded);
        assert_eq!(names(&temp), ["High.json", "Kick.json", "Low.json"]);
        assert_eq!(shown(&app, &mock), name("Kick", false, Some("Kick")));
        assert_eq!(app.failure(), None);
    }

    /// Answers 2: a delete forgets that name's marks (no undo state). `Low`, then `High` loaded,
    /// Undo (`Low`, normal), `Low` deleted (dimmed); Redo shows `High` normal, Undo `Low`
    /// dimmed, Undo `Flat` normal, Redo `Low` dimmed — never `Low` at the normal tone, as no
    /// state is its file any more.
    #[test]
    fn undo_after_delete_shows_the_name_dimmed() {
        let (temp, mock, mut app) = low_loaded();
        app.load_named(HIGH);
        app.update(Message::Undo);
        assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)));
        assert_eq!(app.delete_preset(LOW), Deleted::Done { gone_before: false });
        assert_eq!(shown(&app, &mock), name(LOW, true, Some(LOW)));
        let steps = [
            (Message::Redo, name(HIGH, false, Some(HIGH))),
            (Message::Undo, name(LOW, true, Some(LOW))),
            (Message::Undo, name(BUILT_IN, false, None)),
            (Message::Redo, name(LOW, true, Some(LOW))),
        ];
        for (n, (step, want)) in steps.into_iter().enumerate() {
            app.update(step);
            assert_eq!(shown(&app, &mock), want, "step {n}");
        }
        assert_eq!(names(&temp), ["High.json"]);
    }

    /// P-21: after a delete, `Save` writes the file back under the loaded name — the state
    /// heard — and the name returns to the normal tone.
    #[test]
    fn save_after_delete_writes_the_file_back() {
        let (temp, mock, mut app) = low_loaded();
        edit(&mut app);
        assert_eq!(app.delete_preset(LOW), Deleted::Done { gone_before: false });
        assert_eq!(names(&temp), ["High.json"]);
        assert_eq!(save_now(&mut app), Saved::Written(LOW.to_owned()));
        assert_eq!(names(&temp), ["High.json", "Low.json"]);
        assert!(holds(&temp, &app, LOW));
        assert_eq!(shown(&app, &mock), name(LOW, false, Some(LOW)));
    }

    /// The one file named: a folder of three — `Low`, its case variant `low` and `High` — and
    /// the marker naming `High`; deleting `Low` leaves the other two and the marker
    /// byte-identical (modified times too), and deleting the variant then leaves `High` so.
    /// Linux only (a case-blind file system cannot hold both spellings).
    #[cfg(target_os = "linux")]
    #[test]
    fn delete_never_touches_another_preset() {
        let (temp, _mock, mut app) = super::rig();
        app.load_named(HIGH);
        assert_eq!(app.set_default_preset(), Defaulted::Set);
        let dir = temp.store.dir();
        std::fs::copy(dir.join("High.json"), dir.join("low.json")).expect("the variant");
        let variant = stored(&temp, "low");
        app.load_named(LOW);
        assert_eq!(app.preset_label(), LOW);
        let others = |temp: &TempStore| {
            let all = bytes(temp).into_iter().filter(|(n, _)| n != "Low.json");
            let times = folder(temp).into_iter().filter(|(n, _)| n != "Low.json");
            (all.collect::<Vec<_>>(), times.collect::<Vec<_>>())
        };
        let before = others(&temp);
        assert_eq!(names(&temp), ["High.json", "Low.json", "low.json"]);
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(app.delete_preset(LOW), Deleted::Done { gone_before: false });
        assert_eq!(names(&temp), ["High.json", "low.json"]);
        assert_eq!(
            others(&temp),
            before,
            "the two others and the marker untouched"
        );
        assert_eq!(temp.store.load("low").expect("reads"), variant);

        app.load_named("low");
        assert_eq!(app.preset_label(), "low");
        let high = (
            stored(&temp, HIGH),
            std::fs::read(marker(&temp)).expect("marker"),
        );
        assert_eq!(
            app.delete_preset("low"),
            Deleted::Done { gone_before: false }
        );
        assert_eq!(names(&temp), ["High.json"]);
        let after = (
            stored(&temp, HIGH),
            std::fs::read(marker(&temp)).expect("marker"),
        );
        assert_eq!(after, high);
    }

    /// The act's review (its non-blocking note): the marker naming `low`, a case variant of
    /// `Low` whose own file `low.json` is there, names that file, not `Low`'s; deleting `Low`
    /// removes `Low.json` only and leaves the marker byte-identical (the store's `marker_names`
    /// rule, through the act). Linux only (a case-blind file system cannot hold both spellings).
    #[cfg(target_os = "linux")]
    #[test]
    fn delete_keeps_a_marker_naming_a_case_variant() {
        let (temp, _mock, mut app) = super::rig();
        let dir = temp.store.dir();
        std::fs::copy(dir.join("High.json"), dir.join("low.json")).expect("the variant");
        app.load_named("low");
        assert_eq!(app.set_default_preset(), Defaulted::Set);
        let marked = std::fs::read(marker(&temp)).expect("marker");
        assert_eq!(String::from_utf8_lossy(&marked).lines().next(), Some("low"));
        app.load_named(LOW);
        assert_eq!(app.preset_label(), LOW);
        assert_eq!(app.delete_preset(LOW), Deleted::Done { gone_before: false });
        assert_eq!(names(&temp), ["High.json", "low.json"]);
        assert_eq!(std::fs::read(marker(&temp)).expect("marker"), marked);
        assert_eq!(temp.store.default_name().as_deref(), Some("low"));
    }
}

/// The delete confirm through the full shell (`smoke_tests::Rig`: the product layout at
/// 1187 × 712, one pass per event, every message to `SauceApp::update`): the slice's E-8, E-9 and
/// E-12 tests, the approach review's N6 – N8, answers 1 and 5.
mod confirm {
    use std::time::{Duration, Instant};

    use iced::advanced::clipboard;
    use iced::keyboard::{self, key};
    use iced::{Event, Point, Rectangle, mouse, window};
    use iced_test::runtime::UserInterface;

    use super::rename::names;
    use super::*;
    use crate::bar::confirm::{Button, Chosen, Parts};
    use crate::bar::layout::{Content, ITEMS, SAVE};
    use crate::bar::message::Failure;
    use crate::graph::interaction::InputEvent;
    use crate::menus::context::{self, Command, Target};
    use crate::regions::Regions;
    use crate::scenes::REFERENCE_SIZE;
    use crate::smoke_tests::typed_entry::char_key;
    use crate::smoke_tests::{Rig, key_event, rgb};
    use crate::theme;
    use crate::widgets::pairing::DOUBLE_CLICK_MS;

    /// `Low` as this module stores it: band 1 a Bell at 200 Hz, −3 dB, band 2 one at 2 kHz, +4 dB.
    fn low_bands() -> EqSnapshot {
        let mut s = with_bell(200.0, -3.0);
        s.bands[1] = BandSlot {
            used: true,
            params: BandParams {
                freq_hz: 2000.0,
                gain_db: 4.0,
                q: 1.0,
                ..BandParams::default_for(Shape::Bell)
            },
            solo: false,
        };
        s
    }

    /// The product rig on a store holding `Low` ([`low_bands`]) and `High`, `Low` loaded, both
    /// its bands selected, the call log cleared.
    fn low_rig() -> (TempStore, Rig) {
        let temp = TempStore::new("delete-confirm");
        let save = |name, s: EqSnapshot| temp.store.save(name, &Preset::of(&s)).expect("save");
        save(LOW, low_bands());
        save(HIGH, with_bell(5000.0, 2.0));
        let mut rig = Rig::with_regions(start(), &Regions::PRODUCT);
        let backend: Arc<dyn ParamBackend> = Arc::new(rig.mock.clone());
        let app = SauceApp::with_regions(backend, &Regions::PRODUCT);
        rig.app = app.with_presets(temp.store.clone());
        rig.app.update(Message::Resized(REFERENCE_SIZE));
        rig.app.load_named(LOW);
        let state = rig.app.state_mut();
        let ids = state.used_bands();
        assert_eq!(ids.len(), 2, "Low's two bands");
        state.select_only(ids[0]);
        state.toggle_select(ids[1]);
        rig.mock.clear_calls();
        (temp, rig)
    }

    /// Whether `Low.json` is in the folder.
    fn low_there(temp: &TempStore) -> bool {
        names(temp).iter().any(|n| n == "Low.json")
    }

    /// The bands and the selection: what no input reaching the display may change.
    fn bands(rig: &Rig) -> (Vec<BandId>, String) {
        let state = rig.app.state();
        (state.used_bands(), format!("{:?}", state.selection))
    }

    /// Through `update`: the list opened and its `Delete` chosen, as the list's layer publishes the
    /// choice; then a frame. The confirm is open.
    fn ask(rig: &mut Rig) {
        rig.app.update(Message::OpenPresets);
        let open = rig.app.context_menu().current().expect("the list");
        let choose = context::Event::Choose(open.serial, Command::DeletePreset);
        rig.app.update(Message::ContextMenu(choose));
        assert!(rig.app.delete_confirm().is_some(), "the confirm opens");
        let _ = rig.frame();
    }

    /// The block's parts as its layer places them.
    fn parts(rig: &Rig) -> Parts {
        let layer = rig.app.confirm_layer();
        layer.parts(REFERENCE_SIZE).expect("the block is placed")
    }

    /// The message of `Cancel` chosen in the last opening.
    fn cancelled(rig: &Rig) -> Message {
        let serial = rig.app.confirm_serial;
        Message::Confirm(Chosen {
            serial,
            choice: Button::Cancel,
        })
    }

    /// Whether the confirm is open.
    fn open(rig: &Rig) -> bool {
        rig.app.delete_confirm().is_some()
    }

    fn at(rig: &mut Rig, p: Point) {
        rig.move_to(p.x, p.y);
    }

    /// A left press and its release at `p`.
    fn click(rig: &mut Rig, p: Point) {
        at(rig, p);
        rig.press();
        rig.release();
    }

    fn key(rig: &mut Rig, k: key::Named) {
        rig.send_event(key_event(k));
    }

    fn key_released(k: key::Named) -> Event {
        let k = keyboard::Key::Named(k);
        Event::Keyboard(keyboard::Event::KeyReleased {
            key: k.clone(),
            modified_key: k,
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
        })
    }

    /// One shell pass for `events` as one batch; the messages, each through `update`.
    fn batch(rig: &mut Rig, events: &[Event]) -> Vec<Message> {
        let cache = std::mem::take(&mut rig.cache);
        let mut ui = UserInterface::build(rig.app.view(), REFERENCE_SIZE, cache, &mut rig.renderer);
        let mut messages = Vec::new();
        let r = &mut rig.renderer;
        let _ = ui.update(events, rig.cursor, r, &mut clipboard::Null, &mut messages);
        rig.cache = ui.into_cache();
        for m in messages.clone() {
            rig.app.update(m);
        }
        messages
    }

    /// The centre of the product bar item showing `content` (`bar::layout::ITEMS`).
    fn item(content: Content) -> Point {
        let item = ITEMS.iter().find(|i| i.content == content).expect("item");
        item.block_rect(REFERENCE_SIZE).center()
    }

    /// A point on the plot's empty ground: 60 Hz at +8 dB, off both bands' dots and curves and
    /// off the band controls (the rig's layout).
    fn empty_ground(rig: &Rig) -> Point {
        let l = rig.layout();
        let (x, y) = (l.pointer_x_of_freq(60.0), l.y_of_db(8.0));
        Point::new(x.round() as f32, y.round() as f32)
    }

    /// The centre of band `i`'s dot (in band order).
    fn dot(rig: &Rig, i: usize) -> Point {
        let state = rig.app.state();
        let band = state.snapshot.band(state.used_bands()[i]).params;
        let (x, y) = rig.centre(&band);
        Point::new(x as f32, y as f32)
    }

    /// `c` as the frame's whole-channel triple.
    fn rgb_of(c: iced::Color) -> [i32; 3] {
        [c.r, c.g, c.b].map(|v| (v * 255.0).round() as i32)
    }

    /// Whether `a` and `b` are within one step a channel.
    fn near(a: [i32; 3], b: [i32; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 1)
    }

    fn px(p: Point) -> (u32, u32) {
        (p.x as u32, p.y as u32)
    }

    /// Whether the block is drawn in `img`: its fill 4 px in from its left edge on its middle row,
    /// and the `Delete` button's fill 2 px in from its left edge (`--c-fail`, or `--mn-hover`
    /// pointed at).
    fn drawn_in(img: &[u8], parts: &Parts) -> bool {
        let p = theme::palette();
        let mid = parts.block.center_y();
        let fill = rgb(img, px(Point::new(parts.block.x + 4.0, mid)));
        let button = rgb(img, px(Point::new(parts.delete.x + 2.0, mid)));
        let lit = near(button, rgb_of(p.fail())) || near(button, rgb_of(p.menu_highlight));
        near(fill, rgb_of(p.menu_bg)) && lit
    }

    /// Whether the next frame draws the block where it was placed as `parts`.
    fn drawn(rig: &mut Rig, parts: &Parts) -> bool {
        let img = rig.frame();
        drawn_in(&img, parts)
    }

    /// The pixels outside `block` that differ between `a` and `b`.
    fn differ_outside(a: &[u8], b: &[u8], block: Rectangle) -> usize {
        let w = REFERENCE_SIZE.width as usize;
        (a.chunks(4).zip(b.chunks(4)).enumerate())
            .filter(|&(i, (pa, pb))| {
                let p = Point::new((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                pa != pb && !block.contains(p)
            })
            .count()
    }

    /// E-8's `ds_v03_e8_confirm_input`: Enter and Escape cancel; a press and release on `Delete`
    /// deletes; a press on `Delete` released on `Cancel` and a press on the ground do nothing;
    /// with two bands selected the `Delete` key and Backspace remove none; a letter does nothing;
    /// Tab and the arrows move nothing and Enter after them still cancels; a press on the plot's
    /// empty ground cancels and creates, selects or deselects nothing; a press on the bar's A/B
    /// cancels and switches nothing. No host call.
    #[test]
    fn delete_confirm_takes_every_input() {
        let (temp, mut rig) = low_rig();
        for k in [key::Named::Enter, key::Named::Escape] {
            ask(&mut rig);
            key(&mut rig, k);
            assert!(!open(&rig), "{k:?} cancels");
            assert!(low_there(&temp), "{k:?}: no file removed");
        }

        ask(&mut rig);
        let p = parts(&rig);
        at(&mut rig, p.delete.center());
        rig.press();
        at(&mut rig, p.cancel.center());
        rig.release();
        assert!(open(&rig), "a press on Delete released on Cancel: open");
        // The ground between the question and `Cancel`.
        click(&mut rig, Point::new(p.cancel.x - 3.0, p.cancel.center_y()));
        assert!(open(&rig), "a press on the ground: open");

        let before = bands(&rig);
        key(&mut rig, key::Named::Delete);
        key(&mut rig, key::Named::Backspace);
        assert_eq!(
            bands(&rig),
            before,
            "the Delete key and Backspace remove no band"
        );
        rig.send_event(char_key("a", keyboard::Modifiers::empty()));
        assert!(open(&rig), "Delete, Backspace, a: open");
        for k in [
            key::Named::Tab,
            key::Named::ArrowUp,
            key::Named::ArrowDown,
            key::Named::ArrowLeft,
            key::Named::ArrowRight,
        ] {
            key(&mut rig, k);
            assert!(open(&rig), "{k:?}: open");
        }
        key(&mut rig, key::Named::Enter);
        assert!(!open(&rig), "Enter after Tab and the arrows: Cancel");
        assert!(low_there(&temp));

        ask(&mut rig);
        let before = bands(&rig);
        let ground = empty_ground(&rig);
        at(&mut rig, ground);
        let seen = rig.send_seen(mouse::Event::ButtonPressed(mouse::Button::Left));
        assert_eq!(seen, [cancelled(&rig)], "the press on the plot is consumed");
        assert!(!open(&rig), "a press on the plot cancels");
        rig.release();
        assert_eq!(
            bands(&rig),
            before,
            "no band created, selected or deselected"
        );
        assert!(low_there(&temp));

        ask(&mut rig);
        let ab = rig.app.state().ab.clone();
        at(&mut rig, item(Content::AB));
        let seen = rig.send_seen(mouse::Event::ButtonPressed(mouse::Button::Left));
        assert_eq!(seen, [cancelled(&rig)], "the press on A/B is consumed");
        rig.release();
        assert!(!open(&rig), "a press on A/B cancels");
        assert_eq!(rig.app.state().ab, ab, "A/B unchanged");

        ask(&mut rig);
        let p = parts(&rig);
        click(&mut rig, p.delete.center());
        assert!(!open(&rig), "Delete chosen: closed");
        assert!(!low_there(&temp), "the file removed");
        assert_eq!(names(&temp), ["High.json"]);
        assert_eq!(rig.mock.calls(), [], "no host call");
    }

    /// E-8's `ds_v03_e8_confirm_hover` (the help hint and the value tooltip are not built: no
    /// hint to show or close): a band dot hovered before the opening — its box goes in the
    /// opening's update; with the block open, the pointer resting on `Save`, on the name and on a
    /// band dot draws nothing outside the block that the pointer on the block's ground does not
    /// (no hover box, no pointed-at bar item or dot) and sets no hover; over `Cancel` its
    /// `--mn-hover` fill.
    #[test]
    fn delete_confirm_hides_hover() {
        let (_temp, mut rig) = low_rig();
        let dot0 = dot(&rig, 0);
        at(&mut rig, dot0);
        assert!(rig.app.param_display().is_some(), "the dot's box shows");
        ask(&mut rig);
        assert!(
            rig.app.param_display().is_none(),
            "the box goes at the opening"
        );
        let p = parts(&rig);
        at(&mut rig, Point::new(p.cancel.x - 3.0, p.cancel.center_y()));
        let ground = rig.frame();
        assert!(drawn_in(&ground, &p));
        for (what, point) in [
            ("Save", item(SAVE)),
            ("the name", item(Content::PresetName)),
            ("a dot", dot(&rig, 1)),
        ] {
            at(&mut rig, point);
            let img = rig.frame();
            assert_eq!(rig.app.state().hover, None, "{what}: no hover");
            assert!(rig.app.param_display().is_none(), "{what}: no box");
            let n = differ_outside(&ground, &img, p.block);
            assert_eq!(n, 0, "{what}: {n} px outside the block differ");
        }
        at(&mut rig, p.cancel.center());
        let img = rig.frame();
        let lit = rgb(&img, px(Point::new(p.cancel.x + 2.0, p.cancel.center_y())));
        assert!(
            near(lit, rgb_of(theme::palette().menu_highlight)),
            "{lit:?}"
        );
        assert!(open(&rig));
    }

    /// An input that closes the block, given its parts.
    type Closing = fn(&mut Rig, &Parts);

    /// E-9's `ds_v03_e9_confirm_life`: drawn in the frame after `Delete` is chosen, the list
    /// closed; still drawn after any number of frames and ticks with no input; a press on its
    /// ground, Tab, an arrow key or a letter leave it drawn; each closing input — a release on
    /// `Cancel`, Enter, Escape, a press outside, the window losing the focus, a release on
    /// `Delete` — removes it in one frame.
    #[test]
    fn delete_confirm_life() {
        let (temp, mut rig) = low_rig();
        ask(&mut rig);
        let p = parts(&rig);
        assert!(
            rig.app.context_menu().current().is_none(),
            "the list closed"
        );
        assert!(drawn(&mut rig, &p), "drawn in the frame after the choice");
        let t0 = Instant::now();
        for i in 1..=20 {
            rig.app
                .update(Message::Tick(t0 + Duration::from_millis(100 * i)));
            assert!(drawn(&mut rig, &p), "frame {i}");
        }
        click(&mut rig, Point::new(p.cancel.x - 3.0, p.cancel.center_y()));
        key(&mut rig, key::Named::Tab);
        key(&mut rig, key::Named::ArrowDown);
        rig.send_event(char_key("q", keyboard::Modifiers::empty()));
        assert!(
            drawn(&mut rig, &p),
            "ground, Tab, an arrow, a letter: drawn"
        );

        let closing: [(&str, Closing); 5] = [
            ("Cancel", |rig, p| click(rig, p.cancel.center())),
            ("Enter", |rig, _| key(rig, key::Named::Enter)),
            ("Escape", |rig, _| key(rig, key::Named::Escape)),
            ("a press outside", |rig, _| {
                let ground = empty_ground(rig);
                click(rig, ground);
            }),
            ("focus loss", |rig, _| {
                rig.send_event(Event::Window(window::Event::Unfocused));
            }),
        ];
        for (what, close) in closing {
            ask(&mut rig);
            assert!(drawn(&mut rig, &p), "{what}: drawn before");
            close(&mut rig, &p);
            assert!(!drawn(&mut rig, &p), "{what}: gone in one frame");
            assert!(low_there(&temp), "{what}: nothing deleted");
        }
        ask(&mut rig);
        click(&mut rig, p.delete.center());
        assert!(!drawn(&mut rig, &p), "Delete: gone in one frame");
        assert!(!low_there(&temp));
    }

    /// F-5: the wheel is taken anywhere while the block shows — over the plot, a dot, a knob and
    /// the range button nothing changes (no parameter, no range, no undo state, no host call),
    /// and the block stays.
    #[test]
    fn delete_confirm_takes_the_wheel() {
        let (_temp, mut rig) = low_rig();
        ask(&mut rig);
        let model = crate::panel::Model::of(rig.app.state()).expect("the panel shows");
        let regions = rig.app.regions();
        let origin = crate::panel::widget::origin(&model, REFERENCE_SIZE, regions);
        let knob = crate::panel::KnobId::Gain.centre_on(origin.expect("fits"), regions);
        let range = crate::menus::range::Place::new(REFERENCE_SIZE, regions)
            .button
            .center();
        let before = (
            rig.app.state().snapshot.clone(),
            rig.app.state().undo.past.len(),
        );
        for (what, point) in [
            ("the plot", empty_ground(&rig)),
            ("a dot", dot(&rig, 0)),
            ("a knob", knob),
            ("the range button", range),
        ] {
            at(&mut rig, point);
            for y in [1.0, -1.0, 1.0] {
                let delta = mouse::ScrollDelta::Lines { x: 0.0, y };
                rig.send(mouse::Event::WheelScrolled { delta });
            }
            let now = (
                rig.app.state().snapshot.clone(),
                rig.app.state().undo.past.len(),
            );
            assert_eq!(now, before, "{what}: nothing changes");
            assert!(open(&rig), "{what}: the block stays");
        }
        assert_eq!(rig.mock.calls(), [], "no host call");
    }

    /// F-5: the press that cancels is taken whole, so the display's next press starts a new
    /// pair. A click on the plot's empty ground, the confirm opened, a press there cancelling,
    /// then a press there again — all within the double-click time: the display reads that press
    /// as a single one (`clicks: 1`), not as the second of a pair with the first click.
    #[test]
    fn press_after_cancel_is_a_fresh_press() {
        let (_temp, mut rig) = low_rig();
        let ground = empty_ground(&rig);
        let start = Instant::now();
        click(&mut rig, ground);
        let made = rig.app.state().used_bands().len();
        ask(&mut rig);
        rig.press();
        assert!(!open(&rig), "the press cancels");
        rig.release();
        let n = rig.app.state().used_bands().len();
        assert_eq!(n, made, "the cancelling press creates nothing");
        let seen = rig.send_seen(mouse::Event::ButtonPressed(mouse::Button::Left));
        let took = start.elapsed().as_secs_f64() * 1000.0;
        assert!(took < DOUBLE_CLICK_MS, "took {took} ms");
        let clicks: Vec<u8> = (seen.iter())
            .filter_map(|m| match m {
                Message::Interaction {
                    event: InputEvent::Press { clicks, .. },
                    ..
                } => Some(*clicks),
                _ => None,
            })
            .collect();
        assert_eq!(clicks, [1], "{seen:?}");
        rig.release();
    }

    /// Answers 5: a host restore naming another preset closes the confirm, nothing deleted; one
    /// naming the asked preset leaves it open.
    #[test]
    fn delete_confirm_closes_on_a_host_restore() {
        let (temp, mut rig) = low_rig();
        ask(&mut rig);
        let restore = |rig: &mut Rig, name| {
            rig.mock.host_replace(rig.mock.snapshot());
            rig.mock.host_set_preset_name(Some(name));
            rig.app.update(Message::HostChanged);
        };
        restore(&mut rig, LOW);
        assert!(open(&rig), "the same preset: open");
        restore(&mut rig, HIGH);
        assert!(!open(&rig), "another preset: closed");
        assert_eq!(rig.app.preset_label(), HIGH);
        assert!(low_there(&temp));
        let p = parts_for_low();
        assert!(!drawn(&mut rig, &p), "not drawn");
    }

    /// Where the block for `Low` lies with no drawer shown (for a frame after the close).
    fn parts_for_low() -> Parts {
        let at = crate::bar::confirm::place(&Regions::PRODUCT, REFERENCE_SIZE, LOW, &[]);
        at.expect("placed")
    }

    /// Review N7: the confirm closes whenever the loaded name changes, not only on a host
    /// restore — `Save as Kick` still writing when `Delete` opens on `Low`; its result applied at
    /// a frame tick makes `Kick` the loaded name: the confirm closes, nothing deleted.
    #[test]
    fn delete_confirm_closes_when_the_loaded_name_changes() {
        let (temp, mut rig) = low_rig();
        let gate = super::Gate::on(&mut rig.app, false);
        super::save_as_in_field(&mut rig.app, "Kick");
        gate.entered();
        ask(&mut rig);
        assert_eq!(rig.app.delete_confirm().map(|a| &*a.name), Some(LOW));
        gate.release();
        let mut ticks = 0;
        while rig.app.preset_label() != "Kick" && ticks < 10_000 {
            std::thread::sleep(Duration::from_millis(1));
            rig.app.update(Message::Tick(Instant::now()));
            ticks += 1;
        }
        assert_eq!(rig.app.preset_label(), "Kick", "the save applied");
        assert!(!open(&rig), "closed");
        assert!(low_there(&temp));
    }

    /// E-8 (L20 – L22 do not show; the approach's "message, entry and about above it are inert
    /// while it shows"): with the block open, every input — moves, presses on the ground and on
    /// `Help`, keys, the wheel — publishes nothing but the confirm's own choices; a press on
    /// `Help` cancels and opens no menu, so the About view cannot open; no field opens, no message
    /// shows.
    #[test]
    fn layers_above_the_confirm_take_nothing() {
        let (_temp, mut rig) = low_rig();
        ask(&mut rig);
        let p = parts(&rig);
        let ground = Point::new(p.cancel.x - 3.0, p.cancel.center_y());
        let moved = |p: Point| Event::Mouse(mouse::Event::CursorMoved { position: p });
        let left = mouse::Button::Left;
        let delta = mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 };
        let events = [
            moved(ground),
            Event::Mouse(mouse::Event::ButtonPressed(left)),
            Event::Mouse(mouse::Event::ButtonReleased(left)),
            moved(item(SAVE)),
            char_key("a", keyboard::Modifiers::empty()),
            key_event(key::Named::Tab),
            key_event(key::Named::Delete),
            Event::Mouse(mouse::Event::WheelScrolled { delta }),
            moved(item(crate::bar::layout::HELP)),
            Event::Mouse(mouse::Event::ButtonPressed(left)),
            Event::Mouse(mouse::Event::ButtonReleased(left)),
        ];
        let mut published = Vec::new();
        for e in events {
            if let Event::Mouse(mouse::Event::CursorMoved { position }) = e {
                rig.cursor = mouse::Cursor::Available(position);
            }
            published.extend(rig.send_event_seen(e));
        }
        let others: Vec<_> = (published.iter())
            .filter(|m| !matches!(m, Message::Confirm(_)))
            .collect();
        assert_eq!(others, Vec::<&Message>::new(), "only the confirm publishes");
        let chosen: Vec<_> = (published.iter())
            .filter_map(|m| match m {
                Message::Confirm(Chosen { choice, .. }) => Some(*choice),
                _ => None,
            })
            .collect();
        assert_eq!(chosen, [Button::Cancel], "the press on Help cancels");
        assert!(!open(&rig));
        assert!(rig.app.context_menu().current().is_none(), "no Help menu");
        assert!(rig.app.about().is_none());
        assert!(rig.app.entry().is_none() && rig.app.save_field().is_none());
        assert_eq!(rig.app.failure(), None);
    }

    /// Review N8: a key held through the confirm stays harmless. `Delete` pressed while the block
    /// shows (taken), a press outside cancelling, then the held key's X11 auto-repeat — its
    /// release and press in one batch — and a press iced marks repeated: the two selected bands
    /// stay. A fresh `Delete` afterwards removes them (the key acts once nothing is open).
    #[test]
    fn delete_key_held_through_a_cancel_removes_no_band() {
        let (_temp, mut rig) = low_rig();
        ask(&mut rig);
        let before = bands(&rig);
        key(&mut rig, key::Named::Delete);
        let ground = empty_ground(&rig);
        at(&mut rig, ground);
        rig.press();
        assert!(!open(&rig));
        rig.release();
        assert_eq!(bands(&rig), before, "the press was consumed");
        let repeat = [
            key_released(key::Named::Delete),
            key_event(key::Named::Delete),
        ];
        batch(&mut rig, &repeat);
        let k = keyboard::Key::Named(key::Named::Delete);
        rig.send_event(Event::Keyboard(keyboard::Event::KeyPressed {
            key: k.clone(),
            modified_key: k,
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
            repeat: true,
        }));
        assert_eq!(bands(&rig), before, "the held key removes no band");
        rig.send_event(key_released(key::Named::Delete));
        std::thread::sleep(crate::keys::AUTOREPEAT_PAIR_GAP * 2);
        key(&mut rig, key::Named::Delete);
        assert!(
            rig.app.state().used_bands().is_empty(),
            "a fresh Delete acts"
        );
    }

    /// The list opened by a press on the name and released there.
    fn open_list(rig: &mut Rig) {
        at(rig, item(Content::PresetName));
        rig.press();
        rig.release();
        let open = rig.app.context_menu().current();
        assert!(
            open.is_some_and(|o| o.target == Target::Presets),
            "the list"
        );
    }

    /// The open list's row `label`, where its layer places it.
    fn row_rect(rig: &Rig, label: &str) -> Rectangle {
        let app = &rig.app;
        let rows = app.listed().rows();
        let row = rows.iter().position(|r| r.label() == Some(label));
        let row = row.unwrap_or_else(|| panic!("no row {label}: {rows:?}"));
        let tagged = Some(app.listed().tagged_row());
        let laid = context::Laid::presets(&rows, &Regions::PRODUCT, REFERENCE_SIZE, tagged);
        let place = context::place_in_app(app, &laid, None, REFERENCE_SIZE);
        place.row_rect(&laid, row).expect("the row is in a column")
    }

    /// Answers 1: a double-click on the list's `Delete` row never deletes. The second press fed
    /// in one batch with the choosing release (review N8) reaches the tree in which the list is
    /// still open: nothing beneath acts, nothing is deleted; fed apart, it lands outside the
    /// block, cancels and is consumed.
    #[test]
    fn a_double_click_on_the_delete_row_deletes_nothing() {
        let (temp, mut rig) = low_rig();
        let left = mouse::Button::Left;
        let before = bands(&rig);
        open_list(&mut rig);
        let row = row_rect(&rig, "Delete").center();
        at(&mut rig, row);
        rig.press();
        let pair = [
            Event::Mouse(mouse::Event::ButtonReleased(left)),
            Event::Mouse(mouse::Event::ButtonPressed(left)),
        ];
        batch(&mut rig, &pair);
        assert!(
            open(&rig),
            "one batch: the row's release opened the confirm"
        );
        rig.release();
        assert!(open(&rig), "one batch: still open after the second release");
        assert!(low_there(&temp), "one batch: nothing deleted");
        assert_eq!(bands(&rig), before, "one batch: nothing beneath acts");
        key(&mut rig, key::Named::Escape);
        assert!(!open(&rig), "Escape cancels");

        open_list(&mut rig);
        at(&mut rig, row);
        rig.press();
        rig.release();
        assert!(open(&rig), "the row's release opens the confirm");
        rig.press();
        assert!(!open(&rig), "apart: the second press cancels");
        rig.release();
        assert!(low_there(&temp), "apart: nothing deleted");
        assert_eq!(bands(&rig), before, "apart: nothing beneath acts");
        assert_eq!(rig.mock.calls(), [], "no host call");
    }

    /// E-9, E-12 through the list and the block: `Delete` chosen on the row, then on the block —
    /// `Low.json` removed, the name `Low` kept in the modified tone (dimmed), no message, no undo
    /// state, no host call, the block gone.
    #[test]
    fn delete_through_the_confirm_dims_the_name() {
        let (temp, mut rig) = low_rig();
        let depth = rig.app.state().undo.past.len();
        assert!(
            !rig.app.state().undo.differs_from_preset(),
            "Low at the normal tone"
        );
        open_list(&mut rig);
        let row = row_rect(&rig, "Delete").center();
        click(&mut rig, row);
        assert!(open(&rig));
        let p = parts(&rig);
        click(&mut rig, p.delete.center());
        assert!(!open(&rig));
        assert_eq!(names(&temp), ["High.json"]);
        assert_eq!(rig.app.preset_label(), LOW);
        assert!(rig.app.state().undo.differs_from_preset(), "dimmed");
        assert_eq!(rig.app.failure(), None, "no message");
        assert_eq!(rig.app.state().undo.past.len(), depth, "no undo state");
        assert_eq!(rig.mock.calls(), [], "no host call");
    }

    /// Review B3 through the block: a save still writing after the wait — `Delete` on the block
    /// touches nothing and the delete-failed message shows; the block is gone.
    #[test]
    fn delete_refused_while_a_save_still_writes_says_so() {
        let (temp, mut rig) = low_rig();
        let gate = super::Gate::on(&mut rig.app, false);
        rig.app.set_save_wait(Duration::from_millis(50));
        edit(&mut rig.app);
        rig.app.update(Message::SavePreset);
        gate.entered();
        let on_disk = std::fs::read(temp.store.dir().join("Low.json")).expect("reads");
        ask(&mut rig);
        let p = parts(&rig);
        click(&mut rig, p.delete.center());
        assert!(!open(&rig), "closed");
        assert_eq!(rig.app.failure(), Some(Failure::DeleteFailed));
        let now = std::fs::read(temp.store.dir().join("Low.json")).expect("reads");
        assert_eq!(now, on_disk, "untouched");
        gate.release();
        rig.app.set_save_wait(Duration::from_secs(10));
        rig.app.settle_saves();
        assert_eq!(names(&temp), ["High.json", "Low.json"]);
    }

    /// A failure message arriving while the confirm shows closes it, as by `Cancel`: a save of
    /// `Low` still writing when the confirm opens fails at a later frame tick — in that tick's
    /// update the confirm closes (the next frame draws no block) and the save-failed message
    /// shows; nothing is deleted.
    #[test]
    fn a_save_failing_while_the_confirm_shows_closes_it() {
        let (temp, mut rig) = low_rig();
        let gate = super::Gate::on(&mut rig.app, true);
        edit(&mut rig.app);
        rig.app.update(Message::SavePreset);
        gate.entered();
        ask(&mut rig);
        let p = parts(&rig);
        assert!(drawn(&mut rig, &p), "the block shows");
        assert_eq!(rig.app.failure(), None, "no message with the confirm open");
        let calls = rig.mock.calls().len();
        gate.release();
        let mut ticks = 0;
        while rig.app.failure().is_none() && ticks < 10_000 {
            std::thread::sleep(Duration::from_millis(1));
            rig.app.update(Message::Tick(Instant::now()));
            ticks += 1;
        }
        assert_eq!(
            rig.app.failure(),
            Some(Failure::SaveFailed),
            "the save failed"
        );
        assert!(!open(&rig), "closed in the same update");
        assert!(!drawn(&mut rig, &p), "no block in that frame");
        assert!(low_there(&temp), "nothing deleted");
        assert_eq!(names(&temp), ["High.json", "Low.json"]);
        assert_eq!(
            rig.mock.calls().len(),
            calls,
            "no host call since the confirm opened"
        );
    }

    /// E-12 (with E-2): after a delete through the block, the list opened again holds no `Low`,
    /// no row checked, and `Rename` and `Delete` greyed with `Set as default`; `Save` and
    /// `Save as` enabled.
    #[test]
    fn the_delete_row_is_greyed_after_a_delete() {
        let (_temp, mut rig) = low_rig();
        open_list(&mut rig);
        let rows = rig.app.listed().rows();
        let enabled = |rows: &[context::Row], label: &str| {
            let row = rows.iter().find(|r| r.label() == Some(label));
            row.map(|r| r.command().is_some())
        };
        assert_eq!(enabled(&rows, "Delete"), Some(true), "before: enabled");
        let row = row_rect(&rig, "Delete").center();
        click(&mut rig, row);
        let p = parts(&rig);
        click(&mut rig, p.delete.center());
        open_list(&mut rig);
        let rows = rig.app.listed().rows();
        assert_eq!(enabled(&rows, LOW), None, "no Low row");
        let checked = rows
            .iter()
            .any(|r| matches!(r, context::Row::Action { checked: true, .. }));
        assert!(!checked, "no row checked");
        for (label, want) in [
            ("Save", true),
            ("Save as", true),
            ("Set as default", false),
            ("Rename", false),
            ("Delete", false),
        ] {
            assert_eq!(enabled(&rows, label), Some(want), "{label}");
        }
    }
}

/// A load writes the preset's dynamics (#48): a static preset switches a dynamic band off inside
/// the load's one bracketed set of host writes and one undo state, which Undo takes back whole;
/// a preset holding a dynamic band switches it on with its values.
mod dynamics_load {
    use super::*;
    use crate::backend::ParamValue;
    use crate::backend::params::BandDynamics;
    use crate::preset::tests::dynamics_section::{band3_dynamics, dynamic_preset};

    const DYN: &str = "Dyn";

    #[test]
    fn a_load_writes_the_presets_dynamics_in_its_one_gesture() {
        let b3 = BandId::new(2).expect("band id");
        let dynamic = ParamId::Band(b3, BandParam::Dynamic);
        let temp = stocked();
        temp.store.save(DYN, &dynamic_preset()).expect("save");
        // The start with band 3 a dynamic Bell (`Low` uses band 1 only).
        let mut first = start();
        first.bands[2] = BandSlot {
            used: true,
            params: BandParams::default_for(Shape::Bell),
            solo: false,
        };
        first.dynamics[2] = band3_dynamics();
        let mock = Arc::new(MockBackend::new(first.clone()));
        let backend: Arc<dyn ParamBackend> = mock.clone();
        let mut app = SauceApp::new(backend).with_presets(temp.store.clone());
        mock.clear_calls();
        // Where `call` is in the log, after the log's first `from` calls.
        let at = |call: Call, from: usize| {
            let calls = mock.calls();
            let i = calls[from..].iter().position(|&c| c == call);
            i.map(|i| i + from)
                .unwrap_or_else(|| panic!("{call:?} in {calls:?}"))
        };

        let before = mock.newest_set();
        app.load_named(LOW);
        let off = at(Call::Set(dynamic, ParamValue::Bool(false)), 0);
        assert!(at(Call::Begin(dynamic), 0) < off && off < at(Call::End(dynamic), 0));
        assert_eq!(mock.newest_set(), before + 1, "one bracketed set");
        mock.assert_bracketed();
        assert_eq!(app.state.undo.past.len(), 1, "one undo state");
        assert_eq!(app.state.snapshot.dynamics[2], BandDynamics::default());
        assert_eq!(mock.snapshot(), app.state.snapshot);

        app.update(Message::Undo);
        assert_eq!(app.state.snapshot, first, "Undo: band 3 dynamic again");
        assert_eq!(mock.snapshot().dynamics[2], band3_dynamics());
        assert!(app.state.undo.past.is_empty());

        app.update(Message::Redo);
        assert_eq!(mock.snapshot().dynamics[2], BandDynamics::default());
        let from = mock.calls().len();
        app.load_named(DYN);
        let on = at(Call::Set(dynamic, ParamValue::Bool(true)), from);
        assert!(at(Call::Begin(dynamic), from) < on && on < at(Call::End(dynamic), from));
        assert_eq!(app.state.snapshot.dynamics[2], band3_dynamics());
        assert_eq!(mock.snapshot(), app.state.snapshot);
        assert!(holds(&temp, &app, DYN));
        mock.assert_bracketed();
    }
}
