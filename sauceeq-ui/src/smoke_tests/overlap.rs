//! Issue #34 through iced on the product rig: while one press is held, a second input (another
//! button, a shortcut, the wheel) acts on the held press's target or does nothing; it never
//! reaches a different control, and the shortcuts act on the settled values.

use std::time::{Duration, Instant};

use iced::keyboard::{self, Key, Modifiers, key, key::Code};
use sauceeq_dsp::band::BandId;

use super::context_menu::{dot, open};
use super::*;
use crate::backend::OutputParam;
use crate::bar::layout::{Content, Readout};
use crate::panel::{KnobId, PanelButton};
use crate::param_display::input::Target;
use crate::param_display::layout::Field;

// ---- Helpers ----

/// A press of Ctrl (the command key) + the key printing `printed` at `at`, through the tree.
fn ctrl_key(rig: &mut Rig, printed: &str, at: Code) {
    let k = Key::Character(printed.into());
    rig.send_event(Event::Keyboard(keyboard::Event::KeyPressed {
        key: k.clone(),
        modified_key: k,
        physical_key: key::Physical::Code(at),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::COMMAND,
        text: None,
        repeat: false,
    }));
}

fn select_all(rig: &mut Rig) {
    ctrl_key(rig, "a", Code::KeyA);
}

fn copy(rig: &mut Rig) {
    ctrl_key(rig, "c", Code::KeyC);
}

/// The shell's report of the held modifiers.
fn held(rig: &mut Rig, m: Modifiers) {
    rig.send_event(Event::Keyboard(keyboard::Event::ModifiersChanged(m)));
}

fn right(pressed: bool) -> mouse::Event {
    let b = mouse::Button::Right;
    match pressed {
        true => mouse::Event::ButtonPressed(b),
        false => mouse::Event::ButtonReleased(b),
    }
}

/// One wheel notch up.
const NOTCH_UP: mouse::Event = mouse::Event::WheelScrolled {
    delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
};

/// The pointer leaves the window: `CursorLeft`, the cursor gone before its update.
fn leave(rig: &mut Rig) {
    rig.cursor = mouse::Cursor::Unavailable;
    rig.send_event(Event::Mouse(mouse::Event::CursorLeft));
}

/// The parameter box's `target` cell centre on the box shown now.
fn cell(rig: &Rig, target: Target) -> (f32, f32) {
    let model = rig.app.param_display().expect("the box shown");
    let placed = crate::param_display::geometry(&model, REFERENCE_SIZE);
    let c = (placed.targets.iter())
        .find(|a| a.target == target)
        .unwrap_or_else(|| panic!("{target:?} on the box"))
        .rect()
        .center();
    (c.x, c.y)
}

/// Bells at `bands` (frequency, gain), Q 1, in bands 1, 2, …, on the product rig; `output_db`
/// the output gain.
fn bells(bands: &[(f64, f64)], output_db: f64) -> Rig {
    let mut snapshot = EqSnapshot::default();
    for (slot, &(freq_hz, gain_db)) in bands.iter().enumerate() {
        let params = BandParams {
            freq_hz,
            gain_db,
            ..BandParams::default()
        };
        let (used, solo) = (true, false);
        snapshot.bands[slot] = BandSlot { used, params, solo };
    }
    snapshot.output.gain_db = output_db;
    Rig::product_with(snapshot)
}

fn band_param(id: BandId, p: BandParam) -> ParamId {
    ParamId::Band(id, p)
}

const OUTPUT_GAIN: ParamId = ParamId::Output(OutputParam::Gain);

fn count(calls: &[Call], want: Call) -> usize {
    calls.iter().filter(|&&c| c == want).count()
}

fn selection(rig: &Rig) -> Vec<BandId> {
    rig.app.state().selection.bands().to_vec()
}

/// The box's opacity, `None` with no box shown.
fn box_alpha(rig: &Rig) -> Option<f32> {
    rig.app.param_display().map(|m| m.alpha)
}

// ---- 1: a left drag past a right press held on the box ----

