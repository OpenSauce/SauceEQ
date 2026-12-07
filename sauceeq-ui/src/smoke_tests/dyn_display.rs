//! A dynamic band's move on the display, through the whole app on the product layout: band 1, a
//! 1 kHz Bell +3 dB Q 1 at display 12 and Depth 100 %, moved −6.0 dB by the backend, draws its
//! curve and the summed curve at −3.0 dB while every press zone stays on the static +3 dB band;
//! the range handle keeps clear of the band controls' block (centre H − 165) and of the hover
//! box's side with Help's box off; frames run while a move releases after Dynamic goes off.

use std::time::Instant;

use sauceeq_dsp::band::{BandId, BandParams, Shape, Slope};

use super::{Px, Rig, click_at, rgb};
use crate::app::Message;
use crate::backend::{BandSlot, DisplayRange, DynamicsLive, EqSnapshot};
use crate::graph::{self, draw::dynamics as dyn_draw, dynamics as places, geometry};

/// Band 1 as the issue's: Bell 1 kHz, `gain_db`, Q 1.
fn b1(gain_db: f64) -> BandParams {
    BandParams {
        shape: Shape::Bell,
        slope: Slope::DbPerOct(12.0),
        freq_hz: 1000.0,
        gain_db,
        q: 1.0,
        enabled: true,
    }
}

/// The product rig at display 12 with `band` (or none) as band 1, dynamic with `range_db`.
fn rig(band: Option<BandParams>, range_db: f64) -> Rig {
    let mut snapshot = EqSnapshot {
        display_range: DisplayRange::Db12,
        ..EqSnapshot::default()
    };
    if let Some(params) = band {
        snapshot.bands[0] = BandSlot {
            used: true,
            params,
            solo: false,
        };
        snapshot.dynamics[0].on = true;
        snapshot.dynamics[0].range_db = range_db;
    }
    Rig::product_with(snapshot)
}

/// Reports band 1's move as `move_db` (`None`: nothing) and lets a frame tick read it.
fn report(rig: &mut Rig, move_db: Option<f64>) {
    let live = move_db.map(|move_db| DynamicsLive {
        move_db,
        level_dbfs: -18.0,
        threshold_dbfs: -30.0,
    });
    rig.mock.set_dynamics_live(id(0), live);
    rig.app.update(Message::Tick(Instant::now()));
}

fn id(i: u8) -> BandId {
    BandId::new(i).expect("a band")
}

/// From the plot's top down in column `x`, the first row whose luma changed by more than 20
/// levels between `with` and `empty` (the rows within 3 of the 0 dB row passed over: the empty
/// display's flat summed curve lies there), then the row of the largest change within 4 rows.
fn top_row(rig: &Rig, (with, empty): (&[u8], &[u8]), x: u32) -> u32 {
    let luma =
        |c: [i32; 3]| 0.299 * f64::from(c[0]) + 0.587 * f64::from(c[1]) + 0.114 * f64::from(c[2]);
    let change = |y: u32| (luma(rgb(with, (x, y))) - luma(rgb(empty, (x, y)))).abs();
    let plot = rig.layout().plot();
    let (top, bottom) = (plot.y as u32, (plot.y + plot.height) as u32);
    let zero = rig.layout().y_of_db(0.0).round() as u32;
    let first = (top..bottom)
        .filter(|y| y.abs_diff(zero) > 3)
        .find(|&y| change(y) > 20.0)
        .unwrap_or_else(|| panic!("nothing drawn in column {x}"));
    (first..first + 4)
        .max_by(|&a, &b| change(a).total_cmp(&change(b)).then(b.cmp(&a)))
        .expect("four rows")
}

/// [`top_row`] from the plot's bottom up, for a curve under 0 dB (the summed curve's fill lies
/// between it and the 0 dB row): the first row changed by more than 20 levels, then the row of
/// the largest change within the 4 rows over it.
fn bottom_row(rig: &Rig, (with, empty): (&[u8], &[u8]), x: u32) -> u32 {
    let luma =
        |c: [i32; 3]| 0.299 * f64::from(c[0]) + 0.587 * f64::from(c[1]) + 0.114 * f64::from(c[2]);
    let change = |y: u32| (luma(rgb(with, (x, y))) - luma(rgb(empty, (x, y)))).abs();
    let plot = rig.layout().plot();
    let (top, bottom) = (plot.y as u32, (plot.y + plot.height) as u32);
    let last = (top..bottom)
        .rev()
        .find(|&y| change(y) > 20.0)
        .unwrap_or_else(|| panic!("nothing drawn in column {x}"));
    (last - 3..=last)
        .max_by(|&a, &b| change(a).total_cmp(&change(b)).then(a.cmp(&b)))
        .expect("four rows")
}

