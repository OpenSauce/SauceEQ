//! The overlay stack as pure state: what is open, where it goes, and
//! how hover, clicks and Escape open, pin and dismiss it.
//!
//! No widget, renderer, event or runtime type appears here; only iced's plain
//! geometry values ([`Point`], [`Rectangle`], [`Size`]). The iced side
//! ([`super::widget::OverlayHost`]) turns window events into [`OverlayEvent`]s,
//! the owner feeds them to [`on_event`], and the host draws the entries at
//! [`OverlayStack::placement`]. Everything is testable by event sequences.
//!
//! Rows served (mechanism half only): the analyzer and output panels (hover popup, click
//! = sticky, click again hides), the parameter box (anchored above a node, flipped below
//! near the top edge, pointer on the node x), the menus (menus and their
//! submenus open beside their anchor and stay inside the window), the tooltips
//! (tooltips below the control, always on top).

use iced::{Point, Rectangle, Size};

use super::constants::{
    HOVER_OPEN_DELAY_MS_PLACEHOLDER, POINTER_EDGE_INSET, WINDOW_MARGIN_PLACEHOLDER,
};

/// Identifies one overlay. Owners choose the values; one id is open at most once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OverlayId(pub u32);

/// What an overlay is. Only [`OverlayKind::Tooltip`] changes stack behaviour
/// (always on top, never hit by clicks); the rest label the entry for owners.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayKind {
    /// The floating band panel.
    Panel,
    /// The EQ parameter display beside a node.
    ParamBox,
    /// A light OS-style menu.
    Menu,
    /// A panel that pops up from a bottom-strip button.
    HoverPanel,
    /// A light tooltip.
    Tooltip,
}

/// Where an overlay is attached.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Anchor {
    /// A point, e.g. the click position of a context menu. A corner of the
    /// overlay sits on the point: top-left for below/right, bottom-left for
    /// above, top-right for left; on the cross axis it moves to the other
    /// side of the point when it would overflow the window (see [`place`]).
    Point(Point),
    /// A rectangle the overlay must not cover: a control, a menu row, a node
    /// with its clearance. Above/below: centred on the rectangle's x centre;
    /// left/right: top edges aligned.
    Rect(Rectangle),
    /// Above a horizontal line: centred on `x`, bottom edge at `y_bottom`.
    /// Same as a zero-height [`Anchor::Rect`] at `y_bottom` with
    /// [`Side::Above`]; flips below the same line.
    Above {
        /// Horizontal centre, logical px.
        x: f32,
        /// Bottom edge of the overlay, logical px.
        y_bottom: f32,
    },
    /// Below a horizontal line: centred on `x`, top edge at `y_top`.
    /// Same as a zero-height [`Anchor::Rect`] at `y_top` with
    /// [`Side::Below`]; flips above the same line.
    Below {
        /// Horizontal centre, logical px.
        x: f32,
        /// Top edge of the overlay, logical px.
        y_top: f32,
    },
}

impl Anchor {
    /// The rectangle the anchor stands for and, for the line anchors, the side
    /// they imply.
    fn resolve(self) -> (Rectangle, Option<Side>) {
        match self {
            Self::Point(p) => (Rectangle::new(p, Size::ZERO), None),
            Self::Rect(r) => (r, None),
            Self::Above { x, y_bottom } => (
                Rectangle::new(Point::new(x, y_bottom), Size::ZERO),
                Some(Side::Above),
            ),
            Self::Below { x, y_top } => (
                Rectangle::new(Point::new(x, y_top), Size::ZERO),
                Some(Side::Below),
            ),
        }
    }
}

/// Which side of its anchor an overlay goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Above the anchor, centred on it horizontally.
    Above,
    /// Below the anchor, centred on it horizontally.
    Below,
    /// Left of the anchor, top-aligned with it.
    Left,
    /// Right of the anchor, top-aligned with it.
    Right,
}

