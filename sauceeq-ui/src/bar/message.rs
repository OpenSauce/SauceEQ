//! The presets' failure message (L-1 – L-9; its texts are [`TEXTS`]): one small
//! block that says why a preset act failed — under the preset name (anchor A) or beside the
//! greyed preset row it explains (anchor B).
//!
//! - **The block** (L-1): the help hint's block — `--mn-block`, `--r-hint`, its insets, its
//!   badge's place — with a `--c-fail` edge and badge, the badge's bar in `--c-fail-on`, one line
//!   never wrapped: 25 px high, the text's width + 41 wide ([`size_of`], [`BADGE`], [`MARK`]).
//! - **Its place** (L-2, L-3): [`under_name`] (left-aligned to the name's rectangle, 4 px under
//!   it, moved left of a shown drawer it would come within 4 px of) and [`beside_row`] (4 px right
//!   of the greyed row's column, centred on the row; flipped left of the column, then kept inside).
//! - **Its layer** (L-4): L19b, above the menus and lists, below the value tooltip, the help hint
//!   and the About view (`SauceApp::view`'s list). **It takes no press, no key and never the
//!   focus:** [`Layer`] captures nothing and reports no pointer look, so every event goes where it
//!   goes without it.
//! - **Its life** (L-5 – L-7, no time): a field's message lives in the save field
//!   (`entry::save::Open`: it goes when the text changes or the field closes); a message
//!   elsewhere is the app's and goes at the next press or key the window takes — [`Layer`]
//!   publishes `Message::DismissFailure` for it, without taking the event; a greyed row's reason
//!   is drawn while the pointer is on its row ([`Reason`]).

use std::cell::RefCell;

use iced::alignment::Vertical;
use iced::widget::canvas::{self, Action, Canvas, Event as CanvasEvent, Frame, Geometry, Path};
use iced::widget::canvas::{Stroke, Text};
use iced::widget::text::{Alignment, LineHeight};
use iced::{Element, Length, Pixels, Point, Rectangle, Renderer, Size, Theme, keyboard, mouse};

use super::draw::{TEXT_FACE, TEXT_PX, advance};
use super::layout::TEXT_ROWS;
use crate::app::Message;
use crate::graph::draw::scales::{TextStyle, drawn_text_top};
use crate::hoverpanel::Which;
use crate::menus::context::{self, Laid, Target};
use crate::menus::presets::Listed;
use crate::preset::PresetError;
use crate::preset::store::{NameRule, RenameError, name_rule};
use crate::regions::Regions;
use crate::theme;
use crate::widgets::text_entry::CARET_R;

/// The fifteen texts (texts 1 … 15, L-8), in their ids' order.
pub const TEXTS: [&str; 15] = [
    "Not saved. The name is empty.",
    "Not saved. A name has 64 characters at most.",
    "Not saved. The name is too long for a file.",
    "Not saved. No / \\ : * ? \" < > | in a name.",
    "Not saved. No control characters in a name.",
    "Not saved. A name cannot start with a full stop.",
    "Not saved. A name cannot end with a full stop.",
    "Not saved. Flat is the built-in preset\u{2019}s name.",
    "Not saved. Windows keeps this name for itself.",
    "Not saved. The preset folder cannot be written to.",
    "Not loaded. The preset\u{2019}s file is gone or unreadable.",
    "Cannot load. A format this version does not read.",
    "Cannot load. The file is not a readable preset.",
    "Cannot load. The file is too large for a preset.",
    "Not set as default. The preset folder cannot be written to.",
];

/// The refused name's text when no P-31 rule is named (L-8's fallback).
pub const FALLBACK: &str = "Not saved. The name is not allowed.";

