//! Every interaction number, with its matrix row and evidence tag (ARCHITECTURE §5).
//!
//! The creation zones are frequency edges, measured with the pointer harness (group H1,
//! "H1" below): they hold in
//! any zoomed view. The rows below the range are px of the reference window (1187 × 712, full
//! view) from the −range line, from the measured creations
//! and H1; a px edge given as "≤ n" is inclusive at whole px.

use sauceeq_dsp::band::Shape;

/// A press within this distance of a node centre hits the dot.
// VERIFIED above the dot (measured):
// Bell 1 kHz +6 dB, a press d px above the centre then a 20 px glide drags the band
// for d = 5 … 10 (`-d5` … `-d10`) and not at d = 11 (`-c-d11`, `-s-d11`),
// selected and unselected, both repeats exact. d 10 / 11 are 10.0028 / 11.0026 px from the measured
// centre, 10.009 / 11.008 px from SauceEQ's (664.19, 165). INFERRED: the value 10.5 inside the
// bracket; the same reach in every direction (only "above" is measured); the same reach for every
// "is the pointer on this dot" test (hover, wheel, right press, click, double-click, Alt / Ctrl).
pub const DOT_HIT_RADIUS: f64 = 10.5;

/// A pointer within this many px of a band's own curve is on that curve (`hit::near_own_curve`,
/// `hit::band_curve_at`).
// INFERRED (the tolerance is unmeasured; the curve drag is its own
// rule).
pub const CURVE_HIT_PX: f64 = 4.0;

/// Half a pixel row: a pointer within this many px (`<`) of the 0 dB row is on the 0 dB line,
/// which lies outside every band's selectable area (`hit::area_distance`), for the hover and the
/// press alike.
// Measured: on the 0 dB row at
// (664, 276) and (580, 276) under B1 Bell 1 kHz +6 dB, Bypass off, no box and no hover fill (the
// thin creation preview) and a click creates. INFERRED: only row
// 276 at the reference, the line on a whole pixel, is traced; half a row lets a fractional 0 dB
// row (other sizes) keep the rule.
pub const ZERO_LINE_PX: f64 = 0.5;
const _: () = assert!(ZERO_LINE_PX > 0.0 && ZERO_LINE_PX <= 0.5);

/// A press or the hover within this many px (vertically, `<=`) of the overall curve is on the
/// overall curve (`hit::on_composite`), measured from the curve's row at the pointer's drawn
/// column (`hit::composite_y`).
// Measured on both sides. Below the curve: the ghost kept 6.18 px and gone
// 7.18 px at the drawn column ((848, 173) / (848, 174)); a press 7.31 px below
// is not the curve's (at (672, 173)). Above it: the ghost kept 6.818 px and gone 7.818 px; a
// press creates through the curve at 6.818 px and not at 7.818 px (four presses, 5 … 8 px).
// The joint bracket is [6.818, 7.182) at the drawn column and
// [6.846, 7.154) at the pointer map: the assert is their intersection, 7.0 the midpoint of both.
// INFERRED: the press's bound below the curve (its 6 – 7 px points not traced); the frame (the
// traces do not separate the drawn column from the pointer map); px at every range, zoom and
// window size (only 12 dB at 1187 × 712 measured).
pub const COMPOSITE_HIT_PX: f64 = 7.0;

/// The clear distance: with the pointer on the background within this many px (vertically,
/// `<=`) of the overall curve at its drawn column (`hit::in_clear`), the hover holds no creation
/// preview (`hover::at`) and a single click without Ctrl creates nothing (the release of a
/// background click, `mod.rs`); the dim (or, with a selection, dashed) creation curve shows
/// beyond it and a click creates there. The ghost's zone ([`COMPOSITE_HIT_PX`]) and a band's area
/// are not affected.
// Measured. Flat curve: no preview at 31 px, drawn at 32 px, at x 300 and x 800
// clear to [31, 32), whatever SauceEQ's curve. Sloped (B1 Bell
// 1 kHz +6 dB Q 1 unselected): clear to 31.723 px at the drawn column / 31.570 at the pointer
// map, drawn from 32.579 / 32.715 (a diagonal re-read: 105 px clear, 102 px
// drawn): [31.723, 32) drawn ∩ [31.570, 32) pointer, the maps not separated. The sloped edge
// holds only while SauceEQ's Bell equals the measured one (the point tests guard it). 31.86 is the
// bracket's midpoint. A single plain click is clear to [31, 32) on the flat curve, the preview's
// bracket (clicks at y 307 and 308). INFERRED: the frame (the drawn column; a point at 31.8 –
// 32.0 px on a slope would separate the maps); the edge above the curve (measured below
// only; (340 | 400, 260), 13.6 / 10.5 px above, create nothing, inside the band, not at its
// edge); with a band selected (the dashed preview); px at every range, zoom and window size.
pub const PREVIEW_CLEAR_PX: f64 = 31.86;

