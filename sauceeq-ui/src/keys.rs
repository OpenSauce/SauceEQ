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
//! Also the one rule every widget that keeps the held modifiers follows ([`held_after`]), the
//! modifiers the shell last reported, which a new widget starts from ([`held_now`], kept by the
//! window's root [`HeldWatch`]), and
//! the arrow keys (issue #29): what an arrow press nudges ([`nudge`], [`Nudge::step`]) and how a
//! held arrow's presses make one hold ([`ArrowHold`]). Keys reach the plug-in only after a click in
//! its window: the host keeps the keyboard otherwise, and SauceEQ never takes it.

use std::cell::Cell;
use std::time::{Duration, Instant};

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse, overlay, renderer};
use iced::keyboard::key::{Code, Named, Physical};
use iced::keyboard::{Key, Modifiers};
use iced::{Element, Length, Rectangle, Renderer, Size, Theme, Vector};
use sauceeq_dsp::band::{BandId, BandParams};
use sauceeq_dsp::units::{freq, gain};

use crate::backend::{BandParam, ParamId};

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

thread_local! {
    /// The modifiers the shell last reported on this thread's window ([`held_now`]).
    static HELD: Cell<Modifiers> = const { Cell::new(Modifiers::empty()) };
}

/// The modifiers the shell last reported, by [`held_after`]'s rule (issue #38): what a widget
/// that keeps the held modifiers starts from when it is created, so a control that appears while
/// Shift or Ctrl is held (a band's knobs at a click on its dot) knows it from its first event.
/// [`HeldWatch`], the root of the window's widgets, writes it at every event before any layer
/// sees the event; a new window's widgets start from nothing held, as the shell's copy does. One
/// window's dispatch never interleaves with another's on a thread (`menus::range`'s precedent);
/// a host that runs several editor windows on one thread shares the value, and the focus moving
/// between them clears it, as it clears each widget's copy.
#[must_use]
pub fn held_now() -> Modifiers {
    HELD.with(Cell::get)
}

/// Updates [`held_now`] by [`held_after`]'s rule: `event` names the modifiers, clears them, or
/// leaves them.
fn watch(event: &iced::Event) {
    if let Some(m) = held_after(event) {
        HELD.with(|h| h.set(m));
    }
}

/// The window's root (issue #38): `content`, unchanged — the same tree, layout, drawing, pointer
/// look and overlays — and, before `content` sees an event, [`held_now`] updated from it. At the
/// root it sees every event a layer of the window sees, whichever layer captures it (the typed
/// field waiting for its owner takes every key event, `ModifiersChanged` included). Its tree
/// holds `content`'s as its one child; creating it (the window's first frame) clears
/// [`held_now`] before any widget in `content` is created, so a new window's widgets start from
/// nothing held.
pub struct HeldWatch<'a, Message> {
    content: Element<'a, Message>,
}

/// [`HeldWatch`]'s tree state: none of its own, a tag apart from every stateless widget's (an
/// empty tree's), so the window's first frame creates it.
struct Watched;

impl<'a, Message> HeldWatch<'a, Message> {
    /// The root over `content`.
    pub fn new(content: impl Into<Element<'a, Message>>) -> Self {
        Self {
            content: content.into(),
        }
    }
}

impl<'a, Message: 'a> From<HeldWatch<'a, Message>> for Element<'a, Message> {
    fn from(watch: HeldWatch<'a, Message>) -> Self {
        Element::new(watch)
    }
}