/// A Bell 1 kHz 0 dB (band 1) and a Bell 8 kHz +6 dB (band 2); the box of band 2 shown, the
/// pointer on its frequency value, a right press there held when `hold_right`; the pointer onto
/// band 1's dot, a left press, four moves of 10 px right. Returns the rig, band 1, the calls
/// since the left press and the right press's calls.
fn drag_past_the_box(hold_right: bool) -> (Rig, BandId, Vec<Call>, Vec<Call>) {
    let mut rig = bells(&[(1000.0, 0.0), (8000.0, 6.0)], 0.0);
    let (b1, on_b1) = dot(&rig, 0);
    let (_, on_b2) = dot(&rig, 1);
    rig.move_to(on_b2.0, on_b2.1);
    let freq = cell(&rig, Target::Value(Field::Freq));
    let model = rig.app.param_display().expect("band 2's box");
    let placed = crate::param_display::geometry(&model, REFERENCE_SIZE);
    let p = placed.placement;
    let bounds = iced::Rectangle::new(Point::new(p.x0, p.top), Size::new(p.w, p.h));
    assert!(
        !bounds.contains(Point::new(on_b1.0, on_b1.1)),
        "band 1's dot lies off band 2's box"
    );
    rig.move_to(freq.0, freq.1);
    rig.mock.clear_calls();
    if hold_right {
        rig.send(right(true));
        assert!(!rig.app.context_menu().is_open(), "the box opens no menu");
    }
    let right_calls = rig.mock.calls();
    rig.mock.clear_calls();
    rig.move_to(on_b1.0, on_b1.1);
    rig.press();
    for dx in [10.0, 20.0, 30.0, 40.0] {
        rig.move_to(on_b1.0 + dx, on_b1.1);
    }
    let calls = rig.mock.calls();
    (rig, b1, calls, right_calls)
}

#[test]
fn row_34_1_a_left_drag_past_a_right_press_held_on_the_box_moves_its_band() {
    let (mut control, b1, control_calls, _) = drag_past_the_box(false);
    let want_hz = control.app.state().snapshot.band(b1).params.freq_hz;
    let held = control.mock.calls().len();
    control.release();
    let control_end = control.mock.calls()[held..].to_vec();
    assert!(want_hz > 1100.0, "the control drag moved band 1: {want_hz}");
    let (mut rig, b1, calls, right_calls) = drag_past_the_box(true);
    assert!(right_calls.is_empty(), "the right press: no call");
    let freq = band_param(b1, BandParam::Freq);
    let sets = |c: &[Call]| {
        (c.iter())
            .filter(|c| matches!(c, Call::Set(p, _) if *p == freq))
            .count()
    };
    assert_eq!(sets(&calls), 4, "a Set(Freq) per move: {calls:?}");
    assert_eq!(sets(&control_calls), 4, "the control's: {control_calls:?}");
    let got = rig.app.state().snapshot.band(b1).params.freq_hz;
    assert_eq!(got, want_hz, "the drag's own value at 40 px");
    let before = rig.mock.calls();
    rig.send(right(false));
    assert_eq!(rig.mock.calls(), before, "the right release: no call");
    assert!(!rig.app.context_menu().is_open(), "no menu");
    rig.release();
    let calls = rig.mock.calls();
    // The drag's one gesture ends: the control's own ends (its frequency and gain).
    assert!(control_end.contains(&Call::End(freq)), "{control_end:?}");
    assert_eq!(calls[before.len()..], control_end, "the drag's End");
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 1, "one undo state");
}

// ---- 2: a right press during an output-gain drag ----

