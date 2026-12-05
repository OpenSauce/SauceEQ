//! The delete confirm's look (the preset-edit design's E-6, E-7, E-11): one block that asks
//! `Delete the preset “{name}”?` with `Cancel` and `Delete` — built and measured here, opened by
//! nothing yet (issue #10, part 4 of 6; part 5 wires it in).
//!
//! - **The block** (E-6): the help hint's block — `--mn-block`, `--r-hint`, the `--mn-edge` at
//!   `--sw-mn-edge` inside the outline (the neutral edge: a question, not a failure), no badge —
//!   one line never wrapped: 25 px high, `--sz-hint-pad-x` + the question + `--sz-ask-gap-text`
//!   + the two buttons `--sz-ask-gap` apart + `--sz-item-y` wide ([`size_of`], [`parts`]).
//! - **The question** ([`QUESTION`], [`question`]): the bar's type in `--c-ink` from x 10 on the
//!   message's baseline; the name inside it cut at `--sz-ask-name-w` ([`name_shown`]).
//! - **The buttons**: held as the bar holds its items (`--sz-item-y`, `--sz-item-h`, `--r-chip`),
//!   each its label + 2 × `--sz-ask-btn-pad` wide, the label centred; [`CANCEL`] engaged
//!   (`--c-chip-on`), [`DELETE`] in the failure red (`--c-fail`); pointed at or pressed, either
//!   one `--mn-hover` ([`Button`]).
//! - **Its place** (E-7): the failure message's, anchor A ([`place`] through
//!   `message::under_name`).
//!
//! - **What each input does** (E-8, E-9; the approach's §2.5 "Pure core", review N6, N8):
//!   [`Core::on`] reads one event and where the pointer is ([`Spot::at`] from [`Parts`]) and says
//!   what it chooses and whether it is taken ([`Outcome`], [`Capture`]). It decides; it does not
//!   act, and nothing opens it yet (part 5's second half: the layer and the wiring).
//!
//! No layer and no wiring here.

use std::borrow::Cow;

use iced::keyboard::{self, key};
use iced::widget::canvas::{Frame, Path, Stroke, Text};
use iced::widget::text::Alignment;
use iced::{Color, Event, Point, Rectangle, Size, mouse};

use super::draw::{BLOCK_RADIUS, TEXT_FACE, TEXT_PX, advance};
use super::layout::{BLOCK_ROWS, fit_name};
use super::message::{text_of, text_width, under_name};
use crate::regions::Regions;
use crate::theme;

/// The question: `{name}` stands for the preset's name as [`name_shown`] gives it; the
/// quotes are `“` U+201C and `”` U+201D.
pub const QUESTION: &str = "Delete the preset \u{201C}{name}\u{201D}?";
/// The first button: the choice Enter takes.
pub const CANCEL: &str = "Cancel";
/// The second button: the rows' one word for removing, `context::items::DELETE`.
pub use crate::menus::context::items::DELETE;

/// What [`QUESTION`]'s `{name}` is replaced by.
const NAME_SLOT: &str = "{name}";

/// The buttons' rows in the block: `--sz-item-y` 3, and `--sz-item-h` 19 from [`BLOCK_ROWS`]'
/// inclusive rows (3 … 21); the same `--sz-item-y` is the room right of the last button.
const BUTTON_Y: f32 = BLOCK_ROWS.0;
const BUTTON_H: f32 = BLOCK_ROWS.1 - BLOCK_ROWS.0 + 1.0;

const _: () = assert!(BUTTON_Y == 3.0 && BUTTON_H == 19.0);

/// One of the block's two buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// [`CANCEL`].
    Cancel,
    /// [`DELETE`].
    Delete,
}

/// The block's parts in window coordinates: what part 5's pointer reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parts {
    /// The whole block.
    pub block: Rectangle,
    /// The question's line box: from x `--sz-hint-pad-x`, its drawn width, the line between the
    /// block's `--sz-hint-pad-y` insets.
    pub question: Rectangle,
    /// The [`CANCEL`] button.
    pub cancel: Rectangle,
    /// The [`DELETE`] button.
    pub delete: Rectangle,
}

