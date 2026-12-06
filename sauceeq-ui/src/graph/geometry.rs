//! Band geometry shared by hit-testing (`interaction`) and drawing,
//! so a dot is hit exactly where it is drawn. Pure math over [`Layout`], in its
//! pixel-index convention (`graph/layout` module docs).

use sauceeq_dsp::band::{BandParams, Shape, Slope};
use sauceeq_dsp::filter::Design;
use sauceeq_dsp::filter::prototype::{self, Prototype};

use super::layout::Layout;
use crate::backend::{DisplayRange, EqSnapshot};

/// The digital design the heard response is compared with where the display meets the audio:
/// the one all 27 measured curves match. The display itself draws the analog
/// prototype ([`BandResponse`]).
pub const DISPLAY_DESIGN: Design = Design::Matched;

/// The heard response's sample rate in those comparisons, and the fs/2 the display does not
/// join at: the reference renders' and the trial session's 48 kHz.
pub const DISPLAY_FS: f64 = 48_000.0;

/// Gainless shapes: Q × 10 per this many dB, both for a Low/High Cut node's height above 0 dB
/// ([`node_db`]) and for the plain vertical drag that moves it there (re-exported by
/// `interaction::constants`): 60 / log₁₀ 1600 = 18.725890517453543 dB, the Q host value
/// (Q = 0.025·1600^v) up by 1/60 per dB of travel.
// VERIFIED (curve drags of a cut in the zone scans):
// a cut curve-dragged up at range 12 reads Q 1.033792 at 5 px … 1.490033 at 60 px,
// v = 0.5 + travel / 1110, i.e. +1/60 per dB at 18.5 px/dB). Only range 12 and upward travel were
// run (INFERRED: per dB of travel at the other ranges, and downward).
pub const GAINLESS_Q_DB_PER_DECADE: f64 = 18.725_890_517_453_543;
// 60 / log₁₀ 1600 (a const fn cannot take the logarithm): log₁₀ 1600 = 3.2041199826559246.
const _: () = assert!(
    GAINLESS_Q_DB_PER_DECADE * 3.204_119_982_655_924_6 > 60.0 - 1e-12
        && GAINLESS_Q_DB_PER_DECADE * 3.204_119_982_655_924_6 < 60.0 + 1e-12
);

/// A display position in pixel-index coordinates (pointer positions map directly).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// Column.
    pub x: f64,
    /// Row.
    pub y: f64,
}

impl Point {
    /// The point (`x`, `y`).
    #[must_use]
    pub const fn new(x: f64, y: f64) -> Self {
        Point { x, y }
    }

    /// Euclidean distance to `other`.
    #[must_use]
    pub fn distance(self, other: Point) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

/// dB at which a band's node sits: bells and tilts at their gain, shelves at half gain, shapes
/// without gain (cuts, notch, band pass, all pass) on 0 dB, except a Low/High Cut whose Q is
/// above 1: its node rises with Q, so a vertical drag keeps it at the pointer. A brickwall cut
/// has no Q (its design ignores it) and stays on 0 dB at any Q.
// /CURVE rows.2, §5] shelf nodes at half gain (B23: −3.89 dB
// for a −7.78 dB click), cut nodes on the 0 dB line. A High Cut
// raised to Q 1.490 by a 60 px drag has its node at the drag point; the law is the drag's
// (INFERRED, `GAINLESS_Q_DB_PER_DECADE`).
#[must_use]
pub fn node_db(band: &BandParams) -> f64 {
    match band.shape {
        Shape::LowShelf | Shape::HighShelf => band.gain_db / 2.0,
        Shape::LowCut | Shape::HighCut if band.slope == Slope::Brickwall => 0.0,
        Shape::LowCut | Shape::HighCut => (GAINLESS_Q_DB_PER_DECADE * band.q.log10()).max(0.0),
        shape if shape.has_gain() => band.gain_db,
        _ => 0.0,
    }
}

/// One band's response as the display draws and hit-tests it: the band's analog prototype
/// (`prototype::sections`, `s` normalised to f0) at every frequency, on both sides of fs/2,
/// with no join. The processor runs `sauceeq-dsp`'s digital design ([`DISPLAY_DESIGN`]
/// at [`DISPLAY_FS`] is the one the reference renders match), which leaves the prototype near
/// fs/2, so there the drawn curve is not the heard one (`drawn_and_heard_differ_*`
/// test). Flat (0 dB) when the band is disabled or not designable yet, exactly as
/// `response::magnitude_db`: `filter::design` builds from this prototype and
/// fails exactly when it does. Fixed size, no allocation.
// The display draws the analog prototype (x 1060–1132 within
// 0.02–0.20 px); the audio keeps sauceeq-dsp's digital design
// Curves to the window edge (≈ 40.6 kHz at 48 kHz) as in every trial
// measurement: at range 3 the curve stays flat at +2 dB from x 1112 (fs/2) to the meter.
#[derive(Clone, Copy, Debug)]
pub struct BandResponse {
    /// The analog prototype; `None` draws flat.
    analog: Option<Prototype>,
    /// Band frequency: the prototype's `s` is normalised to it.
    f0: f64,
}

impl BandResponse {
    /// `band`'s response.
    #[must_use]
    pub fn new(band: &BandParams) -> Self {
        BandResponse {
            analog: band
                .enabled
                .then(|| prototype::sections(band).ok())
                .flatten(),
            f0: band.freq_hz,
        }
    }