/// The rename's twelve texts (the preset-edit design's E-11), in the design's order:
/// the nine name rules in L-8's order, the clash, the gone file, any other failure.
pub const RENAME_TEXTS: [&str; 12] = [
    "Not renamed. The name is empty.",
    "Not renamed. A name has 64 characters at most.",
    "Not renamed. The name is too long for a file.",
    "Not renamed. No / \\ : * ? \" < > | in a name.",
    "Not renamed. No control characters in a name.",
    "Not renamed. A name cannot start with a full stop.",
    "Not renamed. A name cannot end with a full stop.",
    "Not renamed. Flat is the built-in preset\u{2019}s name.",
    "Not renamed. Windows keeps this name for itself.",
    "Not renamed. Another preset has this name.",
    "Not renamed. The preset\u{2019}s file is gone.",
    "Not renamed. The preset\u{2019}s file cannot be renamed.",
];

/// The delete's failure (the preset-edit design's E-11): any file-system error, the file
/// still there.
pub const DELETE_FAILED: &str = "Not deleted. The preset\u{2019}s file cannot be deleted.";

/// Why a greyed preset row does not load (P-8, P-34, P-42).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Greyed {
    /// A `format` other than 1 (`PresetError::Format`; text 12).
    Format,
    /// Not a format-1 preset: broken text, an unknown word, or a file that does not read
    /// (text 13).
    NotPreset,
    /// Over the size cap (`PresetError::TooLarge`; text 14).
    TooLarge,
}

/// A preset act that failed: what the message says (L-8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The save field's name refused, by the first P-31 rule it breaks (texts 1 … 9); `None`:
    /// no rule named ([`FALLBACK`]).
    Refused(Option<NameRule>),
    /// A save's write failed (P-30; text 10).
    SaveFailed,
    /// A pick or ‹ › did not load (P-17; text 11).
    LoadFailed,
    /// A greyed row's reason (texts 12 … 14).
    Greyed(Greyed),
    /// `Set as default`'s marker not written (text 15); also a rename whose marker did not
    /// follow (the file stays renamed; the message says the marker did not move).
    DefaultFailed,
    /// Rename's field: the name breaks this P-31 rule (one text per rule).
    RenameRefused(NameRule),
    /// Rename's field: another preset has the name, ignoring case.
    RenameClash,
    /// Rename's field: the loaded preset's file is gone.
    RenameGone,
    /// Rename's field: any other failure of the rename.
    RenameFailed,
    /// The loaded preset's file not removed by a delete, the file still there.
    DeleteFailed,
}

impl Failure {
    /// The refusal of the save field's text `name` ([`name_rule`]).
    #[must_use]
    pub fn refused(name: &str) -> Self {
        Self::Refused(name_rule(name))
    }

    /// The refusal of Rename's text `name`: [`Self::RenameRefused`] by the first P-31 rule it
    /// breaks; [`Self::RenameFailed`] where no rule is named (the slice has no rename fallback).
    #[must_use]
    pub fn rename_refused(name: &str) -> Self {
        name_rule(name).map_or(Self::RenameFailed, Self::RenameRefused)
    }

    /// What Rename's field shows for the store's `error` (E-4, the rename's twelve texts).
    #[must_use]
    pub fn rename_error(error: &RenameError) -> Self {
        match error {
            RenameError::Refused(rule) => Self::RenameRefused(*rule),
            RenameError::Clash => Self::RenameClash,
            RenameError::Gone => Self::RenameGone,
            RenameError::Failed(_) => Self::RenameFailed,
        }
    }

    /// The reason a listing entry greyed by `error` shows.
    #[must_use]
    pub fn greyed(error: &PresetError) -> Self {
        Self::Greyed(match error {
            PresetError::Format(_) => Greyed::Format,
            PresetError::TooLarge => Greyed::TooLarge,
            _ => Greyed::NotPreset,
        })
    }

