//! Two resets through the whole app with real iced events: Ctrl+click on the bottom
//! bar's output-gain text resets the output gain to 0 dB (A), and the wheel on the band panel's slope text
//! steps the slope (B); a double-click on a band panel knob resets it (C). Positions come from
//! the bar's and the panel's own geometry at the reference window.

use iced::mouse;
use sauceeq_dsp::band::{BandParams, Shape, Slope};

use super::{Rig, changed_in_box, rig_selected_by, undo_depth};
use crate::app::Message;
use crate::backend::{BandParam, Call, ParamId, ParamValue};
use crate::scenes::REFERENCE_SIZE;

// ---- B: the wheel on the panel's slope text ---------------------------------------------------

/// The centre of the slope cell of the panel `rig` shows (the rig's layout's `Regions::panel_cells`).
pub(crate) fn slope_text(rig: &Rig) -> (f32, f32) {
    use crate::panel::{Model, PanelButton, widget};
    let model = Model::of(rig.app.state()).expect("a panel");
    let regions = rig.app.regions();
    let o = widget::origin(&model, REFERENCE_SIZE, regions).expect("fits");
    let (_, cell) = (regions.panel_cells.iter().copied())
        .find(|(b, _)| *b == PanelButton::Slope)
        .expect("the slope cell");
    let c = cell.rect(o.x, o.y).center();
    (c.x, c.y)
}

/// One wheel event of `y` lines where the pointer is.
pub(crate) fn notch(rig: &mut Rig, y: f32) {
    let delta = mouse::ScrollDelta::Lines { x: 0.0, y };
    rig.send(mouse::Event::WheelScrolled { delta });
}

pub(crate) fn low_cut(slope: Slope) -> BandParams {
    BandParams {
        slope,
        ..BandParams::default_for(Shape::LowCut)
    }
}

/// A selected Low Cut at 12 dB/oct, the pointer on the panel's slope text: a notch up steps to 18,
/// the text redrawn, and one Undo takes it back. Then each notch up steps 18, 24, 30, 36, 48, 72,
/// 96, Brickwall — the slope alone, begin / set / end on it once; up at Brickwall nothing. Down
/// runs the list back to 0 (96 … 12, 6, 0) and down at 0 does nothing. The notches come within
/// the 525 ms window of each other (real iced events, nothing drawn between them): one undo
/// state for the burst (#41), which one Undo takes back.
#[test]
fn the_wheel_on_the_panel_slope_text_steps_a_low_cut_through_the_app() {
    let db = Slope::DbPerOct;
    let cut = low_cut(db(12.0));
    let mut rig = rig_selected_by(Rig::product_with, &[cut]);
    let id = rig.app.state().used_bands()[0];
    let s = ParamId::Band(id, BandParam::Slope);
    let (x, y) = slope_text(&rig);
    rig.move_to(x, y);
    // The draw check renders between two notches, which could part them on a slow machine: it
    // runs on a notch of its own, taken back before the burst.
    let before = rig.frame();
    notch(&mut rig, 1.0);
    assert_eq!((rig.only().slope, undo_depth(&rig)), (db(18.0), 1));
    let text = (x - 41.0) as u32..=(x + 41.0) as u32;
    let rows = (y - 12.0) as u32..=(y + 12.0) as u32;
    let drawn = changed_in_box(&before, &rig.frame(), text, rows);
    assert!(drawn > 0, "\"18\" drawn over \"12\"");
    rig.app.update(Message::Undo);
    let start = (rig.only().slope, undo_depth(&rig));
    assert_eq!(start, (db(12.0), 0), "one Undo, one notch");
    let up = [24.0, 30.0, 36.0, 48.0, 72.0, 96.0].map(db);
    let up = [db(18.0)].into_iter().chain(up).chain([Slope::Brickwall]);
    for (n, want) in up.enumerate() {
        rig.mock.clear_calls();
        notch(&mut rig, 1.0);
        let after = BandParams { slope: want, ..cut };
        assert_eq!(rig.only(), after, "notch {}: the slope alone", n + 1);
        let set = Call::Set(s, ParamValue::Slope(want));
        assert_eq!(rig.mock.calls(), [Call::Begin(s), set, Call::End(s)]);
        assert_eq!(undo_depth(&rig), 1, "notch {}: the burst's state", n + 1);
    }
    rig.mock.clear_calls();
    notch(&mut rig, 1.0);
    assert!(rig.mock.calls().is_empty(), "Brickwall is the top");
    assert_eq!(undo_depth(&rig), 1);
    let down = [96.0, 72.0, 48.0, 36.0, 30.0, 24.0, 18.0, 12.0, 6.0, 0.0].map(db);
    for want in down {
        notch(&mut rig, -1.0);
        assert_eq!(rig.only().slope, want, "down");
    }
    rig.mock.clear_calls();
    notch(&mut rig, -1.0);
    assert!(rig.mock.calls().is_empty(), "0 is the bottom");
    assert_eq!((rig.only().slope, undo_depth(&rig)), (db(0.0), 1));
    assert_eq!(rig.mock.snapshot(), rig.app.state().snapshot);
    assert_eq!(rig.app.state().selection.bands(), &[id], "still selected");
    rig.app.update(Message::Undo);
    assert_eq!(rig.only().slope, db(12.0), "one Undo, the whole burst");
}

