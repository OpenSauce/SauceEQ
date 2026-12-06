//! Keyboard shortcuts SauceEQ adds of its own: Delete, Backspace, Ctrl+Z and Ctrl+A are
//! SauceEQ's decisions (the measured product does nothing on them), so the rows are judged
//! against those decisions. Each command is a
//! button reached from the keyboard, or the lasso's selection of every band:
//!
//! - Delete or Backspace: the band panel's ✕ (`panel::buttons::delete`);
//! - Ctrl+Z: the Undo arrow; Ctrl+Shift+Z or Ctrl+Y: the Redo arrow;
//! - Ctrl+A: every band selected (`graph::interaction::Action::SetSelection`);
//! - Ctrl+C: the right-click menus' Copy on the selected bands; Ctrl+V: their Paste
//!   (`menus::context::actions`).
//!
//! Pure: what a key press means ([`command`]) and when a press is an auto-repeat
//! ([`Repeats`]). The display canvas (`graph`) delivers the presses; `app` decides whether a
//! layer owns the keyboard and carries the command out.
//!
//! Also the one rule every widget that keeps the held modifiers follows ([`held_after`]).

use std::time::{Duration, Instant};

use iced::keyboard::{Key, Modifiers, key::Named};

/// What a shortcut does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyCommand {
    /// The panel's ✕: deletes every selected band.
    Delete,
    /// The Undo arrow.
    Undo,
    /// The Redo arrow.
    Redo,
    /// Selects every band.
    SelectAll,
    /// Copies the selected bands (the menus' Copy).
    Copy,
    /// Pastes the clipboard's bands (the menus' Paste).
    Paste,
}

/// The modifiers held after `event`, when the event says (issue #16): a `ModifiersChanged`
/// names them; a focus change (`window::Event::Focused` or `Unfocused`) clears them. The shell
/// (`iced_baseview`) empties its own copy on either focus event without a `ModifiersChanged`
/// and from then on reports only a change against that empty copy (the modifiers every pointer
/// event carries), so a Shift released while the window was unfocused is never reported: a
/// widget that kept Shift would stay fine. Clearing with the shell keeps the two copies equal,
/// and a key still held is reported again at the next pointer event. A cursor leaving or
/// entering the window changes neither copy (the shell keeps its own then), so it clears
/// nothing. Every other event: `None`, the held modifiers unchanged.
#[must_use]
pub fn held_after(event: &iced::Event) -> Option<Modifiers> {
    use iced::{Event, keyboard, window};
    match event {
        Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => Some(*m),
        Event::Window(window::Event::Focused | window::Event::Unfocused) => {
            Some(Modifiers::empty())
        }
        _ => None,
    }
}

/// The command a press of `key` with `modifiers` gives, `repeat` if it is an auto-repeat:
/// Delete / Backspace with no Ctrl, Alt, Shift or Super → [`KeyCommand::Delete`]; Ctrl+Z →
/// [`KeyCommand::Undo`]; Ctrl+Shift+Z or Ctrl+Y → [`KeyCommand::Redo`]; Ctrl+A →
/// [`KeyCommand::SelectAll`]; Ctrl+C → [`KeyCommand::Copy`]; Ctrl+V → [`KeyCommand::Paste`];
/// with Alt or Super held, or anything else, nothing. Letters in either case (with Ctrl held
/// baseview on X11 reports the US-QWERTY letter of the key's position, for these as for the
/// others). A repeated Delete gives nothing: ✕ selects the next band, so a held key would delete
/// band after band. A repeated Ctrl+A, Ctrl+C or Ctrl+V gives nothing either; repeated Undo /
/// Redo keys step.
#[must_use]
pub fn command(key: &Key, modifiers: Modifiers, repeat: bool) -> Option<KeyCommand> {
    let (ctrl, shift) = (modifiers.command(), modifiers.shift());
    // The platform's other key excludes the shortcuts as Alt does: Super (logo) on Linux and
    // Windows, where the command key is Ctrl; Control on macOS, where it is Cmd (logo).
    let other = if cfg!(target_os = "macos") {
        modifiers.control()
    } else {
        modifiers.logo()
    };
    let alt = modifiers.alt() || other;
    let letter = match key.as_ref() {
        Key::Named(Named::Delete | Named::Backspace) => {
            let plain = !(ctrl || modifiers.control() || shift || alt);
            return (plain && !repeat).then_some(KeyCommand::Delete);
        }
        Key::Character(letter) if ctrl && !alt => letter,
        _ => return None,
    };
    let is = |l: &str| letter.eq_ignore_ascii_case(l);
    match shift {
        false if is("z") => Some(KeyCommand::Undo),
        true if is("z") => Some(KeyCommand::Redo),
        false if is("y") => Some(KeyCommand::Redo),
        false if is("a") && !repeat => Some(KeyCommand::SelectAll),
        // SauceEQ's own keys. SauceEQ's choice: one copy
        // and one paste per press, so a held Ctrl+V pastes once (each paste would add bands).
        false if is("c") && !repeat => Some(KeyCommand::Copy),
        false if is("v") && !repeat => Some(KeyCommand::Paste),
        _ => None,
    }
}

