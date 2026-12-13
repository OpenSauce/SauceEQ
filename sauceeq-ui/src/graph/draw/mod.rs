//! Canvas drawing for the display (`graph/draw`).
//!
//! - [`display`]: the empty display — background gradient, grid lines with
//!   their weights and edge fades ([`grid`]), frequency / dB / gray labels, the range button and
//!   the empty output meter ([`scales`]). Every position comes from [`Layout`], every colour
//!   from `theme`. It is the background `canvas::Cache` layer: the curves, nodes and analyzer
//!   are drawn over it. The yellow dB labels, the range-button text and the meter readout are
//!   [`labels`], over the band layers.
//! - The spike layers: [`draw_analyzer`], [`draw_band`] (one cache per band),
//!   [`draw_composite`], [`draw_selected`] and [`draw_nodes`] — one function per
//!   `canvas::Cache` layer, in draw order. They take pure data ([`Axes`], [`Band`], analyzer
//!   levels) and a `Frame`, nothing else, so the plugin window (wgpu or tiny-skia) and the
//!   headless harness draw with the same code. **Nothing in them is layout or response
//!   parity**: the axis mapping ([`Axes`], not [`Layout`]), the peaking-filter magnitude, the
//!   band colours and the analyzer are stand-ins that only reproduce the reference's stroke
//!   widths, fill alphas and node sizes so the
//!   frame-time measurement is representative. The display ([`crate::graph::Display`]) no
//!   longer uses them; they stay for the spike app until it is removed.
//! - [`bands`] and [`overlay`]: the band layers over [`display`] — fills,
//!   band curves and the composite ([`curves`], [`fills`]), then stems and nodes ([`nodes`]).
//! - [`preview`]: the creation preview over everything; the hovered band's
//!   fill is drawn by [`fills`] among the band fills, in band order.
//! - [`analyzer`]: the pre/post spectra between [`display`] and the band
//!   layers, on the gray scale.
//! - [`allpass`]: an All Pass band's phase trace, drawn as its curve.
//! - [`readout`]: the hover readout, the frequency under the pointer in the
//!   label row, on a layer of its own over the band layers.
//!
//! While the plug-in is bypassed the members of L5 – L9 — [`fills`], [`band_curves`],
//! the preview's fill and curve, [`top_at`], [`stems`] — each take the global bypass's factor on
//! their α (per item), and the spectrum its own
//! ([`analyzer::draw`]); the summed curve keeps its shape there, and its flat form on 0 dB
//! ([`curves::draw_bypass_flat`]) is drawn over them at full strength, under the solo picture.

pub mod allpass;
pub mod analyzer;
pub mod curves;
pub mod dynamics;
pub mod fills;
pub mod grid;
pub mod lasso;
pub mod nodes;
pub mod preview;
pub mod readout;
pub mod scales;
pub mod solo;

use std::f64::consts::PI;

use iced::widget::canvas::gradient::Linear;
use iced::widget::canvas::{Frame, LineCap, LineJoin, Path, Stroke};
use iced::{Color, Point, Size};

use sauceeq_dsp::band::{BandParams, MAX_BANDS};

use super::interaction::Mode;
use super::layout::Layout;
use crate::backend::params::BandDynamics;
use crate::backend::{BandSlot, DynamicsLive, EqSnapshot};
use crate::model::state::BandPart;
use crate::model::{Hover, Selection};
use crate::theme;
use crate::theme::{
    FILL_SELECTED_FAR_ALPHA as FILL_ALPHA_FAR, FILL_SELECTED_NEAR_ALPHA as FILL_ALPHA_NEAR,
    SPIKE_ANALYZER_FILL_ALPHA as ANALYZER_FILL_ALPHA,
};

/// Draws the empty display for `layout` into `frame` (which spans the window): background,
/// horizontal then vertical grid lines, then the frequency and gray scales, range button and
/// meter. The yellow dB labels and the button's and meter's text are [`labels`], drawn over the
/// band layers.
pub fn display(frame: &mut Frame, layout: &Layout) {
    grid::background(frame, layout);
    grid::zero_line(frame, layout);
    grid::lines(frame, layout);
    scales::draw(frame, layout);
}

/// The spike's labels layer: the yellow dB labels, the range-button
/// text and the idle meter's "-INF" readout, over [`display`]. The product draws each in its own
/// layer of the plot's layer order ([`labels_with`]; `graph::plot_layers`).
pub fn labels(frame: &mut Frame, layout: &Layout) {
    scales::draw_top_text(frame, layout, &crate::meter::MeterDraw::default());
}

/// The band canvas's scale texts (L12 of the layer order): the frequency and gray
/// labels when `scales`, the yellow dB labels when `gain` — text, so iced draws them over every
/// geometry of the band canvas: the fills, curves, stems, solo picture and lasso.
pub fn labels_with(frame: &mut Frame, layout: &Layout, (scales, gain): (bool, bool)) {
    if scales {
        scales::draw_scale_labels(frame, layout);
    }
    if gain {
        scales::draw_gain_labels(frame, layout);
    }
}

