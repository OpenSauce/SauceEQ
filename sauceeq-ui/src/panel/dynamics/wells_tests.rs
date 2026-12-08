//! The section's value wells through the app's messages on the product layout, SauceEQ's own
//! numbers: drag, wheel and fine steps, typed entry, reset, clamps, the order sign, inactive
//! wells, several bands, and the write path's continuing batches.

use std::sync::Arc;

use iced::Size;
use sauceeq_dsp::band::{BandId, BandParams, Shape};

use super::{Input, Well, crossed};
use crate::app::{Message, SauceApp};
use crate::backend::params::{BandDynamics, BandSlot, EqSnapshot};
use crate::backend::{BandParam, Call, MockBackend, ParamId, ParamValue};
use crate::entry::dynamics::Event;
use crate::graph::interaction::{Action, apply};
use crate::regions::Regions;
use crate::widgets::drag_value::Delta;
use crate::widgets::entry_logic::EntryEvent;

const SIZE: Size = Size::new(1312.0, 668.0);
const EPS: f64 = 1e-9;

fn id(i: u8) -> BandId {
    BandId::new(i).expect("band id")
}

/// Every well active: dynamic, Auto off, the detector Free; the rest the defaults.
fn manual() -> BandDynamics {
    BandDynamics {
        on: true,
        auto: false,
        free: true,
        ..BandDynamics::default()
    }
}

/// The app over Bells at 1 kHz in `slots`, each with `d`, the first selected (all of them with
/// `all`).
fn app_of(slots: &[u8], d: BandDynamics, all: bool) -> (SauceApp, MockBackend) {
    let mut snapshot = EqSnapshot::default();
    for &i in slots {
        let params = BandParams {
            shape: Shape::Bell,
            freq_hz: 1000.0,
            gain_db: 3.0,
            ..BandParams::default()
        };
        snapshot.bands[usize::from(i)] = BandSlot {
            used: true,
            params,
            solo: false,
        };
        snapshot.dynamics[usize::from(i)] = d;
    }
    let mock = MockBackend::new(snapshot);
    let mut app = SauceApp::with_regions(Arc::new(mock.clone()), &Regions::PRODUCT);
    app.update(Message::Resized(SIZE));
    let state = app.state_mut();
    state.select_only(id(slots[0]));
    if all {
        slots[1..].iter().for_each(|&i| state.toggle_select(id(i)));
    }
    (app, mock)
}

fn app(d: BandDynamics) -> (SauceApp, MockBackend) {
    app_of(&[2], d, false)
}

fn send(app: &mut SauceApp, well: Well, input: Input) {
    app.update(Message::PanelWell {
        well,
        input,
        size: SIZE,
    });
}

/// A drag of `px` up (Shift iff `fine`): begin, one move, end.
fn drag(app: &mut SauceApp, well: Well, px: f32, fine: bool) {
    send(app, well, Input::Begin);
    let delta = Delta::Pixels { px, dt_s: 0.0 };
    send(app, well, Input::Drag { delta, fine });
    send(app, well, Input::End);
}

fn wheel(app: &mut SauceApp, well: Well, notches: f32, fine: bool) {
    send(app, well, Input::Wheel { notches, fine });
}

fn value(app: &SauceApp, i: u8, well: Well) -> f64 {
    well.get(&app.state().snapshot.dynamics[usize::from(i)])
}

fn depth(app: &SauceApp) -> usize {
    app.state().undo.past.len()
}

fn sets(mock: &MockBackend) -> Vec<(ParamId, ParamValue)> {
    let set = |c: Call| match c {
        Call::Set(p, v) => Some((p, v)),
        _ => None,
    };
    mock.calls().into_iter().filter_map(set).collect()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < EPS
}

