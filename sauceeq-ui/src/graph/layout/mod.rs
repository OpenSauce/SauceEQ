//! Display geometry: every "where is it on the main display?" answer
//! (`graph/layout`). Pure math: no drawing, widget or state machine. Pixel → value
//! mapping goes only through [`Layout`].
//!
//! **Measurements.** The display's numbers were measured
//! at 1187 × 712 @ 100 %; frequency axis
//! as fitted. Every number lives in [`constants`].
//!
//! **Two frequency maps.** Everything drawn (grid, curves, fills, nodes, analyzer) and
//! every hit test against what is drawn uses the grid-line fit ([`Layout::x_of_freq`] /
//! [`Layout::freq_of_x`]: 1 kHz at x 664.43, 324.17 px per decade). A pointer x that becomes a
//! frequency (creation, the hover readout, absolute pointer → frequency) uses the measured readout
//! fit instead ([`Layout::freq_of_pointer`]: 1 kHz at x 664.2375, 324.119 px per decade),
//! which sits 0.09–0.27 px right of the grid fit across the axis.
//!
//! **Coordinates.** Logical px as `f64`, origin at the window's top-left, in the
//! pixel-index convention: `n` names pixel column/row `n`, which is also what the pointer
//! reports over that pixel, so readouts map pointer positions directly.
//! - Rectangles are inclusive ranges as (first, count): columns 1097–1141 →
//!   `x 1097, width 45`; filled on a canvas (pixel `n` spans `[n, n+1)`) they cover exactly
//!   those pixels.
//! - Points (line positions, label anchors and centres) are pixel indices: a 1 px line at
//!   `v` lights pixel `v.round()`; on a canvas draw it through
//!   `chrome::geometry::snap_line(v + PIXEL_CENTRE)`, and a text centre `c` sits at
//!   `c + PIXEL_CENTRE`. Yellow and gray label `x` is the right ink column.
//!
//! **Other window sizes (INFERRED, checklist C21).** At 1187 × 712 every
//! number is the measurement. Elsewhere each element keeps its px offset from the plot edge
//! it sits on (the plot is the window less the layout's [`Regions`]: its top row
//! [`Regions::plot_top`] … [`Regions::plot_bottom_inset`] above the window bottom: the
//! reference's plot over its bottom strip's 25 rows, the product's under its top bar's 25 rows):
//! 10 Hz stays 16.09 px from the left edge and
//! 30 kHz 43.73 px from the right (px per decade scales with the width); +range stays 54 px
//! below the top and −range 189 px above the plot's bottom (214 above the window's); labels,
//! the two sides keep their offsets from their edges — the level side (meter, readout, analyzer
//! labels) from the left, the gain side (range button, gain labels) from the right (A2P-02; the
//! regions' [`crate::regions::Sides`]); label strip and gray floor (−90 dB) from the plot's bottom,
//! the analyzer's canvas floor 25 px below it ([`constants::ANALYZER_FLOOR_BELOW_PLOT`]), the bar
//! from the window's; the edge fades
//! keep their ramps in px from each window edge; horizontal-line weights follow the row's
//! place in the ±range span. The gray scale is pinned to +range and its floor, not to −range, so −90 stays
//! inside the plot at every height (the two agree at 712).
//!
//! **Zoom.** A [`FreqView`] is the log span between the two axis
//! anchors (10 Hz – 30 kHz when full). [`Layout::zoom_by_drag`] doubles px per decade per
//! 100 px of upward drag (VERIFIED, measured: ×2.00000 for 100 one-pixel steps, exactly
//! logarithmic) and keeps the frequency at `anchor_x` there. The anchor is
//! [`Layout::zoom_anchor_x`] of the pressed pointer column (VERIFIED, h7a): the pressed
//! frequency, unless a labelled grid line lies within [`constants::ZOOM_SNAP_PX`] (20 px of the
//! current view, inside the measured [19.79, 20.21))
//! of the press, which is then kept
//! instead. [`Layout::pan_by_drag`] moves the view by the drag in pointer px, the grabbed
//! frequency following the pointer at the current zoom (measured: the shifts are whole
//! pointer px). Which moves drive the pan and which
//! the zoom is the drag's start rule (`graph::interaction::zoom`):
//! the pan counts from the move that decided it, not from the press (a 1 px pan
//! moves the view 93 of its 100 px). Both take the travels the drag holds and are called on the
//! layout of the view at the press. The view never passes the full view (measured: the pan
//! stops with 10 Hz at x 16.0 / 30 kHz at x 1143.0; the largest zoom's inverse drags end on the
//! full view) and never spans less than two octaves ([`constants::MAX_ZOOM`], ×5.775373).
//!
//! **Frequency-label rule (INFERRED).** A grid line is labelled when its
//! mantissa is 1, 2 or 5 (any of 1–9 from [`constants::DENSE_LABELS_MIN_PX_PER_DECADE`]) and
//! it lies between [`constants::FREQ_LABEL_MIN_X`] and [`constants::FREQ_LABEL_MAX_FROM_RIGHT`]
//! from the right edge: the smallest rule giving both verified sets (full view, ×2.83 at
//! 1 kHz). Other levels are UNVERIFIED (C19). The 15 Hz line is never labelled.

