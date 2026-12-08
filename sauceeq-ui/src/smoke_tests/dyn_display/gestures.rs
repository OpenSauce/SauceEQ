//! The range handle's and the corner tabs' gestures through the whole app on the product layout
//! (display 12: 18.5 px per dB; band 1 a 1 kHz Bell, dynamic, shown — selected alone unless a
//! test says otherwise).

use iced::Event;
use iced::keyboard::{Event::ModifiersChanged, Modifiers};
use sauceeq_dsp::band::BandParams;

use super::super::{Rig, brackets, undo_depth};
use super::{b1, id};
use crate::backend::params::BandDynamics;
use crate::backend::{BandParam, BandSlot, Call, DisplayRange, EqSnapshot, ParamId};
use crate::graph::{self, dynamics as places};

/// The product rig at display 12 with band 1 = `band`, dynamic with `range_db`, shown, after
/// `more` changed the snapshot.
fn rig(band: BandParams, range_db: f64, more: impl FnOnce(&mut EqSnapshot)) -> Rig {
    let mut s = EqSnapshot {
        display_range: DisplayRange::Db12,
        ..EqSnapshot::default()
    };
    s.bands[0] = BandSlot {
        used: true,
        params: band,
        solo: false,
    };
    s.dynamics[0].on = true;
    s.dynamics[0].range_db = range_db;
    more(&mut s);
    let mut r = Rig::product_with(s);
    r.app.state_mut().select_only(id(0));
    r
}

/// Band 1's corners Free at 300 Hz / 3 kHz.
fn free(s: &mut EqSnapshot) {
    let d = &mut s.dynamics[0];
    (d.free, d.low_hz, d.high_hz) = (true, 300.0, 3000.0);
}

fn handle(r: &Rig) -> places::Handle {
    let bands = graph::display_of(r.app.state()).bands;
    let l = r.layout();
    places::handle(&l, &bands, places::block(&l, &bands)).expect("a handle")
}

fn detector(r: &Rig) -> places::Detector {
    places::detector(&r.layout(), &graph::display_of(r.app.state()).bands).expect("Free")
}

/// The pointer on the centre of the handle's pill (the places are canvas coordinates).
fn on_handle(r: &Rig) -> (f32, f32) {
    let h = handle(r);
    (h.at.x - 0.5, h.at.y - 0.5)
}

/// The pointer on the centre of the low (`low`) or the high tab.
fn on_tab(r: &Rig, low: bool) -> (f32, f32) {
    let tab = detector(r).tabs[usize::from(!low)];
    (tab.x - 0.5, r.layout().plot_top() as f32 + 14.0 - 0.5)
}

fn dynamics(r: &Rig) -> BandDynamics {
    r.app.state().snapshot.dynamics[0]
}

/// A press at `from`, moved by (`dx`, `dy`) in ten steps, then released if `release`.
fn drag(r: &mut Rig, from: (f32, f32), (dx, dy): (f32, f32), release: bool) {
    r.move_to(from.0, from.1);
    r.press();
    for i in 1..=10 {
        let t = i as f32 / 10.0;
        r.move_to(from.0 + dx * t, from.1 + dy * t);
    }
    if release {
        r.release();
    }
}

/// Six display dB of pointer travel, px.
fn six_db(r: &Rig) -> f32 {
    let l = r.layout();
    (l.y_of_db(-6.0) - l.y_of_db(0.0)) as f32
}

