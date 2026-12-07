//! SauceEQ's palette and typography:
//! roles (§2), band colours (§3), typeface (§4, module [`fonts`]), opacities
//! and stroke widths in logical px. SauceEQ's own values only: no colour sampled
//! from another product appears here. Where a value is
//! re-derived from a measurement, only the measured *lightness* (luma
//! levels, offsets, ratios) is used, with SauceEQ's own hue.
//!
//! Luma is Rec. 601's, `L = 0.299 R + 0.587 G + 0.114 B` in 8-bit
//! levels ([`luma`]).

pub(crate) mod fonts;
pub mod panel;

pub use fonts::{
    FAMILY, FONT, FONT_ANALYZER_SCALE, FONT_DOT, FONT_HELP, FONT_MARK, FONT_SEMIBOLD, FONT_VALUE,
    load_fonts,
};

use std::cell::Cell;

use iced::Color;

/// Builds an opaque [`Color`] from 8-bit sRGB channels (`#RRGGBB`).
const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb8(r, g, b)
}

/// `colour` at opacity `alpha`.
const fn with_alpha(colour: Color, alpha: f32) -> Color {
    Color { a: alpha, ..colour }
}

/// Luma of `colour` in 8-bit levels: `0.299 R + 0.587 G + 0.114 B` (Rec. 601).
#[must_use]
pub fn luma(colour: Color) -> f32 {
    255.0 * (0.299 * colour.r + 0.587 * colour.g + 0.114 * colour.b)
}

/// `colour` raised by `levels` 8-bit levels on every channel (clamped at white), alpha kept.
/// The channel weights of [`luma`] sum to 1, so luma rises by exactly `levels` below the clamp.
/// A negative `levels` lowers it, clamped at 0 (a background with a zero
/// channel, as the mode test's `#FF00FF`, must not give the renderer a negative channel).
#[must_use]
pub const fn lighten_luma(colour: Color, levels: f32) -> Color {
    const fn up(v: f32, d: f32) -> f32 {
        let x = v + d;
        if x > 1.0 {
            1.0
        } else if x < 0.0 {
            0.0
        } else {
            x
        }
    }
    let d = levels / 255.0;
    Color {
        r: up(colour.r, d),
        g: up(colour.g, d),
        b: up(colour.b, d),
        a: colour.a,
    }
}

/// `colour` moved by `levels` 8-bit levels on every channel (negative = darker), each channel
/// clamped to 0…1; luma moves by exactly `levels` inside the clamp (its weights sum to 1).
#[must_use]
pub const fn shift_luma(colour: Color, levels: f32) -> Color {
    const fn ch(v: f32, d: f32) -> f32 {
        (v + d).clamp(0.0, 1.0)
    }
    let d = levels / 255.0;
    Color {
        r: ch(colour.r, d),
        g: ch(colour.g, d),
        b: ch(colour.b, d),
        a: colour.a,
    }
}

// ---------------------------------------------------------------------------------------
// Display background
// ---------------------------------------------------------------------------------------

/// Display background, top to bottom: `(y_fraction, colour)` where `y_fraction` is the window y
/// over the window height (the display canvas spans the window; the bottom strip is drawn over its
/// last rows). Nine stops, the fractions of the measured sample rows at the 1187 × 712 window
/// 1187×712 (y 5, 100, 200, 250, 300, 400, 500, 600, 680), every colour `--c-plot` (`#0B0B0B`):
/// the ground is flat. The end colours hold above the first and below
/// the last stop.
///
/// iced's `canvas::gradient::Linear` keeps at most 8 stops, so a renderer drawing all nine
/// splits the fill.
// `--c-plot`.
pub const DISPLAY_BG_STOPS: [(f32, Color); 9] = [
    (5.0 / 712.0, PLOT),
    (100.0 / 712.0, PLOT),
    (200.0 / 712.0, PLOT),
    (250.0 / 712.0, PLOT),
    (300.0 / 712.0, PLOT),
    (400.0 / 712.0, PLOT),
    (500.0 / 712.0, PLOT),
    (600.0 / 712.0, PLOT),
    (680.0 / 712.0, PLOT),
];

/// `--c-plot` (`#0B0B0B`): the display ground, and every role A1 gives the
/// plot's colour (no visible edge or outline, the knob's well).
const PLOT: Color = rgb(0x0B, 0x0B, 0x0B);

/// `stops` with every colour `colour`, the fractions kept (the light palette's ground).
const fn flat_stops(mut stops: [(f32, Color); 9], colour: Color) -> [(f32, Color); 9] {
    let mut i = 0;
    while i < stops.len() {
        stops[i].1 = colour;
        i += 1;
    }
    stops
}

/// Display background at `y_fraction` (window y over window height, see
/// [`DISPLAY_BG_STOPS`]): linear between stops in sRGB channel values, the end
/// stops' colours outside them. The dark palette's [`Palette::display_bg_at`]; draw code calls
/// it on the current mode's palette.
#[must_use]
pub fn display_bg_at(y_fraction: f32) -> Color {
    DARK.display_bg_at(y_fraction)
}

/// Top of the display gradient: [`display_bg_at`]`(0.0)`, the first stop.
/// **Deprecated:** kept for the 3-stop placeholder renderer (`graph/draw.rs`) and the
/// chrome derived from it; the display draws [`DISPLAY_BG_STOPS`].
pub const DISPLAY_BG_TOP: Color = DISPLAY_BG_STOPS[0].1;
/// Middle of the display gradient: [`display_bg_at`]`(0.5)` rounded to 8 bits.
/// **Deprecated** like [`DISPLAY_BG_TOP`].
pub const DISPLAY_BG_MID: Color = PLOT;
/// Bottom of the display gradient: [`display_bg_at`]`(1.0)`, the last stop.
/// **Deprecated** like [`DISPLAY_BG_TOP`].
pub const DISPLAY_BG_BOTTOM: Color = DISPLAY_BG_STOPS[DISPLAY_BG_STOPS.len() - 1].1;

// ---------------------------------------------------------------------------------------
// Grid levels relative to the local background
// ---------------------------------------------------------------------------------------

/// Minor grid line, luma levels over the local background at full strength.
// Measured: +13.0 over L 33 at y 300–330.
pub const GRID_MINOR_OVER_LUMA: f32 = 13.0;
/// Decade grid line (100 Hz / 1 kHz / 10 kHz), luma levels over the local background.
// Measured: +37.6 over L 33, 2.89× the minor line.
pub const GRID_DECADE_OVER_LUMA: f32 = 37.6;
/// Horizontal grid line at its peak near 0 dB, luma levels over the local background
/// (the per-row weight and edge fade are `graph::layout`'s).
// Measured: +17.5 at y 332, range +16.0–18.6 around 0 dB.
pub const GRID_H_OVER_LUMA: f32 = 17.5;

/// Minor vertical grid line over the local background `bg`, 1 px.
#[must_use]
pub const fn grid_minor_over(bg: Color) -> Color {
    lighten_luma(bg, GRID_MINOR_OVER_LUMA)
}

/// Decade vertical grid line over the local background `bg`, 1 px.
#[must_use]
pub const fn grid_decade_over(bg: Color) -> Color {
    lighten_luma(bg, GRID_DECADE_OVER_LUMA)
}

/// Horizontal grid line (peak strength) over the local background `bg`, 1 px.
#[must_use]
pub const fn grid_h_over(bg: Color) -> Color {
    lighten_luma(bg, GRID_H_OVER_LUMA)
}

/// Minor grid lines and the analyzer's lines below −range (`--c-grid-minor`),
/// flat: `graph::draw::grid` draws every line in one of the three grid colours.
pub const GRID_MINOR: Color = rgb(0x14, 0x14, 0x14);
/// Decade lines (100 Hz, 1 kHz, 10 kHz) and every 6 dB (`--c-grid-major`).
pub const GRID_DECADE: Color = rgb(0x1E, 0x1E, 0x1E);
/// The 0 dB line (`--c-grid-zero`).
pub const GRID_ZERO_DB: Color = rgb(0x35, 0x35, 0x35);
/// A minor vertical line near the pointer (`--c-grid-near`): drawn over
/// the line at α 1 − d / 100 (`graph::draw::grid::near_alpha`); the light value is the light
/// palette's `grid_near`.
pub const GRID_NEAR: Color = rgb(0x2E, 0x2E, 0x2E);

// ---------------------------------------------------------------------------------------
// Curves, labels, nodes, fills (visual-language §2)
// ---------------------------------------------------------------------------------------

/// The brand pink (`--c-brand`): [`ACCENT`] and [`BYPASS_ON`] take it.
pub const BRAND: Color = rgb(0xFF, 0x5C, 0xAA);
/// Accent: [`BRAND`] (A1b) — the logo's drop, the output knob's arc, the creation preview.
pub const ACCENT: Color = BRAND;
/// Ink (`--c-ink`): values, labels, the summed curve, readouts, the range value.
pub const INK: Color = rgb(0xF2, 0xF2, 0xF2);
/// Second ink (`--c-ink-2`): frequency and gain labels, secondary text, the multi-selection's
/// line.
pub const INK_2: Color = rgb(0xB1, 0xB1, 0xB1);
/// Third ink (`--c-ink-3`): dimmed or unavailable text (dim undo / redo, a greyed menu row).
pub const INK_3: Color = rgb(0x72, 0x72, 0x72);
/// Dim label text: [`INK_2`] — frequency and gain labels.
pub const LABEL_DIM: Color = INK_2;
/// Analyzer scale labels (`--c-anlz-label`).
pub const SCALE_GRAY: Color = rgb(0x96, 0x96, 0x96);
/// The bottom strip's Bypass icon while global bypass is on: [`BRAND`].
pub const BYPASS_ON: Color = BRAND;
/// The output meter's level bars (`--c-meter-lit`).
pub const METER_BAR: Color = rgb(0xE0, 0x10, 0x7A);
/// The output meter's hold marks (`--c-meter-hold`).
pub const METER_HOLD: Color = INK;
/// The output meter's lit clip marks (`--c-meter-over`).
pub const METER_CLIP: Color = rgb(0xFF, 0x5C, 0x64);
/// The failure message's edge and badge, dark (`--c-fail` = `--c-meter-over`); a mode's is
/// [`Palette::fail`].
pub const FAIL: Color = METER_CLIP;
/// The failure badge's bar, dark (`--c-fail-on` = `--c-plot`, L-1); a mode's is
/// [`Palette::fail_on`].
pub const FAIL_ON: Color = PLOT;
/// The output meter's groove (`--c-meter-track`; `graph::draw::scales::meter_parts`).
pub const METER_TRACK: Color = rgb(0x1B, 0x1B, 0x1B);
/// 1 px edge on both sides of the overall curve: the plot's colour (no visible edge).
pub const CURVE_EDGE: Color = PLOT;
/// The summed curve (`--c-ink`).
pub const SUM_CURVE: Color = INK;
/// The all-bands fill under the summed curve (`--c-ink`, the colour of `--op-fill-sum`).
pub const SUM_FILL: Color = INK;
/// Overall curve core width, px.
pub const CURVE_PX: f32 = 3.0;
/// Overall curve edge width on each side, px.
pub const CURVE_EDGE_PX: f32 = 1.0;
/// Band curve width, px.
pub const BAND_CURVE_PX: f32 = 1.5;
/// Grid line width, px.
pub const GRID_PX: f32 = 1.0;

/// Selected/hovered band fill opacity at the curve (`fill_selected_near`) …
pub const FILL_SELECTED_NEAR_ALPHA: f32 = 0.22;
/// … falling to this at 0 dB (`fill_selected_far`), along the vertical distance to 0 dB.
pub const FILL_SELECTED_FAR_ALPHA: f32 = 0.10;
/// A band's own curve: opacity while its band is not selected (`--op-curve-idle`; the light palette's `band_curve_alpha` 0.80, L1)
/// …
pub const BAND_CURVE_ALPHA: f32 = 0.80;
/// … and while it is (full, C2; the selected curve is also wider, C1).
pub const BAND_CURVE_SELECTED_ALPHA: f32 = 1.0;
/// A selected band's flat fill (`--op-fill-selected`, C2, table F; light 0.34) …
pub const FILL_SELECTED: f32 = 0.28;
/// … a hovered band's (`--op-fill-hover`; light 0.18), under the selected fill when the band is
/// selected too …
pub const FILL_HOVER: f32 = 0.15;
/// … a selected bypassed band's (`--op-fill-bypassed`; light 0.10) …
pub const FILL_BYPASSED: f32 = 0.09;
/// … and the all-bands fill under the summed curve, [`SUM_FILL`] (`--op-fill-sum`; light 0.07).
pub const FILL_SUM: f32 = 0.10;