/// What the band layers draw: the 24 slots, the selected set and Depth. Plain `Copy` data, so a
/// redraw can compare it with the last drawn one ([`crate::graph::DisplayState`]): a change of
/// Depth redraws every band layer, as a band change does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bands {
    /// Band slots, indexed by `BandId::index`: the bands' own values, the dots' and the gain
    /// values' (unscaled).
    pub slots: [BandSlot; MAX_BANDS],
    /// Selected bands: bit `i` is band index `i`.
    pub selected: u32,
    /// Depth, the band-gain factor (the snapshot's `output.gain_scale`, 1.0 = 100 %): every curve,
    /// fill, stem end and the preview are drawn on the bands under it ([`Self::drawn`]), as heard;
    /// the dots stay on [`Self::slots`].
    pub gain_scale: f64,
    /// Each band's dynamics settings (the snapshot's `dynamics`).
    pub dynamics: [BandDynamics; MAX_BANDS],
    /// Each band's reported move, dB (0: none reported): what its curve, fill and bead are drawn
    /// with ([`Self::moving`]); set by [`Self::with_live`], never read by a press.
    pub moves: [f64; MAX_BANDS],
    /// The shown band (the band controls' band): the one whose span, handle and Free region show.
    pub shown: Option<usize>,
    /// The band controls of the selection, for the block a range handle stays clear of
    /// (`None`: nothing selected, or a display built without the state).
    pub panel: Option<PanelPlace>,
}

/// The band controls' model as the plot reads it: only what places the block counts as a change
/// (an open menu, the Q link or the mode's accent redraws no band layer and replays no hover).
#[derive(Debug, Clone, Copy)]
pub struct PanelPlace(pub crate::panel::Model);

impl PartialEq for PanelPlace {
    fn eq(&self, other: &Self) -> bool {
        let key = |m: &crate::panel::Model| {
            let hz = (m.mean_hz, m.shown.freq_hz);
            (hz, m.range, m.view, m.band, m.dynamics.on)
        };
        key(&self.0) == key(&other.0)
    }
}

impl Default for Bands {
    /// No band, nothing selected, Depth 100 % (`OutputState`'s default).
    fn default() -> Self {
        Bands {
            slots: [BandSlot::default(); MAX_BANDS],
            selected: 0,
            gain_scale: 1.0,
            dynamics: [BandDynamics::default(); MAX_BANDS],
            moves: [0.0; MAX_BANDS],
            shown: None,
            panel: None,
        }
    }
}

impl Bands {
    /// The bands of `snapshot` with `selection`, under its Depth (`output.gain_scale`).
    #[must_use]
    pub fn new(snapshot: &EqSnapshot, selection: &Selection) -> Self {
        let selected = selection.bands().iter().fold(0, |m, b| m | 1 << b.index());
        // `EqState::shown_band`'s rule (the first clicked band that is used), on the snapshot.
        let mut clicked = selection.clicked().iter().map(|b| b.index());
        Bands {
            slots: snapshot.bands,
            selected,
            gain_scale: snapshot.output.gain_scale,
            dynamics: snapshot.dynamics,
            moves: [0.0; MAX_BANDS],
            shown: clicked.find(|&i| snapshot.bands[i].used),
            panel: None,
        }
    }

    /// These bands with the reported moves `live` (`None`: none reported). While the plug-in is
    /// `bypassed` the dynamics state is cleared, so no move is kept; a band whose drawing ignores
    /// a move (unused, bypassed, gainless, Depth 0) keeps none either, so its move redraws nothing.
    #[must_use]
    pub fn with_live(self, live: &[Option<DynamicsLive>; MAX_BANDS], bypassed: bool) -> Self {
        let raw = std::array::from_fn(|i| match live[i] {
            Some(l) if !bypassed && l.move_db.is_finite() && self.slots[i].used => l.move_db,
            _ => 0.0,
        });
        let with_raw = Bands { moves: raw, ..self };
        let moves = std::array::from_fn(|i| with_raw.live_move(i));
        Bands { moves, ..self }
    }

    /// These bands without their moves: what every press zone, the dots and the hover read, so a
    /// change of moves alone is no change of them.
    #[must_use]
    pub fn still(&self) -> Self {
        Bands {
            moves: [0.0; MAX_BANDS],
            ..*self
        }
    }

    /// The move band `index` is drawn with: its reported move while it is enabled, on a gain
    /// shape and Depth is not 0 (the move comes Depth-scaled); 0 otherwise.
    #[must_use]
    pub fn live_move(&self, index: usize) -> f64 {
        let p = &self.slots[index].params;
        let on = p.enabled && p.shape.has_gain() && self.gain_scale != 0.0;
        if on { self.moves[index] } else { 0.0 }
    }

    /// Band `index` with `params` as its curve and fill are drawn: [`Self::drawn`] with its
    /// [`Self::live_move`] added to the gain, clamped to the gain range (±30 dB). The press areas
    /// never read it: they measure from [`Self::drawn`]'s static curves.
    #[must_use]
    pub fn moving(&self, index: usize, params: &BandParams) -> BandParams {
        let drawn = self.drawn(params);
        let m = self.live_move(index);
        if m == 0.0 {
            return drawn;
        }
        BandParams {
            gain_db: drawn.gain_db + m,
            ..drawn
        }
        .clamp()
    }