impl<Message> Widget<Message, Theme, Renderer> for HeldWatch<'_, Message> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Watched>()
    }

    fn state(&self) -> tree::State {
        // `Tree::new` asks for the state before it builds the children: the store is clear
        // before any widget of the new window reads it.
        HELD.with(|h| h.set(Modifiers::empty()));
        tree::State::new(Watched)
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &iced::Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        watch(event);
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

/// The command a press of `key` with `modifiers` gives, `repeat` if it is an auto-repeat:
/// Delete / Backspace with no Ctrl, Alt, Shift or Super → [`KeyCommand::Delete`]; Ctrl+Z →
/// [`KeyCommand::Undo`]; Ctrl+Shift+Z or Ctrl+Y → [`KeyCommand::Redo`]; Ctrl+A →
/// [`KeyCommand::SelectAll`]; Ctrl+C → [`KeyCommand::Copy`]; Ctrl+V → [`KeyCommand::Paste`];
/// with Alt or Super held, or anything else, nothing. The letter is the one printed on the key
/// ([`shortcut_letter`], issue #30): `key`'s letter a–z in either case (German: the key printed Z
/// undoes), else, for a letter of a non-Latin script (Cyrillic, Greek, …), the US letter of
/// `physical`'s position; a key printing anything else (a digit, punctuation such as Dvorak's
/// ";", a Latin letter outside a–z) gives nothing. A repeated Delete gives nothing: ✕ selects the
/// next band, so a held key would delete band after band. A repeated Ctrl+A, Ctrl+C or Ctrl+V
/// gives nothing either; repeated Undo / Redo keys step.
#[must_use]
pub fn command(
    key: &Key,
    physical: Physical,
    modifiers: Modifiers,
    repeat: bool,
) -> Option<KeyCommand> {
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
        Key::Character(printed) if ctrl && !alt => shortcut_letter(printed, physical)?,
        _ => return None,
    };
    let is = |l: char| letter == l;
    match shift {
        false if is('z') => Some(KeyCommand::Undo),
        true if is('z') => Some(KeyCommand::Redo),
        false if is('y') => Some(KeyCommand::Redo),
        false if is('a') && !repeat => Some(KeyCommand::SelectAll),
        // SauceEQ's own keys. SauceEQ's choice: one copy
        // and one paste per press, so a held Ctrl+V pastes once (each paste would add bands).
        false if is('c') && !repeat => Some(KeyCommand::Copy),
        false if is('v') && !repeat => Some(KeyCommand::Paste),
        _ => None,
    }
}

/// The lower-case letter a–z a Ctrl shortcut reads from a key printing `printed` at `physical`
/// (issue #30): the printed letter when it is a–z in either case; for one letter of a non-Latin
/// script, the US letter of the key's position (`Code::KeyA` … `Code::KeyZ`), so shortcuts keep
/// working on Cyrillic or Greek layouts; anything else (a digit, punctuation, a Latin letter
/// outside a–z, more than one character, a non-Latin letter off the letter block) nothing. The
/// shells report the printed character with Ctrl held: baseview on X11 through SauceEQ's patch,
/// Windows and macOS from the layout.
#[must_use]
pub(crate) fn shortcut_letter(printed: &str, physical: Physical) -> Option<char> {
    let mut chars = printed.chars();
    let c = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    if c.is_ascii_alphabetic() {
        return Some(c.to_ascii_lowercase());
    }
    if !c.is_alphabetic() || is_latin(c) {
        return None;
    }
    let Physical::Code(code) = physical else {
        return None;
    };
    US_LETTERS
        .iter()
        .find(|(at, _)| *at == code)
        .map(|(_, l)| *l)
}

/// Whether `c` lies in one of Unicode's Latin blocks (Basic Latin to IPA Extensions, Latin
/// Extended Additional, Latin Extended-C, -D and -E, the fullwidth Latin letters).
fn is_latin(c: char) -> bool {
    // Code points, not char literals: the glyph check reads every char literal as drawn text.
    matches!(
        u32::from(c),
        0..=0x2AF | 0x1E00..=0x1EFF | 0x2C60..=0x2C7F | 0xA720..=0xA7FF | 0xAB30..=0xAB6F
            | 0xFF21..=0xFF5A
    )
}

/// The US letter of each letter key's position.
const US_LETTERS: [(Code, char); 26] = [
    (Code::KeyA, 'a'),
    (Code::KeyB, 'b'),
    (Code::KeyC, 'c'),
    (Code::KeyD, 'd'),
    (Code::KeyE, 'e'),
    (Code::KeyF, 'f'),
    (Code::KeyG, 'g'),
    (Code::KeyH, 'h'),
    (Code::KeyI, 'i'),
    (Code::KeyJ, 'j'),
    (Code::KeyK, 'k'),
    (Code::KeyL, 'l'),
    (Code::KeyM, 'm'),
    (Code::KeyN, 'n'),
    (Code::KeyO, 'o'),
    (Code::KeyP, 'p'),
    (Code::KeyQ, 'q'),
    (Code::KeyR, 'r'),
    (Code::KeyS, 's'),
    (Code::KeyT, 't'),
    (Code::KeyU, 'u'),
    (Code::KeyV, 'v'),
    (Code::KeyW, 'w'),
    (Code::KeyX, 'x'),
    (Code::KeyY, 'y'),
    (Code::KeyZ, 'z'),
];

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

