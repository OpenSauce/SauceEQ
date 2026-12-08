//! While the plug-in is bypassed the summed curve keeps its shape among the dimmed members of
//! L5 – L9, and its flat form — on the 0 dB row whatever the bands: what is heard — is drawn over
//! them at full strength in its normal look (the 0 dB row measured at x 200, 400, 664 and 1000);
//! during a solo under Bypass the flat line shows on the 0 dB rows under the solo picture.
//!
//! Frames through the scene harness on the product layout; one band-canvas member alone through
//! [`MEMBERS`] (test equipment, as `graph::bypass_ds_tests`). Every row and column comes from
//! `Layout`.

use sauceeq_dsp::band::{BandParams, Shape, Slope};

use crate::backend::{BandSlot, EqSnapshot};
use crate::graph::MEMBERS;
use crate::graph::draw::Bands;
use crate::graph::draw::nodes;
use crate::graph::draw::solo::{Columns, Solo};
use crate::graph::geometry::composite_db_at;
use crate::graph::layout::{FreqView, Layout};
use crate::model::Selection;
use crate::scenes::render::{Rendered, render};
use crate::scenes::{REFERENCE_SIZE, Scene, SceneState};

use crate::regions::Regions;

/// The band canvas's `top` member (the 0 dB line and the summed curve), bit 4 of [`MEMBERS`].
const TOP: u8 = 1 << 4;
/// Its `stems` member (the stems, bypassed the flat line, and the solo picture), bit 5.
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

/// No flat-line pixel is compared nearer a stem's column than this (px; a stem is 1 px wide, its
/// anti-aliasing within 1 px of it).
const STEM_CLEARANCE: f64 = 3.0;

/// The flat line's opaque core: a 3 px stroke centred on the 0 dB row's pixel centre covers that
/// row and the one above and below it whole (rows from it).
const CORE_REACH: f64 = 1.0;

/// `--op-dim` (0.38, both modes): the bypassed members' factor.
const OP_DIM: f64 = 0.38;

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

/// Whether column `x` is clear of every used band's stem in `scene` (the stems are drawn in the
/// `stems` member, under the flat line).
fn clear_of_stems(scene: &Scene, layout: &Layout, x: u32) -> bool {
    let used = scene.state.snapshot.bands.iter().filter(|b| b.used);
    used.map(|b| nodes::centre(&b.params, layout))
        .all(|c| (f64::from(c.x) - (f64::from(x) + 0.5)).abs() > STEM_CLEARANCE)
}

/// Whether window row `y` is one of the flat line's opaque core rows on the 0 dB row `zero`.
fn core(y: u32, zero: f64) -> bool {
    (f64::from(y) + 0.5 - zero).abs() <= CORE_REACH
}

/// Bypassed, the summed curve's two forms:
/// (a) the flat line — the `stems` member (drawn after the stems) draws on the 0 dB row at the
/// measured columns and at 1 kHz (the bell's peak, 6 dB up), only there off the stems; at full
/// strength: with every member drawn, each pixel of its core rows off the dots and stems equals
/// the empty display's unbypassed frame (its summed curve, the 0 dB curve at k = 1), whatever
/// the dimmed members beneath;
/// (b) the shape — at 2 kHz the `top` member draws the summed curve on the bell's row (≥ 10 rows
/// above the 0 dB row), at 0.38 · (Bypass off) + 0.62 · (the frame without L5 – L9) ± 1 per
/// channel where it draws alone. Not bypassed, the summed curve is drawn on that row too.
#[test]
fn bypassed_summed_curve_lies_on_the_0db_row() {
    let on = scene(&bands(false), true);
    let l = layout_of(&on);
    let zero = row_of(&l, 0.0);
    let k1 = (l.x_of_freq(1000.0) + 0.5).floor() as u32;
    let (stems_on, bare_on) = (shot(&on, STEMS), shot(&on, 0));
    for x in BYPASS_FLAT_COLUMNS.into_iter().chain([k1]) {
        let rows = changed_rows(&stems_on, &bare_on, &l, x);
        let near = |y: &u32| (f64::from(*y) + 0.5 - zero).abs() <= STROKE_REACH;
        assert!(
            rows.iter().filter(|y| core(**y, zero)).count() == 3,
            "x {x}: the flat line draws its three core rows: {rows:?}"
        );
        if clear_of_stems(&on, &l, x) {
            assert!(rows.iter().all(near), "x {x}: off the 0 dB row: {rows:?}");
        }
    }
    let all_on = shot(&on, ALL);
    let empty = shot(&scene(&[], false), ALL);
    let p = l.plot();
    let (x1, y1) = ((p.x + p.width) as u32, (p.y + p.height) as u32);
    let mut compared = 0;
    for y in (p.y.max(0.0) as u32)..y1.min(all_on.height) {
        if !core(y, zero) {
            continue;
        }
        for x in (p.x.max(0.0) as u32)..x1.min(all_on.width) {
            if !clear_of_dots(&on, &l, (x, y)) || !clear_of_stems(&on, &l, x) {
                continue;
            }
            assert_eq!(
                px(&all_on, (x, y)),
                px(&empty, (x, y)),
                "({x}, {y}): bypassed, the flat line is the empty display's summed curve"
            );
            compared += 1;
        }
    }
    println!("the flat line's core: {compared} pixels compared");
    assert!(compared > 3 * 1000, "{compared} pixels compared");

    let off = scene(&bands(false), false);
    let (top_on, top_off, bare_off) = (shot(&on, TOP), shot(&off, TOP), shot(&off, 0));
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
    let rows = changed_rows(&top_on, &bare_on, &l, k2);
    let on_sum: Vec<u32> = rows
        .into_iter()
        .filter(|&y| (f64::from(y) + 0.5 - sum).abs() <= STROKE_REACH)
        .collect();
    assert!(
        on_sum
            .iter()
            .any(|&y| (f64::from(y) + 0.5 - sum).abs() <= 1.0),
        "bypassed: the summed curve on its row {sum} at 2 kHz: {on_sum:?}"
    );
    for y in on_sum {
        let q = (k2, y);
        assert_eq!(px(&bare_on, q), px(&bare_off, q), "{q:?}: the ground");
        let (got, full, bare) = (px(&top_on, q), px(&top_off, q), px(&bare_on, q));
        for c in 0..3 {
            let want = OP_DIM * f64::from(full[c]) + (1.0 - OP_DIM) * f64::from(bare[c]);
            assert!(
                (f64::from(got[c]) - want).abs() <= 1.0,
                "{q:?}: {got:?} bypassed, want 0.38 · {full:?} + 0.62 · {bare:?}"
            );
        }
    }
}