impl Parts {
    /// The button `which`'s rectangle.
    #[must_use]
    pub fn button(&self, which: Button) -> Rectangle {
        match which {
            Button::Cancel => self.cancel,
            Button::Delete => self.delete,
        }
    }
}

/// `name` as the question shows it: whole when it is at most `--sz-ask-name-w` wide in the bar's
/// type, else cut to it with the ellipsis (the fit rule for texts, the preset name's own `fit_name`).
#[must_use]
pub fn name_shown(name: &str) -> Cow<'_, str> {
    fit_name(name, theme::ASK_NAME_W, |s| advance(s, TEXT_FACE, TEXT_PX))
}

/// The question for the preset `name`: [`QUESTION`] holding [`name_shown`].
#[must_use]
pub fn question(name: &str) -> String {
    QUESTION.replace(NAME_SLOT, &name_shown(name))
}

/// A button's width for `label`: its drawn width + 2 × `--sz-ask-btn-pad` (55 for both words).
#[must_use]
pub fn button_width(label: &str) -> f32 {
    text_width(label) + 2.0 * theme::ASK_BTN_PAD
}

/// The block's parts for the preset `name` with its top-left at `at`.
#[must_use]
pub fn parts(at: Point, name: &str) -> Parts {
    let q = text_width(&question(name));
    let line = theme::MSG_HEIGHT - 2.0 * theme::HINT_PAD_Y;
    let question = Rectangle::new(
        Point::new(at.x + theme::HINT_PAD_X, at.y + theme::HINT_PAD_Y),
        Size::new(q, line),
    );
    let button = |x: f32, label: &str| {
        Rectangle::new(
            Point::new(x, at.y + BUTTON_Y),
            Size::new(button_width(label), BUTTON_H),
        )
    };
    let cancel = button(question.x + q + theme::ASK_GAP_TEXT, CANCEL);
    let delete = button(cancel.x + cancel.width + theme::ASK_GAP, DELETE);
    let width = delete.x + delete.width + BUTTON_Y - at.x;
    Parts {
        block: Rectangle::new(at, Size::new(width, theme::MSG_HEIGHT)),
        question,
        cancel,
        delete,
    }
}

/// The block's size for the preset `name`: 10 + q + 10 + b₁ + 4 + b₂ + 3 by 25 (E-6).
#[must_use]
pub fn size_of(name: &str) -> Size {
    parts(Point::ORIGIN, name).block.size()
}

/// The block for the preset `name` in its place (E-7): the failure message's anchor A under the
/// name of `regions` in `window`, beside the shown `drawers` (`message::under_name`); `None` on
/// a layout without the name.
#[must_use]
pub fn place(regions: &Regions, window: Size, name: &str, drawers: &[Rectangle]) -> Option<Parts> {
    let rect = under_name(regions, window, size_of(name), drawers)?;
    Some(parts(rect.position(), name))
}

/// The block at `rect` asking about the preset `name`, the button `lit` pointed at or pressed:
/// the fill, the edge inside the outline, the question, the two buttons and their labels.
pub fn draw(frame: &mut Frame, rect: Rectangle, name: &str, lit: Option<Button>) {
    let p = theme::palette();
    let block = Path::rounded_rectangle(rect.position(), rect.size(), theme::HINT_RADIUS.into());
    frame.fill(&block, p.menu_bg);
    let (w, half) = (theme::MENU_EDGE_W, theme::MENU_EDGE_W / 2.0);
    let edge = Path::rounded_rectangle(
        Point::new(rect.x + half, rect.y + half),
        Size::new(rect.width - w, rect.height - w),
        (theme::HINT_RADIUS - half).into(),
    );
    let edge_stroke = Stroke::default().with_color(p.menu_border).with_width(w);
    frame.stroke(&edge, edge_stroke);
    let text = question(name);
    let mut q = text_of(rect, &text);
    q.position.x = rect.x + theme::HINT_PAD_X;
    frame.fill_text(q);
    let parts = parts(rect.position(), name);
    for (which, label, fill, ink) in [
        (Button::Cancel, CANCEL, p.bar_chip_on, p.bar_chip_on_text),
        (Button::Delete, DELETE, p.fail(), p.fail_on()),
    ] {
        let (fill, ink) = if lit == Some(which) {
            (p.menu_highlight, p.menu_highlight_text)
        } else {
            (fill, ink)
        };
        draw_button(frame, rect, parts.button(which), label, (fill, ink));
    }
}

