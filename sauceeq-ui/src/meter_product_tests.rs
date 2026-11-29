//! The surfaces design slice's part a1 tests (revision 3, "Part
//! a1 — the meter's surface"): look only. The meter sheet (the groove, the lit
//! parts, the hold mark, the readout's block and text, the click, bypass, metering off, the
//! layers, the sizes), the places, no motion of the drawing's own, the texts
//! and a1's own `meter_roles`, `meter_pairs`,
//! `meter_radii`.
//!
//! Expected values are the clauses' numbers, typed here. Every box is read from the product
//! layout's geometry: the tracks ([`Layout::meter_tracks`]), the function's rows
//! ([`geometry::meter_rows`], [`geometry::meter_row`]) and floor ([`meter::floor_db`]) — the map,
//! its clamp and its gate are the function track's, so the floor is read, never typed.
//! Pixel tests render the product's four canvases ([`element`]) at 1187 × 712 and 920 × 384.

use std::sync::Arc;

use iced::advanced::clipboard;
use iced::advanced::renderer::{Headless, Style};
use iced::{Color, Point, Rectangle, Size, mouse, window};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;
use sauceeq_dsp::band::{BandParams, Shape};

use crate::app::{Message, SauceApp};
use crate::backend::{BandSlot, DisplayRange, EqSnapshot, MockBackend};
use crate::graph::draw::scales::{
    GROOVE_PART, LABEL_BLOCK_RADIUS, METER_BAR_RADIUS, METER_CLIP_RADIUS, METER_GROOVE_RADIUS,
    METER_PARTS, MeterPart, READOUT, meter_groove, meter_parts, meter_readout_block,
};
use crate::graph::interaction::{Button, InputEvent, Modifiers};
use crate::graph::layout::constants as k;
use crate::graph::layout::{FreqView, Layout};
use crate::graph::{Backdrop, Display, Graph, draw, element, geometry};
use crate::meter::{self, Meter, MeterDraw, Readout, readout_text};
use crate::model::Selection;
use crate::regions::Regions;
use crate::theme::ds2_tests::{contrast, ink};
use crate::theme::{self, DARK, LIGHT, Mode, Palette};

const BIG: Size = Size::new(1187.0, 712.0);
const SMALL: Size = Size::new(920.0, 384.0);
const SIZES: [Size; 2] = [BIG, SMALL];
const MODES: [Mode; 2] = [Mode::Dark, Mode::Light];

/// The product's layout at `size`, Range 12 dB, full view, the analyzer at its default Range 90.
fn product(size: Size) -> Layout {
    Layout::new(
        size,
        &Regions::PRODUCT,
        DisplayRange::Db12,
        FreqView::full(),
    )
}

/// An iced rectangle from (x, y, w, h).
fn rect(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
    Rectangle::new(Point::new(x, y), Size::new(w, h))
}

fn rgb_hex(hex: u32) -> Color {
    Color::from_rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn same_colour(a: Color, b: Color, what: &str) {
    assert_eq!(a.into_rgba8(), b.into_rgba8(), "{what}");
}

/// A linear sample peak of `db` dBFS.
fn amp(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// The function's key after one take of `db` dBFS on both channels in `layout` (the model, the
/// map and the gate as the app runs them: [`Meter::feed`], [`MeterDraw::of`]).
fn key_after(layout: &Layout, db: f32) -> MeterDraw {
    let mut m = Meter::default();
    m.feed([amp(db); 2], meter::floor_db(layout));
    MeterDraw::of(&m, true, layout)
}

/// A key with the bars on `bars`, the hold marks on `holds` (both tracks) and the hold marks'
/// over state `over`.
fn key(bars: Option<i32>, holds: Option<i32>, over: bool) -> MeterDraw {
    MeterDraw {
        bars: [bars; 2],
        holds: [holds; 2],
        overs: [over; 2],
        ..MeterDraw::default()
    }
}

/// Part `i` of `parts`, drawn.
fn part(parts: &[Option<MeterPart>; METER_PARTS], i: usize, what: &str) -> MeterPart {
    parts[i].unwrap_or_else(|| panic!("{what}: part {i} not drawn"))
}

/// The first and last rows (pixel indices) of a part.
fn rows(p: MeterPart) -> (i32, i32) {
    (p.rect.y as i32, (p.rect.y + p.rect.height) as i32 - 1)
}

// ---- rendering ---------------------------------------------------------------------------

fn renderer() -> iced::Renderer {
    theme::load_fonts();
    let new = <iced::Renderer as Headless>::new(theme::FONT, iced::Pixels(16.0), Some("tiny-skia"));
    iced::futures::executor::block_on(new).expect("headless tiny-skia renderer")
}

/// A product frame: its RGBA bytes and its width.
struct Shot {
    rgba: Vec<u8>,
    width: i32,
}

impl Shot {
    fn at(&self, x: i32, y: i32) -> [i32; 3] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2]].map(i32::from)
    }
}

fn rgb(c: Color) -> [i32; 3] {
    let [r, g, b, _] = c.into_rgba8();
    [r, g, b].map(i32::from)
}

/// Frames of `displays` at `size` in `mode`, one after another through one widget tree (each
/// frame keeps the canvases' caches of the one before, as the app's window does).
fn frames(r: &mut iced::Renderer, size: Size, mode: Mode, displays: &[Display]) -> Vec<Shot> {
    theme::in_mode(mode, || {
        let mut cache = Cache::default();
        let mut shots = Vec::new();
        for &display in displays {
            let root = element(graph(display));
            let (shot, next) = shot_of(r, size, root, cache);
            shots.push(shot);
            cache = next;
        }
        shots
    })
}

/// The product graph of `display`.
fn graph(display: Display) -> Graph<'static> {
    Graph {
        display,
        spectra: None,
        regions: &Regions::PRODUCT,
    }
}

/// One frame of `root` at `size` through a widget tree built on `cache`, and its cache after.
fn shot_of(
    r: &mut iced::Renderer,
    size: Size,
    root: iced::Element<'_, Message>,
    cache: Cache,
) -> (Shot, Cache) {
    let mut ui = UserInterface::build(root, size, cache, r);
    let redraw = [iced::Event::Window(window::Event::RedrawRequested(
        std::time::Instant::now(),
    ))];
    let none = mouse::Cursor::Unavailable;
    let _ = ui.update(&redraw, none, r, &mut clipboard::Null, &mut Vec::new());
    let style = Style {
        text_color: Color::WHITE,
    };
    ui.draw(r, &iced::Theme::Dark, &style, none);
    let pixels = Size::new(size.width as u32, size.height as u32);
    let shot = Shot {
        rgba: r.screenshot(pixels, 1.0, Color::BLACK),
        width: size.width as i32,
    };
    (shot, ui.into_cache())
}

