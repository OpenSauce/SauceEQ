//! A dynamic band's drawn gain and its pieces' places on the product layout (1187 × 712), with
//! SauceEQ's own numbers: a 1 kHz Bell +3 dB moved −6.0 dB draws at −3.0 dB; the handle's 24 px
//! rule, its hover-box pin 82 px out, its edge pin 18 px over the window's bottom; the bead
//! parked 14 px out; the Free corners' columns and a tab pinned 7 px in.

use iced::Size;
use sauceeq_dsp::band::{BandParams, Shape};

use super::Bands;
use super::curves::Curves;
use crate::backend::{BandSlot, DisplayRange, DynamicsLive};
use crate::graph::dynamics::{self as places, Edge, Notch};
use crate::graph::layout::{FreqView, Layout};
use crate::regions::Regions;

const SIZE: Size = Size::new(1187.0, 712.0);

fn layout(range: DisplayRange) -> Layout {
    Layout::new(SIZE, &Regions::PRODUCT, range, FreqView::full())
}

/// Band 1, a Bell at 1 kHz, `gain_db`, Q 1, dynamic with `range_db`, shown, at Depth `depth`,
/// moved by `move_db` (`None`: nothing reported).
fn bell(gain_db: f64, range_db: f64, depth: f64, move_db: Option<f64>) -> Bands {
    let mut b = Bands::default();
    b.slots[0] = BandSlot {
        used: true,
        params: BandParams {
            shape: Shape::Bell,
            freq_hz: 1000.0,
            gain_db,
            q: 1.0,
            ..BandParams::default()
        },
        solo: false,
    };
    b.dynamics[0].on = true;
    b.dynamics[0].range_db = range_db;
    b.gain_scale = depth;
    b.selected = 1;
    b.shown = Some(0);
    let mut live = [None; sauceeq_dsp::band::MAX_BANDS];
    live[0] = move_db.map(|move_db| DynamicsLive {
        move_db,
        level_dbfs: -20.0,
        threshold_dbfs: -30.0,
    });
    b.with_live(&live, false)
}

/// The canvas row of `db` on `l` (its pixel's centre).
fn row(l: &Layout, db: f64) -> f32 {
    (l.y_of_db(db).round() + 0.5) as f32
}

#[test]
fn a_move_of_minus_6_draws_a_plus_3_bell_at_minus_3_and_the_sum_too() {
    let l = layout(DisplayRange::Db12);
    let moved = Curves::new(&l, &bell(3.0, -6.0, 1.0, Some(-6.0)), 1.0);
    // The sample nearest 1 kHz (within half a column, < 0.4 %).
    let off = |x: f64| (l.freq_of_x(x) / 1000.0).ln().abs();
    let i = (0..moved.xs.len())
        .min_by(|&a, &b| off(moved.xs[a]).total_cmp(&off(moved.xs[b])))
        .expect("samples");
    assert!(off(moved.xs[i]) < 4e-3);
    let near = |v: f64, want: f64| (v - want).abs() < 0.05;
    assert!(near(moved.bands[0].db[i], -3.0), "{}", moved.bands[0].db[i]);
    assert!(near(moved.composite[i], -3.0), "{}", moved.composite[i]);
    let still = Curves::new(&l, &bell(3.0, -6.0, 1.0, None), 1.0);
    assert!(near(still.bands[0].db[i], 3.0) && near(still.composite[i], 3.0));
}

