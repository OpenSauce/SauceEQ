//! Band fills: the selected bands' fills and, when nothing is selected, the
//! all-bands fill under the summed curve, clipped to the area between the curve and 0 dB (a
//! cut's: between its curve and the plot bottom).
//!
//! The hovered band's fill ([`hovered`]). The band-area hit test is
//! not this area (`interaction::hit::area_distance`).
//!
//! Notch, Band Pass, Tilt Shelf, Even Tilt and All Pass areas.
//! Every fill is one polygon to x W at
//! full strength — the right-edge fade (a design row) is gone.
//!
//! Every fill is flat — one colour at
//! one α over its whole area: a selected band's pop at the palette's `fill_selected`
//! (`fill_bypassed` while the band is bypassed), a hovered band's at `fill_hover`, the all-bands
//! fill `sum_fill` at `fill_sum`; each × its solo factor. Which fill shows where is
//! `graph::draw`'s (`hover_fill_band`, `warm`), not this module's.

use iced::widget::canvas::{Frame, Path};
use iced::{Color, Point};
use sauceeq_dsp::band::{BandParams, Shape};

use super::curves::{BandCurve, Curves, canvas, row};
use crate::graph::layout::Layout;
use crate::theme;

/// Areas thinner than this (px) are not filled (a flat curve has none).
pub(crate) const MIN_EXTENT_PX: f64 = 0.01;

/// Side of 0 dB an area lies on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Above,
    Below,
}

impl Side {
    /// Canvas y `h` px from the 0 dB row `y0` on this side.
    fn y(self, y0: f64, h: f64) -> f64 {
        match self {
            Side::Above => y0 - h,
            Side::Below => y0 + h,
        }
    }

    /// Distance of canvas row `y` from `y0` on this side (0 on the other).
    pub(crate) fn h(self, y0: f64, y: f64) -> f64 {
        match self {
            Side::Above => (y0 - y).max(0.0),
            Side::Below => (y - y0).max(0.0),
        }
    }
}

/// Fills the area between `line` (canvas points) and the 0 dB row `y0` on `side` with `colour`
/// at α `a`, flat; nothing when the area is thinner than [`MIN_EXTENT_PX`].
fn fill_side(
    frame: &mut Frame,
    y0: f64,
    line: &[(f64, f64)],
    side: Side,
    (colour, a): (Color, f64),
) {
    let extreme = line.iter().map(|&(_, y)| side.h(y0, y)).fold(0.0, f64::max);
    if extreme < MIN_EXTENT_PX {
        return;
    }
    let clamped: Vec<(f64, f64)> = line
        .iter()
        .map(|&(x, y)| (x, side.y(y0, side.h(y0, y))))
        .collect();
    fill_area(frame, &clamped, y0, (colour, a));
}

/// The colour of a fill, the one place every fill's is built: `colour` at α `a`, clamped to
/// [0, 1] and NaN to 0 — tiny-skia panics on any other ("Create color").
fn fill_colour(colour: Color, a: f64) -> Color {
    let a = a as f32;
    let a = if a.is_nan() { 0.0 } else { a.clamp(0.0, 1.0) };
    Color { a, ..colour }
}

/// Fills the area between `line` (canvas points, x 0 … W) and the row `base`, one polygon in
/// `colour` at α `a`.
fn fill_area(frame: &mut Frame, line: &[(f64, f64)], base: f64, (colour, a): (Color, f64)) {
    let (Some(&(first, _)), Some(&(last, _))) = (line.first(), line.last()) else {
        return;
    };
    let area = Path::new(|p| {
        p.move_to(Point::new(first as f32, base as f32));
        for &(x, y) in line {
            p.line_to(Point::new(x as f32, y as f32));
        }
        p.line_to(Point::new(last as f32, base as f32));
        p.close();
    });
    frame.fill(&area, fill_colour(colour, a));
}

