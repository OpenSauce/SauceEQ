//! Every measured display-geometry number, with its matrix row and the capture it comes from.
//!
//! Numbers are pixel-index coordinates at the reference window (1187 × 712 @ 100 %;
//! see the coordinate note in [`super`]). The ranges and the zoomed view named below are
//! the measured empty displays at range 3, 6, 12 and 30 and a 1 kHz zoom.
//! Everything that moves with the plot is measured from the plot's
//! edges: a constant written `REF_PLOT_RIGHT - 1130.0` keeps the
//! measured column (1130) visible and anchors it to the plot's right edge, `REF_PLOT_BOTTOM -
//! 498.0` the measured row to the plot's bottom (the window-size hypothesis, INFERRED).
//! The reference plot ([`REF_PLOT_TOP`] … [`REF_PLOT_BOTTOM`]) is the measured plot;
//! measurement; a layout's own plot top and bottom are its regions' (`crate::regions::Regions`:
//! `plot_top`, `plot_bottom_inset`); the edge fades and line weights stay in window px.

use crate::chrome::constants::REFERENCE_WINDOW;

/// Reference window width, as `f64`.
pub const REF_W: f64 = REFERENCE_WINDOW.0 as f64;
/// Reference window height, as `f64`.
pub const REF_H: f64 = REFERENCE_WINDOW.1 as f64;
/// The plot's left edge, px right of the window's left edge: the plot spans the full width.
pub const PLOT_LEFT: f64 = 0.0;
/// The plot's right edge, px left of the window's right edge (the plot spans the full width).
pub const PLOT_RIGHT_FROM_RIGHT: f64 = 0.0;
/// The reference plot's top row at 1187 × 712 (0): the measurement, not the product's edge
/// (m3).
// plot x 0–1186, y 0–686.
pub const REF_PLOT_TOP: f64 = 0.0;
/// The reference plot's left edge at 1187 × 712 (0).
pub const REF_PLOT_LEFT: f64 = 0.0;
/// The reference plot's right edge at 1187 × 712 (1187: its last column 1186 + 1).
pub const REF_PLOT_RIGHT: f64 = 1186.0 + 1.0;
/// The reference plot's bottom edge at 1187 × 712 (687: its last row 686 + 1, the bar's top).
pub const REF_PLOT_BOTTOM: f64 = 686.0 + 1.0;
const _: () = assert!(REF_PLOT_TOP == 0.0 && REF_PLOT_LEFT == 0.0);
const _: () = assert!(REF_PLOT_RIGHT == 1187.0 && REF_PLOT_BOTTOM == 687.0);
// A tripwire on the two edges `Regions` does not hold (nothing moves the plot sideways): the plot
// in the reference window is the measured one, so a change to a `PLOT_*` edge fails to compile.
// The top and bottom are pinned on `Regions::REFERENCE`'s fields, in `crate::regions`.
const _: () = assert!(PLOT_LEFT == REF_PLOT_LEFT);
const _: () = assert!(REF_W - PLOT_RIGHT_FROM_RIGHT == REF_PLOT_RIGHT);

// ---- Frequency axis. -----------------------------------------------------

/// Pixels per decade of the full view at 1187 px.
// least-squares fit of the 31 grid columns.
pub const FREQ_PX_PER_DECADE_REF: f64 = 324.17;
/// Column of 1 kHz in the full view at 1187 px.
// same fit.
pub const FREQ_X_1KHZ_REF: f64 = 664.43;
/// Lowest grid line; the full view's left axis anchor.
// 10 Hz line at x 16.
pub const FULL_VIEW_LO_HZ: f64 = 10.0;
/// Highest grid line; the full view's right axis anchor.
// 30 kHz line at x 1143.
pub const FULL_VIEW_HI_HZ: f64 = 30_000.0;
/// `log10(FULL_VIEW_HI_HZ / 1 kHz)`; `f64::log10` is not `const` (pinned by a test).
pub const LOG10_30: f64 = 1.477_121_254_719_662_4;
/// 10 Hz sits this far right of the plot's left edge at every window width (16.09 px).
// The 1187 px map; edge anchoring INFERRED.
pub const FREQ_AXIS_LEFT: f64 = FREQ_X_1KHZ_REF - 2.0 * FREQ_PX_PER_DECADE_REF - REF_PLOT_LEFT;
/// 30 kHz sits this far left of the plot's right edge at every window width (43.73 px).
// The 1187 px map; edge anchoring INFERRED.
pub const FREQ_AXIS_RIGHT_FROM_RIGHT: f64 =
    REF_PLOT_RIGHT - (FREQ_X_1KHZ_REF + LOG10_30 * FREQ_PX_PER_DECADE_REF);