/// The plot of `display` without the two upper canvases (the dots; the range button, the meter
/// and the hover readout): the backdrop and the band canvas alone.
fn ground(r: &mut iced::Renderer, size: Size, mode: Mode, display: Display) -> Shot {
    use iced::Length::Fill;
    use iced::widget::{Canvas, Stack};
    theme::in_mode(mode, || {
        let backdrop = Canvas::new(Backdrop(graph(display)))
            .width(Fill)
            .height(Fill);
        let bands = Canvas::new(graph(display)).width(Fill).height(Fill);
        let stack = Stack::with_children([backdrop.into(), bands.into()]);
        shot_of(
            r,
            size,
            stack.width(Fill).height(Fill).into(),
            Cache::default(),
        )
        .0
    })
}

/// One fresh frame of `display`.
fn frame(r: &mut iced::Renderer, size: Size, mode: Mode, display: Display) -> Shot {
    frames(r, size, mode, &[display]).remove(0)
}

/// The display of `meter` at Range 12 dB with `slots` as bands 1, 2, …
fn display(meter: MeterDraw, slots: &[BandSlot]) -> Display {
    let mut snapshot = EqSnapshot {
        display_range: DisplayRange::Db12,
        ..EqSnapshot::default()
    };
    snapshot.bands[..slots.len()].copy_from_slice(slots);
    Display {
        range: DisplayRange::Db12,
        bands: draw::Bands::new(&snapshot, &Selection::default()),
        meter,
        ..Display::default()
    }
}

fn slot(shape: Shape, freq_hz: f64, gain_db: f64) -> BandSlot {
    BandSlot {
        used: true,
        params: BandParams {
            freq_hz,
            gain_db,
            ..BandParams::default_for(shape)
        },
        solo: false,
    }
}

/// Every pixel of `r` (whole pixels) but the `corner` × `corner` squares at its four corners.
fn inside_but_corners(r: Rectangle, corner: i32) -> impl Iterator<Item = (i32, i32)> {
    let (x0, y0) = (r.x as i32, r.y as i32);
    let (x1, y1) = ((r.x + r.width) as i32, (r.y + r.height) as i32);
    (y0..y1).flat_map(move |y| {
        (x0..x1).filter_map(move |x| {
            let near_x = x < x0 + corner || x >= x1 - corner;
            let near_y = y < y0 + corner || y >= y1 - corner;
            (!(near_x && near_y)).then_some((x, y))
        })
    })
}

// ---- Parts and places ----------------------------------------

/// The readout block 30 × 15 at (1, 58); the groove 21 wide at x 4 … 25, y 75 … H − 26; the
/// tracks 8 wide at 6 and 15, 2 in from the groove's sides and 1 apart (column 14) — the level
/// side, from the left at every width (A2P-02; W − 31, W − 25, W − 23 / W − 14 before). The groove is the tracks' span outset by `METER_GROOVE_PAD` in x only, and
/// its width is `METER_GROOVE_WIDTH` (the two agree).
#[test]
fn parts_and_places() {
    for size in SIZES {
        let h = size.height;
        let l = product(size);
        assert_eq!(
            meter_readout_block(&l),
            rect(1.0, 58.0, 30.0, 15.0),
            "{size:?}"
        );
        let groove = meter_groove(&l);
        assert_eq!(groove, rect(4.0, 75.0, 21.0, h - 101.0), "{size:?}");
        assert_eq!(groove.y + groove.height, h - 26.0, "{size:?}: bottom edge");
        let [left, right] = l.meter_tracks();
        assert_eq!((left.x, left.width), (6.0, 8.0), "{size:?}");
        assert_eq!((right.x, right.width), (15.0, 8.0), "{size:?}");
        assert_eq!(left.x - groove.x, 2.0, "{size:?}: left pad");
        assert_eq!(
            groove.x + groove.width - (right.x + right.width),
            2.0,
            "{size:?}"
        );
        assert_eq!(right.x - (left.x + left.width), 1.0, "{size:?}: the gap");
        assert_eq!(left.x + left.width, 14.0, "{size:?}: the gap column");
        assert_eq!(
            (left.y, left.height),
            (groove.y, groove.height),
            "{size:?}: x only"
        );
        assert_eq!(f64::from(groove.width), k::METER_GROOVE_WIDTH, "{size:?}");
        assert_eq!(k::METER_GROOVE_PAD, 2.0);
        // The groove is the meter's first block.
        let groove_part = part(&meter_parts(&l, &MeterDraw::default()), GROOVE_PART, "idle");
        assert_eq!(groove_part.rect, groove, "{size:?}");
    }
}

/// Re-states `readout_block` (A2P-02 R3: the level side). The readout's block 1, 58, 30, 15
/// (drawn only); the groove 4, 75, 21, 611 at 1187 × 712 (567 rows at 1312 × 668); the press the
/// function's 18 × 7 at 9, 61, at every size.
#[test]
fn readout_block_place() {
    let l = product(BIG);
    assert_eq!(meter_readout_block(&l), rect(1.0, 58.0, 30.0, 15.0));
    assert_eq!(meter_groove(&l), rect(4.0, 75.0, 21.0, 611.0));
    // The press rectangle is the function's and is not the block (F6, Q-F7).
    assert_eq!(l.meter_readout(), rect(9.0, 61.0, 18.0, 7.0));
    let long = product(Size::new(1312.0, 668.0));
    assert_eq!(meter_readout_block(&long), rect(1.0, 58.0, 30.0, 15.0));
    assert_eq!(meter_groove(&long), rect(4.0, 75.0, 21.0, 567.0));
    assert_eq!(long.meter_readout(), rect(9.0, 61.0, 18.0, 7.0));
}

/// Fixed — the block, the groove's width and columns, the tracks, the mark's 3 rows and
/// its top on the function's first row (76); stretching — the groove's height H − 101 and the lit
/// bottom H − 26. At 920 × 384 the groove is 4 … 25 × 75 … 358 (the level side, A2P-02).
#[test]
fn sizes_at_920_384() {
    let l = product(SMALL);
    let groove = meter_groove(&l);
    assert_eq!(groove, rect(4.0, 75.0, 21.0, 283.0));
    assert_eq!(
        (groove.x as i32, (groove.x + groove.width) as i32 - 1),
        (4, 24)
    );
    assert_eq!((groove.y, groove.y + groove.height), (75.0, 358.0));
    assert_eq!(meter_readout_block(&l), rect(1.0, 58.0, 30.0, 15.0));
    assert_eq!(geometry::meter_rows(&l).0, 76, "the function's first row");
    let parts = meter_parts(&l, &key(Some(200), Some(76), false));
    let lit = part(&parts, 1, "lit");
    assert_eq!(lit.rect.y + lit.rect.height, 358.0, "lit bottom H − 26");
    let hold = part(&parts, 3, "hold");
    assert_eq!(hold.rect.size(), Size::new(8.0, 3.0));
    assert_eq!(rows(hold), (76, 78));
}

// ---- The groove, opaque ---------------------------------------------------------