// ---- The All Pass jump line ------------------------------------------
/// Width of the line an All Pass trace draws at each jump, px.
// [D3b] a 1 px column from y 54 to 498.
pub const JUMP_LINE_PX: f32 = 1.0;

// Node colours only: the node's geometry, rim, glow and stem live in `graph::draw::nodes`
// (one source of truth).

/// Selected node's white ring (`#F4F6F8`, `node_selected_ring`): the D2 spike's selected ring
/// only (`graph::draw::draw_nodes`); the product's dot draws its ring in `--c-ring` = `--c-ink`
pub const NODE_SELECTED_RING: Color = rgb(0xF4, 0xF6, 0xF8);

// ---- The dot's forms.
// Sizes and radii in UI px from the node's centre (a pixel centre); the
// opacities differing per mode are the palette's fields (`plate_alpha`, `dot_bypassed_alpha`).

/// The dot at rest, bypassed or dimmed: a square this wide and high (`--sz-dot`).
pub const DOT_SIZE: f32 = 16.0;
/// Its corners' radius (`--r-dot`).
pub const DOT_RADIUS: f32 = 6.0;
/// The selected (and bypassed-and-selected) dot's body: a square this wide and high
/// (`--sz-dot-selected`; its sides 7.50 px out, on the pixel grid).
pub const DOT_SELECTED_SIZE: f32 = 15.0;
/// Its corners' radius (`--r-dot-selected`).
pub const DOT_SELECTED_RADIUS: f32 = 6.0;
/// The plate and the knockout disc under it: a disc this wide (`--sz-plate`) …
pub const PLATE_SIZE: f32 = 20.0;
/// … of this radius (`--r-plate`), centred on the node.
pub const PLATE_RADIUS: f32 = 10.0;
const _: () = assert!(PLATE_SIZE == 2.0 * PLATE_RADIUS, "the plate is a disc");
/// The selected dot's ring: a circle of this radius (`--sz-ring-r`) …
pub const DOT_RING_RADIUS: f32 = 9.25;
/// … this wide (`--sw-ring`): 8.50 … 10.00 px out, inside the plate's edge.
pub const DOT_RING_WIDTH: f32 = 1.5;
const _: () = assert!(
    DOT_RING_RADIUS + DOT_RING_WIDTH / 2.0 <= PLATE_RADIUS,
    "every mark ≤ the plate's radius"
);
/// The plate's opacity, dark (`--op-plate`: 0.40 dark, 0.54 light — the light
/// palette's `plate_alpha`): its band's pop over the knockout.
pub const PLATE_ALPHA: f32 = 0.40;
/// A bypassed dot's tint, dark (`--op-dot-bypassed`: 0.16 dark, 0.14 light — the light
/// palette's `dot_bypassed_alpha`): its band's pop over what lies under it.
pub const DOT_BYPASSED_ALPHA: f32 = 0.16;
/// The dot knock-out's opacity, dark (`--op-dot-ko`: 0.52 dark, 0.285
/// light — the light palette's `dot_ko_alpha`): `--c-dot-knockout` = `--c-plot` under a rest, bypassed or
/// dimmed dot's body grown by [`DOT_KO_REACH`], and under an idle dot's plate.
pub const DOT_KO_ALPHA: f32 = 0.52;
/// How far the dot knock-out reaches past the body or the plate, px (`--sz-dot-ko`):
/// ground paint, not a mark — no hit path reads it.
pub const DOT_KO_REACH: f32 = 1.5;
/// A dimmed dot's number, dark (`--c-dot-ink-dim`): `--c-ink`
/// (light its own value, a shade darker than `--c-ink-2` — the light palette's `dot_ink_dim`).
pub const DOT_INK_DIM: Color = INK;

// ---- The dot's deselecting and idle forms. Their times are the function track's;
// the forms are drawn from a fade value (`graph::draw::nodes::Fades`).

/// The plate of a selected dot with the pointer away, both modes (`--op-plate-idle`,
/// "faint and translucent, at 0.22 over what lies under it"); the idle fade runs the
/// plate from `--op-plate` (the palette's `plate_alpha`) to this.
pub const PLATE_IDLE_ALPHA: f32 = 0.22;

// ---- The dot's number, the held ring and the stem.
// The number is drawn from the outlines of the static Nunito 900
// file ([`dot_face`]), centred on its ink.

/// The held dot's ring: a circle of this radius (`--sz-ring-r-held`) …
pub const DOT_RING_HELD_RADIUS: f32 = 8.0;
/// … this wide (`--sw-ring-held`): 7.50 … 8.50 px out, on the 15 px body's sides, the
/// plate showing outside it.
pub const DOT_RING_HELD_WIDTH: f32 = 1.0;
const _: () = assert!(
    DOT_RING_HELD_RADIUS - DOT_RING_HELD_WIDTH / 2.0 == DOT_SELECTED_SIZE / 2.0,
    "the held ring's inner edge on the selected body's sides"
);
/// The dot's number at rest, bypassed and dimmed, px (`--fs-dot`).
pub const DOT_NUMBER_PX: f32 = 10.0;
/// The dot's number in the 15 px body — selected, held, bypassed and selected — px
/// (`--fs-dot-selected`).
pub const DOT_NUMBER_SELECTED_PX: f32 = 12.0;
/// Tracking between the glyphs of a dot's number, px (`--ls-dot`).
pub const DOT_NUMBER_TRACKING: f32 = -0.4;
/// Where the number's digit box (0 … 705 units) has its centre: this far below the node's
/// centre, px ("at the node's y + 0.5").
pub const DOT_NUMBER_BELOW_CENTRE: f32 = 0.5;
/// A bypassed band's stem: dashed this long on, this long off, px (`--dash-bypassed`),
/// each dash with the stem's round caps.
pub const DASH_BYPASSED_PX: [f32; 2] = [5.0, 4.0];

/// The static Nunito 900 file (`--fw-dot`, [`FONT_DOT`]'s face): the dots' numbers are drawn
/// from its outlines ("the outlines of the static Nunito 900 file at the dot's
/// size").
#[must_use]
pub fn dot_face() -> &'static [u8] {
    fonts::STATIC_FACES
        .iter()
        .find(|(name, _, _)| *name == "Nunito-900")
        .map_or(&[], |(_, bytes, _)| bytes)
}
/// A bypassed node's disc and rim: the band colour's HSV saturation and value scaled by these,
/// hue unchanged (the disc's gradient is then drawn from that colour).
pub const NODE_BYPASSED_SATURATION: f32 = 0.657;
pub const NODE_BYPASSED_VALUE: f32 = 0.890;
/// A node's stem: the band colour at this opacity, selected or not (`--op-stem`; the light
/// palette's `node_stem_alpha` 0.75).
pub const NODE_STEM_ALPHA: f32 = 0.63;

/// The creation preview's dash while bands are selected (`--dash-preview` 6 5):
/// `on`, `off` px along the path from the curve's start, drawn 7.5 / 3.5 with the
/// round caps a dashed `CurveLook` has. That it is dashed then, and solid with none
/// selected, is the creation rule's; the lengths and their direction are look.
pub const PREVIEW_DASH: [f32; 2] = [6.0, 5.0];

// ---- The ghost node ---------------------------------
/// The ghost's side (`--sz-ghost`): an opaque rounded square this many px across, in the
/// palette's `ink_2` (`--c-ink-2`), centred on the summed curve at the pointer's column.
pub const GHOST_SIZE: f32 = 12.0;
/// The ghost's corner radius (`--r-ghost`).
pub const GHOST_RADIUS: f32 = 4.0;
const _: () = assert!(
    2.0 * GHOST_RADIUS < GHOST_SIZE,
    "a square with round corners"
);

// ---- The creation-shape mark ----------------------------------------------------------------
/// The creation-shape mark's block (`--sz-cmark-w`, `--sz-cmark-h`), px: `--c-plot`, the shape's
/// 20 × 12 mark centred in it.
pub const CMARK_SIZE: (f32, f32) = (28.0, 18.0);
/// The block's corner radius (`--r-cmark`).
pub const CMARK_RADIUS: f32 = 4.0;
const _: () = assert!(
    CMARK_SIZE.0 == 28.0 && CMARK_SIZE.1 == 18.0 && CMARK_RADIUS == 4.0,
    "the creation-shape mark's tokens"
);

// ---- The knob. Sizes in
// UI px from the knob's centre; radii as shares of the drawn disc's radius. The
// press disc is the function's (`panel::placement::BASE_DIAMETER` 56, Gain × 1.16), not these.

/// The knob's drawn disc: this wide (`--sz-dial`), inside its press disc.
pub const KNOB_DISC_DIAMETER: f32 = 50.0;
/// The track's and the value arc's centre radius, a share of the disc's radius
/// (`--sz-dial-ring-r` 19 = 0.76 · 25).
pub const KNOB_ARC_RADIUS_R: f32 = 0.76;
/// The track's and the value arc's width, a share of the disc's radius (`--sw-dial-ring` 6 =
/// 0.24 · 25); both have round caps.
pub const KNOB_ARC_WIDTH_R: f32 = 0.24;
/// The head's radius (`--sz-dial-head`), centred on the value's angle at the arc's
/// centre radius.
pub const KNOB_HEAD_PX: f32 = 4.5;
/// The shortest value arc drawn, degrees of sweep (`--ang-dial-arc-min`): a value on
/// its origin shows the head alone.
pub const KNOB_ARC_MIN_DEG: f64 = 0.05;
const _: () = assert!(
    KNOB_DISC_DIAMETER == 50.0 && KNOB_HEAD_PX == 4.5 && KNOB_ARC_MIN_DEG == 0.05,
    "the knob's numbers"
);
/// The default dot's radius (`--sz-dial-marker` 1.8), on the
/// gain and Q knobs at the default's angle.
pub const KNOB_DEFAULT_DOT_PX: f32 = 1.8;
/// The default dot's centre radius, a share of the disc's radius (`--sz-dial-marker-at` 23.6 =
/// 0.944 · 25): its outer 0.4 px lie past the disc's edge.
pub const KNOB_DEFAULT_DOT_AT_R: f32 = 0.944;
const _: () = assert!(
    KNOB_DEFAULT_DOT_PX == 1.8 && KNOB_DEFAULT_DOT_AT_R == 0.944,
    "the knob's default dot"
);

// ---- Hover readout: SauceEQ's own look ------------------------------------------------------

/// The hover readout's text in the frequency label row (`graph::draw::readout`): the panel
/// text colour, brighter than the scale labels ([`LABEL_DIM`]) beside it.
pub const HOVER_READOUT_TEXT: Color = PANEL_TEXT;
/// Room left and right of the readout's text on its plate, px (`--sz-readout-pad` 5).
pub const HOVER_READOUT_PAD_PX: f32 = 5.0;

// ---- Scale-label plates ---------------------

/// A scale label's plate corner radius, px (`--r-label` 4): the frequency, gain and
/// analyzer labels' plates (`graph::draw::scales::plates`).
pub const LABEL_RADIUS: f32 = 4.0;
/// Plate beside a scale label's advance, px on each side (`--sz-label-pad` 2.5).
pub const LABEL_PAD: f32 = 2.5;
/// A scale label's plate height, px (`--sz-label-h` 15).
pub const LABEL_H: f32 = 15.0;

// ---------------------------------------------------------------------------------------
// Lasso: `--c-lasso` is `--c-brand`, the
// palette's `brand`; the interior's opacity differs per mode (the palette's `lasso_fill_op`)
// ---------------------------------------------------------------------------------------