#[test]
fn row_34_2_a_right_press_during_an_output_gain_drag_goes_nowhere() {
    let mut rig = bells(&[(1000.0, 0.0)], 0.0);
    let (b1, on_dot) = dot(&rig, 0);
    let at = bar_point(&rig, Content::Readout(Readout::OutputGain));
    rig.move_to(at.0, at.1);
    rig.press();
    rig.move_to(at.0, at.1 - 10.0);
    rig.move_to(at.0, at.1 - 20.0);
    assert!(
        rig.mock.calls().contains(&Call::Begin(OUTPUT_GAIN)),
        "the drag started"
    );
    rig.move_to(on_dot.0, on_dot.1);
    let sel = selection(&rig);
    let before = rig.mock.calls();
    rig.send(right(true));
    assert!(!rig.app.context_menu().is_open(), "no menu");
    assert_eq!(open(&rig), None);
    assert_eq!(selection(&rig), sel, "selection unchanged");
    assert!(!selection(&rig).contains(&b1));
    assert_eq!(rig.mock.calls(), before, "the right press: no call");
    rig.send(right(false));
    assert!(!rig.app.context_menu().is_open(), "the release: no menu");
    assert_eq!(rig.mock.calls(), before, "the right release: nothing");
    rig.release();
    let calls = rig.mock.calls();
    assert_eq!(calls[before.len()..], [Call::End(OUTPUT_GAIN)], "one End");
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 1, "one undo state");
}

// ---- 3: Ctrl+A while a press is held ----

/// Bells at 1 kHz (Q `q1`) and 8 kHz, band 1 selected by a click on its dot.
fn two_bells_first_selected(q1: f64) -> (Rig, BandId) {
    let mut snapshot = EqSnapshot::default();
    for (slot, (freq_hz, gain_db, q)) in [(1000.0, 0.0, q1), (8000.0, 6.0, 1.0)]
        .into_iter()
        .enumerate()
    {
        let params = BandParams {
            freq_hz,
            gain_db,
            q,
            ..BandParams::default()
        };
        let (used, solo) = (true, false);
        snapshot.bands[slot] = BandSlot { used, params, solo };
    }
    let mut rig = Rig::product_with(snapshot);
    let (b1, on) = dot(&rig, 0);
    click_dot(&mut rig, on);
    assert_eq!(selection(&rig), [b1], "band 1 selected");
    (rig, b1)
}

/// Ctrl+A with the press `held` (it sets the press up and returns the point to release at):
/// nothing; after the release Ctrl+A selects both bands.
fn select_all_during(what: &str, q1: f64, held: impl Fn(&mut Rig) -> (f32, f32)) {
    let (mut rig, b1) = two_bells_first_selected(q1);
    let at = held(&mut rig);
    select_all(&mut rig);
    assert_eq!(selection(&rig), [b1], "{what}: Ctrl+A did nothing");
    rig.move_to(at.0, at.1);
    rig.release();
    select_all(&mut rig);
    let all = rig.app.state().used_bands();
    assert_eq!(all.len(), 2);
    assert_eq!(
        selection(&rig),
        all,
        "{what}: after the release Ctrl+A selects all"
    );
    rig.mock.assert_bracketed();
}

/// Band 1's box shown (its dot hovered), its gain value pressed and dragged 20 px up.
fn box_gain_drag(rig: &mut Rig) -> (f32, f32) {
    let (_, on) = dot(rig, 0);
    rig.move_to(on.0, on.1);
    let (x, y) = cell(rig, Target::Value(Field::Gain));
    rig.move_to(x, y);
    let gain = rig.app.state().snapshot.bands[0].params.gain_db;
    rig.press();
    rig.move_to(x, y - 10.0);
    rig.move_to(x, y - 20.0);
    let now = rig.app.state().snapshot.bands[0].params.gain_db;
    assert!(now > gain, "the box drag started: {gain} → {now}");
    (x, y - 20.0)
}

/// Band 1's box shown, its Q value (at its top, 40) pressed and dragged 20 px up: the box's
/// value drag is open and has changed nothing, so no host gesture is open yet.
fn box_q_drag_at_its_end(rig: &mut Rig) -> (f32, f32) {
    let (_, on) = dot(rig, 0);
    rig.move_to(on.0, on.1);
    let (x, y) = cell(rig, Target::Value(Field::Q));
    rig.move_to(x, y);
    rig.mock.clear_calls();
    rig.press();
    rig.move_to(x, y - 10.0);
    rig.move_to(x, y - 20.0);
    assert_eq!(
        rig.app.state().snapshot.bands[0].params.q,
        40.0,
        "Q at its top"
    );
    assert_eq!(rig.mock.calls(), [], "no host gesture yet");
    (x, y - 20.0)
}

