//! Typed values for the output gain and Depth (#43) through the live tree at 1187 × 712 on the
//! product layout: a double-click on a drawer number opens its field over it, a double-click on
//! the bar's number opens the drawer with that field open; typed text applies as one host
//! gesture and one undo state; the keys and the click-away are the band knobs' field's.

use iced::keyboard::key::Named;
use iced::{Point, Rectangle, Size};

use super::hoverpanel::{Clock, alpha, click};
use super::typed_entry::{named, type_text};
use super::*;
use crate::app::Message;
use crate::backend::OutputParam;
use crate::bar::layout::{Readout, readout_rect};
use crate::entry::output::OutputField;
use crate::hoverpanel::layer::{panel_rect, trigger_rect};
use crate::hoverpanel::{Control, Which};

const GAIN: ParamId = ParamId::Output(OutputParam::Gain);
const DEPTH: ParamId = ParamId::Output(OutputParam::GainScale);

/// The product rig with the output drawer opened by a click on its trigger, at rest, the calls
/// cleared.
fn product_open() -> Rig {
    let mut rig = Rig::product();
    let mut c = Clock::start(&mut rig);
    let r = trigger_rect(Which::Output, rig.app.regions(), REFERENCE_SIZE);
    click(&mut rig, (r.center_x(), r.center_y()));
    c.to(&mut rig, 20);
    assert_eq!(alpha(&rig, Which::Output), Some(1.0), "open");
    rig.mock.clear_calls();
    rig
}

/// The centre of `control`'s press area on the rig.
fn centre(rig: &Rig, control: Control) -> (f32, f32) {
    let r = control
        .rect(rig.app.regions(), REFERENCE_SIZE)
        .expect("placed");
    (r.center_x(), r.center_y())
}

/// The centre of the bar's `readout` text on the rig.
fn bar_text(rig: &Rig, readout: Readout) -> (f32, f32) {
    let r = readout_rect(rig.app.regions(), REFERENCE_SIZE, readout);
    (r.center_x(), r.center_y())
}

/// Two clicks at `at`, at once: a double-click by the shared pairing.
fn double_click(rig: &mut Rig, at: (f32, f32)) {
    click(rig, at);
    click(rig, at);
}

/// The open output field: its field and text.
fn open_field(rig: &Rig) -> Option<(OutputField, String)> {
    let s = rig.app.output_entry()?.session();
    Some((s.field(), s.text().to_owned()))
}

/// The open output field's field.
fn open_kind(rig: &Rig) -> Option<OutputField> {
    open_field(rig).map(|(f, _)| f)
}

fn gain(rig: &Rig) -> f64 {
    rig.app.state().snapshot.output.gain_db
}

fn depth(rig: &Rig) -> f64 {
    rig.app.state().snapshot.output.gain_scale
}

fn drawer_open(rig: &Rig) -> bool {
    rig.app.hover.panels().sticky(Which::Output)
}

/// The host calls on `p`, as kinds.
fn on(rig: &Rig, p: ParamId) -> Vec<char> {
    let kinds = call_kinds(rig);
    kinds
        .iter()
        .filter(|(q, _)| *q == p)
        .map(|(_, k)| *k)
        .collect()
}

/// Opens the drawer's gain field by a double-click on its number.
fn open_gain(rig: &mut Rig) {
    let at = centre(rig, Control::GainValue);
    double_click(rig, at);
    assert_eq!(
        open_kind(rig),
        Some(OutputField::Gain),
        "the gain field opens"
    );
}

/// Types `text` into the open field and presses Enter.
fn enter(rig: &mut Rig, text: &str) {
    type_text(rig, text);
    let _ = named(rig, Named::Enter);
}

/// The open field's rectangle as drawn.
fn drawn(rig: &Rig) -> Option<Rectangle> {
    let open = rig.app.output_entry()?;
    crate::entry::output::rect(rig.app.regions(), REFERENCE_SIZE, open)
}