    /// `params` (one of [`Self::slots`]' bands) as its curve is drawn: under [`Self::gain_scale`]
    /// as the processor gets it ([`geometry::heard`](crate::graph::geometry::heard)), so the curve
    /// shows what is heard.
    #[must_use]
    pub fn drawn(&self, params: &BandParams) -> BandParams {
        crate::graph::geometry::heard(params, self.gain_scale)
    }

    /// Used bands as `(index, params, selected)`, ascending.
    pub fn used(&self) -> impl Iterator<Item = (usize, &BandParams, bool)> + '_ {
        let selected = self.selected;
        self.slots
            .iter()
            .enumerate()
            .filter(|(_, s)| s.used)
            .map(move |(i, s)| (i, &s.params, selected & (1 << i) != 0))
    }
}

/// Index of the band whose hover fill shows for `hover` ([`fills`]): the hovered
/// band's, except with nothing selected and the pointer on its curve ([`BandPart::Curve`]),
/// where the warm fill stays instead. With a selection a dot, area or curve
/// hover shows the fill, as before. Never for [`BandPart::NearCurve`] (outside the band's area,
/// a rule of its own): main hovered no band there, and the with-selection look stays; with nothing
/// selected the warm fill stays, as for a curve.
// VERIFIED: with nothing selected the warm
// fill stays while the pointer is on an unselected band's curve (`slope-menu-open-lowshelf`: on
// B2's curve at (487, 628), warm (+18, +14, +2) at (400, 450), no B2 fill at (800, 450)) and goes
// while a dot is hovered (`bell-1k-hover`: the band's fill only). In the area off the curve the
// fill shows (`lasso-curve-only-held`: B2's fill, no warm fill, pointer 50 px under B2's curve
// during a lasso; hover or lasso pre-highlight UNVERIFIED).
#[must_use]
pub fn hover_fill_band(bands: &Bands, hover: Option<Hover>) -> Option<usize> {
    hover_fill_of(bands.selected, hover)
}

/// [`hover_fill_band`] by the selection alone (`selected`, bit `i` band index `i`): what the
/// app's fade clock observes after every update (`graph::fades::Observed::hover`).
#[must_use]
pub fn hover_fill_of(selected: u32, hover: Option<Hover>) -> Option<usize> {
    let hover = hover?;
    let shows = match hover.part {
        BandPart::NearCurve => false,
        BandPart::Curve => selected != 0,
        BandPart::Dot | BandPart::Area => true,
    };
    hover.band.filter(|_| shows).map(|b| b.index())
}

/// The fills' strengths one draw of [`fills`] reads: the fade clock's (`graph::fades::Clock`),
/// or [`FillLook::at_once`] (no fade).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FillLook {
    /// The band whose hover fill is drawn (band index) and its strength above 0 (its arrival and leave: `graph::fades`).
    pub hover: Option<(usize, f32)>,
    /// The bands whose selected fill leaves after a deselect (bit `i` band index `i`), drawn at
    /// [`Self::mark`] (the band fill fades with the mark; `nodes::Fades::leaving`).
    pub leaving: u32,
    /// The leaving selected fills' strength, 0 … 1 (`nodes::Fades::mark`).
    pub mark: f32,
    /// The summed-curve fill's strength, 0 … 1 (its fade-in after a deselect).
    pub sum: f32,
}

impl FillLook {
    /// No fade: the hover fill of `hover_fill` (the band of [`hover_fill_band`]) at full
    /// strength, no fill leaving, the summed fill full.
    #[must_use]
    pub fn at_once(hover_fill: Option<usize>) -> Self {
        Self {
            hover: hover_fill.map(|b| (b, 1.0)),
            leaving: 0,
            mark: 0.0,
            sum: 1.0,
        }
    }

    /// The hover fill's strength on band `index` (0: none).
    fn hover_on(&self, index: usize) -> f32 {
        self.hover
            .filter(|&(b, _)| b == index)
            .map_or(0.0, |(_, a)| a)
    }