#[test]
fn the_drawn_gain_is_static_times_depth_plus_the_move_clamped() {
    let p = |b: &Bands| b.moving(0, &b.slots[0].params).gain_db;
    assert_eq!(p(&bell(3.0, -6.0, 1.0, Some(-6.0))), -3.0);
    assert_eq!(p(&bell(4.0, -6.0, 0.5, Some(-1.0))), 1.0, "4 × 50 % − 1");
    assert_eq!(p(&bell(28.0, 6.0, 1.0, Some(6.0))), 30.0, "clamped to +30");
    assert_eq!(p(&bell(3.0, -6.0, 0.0, Some(-6.0))), 0.0, "Depth 0: flat");
    let mut off = bell(3.0, -6.0, 1.0, Some(-6.0));
    off.slots[0].params.enabled = false;
    assert_eq!(p(&off), 3.0, "bypassed: static");
    let mut live = [None; sauceeq_dsp::band::MAX_BANDS];
    live[0] = Some(DynamicsLive {
        move_db: -6.0,
        level_dbfs: 0.0,
        threshold_dbfs: 0.0,
    });
    let bypassed = bell(3.0, -6.0, 1.0, None).with_live(&live, true);
    assert_eq!(p(&bypassed), 3.0, "global bypass: static");
    // The press zones' band stays static.
    let b = bell(3.0, -6.0, 1.0, Some(-6.0));
    assert_eq!(b.drawn(&b.slots[0].params).gain_db, 3.0);
}

#[test]
fn the_handle_keeps_24_px_from_its_node_on_the_ranges_side() {
    // 18.5 px per dB at display 12: range −1 lies 18.5 px out, so the handle sits 24 px under.
    let l = layout(DisplayRange::Db12);
    let b = bell(3.0, -1.0, 1.0, None);
    let node = super::nodes::centre(&b.slots[0].params, &l);
    let h = places::handle(&l, &b, None).expect("drawn");
    assert_eq!((h.at.x, h.at.y - node.y, h.notch), (node.x, 24.0, None));
    let zero = places::handle(&l, &bell(3.0, 0.0, 1.0, None), None).expect("drawn at range 0");
    assert_eq!(zero.at.y - node.y, 24.0, "range 0: below");
    let up = bell(-3.0, 1.0, 1.0, None);
    let node = super::nodes::centre(&up.slots[0].params, &l);
    let h = places::handle(&l, &up, None).expect("drawn");
    assert_eq!(h.at.y - node.y, -24.0, "a positive range: above");
}

#[test]
fn the_handle_sits_on_its_true_row_when_free() {
    let l = layout(DisplayRange::Db12);
    let h = places::handle(&l, &bell(3.0, -12.0, 1.0, None), None).expect("drawn");
    assert_eq!(
        (h.at.y, h.true_y, h.notch),
        (row(&l, -9.0), row(&l, -9.0), None)
    );
    // Depth 50 %: (3 − 12) × 0.5.
    let h = places::handle(&l, &bell(3.0, -12.0, 0.5, None), None).expect("drawn");
    assert_eq!(h.at.y, row(&l, -4.5));
}

#[test]
fn the_handle_on_the_hover_boxs_side_is_pinned_82_px_out() {
    // A node above 0 dB takes its box above; range +2 puts the handle 37 px above, on the box's
    // rows: pinned 82 px out, its notch toward the true place (down).
    let l = layout(DisplayRange::Db12);
    let b = bell(3.0, 2.0, 1.0, None);
    let node = super::nodes::centre(&b.slots[0].params, &l);
    let h = places::handle(&l, &b, None).expect("drawn");
    assert_eq!(h.true_y, row(&l, 5.0));
    assert_eq!((h.at.y - node.y, h.notch), (-82.0, Some(Notch::Down)));
    // Range +5 lies 92.5 px above, past the box: free.
    let h = places::handle(&l, &bell(3.0, 5.0, 1.0, None), None).expect("drawn");
    assert_eq!((h.at.y, h.notch), (row(&l, 8.0), None));
}

#[test]
fn the_handle_stays_18_px_over_the_windows_bottom() {
    let l = layout(DisplayRange::Db3);
    let h = places::handle(&l, &bell(0.0, -30.0, 1.0, None), None).expect("drawn");
    assert_eq!((h.at.y, h.notch), (712.0 - 18.0, Some(Notch::Down)));
}

