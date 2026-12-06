//! Pure key handling and owner contract of the inline text entry
//! ([`super::text_entry`]), testable without iced.
//!
//! Generic over the owner's field key `K: Copy + Eq` and the parsed value `V`,
//! so the band fields ([`FieldId`], values [`FieldValue`]) and the output gain
//! button (plain `f64`) share one implementation; the owner supplies
//! parse and format. [`FieldId`] with [`parse_field`] / [`format_field`] is the
//! convenience for the band fields; which of them a band steps through, and
//! the text each opens with, is `crate::entry`.
//!
//! Two halves:
//!
//! - **Widget side** — [`on_key`] / [`on_focus_lost`]: a key (or a click
//!   away) plus the field and its text → the [`EntryEvent`] the widget
//!   publishes. The widget never parses.
//! - **Owner side** — [`EntrySession`]: what the owner (parameter box, knob,
//!   output section) does with an [`EntryEvent`]: parse, apply, step to the
//!   next field ([`step`]), or keep the field open with its text selected
//!   again on a parse failure. Events naming another field than the open one
//!   are ignored (a Tab and further input in one event batch must not land on
//!   the next field).
//!
//! Measured behaviour (VERIFIED unless noted): Tab commits the
//! field at once and opens the next with its whole value selected; on a Low
//! Cut Frequency → Q → Slope → Frequency, Shift+Tab backwards
//! (Bell Frequency → Gain → Q). Enter commits valid text and keeps
//! invalid text open, selected. **Escape commits** like Enter
//! (two key paths). A click on the plot closes the field
//! (commit INFERRED). Each choice is a named constant in
//! [`super::constants`] or documented on the function.

use std::sync::atomic::{AtomicU64, Ordering};

use sauceeq_dsp::band::Slope;
use sauceeq_dsp::units::{format, parse};

use super::constants::{CLICK_AWAY_COMMITS, ESCAPE_CANCELS, PARSE_FAILURE_KEEPS_OPEN, TAB_COMMITS};

/// A typed-entry field of a band (the parameter display's values, the panel's
/// knobs). The band-field key for the generic entry; other owners use their
/// own key type. Which fields a band has, in which Tab order, is
/// `crate::entry::fields`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FieldId {
    /// Band frequency.
    Frequency,
    /// Band gain (shapes with gain only).
    Gain,
    /// Band Q.
    Q,
    /// Band slope (shapes without gain: the box's slope row is a text field,
    /// "12 dB/oct" opened by Tab).
    Slope,
}

/// The gain shapes' fields in Tab order. A gainless band's
/// order is Frequency → Q → Slope (`crate::entry::fields`).
// Order Frequency → Gain → Q, VERIFIED (two Tabs from
// the frequency reach Q).
pub const TAB_ORDER: [FieldId; 3] = [FieldId::Frequency, FieldId::Gain, FieldId::Q];

/// A band field's value: a number for frequency (Hz), gain (dB) and Q, a
/// [`Slope`] for the slope field.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FieldValue {
    /// Frequency in Hz, gain in dB or Q, as parsed (not clamped).
    Number(f64),
    /// A slope, as parsed (not clamped to the shape).
    Slope(Slope),
}

impl FieldValue {
    /// The number, `None` for a slope.
    #[must_use]
    pub fn number(self) -> Option<f64> {
        match self {
            Self::Number(v) => Some(v),
            Self::Slope(_) => None,
        }
    }

    /// The slope, `None` for a number.
    #[must_use]
    pub fn slope(self) -> Option<Slope> {
        match self {
            Self::Slope(s) => Some(s),
            Self::Number(_) => None,
        }
    }
}

impl From<f64> for FieldValue {
    fn from(v: f64) -> Self {
        Self::Number(v)
    }
}

impl From<Slope> for FieldValue {
    fn from(s: Slope) -> Self {
        Self::Slope(s)
    }
}

/// Tab direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Tab.
    Forward,
    /// Shift+Tab (VERIFIED on a Low Cut: Frequency → Slope).
    Backward,
}

/// The keys the entry reacts to, independent of iced's key type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKey {
    /// Enter / Return (including keypad Enter).
    Enter,
    /// Escape.
    Escape,
    /// Tab.
    Tab,
    /// Anything else: left to the text field (editing, cursor movement).
    Other,
}

/// What the entry widget reports to its owner, for the field `K` it was
/// opened on, with the field's text where the owner may need it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryEvent<K> {
    /// Apply the typed text (Enter; Escape, since `!ESCAPE_CANCELS`).
    Commit(K, String),
    /// Close without applying. [`on_key`] never sends it while
    /// [`ESCAPE_CANCELS`] is `false` (Escape commits); an
    /// owner may still send it to drop a field (the session closes untouched).
    Cancel(K),
    /// Tab / Shift+Tab with the field's text: the owner applies it while
    /// [`TAB_COMMITS`] and moves to the next / previous field of its list.
    Step(K, Direction, String),
    /// A click outside the field took its focus, holding this text. The field
    /// no longer has keyboard focus, so the owner closes it; the text is
    /// applied while [`CLICK_AWAY_COMMITS`] (closing VERIFIED,
    /// applying INFERRED).
    FocusLost(K, String),
}

impl<K: Copy> EntryEvent<K> {
    /// The field the event is about.
    #[must_use]
    pub fn field(&self) -> K {
        match self {
            Self::Commit(k, _) | Self::Cancel(k) | Self::Step(k, _, _) | Self::FocusLost(k, _) => {
                *k
            }
        }
    }
}