pub mod constants;
#[cfg(test)]
pub(crate) mod tests;

use iced::{Rectangle, Size};

pub use crate::backend::{AnalyzerRange, DisplayRange};
use crate::regions::Regions;

use constants as k;

/// Add to a pixel-index point to get the canvas coordinate of that pixel's centre.
pub const PIXEL_CENTRE: f64 = 0.5;

/// `log10` of the full view's anchor frequencies.
const FULL_LOG_LO: f64 = 1.0;
const FULL_LOG_HI: f64 = 3.0 + k::LOG10_30;
const FULL_DECADES: f64 = FULL_LOG_HI - FULL_LOG_LO;

/// The 31 grid lines, their label text and mantissa (0: never labelled).
// 10, 15, 20, 30 … 90 Hz, 100 … 900 Hz, 1 … 9 kHz, 10/20/30 kHz.
const LINE_HZ: [f64; 31] = [
    10.0, 15.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0, 90.0, 100.0, 200.0, 300.0, 400.0, 500.0,
    600.0, 700.0, 800.0, 900.0, 1e3, 2e3, 3e3, 4e3, 5e3, 6e3, 7e3, 8e3, 9e3, 10e3, 20e3, 30e3,
];
const LINE_TEXT: [&str; 31] = [
    "10", "15", "20", "30", "40", "50", "60", "70", "80", "90", "100", "200", "300", "400", "500",
    "600", "700", "800", "900", "1k", "2k", "3k", "4k", "5k", "6k", "7k", "8k", "9k", "10k", "20k",
    "30k",
];
const LINE_MANTISSA: [u8; 31] = [
    1, 0, 2, 3, 4, 5, 6, 7, 8, 9, 1, 2, 3, 4, 5, 6, 7, 8, 9, 1, 2, 3, 4, 5, 6, 7, 8, 9, 1, 2, 3,
];
/// Lines with the decade weight ("10 / 100 / 1 k / 10 kHz `--c-grid-major`").
const DECADE_LINES: [f64; 4] = [10.0, 100.0, 1e3, 10e3];
/// Mantissas labelled below the dense threshold.
// `20 50 100 200 500 1k 2k 5k 10k 20k`.
const SPARSE_MANTISSAS: [u8; 3] = [1, 2, 5];

/// Yellow label texts for −30 … +30 dB: signed with a hyphen-minus, unsigned "0".
// label sets.
const SIGNED_DB: [&str; 61] = [
    "-30", "-29", "-28", "-27", "-26", "-25", "-24", "-23", "-22", "-21", "-20", "-19", "-18",
    "-17", "-16", "-15", "-14", "-13", "-12", "-11", "-10", "-9", "-8", "-7", "-6", "-5", "-4",
    "-3", "-2", "-1", "0", "+1", "+2", "+3", "+4", "+5", "+6", "+7", "+8", "+9", "+10", "+11",
    "+12", "+13", "+14", "+15", "+16", "+17", "+18", "+19", "+20", "+21", "+22", "+23", "+24",
    "+25", "+26", "+27", "+28", "+29", "+30",
];
/// Gray label texts, 0 … −120 dB in 10 dB steps.
// `0, -10 … -90`.
const GRAY_TEXT: [&str; 13] = [
    "0", "-10", "-20", "-30", "-40", "-50", "-60", "-70", "-80", "-90", "-100", "-110", "-120",
];

/// Line step per display range.
// 3 dB: 1, 6 dB: 1, 12 dB: 3, 30 dB: 10.
const fn grid_step_db(range: DisplayRange) -> f64 {
    match range {
        DisplayRange::Db3 | DisplayRange::Db6 => 1.0,
        DisplayRange::Db12 => 3.0,
        DisplayRange::Db30 => 10.0,
    }
}

