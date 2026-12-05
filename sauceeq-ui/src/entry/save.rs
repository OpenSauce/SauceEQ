//! The preset save field (P-22 – P-26, P-30): its
//! owner, pure, and its view through the typed-entry layer ([`super::layer::host`]).
//!
//! - **Opens** on `Message::OpenSaveField` (the bar's `Save` with `Flat` loaded or a loaded name
//!   the save rule refuses; later the list's `Save as`) in the preset name's rectangle
//!   (g + 22, 3, n × 19, [`rect`]), on the loaded preset's name wholly selected, or empty with the
//!   caret at the start while `Flat` is loaded ([`Open::new`], P-23). It opens and closes at once.
//! - **Enter** names the save ([`Then::Save`]), also on the unchanged loaded name (P-26); a name
//!   [`valid_name`] refuses keeps the field open, its text wholly selected again (P-25).
//! - **Escape**, a **click-away** (a press anywhere outside the field, taken by the layer, so
//!   nothing beneath acts on it) and its focus loss close it with nothing written (P-24).
//! - **Tab** does nothing: the layer drops it before the field sees it ([`Keys::Save`]).
//!
//! - **The placeholder** [`PLACEHOLDER`] (L-11) is drawn whenever the field's
//!   text is empty — opened empty or emptied — and goes with the first character, in the same
//!   frame ([`placeholder`]). It is not text: Enter on an empty field is refused as before.
//!
//! - **The failure message**: a refused Enter sets the message of the
//!   first P-31 rule the text breaks ([`Failure::refused`], texts 1 … 9), a failed write the
//!   app's text 10 ([`Open::fail`]). It lives in the field: it goes in the frame the text
//!   changes ([`Event::Input`] with another text) and with the field; moving the caret, changing
//!   the selection or a press inside the field leaves it. Enter refused again sets it again.
//!
//! - **Rename** ([`Open::rename`], slice E-3 – E-5): the same field on the loaded name; Enter
//!   gives [`Then::Rename`] and its refusals lead with `Not renamed.` ([`Purpose`]). Everything
//!   else above is unchanged.
//!
//! The write itself, its mark and a failed write (the field stays open, selected: P-30) are the
//! app's (`SauceApp::on_save_field`).

use iced::{Element, Rectangle, Size};

use super::layer::{self, Hosted, Keys, Placeholder};
use crate::app::Message;
use crate::bar::layout::{Content, Item};
use crate::bar::message::Failure;
use crate::preset::store::valid_name;
use crate::regions::Regions;
use crate::widgets::entry_logic::{EntryEvent, EntrySession, SessionOutcome};
use crate::widgets::text_entry::{CARET_GAP, CARET_W, FieldKind, NAME_FIELD_PAD, TextEntry};

/// The empty field's placeholder (L-11).
pub const PLACEHOLDER: &str = "Preset name";
/// Where the placeholder starts in the field, px: one caret gap after the caret at the text's
/// start (`--sz-name-field-pad` 8 + `--sw-caret` 2 + `--sz-caret-gap` 1.5 = 11.5, L-11).
pub const PLACEHOLDER_X: f32 = NAME_FIELD_PAD + CARET_W + CARET_GAP;

const _: () = assert!(PLACEHOLDER_X == 11.5);

/// The placeholder the field shows over its text `text`: [`PLACEHOLDER`] while it is empty.
#[must_use]
pub fn placeholder(text: &str) -> Option<&'static str> {
    text.is_empty().then_some(PLACEHOLDER)
}

/// The save field's key (it has one field).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveField;

/// What the field is open for (approach §2.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Purpose {
    /// `Save` / `Save as`: Enter saves ([`Then::Save`]).
    SaveAs,
    /// The list's `Rename` (slice E-3): Enter renames the preset `old`, the loaded name taken at
    /// opening ([`Then::Rename`]); its refusals lead with `Not renamed.` (E-4).
    Rename {
        /// The name the field renames.
        old: String,
    },
}

/// The open save field: its session (open generation, opening text, typed text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Open {
    session: EntrySession<SaveField>,
    /// The failure message shown under the field (L-5 – L-7 (a)).
    failure: Option<Failure>,
    /// What Enter does.
    purpose: Purpose,
}

impl Open {
    /// The field opening on `loaded`, the loaded preset's name, selected whole by the widget;
    /// `None` (`Flat` loaded): empty, the caret at the start (P-23).
    #[must_use]
    pub fn new(loaded: Option<&str>) -> Self {
        Self {
            session: EntrySession::open(SaveField, loaded.unwrap_or_default()),
            failure: None,
            purpose: Purpose::SaveAs,
        }
    }

    /// Rename's field on the loaded preset `old`: opened on `old` wholly selected, as `Save as`
    /// opens on a loaded name (slice E-3, P-23).
    #[must_use]
    pub fn rename(old: &str) -> Self {
        Self {
            purpose: Purpose::Rename {
                old: old.to_owned(),
            },
            ..Self::new(Some(old))
        }
    }

    /// What the field is open for.
    #[must_use]
    pub fn purpose(&self) -> &Purpose {
        &self.purpose
    }

    /// The message for the refused text `text`, led by the purpose's verb.
    fn refusal(&self, text: &str) -> Failure {
        match self.purpose {
            Purpose::SaveAs => Failure::refused(text),
            Purpose::Rename { .. } => Failure::rename_refused(text),
        }
    }

    /// Its session: [`EntrySession::generation`] and [`EntrySession::text`] build the widget.
    #[must_use]
    pub fn session(&self) -> &EntrySession<SaveField> {
        &self.session
    }

    /// The failure message the field shows, if any (L-5 – L-7 (a)).
    #[must_use]
    pub fn failure(&self) -> Option<Failure> {
        self.failure
    }