/// The frequency scale takes a press on this many plot rows above the label strip's top
/// (`hit::hit`): every gesture there is the scale's.
// VERIFIED: at x 664 a press dragged 100 px up on row 672 zooms ×2, on row 671 it does not (it
// creates a Notch there: the plot). INFERRED: whole rows at other window sizes (measured at
// 1187 × 712); the full width (traced at x 664 only).
pub const SCALE_ROWS_ABOVE_STRIP: f64 = 1.0;

/// The plot's last rows, under the label strip, where a press does nothing (`hit::hit`: a
/// control); the rows between the strip's bottom and them are the scale's.
// VERIFIED: row 685 zooms, row 686 does nothing (no band,
// no zoom). INFERRED: row 683 the scale's (untraced, as 684 and 685); row 686 a control rather
// than the background (the background creates a Notch on that gesture, row 671; 686 does not)
// and its other gestures; whole rows at other window sizes; the full width.
pub const INERT_ROWS_AT_PLOT_BOTTOM: f64 = 1.0;

/// Pointer travel from a left press, **per axis**, at which it stops being a click: a drag once
/// max(|dx|, |dy|) reaches it, a click (on the release) below it (`drag::past_threshold`, the one
/// function for the rule). A press on a dot (plain, Alt, Ctrl or Shift) or in a band's area
/// (INFERRED: it selects like its dot) becomes a drag; a press on the overall curve
/// creates its band and drags it ([`Mode::CurvePress`](super::Mode::CurvePress)); a background
/// press becomes the lasso ([`Mode::BackgroundPress`](super::Mode::BackgroundPress)).
// VERIFIED (1 px steps): no
// drag at ±(3, 4) 5.0 px, ±(4, 4) 5.66, ±(2, 4), ±(4, 2), ±(4, 3) 5.0, ±(3, 3), ±(4, 0), ±(3, 0);
// a drag at (5, 0) and (0, 5). Per axis, not Euclidean: (4, 3) and (5, 0) are both 5.0 px and only
// (5, 0) drags. Measured at whole px; INFERRED: between whole px (fractional logical positions)
// the rule's own 5.0.
// VERIFIED (H1): a curve press at (4, −3), (3, −4) and
// (4, −4) (5.66 px) creates nothing, at (5, 0) a band.
// VERIFIED (H1): a background press at (3, 4), (4, 3) and
// (4, 4) is a click, at (5, 0), (0, 5) and (6, 0) a lasso.
pub const DRAG_THRESHOLD_PER_AXIS_PX: f64 = 5.0;

/// How long after a dot press the pointer may reach [`DRAG_THRESHOLD_PER_AXIS_PX`] and the drag
/// still take the full travel from the press (`drag::travel_from`). At this many ms or later the
/// drag counts from the point of the move that passed the threshold: the first 5 px are lost.
/// Only a press on a dot; a curve press and a background press keep the full travel.
// VERIFIED (measured): 5 px
// reached at 100 … 300 ms after the press kept the full travel (`-p0-150ms`: 300 ms, +1.621620 dB
// at 30 px), at 325 ms … 5.47 s lost 5 px (`-p0-175ms`: 325 ms, +1.351355 dB), whatever the
// pointer did before (`-slow70` / `-slow80` never stopped; `-p0-250ms-jump` reached it at 280 ms
// in one move: full).
// INFERRED: the edge lies in 300 … 325 ms (not narrowed); 312 is its middle. The
// moves' times are the display's clock when iced delivers them, not the OS event's.
pub const DOT_DRAG_FULL_TRAVEL_MS: u64 = 312;

/// After a single-click creation the hover holds no creation preview (no ghost node) until the
/// pointer has moved this far from where the click left it.
// INFERRED: the only measurement is a still pointer (the slope menu open on a Low Shelf:
// no ghost 0.7 s after the click at (487, 628)); why (own curve, or no preview until the pointer
// moves) is UNVERIFIED. One px: any move.
pub const GHOST_AFTER_CLICK_MOVE_PX: f64 = 1.0;