/// `steps` applied one after another to `well` from `from`: each `(kind, expected)` lands on
/// `expected`, one undo state each, every host write bracketed.
fn assert_steps(well: Well, from: f64, steps: &[(&str, f64)]) {
    let (mut app, mock) = app(well.with(manual(), from));
    for (n, &(kind, want)) in steps.iter().enumerate() {
        match kind {
            "drag+4" => drag(&mut app, well, 4.0, false),
            "fine+4" => drag(&mut app, well, 4.0, true),
            "notch" => wheel(&mut app, well, 1.0, false),
            "fine-notch" => wheel(&mut app, well, 1.0, true),
            "drag+10" => drag(&mut app, well, 10.0, false),
            "drag-20" => drag(&mut app, well, -20.0, false),
            _ => unreachable!("{kind}"),
        }
        let got = value(&app, 2, well);
        assert!(near(got, want), "{well:?} {kind}: {got} != {want}");
        assert_eq!(depth(&app), n + 1, "{well:?} {kind}: one undo state");
    }
    mock.assert_bracketed();
    let param = |(p, _): &(ParamId, ParamValue)| *p == ParamId::Band(id(2), well.param());
    assert!(sets(&mock).iter().all(param), "only {well:?} is written");
}

/// Threshold: +4 px → +1.0 dB, one notch +1.0 dB, Shift a tenth of each.
#[test]
fn threshold_steps_a_quarter_db_per_px_and_one_db_per_notch() {
    let steps = [
        ("drag+4", -29.0),
        ("notch", -28.0),
        ("fine+4", -27.9),
        ("fine-notch", -27.8),
    ];
    assert_steps(Well::Threshold, -30.0, &steps);
}

/// Attack and Release: +4 px → +2 %, one notch +5 %, Shift a tenth of each.
#[test]
fn attack_and_release_step_half_a_percent_per_px_and_five_per_notch() {
    let steps = [
        ("drag+4", 52.0),
        ("notch", 57.0),
        ("fine+4", 57.2),
        ("fine-notch", 57.7),
    ];
    assert_steps(Well::Attack, 50.0, &steps);
    assert_steps(Well::Release, 50.0, &steps);
}

/// Range as the gain knob: 0.3 dB per px (60 dB over 200 px), 0.6 dB per notch, fine a tenth.
#[test]
fn range_steps_as_the_gain_knob() {
    let steps = [
        ("drag+10", -3.0),
        ("notch", -2.4),
        ("fine+4", -2.28),
        ("fine-notch", -2.22),
    ];
    assert_steps(Well::Range, -6.0, &steps);
}

/// The corners as the frequency knob: 200 px span 10 Hz … 30 kHz on its log scale, so 20 px up
/// from 100 Hz is ×3000^0.1 = 222.70 Hz and 20 px down from 10 kHz is 4490.43 Hz; a notch is
/// ×3000^0.01.
#[test]
fn corners_step_as_the_frequency_knob() {
    let (mut app, _) = app(manual());
    drag(&mut app, Well::Low, 20.0, false);
    assert!(
        (value(&app, 2, Well::Low) - 222.696).abs() < 0.001,
        "{}",
        value(&app, 2, Well::Low)
    );
    drag(&mut app, Well::High, -20.0, false);
    assert!((value(&app, 2, Well::High) - 4490.429).abs() < 0.001);
    wheel(&mut app, Well::Low, 1.0, false);
    assert!((value(&app, 2, Well::Low) - 241.259).abs() < 0.001);
    // A drag past 20 kHz stops there, and moving back moves at once.
    send(&mut app, Well::High, Input::Begin);
    let up = |px| Input::Drag {
        delta: Delta::Pixels { px, dt_s: 0.0 },
        fine: false,
    };
    send(&mut app, Well::High, up(400.0));
    assert_eq!(value(&app, 2, Well::High), 20_000.0);
    send(&mut app, Well::High, up(-20.0));
    assert!((value(&app, 2, Well::High) - 8980.859).abs() < 0.001);
    send(&mut app, Well::High, Input::End);
}