    /// dB at `f` Hz: the analog prototype's, at every frequency.
    #[must_use]
    pub fn db(&self, f: f64) -> f64 {
        let Some(analog) = &self.analog else {
            return 0.0;
        };
        let x = f / self.f0;
        let sections = analog.as_slice().iter();
        sections.map(|a| 10.0 * a.magnitude_sq(x).log10()).sum()
    }
}

/// `band` as the processor gets it under Depth `scale` (the band-gain factor, 1.0 = 100 %):
/// [`BandParams::with_gain_scale`] (the dB gain × `scale` for shapes with a gain, others
/// bit-identical), as the plug-in's `sync_bands` hands it over, then [`BandParams::clamp`], as the
/// processor's `set_band` takes it (a scaled gain beyond ±30 dB is heard at ±30 dB). Every curve is
/// drawn and hit-tested on this band ([`band_db`] of it); a dot stays on the band itself
/// ([`node_pos`]). A `scale` that is not finite is taken as 1.0 (100 %), as `sync_bands` does
/// (the range cannot produce one). Pure, no allocation.
#[must_use]
pub fn heard(band: &BandParams, scale: f64) -> BandParams {
    let scale = if scale.is_finite() { scale } else { 1.0 };
    band.with_gain_scale(scale).clamp()
}

/// `band`'s dB at `f` Hz as drawn and hit-tested ([`BandResponse`]): give it [`heard`]'s band.
#[must_use]
pub fn band_db(band: &BandParams, f: f64) -> f64 {
    BandResponse::new(band).db(f)
}

/// Bottom of a cut or notch node's stem: the y of the band's own curve at its frequency (the
/// stem runs from the node to it); `None` for shapes without a stem.
// cut/notch stems to the band's curve; a raised cut's stem goes
// down to the curve.
#[must_use]
pub fn stem_end_y(band: &BandParams, layout: &Layout) -> Option<f64> {
    matches!(band.shape, Shape::LowCut | Shape::HighCut | Shape::Notch)
        .then(|| layout.y_of_db(band_db(band, band.freq_hz)))
}

/// Centre of `band`'s node.
#[must_use]
pub fn node_pos(band: &BandParams, layout: &Layout) -> Point {
    Point::new(
        layout.x_of_freq(band.freq_hz),
        layout.y_of_db(node_db(band)),
    )
}

/// How far past a display range a dot drag takes the dragged nodes before the drawn range steps
/// up ([`drag_range`]): 1.1 × the range's dB, as the fraction (numerator, denominator)
/// 11 / 10 so that every threshold is the decimal value to the last bit: 3.3, 6.6, 13.2 and 33 dB
/// (`6.0 * 1.1` is one f64 above 6.6).
// VERIFIED bracket 1.0991–1.1081 × the range (every step falls
// between the last readback that keeps a range and the first that leaves it, 2 px apart at the
// first step, 4 px at the second); the exact 1.1 INFERRED.
pub const DRAG_EXPAND_FACTOR: (f64, f64) = (11.0, 10.0);
const _: () = assert!(
    DRAG_EXPAND_FACTOR.0 > 1.0991 * DRAG_EXPAND_FACTOR.1
        && DRAG_EXPAND_FACTOR.0 < 1.1081 * DRAG_EXPAND_FACTOR.1
);

/// The display range drawn while a dot drag holds `dragged` (their current values) and the
/// chosen range is `chosen`: the first range from `chosen` upward (3, 6,
/// 12, 30 dB) at which the largest |node dB| ([`node_db`]) of the dragged bands is at most
/// [`DRAG_EXPAND_FACTOR`] × that range's dB (3.3, 6.6, 13.2, 33 dB); [`DisplayRange::Db30`] if
/// none is. A chosen range never shrinks, and no dragged band draws `chosen`. The app evaluates
/// it on every move, so the chosen range returns once the nodes are back within it. No
/// allocation.
// VERIFIED (Bell, readbacks every 2 px while
// held): from 6 dB, +6.594593 and
// −6.594595 dB keep 6, +6.648647 and −6.648647 → 12, −13.189190 keeps 12, −13.297298 → 30; from
// 3 dB, ±3.297298 keep 3, +3.324326 and −3.324324 → 6, −6.594595 keeps 6, −6.648649 → 12; from
// 12 dB, −13.189190 keeps 12, −13.297297 → 30: each step where |gain| passes 1.1 × the current
// range, at the top and at the bottom alike; a return to 0 dB while held draws the starting range
// again. Earlier readings (+18.16 dB at 12 → 30, +4.54 dB at 3 → 6; +3.24 dB at 3 stays
// 3) agree with it. The level is the node's dB: a Bell's gain VERIFIED; a shelf's node at half its
// gain, a cut's Q-driven node, and with several dragged bands the largest |node dB| INFERRED
// (unmeasured → an H2 follow-up trace). INFERRED: "the smallest range that fits" rather than "one
// step at a time" (no readback crossed two thresholds at once); no hysteresis on the way back (the
// trace shows only the starting range restored at 0 dB); a level exactly at the threshold keeps
// the range.
#[must_use]
pub fn drag_range(
    chosen: DisplayRange,
    dragged: impl IntoIterator<Item = BandParams>,
) -> DisplayRange {
    let level = dragged
        .into_iter()
        .map(|b| node_db(&b).abs())
        .fold(0.0, f64::max);
    let (num, den) = DRAG_EXPAND_FACTOR;
    let fits = |range: DisplayRange| level <= range.db() * num / den;
    let mut wider = DisplayRange::ALL.iter().copied();
    wider
        .find(|&r| r.db() >= chosen.db() && fits(r))
        .unwrap_or(DisplayRange::Db30)
}

/// The overall (composite) curve's dB at window column `x`: the sum of every used band's
/// [`band_db`] in band order under Depth (the snapshot's `output.gain_scale`, [`heard`]), as
/// drawn; no allocation.
#[must_use]
pub fn composite_db_at(snapshot: &EqSnapshot, layout: &Layout, x: f64) -> f64 {
    let (f, scale) = (layout.freq_of_x(x), snapshot.output.gain_scale);
    let used = snapshot.bands.iter().filter(|s| s.used);
    used.map(|s| band_db(&heard(&s.params, scale), f)).sum()
}

/// Whether `p` is on a pixel of `r` (a Layout `(first, count)` rectangle).
pub(crate) fn covers(r: iced::Rectangle, p: Point) -> bool {
    let (x, y) = (f64::from(r.x), f64::from(r.y));
    (x..x + f64::from(r.width)).contains(&p.x) && (y..y + f64::from(r.height)).contains(&p.y)
}

/// Whether `p` is on the frequency-label strip (the zoom/pan target).
#[must_use]
pub fn over_freq_scale(layout: &Layout, p: Point) -> bool {
    covers(layout.label_strip(), p)
}

/// Whether `p` is off the plot or on the range button or the meter readout's press (the
/// function's 18 × 7, [`Layout::meter_readout`]; its drawn block takes none). The meter's groove
/// and tracks take no press and block none: every plot gesture works under them.
#[must_use]
pub fn over_control(layout: &Layout, p: Point) -> bool {
    !covers(layout.plot(), p)
        || covers(layout.range_button(), p)
        || covers(layout.meter_readout(), p)
}

/// Whether `p` is on the output meter's readout box: its press resets the readout and the clip
/// marks.
#[must_use]
pub fn over_meter_readout(layout: &Layout, p: Point) -> bool {
    covers(layout.meter_readout(), p)
}

/// The output meter's inner rows (pixel indices, first and last) a bar, hold mark or clip mark
/// may take: the tracks' rows inside their 1 px border (51 … 682 at 712 px).
#[must_use]
pub fn meter_rows(layout: &Layout) -> (i32, i32) {
    track_rows(layout.meter_tracks()[0])
}

/// The inner rows of a meter track drawn as `track` (1 px border included), as [`meter_rows`].
fn track_rows(track: iced::Rectangle) -> (i32, i32) {
    let top = f64::from(track.y) + 1.0;
    let bottom = f64::from(track.y + track.height) - 2.0;
    (top as i32, bottom as i32)
}

/// The row (pixel index) of the output meter level `db` (dBFS): the gray analyzer scale's map
/// ([`Layout::y_of_analyzer_db`]: 0 dB at row 54, −90 dB at row 625 at 712 px and 90 dB range;
/// continued above 0 dB), rounded, clamped to [`meter_rows`].
// INFERRED (approach §7): the meter on the gray scale at Range 60 / 120 and other heights.
#[must_use]
pub fn meter_row(layout: &Layout, db: f64) -> i32 {
    let (top, bottom) = meter_rows(layout);
    let y = layout.y_of_analyzer_db(db).round();
    // Not `f64::clamp`, which panics when the track has no inner row (`bottom < top`, a canvas
    // lower than 81 px): the top row then. A NaN level goes to the last
    // row (`f64::min` returns its non-NaN argument); no caller passes NaN today.
    y.min(f64::from(bottom)).max(f64::from(top)) as i32
}

/// Whether the output meter has rows to draw on in `layout`: its tracks have an inner row (a
/// canvas at least 81 px high) and the gray scale runs down from 0 dB, its −range row below its
/// 0 dB row (higher than 141 px). Otherwise the meter draws nothing (`crate::meter::MeterDraw`)
/// and its floor is −range ([`meter_floor_db`]).
// INFERRED: a meter in a window this small is unmeasured (the window has a minimum size).
#[must_use]
pub fn meter_drawable(layout: &Layout) -> bool {
    drawable_on(layout, meter_rows(layout))
}

/// [`meter_drawable`] for a track with inner rows `top` … `bottom`.
fn drawable_on(layout: &Layout, (top, bottom): (i32, i32)) -> bool {
    let span = layout.y_of_analyzer_db(layout.analyzer_floor_db()) - layout.y_of_analyzer_db(0.0);
    bottom >= top && span > 0.0
}

/// The lowest meter floor in ranges below 0 dB: [`meter_floor_db`] never goes under
/// `METER_FLOOR_MAX_RANGES` × −range (−180 dB at Range 90). It holds only on canvases lower than
/// about 200 px, where the gray span nears 0 and the floor would run toward −∞ (−5265 dB at
/// 142 px), keeping a bar falling for minutes; at 712 px the floor is 1.10 ranges down.
// INFERRED: our own bound.
const METER_FLOOR_MAX_RANGES: f64 = 2.0;
const _: () = assert!(METER_FLOOR_MAX_RANGES > 1.99 && METER_FLOOR_MAX_RANGES < 2.01);

/// The output meter's floor (dBFS): the gray-scale level half a pixel below the last inner row,
/// so a level above it has a row on the tracks ([`meter_row`] ≤ the last row) and one at or
/// below it none (−99.06 dB at 712 px and 90 dB range), never under [`METER_FLOOR_MAX_RANGES`]
/// ranges. Where the meter has no rows ([`meter_drawable`]) it is −range: finite, so a fed bar
/// falls under it and the frame loop stops. `crate::meter::floor_db` is its one user.
#[must_use]
pub fn meter_floor_db(layout: &Layout) -> f64 {
    floor_on(layout, meter_rows(layout))
}

/// [`meter_floor_db`] of a meter track `track_top` px below `layout`'s plot top whose bottom edge
/// is `track_bottom_above_plot_bottom` px above the plot's bottom edge: the floor a track on those
/// rows would have, whatever rows `layout`'s own tracks take (the peak readout's floor,
/// [`crate::regions::ReadoutFloor::TrackSpan`]). Its rectangle is built as
/// [`Layout::meter_tracks`] builds a track (`f32` top and height), so its rows round the same way.
#[must_use]
pub fn track_span_floor_db(
    layout: &Layout,
    track_top: f64,
    track_bottom_above_plot_bottom: f64,
) -> f64 {
    let top = layout.plot_top() + track_top;
    let bottom = layout.plot_bottom() - track_bottom_above_plot_bottom;
    let track = iced::Rectangle::new(
        iced::Point::new(0.0, top as f32),
        iced::Size::new(0.0, (bottom - top) as f32),
    );
    floor_on(layout, track_rows(track))
}

/// [`meter_floor_db`] for a track with inner rows `rows`.
fn floor_on(layout: &Layout, rows: (i32, i32)) -> f64 {
    let range_floor = layout.analyzer_floor_db();
    if !drawable_on(layout, rows) {
        return range_floor;
    }
    let (_, bottom) = rows;
    let (zero, floor) = (
        layout.y_of_analyzer_db(0.0),
        layout.y_of_analyzer_db(range_floor),
    );
    let at_bottom = range_floor * (f64::from(bottom) + 0.5 - zero) / (floor - zero);
    at_bottom.max(METER_FLOOR_MAX_RANGES * range_floor)
}

/// [`reference_layout`]'s twin on the product layout (`Regions::PRODUCT`), for tests that draw a
/// canvas or widget and read its pixels.
#[cfg(test)]
pub(crate) fn product_layout(range: DisplayRange) -> Layout {
    window_layout(&crate::regions::Regions::PRODUCT, range)
}

/// `regions`' layout in the reference window (1187 × 712, full view) at `range`.
#[cfg(test)]
pub(crate) fn window_layout(
    regions: &'static crate::regions::Regions,
    range: DisplayRange,
) -> Layout {
    use super::layout::{FreqView, constants as k};
    Layout::new(
        iced::Size::new(k::REF_W as f32, k::REF_H as f32),
        regions,
        range,
        FreqView::full(),
    )
}

/// The drawn and hit-tested response near and above Nyquist
/// (the analog prototype on both sides of fs/2).
#[cfg(test)]
mod tests {
    use sauceeq_dsp::band::{Shape, Slope};
    use sauceeq_dsp::filter;
    use sauceeq_dsp::response;