// ---- C: a double-click on a band panel knob ---------------------------------------------------

/// The centre of `knob` on the panel `rig` shows (the panel's own placement).
fn knob_centre(rig: &Rig, knob: crate::panel::KnobId) -> (f32, f32) {
    use crate::panel::{Model, widget};
    let model = Model::of(rig.app.state()).expect("a panel");
    let regions = rig.app.regions();
    let o = widget::origin(&model, REFERENCE_SIZE, regions).expect("fits");
    let c = knob.centre_on(o, regions);
    (c.x, c.y)
}

/// A selected Bell at 2 kHz, +6 dB, Q 2.5, through iced: a double-click on each panel knob
/// resets its value on the second press — FREQ 1000 Hz, GAIN 0 dB, Q 1 — as begin / set / end on
/// that parameter once and one undo state, opening no typed field; a second double-click at the
/// default changes nothing (no call, no state). The second press of a double-click held and
/// dragged turns nothing after its reset. Ctrl+click still resets. Undo takes back one reset.
#[test]
fn a_double_click_on_a_panel_knob_resets_it_through_the_app() {
    use crate::panel::KnobId;
    use iced::keyboard::{self, Modifiers};
    let bell = BandParams {
        freq_hz: 2000.0,
        gain_db: 6.0,
        q: 2.5,
        ..BandParams::default_for(Shape::Bell)
    };
    let mut rig = rig_selected_by(Rig::product_with, &[bell]);
    let id = rig.app.state().used_bands()[0];
    let params = |rig: &Rig| rig.app.state().snapshot.band(id).params;
    type Case = (KnobId, BandParam, fn(&BandParams) -> f64, f64);
    let cases: [Case; 3] = [
        (KnobId::Freq, BandParam::Freq, |p| p.freq_hz, 1000.0),
        (KnobId::Gain, BandParam::Gain, |p| p.gain_db, 0.0),
        (KnobId::Q, BandParam::Q, |p| p.q, 1.0),
    ];
    for (n, (knob, param, read, default)) in cases.into_iter().enumerate() {
        let p = ParamId::Band(id, param);
        let (x, y) = knob_centre(&rig, knob);
        rig.move_to(x, y);
        rig.mock.clear_calls();
        rig.double_click();
        assert_eq!(read(&params(&rig)), default, "{knob:?} reset");
        assert_eq!(super::call_kinds(&rig), [(p, 'b'), (p, 's'), (p, 'e')]);
        rig.mock.assert_bracketed();
        assert_eq!(undo_depth(&rig), n + 1, "one undo state");
        assert!(rig.app.entry().is_none(), "no typed field");
        super::past_double_click_window();
        // The panel follows the band's frequency: the knob where it is drawn now.
        let (x, y) = knob_centre(&rig, knob);
        rig.move_to(x, y);
        rig.mock.clear_calls();
        rig.double_click();
        assert!(rig.mock.calls().is_empty(), "{knob:?} at its default");
        assert_eq!(undo_depth(&rig), n + 1);
        super::past_double_click_window();
    }
    assert_eq!((params(&rig).freq_hz, params(&rig).gain_db), (1000.0, 0.0));
    rig.app.update(Message::Undo);
    assert_eq!(params(&rig).q, 2.5, "Undo: one reset back");

    // The second press held and dragged 40 px up: the reset on the press, then no turn.
    let q = ParamId::Band(id, BandParam::Q);
    let (x, y) = knob_centre(&rig, KnobId::Q);
    rig.move_to(x, y);
    rig.mock.clear_calls();
    rig.press();
    rig.release();
    rig.press();
    assert_eq!(params(&rig).q, 1.0, "reset on the second press");
    rig.move_to(x, y - 40.0);
    rig.release();
    assert_eq!(params(&rig).q, 1.0, "the held second press turns nothing");
    assert_eq!(super::call_kinds(&rig), [(q, 'b'), (q, 's'), (q, 'e')]);
    rig.app.update(Message::Undo);
    assert_eq!(params(&rig).q, 2.5);

    // Ctrl+click: still the reset.
    super::past_double_click_window();
    let ctrl = keyboard::Event::ModifiersChanged(Modifiers::COMMAND);
    rig.send_event(iced::Event::Keyboard(ctrl));
    rig.move_to(x, y);
    rig.mock.clear_calls();
    rig.press();
    rig.release();
    assert_eq!(params(&rig).q, 1.0, "Ctrl+click resets");
    assert_eq!(super::call_kinds(&rig), [(q, 'b'), (q, 's'), (q, 'e')]);
}