/// The groove is one flat opaque `--c-meter-track` block r 6 over columns 4 – 24 (the level
/// side, A2P-02; 1162 – 1182 before), rows 75 … 685: with grid lines and a band curve through the
/// column, every pixel inside it but its rounded corners is the groove's colour, the gap column
/// and the side columns included; the plot shows above y 75, below H − 26 and left of x 4.
#[test]
fn groove_is_opaque() {
    let mut r = renderer();
    // A Bell at 20 Hz +12 dB: its curve crosses the meter's columns inside the groove's rows
    // (the mirror of the 15 kHz / 18 kHz pair that crossed the old right-hand meter).
    let bands = [
        slot(Shape::Bell, 20.0, 12.0),
        slot(Shape::Bell, 17.0, -12.0),
    ];
    for size in SIZES {
        let l = product(size);
        let groove = meter_groove(&l);
        for mode in MODES {
            let track = theme::in_mode(mode, || rgb(theme::palette().meter_track));
            let shot = frame(&mut r, size, mode, display(MeterDraw::default(), &bands));
            let bare = frame(&mut r, size, mode, display(MeterDraw::default(), &[]));
            let mut covered = 0;
            for (x, y) in inside_but_corners(groove, 6) {
                assert_eq!(shot.at(x, y), track, "{size:?} {mode:?}: ({x}, {y})");
                covered += 1;
            }
            let rows = size.height as i32 - 101;
            assert_eq!(covered, 21 * rows - 4 * 36, "{size:?}");
            // Outside it the plot shows: the curves change pixels there.
            let changed = |x: i32, ys: std::ops::Range<i32>| {
                ys.into_iter().any(|y| shot.at(x, y) != bare.at(x, y))
            };
            let (x0, x1) = (groove.x as i32, (groove.x + groove.width) as i32);
            assert!(
                changed(x0 - 1, 75..(size.height as i32 - 26)),
                "{size:?} {mode:?}: the curve left of the groove"
            );
            for x in x0..x1 {
                assert_ne!(shot.at(x, 74), track, "{size:?} {mode:?}: ({x}, 74)");
                let below = size.height as i32 - 26;
                assert_ne!(
                    shot.at(x, below),
                    track,
                    "{size:?} {mode:?}: ({x}, {below})"
                );
            }
            for y in 80..(size.height as i32 - 30) {
                assert_ne!(shot.at(x1, y), track, "{size:?} {mode:?}: ({x1}, {y})");
            }
        }
    }
}

// ---- The lit part ---------------------------------------------------------------

/// A bar at the function's floor + 0.01 dB covers its map row (the map's last, 684 at
/// 712, 356 at 384) and the groove's last row (685, 357), its bottom edge H − 26; 8 wide, flat
/// `--c-meter-lit`, in both modes.
#[test]
fn lit_part_ends_on_the_grooves_last_row() {
    let mut r = renderer();
    for (size, map_row, last_row) in [(BIG, 684, 685), (SMALL, 356, 357)] {
        let l = product(size);
        let k = key_after(&l, meter::floor_db(&l) + 0.01);
        for mode in MODES {
            let (parts, lit) =
                theme::in_mode(mode, || (meter_parts(&l, &k), theme::palette().meter_bar));
            for (i, track) in l.meter_tracks().into_iter().enumerate() {
                let p = part(&parts, 1 + i, "lit");
                assert_eq!(rows(p), (map_row, last_row), "{size:?} track {i}");
                assert_eq!((p.rect.x, p.rect.width), (track.x, 8.0), "{size:?}");
                assert_eq!(p.rect.y + p.rect.height, size.height - 26.0, "{size:?}");
                same_colour(p.colour, lit, "lit");
            }
            // The bar alone (the take's hold mark lies on the same rows: the test).
            let bar = MeterDraw {
                holds: [None; 2],
                ..k
            };
            let shot = frame(&mut r, size, mode, display(bar, &[]));
            for track in l.meter_tracks() {
                let x = track.x as i32 + 4;
                for y in [map_row, last_row] {
                    assert_eq!(shot.at(x, y), rgb(lit), "{size:?} {mode:?}: ({x}, {y})");
                }
                assert_ne!(shot.at(x, map_row - 1), rgb(lit), "{size:?} {mode:?}");
            }
        }
    }
}

/// The lowest lit level is the function's map and gate — the function's floor
/// (`meter::floor_db`) − 0.01 dB lights nothing, + 0.01 dB lights both tracks. No number asserted.
#[test]
fn lowest_lit_level_is_the_maps() {
    for size in SIZES {
        let l = product(size);
        let floor = meter::floor_db(&l);
        let under = meter_parts(&l, &key_after(&l, floor - 0.01));
        assert!(
            under[1..].iter().all(Option::is_none),
            "{size:?}: {under:?}"
        );
        assert!(under[GROOVE_PART].is_some(), "{size:?}: the groove stays");
        let over = meter_parts(&l, &key_after(&l, floor + 0.01));
        assert!(over[1].is_some() && over[2].is_some(), "{size:?}");
    }
}

// ---- The hold mark --------------------------------------------------------------

/// The hold mark 8 × 3, r 1.5, `--c-meter-hold`, on the held row ± 1, its top never
/// above the function's first row (76). The table "Where the hold mark lies": a held peak above
/// +0.236 dB (712) / +0.556 dB (384) lies on rows 76 … 78; in (+0.079, +0.236] on 77 … 79 and in
/// (0, +0.079] on 78 … 80 (712); a hold at the floor on rows 683 … 685 (712) / 355 … 357 (384).
#[test]
fn hold_mark_rule() {
    let cases: [(Size, f64, (i32, i32)); 9] = [
        (BIG, 0.3, (76, 78)),
        (BIG, 6.0, (76, 78)),
        (BIG, 0.2, (77, 79)),
        (BIG, 0.1, (77, 79)),
        (BIG, 0.05, (78, 80)),
        (BIG, 0.0, (78, 80)),
        (SMALL, 0.6, (76, 78)),
        (SMALL, 0.5, (77, 79)),
        (SMALL, 6.0, (76, 78)),
    ];
    for (size, db, want) in cases {
        let l = product(size);
        let held = geometry::meter_row(&l, db);
        let p = part(&meter_parts(&l, &key(None, Some(held), false)), 3, "hold");
        assert_eq!(rows(p), want, "{size:?} +{db} dB (row {held})");
    }
    for (size, want) in [(BIG, (683, 685)), (SMALL, (355, 357))] {
        let l = product(size);
        let k = key_after(&l, meter::floor_db(&l) + 0.01);
        for mode in MODES {
            let (parts, hold) =
                theme::in_mode(mode, || (meter_parts(&l, &k), theme::palette().meter_hold));
            for (i, track) in l.meter_tracks().into_iter().enumerate() {
                let p = part(&parts, 3 + i, "hold at the floor");
                assert_eq!(rows(p), want, "{size:?} track {i}");
                assert_eq!(p.rect.x, track.x);
                assert_eq!(p.rect.size(), Size::new(8.0, 3.0));
                assert_eq!(p.radius, 1.5);
                same_colour(p.colour, hold, "hold");
            }
        }
    }
}