/// Issue acceptance 2: 111 px down (six display dB) from range −6 at Depth 100 % writes −12, in
/// one host gesture and one undo state; at Depth 50 % the same travel writes twice the change.
#[test]
fn a_handle_drag_sets_the_range_by_display_db_over_depth() {
    for (depth, want) in [(1.0, -12.0), (0.5, -18.0)] {
        let mut r = rig(b1(3.0), -6.0, |s| s.output.gain_scale = depth);
        assert_eq!(six_db(&r), 111.0, "18.5 px per dB");
        let undo = undo_depth(&r);
        let from = on_handle(&r);
        let travel = six_db(&r);
        drag(&mut r, from, (0.0, travel), true);
        let got = dynamics(&r).range_db;
        assert!((got - want).abs() < 1e-9, "Depth {depth}: {got}");
        assert_eq!(brackets(&r, BandParam::Range), (1, 1), "one gesture");
        r.mock.assert_bracketed();
        assert_eq!(undo_depth(&r), undo + 1, "one undo state");
        assert_eq!(r.app.state().used_bands(), [id(0)], "nothing created");
        assert_eq!(r.app.state().selection.bands(), [id(0)], "still shown");
    }
}

/// Issue acceptance 3: the low tab dragged from 300 Hz to 200 Hz on the pointer's map writes
/// `band_det_low` 200 Hz; the high corner stays and the region follows; one gesture on the low
/// corner alone, one undo state.
#[test]
fn a_tab_drag_moves_its_corner_alone() {
    let mut r = rig(b1(3.0), -6.0, free);
    let l = r.layout();
    let dx = (l.pointer_x_of_freq(200.0) - l.pointer_x_of_freq(300.0)) as f32;
    let undo = undo_depth(&r);
    let from = on_tab(&r, true);
    drag(&mut r, from, (dx, 0.0), true);
    let d = dynamics(&r);
    assert!((d.low_hz / 200.0 - 1.0).abs() < 1e-3, "{}", d.low_hz);
    assert_eq!(d.high_hz, 3000.0, "the high corner stays");
    let left = f64::from(detector(&r).region.0);
    assert!(
        (left - (l.x_of_freq(200.0) + 0.5)).abs() <= 0.5,
        "region at {left}"
    );
    assert_eq!(brackets(&r, BandParam::DetLow), (1, 1));
    assert_eq!(brackets(&r, BandParam::DetHigh), (0, 0));
    r.mock.assert_bracketed();
    assert_eq!(undo_depth(&r), undo + 1);
}

/// A double-click and a Ctrl+click on the handle reset the range to −6 dB and create nothing;
/// a double-click on a tab resets its corner alone (100 Hz / 10 kHz). Each one gesture, one undo
/// state.
#[test]
fn a_double_click_or_ctrl_click_resets() {
    for ctrl in [false, true] {
        let mut r = rig(b1(3.0), -12.0, |_| {});
        let undo = undo_depth(&r);
        let (x, y) = on_handle(&r);
        r.move_to(x, y);
        if ctrl {
            r.send_event(Event::Keyboard(ModifiersChanged(Modifiers::COMMAND)));
            r.press();
            r.release();
            r.send_event(Event::Keyboard(ModifiersChanged(Modifiers::empty())));
        } else {
            r.double_click();
        }
        assert_eq!(dynamics(&r).range_db, -6.0, "Ctrl {ctrl}");
        assert_eq!(r.app.state().used_bands(), [id(0)], "nothing created");
        assert_eq!(r.app.state().selection.bands(), [id(0)], "kept");
        assert_eq!(brackets(&r, BandParam::Range), (1, 1));
        assert_eq!(undo_depth(&r), undo + 1);
    }
    for (low, want) in [(true, (100.0, 3000.0)), (false, (300.0, 10_000.0))] {
        let mut r = rig(b1(3.0), -6.0, free);
        let (x, y) = on_tab(&r, low);
        r.move_to(x, y);
        r.double_click();
        let d = dynamics(&r);
        assert_eq!((d.low_hz, d.high_hz), want, "low {low}");
        assert_eq!(r.app.state().used_bands(), [id(0)], "nothing created");
    }
}