    use super::*;
    use crate::backend::DisplayRange;

    /// Review P4d minor (`heard`): a Depth that is not finite is heard as 100 %, as the plug-in's
    /// `sync_bands` hands it over — a Bell +12 dB stays the band itself (+12.0 dB) under NaN, +∞
    /// and −∞: not 0 dB through `clamp`'s NaN fallback, not ±30 dB.
    #[test]
    fn heard_takes_a_scale_that_is_not_finite_as_100_percent() {
        let band = BandParams {
            shape: Shape::Bell,
            slope: Slope::DbPerOct(12.0),
            freq_hz: 1000.0,
            gain_db: 12.0,
            q: 1.0,
            enabled: true,
        };
        for scale in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let h = heard(&band, scale);
            assert_eq!(h.gain_db, 12.0, "scale {scale}: {h:?}");
            assert_eq!(h, band, "scale {scale}: the band itself");
        }
        assert_eq!(
            heard(&band, 0.5).gain_db,
            6.0,
            "a finite scale still scales"
        );
    }

    /// The sum of `band`'s analog prototype sections at `f` (`|H|²` multiplied, then one log):
    /// the curve the display draws, computed apart from [`BandResponse::db`].
    fn prototype_db(band: &BandParams, f: f64) -> f64 {
        let sections = prototype::sections(band).expect("designable");
        let x = f / band.freq_hz;
        let power: f64 = sections
            .as_slice()
            .iter()
            .map(|a| a.magnitude_sq(x))
            .product();
        10.0 * power.log10()
    }

