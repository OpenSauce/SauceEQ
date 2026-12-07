//! Ctrl shortcuts through the live iced tree follow the letter printed on the key (issue #30):
//! a German layout's key printed Z (the US Y position) undoes, its key printed Y redoes, and a
//! Russian layout's key at the US Z undoes by position.

use iced::keyboard::{self, Key, key, key::Code, key::Named};

use super::typed_entry::two_bells_by;
use super::*;

/// A press of the key printing `printed` at `at`, Ctrl (the command key) held.
fn ctrl_press(printed: &str, at: Code) -> Event {
    let k = Key::Character(printed.into());
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: k.clone(),
        modified_key: k,
        physical_key: key::Physical::Code(at),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::COMMAND,
        text: None,
        repeat: false,
    })
}

/// A press (`pressed`) or release of Up, no modifiers, at its own key.
fn up(pressed: bool) -> Event {
    let k = Key::Named(Named::ArrowUp);
    let (modifiers, location) = (keyboard::Modifiers::empty(), keyboard::Location::Standard);
    let physical_key = key::Physical::Code(Code::ArrowUp);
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

fn gain_0(rig: &Rig) -> f64 {
    rig.app.state().snapshot.bands[0].params.gain_db
}

/// Band 0 (a Bell at 2 kHz, 0 dB) selected, raised to +1 dB by Up (one undo state): Ctrl + "z"
/// at the US Y position (German) → 0 dB; Ctrl + "y" at the US Z → +1 dB again; Ctrl + "я" at the
/// US Z (Russian) → 0 dB; every host call bracketed.
#[test]
fn row_30_a_german_ctrl_z_undoes_through_iced() {
    let mut rig = two_bells_by(Rig::product_with);
    rig.send_event(up(true));
    rig.send_event(up(false));
    let later = Instant::now() + Duration::from_millis(25);
    rig.app.update(crate::app::Message::Tick(later));
    assert!((gain_0(&rig) - 1.0).abs() < 1e-9, "{}", gain_0(&rig));
    assert_eq!(undo_depth(&rig), 1);

    rig.send_event(ctrl_press("z", Code::KeyY));
    assert!(gain_0(&rig).abs() < 1e-9, "German Ctrl+Z: {}", gain_0(&rig));
    assert_eq!(undo_depth(&rig), 0);

    rig.send_event(ctrl_press("y", Code::KeyZ));
    assert!(
        (gain_0(&rig) - 1.0).abs() < 1e-9,
        "German Ctrl+Y: {}",
        gain_0(&rig)
    );
    assert_eq!(undo_depth(&rig), 1);

    rig.send_event(ctrl_press("я", Code::KeyZ));
    assert!(
        gain_0(&rig).abs() < 1e-9,
        "Russian Ctrl+Я: {}",
        gain_0(&rig)
    );
    rig.mock.assert_bracketed();
}
