//! The typed-entry layer: topmost in `SauceApp::view`'s stack, always in the tree,
//! inert while no field is open. While one is (measured unless tagged):
//!
//! - every event goes to the field first (keys, window events, the pointer over it);
//! - a press outside the field, any button, anywhere (the plot, the panel, the bars, another
//!   layer), is the click-away ([`TextEntry::click_away`]). A left, middle or other press is
//!   captured, and its release swallowed too, so nothing beneath sees either — no band is
//!   created, the selection stays (VERIFIED on the box's field: a click on the empty plot closes
//!   the field and is consumed). A **right** press commits the same way and is then passed on
//!   with its release (issue #35): what is beneath does what a right press does there (the band
//!   menu on a dot, the background menu on the plot), after the commit. A press on the field,
//!   any button, goes to it (caret, selection) and is captured;
//! - a release whose press the layer did not capture (the opening double-click's second press,
//!   a press from before the field opened, the passed-on right press) goes on, so the control
//!   that saw the press sees its release and nothing stays held;
//! - moves go on to the layers beneath; the wheel is captured and dropped while a field is open
//!   (issue #35: no value changes behind the field), and goes on while none is;
//! - the window losing focus changes nothing: the field stays open with its text (VERIFIED: a
//!   click outside the plug-in leaves the field open, value unchanged);
//! - chords: the field drops Ctrl / Cmd / Alt / Super with a character unless `text_input` acts on it
//!   or, on macOS, it is Option alone, which types its character ("@", "€") but a lone ASCII letter
//!   (`entry_logic::drops_chord`), and the app's shortcuts are off while a field is open
//!   (`SauceApp::keyboard_taken`).
//!
//! The release owed for a captured press is swallowed after the field has closed too (the
//! click-away closes it before its release arrives); a later press of that button forgets it.
//!
//! The layer hosts one field at a time: a band's value field ([`view`]) or the preset save
//! field (`entry::save::view`, through [`host`]), with the same routing for both. The save
//! field's own keys ([`Keys::Save`]): Escape cancels (the layer publishes the field's cancel
//! before the field sees the key) and Tab does nothing (captured, never forwarded); every other
//! key goes to the field as above.

use iced::advanced::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::text as adv_text;
use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, mouse, renderer};
use iced::alignment;
use iced::keyboard::{self, key};
use iced::widget::text::{LineHeight, Shaping, Wrapping};
use iced::{Element, Event as IcedEvent, Length, Pixels, Point, Rectangle, Renderer, Size, Theme};

use super::{Event, Open, Place as FieldPlace, rect, size_at};
use crate::app::Message;
use crate::model::EqState;
use crate::regions::Regions;
use crate::widgets::entry_logic::FieldId;
use crate::widgets::text_entry::{Corners, FieldKind, TextEntry};

/// Where a hosted field is drawn in a window of the given size; `None` where it has no place
/// (its owner then closes it as stale).
pub(crate) type Place<'a> = Box<dyn Fn(Size) -> Option<Rectangle> + 'a>;

/// Which keys the layer takes before the field sees them.
#[derive(Debug, Clone)]
pub(crate) enum Keys {
    /// None: every key goes to the field (the band's value fields: Escape and Tab are the
    /// field's own events, `entry_logic::on_key`).
    Field,
    /// The save field's: Escape publishes `cancel` (the field closes, nothing written) and Tab
    /// does nothing; both are captured and never reach the field or the layers beneath.
    Save {
        /// The field's cancel.
        cancel: Message,
    },
}

/// One open field as the layer hosts it: the widget, its place, the message for a click-away
/// the widget can no longer report (it already reported in this batch) and the keys the layer
/// takes first.
pub(crate) struct Hosted<'a, K> {
    /// The field.
    pub(crate) field: TextEntry<'a, K, Message>,
    /// Where it is drawn.
    pub(crate) at: Place<'a>,
    /// A press outside after the field already reported an event in the same batch.
    pub(crate) away: Message,
    /// The keys taken before the field.
    pub(crate) keys: Keys,
    /// What the field shows over an empty text (the save field's; none for a band's field).
    pub(crate) placeholder: Option<Placeholder>,
}