    /// The drawn response is the analog prototype on both sides of fs/2, so it has no
    /// step there; every shape at its default parameters is the same value just below fs/2 and
    /// at fs/2 (≤ 1e-9 dB), and that value is the prototype's. High Cut: −55.208 dB at fs/2.
    #[test]
    fn no_step_at_nyquist_for_every_default_shape() {
        let nyquist = DISPLAY_FS / 2.0;
        let just_below = nyquist.next_down();
        let shapes = [
            Shape::Bell,
            Shape::LowShelf,
            Shape::LowCut,
            Shape::HighShelf,
            Shape::HighCut,
            Shape::Notch,
            Shape::BandPass,
            Shape::TiltShelf,
            Shape::FlatTilt,
            Shape::AllPass,
        ];
        for shape in shapes {
            let band = BandParams::default_for(shape);
            let r = BandResponse::new(&band);
            let below = r.db(just_below);
            let analog = prototype_db(&band, just_below);
            assert!(
                (below - analog).abs() < 1e-9,
                "{shape:?}: {below} vs {analog}"
            );
            let step = (below - r.db(nyquist)).abs();
            assert!(
                step <= 1e-9,
                "{shape:?}: {below} → {} ({step} dB)",
                r.db(nyquist)
            );
        }
        let hc = BandResponse::new(&BandParams::default_for(Shape::HighCut));
        assert!(
            (hc.db(nyquist) - -55.208).abs() < 1e-3,
            "{}",
            hc.db(nyquist)
        );
    }