/// Analyzer range in dB. Only 90 is evidenced; 60/120 re-space the same span
/// (UNVERIFIED). The one table: the gray scale, the analyzer's draw floor and its idle test
/// all read it.
#[must_use]
pub const fn analyzer_range_db(range: AnalyzerRange) -> f64 {
    match range {
        AnalyzerRange::Db60 => 60.0,
        AnalyzerRange::Db90 => 90.0,
        AnalyzerRange::Db120 => 120.0,
    }
}

/// Visible frequency span: `log10` Hz at the left and right axis anchors.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FreqView {
    log_lo: f64,
    log_hi: f64,
}

impl Default for FreqView {
    fn default() -> Self {
        Self::full()
    }
}

impl FreqView {
    /// The full view: 10 Hz at the left anchor, 30 kHz at the right.
    #[must_use]
    pub const fn full() -> Self {
        FreqView {
            log_lo: FULL_LOG_LO,
            log_hi: FULL_LOG_HI,
        }
    }

    /// Frequency at the left anchor.
    #[must_use]
    pub fn lo_hz(&self) -> f64 {
        10f64.powf(self.log_lo)
    }

    /// Frequency at the right anchor.
    #[must_use]
    pub fn hi_hz(&self) -> f64 {
        10f64.powf(self.log_hi)
    }

    /// Px per decade over the full view's (1 when full).
    #[must_use]
    pub fn zoom(&self) -> f64 {
        FULL_DECADES / (self.log_hi - self.log_lo)
    }

    /// Whether this is the full view.
    #[must_use]
    pub fn is_full(&self) -> bool {
        *self == Self::full()
    }

    /// `decades` wide from `log_lo`, kept inside the full view and the zoom limit. A non-finite
    /// input (a NaN travel, an infinite anchor) leaves the view `self` as it is.
    fn clamped(self, log_lo: f64, decades: f64) -> Self {
        if !(log_lo.is_finite() && decades.is_finite()) {
            return self;
        }
        let decades = decades.max(FULL_DECADES / k::MAX_ZOOM);
        // Zooming back out by the same drag lands on the full view despite rounding.
        if decades >= FULL_DECADES - 1e-9 {
            return Self::full();
        }
        let log_lo = log_lo.clamp(FULL_LOG_LO, FULL_LOG_HI - decades);
        FreqView {
            log_lo,
            log_hi: log_lo + decades,
        }
    }
}

/// A vertical grid line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VLine {
    /// Line frequency in Hz.
    pub freq_hz: f64,
    /// Unrounded x (lights column `x.round()`).
    pub x: f64,
    /// Weight relative to a minor line (decade lines 2.89), before [`Layout::grid_fade`].
    pub weight: f64,
}

/// A horizontal grid line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HLine {
    /// Display dB for [`Layout::db_lines`], analyzer dB for [`Layout::below_range_lines`].
    pub db: f64,
    /// Unrounded y (lights row `y.round()`).
    pub y: f64,
}

/// A text label.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Label {
    /// Exact text.
    pub text: &'static str,
    /// Frequency labels: the line's x (centred on it). Yellow and gray labels:
    /// the right ink column (right-aligned).
    pub x: f64,
    /// Vertical centre of the text box.
    pub centre_y: f64,
}

/// Display geometry for one window size, layout ([`Regions`]: the reference or the product),
/// display range, analyzer range and frequency view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    width: f64,
    height: f64,
    regions: &'static Regions,
    range: DisplayRange,
    analyzer: AnalyzerRange,
    view: FreqView,
}

/// An iced rectangle (f32); at whole-px window sizes every value here is a whole px.
fn rect(x: f64, y: f64, (width, height): (f64, f64)) -> Rectangle {
    Rectangle::new(
        iced::Point::new(x as f32, y as f32),
        Size::new(width as f32, height as f32),
    )
}

impl Layout {
    /// Geometry of a `window`-sized display on `regions` at `range` showing `view`, with the
    /// default (90 dB) analyzer range.
    #[must_use]
    pub fn new(
        window: Size,
        regions: &'static Regions,
        range: DisplayRange,
        view: FreqView,
    ) -> Self {
        let (width, height) = (f64::from(window.width), f64::from(window.height));
        let analyzer = AnalyzerRange::default();
        Layout {
            width,
            height,
            regions,
            range,
            analyzer,
            view,
        }
    }

    /// The same geometry with another analyzer range (gray scale).
    #[must_use]
    pub fn with_analyzer_range(self, analyzer: AnalyzerRange) -> Self {
        Layout { analyzer, ..self }
    }

