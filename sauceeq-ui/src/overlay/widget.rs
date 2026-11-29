//! `OverlayHost`: draws a base element and the open overlays of an
//! [`OverlayStack`] above it at their placements, through iced's overlay
//! machinery.
//!
//! The host never mutates the stack. It reports what happens in the window as
//! [`OverlayEvent`]s (`on_event`), the owner applies them with
//! [`on_event`](super::manager::on_event), and the next view rebuilds the
//! host from the updated stack.
//!
//! Layering: each non-tooltip entry is drawn in its own renderer layer in
//! [`OverlayStack::z_order`] order, so a later entry's background covers an
//! earlier entry's text. Overlays an entry's content opens itself (a menu's
//! submenu) are nested one level up, and tooltips are drawn after those in a
//! further layer, so tooltips stay on top of everything.

use std::time::Instant;

use iced::advanced::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse, overlay, renderer};
use iced::keyboard::{self, key};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, window};

use super::manager::{
    OverlayAction, OverlayEntry, OverlayEvent, OverlayId, OverlayKind, OverlayStack, on_event,
    place,
};

type OnEvent<'a, Message> = Box<dyn Fn(OverlayEvent) -> Message + 'a>;

/// A base element with the overlay stack drawn above it.
pub struct OverlayHost<'a, Message> {
    base: Element<'a, Message>,
    stack: OverlayStack,
    /// Entries in z-order, parallel to `contents`.
    entries: Vec<OverlayEntry>,
    contents: Vec<Element<'a, Message>>,
    on_event: Option<OnEvent<'a, Message>>,
}

impl<'a, Message: 'a> OverlayHost<'a, Message> {
    /// Hosts `base` with every entry of `stack`; `content` builds each entry's
    /// element (called once per open entry, keyed by [`OverlayEntry::id`]).
    /// Content should size itself (`Shrink`): it is laid out at its natural
    /// size within the window, then placed with
    /// [`place`](super::manager::place).
    pub fn new(
        base: impl Into<Element<'a, Message>>,
        stack: &OverlayStack,
        mut content: impl FnMut(&OverlayEntry) -> Element<'a, Message>,
    ) -> Self {
        let entries: Vec<OverlayEntry> = stack.z_order().into_iter().copied().collect();
        let contents = entries.iter().map(&mut content).collect();
        Self {
            base: base.into(),
            stack: stack.clone(),
            entries,
            contents,
            on_event: None,
        }
    }

    /// Reports window events as [`OverlayEvent`]s. Without it the host only draws.
    #[must_use]
    pub fn on_event(mut self, f: impl Fn(OverlayEvent) -> Message + 'a) -> Self {
        self.on_event = Some(Box::new(f));
        self
    }
}

/// Per-host widget state.
#[derive(Debug, Default)]
struct State {
    /// Origin of the millisecond clock reported in events.
    origin: Option<Instant>,
    /// Sizes the overlay layout measured, reported as [`OverlayEvent::Measured`].
    measured: Vec<(OverlayId, Size)>,
}

impl State {
    fn now_ms(&mut self, now: Instant) -> u64 {
        let origin = *self.origin.get_or_insert(now);
        u64::try_from(now.saturating_duration_since(origin).as_millis()).unwrap_or(u64::MAX)
    }
}