/// Issue acceptance 1: move −6.0 → band 1's curve and the summed curve at −3.0 dB; nothing
/// reported → +3.0 dB. Read 12 px right of 1 kHz's column, clear of the dot and the bead, where
/// the Bell lies within 0.1 dB of its peak (pinned below), each ±1 px.
#[test]
fn row_dyn_move_minus_6_draws_the_plus_3_bell_at_minus_3() {
    let empty = rig(None, -6.0).frame();
    let mut moved = rig(Some(b1(3.0)), -6.0);
    let x = moved.layout().x_of_freq(1000.0).round() as u32 + 12;
    let f = moved.layout().freq_of_x(f64::from(x));
    let drop = 3.0 - geometry::band_db(&b1(3.0), f);
    assert!(
        (0.0..0.1).contains(&drop),
        "the Bell {drop} dB under its peak there"
    );
    // The Bell's value there at its peak gain `db` (+3.0 or −3.0).
    let row = |rig: &Rig, db: f64| {
        let at = geometry::band_db(&b1(db), f);
        assert!((at - db).abs() < 0.1);
        rig.layout().y_of_db(at).round() as u32
    };
    let still = moved.frame();
    let top = top_row(&moved, (&still, &empty), x);
    assert!(top.abs_diff(row(&moved, 3.0)) <= 1, "still: row {top}");
    report(&mut moved, Some(-6.0));
    let frame = moved.frame();
    let low = bottom_row(&moved, (&frame, &empty), x);
    assert!(low.abs_diff(row(&moved, -3.0)) <= 1, "moved: row {low}");
    report(&mut moved, None);
    assert_eq!(
        moved.frame(),
        still,
        "nothing reported: the static picture again"
    );
}

/// Through the app: while band 1 moves −6 dB a click 20 px under its node on its column
/// still shows band 1 (the static band's reach), and no creation preview shows 20 px over the
/// static summed curve (its 32 px zone), though the moving one lies 40 px or more away.
#[test]
fn row_dyn_press_zones_stay_on_the_static_curves() {
    let mut r = rig(Some(b1(3.0)), -6.0);
    report(&mut r, Some(-6.0));
    let (x, y) = r.spot(1500.0, geometry::band_db(&b1(3.0), 1500.0));
    let moving_y = r.layout().y_of_db(geometry::band_db(&b1(-3.0), 1500.0));
    assert!(moving_y - f64::from(y) >= 40.0);
    r.move_to(x, y - 20.0);
    let hover = r.app.state().hover.expect("a hover");
    assert!(hover.preview.is_none(), "inside the static sum's 32 px");
    r.move_to(x, y - 40.0);
    assert!(
        r.app.state().hover.and_then(|h| h.preview).is_some(),
        "control"
    );
    let node = r.centre(&b1(3.0));
    click_at(&mut r, node.0 as f32, node.1 as f32 + 20.0);
    let state = r.app.state();
    assert_eq!(state.used_bands(), vec![id(0)], "nothing created");
    assert_eq!(state.shown_band(), Some(id(0)), "band 1 shown");
}

/// The handle's pins on the product: over the band controls' block at centre H − 165 (notch
/// down), and on the hover box's side 82 px out with Help's box off.
#[test]
fn row_dyn_handle_pins_over_the_block_and_past_the_box() {
    let mut r = rig(Some(b1(-6.0)), -20.0);
    r.app.state_mut().select_only(id(0));
    let bands = graph::display_of(r.app.state()).bands;
    let l = r.layout();
    let block = places::block(&l, &bands).expect("the block");
    assert_eq!(block.y, 712.0 - 157.0, "the block's top row");
    let h = places::handle(&l, &bands, Some(block)).expect("drawn");
    assert_eq!(
        (h.at.y, h.notch),
        (712.0 - 165.0, Some(places::Notch::Down))
    );

    let mut r = rig(Some(b1(3.0)), 2.0);
    r.app.state_mut().select_only(id(0));
    r.app.state_mut().switches.param_box = false;
    let bands = graph::display_of(r.app.state()).bands;
    let l = r.layout();
    let node: Px = r.centre(&b1(3.0));
    let h = places::handle(&l, &bands, places::block(&l, &bands)).expect("drawn");
    assert_eq!(h.at.y + 82.0, node.1 as f32 + 0.5, "82 px over the node");
}