/// Which fill a selected band draws ([`selected_fill`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SelectedFill {
    /// Low / High Cut and Band Pass: from its curve down to the plot bottom.
    Cut,
    /// Bell or shelf with gain > 0: between its curve and 0 dB, the gain `extreme` px above.
    Boost {
        /// The gain's distance from 0 dB, px.
        extreme: f64,
    },
    /// Bell or shelf with gain < 0: between 0 dB and its curve, the gain `extreme` px below.
    Dip {
        /// The gain's distance from 0 dB, px.
        extreme: f64,
    },
    /// Notch: between its curve and 0 dB, below it (its depth is the curve's).
    Notch,
    /// Tilt Shelf / Even Tilt: between its curve and 0 dB on both sides.
    Tilt,
    /// All Pass: between its phase trace and 0 dB on both sides.
    AllPass,
}

impl SelectedFill {
    /// The sides of 0 dB its area lies on, in draw order (a cut's area is its own, [`cut`]).
    fn sides(self) -> &'static [Side] {
        match self {
            SelectedFill::Boost { .. } => &[Side::Above],
            SelectedFill::Dip { .. } | SelectedFill::Notch => &[Side::Below],
            SelectedFill::Tilt | SelectedFill::AllPass => &[Side::Below, Side::Above],
            SelectedFill::Cut => &[],
        }
    }

    /// Its colour for band `index`: the band's pop tone, for every kind (the All Pass too;
    /// one rule).
    fn colour(self, index: usize) -> Color {
        let _ = self;
        theme::palette().band_pop(index)
    }
}

/// The fill a selected band with `params` draws, from its parameters alone (the curve only
/// bounds the area). A Low / High Cut or Band Pass always has the cut fill, down to the plot
/// bottom: when it is disabled or not designable (a slope out of range) its curve is flat at
/// 0 dB, so the fill covers the whole plot below 0 dB; a brickwall cut's curve bounds it as any
/// cut's does (how a bypassed cut is filled is UNVERIFIED; the bypass looks are their own rule).
/// A bell or shelf fills
/// between its curve and 0 dB, on its gain's side; with a flat curve (disabled, or a bell slope
/// below 12 dB/oct) that area is empty, as a flat Notch's or tilt's is. A bypassed All Pass
/// has none: its phase trace is drawn, its area is not (as measured).
#[must_use]
pub fn selected_fill(params: &BandParams, layout: &Layout) -> Option<SelectedFill> {
    match params.shape {
        Shape::LowCut | Shape::HighCut | Shape::BandPass => Some(SelectedFill::Cut),
        Shape::Bell | Shape::LowShelf | Shape::HighShelf => {
            let extreme = (layout.y_of_db(params.gain_db) - layout.y_of_db(0.0)).abs();
            if extreme < MIN_EXTENT_PX {
                None
            } else if params.gain_db > 0.0 {
                Some(SelectedFill::Boost { extreme })
            } else {
                Some(SelectedFill::Dip { extreme })
            }
        }
        Shape::Notch => Some(SelectedFill::Notch),
        Shape::TiltShelf | Shape::FlatTilt => Some(SelectedFill::Tilt),
        Shape::AllPass => params.enabled.then_some(SelectedFill::AllPass),
    }
}

/// The α a selected band with `params` fills its area at (table F): the palette's
/// `fill_selected`, or `fill_bypassed` while the band is bypassed.
#[must_use]
pub fn selected_alpha(params: &BandParams) -> f64 {
    let p = theme::palette();
    f64::from(if params.enabled {
        p.fill_selected
    } else {
        p.fill_bypassed
    })
}

/// The α of a hovered band's layer (table F): the palette's `fill_hover`, the band selected or
/// not — a selected band's layer lies under its selected fill.
#[must_use]
pub fn hover_alpha() -> f64 {
    f64::from(theme::palette().fill_hover)
}