/// The drawer's gain number: a double-click opens the field over it (drawer 954, 25 + the
/// design's 60, 27: 1014, 52, 68 × 21) on "0.0 dB"; "-3" and Enter give −3 dB as one bracketed
/// gesture and one undo state; the field closes and the drawer stays open; Undo takes it back.
#[test]
fn i43_drawer_gain_double_click_opens_the_field_and_enter_applies() {
    let mut rig = product_open();
    let r = panel_rect(Which::Output, rig.app.regions(), REFERENCE_SIZE);
    assert_eq!((r.x, r.y), (954.0, 25.0), "the drawer");
    let number = Control::GainValue.rect(rig.app.regions(), REFERENCE_SIZE);
    let want = Rectangle::new(Point::new(1014.0, 52.0), Size::new(68.0, 21.0));
    assert_eq!(number, Some(want), "the number's press area is the field");
    // One click on the number does nothing.
    click(&mut rig, (want.center_x(), want.center_y()));
    assert_eq!(open_field(&rig), None, "a single click opens nothing");
    past_double_click_window();
    open_gain(&mut rig);
    assert_eq!(drawn(&rig), Some(want), "drawn over the number");
    assert_eq!(open_field(&rig).map(|f| f.1), Some("0.0 dB".to_owned()));
    assert!(rig.mock.calls().is_empty(), "opening sends nothing");
    assert!(drawer_open(&rig), "open while typing");
    enter(&mut rig, "-3");
    assert_eq!(gain(&rig), -3.0);
    assert_eq!(on(&rig, GAIN), ['b', 's', 'e'], "one gesture");
    assert_eq!(rig.mock.calls().len(), 3, "nothing else");
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 1, "one undo state");
    assert_eq!(open_field(&rig), None, "closed");
    assert!(drawer_open(&rig), "the drawer as it was");
    rig.app.update(Message::Undo);
    assert_eq!(gain(&rig), 0.0, "undone");
}

/// The gain's spellings: "-3 dB", "+1.5", "−6" (the minus sign), and the floor as "-inf" and
/// "−∞"; out of range clamps ("+50" → +36 dB). Each is one undo state.
#[test]
fn i43_drawer_gain_spellings_floor_and_clamp() {
    let mut rig = product_open();
    let cases: [(&str, f64); 6] = [
        ("-3 dB", -3.0),
        ("+1.5", 1.5),
        ("\u{2212}6", -6.0),
        ("-inf", f64::NEG_INFINITY),
        ("+50", 36.0),
        ("\u{2212}\u{221E}", f64::NEG_INFINITY),
    ];
    for (n, (text, want)) in cases.into_iter().enumerate() {
        past_double_click_window();
        open_gain(&mut rig);
        enter(&mut rig, text);
        assert_eq!(gain(&rig), want, "{text:?}");
        assert_eq!(open_field(&rig), None, "{text:?}: closed");
        assert_eq!(undo_depth(&rig), n + 1, "{text:?}: one undo state each");
    }
    // The floor shows as the knob's "-INF dB", and the field opens on it.
    past_double_click_window();
    open_gain(&mut rig);
    assert_eq!(open_field(&rig).map(|f| f.1), Some("-INF dB".to_owned()));
}

/// Escape applies, as Enter and a click elsewhere do (the band knobs' field's rule): typed
/// text is committed; on the untouched text it changes nothing and closes; a value equal to the
/// current one sends nothing and makes no undo state.
#[test]
fn i43_escape_applies_and_an_equal_value_sends_nothing() {
    let mut rig = product_open();
    open_gain(&mut rig);
    let _ = named(&mut rig, Named::Escape);
    assert_eq!(open_field(&rig), None, "closed");
    assert!(rig.mock.calls().is_empty(), "Escape sent nothing");
    past_double_click_window();
    open_gain(&mut rig);
    enter(&mut rig, "0");
    assert!(rig.mock.calls().is_empty(), "0 dB at 0 dB sends nothing");
    assert_eq!(undo_depth(&rig), 0, "no undo state");
    past_double_click_window();
    open_gain(&mut rig);
    type_text(&mut rig, "-2");
    let _ = named(&mut rig, Named::Escape);
    assert_eq!(gain(&rig), -2.0, "Escape applies typed text");
    assert_eq!(on(&rig, GAIN), ['b', 's', 'e']);
    assert_eq!(undo_depth(&rig), 1);
}