/// `--sw-lasso`: the lasso's edge, px, centred on the press point's and the pointer's
/// columns and rows; a one-axis drag draws it alone as a line this wide.
pub const LASSO_EDGE_PX: f32 = 1.5;
/// `--r-lasso`: the lasso's corner radius, px, at most half its shorter side.
pub const LASSO_RADIUS: f32 = 4.0;
/// `--op-lasso-fill`, dark: the interior is `--c-lasso` at this opacity, flat (light
/// 0.10, the light palette's `lasso_fill_op`).
pub const LASSO_FILL_OP: f32 = 0.14;

// ---------------------------------------------------------------------------------------
// Band colours: eight line tones and eight pop tones in soft's order;
// bands 9 – 24 repeat 1 – 8 (no tiers)
// ---------------------------------------------------------------------------------------

/// The eight line tones in band-number order (index 0 = bands 1, 9 and 17; `--band-n-line`):
/// blue, orange, green, violet, gold, cyan, red, lime.
pub const BAND_HUES: [Color; 8] = [
    rgb(0x5B, 0x8C, 0xFF),
    rgb(0xFF, 0x8A, 0x3D),
    rgb(0x2F, 0xD2, 0x7A),
    rgb(0xB0, 0x7C, 0xFF),
    rgb(0xFF, 0xD2, 0x3F),
    rgb(0x2B, 0xD5, 0xE6),
    rgb(0xFF, 0x5C, 0x64),
    rgb(0xB6, 0xEE, 0x3C),
];
/// The eight pop tones (`--band-n-pop`), the same in both modes: the selected and hovered fills.
pub const BAND_POPS: [Color; 8] = [
    rgb(0x5B, 0x8C, 0xFF),
    rgb(0xFF, 0x8A, 0x3D),
    rgb(0x2F, 0xD2, 0x7A),
    rgb(0xB0, 0x7C, 0xFF),
    rgb(0xFF, 0xD2, 0x3F),
    rgb(0x2B, 0xD5, 0xE6),
    rgb(0xFF, 0x5C, 0x64),
    rgb(0xB6, 0xEE, 0x3C),
];
/// Text on a pop block (`--band-pop-text`), dark mode: the box's number chip (the palette's `band_pop_text`, whose light value is the light ink).
pub const BAND_POP_TEXT: Color = PLOT;
/// Text on a dot (`--band-n-on`; drawn by the dots' slice).
pub const DOT_TEXT: Color = PLOT;
/// The multi-selection's pop (`--band-multi-pop`; its line is [`INK_2`]).
pub const BAND_MULTI_POP: Color = rgb(0x6D, 0x6D, 0x6D);
/// The number block's two step buttons (`--bc-id-step`), dark: `--c-on-pop-overlay`
/// rgba(11, 11, 11, 0.16) laid over the band's pop (light
/// `--c-on-neutral-overlay` rgba(29, 21, 36, 0.07) over the white tile, the light palette's
/// `panel_step_fill`).
pub const PANEL_STEP_FILL: Color = with_alpha(PLOT, 0.16);

/// Grey every tier mixes toward, 8-bit sRGB level on all three channels.
// [CNM item 8] tier_k = g + s_k·(tier_1 − g) per gamma-encoded sRGB channel
// fits all 15 measured tier-2/3 colours with g 149.25 (rms 0.64); rounded to 150 (rms 0.79).
pub const BAND_TIER_GREY: u8 = 150;
/// Quarters of the hue each tier keeps: all of it in every tier (bands 9 – 24
/// repeat 1 – 8, no tiers).
pub const BAND_TIER_QUARTERS: [u16; 3] = [4, 4, 4];

/// Colour of the band at 0-based `index`: hue `index % 8` of [`BAND_HUES`], tier `index / 8`
/// (indices past 23 wrap), each 8-bit channel mixed toward [`BAND_TIER_GREY`] and rounded
/// half up — with [`BAND_TIER_QUARTERS`] `[4, 4, 4]`, the line tone of `index % 8`. The dark
/// palette's [`Palette::band_colour`].
#[must_use]
pub const fn band_colour(index: usize) -> Color {
    DARK.band_colour(index)
}

// ---------------------------------------------------------------------------------------
// Panel, parameter box, analyzer, bar, menus (visual-language §2)
// ---------------------------------------------------------------------------------------

/// The menus' block (`--mn-block`).
pub const MENU_BG: Color = rgb(0x25, 0x25, 0x25);
/// Menu labels (`--c-ink`).
pub const MENU_TEXT: Color = INK;
/// A greyed (disabled) menu row's text (`--c-ink-3`), at [`MENU_GREYED_ALPHA`].
pub const MENU_TEXT_DISABLED: Color = INK_3;
/// A disabled menu label's opacity: opaque, [`MENU_TEXT_DISABLED`] as it is (A1).
pub const MENU_GREYED_ALPHA: f32 = 1.0;
/// Highlighted menu row (`--mn-hover` = [`BRAND`]), with [`MENU_HIGHLIGHT_TEXT`] on it.
// The role: a saturated fill with contrasting text.
pub const MENU_HIGHLIGHT: Color = BRAND;
/// Label, check mark and ▸ on a highlighted menu row (`--mn-hover-text`).
pub const MENU_HIGHLIGHT_TEXT: Color = PLOT;
/// The value tooltip's block (`--c-tip`), one flat colour.
pub const TOOLTIP_BG_BOTTOM: Color = INK;
/// The value tooltip's value line, line 1 and any further line (`--c-tip-text`).
pub const TOOLTIP_TEXT: Color = PLOT;
/// The value tooltip's title, line 0 (`--c-tip-text-2`).
pub const TOOLTIP_TITLE: Color = rgb(0x5B, 0x5B, 0x5B);
/// The tooltip's drop shadow colour: none (α 0, "no shadow"); its
/// offset and blur stay in `widgets/tooltip.rs`.
pub const TOOLTIP_SHADOW: Color = with_alpha(Color::BLACK, 0.0);
/// The menu's edge, at today's width, and its separator lines (`--mn-edge`).
pub const MENU_BORDER: Color = rgb(0x3E, 0x3E, 0x3E);
/// The width of a floating block's `--mn-edge`, drawn inside its outline (`--sw-mn-edge` 1.5):
/// the one constant for every block that draws it — the band controls' block,
/// the hover box and the drawers.
pub const MENU_EDGE_W: f32 = 1.5;
const _: () = assert!(MENU_EDGE_W == 1.5);

// ---- The help hint's block, which the failure message shares ----
/// The hint's (and the failure message's) corner radius (`--r-hint`), px.
pub const HINT_RADIUS: f32 = 12.0;
/// Its inset above and below the text (`--sz-hint-pad-y`), px.
pub const HINT_PAD_Y: f32 = 5.0;
/// Its inset right of the text (`--sz-hint-pad-x`), px.
pub const HINT_PAD_X: f32 = 10.0;
/// Where its text starts from the block's left edge (`--sz-hint-in`), px.
pub const HINT_TEXT_IN: f32 = 31.0;
/// Its badge's side (`--sz-hint-badge`), px.
pub const HINT_BADGE: f32 = 16.0;
/// Its badge's left edge in the block (`--sz-hint-badge-x`), px.
pub const HINT_BADGE_X: f32 = 8.0;
/// Its badge's top edge in the block (`--sz-hint-badge-y`), px: a half row, drawn anti-aliased.
pub const HINT_BADGE_Y: f32 = 4.5;
/// Its badge's corner radius (`--r-hint-badge`), px.
pub const HINT_BADGE_RADIUS: f32 = 5.0;
/// Its first line's baseline from the block's top, px (the message's one line).
pub const HINT_BASELINE: f32 = 16.45;
/// The failure badge's bar, width × height (`--sz-msg-mark-w`, `--sz-msg-mark-h`), px: a "no"
/// mark, half the badge wide, the caret's stroke; its corners `--r-caret`.
pub const MSG_MARK: (f32, f32) = (8.0, 2.0);
/// The failure message's gap from its anchor (`--sz-msg-off`): under the preset name's
/// rectangle, beside a greyed row's column, left of a shown drawer, and the room it keeps inside
/// the window's edges (L-2, L-3: "≥ 4 inside the window"), px.
pub const MSG_OFF: f32 = 4.0;
/// The failure message's height, px: one line, `--sz-hint-pad-y` above and below (L-1: 25).
pub const MSG_HEIGHT: f32 = 25.0;

const _: () = assert!(HINT_RADIUS == 12.0 && HINT_PAD_Y == 5.0 && HINT_PAD_X == 10.0);
const _: () = assert!(HINT_TEXT_IN == 31.0 && HINT_BADGE == 16.0 && HINT_BADGE_RADIUS == 5.0);
const _: () = assert!(HINT_BADGE_X == 8.0 && HINT_BADGE_Y == 4.5 && HINT_BASELINE == 16.45);
const _: () = assert!(MSG_MARK.0 == 8.0 && MSG_MARK.1 == 2.0 && MSG_OFF == 4.0);
const _: () = assert!(MSG_HEIGHT == 25.0);
/// The help hint's line pitch (`--sz-hint-line`), px: each line after the first adds it.
pub const HINT_LINE: f32 = 15.0;
/// The help hint's wrapped text column (`--sz-hint-text-w`), px: a longer text wraps at it.
pub const HINT_TEXT_W: f32 = 111.0;
/// The widest text the help hint keeps on one line (the seam between its two forms), px.
pub const HINT_ONE_LINE_MAX: f32 = 214.0;
/// The most lines a help hint takes.
pub const HINT_MAX_LINES: usize = 4;
/// The badge's "?" baseline from the block's top, px.
pub const HINT_MARK_BASELINE: f32 = 16.93;
const _: () = assert!(HINT_LINE == 15.0 && HINT_TEXT_W == 111.0 && HINT_ONE_LINE_MAX == 214.0);
const _: () = assert!(HINT_MAX_LINES == 4 && HINT_MARK_BASELINE == 16.93);

// ---- The delete confirm (the preset-edit design's E-6): the hint's block with two buttons ----
/// The room for the preset's name in the confirm's question (`--sz-ask-name-w`), px: a longer
/// name is cut to it with the ellipsis (`bar::layout::fit_name`).
pub const ASK_NAME_W: f32 = 150.0;
/// A confirm button's label to its left and right edges (`--sz-ask-btn-pad`), px.
pub const ASK_BTN_PAD: f32 = 8.0;
/// The question's end to the first button (`--sz-ask-gap-text`), px.
pub const ASK_GAP_TEXT: f32 = 10.0;
/// Between the two buttons (`--sz-ask-gap`), px.
pub const ASK_GAP: f32 = 4.0;

const _: () = assert!(ASK_NAME_W == 150.0 && ASK_BTN_PAD == 8.0);
const _: () = assert!(ASK_GAP_TEXT == 10.0 && ASK_GAP == 4.0);

// ---- The about view ----
// Its block is the menus' (`--mn-block`, `--r-box`, `--mn-edge` `--sw-mn-edge`), its wordmark
// the bar's (`bar::draw::wordmark`), its rows' text `--fs-bar` / `--fw-bar`.
/// The view's width at today's licence line (`--sz-about-w`), px: the text column 270 + 2 ×
/// [`ABOUT_PAD`].
pub const ABOUT_W: f32 = 286.0;
/// The view's widest (`--sz-about-w-max`), px: a longer licence line widens it to this at most.
pub const ABOUT_W_MAX: f32 = 292.0;
/// The view's height (`--sz-about-h`), px: 8 + 20 + 7 + 3 × 21 + 8 (inset, head, gap, three rows,
/// inset).
pub const ABOUT_H: f32 = 106.0;
/// Its inset on all four sides (`--sz-about-pad`), px.
pub const ABOUT_PAD: f32 = 8.0;
/// The gap under the head row (`--sz-about-gap`), px.
pub const ABOUT_GAP: f32 = 7.0;
/// The wordmark to the version (`--sz-about-mark-gap`), px.
pub const ABOUT_MARK_GAP: f32 = 6.0;
/// The licence, link and fonts rows' height each (`--sz-about-row`), px.
pub const ABOUT_ROW: f32 = 21.0;
/// The head row's height, px: the wordmark's own (`--fs-mark` 16 + 2 × `--sz-mark-pad-y` 2).
pub const ABOUT_HEAD: f32 = 20.0;
/// The narrowest text column, px (never under 270).
pub const ABOUT_COLUMN_MIN: f32 = 270.0;
/// The room the widest line keeps in the column, px (≥ 6).
pub const ABOUT_LINE_ROOM: f32 = 6.0;
/// The link's underline: its row this far under the text's baseline, px (baseline + 2,
/// a whole row).
pub const ABOUT_UNDERLINE_DROP: f32 = 2.0;
/// The link's underline's thickness, px (1 px).
pub const ABOUT_UNDERLINE_W: f32 = 1.0;

