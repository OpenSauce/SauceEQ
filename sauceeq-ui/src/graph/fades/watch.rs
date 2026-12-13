//! The pointer's zone for the idle form ([`super::Zone`]), kept by a wrapper round the window's
//! layers ([`Watch`]): it sees every pointer event before any layer, so a layer that captures
//! the moves (an open context menu, a knob or a well held) hides none of them from it.
//!
//! The zone is the pointer's place ([`zone_at`]: away outside the window and over the top bar)
//! but while a left press made off the top bar is held — a dot or curve drag, a knob turn, a
//! well or a drawer drag — it stays on the display, whatever the pointer crosses, and is taken
//! from the pointer's place at the release. The zone is written at every pointer event to a
//! cell the app reads ([`ZoneCell`]: a selection that comes with no pointer event, a key or
//! Redo, and a menu that closes take the zone last seen), and a change is published
//! ([`Watch::new`]'s `on_zone`) while a band is selected and nothing is open over the display —
//! the only time the idle form can change — so the app updates at once.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse, overlay, renderer};
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};

use super::Zone;
use crate::bar::layout::Capture;
use crate::regions::Regions;

/// The pointer's zone at `at` (window coordinates; `None`: outside the window) in a `size`
/// window on `regions`: away outside the window and over the top bar's strip, on the display
/// everywhere else (`graph::fades`' idle rule).
#[must_use]
pub fn zone_at(regions: &Regions, size: Size, at: Option<Point>) -> Zone {
    let top = match regions.bar.capture {
        Capture::TopStrip { rows } => rows,
        Capture::BottomStrip { .. } => 0.0,
    };
    match at {
        Some(p) if p.x >= 0.0 && p.x < size.width && p.y >= top && p.y < size.height => Zone::On,
        _ => Zone::Away,
    }
}

/// The pointer's zone as the window's root last saw it, shared between the [`Watch`] that writes
/// it and the app that reads it (on the display until a pointer event says otherwise).
#[derive(Debug, Clone, Default)]
pub struct ZoneCell(Arc<AtomicBool>);

impl ZoneCell {
    /// The zone last written.
    #[must_use]
    pub fn get(&self) -> Zone {
        if self.0.load(Ordering::Relaxed) {
            Zone::Away
        } else {
            Zone::On
        }
    }

    /// Writes `zone`.
    pub fn set(&self, zone: Zone) {
        self.0.store(zone == Zone::Away, Ordering::Relaxed);
    }
}

/// What the watcher knows of the pointer, in window coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pointer {
    /// Where it was last seen: `None` before any pointer event, `Some(None)` outside the window.
    at: Option<Option<Point>>,
    /// A left press made off the top bar is held.
    held: bool,
    /// The zone last published (the fade clock starts on the display).
    published: Zone,
}

/// What one pointer event gives: the zone now, and whether it differs from the one last
/// published.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    /// The zone after the event.
    pub zone: Zone,
    /// It differs from the zone last published ([`Pointer::published`]).
    pub changed: bool,
}

impl Pointer {
    /// After the pointer `event` in a `size` window on `regions` (`cursor`: the shell's
    /// position, read until a move or a leave names one): the zone now and whether it changed
    /// since the last [`Pointer::published`].
    pub fn observe(
        &mut self,
        event: &mouse::Event,
        cursor: Option<Point>,
        regions: &Regions,
        size: Size,
    ) -> Seen {
        match event {
            mouse::Event::CursorMoved { position } => self.at = Some(Some(*position)),
            mouse::Event::CursorLeft => self.at = Some(None),
            _ => {}
        }
        let place = zone_at(regions, size, self.at.unwrap_or(cursor));
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) => self.held = place == Zone::On,
            mouse::Event::ButtonReleased(mouse::Button::Left) => self.held = false,
            _ => {}
        }
        let zone = if self.held { Zone::On } else { place };
        Seen {
            zone,
            changed: zone != self.published,
        }
    }

    /// `zone` was published.
    pub fn published(&mut self, zone: Zone) {
        self.published = zone;
    }
}

/// The window's layers, unchanged — the same tree, layout, drawing, pointer look and overlays —
/// with the pointer's zone kept before they see a pointer event ([`Pointer::observe`]).
pub struct Watch<'a, Message> {
    content: Element<'a, Message>,
    regions: &'static Regions,
    cell: ZoneCell,
    wake: bool,
    on_zone: fn(Zone) -> Message,
}

impl<'a, Message> Watch<'a, Message> {
    /// `content` in a window on `regions`: the zone written to `cell` at every pointer event; a
    /// change published as `on_zone`'s message while `wake` (a band selected, nothing open over
    /// the display).
    pub fn new(
        content: impl Into<Element<'a, Message>>,
        regions: &'static Regions,
        cell: ZoneCell,
        wake: bool,
        on_zone: fn(Zone) -> Message,
    ) -> Self {
        Self {
            content: content.into(),
            regions,
            cell,
            wake,
            on_zone,
        }
    }
}

impl<'a, Message: 'a> From<Watch<'a, Message>> for Element<'a, Message> {
    fn from(watch: Watch<'a, Message>) -> Self {
        Element::new(watch)
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Watch<'_, Message> {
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
        tree::Tag::of::<Pointer>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Pointer::default())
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
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Event::Mouse(e) = event {
            let bounds = layout.bounds();
            let origin = bounds.position() - Point::ORIGIN;
            let e = match *e {
                mouse::Event::CursorMoved { position } => mouse::Event::CursorMoved {
                    position: position - origin,
                },
                e => e,
            };
            let at = cursor.position().map(|p| p - origin);
            let pointer = tree.state.downcast_mut::<Pointer>();
            let seen = pointer.observe(&e, at, self.regions, bounds.size());
            self.cell.set(seen.zone);
            // Not woken, the change is the cell's only: the app reads it when a selection appears
            // or a menu closes, so it is not owed later.
            if seen.changed {
                pointer.published(seen.zone);
                if self.wake {
                    shell.publish((self.on_zone)(seen.zone));
                }
            }
        }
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

#[cfg(test)]
#[path = "watch_tests.rs"]
mod tests;