/// A drag is one host gesture and one undo state across its moves, naming its ids on every move.
#[test]
fn a_drag_is_one_gesture() {
    let (mut app, mock) = app(manual());
    send(&mut app, Well::Threshold, Input::Begin);
    for _ in 0..3 {
        let delta = Delta::Pixels { px: 4.0, dt_s: 0.0 };
        send(
            &mut app,
            Well::Threshold,
            Input::Drag { delta, fine: false },
        );
    }
    send(&mut app, Well::Threshold, Input::End);
    assert!(near(value(&app, 2, Well::Threshold), -27.0));
    assert_eq!(depth(&app), 1);
    mock.assert_bracketed();
    let p = ParamId::Band(id(2), BandParam::Threshold);
    let begins = mock
        .calls()
        .iter()
        .filter(|c| **c == Call::Begin(p))
        .count();
    assert_eq!((begins, sets(&mock).len()), (1, 3));
    app.update(Message::Undo);
    assert_eq!(value(&app, 2, Well::Threshold), -30.0, "undo");
}

/// Typed `-12` in Range is −12 dB, `40` is +30 dB; typed `50` in Low is 50 Hz, `5` is 10 Hz; a
/// low corner typed above the high one is kept and the order sign turns to `ge`. Each commit is
/// one undo state, bracketed.
#[test]
fn typed_values_parse_clamp_and_may_cross() {
    let (mut app, mock) = app(manual());
    let typed = |app: &mut SauceApp, well: Well, text: &str| {
        send(app, well, Input::Entry);
        let field = app.dyn_entry().map(|o| o.session().field());
        assert_eq!(field, Some(well), "the field opened");
        app.update(Message::DynEntry(Event::Field(EntryEvent::Commit(
            well,
            text.into(),
        ))));
        assert!(app.dyn_entry().is_none(), "Enter closes it");
    };
    typed(&mut app, Well::Range, "-12");
    assert_eq!(value(&app, 2, Well::Range), -12.0);
    typed(&mut app, Well::Range, "40");
    assert_eq!(value(&app, 2, Well::Range), 30.0);
    typed(&mut app, Well::Low, "50");
    assert_eq!(value(&app, 2, Well::Low), 50.0);
    typed(&mut app, Well::Low, "5");
    assert_eq!(value(&app, 2, Well::Low), 10.0);
    assert!(!crossed(&app.state().snapshot.dynamics[2]));
    typed(&mut app, Well::Low, "12000");
    assert_eq!(value(&app, 2, Well::Low), 12_000.0);
    assert!(crossed(&app.state().snapshot.dynamics[2]), "ge");
    typed(&mut app, Well::Threshold, "-50");
    assert_eq!(value(&app, 2, Well::Threshold), -50.0);
    typed(&mut app, Well::Attack, "20");
    assert_eq!(value(&app, 2, Well::Attack), 20.0);
    assert_eq!(depth(&app), 7);
    mock.assert_bracketed();
}

/// The field opens on the value as the well shows it.
#[test]
fn the_field_opens_on_the_value_as_shown() {
    let d = BandDynamics {
        range_db: 9.0,
        ..manual()
    };
    let (mut app, _) = app(d);
    let shown = |app: &mut SauceApp, well: Well| {
        send(app, well, Input::Entry);
        app.dyn_entry().map(|o| o.session().text().to_owned())
    };
    assert_eq!(shown(&mut app, Well::Range).as_deref(), Some("+9.00 dB"));
    assert_eq!(
        shown(&mut app, Well::Threshold).as_deref(),
        Some("-30.0 dBFS")
    );
    assert_eq!(shown(&mut app, Well::Release).as_deref(), Some("50%"));
    assert_eq!(shown(&mut app, Well::Low).as_deref(), Some("100.00 Hz"));
    assert_eq!(shown(&mut app, Well::High).as_deref(), Some("10000 Hz"));
    assert_eq!(Well::Range.text(0.0), "0.00 dB");
    assert_eq!(Well::Range.text(-6.0), "-6.00 dB");
}

