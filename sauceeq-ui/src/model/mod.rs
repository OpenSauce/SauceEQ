//! The UI's own state model: band
//! slots, selection, hover target, zoom, the active band and the undo stack.
//! Pure data and pure transitions, no iced types; every change that must
//! reach the host goes through [`apply::apply_snapshot_through`] or an
//! explicit begin/set/end on the [`ParamBackend`](crate::backend::ParamBackend).

pub mod ab;
#[cfg(test)]
mod ab_tests;
pub mod apply;
pub mod selection;
pub mod state;
pub mod undo;

pub use ab::{SlotTransition, slots_equal};
pub use apply::apply_snapshot_through;
pub use selection::Selection;
pub use state::{EqState, Hover};
pub use undo::UndoStack;
