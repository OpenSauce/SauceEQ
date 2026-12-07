//! Typed entry's odd cases (#35) through the live tree at 1187 × 712 on the product layout:
//! overflowing typed text saturates to the range end, the wheel changes nothing behind an open
//! field, a right press outside closes the field and then acts as a right press, and a press
//! right after a field closed is a fresh click, never the second half of a double-click.

use iced::Rectangle;
use iced::event::Status::Captured;
use iced::keyboard::key::Named;
use sauceeq_dsp::band::BandId;

use super::context_menu::open as menu_target;
use super::hoverpanel::{Clock, alpha, click};
use super::typed_entry::{field, id, left, named, open_knob, send_status, type_text};
use super::*;
use crate::backend::OutputParam;
use crate::bar::layout::{Readout, readout_rect};
use crate::entry;
use crate::entry::output::OutputField;
use crate::hoverpanel::layer::trigger_rect;
use crate::hoverpanel::{Control, Which};
use crate::menus::context::Target;
use crate::panel::{KnobId, Model, widget};
use crate::param_display::input::Target as BoxTarget;
use crate::param_display::layout::Field;
use crate::widgets::entry_logic::FieldId;

/// One wheel notch up.
const NOTCH: mouse::Event = mouse::Event::WheelScrolled {
    delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
};

const OUT_GAIN: ParamId = ParamId::Output(OutputParam::Gain);

/// A Bell at `freq_hz`, 0 dB, Q 1.
fn bell(freq_hz: f64) -> BandParams {
    BandParams {
        freq_hz,
        ..BandParams::default_for(Shape::Bell)
    }
}

/// A product rig holding `bands` (used, in slots 1, 2, …), the first selected when `select`.
fn rig_of(bands: &[BandParams], select: bool) -> Rig {
    let mut snapshot = EqSnapshot::default();
    for (slot, &params) in snapshot.bands.iter_mut().zip(bands) {
        let (used, solo) = (true, false);
        *slot = BandSlot { used, params, solo };
    }
    let mut rig = Rig::product_with(snapshot);
    if select {
        rig.app.state_mut().select_only(id(0));
    }
    rig
}

fn params(rig: &Rig, band: BandId) -> BandParams {
    rig.app.state().snapshot.band(band).params
}

/// The middle of `band`'s dot as drawn now.
fn dot(rig: &Rig, band: BandId) -> Point {
    let (x, y) = rig.centre(&params(rig, band));
    Point::new(x as f32 + 0.5, y as f32 + 0.5)
}

/// The centre of `knob` on the band panel as drawn now.
fn knob_at(rig: &Rig, knob: KnobId) -> Point {
    let model = Model::of(rig.app.state()).expect("panel shown");
    let o = widget::origin(&model, REFERENCE_SIZE, rig.app.regions()).expect("fits");
    knob.centre_on(o, rig.app.regions())
}

/// The middle of `knob`'s value text on the band panel (where its field opens).
fn value_at(rig: &Rig, knob: KnobId) -> Point {
    let area = entry::value_area(rig.app.regions(), knob);
    knob_at(rig, knob) + (area.center() - Point::ORIGIN)
}

/// The middle of `field`'s value on the box shown now.
fn box_value(rig: &Rig, field: Field) -> Point {
    let shown = rig.app.param_display().expect("a box shows");
    let placed = crate::param_display::geometry(&shown, REFERENCE_SIZE);
    let area = placed.area_of(BoxTarget::Value(field));
    area.expect("the value is on the box").center()
}

/// The centre of the output drawer's `control`.
fn control_at(rig: &Rig, control: Control) -> Point {
    let r = control
        .rect(rig.app.regions(), REFERENCE_SIZE)
        .expect("placed");
    r.center()
}