    /// The leaving selected fill's strength on band `index` (0: not leaving).
    fn leaving_on(&self, index: usize) -> f32 {
        if self.leaving & (1 << index) != 0 {
            self.mark.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

/// Whether the bands layer draws the warm all-bands fill: nothing selected, no hover fill
/// (`look.hover`) shown and the fill's strength above 0 (`look.sum`). When a hover fill
/// has cleared the summed fill is drawn again at once, at the strength it has then.
// The warm fill is absent while an unselected band's fill shows with
// nothing selected: `bell-1k-hover` fill ΔRGB (+1.6, +15.9, −1.1) at x 620–639, y 230–269 is
// the band's green only; `bell-1k-plus6-deselected` there has the warm (+8.6, +6.4, +0.7).
#[must_use]
pub fn warm(bands: &Bands, look: &FillLook) -> bool {
    bands.selected == 0 && look.hover.is_none() && look.sum > 0.0
}

/// The band layers in one frame, clipped to the plot: [`fills`], [`band_curves`], the composite
/// and the solo picture ([`solo_picture`]) — the earlier order, without the 0 dB
/// line and the stems between them. The product draws each in its own cache (`graph::Layers`).
/// `hover_fill`: the band whose hover fill shows ([`hover_fill_band`]).
pub fn bands(frame: &mut Frame, layout: &Layout, bands: &Bands, hover_fill: Option<usize>) {
    let curves = curves::Curves::new(layout, bands, 1.0);
    fills(
        frame,
        layout,
        (&curves, bands),
        &FillLook::at_once(hover_fill),
        1.0,
    );
    band_curves(frame, layout, (&curves, bands), 1.0);
    frame.with_clip(layout.plot(), |f| {
        curves::draw_composite(f, layout, &curves, solo_dim(bands), 1.0);
    });
    solo_picture(frame, layout, bands);
}

/// The solo factor of `bands` ([`solo::Dim`]).
fn solo_dim(bands: &Bands) -> solo::Dim {
    solo::Dim::of(solo::Solo::of(bands).as_ref())
}

/// L5a and L5b of the layer order (not the preview's fill, L5c), clipped to the plot: the warm all-bands
/// fill when [`warm`] (L5a) at `look.sum`, then the band fills in band order 1 … 24 (L5b) — each
/// band's hover fill when `look.hover` names it, at its strength ([`fills::hovered`]), then its
/// selected fill when it is selected, or at `look.mark` while it leaves after a deselect (a
/// hovered selected band's hover layer under its own selected fill; each fill its own
/// multiplier), so a hovered band's fill lies over every lower band's fill and under every
/// higher one's; each dimmed while another band is soloed ([`solo::Dim`]). `curves`: the
/// sampled curves of `bands`; `look`: the fills' strengths ([`FillLook`]); `bypass`: the global
/// bypass's factor on every fill's α (1, or `theme::DIM` while the plug-in is bypassed, per
/// item).
pub fn fills(
    frame: &mut Frame,
    layout: &Layout,
    (curves, bands): (&curves::Curves, &Bands),
    look: &FillLook,
    bypass: f32,
) {
    let dim = solo_dim(bands);
    let warm = warm(bands, look);
    frame.with_clip(layout.plot(), |f| {
        if warm {
            let k = dim.overall() * bypass * look.sum;
            fills::warm(f, layout, curves, f64::from(k));
        }
        for band in &curves.bands {
            let k = dim.band(band.index) * bypass;
            let hover = look.hover_on(band.index);
            if hover > 0.0 {
                fills::hovered(f, layout, curves, band, f64::from(k * hover));
            }
            let selected = match band.selected {
                true => 1.0,
                false => look.leaving_on(band.index),
            };
            if selected > 0.0 {
                fills::selected(f, layout, curves, band, f64::from(k * selected));
            }
        }
    });
}

/// L6a of the layer order, clipped to the plot: every band curve in band order ([`curves::draw_bands`]),
/// each curve's α × `bypass` (the global bypass's factor, as in [`fills`]).
pub fn band_curves(
    frame: &mut Frame,
    layout: &Layout,
    (curves, bands): (&curves::Curves, &Bands),
    bypass: f32,
) {
    let dim = solo_dim(bands);
    frame.with_clip(layout.plot(), |f| {
        curves::draw_bands_faded(f, layout, curves, dim, bypass)
    });
}

/// L7 and L8 of the layer order: the 0 dB line ([`grid::zero_line_at`], on whole device pixels at UI
/// scale `scale`) over the fills and band curves, then the composite over it, clipped
/// to the plot ([`curves::draw_composite`]); each one's α × `bypass` (the global bypass's factor,
/// as in [`fills`]). While the plug-in is bypassed the composite keeps its shape at that factor;
/// its flat form at full strength is drawn over L5 – L9 by
/// [`curves::draw_bypass_flat`], not here.
pub fn top_at(
    frame: &mut Frame,
    layout: &Layout,
    (curves, bands): (&curves::Curves, &Bands),
    scale: f32,
    bypass: f32,
) {
    grid::zero_line_faded(frame, layout, scale, bypass);
    let dim = solo_dim(bands);
    frame.with_clip(layout.plot(), |f| {
        curves::draw_composite(f, layout, curves, dim, bypass);
    });
}

/// L10a and L10b of the layer order while a band is soloed: the solo picture
/// ([`solo::draw`]), clipped to the plot, over the stems; nothing otherwise.
pub fn solo_picture(frame: &mut Frame, layout: &Layout, bands: &Bands) {
    if let Some(solo) = solo::Solo::of(bands) {
        frame.with_clip(layout.plot(), |f| solo::draw(f, layout, &solo));
    }
}

/// The overlay layer, clipped to the plot: stems and nodes ([`nodes::draw_in`]). `marks`: the bands
/// a dot drag holds, bit `i` band index `i` ([`held`]), and the dots' fade values
/// ([`nodes::Fades`]); `bypassed`: the whole plug-in bypassed, every dot in its dimmed
/// form.
pub fn overlay(
    frame: &mut Frame,
    layout: &Layout,
    bands: &Bands,
    marks: (u32, nodes::Fades),
    bypassed: bool,
) {
    frame.with_clip(layout.plot(), |f| {
        nodes::draw_in(f, layout, bands, marks, bypassed);
    });
}

/// The overlay's stems alone (L9 of the layer order), clipped to the plot ([`nodes::stems_in`]): in the
/// band canvas, each stem's α × `bypass` (the global bypass's factor, as in [`fills`]).
pub fn stems(frame: &mut Frame, layout: &Layout, bands: &Bands, bypass: f32) {
    frame.with_clip(layout.plot(), |f| nodes::stems_in(f, layout, bands, bypass));
}

/// The overlay's dots alone (L11a, L11b of the layer order), clipped to the plot ([`nodes::dots_in`]),
/// in the marks canvas over every scale label. `marks`: as [`overlay`]'s;
/// `under.0`: the whole plug-in bypassed, every dot in its dimmed form, with no veil over it;
/// `under.1`: the window size list open, every
/// dot drawn as if not selected ([`nodes::dot_form`]).
pub fn dots(
    frame: &mut Frame,
    layout: &Layout,
    bands: &Bands,
    marks: (u32, nodes::Fades),
    under: (bool, bool),
) {
    frame.with_clip(layout.plot(), |f| {
        nodes::dots_in(f, layout, bands, marks, under);
    });
}

/// The held set while the display's machine is in `mode`: during a dot drag (past the drag
/// threshold, [`Mode::DragNode`] — a curve-drag creation's new band too) every band it drags, bit
/// `i` for band index `i` — the pressed dot and the others of a group drag alike (A-15);
/// otherwise none (0): below the threshold and after the release.
#[must_use]
pub fn held(mode: &Mode) -> u32 {
    match mode {
        Mode::DragNode(drag) => drag.start.iter().fold(0, |m, (b, _)| m | 1 << b.index()),
        _ => 0,
    }
}

/// Frequency span of the spike [`Axes`], log-spaced over the frame width.
const F_MIN_HZ: f32 = 10.0;
const F_MAX_HZ: f32 = 30_000.0;

/// Horizontal position of `hz` on a log axis spanning `width`.
fn x_of_hz(hz: f32, width: f32) -> f32 {
    let t = (hz / F_MIN_HZ).ln() / (F_MAX_HZ / F_MIN_HZ).ln();
    t * width
}

// ---------------------------------------------------------------------------
// Spike: layered scene.
// ---------------------------------------------------------------------------

/// Curve sampling density (2 points per logical px).
pub const SAMPLES_PER_PX: f32 = 2.0;
/// Per-band curve stroke width (≈ 1.5 px).
pub const BAND_CURVE_PX: f32 = 1.5;
/// Composite curve core width (3 px core).
pub const COMPOSITE_PX: f32 = 3.0;
/// Composite curve dark edge on each side (1 px each side).
pub const COMPOSITE_EDGE_PX: f32 = 1.0;
/// Node outer diameter (1 px outline + 12 px disc) (≈ 14 px).
pub const NODE_OUTER_PX: f32 = 14.0;
/// Node disc diameter (≈ 12 px).
pub const NODE_DISC_PX: f32 = 12.0;
/// Selected node: outer diameter of the 2 px white ring. The reference reads
/// ≈ 18 px; the spike keeps the 14 px node intact and stacks the
/// 1 px grey ring, the 2 px white ring and a 1 px dark outline outside it,
/// which lands at 20 px white / 22 px outline. M2 sets the exact geometry.
pub const NODE_SELECTED_PX: f32 = 20.0;
/// The grey ring (inner radius of the white ring minus 1 px) must stay outside
/// the 14 px node outline, or it is hidden under it.
const _: () = assert!(NODE_SELECTED_PX / 2.0 - 2.0 > NODE_OUTER_PX / 2.0);
/// Analyzer line width, px (visual-language `analyzer_post_line` 1.5 px).
pub const ANALYZER_LINE_PX: f32 = 1.5;

/// Spike display range in dB (stand-in for the 12 dB default range).
pub const DB_RANGE: f32 = 12.0;
/// Sample rate the throwaway peaking magnitude is evaluated at. Chosen above
/// 2 × `F_MAX_HZ` so the whole axis is below Nyquist.
const SPIKE_FS_HZ: f32 = 96_000.0;

/// Pixel ↔ value mapping of the spike display. Stand-in for `graph/layout`:
/// log frequency over the whole width (`F_MIN_HZ`…`F_MAX_HZ`), ±[`DB_RANGE`] dB
/// occupying 67 % of the height centred 39 % from the top (the display's proportions,
/// used here only so the stand-in looks like the reference, not as layout parity).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axes {
    /// Display width in logical px.
    pub width: f32,
    /// Display height in logical px.
    pub height: f32,
}

impl Axes {
    /// Axes for a frame of `size`.
    #[must_use]
    pub const fn new(size: Size) -> Self {
        Self {
            width: size.width,
            height: size.height,
        }
    }

    /// Logical px per dB.
    #[must_use]
    pub fn px_per_db(&self) -> f32 {
        self.height * 0.67 / (2.0 * DB_RANGE)
    }

    /// y of the 0 dB line.
    #[must_use]
    pub fn y_zero(&self) -> f32 {
        self.height * 0.39
    }

    /// x of a frequency.
    #[must_use]
    pub fn x_of_hz(&self, hz: f32) -> f32 {
        x_of_hz(hz, self.width)
    }

    /// Frequency at an x.
    #[must_use]
    pub fn hz_of_x(&self, x: f32) -> f32 {
        let t = x / self.width;
        F_MIN_HZ * (F_MAX_HZ / F_MIN_HZ).powf(t)
    }

    /// y of a gain.
    #[must_use]
    pub fn y_of_db(&self, db: f32) -> f32 {
        self.y_zero() - db * self.px_per_db()
    }

    /// Gain at a y.
    #[must_use]
    pub fn db_of_y(&self, y: f32) -> f32 {
        (self.y_zero() - y) / self.px_per_db()
    }

    /// Number of curve samples across the width at [`SAMPLES_PER_PX`].
    #[must_use]
    pub fn samples(&self) -> usize {
        (self.width.max(1.0) * SAMPLES_PER_PX) as usize + 1
    }

    /// x of sample `i`.
    #[must_use]
    pub fn x_of_sample(&self, i: usize) -> f32 {
        i as f32 / SAMPLES_PER_PX
    }

    /// Centre of a band's node.
    #[must_use]
    pub fn node_centre(&self, band: &Band) -> Point {
        Point::new(self.x_of_hz(band.freq_hz), self.y_of_db(band.gain_db))
    }
}

/// A spike band: a peaking filter. Plain data; `sauceeq_dsp::band::BandParams`
/// replaces it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    /// Centre frequency in Hz.
    pub freq_hz: f32,
    /// Peak gain in dB.
    pub gain_db: f32,
    /// Quality factor.
    pub q: f32,
}

/// Biquad coefficients of a band, for repeated magnitude evaluation. `f64`:
/// the closed-form |H|² is a difference of near-equal terms close to the band's
/// centre and loses everything in `f32` (design math
/// in `f64`).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a0: f64,
    a1: f64,
    a2: f64,
}