/// Maps a key press in the open entry of `field` (current text `text`) to
/// the event the widget publishes, or `None` when the text field should
/// handle the key itself.
///
/// - Enter → [`EntryEvent::Commit`] with the text (VERIFIED);
/// - Escape → [`EntryEvent::Commit`] like Enter, since [`ESCAPE_CANCELS`] is
///   `false` (VERIFIED on two key paths);
/// - Tab → [`EntryEvent::Step`] forward, Shift+Tab backward, with
///   the text.
#[must_use]
pub fn on_key<K>(key: EntryKey, shift: bool, field: K, text: &str) -> Option<EntryEvent<K>> {
    match key {
        EntryKey::Enter => Some(EntryEvent::Commit(field, text.to_owned())),
        EntryKey::Escape if ESCAPE_CANCELS => Some(EntryEvent::Cancel(field)),
        EntryKey::Escape => Some(EntryEvent::Commit(field, text.to_owned())),
        EntryKey::Tab => Some(EntryEvent::Step(
            field,
            if shift {
                Direction::Backward
            } else {
                Direction::Forward
            },
            text.to_owned(),
        )),
        EntryKey::Other => None,
    }
}

/// The modifiers held with a key press, as [`drops_chord`] reads them. The caller reads
/// the four flags from iced's `Modifiers`, so this module stays platform-free.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Chord {
    /// Ctrl, on every platform.
    pub control: bool,
    /// The platform's command modifier (iced's `Modifiers::command`: Ctrl, or Cmd on macOS).
    pub command: bool,
    /// Alt (Option on macOS).
    pub alt: bool,
    /// Super (Cmd on macOS).
    pub logo: bool,
}

/// Whether the open field drops a key press that carries a character while
/// Ctrl (`control`, on every platform), the platform's command modifier
/// (`command`), Alt or Super (`logo`) is held ([`Chord`]): it types nothing and
/// goes nowhere else. `latin` is the key's Latin letter (iced's
/// `Key::to_latin`), `text` the press's text, `macos` whether the plug-in runs
/// on macOS (the caller passes `cfg!(target_os = "macos")`). iced's
/// `text_input` acts on command+A (select all), command+C, command+X and
/// command+V (paste, not with Alt) itself, so those go to it; every other chord
/// would insert its character, because baseview gives a key press its character
/// as text even with Ctrl held (`iced_baseview` `shell/conversion.rs`): Ctrl+Z
/// would type "z". On macOS Ctrl is not the command modifier, so every Ctrl
/// chord there is dropped, Ctrl+A too (`text_input` would type its "a"). Shift
/// alone is no chord ("#" and "%" need it on some layouts).
///
/// On macOS, Option without Ctrl and without Cmd is no chord either: Option is
/// the layer that types characters there ("@" is Option+L and "€" Option+E on a
/// German layout, issue #15), as in any macOS text field; Shift does not matter
/// (Option+Shift+7 types a backslash there). One exception stays dropped: a text
/// of exactly one ASCII letter, baseview's fallback for an Option dead key (see
/// the body). On Linux and Windows Alt+letter stays dropped.
// INFERRED: a field with Ctrl+Z, Ctrl+Y or an Alt chord is unmeasured; it types
// nothing here and undoes nothing (the app's shortcuts are off while a field is open,
// `SauceApp::keyboard_taken`). Ctrl+Z with "555" typed in the trial's FREQ field would show it.
// INFERRED: the macOS Option rule is read from baseview's source (the character of an
// Option press comes as text), not run on a Mac; Option+L / Option+E typing "@" / "€" on a
// German layout in a Mac hands-on would confirm it (issue #15).
#[must_use]
pub fn drops_chord(chord: Chord, latin: Option<char>, text: &str, macos: bool) -> bool {
    let Chord {
        control,
        command,
        alt,
        logo,
    } = chord;
    if !(control || command || alt || logo) {
        return false;
    }
    if macos && alt && !control && !command && !logo {
        // UNVERIFIED (Apple's `NSEvent` docs and baseview's `macos/keyboard.rs`, not run
        // on a Mac): for an Option dead key (US Option+E / I / U / N, German Option+N / U)
        // `characters` is empty and baseview falls back to `charactersIgnoringModifiers`,
        // so the press arrives as its bare letter ("e"). No known Option layer types a
        // bare ASCII letter, so that text is dropped. Read from `text`, never `latin`: "€"
        // has the latin 'e' of its key. A Mac hands-on would confirm it: Option+N, then N
        // types nothing, then "n" (or "ñ").
        let mut chars = text.chars();
        return matches!(
            (chars.next(), chars.next()),
            (Some(c), None) if c.is_ascii_alphabetic()
        );
    }
    let text_input_acts = command
        && match latin {
            Some('a' | 'c' | 'x') => true,
            Some('v') => !alt,
            _ => false,
        };
    !text_input_acts
}

/// The letter an open field reads a command chord's key `key` as (issue #30): with the command
/// modifier held (`command`), a single upper-case ASCII letter lowered, so Shift or Caps Lock
/// does not hide command+A / C / V / X from `text_input` (which matches lower case only).
/// baseview reports the shifted letter with Ctrl held on Windows, and on X11 with SauceEQ's
/// patch. Anything else: `None`, the key as it came.
#[must_use]
pub fn lowered_command_letter(key: &str, command: bool) -> Option<char> {
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if command && c.is_ascii_uppercase() => Some(c.to_ascii_lowercase()),
        _ => None,
    }
}

/// The event for a click outside the open entry (click-away):
/// [`EntryEvent::FocusLost`]; [`EntrySession::handle`] applies
/// [`CLICK_AWAY_COMMITS`].
#[must_use]
pub fn on_focus_lost<K>(field: K, text: &str) -> EntryEvent<K> {
    EntryEvent::FocusLost(field, text.to_owned())
}

/// The field after `current` in `fields` (Tab) or before it (Shift+Tab),
/// wrapping around (VERIFIED on a Low Cut: Slope → Frequency, and
/// Shift+Tab Frequency → Slope). `fields` is the owner's list for
/// the band, `crate::entry::fields` (`[Frequency, Q, Slope]` for a cut). A
/// `current` not in the list steps to the first (forward) or last (backward)
/// entry. `None` only for an empty list.
#[must_use]
pub fn step<K: Copy + Eq>(fields: &[K], current: K, direction: Direction) -> Option<K> {
    let n = fields.len();
    if n == 0 {
        return None;
    }
    let next = match (fields.iter().position(|&f| f == current), direction) {
        (Some(i), Direction::Forward) => (i + 1) % n,
        (Some(i), Direction::Backward) => (i + n - 1) % n,
        (None, Direction::Forward) => 0,
        (None, Direction::Backward) => n - 1,
    };
    Some(fields[next])
}