const _: () = assert!(ABOUT_W == 286.0 && ABOUT_W_MAX == 292.0 && ABOUT_H == 106.0);
const _: () = assert!(ABOUT_PAD == 8.0 && ABOUT_GAP == 7.0 && ABOUT_MARK_GAP == 6.0);
const _: () = assert!(ABOUT_ROW == 21.0 && ABOUT_HEAD == 20.0 && ABOUT_COLUMN_MIN == 270.0);
const _: () = assert!(ABOUT_LINE_ROOM == 6.0);
const _: () = assert!(ABOUT_UNDERLINE_DROP == 2.0 && ABOUT_UNDERLINE_W == 1.0);
const _: () = assert!(
    ABOUT_PAD + ABOUT_HEAD + ABOUT_GAP + 3.0 * ABOUT_ROW + ABOUT_PAD == ABOUT_H,
    "the view's height: 8 + 20 + 7 + 3 × 21 + 8 = 106"
);
const _: () = assert!(ABOUT_COLUMN_MIN + 2.0 * ABOUT_PAD == ABOUT_W);
/// The top bar's Help item while its menu is open (`--c-chip-press`).
pub const BAR_ITEM_OPEN_FILL: Color = rgb(0x35, 0x35, 0x35);
/// The range button's fill (`--c-chip`; `graph::draw::scales::range_button_shades`); every bar
/// item's block at rest.
pub const BAR_CHIP: Color = rgb(0x1F, 0x1F, 0x1F);
/// A bar item or the range button pointed at (`--c-chip-hover`).
pub const CHIP_HOVER: Color = rgb(0x2A, 0x2A, 0x2A);
/// A list's submenu row while its submenu is open (`--mn-open` = `--c-chip-hover`):
/// the palette's `chip_hover` is what the lists draw it with.
pub const MENU_OPEN: Color = CHIP_HOVER;
/// The bar's bypass item while on and pointed at (`--c-brand-hover`: `--c-on-pop-overlay`
/// once over [`BRAND`], whole levels).
pub const BRAND_HOVER: Color = rgb(0xD8, 0x4F, 0x91);
/// The bar's bypass item while on and pressed (`--c-brand-press`: the overlay twice).
pub const BRAND_PRESS: Color = rgb(0xB7, 0x44, 0x7B);
/// `--op-dim` (`theme::DIM`): the one dimmed rule's opacity — a dim bar item's block is
/// [`BAR_CHIP`] at this opacity over the bar's ground.
pub const DIM: f32 = 0.38;
/// The bar item's open fill's corner radius, px (`--r-chip`).
pub const BAR_ITEM_OPEN_RADIUS: f32 = 7.0;
/// EQ parameter display background (dark `--c-surface`, light `--c-drawer`, both through `--bc-bg`).
pub const PARAM_BOX_BG: Color = rgb(0x15, 0x15, 0x15);
/// Band-colour tint at the parameter box's pointer-side edge, on the pointer axis, opacity; fades
/// over `chrome::constants::BOX_TINT_DEPTH` (`chrome::geometry::box_tint_alpha`).
pub const PARAM_BOX_TINT_ALPHA: f32 = 0.15;
/// The band-controls block (as [`PARAM_BOX_BG`], `--bc-bg`).
pub const PANEL_BG: Color = rgb(0x15, 0x15, 0x15);
/// The analyzer and output drawers' block (`--c-drawer` dark), read
/// through the palette's own derived role `hoverpanel_fill` (light: `L_DRAWER`).
pub const DRAWER: Color = rgb(0x25, 0x25, 0x25);
/// The visual-language panel shadow opacity: none (no shadow) …
pub const PANEL_SHADOW_ALPHA: f32 = 0.0;
/// … and blur, px. Neither is drawn: the band controls' block has no shadow (
/// `chrome::draw::draw_block`).
pub const PANEL_SHADOW_BLUR_PX: f32 = 8.0;
/// The band-controls block's tint: the band's pop (`BAND_MULTI_POP` for a multi-selection) at
/// this opacity, one flat fill over the whole block (`--op-panel-tint` / `--bc-tint-op`, C4.9; the light palette's `panel_tint` 0).
/// It replaces the hump's depth × across
/// profile and the hump tint.
pub const PANEL_TINT: f32 = 0.14;
/// Panel text (`--c-ink`, `--bc-text`): the knobs' value lines.
pub const PANEL_TEXT: Color = INK;
/// Secondary panel text (`--c-ink-2`, `--bc-text-2`).
pub const PANEL_TEXT_SECONDARY: Color = INK_2;
/// The band controls' dim ink, dark (`--bc-ink-dim` `#797979`; light
/// `#7F768A` = `--c-ink-3`, the light palette's `panel_ink_dim`): a dimmed knob's label, head and
/// default dot at full strength (a field of its own).
pub const PANEL_INK_DIM: Color = rgb(0x79, 0x79, 0x79);
/// A bypassed band's knob labels: `--c-ink-2` at this opacity, dark (`--op-dim-text` 0.60; light 0.74, the light palette's `dim_text_alpha`; part b2 creates
/// the field, in place of `theme::panel::TEXT_KEEP`'s use).
pub const DIM_TEXT_ALPHA: f32 = 0.60;
/// The knob's disc (`--bc-well` = `--c-well`: one flat colour): the interim
/// field for `--c-well` until the lists' `well` field takes it ("The well's colour").
pub const KNOB_BODY_TOP: Color = PLOT;
/// The knob's track, dark (`--bc-dial-track` = `--c-dial-track` `#272727`; light
/// `#E3DEE9`, the light palette's `knob_track`).
pub const KNOB_TRACK: Color = rgb(0x27, 0x27, 0x27);
/// The knob's outline: none (α 0).
pub const KNOB_OUTLINE: Color = Color::TRANSPARENT;
/// The knob's hover glow: [`PANEL_TEXT`] at this opacity next to the knob edge, fading to 0 at
/// `knob::widget`'s `GLOW_EXTENT_R` — none (held at the value that
/// removes a look).
pub const KNOB_GLOW_ALPHA: f32 = 0.0;
/// A pointed-at well's tint, dark (`--op-well-hover` 0.18; light 0.22, the light
/// palette's `well_hover`): the band's pop (`--bc-hover` = `--b-pop`, `--band-multi-pop` for several
/// bands) at this opacity over a knob's disc, under its track.
pub const WELL_HOVER: f32 = 0.18;
/// A pressed well's tint, dark (`--op-well-press` 0.32; light 0.40, the light palette's
/// `well_press`): the same pop at this opacity from the press to the release (named
/// `WELL_PRESS`).
pub const WELL_PRESS: f32 = 0.32;
/// The knob's grey outer edge: [`PANEL_TEXT_SECONDARY`] at this opacity — none (as [`KNOB_GLOW_ALPHA`]).
pub const KNOB_RIM_ALPHA: f32 = 0.0;
/// EQ parameter display value text (`--c-ink`).
pub const PARAM_BOX_VALUE: Color = INK;
/// EQ parameter display hint text, e.g. "Ctrl" (`--c-ink-2`).
pub const PARAM_BOX_HINT: Color = INK_2;

// ---- EQ parameter display box ----------------------------------------------------------------
// Colours: the body `--bc-bg`, values `--c-ink`, hints and glyphs `--c-ink-2`.

/// Font size of every value and hint in the box: `--fs-box` 11.5 px,
/// the product's; the reference measures its box at its own size (`Regions::REFERENCE`).
pub const PARAM_DISPLAY_TEXT_PX: f32 = 11.5;
/// Font size of a modifier hint: `--fs-hint` 10 px (the token's one constant):
/// the product box's `Ctrl`; the slope menu's current-slope tab reads it too
///. Not the help hint's text, which is `--fs-bar`.
pub const HINT_TEXT_PX: f32 = 10.0;
/// Face of every value in the box: [`FONT_VALUE`], Nunito 850 (`--fw-box`).
/// One constant the box's drawing, its width's measure and `Regions::PRODUCT` read, so
/// a change of the box's face moves all three.
// Values and hints one size.
pub const PARAM_DISPLAY_FONT: iced::Font = FONT_VALUE;
/// Face of the box's modifier mark ("Ctrl"): [`FONT`], Nunito 750 (`--fw-hint`).
/// Placed at a fixed column, never measured.
pub const PARAM_DISPLAY_HINT_FONT: iced::Font = FONT;
/// Box opacity (outline, inner border and body): opaque (the opaque block).
pub const PARAM_DISPLAY_OPACITY: f32 = 1.0;
/// Body: [`PARAM_BOX_BG`].
pub const PARAM_DISPLAY_BODY: Color = PARAM_BOX_BG;
/// 1 px outline: the body's colour (no outline).
pub const PARAM_DISPLAY_OUTLINE: Color = PARAM_BOX_BG;
/// 1 px inner border: the body's colour (no inner border; A1).
pub const PARAM_DISPLAY_INNER_BORDER: Color = PARAM_BOX_BG;
/// Top sheen: white at this opacity on the inner-border row, fading to 0 — none ("no sheen")
/// …
pub const PARAM_DISPLAY_SHEEN_ALPHA: f32 = 0.0;
/// … at this fraction of the box height.
pub const PARAM_DISPLAY_SHEEN_END: f32 = 0.30;
/// The parameter display's top sheen: this colour at [`PARAM_DISPLAY_SHEEN_ALPHA`].
pub const PARAM_DISPLAY_SHEEN: Color = Color::WHITE;
/// The value box's tint: the band's pop at this opacity, one flat fill over the whole contour,
/// pointer included (`--op-box-tint` / `--bc-box-tint-op`, C4.6; the light
/// palette's `param_display_tint` 0). One α where the three-knot profile was: flat, each knot
/// would hold it.
pub const PARAM_DISPLAY_TINT: f32 = 0.14;
/// ✕ cell shade: none (α 0).
pub const PARAM_DISPLAY_CELL_SHADE: Color = Color::TRANSPARENT;
/// ✕ cell divider and bevel: none (α 0; no ✕-cell line).
pub const PARAM_DISPLAY_CELL_EDGE: Color = with_alpha(PARAM_DISPLAY_BODY, 0.0);
/// Values (frequency, gain, Q, note, slope): `--c-ink`.
pub const PARAM_DISPLAY_VALUE: Color = INK;
/// 🎧 (`--c-ink-2`, `--bc-glyph`).
pub const PARAM_DISPLAY_SOLO: Color = INK_2;
/// 🎧 while the band's Solo is on (the button is held): `--c-chip-on`.
// the held state is shown (user hands-on 2026-11-13); the colour is our own.
pub const PARAM_DISPLAY_SOLO_ON: Color = INK;
/// ✕ glyph (`--c-ink-2`).
pub const PARAM_DISPLAY_DELETE: Color = INK_2;
/// ⇕ (`--c-ink-2`).
pub const PARAM_DISPLAY_UPDOWN: Color = INK_2;
/// Shape icon (`--c-ink-2`).
pub const PARAM_DISPLAY_ICON: Color = INK_2;
/// "Ctrl" hint (`--c-ink-2`).
pub const PARAM_DISPLAY_CTRL: Color = INK_2;
/// ⌄ (`--c-ink-2`).
pub const PARAM_DISPLAY_MENU: Color = INK_2;
/// ⏻ while the band is on (`--c-ink-2`).
pub const PARAM_DISPLAY_POWER_ON: Color = INK_2;
/// ⏻ while the band is bypassed (`--c-ink-3`). UNVERIFIED (§7 item 12): the bypassed ⏻
/// look was never captured.
pub const PARAM_DISPLAY_POWER_BYPASSED_PLACEHOLDER: Color = INK_3;