/// Opens the output drawer by a click on its trigger and lets it fade in; the calls cleared.
fn open_drawer(rig: &mut Rig) {
    let mut c = Clock::start(rig);
    let r = trigger_rect(Which::Output, rig.app.regions(), REFERENCE_SIZE);
    click(rig, (r.center_x(), r.center_y()));
    c.to(rig, 20);
    assert_eq!(alpha(rig, Which::Output), Some(1.0), "the drawer is open");
    rig.mock.clear_calls();
}

/// The open output field: its field and text.
fn output_field(rig: &Rig) -> Option<(OutputField, String)> {
    let s = rig.app.output_entry()?.session();
    Some((s.field(), s.text().to_owned()))
}

/// Whether any typed field is open (a band's or the output's).
fn any_open(rig: &Rig) -> bool {
    rig.app.entry().is_some() || rig.app.output_entry().is_some()
}

/// One shell iteration for a mouse event: whether it was captured, and what it published.
fn status_of(rig: &mut Rig, event: mouse::Event) -> (bool, Vec<crate::app::Message>) {
    let (status, messages) = send_status(rig, Event::Mouse(event));
    (status == Captured, messages)
}

fn press(b: mouse::Button) -> mouse::Event {
    mouse::Event::ButtonPressed(b)
}

fn release(b: mouse::Button) -> mouse::Event {
    mouse::Event::ButtonReleased(b)
}

/// Types `text` and presses Enter (captured).
fn enter(rig: &mut Rig, text: &str) {
    type_text(rig, text);
    assert_eq!(named(rig, Named::Enter), Captured);
}

// ---- Row 1 / 2: overflowing text through the panel's FREQ field ----------------------------

/// "1" + 306 zeros + "k" (1e306 · 1000 overflows f64) → 30000 Hz; "C-3" (octave below −2) →
/// 10 Hz; "A4+" + 28 nines (cents) → 30000 Hz: each one bracketed begin / set / end on the
/// frequency and one undo state.
#[test]
fn i35_overflowing_text_saturates_through_the_panel_freq_field() {
    let mut rig = rig_of(&[bell(1000.0)], true);
    let freq = ParamId::Band(id(0), BandParam::Freq);
    let k = format!("1{}k", "0".repeat(306));
    let cases = [
        (k.as_str(), 30_000.0),
        ("C-3", 10.0),
        ("A4+99999999999999999999999999", 30_000.0),
    ];
    for (i, (text, hz)) in cases.into_iter().enumerate() {
        if i > 0 {
            // The same value text again: out of the double-click window first.
            past_double_click_window();
        }
        open_knob(&mut rig, KnobId::Freq);
        assert_eq!(field(&rig).map(|f| f.0), Some(FieldId::Frequency));
        let depth = undo_depth(&rig);
        rig.mock.clear_calls();
        enter(&mut rig, text);
        assert_eq!(rig.app.entry(), None, "{text:?} closes the field");
        assert_eq!(params(&rig, id(0)).freq_hz, hz, "{text:?}");
        assert_eq!(
            call_kinds(&rig),
            [(freq, 'b'), (freq, 's'), (freq, 'e')],
            "{text:?}"
        );
        assert_eq!(undo_depth(&rig), depth + 1, "{text:?}");
        rig.mock.assert_bracketed();
        assert_eq!(rig.mock.snapshot(), rig.app.state().snapshot);
    }
}

// ---- Row 4: the wheel with a field open ---------------------------------------------------

/// A notch at `at` with a field open: captured, nothing published, no host call, the snapshot
/// unchanged, the field's text kept (`text` reads it).
fn notch_changes_nothing(rig: &mut Rig, at: Point, text: &dyn Fn(&Rig) -> Option<String>) {
    rig.move_to(at.x, at.y);
    let before = rig.app.state().snapshot.clone();
    let shown = text(rig);
    rig.mock.clear_calls();
    let (captured, messages) = status_of(rig, NOTCH);
    assert!(captured, "the notch at {at:?} is captured");
    assert_eq!(messages, [], "the notch at {at:?} publishes nothing");
    assert!(rig.mock.calls().is_empty(), "{:?}", rig.mock.calls());
    assert_eq!(rig.app.state().snapshot, before, "the notch at {at:?}");
    assert_eq!(text(rig), shown, "the field keeps its text");
}

