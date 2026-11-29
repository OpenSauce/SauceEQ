//! The solo picture (its look
//! sheet 4k): while a band's Solo is on, the display marks the region it is heard
//! in ([`solo_region`], the function's) with an edge at each boundary in the soloed band's line
//! tone, veils the plot outside it in the plot's own ground (what is drawn there fades toward the
//! ground, the plain ground stays as it is) and dims every other band and the overall
//! curve ([`Dim`]). [`Solo::of`] picks the band and its region; [`draw`] the veil and the edges
//! (L10a, L10b of the layer order), at the end of the bands layer (`draw::bands`), so the dots (canvas 3)
//! and the scale labels stay over them.
//!
//! The picture is drawn from the bands the layers diff against: `Bands::slots` holds each slot's
//! `BandSlot::solo` and parameters, so the layers redraw on the frame Solo goes on, follow the
//! band's frequency and Q while it is held and drop the picture on the frame Solo goes off.
// UNVERIFIED (timing: on and off on the frame, no fade; unmeasured).

use iced::widget::canvas::Frame;
use iced::{Color, Point, Size};

use super::Bands;
use super::grid::line_pixel;
use crate::graph::layout::Layout;
use crate::graph::solo_region::{SoloRegion, solo_region};
use crate::theme;

/// What the display shows while a band is soloed: which band, and where it is heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Solo {
    /// 0-based index of the soloed band.
    pub index: usize,
    /// The region it is heard in.
    pub region: SoloRegion,
}

impl Solo {
    /// The solo picture of `bands`: the used band whose slot has Solo on, with its region. At
    /// most one band is soloed (the app holds one 🎧, the plugin keeps one soloed band); if
    /// several ever were, the lowest-numbered is the one shown. `None` with no band soloed, and
    /// for a band the processor does not solo (a cut at 0 dB/oct or at a fractional slope: the
    /// EQ keeps playing, [`solo_region`] gives no region): the display then draws exactly as
    /// with Solo off.
    // INFERRED (nothing is soloed, so nothing is shown; unmeasured).
    #[must_use]
    pub fn of(bands: &Bands) -> Option<Self> {
        let (index, slot) = bands
            .slots
            .iter()
            .enumerate()
            .find(|(_, s)| s.used && s.solo)?;
        let region = solo_region(&slot.params)?;
        Some(Solo { index, region })
    }
}

/// The solo picture's dimming: while a band is soloed every other band is drawn dimmed
/// ([`Dim::dims`]: the dots' and stems' dimmed forms; a band curve at [`theme::DIM`] in
/// place of its α) and its fill and the summed curve and fill at [`theme::DIM`] × their
/// α (`--op-dim`); with no solo picture everything at 1 (a
/// factor of exactly 1, so the drawing is bit for bit as without it).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Dim {
    /// The soloed band, if a solo picture shows.
    soloed: Option<usize>,
}

impl Dim {
    /// The factors for `solo` ([`Solo::of`]).
    #[must_use]
    pub fn of(solo: Option<&Solo>) -> Self {
        Dim {
            soloed: solo.map(|s| s.index),
        }
    }

    /// Whether `index` is drawn dimmed: a solo picture shows and `index` is not its band.
    #[must_use]
    pub fn dims(self, index: usize) -> bool {
        self.soloed.is_some_and(|s| s != index)
    }

    /// Factor on band `index`'s fill α.
    #[must_use]
    pub fn band(self, index: usize) -> f32 {
        if self.dims(index) { theme::DIM } else { 1.0 }
    }

    /// Factor on the summed curve's (and its fill's) α.
    #[must_use]
    pub fn overall(self) -> f32 {
        if self.soloed.is_some() {
            theme::DIM
        } else {
            1.0
        }
    }
}

/// The plot columns the picture covers, each span `[from, to)` in whole pixel columns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Columns {
    /// The veiled spans: left of the low edge's centre line, right of the high edge's.
    pub dark: [Option<(f32, f32)>; 2],
    /// The edges: at the low boundary, at the high boundary.
    pub lines: [Option<(f32, f32)>; 2],
}