/// Bands 1 (shown, dynamic, range −1: its handle 24 px under its node, in its area) and 2
/// (5 kHz +6 dB) selected. A press on the handle released 3 px lower leaves band 1 the only
/// selection, as the same click there does without the handle, and begins no range gesture.
#[test]
fn a_click_on_the_handle_acts_as_without_it() {
    let two = |on: bool| {
        let mut r = rig(b1(3.0), -1.0, |s| {
            s.dynamics[0].on = on;
            let params = BandParams {
                freq_hz: 5000.0,
                gain_db: 6.0,
                ..b1(0.0)
            };
            s.bands[1] = BandSlot {
                used: true,
                params,
                solo: false,
            };
        });
        r.app.state_mut().toggle_select(id(1));
        r
    };
    let r = two(true);
    let (x, y) = on_handle(&r);
    assert_eq!(y as u32, r.centre(&b1(3.0)).1 + 24, "24 px under the node");
    for on in [true, false] {
        let mut r = two(on);
        assert_eq!(r.app.state().selection.bands().len(), 2);
        r.move_to(x, y);
        r.press();
        r.move_to(x, y + 3.0);
        r.release();
        assert_eq!(r.app.state().selection.bands(), [id(0)], "dynamic {on}");
        let range = |c: &Call| matches!(c, Call::Begin(ParamId::Band(_, BandParam::Range)));
        assert!(!r.mock.calls().iter().any(range), "no range gesture");
    }
}

/// A node whose reach holds the pointer takes the press over the handle: band 2's dot 4 px under
/// the handle's centre is dragged, band 1's range stays.
#[test]
fn a_node_within_reach_wins_over_the_handle() {
    let base = rig(b1(3.0), -1.0, |_| {});
    let (x, y) = on_handle(&base);
    let l = base.layout();
    let g2 = l.db_of_y(f64::from(y) + 4.0);
    let mut r = rig(b1(3.0), -1.0, |s| {
        s.bands[1] = BandSlot {
            used: true,
            params: b1(g2),
            solo: false,
        };
    });
    assert_eq!(on_handle(&r), (x, y), "the handle stays");
    drag(&mut r, (x, y), (0.0, 30.0), true);
    assert_eq!(dynamics(&r).range_db, -1.0, "the range stays");
    let gain = r.app.state().snapshot.bands[1].params.gain_db;
    assert!(gain < g2 - 1.0, "band 2 dragged: {g2} → {gain}");
    assert_eq!(brackets(&r, BandParam::Range), (0, 0));
}

/// No auto-expand: band 1 +10 dB, its handle dragged from range −6 up past 13.2 dB of static +
/// range (where a dot drag expands display 12) to the plot's top: the display stays at 12 dB while
/// held and after the release, and the handle pins at the plot's top + 7.
#[test]
fn a_handle_drag_past_the_plot_expands_nothing() {
    let mut r = rig(b1(10.0), -6.0, |_| {});
    let from = on_handle(&r);
    let to = r.layout().plot_top() as f32 + 5.0;
    drag(&mut r, from, (0.0, to - from.1), false);
    let reach = 10.0 + dynamics(&r).range_db;
    assert!(reach > 13.2, "{reach}");
    let ranges = |r: &Rig| {
        let s = r.app.state();
        (s.drawn_range(), s.snapshot.display_range)
    };
    assert_eq!(ranges(&r), (DisplayRange::Db12, DisplayRange::Db12), "held");
    let h = handle(&r);
    assert_eq!(
        h.at.y,
        r.layout().plot_top() as f32 + 7.0,
        "pinned at the top"
    );
    assert_eq!(h.notch, Some(places::Notch::Up));
    r.release();
    assert_eq!(
        ranges(&r),
        (DisplayRange::Db12, DisplayRange::Db12),
        "released"
    );
    assert_eq!(brackets(&r, BandParam::Range), (1, 1));
}