/// The panel's GAIN field open on a Bell 1 kHz 0 dB (the output drawer open first): a notch on
/// the GAIN knob, on the band's dot and on the output knob changes nothing and leaves "0.00 dB";
/// Enter then applies nothing (an equal value); "3" + Enter → +3 dB.
#[test]
fn i35_the_wheel_changes_nothing_behind_the_panel_gain_field() {
    let mut rig = rig_of(&[bell(1000.0)], true);
    open_drawer(&mut rig);
    open_knob(&mut rig, KnobId::Gain);
    assert_eq!(field(&rig), Some((FieldId::Gain, "0.00 dB".into())));
    let text = |rig: &Rig| field(rig).map(|f| f.1);
    let gain_knob = knob_at(&rig, KnobId::Gain);
    let on_dot = dot(&rig, id(0));
    let out_knob = control_at(&rig, Control::OutputKnob);
    for at in [gain_knob, on_dot, out_knob] {
        notch_changes_nothing(&mut rig, at, &text);
    }
    assert_eq!(field(&rig), Some((FieldId::Gain, "0.00 dB".into())));
    let depth = undo_depth(&rig);
    assert_eq!(named(&mut rig, Named::Enter), Captured);
    assert_eq!(rig.app.entry(), None);
    assert!(rig.mock.calls().is_empty(), "{:?}", rig.mock.calls());
    assert_eq!(undo_depth(&rig), depth, "an equal value records nothing");
    assert_eq!(params(&rig, id(0)).gain_db, 0.0);
    past_double_click_window();
    open_knob(&mut rig, KnobId::Gain);
    enter(&mut rig, "3");
    assert_eq!(params(&rig, id(0)).gain_db, 3.0);
    assert_eq!(undo_depth(&rig), depth + 1);
    rig.mock.assert_bracketed();
}

/// The box's Q field open (a double-click on its Q value): a notch on that value changes
/// nothing and leaves "Q: 1.000".
#[test]
fn i35_the_wheel_changes_nothing_behind_the_box_q_field() {
    let mut rig = rig_of(&[bell(1000.0)], false);
    let at = dot(&rig, id(0));
    rig.move_to(at.x, at.y);
    let q = box_value(&rig, Field::Q);
    rig.move_to(q.x, q.y);
    let start = Instant::now();
    for down in [true, false, true, false] {
        let _ = send_status(&mut rig, left(down));
    }
    assert!(start.elapsed().as_secs_f64() * 1000.0 < DOUBLE_CLICK_MS);
    assert_eq!(field(&rig), Some((FieldId::Q, "Q: 1.000".into())));
    let text = |rig: &Rig| field(rig).map(|f| f.1);
    notch_changes_nothing(&mut rig, q, &text);
    assert_eq!(params(&rig, id(0)).q, 1.0);
}

/// The drawer's gain field open: a notch on the output knob changes nothing and leaves
/// "0.0 dB".
#[test]
fn i35_the_wheel_changes_nothing_behind_the_drawer_gain_field() {
    let mut rig = Rig::product();
    open_drawer(&mut rig);
    let at = control_at(&rig, Control::GainValue);
    click(&mut rig, (at.x, at.y));
    click(&mut rig, (at.x, at.y));
    assert_eq!(
        output_field(&rig),
        Some((OutputField::Gain, "0.0 dB".into()))
    );
    let text = |rig: &Rig| output_field(rig).map(|f| f.1);
    let knob = control_at(&rig, Control::OutputKnob);
    notch_changes_nothing(&mut rig, knob, &text);
    assert_eq!(rig.app.state().snapshot.output.gain_db, 0.0);
}

// ---- Row 5: a right press with a field open -----------------------------------------------

