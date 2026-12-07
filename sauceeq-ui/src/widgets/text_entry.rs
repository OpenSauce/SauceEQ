//! Inline typed entry:
//! an iced `text_input` that opens focused with its whole text selected and
//! reports Enter / Escape / Tab / click-away as [`EntryEvent`]s.
//!
//! The owner keeps an [`EntrySession`](super::entry_logic::EntrySession):
//! it opens the entry with the formatted value
//! ([`entry_logic::format_field`](super::entry_logic::format_field)), feeds
//! `on_input` into the session, and resolves each [`EntryEvent`] through
//! `EntrySession::handle`, which parses with `sauceeq_dsp::units::parse`.
//! **The widget never parses.**
//!
//! Key handling is [`entry_logic::on_key`](super::entry_logic::on_key)
//! (pure, unit-tested); this widget only maps iced keys to
//! [`EntryKey`] and swallows the keys it reports so the inner `text_input`
//! does not also act on them (its own Escape would unfocus silently).
//!
//! Click-away: a left press outside the field unfocuses the inner
//! `text_input`; the wrapper then reports
//! [`entry_logic::on_focus_lost`](super::entry_logic::on_focus_lost)
//! (applied while `CLICK_AWAY_COMMITS`, INFERRED; the owner always
//! closes the field). The widget does not consume that press. An owner that
//! must swallow every press outside the field (VERIFIED on the box's
//! field: a click on the empty plot is consumed) keeps it from the widget and
//! calls [`TextEntry::click_away`] for any button instead (`crate::entry::layer`).
//! The plug-in window losing focus is not a click-away here: the field stays
//! open and is drawn as it was.
//!
//! Chords: with the field focused, a key press that carries a character with
//! Ctrl, the platform's command modifier (Cmd on macOS), Alt or Super held is dropped (captured, nothing typed) unless
//! `text_input` acts on it itself
//! ([`entry_logic::drops_chord`](super::entry_logic::drops_chord)): baseview
//! gives such a press its character as text, so Ctrl+Z would type "z". On
//! macOS, Option without Ctrl / Cmd is no chord: it types its character ("@" is
//! Option+L on a German layout), except a lone ASCII letter (baseview's
//! fallback for an Option dead key). The platform is read once, in
//! [`TextEntry::new`].
//!
//! One event per view: after the widget has published an [`EntryEvent`] it
//! drops the rest of the event batch (keys captured, mouse events passed on)
//! until the owner has handled the event and rebuilt the view. Keys typed in
//! the same batch after a Tab are therefore lost rather than applied to the
//! field the Tab left (rev 2 blocker 1). Focus and the select-all are
//! (re)applied whenever the field or the owner's open generation changes.
//!
//! **The look:** the
//! wrapper draws the whole field and `text_input` draws nothing — its caret
//! blinks and is 1 px wide in the text's colour, which the design does
//! not draw. A field is one rounded block in its host's well colour, no edge,
//! its text in the host's value ink, anchored by its kind ([`FieldKind`],
//! [`FieldLook`]); the selection is a rounded block under the selected text,
//! whose ink does not change; the caret is a steady 2 px bar, drawn at
//! fractional places, only while nothing is selected. Everything is clipped to
//! the field's rectangle. `text_input` keeps the editing, the keys and the
//! hit-testing: its text area is the field less the kind's pad
//! ([`FieldLook::padding`]). A text that fits keeps its anchor whatever the
//! cursor; one that overflows moves just enough to show the cursor's moving end
//! ([`place`]). `text_input` is laid out so that its own
//! alignment and scroll rule gives that same place ([`hit_node`],
//! [`SCROLL_SLACK`]), so a press or drag lands on the glyph drawn
//! under it, in the caret state and the selection state alike. The caret is always drawn whole: at index 0 of an over-long text
//! its bar is kept inside the field, the text does not move.

use std::cell::RefCell;
use std::rc::Rc;

use iced::advanced::layout::{self, Layout};
use iced::advanced::text::{self as adv_text, Paragraph as _, paragraph};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, Widget, mouse, renderer};
use iced::alignment;
use iced::keyboard::{self, key};
use iced::widget::text::{LineHeight, Shaping, Wrapping};
use iced::widget::text_input::{self, TextInput, Value, cursor};
use iced::{
    Background, Border, Color, Element, Event, Font, Length, Padding, Pixels, Point, Rectangle,
    Renderer, Size, Theme, Vector,
};

use super::drag_value::VALUE_LINE_HEIGHT;
use super::entry_logic::{self, Chord, EntryEvent, EntryKey};
use crate::graph::draw::scales::CAP_HEIGHT_EM;
use crate::theme::{self, TEXT_SELECT};

/// Default width of [`TextEntry`] (the owner's layout passes its own slot width with
/// [`TextEntry::width`]: the band controls' field is `entry::size`'s).
// (Entry width) — measured on `typed-entry-freq-open.png` and
// `typed-entry-mid-edit.png`: field x 626–679 in both, whatever the text.
pub const ENTRY_WIDTH_REFERENCE: f32 = 54.0;

/// Horizontal text alignment inside a value field (every kind but the save field).
// (Entry look) — `typed-entry-mid-edit.png`: "555" sits at
// the right end of the field.
pub const ENTRY_ALIGN: alignment::Horizontal = alignment::Horizontal::Right;

/// The selection under selected text (`--c-text-select`): [`TEXT_SELECT`],
/// drawn through the palette's `entry_selection`.
pub const ENTRY_SELECTION: Color = TEXT_SELECT;

/// A field's corner radius, px (`--r-field` 7): the knob, slope, output and save
/// fields.
pub const FIELD_R: f32 = 7.0;
/// The hover box's field's corner radius, px (`--r-box-btn` 5).
pub const BOX_FIELD_R: f32 = 5.0;
/// From a right-anchored field's right edge to its text's end, px (`--sz-field-pad` 6):
/// the knob, slope and output fields.
pub const FIELD_PAD: f32 = 6.0;
/// The same in the hover box's field, px (`--sz-box-field-pad` 4).
pub const BOX_FIELD_PAD: f32 = 4.0;
/// From the save field's left edge to its text's start, px (`--sz-name-field-pad` 8);
/// also how far inside its right edge the caret's right edge stays.
pub const NAME_FIELD_PAD: f32 = 8.0;
/// The hover box's field's height, px (`--sz-box-field-h` 17).
pub const BOX_FIELD_H: f32 = 17.0;
/// The caret's width, px (`--sw-caret` 2).
pub const CARET_W: f32 = 2.0;
/// The caret's corner radius, px (`--r-caret` 1).
pub const CARET_R: f32 = 1.0;
/// The caret's height, px (`--sz-caret-h` 14): every field but the box's.
pub const CARET_H: f32 = 14.0;
/// The caret's height in the hover box's field, px (`--sz-box-caret-h` 12).
pub const BOX_CARET_H: f32 = 12.0;
/// From the end of the text to the caret's left edge, px (`--sz-caret-gap` 1.5).
pub const CARET_GAP: f32 = 1.5;
/// The selection's corner radius, px (`--r-select` 2).
pub const SELECT_R: f32 = 2.0;
/// `text_input`'s scroll slack, px: it scrolls its text so the cursor's moving end stays this
/// far inside the text area's end (iced_widget 0.14.2 `text_input.rs:1632`,
/// `measure_cursor_and_scroll_offset`: `offset = max(0, x(moving) + 5 − width)`), and its press
/// and drag hit-tests add that offset (`find_cursor_position`, `:1639-1650`). [`hit_node`] and
/// the save field's padding make room for it so what is hit-tested is what is drawn.
pub const SCROLL_SLACK: f32 = 5.0;
const _: () = assert!(SCROLL_SLACK == 5.0);