/// The plot's cursor after a redraw where the pointer is (the shell asks the interface after
/// every update).
fn cursor(r: &mut Rig) -> iced::mouse::Interaction {
    use iced::advanced::clipboard;
    use iced_test::runtime::UserInterface;
    use iced_test::runtime::user_interface::State;
    let cache = std::mem::take(&mut r.cache);
    let size = crate::scenes::REFERENCE_SIZE;
    let mut ui = UserInterface::build(r.app.view(), size, cache, &mut r.renderer);
    let mut messages = Vec::new();
    let redraw = [Event::Window(iced::window::Event::RedrawRequested(r.now()))];
    let (state, _) = ui.update(
        &redraw,
        r.cursor,
        &mut r.renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    r.cache = ui.into_cache();
    assert!(messages.is_empty(), "a redraw publishes nothing");
    match state {
        State::Updated {
            mouse_interaction, ..
        } => mouse_interaction,
        State::Outdated => panic!("outdated"),
    }
}

/// The cursor: vertical resize on the handle and while it is dragged (the pointer off its grab
/// too), horizontal resize on a tab, neither on the background beside them.
#[test]
fn the_cursor_on_the_handle_and_the_tabs() {
    use iced::mouse::Interaction as I;
    let mut r = rig(b1(3.0), -6.0, free);
    let (x, y) = on_handle(&r);
    r.move_to(x, y);
    assert_eq!(cursor(&mut r), I::ResizingVertically, "pointed at");
    r.move_to(x + 40.0, y);
    let off = cursor(&mut r);
    assert!(
        !matches!(off, I::ResizingVertically | I::ResizingHorizontally),
        "{off:?}"
    );
    let (tx, ty) = on_tab(&r, true);
    r.move_to(tx, ty);
    assert_eq!(cursor(&mut r), I::ResizingHorizontally, "a tab");
    drag(&mut r, (x, y), (40.0, 20.0), false);
    assert_eq!(
        cursor(&mut r),
        I::ResizingVertically,
        "dragged, off the grab"
    );
    r.release();
}

/// Band 1's `--dyn-handle-ring` (the ink) as RGB.
fn ring_tone() -> [i32; 3] {
    let p = crate::theme::palette();
    let c = p.dyn_roles(p.band_colour(0), p.band_pop(0)).handle_ring;
    [c.r, c.g, c.b].map(|v| (v * 255.0).round() as i32)
}

fn near(a: [i32; 3], b: [i32; 3], tol: i32) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= tol)
}

/// The handle's looks: at rest the pill in the band's tone and no ring; pointed at, a ring
/// 2.5 px out (its left side in the ink); dragged, the pill filled with the ink.
#[test]
fn the_handle_rings_when_pointed_at_and_fills_when_dragged() {
    use super::super::rgb;
    let mut r = rig(b1(3.0), -6.0, |_| {});
    let h = handle(&r);
    let (x, y) = on_handle(&r);
    // The ring's left side: the pill's left edge (centre − 9) less 2.5, one column in.
    let ring = ((h.at.x - 9.0 - 2.5 - 0.5) as u32, h.at.y as u32);
    let pill = ((h.at.x - 5.0) as u32, h.at.y as u32);
    r.move_to(x + 60.0, y);
    let rest = r.frame();
    assert!(!near(rgb(&rest, ring), ring_tone(), 40), "no ring at rest");
    assert!(
        super::band_1_line_at(&rest, pill),
        "the pill in the band's tone"
    );
    r.move_to(x, y);
    let pointed = r.frame();
    assert!(
        near(rgb(&pointed, ring), ring_tone(), 60),
        "{:?}",
        rgb(&pointed, ring)
    );
    assert!(super::band_1_line_at(&pointed, pill), "the pill unfilled");
    drag(&mut r, (x, y), (0.0, 30.0), false);
    let h = handle(&r);
    let dragged = r.frame();
    let pill = ((h.at.x - 5.0) as u32, h.at.y as u32);
    assert!(
        near(rgb(&dragged, pill), ring_tone(), 3),
        "{:?}",
        rgb(&dragged, pill)
    );
    r.release();
}