impl Columns {
    /// The columns of `region` on `layout`'s plot. A boundary's column c is the one its
    /// frequency maps to through the display's drawing map ([`Layout::x_of_freq`], the curves'
    /// map, zoomed view included), snapped by the shared rule ([`line_pixel`]); its edge covers
    /// [`theme::SOLO_EDGE_PX`] columns centred on the line x c between columns c − 1 and c (the
    /// stem's rule), and the veil the rest of that side from that centre line to the
    /// plot's edge. An open side (`None`) has neither. A boundary outside the plot's columns has
    /// no edge, and its side's veil covers nothing (the boundary lies beyond the plot on its own
    /// side) or the whole plot (beyond the other side). Two edges never overlap: the high one
    /// starts where the low one ends.
    #[must_use]
    pub fn new(layout: &Layout, region: &SoloRegion) -> Self {
        let width = f64::from(layout.plot().width).max(0.0);
        let half = f64::from(theme::SOLO_EDGE_PX) / 2.0;
        let column = |hz: f64| f64::from(line_pixel(layout.x_of_freq(hz)));
        let span = |a: f64, b: f64| {
            let (a, b) = (a.clamp(0.0, width), b.clamp(0.0, width));
            (b > a).then_some((a as f32, b as f32))
        };
        let (mut dark, mut lines) = ([None; 2], [None; 2]);
        if let Some(c) = region.low_hz.map(column) {
            if c >= width {
                dark[0] = span(0.0, width);
            } else if c >= 0.0 {
                lines[0] = span(c - half, c + half);
                dark[0] = span(0.0, c);
            }
        }
        if let Some(c) = region.high_hz.map(column) {
            if c < 0.0 {
                dark[1] = span(0.0, width);
            } else if c < width {
                // Never over the low edge (a region narrower than the edges).
                let from = lines[0].map_or(c - half, |(_, end)| (c - half).max(f64::from(end)));
                lines[1] = span(from, c + half);
                dark[1] = span(c, width);
            }
        }
        Columns { dark, lines }
    }
}

/// Draws `solo`'s veil (`--c-plot` at the palette's `solo_veil`, L10a) and then its edges (the
/// soloed band's line tone, L10b) over the plot's full height ([`Columns`]): rectangles on whole
/// columns and the plot's rows, so the picture lies inside the plot by its geometry.
pub fn draw(frame: &mut Frame, layout: &Layout, solo: &Solo) {
    let top = layout.plot_top();
    let (top, height) = (top as f32, (layout.plot_bottom() - top) as f32);
    if height <= 0.0 {
        return;
    }
    let p = theme::palette();
    let veil = Color {
        a: p.solo_veil,
        ..p.display_bg_mid
    };
    let columns = Columns::new(layout, &solo.region);
    let dark = columns.dark.map(|s| (s, veil));
    let lines = columns.lines.map(|s| (s, p.band_colour(solo.index)));
    for (span, colour) in dark.into_iter().chain(lines) {
        if let Some((a, b)) = span {
            frame.fill_rectangle(Point::new(a, top), Size::new(b - a, height), colour);
        }
    }
}

// `bell_1k`'s own users need `render`; without it only test code outside this crate's public tree reads it.
#[cfg(test)]
#[path = "solo/ds_tests.rs"]
#[cfg_attr(not(feature = "render"), allow(dead_code))]
pub(crate) mod ds_tests;

#[cfg(test)]
pub(crate) mod tests {
    use sauceeq_dsp::band::{BandParams, Shape, Slope};

    use super::*;
    use crate::backend::{BandSlot, DisplayRange, EqSnapshot};

    use crate::graph::{Cleared, Display, Layers};
    use crate::model::Selection;

    fn slot(shape: Shape, slope: f32, freq_hz: f64, gain_db: f64, solo: bool) -> BandSlot {
        let params = BandParams {
            shape,
            slope: Slope::DbPerOct(slope),
            freq_hz,
            gain_db,
            q: 1.0,
            enabled: true,
        };
        BandSlot {
            used: true,
            params,
            solo,
        }
    }

    /// `solo-bell-1k`'s bands: B1 Bell 1 kHz +6 dB Q1 (Solo `solo`), B2 Bell 200 Hz −4 dB, B3
    /// High Shelf 8 kHz +3 dB.
    pub(crate) fn three(solo: bool) -> Bands {
        let mut snapshot = EqSnapshot::default();
        snapshot.bands[..3].copy_from_slice(&[
            slot(Shape::Bell, 12.0, 1000.0, 6.0, solo),
            slot(Shape::Bell, 12.0, 200.0, -4.0, false),
            slot(Shape::HighShelf, 12.0, 8000.0, 3.0, false),
        ]);
        Bands::new(&snapshot, &Selection::default())
    }