/// The panel's FREQ field open on B1 (1 kHz, selected), "2k" typed, a right press on B2's dot:
/// the field commits (B1 at 2000 Hz, one undo state) and closes, and the band menu opens for
/// B2. Its release goes on, owed to nobody: Escape closes the menu and a following left click
/// on the empty plot works as a click (as on a twin rig without the field).
#[test]
fn i35_a_right_press_on_a_dot_commits_and_opens_its_band_menu() {
    let mut rig = rig_of(&[bell(1000.0), bell(5000.0)], true);
    let (b1, b2) = (id(0), id(1));
    open_knob(&mut rig, KnobId::Freq);
    type_text(&mut rig, "2k");
    let depth = undo_depth(&rig);
    let at = dot(&rig, b2);
    rig.move_to(at.x, at.y);
    assert!(rig.app.entry().is_some(), "a move keeps the field");
    let (_, messages) = status_of(&mut rig, press(mouse::Button::Right));
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, crate::app::Message::Entry(_))),
        "the commit is published: {messages:?}"
    );
    assert_eq!(rig.app.entry(), None, "the field closed");
    assert_eq!(params(&rig, b1).freq_hz, 2000.0, "the typed value applied");
    assert_eq!(params(&rig, b2).freq_hz, 5000.0);
    assert_eq!(undo_depth(&rig), depth + 1, "one undo state");
    assert_eq!(menu_target(&rig), Some(Target::Band(b2)), "B2's band menu");
    rig.mock.assert_bracketed();
    let (_, up) = status_of(&mut rig, release(mouse::Button::Right));
    // The same right click on B2's dot on a twin rig with no field open: what a right press
    // does there, the yardstick for everything after the press.
    let mut twin = rig_of(&[bell(1000.0), bell(5000.0)], true);
    twin.move_to(at.x, at.y);
    let _ = status_of(&mut twin, press(mouse::Button::Right));
    assert_eq!(menu_target(&twin), Some(Target::Band(b2)));
    let (_, twin_up) = status_of(&mut twin, release(mouse::Button::Right));
    assert_eq!(
        up, twin_up,
        "the release reaches what is beneath, as without a field"
    );
    assert_eq!(
        menu_target(&rig),
        Some(Target::Band(b2)),
        "released: still open"
    );
    assert_eq!(
        rig.app.state().selection.bands(),
        twin.app.state().selection.bands(),
        "the right press selects as without a field"
    );
    // Then Escape and a left click on the empty plot: the click acts as on the twin.
    let after = |rig: &mut Rig| {
        assert_eq!(named(rig, Named::Escape), Captured);
        assert_eq!(menu_target(rig), None, "Escape closes the menu");
        let empty = crate::scenes::on_plot(rig.app.regions(), crate::scenes::SINGLE_CLICK_AT);
        rig.move_to(empty.x, empty.y);
        let down = status_of(rig, press(mouse::Button::Left)).1;
        let up = status_of(rig, release(mouse::Button::Left)).1;
        let state = rig.app.state();
        (
            down,
            up,
            state.used_bands(),
            state.selection.bands().to_vec(),
        )
    };
    past_double_click_window();
    let (down, up, used, selection) = after(&mut rig);
    let (twin_down, twin_up, twin_used, twin_selection) = after(&mut twin);
    // The press carries its own time; the rest as on the twin.
    assert_eq!(down.len(), twin_down.len(), "the press: {down:?}");
    assert_eq!(up, twin_up, "the release");
    assert_eq!((used, selection), (twin_used, twin_selection), "its result");
}