// ---- Pointer → frequency. -------------------------------------------------
// The measured readouts at whole pointer pixels sit 0.09–0.27 px right of the grid-line fit above:
// creation boxes x 243 → 50.160 Hz, 300 → 75.201, 340 → 99.916, 495 → 300.51, 664 → 998.31,
// 819 → 3002.5, 957 → 8003.1 (the top row of created boxes), 114 → 20.061,
// 988 → 9974.7, 1045 → 14954, 1117 → 24940, 1130 → 27353 (double-click creations, a creation
// drag to 10 kHz, a far-right hover preview); hover readouts x 242 → 49.81 Hz, 663 → 991.2,
// 664 → 998.3, 693 → 1227, 1013 → 11913, 487 → 283.9. Drawing keeps the
// grid fit; a pointer x becomes a frequency through this one
// ([`super::Layout::freq_of_pointer`]). The criterion is the printed string, not a px fit: the
// least-squares fit rounded to 0.01 px (664.24, 324.11) printed 0 of the 12 box strings.

/// Column of 1 kHz for a pointer, full view at 1187 px.
// Checked: every map with 1 kHz at x 664.2374…664.2377 and
// 324.1186…324.1190 px/decade prints all 12 box and all 6 hover strings above to the last
// digit (and the 846.21 Hz Low Cut); strings checked by
// the pointer-string test. The 0.01-px fit was 664.24. Inside that
// bracket, the fit to 44 measured created frequencies (x 1 … 1186):
// 664.237419 with 324.118736 px/decade reproduces them to 6.6e-7 relative (664.2375 / 324.119
// gave 3.9e-6); it puts 10 Hz at x 16.000 and 30 kHz at x 1143.000 (the pan stops).
pub const POINTER_X_1KHZ_REF: f64 = 664.237_419;
/// Pixels per decade for a pointer, full view at 1187 px.
// The range 324.1186…324.1190, as above (was 324.11).
pub const POINTER_PX_PER_DECADE_REF: f64 = 324.118_736;
const _: () = assert!(POINTER_X_1KHZ_REF >= 664.2374 && POINTER_X_1KHZ_REF <= 664.2377);
const _: () =
    assert!(POINTER_PX_PER_DECADE_REF >= 324.1186 && POINTER_PX_PER_DECADE_REF <= 324.1190);
/// 10 Hz for a pointer sits this far right of the plot's left edge at every window width
/// (16.00 px), as [`FREQ_AXIS_LEFT`] does for the drawn axis.
// The pointer map at 1187 px; edge anchoring as the drawn axis (INFERRED).
pub const POINTER_AXIS_LEFT: f64 =
    POINTER_X_1KHZ_REF - 2.0 * POINTER_PX_PER_DECADE_REF - REF_PLOT_LEFT;
/// 30 kHz for a pointer sits this far left of the plot's right edge at every window width
/// (44.00 px).
// The pointer map at 1187 px; edge anchoring as the drawn axis (INFERRED).
pub const POINTER_AXIS_RIGHT_FROM_RIGHT: f64 =
    REF_PLOT_RIGHT - (POINTER_X_1KHZ_REF + LOG10_30 * POINTER_PX_PER_DECADE_REF);

// ---- Hover readout columns. ------------------------------------------------------