const _: () = assert!(FIELD_R == 7.0 && BOX_FIELD_R == 5.0 && SELECT_R == 2.0);
const _: () = assert!(FIELD_PAD == 6.0 && BOX_FIELD_PAD == 4.0 && NAME_FIELD_PAD == 8.0);
const _: () = assert!(CARET_W == 2.0 && CARET_R == 1.0 && CARET_GAP == 1.5);
const _: () = assert!(CARET_H == 14.0 && BOX_CARET_H == 12.0 && BOX_FIELD_H == 17.0);

/// The five kinds of typed field. Their places and sizes are their owners'
/// (`entry::rect`: the knob and slope fields; the box's, the output
/// field's, the save field's).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FieldKind {
    /// The band controls' Freq, Gain and Q fields (68 × 21).
    #[default]
    Knob,
    /// The band controls' slope field (80 × 24).
    Slope,
    /// A hover box value's field (68 × 17).
    Box,
    /// The output panel's gain field (68 × 21).
    Output,
    /// The bar's preset save field (n × 19).
    Save,
}

/// Which end of a field its text keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    /// The text's end at the field's right edge less the pad (the value fields).
    End,
    /// The text's start at the field's left edge plus the pad (the save field).
    Start,
}

/// Whose value ink a field takes; both the same colour today
/// (`--bc-text` = `--c-ink`), read through the host's own role. The well is `--bc-well` =
/// `--c-well` for every host (the palette's `well`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Host {
    /// The band controls and the hover box: `--bc-text` (`panel_text`).
    Band,
    /// The output panel and the bar: `--c-ink` (`ink`).
    Chrome,
}

/// Everything a kind draws besides its rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldLook {
    /// The block's corner radius, px.
    pub radius: f32,
    /// From the anchored edge to the text, px.
    pub pad: f32,
    /// The anchored end.
    pub anchor: Anchor,
    /// The text's size, px.
    pub text_px: f32,
    /// The text's face.
    pub font: Font,
    /// The caret's height, px.
    pub caret_h: f32,
    /// Whose ink.
    pub host: Host,
}

impl FieldKind {
    /// This kind's look (the field table, the caret heights).
    #[must_use]
    pub const fn look(self) -> FieldLook {
        let value = FieldLook {
            radius: FIELD_R,
            pad: FIELD_PAD,
            anchor: Anchor::End,
            text_px: crate::panel::constants::VALUE_TEXT_PX,
            font: crate::panel::constants::VALUE_TEXT_FACE,
            caret_h: CARET_H,
            host: Host::Band,
        };
        match self {
            Self::Knob | Self::Slope => value,
            Self::Box => FieldLook {
                radius: BOX_FIELD_R,
                pad: BOX_FIELD_PAD,
                text_px: theme::PARAM_DISPLAY_TEXT_PX,
                font: theme::PARAM_DISPLAY_FONT,
                caret_h: BOX_CARET_H,
                ..value
            },
            Self::Output => FieldLook {
                host: Host::Chrome,
                ..value
            },
            Self::Save => FieldLook {
                pad: NAME_FIELD_PAD,
                anchor: Anchor::Start,
                text_px: crate::bar::draw::TEXT_PX,
                font: crate::bar::draw::TEXT_FACE,
                host: Host::Chrome,
                ..value
            },
        }
    }
}

impl FieldLook {
    /// The block's fill: the host's well (the palette's `well`).
    #[must_use]
    pub fn well(&self) -> Color {
        theme::palette().well
    }

    /// The text's ink: the host's value ink, never dimmed.
    #[must_use]
    pub fn ink(&self) -> Color {
        match self.host {
            Host::Band => theme::palette().panel_text,
            Host::Chrome => theme::palette().ink,
        }
    }

    /// The inner `text_input`'s padding in a field `height` px high: its one text line centred
    /// in the height, and its text area ending [`Self::pad`] inside the anchored edge. The save
    /// field's starts [`Self::pad`] inside its left edge and ends [`Self::pad`] less
    /// ([`SCROLL_SLACK`] − [`CARET_GAP`] − [`CARET_W`]) inside its right edge, so `text_input`'s
    /// scroll keeps the end caret's right edge [`Self::pad`] inside the field and
    /// what it hit-tests is what is drawn.
    #[must_use]
    pub fn padding(&self, height: f32) -> Padding {
        let v = ((height - VALUE_LINE_HEIGHT) / 2.0).max(0.0);
        let p = Padding::ZERO.top(v).bottom(v);
        match self.anchor {
            Anchor::End => p.right(self.pad),
            Anchor::Start => p
                .left(self.pad)
                .right(self.pad - (SCROLL_SLACK - CARET_GAP - CARET_W)),
        }
    }

    /// The inner `text_input`'s alignment: left in every kind; a right-anchored field's text
    /// node starts where its text is drawn ([`hit_node`]; the drawn anchor is [`ENTRY_ALIGN`]).
    #[must_use]
    pub const fn align(&self) -> alignment::Horizontal {
        alignment::Horizontal::Left
    }

    /// The line box the text is drawn in, px: its cap height, so a line box centred on the
    /// field's middle row centres the digits and capitals there (the band controls'
    /// well text's rule).
    #[must_use]
    pub fn line_px(&self) -> f32 {
        self.text_px * CAP_HEIGHT_EM
    }
}

/// What a field shows besides its text: the caret at a grapheme index, or a selection of
/// graphemes `left.. right` — never both (the caret only while nothing is selected).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// Neither (the field is not focused).
    None,
    /// The caret before grapheme `.0` (the text's length: at the end).
    Caret(usize),
    /// Graphemes `.0 .. .1` selected.
    Selection(usize, usize),
}

/// The field as drawn (text and mark), handed to [`Operation::custom`] by
/// [`TextEntry`]'s `operate`, so a test reads the selection the field shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// The field's text.
    pub text: String,
    /// Its caret or selection.
    pub mark: Mark,
}

/// A mark's place in the text, px from the text's start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MarkAt {
    /// None drawn.
    None,
    /// The caret at advance `x`, `at_end` when it follows the last glyph.
    Caret {
        /// Its advance.
        x: f32,
        /// After the last glyph.
        at_end: bool,
    },
    /// The selection from advance `left` to advance `right`.
    Selection {
        /// The first selected glyph's advance start.
        left: f32,
        /// The last selected glyph's advance end.
        right: f32,
    },
}

/// Where a field's parts are drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    /// The text's left end, px.
    pub text_x: f32,
    /// The caret's bar.
    pub caret: Option<Rectangle>,
    /// The selection's block.
    pub selection: Option<Rectangle>,
}