/// A right press on the edited band's own dot, when the commit moves that dot: the press acts
/// where the commit leaves things. The commit runs first, the dot has gone from under the
/// pointer, so the press does what it does at that spot on a twin rig whose band already
/// sits at the typed frequency with no field open (here: the background menu).
#[test]
fn i35_a_right_press_on_the_moving_dot_acts_where_the_commit_leaves_it() {
    let mut rig = rig_of(&[bell(1000.0), bell(5000.0)], true);
    let b1 = id(0);
    open_knob(&mut rig, KnobId::Freq);
    type_text(&mut rig, "2k");
    let depth = undo_depth(&rig);
    let at = dot(&rig, b1);
    rig.move_to(at.x, at.y);
    let _ = status_of(&mut rig, press(mouse::Button::Right));
    assert_eq!(rig.app.entry(), None, "the field closed");
    assert_eq!(params(&rig, b1).freq_hz, 2000.0, "the typed value applied");
    assert_eq!(undo_depth(&rig), depth + 1, "one undo state");
    assert!(dot(&rig, b1).x > at.x + 50.0, "the dot moved away");
    let mut twin = rig_of(&[bell(2000.0), bell(5000.0)], true);
    twin.move_to(at.x, at.y);
    let _ = status_of(&mut twin, press(mouse::Button::Right));
    assert_eq!(menu_target(&twin), Some(Target::Background));
    assert_eq!(
        menu_target(&rig),
        menu_target(&twin),
        "the menu at that spot"
    );
    assert_eq!(
        rig.app.state().selection.bands(),
        twin.app.state().selection.bands(),
        "the selection as at that spot"
    );
    rig.mock.assert_bracketed();
}

/// A right press on the open field goes to the field and is captured: the field stays open
/// with its text; its release is captured too.
#[test]
fn i35_a_right_press_on_the_field_keeps_it_open() {
    let mut rig = rig_of(&[bell(1000.0), bell(5000.0)], true);
    open_knob(&mut rig, KnobId::Freq);
    type_text(&mut rig, "2k");
    let open = rig.app.entry().expect("open");
    let r = entry::rect(rig.app.state(), open, REFERENCE_SIZE, rig.app.regions()).expect("placed");
    rig.move_to(r.center_x(), r.center_y());
    let (captured, _) = status_of(&mut rig, press(mouse::Button::Right));
    assert!(captured, "the press goes to the field");
    let (captured, _) = status_of(&mut rig, release(mouse::Button::Right));
    assert!(captured, "and its release");
    assert_eq!(field(&rig), Some((FieldId::Frequency, "2k".into())));
    assert_eq!(menu_target(&rig), None);
    assert_eq!(params(&rig, id(0)).freq_hz, 1000.0, "nothing applied yet");
}

/// A middle press on B2's dot with the field open only commits and closes it: captured, its
/// release too; no menu, the selection stays on B1.
#[test]
fn i35_a_middle_press_outside_only_commits() {
    let mut rig = rig_of(&[bell(1000.0), bell(5000.0)], true);
    open_knob(&mut rig, KnobId::Freq);
    type_text(&mut rig, "2k");
    let at = dot(&rig, id(1));
    rig.move_to(at.x, at.y);
    let (captured, _) = status_of(&mut rig, press(mouse::Button::Middle));
    assert!(captured, "the middle press is the click-away, captured");
    let (captured, _) = status_of(&mut rig, release(mouse::Button::Middle));
    assert!(captured, "its release is owed and swallowed");
    assert_eq!(rig.app.entry(), None);
    assert_eq!(params(&rig, id(0)).freq_hz, 2000.0);
    assert_eq!(menu_target(&rig), None, "no menu");
    assert_eq!(rig.app.state().selection.bands(), [id(0)], "selection kept");
}

// ---- Row 6: a third quick press after a field closed --------------------------------------