impl Side {
    /// The opposite side.
    #[must_use]
    pub fn flipped(self) -> Self {
        match self {
            Self::Above => Self::Below,
            Self::Below => Self::Above,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    fn is_vertical(self) -> bool {
        matches!(self, Self::Above | Self::Below)
    }
}

/// How an overlay opens and goes away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    /// Opens on hover of its trigger after [`HOVER_OPEN_DELAY_MS_PLACEHOLDER`]
    /// and closes when the pointer leaves trigger and overlay.
    pub hover_popup: bool,
    /// Pinned open by a click on the trigger; hover-leave no longer closes it.
    /// Runtime state, toggled by [`OverlayEvent::TriggerClick`].
    pub sticky: bool,
    /// A press outside it closes it (and is consumed).
    pub dismiss_on_outside_click: bool,
    /// Escape closes it.
    pub dismiss_on_escape: bool,
}

impl Policy {
    /// OS-style menu: closed by an outside click or Escape.
    pub const MENU: Self = Self {
        hover_popup: false,
        sticky: false,
        dismiss_on_outside_click: true,
        dismiss_on_escape: true,
    };
    /// Tooltip: its owner opens and closes it; clicks pass through.
    pub const TOOLTIP: Self = Self {
        hover_popup: false,
        sticky: false,
        dismiss_on_outside_click: false,
        dismiss_on_escape: false,
    };
    /// Bottom-strip hover panel. Whether an outside click or
    /// Escape also closes a sticky panel is UNVERIFIED (checklist E41); until
    /// then only the trigger click and hover-leave close it, as the manual
    /// describes.
    pub const HOVER_PANEL: Self = Self {
        hover_popup: true,
        sticky: false,
        dismiss_on_outside_click: false,
        dismiss_on_escape: false,
    };
    /// Shown and hidden only by its owner (band panel, parameter display).
    pub const OWNER: Self = Self {
        hover_popup: false,
        sticky: false,
        dismiss_on_outside_click: false,
        dismiss_on_escape: false,
    };
}

/// One open overlay.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlayEntry {
    /// Identity.
    pub id: OverlayId,
    /// What it is.
    pub kind: OverlayKind,
    /// Where it is attached.
    pub anchor: Anchor,
    /// Preferred side for [`Anchor::Point`] / [`Anchor::Rect`] (the line
    /// anchors imply their own side). Not in the task design's field list;
    /// needed because a rectangle anchor alone does not say which side.
    pub prefer: Side,
    /// Open/close behaviour.
    pub policy: Policy,
    /// Laid-out size in logical px. Owners may seed it; the host reports the
    /// measured size with [`OverlayEvent::Measured`].
    pub size: Size,
}

/// Result of [`place`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// Final rectangle, inside the window (less the margin) whenever it fits.
    pub rect: Rectangle,
    /// The overlay went to the side opposite the preferred one.
    pub flipped: bool,
    /// Side it ended up on.
    pub side: Side,
    /// For above/below placements: x of the pointer that aims at the anchor,
    /// the anchor's centre x kept at least [`POINTER_EDGE_INSET`] inside the
    /// rectangle. `None` for left/right placements.
    pub pointer_x: Option<f32>,
}

/// Places an overlay of `size` at `anchor` inside `window`, preferring
/// `prefer` (ignored for [`Anchor::Above`] / [`Anchor::Below`], which imply
/// their side).
///
/// Rule: put it on the preferred side; when that side has less room than the
/// overlay needs (window edge minus [`WINDOW_MARGIN_PLACEHOLDER`]) and the
/// opposite side has more, flip. Then clamp along both axes into the window
/// less the margin (an overlay larger than the window keeps its top-left
/// corner at the margin). The pointer stays on the anchor's x.
#[must_use]
pub fn place(anchor: Anchor, size: Size, window: Size, prefer: Side) -> Placement {
    let (a, implied) = anchor.resolve();
    let prefer = implied.unwrap_or(prefer);
    let m = WINDOW_MARGIN_PLACEHOLDER;

    let room = |side: Side| match side {
        Side::Above => a.y - m,
        Side::Below => window.height - m - (a.y + a.height),
        Side::Left => a.x - m,
        Side::Right => window.width - m - (a.x + a.width),
    };
    let need = |side: Side| {
        if side.is_vertical() {
            size.height
        } else {
            size.width
        }
    };
    let side = if room(prefer) >= need(prefer) || room(prefer.flipped()) <= room(prefer) {
        prefer
    } else {
        prefer.flipped()
    };

    let is_point = matches!(anchor, Anchor::Point(_));
    let centre_x = a.x + a.width / 2.0;
    let (mut x, mut y) = match side {
        Side::Above if is_point => (a.x, a.y - size.height),
        Side::Below if is_point => (a.x, a.y),
        Side::Above => (centre_x - size.width / 2.0, a.y - size.height),
        Side::Below => (centre_x - size.width / 2.0, a.y + a.height),
        Side::Left => (a.x - size.width, a.y),
        Side::Right => (a.x + a.width, a.y),
    };
    if is_point {
        // A menu at a point keeps a corner on the point: on the cross axis it
        // also moves to the other side of the point when it would overflow.
        if side.is_vertical() && x + size.width > window.width - m && a.x - size.width >= m {
            x = a.x - size.width;
        }
        if !side.is_vertical() && y + size.height > window.height - m && a.y - size.height >= m {
            y = a.y - size.height;
        }
    }
    let clamp = |v: f32, len: f32, total: f32| v.min(total - m - len).max(m);
    let rect = Rectangle {
        x: clamp(x, size.width, window.width),
        y: clamp(y, size.height, window.height),
        width: size.width,
        height: size.height,
    };
    let pointer_x = (side.is_vertical() && !is_point).then(|| {
        let lo = rect.x + POINTER_EDGE_INSET;
        let hi = rect.x + rect.width - POINTER_EDGE_INSET;
        if lo <= hi {
            centre_x.clamp(lo, hi)
        } else {
            rect.x + rect.width / 2.0
        }
    });
    Placement {
        rect,
        flipped: side != prefer,
        side,
        pointer_x,
    }
}