/// Parses typed text for a band field with the only parser SauceEQ has
/// (`sauceeq_dsp::units::parse`). Returned as parsed: clamping to the
/// parameter range is the band model's job (units module docs: "out of range
/// clamps, never rejects; only impossible tokens reject").
#[must_use]
pub fn parse_field(field: FieldId, text: &str) -> Option<FieldValue> {
    match field {
        FieldId::Frequency => parse::parse_frequency(text).map(FieldValue::Number),
        FieldId::Gain => parse::parse_gain(text).map(FieldValue::Number),
        FieldId::Q => parse::parse_q(text).map(FieldValue::Number),
        FieldId::Slope => parse::parse_slope(text).map(FieldValue::Slope),
    }
}

/// Formats a band-field value exactly as the parameter display shows it
/// (`sauceeq_dsp::units::format`): `1000.0 Hz`, `+6.00 dB`, `Q: 1.000`,
/// `12 dB/oct`. A slope value formats as a slope whatever the field; a number
/// on the slope field as that many dB/oct.
#[must_use]
pub fn format_field(field: FieldId, value: impl Into<FieldValue>) -> String {
    match (field, value.into()) {
        (_, FieldValue::Slope(s)) => format::format_slope(s),
        (FieldId::Frequency, FieldValue::Number(v)) => format::format_frequency(v),
        (FieldId::Gain, FieldValue::Number(v)) => format::format_gain(v),
        (FieldId::Q, FieldValue::Number(v)) => format::format_q(v),
        (FieldId::Slope, FieldValue::Number(v)) => format::format_slope(Slope::DbPerOct(v as f32)),
    }
}

/// Source of open generations: every [`EntrySession::open`] /
/// [`EntrySession::reopen`] takes a new one, so the widget can tell a reopen
/// on the same field from the same open (see [`super::text_entry`]).
static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

fn next_generation() -> u64 {
    NEXT_GENERATION.fetch_add(1, Ordering::Relaxed)
}

/// What the owner must do after [`EntrySession::handle`]; `V` is the parsed
/// value type (the band fields: [`FieldValue`]).
#[derive(Debug, Clone, PartialEq)]
pub enum SessionOutcome<K, V = f64> {
    /// The event names another field than the open one (it was published
    /// for the previous field in the same event batch as a Tab): change
    /// nothing.
    Ignored,
    /// Nothing to apply; the entry stays open with the typed text (parse
    /// failure of an Enter / Escape / Tab commit while
    /// [`PARSE_FAILURE_KEEPS_OPEN`]). The session has taken a new
    /// [`EntrySession::generation`] (same field, same `original`): build the
    /// widget with it, so it focuses and selects the whole text again and the
    /// next keystroke replaces it ("A4" in GAIN stays open,
    /// selected).
    KeepOpen,
    /// Close the entry. `apply` is the value to set on `field` as one
    /// begin/set/end gesture (one undo step), or `None` to leave the
    /// parameter untouched (a [`EntryEvent::Cancel`], unchanged text, a click
    /// away whose text does not parse, or a parse failure while
    /// `!PARSE_FAILURE_KEEPS_OPEN`). Closing without applying restores the
    /// display: it shows the parameter's formatted value again.
    Close {
        /// Field the entry was editing.
        field: K,
        /// Parsed (unclamped) value to apply, if any.
        apply: Option<V>,
    },
    /// Apply (if `apply` is `Some`), then [`EntrySession::reopen`] on `next`
    /// with its formatted value (Tab / Shift+Tab). An owner whose field list
    /// depends on the values it applies (a band: a Low Cut set to 6 dB/oct
    /// loses its Q field) takes the list again after the apply and steps from
    /// `field` in `direction` instead (`crate::entry::tab`).
    Step {
        /// Field the entry was editing.
        field: K,
        /// Parsed (unclamped) value to apply to `field`, if any.
        apply: Option<V>,
        /// The key's direction: Tab forward, Shift+Tab backward.
        direction: Direction,
        /// Field to open next in the list the event was handled with.
        next: K,
    },
}

/// Owner-side state of one open entry: which field, its open generation,
/// the formatted value it opened with and the text typed so far. The owner
/// stores this, builds the widget with [`EntrySession::field`] and
/// [`EntrySession::generation`], feeds the widget's `on_input` into
/// [`EntrySession::set_text`], and passes every [`EntryEvent`] to
/// [`EntrySession::handle`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntrySession<K> {
    field: K,
    generation: u64,
    original: String,
    text: String,
}

impl<K: Copy + Eq> EntrySession<K> {
    /// Opens an entry on `field` pre-filled with `formatted` (the value as
    /// the display shows it; the widget selects all of it on open).
    #[must_use]
    pub fn open(field: K, formatted: impl Into<String>) -> Self {
        let original = formatted.into();
        Self {
            field,
            generation: next_generation(),
            text: original.clone(),
            original,
        }
    }

    /// Re-opens this entry on `field` with `formatted` (after
    /// [`SessionOutcome::Step`]), with a new generation so the widget focuses
    /// and selects again even on the same field.
    pub fn reopen(&mut self, field: K, formatted: impl Into<String>) {
        *self = Self::open(field, formatted);
    }

    /// The field being edited.
    #[must_use]
    pub fn field(&self) -> K {
        self.field
    }

    /// The open generation to build the widget with.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The text currently in the field.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The formatted value the entry opened with.
    #[must_use]
    pub fn original(&self) -> &str {
        &self.original
    }