/// At `at`: press, release, press (opens a field: `open` true), release; `text` + Enter closes
/// it; a press at once at the same pixel opens nothing, and the next press pairs with it and
/// opens the field. Each press within the double-click window of the one before.
fn third_press_is_a_single_click(rig: &mut Rig, at: Point, text: &str) {
    rig.move_to(at.x, at.y);
    let _ = send_status(rig, left(true));
    let _ = send_status(rig, left(false));
    let opening = Instant::now();
    let _ = send_status(rig, left(true));
    assert!(any_open(rig), "the double-click opens a field at {at:?}");
    let _ = send_status(rig, left(false));
    type_text(rig, text);
    assert_eq!(named(rig, Named::Enter), Captured);
    assert!(!any_open(rig), "Enter closes it");
    let third = Instant::now();
    let _ = send_status(rig, left(true));
    let gap = third.duration_since(opening).as_secs_f64() * 1000.0;
    assert!(gap < DOUBLE_CLICK_MS, "the third press {gap} ms after");
    assert!(
        !any_open(rig),
        "the third press is a single click at {at:?}"
    );
    let _ = send_status(rig, left(false));
    let fourth = Instant::now();
    let _ = send_status(rig, left(true));
    let gap = fourth.duration_since(third).as_secs_f64() * 1000.0;
    assert!(gap < DOUBLE_CLICK_MS, "the fourth press {gap} ms after");
    assert!(any_open(rig), "the fourth press pairs and opens at {at:?}");
    let _ = send_status(rig, left(false));
}

#[test]
fn i35_third_press_on_a_knob_value() {
    let mut rig = rig_of(&[bell(1000.0)], true);
    let at = value_at(&rig, KnobId::Freq);
    third_press_is_a_single_click(&mut rig, at, "1000");
    assert_eq!(field(&rig).map(|f| f.0), Some(FieldId::Frequency));
}

#[test]
fn i35_third_press_on_a_dot() {
    let mut rig = rig_of(&[bell(1000.0)], false);
    let at = dot(&rig, id(0));
    third_press_is_a_single_click(&mut rig, at, "1000");
    assert_eq!(field(&rig).map(|f| f.0), Some(FieldId::Frequency));
    assert_eq!(rig.app.state().used_bands(), [id(0)], "nothing created");
}

#[test]
fn i35_third_press_on_the_box_values() {
    let cases = [
        (bell(1000.0), Field::Freq, FieldId::Frequency, "1000"),
        (bell(1000.0), Field::Gain, FieldId::Gain, "0"),
        (bell(1000.0), Field::Q, FieldId::Q, "1"),
        (
            BandParams::default_for(Shape::LowCut),
            Field::Slope,
            FieldId::Slope,
            "12",
        ),
    ];
    for (band, value, want, text) in cases {
        let mut rig = rig_of(&[band], false);
        let d = dot(&rig, id(0));
        rig.move_to(d.x, d.y);
        let at = box_value(&rig, value);
        third_press_is_a_single_click(&mut rig, at, text);
        assert_eq!(field(&rig).map(|f| f.0), Some(want), "{value:?}");
        assert_eq!(params(&rig, id(0)), band, "{value:?}: nothing changed");
    }
}

#[test]
fn i35_third_press_on_the_drawer_numbers() {
    for (control, want, text) in [
        (Control::GainValue, OutputField::Gain, "0"),
        (Control::DepthValue, OutputField::Depth, "100"),
    ] {
        let mut rig = Rig::product();
        open_drawer(&mut rig);
        let at = control_at(&rig, control);
        third_press_is_a_single_click(&mut rig, at, text);
        assert_eq!(output_field(&rig).map(|f| f.0), Some(want), "{control:?}");
        assert!(
            rig.mock
                .calls()
                .iter()
                .all(|c| !matches!(c, crate::backend::Call::Set(ParamId::Output(_), _))),
            "{control:?}: nothing set"
        );
    }
}

/// The bar's output number: the double-click opens the drawer with the gain field; after Enter
/// the third press is a single click (it toggles the drawer), the fourth pairs with it and
/// opens the field again.
#[test]
fn i35_third_press_on_the_bar_output_number() {
    let mut rig = Rig::product();
    let r: Rectangle = readout_rect(rig.app.regions(), REFERENCE_SIZE, Readout::OutputGain);
    third_press_is_a_single_click(&mut rig, r.center(), "0");
    assert_eq!(output_field(&rig).map(|f| f.0), Some(OutputField::Gain));
    assert!(on_gain_nothing_set(&rig));
}

fn on_gain_nothing_set(rig: &Rig) -> bool {
    call_kinds(rig)
        .iter()
        .all(|&(p, k)| p != OUT_GAIN || k != 's')
}