/// With bands 1 (shown, range −6) and 2 (dynamic, range −3) selected, a handle drag of six display
/// dB scales band 2's range as the gain knob scales the others' gains: band 1 −6 → −12 (×2), band
/// 2 −3 → −6; from range 0 the others take the change added: band 1 0 → −6, band 2 −3 → −9. One
/// gesture on both ranges, one undo state. A double-click resets both to −6, as the Range well's
/// reset does.
#[test]
fn a_handle_drag_moves_the_selections_other_ranges_as_the_range_well() {
    let band_2 = BandParams {
        freq_hz: 5000.0,
        ..b1(3.0)
    };
    for (from, want) in [(-6.0, (-12.0, -6.0)), (0.0, (-6.0, -9.0))] {
        let mut r = rig(b1(3.0), from, |s| {
            s.bands[1] = BandSlot {
                used: true,
                params: band_2,
                solo: false,
            };
            s.dynamics[1].on = true;
            s.dynamics[1].range_db = -3.0;
        });
        r.app.state_mut().toggle_select(id(1));
        let undo = undo_depth(&r);
        let at = on_handle(&r);
        let travel = six_db(&r);
        drag(&mut r, at, (0.0, travel), true);
        let ranges = |r: &Rig| {
            let d = &r.app.state().snapshot.dynamics;
            (d[0].range_db, d[1].range_db)
        };
        let got = ranges(&r);
        assert!(
            (got.0 - want.0).abs() < 1e-9 && (got.1 - want.1).abs() < 1e-9,
            "from {from}: {got:?}"
        );
        let b2 = ParamId::Band(id(1), BandParam::Range);
        let begins = r
            .mock
            .calls()
            .iter()
            .filter(|c| **c == Call::Begin(b2))
            .count();
        assert_eq!(
            (brackets(&r, BandParam::Range).0, begins),
            (1, 1),
            "one gesture"
        );
        r.mock.assert_bracketed();
        assert_eq!(undo_depth(&r), undo + 1);
        let at = on_handle(&r);
        r.move_to(at.0, at.1);
        r.double_click();
        assert_eq!(ranges(&r), (-6.0, -6.0), "reset from {from}");
        assert_eq!(undo_depth(&r), undo + 2);
    }
}