/// Grey's post area (`--c-anlz-post-fill`): Grey's token, drawn
/// again when the style becomes a choice; until then every window draws Two-tone.
pub const ANALYZER_FILL: Color = rgb(0x13, 0x13, 0x13);
/// The spike view's analyzer line and fill base, opaque (the provisional spike view's own).
pub const SPIKE_ANALYZER_LINE: Color = rgb(0xC3, 0xC8, 0xCF);
/// The spike view's analyzer fill: [`SPIKE_ANALYZER_LINE`] at this opacity.
pub const SPIKE_ANALYZER_FILL_ALPHA: f32 = 0.05;
/// Post-EQ analyzer line (`--c-anlz-post-line`, α 1) …
pub const ANALYZER_POST_LINE: Color = rgb(0x94, 0x94, 0x94);
/// Pre-EQ analyzer line (`--c-anlz-pre-line`), the pre spectrum as a line …
pub const ANALYZER_PRE_LINE: Color = rgb(0x68, 0x68, 0x68);
/// … [`ANALYZER_PRE_LINE_PX`] wide (`--sw-anlz-pre`, C1).
pub const ANALYZER_PRE_LINE_PX: f32 = 1.0;
/// The post line's width, px (`--sw-anlz-post`) …
pub const ANALYZER_POST_LINE_PX: f32 = 1.5;

/// Two-tone, the analyzer's look: the pre line
/// (`--c-anlz-twotone-pre-line`, dark) …
pub const ANALYZER_TWOTONE_PRE_LINE: Color = rgb(0x9E, 0x6E, 0x3C);
/// … the post line (`--c-anlz-twotone-post-line`) …
pub const ANALYZER_TWOTONE_POST_LINE: Color = rgb(0x64, 0x8D, 0xB0);
/// … the post fill, below both lines (`--c-anlz-twotone-post-fill`) …
pub const ANALYZER_TWOTONE_POST_FILL: Color = rgb(0x0A, 0x18, 0x23);
/// … the added fill, post above pre (`--c-anlz-twotone-add-fill`) …
pub const ANALYZER_TWOTONE_ADD_FILL: Color = rgb(0x00, 0x2A, 0x48);
/// … and the cut fill, pre above post (`--c-anlz-twotone-cut-fill`). Each opaque.
pub const ANALYZER_TWOTONE_CUT_FILL: Color = rgb(0x36, 0x1D, 0x00);

/// Prism, the spectrum coloured by frequency, seven stops low → high, each opaque: the area
/// (`--c-anlz-prism-fill-1` … `-7`, dark) …
pub const ANALYZER_PRISM_FILL: [Color; 7] = [
    rgb(0x45, 0x1E, 0x1E),
    rgb(0x41, 0x23, 0x08),
    rgb(0x32, 0x2A, 0x00),
    rgb(0x0C, 0x31, 0x19),
    rgb(0x00, 0x30, 0x33),
    rgb(0x11, 0x2B, 0x46),
    rgb(0x30, 0x24, 0x45),
];
/// … the post line (`--c-anlz-prism-line-*`) …
pub const ANALYZER_PRISM_LINE: [Color; 7] = [
    rgb(0xA7, 0x74, 0x71),
    rgb(0xA1, 0x79, 0x5C),
    rgb(0x8B, 0x81, 0x53),
    rgb(0x61, 0x8A, 0x6B),
    rgb(0x4C, 0x8B, 0x8F),
    rgb(0x64, 0x83, 0xA7),
    rgb(0x89, 0x7A, 0xA5),
];
/// … the pre line (`--c-anlz-prism-pre-*`) …
pub const ANALYZER_PRISM_PRE: [Color; 7] = [
    rgb(0x87, 0x6F, 0x6E),
    rgb(0x82, 0x71, 0x63),
    rgb(0x78, 0x75, 0x61),
    rgb(0x67, 0x79, 0x6B),
    rgb(0x5F, 0x79, 0x7A),
    rgb(0x68, 0x76, 0x86),
    rgb(0x78, 0x72, 0x85),
];
/// … each stop at its frequency, Hz, on the frequency map (`--f-anlz-prism-1` … `-7`).
pub const ANALYZER_PRISM_HZ: [f64; 7] = [20.0, 60.0, 180.0, 550.0, 1700.0, 5000.0, 15000.0];

/// Heat, the spectrum coloured by level, seven stops 0 dB → −90 dB, each opaque: the area
/// (`--c-anlz-heat-fill-1` … `-7`, dark) …
pub const ANALYZER_HEAT_FILL: [Color; 7] = [
    rgb(0x36, 0x28, 0x00),
    rgb(0x40, 0x1E, 0x00),
    rgb(0x45, 0x11, 0x0D),
    rgb(0x39, 0x10, 0x23),
    rgb(0x27, 0x12, 0x2A),
    rgb(0x17, 0x13, 0x27),
    rgb(0x0B, 0x11, 0x1E),
];
/// … the post line (`--c-anlz-heat-line-*`) …
pub const ANALYZER_HEAT_LINE: [Color; 7] = [
    rgb(0xA1, 0x8C, 0x57),
    rgb(0xAF, 0x81, 0x5E),
    rgb(0xB2, 0x78, 0x6F),
    rgb(0xAA, 0x72, 0x87),
    rgb(0x96, 0x72, 0x9C),
    rgb(0x7B, 0x73, 0xA4),
    rgb(0x62, 0x73, 0xA1),
];
/// … the pre line (`--c-anlz-heat-pre-*`) …
pub const ANALYZER_HEAT_PRE: [Color; 7] = [
    rgb(0x7C, 0x75, 0x65),
    rgb(0x7E, 0x70, 0x65),
    rgb(0x7F, 0x6B, 0x68),
    rgb(0x79, 0x67, 0x6E),
    rgb(0x70, 0x65, 0x72),
    rgb(0x66, 0x64, 0x74),
    rgb(0x60, 0x66, 0x75),
];
/// … each stop at its level, dB, on the analyzer's map at the chosen range
/// (`--db-anlz-heat-1` … `-7`).
pub const ANALYZER_HEAT_DB: [f64; 7] = [0.0, -12.0, -24.0, -36.0, -50.0, -66.0, -90.0];
/// Top chrome and bottom strip fill (`--c-bar`; their shapes stay); the shaped
/// bar fill's levels are derived from it (`chrome::constants`).
pub const BAR_BG: Color = rgb(0x13, 0x13, 0x13);
/// The bars' normal text and icons (`--c-ink`).
pub const BAR_TEXT: Color = INK;
/// The dim analyzer label (`--c-ink-2`).
pub const BAR_TEXT_DIM: Color = INK_2;
/// Disabled bar controls (undo / redo with nothing to undo, an inactive "Copy" and "B";
/// `--c-ink-3`).
pub const BAR_TEXT_DISABLED: Color = INK_3;
/// The preset name once the state is no longer the preset's (`--c-ink-2`): between the normal
/// and disabled tones.
pub const BAR_TEXT_MODIFIED: Color = INK_2;

// ---- The typed fields: the field takes its
// host's well and value ink, so only the caret and the selection have colours of their own.

/// The selection under a typed field's selected text, dark (`--c-text-select`): the
/// brand pink at 0.34 over the field's well; light rgba(224, 16, 122, 0.22), the light palette's
/// `entry_selection`.
pub const TEXT_SELECT: Color = with_alpha(rgb(0xFF, 0x5C, 0xAA), 0.34);
/// A typed field's caret, dark (`--c-caret`); light `#E0107A`, the light palette's
/// `entry_caret`.
pub const ENTRY_CARET: Color = rgb(0xFF, 0x5C, 0xAA);

// ---- The roles' palette fields ---------------------------------------------------------------

/// Text and marks on the brand pink (`--c-brand-on`).
pub const BRAND_ON: Color = PLOT;
/// A chip held on (`--c-chip-on`).
pub const BAR_CHIP_ON: Color = INK;
/// Text on a chip held on (`--c-chip-on-text`).
pub const BAR_CHIP_ON_TEXT: Color = PLOT;
/// A well (`--c-well`).
pub const WELL: Color = PLOT;
/// A chosen cell, the Dynamic switch or Auto on and dimmed: its word or glyph on the faded
/// engaged fill, dark (`--bc-dyn-dim-on` = `--c-chip-on-text`; light `--c-ink`, the light
/// palette's `bc_dyn_dim_on`).
pub const BC_DYN_DIM_ON: Color = BAR_CHIP_ON_TEXT;
/// The dynamic band's span over the plot, dark (`--op-dyn-span` 0.16; light 0.14, the light
/// palette's `dyn_span_op`).
pub const DYN_SPAN_OP: f32 = 0.16;
/// The Free detector's region over the plot, dark (`--op-dyn-det` 0.08; light 0.06, the light
/// palette's `dyn_det_op`).
pub const DYN_DET_OP: f32 = 0.08;

/// Status line on top of the global bypass button (`#E5484D`, `status_bypass`).
pub const STATUS_BYPASS: Color = rgb(0xE5, 0x48, 0x4D);
/// Status line for freeze / phase invert (`#4C9BE8`, `status_blue`).
pub const STATUS_BLUE: Color = rgb(0x4C, 0x9B, 0xE8);
/// Status line for auto gain (`#F2C14E`, `status_yellow`).
pub const STATUS_YELLOW: Color = rgb(0xF2, 0xC1, 0x4E);
/// Status line for character mode (`#F28C3B`, `status_orange`).
pub const STATUS_ORANGE: Color = rgb(0xF2, 0x8C, 0x3B);
/// Neutral status line (`#B8BEC6`, `status_neutral`).
pub const STATUS_NEUTRAL: Color = rgb(0xB8, 0xBE, 0xC6);
/// Status line width on top of the bar buttons, px.
pub const STATUS_LINE_PX: f32 = 2.0;
/// Output meter colour at the top (`#F2C14E`, `meter_top`) …
pub const METER_TOP: Color = rgb(0xF2, 0xC1, 0x4E);
/// … and at the bottom (`#49B86B`, `meter_bottom`).
pub const METER_BOTTOM: Color = rgb(0x49, 0xB8, 0x6B);
/// Headphones (solo) icon background while soloing (`#E5484D`, `solo_active`).
pub const SOLO_ACTIVE: Color = rgb(0xE5, 0x48, 0x4D);
/// Dimming for bypassed bands, solo and global bypass (`#0F1216` at α 0.55, `dim_overlay`;
/// provisional levels).
pub const DIM_OVERLAY: Color = with_alpha(rgb(0x0F, 0x12, 0x16), 0.55);

// ---- Solo picture (`graph::draw::solo`) --------------------
// What appears while a band is soloed is function; how dark, which colour and how
// wide are SauceEQ's own, here so the re-design changes them in one place.

// While a band is soloed the other bands' curves and fills and the summed curve and fill are
// drawn at `DIM`, `--op-dim` (`graph::draw::solo::Dim`).

/// `--op-solo-veil`, dark: while a band is soloed the plot outside the range it is
/// heard in lies under `--c-plot` (the palette's `display_bg_mid`) at this opacity, flat, from
/// each edge's centre line out (what is drawn there fades toward the
/// ground, the plain ground stays as it is). Light 0.72, the light palette's `solo_veil`.
pub const SOLO_VEIL: f32 = 0.70;
/// `--sw-solo-edge`: each edge of the solo range, whole px, in the soloed band's line
/// tone on the two columns c − 1 and c either side of its centre line.
pub const SOLO_EDGE_PX: f32 = 2.0;
// Even and whole: the edge's centre line lies between two pixel columns (`graph::draw::solo`).
const _: () = assert!(SOLO_EDGE_PX >= 2.0 && (SOLO_EDGE_PX as u32).is_multiple_of(2));
const _: () = assert!(SOLO_EDGE_PX as u32 as f32 == SOLO_EDGE_PX);

// ---- Scene stand-ins (`scenes/*`; fixtures, not the product's look) ----
/// The `overlay-states` scene's stand-in node: its light disc.
pub const SCENE_NODE_MARK_LIGHT: Color = Color::WHITE;

/// Panel accent: the selected band's colour for a single selection, [`INK_2`] for a
/// multi-selection (`band` = `None`; the multi-selection's line). Colours the
/// knob arcs, the hump border and the hump tint. The dark palette's [`Palette::panel_accent`].
#[must_use]
pub const fn panel_accent(band: Option<Color>) -> Color {
    DARK.panel_accent(band)
}