    /// Its text ([`TEXTS`], L-8).
    #[must_use]
    pub fn text(self) -> &'static str {
        let i = match self {
            Self::Refused(None) => return FALLBACK,
            Self::Refused(Some(rule)) => rule_index(rule),
            Self::SaveFailed => 9,
            Self::LoadFailed => 10,
            Self::Greyed(Greyed::Format) => 11,
            Self::Greyed(Greyed::NotPreset) => 12,
            Self::Greyed(Greyed::TooLarge) => 13,
            Self::DefaultFailed => 14,
            Self::RenameRefused(rule) => return RENAME_TEXTS[rule_index(rule)],
            Self::RenameClash => return RENAME_TEXTS[9],
            Self::RenameGone => return RENAME_TEXTS[10],
            Self::RenameFailed => return RENAME_TEXTS[11],
            Self::DeleteFailed => return DELETE_FAILED,
        };
        TEXTS[i]
    }
}

/// `rule`'s place in L-8's order (the save's texts 1 … 9 and the rename's nine rule texts alike).
fn rule_index(rule: NameRule) -> usize {
    match rule {
        NameRule::Empty => 0,
        NameRule::TooManyChars => 1,
        NameRule::TooManyBytes => 2,
        NameRule::ReservedChar => 3,
        NameRule::ControlChar => 4,
        NameRule::LeadingDot => 5,
        NameRule::TrailingDot => 6,
        NameRule::Flat => 7,
        NameRule::DeviceName => 8,
    }
}

/// The badge in the block (8, 4.5, 16 × 16; L-1 item 2), block coordinates.
pub const BADGE: Rectangle = Rectangle {
    x: theme::HINT_BADGE_X,
    y: theme::HINT_BADGE_Y,
    width: theme::HINT_BADGE,
    height: theme::HINT_BADGE,
};

/// The badge's bar, centred on the badge (12, 11.5, 8 × 2; L-1 item 3), block coordinates.
pub const MARK: Rectangle = Rectangle {
    x: BADGE.x + (BADGE.width - theme::MSG_MARK.0) / 2.0,
    y: BADGE.y + (BADGE.height - theme::MSG_MARK.1) / 2.0,
    width: theme::MSG_MARK.0,
    height: theme::MSG_MARK.1,
};

/// The width of `text` as the block draws it, whole px: its advance in the bar's type
/// (`--fs-bar` 12 / `--fw-bar` 750), rounded.
#[must_use]
pub fn text_width(text: &str) -> f32 {
    advance(text, TEXT_FACE, TEXT_PX).round()
}

/// The block's size for `text`: its [`text_width`] + `--sz-hint-in` + `--sz-hint-pad-x` (+ 41)
/// by 25 (L-1). One line at every width: it never wraps.
#[must_use]
pub fn size_of(text: &str) -> Size {
    let width = text_width(text) + theme::HINT_TEXT_IN + theme::HINT_PAD_X;
    Size::new(width, theme::MSG_HEIGHT)
}

/// The window's whole-px size, as every layout rounds it.
fn whole(window: Size) -> Size {
    Size::new(window.width.round(), window.height.round())
}

/// Anchor A (L-2): a block of `size` under the preset name of `regions` in `window` — left
/// edge the name's rectangle's (g + 22), top its bottom + `--sz-msg-off` (26); where it would come
/// within 4 px of a shown drawer of `drawers` lying on its rows to its right, its right edge 4 px
/// left of that drawer; then kept ≥ `--sz-msg-off` (4) inside the window. `None` on a layout without the name.
#[must_use]
pub fn under_name(
    regions: &Regions,
    window: Size,
    size: Size,
    drawers: &[Rectangle],
) -> Option<Rectangle> {
    let name = crate::entry::save::rect(regions, window)?;
    let top = name.y + name.height + theme::MSG_OFF;
    let mut x = name.x;
    for d in drawers {
        let on_rows = d.y < top + size.height && top < d.y + d.height;
        if on_rows && d.x >= name.x && x + size.width > d.x - theme::MSG_OFF {
            x = d.x - theme::MSG_OFF - size.width;
        }
    }
    let (w, m) = (whole(window), theme::MSG_OFF);
    let x = x.min(w.width - m - size.width).max(m);
    Some(Rectangle::new(Point::new(x, top), size))
}