    /// The same at every designable slope of every shape:
    /// Q 0.1 / 1 / 10, gain ±12 dB where the shape has gain, f0 20 Hz … 20 kHz in third
    /// octaves, Low Cut included (the drawn curve no longer joins the digital one).
    #[test]
    fn no_step_at_nyquist_at_every_designable_slope() {
        let nyquist = DISPLAY_FS / 2.0;
        let just_below = nyquist.next_down();
        let (mut worst, mut cases) = ((0.0f64, String::new()), 0);
        for shape in Shape::ALL {
            for slope in shape.fixed_slopes() {
                for q in [0.1, 1.0, 10.0] {
                    for gain_db in if shape.has_gain() {
                        [-12.0, 12.0]
                    } else {
                        [0.0, 0.0]
                    } {
                        for k in 0..31 {
                            let band = BandParams {
                                shape,
                                slope: *slope,
                                freq_hz: 20.0 * 2f64.powf(f64::from(k) / 3.0),
                                gain_db,
                                q,
                                enabled: true,
                            };
                            if filter::design(&band, DISPLAY_DESIGN, DISPLAY_FS).is_err() {
                                continue;
                            }
                            let r = BandResponse::new(&band);
                            let step = (r.db(just_below) - r.db(nyquist)).abs();
                            if step > worst.0 {
                                worst = (step, format!("{band:?}"));
                            }
                            assert!(step <= 1e-9, "{band:?}: {step} dB");
                            cases += 1;
                        }
                    }
                }
            }
        }
        println!("{cases} cases, worst step {:.3e} dB: {}", worst.0, worst.1);
    }