/// First pointer column with the hover readout (x 41), px right of the plot's left edge.
// VERIFIED at 1187 × 712 (measured at the edges and
// zoomed): shown at x 41 … 1145 whatever the frequency (11.94 Hz
// at x 41, 30429 Hz at x 1145; also zoomed), none at x ≤ 40 and x ≥ 1146. INFERRED: at other
// window widths anchored to the edges as the other reference columns (checklist C21).
pub const READOUT_FIRST_X: f64 = 41.0 - REF_PLOT_LEFT;
/// Last pointer column with the hover readout (x 1145), px left of the plot's right edge.
// As READOUT_FIRST_X.
pub const READOUT_LAST_X_FROM_RIGHT: f64 = REF_PLOT_RIGHT - 1145.0;

// ---- Vertical grid lines and frequency labels. ---------------

/// Weight of the 100 Hz, 1 kHz and 10 kHz lines relative to every other line (1.0).
// contrast +37.6 vs +13.0 at y 300–330;
// 1 kHz keeps it when zoomed (+32.8 vs +11.3).
pub const DECADE_LINE_WEIGHT: f64 = 37.6 / 13.0;
/// Frequency-label box centre, px above the plot's bottom edge (glyph rows 673/674–681/682).
// Centre y 677.5.
pub const FREQ_LABEL_CENTRE_ABOVE_PLOT_BOTTOM: f64 = REF_PLOT_BOTTOM - 677.5;
/// Label-strip rows: top row (the "k" ascender), px above the plot's bottom edge …
// glyph rows y 673–682.
pub const LABEL_STRIP_TOP_ABOVE_PLOT_BOTTOM: f64 = REF_PLOT_BOTTOM - 673.0;
/// … and height (rows 673–682).
pub const LABEL_STRIP_HEIGHT: f64 = 10.0;
/// Labels show only on lines at or right of this x, px from the plot's left edge. INFERRED: the
/// 20 Hz label (x 113.7) shows in the full view, the 200 Hz line at x 23.6 has none at ×2.83
/// zoomed; any value in (23.6, 113.7] reproduces both; this is the midpoint.
// zoom labels `300 … 2k`; the full set at full view.
pub const FREQ_LABEL_MIN_X: f64 = 68.5;
/// Labels show only on lines at least this far left of the plot's right edge. INFERRED: 20 kHz
/// (x 1086.2) is labelled in the full view, 3 kHz at x 1101.9 is not at ×2.83; any
/// inset in (85.1, 100.8] reproduces both; this is the midpoint.
// Same evidence.
pub const FREQ_LABEL_MAX_FROM_RIGHT: f64 = 93.0;
/// From this many px per decade every 1–9 × decade line is labelled; below it only the 1, 2
/// and 5 lines. INFERRED: full view 324.17 → `20 50 100 …`; ×2.83 (916.9) → every line.
/// Any threshold in (324.17, 916.9] reproduces both; this is their geometric mean.
// The zoomed and the full view.
pub const DENSE_LABELS_MIN_PX_PER_DECADE: f64 = 545.0;

const _: () = assert!(FREQ_LABEL_MIN_X > 23.6 && FREQ_LABEL_MIN_X <= 113.7);
const _: () = assert!(FREQ_LABEL_MAX_FROM_RIGHT > 85.1 && FREQ_LABEL_MAX_FROM_RIGHT <= 100.8);
const _: () =
    assert!(DENSE_LABELS_MIN_PX_PER_DECADE > 324.17 && DENSE_LABELS_MIN_PX_PER_DECADE <= 916.9);

// ---- Grid edge fade (INFERRED shape through VERIFIED points). ----------------

