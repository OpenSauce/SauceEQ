//! SauceEQ UI: iced 0.14 widgets (graph canvas, knobs, value entry, menus,
//! meters, floating band panel), app state generic over a `ParamBackend`-style
//! trait, and the headless render harness that produces the parity scenes.
//!
//! Boundary rules: this crate must never depend on
//! `nih_plug`, `baseview` or `iced_baseview` (checked by `tests/boundaries.rs`).
//! Host communication goes through the backend trait only. The plugin crate
//! embeds [`app::SauceApp`] in an `iced_baseview` window; the render harness
//! drives the same widgets headlessly.
//!
//! Module map: [`backend`], [`model`], [`theme`]
//! and [`app`] are the foundation; [`graph`] and [`scenes`] are the render path;
//! [`knob`], [`overlay`], [`widgets`] and [`chrome`] are the base widgets;
//! `panel/`, `menus/` and the rest build on them.

pub mod about;
pub mod analyzer_view;
pub mod app;
pub mod backend;
pub mod bar;
pub mod chrome;
pub mod clipboard;
pub mod entry;
pub mod glyphs;
pub mod graph;
pub mod hoverpanel;
pub mod keys;
pub mod knob;
pub mod menus;
pub mod meter;
pub mod model;
pub mod overlay;
pub mod panel;
pub mod param_display;
pub mod preset;
pub mod regions;
pub mod scenes;
pub mod settings;
pub mod theme;
pub mod widgets;
pub mod window;

// Every α in `theme` is tuned on tiny-skia renders, which blend
// sRGB-coded values. iced's wgpu renderer (the plugin window) blends the same way only with
// gamma correction off, i.e. iced's `web-colors` feature (Cargo.toml).
const _: () = assert!(
    !iced::advanced::graphics::color::GAMMA_CORRECTION,
    "enable iced's `web-colors` feature: with gamma correction the wgpu window blends in \
     linear light and no longer matches the scene renders"
);

#[cfg(test)]
mod bar_glyphs_product_tests;
#[cfg(test)]
mod box_product_tests;
#[cfg(test)]
mod drawer_product_tests;
#[cfg(test)]
mod edge_press_product_tests;
#[cfg(test)]
mod field_product_tests;
#[cfg(test)]
mod layout_product_tests;
#[cfg(test)]
mod light_dark_product_tests;
#[cfg(test)]
mod meter_product_tests;
#[cfg(test)]
pub(crate) mod mode_cache_product_tests;
#[cfg(test)]
mod scale_layout_product_tests;
#[cfg(test)]
mod smoke_tests;
#[cfg(test)]
mod tooltip_product_tests;
#[cfg(test)]
mod words_tests;