/// A solo under Bypass: the flat line shows on the 0 dB rows under the solo picture. On the 0 dB
/// row's pixel at the measured columns, 1 kHz, 700 Hz and 1.4 kHz (off the stems), in the frames
/// with only the `stems` member (the stems, the flat line, the solo picture) — P the soloed
/// bypassed frame, V the soloed frame with Bypass off (the solo picture alone over the same
/// ground), c the unsoloed bypassed frame (the flat line opaque: its colour), Y the frame
/// without L5 – L9:
/// - inside the soloed bell's region (no veil there, V = Y): the flat line at the solo's factor on
///   the summed curve, P = 0.38 · c + 0.62 · Y ± 1 per channel;
/// - under the veil (the solo picture's veiled columns): the line shows (P ≥ 3 levels of luma over V) and the veil
///   lies over it — P ≥ 10 levels under the value it has drawn over the veil
///   (0.38 · c + 0.62 · V).
///
/// Each kind at one column at least.
#[test]
fn solo_under_bypass_draws_the_flat_curve() {
    let on = scene(&bands(true), true);
    let l = layout_of(&on);
    let zero = row_of(&l, 0.0);
    let y = zero.floor() as u32;
    let p_frame = shot(&on, STEMS);
    let v_frame = shot(&scene(&bands(true), false), STEMS);
    let c_frame = shot(&scene(&bands(false), true), STEMS);
    let (y_frame, y_off) = (shot(&on, 0), shot(&scene(&bands(true), false), 0));
    let luma =
        |c: [u8; 3]| 0.299 * f64::from(c[0]) + 0.587 * f64::from(c[1]) + 0.114 * f64::from(c[2]);
    let mix = |c: [u8; 3], under: [u8; 3]| -> [f64; 3] {
        [0, 1, 2].map(|i| OP_DIM * f64::from(c[i]) + (1.0 - OP_DIM) * f64::from(under[i]))
    };
    let column = |hz: f64| (l.x_of_freq(hz) + 0.5).floor() as u32;
    let columns = BYPASS_FLAT_COLUMNS
        .into_iter()
        .chain([1000.0, 700.0, 1400.0].map(column));
    // The solo picture's columns (plot columns): the veiled spans and the edges.
    let soloed = Bands::new(&on.state.snapshot, &Selection::default());
    let region = Solo::of(&soloed).expect("B1 soloed").region;
    let spans = Columns::new(&l, &region);
    let within = |s: [Option<(f32, f32)>; 2], x: u32| {
        let x = x as f32 - l.plot().x;
        s.iter().flatten().any(|&(a, b)| x >= a && x < b)
    };
    let (mut inside, mut veiled) = (0, 0);
    for x in columns.filter(|&x| clear_of_stems(&on, &l, x) && !within(spans.lines, x)) {
        let q = (x, y);
        assert_eq!(px(&y_frame, q), px(&y_off, q), "{q:?}: the ground");
        let (p, v, c, g) = (
            px(&p_frame, q),
            px(&v_frame, q),
            px(&c_frame, q),
            px(&y_frame, q),
        );
        println!("{q:?}: P {p:?} V {v:?} c {c:?} Y {g:?}");
        if !within(spans.dark, x) {
            assert_eq!(v, g, "{q:?}: no veil inside the region");
            let want = mix(c, g);
            for i in 0..3 {
                assert!(
                    (f64::from(p[i]) - want[i]).abs() <= 1.0,
                    "{q:?} inside the region: {p:?}, want 0.38 · {c:?} + 0.62 · {g:?}"
                );
            }
            inside += 1;
        } else {
            let over_veil = mix(c, v);
            let over = 0.299 * over_veil[0] + 0.587 * over_veil[1] + 0.114 * over_veil[2];
            assert!(
                luma(p) >= luma(v) + 3.0,
                "{q:?}: the line under the veil shows"
            );
            assert!(
                luma(p) <= over - 10.0,
                "{q:?}: {p:?} not under the veil ({over:.1})"
            );
            veiled += 1;
        }
    }
    assert!(
        inside >= 1 && veiled >= 1,
        "{inside} inside, {veiled} veiled"
    );
    // The solo picture and stems are drawn.
    let all = shot(&on, ALL);
    let bare = shot(&on, ALL & !STEMS);
    assert!(all.rgba != bare.rgba, "the solo picture and stems draw");
}