// ---- The over state ----------------------

/// The over state is the hold mark's colour — `--c-meter-over`
/// (`meter_clip`) instead of `--c-meter-hold`, in the place and nothing else changed. The
/// table "Where the hold mark lies": above +0.236 dB rows 76 … 78, (+0.079, +0.236] 77 … 79,
/// (0, +0.079] 78 … 80 at 1187 × 712; above +0.556 dB 76 … 78, +0.5 77 … 79 at 920 × 384.
/// Through the function: `+0.1` held is in its over state on rows 77 … 79 in the take of the
/// over; a +3 dBFS take's mark is still the over colour 2313 ms after it and the hold colour
/// 2315 ms after (2314 ms). An over has no mark of its own: with the mark in its over
/// state fallen to −12 dB, rows 76 … 78 show the groove.
#[test]
fn over_state_is_the_hold_marks_colour() {
    let cases: [(Size, f64, (i32, i32)); 7] = [
        (BIG, 0.3, (76, 78)),
        (BIG, 6.0, (76, 78)),
        (BIG, 0.2, (77, 79)),
        (BIG, 0.1, (77, 79)),
        (BIG, 0.05, (78, 80)),
        (SMALL, 0.6, (76, 78)),
        (SMALL, 0.5, (77, 79)),
    ];
    let mut r = renderer();
    for mode in MODES {
        let (track_c, hold_c, over_c) = theme::in_mode(mode, || {
            let p = theme::palette();
            (p.meter_track, p.meter_hold, p.meter_clip)
        });
        for (size, db, want) in cases {
            let l = product(size);
            let held = geometry::meter_row(&l, db);
            let what = format!("{mode:?} {size:?} +{db} dB");
            let (rest, over) = theme::in_mode(mode, || {
                let at = |over| meter_parts(&l, &key(Some(held), Some(held), over));
                (at(false), at(true))
            });
            for i in 0..2 {
                let (a, b) = (part(&rest, 3 + i, "rest"), part(&over, 3 + i, "over"));
                assert_eq!(rows(b), want, "{what}");
                assert_eq!((b.rect, b.radius), (a.rect, a.radius), "{what}: the place");
                same_colour(a.colour, hold_c, &what);
                same_colour(b.colour, over_c, &what);
            }
            assert_eq!(
                rest[..3],
                over[..3],
                "{what}: the groove and lit parts unchanged"
            );
        }
        // Through the function (the model, the map and the drawing as the app runs them).
        let l = product(BIG);
        let k = key_after(&l, 0.1);
        assert_eq!(k.overs, [true, true], "{mode:?}: the take of the over");
        let parts = theme::in_mode(mode, || meter_parts(&l, &k));
        for i in 0..2 {
            let p = part(&parts, 3 + i, "+0.1 held");
            assert_eq!(rows(p), (77, 79), "{mode:?}");
            same_colour(p.colour, over_c, "+0.1 held");
        }
        let mut m = Meter::default();
        let floor = meter::floor_db(&l);
        m.feed([amp(3.0), amp(-6.0)], floor);
        for (dt, colour, at) in [(2.313, over_c, "2313 ms"), (0.002, hold_c, "2315 ms")] {
            m.advance(dt, floor);
            let k = MeterDraw::of(&m, true, &l);
            let parts = theme::in_mode(mode, || meter_parts(&l, &k));
            same_colour(
                part(&parts, 3, "L").colour,
                colour,
                &format!("{mode:?} L {at}"),
            );
            same_colour(
                part(&parts, 4, "R").colour,
                hold_c,
                &format!("{mode:?} R {at}"),
            );
        }
        // No mark of its own at the tracks' top.
        let held = geometry::meter_row(&l, -12.0);
        let shot = frame(&mut r, BIG, mode, display(key(None, Some(held), true), &[]));
        for track in l.meter_tracks() {
            let x = track.x as i32 + 4;
            for y in 76..=78 {
                assert_eq!(shot.at(x, y), rgb(track_c), "{mode:?}: ({x}, {y})");
            }
            assert_eq!(
                shot.at(x, held),
                rgb(over_c),
                "{mode:?}: the mark at −12 dB"
            );
        }
    }
}

// ---- The readout's block and text -----------------------------------------------

/// The pixels of `shot` in `block` that differ from `ground` by more than `share` of the way to
/// `ink` on any channel: (column, row).
fn ink_pixels(
    shot: &Shot,
    block: Rectangle,
    ground: [i32; 3],
    ink: [i32; 3],
    share: f64,
) -> Vec<(i32, i32)> {
    let (x0, y0) = (block.x as i32, block.y as i32);
    let (x1, y1) = (
        (block.x + block.width) as i32,
        (block.y + block.height) as i32,
    );
    let far = (0..3)
        .map(|c| (ink[c] - ground[c]).abs())
        .max()
        .unwrap_or(1);
    // The block's rounded corners show what lies under it (the plot, which in the warning state
    // is the text's colour): a pixel whose centre lies more than r − 1 from its corner's arc
    // centre is the corner's, not ink (the meter fix, a2).
    let r = f64::from(LABEL_BLOCK_RADIUS);
    let in_corner = move |x: i32, y: i32| {
        let (cx, cy) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
        let ax = cx.clamp(f64::from(x0) + r, f64::from(x1) - r);
        let ay = cy.clamp(f64::from(y0) + r, f64::from(y1) - r);
        (cx - ax).hypot(cy - ay) > r - 1.0
    };
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(move |&(x, y)| !in_corner(x, y))
        .filter(|&(x, y)| {
            let p = shot.at(x, y);
            let d = (0..3).map(|c| (p[c] - ground[c]).abs()).max().unwrap_or(0);
            f64::from(d) > share * f64::from(far)
        })
        .collect()
}