/// An arrow key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrow {
    Up,
    Down,
    Left,
    Right,
}

impl Arrow {
    /// The arrow `key` is, whatever the modifiers.
    #[must_use]
    pub fn of(key: &Key) -> Option<Arrow> {
        match key.as_ref() {
            Key::Named(Named::ArrowUp) => Some(Arrow::Up),
            Key::Named(Named::ArrowDown) => Some(Arrow::Down),
            Key::Named(Named::ArrowLeft) => Some(Arrow::Left),
            Key::Named(Named::ArrowRight) => Some(Arrow::Right),
            _ => None,
        }
    }

    /// The band parameter the arrow moves: Up / Down the gain, Left / Right the frequency.
    #[must_use]
    pub const fn param(self) -> BandParam {
        match self {
            Arrow::Up | Arrow::Down => BandParam::Gain,
            Arrow::Left | Arrow::Right => BandParam::Freq,
        }
    }

    /// Up and Right raise their value, Down and Left lower it.
    const fn sign(self) -> f64 {
        match self {
            Arrow::Up | Arrow::Right => 1.0,
            Arrow::Down | Arrow::Left => -1.0,
        }
    }
}

/// Up / Down's gain step, dB.
pub const GAIN_STEP_DB: f64 = 1.0;
/// Up / Down's gain step with Shift, dB.
pub const GAIN_FINE_STEP_DB: f64 = 0.1;
/// Left / Right's frequency step, semitones (× 2^(1/12)).
pub const FREQ_STEP_SEMITONES: f64 = 1.0;
/// Left / Right's frequency step with Shift, semitones: 10 cents.
pub const FREQ_FINE_STEP_SEMITONES: f64 = 0.1;

/// An arrow press that nudges: the arrow and whether Shift (the fine step) is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nudge {
    pub arrow: Arrow,
    pub fine: bool,
}

/// The nudge an arrow press with `modifiers` gives: plain or with Shift; with Ctrl, Cmd, Alt or
/// Super held, nothing (those combinations are left free).
#[must_use]
pub fn nudge(key: &Key, modifiers: Modifiers) -> Option<Nudge> {
    let other = modifiers.command() || modifiers.control() || modifiers.alt() || modifiers.logo();
    let arrow = Arrow::of(key).filter(|_| !other)?;
    let fine = modifiers.shift();
    Some(Nudge { arrow, fine })
}

impl Nudge {
    /// `p` after one step, its value clamped to its range: the gain ± 1 dB (Shift 0.1 dB), the
    /// frequency × 2^(± 1/12) (Shift ± 10 cents). `None` for Up / Down on a shape with no gain.
    #[must_use]
    pub fn step(self, p: BandParams) -> Option<BandParams> {
        let sign = self.arrow.sign();
        match self.arrow.param() {
            BandParam::Gain if !p.shape.has_gain() => None,
            BandParam::Gain => {
                let step = if self.fine {
                    GAIN_FINE_STEP_DB
                } else {
                    GAIN_STEP_DB
                };
                let gain_db = gain::clamp_db(p.gain_db + sign * step, p.gain_db);
                Some(BandParams { gain_db, ..p })
            }
            _ => {
                let semis = if self.fine {
                    FREQ_FINE_STEP_SEMITONES
                } else {
                    FREQ_STEP_SEMITONES
                };
                let to = p.freq_hz * (sign * semis / 12.0).exp2();
                let freq_hz = freq::clamp_hz(to, p.freq_hz);
                Some(BandParams { freq_hz, ..p })
            }
        }
    }
}

/// An arrow key's event as the display delivers it to the app: a press (`repeat`: an
/// auto-repeat, iced's flag or an X11 release / press pair, [`Repeats`]) or a release, each at
/// its instant; or `End`, something that ends a hold at once ([`ends_hold`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrowEvent {
    Press {
        nudge: Nudge,
        repeat: bool,
        at: Instant,
    },
    Release {
        arrow: Arrow,
        at: Instant,
    },
    End,
}