    /// The gray scale's floor in dBFS (−analyzer range), its lowest label; the analyzer draws
    /// below it down to [`Self::analyzer_bottom_db`].
    #[must_use]
    pub fn analyzer_floor_db(&self) -> f64 {
        -analyzer_range_db(self.analyzer)
    }

    /// Frequency view.
    #[must_use]
    pub fn view(&self) -> FreqView {
        self.view
    }

    /// The same geometry showing `view` (a scale drag reads the layout of the view at its press
    /// in the window of each event: `graph::interaction::zoom`).
    #[must_use]
    pub fn with_view(self, view: FreqView) -> Self {
        Layout { view, ..self }
    }

    // ---- axes ---------------------------------------------

    /// x of the drawn axis's left anchor (10 Hz in the full view).
    fn axis_left(&self) -> f64 {
        self.plot_left() + k::FREQ_AXIS_LEFT
    }

    fn axis_px(&self) -> f64 {
        self.plot_right() - k::FREQ_AXIS_RIGHT_FROM_RIGHT - self.axis_left()
    }

    /// Px per decade of the current view.
    #[must_use]
    pub fn px_per_decade(&self) -> f64 {
        self.axis_px() / (self.view.log_hi - self.view.log_lo)
    }

    /// x of `hz` (> 0) on the pure log axis.
    #[must_use]
    pub fn x_of_freq(&self, hz: f64) -> f64 {
        self.axis_left() + (hz.log10() - self.view.log_lo) * self.px_per_decade()
    }

    /// Frequency drawn at `x`: the inverse of [`Self::x_of_freq`], for everything drawn (curves,
    /// fills, the overall curve, the analyzer) and for hit tests against what is drawn. A
    /// pointer position becomes a frequency through [`Self::freq_of_pointer`] instead.
    #[must_use]
    pub fn freq_of_x(&self, x: f64) -> f64 {
        10f64.powf(self.view.log_lo + (x - self.axis_left()) / self.px_per_decade())
    }

    /// Px per decade of the pointer (readout) map in the current view: 324.119
    /// in the full view at 1187 px. [`Self::freq_of_pointer`] and a dot drag's horizontal travel
    /// use it.
    #[must_use]
    pub fn pointer_px_per_decade(&self) -> f64 {
        let axis = self.plot_right() - k::POINTER_AXIS_RIGHT_FROM_RIGHT - self.pointer_axis_left();
        axis / (self.view.log_hi - self.view.log_lo)
    }

    /// The pointer column of the readout map's left anchor (10 Hz in the full view).
    fn pointer_axis_left(&self) -> f64 {
        self.plot_left() + k::POINTER_AXIS_LEFT
    }

    /// The frequency a pointer at `x` stands for: the measured readout map, 1 kHz
    /// at x 664.2375 and 324.119 px per decade in the full view at 1187 px, anchored to the window
    /// edges and following the view as [`Self::freq_of_x`] does. Creation, the hover readout and
    /// absolute pointer → frequency use it; drawing keeps the grid map.
    #[must_use]
    pub fn freq_of_pointer(&self, x: f64) -> f64 {
        let px_per_decade = self.pointer_px_per_decade();
        10f64.powf(self.view.log_lo + (x - self.pointer_axis_left()) / px_per_decade)
    }

    /// The pointer column standing for `hz` (> 0): the inverse of [`Self::freq_of_pointer`].
    #[must_use]
    pub fn pointer_x_of_freq(&self, hz: f64) -> f64 {
        self.pointer_axis_left() + (hz.log10() - self.view.log_lo) * self.pointer_px_per_decade()
    }

    /// The +range row (also the gray scale's 0 dB row): y 54 at 712 px, in every range.
    #[must_use]
    pub fn db_top(&self) -> f64 {
        self.plot_top() + k::DB_TOP_Y
    }

    /// The −range row.
    fn db_bottom(&self) -> f64 {
        self.plot_bottom() - k::DB_BOTTOM_ABOVE_PLOT_BOTTOM
    }

    fn px_per_db(&self) -> f64 {
        (self.db_bottom() - self.db_top()) / (2.0 * self.range.db())
    }

    /// y of `db` on the display scale; linear past ±range.
    #[must_use]
    pub fn y_of_db(&self, db: f64) -> f64 {
        (self.db_top() + self.db_bottom()) / 2.0 - db * self.px_per_db()
    }

    /// Display dB at `y`.
    #[must_use]
    pub fn db_of_y(&self, y: f64) -> f64 {
        ((self.db_top() + self.db_bottom()) / 2.0 - y) / self.px_per_db()
    }