/// The block 30 × 15, r 4, `--c-plot`, drawn in every state metering is on; the text
/// in Nunito 11.5 / 850 `--c-ink`, its advance centred on x 16, its digits' ink on rows
/// 61 … 68; `-INF`'s ink 4.69 … 27.77 (3.69 / 3.23 px clear), three columns clear a side.
/// A curve through the block's rows shows nowhere inside it but under the ink.
#[test]
fn readout_block_and_text() {
    assert_eq!(LABEL_BLOCK_RADIUS, 4.0);
    assert_eq!(READOUT.size, 11.5);
    // The advance centred on x 16 (the block's centre, the level side since A2P-02).
    let l = product(BIG);
    let block = meter_readout_block(&l);
    assert_eq!(block.x + block.width / 2.0, 16.0);
    let run = ink("-INF", READOUT.font, READOUT.size);
    let left = 16.0 - f64::from(run.advance) / 2.0 + run.left;
    let right = 16.0 - f64::from(run.advance) / 2.0 + run.right;
    assert!((left - 4.69).abs() < 0.02, "-INF ink left {left}");
    assert!((right - 27.77).abs() < 0.02, "-INF ink right {right}");
    assert!(left - 1.0 >= 3.0 && 31.0 - right >= 3.0);

    let mut r = renderer();
    // A Low Shelf whose curve runs through the block's rows at its columns (the mirror of the
    // 12 kHz High Shelf that crossed the old right-hand block).
    let shelf = |gain: f64| [slot(Shape::LowShelf, 40.0, gain)];
    let mut snapshot = EqSnapshot::default();
    let column = f64::from(block.x + block.width / 2.0) - 1.0;
    let gain = (120..240)
        .map(|g| f64::from(g) / 10.0)
        .find(|&g| {
            snapshot.bands[0] = shelf(g)[0];
            let y = l.y_of_db(geometry::composite_db_at(&snapshot, &l, column));
            (64.0..67.0).contains(&y)
        })
        .expect("a gain whose curve crosses the block");
    for size in SIZES {
        let l = product(size);
        let block = meter_readout_block(&l);
        for mode in MODES {
            // The meter fix, a2: `+4.0` is a held value above 0 dBFS, so its block is in the
            // warning state (`--mt-warn` block, `--mt-warn-text` text); place, size and
            // ink rows are the in both states.
            let (warn, warn_text) = theme::in_mode(mode, || {
                (theme::palette().meter_clip, theme::palette().display_bg_mid)
            });
            for readout in [None, Some(Readout::of(-6.2)), Some(Readout::of(4.0))] {
                let (plot, ink_c) = match readout.is_some_and(Readout::warning) {
                    true => (warn, warn_text),
                    false => theme::in_mode(mode, || {
                        (theme::palette().display_bg_mid, theme::palette().ink)
                    }),
                };
                let k = MeterDraw {
                    readout,
                    ..MeterDraw::default()
                };
                let bands = if size == BIG { &shelf(gain)[..] } else { &[] };
                let shot = frame(&mut r, size, mode, display(k, bands));
                let text = readout_text(readout);
                let what = format!("{size:?} {mode:?} {text}");
                let inked = ink_pixels(&shot, block, rgb(plot), rgb(ink_c), 0.1);
                assert!(inked.len() >= 20, "{what}: {} ink pixels", inked.len());
                // Everything in the block but the ink and its corners is the plot's colour.
                for (x, y) in inside_but_corners(block, 4) {
                    if !inked.contains(&(x, y)) {
                        let p = shot.at(x, y);
                        let d = (0..3).map(|c| (p[c] - rgb(plot)[c]).abs()).max();
                        assert!(d <= Some(i32::from(u8::MAX) / 10 + 1), "{what}: ({x}, {y})");
                    }
                }
                // The digits' ink on rows 61 … 68, both reached (a pixel at a quarter of the ink).
                let strong = ink_pixels(&shot, block, rgb(plot), rgb(ink_c), 0.25);
                let (top, bottom) = strong
                    .iter()
                    .fold((i32::MAX, i32::MIN), |(t, b), p| (t.min(p.1), b.max(p.1)));
                assert_eq!((top, bottom), (61, 68), "{what}");
                // Three columns clear on each side of the block.
                let (bx, bw) = (block.x as i32, block.width as i32);
                for &(x, y) in &inked {
                    assert!(x >= bx + 3 && x < bx + bw - 3, "{what}: ink at ({x}, {y})");
                }
            }
        }
    }
}

// ---- The warning state -------------------

/// The readout's warning — its block `--mt-warn` (= `--c-meter-over`,
/// the palette's `meter_clip`), its text `--mt-warn-text` (`display_bg_mid`), place, size and
/// text unchanged (the ink on the rows 61 … 68 and in the same columns as at rest, three
/// clear a side). Through the app on the product: on for a +2.92 dBFS take (shown `+3.0`), off
/// for −0.04 (`0.0`); still on after the hold marks' over state has ended (2315 ms); off in the
/// frame of the click.
#[test]
fn warning_state() {
    let mut r = renderer();
    let warned = Readout::of(3.0);
    assert!(warned.warning());
    for size in SIZES {
        let l = product(size);
        let block = meter_readout_block(&l);
        for mode in MODES {
            let (warn, warn_text, plot, ink_c) = theme::in_mode(mode, || {
                let p = theme::palette();
                (p.meter_clip, p.display_bg_mid, p.display_bg_mid, p.ink)
            });
            let what = format!("{size:?} {mode:?}");
            let shot = |r: &mut iced::Renderer, readout: Readout| {
                let k = MeterDraw {
                    readout: Some(readout),
                    ..MeterDraw::default()
                };
                frame(r, size, mode, display(k, &[]))
            };
            let (on, rest) = (shot(&mut r, warned), shot(&mut r, warned.warned(false)));
            // The block in `--mt-warn` but under the ink and its corners.
            let inked = ink_pixels(&on, block, rgb(warn), rgb(warn_text), 0.1);
            assert!(inked.len() >= 20, "{what}: {} ink pixels", inked.len());
            for (x, y) in inside_but_corners(block, 4) {
                if !inked.contains(&(x, y)) {
                    // As the test: within a tenth of the ink's faint halo.
                    let p = on.at(x, y);
                    let d = (0..3).map(|c| (p[c] - rgb(warn)[c]).abs()).max();
                    assert!(d <= Some(i32::from(u8::MAX) / 10 + 1), "{what}: ({x}, {y})");
                }
            }
            let exact = inside_but_corners(block, 4)
                .filter(|&(x, y)| on.at(x, y) == rgb(warn))
                .count();
            assert!(exact >= 200, "{what}: {exact} pixels exactly `--mt-warn`");
            // The text in `--mt-warn-text` (some pixel of it whole), placed as at rest.
            assert!(
                inked.iter().any(|&(x, y)| on.at(x, y) == rgb(warn_text)),
                "{what}"
            );
            let extent = |pixels: Vec<(i32, i32)>| {
                pixels.iter().fold(
                    (i32::MAX, i32::MIN, i32::MAX, i32::MIN),
                    |(l, r, t, b), &(x, y)| (l.min(x), r.max(x), t.min(y), b.max(y)),
                )
            };
            let strong_on = extent(ink_pixels(&on, block, rgb(warn), rgb(warn_text), 0.25));
            let strong_rest = extent(ink_pixels(&rest, block, rgb(plot), rgb(ink_c), 0.25));
            assert_eq!(strong_on, strong_rest, "{what}: the text does not move");
            assert_eq!((strong_on.2, strong_on.3), (61, 68), "{what}: the ink rows");
            let (bx, bw) = (block.x as i32, block.width as i32);
            assert!(strong_on.0 >= bx + 3 && strong_on.1 < bx + bw - 3, "{what}");
        }
    }

    // The function, through the app on the product: on, kept past the marks' over, off at the
    // click.
    let mock = MockBackend::new(EqSnapshot::default());
    let mut app = SauceApp::new(Arc::new(mock.clone()));
    app.update(Message::Resized(BIG));
    mock.push_output_peaks([amp(-0.04), amp(-0.04)]);
    app.update(Message::HostChanged);
    assert!(!app.meter_draw().warning(), "−0.04 dBFS (`0.0`): off");
    mock.push_output_peaks([amp(2.92), amp(-6.0)]);
    app.update(Message::HostChanged);
    let t0 = std::time::Instant::now();
    app.update(Message::Tick(t0));
    let k = app.meter_draw();
    assert!(k.warning(), "+2.92 dBFS (`+3.0`): on");
    assert_eq!(k.overs, [true, false], "the hold mark's over, L only");
    app.update(Message::Tick(t0 + std::time::Duration::from_millis(2315)));
    let k = app.meter_draw();
    assert_eq!(k.overs, [false, false], "the marks' over has ended");
    assert!(k.warning(), "the warning stays");
    let press = l_press(&product(BIG));
    let (button, mods) = (Button::Left, Modifiers::default());
    let event = InputEvent::Press {
        button,
        pos: press,
        mods,
        clicks: 1,
        t_ms: 0,
    };
    app.update(Message::Interaction { event, size: BIG });
    assert!(!app.meter_draw().warning(), "off in the frame of the click");
    let event = InputEvent::Release {
        button,
        pos: press,
        mods,
    };
    app.update(Message::Interaction { event, size: BIG });
    assert!(!app.meter_draw().warning());
}