// ---------------------------------------------------------------------------------------
// The palette of the current mode
// ---------------------------------------------------------------------------------------

/// The window's colour mode. The app holds one ([`crate::app::SauceApp::with_mode`]), dark by
/// default (today's look); only the code that builds the app and the render harness's mode
/// parameter set it. Written `theme::Mode` where another `Mode` is in scope.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    /// [`DARK`].
    #[default]
    Dark,
    /// [`LIGHT`] (today's dark values until a surface slice fills it).
    Light,
}

/// One colour per drawn colour role: each theme colour constant read outside the theme, the
/// field named as the constant in snake case (with its module for those of
/// [`panel`]), and eight derived roles named for their item. Two instances, [`DARK`] and
/// [`LIGHT`]; draw code reads the current mode's through
/// [`palette`]. Opacities and level offsets are shared constants, except the eight opacities
/// whose value differs by mode, which are fields of their constant's name.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    // Display background
    pub display_bg_stops: [(f32, Color); 9],
    pub display_bg_top: Color,
    pub display_bg_mid: Color,
    pub display_bg_bottom: Color,
    // Display roles
    pub accent: Color,
    pub label_dim: Color,
    pub scale_gray: Color,
    pub bypass_on: Color,
    pub meter_bar: Color,
    pub meter_hold: Color,
    pub meter_clip: Color,
    pub curve_edge: Color,
    // Nodes, readout, bands
    pub node_selected_ring: Color,
    pub hover_readout_text: Color,
    pub band_hues: [Color; 8],
    // Panel, parameter box, menus
    pub menu_bg: Color,
    pub menu_text: Color,
    pub menu_highlight: Color,
    pub menu_highlight_text: Color,
    pub tooltip_bg_bottom: Color,
    pub tooltip_shadow: Color,
    pub menu_border: Color,
    pub bar_item_open_fill: Color,
    pub param_box_bg: Color,
    pub panel_bg: Color,
    pub panel_text: Color,
    pub panel_text_secondary: Color,
    pub knob_body_top: Color,
    pub knob_track: Color,
    pub panel_ink_dim: Color,
    pub knob_outline: Color,
    pub param_box_value: Color,
    // Parameter display
    pub param_display_body: Color,
    pub param_display_outline: Color,
    pub param_display_inner_border: Color,
    pub param_display_sheen: Color,
    pub param_display_cell_shade: Color,
    pub param_display_cell_edge: Color,
    pub param_display_value: Color,
    pub param_display_solo: Color,
    pub param_display_solo_on: Color,
    pub param_display_delete: Color,
    pub param_display_updown: Color,
    pub param_display_icon: Color,
    pub param_display_ctrl: Color,
    pub param_display_menu: Color,
    pub param_display_power_on: Color,
    pub param_display_power_bypassed_placeholder: Color,
    // Analyzer
    pub analyzer_fill: Color,
    pub spike_analyzer_line: Color,
    pub analyzer_post_line: Color,
    // Bar, status, bypass, solo
    pub bar_bg: Color,
    pub bar_text: Color,
    pub bar_text_dim: Color,
    pub bar_text_disabled: Color,
    pub bar_text_modified: Color,
    pub status_bypass: Color,
    pub status_blue: Color,
    pub status_yellow: Color,
    pub status_neutral: Color,
    // Scene stand-ins, panel menus
    pub scene_node_mark_light: Color,
    pub panel_menu_shadow: Color,
    // The roles first drawn with the palette ("the one that first draws one adds its
    // field"); `analyzer_pre_line` is drawn from part c.
    pub grid_minor: Color,
    pub grid_decade: Color,
    pub grid_zero_db: Color,
    // A minor vertical line near the pointer.
    pub grid_near: Color,
    pub bar_chip: Color,
    pub ink: Color,
    pub ink_2: Color,
    pub ink_3: Color,
    pub sum_curve: Color,
    pub sum_fill: Color,
    pub meter_track: Color,
    pub analyzer_pre_line: Color,
    // Two-tone's five colours.
    pub analyzer_twotone_pre_line: Color,
    pub analyzer_twotone_post_line: Color,
    pub analyzer_twotone_post_fill: Color,
    pub analyzer_twotone_add_fill: Color,
    pub analyzer_twotone_cut_fill: Color,
    // Prism's and Heat's seven stops a role.
    pub analyzer_prism_fill: [Color; 7],
    pub analyzer_prism_line: [Color; 7],
    pub analyzer_prism_pre: [Color; 7],
    pub analyzer_heat_fill: [Color; 7],
    pub analyzer_heat_line: [Color; 7],
    pub analyzer_heat_pre: [Color; 7],
    pub band_pops: [Color; 8],
    pub band_multi_pop: Color,
    // The text on a pop block: `--band-pop-text`, a value
    // in each mode (the box's number chip).
    pub band_pop_text: Color,
    // The number block's step buttons.
    pub panel_step_fill: Color,
    pub menu_text_disabled: Color,
    pub tooltip_text: Color,
    pub tooltip_title: Color,
    // The bar's roles: the block's pointed-at step, the engaged
    // block and its text, the brand block and its text and steps.
    pub chip_hover: Color,
    pub bar_chip_on: Color,
    pub bar_chip_on_text: Color,
    pub brand: Color,
    pub brand_on: Color,
    pub brand_hover: Color,
    pub brand_press: Color,
    // The lists' wells (`--c-well`).
    pub well: Color,
    // The dynamic band's one role with a value per mode, and its two opacities.
    pub bc_dyn_dim_on: Color,
    pub dyn_span_op: f32,
    pub dyn_det_op: f32,
    // The opacities with a value per mode.
    pub band_curve_alpha: f32,
    pub node_stem_alpha: f32,
    pub fill_selected: f32,
    pub fill_hover: f32,
    pub fill_bypassed: f32,
    pub fill_sum: f32,
    pub panel_tint: f32,
    pub param_display_tint: f32,
    // The dot's opacities, a value per mode.
    pub plate_alpha: f32,
    pub dot_bypassed_alpha: f32,
    // The dot knock-out's opacity and the dimmed
    // dot's number ink.
    pub dot_ko_alpha: f32,
    pub dot_ink_dim: Color,
    // The bypassed knob labels' opacity, a value per mode.
    pub dim_text_alpha: f32,
    // The well's two tints, a value per mode.
    pub well_hover: f32,
    pub well_press: f32,
    // The lasso's interior opacity, a value per mode.
    pub lasso_fill_op: f32,
    // The solo veil's opacity, a value per mode.
    pub solo_veil: f32,
    // The typed field's caret (`--c-caret`).
    pub entry_caret: Color,
    // Derived roles: a derived item's own role where the constant it takes is
    // drawn for another purpose too — the dB labels, the range text, the typed field's selection,
    // the hover panels' fill.
    pub db_label: Color,
    pub range_text: Color,
    pub entry_selection: Color,
    pub hoverpanel_fill: Color,
}

impl Palette {
    /// Colour of the band at 0-based `index` from this palette's hues: [`band_colour`]'s rule.
    #[must_use]
    pub const fn band_colour(&self, index: usize) -> Color {
        const fn mix(v: f32, quarters: u16) -> u8 {
            let c = (v * 255.0 + 0.5) as u16;
            let grey = BAND_TIER_GREY as u16;
            ((c * quarters + grey * (4 - quarters) + 2) / 4) as u8
        }
        let hue = self.band_hues[index % self.band_hues.len()];
        let q = BAND_TIER_QUARTERS[(index / self.band_hues.len()) % BAND_TIER_QUARTERS.len()];
        rgb(mix(hue.r, q), mix(hue.g, q), mix(hue.b, q))
    }

    /// The failure message's edge and badge (`--c-fail`): a role that
    /// borrows a value (the `= --x` form) — this palette's `--c-meter-over`
    /// ([`Self::meter_clip`]), one value, one source.
    #[must_use]
    pub const fn fail(&self) -> Color {
        self.meter_clip
    }

    /// The failure badge's bar (`--c-fail-on` = `--c-plot`, L-1): this palette's plot ground
    /// ([`Self::display_bg_mid`]), ink on [`Self::fail`].
    #[must_use]
    pub const fn fail_on(&self) -> Color {
        self.display_bg_mid
    }

    /// [`panel_accent`]'s rule with this palette's multi-selection line ([`INK_2`]'s field).
    #[must_use]
    pub const fn panel_accent(&self, band: Option<Color>) -> Color {
        match band {
            Some(colour) => colour,
            None => self.ink_2,
        }
    }

    /// The pop tone that goes with the line tone `line` (`--b-pop` for `--b-line`): the band's
    /// pop for one of the eight band lines (bands 9 – 24 repeat them), [`Self::band_multi_pop`]
    /// for the several-bands line [`Self::ink_2`] and for any other line (a knob that shows no
    /// one band). The band knobs' hover and press tints take it from their arc's colour.
    #[must_use]
    pub fn pop_of(&self, line: Color) -> Color {
        (0..self.band_hues.len())
            .find(|&i| self.band_colour(i) == line)
            .map_or(self.band_multi_pop, |i| self.band_pop(i))
    }

    /// The band controls' number block for the band whose line tone is `line` and pop tone
    /// `pop` (`--b-line`, `--b-pop`; several bands: [`Self::ink_2`], [`Self::band_multi_pop`]) —
    /// the `--bc-id-bg`, `--bc-id-text`, `--bc-id-step`, `--bc-id-glyph` tokens (
    /// `number_block(i)`, `PANEL_STEP_FILL`, `PANEL_STEP_GLYPH`). Where
    /// the block carries the band's pop ([`Self::panel_tint`] above 0, the dark mode)
    /// the number block is the pop, its number and chevrons `--band-pop-text`; elsewhere (light)
    /// a `--c-well` tile ([`Self::knob_body_top`], the interim field for `--c-well` until slice
    /// lists add `well`), the number in the line tone and the chevrons in `--c-ink-2`. The
    /// steps are [`Self::panel_step_fill`] in both.
    #[must_use]
    pub fn number_block(&self, line: Color, pop: Color) -> NumberBlock {
        let on_pop = self.panel_tint > 0.0;
        NumberBlock {
            ground: if on_pop { pop } else { self.knob_body_top },
            text: if on_pop { self.band_pop_text } else { line },
            step: self.panel_step_fill,
            glyph: if on_pop {
                self.band_pop_text
            } else {
                self.ink_2
            },
        }
    }

    /// The dynamic band's roles (`--dyn-*`) for the band whose line tone is `line` and pop tone
    /// `pop` (`--b-line`, `--b-pop`; several bands: [`Self::ink_2`], [`Self::band_multi_pop`]);
    /// `--b-on` is the plot ground for every band and for several. Each role borrows a value
    /// (the `= --x` form), one rule for all 24 bands.
    #[must_use]
    pub const fn dyn_roles(&self, line: Color, pop: Color) -> DynRoles {
        DynRoles {
            span: pop,
            range_line: line,
            static_line: line,
            handle: line,
            bead: line,
            det: pop,
            det_line: line,
            tab: line,
            tab_glyph: self.display_bg_mid,
            bar_over: line,
            bar_move: line,
            handle_edge: self.display_bg_mid,
            bead_edge: self.display_bg_mid,
            handle_ring: self.ink,
            tick: self.ink,
            bar_track: self.knob_track,
            bar_level: self.ink_3,
            rule: self.menu_border,
            dim_on: self.bc_dyn_dim_on,
        }
    }

    /// The pop tone of the band at 0-based `index` (`--band-n-pop`):
    /// `band_pops[index % 8]`, bands 9 – 24 repeating 1 – 8.
    #[must_use]
    pub const fn band_pop(&self, index: usize) -> Color {
        self.band_pops[index % self.band_pops.len()]
    }

    /// [`display_bg_at`]'s rule over this palette's stops.
    #[must_use]
    pub fn display_bg_at(&self, y_fraction: f32) -> Color {
        let stops = &self.display_bg_stops;
        let (first, last) = (stops[0], stops[stops.len() - 1]);
        if y_fraction.is_nan() || y_fraction <= first.0 {
            return first.1;
        }
        for pair in stops.windows(2) {
            let ((y0, c0), (y1, c1)) = (pair[0], pair[1]);
            if y_fraction <= y1 {
                let t = (y_fraction - y0) / (y1 - y0);
                let mix = |a: f32, b: f32| a + (b - a) * t;
                return Color::from_rgb(mix(c0.r, c1.r), mix(c0.g, c1.g), mix(c0.b, c1.b));
            }
        }
        last.1
    }
}