/// Anchor B (L-3): a block of `size` beside the greyed row `row` of the list column `column` in
/// `window` — left = the column's right edge + `--sz-msg-off`, top = the row's top less half the
/// height the block has over the row (− 2 on the 21 px row); past W − 4 it is right-aligned 4 px
/// left of the column; past x 4 then too, x = W − 4 − its width. It does not move for a drawer.
#[must_use]
pub fn beside_row(row: Rectangle, column: Rectangle, size: Size, window: Size) -> Rectangle {
    let (w, m) = (whole(window), theme::MSG_OFF);
    let top = row.y - (size.height - row.height) / 2.0;
    let mut x = column.x + column.width + theme::MSG_OFF;
    if x + size.width > w.width - m {
        x = column.x - theme::MSG_OFF - size.width;
        if x < m {
            x = w.width - m - size.width;
        }
    }
    Rectangle::new(Point::new(x, top), size)
}

/// A greyed row's reason in the open preset list: the row's rectangle (where the pointer shows
/// it), the block's and what it says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reason {
    /// The greyed row's rectangle, window coordinates.
    pub row: Rectangle,
    /// The block's rectangle ([`beside_row`]).
    pub block: Rectangle,
    /// What it says (texts 12 … 14).
    pub failure: Failure,
}

/// Every greyed row's [`Reason`] in the preset list `open` showing `listed` on `regions` in
/// `window`: the rows and columns as the list's layer lays them out ([`Laid::presets`],
/// [`context::place_of`]). A greyed entry in no column has none.
#[must_use]
pub fn reasons(
    open: context::Open,
    listed: Listed<'_>,
    regions: &Regions,
    window: Size,
) -> Vec<Reason> {
    if open.target != Target::Presets {
        return Vec::new();
    }
    let rows = listed.rows();
    let laid = Laid::presets(&rows, regions, window, Some(listed.tagged_row()));
    let place = context::place_of(open, &laid, None, (regions, window), None);
    let columns: Vec<Rectangle> = std::iter::once(place.outer)
        .chain(laid.further_columns())
        .collect();
    let greyed = listed.entries.iter().enumerate();
    let greyed = greyed.filter_map(|(i, e)| Some((i, e.unreadable.as_ref()?)));
    greyed
        .filter_map(|(i, error)| {
            // Entry i is row i + 2: `Flat`, the separator, then the entries (`presets::rows`).
            let row = place.row_rect(&laid, i + 2)?;
            let column = columns
                .iter()
                .find(|c| c.x <= row.x && row.x < c.x + c.width)?;
            let failure = Failure::greyed(error);
            let block = beside_row(row, *column, size_of(failure.text()), window);
            Some(Reason {
                row,
                block,
                failure,
            })
        })
        .collect()
}

/// The reason of `reasons` whose row the pointer at `p` is on.
#[must_use]
pub fn reason_at(reasons: &[Reason], p: Point) -> Option<&Reason> {
    reasons.iter().find(|r| context::covers(r.row, p))
}

/// The message under the preset name, as the app has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Named {
    /// What it says.
    pub failure: Failure,
    /// Whether the next press or key the window takes removes it (a message outside the save
    /// field, L-5 – L-7 (b)); a field's message goes with the field's text or the field.
    pub goes_on_input: bool,
}

/// The failure message's layer (L19b): the message under the name, the shown drawers it keeps
/// clear of, and the open preset list whose greyed rows explain themselves.
pub struct Layer<'a> {
    regions: &'static Regions,
    named: Option<Named>,
    drawers: [bool; 2],
    list: Option<(context::Open, Listed<'a>)>,
}