/// The centre of the readout's press rectangle in `l` (the function's, F6).
fn l_press(l: &Layout) -> geometry::Point {
    let press = l.meter_readout();
    geometry::Point::new(f64::from(press.center_x()), f64::from(press.center_y()))
}

// ---- The click ------------------------------------------------------------------

/// The click on the readout has no look of its own — the key while the button is held
/// on the readout equals the key at rest (in silence the reset value is `-INF`, the rest value).
#[test]
fn click_has_no_look() {
    let mock = MockBackend::new(EqSnapshot::default());
    let mut app = SauceApp::new(Arc::new(mock));
    assert_eq!(app.regions(), &Regions::PRODUCT);
    app.update(Message::Resized(BIG));
    let rest = app.meter_draw();
    let l = product(BIG);
    let press = l.meter_readout();
    let pos = geometry::Point::new(f64::from(press.center_x()), f64::from(press.center_y()));
    let (button, mods) = (Button::Left, Modifiers::default());
    let event = InputEvent::Press {
        button,
        pos,
        mods,
        clicks: 1,
        t_ms: 0,
    };
    app.update(Message::Interaction { event, size: BIG });
    assert_eq!(app.meter_draw(), rest, "pressed");
    let event = InputEvent::Release { button, pos, mods };
    app.update(Message::Interaction { event, size: BIG });
    assert_eq!(app.meter_draw(), rest, "released");
}

// ---- Bypass ---------------------------------------------------------------------

/// Global bypass does not dim the meter — the groove, a lit part, a hold mark, the
/// hold mark in its over state and the readout draw the same pixels bypassed and not.
#[test]
fn bypass_does_not_dim_the_meter() {
    let mut r = renderer();
    for size in SIZES {
        let l = product(size);
        let mut k = key(Some(150), Some(120), true);
        k.readout = Some(Readout::of(-6.2));
        for mode in MODES {
            let on = display(k, &[slot(Shape::Bell, 1000.0, 6.0)]);
            let off = Display {
                bypassed: true,
                ..on
            };
            let (a, b) = (
                frame(&mut r, size, mode, on),
                frame(&mut r, size, mode, off),
            );
            // (The rounded corners' outer pixels are part plot, which the bypass dims: 4i's.)
            let areas = [(meter_groove(&l), 6), (meter_readout_block(&l), 4)];
            for (area, corner) in areas {
                for (x, y) in inside_but_corners(area, corner) {
                    assert_eq!(a.at(x, y), b.at(x, y), "{size:?} {mode:?}: ({x}, {y})");
                }
            }
            // The test's teeth: the bypass dims the band's curve elsewhere in the frame.
            assert!(
                a.rgba != b.rgba,
                "{size:?} {mode:?}: bypass changed nothing"
            );
        }
    }
}

// ---- Metering off ---------------------------------------------------------------

/// With metering off nothing of the meter is drawn — no groove, lit part, mark, block
/// or text; the plot shows in the slot: each pixel there is the plot's, the product's two lower
/// canvases' (the backdrop and the band canvas, which hold the plot's ground, grid, curves and
/// scale labels) drawn alone.
#[test]
fn metering_off_draws_nothing() {
    let mut r = renderer();
    for size in SIZES {
        let l = product(size);
        let mut k = key(Some(150), Some(120), true);
        k.readout = Some(Readout::of(-6.2));
        k.off = true;
        assert!(meter_parts(&l, &k).iter().all(Option::is_none), "{size:?}");
        for mode in MODES {
            let shot = frame(&mut r, size, mode, display(k, &[]));
            let plot = ground(&mut r, size, mode, display(k, &[]));
            let lit = frame(
                &mut r,
                size,
                mode,
                display(MeterDraw { off: false, ..k }, &[]),
            );
            // The test's teeth: metering on draws over most of the groove's slot, and the
            // readout's text on its plot-coloured block.
            let groove = meter_groove(&l);
            let most = (groove.width * groove.height) as usize / 2;
            for (area, least) in [(groove, most), (meter_readout_block(&l), 20)] {
                let mut differs = 0;
                for (x, y) in inside_but_corners(area, 0) {
                    let at = format!("{size:?} {mode:?}: ({x}, {y})");
                    assert_eq!(shot.at(x, y), plot.at(x, y), "{at}");
                    differs += usize::from(lit.at(x, y) != plot.at(x, y));
                }
                assert!(differs >= least, "{size:?} {mode:?}: {differs}");
            }
        }
    }
}

// ---- The layers -----------------------------------------------------------------

/// L13b's order — the groove, the lit parts, the hold marks (in either state; an over
/// has no mark of its own since the meter fix), drawn in that order: a hold mark shows over its lit
/// part, and in its over state at its top place over the lit part there; the readout's block and
/// text, and the groove, lie clear of the range button (L13a), so no order between them is seen.
#[test]
fn meter_layers() {
    let l = product(BIG);
    let parts = meter_parts(&l, &key(Some(100), Some(300), true));
    assert_eq!(parts.len(), 5, "the groove, two lit parts, two hold marks");
    let (groove, lit, hold) = (
        part(&parts, 0, "groove"),
        part(&parts, 1, "lit"),
        part(&parts, 3, "hold"),
    );
    assert_eq!(groove.radius, METER_GROOVE_RADIUS);
    assert_eq!(lit.radius, METER_BAR_RADIUS);
    assert_eq!(hold.radius, METER_CLIP_RADIUS);
    let mut r = renderer();
    for mode in MODES {
        let (bar_c, hold_c, clip_c) = theme::in_mode(mode, || {
            let p = theme::palette();
            (rgb(p.meter_bar), rgb(p.meter_hold), rgb(p.meter_clip))
        });
        let shot = frame(
            &mut r,
            BIG,
            mode,
            display(key(Some(100), Some(300), false), &[]),
        );
        let x = l.meter_tracks()[0].x as i32 + 4;
        assert_eq!(
            shot.at(x, 300),
            hold_c,
            "{mode:?}: the hold mark over the lit part"
        );
        assert_eq!(shot.at(x, 297), bar_c, "{mode:?}: the lit part around it");
        assert_eq!(shot.at(x, 303), bar_c, "{mode:?}");
        // The hold mark in its over state over the lit part (a held peak above +0.236 dB).
        let shot = frame(
            &mut r,
            BIG,
            mode,
            display(key(Some(76), Some(77), true), &[]),
        );
        for y in 76..=78 {
            assert_eq!(shot.at(x, y), clip_c, "{mode:?}: ({x}, {y})");
        }
    }
    let button = l.range_button();
    assert!(meter_groove(&l).intersection(&button).is_none());
    assert!(meter_readout_block(&l).intersection(&button).is_none());
}

