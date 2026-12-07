//! Typed entry on the panel knobs through iced:
//! real mouse, keyboard and window events into the live widget tree at 1187 × 712, every
//! published message through `SauceApp::update`, the frame drawn by the headless renderer.

use iced::keyboard::{self, key};
use sauceeq_dsp::band::BandId;

use super::*;
use crate::app::Message;
use crate::entry;
use crate::panel::{KnobId, Model, widget};
use crate::widgets::entry_logic::FieldId;
use crate::widgets::text_entry::{Mark, Shown};

use iced::event::Status::Captured;

pub(crate) fn id(i: u8) -> BandId {
    BandId::new(i).expect("id")
}

/// [`two_bells`] built by `make` (`Rig::with` on the reference, `Rig::product_with` for a pixel
/// test).
pub(crate) fn two_bells_by(make: fn(EqSnapshot) -> Rig) -> Rig {
    let mut snapshot = EqSnapshot::default();
    for (slot, (freq_hz, gain_db)) in snapshot.bands.iter_mut().zip([(2000.0, 0.0), (200.0, 6.0)]) {
        let params = BandParams {
            freq_hz,
            gain_db,
            ..BandParams::default_for(Shape::Bell)
        };
        *slot = BandSlot {
            used: true,
            params,
            solo: false,
        };
    }
    let mut rig = make(snapshot);
    rig.app.state_mut().select_only(id(0));
    rig
}

/// The centre of `knob` on the panel as drawn now.
fn knob_at(rig: &Rig, knob: KnobId) -> Point {
    let model = Model::of(rig.app.state()).expect("panel shown");
    let o = widget::origin(&model, REFERENCE_SIZE, rig.app.regions()).expect("fits");
    knob.centre_on(o, rig.app.regions())
}

/// The middle of `knob`'s value text on the panel as drawn now (where its typed field opens,
/// `entry::value_area`): a double-click there opens the field.
fn value_at(rig: &Rig, knob: KnobId) -> Point {
    let area = entry::value_area(rig.app.regions(), knob);
    knob_at(rig, knob) + (area.center() - Point::ORIGIN)
}

/// One shell iteration for `event` (the cursor following a move), its status and messages.
pub(crate) fn send_status(rig: &mut Rig, event: Event) -> (iced::event::Status, Vec<Message>) {
    if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
        rig.cursor = mouse::Cursor::Available(position);
    }
    let cache = std::mem::take(&mut rig.cache);
    let mut ui = UserInterface::build(rig.app.view(), REFERENCE_SIZE, cache, &mut rig.renderer);
    let mut messages = Vec::new();
    let (events, r) = ([event], &mut rig.renderer);
    let (_, status) = ui.update(&events, rig.cursor, r, &mut clipboard::Null, &mut messages);
    rig.cache = ui.into_cache();
    for m in &messages {
        rig.app.update(m.clone());
    }
    (status[0], messages)
}

pub(crate) fn left(pressed: bool) -> Event {
    let b = mouse::Button::Left;
    Event::Mouse(match pressed {
        true => mouse::Event::ButtonPressed(b),
        false => mouse::Event::ButtonReleased(b),
    })
}

/// A key press carrying `text` as baseview delivers it (the character even with Ctrl held).
pub(crate) fn char_key(c: &str, modifiers: keyboard::Modifiers) -> Event {
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: keyboard::Key::Character(c.into()),
        modified_key: keyboard::Key::Character(c.into()),
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: keyboard::Location::Standard,
        modifiers,
        text: Some(c.into()),
        repeat: false,
    })
}

/// Types `text`, one key press per character, each its own shell iteration; each is captured.
pub(crate) fn type_text(rig: &mut Rig, text: &str) {
    for c in text.chars() {
        let (status, _) = send_status(rig, char_key(&c.to_string(), keyboard::Modifiers::empty()));
        assert_eq!(status, Captured, "{c:?} goes to the field");
    }
}

pub(crate) fn named(rig: &mut Rig, k: key::Named) -> iced::event::Status {
    send_status(rig, key_event(k)).0
}

/// The open field's field and text.
pub(crate) fn field(rig: &Rig) -> Option<(FieldId, String)> {
    let s = rig.app.entry()?.session();
    Some((s.field(), s.text().to_owned()))
}

