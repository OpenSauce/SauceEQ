//! Parameter ranges and skews, note ↔ frequency math, value parsing and value
//! formatting shared by the UI, the plugin and the tests
//!
//! Every behaviour constant says in a comment what it encodes;
//! provisional values (still UNVERIFIED) say so in the same comment.
//!
//! - [`freq`]: frequency range and its log skew.
//! - [`gain`]: gain range, linear.
//! - [`q`]: Q default and provisional range, log skew.
//! - [`note`]: note ↔ frequency math, A4 = 440 Hz, middle C = C4.
//! - [`parse`]: typed-entry parsing. Values are returned as
//!   parsed; clamping is the caller's job.
//! - [`format`](mod@format): value strings exactly as the readouts show them.
//!
//! Nothing here allocates except the `format` functions and the `parse`
//! functions (which build a normalised copy of the input); both are for the
//! UI / host thread only, never the audio thread.

pub mod format;
pub mod freq;
pub mod gain;
pub mod note;
pub mod parse;
pub mod q;