#[test]
fn no_handle_without_a_place_to_drag() {
    let l = layout(DisplayRange::Db12);
    assert!(
        places::handle(&l, &bell(3.0, -6.0, 0.0, None), None).is_none(),
        "Depth 0"
    );
    let mut b = bell(3.0, -6.0, 1.0, None);
    b.slots[0].params.enabled = false;
    assert!(places::handle(&l, &b, None).is_none(), "bypassed");
    let mut b = bell(3.0, -6.0, 1.0, None);
    b.dynamics[0].on = false;
    assert!(places::handle(&l, &b, None).is_none(), "Dynamic off");
    let mut b = bell(3.0, -6.0, 1.0, None);
    b.shown = None;
    assert!(places::handle(&l, &b, None).is_none(), "not shown");
    let mut b = bell(3.0, -6.0, 1.0, None);
    b.slots[0].params.shape = Shape::LowCut;
    assert!(places::handle(&l, &b, None).is_none(), "no gain");
}

#[test]
fn the_bead_parks_at_rest_and_rides_the_move() {
    let l = layout(DisplayRange::Db12);
    let b = bell(3.0, -6.0, 1.0, None);
    let node = super::nodes::centre(&b.slots[0].params, &l);
    let rest = places::bead(&l, &b, 0).expect("a bead");
    assert_eq!(
        (rest.at.x, rest.at.y - node.y, rest.moving),
        (node.x, 14.0, false)
    );
    let up = places::bead(&l, &bell(3.0, 6.0, 1.0, None), 0).expect("a bead");
    assert_eq!(up.at.y - node.y, -14.0, "a positive range: above");
    let moving = places::bead(&l, &bell(3.0, -6.0, 1.0, Some(-6.0)), 0).expect("a bead");
    assert_eq!((moving.at.y, moving.moving), (row(&l, -3.0), true));
    let near = places::bead(&l, &bell(3.0, -6.0, 1.0, Some(-0.3)), 0).expect("a bead");
    assert_eq!(
        (near.at.y - node.y, near.moving),
        (14.0, true),
        "5.5 px: parked"
    );
    let mut off = bell(3.0, -6.0, 1.0, Some(-6.0));
    off.slots[0].params.enabled = false;
    let off = places::bead(&l, &off, 0).expect("a bead");
    assert_eq!(
        (off.at.y - node.y, off.moving),
        (14.0, false),
        "bypassed: parked"
    );
    // Dynamic off while the move releases: the bead rides on until the move is 0.
    let mut tail = bell(3.0, -6.0, 1.0, Some(-2.0));
    tail.dynamics[0].on = false;
    assert!(places::bead(&l, &tail, 0).expect("a bead").moving);
    assert!(places::handle(&l, &tail, None).is_none() && places::detector(&l, &tail).is_none());
    tail.moves[0] = 0.0;
    assert!(
        places::bead(&l, &tail, 0).is_none(),
        "released: the plain band"
    );
}

#[test]
fn the_free_region_runs_between_its_corners_and_pins_a_tab_outside_the_view() {
    let mut b = bell(3.0, -6.0, 1.0, None);
    b.dynamics[0].free = true;
    b.dynamics[0].low_hz = 300.0;
    b.dynamics[0].high_hz = 3000.0;
    let l = layout(DisplayRange::Db12);
    let col = |hz: f64| (l.x_of_freq(hz).round() + 0.5) as f32;
    let d = places::detector(&l, &b).expect("Free");
    assert_eq!(d.region, (col(300.0), col(3000.0)));
    assert_eq!(d.lines, [Some(col(300.0)), Some(col(3000.0))]);
    assert_eq!((d.tabs[0].x, d.tabs[0].low), (col(300.0), true));
    assert_eq!((d.tabs[1].x, d.tabs[1].pinned), (col(3000.0), None));
    // Zoomed in on 500 Hz until 3 kHz leaves the view (bounded: 40 steps of 50 px).
    let anchor = l.x_of_freq(500.0);
    let zoomed = (1..=40)
        .map(|n| l.with_view(l.zoom_by_drag(anchor, -50.0 * f64::from(n))))
        .find(|z| z.x_of_freq(3000.0) > z.plot_right())
        .expect("3 kHz outside the view");
    let d = places::detector(&zoomed, &b).expect("Free");
    let right = zoomed.plot_right() as f32;
    assert_eq!(
        (d.tabs[1].x, d.tabs[1].pinned),
        (right - 7.0, Some(Edge::Right))
    );
    assert_eq!(
        (d.region.1, d.lines[1]),
        (right, None),
        "the region to the edge"
    );
    b.dynamics[0].free = false;
    assert!(
        places::detector(&l, &b).is_none(),
        "Band detector: no region"
    );
}

