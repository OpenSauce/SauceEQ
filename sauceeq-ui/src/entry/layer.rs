//! The typed-entry layer: topmost in `SauceApp::view`'s stack, always in the tree,
//! inert while no field is open. While one is (measured unless tagged):
//!
//! - every event goes to the field first (keys, window events, the pointer over it);
//! - a press outside the field, any button, anywhere (the plot, the panel, the bars, another
//!   layer), is the click-away ([`TextEntry::click_away`]): captured, and its release swallowed
//!   too, so nothing beneath sees either — no band is created, the selection stays (VERIFIED on
//!   the box's field: a click on the empty plot closes the field and is consumed). A press on
//!   the field goes to it (caret, selection) and is captured the same way;
//! - a release whose press the layer did not capture (the opening double-click's second press,
//!   a press from before the field opened) goes on, so the control that saw the press sees its
//!   release and nothing stays held;
//! - moves and the wheel go on to the layers beneath;
//! - the window losing focus changes nothing: the field stays open with its text (VERIFIED: a
//!   click outside the plug-in leaves the field open, value unchanged);
//! - chords: the field drops Ctrl / Alt / Super with a character unless `text_input` acts on it
//!   (`entry_logic::drops_chord`), and the app's shortcuts are off while a field is open
//!   (`SauceApp::keyboard_taken`).
//!
//! The release owed for a captured press is swallowed after the field has closed too (the
//! click-away closes it before its release arrives); a later press of that button forgets it.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, mouse, renderer};
use iced::{Element, Event as IcedEvent, Length, Rectangle, Renderer, Size, Theme};

use super::{Event, Open, rect, size};
use crate::app::Message;
use crate::model::EqState;
use crate::regions::Regions;
use crate::widgets::entry_logic::FieldId;
use crate::widgets::text_entry::{FieldKind, TextEntry};

/// The layer: the open field, if any, and the state and layout it is placed from.
pub struct Layer<'a> {
    eq: &'a EqState,
    regions: &'static Regions,
    open: Option<(&'a Open, TextEntry<'a, FieldId, Message>)>,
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
        let box_size = size(regions, s.field());
        let kind = match s.field() {
            FieldId::Slope => FieldKind::Slope,
            FieldId::Frequency | FieldId::Gain | FieldId::Q => FieldKind::Knob,
        };
        let padding = kind.look().padding(box_size.height);
        (o, field.kind(kind).width(box_size.width).padding(padding))
    });
    Element::new(Layer { eq, regions, open })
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

type Field<'b, 'a> = (&'b mut TextEntry<'a, FieldId, Message>, Layout<'b>);

impl Widget<Message, Theme, Renderer> for Layer<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        let field = self.open.as_ref().map(|(_, f)| f);
        field
            .map(|f| Tree::new(f as &dyn Widget<Message, Theme, Renderer>))
            .into_iter()
            .collect()
    }

    fn diff(&self, tree: &mut Tree) {
        match &self.open {
            Some((_, f)) => tree.diff_children(&[f as &dyn Widget<Message, Theme, Renderer>]),
            None => tree.children.clear(),
        }
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    /// The window; the field at [`rect`] when one is open (none where it has no place: the app
    /// closes it as stale).
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.max();
        let Some((open, field)) = self.open.as_mut() else {
            return layout::Node::new(size);
        };
        let Some(at) = rect(self.eq, open, size, self.regions) else {
            return layout::Node::new(size);
        };
        let limits = layout::Limits::new(Size::ZERO, at.size());
        let node = Widget::<Message, Theme, Renderer>::layout(
            field,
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
        let state = tree.state.downcast_mut::<State>();
        let field: Option<Field<'_, '_>> = match (&mut self.open, layout.children().next()) {
            (Some((_, f)), Some(l)) => Some((f, l)),
            _ => None,
        };
        let mut forward = |(f, l): Field<'_, '_>, shell: &mut Shell<'_, Message>| {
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
                state.owed |= bit(*b);
                if cursor.is_over(l.bounds()) {
                    forward((f, l), shell);
                } else if !f.click_away(shell) {
                    shell.publish(Message::Entry(Event::Away));
                }
                // INFERRED: a right or middle press outside acts as a left one (only
                // a left click was measured); a right press on the plot with a field open
                // would show it.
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
            // INFERRED: the wheel with a field open is unmeasured; it goes on to what
            // is under the pointer (a wheel notch over a knob with its field open would
            // settle it).
            IcedEvent::Mouse(mouse::Event::WheelScrolled { .. }) | IcedEvent::Touch(_) => {}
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
        if let (Some((_, f)), Some(l)) = (self.open.as_mut(), layout.children().next()) {
            Widget::<Message, Theme, Renderer>::operate(
                f,
                &mut tree.children[0],
                l,
                renderer,
                operation,
            );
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
            (Some((_, f)), Some(l)) if cursor.is_over(l.bounds()) => {
                Widget::<Message, Theme, Renderer>::mouse_interaction(
                    f,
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
        if let (Some((_, f)), Some(l)) = (&self.open, layout.children().next()) {
            Widget::<Message, Theme, Renderer>::draw(
                f,
                &tree.children[0],
                renderer,
                theme,
                style,
                l,
                cursor,
                viewport,
            );
        }
    }
}