    /// Rows from the gray scale's 0 dB row down to its floor (−analyzer range).
    fn gray_span(&self) -> f64 {
        self.plot_bottom() - k::GRAY_FLOOR_ABOVE_PLOT_BOTTOM - self.db_top()
    }

    /// y of `db` (≤ 0) on the gray analyzer scale: 0 at +range, −analyzer range at the floor.
    #[must_use]
    pub fn y_of_analyzer_db(&self, db: f64) -> f64 {
        self.db_top() - db / analyzer_range_db(self.analyzer) * self.gray_span()
    }

    /// Gray-scale dB at the analyzer's canvas bottom ([`Self::analyzer_canvas_bottom`]): the gray
    /// map continued linearly below −range; the analyzer draws down to here. −103.7 at
    /// 1187 × 712, 90 dB, on both layouts.
    #[must_use]
    pub fn analyzer_bottom_db(&self) -> f64 {
        let below_zero = self.analyzer_canvas_bottom() - self.db_top();
        -below_zero / self.gray_span() * analyzer_range_db(self.analyzer)
    }

    /// The analyzer's canvas bottom row (y): [`constants::ANALYZER_FLOOR_BELOW_PLOT`] below the
    /// plot's bottom edge (the slice's F21 fallback b) — the window's bottom edge
    /// on the reference (712 at 712 px), 25 px under the window on the product, where a silent
    /// spectrum settles out of sight. The spectrum's fills close here.
    #[must_use]
    pub fn analyzer_canvas_bottom(&self) -> f64 {
        self.plot_bottom() + k::ANALYZER_FLOOR_BELOW_PLOT
    }

    // ---- rectangles -------------------------------------------------

    /// The window this layout was built for (the size given to [`Self::new`]).
    #[must_use]
    pub fn window(&self) -> Size {
        // Exact: `width` and `height` came from an `f32` size.
        Size::new(self.width as f32, self.height as f32)
    }