/// The output-gain text pressed and dragged 20 px up.
fn bar_gain_drag(rig: &mut Rig) -> (f32, f32) {
    let (x, y) = bar_point(rig, Content::Readout(Readout::OutputGain));
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 10.0);
    rig.move_to(x, y - 20.0);
    assert!(rig.mock.calls().contains(&Call::Begin(OUTPUT_GAIN)));
    (x, y - 20.0)
}

/// The panel's GAIN knob pressed and turned 20 px up.
fn knob_turn(rig: &mut Rig) -> (f32, f32) {
    let c = knob_centre(rig, KnobId::Gain);
    rig.move_to(c.x, c.y);
    let gain = rig.app.state().snapshot.bands[0].params.gain_db;
    rig.press();
    rig.move_to(c.x, c.y - 10.0);
    rig.move_to(c.x, c.y - 20.0);
    let now = rig.app.state().snapshot.bands[0].params.gain_db;
    assert!(now > gain, "the knob turned: {gain} → {now}");
    (c.x, c.y - 20.0)
}

#[test]
fn row_34_3_ctrl_a_during_a_held_press_does_nothing() {
    select_all_during("box value drag", 1.0, box_gain_drag);
    select_all_during("box value drag at its end", 40.0, box_q_drag_at_its_end);
    select_all_during("output-gain drag", 1.0, bar_gain_drag);
    select_all_during("panel knob turn", 1.0, knob_turn);
}

// ---- 4: Ctrl+C copies the settled values ----

#[test]
fn row_34_4a_ctrl_c_during_a_held_bypass_copies_the_band_enabled() {
    let mut rig = rig_selected_by(Rig::product_with, &[BandParams::default()]);
    let id = rig.app.state().used_bands()[0];
    let at = panel_button(&rig, PanelButton::Bypass);
    rig.move_to(at.0, at.1);
    rig.press();
    let live = rig.app.state().snapshot.band(id).params;
    assert!(!live.enabled, "bypassed while held");
    copy(&mut rig);
    let copied = rig.app.clipboard.bands();
    assert_eq!(copied.len(), 1, "one band copied");
    assert!(
        copied[0].params.enabled,
        "the band from before the press: enabled"
    );
    assert_eq!(
        copied[0],
        crate::clipboard::CopiedBand::from(BandParams::default()),
        "its values before the press"
    );
    rig.release();
    assert!(
        !rig.app.state().snapshot.band(id).params.enabled,
        "the bypass stays"
    );
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 1, "one undo state");
}

#[test]
fn row_34_4b_ctrl_c_during_a_dot_drag_copies_the_values_before_it() {
    let mut rig = bell1_rig_by(Rig::product_with);
    let before = rig.only();
    assert_eq!((before.freq_hz, before.gain_db), (1000.0, 6.0));
    let (x, y) = rig.centre(&before);
    let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x + 20.0, y - 15.0);
    rig.move_to(x + 40.0, y - 30.0);
    let moved = rig.only();
    assert!(moved.freq_hz > 1000.0 && moved.gain_db > 6.0, "{moved:?}");
    copy(&mut rig);
    let copied = rig.app.clipboard.bands();
    assert_eq!(copied.len(), 1, "the selected band");
    assert_eq!(copied[0].params.freq_hz, 1000.0);
    assert_eq!(copied[0].params.gain_db, 6.0);
    assert_eq!(copied[0].params.q, before.q, "Q as before");
    assert_eq!(copied[0], crate::clipboard::CopiedBand::from(before));
    assert_eq!(rig.only(), moved, "the drag is untouched");
    let calls = rig.mock.calls().len();
    rig.move_to(x + 50.0, y - 30.0);
    assert!(rig.mock.calls().len() > calls, "a further move sets values");
    assert!(rig.only().freq_hz > moved.freq_hz);
    rig.release();
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 1, "one undo state");
    // (d) Nothing held: the live values.
    copy(&mut rig);
    assert_eq!(
        rig.app.clipboard.bands(),
        [crate::clipboard::CopiedBand::from(rig.only())],
        "the live values"
    );
}