impl<'a, Message: 'a> Widget<Message, Theme, Renderer> for OverlayHost<'a, Message> {
    fn size(&self) -> Size<Length> {
        self.base.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.base.as_widget().size_hint()
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        std::iter::once(&self.base)
            .chain(&self.contents)
            .map(Tree::new)
            .collect()
    }

    fn diff(&self, tree: &mut Tree) {
        let children: Vec<&dyn Widget<Message, Theme, Renderer>> = std::iter::once(&self.base)
            .chain(&self.contents)
            .map(Element::as_widget)
            .collect();
        tree.diff_children(&children);
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.base
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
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
        self.base.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let Some(on_event) = self.on_event.as_ref() else {
            return;
        };
        let state = tree.state.downcast_mut::<State>();
        let now = Instant::now();
        let now_ms = state.now_ms(now);

        let window = match event {
            Event::Window(window::Event::Resized(size)) => *size,
            _ => viewport.size(),
        };
        if window != self.stack.window {
            shell.publish(on_event(OverlayEvent::Resized(window)));
        }
        for &(id, size) in &state.measured {
            if self.stack.get(id).is_some_and(|e| e.size != size) {
                shell.publish(on_event(OverlayEvent::Measured { id, size }));
            }
        }
        if let Event::Mouse(mouse::Event::CursorMoved { position }) = event
            && self.stack.wants_pointer()
        {
            shell.publish(on_event(OverlayEvent::PointerMoved {
                pos: *position,
                now_ms,
            }));
        }
        if let Some(deadline) = self.stack.next_deadline_ms() {
            if now_ms >= deadline {
                shell.publish(on_event(OverlayEvent::Tick { now_ms }));
            } else if let Some(origin) = state.origin {
                shell.request_redraw_at(origin + std::time::Duration::from_millis(deadline));
            }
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
        self.base.as_widget().mouse_interaction(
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
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.base.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let state = tree.state.downcast_mut::<State>();
        let (base_tree, content_trees) = tree.children.split_first_mut()?;
        let base =
            self.base
                .as_widget_mut()
                .overlay(base_tree, layout, renderer, viewport, translation);
        if self.contents.is_empty() {
            return base;
        }
        state.measured.clear();
        let mut items = Vec::new();
        let mut tips = Vec::new();
        for ((entry, content), tree) in self
            .entries
            .iter()
            .zip(&mut self.contents)
            .zip(content_trees)
        {
            let item = Item {
                entry: *entry,
                content,
                tree,
            };
            if entry.kind == OverlayKind::Tooltip {
                tips.push(item);
            } else {
                items.push(item);
            }
        }
        let stack = Layer {
            items,
            tips,
            stack: &self.stack,
            on_event: self.on_event.as_deref(),
            measured: &mut state.measured,
            viewport: *viewport,
            passive: false,
        };
        let stack = overlay::Element::new(Box::new(stack));
        Some(match base {
            Some(base) => overlay::Group::with_children(vec![base, stack]).overlay(),
            None => stack,
        })
    }
}

impl<'a, Message: 'a> From<OverlayHost<'a, Message>> for Element<'a, Message> {
    fn from(host: OverlayHost<'a, Message>) -> Self {
        Element::new(host)
    }
}

/// One entry's content and widget tree, borrowed from the host.
struct Item<'a, 'b, Message> {
    entry: OverlayEntry,
    content: &'b mut Element<'a, Message>,
    tree: &'b mut Tree,
}

/// One layer of entries. The main layer holds the non-tooltip entries and
/// hands its tooltips to a nested layer (drawn after every submenu).
struct Layer<'a, 'b, Message> {
    items: Vec<Item<'a, 'b, Message>>,
    tips: Vec<Item<'a, 'b, Message>>,
    stack: &'b OverlayStack,
    on_event: Option<&'b (dyn Fn(OverlayEvent) -> Message + 'a)>,
    measured: &'b mut Vec<(OverlayId, Size)>,
    viewport: Rectangle,
    /// Tooltip layer: never takes the pointer or a click (tooltips
    /// are hints; what is underneath stays interactive).
    passive: bool,
}