    /// Replaces the typed text (the text field's `on_input`).
    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
    }

    /// `Ok(None)` for the unchanged opening text, `Ok(Some(v))` when it
    /// parses, `Err(())` when it does not.
    fn resolve<V>(
        &self,
        text: &str,
        parse: impl Fn(K, &str) -> Option<V>,
    ) -> Result<Option<V>, ()> {
        if text == self.original {
            Ok(None)
        } else {
            parse(self.field, text).map(Some).ok_or(())
        }
    }

    /// The field stays open on its text: a new generation, so the widget
    /// selects the whole text again ([`SessionOutcome::KeepOpen`]).
    fn keep_open<V>(&mut self) -> SessionOutcome<K, V> {
        self.generation = next_generation();
        SessionOutcome::KeepOpen
    }

    /// Handles a widget event. `fields` is the owner's Tab list (for the
    /// band: `crate::entry::fields`); `parse` maps `(field, text)` to a value
    /// (for the band fields: [`parse_field`]).
    ///
    /// Contract:
    /// - an event for another field than [`EntrySession::field`] →
    ///   [`SessionOutcome::Ignored`];
    /// - text unchanged from the opening value applies nothing (re-parsing
    ///   the rounded display string, e.g. `176.14 Hz` for 176.1394 Hz, would
    ///   move the parameter and add an undo step);
    /// - Commit (Enter, and Escape) whose text parses → close and
    ///   apply; whose text does not parse → [`SessionOutcome::KeepOpen`]
    ///   with a new generation (the text selected again) while
    ///   [`PARSE_FAILURE_KEEPS_OPEN`], else close without applying;
    /// - Step → apply the text first while [`TAB_COMMITS`] (a parse failure
    ///   keeps the field open as for Commit), then step; with an empty list,
    ///   close;
    /// - FocusLost → close; apply the text while [`CLICK_AWAY_COMMITS`] and
    ///   it parses. Never keeps open: the widget has lost focus;
    /// - Cancel → close without applying; the parameter was never touched
    ///   while typing, so the original value stays.
    ///
    /// The text is taken from the event (the widget's text when it was
    /// published).
    pub fn handle<V>(
        &mut self,
        event: &EntryEvent<K>,
        fields: &[K],
        parse: impl Fn(K, &str) -> Option<V>,
    ) -> SessionOutcome<K, V> {
        let field = self.field;
        if event.field() != field {
            return SessionOutcome::Ignored;
        }
        match event {
            EntryEvent::Cancel(_) => SessionOutcome::Close { field, apply: None },
            EntryEvent::Commit(_, text) => {
                self.text.clone_from(text);
                match self.resolve(text, parse) {
                    Ok(apply) => SessionOutcome::Close { field, apply },
                    Err(()) if PARSE_FAILURE_KEEPS_OPEN => self.keep_open(),
                    Err(()) => SessionOutcome::Close { field, apply: None },
                }
            }
            EntryEvent::FocusLost(_, text) => {
                self.text.clone_from(text);
                let apply = if CLICK_AWAY_COMMITS {
                    self.resolve(text, parse).unwrap_or(None)
                } else {
                    None
                };
                SessionOutcome::Close { field, apply }
            }
            EntryEvent::Step(_, direction, text) => {
                self.text.clone_from(text);
                let apply = if TAB_COMMITS {
                    match self.resolve(text, parse) {
                        Ok(apply) => apply,
                        Err(()) if PARSE_FAILURE_KEEPS_OPEN => return self.keep_open(),
                        Err(()) => None,
                    }
                } else {
                    None
                };
                let direction = *direction;
                match step(fields, field, direction) {
                    Some(next) => SessionOutcome::Step {
                        field,
                        apply,
                        direction,
                        next,
                    },
                    None => SessionOutcome::Close { field, apply },
                }
            }
        }
    }
}