/// Q of every new band but a Notch ([`NEW_NOTCH_Q`]).
// VERIFIED (every readable Q 1.000; H1: every zone-scan
// band Q 1).
pub const NEW_BAND_Q: f64 = 1.0;

/// Q of a Notch a click creates below the range.
// VERIFIED (H1 Notch scan:
// every Notch Q 5.000001 at ranges 3, 12 and 30). INFERRED: the last digit is the 32-bit host
// value's rounding of Q 5 (5.00000055).
pub const NEW_NOTCH_Q: f64 = 5.0;

/// A curve drag's Bell, created with at least one band in use, has Q = this / |x − X| px
/// (clamped to [`CURVE_DRAG_Q_MIN`] … [`CURVE_DRAG_Q_MAX`]); x is the creation's pointer column, X
/// the nearest band's column ([`CURVE_DRAG_BAND_COLUMN_OFFSET_PX`]). `create::on_curve_drag`.
// VERIFIED (curve drags around a Bell):
// B1 Bell 1 kHz (X 664) → Q 1.407253 at x 560, 2.286784 at 600, 4.304547 at 630, 4.065382 at
// 700, 2.217487 at 730, 1.380699 at 770; the same for B1 Q 0.5 / 1 / 4 and gain −6 / +6 / +12.
pub const CURVE_DRAG_Q_PX: f64 = 146.354;

/// The smallest Q of a curve drag's Bell by [`CURVE_DRAG_Q_PX`]'s law.
// VERIFIED (measured at x 500 and x 830: 1.000000 where the law gives
// 0.89 / 0.88).
pub const CURVE_DRAG_Q_MIN: f64 = 1.0;

/// The largest Q of a curve drag's Bell by [`CURVE_DRAG_Q_PX`]'s law.
// VERIFIED (curve drags at x 650 and 680, and at 640:
// 5.000001, the host's 32-bit 5, where the law gives 10.5 / 9.1 / 6.1).
pub const CURVE_DRAG_Q_MAX: f64 = 5.0;

/// The nearest band's column X in [`CURVE_DRAG_Q_PX`]'s law is round(x_band + this), x_band the
/// pointer-map column of its frequency (`Layout::freq_of_pointer` inverted).
// VERIFIED (measured: x_band 600.25 → X 600, Q
// 3.658862; x_band 600.35 → X 601, Q 3.569612).
pub const CURVE_DRAG_BAND_COLUMN_OFFSET_PX: f64 = 0.2;

/// Slope of every new band, dB/oct.
// VERIFIED (every created band 12 dB/oct).
pub const NEW_BAND_SLOPE: f32 = 12.0;

/// A creation zone table: each shape with the frequency it reaches up to (exclusive: a frequency
/// below an edge is the lower zone), low to high; at or above the last edge, `last`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zones {
    /// (edge in Hz, the shape below it), ascending.
    pub below: &'static [(f64, Shape)],
    /// The shape at or above the last edge.
    pub last: Shape,
}

/// The Low Cut / Low Shelf edge on the overall curve, Hz.
// VERIFIED bracket (H1 pass 2, `-r30`): x 73
// Low Cut (14.992065 Hz) | x 74 Low Shelf (15.098950 Hz). INFERRED: the round frequency inside it,
// and which side an exact 15 Hz falls on (not bisected).
pub const CURVE_LOW_CUT_BELOW_HZ: f64 = 15.0;

/// The Low Shelf / Bell edge, on the overall curve and on the background inside the range, Hz.
// VERIFIED bracket (H1 pass 2): x 211 Low Shelf (39.960540 Hz) | x 212 Bell
// (40.245437 Hz) on the curve row and on every background row run (y 70, 200, 350, 450 at range 12;
// y 200 at ranges 3 and 30). INFERRED: the round frequency and its side.
pub const LOW_SHELF_BELOW_HZ: f64 = 40.0;

/// The Bell / High Shelf edge, on the overall curve and on the background inside the range, Hz.
// VERIFIED bracket (H1 pass 2): x 988 Bell (9974.732147 Hz) | x 989 High
// Shelf (10045.846555 Hz), the same rows as above. INFERRED: the round frequency and its side.
pub const BELL_BELOW_HZ: f64 = 10_000.0;