/// A click elsewhere applies the typed text and closes the field; the press is the field's
/// (no band is made on the plot). A click on the output button with the field open is the
/// click-away too: the drawer stays open.
#[test]
fn i43_a_click_elsewhere_applies_and_the_drawer_stays_open() {
    let mut rig = product_open();
    open_gain(&mut rig);
    type_text(&mut rig, "-4");
    click(&mut rig, (300.0, 300.0));
    assert_eq!(gain(&rig), -4.0, "applied by the click away");
    assert_eq!(on(&rig, GAIN), ['b', 's', 'e']);
    assert_eq!(open_field(&rig), None, "closed");
    let used = rig.app.state().snapshot.bands.iter().filter(|b| b.used);
    assert_eq!(used.count(), 0, "the press made no band");
    assert!(drawer_open(&rig), "drawer open");
    past_double_click_window();
    open_gain(&mut rig);
    type_text(&mut rig, "-5");
    let t = trigger_rect(Which::Output, rig.app.regions(), REFERENCE_SIZE);
    click(&mut rig, (t.center_x(), t.center_y()));
    assert_eq!(gain(&rig), -5.0, "applied");
    assert_eq!(open_field(&rig), None, "closed");
    assert!(
        drawer_open(&rig),
        "the press on the output button closed the field, not the drawer"
    );
}

/// A double-click on the knob still resets (#26) and opens no field.
#[test]
fn i43_a_double_click_on_the_knob_still_resets() {
    let mut rig = product_open();
    open_gain(&mut rig);
    enter(&mut rig, "-7");
    assert_eq!(gain(&rig), -7.0);
    past_double_click_window();
    rig.mock.clear_calls();
    let k = centre(&rig, Control::OutputKnob);
    double_click(&mut rig, k);
    assert_eq!(gain(&rig), 0.0, "reset");
    assert_eq!(on(&rig, GAIN), ['b', 's', 'e']);
    assert_eq!(open_field(&rig), None, "no field from the knob");
    assert!(rig.app.entry().is_none());
}

/// Depth's number: its press area and field 68 × 17 at drawer + 65, 64 (1019, 89), ending above
/// the slider's well; a double-click opens the field on "100%"; "50" is 50 %, "75%" is 75 %,
/// "300" clamps to 200 %; each one gesture and one undo state. A double-click on the slider
/// still resets to 100 % and opens no field.
#[test]
fn i43_drawer_depth_takes_bare_numbers_as_percent() {
    let mut rig = product_open();
    let want = Rectangle::new(Point::new(1019.0, 89.0), Size::new(68.0, 17.0));
    let number = Control::DepthValue.rect(rig.app.regions(), REFERENCE_SIZE);
    assert_eq!(number, Some(want), "the number's press area is the field");
    let slider = Control::Depth.rect(rig.app.regions(), REFERENCE_SIZE);
    assert!(
        slider.is_some_and(|s| want.y + want.height <= s.y),
        "clear of the slider"
    );
    let at = (want.center_x(), want.center_y());
    let cases: [(&str, f64); 3] = [("50", 0.5), ("75%", 0.75), ("300", 2.0)];
    for (n, (text, value)) in cases.into_iter().enumerate() {
        past_double_click_window();
        rig.mock.clear_calls();
        double_click(&mut rig, at);
        assert_eq!(open_kind(&rig), Some(OutputField::Depth), "{text:?}");
        assert_eq!(drawn(&rig), Some(want), "{text:?}: drawn over the number");
        enter(&mut rig, text);
        assert_eq!(depth(&rig), value, "{text:?}");
        assert_eq!(on(&rig, DEPTH), ['b', 's', 'e'], "{text:?}");
        assert_eq!(undo_depth(&rig), n + 1, "{text:?}");
    }
    past_double_click_window();
    double_click(&mut rig, at);
    assert_eq!(open_field(&rig).map(|f| f.1), Some("200%".to_owned()));
    let _ = named(&mut rig, Named::Escape);
    past_double_click_window();
    let s = centre(&rig, Control::Depth);
    double_click(&mut rig, s);
    assert_eq!(depth(&rig), 1.0, "the slider's double-click resets");
    assert_eq!(open_field(&rig), None, "no field from the slider");
}