    /// The regions this layout was built on (the size given to [`Self::new`] places them).
    #[must_use]
    pub fn regions(&self) -> &'static Regions {
        self.regions
    }

    /// The plot's top row (window px; [`Regions::plot_top`]), from the layout's own `f64`
    /// fields, never from the `f32` [`Self::plot`]: what a site that needs a
    /// plot edge as a number reads.
    #[must_use]
    pub fn plot_top(&self) -> f64 {
        self.regions.plot_top
    }

    /// The plot's bottom edge (its last row + 1; [`Regions::plot_bottom_inset`] above the window
    /// bottom), as [`Self::plot_top`].
    #[must_use]
    pub fn plot_bottom(&self) -> f64 {
        self.height - self.regions.plot_bottom_inset
    }

    /// The plot's left edge, as [`Self::plot_top`].
    #[must_use]
    pub fn plot_left(&self) -> f64 {
        k::PLOT_LEFT
    }

    /// The plot's right edge (its last column + 1), as [`Self::plot_top`].
    #[must_use]
    pub fn plot_right(&self) -> f64 {
        self.width - k::PLOT_RIGHT_FROM_RIGHT
    }

    /// Plot: full width, down to the bottom strip.
    #[must_use]
    pub fn plot(&self) -> Rectangle {
        let (top, left) = (self.plot_top(), self.plot_left());
        rect(
            left,
            top,
            (self.plot_right() - left, self.plot_bottom() - top),
        )
    }

    /// Frequency-label rows, full width. Its extent as a drag target is
    /// UNVERIFIED: this is the glyph rows only.
    #[must_use]
    pub fn label_strip(&self) -> Rectangle {
        let y = self.plot_bottom() - k::LABEL_STRIP_TOP_ABOVE_PLOT_BOTTOM;
        let left = self.plot_left();
        rect(left, y, (self.plot_right() - left, k::LABEL_STRIP_HEIGHT))
    }

    /// Display-range button: the gain side's, x W − 53 … W − 8 × 69 … 88 on the product (45 × 20;
    /// [`crate::regions::Sides::range_button_x_from_right`]).
    #[must_use]
    pub fn range_button(&self) -> Rectangle {
        let x = self.plot_right() - self.regions.sides.range_button_x_from_right;
        let y = self.plot_top() + k::RANGE_BUTTON_Y;
        rect(x, y, k::RANGE_BUTTON_SIZE)
    }

    /// The two output-meter tracks as drawn, left then right, 1 px border included: the regions'
    /// level side (x 6 / 15 × rows 75 … H − 27 on the product).
    #[must_use]
    pub fn meter_tracks(&self) -> [Rectangle; 2] {
        let sides = &self.regions.sides;
        let top = self.plot_top() + sides.track_top;
        let bottom = self.plot_bottom() - sides.track_bottom_above_plot_bottom;
        let size = (k::METER_TRACK_WIDTH, bottom - top);
        sides
            .track_x
            .map(|dx| rect(self.plot_left() + dx, top, size))
    }

    /// A mono instance's one output-meter track as drawn: x 10 … 18 on the product
    /// ([`crate::regions::Sides::mono_track_x`]), the stereo tracks' rows and width; the groove and
    /// readout keep their stereo places.
    #[must_use]
    pub fn meter_mono_track(&self) -> Rectangle {
        let [left, _] = self.meter_tracks();
        let x = self.plot_left() + self.regions.sides.mono_track_x;
        Rectangle {
            x: x as f32,
            ..left
        }
    }

    /// The meter peak readout's press: the function's 18 × 7
    /// ([`METER_READOUT_SIZE`](k::METER_READOUT_SIZE)) at the regions' place (x 9 … 27 ×
    /// 61 … 68 on the product), inside the drawn block ([`Self::meter_readout_block`]).
    #[must_use]
    pub fn meter_readout(&self) -> Rectangle {
        let (x, y) = self.regions.sides.readout_press;
        rect(x, y, k::METER_READOUT_SIZE)
    }

    /// The meter peak readout's drawn block (x 1 … 31 × 58 … 73 on the product, 30 × 15): its look
    /// only, it takes no press ([`Self::meter_readout`] is the press).
    #[must_use]
    pub fn meter_readout_block(&self) -> Rectangle {
        let (x, y, w, h) = self.regions.sides.readout_block;
        rect(x, y, (w, h))
    }

    /// The hover readout's first and last pointer columns: x 41 and 1145 at 1187 px,
    /// in every view (`graph::draw::readout::frequency`).
    #[must_use]
    pub fn readout_columns(&self) -> (f64, f64) {
        (
            self.plot_left() + k::READOUT_FIRST_X,
            self.plot_right() - k::READOUT_LAST_X_FROM_RIGHT,
        )
    }

    // ---- grid lines and labels -----------------------------------------------------------

    /// Vertical lines inside the plot, low to high.
    /// The decade lines carry [`k::DECADE_LINE_WEIGHT`]: 10 Hz, 100 Hz, 1 kHz and 10 kHz.
    pub fn vertical_lines(&self) -> impl Iterator<Item = VLine> + '_ {
        LINE_HZ.into_iter().filter_map(move |freq_hz| {
            let x = self.x_of_freq(freq_hz);
            let decade = DECADE_LINES.contains(&freq_hz);
            let weight = if decade { k::DECADE_LINE_WEIGHT } else { 1.0 };
            (self.plot_left()..=self.plot_right() - 1.0)
                .contains(&x)
                .then_some(VLine { freq_hz, x, weight })
        })
    }

    /// The labelled grid lines of this view, low to high: their index in the line table and
    /// drawn x (the rule in the module doc). The one source of [`Self::freq_labels`] and of the
    /// lines a scale press snaps to ([`Self::zoom_anchor_x`]).
    fn labelled_lines(&self) -> impl Iterator<Item = (usize, f64)> + '_ {
        let dense = self.px_per_decade() >= k::DENSE_LABELS_MIN_PX_PER_DECADE;
        let span = self.plot_left() + k::FREQ_LABEL_MIN_X
            ..=self.plot_right() - k::FREQ_LABEL_MAX_FROM_RIGHT;
        (0..LINE_HZ.len()).filter_map(move |i| {
            let m = LINE_MANTISSA[i];
            let labelled = if dense {
                m != 0
            } else {
                SPARSE_MANTISSAS.contains(&m)
            };
            let x = self.x_of_freq(LINE_HZ[i]);
            (labelled && span.contains(&x)).then_some((i, x))
        })
    }

    /// The frequency labels' box centre row (677.5 at 712 px), also the hover readout's.
    #[must_use]
    pub fn freq_label_row(&self) -> f64 {
        self.plot_bottom() - k::FREQ_LABEL_CENTRE_ABOVE_PLOT_BOTTOM
    }

    /// Frequency labels, low to high (rule in the module doc).
    pub fn freq_labels(&self) -> impl Iterator<Item = Label> + '_ {
        let centre_y = self.freq_label_row();
        self.labelled_lines().map(move |(i, x)| Label {
            text: LINE_TEXT[i],
            x,
            centre_y,
        })
    }

    /// Horizontal lines from +range to −range at the range's step.
    pub fn db_lines(&self) -> impl Iterator<Item = HLine> + '_ {
        let (r, step) = (self.range.db(), grid_step_db(self.range));
        // Whole by construction: 2r / step ∈ {6, 12, 8, 6}.
        let n = (2.0 * r / step) as u32;
        (0..=n).map(move |i| {
            let db = r - f64::from(i) * step;
            HLine {
                db,
                y: self.y_of_db(db),
            }
        })
    }

    /// The yellow labels' right ink column, the regions' gain side (W − 27 on the product, its
    /// edge W − 26: the range button's x + 27).
    #[must_use]
    pub fn db_label_x(&self) -> f64 {
        self.plot_right() - self.regions.sides.db_label_right_from_right
    }

    /// The range button text's right ink column: the measured relation to the button (its left
    /// column + 33, 1130 against 1097 in the measured window), so it moves with the button.
    #[must_use]
    pub fn range_text_x(&self) -> f64 {
        let in_button = k::RANGE_BUTTON_X_FROM_RIGHT - k::RANGE_TEXT_RIGHT_FROM_RIGHT;
        f64::from(self.range_button().x) + in_button
    }

    /// Yellow labels: every [`Self::db_lines`] line but +range, whose slot holds the range
    /// button.
    pub fn db_labels(&self) -> impl Iterator<Item = Label> + '_ {
        let x = self.db_label_x();
        let above = self.regions.sides.label_centre_above_line;
        self.db_lines().skip(1).map(move |h| Label {
            // Whole dB within ±30: a valid index.
            text: SIGNED_DB[(h.db as i32 + 30) as usize],
            x,
            centre_y: h.y - above,
        })
    }

    /// Gray analyzer-scale positions, 0 dB down in 10 dB steps.
    fn gray_positions(&self) -> impl Iterator<Item = HLine> + '_ {
        let steps = (analyzer_range_db(self.analyzer) / 10.0) as u32;
        (0..=steps).map(move |i| {
            let db = -10.0 * f64::from(i);
            HLine {
                db,
                y: self.y_of_analyzer_db(db),
            }
        })
    }

    /// Gray analyzer-scale labels: their right ink column the regions' level side's (x 58 on the
    /// product, the edge x 59).
    pub fn gray_labels(&self) -> impl Iterator<Item = Label> + '_ {
        let x = self.plot_left() + self.regions.sides.anlz_label_right;
        self.gray_positions()
            .zip(GRAY_TEXT)
            .map(move |(h, text)| Label {
                text,
                x,
                centre_y: h.y - k::LABEL_CENTRE_ABOVE_LINE,
            })
    }

    /// The only lines below −range: one on every 10 dB step of the analyzer's current map that lies
    /// strictly below −range, on the product and the reference alike — the rule as
    /// measured at two heights and two Ranges (712 Range 90 → −80 / −90;
    /// Range 120 → −100 / −110 / −120; 570 → −80 / −90 / −100), which replaces two
    /// fixed rows: at 920 × 384, Range 90, five lines.
    pub fn below_range_lines(&self) -> impl Iterator<Item = HLine> + '_ {
        let limit = self.db_bottom() + 0.5;
        self.gray_positions().filter(move |h| h.y > limit)
    }

    // ---- grid extents --------------------------------

    /// The first and last pixel row a vertical grid line lights: the plot's top row … its last
    /// row.
    #[must_use]
    pub fn v_line_rows(&self) -> (f64, f64) {
        (self.plot_top(), self.plot_bottom() - 1.0)
    }

    /// The first and last pixel column a horizontal grid line (and the 0 dB line) lights: the
    /// plot's first … last column (-07 "x 0 … W").
    #[must_use]
    pub fn h_line_columns(&self) -> (f64, f64) {
        (self.plot_left(), self.plot_right() - 1.0)
    }

    // ---- edge fade (INFERRED shape through VERIFIED points) --------------------

    /// Horizontal fade `fx`, shared by vertical and horizontal lines.
    #[must_use]
    pub fn fade_x(&self, x: f64) -> f64 {
        ramp(&k::FADE_LEFT, x).min(ramp(&k::FADE_RIGHT, self.width - x))
    }

    /// Vertical fade `fy`, vertical lines only.
    #[must_use]
    pub fn fade_y(&self, y: f64) -> f64 {
        ramp(&k::FADE_TOP, y).min(ramp(&k::FADE_BOTTOM, self.height - y))
    }

    /// Weight multiplier of a vertical line at (`x`, `y`): `fx · fy`.
    #[must_use]
    pub fn grid_fade(&self, x: f64, y: f64) -> f64 {
        self.fade_x(x) * self.fade_y(y)
    }

    /// Weight of a horizontal line at row `y` (1.0 at y 332 at 712); multiply by
    /// [`Self::fade_x`] along the line.
    #[must_use]
    pub fn h_line_weight(&self, y: f64) -> f64 {
        let (top, bottom) = (self.db_top(), self.db_bottom());
        let ref_top = k::REF_PLOT_TOP + k::DB_TOP_Y;
        let ref_bottom = k::REF_PLOT_BOTTOM - k::DB_BOTTOM_ABOVE_PLOT_BOTTOM;
        let ref_y = if y <= top {
            k::REF_PLOT_TOP + (y - self.plot_top())
        } else if y <= bottom {
            ref_top + (y - top) * (ref_bottom - ref_top) / (bottom - top)
        } else {
            ref_bottom + (y - bottom)
        };
        ramp(&k::H_LINE_WEIGHT, ref_y)
    }

    // ---- zoom and pan ----------------------------------------------

    /// The drawn x whose frequency a scale drag pressed at pointer column `press_x` keeps in
    /// place ([`Self::zoom_by_drag`]'s `anchor_x`): the x of the labelled line of this view
    /// ([`Self::labelled_lines`], the labels drawn) nearest the press if its pointer column lies
    /// within [`constants::ZOOM_SNAP_PX`] of it, else the x of the frequency the pointer stands
    /// for ([`Self::freq_of_pointer`]). Both maps then keep that frequency where it was.
    // VERIFIED: the fixed point
    // of a press at x 400 / 644 / 690 / 911 / 921 is the pressed pointer column's frequency (every
    // zoomed probe map crosses the full one there); at x 664 / 900 / 906 the 1 kHz / 5 kHz line.
    // Measured: in a zoomed view the distance
    // is in px of that view (`zoom-zz-p8` / `-p30`) and a line labelled only there attracts
    // (`pan2-zz-700`). INFERRED: the distance in pointer columns (h7a's line columns 664.2 / 890.8
    // are the pointer map's).
    #[must_use]
    pub fn zoom_anchor_x(&self, press_x: f64) -> f64 {
        let nearest = self
            .labelled_lines()
            .map(|(i, _)| ((self.pointer_x_of_freq(LINE_HZ[i]) - press_x).abs(), i))
            .filter(|&(d, _)| d < k::ZOOM_SNAP_PX)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match nearest {
            Some((_, i)) => self.x_of_freq(LINE_HZ[i]),
            None => self.x_of_freq(self.freq_of_pointer(press_x)),
        }
    }

    /// The view after a strip drag of `dy` px (down positive; up zooms in) pressed at
    /// `anchor_x`: ×2 px per decade per 100 px up, the frequency at `anchor_x` kept there.
    #[must_use]
    pub fn zoom_by_drag(&self, anchor_x: f64, dy: f64) -> FreqView {
        let factor = 2f64.powf(-dy / k::ZOOM_DRAG_PX_PER_DOUBLING);
        let decades = ((self.view.log_hi - self.view.log_lo) / factor)
            .clamp(FULL_DECADES / k::MAX_ZOOM, FULL_DECADES);
        let t = (anchor_x - self.axis_left()) / self.axis_px();
        (self.view).clamped(self.freq_of_x(anchor_x).log10() - t * decades, decades)
    }

    /// The view after a horizontal strip drag of `dx` px: every frequency's pointer column moves
    /// by `dx` ([`Self::pointer_px_per_decade`]), the span kept, never past 10 Hz / 30 kHz.
    // Measured (pan traces):
    // the shifts are whole pointer px to 0.001 px (the drawn scale's px are 0.999842 of
    // them). Which moves the pan counts is the drag's start rule
    // (`graph::interaction::zoom`).
    #[must_use]
    pub fn pan_by_drag(&self, dx: f64) -> FreqView {
        let decades = self.view.log_hi - self.view.log_lo;
        (self.view).clamped(
            self.view.log_lo - dx / self.pointer_px_per_decade(),
            decades,
        )
    }
}

/// Piecewise-linear through `points` (ascending in the first coordinate), flat outside.
fn ramp(points: &[(f64, f64)], t: f64) -> f64 {
    let (first, last) = (points[0], points[points.len() - 1]);
    if t <= first.0 {
        return first.1;
    }
    points.windows(2).find(|w| t <= w[1].0).map_or(last.1, |w| {
        let (a, b) = (w[0], w[1]);
        a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0)
    })
}
