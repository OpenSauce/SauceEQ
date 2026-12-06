//! Knob widget: speed-sensitive drag, arc from the default marker, hover glow,
//! Shift fine, Ctrl+click or double-click reset, wheel, double-click on the value
//! text → entry request.
//!
//! - [`interaction`]: the pure gesture state machine (no iced), tested by
//!   event sequences.
//! - [`constants`]: the one table of rates and angles; every undisclosed
//!   rate is a named `*_PLACEHOLDER` with its open question.
//! - [`widget`]: the iced widget ([`Knob`]) and its pure geometry
//!   (sizes, arcs, look).
//!
//! The band panel and output section compose [`Knob`]; the
//! hover readout is returned as [`KnobOutput::Hover`] for the overlay
//! manager and typed entry as a request for the entry field.

pub mod constants;
pub mod interaction;
pub mod widget;

pub use constants::KnobConstants;
pub use interaction::{KnobAction, KnobEvent, KnobState, Modifiers};
pub use widget::{ArcOrigin, HoverReadout, Knob, KnobGeometry, KnobOutput, KnobSize};