/// A reset returns each well to its default — Range −6 dB, Threshold −30 dBFS, Attack and
/// Release 50 %, Low 100 Hz, High 10 kHz — one undo state each; at the default nothing is sent.
#[test]
fn reset_returns_each_to_its_default() {
    let d = BandDynamics {
        range_db: 12.0,
        threshold_db: -60.0,
        attack_pct: 10.0,
        release_pct: 90.0,
        low_hz: 300.0,
        high_hz: 3000.0,
        ..manual()
    };
    let (mut app, mock) = app(d);
    let want = [-6.0, -30.0, 50.0, 50.0, 100.0, 10_000.0];
    for (n, (well, want)) in Well::ALL.into_iter().zip(want).enumerate() {
        send(&mut app, well, Input::Reset);
        assert_eq!(value(&app, 2, well), want, "{well:?}");
        assert_eq!(depth(&app), n + 1);
    }
    let calls = mock.calls().len();
    send(&mut app, Well::Range, Input::Reset);
    assert_eq!(
        (mock.calls().len(), depth(&app)),
        (calls, 6),
        "nothing at the default"
    );
    mock.assert_bracketed();
    // Each reset is its own undo state: Undo takes back the last (High), then Low.
    app.update(Message::Undo);
    assert_eq!(value(&app, 2, Well::High), 3000.0);
    assert_eq!(value(&app, 2, Well::Low), 100.0);
    app.update(Message::Undo);
    assert_eq!(value(&app, 2, Well::Low), 300.0);
}

/// Under Auto, Threshold, Attack and Release take nothing (values kept); with the detector
/// following the band, the corners take nothing; Range still moves. On a static band no well
/// takes input.
#[test]
fn dimmed_wells_take_no_input() {
    let d = BandDynamics {
        auto: true,
        free: false,
        ..manual()
    };
    let (mut app, mock) = app(d);
    for well in [
        Well::Threshold,
        Well::Attack,
        Well::Release,
        Well::Low,
        Well::High,
    ] {
        drag(&mut app, well, 40.0, false);
        wheel(&mut app, well, 1.0, false);
        send(&mut app, well, Input::Reset);
        send(&mut app, well, Input::Entry);
        assert!(app.dyn_entry().is_none(), "{well:?} opens no field");
    }
    assert!(mock.calls().is_empty(), "{:?}", mock.calls());
    drag(&mut app, Well::Range, 10.0, false);
    assert!(near(value(&app, 2, Well::Range), -3.0));
    let (mut app, mock) = self::app(BandDynamics {
        on: false,
        ..manual()
    });
    drag(&mut app, Well::Range, 10.0, false);
    assert!(mock.calls().is_empty());
}

/// The section is inactive on a shape without gain (a Notch) and on a bypassed band: no well
/// takes a drag, a wheel notch, a reset or a double-click, though every one is active otherwise
/// (dynamic, Auto off, Free).
#[test]
fn no_well_takes_input_on_a_gainless_or_bypassed_band() {
    let notch = |p: &mut BandParams| p.shape = Shape::Notch;
    let bypassed = |p: &mut BandParams| p.enabled = false;
    for (case, edit) in [
        ("gainless", &notch as &dyn Fn(&mut BandParams)),
        ("bypassed", &bypassed),
    ] {
        let (mut app, mock) = app(manual());
        edit(&mut app.state_mut().snapshot.bands[2].params);
        for well in Well::ALL {
            drag(&mut app, well, 40.0, false);
            wheel(&mut app, well, 1.0, false);
            send(&mut app, well, Input::Reset);
            send(&mut app, well, Input::Entry);
            assert!(app.dyn_entry().is_none(), "{case}: {well:?} opens no field");
        }
        assert!(mock.calls().is_empty(), "{case}: {:?}", mock.calls());
        assert_eq!(depth(&app), 0, "{case}");
    }
}