/// Tab commits the gain and opens Depth on its value, selected (the band fields' Tab); Tab from
/// Depth wraps to the gain.
#[test]
fn i43_tab_steps_through_the_drawers_fields() {
    let mut rig = product_open();
    open_gain(&mut rig);
    type_text(&mut rig, "-1");
    let _ = named(&mut rig, Named::Tab);
    assert_eq!(gain(&rig), -1.0, "Tab committed");
    let want = (OutputField::Depth, "100%".to_owned());
    assert_eq!(open_field(&rig), Some(want));
    let _ = named(&mut rig, Named::Tab);
    let want = (OutputField::Gain, "-1.0 dB".to_owned());
    assert_eq!(open_field(&rig), Some(want), "wraps");
    assert_eq!(undo_depth(&rig), 1, "unchanged Depth made no state");
}

/// The bar has no field: a double-click on its gain number with the drawer closed opens the
/// drawer with the gain field open at the drawer's place (the first click opened the drawer,
/// the second press is no click of the output value); "-3" gives −3 dB as one gesture.
#[test]
fn i43_bar_double_click_with_the_drawer_closed_opens_it_with_the_field() {
    let mut rig = Rig::product();
    assert!(!drawer_open(&rig), "closed at first");
    let g = bar_text(&rig, Readout::OutputGain);
    double_click(&mut rig, g);
    assert!(drawer_open(&rig), "the drawer is open");
    assert_eq!(
        open_field(&rig),
        Some((OutputField::Gain, "0.0 dB".to_owned()))
    );
    let at = Rectangle::new(Point::new(1014.0, 52.0), Size::new(68.0, 21.0));
    assert_eq!(drawn(&rig), Some(at), "at the drawer's place");
    assert!(rig.mock.calls().is_empty(), "no drag, no reset");
    enter(&mut rig, "-3");
    assert_eq!(gain(&rig), -3.0);
    assert_eq!(on(&rig, GAIN), ['b', 's', 'e']);
    assert_eq!(undo_depth(&rig), 1);
    assert!(drawer_open(&rig), "the drawer stays open after the field");
}

/// A double-click on the bar's Depth number with the drawer already open: the first click's
/// toggle closed it, the double-click opens it again with the Depth field open (net: drawer
/// open, field open); "50" gives 50 %.
#[test]
fn i43_bar_double_click_with_the_drawer_open_keeps_it_open_with_the_field() {
    let mut rig = product_open();
    let d = bar_text(&rig, Readout::GainScale);
    double_click(&mut rig, d);
    assert!(drawer_open(&rig), "still open");
    assert_eq!(
        open_field(&rig),
        Some((OutputField::Depth, "100%".to_owned()))
    );
    let at = Rectangle::new(Point::new(1019.0, 89.0), Size::new(68.0, 17.0));
    assert_eq!(drawn(&rig), Some(at), "at the drawer's place");
    assert!(rig.mock.calls().is_empty(), "no drag, no reset");
    enter(&mut rig, "50");
    assert_eq!(depth(&rig), 0.5);
    assert_eq!(on(&rig, DEPTH), ['b', 's', 'e']);
    assert_eq!(undo_depth(&rig), 1);
    assert!(drawer_open(&rig));
}