/// The inner `text_input`'s text node for a field whose text area is `room` (the field less
/// [`FieldLook::padding`]) and whose text is `text_w` px wide. `text_input` is
/// left-aligned ([`FieldLook::align`]) and starts its text at the node's left edge, less its
/// scroll offset `max(0, moving + SCROLL_SLACK − node width)` (iced_widget 0.14.2
/// `text_input.rs:1632`), and hit-tests by the same rule. A right-anchored field's node starts
/// where [`place`] draws a text that fits (`room.width − text_w` in, none when it overflows) and
/// ends [`SCROLL_SLACK`] past the room, so that offset is `max(0, moving − room width)`: none
/// for a text that fits, exactly [`place`]'s for one that overflows. The save field's room
/// already leaves the slack ([`FieldLook::padding`]): its node is the room.
#[must_use]
pub fn hit_node(look: &FieldLook, room: Rectangle, text_w: f32) -> Rectangle {
    match look.anchor {
        Anchor::End => {
            let start = (room.width - text_w).max(0.0);
            Rectangle::new(
                Point::new(room.x + start, room.y),
                Size::new(room.width - start + SCROLL_SLACK, room.height),
            )
        }
        Anchor::Start => room,
    }
}

/// Places a field's text, caret and selection in `bounds`, the field's
/// rectangle, with `room` its text area (the field less [`FieldLook::padding`]): the text
/// `text_w` px wide keeps its anchor unless it overflows the room, when it moves just enough to
/// show `moving`, the advance of the cursor's moving end (right-anchored: `max(0, moving − room
/// width)`; the save field, whose room ends [`SCROLL_SLACK`] − [`CARET_GAP`] − [`CARET_W`] short
/// of its pad: `max(0, moving + SCROLL_SLACK − room width)`, the caret's right edge
/// [`NAME_FIELD_PAD`] inside the field). [`hit_node`] makes `text_input` agree. The
/// caret: at the end its left edge [`CARET_GAP`]
/// right of the last advance, inside the text centred on the boundary, never left of the field's
/// left edge (drawn whole: index 0 of an over-long text; the text does not move); in an empty
/// start-anchored field (the save field) its left edge at the text's start, where the field's
/// caret rule puts it ("in an empty field it stands where the … start would be"; a right-anchored field keeps
/// the end rule, the caret in its right pad); the
/// selection one em high, both centred on the field's middle row; the selection kept inside the
/// rounded block at its top and bottom rows. Fractional, never snapped.
#[must_use]
pub fn place(
    look: &FieldLook,
    bounds: Rectangle,
    room: Rectangle,
    text_w: f32,
    moving: f32,
    mark: MarkAt,
) -> Placed {
    let text_x = match look.anchor {
        Anchor::End if text_w <= room.width => room.x + room.width - text_w,
        Anchor::End => room.x - (moving - room.width).max(0.0),
        Anchor::Start => room.x - (moving + SCROLL_SLACK - room.width).max(0.0),
    };
    let mid = bounds.y + bounds.height / 2.0;
    let caret = match mark {
        MarkAt::Caret { x, at_end } => {
            let empty_start = matches!(look.anchor, Anchor::Start) && text_w <= 0.0;
            let left = text_x
                + x
                + match (empty_start, at_end) {
                    (true, _) => 0.0,
                    (false, true) => CARET_GAP,
                    (false, false) => -CARET_W / 2.0,
                };
            // Drawn whole: the field's left edge is the room's in every right-anchored
            // field; the save field's caret, 8 px in, never reaches it.
            let left = left.max(bounds.x);
            Some(Rectangle::new(
                Point::new(left, mid - look.caret_h / 2.0),
                Size::new(CARET_W, look.caret_h),
            ))
        }
        _ => None,
    };
    let selection = match mark {
        MarkAt::Selection { left, right } => {
            let top = mid - look.text_px / 2.0;
            let r = corner_radius(look, bounds);
            let dy = (r - (top - bounds.y)).max(0.0);
            let inset = r - (r * r - dy * dy).max(0.0).sqrt();
            let x0 = (text_x + left).max(bounds.x + inset);
            let x1 = (text_x + right).min(bounds.x + bounds.width - inset);
            (x1 > x0).then(|| Rectangle::new(Point::new(x0, top), Size::new(x1 - x0, look.text_px)))
        }
        _ => None,
    };
    Placed {
        text_x,
        caret,
        selection,
    }
}

/// The block's radius in `bounds`: the kind's, at most half its height and width (a field lower
/// than twice the radius, the reference layout's 13 px one, is a pill).
fn corner_radius(look: &FieldLook, bounds: Rectangle) -> f32 {
    look.radius.min(bounds.height / 2.0).min(bounds.width / 2.0)
}

/// Style of the inner `text_input`, which draws nothing of its own (see the module docs): the
/// roles the wrapper draws, for completeness.
#[must_use]
pub fn style(_theme: &Theme, _status: text_input::Status) -> text_input::Style {
    let look = FieldKind::Knob.look();
    text_input::Style {
        background: Background::Color(look.well()),
        border: Border::default(),
        icon: look.ink(),
        placeholder: look.ink(),
        value: look.ink(),
        selection: theme::palette().entry_selection,
    }
}

/// Maps an iced key to the keys the entry reports.
#[must_use]
pub fn entry_key(key: &keyboard::Key) -> EntryKey {
    match key.as_ref() {
        keyboard::Key::Named(key::Named::Enter) => EntryKey::Enter,
        keyboard::Key::Named(key::Named::Escape) => EntryKey::Escape,
        keyboard::Key::Named(key::Named::Tab) => EntryKey::Tab,
        _ => EntryKey::Other,
    }
}

/// `event` with its key and modified key lowered when it is a press of a command chord's
/// upper-case letter ([`entry_logic::lowered_command_letter`]); `None` for every other event.
fn lowered_command_chord(event: &Event) -> Option<Event> {
    let Event::Keyboard(keyboard::Event::KeyPressed {
        key: keyboard::Key::Character(c),
        physical_key,
        location,
        modifiers,
        text,
        repeat,
        ..
    }) = event
    else {
        return None;
    };
    let lower = entry_logic::lowered_command_letter(c.as_str(), modifiers.command())?;
    let key = keyboard::Key::Character(lower.to_string().into());
    Some(Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: *physical_key,
        location: *location,
        modifiers: *modifiers,
        text: text.clone(),
        repeat: *repeat,
    }))
}

type Paragraph = <Renderer as adv_text::Renderer>::Paragraph;

/// Wrapper state.
struct State<K> {
    /// Field and open generation the inner `text_input` was last opened for:
    /// any change (Tab to another field, a reopen on the same field) focuses
    /// it and selects all its text again.
    opened: Option<(K, u64)>,
    /// The text in the kind's face and size, as `text_input` lays it out across (its advances
    /// are the ones it hit-tests), on a line box of the kind's cap height, for the drawing.
    paragraph: paragraph::Plain<Paragraph>,
    /// The text area, relative to the field: the inner `text_input`'s text node as it laid it
    /// out, before [`hit_node`] re-places it (the drawing's `room`).
    room: Rectangle,
}

impl<K> Default for State<K> {
    fn default() -> Self {
        Self {
            opened: None,
            paragraph: paragraph::Plain::default(),
            room: Rectangle::default(),
        }
    }
}

type OnEvent<'a, K, Message> = Box<dyn Fn(EntryEvent<K>) -> Message + 'a>;