/// `fx` left ramp (px from the left edge, weight). The x 0 → 0 end is "linear to 0 at
/// x ≈ 0" (INFERRED); the rest are measured.
// 10/15/20 Hz lines rel. to minor 0.08/0.46/0.69;
// y 332 row x 40 +3.0, x 100 +10.0, x 160 +16.6 of 16.6.
pub const FADE_LEFT: [(f64, f64); 7] = [
    (0.0, 0.0),
    (16.0, 0.08),
    (40.0, 0.18),
    (73.0, 0.46),
    (100.0, 0.60),
    (114.0, 0.69),
    (160.0, 1.0),
];
/// `fx` right ramp (px from the right edge, weight).
// 20/30 kHz lines 0.58/0.18; y 332 row x 1000
// +16.6, x 1060 +11.6, x 1120 +5.0, x 1160 0.
pub const FADE_RIGHT: [(f64, f64); 6] = [
    (REF_W - 1160.0, 0.0),
    (REF_W - 1143.0, 0.18),
    (REF_W - 1120.0, 0.30),
    (REF_W - 1086.0, 0.58),
    (REF_W - 1060.0, 0.70),
    (REF_W - 1000.0, 1.0),
];
/// `fy` top ramp for vertical lines (px from the top, weight).
// decade line x 664: y 32 +5.7, 64 +15.3, 96 +23.2,
// 128 +30.1, 160–544 full; 0 at y ≈ 20.
pub const FADE_TOP: [(f64, f64); 6] = [
    (20.0, 0.0),
    (32.0, 0.15),
    (64.0, 0.41),
    (96.0, 0.62),
    (128.0, 0.80),
    (160.0, 1.0),
];
/// `fy` bottom ramp for vertical lines (px from the window bottom, weight).
// y 576 +28.8, 608 +16.4, 640 +7.6, 672 +2.4, 688 0.
pub const FADE_BOTTOM: [(f64, f64); 6] = [
    (REF_H - 686.0, 0.0),
    (REF_H - 672.0, 0.06),
    (REF_H - 640.0, 0.20),
    (REF_H - 608.0, 0.44),
    (REF_H - 576.0, 0.77),
    (REF_H - 544.0, 1.0),
];
/// Horizontal-line weight by row at 1187 × 712 (row, contrast / +17.5 at y 332). The 12 dB
/// rows plus the 6 dB rows 239 and 313: contrast is a function of the row alone (equal at
/// rows the ranges share, e.g. y 128 in the 3/6/30 dB captures), so all are points of one
/// curve. Piecewise-linear between them (INFERRED shape).
// Fade — 12 dB: y 54 +3.9, 110 +7.9, 165 +12.0, 221 +16.0,
// 332 +17.5, 387 +15.0, 443 +12.9, 498 +9.6, 562 +7.8, 625 +2.9; 6 dB: 239 +17.2,
// 313 +18.6.
pub const H_LINE_WEIGHT: [(f64, f64); 12] = [
    (54.0, 3.9 / 17.5),
    (110.0, 7.9 / 17.5),
    (165.0, 12.0 / 17.5),
    (221.0, 16.0 / 17.5),
    (239.0, 17.2 / 17.5),
    (313.0, 18.6 / 17.5),
    (332.0, 1.0),
    (387.0, 15.0 / 17.5),
    (443.0, 12.9 / 17.5),
    (498.0, 9.6 / 17.5),
    (562.0, 7.8 / 17.5),
    (625.0, 2.9 / 17.5),
];

// ---- dB axis, yellow labels, gray scale. --------------------