    /// Item 1: the soloed band is the used slot with Solo on; none → no picture; an unused slot
    /// with Solo on is not a band; of two, the lowest-numbered. The region is the band's
    /// [`solo_region`] (Bell 1 kHz Q1: 517.638 / 1931.852 Hz, worked by hand in
    /// `solo_region`'s tests).
    #[test]
    fn the_soloed_band_is_the_lowest_used_slot_with_solo_on() {
        assert_eq!(Solo::of(&three(false)), None, "no solo");
        let on = Solo::of(&three(true)).expect("B1 soloed");
        assert_eq!(on.index, 0);
        let (lo, hi) = (
            on.region.low_hz.unwrap_or(0.0),
            on.region.high_hz.unwrap_or(0.0),
        );
        assert!((lo / 517.638 - 1.0).abs() < 1e-4 && (hi / 1931.852 - 1.0).abs() < 1e-4);

        let mut b = three(false);
        b.slots[5].solo = true;
        assert_eq!(Solo::of(&b), None, "an unused slot is no band");
        b.slots[2].solo = true;
        b.slots[1].solo = true;
        let two = Solo::of(&b).expect("B2 and B3 soloed");
        assert_eq!(two.index, 1, "the lowest-numbered");
        assert_eq!(Some(two.region), solo_region(&b.slots[1].params));
    }

    /// Continuation ruling 1: a cut the processor does not solo (0 dB/oct, fractional slope)
    /// shows no picture — and nothing is dimmed.
    #[test]
    fn a_band_the_processor_does_not_solo_shows_nothing() {
        for slope in [0.0, 30.5] {
            let mut b = three(false);
            b.slots[0] = slot(Shape::LowCut, slope, 100.0, 0.0, true);
            let solo = Solo::of(&b);
            assert_eq!(solo, None, "{slope} dB/oct");
            let dim = Dim::of(solo.as_ref());
            assert_eq!((dim.band(1), dim.overall()), (1.0, 1.0));
        }
    }

    /// The dimming: with no solo everything at 1; with a band soloed
    /// the soloed band at 1 and not dimmed, the other bands and the overall curve dimmed — a
    /// factor below 1 on each (the dots dim with their curves). The factor's value is
    /// pinned by the solo dim factor test.
    #[test]
    fn dim_factors() {
        let none = Dim::default();
        assert_eq!(
            (none.band(0), none.band(5), none.overall()),
            (1.0, 1.0, 1.0)
        );
        let solo = Solo::of(&three(true));
        let dim = Dim::of(solo.as_ref());
        assert_eq!((dim.band(0), dim.dims(0)), (1.0, false), "the soloed band");
        assert!(dim.band(1) < 1.0, "B2 dims: {}", dim.band(1));
        assert!(dim.band(2) < 1.0, "B3 dims: {}", dim.band(2));
        assert!(dim.dims(1), "B2 is drawn dimmed");
        assert!(
            dim.overall() < 1.0,
            "the overall curve dims: {}",
            dim.overall()
        );
    }

    /// Cache keys: the bands, hover-fill and overlay layers clear on the frame Solo goes on, on
    /// a frequency change while it is held (the region follows), and on the frame it goes off.
    #[test]
    fn solo_on_change_and_off_clear_the_band_layers() {
        let layers = Layers::default();
        let display = |bands| Display {
            range: DisplayRange::Db12,
            bands,
            ..Display::default()
        };
        let band_layers = Cleared {
            hover_fill: true,
            bands: true,
            overlay: true,
            preview: true,
            ..Cleared::default()
        };
        assert_eq!(layers.sync(&display(three(false))), Cleared::default());
        assert_eq!(layers.sync(&display(three(true))), band_layers, "on");
        let mut moved = three(true);
        moved.slots[0].params.freq_hz = 2000.0;
        assert_eq!(layers.sync(&display(moved)), band_layers, "moved");
        assert_eq!(layers.sync(&display(moved)), Cleared::default(), "held");
        assert_eq!(layers.sync(&display(three(false))), band_layers, "off");
    }
}