/// The High Shelf / High Cut edge on the overall curve, Hz.
// VERIFIED bracket (H1 pass 2): x 1085 High Shelf (19868.907747 Hz) | x 1086
// High Cut (20010.562239 Hz). INFERRED: the round frequency and its side.
pub const CURVE_HIGH_SHELF_BELOW_HZ: f64 = 20_000.0;

/// On the overall curve (double-click, or a curve press dragged):
/// Low Cut, Low Shelf, Bell, High Shelf, High Cut by the pointer's frequency, so the
/// zones follow the frequency in a zoomed view.
// VERIFIED (H1, zoomed and panned views made
// the shapes these edges give at the pointer's frequency, not at its full-view column).
pub const CURVE_ZONES: Zones = Zones {
    below: &[
        (CURVE_LOW_CUT_BELOW_HZ, Shape::LowCut),
        (LOW_SHELF_BELOW_HZ, Shape::LowShelf),
        (BELL_BELOW_HZ, Shape::Bell),
        (CURVE_HIGH_SHELF_BELOW_HZ, Shape::HighShelf),
    ],
    last: Shape::HighCut,
};

/// On the background inside the range: no cut — a Low Shelf down to the
/// window's left edge, a High Shelf up to its right edge.
// VERIFIED (H1: Low Shelf at x 1, 2, 6 … 58, High Shelf at x 1100
// … 1158 and 1186, on rows +11.1, +4.1, −4.0, −6.7 and −9.4 dB at range 12 and at ranges 3, 6 and
// 30; "the shelf never turns into a cut on these rows").
pub const BACKGROUND_ZONES: Zones = Zones {
    below: &[
        (LOW_SHELF_BELOW_HZ, Shape::LowShelf),
        (BELL_BELOW_HZ, Shape::Bell),
    ],
    last: Shape::HighShelf,
};

/// A Low Shelf created on the background stands at this multiple of the pointer's frequency.
// VERIFIED (H1 created values: exactly 2·f(x) in 158
// readbacks; x 211 at y 200 → 79.921081 Hz = 2 × 39.960540 Hz).
pub const LOW_SHELF_FREQ_RATIO: f64 = 2.0;
/// A High Shelf created on the background stands at this multiple of the pointer's frequency.
// VERIFIED (H1: exactly f(x)/2 in 129 readbacks; x 989 →
// 5022.923278 Hz = 10045.846555 / 2).
pub const HIGH_SHELF_FREQ_RATIO: f64 = 0.5;

// ---- below the range ----------------------------------------------------------

/// The −range line (y 498 at 712): the bottom zones start below it. INFERRED (verified
/// bracket y 450 Bell … 600 Low Cut, H1).
pub const RANGE_FLOOR_Y: f64 = 498.0;
/// First Notch row (px of the reference window, from the −range line at y 498): a Low Cut above
/// it, a Notch from it down.
// VERIFIED (H1 Notch scan, x 664: y 633 Low Cut, y 634 … 660 Notch at
// ranges 3, 12 and 30, so the edge is in px).
pub const NOTCH_MIN_Y: f64 = 634.0;
/// Last Low Cut column below the range (High Cut after it). 114…664 LC, 819…1117 HC
/// VERIFIED; edge INFERRED (664/819).
pub const BOTTOM_LOW_CUT_MAX_X: f64 = 741.0;

// ---- drag and wheel -----------------------------------------------------

/// Shift: dot drags on both axes, and node wheel gain steps, at a tenth.
// VERIFIED (gain 0.0998–0.104, frequency 0.1000 of the plain drag).
pub const FINE: f64 = 0.1;

/// The Q host scale: Q = 0.025 · this^v for the Q host value v in 0…1 (= 40 / 0.025), so a
/// step s in v multiplies Q by this^±s.
// VERIFIED: the harness reads Q as 0.025·1600^raw
// in its readings; every wheel and Ctrl
// drag readback there is a whole multiple of 0.001 in raw on this scale.
pub const Q_HOST_SPAN: f64 = 1600.0;

/// Ctrl + vertical drag: Q × this per px up (down divides): 1600^−0.005, the Q host value down
/// 0.005 per px.
// VERIFIED (Ctrl 20 px up → Q 0.478176, raw
// 0.5 → 0.4; 20 px after a mid-drag Ctrl press → 0.478177, raw 0.4000001).
// Ctrl+Shift 100 px → 0.692 agrees (10 coarse px).
pub const CTRL_DRAG_Q_PER_PX: f64 = 0.963_783_307_354_823_5;