/// Tab in a well's field: with every well taking input, Tab from Range opens Threshold and
/// Shift+Tab from Range opens High (wrapping); a Tab commit is one undo state. Under Auto with
/// the detector on the band only Range takes input, so Tab from Range opens Range again.
#[test]
fn tab_steps_through_the_wells_that_take_input() {
    use crate::widgets::entry_logic::Direction;
    let step = |app: &mut SauceApp, well: Well, dir: Direction, text: &str| {
        let event = EntryEvent::Step(well, dir, text.into());
        app.update(Message::DynEntry(Event::Field(event)));
        app.dyn_entry()
            .map(|o| (o.session().field(), o.session().text().to_owned()))
    };
    let (mut app, mock) = app(manual());
    send(&mut app, Well::Range, Input::Entry);
    let next = step(&mut app, Well::Range, Direction::Forward, "-12");
    assert_eq!(next, Some((Well::Threshold, "-30.0 dBFS".to_owned())));
    assert_eq!((value(&app, 2, Well::Range), depth(&app)), (-12.0, 1));
    app.update(Message::DynEntry(Event::Away));
    send(&mut app, Well::Range, Input::Entry);
    let back = step(&mut app, Well::Range, Direction::Backward, "-12.00 dB");
    assert_eq!(back, Some((Well::High, "10000 Hz".to_owned())));
    assert_eq!(depth(&app), 1, "unchanged text applies nothing");
    mock.assert_bracketed();
    let (mut app, _) = self::app(BandDynamics {
        on: true,
        ..BandDynamics::default()
    });
    send(&mut app, Well::Range, Input::Entry);
    let wrap = step(&mut app, Well::Range, Direction::Forward, "-9");
    assert_eq!(wrap, Some((Well::Range, "-9.00 dB".to_owned())));
}

/// Two dynamic bands selected (band 2 shown, Threshold −30 and −50): a +4 px drag moves both by
/// +1.0 dB, one undo state; a typed −40 gives the shown band −40 and the other −60.
#[test]
fn several_bands_move_together() {
    let (mut app, mock) = app_of(&[2, 5], manual(), true);
    let d5 = BandDynamics {
        threshold_db: -50.0,
        ..manual()
    };
    app.state_mut().snapshot.dynamics[5] = d5;
    drag(&mut app, Well::Threshold, 4.0, false);
    assert!(near(value(&app, 2, Well::Threshold), -29.0));
    assert!(near(value(&app, 5, Well::Threshold), -49.0));
    assert_eq!(depth(&app), 1);
    send(&mut app, Well::Threshold, Input::Entry);
    let commit = EntryEvent::Commit(Well::Threshold, "-40".into());
    app.update(Message::DynEntry(Event::Field(commit)));
    assert_eq!(value(&app, 2, Well::Threshold), -40.0);
    assert!(near(value(&app, 5, Well::Threshold), -60.0));
    assert_eq!(depth(&app), 2);
    mock.assert_bracketed();
}