    /// Stated on purpose so nobody "fixes" it back: the display draws the analog
    /// prototype while the audio runs the digital design, so near fs/2 they differ. A +30 dB
    /// 12 dB/oct Bell at 16 kHz Q 1 @ 48 kHz, at 20 kHz: drawn 23.7795 dB (the analog
    /// `((1 − x²)² + (x·√2·b)²) / ((1 − x²)² + (x·√2/b)²)`, x = 1.25, b = 10^(30/40)), heard
    /// 24.0142 dB (`filter::design`, the 12 dB/oct Bell rule of S5 §11.1): drawn − heard
    /// −0.2347 dB. Just below fs/2 the gap is −2.3936 dB ("up to ≈ 2.5 dB").
    #[test]
    fn drawn_and_heard_differ_near_fs2_by_design_d064() {
        let band = BandParams {
            shape: Shape::Bell,
            slope: Slope::DbPerOct(12.0),
            freq_hz: 16_000.0,
            gain_db: 30.0,
            q: 1.0,
            enabled: true,
        };
        let heard = |f: f64| {
            let digital = filter::design(&band, DISPLAY_DESIGN, DISPLAY_FS).expect("designable");
            let db = digital.magnitude_db(DISPLAY_FS, f);
            assert_eq!(
                db,
                response::magnitude_db(&band, DISPLAY_DESIGN, DISPLAY_FS, f)
            );
            db
        };
        let (drawn, heard_20k) = (band_db(&band, 20_000.0), heard(20_000.0));
        assert!((drawn - 23.779_523).abs() < 1e-6, "drawn {drawn}");
        assert!((heard_20k - 24.014_175).abs() < 1e-4, "heard {heard_20k}");
        let gap = drawn - heard_20k;
        assert!((gap - -0.234_652).abs() < 1e-4, "drawn − heard {gap} dB");
        let below = (DISPLAY_FS / 2.0).next_down();
        let gap = band_db(&band, below) - heard(below);
        assert!(
            (gap - -2.393_582).abs() < 1e-4,
            "drawn − heard {gap} dB at fs/2"
        );
    }