/// Gainless shapes' plain vertical drag: Q × 10 per this many dB of pointer travel up. Lives in
/// `geometry` (the node position uses it too), so geometry does not depend on interaction.
// INFERRED (see the definition).
pub use crate::graph::geometry::GAINLESS_Q_DB_PER_DECADE;

/// Multi-drag: the pressed band (a dot drag or a Ctrl wheel notch; a knob turn: the shown band)
/// starting within this of 0 dB (readout 0.00) offsets the other gains by the travel instead of
/// scaling them (`drag::is_additive`).
// VERIFIED at exact 0 dB (additive) and +0.1171875 dB
// (proportional); the edge between them INFERRED (not verified).
pub const MULTI_DRAG_ZERO_DB: f64 = 0.005;

/// A plain wheel notch's step in the Q host value (before [`WHEEL_ACCEL_WINDOW_MS`]'s
/// acceleration): over a band up lowers Q by [`Q_HOST_SPAN`]^−this (×0.970920), down raises it;
/// during a dot drag the other way round.
// VERIFIED (one notch up, 8 of 8: raw
// −0.004, Q ×0.970920; six notches during a drag, raw ±0.004 each).
pub const WHEEL_Q_STEP: f64 = 0.004;

/// A plain notch within this many ms of the previous one steps [`WHEEL_Q_STEP`] × this / Δt
/// (`wheel::accel`).
// VERIFIED for 33 ms ≤ Δt (the integer-ms readings:
// 30 of 30 pairs on 0.004 · 500 / whole ms, 33 … 416 ms; the
// 500 ms and 1000 ms pairs total 0.008, 12 of 12).
pub const WHEEL_ACCEL_WINDOW_MS: f64 = 500.0;

/// The shortest interval the acceleration counts: closer notches step as at this one (plain and
/// Shift notches alike).
// VERIFIED that the law goes on below 33 ms (
// `-sub10`: Δt 17 → 0.1176471, 16 → 0.125, 10 → 0.2). INFERRED: the ceiling at 10 ms (the h7a
// results file's inference: no measured interval below 10 ms); for Shift the same.
pub const WHEEL_ACCEL_MIN_DT_MS: u64 = 10;

/// How many earlier turns of a kind (plain, Shift) the wheel's scrolling speed is read over
/// (`wheel::LastNotches`): the speed is the distance of the last whole notch over its time, and a
/// touchpad's fractions finer than 1 / this of a notch fall back to the rate of the turns kept.
// SauceEQ's own (#31): 32 turns hold one notch for fragments down to 1/32 notch (1.6 px at the
// display's 50 px a notch); events at 1 kHz still keep 32 ms of history.
pub const WHEEL_RATE_TURNS: usize = 32;

/// Shift + wheel notch up: Q × this per notch, [`Q_HOST_SPAN`]^−0.0004, a tenth of the plain
/// notch's step in the Q host value, accelerated by `wheel::accel` on its own clock.
// VERIFIED as the host step (11 / 11
// single notches: float32 steps of 0.000400007) and its acceleration
// (bursts: 100 ms pairs total 0.0024, 50 ms pairs 0.0044); as 3-decimal
// readouts (0.997 … 0.985 after five notches — 0.997053^5 = 0.985353).
pub const WHEEL_Q_PER_NOTCH_FINE: f64 = 0.997_053_246_662_455_1;

/// Ctrl + wheel notch up: gain + this dB; also with Alt held (Alt+Ctrl).
// VERIFIED for Alt+Ctrl (±0.024000 dB per notch at
// range 12). INFERRED for plain Ctrl: the same step, inside its verified bracket
// 0.0238–0.0250 (+0.12 dB after five notches); what would measure it: a harness trace
// of Ctrl notches.
pub const WHEEL_GAIN_DB_PER_NOTCH: f64 = 0.024;

/// A wheel notch this many ms or less after the previous notch on the same target (the dot's or
/// the box's wheel, the same parameters) adds its change to that notch's undo state; from one ms
/// more it is a state of its own. Each joined notch restarts the interval (the app's undo gate,
/// `model::undo::WheelGroup`).
// VERIFIED edge (the dot's and the box's wheel, notches 520 / 530 ms apart:
// 300 … 520 ms one state, 530 …
// 1000 ms two; five notches 0.5 s apart one state, 0.6 s apart five). The
// cut is built midway in the 10 ms bracket (xdotool's spacing, ≈ 17 ms delivery jitter).
pub const WHEEL_UNDO_GROUP_MS: u64 = 525;