/// +range row in every display range, px below the plot's top.
// +range y 54 in all four ranges.
pub const DB_TOP_Y: f64 = 54.0 - REF_PLOT_TOP;
/// −range row, px above the plot's bottom edge (y 498 at 712; 0 dB midway at y 276).
// Same; bottom anchoring INFERRED (checklist C21).
pub const DB_BOTTOM_ABOVE_PLOT_BOTTOM: f64 = REF_PLOT_BOTTOM - 498.0;
/// Gray scale floor (−analyzer range, −90 dB by default), px above the plot's bottom edge: the
/// −90 line row. With 0 at y 54 this gives 571/9 = 63.44 px per 10 dB; the first count's 444/7 = 63.43
/// puts the −80 line at row 561, the capture has it at 562.
// lines at rows 562 and 625, labels 0 … −90; bottom
// anchoring INFERRED (keeps −90 inside the plot at every height).
pub const GRAY_FLOOR_ABOVE_PLOT_BOTTOM: f64 = REF_PLOT_BOTTOM - 625.0;
/// The analyzer's canvas bottom, px below the plot's bottom edge (`Layout::analyzer_canvas_bottom`):
/// the spectrum is drawn down to it and a silent one settles on it (−103.7 dB at Range 90, 712 px
/// high). On the reference it is the window's bottom edge (the plot ends 25 rows above it), so the
/// reference reads what it read from the window's height; on the product it lies 25 px under the
/// window, out of sight.
// The build's own limit (SauceEQ draws to y 712 = −103.7 dB; the measured
// extent below y 695 UNVERIFIED):
// the plot's bottom edge + 25, the reference bit for bit.
pub const ANALYZER_FLOOR_BELOW_PLOT: f64 = REF_H - REF_PLOT_BOTTOM;
const _: () = assert!(ANALYZER_FLOOR_BELOW_PLOT == 25.0);
/// Every yellow and gray label box is centred this far above its unrounded line position (the
/// reference; a layout's yellow labels read their regions' `right_column.label_centre_above_line`).
/// Minimax fit over the 42 measured box centres (gray 53.5 … 624.5, yellow 12 dB 108.5 …
/// 497.5, 6 dB 90.5 …, 3/30 dB 127.5 …): worst error 0.44 px. The whole-pixel row pattern
/// is the text rasteriser's.
// label-box centres at every range.
pub const LABEL_CENTRE_ABOVE_LINE: f64 = 0.83;
/// The range button text's right ink column, px left of the plot's right edge: the yellow labels'
/// measured column, which the button keeps on every layout (`Layout::range_text_x`).
// "12 dB" x 1106–1130,
// "30 dB" x 1105–1130.
pub const RANGE_TEXT_RIGHT_FROM_RIGHT: f64 = REF_PLOT_RIGHT - 1130.0;

// ---- Range button and meter. -----------------------------------------------------
// Their places are the regions' two sides (`crate::regions::Sides`, A2P-02): the range button and
// the gain labels from the plot's right edge, the meter, its readout and the analyzer labels from
// its left; the meter takes no press. The sizes stay here.

/// The measured range button's left column (inclusive columns 1097–1141, rows 44–63), px left of
/// the measured plot's right edge: with [`RANGE_TEXT_RIGHT_FROM_RIGHT`] it gives the value's place
/// in the button (`Layout::range_text_x`); the button's own place is the regions'.
// Row 47 / column 1120.
pub const RANGE_BUTTON_X_FROM_RIGHT: f64 = REF_PLOT_RIGHT - 1097.0;
/// Range button top row, px below the plot's top.
pub const RANGE_BUTTON_Y: f64 = 44.0 - REF_PLOT_TOP;
/// Range button size (45 × 20).
pub const RANGE_BUTTON_SIZE: (f64, f64) = (45.0, 20.0);
/// Meter track width including the 1 px border.
pub const METER_TRACK_WIDTH: f64 = 8.0;
/// The meter peak readout's press size (18 × 7, the function's: F6, Q-F7), measured
/// "-INF" x ≈ 1164–1181, y 36–42 in the measured window; its place is the regions' level side.
pub const METER_READOUT_SIZE: (f64, f64) = (18.0, 7.0);
/// The output meter's hold mark height, rows (`--sz-meter-hold` 3):
/// the held row and one either side. The latched clip mark takes the same rows at the mark's top
/// place.
pub const METER_HOLD_ROWS: f64 = 3.0;
const _: () = assert!(METER_HOLD_ROWS > 2.99 && METER_HOLD_ROWS < 3.01);
/// The meter groove's width, px (`--sz-meter-w` 21): the tracks' span outset by
/// [`METER_GROOVE_PAD`] on each side (`graph::draw::scales::meter_groove`; its test asserts the
/// two agree).
pub const METER_GROOVE_WIDTH: f64 = 21.0;
const _: () = assert!(METER_GROOVE_WIDTH > 20.99 && METER_GROOVE_WIDTH < 21.01);
/// The meter groove's side pad, px, in x only (`--sz-meter-pad` 2): the groove keeps
/// the tracks' own rows in y.
pub const METER_GROOVE_PAD: f64 = 2.0;
const _: () = assert!(METER_GROOVE_PAD > 1.99 && METER_GROOVE_PAD < 2.01);
/// The peak readout's block width, px (`--sz-meter-readout-w` 30) — its
/// look, not its press rectangle ([`METER_READOUT_SIZE`], the function's: F6, Q-F7).
pub const METER_READOUT_BLOCK_W: f64 = 30.0;
const _: () = assert!(METER_READOUT_BLOCK_W > 29.99 && METER_READOUT_BLOCK_W < 30.01);
/// The peak readout's block height, px (`--sz-meter-readout-h` 15).
pub const METER_READOUT_BLOCK_H: f64 = 15.0;
const _: () = assert!(METER_READOUT_BLOCK_H > 14.99 && METER_READOUT_BLOCK_H < 15.01);