impl<'a> Layer<'a> {
    /// The layer on `regions`: `named` under the preset name, the analyzer and output drawers
    /// shown as `drawers` says, the preset list `list` if it is the open one.
    #[must_use]
    pub fn new(
        regions: &'static Regions,
        named: Option<Named>,
        drawers: [bool; 2],
        list: Option<(context::Open, Listed<'a>)>,
    ) -> Self {
        let list = list.filter(|(open, _)| open.target == Target::Presets);
        Self {
            regions,
            named,
            drawers,
            list,
        }
    }

    /// The shown drawers' rectangles in `window`.
    fn drawer_rects(&self, window: Size) -> Vec<Rectangle> {
        let which = [Which::Analyzer, Which::Output];
        (which.into_iter().zip(self.drawers))
            .filter(|&(_, shown)| shown)
            .map(|(w, _)| crate::hoverpanel::layer::panel_rect(w, self.regions, window))
            .collect()
    }

    /// The message under the name in `window`: its rectangle and text.
    #[must_use]
    pub fn named_block(&self, window: Size) -> Option<(Rectangle, &'static str)> {
        let text = self.named?.failure.text();
        let drawers = self.drawer_rects(window);
        let rect = under_name(self.regions, window, size_of(text), &drawers)?;
        Some((rect, text))
    }

    /// The greyed rows' reasons in `window` ([`reasons`] over the open preset list; none while
    /// it is closed). A drawer shown changes nothing (L-3).
    #[must_use]
    pub fn reasons(&self, window: Size) -> Vec<Reason> {
        let laid = self
            .list
            .map(|(open, listed)| reasons(open, listed, self.regions, window));
        laid.unwrap_or_default()
    }

    /// The greyed rows' reasons in `window`, laid out once per opening and window (`state`).
    fn reasons_in<'s>(&self, state: &'s State, window: Size) -> std::cell::Ref<'s, Vec<Reason>> {
        let key = self.list.map(|(open, _)| (open.serial, window));
        {
            let mut held = state.reasons.borrow_mut();
            if held.0 != key {
                *held = (key, self.reasons(window));
            }
        }
        std::cell::Ref::map(state.reasons.borrow(), |(_, r)| r)
    }
}

/// The greyed rows' reasons and the opening and window they were laid out for.
type LaidReasons = (Option<(u64, Size)>, Vec<Reason>);

/// [`Layer`]'s widget state: the greyed rows' reasons and the opening and window they were laid
/// out for, and the reason last drawn (a pointer move onto another row redraws).
#[derive(Debug, Default)]
pub struct State {
    reasons: RefCell<LaidReasons>,
    pointed: Option<usize>,
}

impl canvas::Program<Message> for Layer<'_> {
    type State = State;

    /// Takes nothing (L-4): a press or a key the window takes publishes `DismissFailure` while a
    /// message outside the save field shows, and goes on to what lies under it; a pointer move
    /// onto or off a greyed row asks for a redraw. Never captures.
    fn update(
        &self,
        state: &mut State,
        event: &CanvasEvent,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let goes = self.named.is_some_and(|n| n.goes_on_input);
        match event {
            CanvasEvent::Mouse(mouse::Event::ButtonPressed(_))
            | CanvasEvent::Keyboard(keyboard::Event::KeyPressed { .. })
                if goes =>
            {
                Some(Action::publish(Message::DismissFailure))
            }
            CanvasEvent::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                let at = cursor.position_in(bounds);
                let reasons = self.reasons_in(state, bounds.size());
                let pointed =
                    at.and_then(|p| reasons.iter().position(|r| context::covers(r.row, p)));
                drop(reasons);
                (pointed != state.pointed).then(|| {
                    state.pointed = pointed;
                    Action::request_redraw()
                })
            }
            _ => None,
        }
    }

    /// No pointer look: the layers beneath keep theirs (L-4: no pointed-at look).
    fn mouse_interaction(
        &self,
        _state: &State,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        mouse::Interaction::None
    }

    /// The message under the name, and the reason of the greyed row under the pointer.
    fn draw(
        &self,
        state: &State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let window = bounds.size();
        let named = self.named_block(window);
        let reasons = self.reasons_in(state, window);
        let reason = cursor
            .position_in(bounds)
            .and_then(|p| reason_at(&reasons, p))
            .map(|r| (r.block, r.failure.text()));
        if named.is_none() && reason.is_none() {
            return Vec::new();
        }
        let mut frame = Frame::new(renderer, window);
        for (rect, text) in named.into_iter().chain(reason) {
            draw_block(&mut frame, rect, text);
        }
        vec![frame.into_geometry()]
    }
}