/// Whether `event` ends an arrow hold at once: a mouse press of any button anywhere in the window,
/// or the window losing the keyboard. The app reads every event for it, captured ones too.
#[must_use]
pub fn ends_hold(event: &iced::Event) -> bool {
    use iced::{Event, mouse, window};
    matches!(
        event,
        Event::Mouse(mouse::Event::ButtonPressed(_)) | Event::Window(window::Event::Unfocused)
    )
}

/// What an arrow press does to the hold ([`ArrowHold::press`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoldStep {
    /// A fresh press: any hold ends, a new one may begin ([`ArrowHold::begin`]).
    Start,
    /// An auto-repeat of the held arrow: one more step in the same hold.
    Continue,
    /// An auto-repeat with no hold of that arrow (it ended, or never began): nothing.
    Ignore,
}

/// A held arrow key: one host gesture and one undo state from its first press to its end.
///
/// X11 repeats a held key as a release and a press with the same timestamp (baseview drains both
/// before the next frame, each its own iced update), so a release cannot end the hold when it
/// arrives: it is held back, and ends the hold only when no repeat of the key followed it within
/// [`AUTOREPEAT_PAIR_GAP`] — the same window that makes the press a repeat ([`Repeats`]), so the
/// two decisions agree. The app checks it on every frame tick while a release waits
/// ([`ArrowHold::due`]). A mouse press or the focus loss ends it at once ([`ends_hold`]); a repeat
/// that comes after the end steps nothing until a fresh press.
///
/// Proportional Q couples a gain hold as it does the GAIN knob's turn: each Bell's Q follows its
/// gain by [`q_after_gain`](crate::graph::interaction::gain_q::q_after_gain) from the values the
/// band had at the hold's first press ([`ArrowHold::couple`]), and the hold begins its Q too.
#[derive(Clone, Debug, Default)]
pub struct ArrowHold {
    /// The held arrow; `None` with no hold.
    held: Option<Arrow>,
    /// The bands the hold moves, fixed at its first press.
    bands: Vec<BandId>,
    /// Proportional Q's press reference: the coupled bands' values at the first press
    /// (`graph::interaction::drag::coupling`); `None` when nothing couples.
    coupling: Option<Vec<(BandId, BandParams)>>,
    /// When the held arrow's last release came, if no repeat followed it yet.
    released: Option<Instant>,
}

impl ArrowHold {
    /// A press of `arrow` (`repeat`: an auto-repeat).
    pub fn press(&mut self, arrow: Arrow, repeat: bool) -> HoldStep {
        match (repeat, self.held) {
            (false, _) => HoldStep::Start,
            (true, Some(held)) if held == arrow => {
                self.released = None;
                HoldStep::Continue
            }
            (true, _) => HoldStep::Ignore,
        }
    }

    /// Begins a hold of `arrow` moving the bands of `start`, their values now; `couple`:
    /// Proportional Q is on (only a gain hold couples, only its Bells).
    pub fn begin(&mut self, arrow: Arrow, start: &[(BandId, BandParams)], couple: bool) {
        let gain = arrow.param() == BandParam::Gain;
        let coupling = crate::graph::interaction::drag::coupling(couple && gain, start);
        *self = ArrowHold {
            held: Some(arrow),
            bands: start.iter().map(|&(b, _)| b).collect(),
            coupling: coupling.filter(|c| !c.is_empty()),
            released: None,
        };
    }

    /// `band`'s Proportional Q reference, if the hold couples it.
    fn reference(&self, band: BandId) -> Option<BandParams> {
        let refs = self.coupling.as_ref()?;
        refs.iter().find(|(b, _)| *b == band).map(|&(_, p)| p)
    }

    /// `v`, a step's values for `band`, with Proportional Q's Q if the hold couples the band: Q
    /// from the new gain by the gain → Q law, from the band's values at the first press.
    #[must_use]
    pub fn couple(&self, band: BandId, v: BandParams) -> BandParams {
        use crate::graph::interaction::gain_q::q_after_gain;
        match self.reference(band) {
            Some(r) => BandParams {
                q: q_after_gain(r.gain_db, r.q, v.gain_db),
                ..v
            },
            None => v,
        }
    }