/// The open typed-entry field (see the module docs), for the owner's field
/// key `K` (e.g. [`FieldId`](super::entry_logic::FieldId)).
pub struct TextEntry<'a, K, Message> {
    input: TextInput<'a, Message>,
    field: K,
    /// The owner's open generation ([`EntrySession::generation`]).
    ///
    /// [`EntrySession::generation`]: super::entry_logic::EntrySession::generation
    generation: u64,
    /// An [`EntryEvent`] has been published from this widget instance. Until
    /// the owner has handled it and rebuilt the view (a new instance), every
    /// further event of the batch is dropped: keys typed after a Tab must not
    /// edit, or be reported for, the field the Tab left.
    reported: bool,
    /// The text as the widget knows it: the owner's buffer at `view`, then
    /// every edit `text_input` made since (an Enter in the same event batch
    /// as the typing must commit the typed text, not the stale buffer).
    value: String,
    /// Last text `text_input` reported through `on_input`, taken after each
    /// event it handles.
    edited: Rc<RefCell<Option<String>>>,
    on_event: OnEvent<'a, K, Message>,
    /// The field's kind (its look).
    kind: FieldKind,
    /// The chord rule's platform ([`entry_logic::drops_chord`]'s `macos`):
    /// `cfg!(target_os = "macos")`; a test overrides it to drive the macOS rule
    /// on any OS.
    macos: bool,
    /// Corners whose radius the host sets instead of the kind's (a box field's corner at the
    /// box's rounded outline): each `Some` replaces that corner's radius.
    corners: Corners,
}

/// Per-corner radii a host sets ([`TextEntry::corners`]): top-left, top-right, bottom-right,
/// bottom-left; `None` keeps the kind's radius there.
pub type Corners = [Option<f32>; 4];

impl<'a, K: Copy + Eq + 'static, Message: Clone + 'a> TextEntry<'a, K, Message> {
    /// An open entry on `field` (open generation `generation`, from the
    /// owner's [`EntrySession`]) showing `value` (the owner's buffer: the
    /// formatted value on open, then whatever `on_input` delivered).
    /// `on_input` receives every edit; `on_event` the [`EntryEvent`]s.
    ///
    /// [`EntrySession`]: super::entry_logic::EntrySession
    pub fn new(
        field: K,
        generation: u64,
        value: &str,
        on_input: impl Fn(String) -> Message + 'a,
        on_event: impl Fn(EntryEvent<K>) -> Message + 'a,
    ) -> Self {
        let edited = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&edited);
        let input = TextInput::new("", value)
            .on_input(move |text: String| {
                *sink.borrow_mut() = Some(text.clone());
                on_input(text)
            })
            .line_height(LineHeight::Absolute(Pixels(VALUE_LINE_HEIGHT)))
            .width(ENTRY_WIDTH_REFERENCE)
            .style(style);
        Self {
            input,
            field,
            generation,
            reported: false,
            value: value.to_owned(),
            edited,
            on_event: Box::new(on_event),
            kind: FieldKind::Knob,
            macos: cfg!(target_os = "macos"),
            corners: [None; 4],
        }
        .kind(FieldKind::Knob)
        .padding(FieldKind::Knob.look().padding(VALUE_LINE_HEIGHT))
    }

    /// The field's kind (default [`FieldKind::Knob`]): its face, size and alignment. The owner
    /// gives the padding for its box ([`FieldLook::padding`]).
    #[must_use]
    pub fn kind(mut self, kind: FieldKind) -> Self {
        let look = kind.look();
        self.kind = kind;
        self.input = self
            .input
            .size(look.text_px)
            .font(look.font)
            .align_x(look.align());
        self
    }

    /// Corner radii the host sets instead of the kind's ([`Corners`]; default none).
    #[must_use]
    pub fn corners(mut self, corners: Corners) -> Self {
        self.corners = corners;
        self
    }

    /// The chord rule's platform, overridden (tests only: the macOS rule on any OS).
    #[cfg(test)]
    #[must_use]
    fn macos(mut self, macos: bool) -> Self {
        self.macos = macos;
        self
    }

    /// Field width (default [`ENTRY_WIDTH_REFERENCE`]).
    #[must_use]
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.input = self.input.width(width);
        self
    }

    /// Field padding (default the knob kind's on one text line, [`FieldLook::padding`]): a box
    /// taller than the text line centres the line in it (the band controls' 21 px field),
    /// and the kind's pad ends the text area.
    #[must_use]
    pub fn padding(mut self, padding: impl Into<Padding>) -> Self {
        self.input = self.input.padding(padding);
        self
    }

    /// The text as the widget knows it: the owner's buffer, then every edit
    /// made in this event batch.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.value
    }

    /// A press outside the field that the owner captured before it reached
    /// the widget (any button): reports [`EntryEvent::FocusLost`] with the
    /// field's text, as the left press's own focus loss does, unless this
    /// instance has already reported an event in this batch (a Tab before the
    /// press). Returns whether it reported.
    pub fn click_away(&mut self, shell: &mut Shell<'_, Message>) -> bool {
        if self.reported {
            return false;
        }
        let event = entry_logic::on_focus_lost(self.field, &self.value);
        self.report(shell, event);
        true
    }
}

fn inner_state(tree: &mut Tree) -> &mut text_input::State<Paragraph> {
    tree.children[0]
        .state
        .downcast_mut::<text_input::State<Paragraph>>()
}

impl<'a, K: Copy + Eq + 'static, Message: Clone + 'a> TextEntry<'a, K, Message> {
    /// Publishes `event` and stops this instance from handling more events
    /// (see `reported`).
    fn report(&mut self, shell: &mut Shell<'_, Message>, event: EntryEvent<K>) {
        shell.publish((self.on_event)(event));
        self.reported = true;
    }

    /// What the field shows (see [`Mark`]), the cursor's moving end (an overflowing text moves
    /// to keep it in view) and the text's length in graphemes: the inner `text_input`'s cursor
    /// while it is focused, whatever the window's focus (a click outside the plug-in
    /// leaves the field as it was).
    fn mark(&self, tree: &Tree) -> (Mark, usize, usize) {
        let inner = tree.children[0]
            .state
            .downcast_ref::<text_input::State<Paragraph>>();
        let value = Value::new(&self.value);
        if !inner.is_focused() {
            return (Mark::None, 0, value.len());
        }
        match inner.cursor().state(&value) {
            cursor::State::Index(i) => (Mark::Caret(i), i, value.len()),
            cursor::State::Selection { start, end } => {
                let (l, r) = (start.min(end), start.max(end));
                (Mark::Selection(l, r), end, value.len())
            }
        }
    }