/// One message block at `rect` saying `text` (L-1): the fill, the edge inside the outline, the
/// badge and its bar at their fractional rows (anti-aliased, not snapped), the text on its
/// baseline from x 31.
pub fn draw_block(frame: &mut Frame, rect: Rectangle, text: &str) {
    let p = theme::palette();
    let block = Path::rounded_rectangle(rect.position(), rect.size(), theme::HINT_RADIUS.into());
    frame.fill(&block, p.menu_bg);
    let (w, half) = (theme::MENU_EDGE_W, theme::MENU_EDGE_W / 2.0);
    let edge = Path::rounded_rectangle(
        Point::new(rect.x + half, rect.y + half),
        Size::new(rect.width - w, rect.height - w),
        (theme::HINT_RADIUS - half).into(),
    );
    frame.stroke(&edge, Stroke::default().with_color(p.fail()).with_width(w));
    let at = |r: Rectangle| Point::new(rect.x + r.x, rect.y + r.y);
    let badge = Path::rounded_rectangle(at(BADGE), BADGE.size(), theme::HINT_BADGE_RADIUS.into());
    frame.fill(&badge, p.fail());
    let mark = Path::rounded_rectangle(at(MARK), MARK.size(), CARET_R.into());
    frame.fill(&mark, p.fail_on());
    frame.fill_text(text_of(rect, text));
}

/// The block's text: `--fs-bar` / `--fw-bar` in `--c-ink`, from x 31, one line, its baseline at
/// 16.45 (L-1): the cap box asked from block y + 16.45 − the caps, as the bar asks its caps from a
/// cap top, and handed to the renderer through [`drawn_text_top`] so the **drawn** baseline is the
/// pixel boundary nearest the asked one (the renderer sets a line box's glyphs on whole rows; a
/// cap box centred in a cap-tall line draws its ink 1.5 px high).
#[must_use]
pub fn text_of(rect: Rectangle, text: &str) -> Text {
    let ink = theme::palette().ink;
    let style = TextStyle {
        rows: TEXT_ROWS,
        size: TEXT_PX,
        font: TEXT_FACE,
        colour: ink,
        align_x: Alignment::Left,
    };
    let cap_top = rect.y + theme::HINT_BASELINE - TEXT_ROWS;
    let top = drawn_text_top(style, text, cap_top);
    Text {
        content: text.to_owned(),
        position: Point::new(rect.x + theme::HINT_TEXT_IN, top + TEXT_ROWS / 2.0),
        color: ink,
        size: Pixels(TEXT_PX),
        line_height: LineHeight::Absolute(Pixels(TEXT_ROWS)),
        font: TEXT_FACE,
        align_x: Alignment::Left,
        align_y: Vertical::Center,
        ..Text::default()
    }
}