/// Frames run while a used, enabled band on a gain shape is dynamic or still reports a move:
/// after Dynamic goes off the move releases to 0 on screen, then the frames stop.
#[test]
fn row_dyn_frames_run_while_a_move_releases() {
    let r = rig(Some(b1(3.0)), -6.0);
    assert!(r.app.animating(), "dynamic");
    let mut snapshot = r.mock.snapshot();
    snapshot.dynamics[0].on = false;
    let mut r = Rig::product_with(snapshot);
    report(&mut r, None);
    assert!(!r.app.animating(), "static, nothing reported");
    report(&mut r, Some(-2.0));
    assert!(r.app.animating(), "Dynamic off, the move releasing");
    report(&mut r, Some(0.0));
    assert!(!r.app.animating(), "released");
}

/// Whether pixel `p` of `frame` is band 1's line tone (`--b-line`), ± 3 per channel.
fn band_1_line_at(frame: &[u8], p: Px) -> bool {
    let c = crate::theme::palette().band_colour(0);
    let want = [c.r, c.g, c.b].map(|v| (v * 255.0).round() as i32);
    rgb(frame, p)
        .iter()
        .zip(want)
        .all(|(a, b)| (a - b).abs() <= 3)
}

/// The handle draws with the nodes: over the `12 dB` range button (a node far right, its handle
/// on the button's rows) and over the output meter's track (a node at the plot's left edge).
#[test]
fn order_the_handle_lies_over_the_range_button_and_the_meter() {
    let l = rig(None, -6.0).layout();
    let button = l.range_button();
    let (bx, by) = (
        button.x + button.width / 2.0,
        button.y + button.height / 2.0,
    );
    let hz = l.freq_of_x(f64::from(bx));
    let on_button = l.db_of_y(f64::from(by));
    // Range +6: the true place 111 px over the node, past the hover box's rows (box above).
    let mut r = rig(
        Some(BandParams {
            freq_hz: hz,
            ..b1(on_button - 6.0)
        }),
        6.0,
    );
    r.app.state_mut().select_only(id(0));
    let bands = graph::display_of(r.app.state()).bands;
    let h = places::handle(&l, &bands, places::block(&l, &bands)).expect("drawn");
    assert!(
        button.contains(h.at),
        "the handle {:?} on the button {button:?}",
        h.at
    );
    assert!(
        band_1_line_at(&r.frame(), (h.at.x as u32, h.at.y as u32)),
        "over the button"
    );

    let track = l.meter_tracks()[0];
    let hz = l
        .freq_of_x(f64::from(track.x + track.width / 2.0))
        .max(10.0);
    let mut r = rig(
        Some(BandParams {
            freq_hz: hz,
            ..b1(0.0)
        }),
        -6.0,
    );
    r.app.state_mut().select_only(id(0));
    let bands = graph::display_of(r.app.state()).bands;
    let h = places::handle(&l, &bands, places::block(&l, &bands)).expect("drawn");
    // The pill (its width about the node's column) reaches over the track's middle column.
    let mid = track.x + track.width / 2.0;
    let pill = (h.at.x - dyn_draw::HANDLE.0 / 2.0)..(h.at.x + dyn_draw::HANDLE.0 / 2.0);
    assert!(
        pill.contains(&mid) && h.at.x < 34.0,
        "pill {pill:?}, track {track:?}"
    );
    let on_track = iced::Point::new(mid, h.at.y);
    assert!(
        track.contains(on_track),
        "the pill's row {} on the track",
        h.at.y
    );
    assert!(
        band_1_line_at(&r.frame(), (mid as u32, h.at.y as u32)),
        "over the track"
    );
}

/// A move alone replays no hover: with the pointer resting on the plot, a redraw after a new
/// move publishes nothing (the rig's frame asserts it).
#[test]
fn a_move_alone_replays_no_hover() {
    let mut r = rig(Some(b1(3.0)), -6.0);
    let (x, y) = r.spot(300.0, -6.0);
    r.move_to(x, y);
    let _ = r.frame();
    for m in [-1.0, -2.5, -4.0] {
        report(&mut r, Some(m));
        let _ = r.frame();
    }
}

/// A move alone moves the bead with the curve: after −1 then −6 dB, each frame draws the bead's
/// edge (the plot's ground, 3 px right of its centre) at that move's place.
#[test]
fn a_move_alone_moves_the_bead() {
    let mut r = rig(Some(b1(3.0)), -9.0);
    let ground = crate::theme::palette().display_bg_mid;
    let want = [ground.r, ground.g, ground.b].map(|v| (v * 255.0).round() as i32);
    let mut places = Vec::new();
    for m in [-1.0, -6.0] {
        report(&mut r, Some(m));
        let frame = r.frame();
        let l = r.layout();
        let live = std::array::from_fn(|i| r.app.dyn_live(id(i as u8)));
        let bands = graph::display_of(r.app.state())
            .bands
            .with_live(&live, false);
        let bead = places::bead(&l, &bands, 0).expect("a bead");
        assert!(bead.moving, "moving at {m}");
        let edge = ((bead.at.x + 3.0) as u32, bead.at.y as u32);
        let got = rgb(&frame, edge);
        let on_edge = got.iter().zip(want).all(|(a, b)| (a - b).abs() <= 3);
        assert!(
            on_edge,
            "move {m}: the bead's edge at {edge:?}, got {got:?}"
        );
        places.push(bead.at.y);
    }
    // −5 dB further down at 18.5 px/dB.
    assert!((places[1] - places[0] - 92.5).abs() < 1.0, "{places:?}");
}

