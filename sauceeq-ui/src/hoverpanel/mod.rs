//! The bottom strip's two panels — the analyzer panel on the analyzer label and the output
//! panel on the output value: when each shows and how opaque it is.
//!
//! **A click opens, a click closes:** a click on a value opens its panel and a second click closes
//! it; resting the pointer on a value opens nothing and moving away closes nothing — an open
//! panel stays until its value is clicked again or the other value is clicked. A user-approved
//! choice (the measured panels open on hover). The fades keep the measured
//! lengths ([`constants`]); using them on a click is ours. The module keeps its
//! name (`hoverpanel`) until a separate rename.
//!
//! The pure machine ([`HoverPanels`], in `machine.rs`, which states the rules): [`Event`]s — a
//! click on a value, a frame — each with its `Instant`, in; [`HoverPanels::shown`] (α, `None` =
//! nothing drawn), [`HoverPanels::phase`] (whether it is drawn and live, [`Phase`]),
//! [`HoverPanels::sticky`] and [`HoverPanels::animating`] out. The iced layer that draws the
//! panels (empty frames until parts C / D) and captures what lands on a live one, and [`Hover`],
//! the state `SauceApp` owns, are in [`layer`] (part B); the values' clicks come from the bars
//! (`bar::on_mouse`), [`Event::Tick`] from `SauceApp`'s frames while [`HoverPanels::animating`].
//! A right press on a value is no event here (the bar captures it as today).
//!
//! Every rule beyond the fade lengths is INFERRED (the approach note's §1 marks each) or the
//! user's; a capture can flip an inferred one, and its test names the rule.

pub mod constants;
pub mod layer;
mod machine;
#[cfg(test)]
mod tests;

pub use layer::Hover;
pub use machine::{Event, HoverPanels, Phase, Which};