/// `cos ω` and `cos 2ω` of one evaluation frequency, shared by all bands.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Omega {
    c1: f64,
    c2: f64,
}

impl Omega {
    fn at_hz(hz: f32) -> Self {
        let w = 2.0 * PI * f64::from(hz) / f64::from(SPIKE_FS_HZ);
        Self {
            c1: w.cos(),
            c2: (2.0 * w).cos(),
        }
    }
}

impl Biquad {
    /// **Throwaway** RBJ peaking-EQ design at [`SPIKE_FS_HZ`]. Not the shipped
    /// filter design (`sauceeq_dsp::filter`); it exists only so
    /// the spike draws bell-shaped curves of the right size.
    fn peaking(band: &Band) -> Self {
        let a = 10f64.powf(f64::from(band.gain_db) / 40.0);
        let w0 = 2.0 * PI * f64::from(band.freq_hz) / f64::from(SPIKE_FS_HZ);
        let (sin_w0, cos_w0) = w0.sin_cos();
        let alpha = sin_w0 / (2.0 * f64::from(band.q.max(0.05)));
        Self {
            b0: 1.0 + alpha * a,
            b1: -2.0 * cos_w0,
            b2: 1.0 - alpha * a,
            a0: 1.0 + alpha / a,
            a1: -2.0 * cos_w0,
            a2: 1.0 - alpha / a,
        }
    }