/// The selected `band`'s fill: [`selected_fill`]'s area,
/// bounded by its curve, at [`selected_alpha`] × `k` (its solo factor × the bypass factor × its fade strength, `graph::fades`).
pub fn selected(frame: &mut Frame, layout: &Layout, curves: &Curves, band: &BandCurve, k: f64) {
    fill(
        frame,
        layout,
        curves,
        band,
        selected_alpha(&band.params) * k,
    );
}

/// The hovered `band`'s fill, drawn among the band fills in band order
/// (`graph::draw::fills`): the selected fill's area
/// at [`hover_alpha`] × `k` (its solo factor × the bypass factor × its fade strength, `graph::fades`).
pub fn hovered(frame: &mut Frame, layout: &Layout, curves: &Curves, band: &BandCurve, k: f64) {
    fill(frame, layout, curves, band, hover_alpha() * k);
}

/// `band`'s [`selected_fill`] area bounded by its drawn curve, its pop tone at α `a`.
fn fill(frame: &mut Frame, layout: &Layout, curves: &Curves, band: &BandCurve, a: f64) {
    let Some(kind) = selected_fill(&band.params, layout) else {
        return;
    };
    let colour = kind.colour(band.index);
    let line = band.line(layout, &curves.xs);
    if kind == SelectedFill::Cut {
        cut(frame, layout, &line, (colour, a));
        return;
    }
    let y0 = row(layout, 0.0);
    for &side in kind.sides() {
        fill_side(frame, y0, &line, side, (colour, a));
    }
}

/// A cut's fill: between its curve (canvas points) and the plot bottom, `colour` at α `a`, flat.
fn cut(frame: &mut Frame, layout: &Layout, line: &[(f64, f64)], (colour, a): (Color, f64)) {
    let bottom = layout.plot_bottom();
    let clamped: Vec<(f64, f64)> = line.iter().map(|&(x, y)| (x, y.min(bottom))).collect();
    fill_area(frame, &clamped, bottom, (colour, a));
}