/// The longest gap between a key's release and its next press that still counts as one
/// auto-repeat ([`Repeats`]). An X11 server repeat is a release and a press with the same
/// timestamp, drained together and delivered in one event batch (microseconds apart here); a
/// finger needs tens of milliseconds to lift and press a key again.
// INFERRED: SauceEQ's own guess, not measured — confirm at the hands-on (a held Delete
// deletes one band; two quick taps delete two)
pub const AUTOREPEAT_PAIR_GAP: Duration = Duration::from_millis(20);

// The window must stay far below a deliberate re-press (≥ 50 ms) and above one batch.
const _: () =
    assert!(AUTOREPEAT_PAIR_GAP.as_millis() >= 5 && AUTOREPEAT_PAIR_GAP.as_millis() <= 30);

/// Which presses are auto-repeats. iced marks them (`KeyPressed::repeat`), but baseview 0.4.2
/// on X11 never does (`platform/x11/keyboard.rs`: `repeat: false` on every event) and X11
/// repeats a held key as a release-press pair, so a press of the key released less than
/// [`AUTOREPEAT_PAIR_GAP`] before is a repeat too.
#[derive(Clone, Debug, Default)]
pub struct Repeats {
    /// The key released last and when.
    released: Option<(Key, Instant)>,
}

impl Repeats {
    /// `key` was released `at`.
    pub fn release(&mut self, key: &Key, at: Instant) {
        self.released = Some((key.clone(), at));
    }

