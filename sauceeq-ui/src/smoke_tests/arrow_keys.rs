//! The arrow keys through the live iced tree (issue #29): the display delivers an arrow's press
//! and release; an X11 release / press pair in one batch does not split a hold; a held-back
//! release ends it on a tick past the pair window; the range drop-down and a typed-entry field
//! keep their arrows.

use iced::keyboard::{self, Key, key, key::Named};

use super::typed_entry::{field, named, open_freq, two_bells_by};
use super::*;

/// A press (`pressed`) or release of `named`, no modifiers.
fn arrow(named: Named, pressed: bool) -> Event {
    let k = Key::Named(named);
    let (modifiers, location) = (keyboard::Modifiers::empty(), keyboard::Location::Standard);
    let physical_key = key::Physical::Unidentified(key::NativeCode::Unidentified);
    Event::Keyboard(if pressed {
        keyboard::Event::KeyPressed {
            key: k.clone(),
            modified_key: k,
            physical_key,
            location,
            modifiers,
            text: None,
            repeat: false,
        }
    } else {
        keyboard::Event::KeyReleased {
            key: k.clone(),
            modified_key: k,
            physical_key,
            location,
            modifiers,
        }
    })
}

/// One shell iteration for every event of `batch`, as the shell delivers a drained batch.
fn send_batch(rig: &mut Rig, batch: &[Event]) {
    let cache = std::mem::take(&mut rig.cache);
    let mut ui = UserInterface::build(rig.app.view(), REFERENCE_SIZE, cache, &mut rig.renderer);
    let mut messages = Vec::new();
    let r = &mut rig.renderer;
    let _ = ui.update(batch, rig.cursor, r, &mut clipboard::Null, &mut messages);
    rig.cache = ui.into_cache();
    for message in messages {
        rig.app.update(message);
    }
}

fn gain_0(rig: &Rig) -> f64 {
    rig.app.state().snapshot.bands[0].params.gain_db
}

/// The bands' 0 gain begun / ended on the host so far.
fn gain_brackets(rig: &Rig) -> (usize, usize) {
    let p = ParamId::Band(super::typed_entry::id(0), BandParam::Gain);
    let calls = rig.mock.calls();
    let begun = calls.iter().filter(|c| **c == Call::Begin(p)).count();
    let ended = calls.iter().filter(|c| **c == Call::End(p)).count();
    (begun, ended)
}

/// Band 0 (a Bell at 2 kHz, 0 dB) selected: Up pressed → +1 dB, gesture open; two X11 pairs
/// (release + press in one batch) → +3 dB, still one gesture; the release → nothing ends until a
/// tick past the pair window → one begin, one end, one undo state, every call bracketed.
#[test]
fn a_held_up_through_iced_is_one_gesture() {
    let mut rig = two_bells_by(Rig::product_with);
    rig.send_event(arrow(Named::ArrowUp, true));
    assert!((gain_0(&rig) - 1.0).abs() < 1e-9, "{}", gain_0(&rig));
    for _ in 0..2 {
        let pair = [arrow(Named::ArrowUp, false), arrow(Named::ArrowUp, true)];
        send_batch(&mut rig, &pair);
    }
    assert!((gain_0(&rig) - 3.0).abs() < 1e-9, "{}", gain_0(&rig));
    assert_eq!(gain_brackets(&rig), (1, 0), "open across the pairs");
    rig.send_event(arrow(Named::ArrowUp, false));
    assert_eq!(gain_brackets(&rig), (1, 0), "the release held back");
    let later = Instant::now() + Duration::from_millis(25);
    rig.app.update(crate::app::Message::Tick(later));
    assert_eq!(gain_brackets(&rig), (1, 1));
    assert_eq!(undo_depth(&rig), 1);
    rig.mock.assert_bracketed();
}

/// The range drop-down open: Down lights its row and moves no band; a typed-entry field open:
/// Left moves its caret (the field takes the key) and the frequency stays.
#[test]
fn menus_and_the_field_keep_their_arrows() {
    let mut rig = two_bells_by(Rig::product_with);
    let at = range_button_middle(&rig);
    click_at(&mut rig, at.x, at.y);
    assert!(range_open(&rig));
    assert!(
        rig.app
            .state()
            .selection
            .contains(super::typed_entry::id(0))
    );
    rig.send_event(arrow(Named::ArrowDown, true));
    rig.send_event(arrow(Named::ArrowDown, false));
    assert!(range_open(&rig), "the menu stays open");
    assert_eq!(gain_0(&rig), 0.0);
    assert!(rig.mock.calls().is_empty(), "{:?}", rig.mock.calls());

    let mut rig = two_bells_by(Rig::product_with);
    open_freq(&mut rig);
    let status = named(&mut rig, Named::ArrowLeft);
    assert_eq!(status, iced::event::Status::Captured, "the field's key");
    assert!(field(&rig).is_some(), "the field stays open");
    let hz = rig.app.state().snapshot.bands[0].params.freq_hz;
    assert_eq!(hz, 2000.0);
    assert_eq!(gain_brackets(&rig), (0, 0));
}

/// A press (`pressed`) or release of `key` on the keypad's 8 (`Code::Numpad8`) with `modifiers`.
fn kp8(key: Key, modifiers: keyboard::Modifiers, pressed: bool) -> Event {
    let physical_key = key::Physical::Code(key::Code::Numpad8);
    let location = keyboard::Location::Numpad;
    Event::Keyboard(if pressed {
        keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key,
            location,
            modifiers,
            text: None,
            repeat: false,
        }
    } else {
        keyboard::Event::KeyReleased {
            key: key.clone(),
            modified_key: key,
            physical_key,
            location,
            modifiers,
        }
    })
}

/// A keypad arrow hold with Shift changing mid-hold closes on its release: KP8 with NumLock off
/// is ArrowUp at the press and its first repeat; with Shift then down the shell reports the same
/// key as "8" (its repeats and its release). The release still ends the hold, matched by the
/// physical key: one begin, one end, one undo state.
#[test]
fn a_keypad_hold_with_shift_mid_hold_closes_on_release() {
    let (none, shift) = (keyboard::Modifiers::empty(), keyboard::Modifiers::SHIFT);
    let (up, eight) = (Key::Named(Named::ArrowUp), Key::Character("8".into()));
    let mut rig = two_bells_by(Rig::product_with);
    rig.send_event(kp8(up.clone(), none, true));
    send_batch(
        &mut rig,
        &[kp8(up.clone(), none, false), kp8(up, none, true)],
    );
    assert!((gain_0(&rig) - 2.0).abs() < 1e-9, "{}", gain_0(&rig));
    let shifted = [
        kp8(eight.clone(), shift, false),
        kp8(eight.clone(), shift, true),
    ];
    send_batch(&mut rig, &shifted);
    rig.send_event(kp8(eight, shift, false));
    assert_eq!(gain_brackets(&rig), (1, 0), "the release held back");
    let later = Instant::now() + Duration::from_millis(25);
    rig.app.update(crate::app::Message::Tick(later));
    assert_eq!(gain_brackets(&rig), (1, 1), "closed on the release");
    assert!((gain_0(&rig) - 2.0).abs() < 1e-9, "\"8\" steps nothing");
    assert_eq!(undo_depth(&rig), 1);
    rig.mock.assert_bracketed();
}