/// Why an entry closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseReason {
    /// The pointer left the trigger and the popup of a non-sticky hover panel.
    HoverLeave,
    /// The trigger was clicked while its panel was sticky.
    TriggerClick,
    /// A press outside a dismissable entry.
    OutsideClick,
    /// Escape.
    Escape,
    /// The owner closed it ([`OverlayStack::close`]).
    Owner,
}

/// Input to [`on_event`]. Times are monotonic milliseconds from any origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OverlayEvent {
    /// The pointer entered a hover-popup trigger. `popup` is the entry to open
    /// (its `policy.hover_popup` should be set).
    TriggerEnter {
        /// Entry the trigger opens.
        popup: OverlayEntry,
        /// Event time.
        now_ms: u64,
    },
    /// The pointer left the trigger of `id`.
    TriggerLeave {
        /// Entry the trigger opens.
        id: OverlayId,
        /// Event time.
        now_ms: u64,
    },
    /// The trigger was clicked (press + release on it).
    TriggerClick {
        /// Entry the trigger opens.
        popup: OverlayEntry,
        /// Event time.
        now_ms: u64,
    },
    /// The pointer moved (logical px, window coordinates).
    PointerMoved {
        /// Pointer position.
        pos: Point,
        /// Event time.
        now_ms: u64,
    },
    /// Time passed (redraw at a requested deadline).
    Tick {
        /// Event time.
        now_ms: u64,
    },
    /// A mouse button went down at `pos`.
    Press {
        /// Pointer position.
        pos: Point,
    },
    /// Escape was pressed.
    Escape,
    /// The window's logical size changed.
    Resized(Size),
    /// The host laid an entry out at `size`.
    Measured {
        /// Entry.
        id: OverlayId,
        /// Laid-out size, logical px.
        size: Size,
    },
}

/// What [`on_event`] did, for the owner to react to (and the host to decide
/// whether the window event is consumed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayAction {
    /// An entry opened (it is now the topmost of its layer).
    Opened(OverlayId),
    /// An entry closed.
    Closed {
        /// Entry.
        id: OverlayId,
        /// Why.
        reason: CloseReason,
    },
    /// A hover panel was pinned or unpinned.
    StickyChanged {
        /// Entry.
        id: OverlayId,
        /// New state.
        sticky: bool,
    },
    /// The window event that caused this is consumed: an outside click or
    /// Escape that dismissed something does not reach what is underneath
    /// (OS menu behaviour).
    Consume,
}

/// Hover-popup tracking: at most one trigger is under the pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Hover {
    /// Entry the hovered trigger opens.
    popup: OverlayEntry,
    /// When the pointer entered the trigger.
    since_ms: u64,
    /// After a click closed the panel, hovering does not reopen it until the
    /// pointer leaves the trigger. UNVERIFIED (E41); without it the panel
    /// would reopen under the pointer right after "click again hides".
    suppressed: bool,
}

/// The open overlays, bottom to top in insertion order (tooltips always drawn
/// and hit above everything else, [`OverlayStack::z_order`]).
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayStack {
    /// Open entries in insertion order.
    pub entries: Vec<OverlayEntry>,
    /// Logical window size the entries are placed in. Not in the task
    /// design's field list: outside-click hit-testing needs placements, and
    /// placements need the window.
    pub window: Size,
    /// Trigger currently under the pointer, if any.
    hover: Option<Hover>,
    /// Last pointer position seen, for "left the trigger but is over the popup".
    pointer: Option<Point>,
}

impl OverlayStack {
    /// An empty stack for a window of `window` logical px.
    #[must_use]
    pub fn new(window: Size) -> Self {
        Self {
            entries: Vec::new(),
            window,
            hover: None,
            pointer: None,
        }
    }

    /// Opens `entry` on top of its layer. An entry with the same id is
    /// replaced (and moves to the top).
    pub fn open(&mut self, entry: OverlayEntry) {
        self.entries.retain(|e| e.id != entry.id);
        self.entries.push(entry);
    }

