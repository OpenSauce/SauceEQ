//! nice-plug standalone host for SauceEQ, the dev/iteration tool
//! Built only with `--features standalone`
//! (`required-features` in Cargo.toml); the `cfg` below keeps the file honest
//! if that gate is ever removed.
//!
//! `cargo run --release -p sauceeq-plugin --features standalone`

#![cfg(feature = "standalone")]

use nice_plug::prelude::nice_export_standalone;
use sauceeq_plugin::SauceEq;

fn main() {
    nice_export_standalone::<SauceEq>();
}