impl<'a, Message: 'a> overlay::Overlay<Message, Theme, Renderer> for Layer<'a, '_, Message> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        let children = self
            .items
            .iter_mut()
            .map(|item| {
                let node = item.content.as_widget_mut().layout(
                    item.tree,
                    renderer,
                    &layout::Limits::new(Size::ZERO, bounds),
                );
                let size = node.size();
                self.measured.push((item.entry.id, size));
                let placement = place(item.entry.anchor, size, bounds, item.entry.prefer);
                node.move_to(placement.rect.position())
            })
            .collect();
        layout::Node::with_children(bounds, children)
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        if self.passive {
            return;
        }
        // Outside click / Escape: ask the pure state machine (on a copy) what
        // the event does, report it, and consume it when it dismissed something.
        let probe = match event {
            Event::Mouse(mouse::Event::ButtonPressed(_)) => {
                cursor.position().map(|pos| OverlayEvent::Press { pos })
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(key::Named::Escape),
                ..
            }) => Some(OverlayEvent::Escape),
            _ => None,
        };
        if let (Some(ev), Some(on_event)) = (probe, self.on_event) {
            // Hit-test with the sizes just laid out, not the owner's possibly
            // stale ones, and report those sizes first so the owner applies
            // the press to the same geometry.
            let mut copy = self.stack.clone();
            let mut resized = Vec::new();
            for &(id, size) in self.measured.iter() {
                if copy.get(id).is_some_and(|e| e.size != size) {
                    let m = OverlayEvent::Measured { id, size };
                    let _ = on_event_probe(&mut copy, m);
                    resized.push(m);
                }
            }
            let actions = on_event_probe(&mut copy, ev);
            if !actions.is_empty() {
                for m in resized {
                    shell.publish(on_event(m));
                }
                shell.publish(on_event(ev));
            }
            if actions.contains(&OverlayAction::Consume) {
                shell.capture_event();
                return;
            }
        }

        let viewport = self.viewport;
        for (item, layout) in self.items.iter_mut().zip(layout.children()).rev() {
            item.content.as_widget_mut().update(
                item.tree, event, layout, cursor, renderer, clipboard, shell, &viewport,
            );
            if shell.is_event_captured() {
                return;
            }
        }
        // A press on an entry never falls through to what is underneath.
        if matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_)))
            && layout.children().any(|l| cursor.is_over(l.bounds()))
        {
            shell.capture_event();
        }
    }

    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        // Each entry in its own layer, clipped to the window (not the entry)
        // so drop shadows outside the entry survive.
        let window = layout.bounds();
        for (item, child) in self.items.iter().zip(layout.children()) {
            renderer.with_layer(window, |renderer| {
                item.content
                    .as_widget()
                    .draw(item.tree, renderer, theme, style, child, cursor, &window);
            });
        }
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if self.passive {
            return mouse::Interaction::None;
        }
        let viewport = self.viewport;
        self.items
            .iter()
            .zip(layout.children())
            .rev()
            .find(|(_, l)| cursor.is_over(l.bounds()))
            .map_or(mouse::Interaction::None, |(item, l)| {
                item.content
                    .as_widget()
                    .mouse_interaction(item.tree, l, cursor, &viewport, renderer)
                    .max(mouse::Interaction::Idle)
            })
    }

    fn overlay<'c>(
        &'c mut self,
        layout: Layout<'c>,
        renderer: &Renderer,
    ) -> Option<overlay::Element<'c, Message, Theme, Renderer>> {
        let viewport = self.viewport;
        let mut children: Vec<overlay::Element<'c, Message, Theme, Renderer>> = self
            .items
            .iter_mut()
            .zip(layout.children())
            .filter_map(|(item, l)| {
                item.content.as_widget_mut().overlay(
                    item.tree,
                    l,
                    renderer,
                    &viewport,
                    Vector::ZERO,
                )
            })
            .collect();
        if !self.tips.is_empty() {
            let tips = self
                .tips
                .iter_mut()
                .map(|t| Item {
                    entry: t.entry,
                    content: &mut *t.content,
                    tree: &mut *t.tree,
                })
                .collect();
            children.push(overlay::Element::new(Box::new(Layer {
                items: tips,
                tips: Vec::new(),
                stack: self.stack,
                on_event: None,
                measured: &mut *self.measured,
                viewport,
                passive: true,
            })));
        }
        (!children.is_empty()).then(|| overlay::Group::with_children(children).overlay())
    }
}