// ---- Scale-strip zoom. ------------------------------------------------

/// Vertical drag that doubles (up) or halves (down) the px per decade, the whole travel counted
/// (no dead zone), exactly logarithmic.
// VERIFIED (zoom traces):
// 100 px up in 1 px steps gave ×2.00000 at every press x (each zoomed
// probe map ≤ 0.0001 px off a log line), and the 100 px inverse drag the full view. The
// measured 150 px zoom → ×2.8276–2.8289 (2^1.5 = 2.8284) agrees.
pub const ZOOM_DRAG_PX_PER_DOUBLING: f64 = 100.0;
/// A scale press closer than this (px of the current view, pointer columns) to a labelled grid
/// line zooms about that line instead of the pressed frequency ([`super::Layout::zoom_anchor_x`];
/// strict: at the distance itself the pressed frequency is kept).
// Measured (zoom traces:
// press-snap probes): every press up to 19.79 px from the 5 kHz line (pointer column
// 890.786) or the 1 kHz line (664.237), on either side, kept the line (19.21 px right / 19.79 px
// left of 5 kHz, 19.24 px left / 19.76 px right of 1 kHz); 20.21 px right of 5 kHz (x 911)
// and 20.24 px left of 1 kHz (x 644) kept the pressed frequency. The distance lies in
// [19.79, 20.21); 20.0 is the round value inside it (integer presses cannot separate the rest).
// Measured too: in px of the current view (item 3), and the labelled lines attract, the unlabelled
// ones not (item 2). Not traced: lines labelled only in a zoomed view.
pub const ZOOM_SNAP_PX: f64 = 20.0;
const _: () = assert!(ZOOM_SNAP_PX >= 19.79 && ZOOM_SNAP_PX < 20.21);
/// Largest zoom (px per decade over the full view's): log2(3000) / 2 = 5.775373, the view then
/// spanning 2·log10 2 = 0.60206 decades, two octaves across the full view's 10 Hz … 30 kHz
/// columns. Written as log10(3000) / log10(4) (`f64::log2` is not `const`).
// Measured (the largest zoom:
// a long drag): 600 px up in 2 px steps at x 664 stopped at ×5.77537, 1871.907 px per decade, the view
// about 1 kHz 441.728 … 1899.91 Hz: 2.0000 octaves between x 16 and x 1143 (log2(3000) / 5.77537
// = 2.000001), reached after about 253 px of drag.
pub const MAX_ZOOM: f64 = (2.0 + LOG10_30) / (2.0 * std::f64::consts::LOG10_2);

// The measured limit, pinned: a change is a new measurement, not a tweak.
const _: () = assert!(MAX_ZOOM > 5.775_373 && MAX_ZOOM < 5.775_374);
// The measured law, pinned: a change is a new measurement, not a tweak.
const _: () = assert!(ZOOM_DRAG_PX_PER_DOUBLING == 100.0);