/// One button at `at` in the block `rect`: its `--r-chip` fill and its label centred on it, on
/// the question's baseline (the button's y 3 … 22 and the question's line box y 5 … 20 share
/// the middle y 12.5, so one baseline centres both).
fn draw_button(
    frame: &mut Frame,
    rect: Rectangle,
    at: Rectangle,
    label: &str,
    (fill, ink): (Color, Color),
) {
    let chip = Path::rounded_rectangle(at.position(), at.size(), BLOCK_RADIUS.into());
    frame.fill(&chip, fill);
    let mut text: Text = text_of(rect, label);
    text.position.x = at.x + at.width / 2.0;
    text.align_x = Alignment::Center;
    text.color = ink;
    frame.fill_text(text);
}

/// Where the pointer is for the open block: on a button, on the block's ground (its fill around
/// the buttons, the question), or off the block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// On [`CANCEL`].
    Cancel,
    /// On [`DELETE`].
    Delete,
    /// On the block, off both buttons.
    Ground,
    /// Off the block: the plot, the bar, a panel, outside the window.
    Outside,
}

impl Spot {
    /// The spot of `point` (window coordinates) on the block `parts`.
    #[must_use]
    pub fn at(parts: &Parts, point: Point) -> Self {
        if parts.cancel.contains(point) {
            Self::Cancel
        } else if parts.delete.contains(point) {
            Self::Delete
        } else if parts.block.contains(point) {
            Self::Ground
        } else {
            Self::Outside
        }
    }

    /// The button this spot is on.
    #[must_use]
    pub fn button(self) -> Option<Button> {
        match self {
            Self::Cancel => Some(Button::Cancel),
            Self::Delete => Some(Button::Delete),
            Self::Ground | Self::Outside => None,
        }
    }
}

/// What one event decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Outcome {
    /// The choice it made: [`Button::Cancel`] (a release on `Cancel`, Enter, Escape, a press
    /// outside, the window losing the focus) or [`Button::Delete`] (a release on `Delete`);
    /// `None` for nothing. A choice closes the block.
    pub choice: Option<Button>,
    /// The button drawn pointed at or pressed after it ([`draw`]'s `lit`, [`Core::lit`]).
    pub lit: Option<Button>,
}

/// Whether the event goes on beneath the block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capture {
    /// The block takes it: nothing beneath sees it.
    Taken,
    /// It goes on beneath.
    Passed,
}

/// The confirm's input rules (E-8, E-9), testable without iced's runtime. Its state outlives the
/// close (review N6): a release it owes is taken even after the block has gone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Core {
    /// Whether the block is open.
    open: bool,
    /// The button a left press armed, while that press is held.
    armed: Option<Button>,
    /// The button under the pointer.
    pointed: Option<Button>,
    /// The mouse buttons whose press the block took and whose release it still owes ([`bit`]).
    owed: u8,
    /// Every mouse button seen held, its press taken or passed on ([`bit`]).
    held: u8,
}

/// A mouse button's bit in [`Core`]'s sets.
fn bit(b: mouse::Button) -> u8 {
    match b {
        mouse::Button::Left => 1,
        mouse::Button::Right => 2,
        mouse::Button::Middle => 4,
        mouse::Button::Back => 8,
        mouse::Button::Forward => 16,
        mouse::Button::Other(_) => 32,
    }
}

impl Core {
    /// Opens the block with the pointer at `spot`; the releases it owes stay owed.
    pub fn open(&mut self, spot: Spot) {
        self.open = true;
        self.armed = None;
        self.pointed = spot.button();
    }