    /// |H(e^{jω})|² at `omega`.
    fn magnitude_sq(&self, omega: Omega) -> f64 {
        let Omega { c1, c2 } = omega;
        let Self {
            b0,
            b1,
            b2,
            a0,
            a1,
            a2,
        } = *self;
        let num = b0 * b0 + b1 * b1 + b2 * b2 + 2.0 * (b0 * b1 + b1 * b2) * c1 + 2.0 * b0 * b2 * c2;
        let den = a0 * a0 + a1 * a1 + a2 * a2 + 2.0 * (a0 * a1 + a1 * a2) * c1 + 2.0 * a0 * a2 * c2;
        (num / den.max(f64::MIN_POSITIVE)).max(1e-12)
    }
}

/// dB of a squared magnitude.
fn db_of_mag_sq(mag_sq: f64) -> f32 {
    (10.0 * mag_sq.log10()) as f32
}

/// Gain in dB of `band` at `hz` (throwaway peaking magnitude, see [`Biquad::peaking`]).
#[must_use]
pub fn peaking_gain_db(band: &Band, hz: f32) -> f32 {
    db_of_mag_sq(Biquad::peaking(band).magnitude_sq(Omega::at_hz(hz)))
}

/// Number of distinct band colours, cycled by band number (visual-language §3).
pub const BAND_COLOURS: usize = 12;

/// **Throwaway** band colour: 12 hues 30° apart, cycled by band number. The
/// theme task supplies the real `band[0..12]` set (visual-language §3).
#[must_use]
pub fn band_colour(index: usize) -> Color {
    let hue = (index % BAND_COLOURS) as f32 * (360.0 / BAND_COLOURS as f32) + 75.0;
    hsl(hue % 360.0, 0.72, 0.60)
}

/// HSL → sRGB [`Color`] (h in degrees, s and l in 0..1).
fn hsl(h: f32, s: f32, l: f32) -> Color {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    Color::from_rgb(r + m, g + m, b + m)
}

/// Lightens a colour by mixing towards white (`amount` 0..1).
fn lighten(c: Color, amount: f32) -> Color {
    Color::from_rgb(
        c.r + (1.0 - c.r) * amount,
        c.g + (1.0 - c.g) * amount,
        c.b + (1.0 - c.b) * amount,
    )
}