/// Each band clamps to its own range: the shown band at −30 dBFS, the other at −2; +40 px up
/// (+10 dB) takes the shown band to −20 and holds the other at 0 dBFS; a drag back (−4 px) then
/// moves the other from 0 at once (−1.0). A wheel notch and a reset on both bands: one undo
/// state each, both bands written, bracketed.
#[test]
fn several_bands_clamp_each_and_take_wheel_and_reset() {
    let (mut app, mock) = app_of(&[2, 5], manual(), true);
    app.state_mut().snapshot.dynamics[5].threshold_db = -2.0;
    drag(&mut app, Well::Threshold, 40.0, false);
    assert!(near(value(&app, 2, Well::Threshold), -20.0));
    assert_eq!(value(&app, 5, Well::Threshold), 0.0, "held at its end");
    drag(&mut app, Well::Threshold, -4.0, false);
    assert!(near(value(&app, 2, Well::Threshold), -21.0));
    assert!(
        near(value(&app, 5, Well::Threshold), -1.0),
        "moves from 0 at once"
    );
    assert_eq!(depth(&app), 2);
    let both = |mock: &MockBackend, p: BandParam| {
        let ids = [ParamId::Band(id(2), p), ParamId::Band(id(5), p)];
        let written = sets(mock);
        ids.iter().all(|i| written.iter().any(|(w, _)| w == i))
    };
    mock.clear_calls();
    wheel(&mut app, Well::Attack, 1.0, false);
    assert_eq!(
        (value(&app, 2, Well::Attack), value(&app, 5, Well::Attack)),
        (55.0, 55.0)
    );
    assert!(both(&mock, BandParam::Attack));
    assert_eq!(depth(&app), 3);
    mock.clear_calls();
    send(&mut app, Well::Threshold, Input::Reset);
    let reset = (
        value(&app, 2, Well::Threshold),
        value(&app, 5, Well::Threshold),
    );
    assert_eq!(reset, (-30.0, -30.0));
    assert!(both(&mock, BandParam::Threshold));
    assert_eq!(depth(&app), 4);
    mock.assert_bracketed();
}

/// Range on several bands follows the GAIN knob's rule for the others: by the shown band's ratio
/// (shown −6, others −3 and 0: typed −12 → −6 and 0, the 0 dB band stays); with the shown band at
/// 0 dB its change is added (typed −6 → others −9 and −6); a wheel notch (+0.6 dB on −6 → −5.4,
/// ×0.9) takes −3 to −2.7; each band clamped at ±30 dB (−12 → −30 takes −20 to −30, not −50).
#[test]
fn range_on_several_bands_scales_as_the_gain_knob() {
    let (mut app, mock) = app_of(&[2, 5, 7], manual(), true);
    let typed = |app: &mut SauceApp, text: &str| {
        send(app, Well::Range, Input::Entry);
        let commit = EntryEvent::Commit(Well::Range, text.into());
        app.update(Message::DynEntry(Event::Field(commit)));
    };
    let ranges = |app: &SauceApp| [2, 5, 7].map(|i| value(app, i, Well::Range));
    let set = |app: &mut SauceApp, r: [f64; 3]| {
        for (i, r) in [2, 5, 7].into_iter().zip(r) {
            app.state_mut().snapshot.dynamics[i].range_db = r;
        }
    };
    set(&mut app, [-6.0, -3.0, 0.0]);
    typed(&mut app, "-12");
    assert_eq!(ranges(&app), [-12.0, -6.0, 0.0], "ratio");
    set(&mut app, [0.0, -3.0, 0.0]);
    typed(&mut app, "-6");
    assert_eq!(ranges(&app), [-6.0, -9.0, -6.0], "added from 0 dB");
    set(&mut app, [-6.0, -3.0, 0.0]);
    wheel(&mut app, Well::Range, 1.0, false);
    let [a, b, c] = ranges(&app);
    assert!(near(a, -5.4) && near(b, -2.7) && c == 0.0, "{a} {b} {c}");
    set(&mut app, [-12.0, -20.0, 0.0]);
    typed(&mut app, "-30");
    assert_eq!(ranges(&app), [-30.0, -30.0, 0.0], "clamped");
    set(&mut app, [-6.0, -3.0, 0.0]);
    drag(&mut app, Well::Range, -20.0, false);
    let [a, b, _] = ranges(&app);
    assert!(near(a, -12.0) && near(b, -6.0), "a drag: {a} {b}");
    mock.assert_bracketed();
}