    /// `arrow` was released `at`: held back if it is the held arrow.
    pub fn release(&mut self, arrow: Arrow, at: Instant) {
        if self.held == Some(arrow) {
            self.released = Some(at);
        }
    }

    /// Whether the held-back release has waited past [`AUTOREPEAT_PAIR_GAP`] at `now` with no
    /// repeat: the hold is over.
    #[must_use]
    pub fn due(&self, now: Instant) -> bool {
        self.released
            .is_some_and(|t| now.saturating_duration_since(t) > AUTOREPEAT_PAIR_GAP)
    }

    /// Whether a release is held back (the app ticks meanwhile).
    #[must_use]
    pub fn pending(&self) -> bool {
        self.released.is_some()
    }

    /// Whether a hold is on.
    #[must_use]
    pub fn active(&self) -> bool {
        self.held.is_some()
    }

    /// The bands the hold moves.
    #[must_use]
    pub fn bands(&self) -> &[BandId] {
        &self.bands
    }

    /// The parameters the hold's gesture opened.
    #[must_use]
    pub fn params(&self) -> Vec<ParamId> {
        let Some(arrow) = self.held else {
            return Vec::new();
        };
        let param = arrow.param();
        let mut ids = Vec::with_capacity(self.bands.len() * 2);
        for &b in &self.bands {
            ids.push(ParamId::Band(b, param));
            if self.reference(b).is_some() {
                ids.push(ParamId::Band(b, BandParam::Q));
            }
        }
        ids
    }