/// [`on_event`] on a throw-away copy, so the host can tell whether a window
/// event will dismiss something before the owner applies it.
fn on_event_probe(copy: &mut OverlayStack, event: OverlayEvent) -> Vec<OverlayAction> {
    on_event(copy, event)
}

#[cfg(test)]
mod tests {
    //! Event wiring through iced_test's simulator: window events in,
    //! [`OverlayEvent`]s and menu selections out.

    use super::*;
    use crate::overlay::{Anchor, Policy, Side};
    use crate::scenes::overlay_states::demo_menu;
    use crate::widgets::list::{FORM, MN_SIZE_W};
    use crate::widgets::menu::{MenuActionId, MenuView, item_rects_on};
    use crate::widgets::tooltip::{self, Tooltip};
    use iced::event::Status;
    use iced::mouse::Button;
    use iced::widget::Space;

    /// The demo menu's `Scaling` row: after the sizes and the separator.
    const SCALING_ROW: usize = crate::menus::window_size::SIZES.len() + 1;
    use iced::{Point, Settings};
    use iced_test::simulator::Simulator;

    const WINDOW: Size = Size::new(1200.0, 720.0);
    const MENU_AT: Point = Point::new(100.0, 100.0);

    #[derive(Debug, Clone, PartialEq)]
    enum Msg {
        Overlay(OverlayEvent),
        Menu(MenuActionId),
    }

    fn stack() -> OverlayStack {
        let mut s = OverlayStack::new(WINDOW);
        s.open(OverlayEntry {
            id: OverlayId(1),
            kind: OverlayKind::Menu,
            anchor: Anchor::Point(MENU_AT),
            prefer: Side::Below,
            policy: Policy::MENU,
            size: Size::ZERO,
        });
        s
    }