    /// The field shows `failure` (a failed write: text 10) until its text changes or it closes.
    pub fn fail(&mut self, failure: Failure) {
        self.failure = Some(failure);
    }

    /// The field refuses its text: its text wholly selected again ([`Self::reselect`]) and the
    /// message of the first P-31 rule it breaks shown ([`Failure::refused`]).
    fn refuse(&mut self) {
        self.failure = Some(self.refusal(self.session.text()));
        self.reselect();
    }

    /// Enter's act on the accepted `name`, by purpose.
    fn then(&self, name: String) -> Then {
        match self.purpose {
            Purpose::SaveAs => Then::Save(name),
            Purpose::Rename { .. } => Then::Rename(name),
        }
    }

    /// The field stays open on its typed text, wholly selected again (a new open generation): a
    /// name the save refuses, a failed write. The message stays.
    pub fn reselect(&mut self) {
        let text = self.session.text().to_owned();
        self.session.reopen(SaveField, text);
    }
}

/// What the save field publishes (`Message::SaveField`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The field's text changed.
    Input(String),
    /// Enter, a click-away (focus loss), or the layer's cancel (Escape), from the field.
    Field(EntryEvent<SaveField>),
    /// A press outside the field after the field had already reported an event in the same
    /// event batch: a click-away.
    Away,
}

/// What follows [`handle`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Then {
    /// The field stays open (typing; a refused name, then with its text selected again).
    Stay,
    /// The field closes, nothing written.
    Close,
    /// Save under this name ([`valid_name`]'s trimmed form); the app writes and closes the
    /// field, or keeps it open selected on a failed write.
    Save(String),
    /// Rename's field: rename the preset to this name ([`valid_name`]'s trimmed form; the
    /// unchanged name too — the app tells it apart, approach §2.2).
    Rename(String),
}

/// The save field's parse: the name a save takes ([`valid_name`], P-31), trimmed.
#[must_use]
pub fn parse(_: SaveField, text: &str) -> Option<String> {
    valid_name(text).ok().map(str::to_owned)
}

/// The field's `event`: typing keeps the text (a changed text removes the failure message);
/// Enter saves a name [`parse`] takes — the unchanged opening name too (P-26: `EntrySession`
/// applies nothing for unchanged text, so its name is parsed here) — and keeps a refused one
/// open, selected again, with its rule's message (P-25, L-5); Escape (the layer's cancel), a
/// click-away and a focus loss close with nothing written (P-24); Tab never arrives (the layer
/// drops it) and would do nothing.
pub fn handle(open: &mut Open, event: &Event) -> Then {
    let event = match event {
        Event::Input(text) => {
            if *text != open.session.text() {
                open.failure = None;
            }
            open.session.set_text(text.clone());
            return Then::Stay;
        }
        Event::Away => return Then::Close,
        Event::Field(event) => event,
    };
    match event {
        EntryEvent::Commit(..) => match open.session.handle(event, &[], parse) {
            SessionOutcome::Close {
                apply: Some(name), ..
            } => open.then(name),
            SessionOutcome::Close { apply: None, .. } => {
                match parse(SaveField, open.session.text()) {
                    Some(name) => open.then(name),
                    None => {
                        open.refuse();
                        Then::Stay
                    }
                }
            }
            // A refused name: the session took a new generation (the text selected again).
            SessionOutcome::KeepOpen => {
                open.failure = Some(open.refusal(open.session.text()));
                Then::Stay
            }
            SessionOutcome::Ignored | SessionOutcome::Step { .. } => Then::Stay,
        },
        EntryEvent::Cancel(_) | EntryEvent::FocusLost(..) => Then::Close,
        EntryEvent::Step(..) => Then::Stay,
    }
}

/// The save field's rectangle in a `window`-sized window on `regions`: the preset name item's
/// block (g + 22, 3, n × 19 on the product's strip, `bar::layout::Item::block_rect`); `None` on
/// a layout without the name.
#[must_use]
pub fn rect(regions: &Regions, window: Size) -> Option<Rectangle> {
    name_item(regions).map(|name| name.block_rect(window))
}

/// The preset name item of `regions`.
fn name_item(regions: &Regions) -> Option<&'static Item> {
    let mut items = regions.bar.items.iter();
    items.find(|i| i.content == Content::PresetName)
}

/// The save field `open` in the typed-entry layer on `regions`: [`FieldKind::Save`] (its text
/// from the field's left edge plus its pad) filling [`rect`], Escape and Tab taken by the layer
/// ([`Keys::Save`]), [`PLACEHOLDER`] drawn while its text is empty ([`placeholder`]).
#[must_use]
pub fn view<'a>(regions: &'static Regions, open: &'a Open) -> Element<'a, Message> {
    let s = open.session();
    let on_input = |text| Message::SaveField(Event::Input(text));
    let on_event = |event| Message::SaveField(Event::Field(event));
    let field = TextEntry::new(s.field(), s.generation(), s.text(), on_input, on_event);
    let kind = FieldKind::Save;
    let at = move |window| rect(regions, window);
    // The block's height is the same at every width (only n follows the window).
    let height = name_item(regions).map_or(0.0, |name| name.block.height);
    let padding = kind.look().padding(height);
    layer::host(Some(Hosted {
        field: field.kind(kind).width(iced::Length::Fill).padding(padding),
        at: Box::new(at),
        away: Message::SaveField(Event::Away),
        keys: Keys::Save {
            cancel: Message::SaveField(Event::Field(EntryEvent::Cancel(SaveField))),
        },
        placeholder: Some(Placeholder {
            shown: placeholder,
            x: PLACEHOLDER_X,
            kind,
        }),
    }))
}