/// The band controls' number block's colours for one band ([`Palette::number_block`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumberBlock {
    /// The block (`--bc-id-bg`).
    pub ground: Color,
    /// The band number and the several-bands mark (`--bc-id-text`).
    pub text: Color,
    /// The two step buttons, laid over the ground (`--bc-id-step`).
    pub step: Color,
    /// The steps' chevrons (`--bc-id-glyph`).
    pub glyph: Color,
}

/// The dynamic band's colour roles for one band or several ([`Palette::dyn_roles`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DynRoles {
    /// The span (`--dyn-span`, at the palette's `dyn_span_op`).
    pub span: Color,
    /// The span's far edge, dashed (`--dyn-range-line`).
    pub range_line: Color,
    /// The static reference under a moving curve (`--dyn-static-line`).
    pub static_line: Color,
    /// The range handle's pill (`--dyn-handle`).
    pub handle: Color,
    /// The bead's stroke at rest, its fill while moving (`--dyn-bead`).
    pub bead: Color,
    /// The Free region (`--dyn-det`, at the palette's `dyn_det_op`).
    pub det: Color,
    /// The region's corner lines, dashed (`--dyn-det-line`).
    pub det_line: Color,
    /// A corner tab (`--dyn-tab`).
    pub tab: Color,
    /// The bracket on a tab (`--dyn-tab-glyph`).
    pub tab_glyph: Color,
    /// The level bar past the threshold (`--dyn-bar-over`).
    pub bar_over: Color,
    /// The move bar's fill (`--dyn-bar-move`).
    pub bar_move: Color,
    /// The handle's knock-out edge and its notch (`--dyn-handle-edge`).
    pub handle_edge: Color,
    /// The moving bead's knock-out edge (`--dyn-bead-edge`).
    pub bead_edge: Color,
    /// The handle's ring pointed at, and its fill dragged (`--dyn-handle-ring`).
    pub handle_ring: Color,
    /// The threshold tick on the level bar (`--dyn-tick`).
    pub tick: Color,
    /// The two bars' track (`--dyn-bar-track`).
    pub bar_track: Color,
    /// The level bar up to the threshold (`--dyn-bar-level`).
    pub bar_level: Color,
    /// The rule parting the section from the 441 part (`--dyn-rule`).
    pub rule: Color,
    /// A chosen cell, the switch or Auto on and dimmed: its word or glyph (`--bc-dyn-dim-on`).
    pub dim_on: Color,
}

/// The dark mode's palette: every field the theme constant of its name, a derived role the
/// constant its item takes (one initialiser, each constant by name, nothing re-derived; the name
/// check in `theme/tests.rs` reads it as text).
pub const DARK: Palette = Palette {
    display_bg_stops: DISPLAY_BG_STOPS,
    display_bg_top: DISPLAY_BG_TOP,
    display_bg_mid: DISPLAY_BG_MID,
    display_bg_bottom: DISPLAY_BG_BOTTOM,
    accent: ACCENT,
    label_dim: LABEL_DIM,
    scale_gray: SCALE_GRAY,
    bypass_on: BYPASS_ON,
    meter_bar: METER_BAR,
    meter_hold: METER_HOLD,
    meter_clip: METER_CLIP,
    curve_edge: CURVE_EDGE,
    node_selected_ring: NODE_SELECTED_RING,
    hover_readout_text: HOVER_READOUT_TEXT,
    band_hues: BAND_HUES,
    menu_bg: MENU_BG,
    menu_text: MENU_TEXT,
    menu_highlight: MENU_HIGHLIGHT,
    menu_highlight_text: MENU_HIGHLIGHT_TEXT,
    tooltip_bg_bottom: TOOLTIP_BG_BOTTOM,
    tooltip_shadow: TOOLTIP_SHADOW,
    menu_border: MENU_BORDER,
    bar_item_open_fill: BAR_ITEM_OPEN_FILL,
    param_box_bg: PARAM_BOX_BG,
    panel_bg: PANEL_BG,
    panel_text: PANEL_TEXT,
    panel_text_secondary: PANEL_TEXT_SECONDARY,
    knob_body_top: KNOB_BODY_TOP,
    knob_track: KNOB_TRACK,
    panel_ink_dim: PANEL_INK_DIM,
    knob_outline: KNOB_OUTLINE,
    param_box_value: PARAM_BOX_VALUE,
    param_display_body: PARAM_DISPLAY_BODY,
    param_display_outline: PARAM_DISPLAY_OUTLINE,
    param_display_inner_border: PARAM_DISPLAY_INNER_BORDER,
    param_display_sheen: PARAM_DISPLAY_SHEEN,
    param_display_cell_shade: PARAM_DISPLAY_CELL_SHADE,
    param_display_cell_edge: PARAM_DISPLAY_CELL_EDGE,
    param_display_value: PARAM_DISPLAY_VALUE,
    param_display_solo: PARAM_DISPLAY_SOLO,
    param_display_solo_on: PARAM_DISPLAY_SOLO_ON,
    param_display_delete: PARAM_DISPLAY_DELETE,
    param_display_updown: PARAM_DISPLAY_UPDOWN,
    param_display_icon: PARAM_DISPLAY_ICON,
    param_display_ctrl: PARAM_DISPLAY_CTRL,
    param_display_menu: PARAM_DISPLAY_MENU,
    param_display_power_on: PARAM_DISPLAY_POWER_ON,
    param_display_power_bypassed_placeholder: PARAM_DISPLAY_POWER_BYPASSED_PLACEHOLDER,
    analyzer_fill: ANALYZER_FILL,
    spike_analyzer_line: SPIKE_ANALYZER_LINE,
    analyzer_post_line: ANALYZER_POST_LINE,
    bar_bg: BAR_BG,
    bar_text: BAR_TEXT,
    bar_text_dim: BAR_TEXT_DIM,
    bar_text_disabled: BAR_TEXT_DISABLED,
    bar_text_modified: BAR_TEXT_MODIFIED,
    status_bypass: STATUS_BYPASS,
    status_blue: STATUS_BLUE,
    status_yellow: STATUS_YELLOW,
    status_neutral: STATUS_NEUTRAL,
    scene_node_mark_light: SCENE_NODE_MARK_LIGHT,
    panel_menu_shadow: panel::MENU_SHADOW,
    grid_minor: GRID_MINOR,
    grid_decade: GRID_DECADE,
    grid_zero_db: GRID_ZERO_DB,
    grid_near: GRID_NEAR,
    bar_chip: BAR_CHIP,
    ink: INK,
    ink_2: INK_2,
    ink_3: INK_3,
    sum_curve: SUM_CURVE,
    sum_fill: SUM_FILL,
    meter_track: METER_TRACK,
    analyzer_pre_line: ANALYZER_PRE_LINE,
    analyzer_twotone_pre_line: ANALYZER_TWOTONE_PRE_LINE,
    analyzer_twotone_post_line: ANALYZER_TWOTONE_POST_LINE,
    analyzer_twotone_post_fill: ANALYZER_TWOTONE_POST_FILL,
    analyzer_twotone_add_fill: ANALYZER_TWOTONE_ADD_FILL,
    analyzer_twotone_cut_fill: ANALYZER_TWOTONE_CUT_FILL,
    analyzer_prism_fill: ANALYZER_PRISM_FILL,
    analyzer_prism_line: ANALYZER_PRISM_LINE,
    analyzer_prism_pre: ANALYZER_PRISM_PRE,
    analyzer_heat_fill: ANALYZER_HEAT_FILL,
    analyzer_heat_line: ANALYZER_HEAT_LINE,
    analyzer_heat_pre: ANALYZER_HEAT_PRE,
    band_pops: BAND_POPS,
    band_multi_pop: BAND_MULTI_POP,
    band_pop_text: BAND_POP_TEXT,
    panel_step_fill: PANEL_STEP_FILL,
    menu_text_disabled: MENU_TEXT_DISABLED,
    tooltip_text: TOOLTIP_TEXT,
    tooltip_title: TOOLTIP_TITLE,
    chip_hover: CHIP_HOVER,
    bar_chip_on: BAR_CHIP_ON,
    bar_chip_on_text: BAR_CHIP_ON_TEXT,
    brand: BRAND,
    brand_on: BRAND_ON,
    brand_hover: BRAND_HOVER,
    brand_press: BRAND_PRESS,
    well: WELL,
    bc_dyn_dim_on: BC_DYN_DIM_ON,
    dyn_span_op: DYN_SPAN_OP,
    dyn_det_op: DYN_DET_OP,
    band_curve_alpha: BAND_CURVE_ALPHA,
    node_stem_alpha: NODE_STEM_ALPHA,
    fill_selected: FILL_SELECTED,
    fill_hover: FILL_HOVER,
    fill_bypassed: FILL_BYPASSED,
    fill_sum: FILL_SUM,
    panel_tint: PANEL_TINT,
    param_display_tint: PARAM_DISPLAY_TINT,
    plate_alpha: PLATE_ALPHA,
    dot_bypassed_alpha: DOT_BYPASSED_ALPHA,
    dot_ko_alpha: DOT_KO_ALPHA,
    dot_ink_dim: DOT_INK_DIM,
    dim_text_alpha: DIM_TEXT_ALPHA,
    well_hover: WELL_HOVER,
    well_press: WELL_PRESS,
    lasso_fill_op: LASSO_FILL_OP,
    solo_veil: SOLO_VEIL,
    entry_caret: ENTRY_CARET,
    db_label: LABEL_DIM,
    range_text: INK,
    entry_selection: TEXT_SELECT,
    hoverpanel_fill: DRAWER,
};

// The light column (soft's light set, treatment A): one value per
// token, read only by [`LIGHT`].
const L_PLOT: Color = rgb(0xFF, 0xFF, 0xFF);
const L_BAR: Color = rgb(0xF4, 0xF1, 0xF7);
const L_CHIP: Color = rgb(0xE8, 0xE3, 0xEE);
const L_CHIP_PRESS: Color = rgb(0xD2, 0xCA, 0xDD);
const L_BRAND: Color = rgb(0xE0, 0x10, 0x7A);
const L_INK: Color = rgb(0x1D, 0x15, 0x24);
const L_INK_2: Color = rgb(0x5D, 0x54, 0x69);
const L_INK_3: Color = rgb(0x7F, 0x76, 0x8A);
const L_DRAWER: Color = rgb(0xDF, 0xD9, 0xE7);
const L_CHIP_HOVER: Color = rgb(0xDD, 0xD6, 0xE6);
const L_BRAND_HOVER: Color = rgb(0xC5, 0x11, 0x6E);
const L_BRAND_PRESS: Color = rgb(0xAD, 0x11, 0x64);