    fn host(stack: &OverlayStack) -> Element<'static, Msg> {
        OverlayHost::new(
            Space::new().width(Length::Fill).height(Length::Fill),
            stack,
            |e| {
                if e.kind == OverlayKind::Tooltip {
                    Tooltip::new("Band 1 Slope", "18 dB/oct").view()
                } else {
                    MenuView::new(&demo_menu(None, None))
                        .on_select(Msg::Menu)
                        .into()
                }
            },
        )
        .on_event(Msg::Overlay)
        .into()
    }

    fn sim(stack: &OverlayStack) -> Simulator<'static, Msg> {
        Simulator::with_size(Settings::default(), WINDOW, host(stack))
    }

    fn moved(p: Point) -> Event {
        Event::Mouse(mouse::Event::CursorMoved { position: p })
    }

    fn click_at(ui: &mut Simulator<'static, Msg>, p: Point) -> Vec<Status> {
        ui.point_at(p);
        ui.simulate([
            moved(p),
            Event::Mouse(mouse::Event::ButtonPressed(Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(Button::Left)),
        ])
    }

    /// Messages other than the host's size reports.
    fn interesting(ui: Simulator<'static, Msg>) -> Vec<Msg> {
        ui.into_messages()
            .filter(|m| !matches!(m, Msg::Overlay(OverlayEvent::Measured { .. })))
            .collect()
    }

    /// The centre row of the menu's item `index` (separators counted), through the form the view
    /// lays out in (`widgets::list::FORM`).
    fn row_centre(index: usize) -> f32 {
        let items = demo_menu(None, None).items;
        let outer = Rectangle::new(MENU_AT, Size::new(1.0, 1000.0));
        let r = item_rects_on(FORM, outer, &items)
            .nth(index)
            .expect("a row");
        r.y + r.height / 2.0
    }

    #[test]
    fn outside_click_is_reported_and_consumed() {
        let mut ui = sim(&stack());
        let away = Point::new(900.0, 600.0);
        let statuses = click_at(&mut ui, away);
        assert_eq!(
            statuses[1],
            Status::Captured,
            "the dismissing press is consumed"
        );
        assert_eq!(
            interesting(ui),
            vec![Msg::Overlay(OverlayEvent::Press { pos: away })]
        );
    }

    #[test]
    fn owner_loop_closes_on_outside_click_but_not_on_inside_click() {
        let apply = |s: &mut OverlayStack, ui: Simulator<'static, Msg>| {
            for m in ui.into_messages() {
                if let Msg::Overlay(ev) = m {
                    let _ = on_event(s, ev);
                }
            }
        };
        // Inside first (the owner's size is still the zero seed).
        let mut s = stack();
        let mut ui = sim(&s);
        let _ = click_at(&mut ui, Point::new(MENU_AT.x + 30.0, row_centre(0)));
        apply(&mut s, ui);
        assert!(s.is_open(OverlayId(1)), "a click on the menu keeps it open");
        // Then outside.
        let mut ui = sim(&s);
        let _ = click_at(&mut ui, Point::new(900.0, 600.0));
        apply(&mut s, ui);
        assert!(!s.is_open(OverlayId(1)));
    }

    #[test]
    fn escape_is_reported_and_consumed() {
        let mut ui = sim(&stack());
        let status = ui.tap_key(keyboard::Key::Named(key::Named::Escape));
        assert_eq!(status, Status::Captured);
        assert_eq!(interesting(ui), vec![Msg::Overlay(OverlayEvent::Escape)]);
    }

    #[test]
    fn overlay_clicking_a_row_selects_it() {
        let mut ui = sim(&stack());
        let small = Point::new(MENU_AT.x + 30.0, row_centre(1));
        let statuses = click_at(&mut ui, small);
        assert_eq!(
            statuses[1],
            Status::Captured,
            "a press on the menu never falls through"
        );
        assert_eq!(interesting(ui), vec![Msg::Menu(MenuActionId(1))]);
    }

    #[test]
    fn hovering_scaling_opens_the_submenu_to_the_right() {
        let mut ui = sim(&stack());
        let scaling = Point::new(MENU_AT.x + 30.0, row_centre(SCALING_ROW));
        ui.point_at(scaling);
        let _ = ui.simulate([moved(scaling)]);
        // Submenu rows start level with "Scaling"; "125%" is its second row,
        // right of the parent (the size list's token width wide).
        let p125 = Point::new(
            MENU_AT.x + MN_SIZE_W + 30.0,
            row_centre(SCALING_ROW) + FORM.row,
        );
        let _ = click_at(&mut ui, p125);
        assert_eq!(interesting(ui), vec![Msg::Menu(MenuActionId(1125))]);
    }

    #[test]
    fn measured_size_is_reported_for_the_owner() {
        let mut ui = sim(&stack());
        let _ = ui.simulate([moved(Point::new(1.0, 1.0))]);
        let measured: Vec<Msg> = ui
            .into_messages()
            .filter(|m| matches!(m, Msg::Overlay(OverlayEvent::Measured { .. })))
            .collect();
        let Some(Msg::Overlay(OverlayEvent::Measured { id, size })) = measured.first() else {
            panic!("no Measured report: {measured:?}");
        };
        assert_eq!(*id, OverlayId(1));
        // The form's height for five rows (the four sizes and `Scaling`) and one separator:
        // 2 · 6 + 21 · 5 + 8.
        assert_eq!(size.height, 125.0);
        assert!(size.width > 100.0, "{size:?}");
    }

    #[test]
    fn tooltips_do_not_take_clicks() {
        let mut s = OverlayStack::new(WINDOW);
        let control = Rectangle::new(Point::new(500.0, 300.0), Size::new(40.0, 20.0));
        s.open(tooltip::entry(
            OverlayId(9),
            control,
            Size::new(100.0, 40.0),
        ));
        let mut ui = sim(&s);
        // On the block: it opens above (8 px gap, 34 high), rows 258 – 292.
        let on_tip = Point::new(520.0, 275.0);
        let statuses = click_at(&mut ui, on_tip);
        assert_eq!(statuses[1], Status::Ignored);
        assert!(interesting(ui).is_empty());
    }
}