    /// Closes `id`. Returns whether it was open.
    pub fn close(&mut self, id: OverlayId) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.id != id);
        before != self.entries.len()
    }

    /// The entry `id`, if open.
    #[must_use]
    pub fn get(&self, id: OverlayId) -> Option<&OverlayEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// Whether `id` is open.
    #[must_use]
    pub fn is_open(&self, id: OverlayId) -> bool {
        self.get(id).is_some()
    }

    /// Entries bottom to top: every non-tooltip in insertion order, then every
    /// tooltip in insertion order (tooltips are always on top).
    #[must_use]
    pub fn z_order(&self) -> Vec<&OverlayEntry> {
        let (tips, rest): (Vec<_>, Vec<_>) = self
            .entries
            .iter()
            .partition(|e| e.kind == OverlayKind::Tooltip);
        rest.into_iter().chain(tips).collect()
    }

    /// Where `id` goes in the current window.
    #[must_use]
    pub fn placement(&self, id: OverlayId) -> Option<Placement> {
        self.get(id)
            .map(|e| place(e.anchor, e.size, self.window, e.prefer))
    }

    /// Topmost entry under `pos`, tooltips excluded (they never take clicks).
    #[must_use]
    pub fn hit(&self, pos: Point) -> Option<OverlayId> {
        self.z_order()
            .into_iter()
            .rev()
            .filter(|e| e.kind != OverlayKind::Tooltip)
            .find(|e| {
                place(e.anchor, e.size, self.window, e.prefer)
                    .rect
                    .contains(pos)
            })
            .map(|e| e.id)
    }

    /// The earliest time a [`OverlayEvent::Tick`] can change something (a
    /// pending hover open), so the host can request a redraw then.
    #[must_use]
    pub fn next_deadline_ms(&self) -> Option<u64> {
        self.hover
            .filter(|h| !h.suppressed && !self.is_open(h.popup.id))
            .map(|h| h.since_ms + HOVER_OPEN_DELAY_MS_PLACEHOLDER)
    }

    /// Whether pointer motion can change the stack (a trigger is hovered or a
    /// hover popup is open), so the host only reports motion when it matters.
    #[must_use]
    pub fn wants_pointer(&self) -> bool {
        self.hover.is_some() || self.entries.iter().any(|e| e.policy.hover_popup)
    }

    fn set_sticky(&mut self, id: OverlayId, sticky: bool) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
            e.policy.sticky = sticky;
        }
    }

    fn pointer_over(&self, id: OverlayId) -> bool {
        match (self.pointer, self.placement(id)) {
            (Some(p), Some(pl)) => pl.rect.contains(p),
            _ => false,
        }
    }

    /// Opens the hovered trigger's popup once the delay has passed.
    fn open_if_due(&mut self, now_ms: u64, out: &mut Vec<OverlayAction>) {
        if let Some(due) = self.next_deadline_ms()
            && now_ms >= due
            && let Some(h) = self.hover
        {
            let mut popup = h.popup;
            popup.policy.sticky = false;
            self.open(popup);
            out.push(OverlayAction::Opened(popup.id));
        }
    }

    /// Closes every open, non-sticky hover popup whose trigger is not hovered
    /// and which the pointer is not over.
    fn close_left_popups(&mut self, out: &mut Vec<OverlayAction>) {
        let hovered = self.hover.map(|h| h.popup.id);
        let leaving: Vec<OverlayId> = self
            .entries
            .iter()
            .filter(|e| e.policy.hover_popup && !e.policy.sticky && Some(e.id) != hovered)
            .map(|e| e.id)
            .filter(|&id| !self.pointer_over(id))
            .collect();
        for id in leaving {
            self.close(id);
            out.push(OverlayAction::Closed {
                id,
                reason: CloseReason::HoverLeave,
            });
        }
    }
}