    /// `drag_range` with one dragged node at `db` (a Bell at that gain: its node is its gain).
    fn drawn_for(chosen: DisplayRange, db: f64) -> DisplayRange {
        let bell = BandParams {
            gain_db: db,
            ..BandParams::default_for(Shape::Bell)
        };
        drag_range(chosen, [bell])
    }

    /// The measured range rule (Bell 1 kHz, readbacks
    /// every 2 px while held): the last
    /// readback before and the first after each change of the range (the pointer row in the
    /// note; 0 dB at y 276, 74 / 37 / 18.5 px per dB at 3 / 6 / 12 dB), then the screen-edge
    /// readbacks (y −38 and y 1161). Each step falls where |gain| passes 1.1 × the range, at the
    /// top and at the bottom. Earlier readings keep holding.
    #[test]
    fn the_range_steps_up_where_the_gain_passes_1_1_times_it() {
        use DisplayRange::{Db3, Db6, Db12, Db30};
        let cases = [
            // Readbacks from 6 dB.
            (Db6, 6.594593, Db6, "6 up, y 32: last before"),
            (Db6, 6.648647, Db12, "6 up, y 30: first after"),
            (Db6, -6.594595, Db6, "6 down, y 520: last before"),
            (Db6, -6.648647, Db12, "6 down, y 522: first after"),
            (Db6, -13.189190, Db12, "6 down further, y 764: last before"),
            (Db6, -13.297298, Db30, "6 down further, y 768: first after"),
            // From 3 dB.
            (Db3, 3.297298, Db3, "3 up, y 32: last before"),
            (Db3, -3.297298, Db3, "3 down, y 520: last before"),
            (Db3, 3.324326, Db6, "3 up, y 30: first after"),
            (Db3, -3.324324, Db6, "3 down, y 522: first after"),
            (Db3, -6.594595, Db6, "3 down further, y 764: last before"),
            (Db3, -6.648649, Db12, "3 down further, y 768: first after"),
            // From 12 dB.
            (Db12, -13.189190, Db12, "12 down, y 520: last before"),
            (Db12, -13.297297, Db30, "12 down, y 522: first after"),
            // The screen edges.
            (Db6, 8.486, Db12, "6 up to y −38"),
            (Db3, 4.243, Db6, "3 up to y −38"),
            (Db3, -11.96, Db12, "3 down to y 1161"),
            (Db12, -30.0, Db30, "12 down to y 1161, the −30 dB clamp"),
            // Earlier evidence.
            (Db3, 3.24, Db3, "240 px up at 3 dB does not expand"),
            (Db12, 18.16, Db30, "60 px above the window at 12 dB"),
            (Db3, 4.54, Db6, "60 px above the window at 3 dB"),
            // Nothing is wider than 30 dB.
            (Db30, 30.0, Db30, "30 dB at +30"),
            (Db30, -30.0, Db30, "30 dB at −30"),
        ];
        for (chosen, db, want, why) in cases {
            assert_eq!(
                drawn_for(chosen, db),
                want,
                "{chosen:?} at {db:+} dB: {why}"
            );
        }
        // A wider chosen range never shrinks: +1.03 dB, within 3 dB, drawn at 12 stays at 12.
        assert_eq!(drawn_for(Db12, 1.03), Db12, "never shrinks");
    }

    /// Exactly at the threshold: 6.6 dB at 6 dB keeps 6 and the next f64 above it
    /// draws 12, at both signs; the same at 13.2 dB from 12 dB. The measured step lies between
    /// 1.0991 × and 1.1081 × the range; the exact 1.1 and the equality case
    /// keeping the range are INFERRED.
    #[test]
    fn exactly_at_1_1_times_the_range_keeps_it() {
        use DisplayRange::{Db6, Db12, Db30};
        for sign in [1.0, -1.0] {
            assert_eq!(drawn_for(Db6, sign * 6.6), Db6, "{sign} × 6.6 at 6 dB");
            let above = sign * 6.6f64.next_up();
            assert_eq!(drawn_for(Db6, above), Db12, "{above} at 6 dB");
            assert_eq!(drawn_for(Db12, sign * 13.2), Db12, "{sign} × 13.2 at 12 dB");
            let above = sign * 13.2f64.next_up();
            assert_eq!(drawn_for(Db12, above), Db30, "{above} at 12 dB");
        }
    }