    /// Draws the field (see the module docs): the well, the selection, the text and the caret,
    /// clipped to the field's rectangle.
    fn draw_field(&self, tree: &Tree, renderer: &mut Renderer, layout: Layout<'_>) {
        let state = tree.state.downcast_ref::<State<K>>();
        let paragraph = state.paragraph.raw();
        let look = self.kind.look();
        let bounds = layout.bounds();
        let room = state.room + Vector::new(bounds.x, bounds.y);
        let x_of = |i: usize| paragraph.grapheme_position(0, i).map_or(0.0, |p| p.x);
        let (mark, moving, len) = self.mark(tree);
        let at = match mark {
            Mark::None => MarkAt::None,
            Mark::Caret(i) => MarkAt::Caret {
                x: x_of(i),
                at_end: i >= len,
            },
            Mark::Selection(l, r) => MarkAt::Selection {
                left: x_of(l),
                right: x_of(r),
            },
        };
        let placed = place(&look, bounds, room, paragraph.min_width(), x_of(moving), at);
        let palette = theme::palette();
        let quad = |bounds: Rectangle, radius: f32| renderer::Quad {
            bounds,
            border: Border {
                radius: radius.into(),
                ..Border::default()
            },
            snap: false,
            ..renderer::Quad::default()
        };
        renderer.with_layer(bounds, |renderer| {
            let r = corner_radius(&look, bounds);
            let [tl, tr, br, bl] = self.corners.map(|c| c.unwrap_or(r));
            let block = renderer::Quad {
                border: Border {
                    radius: iced::border::Radius {
                        top_left: tl,
                        top_right: tr,
                        bottom_right: br,
                        bottom_left: bl,
                    },
                    ..Border::default()
                },
                ..quad(bounds, r)
            };
            renderer.fill_quad(block, Background::Color(look.well()));
            if let Some(s) = placed.selection {
                let select = Background::Color(palette.entry_selection);
                renderer.fill_quad(quad(s, SELECT_R), select);
            }
            let line = bounds.y + bounds.height / 2.0 - look.line_px() / 2.0;
            let origin = Point::new(placed.text_x, line);
            adv_text::Renderer::fill_paragraph(renderer, paragraph, origin, look.ink(), bounds);
            if let Some(c) = placed.caret {
                let caret = Background::Color(palette.entry_caret);
                renderer.fill_quad(quad(c, CARET_R), caret);
            }
        });
    }
}

impl<'a, K: Copy + Eq + 'static, Message: Clone + 'a> Widget<Message, Theme, Renderer>
    for TextEntry<'a, K, Message>
{
    fn size(&self) -> Size<Length> {
        Widget::<Message, Theme, Renderer>::size(&self.input)
    }

    fn size_hint(&self) -> Size<Length> {
        Widget::<Message, Theme, Renderer>::size_hint(&self.input)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State<K>>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::<K>::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(
            &self.input as &dyn Widget<Message, Theme, Renderer>,
        )]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.input as &dyn Widget<Message, Theme, Renderer>]);
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let node = Widget::<Message, Theme, Renderer>::layout(
            &mut self.input,
            &mut tree.children[0],
            renderer,
            limits,
        );
        // Open, or re-open (another field, or a new open generation):
        // focused, all text selected.
        let state = tree.state.downcast_mut::<State<K>>();
        let opened = Some((self.field, self.generation));
        let reopen = state.opened != opened;
        state.opened = opened;
        // The face, size and shaping `text_input` lays its text out in, so the advances drawn
        // are the ones it hit-tests (the line box is the drawing's own).
        let look = self.kind.look();
        let _ = state.paragraph.update(adv_text::Text {
            content: &self.value,
            bounds: Size::new(f32::INFINITY, look.line_px()),
            size: Pixels(look.text_px),
            line_height: LineHeight::Absolute(Pixels(look.line_px())),
            font: look.font,
            align_x: adv_text::Alignment::Default,
            align_y: alignment::Vertical::Top,
            shaping: Shaping::Advanced,
            wrapping: Wrapping::default(),
        });
        // The text node `text_input` hit-tests in, placed so its scroll rule is the drawing's
        // (`hit_node`); the drawing keeps the text area it laid out.
        let room = node
            .children()
            .first()
            .map_or(Rectangle::default(), layout::Node::bounds);
        state.room = room;
        let hit = hit_node(&look, room, state.paragraph.min_width());
        let node = layout::Node::with_children(
            node.size(),
            vec![layout::Node::new(hit.size()).move_to(hit.position())],
        );
        if reopen {
            let inner = inner_state(tree);
            inner.focus();
            inner.select_all();
        }
        node
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let (mark, ..) = self.mark(tree);
        let mut shown = Shown {
            text: self.value.clone(),
            mark,
        };
        operation.custom(None, layout.bounds(), &mut shown);
        Widget::<Message, Theme, Renderer>::operate(
            &mut self.input,
            &mut tree.children[0],
            layout,
            renderer,
            operation,
        );
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if self.reported {
            // Waiting for the owner (see `reported`): keys are swallowed,
            // mouse events pass to the rest of the window untouched.
            if matches!(event, Event::Keyboard(_)) {
                shell.capture_event();
            }
            return;
        }
        // Issue #30: a command chord's upper-case letter (Shift or Caps Lock) reads lower case
        // from here on, for the chord rule and for `text_input`.
        let lowered = lowered_command_chord(event);
        let event = lowered.as_ref().unwrap_or(event);
        let was_focused = inner_state(tree).is_focused();
        if was_focused
            && let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event
            && let Some(ev) =
                entry_logic::on_key(entry_key(key), modifiers.shift(), self.field, &self.value)
        {
            self.report(shell, ev);
            shell.capture_event();
            return;
        }
        if was_focused
            && let Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                physical_key,
                modifiers,
                text: Some(text),
                ..
            }) = event
            && entry_logic::drops_chord(
                Chord {
                    control: modifiers.control(),
                    command: modifiers.command(),
                    alt: modifiers.alt(),
                    logo: modifiers.logo(),
                },
                key.to_latin(*physical_key),
                text,
                self.macos,
            )
        {
            shell.capture_event();
            return;
        }
        Widget::<Message, Theme, Renderer>::update(
            &mut self.input,
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        if let Some(text) = self.edited.borrow_mut().take() {
            self.value = text;
            // The text node follows the text's width (`hit_node`): laid out again before the
            // next event of this batch, so a press with the key hit-tests the text as typed.
            shell.invalidate_layout();
        }
        if was_focused
            && !inner_state(tree).is_focused()
            && matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_)))
        {
            let ev = entry_logic::on_focus_lost(self.field, &self.value);
            self.report(shell, ev);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        Widget::<Message, Theme, Renderer>::mouse_interaction(
            &self.input,
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        // The wrapper draws the whole field; the inner `text_input` draws nothing (module docs).
        self.draw_field(tree, renderer, layout);
    }
}