/// Returns `c` with alpha `a`.
fn with_alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

/// Layer 2: the analyzer placeholder. `levels_db` holds one dB value per bin,
/// spread evenly across the log axis; redrawn every frame while running.
pub fn draw_analyzer(frame: &mut Frame, axes: &Axes, levels_db: &[f32]) {
    if levels_db.len() < 2 {
        return;
    }
    let n = levels_db.len();
    let step = axes.width / (n - 1) as f32;
    let floor = axes.height;
    let point = |i: usize| Point::new(i as f32 * step, axes.y_of_db(levels_db[i]));

    let fill = Path::new(|b| {
        b.move_to(Point::new(0.0, floor));
        for i in 0..n {
            b.line_to(point(i));
        }
        b.line_to(Point::new(axes.width, floor));
        b.close();
    });
    frame.fill(
        &fill,
        with_alpha(theme::palette().spike_analyzer_line, ANALYZER_FILL_ALPHA),
    );

    let line = Path::new(|b| {
        b.move_to(point(0));
        for i in 1..n {
            b.line_to(point(i));
        }
    });
    frame.stroke(
        &line,
        Stroke::default()
            .with_color(theme::palette().spike_analyzer_line)
            .with_width(ANALYZER_LINE_PX)
            .with_line_join(LineJoin::Round),
    );
}

/// Samples a band's response curve at [`SAMPLES_PER_PX`]; returns points and the
/// extreme y (towards the peak) for the fill gradient.
fn band_points(axes: &Axes, band: &Band) -> (Vec<Point>, f32) {
    let biquad = Biquad::peaking(band);
    let n = axes.samples();
    let mut points = Vec::with_capacity(n);
    let mut y_peak = axes.y_zero();
    let up = band.gain_db >= 0.0;
    for i in 0..n {
        let x = axes.x_of_sample(i);
        let db = db_of_mag_sq(biquad.magnitude_sq(Omega::at_hz(axes.hz_of_x(x))));
        let y = axes.y_of_db(db);
        if (up && y < y_peak) || (!up && y > y_peak) {
            y_peak = y;
        }
        points.push(Point::new(x, y));
    }
    (points, y_peak)
}

/// Open polyline through `points`.
fn polyline(points: &[Point]) -> Path {
    Path::new(|b| {
        if let Some((first, rest)) = points.split_first() {
            b.move_to(*first);
            for p in rest {
                b.line_to(*p);
            }
        }
    })
}

/// Closed area between the curve `points` and the 0 dB line.
fn area_to_zero(points: &[Point], y_zero: f32) -> Path {
    Path::new(|b| {
        if let (Some(first), Some(last)) = (points.first(), points.last()) {
            b.move_to(Point::new(first.x, y_zero));
            for p in points {
                b.line_to(*p);
            }
            b.line_to(Point::new(last.x, y_zero));
            b.close();
        }
    })
}

/// Layer 3 (one cache per band): optional fill (α [`FILL_ALPHA_NEAR`] at the peak
/// → [`FILL_ALPHA_FAR`] at 0 dB) plus the [`BAND_CURVE_PX`] curve in the band
/// colour. `fill` on an unselected band is the spike's worst case (every band
/// selected); the reference fills selected bands only.
pub fn draw_band(frame: &mut Frame, axes: &Axes, band: &Band, colour: Color, fill: bool) {
    let (points, y_peak) = band_points(axes, band);
    let y_zero = axes.y_zero();
    if fill && (y_peak - y_zero).abs() > 0.5 {
        let gradient = Linear::new(Point::new(0.0, y_peak), Point::new(0.0, y_zero))
            .add_stop(0.0, with_alpha(colour, FILL_ALPHA_NEAR))
            .add_stop(1.0, with_alpha(colour, FILL_ALPHA_FAR));
        frame.fill(&area_to_zero(&points, y_zero), gradient);
    }
    frame.stroke(
        &polyline(&points),
        Stroke::default()
            .with_color(colour)
            .with_width(BAND_CURVE_PX)
            .with_line_join(LineJoin::Round),
    );
}

/// Layer 4: the composite curve, [`COMPOSITE_PX`] accent over a
/// [`COMPOSITE_EDGE_PX`] dark edge on each side.
pub fn draw_composite(frame: &mut Frame, axes: &Axes, bands: &[Band]) {
    let biquads: Vec<Biquad> = bands.iter().map(Biquad::peaking).collect();
    let n = axes.samples();
    let mut points = Vec::with_capacity(n);
    for i in 0..n {
        let x = axes.x_of_sample(i);
        let omega = Omega::at_hz(axes.hz_of_x(x));
        let mag_sq: f64 = biquads.iter().map(|b| b.magnitude_sq(omega)).product();
        points.push(Point::new(x, axes.y_of_db(db_of_mag_sq(mag_sq))));
    }
    let path = polyline(&points);
    frame.stroke(
        &path,
        Stroke::default()
            .with_color(theme::palette().curve_edge)
            .with_width(COMPOSITE_PX + 2.0 * COMPOSITE_EDGE_PX)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round),
    );
    frame.stroke(
        &path,
        Stroke::default()
            .with_color(theme::palette().accent)
            .with_width(COMPOSITE_PX)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round),
    );
}

