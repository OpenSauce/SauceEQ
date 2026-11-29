//! While the plug-in is bypassed the summed curve
//! lies flat on the 0 dB row, whatever the bands (measured: bypassed, the summed curve sits on
//! the 0 dB row, y 276 there, at x 200, 400, 664 and 1000;
//! unbypassed it follows the bell; during a solo under Bypass the
//! flat curve shows on the 0 dB rows under the solo picture). Its look stays the bypassed one:
//! only the shape changes.
//!
//! Frames through the scene harness on the product layout; one band-canvas member alone through
//! [`MEMBERS`] (test equipment, as `graph::bypass_ds_tests`). Every row and column comes from
//! `Layout`.

use sauceeq_dsp::band::{BandParams, Shape, Slope};

use crate::backend::{BandSlot, EqSnapshot};
use crate::graph::MEMBERS;
use crate::graph::draw::nodes;
use crate::graph::geometry::composite_db_at;
use crate::graph::layout::{FreqView, Layout};
use crate::scenes::render::{Rendered, render};
use crate::scenes::{REFERENCE_SIZE, Scene, SceneState};

use crate::regions::Regions;

/// The band canvas's `top` member (the 0 dB line and the summed curve), bit 4 of [`MEMBERS`].
const TOP: u8 = 1 << 4;
/// Its `stems` member (the stems and the solo picture), bit 5.
const STEMS: u8 = 1 << 5;
/// Every member.
const ALL: u8 = 0b11_1111;

/// The columns the summed curve was measured on (window x).
const BYPASS_FLAT_COLUMNS: [u32; 4] = [200, 400, 664, 1000];

/// How far from its row a 3 px stroke's anti-aliased pixels reach (rows).
const STROKE_REACH: f64 = 3.0;

/// No band-canvas pixel is compared nearer a dot's centre than this (the dots draw over the
/// members).
const DOT_CLEARANCE: f64 = 16.0;

/// A used slot, enabled, Q 1.
fn slot(shape: Shape, slope: f32, freq_hz: f64, gain_db: f64, solo: bool) -> BandSlot {
    BandSlot {
        used: true,
        params: BandParams {
            shape,
            slope: Slope::DbPerOct(slope),
            freq_hz,
            gain_db,
            q: 1.0,
            enabled: true,
        },
        solo,
    }
}

/// B1 Bell 1 kHz +6 dB (the spec's band) and B2 Low Cut 100 Hz 24 dB/oct (a slope in the sum);
/// B1 soloed when `solo`.
fn bands(solo: bool) -> [BandSlot; 2] {
    [
        slot(Shape::Bell, 12.0, 1000.0, 6.0, solo),
        slot(Shape::LowCut, 24.0, 100.0, 0.0, false),
    ]
}