/// A continuing `SetDynamics` batch that names none of the band's ids writes nothing and leaves a
/// host change standing; one naming its id (`ContinueGesture`) writes that id only.
#[test]
fn a_continuing_batch_writes_only_the_ids_it_names() {
    let (mut app, mock) = app(manual());
    let range = ParamId::Band(id(2), BandParam::Range);
    let threshold = ParamId::Band(id(2), BandParam::Threshold);
    apply(&[Action::BeginGesture(vec![range])], app.state_mut(), &mock);
    let start = app.state().snapshot.dynamics[2];
    // The host moves the threshold mid-gesture.
    assert!(
        app.state_mut()
            .snapshot
            .set(threshold, ParamValue::Float(-50.0))
    );
    mock.clear_calls();
    let to = BandDynamics {
        range_db: -12.0,
        ..start
    };
    apply(&[Action::SetDynamics(id(2), to)], app.state_mut(), &mock);
    assert!(
        sets(&mock).is_empty(),
        "no name, no write: {:?}",
        mock.calls()
    );
    assert_eq!(value(&app, 2, Well::Range), -6.0);
    let named = [
        Action::ContinueGesture(vec![range]),
        Action::SetDynamics(id(2), to),
    ];
    apply(&named, app.state_mut(), &mock);
    assert_eq!(sets(&mock), [(range, ParamValue::Float(-12.0))]);
    assert_eq!(
        value(&app, 2, Well::Threshold),
        -50.0,
        "the host change stays"
    );
}

/// The fields' places, block-local: a labelled well's 68 × 21 right-anchored 3 px in and
/// vertically centred (Range 449 + 120 − 71 = 498, 8 + 2.5); a value drawn longer than the
/// field (`-30.0 dBFS`, ink from x 707) widens it leftwards to its first glyph, the right edge
/// kept at 778; a corner's its whole well.
#[test]
fn field_places() {
    let d = BandDynamics::default();
    assert_eq!(Well::Range.field(&d), [498.0, 10.5, 68.0, 21.0]);
    let [x, y, w, h] = Well::Threshold.field(&d);
    assert!((700.0..=707.0).contains(&x), "from the minus sign: {x}");
    assert_eq!((y, x + w, h), (10.5, 778.0, 21.0));
    let low = BandDynamics {
        threshold_db: -5.0,
        ..d
    };
    assert_eq!(Well::Threshold.field(&low), [710.0, 10.5, 68.0, 21.0]);
    assert_eq!(Well::Attack.field(&d), [476.0, 41.5, 68.0, 21.0]);
    assert_eq!(Well::Low.field(&d), [555.0, 70.0, 80.0, 24.0]);
    assert_eq!(Well::High.field(&d), [655.0, 70.0, 80.0, 24.0]);
    let product = Regions::PRODUCT.panel_field.size;
    assert_eq!((product.width, product.height), super::FIELD);
}

/// Both order signs build (their path data parses): `lt` one stroke, `ge` two.
#[test]
fn the_order_signs_build() {
    use crate::glyphs::{GLYPH_STROKE, GLYPH_UNITS, StrokeRule, ops};
    use iced::{Point, Size};
    let rule = StrokeRule::PerUnits(GLYPH_STROKE, GLYPH_UNITS);
    let count = |g| {
        let g_px = super::ORDER_GLYPH_PX;
        let (at, size) = (Point::ORIGIN, Size::new(g_px, g_px));
        let ink = crate::theme::palette().panel_text;
        ops(g, at, size, rule, ink, ink).count()
    };
    assert_eq!((count(&super::LT), count(&super::GE)), (1, 2));
}

/// Not a check: the value wells for the design audit.
#[cfg(feature = "render")]
mod renders {
    use sauceeq_dsp::band::{BandId, BandParams, Shape};

    use crate::backend::params::{BandDynamics, BandSlot, EqSnapshot};
    use crate::panel::{Model, widget};
    use crate::regions::Regions;
    use crate::scenes::render::{Backend, Rendered, encode_png, render_in, write_png};
    use crate::scenes::{PRODUCT_SIZE, Scene, SceneState};
    use crate::theme::Mode;