// ---- No motion of its own --------------------------------------------------------

/// The meter's motion is the function's; the drawing adds none. Two keys one frame apart
/// through one widget tree: each frame equals a fresh drawing of its own key.
#[test]
fn meter_draws_no_motion_of_its_own() {
    let mut r = renderer();
    let l = product(BIG);
    let mut a = key(Some(120), Some(100), false);
    a.readout = Some(Readout::of(-3.0));
    let mut b = key(Some(400), Some(130), true);
    b.readout = Some(Readout::of(-12.0));
    let run = frames(
        &mut r,
        BIG,
        Mode::Dark,
        &[display(a, &[]), display(b, &[]), display(a, &[])],
    );
    let fresh_b = frame(&mut r, BIG, Mode::Dark, display(b, &[]));
    let fresh_a = frame(&mut r, BIG, Mode::Dark, display(a, &[]));
    for area in [meter_groove(&l), meter_readout_block(&l)] {
        for (x, y) in inside_but_corners(area, 0) {
            assert_eq!(run[1].at(x, y), fresh_b.at(x, y), "B after A: ({x}, {y})");
            assert_eq!(run[2].at(x, y), fresh_a.at(x, y), "A after B: ({x}, {y})");
        }
    }
    // The drawing is a function of the key alone.
    assert_eq!(meter_parts(&l, &a), meter_parts(&l, &a));
}

// ---- The meter's words ---------------------------------------------------------

/// The readout's texts `-6.2` (sign and one decimal), `+4.0`, `-12` (no decimal
/// from 10 up), `-INF` (no signal) — `readout_text`'s format, kept.
#[test]
fn readout_texts() {
    assert_eq!(readout_text(Some(Readout::of(-6.2))), "-6.2");
    assert_eq!(readout_text(Some(Readout::of(4.0))), "+4.0");
    assert_eq!(readout_text(Some(Readout::of(-12.0))), "-12");
    assert_eq!(readout_text(None), "-INF");
    assert_eq!(readout_text(Some(Readout::of(0.0))), "+0.0");
}

// ---- a1's tokens -------------------------------------------------