/// Crops for the design auditor (`--ignored`, with the `render` feature): the handle at rest,
/// pointed at and dragged, and the Free tabs with the low one pointed at and dragged, in both modes, ×3
/// nearest-neighbour, written to `$SAUCEEQ_CROPS/<mode>/<name>.png`. Nothing without the variable.
#[cfg(feature = "render")]
#[test]
#[ignore = "writes crops for the design auditor"]
fn crops_of_the_pointed_and_dragged_pieces() {
    use crate::scenes::render::{Rendered, encode_png, write_png};
    use crate::theme::Mode;
    let Some(dir) = std::env::var_os("SAUCEEQ_CROPS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let (w, scale) = (super::super::W, 3u32);
    let crop = |frame: &[u8], (cx, cy): (f32, f32), (hw, hh): (u32, u32)| {
        let (x0, y0) = (
            (cx as u32).saturating_sub(hw),
            (cy as u32).saturating_sub(hh),
        );
        let (cw, ch) = (2 * hw * scale, 2 * hh * scale);
        let mut rgba = Vec::with_capacity((cw * ch * 4) as usize);
        for y in 0..ch {
            for x in 0..cw {
                let i = (((y0 + y / scale) * w + x0 + x / scale) * 4) as usize;
                rgba.extend_from_slice(&frame[i..i + 4]);
            }
        }
        Rendered {
            width: cw,
            height: ch,
            rgba,
        }
    };
    for (mode, name) in [(Mode::Dark, "dark"), (Mode::Light, "light")] {
        {
            let mut r = rig(b1(3.0), -6.0, free);
            r.app.set_mode(mode);
            let at = on_handle(&r);
            let tab = on_tab(&r, true);
            let mut shots = Vec::new();
            r.move_to(at.0 + 60.0, at.1);
            shots.push(("handle-rest", r.frame(), at, (40, 24)));
            r.move_to(at.0, at.1);
            shots.push(("handle-pointed", r.frame(), at, (40, 24)));
            drag(&mut r, at, (0.0, 30.0), false);
            let held = on_handle(&r);
            shots.push(("handle-dragged", r.frame(), held, (40, 24)));
            r.release();
            r.move_to(tab.0, tab.1);
            shots.push(("tabs-low-pointed", r.frame(), tab, (60, 30)));
            drag(&mut r, tab, (-30.0, 0.0), false);
            let held = on_tab(&r, true);
            shots.push(("tabs-low-dragged", r.frame(), held, (60, 30)));
            r.release();
            for (shot, frame, centre, half) in shots {
                let png = encode_png(&crop(&frame, centre, half)).expect("png");
                let path = dir.join(name).join(format!("{shot}.png"));
                write_png(&path, &png).expect("written");
            }
        }
    }
}

/// A click on the handle never acts as another band's area click: band 1 +3 dB, range −8 (its
/// handle in band 2's fill), band 2 a −12 dB Bell at the same frequency. A double-click on band
/// 1's handle resets its range to −6, creates no band and leaves the selection as it was.
#[test]
fn a_double_click_on_the_handle_over_another_bands_fill_resets() {
    use crate::graph::interaction::{Target, hit};
    let mut r = rig(b1(3.0), -8.0, |s| {
        s.bands[1] = BandSlot {
            used: true,
            params: b1(-12.0),
            solo: false,
        };
    });
    let (x, y) = on_handle(&r);
    let l = r.layout();
    let p = crate::graph::geometry::Point::new(f64::from(x), f64::from(y));
    let under = hit::press_target(r.app.state(), &l, p, 1);
    assert_eq!(under, Target::Area(id(1)), "band 2's fill");
    r.move_to(x, y);
    r.double_click();
    assert_eq!(dynamics(&r).range_db, -6.0, "reset");
    assert_eq!(
        r.app.state().used_bands(),
        [id(0), id(1)],
        "nothing created"
    );
    assert_eq!(
        r.app.state().selection.bands(),
        [id(0)],
        "selection unchanged"
    );
}

/// The tabs take the handle's looks: pointed at, a ring 2.5 px out in `--dyn-handle-ring`;
/// dragged, the tab filled with it; and the horizontal resize cursor stays while a tab is
/// dragged with the pointer off its grab.
#[test]
fn the_tabs_ring_when_pointed_at_and_fill_when_dragged() {
    use super::super::rgb;
    use iced::mouse::Interaction as I;
    let mut r = rig(b1(3.0), -6.0, free);
    let (x, y) = on_tab(&r, true);
    let top = r.layout().plot_top() as f32 + places::DET_TOP_PX as f32;
    // The ring's left side: the tab's left edge (centre − 7) less 2.5, one column in; the tab's
    // body 4.5 px right of its centre (clear of the bracket), 10 px under its top.
    let tab = detector(&r).tabs[0];
    let ring = ((tab.x - 7.0 - 2.5 - 0.5) as u32, (top + 10.0) as u32);
    let body = ((tab.x + 4.5) as u32, (top + 10.0) as u32);
    r.move_to(x + 60.0, y + 40.0);
    let rest = r.frame();
    assert!(!near(rgb(&rest, ring), ring_tone(), 40), "no ring at rest");
    r.move_to(x, y);
    let pointed = r.frame();
    assert!(
        near(rgb(&pointed, ring), ring_tone(), 60),
        "{:?}",
        rgb(&pointed, ring)
    );
    assert!(super::band_1_line_at(&pointed, body), "the tab unfilled");
    r.press();
    r.move_to(x - 30.0, y + 40.0);
    assert_eq!(
        cursor(&mut r),
        I::ResizingHorizontally,
        "dragged, off the grab"
    );
    let tab = detector(&r).tabs[0];
    let body = ((tab.x + 4.5) as u32, (top + 10.0) as u32);
    let dragged = r.frame();
    assert!(
        near(rgb(&dragged, body), ring_tone(), 3),
        "{:?}",
        rgb(&dragged, body)
    );
    r.release();
}

/// Band 1 a Bell at the range button's column with range +6, its gain such that the handle's pill
/// sits on the button's middle row (the reviewer's probe: the handle at (1157, 79) on the
/// product), and the pointer on the handle; asserted to lie on the button.
fn handle_on_the_range_button() -> (Rig, (f32, f32)) {
    let probe = rig(b1(0.0), 0.0, |_| {});
    let l = probe.layout();
    let b = l.range_button();
    let (bx, by) = (b.center_x(), b.center_y());
    let hz = l.freq_of_x(f64::from(bx));
    let gain = l.db_of_y(f64::from(by)) - 6.0;
    let band = BandParams {
        freq_hz: hz,
        ..b1(gain)
    };
    let r = rig(band, 6.0, |_| {});
    let at = on_handle(&r);
    assert!(
        b.contains(iced::Point::new(at.0, at.1)),
        "the handle {at:?} on the button {b:?}"
    );
    (r, at)
}

/// Through the whole app: the handle's grab wins over the range button where the
/// handle is drawn over it. A press there, dragged 111 px (six display dB) down and released,
/// opens no range menu (while held or after) and moves the range off +6 (to 0 at Depth 100 %).
#[test]
fn the_handle_over_the_range_button_takes_the_press() {
    let (mut r, at) = handle_on_the_range_button();
    let travel = six_db(&r);
    drag(&mut r, at, (0.0, travel), false);
    assert!(!r.app.range_menu().is_open(), "no menu while held");
    r.release();
    assert!(!r.app.range_menu().is_open(), "no menu after");
    let got = dynamics(&r).range_db;
    assert!((got - 0.0).abs() < 1e-9, "the range moved: {got}");
    assert_eq!(brackets(&r, BandParam::Range), (1, 1), "one gesture");
    r.mock.assert_bracketed();
}

/// The range button's pixels in its left 8 columns (clear of the handle's pill and ring, which
/// are centred on the button), all its rows.
fn button_left_strip(r: &mut Rig) -> Vec<[i32; 3]> {
    let b = r.layout().range_button();
    let (x0, y0) = (b.x as u32, b.y as u32);
    let img = r.frame();
    (y0..y0 + b.height as u32)
        .flat_map(|y| (x0 + 1..x0 + 9).map(move |x| (x, y)))
        .map(|p| super::super::rgb(&img, p))
        .collect()
}

/// The button's pointed look yields to the handle as its press does: with the pointer on the
/// handle's grab over the button the button keeps its rest look; on the button beside the
/// handle (3 px in from its left edge, outside the grab) it is pointed.
#[test]
fn the_range_button_is_not_pointed_on_the_handle() {
    let (mut r, at) = handle_on_the_range_button();
    let b = r.layout().range_button();
    r.move_to(b.x - 30.0, b.y + 200.0);
    let rest = button_left_strip(&mut r);
    r.move_to(b.x + 3.0, at.1);
    let beside = button_left_strip(&mut r);
    assert_ne!(beside, rest, "pointed beside the handle");
    r.move_to(at.0, at.1);
    let on = button_left_strip(&mut r);
    assert_eq!(on, rest, "rest look on the handle");
}

/// The range button's hint yields to the handle too: none on the handle's grab over the
/// button, W122 on the button beside it.
#[test]
fn no_range_button_hint_on_the_handle() {
    use crate::bar::hint::words::Hint;
    let (r, at) = handle_on_the_range_button();
    let b = r.layout().range_button();
    let size = crate::scenes::REFERENCE_SIZE;
    let hint = |p: iced::Point| r.app.hint_target(p, size).map(|t| t.hint);
    assert_eq!(
        hint(iced::Point::new(b.x + 3.0, at.1)),
        Some(Hint::W122),
        "beside the handle"
    );
    assert_eq!(hint(iced::Point::new(at.0, at.1)), None, "on the handle");
}