/// The open field as drawn ([`Shown`]: its text and its caret or selection), read through the
/// live widget tree; `None` while no field is open.
fn shown(rig: &mut Rig) -> Option<Shown> {
    use iced::advanced::widget::{Id, Operation};
    struct Find(Option<Shown>);
    impl Operation for Find {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }
        fn custom(&mut self, _: Option<&Id>, _: iced::Rectangle, state: &mut dyn std::any::Any) {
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

/// Double-clicks the FREQ value text of the shown band ([`open_knob`]).
pub(crate) fn open_freq(rig: &mut Rig) {
    open_knob(rig, KnobId::Freq);
}

/// Double-clicks `knob`'s value text of the shown band, the second release checked: it leaves
/// the field open and publishes nothing. (It goes on to the panel, which saw its press and takes
/// it; that the layer lets such a release through is `entry::layer`'s probe test.) A third quick
/// press on the same value text starts a new pair (`widgets::pairing`), so a second opening
/// within the double-click interval uses another knob.
pub(crate) fn open_knob(rig: &mut Rig, knob: KnobId) {
    let k = value_at(rig, knob);
    rig.move_to(k.x, k.y);
    let start = Instant::now();
    let _ = send_status(rig, left(true));
    let _ = send_status(rig, left(false));
    let (_, opened) = send_status(rig, left(true));
    let took = start.elapsed().as_secs_f64() * 1000.0;
    assert!(took <= DOUBLE_CLICK_MS, "double-click took {took} ms");
    assert!(
        opened.iter().any(|m| matches!(
            m,
            Message::Panel {
                action: crate::knob::KnobAction::RequestTextEntry,
                ..
            }
        )),
        "{opened:?}"
    );
    assert!(rig.app.entry().is_some(), "open after the second press");
    let (_, messages) = send_status(rig, left(false));
    assert_eq!(messages, [], "the second release");
    assert!(
        rig.app.entry().is_some(),
        "the second release does not close it"
    );
}

/// Double-click FREQ: the field is drawn on the knob (the whole text
/// selected, its rectangle drawn other than with the field closed) and holds the keyboard; "1k"
/// then Enter → 1000.0 Hz, one undo state. c6: the look lines (the field's ground
/// and selection colours) went to L-c6, retired by the fields' part c; F-c6 in their place.
#[test]
fn double_click_freq_type_1k_enter() {
    let mut rig = two_bells_by(Rig::product_with);
    let k = knob_at(&rig, KnobId::Freq);
    rig.move_to(k.x, k.y);
    let before = rig.frame();
    open_freq(&mut rig);
    assert_eq!(field(&rig), Some((FieldId::Frequency, "2000.0 Hz".into())));
    let open = rig.app.entry().expect("open");
    let r = entry::rect(rig.app.state(), open, REFERENCE_SIZE, rig.app.regions()).expect("placed");
    let img = rig.frame();
    // F-c6: the field shows its whole text selected, and ≥ 20 pixels of its rectangle differ
    // from a twin rig's frame after the same opening with the field closed by Escape.
    let whole = Mark::Selection(0, "2000.0 Hz".len());
    let text = "2000.0 Hz".to_owned();
    assert_eq!(shown(&mut rig), Some(Shown { text, mark: whole }));
    let mut twin = two_bells_by(Rig::product_with);
    let tk = knob_at(&twin, KnobId::Freq);
    twin.move_to(tk.x, tk.y);
    let _ = twin.frame();
    open_freq(&mut twin);
    assert_eq!(named(&mut twin, key::Named::Escape), Captured);
    assert_eq!(twin.app.entry(), None, "the twin's field closed");
    let closed = twin.frame();
    let (x0, y0) = (r.x as u32, r.y as u32);
    let (x1, y1) = (x0 + r.width as u32, y0 + r.height as u32);
    let differ = (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&p| rgb(&img, p) != rgb(&closed, p))
        .count();
    assert!(differ >= 20, "the field drawn: {differ} px differ");
    assert!(changed(&before, &img) > 0);

    type_text(&mut rig, "1k");
    assert_eq!(field(&rig), Some((FieldId::Frequency, "1k".into())));
    assert_eq!(rig.app.state().snapshot.band(id(0)).params.freq_hz, 2000.0);
    assert_eq!(named(&mut rig, key::Named::Enter), Captured);
    assert_eq!(rig.app.entry(), None);
    assert_eq!(rig.app.state().snapshot.band(id(0)).params.freq_hz, 1000.0);
    assert_eq!(rig.app.state().undo.past.len(), 1);
    rig.mock.assert_bracketed();
    assert_eq!(rig.mock.snapshot(), rig.app.state().snapshot);
}