/// The plot pieces' order, in pixels: the moving bead over the summed curve, the handle over
/// the span and its far edge, a tab over the Free region.
#[test]
fn order_the_beads_handle_and_tabs_lie_over_the_curves_and_the_span() {
    let mut snapshot = EqSnapshot {
        display_range: DisplayRange::Db12,
        ..EqSnapshot::default()
    };
    snapshot.bands[0] = BandSlot {
        used: true,
        params: b1(6.0),
        solo: false,
    };
    let d = &mut snapshot.dynamics[0];
    (d.on, d.range_db, d.free, d.low_hz, d.high_hz) = (true, -9.0, true, 300.0, 3000.0);
    let mut r = Rig::product_with(snapshot);
    r.app.state_mut().select_only(id(0));
    report(&mut r, Some(-6.0));
    let frame = r.frame();
    let l = r.layout();
    let bands = graph::display_of(r.app.state()).bands;
    let all = bands.with_live(&std::array::from_fn(|i| r.app.dyn_live(id(i as u8))), false);
    let bead = places::bead(&l, &all, 0).expect("a bead");
    assert!(bead.moving, "moving");
    let at = |p: iced::Point| (p.x as u32, p.y as u32);
    assert!(
        band_1_line_at(&frame, at(bead.at)),
        "the bead over the summed curve"
    );
    let h = places::handle(&l, &all, places::block(&l, &all)).expect("drawn");
    assert!(band_1_line_at(&frame, at(h.at)), "the handle over the span");
    let tab = places::detector(&l, &all).expect("Free").tabs[1];
    let top = l.plot_top() as f32 + places::DET_TOP_PX as f32;
    let fill = iced::Point::new(tab.x + 4.5, top + 10.0);
    assert!(band_1_line_at(&frame, at(fill)), "the tab over the region");
}

/// The cost of one frame while 24 dynamic bands move (`--ignored`, run in release through the
/// build gate): per frame a new move for every band, the tick that reads it, then the shell's
/// redraw and draw with its screenshot. Prints the mean and the slowest of 60 frames, and the
/// same with the moves unchanged.
#[test]
#[ignore = "a measurement, run by hand in release"]
fn dyn_frame_cost_with_24_moving_bands() {
    let mut snapshot = EqSnapshot {
        display_range: DisplayRange::Db12,
        ..EqSnapshot::default()
    };
    for i in 0..24 {
        let freq_hz = 30.0 * 1.25f64.powi(i);
        snapshot.bands[i as usize] = BandSlot {
            used: true,
            params: BandParams { freq_hz, ..b1(4.0) },
            solo: false,
        };
        snapshot.dynamics[i as usize].on = true;
        snapshot.dynamics[i as usize].range_db = -8.0;
    }
    let mut r = Rig::product_with(snapshot);
    r.app.state_mut().select_only(id(5));
    let frames = |r: &mut Rig, moving: bool| {
        let mut times = Vec::new();
        for n in 0..61u8 {
            let start = Instant::now();
            for i in 0..24u8 {
                let m = if moving {
                    -0.1 * f64::from((n + i) % 40)
                } else {
                    -2.0
                };
                let live = DynamicsLive {
                    move_db: m,
                    level_dbfs: -18.0,
                    threshold_dbfs: -30.0,
                };
                r.mock.set_dynamics_live(id(i), Some(live));
            }
            r.app.update(Message::Tick(Instant::now()));
            let _ = r.frame();
            if n > 0 {
                times.push(start.elapsed().as_secs_f64() * 1000.0);
            }
        }
        let mean = times.iter().sum::<f64>() / times.len() as f64;
        (mean, times.iter().copied().fold(0.0, f64::max))
    };
    let still = frames(&mut r, false);
    let moving = frames(&mut r, true);
    println!(
        "frame ms, 24 bands, moves unchanged: mean {:.2} max {:.2}",
        still.0, still.1
    );
    println!(
        "frame ms, 24 bands, every move new: mean {:.2} max {:.2}",
        moving.0, moving.1
    );
}

/// The range handle's and the corner tabs' gestures.
mod gestures;