/// A field's placeholder: drawn over the field's text where `shown` gives one for it (the save
/// field's `entry::save::placeholder`: while the text is empty), `x` px from the field's left
/// edge, on the field's text line in its kind's type, in the second ink (`--c-ink-2`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Placeholder {
    /// The placeholder for the field's text, if any.
    pub(crate) shown: fn(&str) -> Option<&'static str>,
    /// From the field's left edge, px.
    pub(crate) x: f32,
    /// The field's kind: its text's size, face and line.
    pub(crate) kind: FieldKind,
}

/// The placeholder as drawn: its text and its line box's top-left, window coordinates (handed to
/// [`Operation::custom`] by the layer's `operate`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PlaceholderShown {
    /// The text drawn.
    pub(crate) text: &'static str,
    /// Its line box's top-left.
    pub(crate) at: Point,
}

impl Placeholder {
    /// The text and its line box's top-left for a field at `field` holding `text`.
    pub(crate) fn at(&self, field: Rectangle, text: &str) -> Option<(&'static str, Point)> {
        let shown = (self.shown)(text)?;
        let line = self.kind.look().line_px();
        let top = field.y + field.height / 2.0 - line / 2.0;
        Some((shown, Point::new(field.x + self.x, top)))
    }

    /// Draws it over the field at `field` holding `text` (above the field, clipped to it).
    fn draw(&self, renderer: &mut Renderer, field: Rectangle, text: &str) {
        let Some((content, at)) = self.at(field, text) else {
            return;
        };
        let look = self.kind.look();
        let line = look.line_px();
        let text = adv_text::Text {
            content: content.to_owned(),
            bounds: Size::new(f32::INFINITY, line),
            size: Pixels(look.text_px),
            line_height: LineHeight::Absolute(Pixels(line)),
            font: look.font,
            align_x: adv_text::Alignment::Default,
            align_y: alignment::Vertical::Top,
            shaping: Shaping::Advanced,
            wrapping: Wrapping::default(),
        };
        let ink = crate::theme::palette().ink_2;
        renderer.with_layer(field, |renderer| {
            adv_text::Renderer::fill_text(renderer, text, at, ink, field);
        });
    }
}

/// The layer: the open field, if any, hosted with its place.
pub struct Layer<'a, K> {
    open: Option<Hosted<'a, K>>,
    /// The layer published the field's cancel (Escape) in this event batch: every further key of
    /// the batch is captured and dropped, as the field drops them after its own report.
    cancelled: bool,
}

/// The layer over `eq` on `regions` for the open field `open` (none: inert), filling the window.
#[must_use]
pub fn view<'a>(
    eq: &'a EqState,
    regions: &'static Regions,
    open: Option<&'a Open>,
) -> Element<'a, Message> {
    let open = open.map(|o| {
        let s = o.session();
        let on_input = |text| Message::Entry(Event::Input(text));
        let on_event = |event| Message::Entry(Event::Field(event));
        let field = TextEntry::new(s.field(), s.generation(), s.text(), on_input, on_event);
        // The field fills its box (`entry::size`): the text line centred in its height, so a
        // press anywhere on the box is the field's (68 × 21 and the slope
        // well on the product; the reference's 64 × 13 is one line), its text area ending the
        // kind's pad inside its right edge.
        // A box field is the box kind, 68 × 17, its corner at the box's
        // outline kept inside it.
        let box_size = size_at(regions, o.place(), s.field());
        let kind = match (o.place(), s.field()) {
            (FieldPlace::Box, _) => FieldKind::Box,
            (FieldPlace::Panel, FieldId::Slope) => FieldKind::Slope,
            (FieldPlace::Panel, FieldId::Frequency | FieldId::Gain | FieldId::Q) => FieldKind::Knob,
        };
        let padding = kind.look().padding(box_size.height);
        let corners = match o.place() {
            FieldPlace::Box => outline_corners(regions, s.field()),
            FieldPlace::Panel => [None; 4],
        };
        Hosted {
            field: (field.kind(kind).width(box_size.width).padding(padding)).corners(corners),
            at: Box::new(move |window| rect(eq, o, window, regions)),
            away: Message::Entry(Event::Away),
            keys: Keys::Field,
            placeholder: None,
        }
    });
    host(open)
}