/// Layer 5 (part 1): the selected band's fill and curve, above the composite.
pub fn draw_selected(frame: &mut Frame, axes: &Axes, bands: &[Band], selected: Option<usize>) {
    if let Some(i) = selected
        && let Some(band) = bands.get(i)
    {
        draw_band(frame, axes, band, band_colour(i), true);
    }
}

/// Layer 5 (part 2): all nodes. Unselected: 1 px dark outline + 12 px disc +
/// lighter 1 px rim (14 px outer). Selected: the same node with a
/// 1 px grey ring (r 7–8), a 2 px white ring (r 8–10, [`NODE_SELECTED_PX`])
/// and a 1 px dark outline (r 10–11) outside it (glow
/// omitted in the spike). Hovered: lighter disc.
pub fn draw_nodes(
    frame: &mut Frame,
    axes: &Axes,
    bands: &[Band],
    selected: Option<usize>,
    hovered: Option<usize>,
) {
    for (i, band) in bands.iter().enumerate() {
        let centre = axes.node_centre(band);
        let colour = band_colour(i);
        let disc = if hovered == Some(i) {
            lighten(colour, 0.25)
        } else {
            colour
        };

        if selected == Some(i) {
            // Outside-in: 1 px dark outline (r 11), 2 px white (r 10 → 8),
            // 1 px grey (r 8 → 7); the 14 px node (r 7) is drawn on top.
            frame.fill(
                &Path::circle(centre, NODE_SELECTED_PX / 2.0 + 1.0),
                theme::palette().curve_edge,
            );
            frame.fill(
                &Path::circle(centre, NODE_SELECTED_PX / 2.0),
                theme::palette().node_selected_ring,
            );
            frame.fill(
                &Path::circle(centre, NODE_SELECTED_PX / 2.0 - 2.0),
                theme::palette().curve_edge,
            );
        }
        frame.fill(
            &Path::circle(centre, NODE_OUTER_PX / 2.0),
            theme::palette().curve_edge,
        );
        frame.fill(&Path::circle(centre, NODE_DISC_PX / 2.0), disc);
        frame.stroke(
            &Path::circle(centre, NODE_DISC_PX / 2.0 - 0.5),
            Stroke::default()
                .with_color(lighten(disc, 0.12))
                .with_width(1.0),
        );
    }
}

#[cfg(test)]
mod dynamics_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_axis_endpoints_and_monotonic() {
        let w = 1187.0;
        assert!(x_of_hz(F_MIN_HZ, w).abs() < 1e-3);
        assert!((x_of_hz(F_MAX_HZ, w) - w).abs() < 1e-3);
        let hz = [20.0, 100.0, 1_000.0, 10_000.0, 20_000.0];
        let xs: Vec<f32> = hz.iter().map(|&hz| x_of_hz(hz, w)).collect();
        assert!(xs.windows(2).all(|p| p[0] < p[1]), "{xs:?}");
    }

    #[test]
    fn axes_round_trip_and_sampling() {
        let axes = Axes::new(Size::new(1187.0, 712.0));
        for hz in [20.0, 440.0, 1_000.0, 12_345.0] {
            let back = axes.hz_of_x(axes.x_of_hz(hz));
            assert!((back / hz - 1.0).abs() < 1e-4, "{hz} -> {back}");
        }
        for db in [-12.0, -3.0, 0.0, 6.0, 12.0] {
            assert!((axes.db_of_y(axes.y_of_db(db)) - db).abs() < 1e-3);
        }
        assert_eq!(axes.samples(), 2375, "2 samples per px + 1");
        assert!((axes.x_of_sample(2374) - 1187.0).abs() < 1e-6);
        // Stand-in proportions: 0 dB at 39 % of the height (712 · 0.39).
        assert!((axes.y_zero() - 277.68).abs() < 1e-3);
    }

    #[test]
    fn peaking_gain_matches_band_at_centre_and_vanishes_far_away() {
        let band = Band {
            freq_hz: 1_000.0,
            gain_db: 6.0,
            q: 1.0,
        };
        assert!((peaking_gain_db(&band, 1_000.0) - 6.0).abs() < 0.05);
        assert!(peaking_gain_db(&band, 20.0).abs() < 0.05);
        assert!(peaking_gain_db(&band, 20_000.0).abs() < 0.1);
        let cut = Band {
            gain_db: -6.0,
            ..band
        };
        assert!((peaking_gain_db(&cut, 1_000.0) + 6.0).abs() < 0.05);
    }

    #[test]
    fn band_points_track_peak_direction() {
        let axes = Axes::new(Size::new(600.0, 360.0));
        let boost = Band {
            freq_hz: 500.0,
            gain_db: 6.0,
            q: 1.0,
        };
        let (points, y_peak) = band_points(&axes, &boost);
        assert_eq!(points.len(), axes.samples());
        assert!(y_peak < axes.y_zero());
        assert!((y_peak - axes.y_of_db(6.0)).abs() < 1.0);
        let cut = Band {
            gain_db: -6.0,
            ..boost
        };
        let (_, y_peak) = band_points(&axes, &cut);
        assert!(y_peak > axes.y_zero());
    }
}