    /// Closes the block from outside it (the app: anything that closes the lists, the loaded
    /// name changing); the releases it owes stay owed (N6).
    pub fn close(&mut self) {
        self.open = false;
        self.armed = None;
        self.pointed = None;
    }

    /// Whether the block is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The button drawn pointed at or pressed (E-6, the menus' pointed-at meaning: a left release here
    /// chooses it): the armed one while the pointer is on it; none while any other left press
    /// is held; else the one under the pointer.
    #[must_use]
    pub fn lit(&self) -> Option<Button> {
        match self.armed {
            Some(b) => self.pointed.filter(|&p| p == b),
            None if self.open && self.held & bit(mouse::Button::Left) == 0 => self.pointed,
            None => None,
        }
    }

    /// What `event` does with the pointer at `spot`.
    pub fn on(&mut self, event: &Event, spot: Spot) -> (Outcome, Capture) {
        let (choice, capture) = match event {
            Event::Mouse(m) => self.on_mouse(*m, spot),
            Event::Keyboard(k) if self.open => on_key(k),
            // Input-method text is keyboard input, touch is pointer input: taken while open.
            Event::InputMethod(_) | Event::Touch(_) if self.open => (None, Capture::Taken),
            // The window losing the focus closes it, as it closes the lists, and goes on.
            Event::Window(iced::window::Event::Unfocused) if self.open => {
                (Some(Button::Cancel), Capture::Passed)
            }
            // Not input (a frame, a resize): beneath keeps drawing what the audio draws.
            _ => (None, Capture::Passed),
        };
        if choice.is_some() {
            self.close();
        }
        let lit = self.lit();
        (Outcome { choice, lit }, capture)
    }

    /// A mouse event at `spot`.
    fn on_mouse(&mut self, event: mouse::Event, spot: Spot) -> (Option<Button>, Capture) {
        match event {
            mouse::Event::ButtonPressed(b) => {
                self.held |= bit(b);
                if !self.open {
                    // A press of a button whose release was owed: that release was lost.
                    self.owed &= !bit(b);
                    return (None, Capture::Passed);
                }
                self.owed |= bit(b);
                self.pointed = spot.button();
                match (b, spot) {
                    // A press anywhere else cancels, consumed with its release (F-1).
                    (_, Spot::Outside) => (Some(Button::Cancel), Capture::Taken),
                    (mouse::Button::Left, _) => {
                        self.armed = spot.button();
                        (None, Capture::Taken)
                    }
                    _ => (None, Capture::Taken),
                }
            }
            mouse::Event::ButtonReleased(b) => {
                self.held &= !bit(b);
                if self.open {
                    self.pointed = spot.button();
                }
                let armed = match b {
                    mouse::Button::Left => self.armed.take(),
                    _ => None,
                };
                if self.owed & bit(b) == 0 {
                    // Held from before the opening: it goes on and chooses nothing.
                    return (None, Capture::Passed);
                }
                self.owed &= !bit(b);
                let chosen = armed.filter(|&a| self.open && spot.button() == Some(a));
                (chosen, Capture::Taken)
            }
            _ if !self.open => (None, Capture::Passed),
            mouse::Event::CursorMoved { .. } | mouse::Event::CursorEntered => {
                self.pointed = spot.button();
                (None, Capture::Taken)
            }
            mouse::Event::CursorLeft => {
                self.pointed = None;
                (None, Capture::Taken)
            }
            mouse::Event::WheelScrolled { .. } => (None, Capture::Taken),
        }
    }
}

/// A key while open: Enter and Escape cancel; every other press does nothing and is taken (Tab
/// and the arrows move nothing, F-3); a release and a modifier change go on (N8: the display
/// pairs a held key's repeats by them).
fn on_key(event: &keyboard::Event) -> (Option<Button>, Capture) {
    match event {
        keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(key::Named::Enter | key::Named::Escape),
            ..
        } => (Some(Button::Cancel), Capture::Taken),
        keyboard::Event::KeyPressed { .. } => (None, Capture::Taken),
        keyboard::Event::KeyReleased { .. } | keyboard::Event::ModifiersChanged(_) => {
            (None, Capture::Passed)
        }
    }
}