    /// `key` was pressed `at` (`repeat`: iced's flag); whether the press is an auto-repeat.
    pub fn press(&mut self, key: &Key, repeat: bool, at: Instant) -> bool {
        let pair = self.released.take().is_some_and(|(released, t)| {
            released == *key && at.saturating_duration_since(t) <= AUTOREPEAT_PAIR_GAP
        });
        repeat || pair
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `held_after`: a `ModifiersChanged` names the modifiers, either focus change clears them,
    /// the cursor leaving or entering and a pointer event say nothing.
    #[test]
    fn held_after_reads_changes_and_clears_on_focus() {
        use iced::{Event, Point, keyboard, mouse, window};
        let shift = Event::Keyboard(keyboard::Event::ModifiersChanged(Modifiers::SHIFT));
        assert_eq!(held_after(&shift), Some(Modifiers::SHIFT));
        for focus in [window::Event::Focused, window::Event::Unfocused] {
            let got = held_after(&Event::Window(focus.clone()));
            assert_eq!(got, Some(Modifiers::empty()), "{focus:?}");
        }
        let moved = mouse::Event::CursorMoved {
            position: Point::ORIGIN,
        };
        for m in [mouse::Event::CursorLeft, mouse::Event::CursorEntered, moved] {
            assert_eq!(held_after(&Event::Mouse(m)), None, "{m:?}");
        }
    }
    use KeyCommand::{Copy, Delete, Paste, Redo, SelectAll, Undo};

    // The keys' tables:
    // Delete / Backspace alone and not repeated; Ctrl+Z (repeats step); Ctrl+Shift+Z,
    // Ctrl+Y; Ctrl+A, Ctrl+C and Ctrl+V not repeated; letters in either case; with Alt or Super
    // (logo), with Shift on A / C / V, or without Ctrl, nothing.
    #[test]
    fn the_command_table() {
        // `ctrl` is the platform's command key (Cmd on macOS), `logo` the other one (Ctrl there).
        let (none, ctrl) = (Modifiers::empty(), Modifiers::COMMAND);
        let logo = if cfg!(target_os = "macos") {
            Modifiers::CTRL
        } else {
            Modifiers::LOGO
        };
        let (shift, alt) = (Modifiers::SHIFT, Modifiers::ALT);
        let (del, back) = (Key::Named(Named::Delete), Key::Named(Named::Backspace));
        let ch = |c: &str| Key::Character(c.into());
        let table = [
            (&del, none, false, Some(Delete)),
            (&back, none, false, Some(Delete)),
            (&del, none, true, None),
            (&back, none, true, None),
            (&del, shift, false, None),
            (&back, ctrl, false, None),
            (&del, alt, false, None),
            (&del, logo, false, None),
            (&ch("z"), ctrl | logo, false, None),
            (&ch("z"), ctrl, false, Some(Undo)),
            (&ch("Z"), ctrl, false, Some(Undo)),
            (&ch("z"), ctrl, true, Some(Undo)),
            (&ch("z"), ctrl | shift, false, Some(Redo)),
            (&ch("Z"), ctrl | shift, true, Some(Redo)),
            (&ch("y"), ctrl, false, Some(Redo)),
            (&ch("Y"), ctrl, true, Some(Redo)),
            (&ch("y"), ctrl | shift, false, None),
            (&ch("z"), ctrl | alt, false, None),
            (&ch("y"), ctrl | alt, false, None),
            (&ch("z"), none, false, None),
            (&ch("z"), shift, false, None),
            (&ch("a"), ctrl, false, Some(SelectAll)),
            (&ch("A"), ctrl, false, Some(SelectAll)),
            (&ch("a"), ctrl, true, None),
            (&ch("a"), none, false, None),
            (&ch("a"), ctrl | shift, false, None),
            (&ch("a"), ctrl | alt, false, None),
            (&ch("c"), ctrl, false, Some(Copy)),
            (&ch("C"), ctrl, false, Some(Copy)),
            (&ch("c"), ctrl, true, None),
            (&ch("c"), none, false, None),
            (&ch("c"), ctrl | shift, false, None),
            (&ch("c"), ctrl | alt, false, None),
            (&ch("c"), ctrl | logo, false, None),
            (&ch("v"), ctrl, false, Some(Paste)),
            (&ch("V"), ctrl, false, Some(Paste)),
            (&ch("v"), ctrl, true, None),
            (&ch("V"), ctrl, true, None),
            (&ch("v"), none, false, None),
            (&ch("v"), ctrl | shift, false, None),
            (&ch("v"), ctrl | alt, false, None),
            (&ch("v"), ctrl | logo, false, None),
            (&ch("x"), ctrl, false, None),
            (&Key::Named(Named::Escape), none, false, None),
        ];
        for (key, m, repeat, want) in table {
            assert_eq!(
                command(key, m, repeat),
                want,
                "{key:?} {m:?} repeat {repeat}"
            );
        }
    }

    /// The X11 repeat pair: a press of the key just released (same batch) is a repeat; a press
    /// 50 ms after the release (a deliberate second press), of another key, or with no release
    /// before it, is not; iced's own flag always is.
    #[test]
    fn a_release_press_pair_inside_the_gap_is_a_repeat() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let del = Key::Named(Named::Delete);
        let mut r = Repeats::default();
        assert!(!r.press(&del, false, t0), "the first press");
        assert!(r.press(&del, true, ms(500)), "iced's flag");
        r.release(&del, ms(540));
        assert!(r.press(&del, false, ms(540)), "same instant: X11 repeat");
        r.release(&del, ms(580));
        assert!(r.press(&del, false, ms(600)), "20 ms: still a repeat");
        r.release(&del, ms(640));
        assert!(!r.press(&del, false, ms(661)), "21 ms: a new press");
        r.release(&del, ms(700));
        assert!(!r.press(&del, false, ms(750)), "50 ms later: a new press");
        r.release(&Key::Character("a".into()), ms(800));
        assert!(!r.press(&del, false, ms(800)), "another key's release");
        assert!(!r.press(&del, false, ms(800)), "no release before it");
    }
}