#[test]
fn the_handles_place_stops_at_the_gain_range() {
    // +25 dB at display 30 (its box below: no room above), range +20: the far edge stops at
    // +30 dB, and so does the handle (37 px over the node: free, no notch).
    let l = layout(DisplayRange::Db30);
    let h = places::handle(&l, &bell(25.0, 20.0, 1.0, None), None).expect("drawn");
    assert_eq!((h.at.y, h.notch), (row(&l, 30.0), None));
}

#[test]
fn a_short_window_places_no_handle_out_of_order() {
    // Shorter than the plot's top + 7 + 18: the rule's two edges cross; no panic.
    for height in [10.0, 40.0, 50.0] {
        let size = Size::new(600.0, height);
        let l = Layout::new(
            size,
            &Regions::PRODUCT,
            DisplayRange::Db12,
            FreqView::full(),
        );
        let _ = places::handle(&l, &bell(3.0, -6.0, 1.0, None), None);
    }
}

#[test]
fn a_move_alone_clears_no_band_condition() {
    use crate::graph::{Display, conditions, moved_only};
    let still = Display {
        bands: bell(3.0, -6.0, 1.0, Some(-1.0)),
        ..Display::default()
    };
    let moved = Display {
        bands: bell(3.0, -6.0, 1.0, Some(-2.0)),
        ..still
    };
    let c = conditions(&still, &moved);
    assert!(
        !(c.bands || c.overlay || c.preview || c.hover_fill || c.labels),
        "{c:?}"
    );
    assert!(moved_only(&still, &moved, &c));
    // A band's own change still is one.
    let other = Display {
        bands: bell(4.0, -6.0, 1.0, Some(-2.0)),
        ..still
    };
    let c = conditions(&still, &other);
    assert!(c.bands && c.overlay && !moved_only(&still, &other, &c));
    // A move on a bypassed band is kept as none: no change at all.
    let mut off = bell(3.0, -6.0, 1.0, None);
    off.slots[0].params.enabled = false;
    let mut live = [None; sauceeq_dsp::band::MAX_BANDS];
    live[0] = Some(DynamicsLive {
        move_db: -3.0,
        level_dbfs: 0.0,
        threshold_dbfs: 0.0,
    });
    assert_eq!(off.with_live(&live, false).moves[0], 0.0);
}

/// The plot pieces' roles, opacities and dashes (the static reference 1.5).
#[test]
fn the_plot_pieces_roles_opacities_and_dashes() {
    use super::dynamics::{DET_LINE, RANGE_LINE, STATIC_PX};
    use crate::theme::{DARK, LIGHT};
    assert_eq!((STATIC_PX, RANGE_LINE.0, DET_LINE.0), (1.5, 1.5, 1.0));
    assert_eq!((RANGE_LINE.1, DET_LINE.1), ([2.0, 3.0], [3.0, 3.0]));
    assert_eq!((DARK.dyn_span_op, LIGHT.dyn_span_op), (0.16, 0.14));
    assert_eq!((DARK.dyn_det_op, LIGHT.dyn_det_op), (0.08, 0.06));
    for p in [&DARK, &LIGHT] {
        for i in [0, 3, 7, 13] {
            let (line, pop) = (p.band_colour(i), p.band_pop(i));
            let r = p.dyn_roles(line, pop);
            assert_eq!((r.span, r.det), (pop, pop), "pop tone");
            let lines = [
                r.range_line,
                r.static_line,
                r.handle,
                r.bead,
                r.det_line,
                r.tab,
            ];
            assert!(lines.iter().all(|&c| c == line), "line tone");
            let plot = [r.handle_edge, r.bead_edge, r.tab_glyph];
            assert!(
                plot.iter().all(|&c| c == p.display_bg_mid),
                "the plot's ground"
            );
            assert_eq!(r.handle_ring, p.ink);
        }
    }
}
