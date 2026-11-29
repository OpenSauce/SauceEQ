//! Size and place of the open typed-entry field on the band panel. SauceEQ's own
//! look, the re-design's to replace. The
//! field's colours are the text entry's (`widgets::text_entry`, theme roles).
//!
//! [`FIELD_WIDTH`] … [`SLOPE_FIELD_OFFSET`] are the reference layout's (today's); the product's
//! block field is [`BLOCK_FIELD_WIDTH`],
//! [`BLOCK_FIELD_HEIGHT`] and [`BLOCK_KNOB_FIELD_OFFSET`], read through
//! `regions::Regions::panel_field`.

use iced::Vector;

use crate::theme::KNOB_DISC_DIAMETER;

/// The product's knob field width, px: `--sz-field-w` 68, one width for the frequency, gain and
/// Q fields alike.
pub const BLOCK_FIELD_WIDTH: f32 = 68.0;

/// The product's knob field height, px: `--sz-field-h` 21.
pub const BLOCK_FIELD_HEIGHT: f32 = 21.0;

/// The product's knob field's top-left from its knob's 50 px disc's top-left, px: cell x + 52,
/// block y 75 on a disc at y 56 ("at the disc's origin + (52, 19)").
pub const BLOCK_FIELD_FROM_DISC: Vector = Vector::new(52.0, 19.0);

/// The product's knob field's centre from its knob's centre, px: [`BLOCK_FIELD_FROM_DISC`] less
/// half the disc, plus half the field — (61, 4.5) — so the field's top-left lands on the disc's
/// origin + (52, 19) (`entry::rect` places a knob field by its centre).
pub const BLOCK_KNOB_FIELD_OFFSET: Vector = Vector::new(
    BLOCK_FIELD_FROM_DISC.x - KNOB_DISC_DIAMETER / 2.0 + BLOCK_FIELD_WIDTH / 2.0,
    BLOCK_FIELD_FROM_DISC.y - KNOB_DISC_DIAMETER / 2.0 + BLOCK_FIELD_HEIGHT / 2.0,
);

const _: () = assert!(BLOCK_FIELD_WIDTH == 68.0 && BLOCK_FIELD_HEIGHT == 21.0);
const _: () = assert!(BLOCK_FIELD_FROM_DISC.x == 52.0 && BLOCK_FIELD_FROM_DISC.y == 19.0);
const _: () = assert!(BLOCK_KNOB_FIELD_OFFSET.x == 61.0 && BLOCK_KNOB_FIELD_OFFSET.y == 4.5);