/// A drag on a panel knob, then a press at once on the same spot (under 500 ms, within 1 px of
/// the drag's press): a fresh press that turns the knob, never a reset — a press that turned a
/// knob starts no double-click. GAIN of a Bell at +6 dB: 30 px up, back down to the press row
/// (the value back at +6 dB, the turn begun), release, press again at once and 20 px up: two
/// turns (begin … end twice), the gain above +6 dB, never 0 dB.
#[test]
fn a_press_at_once_after_a_panel_knob_drag_turns_it_through_the_app() {
    use crate::panel::KnobId;
    let bell = BandParams {
        gain_db: 6.0,
        ..BandParams::default_for(Shape::Bell)
    };
    let mut rig = rig_selected_by(Rig::product_with, &[bell]);
    let id = rig.app.state().used_bands()[0];
    let g = ParamId::Band(id, BandParam::Gain);
    let (x, y) = knob_centre(&rig, KnobId::Gain);
    let start = std::time::Instant::now();
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 30.0);
    rig.move_to(x, y);
    rig.release();
    rig.press();
    rig.move_to(x, y - 20.0);
    rig.release();
    let took = start.elapsed().as_secs_f64() * 1000.0;
    assert!(took < crate::widgets::pairing::DOUBLE_CLICK_MS, "{took} ms");
    let gain = rig.app.state().snapshot.band(id).params.gain_db;
    assert!(gain > 6.0 + 1e-3, "the second press turned it up: {gain}");
    let kinds = super::call_kinds(&rig);
    let begins = kinds.iter().filter(|k| **k == (g, 'b')).count();
    let ends = kinds.iter().filter(|k| **k == (g, 'e')).count();
    assert_eq!((begins, ends), (2, 2), "two turns: {kinds:?}");
    let zero = rig
        .mock
        .calls()
        .iter()
        .any(|c| matches!(c, Call::Set(p, ParamValue::Float(v)) if *p == g && *v == 0.0));
    assert!(!zero, "no reset to 0 dB");
}