/// Pixel (smooth) wheel deltas per notch; a line delta is one notch.
// INFERRED.
pub const WHEEL_PX_PER_NOTCH: f64 = 50.0;

/// The shallowest slope, dB/oct, the plain wheel on a Low / High Cut's dot steps down to (the
/// list itself goes on to 0 dB/oct, as the panel's slope text and the box do).
// VERIFIED for the Low Cut (
// 124: from 12 one notch down → 6, a second notch changes nothing). INFERRED for the High Cut.
pub const CUT_DOT_WHEEL_MIN_SLOPE_DB: f32 = 6.0;

/// A double-click on the overall curve this many px or less from the 0 dB line creates at 0 dB;
/// farther, at the pointer's level ([`create::on_curve_double`](super::create::on_curve_double)).
// INFERRED: measured y 272 … 280 → 0 dB at
// range 12 (the 0 dB line at y 276) and the pointer's level 91 px and more off it.
pub const CURVE_DBL_ZERO_SNAP_PX: f64 = 4.0;

// The zone edges (INFERRED round values) stay inside H1's 1 px brackets: the frequencies
// created at the last column of each zone and the first of the next.
const _: () = assert!(CURVE_LOW_CUT_BELOW_HZ > 14.992_065 && CURVE_LOW_CUT_BELOW_HZ <= 15.098_950);
const _: () = assert!(LOW_SHELF_BELOW_HZ > 39.960_540 && LOW_SHELF_BELOW_HZ <= 40.245_437);
const _: () = assert!(BELL_BELOW_HZ > 9_974.732_147 && BELL_BELOW_HZ <= 10_045.846_555);
const _: () = assert!(
    CURVE_HIGH_SHELF_BELOW_HZ > 19_868.907_747 && CURVE_HIGH_SHELF_BELOW_HZ <= 20_010.562_239
);
// H1 Notch: y 633 Low Cut, y 634 Notch (whole px; `create::upto`'s half-px rule).
const _: () = assert!(NOTCH_MIN_Y > 633.0 && NOTCH_MIN_Y <= 634.0);
// Dot, curve and background presses: per axis, 4 px is a click, 5 px is not.
const _: () = assert!(DRAG_THRESHOLD_PER_AXIS_PX > 4.0 && DRAG_THRESHOLD_PER_AXIS_PX <= 5.0);
const _: () = assert!(DOT_DRAG_FULL_TRAVEL_MS > 300 && DOT_DRAG_FULL_TRAVEL_MS <= 325);
// 10 px above takes the dot, 11 px does not ([10.009, 11.008) px in SauceEQ's
// geometry).
const _: () = assert!(DOT_HIT_RADIUS >= 10.009 && DOT_HIT_RADIUS < 11.008);
// The summed curve's reach: [6.818, 7.182) at the drawn column ∩
// [6.846, 7.154) at the pointer map.
const _: () = assert!(COMPOSITE_HIT_PX >= 6.846 && COMPOSITE_HIT_PX < 7.154);
// The preview's clearance: clear at 31.723 px drawn (31.570 pointer), drawn at
// 32 px on the flat curve.
const _: () = assert!(PREVIEW_CLEAR_PX >= 31.723 && PREVIEW_CLEAR_PX < 32.0);
// The scale strip: one whole row each at 1187 × 712.
const _: () = assert!(SCALE_ROWS_ABOVE_STRIP >= 1.0 && SCALE_ROWS_ABOVE_STRIP < 2.0);
const _: () = assert!(INERT_ROWS_AT_PLOT_BOTTOM >= 1.0 && INERT_ROWS_AT_PLOT_BOTTOM < 2.0);
const _: () = assert!(WHEEL_GAIN_DB_PER_NOTCH >= 0.0238 && WHEEL_GAIN_DB_PER_NOTCH <= 0.0250);
// The floor is the shortest observed interval or below it.
const _: () = assert!(WHEEL_ACCEL_MIN_DT_MS > 0 && WHEEL_ACCEL_MIN_DT_MS <= 33);
// Enough turns for one notch of 0.125-notch fragments (8), at most what `Default` derives (32).
const _: () = assert!(WHEEL_RATE_TURNS >= 8 && WHEEL_RATE_TURNS <= 32);
// 520 ms joins and 530 ms does not (measured).
const _: () = assert!(WHEEL_UNDO_GROUP_MS >= 520 && WHEEL_UNDO_GROUP_MS < 530);
// 6 is the bottom on a cut's dot.
const _: () = assert!(CUT_DOT_WHEEL_MIN_SLOPE_DB == 6.0);
// Double-click on the curve: y 272 and 280, 4 px off the 0 dB line, give 0 dB; y 185, 91 px off, does not.
const _: () = assert!(CURVE_DBL_ZERO_SNAP_PX >= 4.0 && CURVE_DBL_ZERO_SNAP_PX < 91.0);