    /// The product: one band `shape` at 1 kHz, `enabled`, with `d`, selected.
    fn scene(shape: Shape, enabled: bool, d: BandDynamics) -> Scene {
        let mut snapshot = EqSnapshot::default();
        let params = BandParams {
            freq_hz: 1000.0,
            enabled,
            gain_db: if shape.has_gain() { 4.0 } else { 0.0 },
            ..BandParams::default_for(shape)
        };
        snapshot.bands[0] = BandSlot {
            used: true,
            params,
            solo: false,
        };
        snapshot.dynamics[0] = d;
        Scene {
            id: "panel-dyn-wells-probe",
            size: PRODUCT_SIZE,
            scale: 1.0,
            state: SceneState {
                snapshot,
                selection: BandId::new(0).into_iter().collect(),
                ..SceneState::default()
            },
            demo: None,
            regions: &Regions::PRODUCT,
        }
    }

    /// The states, each the section and 8 px round it, both modes, to
    /// `$PANEL_DYN_WELLS_RENDERS/<mode>-<state>.png` (committed under
    /// `sauceeq-ui/scenes/panel-dyn-wells/`). By hand: `PANEL_DYN_WELLS_RENDERS=<dir>
    /// cargo test -p sauceeq-ui --features render -- --ignored dyn_wells_renders`.
    #[test]
    #[ignore = "writes the design audit's renders; run by hand"]
    fn dyn_wells_renders() {
        let Some(dir) = std::env::var_os("PANEL_DYN_WELLS_RENDERS") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let manual = BandDynamics {
            on: true,
            auto: false,
            free: true,
            ..BandDynamics::default()
        };
        let auto = BandDynamics {
            on: true,
            ..BandDynamics::default()
        };
        let crossed = BandDynamics {
            low_hz: 12_000.0,
            ..manual
        };
        let ends = BandDynamics {
            range_db: 30.0,
            threshold_db: -80.0,
            attack_pct: 0.0,
            release_pct: 100.0,
            low_hz: 10.0,
            high_hz: 20_000.0,
            ..manual
        };
        let b = Shape::Bell;
        let states = [
            ("manual-free", scene(b, true, manual)),
            ("auto-band", scene(b, true, auto)),
            ("crossed", scene(b, true, crossed)),
            ("ends", scene(b, true, ends)),
            ("gainless", scene(Shape::Notch, true, manual)),
            ("bypassed", scene(b, false, manual)),
        ];
        for mode in [Mode::Dark, Mode::Light] {
            for (state, s) in &states {
                let img = render_in(s, Backend::TinySkia, mode).expect("render");
                let app = s.app();
                let m = Model::of(app.state()).expect("a panel");
                let o = widget::origin(&m, s.size, s.regions).expect("fits");
                let (x0, y0) = (o.x as u32 + 441 - 8, (o.y as u32).saturating_sub(8));
                let crop = crop(&img, (x0, y0), 352 + 16, 126 + 16);
                let png = encode_png(&crop).expect("png");
                let name = format!("{}-{state}.png", format!("{mode:?}").to_lowercase());
                write_png(&dir.join(name), &png).expect("write");
            }
        }
    }

    /// `w` × `h` of `img` from (`x0`, `y0`), kept inside the image.
    fn crop(img: &Rendered, (x0, y0): (u32, u32), w: u32, h: u32) -> Rendered {
        let (w, h) = (w.min(img.width), h.min(img.height));
        let (x0, y0) = (x0.min(img.width - w), y0.min(img.height - h));
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for row in y0..y0 + h {
            let i = ((row * img.width + x0) * 4) as usize;
            rgba.extend_from_slice(&img.rgba[i..i + (w * 4) as usize]);
        }
        Rendered {
            width: w,
            height: h,
            rgba,
        }
    }
}