/// The corners of a box field for `field` that meet the box's rounded outline, at the layout's
/// outline radius (`hover_box.field`'s `outline_corner`): the frequency field's top-left, the
/// gain's or slope's top-right; the Q field meets none.
fn outline_corners(regions: &Regions, field: FieldId) -> Corners {
    let r = Some(regions.hover_box.field.outline_corner);
    match field {
        FieldId::Frequency => [r, None, None, None],
        FieldId::Gain | FieldId::Slope => [None, r, None, None],
        FieldId::Q => [None; 4],
    }
}

/// The layer hosting `open` (none: inert), filling the window.
pub(crate) fn host<'a, K: Copy + Eq + 'static>(
    open: Option<Hosted<'a, K>>,
) -> Element<'a, Message> {
    Element::new(Layer {
        open,
        cancelled: false,
    })
}

/// The buttons whose release the layer owes (it captured their press).
#[derive(Debug, Default)]
struct State {
    owed: u8,
}

/// `b`'s bit in [`State::owed`].
const fn bit(b: mouse::Button) -> u8 {
    match b {
        mouse::Button::Left => 1,
        mouse::Button::Right => 2,
        mouse::Button::Middle => 4,
        mouse::Button::Back => 8,
        mouse::Button::Forward => 16,
        mouse::Button::Other(_) => 32,
    }
}