impl<'a, K: Copy + Eq + 'static, Message: Clone + 'a> From<TextEntry<'a, K, Message>>
    for Element<'a, Message>
{
    fn from(w: TextEntry<'a, K, Message>) -> Self {
        Element::new(w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::entry_logic::{Direction, FieldId};
    use iced::advanced::clipboard;
    use iced::widget::{column, container};
    use iced::{Point, Settings};
    use iced_test::runtime::UserInterface;
    use iced_test::runtime::user_interface::Cache;
    use iced_test::simulator::Simulator;

    #[derive(Debug, Clone, PartialEq)]
    enum Msg {
        Input(String),
        Entry(EntryEvent<FieldId>),
    }

    const WINDOW: Size = Size::new(400.0, 200.0);
    /// Inside the field: the container pads by 50, the field is 54 × 13.
    const INSIDE: Point = Point::new(70.0, 56.0);
    const AWAY: Point = Point::new(300.0, 170.0);

    fn ui(field: FieldId, value: &str) -> Simulator<'static, Msg> {
        let entry = TextEntry::new(field, 0, value, Msg::Input, Msg::Entry);
        let root: Element<'static, Msg> = container(column![entry]).padding(50).into();
        Simulator::with_size(Settings::default(), WINDOW, root)
    }

    fn press(key: key::Named, modifiers: keyboard::Modifiers) -> Event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(key),
            modified_key: keyboard::Key::Named(key),
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        })
    }

    fn typed(c: &str) -> Event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Character(c.into()),
            modified_key: keyboard::Key::Character(c.into()),
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: Some(c.into()),
            repeat: false,
        })
    }

    fn messages(ui: Simulator<'static, Msg>) -> Vec<Msg> {
        ui.into_messages().collect()
    }

    #[test]
    fn enter_commits_current_text() {
        let mut ui = ui(FieldId::Gain, "+6.00 dB");
        let _ = ui.simulate([press(key::Named::Enter, keyboard::Modifiers::empty())]);
        assert_eq!(
            messages(ui),
            vec![Msg::Entry(EntryEvent::Commit(
                FieldId::Gain,
                "+6.00 dB".into()
            ))]
        );
    }

    #[test]
    fn enter_in_the_same_batch_as_typing_commits_the_typed_text() {
        // Fast typing (or a key-injection tool) can deliver "-", "3", Enter in
        // one event batch, before the owner's buffer is rebuilt into the view.
        let mut ui = ui(FieldId::Gain, "+6.00 dB");
        let _ = ui.simulate([
            typed("-"),
            typed("3"),
            press(key::Named::Enter, keyboard::Modifiers::empty()),
        ]);
        assert_eq!(
            messages(ui),
            vec![
                Msg::Input("-".into()),
                Msg::Input("-3".into()),
                Msg::Entry(EntryEvent::Commit(FieldId::Gain, "-3".into())),
            ]
        );
    }

    #[test]
    fn text_entry_escape_is_reported_and_consumed() {
        let mut ui = ui(FieldId::Q, "Q: 1.000");
        let status = ui.simulate([press(key::Named::Escape, keyboard::Modifiers::empty())]);
        assert_eq!(status, vec![iced::event::Status::Captured]);
        assert_eq!(
            messages(ui),
            vec![Msg::Entry(
                entry_logic::on_key(EntryKey::Escape, false, FieldId::Q, "Q: 1.000")
                    .expect("Escape is the entry's key")
            )]
        );
    }

    #[test]
    fn tab_steps_forward_with_the_field_text() {
        let mut ui = ui(FieldId::Frequency, "1000.0 Hz");
        let status = ui.simulate([press(key::Named::Tab, keyboard::Modifiers::empty())]);
        assert_eq!(status, vec![iced::event::Status::Captured]);
        assert_eq!(
            messages(ui),
            vec![Msg::Entry(EntryEvent::Step(
                FieldId::Frequency,
                Direction::Forward,
                "1000.0 Hz".into()
            ))]
        );
    }

    #[test]
    fn shift_tab_steps_backward() {
        let mut ui = ui(FieldId::Q, "Q: 1.000");
        let status = ui.simulate([press(key::Named::Tab, keyboard::Modifiers::SHIFT)]);
        assert_eq!(status, vec![iced::event::Status::Captured]);
        assert_eq!(
            messages(ui),
            vec![Msg::Entry(EntryEvent::Step(
                FieldId::Q,
                Direction::Backward,
                "Q: 1.000".into()
            ))]
        );
    }

    #[test]
    fn keys_after_tab_in_the_same_batch_are_dropped() {
        // Rev 2 blocker 1: "2k" Tab "-3" Enter in one batch used to give
        // Input("2k-"), Input("2k-3"), Commit(Frequency, "2k-3").
        let mut ui = ui(FieldId::Frequency, "1000.0 Hz");
        let status = ui.simulate([
            typed("2"),
            typed("k"),
            press(key::Named::Tab, keyboard::Modifiers::empty()),
            typed("-"),
            typed("3"),
            press(key::Named::Enter, keyboard::Modifiers::empty()),
        ]);
        assert_eq!(
            status[3..],
            [iced::event::Status::Captured; 3],
            "swallowed, not passed to the rest of the window"
        );
        assert_eq!(
            messages(ui),
            vec![
                Msg::Input("2".into()),
                Msg::Input("2k".into()),
                Msg::Entry(EntryEvent::Step(
                    FieldId::Frequency,
                    Direction::Forward,
                    "2k".into()
                )),
            ]
        );
    }

    #[test]
    fn click_after_tab_in_the_same_batch_reports_nothing_more() {
        // Rev 2 blocker 1: Tab + click away in one batch used to report a
        // second event for the field the Tab left.
        let mut ui = ui(FieldId::Frequency, "15");
        ui.point_at(AWAY);
        let status = ui.simulate([
            press(key::Named::Tab, keyboard::Modifiers::empty()),
            Event::Mouse(mouse::Event::CursorMoved { position: AWAY }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        ]);
        assert_eq!(
            status[2],
            iced::event::Status::Ignored,
            "the click still reaches what was clicked"
        );
        assert_eq!(
            messages(ui),
            vec![Msg::Entry(EntryEvent::Step(
                FieldId::Frequency,
                Direction::Forward,
                "15".into()
            ))]
        );
    }

    /// Builds the entry (field Gain, text "-3", open generation `generation`)
    /// over `cache`, feeds it `events` with the cursor at `cursor`, and
    /// returns its messages and the cache for the next view.
    fn view_and_update(
        renderer: &mut Renderer,
        generation: u64,
        cache: Cache,
        cursor: Point,
        events: &[Event],
    ) -> (Vec<Msg>, Cache) {
        let entry = TextEntry::new(FieldId::Gain, generation, "-3", Msg::Input, Msg::Entry);
        let root: Element<'_, Msg> = container(entry).padding(10).into();
        let mut ui = UserInterface::build(root, Size::new(200.0, 60.0), cache, renderer);
        let mut messages = Vec::new();
        let _ = ui.update(
            events,
            mouse::Cursor::Available(cursor),
            renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        (messages, ui.into_cache())
    }

    #[test]
    fn reopen_with_a_new_generation_refocuses_and_reselects() {
        // Rev 2 blocker 2 / minor 10: after a click away the field is
        // unfocused; rebuilt with the same field and generation it stays
        // unfocused (no key reaches it), rebuilt with a new generation it is
        // focused with all text selected again.
        let mut renderer = headless();
        let away = Point::new(150.0, 50.0);
        let click = [
            Event::Mouse(mouse::Event::CursorMoved { position: away }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        ];
        let (msgs, cache) = view_and_update(&mut renderer, 1, Cache::default(), away, &click);
        assert_eq!(
            msgs,
            vec![Msg::Entry(EntryEvent::FocusLost(
                FieldId::Gain,
                "-3".into()
            ))]
        );
        let enter = [press(key::Named::Enter, keyboard::Modifiers::empty())];
        let (msgs, cache) = view_and_update(&mut renderer, 1, cache, away, &enter);
        assert_eq!(msgs, vec![], "same generation: still unfocused");
        let (msgs, _) = view_and_update(&mut renderer, 2, cache, away, &[typed("5")]);
        assert_eq!(
            msgs,
            vec![Msg::Input("5".into())],
            "new generation: focused, and typing replaces the whole selected text"
        );
    }

    fn chord(c: &str, modifiers: keyboard::Modifiers) -> Event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Character(c.into()),
            modified_key: keyboard::Key::Character(c.into()),
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers,
            // baseview's conversion: the character as text even with Ctrl held.
            text: Some(c.into()),
            repeat: false,
        })
    }

    /// [`chord`] on a physical key (the latin letter iced reads for a non-Latin character).
    fn chord_on(c: &str, code: key::Code, modifiers: keyboard::Modifiers) -> Event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Character(c.into()),
            modified_key: keyboard::Key::Character(c.into()),
            physical_key: key::Physical::Code(code),
            location: keyboard::Location::Standard,
            modifiers,
            text: Some(c.into()),
            repeat: false,
        })
    }

    fn modifiers(m: keyboard::Modifiers) -> Event {
        Event::Keyboard(keyboard::Event::ModifiersChanged(m))
    }

    /// Issue #15, the macOS rule driven through the real `text_input` on any OS: German
    /// Option+L "@" and Option+E "€" (physical KeyE, latin 'e') type; the dead-key fallback
    /// "e" types nothing. Every press is captured (the host never sees it). With the
    /// Linux / Windows rule all three are captured and nothing is typed.
    #[test]
    fn option_types_its_character_on_macos_only() {
        use iced::event::Status::Captured;
        let alt = keyboard::Modifiers::ALT;
        for macos in [true, false] {
            let entry = TextEntry::new(FieldId::Frequency, 0, "1000.0 Hz", Msg::Input, Msg::Entry)
                .macos(macos);
            let root: Element<'static, Msg> = container(column![entry]).padding(50).into();
            let mut ui = Simulator::with_size(Settings::default(), WINDOW, root);
            let status = ui.simulate([
                modifiers(alt),
                chord("@", alt),
                chord_on("€", key::Code::KeyE, alt),
                chord("e", alt),
            ]);
            assert_eq!(status[1..], [Captured; 3], "macos={macos} {status:?}");
            let want = if macos {
                vec![Msg::Input("@".into()), Msg::Input("@€".into())]
            } else {
                vec![]
            };
            assert_eq!(messages(ui), want, "macos={macos}");
        }
    }

    /// INFERRED: Ctrl+Z, Ctrl+Y and Alt+A type nothing and go nowhere (captured);
    /// Ctrl+A still selects all, so the next key replaces "12" whole.
    #[test]
    fn chords_type_nothing_but_ctrl_a_selects_all() {
        use iced::event::Status::Captured;
        let mut ui = ui(FieldId::Frequency, "1000.0 Hz");
        let (ctrl, alt) = (keyboard::Modifiers::COMMAND, keyboard::Modifiers::ALT);
        let status = ui.simulate([
            typed("1"),
            typed("2"),
            modifiers(ctrl),
            chord("z", ctrl),
            chord("y", ctrl),
            modifiers(alt),
            chord("a", alt),
            modifiers(ctrl),
            chord("a", ctrl),
            modifiers(keyboard::Modifiers::empty()),
            typed("5"),
        ]);
        assert_eq!(
            [status[3], status[4], status[6], status[8]],
            [Captured; 4],
            "{status:?}"
        );
        assert_eq!(
            messages(ui),
            vec![
                Msg::Input("1".into()),
                Msg::Input("12".into()),
                Msg::Input("5".into()),
            ]
        );
    }

    /// Issue #30: a command chord's letter reported upper-case (Caps Lock: Ctrl + "A"; Shift:
    /// Ctrl+Shift + "X") acts as its lower case. Caps-Lock Ctrl+A selects all, Ctrl+Shift+X
    /// cuts it ("" reported), the next key types into the empty field; each press captured.
    #[test]
    fn row_30_upper_case_command_letters_act_in_the_field() {
        use iced::event::Status::Captured;
        let mut ui = ui(FieldId::Frequency, "1000.0 Hz");
        let (ctrl, shift) = (keyboard::Modifiers::COMMAND, keyboard::Modifiers::SHIFT);
        let status = ui.simulate([
            typed("1"),
            typed("2"),
            modifiers(ctrl),
            chord("A", ctrl),
            modifiers(ctrl | shift),
            chord("X", ctrl | shift),
            modifiers(keyboard::Modifiers::empty()),
            typed("5"),
        ]);
        assert_eq!([status[3], status[5]], [Captured; 2], "{status:?}");
        assert_eq!(
            messages(ui),
            vec![
                Msg::Input("1".into()),
                Msg::Input("12".into()),
                Msg::Input(String::new()),
                Msg::Input("5".into()),
            ]
        );
    }

    #[test]
    fn click_away_reports_once_per_batch_for_any_button() {
        let mut messages = Vec::new();
        let mut shell = Shell::new(&mut messages);
        let mut entry = TextEntry::new(FieldId::Q, 0, "2", Msg::Input, Msg::Entry);
        assert_eq!(entry.text(), "2");
        assert!(entry.click_away(&mut shell));
        assert!(!entry.click_away(&mut shell), "one event per view");
        assert!(!shell.is_event_captured(), "the owner captures the press");
        drop(shell);
        assert_eq!(
            messages,
            vec![Msg::Entry(EntryEvent::FocusLost(FieldId::Q, "2".into()))]
        );
    }

    #[test]
    fn opens_focused_with_all_text_selected_so_typing_replaces_it() {
        let mut ui = ui(FieldId::Frequency, "1000.0 Hz");
        let _ = ui.typewrite("2");
        assert_eq!(messages(ui), vec![Msg::Input("2".into())]);
    }

    #[test]
    fn click_away_reports_focus_loss() {
        let mut ui = ui(FieldId::Gain, "-3");
        ui.point_at(AWAY);
        let status = ui.simulate([
            Event::Mouse(mouse::Event::CursorMoved { position: AWAY }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        ]);
        assert_eq!(
            status[1],
            iced::event::Status::Ignored,
            "the click still reaches what was clicked"
        );
        assert_eq!(
            messages(ui),
            vec![Msg::Entry(EntryEvent::FocusLost(
                FieldId::Gain,
                "-3".into()
            ))]
        );
    }

    #[test]
    fn click_inside_keeps_the_entry_open() {
        let mut ui = ui(FieldId::Gain, "-3");
        ui.point_at(INSIDE);
        let _ = ui.simulate([
            Event::Mouse(mouse::Event::CursorMoved { position: INSIDE }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ]);
        assert_eq!(messages(ui), vec![]);
    }

    #[test]
    fn entry_key_maps_named_keys() {
        assert_eq!(
            entry_key(&keyboard::Key::Named(key::Named::Enter)),
            EntryKey::Enter
        );
        assert_eq!(
            entry_key(&keyboard::Key::Named(key::Named::Escape)),
            EntryKey::Escape
        );
        assert_eq!(
            entry_key(&keyboard::Key::Named(key::Named::Tab)),
            EntryKey::Tab
        );
        assert_eq!(
            entry_key(&keyboard::Key::Character("a".into())),
            EntryKey::Other
        );
    }

    /// The headless tiny-skia renderer with the harness's font.
    fn headless() -> Renderer {
        use iced::advanced::renderer::Headless;
        iced::futures::executor::block_on(<Renderer as Headless>::new(
            iced::Font::with_name("Fira Sans"),
            Pixels(16.0),
            Some("tiny-skia"),
        ))
        .expect("headless renderer")
    }

    /// Rasterises `root` (after feeding it `events`) at scale 1 with the
    /// headless tiny-skia renderer, keeping the UI alive until the pixels are
    /// read (the renderer holds paragraph text by weak reference to the widget
    /// tree, so dropping the UI first would lose every glyph), and reads the
    /// field as drawn ([`Shown`], through `operate`).
    fn rasterise(root: Element<'_, Msg>, size: Size, events: &[Event]) -> (Vec<u8>, Shown) {
        use iced::advanced::renderer::{Headless, Style};
        use iced::advanced::widget::Id;
        struct Find(Option<Shown>);
        impl Operation for Find {
            fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
                operate(self);
            }
            fn custom(&mut self, _: Option<&Id>, _: Rectangle, state: &mut dyn std::any::Any) {
                if let Some(s) = state.downcast_ref::<Shown>() {
                    self.0 = Some(s.clone());
                }
            }
        }
        let mut renderer = headless();
        let mut ui = UserInterface::build(root, size, Cache::default(), &mut renderer);
        let mut messages = Vec::new();
        let _ = ui.update(
            events,
            mouse::Cursor::Unavailable,
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        let mut find = Find(None);
        ui.operate(&renderer, &mut find);
        ui.draw(
            &mut renderer,
            &Theme::Dark,
            &Style {
                text_color: Color::WHITE,
            },
            mouse::Cursor::Unavailable,
        );
        let physical = Size::new(size.width as u32, size.height as u32);
        let shown = find.0.expect("the field operates");
        (renderer.screenshot(physical, 1.0, Color::BLACK), shown)
    }

    /// Test window; the field sits at (10, 10) inside a 10 px padding.
    const RASTER: Size = Size::new(80.0, 40.0);

    fn raster_entry(field: FieldId, value: &str, events: &[Event]) -> (Vec<u8>, Shown) {
        let entry = TextEntry::new(field, 0, value, Msg::Input, Msg::Entry);
        let root: Element<'_, Msg> = container(entry).padding(10).into();
        rasterise(root, RASTER, events)
    }

    /// Typed entry:
    /// opening the Gain field on "+6.00 dB" selects its whole text, and the field is drawn
    /// otherwise than the same field with nothing selected (End: the caret at the end).
    #[test]
    fn open_field_look_selection_flush_right_text_inverted() {
        let (open, shown) = raster_entry(FieldId::Gain, "+6.00 dB", &[]);
        let text = "+6.00 dB".to_owned();
        let whole = Mark::Selection(0, text.len());
        assert_eq!(shown, Shown { text, mark: whole });
        let end = press(key::Named::End, keyboard::Modifiers::empty());
        let (none, shown) = raster_entry(FieldId::Gain, "+6.00 dB", &[end]);
        assert_eq!(shown.mark, Mark::Caret(8), "nothing selected");
        assert_ne!(open, none, "the selection is drawn");
    }

    /// Typed entry:
    /// "555" typed over the selected "1000.0 Hz" replaces it, nothing selected, and the field is
    /// drawn otherwise than the open field before typing.
    #[test]
    fn typing_replaces_the_selection_dark_text_right_aligned() {
        let (before, _) = raster_entry(FieldId::Frequency, "1000.0 Hz", &[]);
        let events = [typed("5"), typed("5"), typed("5")];
        let (after, shown) = raster_entry(FieldId::Frequency, "1000.0 Hz", &events);
        let text = "555".to_owned();
        assert_eq!(
            shown,
            Shown {
                text,
                mark: Mark::Caret(3)
            }
        );
        assert_ne!(before, after, "the typed text is drawn");
    }

    /// [`place`] keeps a fitting text's anchor
    /// whatever the cursor, and [`hit_node`] lays `text_input`'s text node out
    /// so its own placement — left-aligned (`alignment_offset` :1799), less the scroll offset
    /// `max(0, x(moving) + 5 − width)` (`text_input.rs:1632`, the 5 written here as iced writes
    /// it) — is that same place. A 54 px room at x 0.
    #[test]
    fn alignment_offset_matches_text_input() {
        let room = Rectangle::new(Point::ORIGIN, Size::new(54.0, 13.0));
        let look = FieldKind::Knob.look();
        let drawn = |w: f32, moving: f32| place(&look, room, room, w, moving, MarkAt::None).text_x;
        let iced = |w: f32, moving: f32| {
            let node = hit_node(&look, room, w);
            node.x - (moving + 5.0 - node.width).max(0.0)
        };
        for (w, moving, at, node, what) in [
            (40.0, 40.0, 14.0, (14.0, 45.0), "fits, 14 px to spare"),
            (
                52.0,
                52.0,
                2.0,
                (2.0, 57.0),
                "fits, 2 px to spare, the caret at the end",
            ),
            (52.0, 10.0, 2.0, (2.0, 57.0), "fits, the caret inside"),
            (
                56.0,
                56.0,
                -2.0,
                (0.0, 59.0),
                "just overflows, the end in view",
            ),
            (60.0, 0.0, 0.0, (0.0, 59.0), "overflow, the start in view"),
            (60.0, 60.0, -6.0, (0.0, 59.0), "overflow, the end in view"),
        ] {
            assert_eq!(drawn(w, moving), at, "drawn: {what}");
            assert_eq!(iced(w, moving), at, "hit-tested: {what}");
            let n = hit_node(&look, room, w);
            assert_eq!((n.x, n.width), node, "the node: {what}");
        }
        let save = FieldKind::Save.look();
        assert_eq!(
            hit_node(&save, room, 60.0),
            room,
            "the save field: its room"
        );
        let drawn = |w: f32, moving: f32| place(&save, room, room, w, moving, MarkAt::None).text_x;
        assert_eq!(drawn(40.0, 40.0), 0.0, "save: left");
        assert_eq!(
            drawn(60.0, 60.0),
            -11.0,
            "save: overflow, the end 5 px inside"
        );
    }

    /// The save field's text area (`FieldLook::padding`) ends
    /// 6.5 px inside a 120 px field, so `text_input`'s scroll leaves the end caret's right edge
    /// 8 px inside the field (112) as it scrolls; its start 8 px inside the left edge.
    #[test]
    fn save_field_scroll_keeps_the_caret_8_px_inside() {
        let look = FieldKind::Save.look();
        let pad = look.padding(19.0);
        assert_eq!((pad.left, pad.right), (8.0, 6.5));
        let field = Rectangle::new(Point::ORIGIN, Size::new(120.0, 19.0));
        let room = Rectangle::new(Point::new(8.0, 0.0), Size::new(120.0 - 8.0 - 6.5, 19.0));
        for w in [100.5, 150.0] {
            let end = MarkAt::Caret { x: w, at_end: true };
            let c = place(&look, field, room, w, w, end).caret.expect("a caret");
            assert_eq!(c.x + c.width, 112.0, "text {w} px: the caret's right edge");
        }
    }
}