/// Applies `event` to `stack` and reports what changed.
///
/// - Hover popups: entering a trigger opens its popup after
///   [`HOVER_OPEN_DELAY_MS_PLACEHOLDER`] (on the first `TriggerEnter`,
///   `PointerMoved` or `Tick` at or past the deadline); leaving the trigger
///   closes it unless it is sticky or the pointer moved onto the popup (then it
///   closes when the pointer leaves the popup). Moving onto the popup keeping
///   it open is UNVERIFIED (E41); a hover panel whose controls cannot be
///   reached would be unusable.
/// - Clicking the trigger: closed → open and sticky; open → sticky; sticky →
///   closed ("make the output options panel 'sticky' by clicking the output
///   button once. Click it again to hide the panel", the manual).
/// - `Press` outside: walking from the top down (tooltips skipped), the first
///   entry under the pointer stops the walk; the first dismissable entry not
///   under it is closed and the press consumed. One entry per press.
/// - `Escape`: closes the topmost entry with `dismiss_on_escape`, consumed.
#[must_use]
pub fn on_event(stack: &mut OverlayStack, event: OverlayEvent) -> Vec<OverlayAction> {
    let mut out = Vec::new();
    match event {
        OverlayEvent::TriggerEnter { popup, now_ms } => {
            let same = stack.hover.is_some_and(|h| h.popup.id == popup.id);
            if !same {
                stack.hover = Some(Hover {
                    popup,
                    since_ms: now_ms,
                    suppressed: false,
                });
            }
            stack.open_if_due(now_ms, &mut out);
        }
        OverlayEvent::TriggerLeave { id, .. } => {
            if stack.hover.is_some_and(|h| h.popup.id == id) {
                stack.hover = None;
            }
            stack.close_left_popups(&mut out);
        }
        OverlayEvent::TriggerClick { popup, now_ms } => {
            let id = popup.id;
            match stack.get(id).map(|e| e.policy.sticky) {
                Some(true) => {
                    stack.close(id);
                    out.push(OverlayAction::Closed {
                        id,
                        reason: CloseReason::TriggerClick,
                    });
                    stack.hover = Some(Hover {
                        popup,
                        since_ms: now_ms,
                        suppressed: true,
                    });
                }
                Some(false) => {
                    stack.set_sticky(id, true);
                    out.push(OverlayAction::StickyChanged { id, sticky: true });
                }
                None => {
                    let mut entry = popup;
                    entry.policy.sticky = true;
                    stack.open(entry);
                    out.push(OverlayAction::Opened(id));
                    out.push(OverlayAction::StickyChanged { id, sticky: true });
                }
            }
        }
        OverlayEvent::PointerMoved { pos, now_ms } => {
            stack.pointer = Some(pos);
            stack.open_if_due(now_ms, &mut out);
            stack.close_left_popups(&mut out);
        }
        OverlayEvent::Tick { now_ms } => stack.open_if_due(now_ms, &mut out),
        OverlayEvent::Press { pos } => {
            let window = stack.window;
            let target = stack
                .z_order()
                .into_iter()
                .rev()
                .filter(|e| e.kind != OverlayKind::Tooltip)
                .find_map(|e| {
                    if place(e.anchor, e.size, window, e.prefer).rect.contains(pos) {
                        Some(None)
                    } else if e.policy.dismiss_on_outside_click {
                        Some(Some(e.id))
                    } else {
                        None
                    }
                })
                .flatten();
            if let Some(id) = target {
                stack.close(id);
                out.push(OverlayAction::Closed {
                    id,
                    reason: CloseReason::OutsideClick,
                });
                out.push(OverlayAction::Consume);
            }
        }
        OverlayEvent::Escape => {
            let target = stack
                .z_order()
                .into_iter()
                .rev()
                .find(|e| e.policy.dismiss_on_escape)
                .map(|e| e.id);
            if let Some(id) = target {
                stack.close(id);
                out.push(OverlayAction::Closed {
                    id,
                    reason: CloseReason::Escape,
                });
                out.push(OverlayAction::Consume);
            }
        }
        OverlayEvent::Resized(size) => stack.window = size,
        OverlayEvent::Measured { id, size } => {
            if let Some(e) = stack.entries.iter_mut().find(|e| e.id == id) {
                e.size = size;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Size = Size::new(1200.0, 720.0);
    const M: f32 = WINDOW_MARGIN_PLACEHOLDER;
    const D: u64 = HOVER_OPEN_DELAY_MS_PLACEHOLDER;

    fn entry(id: u32, kind: OverlayKind, policy: Policy) -> OverlayEntry {
        OverlayEntry {
            id: OverlayId(id),
            kind,
            anchor: Anchor::Rect(Rectangle::new(
                Point::new(100.0 * id as f32, 100.0),
                Size::new(20.0, 20.0),
            )),
            prefer: Side::Below,
            policy,
            size: Size::new(50.0, 40.0),
        }
    }

    /// Analyzer panel above the analyzer label's button, as the bar task will open it.
    fn analyzer_panel() -> OverlayEntry {
        OverlayEntry {
            id: OverlayId(7),
            kind: OverlayKind::HoverPanel,
            anchor: Anchor::Rect(Rectangle::new(
                Point::new(800.0, 690.0),
                Size::new(150.0, 24.0),
            )),
            prefer: Side::Above,
            policy: Policy::HOVER_PANEL,
            size: Size::new(300.0, 200.0),
        }
    }

    // ---- place ---------------------------------------------------------

    #[test]
    fn place_flips_above_to_below_near_top() {
        // Parameter box: preferred above the node, no room → below.
        let size = Size::new(142.0, 60.0);
        let roomy = place(
            Anchor::Above {
                x: 600.0,
                y_bottom: 300.0,
            },
            size,
            WINDOW,
            Side::Below,
        );
        assert_eq!(roomy.side, Side::Above, "line anchor implies its side");
        assert!(!roomy.flipped);
        assert_eq!(roomy.rect, Rectangle::new(Point::new(529.0, 240.0), size));

        let near_top = place(
            Anchor::Rect(Rectangle::new(
                Point::new(600.0, 20.0),
                Size::new(0.0, 34.0),
            )),
            size,
            WINDOW,
            Side::Above,
        );
        assert!(near_top.flipped);
        assert_eq!(near_top.side, Side::Below);
        assert_eq!(near_top.rect.y, 54.0, "top edge on the rect's bottom");
        assert_eq!(near_top.rect.x, 529.0);

        let line = place(
            Anchor::Above {
                x: 600.0,
                y_bottom: 30.0,
            },
            size,
            WINDOW,
            Side::Above,
        );
        assert!(line.flipped);
        assert_eq!(line.rect.y, 30.0, "line anchors flip across the same line");
    }

    #[test]
    fn place_keeps_preferred_side_when_neither_side_fits_better() {
        // Taller than the window: the preferred side has at least as much room.
        let size = Size::new(100.0, 900.0);
        let p = place(
            Anchor::Point(Point::new(50.0, 360.0)),
            size,
            WINDOW,
            Side::Below,
        );
        assert!(!p.flipped);
        assert_eq!(p.rect.y, M, "oversized: top-left at the margin");
    }

    #[test]
    fn place_clamps_horizontally_at_both_edges_pointer_stays_on_anchor() {
        let size = Size::new(142.0, 60.0);
        let left = place(
            Anchor::Above {
                x: 20.0,
                y_bottom: 400.0,
            },
            size,
            WINDOW,
            Side::Above,
        );
        assert_eq!(left.rect.x, M);
        assert_eq!(left.pointer_x, Some(20.0), "pointer still aims at the node");

        let right = place(
            Anchor::Below {
                x: 1150.0,
                y_top: 400.0,
            },
            size,
            WINDOW,
            Side::Below,
        );
        assert_eq!(right.rect.x + right.rect.width, WINDOW.width - M);
        assert_eq!(right.pointer_x, Some(1150.0));

        // At the very edge the pointer stops short of the rounded corner.
        let corner = place(
            Anchor::Above {
                x: 1.0,
                y_bottom: 400.0,
            },
            size,
            WINDOW,
            Side::Above,
        );
        assert_eq!(corner.pointer_x, Some(M + POINTER_EDGE_INSET));
    }

    #[test]
    fn place_point_menus_flip_left_and_up_at_the_far_edges() {
        let size = Size::new(136.0, 154.0);
        let p = place(
            Anchor::Point(Point::new(1150.0, 700.0)),
            size,
            WINDOW,
            Side::Right,
        );
        assert_eq!(p.side, Side::Left);
        assert_eq!(p.rect.x, 1150.0 - 136.0);
        assert_eq!(p.pointer_x, None);
        // Cross axis: the bottom edge moves onto the point instead of clamping.
        assert_eq!(p.rect.y, 700.0 - 154.0);

        let below = place(
            Anchor::Point(Point::new(300.0, 650.0)),
            size,
            WINDOW,
            Side::Below,
        );
        assert_eq!(below.side, Side::Above);
        assert_eq!(below.rect.y, 650.0 - 154.0);
        assert_eq!(below.rect.x, 300.0, "left edge on the point");
        assert_eq!(below.pointer_x, None);

        let right_edge = place(
            Anchor::Point(Point::new(1150.0, 100.0)),
            size,
            WINDOW,
            Side::Below,
        );
        assert_eq!(right_edge.rect.x, 1150.0 - 136.0, "right edge on the point");
        assert_eq!(right_edge.rect.y, 100.0);
    }

    // ---- hover popups -------------------------------

    #[test]
    fn analyzer_hover_opens_after_delay_and_closes_on_leave() {
        let panel = analyzer_panel();
        let id = panel.id;
        let mut s = OverlayStack::new(WINDOW);
        let a = on_event(
            &mut s,
            OverlayEvent::TriggerEnter {
                popup: panel,
                now_ms: 1000,
            },
        );
        if D > 0 {
            assert!(a.is_empty());
            assert!(!s.is_open(id));
            assert_eq!(s.next_deadline_ms(), Some(1000 + D));
            assert!(
                on_event(
                    &mut s,
                    OverlayEvent::Tick {
                        now_ms: 1000 + D - 1
                    }
                )
                .is_empty()
            );
            let a = on_event(&mut s, OverlayEvent::Tick { now_ms: 1000 + D });
            assert_eq!(a, vec![OverlayAction::Opened(id)]);
        } else {
            assert_eq!(a, vec![OverlayAction::Opened(id)]);
        }
        assert!(s.is_open(id));
        assert_eq!(s.next_deadline_ms(), None);

        let a = on_event(&mut s, OverlayEvent::TriggerLeave { id, now_ms: 2000 });
        assert_eq!(
            a,
            vec![OverlayAction::Closed {
                id,
                reason: CloseReason::HoverLeave
            }]
        );
        assert!(!s.is_open(id));
    }

    #[test]
    fn output_leave_before_delay_cancels() {
        let panel = analyzer_panel();
        let mut s = OverlayStack::new(WINDOW);
        let _ = on_event(
            &mut s,
            OverlayEvent::TriggerEnter {
                popup: panel,
                now_ms: 0,
            },
        );
        let _ = on_event(
            &mut s,
            OverlayEvent::TriggerLeave {
                id: panel.id,
                now_ms: 0,
            },
        );
        assert!(on_event(&mut s, OverlayEvent::Tick { now_ms: D + 1000 }).is_empty());
        assert!(!s.is_open(panel.id));
    }

    #[test]
    fn hover_panel_stays_open_while_pointer_is_on_it() {
        let panel = analyzer_panel();
        let id = panel.id;
        let mut s = OverlayStack::new(WINDOW);
        let _ = on_event(
            &mut s,
            OverlayEvent::TriggerEnter {
                popup: panel,
                now_ms: 0,
            },
        );
        let _ = on_event(&mut s, OverlayEvent::Tick { now_ms: D });
        let rect = s.placement(id).expect("open").rect;
        let inside = Point::new(rect.x + 10.0, rect.y + 10.0);
        let _ = on_event(
            &mut s,
            OverlayEvent::PointerMoved {
                pos: inside,
                now_ms: D + 1,
            },
        );
        assert!(on_event(&mut s, OverlayEvent::TriggerLeave { id, now_ms: D + 2 }).is_empty());
        assert!(s.is_open(id));
        let a = on_event(
            &mut s,
            OverlayEvent::PointerMoved {
                pos: Point::new(10.0, 10.0),
                now_ms: D + 3,
            },
        );
        assert_eq!(
            a,
            vec![OverlayAction::Closed {
                id,
                reason: CloseReason::HoverLeave
            }]
        );
    }

    #[test]
    fn analyzer_click_makes_sticky_second_click_closes() {
        let panel = analyzer_panel();
        let id = panel.id;
        let mut s = OverlayStack::new(WINDOW);
        let _ = on_event(
            &mut s,
            OverlayEvent::TriggerEnter {
                popup: panel,
                now_ms: 0,
            },
        );
        let _ = on_event(&mut s, OverlayEvent::Tick { now_ms: D });
        assert!(s.is_open(id));

        // First click: sticky.
        let a = on_event(
            &mut s,
            OverlayEvent::TriggerClick {
                popup: panel,
                now_ms: D + 10,
            },
        );
        assert_eq!(a, vec![OverlayAction::StickyChanged { id, sticky: true }]);
        // Leaving no longer closes it.
        let away = Point::new(10.0, 10.0);
        assert!(on_event(&mut s, OverlayEvent::TriggerLeave { id, now_ms: D + 20 }).is_empty());
        assert!(
            on_event(
                &mut s,
                OverlayEvent::PointerMoved {
                    pos: away,
                    now_ms: D + 30
                }
            )
            .is_empty()
        );
        assert!(s.get(id).expect("open").policy.sticky);

        // Back on the trigger, second click: hidden, and hovering does not reopen it.
        let _ = on_event(
            &mut s,
            OverlayEvent::TriggerEnter {
                popup: panel,
                now_ms: D + 40,
            },
        );
        let a = on_event(
            &mut s,
            OverlayEvent::TriggerClick {
                popup: panel,
                now_ms: D + 50,
            },
        );
        assert_eq!(
            a,
            vec![OverlayAction::Closed {
                id,
                reason: CloseReason::TriggerClick
            }]
        );
        assert!(
            on_event(
                &mut s,
                OverlayEvent::Tick {
                    now_ms: D * 10 + 1000
                }
            )
            .is_empty()
        );
        assert!(!s.is_open(id));
        // Leave and re-enter: hover works again.
        let _ = on_event(&mut s, OverlayEvent::TriggerLeave { id, now_ms: 5000 });
        let _ = on_event(
            &mut s,
            OverlayEvent::TriggerEnter {
                popup: panel,
                now_ms: 5000,
            },
        );
        let _ = on_event(&mut s, OverlayEvent::Tick { now_ms: 5000 + D });
        assert!(s.is_open(id));
        assert!(!s.get(id).expect("open").policy.sticky);
    }

    #[test]
    fn output_click_on_closed_trigger_opens_sticky_at_once() {
        let panel = analyzer_panel();
        let id = panel.id;
        let mut s = OverlayStack::new(WINDOW);
        let a = on_event(
            &mut s,
            OverlayEvent::TriggerClick {
                popup: panel,
                now_ms: 0,
            },
        );
        assert_eq!(
            a,
            vec![
                OverlayAction::Opened(id),
                OverlayAction::StickyChanged { id, sticky: true }
            ]
        );
        assert!(s.get(id).expect("open").policy.sticky);
    }

    // ---- dismissal and z-order -----------------------------------------

    #[test]
    fn outside_click_dismisses_only_dismissable_topmost_first() {
        let mut s = OverlayStack::new(WINDOW);
        let panel = entry(1, OverlayKind::Panel, Policy::OWNER);
        let menu_a = entry(2, OverlayKind::Menu, Policy::MENU);
        let menu_b = entry(3, OverlayKind::Menu, Policy::MENU);
        let tip = entry(4, OverlayKind::Tooltip, Policy::TOOLTIP);
        for e in [panel, menu_a, tip, menu_b] {
            s.open(e);
        }
        let nowhere = Point::new(1000.0, 600.0);

        let a = on_event(&mut s, OverlayEvent::Press { pos: nowhere });
        assert_eq!(
            a,
            vec![
                OverlayAction::Closed {
                    id: menu_b.id,
                    reason: CloseReason::OutsideClick
                },
                OverlayAction::Consume
            ]
        );
        let a = on_event(&mut s, OverlayEvent::Press { pos: nowhere });
        assert_eq!(
            a[0],
            OverlayAction::Closed {
                id: menu_a.id,
                reason: CloseReason::OutsideClick
            }
        );
        // Only the panel (owner policy) and the tooltip remain: nothing to dismiss.
        assert!(on_event(&mut s, OverlayEvent::Press { pos: nowhere }).is_empty());
        assert!(s.is_open(panel.id) && s.is_open(tip.id));
    }

    #[test]
    fn press_inside_an_entry_dismisses_nothing() {
        let mut s = OverlayStack::new(WINDOW);
        let menu = entry(2, OverlayKind::Menu, Policy::MENU);
        s.open(menu);
        let r = s.placement(menu.id).expect("open").rect;
        let inside = Point::new(r.x + 1.0, r.y + 1.0);
        assert!(on_event(&mut s, OverlayEvent::Press { pos: inside }).is_empty());
        assert_eq!(s.hit(inside), Some(menu.id));
        // A press on a non-dismissable entry above a menu also stops the walk.
        let mut panel = entry(5, OverlayKind::Panel, Policy::OWNER);
        panel.anchor = menu.anchor;
        s.open(panel);
        assert!(on_event(&mut s, OverlayEvent::Press { pos: inside }).is_empty());
        assert!(s.is_open(menu.id));
    }

    #[test]
    fn escape_dismisses_only_dismissable_topmost_first() {
        let mut s = OverlayStack::new(WINDOW);
        let menu_a = entry(2, OverlayKind::Menu, Policy::MENU);
        let hover = analyzer_panel();
        let menu_b = entry(3, OverlayKind::Menu, Policy::MENU);
        for e in [menu_a, menu_b, hover] {
            s.open(e);
        }
        let a = on_event(&mut s, OverlayEvent::Escape);
        assert_eq!(
            a,
            vec![
                OverlayAction::Closed {
                    id: menu_b.id,
                    reason: CloseReason::Escape
                },
                OverlayAction::Consume
            ]
        );
        let _ = on_event(&mut s, OverlayEvent::Escape);
        assert!(!s.is_open(menu_a.id));
        assert!(on_event(&mut s, OverlayEvent::Escape).is_empty());
        assert!(s.is_open(hover.id));
    }

    #[test]
    fn tooltips_are_always_above_menus() {
        let mut s = OverlayStack::new(WINDOW);
        let tip = entry(1, OverlayKind::Tooltip, Policy::TOOLTIP);
        let menu = entry(2, OverlayKind::Menu, Policy::MENU);
        let panel = entry(3, OverlayKind::Panel, Policy::OWNER);
        for e in [tip, menu, panel] {
            s.open(e);
        }
        let ids: Vec<u32> = s.z_order().iter().map(|e| e.id.0).collect();
        assert_eq!(ids, vec![2, 3, 1]);
        // Reopening moves an entry to the top of its layer only.
        s.open(menu);
        let ids: Vec<u32> = s.z_order().iter().map(|e| e.id.0).collect();
        assert_eq!(ids, vec![3, 2, 1]);
        // Tooltips never take a click even where they overlap.
        let mut over = tip;
        over.anchor = menu.anchor;
        s.open(over);
        let r = s.placement(menu.id).expect("open").rect;
        assert_eq!(s.hit(Point::new(r.x + 1.0, r.y + 1.0)), Some(menu.id));
    }

    #[test]
    fn measured_and_resized_update_placement_inputs() {
        let mut s = OverlayStack::new(WINDOW);
        let menu = entry(2, OverlayKind::Menu, Policy::MENU);
        s.open(menu);
        let size = Size::new(10.0, 10.0);
        let _ = on_event(&mut s, OverlayEvent::Measured { id: menu.id, size });
        assert_eq!(s.get(menu.id).expect("open").size, size);
        let _ = on_event(&mut s, OverlayEvent::Resized(Size::new(600.0, 400.0)));
        assert_eq!(s.window, Size::new(600.0, 400.0));
    }
}