/// The light mode's palette (light column): every role the slice fills,
/// the rest the dark one's (`..DARK`; slice "Provisional"). Never told apart from [`DARK`] by
/// address.
pub const LIGHT: Palette = Palette {
    display_bg_stops: flat_stops(DISPLAY_BG_STOPS, L_PLOT),
    display_bg_top: L_PLOT,
    display_bg_mid: L_PLOT,
    display_bg_bottom: L_PLOT,
    accent: L_BRAND,
    label_dim: L_INK_2,
    scale_gray: rgb(0x65, 0x5A, 0x77),
    bypass_on: L_BRAND,
    meter_bar: rgb(0xE0, 0x10, 0x7A),
    meter_hold: L_INK,
    meter_clip: rgb(0xC4, 0x2B, 0x3A),
    curve_edge: L_PLOT,
    hover_readout_text: L_INK,
    band_hues: [
        rgb(0x2F, 0x5B, 0xD8),
        rgb(0xB8, 0x4A, 0x00),
        rgb(0x12, 0x7A, 0x40),
        rgb(0x7A, 0x3C, 0xE0),
        rgb(0x8A, 0x63, 0x00),
        rgb(0x00, 0x74, 0x8A),
        rgb(0xC4, 0x2B, 0x3A),
        rgb(0x4C, 0x78, 0x00),
    ],
    menu_bg: L_DRAWER,
    menu_text: L_INK,
    menu_highlight: L_BRAND,
    menu_highlight_text: L_PLOT,
    tooltip_bg_bottom: L_INK,
    menu_border: rgb(0xBD, 0xB3, 0xCA),
    bar_item_open_fill: L_CHIP_PRESS,
    param_box_bg: L_DRAWER,
    panel_bg: L_DRAWER,
    panel_text: L_INK,
    panel_text_secondary: L_INK_2,
    knob_body_top: L_PLOT,
    knob_track: rgb(0xE3, 0xDE, 0xE9),
    panel_ink_dim: L_INK_3,
    knob_outline: Color::TRANSPARENT,
    param_box_value: L_INK,
    param_display_body: L_DRAWER,
    param_display_outline: L_DRAWER,
    param_display_inner_border: L_DRAWER,
    param_display_cell_shade: Color::TRANSPARENT,
    param_display_value: L_INK,
    param_display_solo: L_INK_2,
    param_display_solo_on: L_INK,
    param_display_delete: L_INK_2,
    param_display_updown: L_INK_2,
    param_display_icon: L_INK_2,
    param_display_ctrl: L_INK_2,
    param_display_menu: L_INK_2,
    param_display_power_on: L_INK_2,
    param_display_power_bypassed_placeholder: L_INK_3,
    analyzer_fill: rgb(0xF3, 0xF0, 0xF7),
    analyzer_post_line: rgb(0x6F, 0x64, 0x82),
    bar_bg: L_BAR,
    bar_text: L_INK,
    bar_text_dim: L_INK_2,
    bar_text_disabled: L_INK_3,
    bar_text_modified: L_INK_2,
    grid_minor: rgb(0xF0, 0xED, 0xF3),
    grid_decade: rgb(0xE3, 0xDE, 0xE9),
    grid_zero_db: rgb(0xCC, 0xC4, 0xD6),
    // The grid's near line, the light column.
    grid_near: rgb(0xD3, 0xCC, 0xDC),
    bar_chip: L_CHIP,
    ink: L_INK,
    ink_2: L_INK_2,
    ink_3: L_INK_3,
    sum_curve: L_INK,
    sum_fill: L_INK,
    meter_track: rgb(0xEC, 0xE7, 0xF1),
    // A shade darker than the dark one.
    analyzer_pre_line: rgb(0x8B, 0x81, 0x9C),
    // Two-tone's light column; the dot knock-out's light ground.
    analyzer_twotone_pre_line: rgb(0xA1, 0x80, 0x61),
    analyzer_twotone_post_line: rgb(0x54, 0x6F, 0x88),
    analyzer_twotone_post_fill: rgb(0xF6, 0xFB, 0xFF),
    analyzer_twotone_add_fill: rgb(0xE9, 0xF5, 0xFF),
    analyzer_twotone_cut_fill: rgb(0xFF, 0xF1, 0xE5),
    // Prism's and Heat's light columns.
    analyzer_prism_fill: [
        rgb(0xFF, 0xF0, 0xF0),
        rgb(0xFF, 0xF0, 0xE6),
        rgb(0xFA, 0xF4, 0xD6),
        rgb(0xDF, 0xFB, 0xE5),
        rgb(0xD5, 0xFB, 0xFD),
        rgb(0xEB, 0xF4, 0xFF),
        rgb(0xF6, 0xF2, 0xFF),
    ],
    analyzer_prism_line: [
        rgb(0x8C, 0x69, 0x68),
        rgb(0x87, 0x6D, 0x59),
        rgb(0x79, 0x72, 0x54),
        rgb(0x5D, 0x78, 0x63),
        rgb(0x51, 0x79, 0x7B),
        rgb(0x5F, 0x74, 0x8C),
        rgb(0x77, 0x6D, 0x8A),
    ],
    analyzer_prism_pre: [
        rgb(0x9D, 0x85, 0x83),
        rgb(0x99, 0x87, 0x79),
        rgb(0x8F, 0x8B, 0x76),
        rgb(0x7C, 0x8F, 0x80),
        rgb(0x75, 0x90, 0x91),
        rgb(0x7E, 0x8C, 0x9D),
        rgb(0x8E, 0x88, 0x9C),
    ],
    analyzer_heat_fill: [
        rgb(0xFF, 0xF2, 0xD2),
        rgb(0xFF, 0xF1, 0xE8),
        rgb(0xFF, 0xF2, 0xF0),
        rgb(0xFF, 0xF5, 0xF9),
        rgb(0xFE, 0xF7, 0xFF),
        rgb(0xFB, 0xFA, 0xFF),
        rgb(0xFB, 0xFC, 0xFF),
    ],
    analyzer_heat_line: [
        rgb(0x7E, 0x6D, 0x46),
        rgb(0x8D, 0x69, 0x4F),
        rgb(0x94, 0x66, 0x60),
        rgb(0x92, 0x67, 0x77),
        rgb(0x87, 0x6B, 0x8C),
        rgb(0x78, 0x71, 0x98),
        rgb(0x67, 0x76, 0x9B),
    ],
    analyzer_heat_pre: [
        rgb(0x90, 0x89, 0x79),
        rgb(0x97, 0x88, 0x7D),
        rgb(0x9B, 0x86, 0x83),
        rgb(0x99, 0x86, 0x8C),
        rgb(0x93, 0x87, 0x95),
        rgb(0x8C, 0x89, 0x9A),
        rgb(0x84, 0x8B, 0x9B),
    ],
    band_pops: BAND_POPS,
    band_multi_pop: rgb(0xC9, 0xC1, 0xD4),
    // The light column: `--band-pop-text`.
    band_pop_text: L_INK,
    // The light column: `--c-on-neutral-overlay`.
    panel_step_fill: with_alpha(L_INK, 0.07),
    menu_text_disabled: L_INK_3,
    tooltip_text: L_PLOT,
    tooltip_title: rgb(0xCF, 0xC6, 0xDA),
    // The bar's roles, the light column.
    chip_hover: L_CHIP_HOVER,
    bar_chip_on: L_INK,
    bar_chip_on_text: L_PLOT,
    brand: L_BRAND,
    brand_on: L_PLOT,
    brand_hover: L_BRAND_HOVER,
    brand_press: L_BRAND_PRESS,
    // The light column: `--c-well`.
    well: L_PLOT,
    // The light column: `--bc-dyn-dim-on`, `--op-dyn-span`, `--op-dyn-det`.
    bc_dyn_dim_on: L_INK,
    dyn_span_op: 0.14,
    dyn_det_op: 0.06,
    // The light column: `--c-caret`, `--c-text-select`.
    entry_caret: rgb(0xE0, 0x10, 0x7A),
    entry_selection: with_alpha(rgb(0xE0, 0x10, 0x7A), 0.22),
    db_label: L_INK_2,
    range_text: L_INK,
    // The light column; `band_curve_alpha` 0.80.
    band_curve_alpha: 0.80,
    node_stem_alpha: 0.75,
    fill_selected: 0.34,
    fill_hover: 0.18,
    fill_bypassed: 0.10,
    fill_sum: 0.07,
    panel_tint: 0.0,
    param_display_tint: 0.0,
    // The dot's opacities, the light column.
    plate_alpha: 0.54,
    dot_bypassed_alpha: 0.14,
    // The light values: the knock-out at
    // 0.285, the dimmed number in its own ink, a shade darker than ink-2.
    dot_ko_alpha: 0.285,
    dot_ink_dim: rgb(0x58, 0x4F, 0x64),
    // The bypassed knob labels, the light column.
    dim_text_alpha: 0.74,
    // The well's tints, the light column.
    well_hover: 0.22,
    well_press: 0.40,
    // The lasso, the light column.
    lasso_fill_op: 0.10,
    // The solo veil, the light column.
    solo_veil: 0.72,
    hoverpanel_fill: L_DRAWER,
    ..DARK
};

/// The palette of `mode`. Private: draw code reads [`palette`]; the setters resolve through it.
const fn palette_of(mode: Mode) -> &'static Palette {
    match mode {
        Mode::Dark => &DARK,
        Mode::Light => &LIGHT,
    }
}

thread_local! {
    /// The palette in effect on this thread ([`palette`]). `const`-initialised and not `Drop`, so
    /// no TLS destructor is registered in the `dlopen`ed plug-in.
    static CURRENT: Cell<&'static Palette> = const { Cell::new(&DARK) };
}

#[cfg(test)]
thread_local! {
    /// The test palette [`with_light_palette`] puts in place of [`LIGHT`] on this thread.
    static LIGHT_OVERRIDE: Cell<Option<&'static Palette>> = const { Cell::new(None) };
}

/// The palette `mode` names on this thread: [`palette_of`], or a test's light palette.
fn resolve(mode: Mode) -> &'static Palette {
    #[cfg(test)]
    if let (Mode::Light, Some(light)) = (mode, LIGHT_OVERRIDE.with(Cell::get)) {
        return light;
    }
    palette_of(mode)
}

/// The palette of the current mode: every colour the window draws is read from it while the
/// window's tree is built or drawn, after the mode is applied.
///
/// **Per thread.** Each thread holds its own, [`DARK`] until a setter runs: [`use_mode`], the
/// first statement of `SauceApp::view`, and [`in_mode`], the render harness's scope. On Linux
/// every editor window has a thread of its own — baseview's X11 `create_window` spawns one per
/// window (`baseview-0.4.2/src/platform/x11/window_thread.rs:128`) and iced_baseview builds,
/// rebuilds, relays out and draws that window's tree on it (`vendor/iced_baseview/src/shell/
/// mod.rs`, `view` / rebuild / draw) — so a draw reads the mode its own window's last `view`
/// applied. **macOS and Windows** create every window on one thread (not shipped in v1): there
/// two windows in different modes would read the last-viewed window's palette; a port moves the
/// set point into a root and an overlay wrapper widget that scope each view and draw (iced's
/// `Themer` pattern; approach note option (a2)), with no draw-site change.
///
/// **Caches.** Drawn geometry is kept in `canvas::Cache`s with the colours baked in. Every
/// cache's "last drawn" key holds the palette it was filled in (`graph::mode_changed` for the
/// plot's layers; a palette element in each widget's drawn key). A change of
/// mode, by `SauceApp::set_mode` or by another window's flip through the kept holder, therefore
/// clears each cache at its next draw, also one whose element was hidden at the change. A new
/// cache must add the palette to its key.
#[must_use]
pub fn palette() -> &'static Palette {
    CURRENT.with(Cell::get)
}

/// Applies `mode` on this thread, unscoped: only the first statement of `SauceApp::view` calls it
/// (the guard in `theme/tests.rs` counts any other caller).
pub fn use_mode(mode: Mode) {
    CURRENT.with(|current| current.set(resolve(mode)));
}

/// Runs `f` with `mode` applied on this thread, then puts back the palette in effect before,
/// also when `f` panics. The render harness's only setter (`scenes/render.rs`).
pub fn in_mode<R>(mode: Mode, f: impl FnOnce() -> R) -> R {
    let _restore = Restore::set(resolve(mode));
    f()
}

/// Puts back, when dropped (also while unwinding), the palette this thread had before
/// [`Restore::set`].
struct Restore(&'static Palette);

impl Restore {
    fn set(palette: &'static Palette) -> Self {
        Self(CURRENT.with(|current| current.replace(palette)))
    }
}

impl Drop for Restore {
    fn drop(&mut self) {
        CURRENT.with(|current| current.set(self.0));
    }
}

/// Runs `f` with `light` in place of [`LIGHT`] on this thread only (the mode test's palette),
/// then puts back both the override and the palette in effect before, also when `f` panics.
/// [`DARK`] and [`LIGHT`] themselves are never changed.
#[cfg(test)]
pub(crate) fn with_light_palette<R>(light: &'static Palette, f: impl FnOnce() -> R) -> R {
    struct Override(Option<&'static Palette>);
    impl Drop for Override {
        fn drop(&mut self) {
            LIGHT_OVERRIDE.with(|o| o.set(self.0));
        }
    }
    let _current = Restore::set(palette());
    let _override = Override(LIGHT_OVERRIDE.with(|o| o.replace(Some(light))));
    f()
}

#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) mod ds2_tests;

#[cfg(test)]
mod glyph_tests;