type Field<'b, 'a, K> = (&'b mut TextEntry<'a, K, Message>, Layout<'b>);

impl<K: Copy + Eq + 'static> Widget<Message, Theme, Renderer> for Layer<'_, K> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        let field = self.open.as_ref().map(|h| &h.field);
        field
            .map(|f| Tree::new(f as &dyn Widget<Message, Theme, Renderer>))
            .into_iter()
            .collect()
    }

    fn diff(&self, tree: &mut Tree) {
        match &self.open {
            Some(h) => tree.diff_children(&[&h.field as &dyn Widget<Message, Theme, Renderer>]),
            None => tree.children.clear(),
        }
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    /// The window; the field at its place ([`Hosted::at`]: a band's [`rect`]) when one is open
    /// (none where it has no place: the app closes it as stale).
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.max();
        let Some(hosted) = self.open.as_mut() else {
            return layout::Node::new(size);
        };
        let Some(at) = (hosted.at)(size) else {
            return layout::Node::new(size);
        };
        let limits = layout::Limits::new(Size::ZERO, at.size());
        let node = Widget::<Message, Theme, Renderer>::layout(
            &mut hosted.field,
            &mut tree.children[0],
            renderer,
            &limits,
        );
        layout::Node::with_children(size, vec![node.move_to(at.position())])
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &IcedEvent,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if self.save_keys(event, shell) {
            return;
        }
        let state = tree.state.downcast_mut::<State>();
        let (away, field): (Option<&Message>, Option<Field<'_, '_, K>>) =
            match (&mut self.open, layout.children().next()) {
                (Some(h), Some(l)) => (Some(&h.away), Some((&mut h.field, l))),
                _ => (None, None),
            };
        let mut forward = |(f, l): Field<'_, '_, K>, shell: &mut Shell<'_, Message>| {
            Widget::<Message, Theme, Renderer>::update(
                f,
                &mut tree.children[0],
                event,
                l,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        };
        match event {
            IcedEvent::Mouse(mouse::Event::ButtonPressed(b)) => {
                state.owed &= !bit(*b);
                let Some((f, l)) = field else {
                    return;
                };
                if cursor.is_over(l.bounds()) {
                    forward((f, l), shell);
                } else {
                    // The commit is published before anything beneath acts on the press.
                    if !f.click_away(shell)
                        && let Some(away) = away
                    {
                        shell.publish(away.clone());
                    }
                    // Issue #35: a right press outside closes the field and then does what a
                    // right press does there (the band menu on a dot): passed on, its release
                    // not owed. Middle and other buttons stay captured (orchestrator ruling).
                    if *b == mouse::Button::Right {
                        return;
                    }
                }
                state.owed |= bit(*b);
                shell.capture_event();
            }
            IcedEvent::Mouse(mouse::Event::ButtonReleased(b)) => {
                // To the field always: a press on it may have started a text selection.
                if let Some(field) = field {
                    forward(field, shell);
                }
                if state.owed & bit(*b) != 0 {
                    state.owed &= !bit(*b);
                    shell.capture_event();
                }
            }
            // Issue #35: with a field open the wheel changes nothing behind it, anywhere in
            // the window: captured and dropped (orchestrator ruling; not "the field follows").
            IcedEvent::Mouse(mouse::Event::WheelScrolled { .. }) => {
                if field.is_some() {
                    shell.capture_event();
                }
            }
            IcedEvent::Touch(_) => {}
            _ => {
                if let Some(field) = field {
                    forward(field, shell);
                }
            }
        }
    }

    /// The open field's operations (its [`crate::widgets::text_entry::Shown`], its inner
    /// `text_input`'s); nothing while none is open or placed. The app runs no operation.
    /// Every operation now reaches the open field: a future focus operation (`focus_next`,
    /// `unfocus`) would change its `text_input`'s focus without the `EntrySession` knowing.
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let (Some(h), Some(l)) = (self.open.as_mut(), layout.children().next()) {
            Widget::<Message, Theme, Renderer>::operate(
                &mut h.field,
                &mut tree.children[0],
                l,
                renderer,
                operation,
            );
            // The placeholder as drawn, for a test to read (as the field's `Shown`).
            if let Some((text, at)) =
                (h.placeholder.as_ref()).and_then(|p| p.at(l.bounds(), h.field.text()))
            {
                let mut shown = PlaceholderShown { text, at };
                operation.custom(None, l.bounds(), &mut shown);
            }
        }
    }

    /// The field's text cursor over it (iced's `Stack` then keeps the pointer from the layers
    /// beneath there); `None` elsewhere, so moves reach them.
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        match (&self.open, layout.children().next()) {
            (Some(h), Some(l)) if cursor.is_over(l.bounds()) => {
                Widget::<Message, Theme, Renderer>::mouse_interaction(
                    &h.field,
                    &tree.children[0],
                    l,
                    cursor,
                    viewport,
                    renderer,
                )
            }
            _ => mouse::Interaction::None,
        }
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
        if let (Some(h), Some(l)) = (&self.open, layout.children().next()) {
            Widget::<Message, Theme, Renderer>::draw(
                &h.field,
                &tree.children[0],
                renderer,
                theme,
                style,
                l,
                cursor,
                viewport,
            );
            if let Some(p) = &h.placeholder {
                p.draw(renderer, l.bounds(), h.field.text());
            }
        }
    }
}

impl<K> Layer<'_, K> {
    /// The save field's keys ([`Keys::Save`]), taken before the field sees them: Escape publishes
    /// the cancel once, Tab is dropped, and after the cancel every key of the batch is dropped.
    /// Whether `event` was taken (captured; nothing else sees it).
    fn save_keys(&mut self, event: &IcedEvent, shell: &mut Shell<'_, Message>) -> bool {
        let Some(Hosted {
            keys: Keys::Save { cancel },
            ..
        }) = &self.open
        else {
            return false;
        };
        let IcedEvent::Keyboard(event) = event else {
            return false;
        };
        let named = match event {
            keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(named),
                ..
            } => Some(*named),
            _ => None,
        };
        match named {
            _ if self.cancelled => {}
            Some(key::Named::Escape) => {
                shell.publish(cancel.clone());
                self.cancelled = true;
            }
            Some(key::Named::Tab) => {}
            _ => return false,
        }
        shell.capture_event();
        true
    }
}