#[test]
fn row_34_4c_ctrl_c_during_a_creation_drag_copies_nothing_new() {
    // A Bell at 100 Hz 0 dB keeps the summed curve flat at 1 kHz; it is copied first.
    let mut rig = bells(&[(100.0, 0.0)], 0.0);
    let (b1, on) = dot(&rig, 0);
    click_dot(&mut rig, on);
    copy(&mut rig);
    let first = rig.app.clipboard.bands();
    assert_eq!(
        first,
        [crate::clipboard::CopiedBand::from(
            rig.app.state().snapshot.band(b1).params
        )]
    );
    let (x, y) = rig.spot(1000.0, 0.0);
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 30.0);
    rig.move_to(x, y - 60.0);
    let used = rig.app.state().used_bands();
    assert_eq!(used.len(), 2, "held: the band exists");
    let new = *used.iter().find(|&&b| b != b1).expect("the new band");
    assert_eq!(selection(&rig), [new], "the new band selected");
    copy(&mut rig);
    assert_eq!(rig.app.clipboard.bands(), first, "the clipboard unchanged");
    rig.release();
    assert_eq!(rig.app.state().used_bands().len(), 2);
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 1, "one undo state");
}

// ---- 5: a held Ctrl+click on the output gain ----

#[test]
fn row_34_5_a_held_ctrl_click_on_the_output_gain_holds_the_pointer() {
    let mut rig = bells(&[(1000.0, 0.0)], 3.0);
    let (b1, on_dot) = dot(&rig, 0);
    let band = rig.app.state().snapshot.band(b1).params;
    let at = bar_point(&rig, Content::Readout(Readout::OutputGain));
    rig.move_to(at.0, at.1);
    held(&mut rig, Modifiers::COMMAND);
    rig.mock.clear_calls();
    rig.press();
    let reset = [
        Call::Begin(OUTPUT_GAIN),
        Call::Set(OUTPUT_GAIN, ParamValue::Float(0.0)),
        Call::End(OUTPUT_GAIN),
    ];
    assert_eq!(rig.mock.calls(), reset, "the reset, once, bracketed");
    let hover = rig.app.state().hover;
    rig.move_to(on_dot.0, on_dot.1);
    assert_eq!(rig.app.state().hover, hover, "the move: hover unchanged");
    rig.send(NOTCH_UP);
    assert_eq!(
        rig.app.state().snapshot.band(b1).params,
        band,
        "the wheel: the band unchanged"
    );
    assert_eq!(rig.mock.calls(), reset, "the wheel: no call");
    rig.release();
    assert_eq!(rig.mock.calls(), reset, "the release: nothing more");
    held(&mut rig, Modifiers::empty());
    assert_eq!(undo_depth(&rig), 1, "the reset's one undo state");
}

// ---- 6: a box press held outside the window ----

/// After `held`'s press and a leave (then a move to the point `held` returns, outside the window,
/// as a held button's grab keeps reporting), ticks at +1300 and +3000 ms show the box at α 1; the
/// release, then ticks: α 1 at +1064 ms after the first frame, gone at +1265 ms.
fn box_held_outside(what: &str, held: impl Fn(&mut Rig) -> Option<(f32, f32)>) {
    let (mut rig, _, on) = rig_with_bell_by(Rig::product_with, 0.0);
    rig.move_to(on.0, on.1);
    let outside = held(&mut rig);
    leave(&mut rig);
    if let Some((x, y)) = outside {
        rig.move_to(x, y);
    }
    let t0 = Instant::now();
    for ms in [0, 1300, 3000] {
        tick(&mut rig, t0, ms);
        assert_eq!(
            box_alpha(&rig),
            Some(1.0),
            "{what}: {ms} ms after the leave"
        );
    }
    rig.send(mouse::Event::ButtonReleased(mouse::Button::Left));
    let t1 = 3100;
    tick(&mut rig, t0, t1);
    tick(&mut rig, t0, t1 + 1064);
    assert_eq!(
        box_alpha(&rig),
        Some(1.0),
        "{what}: 1064 ms after the release"
    );
    tick(&mut rig, t0, t1 + 1265);
    assert_eq!(box_alpha(&rig), None, "{what}: 1265 ms after the release");
    rig.mock.assert_bracketed();
}