/// The roles a1 draws, both palettes — `--c-meter-track` L `#ECE7F1` D `#1B1B1B`,
/// `--c-meter-lit` `#E0107A` both, `--c-meter-hold` L `#1D1524` D `#F2F2F2`, `--c-meter-over` L
/// `#C42B3A` D `#FF5C64`, `--c-plot` (the block) L `#FFFFFF` D `#0B0B0B`, `--c-ink` (the text) L
/// `#1D1524` D `#F2F2F2` — and every block of the meter takes its role's field in each mode.
#[test]
fn meter_roles() {
    // (token, its palette field, dark, light).
    type Role = (&'static str, fn(&Palette) -> Color, u32, u32);
    let rows: [Role; 6] = [
        ("meter-track", |p| p.meter_track, 0x1B1B1B, 0xECE7F1),
        ("meter-lit", |p| p.meter_bar, 0xE0107A, 0xE0107A),
        ("meter-hold", |p| p.meter_hold, 0xF2F2F2, 0x1D1524),
        ("meter-over", |p| p.meter_clip, 0xFF5C64, 0xC42B3A),
        ("plot", |p| p.display_bg_mid, 0x0B0B0B, 0xFFFFFF),
        ("ink", |p| p.ink, 0xF2F2F2, 0x1D1524),
    ];
    for (name, field, dark, light) in rows {
        same_colour(field(&DARK), rgb_hex(dark), &format!("{name} dark"));
        same_colour(field(&LIGHT), rgb_hex(light), &format!("{name} light"));
    }
    let l = product(BIG);
    for (mode, p) in [(Mode::Dark, &DARK), (Mode::Light, &LIGHT)] {
        // The hold marks at rest, then in their over state (`--c-meter-over`).
        for (over, mark) in [(false, p.meter_hold), (true, p.meter_clip)] {
            let parts = theme::in_mode(mode, || meter_parts(&l, &key(Some(100), Some(300), over)));
            let want = [p.meter_track, p.meter_bar, p.meter_bar, mark, mark];
            for (i, c) in want.into_iter().enumerate() {
                same_colour(
                    part(&parts, i, "role").colour,
                    c,
                    &format!("{mode:?} over {over} part {i}"),
                );
            }
        }
    }
}

/// The pairs a1 draws, WCAG 2 contrast from the palettes (± 0.005): the hold mark on
/// the lit part (D 4.15, L 3.82) and on the groove (D 15.39, L 14.57), floor 3; the readout's
/// ink on its block (D 17.58, L 17.72), floor 4.5; the hold mark's over state on the
/// lit part (D 1.54, L 1.21, named) and on the groove (D 5.71, L 4.60), its floor met against the
/// groove.
#[test]
fn meter_pairs() {
    type Pair = (
        &'static str,
        fn(&Palette) -> Color,
        fn(&Palette) -> Color,
        f64,
        f64,
        f64,
    );
    let pairs: [Pair; 5] = [
        (
            "hold / lit",
            |p| p.meter_hold,
            |p| p.meter_bar,
            4.15,
            3.82,
            3.0,
        ),
        (
            "hold / track",
            |p| p.meter_hold,
            |p| p.meter_track,
            15.39,
            14.57,
            3.0,
        ),
        (
            "ink / block",
            |p| p.ink,
            |p| p.display_bg_mid,
            17.58,
            17.72,
            4.5,
        ),
        (
            "over / lit",
            |p| p.meter_clip,
            |p| p.meter_bar,
            1.54,
            1.21,
            1.0,
        ),
        (
            "over / track",
            |p| p.meter_clip,
            |p| p.meter_track,
            5.71,
            4.60,
            3.0,
        ),
    ];
    for (name, fg, bg, dark, light, floor) in pairs {
        for (p, want, mode) in [(&DARK, dark, "dark"), (&LIGHT, light, "light")] {
            let got = contrast(fg(p), bg(p));
            assert!(
                (got - want).abs() <= 0.005,
                "{name} {mode}: {got:.3} vs {want}"
            );
            assert!(got >= floor, "{name} {mode}: {got:.3} under {floor}");
        }
    }
}

/// a1's radii — `--r-groove` 6, `--r-meter` 4 (clamped to half the lit part's height:
/// at 1187 × 712 −94.49 dBFS still lights 8 rows at r 4, −94.5 lights 7 at r 3.5), `--r-meter-mark`
/// 1.5, `--r-label` 4; the groove's corner pixel is part plot, its pixel 6 rows down whole.
#[test]
fn meter_radii() {
    assert_eq!(METER_GROOVE_RADIUS, 6.0);
    assert_eq!(METER_BAR_RADIUS, 4.0);
    assert_eq!(METER_CLIP_RADIUS, 1.5);
    assert_eq!(LABEL_BLOCK_RADIUS, 4.0);
    let l = product(BIG);
    for (db, first, count, radius) in [(-94.49, 678, 8, 4.0), (-94.5, 679, 7, 3.5)] {
        let row = geometry::meter_row(&l, db);
        let p = part(&meter_parts(&l, &key(Some(row), None, false)), 1, "lit");
        assert_eq!(rows(p).0, first, "{db}");
        assert_eq!(p.rect.height, count as f32, "{db}");
        assert_eq!(p.radius, radius, "{db}");
    }
    let mut r = renderer();
    let shot = frame(&mut r, BIG, Mode::Dark, display(MeterDraw::default(), &[]));
    let track = rgb(DARK.meter_track);
    let x = meter_groove(&l).x as i32;
    assert_ne!(shot.at(x, 75), track, "the groove's corner pixel");
    assert_eq!(shot.at(x, 81), track, "6 rows down");
    assert_eq!(shot.at(x + 6, 75), track, "6 columns in");
}

// ---- the built audit's renders ------------------------------------------------------------

/// The plot with the meter in each of a1's states — silent, a mid level, a level at the floor +
/// 0.01 dB, a hold mark above its bar, a hold mark in its over state, metering off — at 1187 × 712 and
/// 920 × 384, in both modes, a High Shelf's curve running into the groove. Writes
/// `<dir>/<mode>-<state>-<w>x<h>.png` for the directory in `METER_RENDERS`; run by hand with
/// `--ignored` (the task's `sauceeq-ui/scenes/meter-a1-states/`).
#[cfg(feature = "render")]
#[test]
#[ignore = "writes review renders to $METER_RENDERS"]
fn meter_state_renders() {
    use crate::scenes::render::{self, Rendered};
    let dir = std::env::var("METER_RENDERS").expect("METER_RENDERS names the directory");
    let dir = std::path::Path::new(&dir);
    let mut r = renderer();
    let bands = [slot(Shape::HighShelf, 8000.0, 9.0)];
    for size in SIZES {
        let l = product(size);
        let row = |db: f64| Some(geometry::meter_row(&l, db));
        let level = |bars: f64, holds: f64, text: f32| MeterDraw {
            readout: Some(Readout::of(text)),
            ..key(row(bars), row(holds), false)
        };
        let mut floor = key_after(&l, meter::floor_db(&l) + 0.01);
        floor.readout = Some(Readout::of(-60.0));
        // The meter fix (a2) retired the latched clip mark: R's hold mark in its over state.
        let clip = MeterDraw {
            overs: [false, true],
            holds: [row(-12.0), row(0.5)],
            readout: Some(Readout::of(0.5)),
            ..key(row(-12.0), row(-12.0), false)
        };
        let off = MeterDraw {
            off: true,
            ..level(-18.0, -9.0, -9.0)
        };
        let states = [
            ("silent", MeterDraw::default()),
            ("mid-level", level(-18.0, -18.0, -18.0)),
            ("floor", floor),
            ("hold-mark", level(-40.0, -6.0, -6.0)),
            ("over-state", clip),
            ("metering-off", off),
        ];
        for (mode, tag) in [(Mode::Dark, "dark"), (Mode::Light, "light")] {
            for (state, k) in states {
                let shot = frame(&mut r, size, mode, display(k, &bands));
                let image = Rendered {
                    width: size.width as u32,
                    height: size.height as u32,
                    rgba: shot.rgba,
                };
                let png = render::encode_png(&image).expect("encoded");
                let (w, h) = (size.width, size.height);
                let path = dir.join(format!("{tag}-{state}-{w}x{h}.png"));
                render::write_png(&path, &png).expect("written");
            }
        }
    }
}

/// The meter fix's part a state renders (a2's built audit): the meter's column — the readout and
/// the tracks' top 40 rows (x W − 40 … W − 1, y 50 … 114), 6 × nearest — at 1187 × 712 in both
/// modes, through the function: `over-held` (L −6 dBFS, R +2.92 dBFS, in the take), `hold-ended`
/// (2315 ms later: the marks' over has ended, the warning stays), `after-click` (the readout
/// pressed in silence). Writes `<dir>/<mode>-<state>.png` for the directory in
/// `FIX_D33_METER_A_RENDERS`; run by hand with `--ignored`.
#[cfg(feature = "render")]
#[test]
#[ignore = "writes review renders to $FIX_D33_METER_A_RENDERS"]
fn fix_d33_meter_a_state_renders() {
    use crate::scenes::render::{self, Rendered};
    let dir = std::env::var("FIX_D33_METER_A_RENDERS").expect("FIX_D33_METER_A_RENDERS names it");
    let dir = std::path::Path::new(&dir);
    let l = product(BIG);
    let floor = meter::floor_db(&l);
    let mut m = Meter::default();
    m.feed([amp(-6.0), amp(2.92)], floor);
    let held = MeterDraw::of(&m, true, &l);
    m.advance(2.315, floor);
    let ended = MeterDraw::of(&m, true, &l);
    m.reset();
    let clicked = MeterDraw::of(&m, true, &l);
    assert!(held.warning() && held.overs == [false, true]);
    assert!(ended.warning() && ended.overs == [false, false]);
    assert!(!clicked.warning());
    let (x0, y0, w, h, scale) = (BIG.width as i32 - 40, 50, 40, 65, 6);
    let mut r = renderer();
    for (mode, tag) in [(Mode::Dark, "dark"), (Mode::Light, "light")] {
        for (state, k) in [
            ("over-held", held),
            ("hold-ended", ended),
            ("after-click", clicked),
        ] {
            let shot = frame(&mut r, BIG, mode, display(k, &[]));
            let mut rgba = Vec::with_capacity((w * h * scale * scale * 4) as usize);
            for y in 0..h * scale {
                for x in 0..w * scale {
                    let [r, g, b] = shot.at(x0 + x / scale, y0 + y / scale).map(|c| c as u8);
                    rgba.extend_from_slice(&[r, g, b, u8::MAX]);
                }
            }
            let image = Rendered {
                width: (w * scale) as u32,
                height: (h * scale) as u32,
                rgba,
            };
            let png = render::encode_png(&image).expect("encoded");
            render::write_png(&dir.join(format!("{tag}-{state}.png")), &png).expect("written");
        }
    }
}