    /// Ends the hold; returns the parameters its gesture opened (none with no hold).
    pub fn end(&mut self) -> Vec<ParamId> {
        let params = self.params();
        *self = ArrowHold::default();
        params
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

    /// `held_now` (issue #38), through the root's update (`watch`): a `ModifiersChanged` names
    /// the modifiers, either focus change clears them, the cursor leaving or entering and a
    /// pointer move leave them.
    #[test]
    fn held_now_follows_the_shell_and_clears_on_focus() {
        use iced::{Event, Point, keyboard, mouse, window};
        let changed = |m| Event::Keyboard(keyboard::Event::ModifiersChanged(m));
        let moved = mouse::Event::CursorMoved {
            position: Point::ORIGIN,
        };
        assert_eq!(held_now(), Modifiers::empty(), "a new thread: nothing held");
        for focus in [window::Event::Focused, window::Event::Unfocused] {
            watch(&changed(Modifiers::SHIFT | Modifiers::COMMAND));
            assert_eq!(held_now(), Modifiers::SHIFT | Modifiers::COMMAND);
            for m in [mouse::Event::CursorLeft, mouse::Event::CursorEntered, moved] {
                watch(&Event::Mouse(m));
                let what = format!("{m:?} after Shift+Ctrl");
                assert_eq!(held_now(), Modifiers::SHIFT | Modifiers::COMMAND, "{what}");
            }
            watch(&Event::Window(focus.clone()));
            assert_eq!(held_now(), Modifiers::empty(), "{focus:?}");
            for m in [mouse::Event::CursorLeft, mouse::Event::CursorEntered, moved] {
                watch(&Event::Mouse(m));
                assert_eq!(held_now(), Modifiers::empty(), "{m:?} after {focus:?}");
            }
        }
        watch(&changed(Modifiers::SHIFT));
        watch(&changed(Modifiers::empty()));
        assert_eq!(held_now(), Modifiers::empty(), "Shift released");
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
                command(key, us_position(key), m, repeat),
                want,
                "{key:?} {m:?} repeat {repeat}"
            );
        }
    }

    /// Where a US layout has `key`: the letter keys the table above uses, Delete, Backspace and
    /// Escape.
    fn us_position(key: &Key) -> Physical {
        let code = match key.as_ref() {
            Key::Named(Named::Delete) => Code::Delete,
            Key::Named(Named::Backspace) => Code::Backspace,
            Key::Named(Named::Escape) => Code::Escape,
            Key::Character("z" | "Z") => Code::KeyZ,
            Key::Character("y" | "Y") => Code::KeyY,
            Key::Character("a" | "A") => Code::KeyA,
            Key::Character("c" | "C") => Code::KeyC,
            Key::Character("v" | "V") => Code::KeyV,
            Key::Character("x" | "X") => Code::KeyX,
            other => panic!("no US position for {other:?}"),
        };
        Physical::Code(code)
    }

    /// Issue #30: the letter printed on the key, on every layout. German:
    /// the key printed Z (US Y position) undoes, the key printed Y redoes; French: the keys
    /// printed Z and A undo and select all, the key printed Q at the US A does nothing; Russian
    /// (no Latin letters): by position; US as before; Ctrl+Shift + the key printed Z redoes on
    /// each; repeats and Alt / Super as for US keys; a key printing a non-letter (Dvorak's ";"
    /// at the US Z) or a Latin letter outside a–z keeps its printed meaning: nothing.
    #[test]
    fn row_30_ctrl_shortcuts_follow_the_printed_letter() {
        use Code::{
            BracketLeft, Digit2, KeyA, KeyC, KeyI, KeyQ, KeyV, KeyW, KeyY, KeyZ, Minus, Semicolon,
            Slash,
        };
        let ctrl = Modifiers::COMMAND;
        let (shift, alt) = (Modifiers::SHIFT, Modifiers::ALT);
        let logo = if cfg!(target_os = "macos") {
            Modifiers::CTRL
        } else {
            Modifiers::LOGO
        };
        let table: [(&str, Code, Modifiers, bool, Option<KeyCommand>); 39] = [
            // German (QWERTZ).
            ("z", KeyY, ctrl, false, Some(Undo)),
            ("y", KeyZ, ctrl, false, Some(Redo)),
            ("Z", KeyY, ctrl | shift, false, Some(Redo)),
            ("z", KeyY, ctrl, true, Some(Undo)),
            ("z", KeyY, ctrl | alt, false, None),
            ("z", KeyY, ctrl | logo, false, None),
            ("ü", BracketLeft, ctrl, false, None),
            ("ß", Minus, ctrl, false, None),
            // French (AZERTY).
            ("z", KeyW, ctrl, false, Some(Undo)),
            ("a", KeyQ, ctrl, false, Some(SelectAll)),
            ("q", KeyA, ctrl, false, None),
            ("Z", KeyW, ctrl | shift, false, Some(Redo)),
            ("a", KeyQ, ctrl, true, None),
            ("é", Digit2, ctrl, false, None),
            // Russian (ЙЦУКЕН): by position.
            ("я", KeyZ, ctrl, false, Some(Undo)),
            ("ф", KeyA, ctrl, false, Some(SelectAll)),
            ("с", KeyC, ctrl, false, Some(Copy)),
            ("м", KeyV, ctrl, false, Some(Paste)),
            ("н", KeyY, ctrl, false, Some(Redo)),
            ("Я", KeyZ, ctrl | shift, false, Some(Redo)),
            ("я", KeyZ, ctrl, true, Some(Undo)),
            ("н", KeyY, ctrl, true, Some(Redo)),
            ("ф", KeyA, ctrl, true, None),
            ("с", KeyC, ctrl, true, None),
            ("м", KeyV, ctrl, true, None),
            ("ф", KeyA, ctrl | shift, false, None),
            ("я", KeyZ, ctrl | alt, false, None),
            ("я", KeyZ, ctrl | logo, false, None),
            ("я", KeyZ, Modifiers::empty(), false, None),
            ("х", BracketLeft, ctrl, false, None),
            // Greek: by position too.
            ("ζ", KeyZ, ctrl, false, Some(Undo)),
            // US unchanged.
            ("z", KeyZ, ctrl, false, Some(Undo)),
            ("Z", KeyZ, ctrl | shift, false, Some(Redo)),
            // Dvorak: the key printed Z sits at the US slash; the US Z position prints ";".
            ("z", Slash, ctrl, false, Some(Undo)),
            (";", KeyZ, ctrl, false, None),
            ("s", Semicolon, ctrl, false, None),
            ("a", KeyA, ctrl, false, Some(SelectAll)),
            // A Latin letter outside a–z on a letter key keeps its printed meaning, never the
            // position: Esperanto's ŭ at the US Y, Turkish dotless ı at the US I.
            ("ŭ", KeyY, ctrl, false, None),
            ("ı", KeyI, ctrl, false, None),
        ];
        for (printed, at, m, repeat, want) in table {
            let key = Key::Character(printed.into());
            assert_eq!(
                command(&key, Physical::Code(at), m, repeat),
                want,
                "{printed:?} at {at:?} {m:?} repeat {repeat}"
            );
        }
        // A non-Latin letter on a key the shell could not place gives nothing.
        let unplaced = Physical::Unidentified(iced::keyboard::key::NativeCode::Unidentified);
        assert_eq!(
            command(&Key::Character("я".into()), unplaced, ctrl, false),
            None
        );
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

/// The arrow keys (issue #29): the steps, the clamps, the modifiers and the hold.
#[cfg(test)]
mod arrow_tests {
    use super::*;
    use sauceeq_dsp::band::Shape;

    fn bell(freq_hz: f64, gain_db: f64) -> BandParams {
        BandParams {
            shape: Shape::Bell,
            freq_hz,
            gain_db,
            ..BandParams::default()
        }
    }

    fn step(arrow: Arrow, fine: bool, p: BandParams) -> Option<BandParams> {
        Nudge { arrow, fine }.step(p)
    }

    /// The steps: 1 kHz → 1059.46 Hz (a semitone) / 1005.79 Hz (10 cents) and back down to
    /// 943.87 / 994.24 Hz; gain 0 → 1 / 0.1 dB and down to −1 / −0.1. Nothing else changes.
    #[test]
    fn steps_and_shift_steps() {
        let p = bell(1000.0, 0.0);
        let hz = |a, fine| step(a, fine, p).expect("a step").freq_hz;
        let db = |a, fine| step(a, fine, p).expect("a step").gain_db;
        let near = |got: f64, want: f64| (got - want).abs() < 0.005;
        assert!(
            near(hz(Arrow::Right, false), 1059.46),
            "{}",
            hz(Arrow::Right, false)
        );
        assert!(
            near(hz(Arrow::Right, true), 1005.79),
            "{}",
            hz(Arrow::Right, true)
        );
        assert!(
            near(hz(Arrow::Left, false), 943.87),
            "{}",
            hz(Arrow::Left, false)
        );
        assert!(
            near(hz(Arrow::Left, true), 994.24),
            "{}",
            hz(Arrow::Left, true)
        );
        assert!((db(Arrow::Up, false) - 1.0).abs() < 1e-12);
        assert!((db(Arrow::Up, true) - 0.1).abs() < 1e-12);
        assert!((db(Arrow::Down, false) + 1.0).abs() < 1e-12);
        assert!((db(Arrow::Down, true) + 0.1).abs() < 1e-12);
        let up = step(Arrow::Up, false, p).expect("a step");
        assert_eq!(BandParams { gain_db: 0.0, ..up }, p, "only the gain moves");
        let right = step(Arrow::Right, false, p).expect("a step");
        assert_eq!(
            BandParams {
                freq_hz: 1000.0,
                ..right
            },
            p,
            "only the frequency"
        );
    }

    /// The clamps: gain ±30 dB, frequency 10 Hz … 30 kHz; a value at its end stays.
    #[test]
    fn steps_clamp_at_the_ranges() {
        let s = |a, p| step(a, false, p).expect("a step");
        assert_eq!(s(Arrow::Up, bell(1000.0, 29.5)).gain_db, 30.0);
        assert_eq!(s(Arrow::Up, bell(1000.0, 30.0)).gain_db, 30.0);
        assert_eq!(s(Arrow::Down, bell(1000.0, -29.5)).gain_db, -30.0);
        assert_eq!(s(Arrow::Right, bell(29_000.0, 0.0)).freq_hz, 30_000.0);
        assert_eq!(s(Arrow::Right, bell(30_000.0, 0.0)).freq_hz, 30_000.0);
        assert_eq!(s(Arrow::Left, bell(10.2, 0.0)).freq_hz, 10.0);
    }

    /// A shape with no gain takes no Up / Down step, but Left / Right moves it.
    #[test]
    fn gainless_shapes_take_no_gain_step() {
        for shape in [Shape::LowCut, Shape::HighCut, Shape::Notch, Shape::BandPass] {
            let p = BandParams {
                shape,
                ..bell(1000.0, 0.0)
            };
            assert_eq!(step(Arrow::Up, false, p), None, "{shape:?}");
            assert_eq!(step(Arrow::Down, true, p), None, "{shape:?}");
            assert!(step(Arrow::Right, false, p).is_some(), "{shape:?}");
        }
    }

    /// Plain and Shift arrows nudge; Ctrl, Alt, Super (and the platform's other key) leave them
    /// free; other keys are no arrow.
    #[test]
    fn the_arrow_modifiers() {
        let up = Key::Named(Named::ArrowUp);
        let plain = Some(Nudge {
            arrow: Arrow::Up,
            fine: false,
        });
        assert_eq!(nudge(&up, Modifiers::empty()), plain);
        let fine = nudge(&up, Modifiers::SHIFT).expect("Shift nudges");
        assert!(fine.fine);
        for m in [
            Modifiers::CTRL,
            Modifiers::ALT,
            Modifiers::LOGO,
            Modifiers::COMMAND,
        ] {
            assert_eq!(nudge(&up, m), None, "{m:?}");
        }
        assert_eq!(nudge(&Key::Named(Named::Enter), Modifiers::empty()), None);
        let left = Key::Named(Named::ArrowLeft);
        assert_eq!(Arrow::of(&left), Some(Arrow::Left));
        assert_eq!(Arrow::Left.param(), BandParam::Freq);
        assert_eq!(Arrow::Down.param(), BandParam::Gain);
    }

    /// The hold: a fresh press starts, repeats of the held arrow continue, a repeat of another
    /// arrow or after the end is ignored; a release is held back 20 ms and is due after it; a
    /// repeat inside the window takes the release back.
    #[test]
    fn the_hold_holds_a_release_back() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let b = BandId::new(2).expect("id");
        let mut h = ArrowHold::default();
        assert_eq!(h.press(Arrow::Up, true), HoldStep::Ignore, "no hold yet");
        assert_eq!(h.press(Arrow::Up, false), HoldStep::Start);
        h.begin(Arrow::Up, &[(b, BandParams::default())], false);
        assert!(h.active() && !h.pending());
        assert_eq!(h.params(), vec![ParamId::Band(b, BandParam::Gain)]);
        h.release(Arrow::Left, ms(10));
        assert!(!h.pending(), "another arrow's release");
        h.release(Arrow::Up, ms(10));
        assert!(h.pending() && !h.due(ms(30)), "20 ms: still held back");
        assert!(h.due(ms(31)), "21 ms: due");
        assert_eq!(h.press(Arrow::Up, true), HoldStep::Continue);
        assert!(!h.pending() && !h.due(ms(500)), "the repeat took it back");
        assert_eq!(h.press(Arrow::Down, true), HoldStep::Ignore);
        assert_eq!(h.press(Arrow::Up, false), HoldStep::Start, "a fresh press");
        assert_eq!(h.end(), vec![ParamId::Band(b, BandParam::Gain)]);
        assert!(!h.active() && h.end().is_empty());
        assert_eq!(h.press(Arrow::Up, true), HoldStep::Ignore, "after the end");
    }

    /// A mouse press of any button and the focus loss end a hold; a move, a release, the focus
    /// coming back or a key do not.
    #[test]
    fn what_ends_a_hold_at_once() {
        use iced::{Event, Point, keyboard, mouse, window};
        for b in [
            mouse::Button::Left,
            mouse::Button::Right,
            mouse::Button::Middle,
        ] {
            assert!(ends_hold(&Event::Mouse(mouse::Event::ButtonPressed(b))));
        }
        assert!(ends_hold(&Event::Window(window::Event::Unfocused)));
        let moved = mouse::Event::CursorMoved {
            position: Point::ORIGIN,
        };
        let released = mouse::Event::ButtonReleased(mouse::Button::Left);
        assert!(!ends_hold(&Event::Mouse(moved)));
        assert!(!ends_hold(&Event::Mouse(released)));
        assert!(!ends_hold(&Event::Window(window::Event::Focused)));
        let m = keyboard::Event::ModifiersChanged(Modifiers::SHIFT);
        assert!(!ends_hold(&Event::Keyboard(m)));
    }
}