#[test]
fn row_34_6_the_box_stays_while_its_press_is_held_outside() {
    box_held_outside("gain value drag", |rig| {
        let (x, y) = cell(rig, Target::Value(Field::Gain));
        rig.move_to(x, y);
        rig.press();
        rig.move_to(x, y - 10.0);
        rig.move_to(x, y - 20.0);
        assert!(rig.only().gain_db > 0.0, "the drag started");
        None
    });
    // The value drag goes on past the window's top edge after the leave.
    box_held_outside("gain value drag, moved outside", |rig| {
        let (x, y) = cell(rig, Target::Value(Field::Gain));
        rig.move_to(x, y);
        rig.press();
        rig.move_to(x, y - 10.0);
        assert!(rig.only().gain_db > 0.0, "the drag started");
        Some((x, -40.0))
    });
    box_held_outside("🎧", |rig| {
        let (x, y) = cell(rig, Target::Solo);
        rig.move_to(x, y);
        rig.press();
        assert!(rig.mock.snapshot().bands[0].solo, "soloed");
        None
    });
}

// ---- 7: a wheel notch during a Ctrl dot drag ----

/// A Bell 1 kHz Q 1.0, its dot pressed with `mods` and dragged 10 px right; the rig, its id.
fn dot_drag_with(mods: Modifiers) -> (Rig, BandId) {
    let (mut rig, band, (x, y)) = rig_with_bell_by(Rig::product_with, 0.0);
    assert_eq!(band.q, 1.0);
    let id = rig.app.state().used_bands()[0];
    held(&mut rig, mods);
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x + 5.0, y);
    rig.move_to(x + 10.0, y);
    assert!(
        rig.only().freq_hz != 1000.0 || mods.command(),
        "the drag started"
    );
    (rig, id)
}

#[test]
fn row_34_7_a_ctrl_notch_during_a_ctrl_drag_scales_q() {
    let (mut rig, id) = dot_drag_with(Modifiers::COMMAND);
    assert_eq!(rig.only().q, 1.0, "the drag: Q unchanged");
    rig.send(NOTCH_UP);
    let q = rig.only().q;
    assert!((q - 1.029951).abs() < 1e-6, "one Ctrl notch: Q {q}");
    std::thread::sleep(Duration::from_millis(50));
    rig.send(NOTCH_UP);
    let q = rig.only().q;
    assert!((q - 1.060799).abs() < 1e-6, "two, 50 ms apart: Q {q}");
    rig.release();
    held(&mut rig, Modifiers::empty());
    let calls = rig.mock.calls();
    let qp = band_param(id, BandParam::Q);
    assert_eq!(count(&calls, Call::Begin(qp)), 1, "Q begun once: {calls:?}");
    assert_eq!(count(&calls, Call::End(qp)), 1, "Q ended once");
    let last_q = calls.iter().rposition(|c| *c == Call::End(qp));
    assert_eq!(
        last_q,
        calls.iter().rposition(|c| matches!(c, Call::End(_))),
        "at the release"
    );
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 1, "one undo state");
}

#[test]
fn row_34_7_a_plain_notch_during_a_plain_drag_scales_q() {
    let (mut rig, _) = dot_drag_with(Modifiers::empty());
    rig.send(NOTCH_UP);
    let q = rig.only().q;
    assert!((q - 1.029951).abs() < 1e-6, "one plain notch: Q {q}");
    rig.release();
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 1, "one undo state");
}
