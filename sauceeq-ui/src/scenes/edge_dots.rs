//! `edge-dots` and `edge-dots-range-open`: band dots where they meet the members over the plot's
//! edges, at the default window 1312 × 668 and range 12 — B1 Bell 10 Hz 0 dB over the meter's
//! groove (centre (16.09, 279)), B2 Bell 10 Hz +12.6 dB over the readout block and `-INF`
//! (16.09, 69), B3 Bell 30 kHz +12 dB over the range button and `12 dB` (1268.27, 79), B4 a Bell
//! at the range list's centre (1261, 130). Closed, the dots are drawn above the three members;
//! open (the list opened as by a press on the button, the pointer on the button 12.7 px from
//! B3's centre), the button and the list are drawn above B3 and B4. In `edge-dots` B1 is
//! selected, so its selected ring is drawn over the groove too; the open scene selects nothing.
//! Regression images of the draw order (the look is SauceEQ's own).

use iced::{Point, Size};
use sauceeq_dsp::band::Shape;

use super::{PRODUCT_SIZE, Scene, SceneState, Step, band, band_id, range_button_at};
use crate::backend::{DisplayRange, EqSnapshot};
use crate::graph::layout::{FreqView, Layout};
use crate::regions::Regions;

/// The open scene's id.
pub const OPEN_ID: &str = "edge-dots-range-open";

/// The four dots' centres at 1312 × 668 (B1 … B4), in band order.
pub const CENTRES: [Point; 4] = [
    Point::new(16.09, 279.0),
    Point::new(16.09, 69.0),
    Point::new(1268.27, 79.0),
    Point::new(1261.0, 130.0),
];

/// The scenes' layout (the default window, range 12).
fn layout(size: Size) -> Layout {
    Layout::new(
        size,
        &Regions::PRODUCT,
        DisplayRange::Db12,
        FreqView::full(),
    )
}

/// The four bands at range 12: B1 … B3 by value, B4 at the frequency and gain of the open list's
/// centre on the default window's layout.
#[must_use]
pub fn snapshot() -> EqSnapshot {
    let l = layout(PRODUCT_SIZE);
    let list = crate::menus::range::Place::new(PRODUCT_SIZE, &Regions::PRODUCT).outer;
    let (x, y) = (list.center_x(), list.center_y());
    let (hz, db) = (l.freq_of_x(f64::from(x)), l.db_of_y(f64::from(y)));
    let mut snapshot = EqSnapshot {
        display_range: DisplayRange::Db12,
        ..EqSnapshot::default()
    };
    snapshot.bands[..4].copy_from_slice(&[
        band(Shape::Bell, 12.0, 10.0, 0.0, 1.0),
        band(Shape::Bell, 12.0, 10.0, 12.6, 1.0),
        band(Shape::Bell, 12.0, 30_000.0, 12.0, 1.0),
        band(Shape::Bell, 12.0, hz, db, 1.0),
    ]);
    snapshot
}

