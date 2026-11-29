//! The creation-shape mark's place during a creation drag (the drag mark's
//! rules). Every expected number is the
//! clause's: block (+18, −25) from the node, mark (+22, −22); flipped node x − 46, mark − 42, when
//! the block's right edge would pass W − 92; below the node (block + 7, mark + 10) while a hover
//! box shows above it, or when above would pass y 29; above when below would pass H − 4; ≥ 4 px
//! from every window edge.

use iced::{Point, Rectangle, Size};
use sauceeq_dsp::band::{BandId, BandParams, Shape};

use super::{DragMark, drag_mark, drag_mark_block};
use crate::backend::{BandSlot, DisplayRange, EqSnapshot};
use crate::graph::draw::{Bands, nodes};
use crate::graph::geometry::product_layout;
use crate::model::Selection;

/// The reference window the product is tested at (1187 × 712).
const WINDOW: Size = Size::new(1187.0, 712.0);
/// The smallest window (920 × 384).
const SMALLEST: Size = Size::new(920.0, 384.0);

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
    Rectangle::new(Point::new(x, y), Size::new(w, h))
}

/// The block 28 × 18 at (`x`, `y`) and its mark 20 × 12 at (+4, +3).
fn block_and_mark(x: f32, y: f32) -> (Rectangle, Rectangle) {
    (rect(x, y, 28.0, 18.0), rect(x + 4.0, y + 3.0, 20.0, 12.0))
}

/// The bands with `shape` at 2 kHz +6 dB in slot 2 (B1 a Bell 200 Hz −4 dB).
fn bands(shape: Shape) -> Bands {
    let mut snapshot = EqSnapshot::default();
    let slot = |shape, freq_hz, gain_db| BandSlot {
        used: true,
        params: BandParams {
            freq_hz,
            gain_db,
            ..BandParams::default_for(shape)
        },
        solo: false,
    };
    snapshot.bands[0] = slot(Shape::Bell, 200.0, -4.0);
    snapshot.bands[1] = slot(shape, 2000.0, 6.0);
    Bands::new(&snapshot, &Selection::default())
}

fn b2() -> BandId {
    BandId::new(1).expect("id")
}

/// The drag mark at its places from the node's pixel: above-right, flipped,
/// below the box; and through [`drag_mark`] on the product at a drawn-out Bell's node — its
/// shape's index, the mark centred in the block.
#[test]
fn drag_mark_places() {
    let place = |nx, ny, above| drag_mark_block(nx, ny, WINDOW, above);
    // Above-right: block (+18, −25), mark (+22, −22).
    let (block, mark) = block_and_mark(618.0, 275.0);
    assert_eq!(place(600.0, 300.0, false), block);
    assert_eq!((mark.x - 600.0, mark.y - 300.0), (22.0, -22.0));
    // Flipped once the right edge x + 46 would pass W − 92 = 1095: at x 1049 it is 1095 (not
    // past), at 1050 it is 1096 → block x − 46, mark x − 42.
    assert_eq!(place(1049.0, 300.0, false).x, 1067.0);
    assert_eq!(place(1050.0, 300.0, false).x, 1004.0);
    assert_eq!(place(1060.0, 300.0, false), rect(1014.0, 275.0, 28.0, 18.0));
    // Below the node while a hover box shows above it: block top + 7, mark + 10.
    let (block, mark) = block_and_mark(618.0, 307.0);
    assert_eq!(place(600.0, 300.0, true), block);
    assert_eq!(mark.y - 300.0, 10.0);
    // Flipped and below at once.
    assert_eq!(place(1060.0, 300.0, true), rect(1014.0, 307.0, 28.0, 18.0));

    let l = product_layout(DisplayRange::Db12);
    let bands = bands(Shape::Bell);
    let c = nodes::centre(&bands.slots[1].params, &l);
    let (nx, ny) = (c.x.floor(), c.y.floor());
    for (above, dy) in [(false, -25.0), (true, 7.0)] {
        let (block, mark) = block_and_mark(nx + 18.0, ny + dy);
        let want = DragMark {
            block,
            mark,
            shape: Shape::Bell.index(),
        };
        assert_eq!(drag_mark(&l, &bands, Some(b2()), above), Some(want));
    }
}

/// The mark is drawn only while a band is drawn out, for a used band: none without one, none for
/// an empty slot. (The reference layout draws it the same: the reference
/// keeps no look of its own.)
#[test]
fn drag_mark_only_while_drawn_out_on_the_product() {
    let product = product_layout(DisplayRange::Db12);
    let bands = bands(Shape::LowShelf);
    assert_eq!(drag_mark(&product, &bands, None, false), None);
    let empty = BandId::new(5).expect("id");
    assert_eq!(drag_mark(&product, &bands, Some(empty), false), None);
    let m = drag_mark(&product, &bands, Some(b2()), false).expect("the mark");
    assert_eq!(m.shape, Shape::LowShelf.index());
}

/// The drag's places at both edges: near the top above would pass y 29 (node y < 54)
/// → below; near the bottom with a box above, below would pass H − 4 (node y > H − 29) → above;
/// at the right edge flipped, at the left edge not; and over every node pixel of the reference
/// and the smallest window, with and without a box, the block keeps ≥ 4 px from every edge.
#[test]
fn mark_stays_inside_at_both_edges() {
    let place = |nx, ny, above| drag_mark_block(nx, ny, WINDOW, above);
    // Top: y 53 → above at 28, past 29 → below at 60; y 54 → above at 29.
    assert_eq!(place(600.0, 53.0, false).y, 60.0);
    assert_eq!(place(600.0, 54.0, false).y, 29.0);
    // Bottom with a box above: below's bottom y + 25 ≤ 708 up to y 683; at 684 → above at 659.
    assert_eq!(place(600.0, 683.0, true).y, 690.0);
    assert_eq!(place(600.0, 684.0, true).y, 659.0);
    // Left edge: x 0 → block at 18; right edge: x W − 1 → flipped to 1140.
    assert_eq!(place(0.0, 300.0, false).x, 18.0);
    assert_eq!(place(1186.0, 300.0, false).x, 1140.0);
    for window in [WINDOW, SMALLEST] {
        let (w, h) = (window.width as i32, window.height as i32);
        for ny in (0..h).step_by(3) {
            for nx in (0..w).step_by(5) {
                for above in [false, true] {
                    let r = drag_mark_block(nx as f32, ny as f32, window, above);
                    let inside = r.x >= 4.0
                        && r.y >= 4.0
                        && r.x + r.width <= window.width - 4.0
                        && r.y + r.height <= window.height - 4.0;
                    assert!(inside, "{window:?} node ({nx}, {ny}) box {above}: {r:?}");
                }
            }
        }
    }
}
