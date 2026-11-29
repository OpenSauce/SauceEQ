//! Overlay manager: one stack for panels, boxes, menus and tooltips — open,
//! anchor, flip/clamp, dismiss on outside click or Escape.
//!
//! - [`manager`]: pure state and rules ([`OverlayStack`], [`place`],
//!   [`on_event`]), tested by event sequences.
//! - [`widget`]: [`OverlayHost`], the iced widget that draws a base element
//!   and the stack's entries above it and reports window events back.
//! - [`constants`]: timing and margin constants with their matrix rows.

pub mod constants;
pub mod manager;
pub mod widget;

pub use manager::{
    Anchor, CloseReason, OverlayAction, OverlayEntry, OverlayEvent, OverlayId, OverlayKind,
    OverlayStack, Placement, Policy, Side, on_event, place,
};
pub use widget::OverlayHost;