    /// The rule over every dragged node at its node height ([`node_db`]; INFERRED for
    /// all but one Bell): with several bands the largest |node dB| decides, in either order and
    /// at either sign; a High Shelf's node is at half its gain (+26.0 dB → node +13.0, kept at
    /// 12 dB; +26.6 dB → +13.3, drawn at 30); no dragged band keeps the chosen range; a level no
    /// range fits is drawn at 30 dB.
    #[test]
    fn every_dragged_node_counts_at_its_node_height() {
        use DisplayRange::{Db3, Db6, Db12, Db30};
        let bell = |gain_db| BandParams {
            gain_db,
            ..BandParams::default_for(Shape::Bell)
        };
        let shelf = |gain_db| BandParams {
            gain_db,
            ..BandParams::default_for(Shape::HighShelf)
        };
        assert_eq!(drag_range(Db12, [bell(0.0), bell(18.16)]), Db30);
        assert_eq!(drag_range(Db12, [bell(18.16), bell(0.0)]), Db30);
        let (up, down) = (bell(3.324326), bell(-6.648649));
        assert_eq!(drag_range(Db3, [up, down]), Db12, "the lower node decides");
        assert_eq!(drag_range(Db3, [down, up]), Db12, "either order");
        let (up, down) = (bell(6.648647), bell(-3.324324));
        assert_eq!(drag_range(Db3, [down, up]), Db12, "the upper node decides");
        assert_eq!(drag_range(Db3, [bell(-3.297298), bell(3.297298)]), Db3);
        assert_eq!(drag_range(Db12, [shelf(26.0)]), Db12, "node +13.0");
        assert_eq!(drag_range(Db12, [shelf(26.6)]), Db30, "node +13.3");
        assert_eq!(drag_range(Db12, [shelf(-26.6)]), Db30, "node −13.3");
        assert_eq!(drag_range(Db6, [shelf(13.2)]), Db6, "node +6.6");
        assert_eq!(drag_range(Db3, []), Db3, "no dragged band");
        assert_eq!(drag_range(Db30, []), Db30, "no dragged band");
        assert_eq!(drag_range(Db3, [bell(100.0)]), Db30, "none fits");
    }

    // Measured (cut zones):
    // cut zones): a gainless band dragged 60 px up at range 12 (60 / 18.5 = 3.243243 dB of
    // travel) reads Q 1.490033 — the Q host value +1/60 per dB, i.e. Q × 10 per 60 / log₁₀ 1600 dB.
    // The node of that cut stands at the travel's height.
    #[test]
    fn gainless_q_per_db_is_the_host_step() {
        let db = 60.0 / 18.5;
        let q = 10f64.powf(db / GAINLESS_Q_DB_PER_DECADE);
        assert!((q - 1.490_033).abs() <= 1e-6, "Q {q}");
        let cut = BandParams {
            q: 1.490_033,
            ..BandParams::default_for(Shape::HighCut)
        };
        assert!((node_db(&cut) - db).abs() <= 1e-5, "{}", node_db(&cut));
    }

    // A brickwall cut's node sits on 0 dB at every Q (it has no Q); the same cut at 96 dB/oct
    // and Q 1.490033 stands at +3.243243 dB.
    #[test]
    fn a_brickwall_cut_node_stays_on_0_db() {
        for shape in [Shape::LowCut, Shape::HighCut] {
            for q in [0.025, 0.5, 1.0, 1.490_033, 40.0] {
                let wall = BandParams {
                    slope: Slope::Brickwall,
                    q,
                    ..BandParams::default_for(shape)
                };
                assert_eq!(node_db(&wall), 0.0, "{shape:?} Q {q}");
            }
            let steep = BandParams {
                slope: Slope::DbPerOct(96.0),
                q: 1.490_033,
                ..BandParams::default_for(shape)
            };
            assert!((node_db(&steep) - 3.243_243).abs() <= 1e-5, "{shape:?}");
        }
    }
}