/// The product scene of `bands` (B1 first), nothing selected, pointer outside, Bypass `on`.
fn scene(bands: &[BandSlot], on: bool) -> Scene {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[..bands.len()].copy_from_slice(bands);
    snapshot.output.bypass = on;
    Scene {
        id: "bypass-flat-probe",
        size: REFERENCE_SIZE,
        scale: 1.0,
        state: SceneState {
            snapshot,
            ..SceneState::default()
        },
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

fn layout_of(scene: &Scene) -> Layout {
    let range = scene.state.snapshot.display_range;
    Layout::new(scene.size, scene.regions, range, FreqView::full())
}

/// `scene` with only the band-canvas members of `members`.
fn shot(scene: &Scene, members: u8) -> Rendered {
    /// Puts [`MEMBERS`]' old value back, also on a panic.
    struct Restore(u8);
    impl Drop for Restore {
        fn drop(&mut self) {
            MEMBERS.set(self.0);
        }
    }
    let _restore = Restore(MEMBERS.replace(members));
    render(scene).expect("render")
}

fn px(img: &Rendered, (x, y): (u32, u32)) -> [u8; 3] {
    let i = ((y * img.width + x) * 4) as usize;
    [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]]
}

/// The window rows of column `x` inside the plot where `a` and `b` differ.
fn changed_rows(a: &Rendered, b: &Rendered, layout: &Layout, x: u32) -> Vec<u32> {
    let p = layout.plot();
    let (y0, y1) = (p.y.max(0.0) as u32, ((p.y + p.height) as u32).min(a.height));
    (y0..y1)
        .filter(|&y| px(a, (x, y)) != px(b, (x, y)))
        .collect()
}

/// The window row of `db` (the canvas row's pixel).
fn row_of(layout: &Layout, db: f64) -> f64 {
    layout.y_of_db(db) + 0.5
}

/// Whether `(x, y)` is clear of every used band's dot in `scene`.
fn clear_of_dots(scene: &Scene, layout: &Layout, (x, y): (u32, u32)) -> bool {
    let used = scene.state.snapshot.bands.iter().filter(|b| b.used);
    used.map(|b| nodes::centre(&b.params, layout)).all(|c| {
        (f64::from(c.x) - f64::from(x)).hypot(f64::from(c.y) - f64::from(y)) > DOT_CLEARANCE
    })
}

/// Bypassed: the `top` member draws only on the 0 dB row at the measured columns and at 1 kHz (the
/// bell's peak, 6 dB up), and its every pixel off the dots equals the `top` member of the same
/// scene with no band (whose summed curve is the 0 dB line: the flat curve in today's look, α ×
/// `theme::DIM`). Not bypassed: at 2 kHz the summed curve is drawn on the bell's row, ≥ 10 rows
/// above the 0 dB row.
#[test]
fn bypassed_summed_curve_lies_on_the_0db_row() {
    let on = scene(&bands(false), true);
    let l = layout_of(&on);
    let zero = row_of(&l, 0.0);
    let k1 = (l.x_of_freq(1000.0) + 0.5).floor() as u32;
    let (top_on, bare_on) = (shot(&on, TOP), shot(&on, 0));
    for x in BYPASS_FLAT_COLUMNS.into_iter().chain([k1]) {
        let rows = changed_rows(&top_on, &bare_on, &l, x);
        assert!(!rows.is_empty(), "x {x}: the top member draws");
        for y in rows {
            let off = (f64::from(y) + 0.5 - zero).abs();
            assert!(
                off <= STROKE_REACH,
                "x {x} y {y}: {off} rows from the 0 dB row"
            );
        }
    }
    let empty = scene(&[], true);
    let (top_empty, bare_empty) = (shot(&empty, TOP), shot(&empty, 0));
    let p = l.plot();
    let (x1, y1) = ((p.x + p.width) as u32, (p.y + p.height) as u32);
    let mut compared = 0;
    for y in (p.y.max(0.0) as u32)..y1.min(top_on.height) {
        for x in (p.x.max(0.0) as u32)..x1.min(top_on.width) {
            if !clear_of_dots(&on, &l, (x, y)) || px(&bare_on, (x, y)) != px(&bare_empty, (x, y)) {
                continue;
            }
            assert_eq!(
                px(&top_on, (x, y)),
                px(&top_empty, (x, y)),
                "({x}, {y}): bypassed, the summed curve is the empty display's 0 dB curve"
            );
            compared += 1;
        }
    }
    assert!(compared > 100_000, "{compared} pixels compared");

    let off = scene(&bands(false), false);
    let (top_off, bare_off) = (shot(&off, TOP), shot(&off, 0));
    // 2 kHz: on the bell's flank, clear of B1's dot (at its peak, over the curve).
    let k2 = (l.x_of_freq(2000.0) + 0.5).floor() as u32;
    let sum = row_of(
        &l,
        composite_db_at(&off.state.snapshot, &l, f64::from(k2) + 0.5),
    );
    assert!(
        zero - sum >= 10.0,
        "the bell's row {sum} above the 0 dB row {zero}"
    );
    let rows = changed_rows(&top_off, &bare_off, &l, k2);
    assert!(
        rows.iter()
            .any(|&y| (f64::from(y) + 0.5 - sum).abs() <= 1.0),
        "not bypassed: the summed curve on its row {sum} at 2 kHz: {rows:?}"
    );
}

/// A solo under Bypass: the flat summed curve shows on the 0 dB rows under the
/// solo picture — with every member drawn, the `top` member changes the 0 dB row at the measured
/// columns, and nothing at the soloed bell's row at 1 kHz.
#[test]
fn solo_under_bypass_draws_the_flat_curve() {
    let on = scene(&bands(true), true);
    let l = layout_of(&on);
    let zero = row_of(&l, 0.0);
    let k1 = (l.x_of_freq(1000.0) + 0.5).floor() as u32;
    let all = shot(&on, ALL);
    let without_top = shot(&on, ALL & !TOP);
    for x in BYPASS_FLAT_COLUMNS.into_iter().chain([k1]) {
        let rows = changed_rows(&all, &without_top, &l, x);
        assert!(!rows.is_empty(), "x {x}: the flat curve shows");
        for y in rows {
            let off = (f64::from(y) + 0.5 - zero).abs();
            assert!(
                off <= STROKE_REACH,
                "x {x} y {y}: {off} rows from the 0 dB row"
            );
        }
    }
    // The solo picture is drawn (over the flat curve: the `stems` member is drawn after `top`).
    let bare = shot(&on, ALL & !STEMS);
    assert!(all.rgba != bare.rgba, "the solo picture and stems draw");
}