/// The all-bands fill between the summed curve and 0 dB, each side (table F): the
/// palette's `sum_fill` at `fill_sum` × `k` (the overall curve's solo factor × the bypass factor × its fade strength), flat.
pub fn warm(frame: &mut Frame, layout: &Layout, curves: &Curves, k: f64) {
    let points = curves
        .xs
        .iter()
        .copied()
        .zip(curves.composite.iter().copied());
    let line = canvas(layout, points);
    let y0 = row(layout, 0.0);
    let p = theme::palette();
    let a = f64::from(p.fill_sum) * k;
    for side in [Side::Above, Side::Below] {
        fill_side(frame, y0, &line, side, (p.sum_fill, a));
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    /// The hover fill against the selected fill ("Function that must not change",
    /// the hover fill is the fainter of the two, by soft's tokens): in each mode's
    /// palette an unselected band's hover layer is drawn at `FILL_HOVER` and a selected band's
    /// fill at `FILL_SELECTED` (bypassed: `FILL_BYPASSED`), told apart by ≥ 0.05 (dark 0.13,
    /// light 0.16); a hovered selected band — the hover layer under its selected fill —
    /// composites to 1 − (1 − FILL_SELECTED)(1 − FILL_HOVER) (0.388 / 0.459), ≥ FILL_SELECTED +
    /// 0.05, told apart from the selected fill at rest. Expected values: the slice's C2 / table F.
    #[test]
    fn hover_fill_ratios() {
        let mut bypassed = BandParams::default_for(Shape::Bell);
        bypassed.enabled = false;
        let enabled = BandParams::default_for(Shape::Bell);
        for (mode, hover, selected, off, together) in [
            (theme::Mode::Dark, 0.15, 0.28, 0.09, 0.388),
            (theme::Mode::Light, 0.18, 0.34, 0.10, 0.459),
        ] {
            theme::in_mode(mode, || {
                let p = theme::palette();
                assert_eq!(hover_alpha(), f64::from(p.fill_hover), "{mode:?}");
                assert_eq!(selected_alpha(&enabled), f64::from(p.fill_selected));
                assert_eq!(selected_alpha(&bypassed), f64::from(p.fill_bypassed));
                assert!((hover_alpha() - hover).abs() < 1e-6, "{mode:?} hover");
                assert!((selected_alpha(&enabled) - selected).abs() < 1e-6);
                assert!((selected_alpha(&bypassed) - off).abs() < 1e-6);
                assert!(selected_alpha(&enabled) - hover_alpha() >= 0.05 - 1e-9);
                let both = 1.0 - (1.0 - selected_alpha(&enabled)) * (1.0 - hover_alpha());
                assert!((both - together).abs() < 5e-4, "{mode:?}: {both}");
                assert!(both >= selected_alpha(&enabled) + 0.05, "{mode:?}: {both}");
            });
        }
    }

    /// The hover fill's pixel check (the same re-statement): in `paramdisplay-below` (dark; B3
    /// hovered while B2 and B4 are selected) a pixel inside B3's area on bare ground is
    /// `FILL_HOVER · pop(B3)` over the ground, and one inside B2's area `FILL_SELECTED · pop(B2)`,
    /// ± 1 per channel. The pixels (`B3_AREA`, `B2_AREA`) lie between each curve and 0 dB, ≥ 4 px
    /// from every curve, off every grid line, outside the box and the other bands' areas; each is
    /// a plot column and rows from the 0 dB row (`y_of_db(0)`, 276 at the reference window), found
    /// on the scene's layout.
    #[cfg(feature = "render")]
    #[test]
    fn hover_and_selected_fills_as_drawn() {
        use crate::graph::layout::{FreqView, Layout};
        use crate::scenes::render::{Backend, render_in};
        // 625: right of the 600 Hz line, left of the 800 Hz one; 29 px under 0 dB (row 305), 30 px
        // over B3's and the summed curve, left of the box.
        const B3_AREA: (u32, i32) = (625, 29);
        // 350: between the 100 and 200 Hz lines; 14 px over 0 dB (row 262), 25 px under the summed
        // curve, far left of B4's area.
        const B2_AREA: (u32, i32) = (350, -14);
        // At the 1187 × 712 window, where the points were read (the scene renders at the
        // product's default window).
        let scene = crate::scenes::paramdisplay_below_in(crate::scenes::REFERENCE_SIZE);
        let img = render_in(&scene, Backend::TinySkia, theme::Mode::Dark).expect("render");
        let range = scene.state.snapshot.display_range;
        let layout = Layout::new(scene.size, scene.regions, range, FreqView::full());
        let zero = layout.y_of_db(0.0).round() as i32;
        let left = layout.plot().x as u32;
        let at = |(x, below): (u32, i32)| (left + x, (zero + below) as u32);
        let px = |(x, y): (u32, u32)| {
            let i = ((y * img.width + x) * 4) as usize;
            [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]]
        };
        let over = |pop: Color, a: f32| {
            let ground = theme::DARK.display_bg_mid;
            let mix = |p: f32, g: f32| ((g + (p - g) * a) * 255.0).round() as i32;
            [
                mix(pop.r, ground.r),
                mix(pop.g, ground.g),
                mix(pop.b, ground.b),
            ]
        };
        for (what, at, want) in [
            (
                "B3 hovered",
                at(B3_AREA),
                over(theme::DARK.band_pop(2), theme::FILL_HOVER),
            ),
            (
                "B2 selected",
                at(B2_AREA),
                over(theme::DARK.band_pop(1), theme::FILL_SELECTED),
            ),
        ] {
            let got = px(at);
            for c in 0..3 {
                let d = (i32::from(got[c]) - want[c]).abs();
                assert!(d <= 1, "{what} at {at:?}: {got:?}, want {want:?}");
            }
        }
    }
}