impl EntrySession<FieldId> {
    /// [`EntrySession::handle`] for the band fields, parsing with
    /// [`parse_field`].
    pub fn handle_band(
        &mut self,
        event: &EntryEvent<FieldId>,
        fields: &[FieldId],
    ) -> SessionOutcome<FieldId, FieldValue> {
        self.handle(event, fields, parse_field)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The entry's choices, pinned so that flipping one is a deliberate act: change the pin
    // and the tests below that assert its behaviour. Escape commits, Tab commits and invalid text
    // stays open are VERIFIED; a click away committing is
    // INFERRED.
    const _: () = assert!(!ESCAPE_CANCELS);
    const _: () = assert!(CLICK_AWAY_COMMITS);
    const _: () = assert!(PARSE_FAILURE_KEEPS_OPEN);
    const _: () = assert!(TAB_COMMITS);

    const ALL: &[FieldId] = &TAB_ORDER;
    /// A gainless band's list (`crate::entry::fields`, measured on a Low Cut).
    const GAINLESS: &[FieldId] = &[FieldId::Frequency, FieldId::Q, FieldId::Slope];

    fn close(field: FieldId, apply: Option<f64>) -> SessionOutcome<FieldId, FieldValue> {
        SessionOutcome::Close {
            field,
            apply: apply.map(FieldValue::Number),
        }
    }

    fn num(v: f64) -> Option<FieldValue> {
        Some(FieldValue::Number(v))
    }

    #[test]
    fn tab_cycles_frequency_gain_q_frequency() {
        let mut f = FieldId::Frequency;
        let mut seen = vec![f];
        for _ in 0..3 {
            let Some(EntryEvent::Step(from, dir, text)) = on_key(EntryKey::Tab, false, f, "x")
            else {
                panic!("Tab must step");
            };
            assert_eq!((from, dir, text.as_str()), (f, Direction::Forward, "x"));
            f = step(ALL, f, dir).expect("non-empty");
            seen.push(f);
        }
        assert_eq!(
            seen,
            vec![
                FieldId::Frequency,
                FieldId::Gain,
                FieldId::Q,
                FieldId::Frequency
            ]
        );
    }

    #[test]
    fn shift_tab_reverses() {
        let mut f = FieldId::Frequency;
        let mut seen = vec![f];
        for _ in 0..3 {
            let Some(EntryEvent::Step(_, dir, _)) = on_key(EntryKey::Tab, true, f, "") else {
                panic!("Shift+Tab must step");
            };
            assert_eq!(dir, Direction::Backward);
            f = step(ALL, f, dir).expect("non-empty");
            seen.push(f);
        }
        assert_eq!(
            seen,
            vec![
                FieldId::Frequency,
                FieldId::Q,
                FieldId::Gain,
                FieldId::Frequency
            ]
        );
    }

    /// The measured field order on a Low Cut:
    /// Tab Frequency → Q → Slope → Frequency (wraps), Shift+Tab from Frequency → Slope.
    #[test]
    fn gainless_fields_go_frequency_q_slope_and_wrap() {
        let forward = |f| step(GAINLESS, f, Direction::Forward);
        let backward = |f| step(GAINLESS, f, Direction::Backward);
        assert_eq!(forward(FieldId::Frequency), Some(FieldId::Q));
        assert_eq!(forward(FieldId::Q), Some(FieldId::Slope));
        assert_eq!(forward(FieldId::Slope), Some(FieldId::Frequency));
        assert_eq!(backward(FieldId::Frequency), Some(FieldId::Slope));
        assert_eq!(backward(FieldId::Slope), Some(FieldId::Q));
        // Opened on a field the list lacks: first / last.
        assert_eq!(forward(FieldId::Gain), Some(FieldId::Frequency));
        assert_eq!(backward(FieldId::Gain), Some(FieldId::Slope));
        assert_eq!(step(&[], FieldId::Gain, Direction::Forward), None);
    }

    #[test]
    fn enter_commits_field_text() {
        assert_eq!(
            on_key(EntryKey::Enter, false, FieldId::Gain, "-3"),
            Some(EntryEvent::Commit(FieldId::Gain, "-3".into()))
        );
        // Shift does not change Enter.
        assert_eq!(
            on_key(EntryKey::Enter, true, FieldId::Q, "2"),
            Some(EntryEvent::Commit(FieldId::Q, "2".into()))
        );
    }

    /// Escape commits like Enter, with or without Shift
    /// (escape-freq-555-after-esc,
    /// escape-gain-6-after-esc), two key paths.
    #[test]
    fn escape_commits_like_enter() {
        for shift in [false, true] {
            assert_eq!(
                on_key(EntryKey::Escape, shift, FieldId::Frequency, "2k"),
                Some(EntryEvent::Commit(FieldId::Frequency, "2k".into()))
            );
        }
    }

    /// From a Bell at 1000.0 Hz / 0.00 dB: FREQ "555" then Escape reads
    /// 555.00 Hz, GAIN "6" then Escape reads +6.00 dB. Through the session: closed, applied.
    #[test]
    fn escape_with_valid_text_commits() {
        let cases = [
            (FieldId::Frequency, "1000.0 Hz", "555", 555.0),
            (FieldId::Gain, "0.00 dB", "6", 6.0),
        ];
        for (field, shown, typed, want) in cases {
            let mut s = EntrySession::open(field, shown);
            s.set_text(typed);
            let ev = on_key(EntryKey::Escape, false, field, s.text()).expect("Escape is reported");
            assert_eq!(
                s.handle_band(&ev, ALL),
                close(field, Some(want)),
                "{field:?}"
            );
        }
    }

    #[test]
    fn other_keys_go_to_the_text_field() {
        assert_eq!(on_key(EntryKey::Other, false, FieldId::Q, "1"), None);
        assert_eq!(on_key(EntryKey::Other, true, FieldId::Q, "1"), None);
    }

    #[test]
    fn click_away_commits_parsable_text() {
        let ev = on_focus_lost(FieldId::Gain, "+1");
        assert_eq!(ev, EntryEvent::FocusLost(FieldId::Gain, "+1".into()));
        let mut s = EntrySession::open(FieldId::Gain, "+6.00 dB");
        assert_eq!(s.handle_band(&ev, ALL), close(FieldId::Gain, Some(1.0)));
    }

    #[test]
    fn click_away_with_unparsable_text_closes_without_applying() {
        // Rev 2 blocker 2: the field has lost focus, so keeping it open would
        // leave a field that no key reaches.
        let mut s = EntrySession::open(FieldId::Frequency, "1000.0 Hz");
        let ev = on_focus_lost(FieldId::Frequency, "garbage");
        assert_eq!(s.handle_band(&ev, ALL), close(FieldId::Frequency, None));
    }

    /// An owner's own Cancel (no key sends it since Escape commits) closes with nothing applied:
    /// the parameter was never touched while typing.
    #[test]
    fn a_cancel_event_closes_without_applying() {
        let mut s = EntrySession::open(FieldId::Gain, format_field(FieldId::Gain, 6.0));
        assert_eq!(s.text(), "+6.00 dB");
        s.set_text("-12");
        let out = s.handle_band(&EntryEvent::Cancel(FieldId::Gain), ALL);
        assert_eq!(
            out,
            close(FieldId::Gain, None),
            "nothing is applied, so the parameter keeps +6.00 dB"
        );
        assert_eq!(s.original(), "+6.00 dB");
    }

    #[test]
    fn commit_parses_with_units() {
        // Documented entry forms reach the owner as values.
        let cases: &[(FieldId, &str, f64)] = &[
            (FieldId::Frequency, "100", 100.0),
            (FieldId::Frequency, "2k", 2000.0),
            (FieldId::Frequency, "1.5k", 1500.0),
            (FieldId::Frequency, "A4", 440.0),
            (FieldId::Gain, "-3", -3.0),
            (FieldId::Gain, "50%", 0.0),
            (FieldId::Q, "2", 2.0),
        ];
        for &(field, text, want) in cases {
            let mut s = EntrySession::open(field, format_field(field, 1.0));
            let out = s.handle_band(&EntryEvent::Commit(field, text.into()), ALL);
            let SessionOutcome::Close {
                apply: Some(FieldValue::Number(v)),
                field: f,
            } = out
            else {
                panic!("{text}: {out:?}");
            };
            assert_eq!(f, field);
            assert!((v - want).abs() < 1e-9, "{text}: {v} != {want}");
        }
        // "2x" = 20·log10(2) dB ("+6.02 dB").
        let mut s = EntrySession::open(FieldId::Gain, "0.00 dB");
        let out = s.handle_band(&EntryEvent::Commit(FieldId::Gain, "2x".into()), ALL);
        let SessionOutcome::Close {
            apply: Some(FieldValue::Number(v)),
            ..
        } = out
        else {
            panic!("{out:?}");
        };
        assert!((v - 20.0 * 2f64.log10()).abs() < 1e-9);
    }

    /// Enter on text
    /// that is no value leaves the field open with the typed text selected (blue highlight) and
    /// the value unchanged. The session keeps the text and `original` and takes a new generation,
    /// which makes the widget select the whole text again.
    #[test]
    fn enter_with_invalid_text_keeps_open_and_selects_again() {
        for (field, shown, typed) in [
            (FieldId::Gain, "0.00 dB", "A4"),
            (FieldId::Q, "Q: 1.000", "2x"),
            (FieldId::Frequency, "1000.0 Hz", "2x"),
        ] {
            assert_eq!(parse_field(field, typed), None, "{typed:?} is no {field:?}");
            let mut s = EntrySession::open(field, shown);
            let g0 = s.generation();
            let ev = on_key(EntryKey::Enter, false, field, typed).expect("Enter is reported");
            assert_eq!(
                s.handle_band(&ev, ALL),
                SessionOutcome::KeepOpen,
                "{field:?}"
            );
            assert_ne!(s.generation(), g0, "{field:?}: selected again");
            assert_eq!(s.field(), field, "same field");
            assert_eq!(s.text(), typed, "typed text kept for correction");
            assert_eq!(
                s.original(),
                shown,
                "the opening value is still the reference"
            );
        }
    }

    /// INFERRED: Escape and Tab on invalid text are unmeasured; they act as
    /// Enter does (Escape commits, Tab commits before moving): the field stays open, selected
    /// again, and Tab does not move on.
    #[test]
    fn escape_and_tab_with_invalid_text_keep_the_field_open() {
        let mut s = EntrySession::open(FieldId::Frequency, "1000.0 Hz");
        let g0 = s.generation();
        let esc = on_key(EntryKey::Escape, false, FieldId::Frequency, "garbage").expect("reported");
        assert_eq!(s.handle_band(&esc, ALL), SessionOutcome::KeepOpen);
        let g1 = s.generation();
        assert_ne!(g1, g0);
        let tab = EntryEvent::Step(FieldId::Frequency, Direction::Forward, "garbage".into());
        assert_eq!(s.handle_band(&tab, ALL), SessionOutcome::KeepOpen);
        assert_ne!(s.generation(), g1, "every failed commit selects again");
        assert_eq!((s.field(), s.original()), (FieldId::Frequency, "1000.0 Hz"));
        // Corrected, the same session commits.
        let ev = EntryEvent::Commit(FieldId::Frequency, "2k".into());
        assert_eq!(
            s.handle_band(&ev, ALL),
            close(FieldId::Frequency, Some(2000.0))
        );
    }

    #[test]
    fn unchanged_text_applies_nothing() {
        // 176.1394 Hz shows as "176.14 Hz"; committing it untouched must not
        // round the parameter to 176.14.
        let shown = format_field(FieldId::Frequency, 176.1394);
        assert_eq!(shown, "176.14 Hz");
        let mut s = EntrySession::open(FieldId::Frequency, shown.clone());
        let out = s.handle_band(&EntryEvent::Commit(FieldId::Frequency, shown), ALL);
        assert_eq!(out, close(FieldId::Frequency, None));
    }

    #[test]
    fn tab_applies_typed_text_then_moves() {
        // FREQ "2000", Tab → 2000.0 Hz at once, the next
        // field open.
        let mut s = EntrySession::open(FieldId::Frequency, "1000.0 Hz");
        let ev = EntryEvent::Step(FieldId::Frequency, Direction::Forward, "2000".into());
        assert_eq!(
            s.handle_band(&ev, GAINLESS),
            SessionOutcome::Step {
                field: FieldId::Frequency,
                apply: num(2000.0),
                direction: Direction::Forward,
                next: FieldId::Q
            }
        );
        // Untouched text: move without applying.
        let mut s = EntrySession::open(FieldId::Gain, "+6.00 dB");
        let ev = EntryEvent::Step(FieldId::Gain, Direction::Backward, "+6.00 dB".into());
        assert_eq!(
            s.handle_band(&ev, ALL),
            SessionOutcome::Step {
                field: FieldId::Gain,
                apply: None,
                direction: Direction::Backward,
                next: FieldId::Frequency
            }
        );
    }

    /// The slope is a text field (Tab opens "12 dB/oct"); its value is a
    /// [`Slope`], parsed with `parse_slope`. Tab from it applies and wraps to the frequency.
    #[test]
    fn slope_field_commits_a_slope_and_wraps() {
        let mut s = EntrySession::open(FieldId::Slope, "12 dB/oct");
        let ev = EntryEvent::Step(FieldId::Slope, Direction::Forward, "24".into());
        assert_eq!(
            s.handle_band(&ev, GAINLESS),
            SessionOutcome::Step {
                field: FieldId::Slope,
                apply: Some(FieldValue::Slope(Slope::DbPerOct(24.0))),
                direction: Direction::Forward,
                next: FieldId::Frequency
            }
        );
        let mut s = EntrySession::open(FieldId::Slope, "12 dB/oct");
        let ev = EntryEvent::Commit(FieldId::Slope, "brickwall".into());
        assert_eq!(
            s.handle_band(&ev, GAINLESS),
            SessionOutcome::Close {
                field: FieldId::Slope,
                apply: Some(FieldValue::Slope(Slope::Brickwall))
            }
        );
        // A note is no slope: open again, selected.
        let mut s = EntrySession::open(FieldId::Slope, "12 dB/oct");
        let ev = EntryEvent::Commit(FieldId::Slope, "A4".into());
        assert_eq!(s.handle_band(&ev, GAINLESS), SessionOutcome::KeepOpen);
    }

    #[test]
    fn events_for_another_field_are_ignored() {
        // Rev 2 blocker 1 probe: a Gain session must not apply a Frequency
        // commit (published for the previous field in the Tab's batch).
        let mut s = EntrySession::open(FieldId::Gain, "+6.00 dB");
        let g0 = s.generation();
        for ev in [
            EntryEvent::Commit(FieldId::Frequency, "1500".into()),
            EntryEvent::Cancel(FieldId::Frequency),
            EntryEvent::Step(FieldId::Frequency, Direction::Forward, "15".into()),
            EntryEvent::FocusLost(FieldId::Frequency, "15".into()),
            EntryEvent::Commit(FieldId::Frequency, "garbage".into()),
        ] {
            assert_eq!(s.handle_band(&ev, ALL), SessionOutcome::Ignored, "{ev:?}");
        }
        assert_eq!(s.text(), "+6.00 dB", "ignored events do not touch the text");
        assert_eq!(s.generation(), g0, "nor the generation");
    }

    #[test]
    fn tab_then_commit_in_one_batch_applies_each_to_its_own_field() {
        // "2k" Tab "-3" Enter, as the owner sees it when the widget reports
        // each event for the field it was on.
        let mut s = EntrySession::open(FieldId::Frequency, "1000.0 Hz");
        let out = s.handle_band(
            &EntryEvent::Step(FieldId::Frequency, Direction::Forward, "2k".into()),
            ALL,
        );
        let SessionOutcome::Step {
            apply: Some(FieldValue::Number(f)),
            next,
            ..
        } = out
        else {
            panic!("{out:?}");
        };
        assert_eq!((f, next), (2000.0, FieldId::Gain));
        let g0 = s.generation();
        s.reopen(next, "+6.00 dB");
        assert_ne!(s.generation(), g0, "a reopen is a new generation");
        let out = s.handle_band(&EntryEvent::Commit(FieldId::Gain, "-3".into()), ALL);
        assert_eq!(out, close(FieldId::Gain, Some(-3.0)));
    }

    #[test]
    fn every_open_has_its_own_generation() {
        let a = EntrySession::open(FieldId::Q, "Q: 1.000");
        let b = EntrySession::open(FieldId::Q, "Q: 1.000");
        assert_ne!(a.generation(), b.generation());
    }

    #[test]
    fn owner_keys_and_parsers_are_generic() {
        // E.g. the output section: one field, its own parser (here: plain f64).
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        struct OutputGain;
        let parse = |_: OutputGain, t: &str| t.trim().parse::<f64>().ok();
        let mut s = EntrySession::open(OutputGain, "0.0");
        let out = s.handle(
            &EntryEvent::Commit(OutputGain, "-4.5".into()),
            &[OutputGain],
            parse,
        );
        assert_eq!(
            out,
            SessionOutcome::Close {
                field: OutputGain,
                apply: Some(-4.5)
            }
        );
        // A one-field list: Tab applies and stays on the same field.
        let mut s = EntrySession::open(OutputGain, "0.0");
        let out = s.handle(
            &EntryEvent::Step(OutputGain, Direction::Forward, "1".into()),
            &[OutputGain],
            parse,
        );
        assert_eq!(
            out,
            SessionOutcome::Step {
                field: OutputGain,
                apply: Some(1.0),
                direction: Direction::Forward,
                next: OutputGain
            }
        );
    }

    /// The outcome names the key's direction, so an owner
    /// whose list changes with the applied value steps in the new list. Shift+Tab from a Low
    /// Cut's slope with "6": the old list's next field is Q; the direction is what the owner
    /// steps with once Q has left the list (`crate::entry::tab`).
    #[test]
    fn step_names_the_direction() {
        let mut s = EntrySession::open(FieldId::Slope, "12 dB/oct");
        let ev = EntryEvent::Step(FieldId::Slope, Direction::Backward, "6".into());
        let SessionOutcome::Step {
            direction, next, ..
        } = s.handle_band(&ev, GAINLESS)
        else {
            panic!("Shift+Tab steps");
        };
        assert_eq!((direction, next), (Direction::Backward, FieldId::Q));
        let after = [FieldId::Frequency, FieldId::Slope];
        assert_eq!(
            step(&after, FieldId::Slope, direction),
            Some(FieldId::Frequency)
        );
    }

    /// The chord rule: with Ctrl, the command modifier, Alt or Super a character goes to
    /// `text_input` only where it acts on it itself (command+A / C / X, command+V without
    /// Alt); Shift alone or no modifier types. Ctrl that is not the command modifier (macOS)
    /// passes nothing, Ctrl+A included. On macOS, Option without Ctrl / Cmd types its
    /// character (issue #15: German Option+L "@", Option+E "€") unless the text is one
    /// ASCII letter (baseview's dead-key fallback). `latin` is what iced's `to_latin`
    /// returns for the press: the character itself below U+0370, else the letter of
    /// its physical key ("€" on KeyE: 'e'; "√" on KeyV: 'v').
    #[test]
    fn chords_the_field_drops() {
        const MAC: bool = true;
        const OTHER: bool = false;
        // Option+Space on macOS: a no-break space.
        const NBSP: char = '\u{a0}';
        let table = [
            // (control, command, alt, logo, latin, text, macos, dropped)
            (false, false, false, false, Some('z'), "z", OTHER, false),
            (true, true, false, false, Some('z'), "z", OTHER, true),
            (true, true, false, false, Some('y'), "y", OTHER, true),
            (true, true, false, false, Some('a'), "a", OTHER, false),
            (true, true, false, false, Some('c'), "c", OTHER, false),
            (true, true, false, false, Some('x'), "x", OTHER, false),
            (true, true, false, false, Some('v'), "v", OTHER, false),
            (true, true, true, false, Some('v'), "v", OTHER, true),
            (true, true, true, false, Some('a'), "a", OTHER, false),
            (false, false, true, false, Some('a'), "a", OTHER, true),
            (false, false, false, true, Some('a'), "a", OTHER, true),
            (true, true, false, false, None, "ж", OTHER, true),
            (false, false, true, false, None, "ж", OTHER, true),
            // macOS modifiers: Ctrl alone is not the command modifier; Cmd (Super) is.
            (true, false, false, false, Some('z'), "z", OTHER, true),
            (true, false, false, false, Some('a'), "a", OTHER, true),
            (true, false, false, false, Some('v'), "v", OTHER, true),
            (false, true, false, true, Some('z'), "z", OTHER, true),
            (false, true, false, true, Some('a'), "a", OTHER, false),
            (false, true, false, true, Some('v'), "v", OTHER, false),
            // macOS, Option alone types (German Option+L, Option+E, Option+5,
            // Option+Shift+7; US Option+G; Option+Space).
            (false, false, true, false, Some('@'), "@", MAC, false),
            (false, false, true, false, Some('e'), "€", MAC, false),
            (false, false, true, false, Some('['), "[", MAC, false),
            (false, false, true, false, Some('\\'), "\\", MAC, false),
            (false, false, true, false, Some('©'), "©", MAC, false),
            (false, false, true, false, Some(NBSP), "\u{a0}", MAC, false),
            // A one-letter text outside ASCII types (US Option+A "å"): the guard is ASCII only.
            (false, false, true, false, Some('å'), "å", MAC, false),
            // macOS, dropped: the dead-key fallback ("e", with Shift "E"), Cmd+Option+V,
            // Ctrl+Option+L, Ctrl+A.
            (false, false, true, false, Some('e'), "e", MAC, true),
            (false, false, true, false, Some('E'), "E", MAC, true),
            (false, true, true, true, Some('v'), "√", MAC, true),
            (true, false, true, false, Some('@'), "@", MAC, true),
            (true, false, false, false, Some('a'), "a", MAC, true),
            // macOS, to `text_input`: Cmd+A / C / X / V.
            (false, true, false, true, Some('a'), "a", MAC, false),
            (false, true, false, true, Some('c'), "c", MAC, false),
            (false, true, false, true, Some('x'), "x", MAC, false),
            (false, true, false, true, Some('v'), "v", MAC, false),
            // The Option rows on Linux / Windows (Alt): dropped, as before.
            (false, false, true, false, Some('@'), "@", OTHER, true),
            (false, false, true, false, Some('e'), "€", OTHER, true),
            (false, false, true, false, Some('['), "[", OTHER, true),
            (false, false, true, false, Some('\\'), "\\", OTHER, true),
            (false, false, true, false, Some('©'), "©", OTHER, true),
            (false, false, true, false, Some(NBSP), "\u{a0}", OTHER, true),
            (false, false, true, false, Some('e'), "e", OTHER, true),
            (false, false, true, false, Some('E'), "E", OTHER, true),
            (false, false, true, false, Some('å'), "å", OTHER, true),
        ];
        for (control, command, alt, logo, latin, text, macos, want) in table {
            let chord = Chord {
                control,
                command,
                alt,
                logo,
            };
            assert_eq!(
                drops_chord(chord, latin, text, macos),
                want,
                "{chord:?} {latin:?} {text:?} macos={macos}"
            );
        }
    }

    /// Issue #30: with the command modifier, an upper-case ASCII letter (Shift or Caps Lock
    /// held) is read lower-case; lower case, other characters, more than one character, or no
    /// command modifier: unchanged.
    #[test]
    fn row_30_command_letters_read_lower_case() {
        let table = [
            ("A", true, Some('a')),
            ("C", true, Some('c')),
            ("V", true, Some('v')),
            ("X", true, Some('x')),
            ("Z", true, Some('z')),
            ("a", true, None),
            ("A", false, None),
            ("Я", true, None),
            ("É", true, None),
            ("1", true, None),
            ("AB", true, None),
            ("", true, None),
        ];
        for (key, command, want) in table {
            assert_eq!(
                lowered_command_letter(key, command),
                want,
                "{key:?} command={command}"
            );
        }
    }

    /// The box's strings ("12 dB/oct", "Brickwall").
    #[test]
    fn format_field_matches_display_strings() {
        assert_eq!(format_field(FieldId::Frequency, 1000.0), "1000.0 Hz");
        assert_eq!(format_field(FieldId::Gain, 6.0), "+6.00 dB");
        assert_eq!(format_field(FieldId::Q, 1.0), "Q: 1.000");
        assert_eq!(
            format_field(FieldId::Slope, Slope::DbPerOct(12.0)),
            "12 dB/oct"
        );
        assert_eq!(format_field(FieldId::Slope, Slope::Brickwall), "Brickwall");
        assert_eq!(format_field(FieldId::Slope, 7.7), "7.7 dB/oct");
    }

    #[test]
    fn displayed_strings_round_trip_through_the_parser() {
        // A user who edits nothing but re-types the shown text gets the shown value.
        assert_eq!(parse_field(FieldId::Frequency, "1000.0 Hz"), num(1000.0));
        assert_eq!(parse_field(FieldId::Gain, "+6.00 dB"), num(6.0));
        assert_eq!(parse_field(FieldId::Q, "Q: 1.000"), num(1.0));
        assert_eq!(
            parse_field(FieldId::Slope, "12 dB/oct"),
            Some(FieldValue::Slope(Slope::DbPerOct(12.0)))
        );
        assert_eq!(
            parse_field(FieldId::Slope, "Brickwall"),
            Some(FieldValue::Slope(Slope::Brickwall))
        );
    }

    #[test]
    fn field_value_accessors() {
        assert_eq!(FieldValue::Number(2.0).number(), Some(2.0));
        assert_eq!(FieldValue::Number(2.0).slope(), None);
        let s = FieldValue::from(Slope::DbPerOct(18.0));
        assert_eq!((s.slope(), s.number()), (Some(Slope::DbPerOct(18.0)), None));
    }
}