// ---- the dynamic band's pieces ----------------------------------------------

/// A Free corner tab's grab half-extents, px: 18 × 24 centred on the tab (the 14 × 20 tab and
/// 2 px round it). SauceEQ's own value. The range handle's grab is the drawing's
/// (`graph::dynamics::HANDLE_GRAB_HALF`, 24 × 14).
pub const TAB_GRAB_HALF: (f64, f64) = (9.0, 12.0);
/// The tab grab's centre row below the plot's top, px: rows top + 2 … top + 26.
pub const TAB_GRAB_CENTRE_BELOW_TOP: f64 = 14.0;
const _: () = assert!(TAB_GRAB_HALF.0 == 9.0 && TAB_GRAB_HALF.1 == 12.0);
const _: () = assert!(TAB_GRAB_CENTRE_BELOW_TOP == 14.0);

#[cfg(test)]
mod tests {
    use super::*;

    /// 1600^x from the harness's own definition (Q = 0.025·1600^raw), written out here so that no
    /// expected value comes from the constant it checks.
    fn span(x: f64) -> f64 {
        1600f64.powf(x)
    }

    // The plain notch's factor is
    // 1600^∓0.004 and matches the harness readbacks to their 6 printed decimals: one notch up from
    // Q 1 → 0.970920, down → 1.029951. The Ctrl drag's
    // factor per px is 1600^−0.005: 20 px up → 0.478176, 100 px → 0.025000.
    #[test]
    fn exact_q_steps() {
        assert_eq!(Q_HOST_SPAN, 1600.0);
        assert_eq!(WHEEL_Q_STEP, 0.004);
        let up = Q_HOST_SPAN.powf(-WHEEL_Q_STEP);
        let down = Q_HOST_SPAN.powf(WHEEL_Q_STEP);
        assert!((up / span(-0.004) - 1.0).abs() < 1e-15, "{up}");
        assert!((up - 0.970_920).abs() < 1e-6, "{up}");
        assert!((down - 1.029_951).abs() < 1e-6, "{down}");
        assert!((CTRL_DRAG_Q_PER_PX / span(-0.005) - 1.0).abs() < 1e-15);
        let ctrl = |px: i32| CTRL_DRAG_Q_PER_PX.powi(px);
        assert!((ctrl(20) - 0.478_176).abs() < 1e-6, "{}", ctrl(20));
        assert!((ctrl(100) - 0.025_000).abs() < 1e-6, "{}", ctrl(100));
    }

    // The Shift notch is a tenth of
    // the plain notch in the Q host value: 1600^−0.0004, so ten Shift notches are one plain notch;
    // the measured readouts 0.997, 0.994, 0.991, 0.988, 0.985 hold to their 3 decimals.
    #[test]
    fn the_shift_notch_is_a_tenth_of_the_plain_notch() {
        assert!((WHEEL_Q_PER_NOTCH_FINE / span(-WHEEL_Q_STEP / 10.0) - 1.0).abs() < 1e-15);
        let ten = WHEEL_Q_PER_NOTCH_FINE.powi(10);
        assert!(
            (ten / Q_HOST_SPAN.powf(-WHEEL_Q_STEP) - 1.0).abs() < 1e-14,
            "{ten}"
        );
        for (k, want) in [(1, 0.997), (2, 0.994), (3, 0.991), (4, 0.988), (5, 0.985)] {
            let got = WHEEL_Q_PER_NOTCH_FINE.powi(k);
            assert!((got - want).abs() <= 0.0005, "notch {k}: {got}");
        }
    }

    // Alt+Ctrl ±0.024000 dB per notch.
    #[test]
    fn the_gain_step_is_0_024_db() {
        assert_eq!(WHEEL_GAIN_DB_PER_NOTCH, 0.024);
    }
}