/// The layer filling the window.
#[must_use]
pub fn view(layer: Layer<'_>) -> Element<'_, Message> {
    Canvas::new(layer)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

#[cfg(test)]
mod rename_text_tests {
    //! The rename's texts (the preset-edit design's E-11; review N9: tested here,
    //! not in `words_tests.rs`).

    use super::{Failure, size_of, under_name};
    use crate::hoverpanel::Which;
    use crate::preset::PresetError;
    use crate::preset::store::{NameRule as R, RenameError};
    use crate::regions::Regions;
    use crate::theme;
    use iced::Size;

    /// Each case maps to its text letter for letter (the slice's table: the marker, rename and the
    /// delete's failure texts); the store's errors and a typed name map to their case; each text is
    /// ≤ 68 characters, ends with one full stop, holds no "!", "…", "you" or "please"; every
    /// block is ≤ 371 wide and fits L-2's place at 920 × 384 with and without the analyzer
    /// drawer.
    #[test]
    fn rename_texts_are_the_slices_letter_for_letter() {
        theme::load_fonts();
        let table: [(Failure, &str); 14] = [
            (
                Failure::RenameRefused(R::Empty),
                "Not renamed. The name is empty.",
            ),
            (
                Failure::RenameRefused(R::TooManyChars),
                "Not renamed. A name has 64 characters at most.",
            ),
            (
                Failure::RenameRefused(R::TooManyBytes),
                "Not renamed. The name is too long for a file.",
            ),
            (
                Failure::RenameRefused(R::ReservedChar),
                "Not renamed. No / \\ : * ? \" < > | in a name.",
            ),
            (
                Failure::RenameRefused(R::ControlChar),
                "Not renamed. No control characters in a name.",
            ),
            (
                Failure::RenameRefused(R::LeadingDot),
                "Not renamed. A name cannot start with a full stop.",
            ),
            (
                Failure::RenameRefused(R::TrailingDot),
                "Not renamed. A name cannot end with a full stop.",
            ),
            (
                Failure::RenameRefused(R::Flat),
                "Not renamed. Flat is the built-in preset\u{2019}s name.",
            ),
            (
                Failure::RenameRefused(R::DeviceName),
                "Not renamed. Windows keeps this name for itself.",
            ),
            (
                Failure::RenameClash,
                "Not renamed. Another preset has this name.",
            ),
            (
                Failure::RenameGone,
                "Not renamed. The preset\u{2019}s file is gone.",
            ),
            (
                Failure::RenameFailed,
                "Not renamed. The preset\u{2019}s file cannot be renamed.",
            ),
            (
                Failure::DefaultFailed,
                "Not set as default. The preset folder cannot be written to.",
            ),
            (
                Failure::DeleteFailed,
                "Not deleted. The preset\u{2019}s file cannot be deleted.",
            ),
        ];
        assert_eq!(Failure::rename_refused("  "), table[0].0);
        assert_eq!(Failure::rename_refused("a/b"), table[3].0);
        assert_eq!(Failure::rename_refused(".x"), table[5].0);
        assert_eq!(Failure::rename_refused("FLAT"), table[7].0);
        assert_eq!(Failure::rename_refused("Drum bus"), table[11].0);
        let rename = |e: RenameError| Failure::rename_error(&e);
        assert_eq!(rename(RenameError::Refused(R::DeviceName)), table[8].0);
        assert_eq!(rename(RenameError::Clash), table[9].0);
        assert_eq!(rename(RenameError::Gone), table[10].0);
        let failed = RenameError::Failed(PresetError::BuiltIn);
        assert_eq!(rename(failed), table[11].0);

        let small = Size::new(920.0, 384.0);
        let regions = &Regions::PRODUCT;
        let drawer = crate::hoverpanel::layer::panel_rect(Which::Analyzer, regions, small);
        for (failure, want) in table {
            let text = failure.text();
            assert_eq!(text, want, "{failure:?}");
            let chars = text.chars().count();
            assert!(chars <= 68, "{text:?}: {chars} characters");
            assert!(text.ends_with('.') && !text.ends_with(".."), "{text:?}");
            let lower = text.to_lowercase();
            for banned in ["!", "\u{2026}", "please"] {
                assert!(!lower.contains(banned), "{text:?}: {banned:?}");
            }
            let words: Vec<&str> = lower
                .split(|c: char| !c.is_alphanumeric() && c != '\u{2019}')
                .collect();
            assert!(!words.contains(&"you"), "{text:?}");
            let size = size_of(text);
            assert!(size.width <= 371.0, "{text:?}: block {}", size.width);
            for drawers in [&[][..], &[drawer][..]] {
                let b = under_name(regions, small, size, drawers).expect("the name");
                assert!(b.x >= 4.0 && b.x + b.width <= small.width - 4.0, "{text:?}");
                assert!(
                    drawers.iter().all(|d| b.x + b.width <= d.x - 4.0),
                    "{text:?}"
                );
            }
        }
    }
}