/// `edge-dots` (the list closed, the mouse outside, B1 selected) or `edge-dots-range-open`
/// (nothing selected).
#[must_use]
pub fn edge_dots(open: bool) -> Scene {
    let state = SceneState {
        snapshot: snapshot(),
        cursor: open.then(|| range_button_at(PRODUCT_SIZE)),
        steps: if open {
            vec![Step::RangeButton]
        } else {
            vec![]
        },
        selection: if open { Vec::new() } else { vec![band_id(0)] },
        ..SceneState::default()
    };
    Scene {
        id: if open { OPEN_ID } else { "edge-dots" },
        size: PRODUCT_SIZE,
        scale: 1.0,
        state,
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

#[cfg(all(test, feature = "render"))]
mod tests {
    use iced::{Point, Rectangle};

    use super::{CENTRES, edge_dots, layout};
    use crate::backend::{DisplayRange, EqSnapshot};
    use crate::graph::draw::scales::{RANGE_BUTTON_RADIUS, meter_groove};
    use crate::regions::Regions;
    use crate::scenes::render::{Backend, Rendered, render_in};
    use crate::scenes::{PRODUCT_SIZE, Scene, SceneState, band_id};
    use crate::theme::{DOT_RADIUS, DOT_RING_RADIUS, DOT_RING_WIDTH, Mode};

    /// The pixels within `DOT_RADIUS − 1` of `c` that lie in `r`, clear of its corners'
    /// `corner` × `corner` squares.
    fn body_in(c: Point, r: Rectangle, corner: f32) -> Vec<(u32, u32)> {
        let reach = DOT_RADIUS - 1.0;
        let (x0, x1, y0, y1) = (r.x, r.x + r.width, r.y, r.y + r.height);
        let mut out = Vec::new();
        for y in (c.y - reach).floor() as u32..=(c.y + reach).ceil() as u32 {
            for x in (c.x - reach).floor() as u32..=(c.x + reach).ceil() as u32 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let near = (px - c.x).hypot(py - c.y) <= reach;
                let inside = px >= x0 && px < x1 && py >= y0 && py < y1;
                let corner_x = px < x0 + corner || px >= x1 - corner;
                let corner_y = py < y0 + corner || py >= y1 - corner;
                if near && inside && !(corner_x && corner_y) {
                    out.push((x, y));
                }
            }
        }
        out
    }

    /// The pixels of the selected ring's body round `c` (centres between the stroke's inner
    /// and outer edges, half a pixel in from each) that lie in `r`, clear of its corners'
    /// `corner` × `corner` squares.
    fn ring_in(c: Point, r: Rectangle, corner: f32) -> Vec<(u32, u32)> {
        let inner = DOT_RING_RADIUS - DOT_RING_WIDTH / 2.0 + 0.5;
        let outer = DOT_RING_RADIUS + DOT_RING_WIDTH / 2.0 - 0.5;
        let (x0, x1, y0, y1) = (r.x, r.x + r.width, r.y, r.y + r.height);
        let mut out = Vec::new();
        for y in (c.y - outer).floor() as u32..=(c.y + outer).ceil() as u32 {
            for x in (c.x - outer).floor() as u32..=(c.x + outer).ceil() as u32 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let d = (px - c.x).hypot(py - c.y);
                let inside = px >= x0 && px < x1 && py >= y0 && py < y1;
                let corner_x = px < x0 + corner || px >= x1 - corner;
                let corner_y = py < y0 + corner || py >= y1 - corner;
                if (inner..=outer).contains(&d) && inside && !(corner_x && corner_y) {
                    out.push((x, y));
                }
            }
        }
        out
    }

    fn at(img: &Rendered, (x, y): (u32, u32)) -> [u8; 3] {
        let i = ((y * img.width + x) * 4) as usize;
        [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]]
    }

    /// `scene` with no band and nothing selected (range 12 kept).
    fn bare(scene: &Scene) -> Scene {
        let snapshot = EqSnapshot {
            display_range: DisplayRange::Db12,
            ..EqSnapshot::default()
        };
        Scene {
            state: SceneState {
                snapshot,
                selection: Vec::new(),
                ..scene.state.clone()
            },
            ..scene.clone()
        }
    }

    /// The members at 1312 × 668, from the layout, checked against the places table: the groove
    /// 4 … 25 × 75 … 642, the readout block 1 … 31 × 58 … 73, the button 1259 … 1304 × 69 … 89,
    /// the open list 1218 … 1304 × 82 … 178.
    fn members() -> [Rectangle; 4] {
        let l = layout(PRODUCT_SIZE);
        let groove = meter_groove(&l);
        let block = l.meter_readout_block();
        let button = l.range_button();
        let list = crate::menus::range::Place::new(PRODUCT_SIZE, &Regions::PRODUCT).outer;
        let r = |x: f32, y: f32, w: f32, h: f32| Rectangle::new(Point::new(x, y), (w, h).into());
        assert_eq!(groove, r(4.0, 75.0, 21.0, 567.0), "the groove");
        assert_eq!(block, r(1.0, 58.0, 30.0, 15.0), "the readout block");
        assert_eq!(button, r(1259.0, 69.0, 45.0, 20.0), "the button");
        assert_eq!(list, r(1218.0, 82.0, 86.0, 96.0), "the open list");
        [groove, block, button, list]
    }

    /// The dots' centres are where the scenes say, on the default window's layout.
    #[test]
    fn edge_dots_centres() {
        let l = layout(PRODUCT_SIZE);
        let s = super::snapshot();
        for (i, c) in CENTRES.iter().enumerate() {
            let p = crate::graph::geometry::node_pos(&s.bands[i].params, &l);
            let (dx, dy) = (p.x - f64::from(c.x), p.y - f64::from(c.y));
            assert!(dx.abs() < 0.01 && dy.abs() < 0.01, "B{} at {p:?}", i + 1);
        }
    }

    /// `scene` with metering off: no readout block or `-INF` is drawn.
    fn quiet(scene: &Scene) -> Scene {
        let mut s = scene.clone();
        s.state.snapshot.output.metering = false;
        s
    }

    /// `edge-dots`, dark and light: every body pixel of B1 over the groove and of B3 over the
    /// closed range button differs from the same frame without the bands — no groove or button
    /// pixel inside those dots' bodies. The readout block is the plot's colour, as B2's number
    /// ink is, so B2 is checked against the block's absence: every body pixel of B2 over the
    /// block is the same as in the frame with metering off (no block, no `-INF`), while without
    /// the bands the block's `-INF` shows on at least 5 of those pixels. Each dot is drawn whole
    /// above its member; at least 30 body pixels each. B1 is selected: every pixel of its
    /// selected ring's body over the groove differs from the frame without the bands too (no
    /// groove pixel inside the ring) and from the frame with B1 not selected (the ring is drawn
    /// there, not the rest form's plate); at least 20 of them.
    #[test]
    fn dots_drawn_whole_over_the_edge_members() {
        let [groove, block, button, _] = members();
        let scene = edge_dots(false);
        assert_eq!(
            scene.app().state().selection.bands(),
            [band_id(0)],
            "B1 selected"
        );
        let shot = |s: &Scene, mode| render_in(s, Backend::TinySkia, mode).expect("render");
        for mode in [Mode::Dark, Mode::Light] {
            let img = shot(&scene, mode);
            let without = shot(&bare(&scene), mode);
            let mut deselected = scene.clone();
            deselected.state.selection.clear();
            let rest = shot(&deselected, mode);
            let ring = ring_in(CENTRES[0], groove, RANGE_BUTTON_RADIUS);
            assert!(ring.len() >= 20, "{mode:?} B1: {} ring pixels", ring.len());
            for p in ring {
                let what = format!("{mode:?} B1's ring at {p:?}");
                assert_ne!(at(&img, p), at(&without, p), "{what}: the groove shows");
                assert_ne!(at(&img, p), at(&rest, p), "{what}: no ring");
            }
            for (i, member) in [(0, groove), (2, button)] {
                let body = body_in(CENTRES[i], member, RANGE_BUTTON_RADIUS);
                let n = body.len();
                assert!(n >= 30, "{mode:?} B{}: {n} body pixels", i + 1);
                for p in body {
                    let what = format!("{mode:?} B{} at {p:?}", i + 1);
                    assert_ne!(at(&img, p), at(&without, p), "{what}: the member shows");
                }
            }
            let body = body_in(CENTRES[1], block, RANGE_BUTTON_RADIUS);
            assert!(body.len() >= 30, "{mode:?} B2: {} body pixels", body.len());
            let (no_block, bare_no_block) = (
                shot(&quiet(&scene), mode),
                shot(&quiet(&bare(&scene)), mode),
            );
            let ink = body
                .iter()
                .filter(|&&p| at(&without, p) != at(&bare_no_block, p))
                .count();
            assert!(
                ink >= 5,
                "{mode:?}: `-INF` on {ink} of B2's body pixels without the bands"
            );
            for &p in &body {
                let what = format!("{mode:?} B2 at {p:?}");
                assert_eq!(at(&img, p), at(&no_block, p), "{what}: the block shows");
            }
        }
    }

    /// `edge-dots-range-open`, dark and light: the list open, every body pixel of B3 over the
    /// open button and of B4 over the list is the frame's without the bands — the button (part of
    /// its open menu) and the list are drawn above the dots; at least 30 such pixels each.
    #[test]
    fn the_open_range_list_and_button_above_the_dots() {
        let [_, _, button, list] = members();
        let scene = edge_dots(true);
        assert!(scene.app().range_menu().is_open(), "the list is open");
        for mode in [Mode::Dark, Mode::Light] {
            let img = render_in(&scene, Backend::TinySkia, mode).expect("render");
            let without = render_in(&bare(&scene), Backend::TinySkia, mode).expect("render");
            for (i, member) in [(2, button), (3, list)] {
                let body = body_in(CENTRES[i], member, RANGE_BUTTON_RADIUS);
                let n = body.len();
                assert!(n >= 30, "{mode:?} B{}: {n} body pixels", i + 1);
                for p in body {
                    let what = format!("{mode:?} B{} at {p:?}", i + 1);
                    assert_eq!(at(&img, p), at(&without, p), "{what}: a dot shows");
                }
            }
        }
    }
}
