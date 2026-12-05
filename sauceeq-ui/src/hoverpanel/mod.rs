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
//! panels and captures what lands on a live one, and [`Hover`], the state `SauceApp` owns, are
//! in [`layer`] (part B); the values' clicks come from the bars (`bar::on_mouse`),
//! [`Event::Tick`] from `SauceApp`'s frames while [`HoverPanels::animating`]. A right press on a
//! value is no event here (the bar captures it as today).
//!
//! The drawers' controls ([`controls`]): their press areas, when each acts, and the
//! [`controls::Input`] the layer publishes for them (`Message::Drawer`, handled in
//! `app::analyzer_panel` / `app::output_panel`). Each drawer's inside is drawn by its own file
//! ([`analyzer`], [`output`]) from a look the app builds.
//!
//! Every rule beyond the fade lengths is INFERRED (the approach note's §1 marks each) or the
//! user's; a capture can flip an inferred one, and its test names the rule.

pub mod analyzer;
pub mod constants;
pub mod controls;
pub mod layer;
mod machine;
pub mod output;
#[cfg(test)]
mod tests;

pub use controls::{Control, Input};
pub use layer::Hover;
pub use machine::{Event, HoverPanels, Phase, Which};
