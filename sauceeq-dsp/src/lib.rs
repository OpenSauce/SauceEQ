//! SauceEQ DSP: filter sections, cascaded slopes and the analytic magnitude
//! response shared by the UI and the tests.
//!
//! Boundary rules: this crate must never depend on
//! `iced`, `iced_baseview`, `baseview` or `nih_plug` (checked by
//! `tests/boundaries.rs`). Nothing on the audio path may allocate, lock, block
//! or do I/O.
//!
//! Module map: [`units`] and [`band`] are the plain
//! data and unit math everything else builds on; `filter`, `response`,
//! `process` and `analyzer` arrive with their own tasks; [`dynamics`] holds a dynamic band's
//! detector, gain law and smoother interface.

pub mod analyzer;
pub mod band;
pub mod dynamics;
pub mod filter;
pub mod process;
pub mod response;
pub mod units;
