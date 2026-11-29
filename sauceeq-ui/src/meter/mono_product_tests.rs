//! The mono meter — one track 8 wide at x W − 19 …
//! W − 11 with the stereo tracks' rows; one lit part, one hold mark, one over state; the groove
//! and the press strip in their stereo places; a stereo key and its drawing unchanged; the app's
//! key following the backend's channel count from one frame to the next.
//!
//! Expected places are the mono rule's numbers, typed here (1187 × 712 and the minimum window 920 × 384).

use std::sync::Arc;

use iced::{Point, Rectangle, Size};

use crate::app::SauceApp;
use crate::backend::{DisplayRange, EqSnapshot, MockBackend};
use crate::graph::draw::scales::{GROOVE_PART, meter_parts};
use crate::graph::layout::{FreqView, Layout};
use crate::meter::{self, Meter, MeterDraw, readout_text};
use crate::regions::Regions;
use crate::theme;

const BIG: Size = Size::new(1187.0, 712.0);
const SMALL: Size = Size::new(920.0, 384.0);

fn product(size: Size) -> Layout {
    Layout::new(
        size,
        &Regions::PRODUCT,
        DisplayRange::Db12,
        FreqView::full(),
    )
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
    Rectangle::new(Point::new(x, y), Size::new(w, h))
}

fn amp(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// The stereo key after one take of `db` dBFS in both slots (the plug-in's mono publish).
fn key_after(layout: &Layout, db: f32) -> MeterDraw {
    let mut m = Meter::default();
    m.feed([amp(db); 2], meter::floor_db(layout));
    MeterDraw::of(&m, true, layout)
}

/// Re-states `mono_track_at_w_minus_19` (A2P-02: the meter moved to the level side, the mono
/// track from x W − 19 to x 10, `mono_track_x`). The one track lies at x 10 … 18, 8 wide, on the
/// stereo tracks' rows 75 … H − 27 (611 rows at 712, 283 at 384), at every width.
#[test]
fn mono_track_at_x_10() {
    assert_eq!(
        product(BIG).meter_mono_track(),
        rect(10.0, 75.0, 8.0, 611.0)
    );
    assert_eq!(
        product(SMALL).meter_mono_track(),
        rect(10.0, 75.0, 8.0, 283.0)
    );
    for size in [BIG, SMALL] {
        let l = product(size);
        let [left, _] = l.meter_tracks();
        let mono = l.meter_mono_track();
        assert_eq!(
            (mono.y, mono.height),
            (left.y, left.height),
            "{size:?} rows"
        );
        assert_eq!(mono.width, 8.0);
    }
}

/// Re-states `mono_one_lit_part_one_hold_mark` (A2P-02 R3: the meter moved to the level side and
/// lost its press strip). One channel: one lit part and one hold mark, both on the one
/// track (x 10 … 18), the lit part from the level's row down to the track's end; the second
/// track's parts are not drawn. The groove is the stereo groove (x 4 … 25), which takes no press.
#[test]
fn level_side_mono_one_lit_part_one_hold_mark() {
    for size in [BIG, SMALL] {
        let l = product(size);
        let h = size.height;
        let stereo = key_after(&l, -6.0);
        let mono = stereo.with_channels(1);
        assert!(mono.mono);
        assert_eq!(mono.bars, [stereo.bars[0], None]);
        assert_eq!(mono.holds, [stereo.holds[0], None]);
        assert_eq!(mono.readout, stereo.readout, "the one channel's peak");
        assert_eq!(readout_text(mono.readout), "-6.0");
        let parts = meter_parts(&l, &mono);
        let stereo_parts = meter_parts(&l, &stereo);
        assert_eq!(parts[GROOVE_PART], stereo_parts[GROOVE_PART], "{size:?}");
        assert_eq!(
            parts[GROOVE_PART].map(|p| p.rect),
            Some(rect(4.0, 75.0, 21.0, h - 101.0))
        );
        let bar = parts[1].expect("the lit part");
        let row = mono.bars[0].expect("a level row") as f32;
        assert_eq!(bar.rect, rect(10.0, row, 8.0, h - 26.0 - row));
        let hold = parts[3].expect("the hold mark");
        assert_eq!((hold.rect.x, hold.rect.width), (10.0, 8.0));
        assert_eq!(hold.colour, theme::palette().meter_hold);
        assert_eq!(parts[2], None, "no second lit part");
        assert_eq!(parts[4], None, "no second hold mark");
        for x in [4.0, 14.0, 24.0] {
            let p = crate::graph::geometry::Point::new(x, 200.0);
            assert!(
                !crate::graph::geometry::over_control(&l, p),
                "{size:?}: the groove takes no press at x {x}"
            );
        }
    }
}

/// An over turns the one hold mark to its over state; still one mark.
#[test]
fn mono_over_turns_the_one_mark() {
    let l = product(BIG);
    let mono = key_after(&l, 0.5).with_channels(1);
    assert_eq!(mono.overs, [true, false]);
    assert!(mono.warning());
    let parts = meter_parts(&l, &mono);
    let mark = parts[3].expect("the hold mark");
    assert_eq!(mark.colour, theme::palette().meter_clip);
    assert_eq!(mark.rect.x, 10.0);
    assert_eq!(parts[4], None);
}

/// Two channels (and any count but one) leave the key as it is, so stereo draws exactly as
/// before; metering off stays off and draws nothing on mono either.
#[test]
fn stereo_and_off_keys_are_unchanged() {
    let l = product(BIG);
    let stereo = key_after(&l, 0.5);
    assert!(!stereo.mono);
    for n in [0, 2, 3] {
        assert_eq!(stereo.with_channels(n), stereo, "{n} channels");
    }
    let off = MeterDraw::of(&Meter::default(), false, &l);
    assert_eq!(off.with_channels(1), off);
    assert!(
        meter_parts(&l, &off.with_channels(1))
            .iter()
            .all(Option::is_none)
    );
}

/// The scene `output-meter-mono` is repeatable and draws what it says: the one track's bar at
/// −6 dB (row 92 from the plot's top at 712 px, Range 90 — `output-meter-falling`'s L row), its
/// hold mark at +0.5 dB on the first inner row 51 in its over state, the readout "+0.5" warned.
#[test]
fn output_meter_mono_scene_draws_one_track() {
    // At the 1187 × 712 window, where the rows were read (the scene renders at the default
    // window, and its app is told the scene's size).
    let scene = crate::scenes::Scene {
        size: crate::scenes::REFERENCE_SIZE,
        ..crate::scenes::output_meter_mono()
    };
    let (a, b) = (scene.app(), scene.app());
    let key = a.meter_draw();
    assert_eq!(key, b.meter_draw(), "two builds, one key");
    let range = scene.state.snapshot.display_range;
    let plot = Layout::new(scene.size, scene.regions, range, FreqView::full()).plot();
    let row = |r: i32| Some(plot.y as i32 + r);
    assert!(key.mono && !key.off);
    assert_eq!(key.bars, [row(92), None]);
    assert_eq!(key.holds, [row(51), None]);
    assert_eq!(key.overs, [true, false]);
    assert!(key.warning());
    assert_eq!(readout_text(key.readout), "+0.5");
}

/// The app's key follows the backend's count: a fresh mock (no channel information) is stereo;
/// a re-activation to mono shows in the next frame's key, and back to stereo in the one after.
#[test]
fn app_key_follows_the_channel_count() {
    let backend = MockBackend::new(EqSnapshot::default());
    let app = SauceApp::with_regions(Arc::new(backend.clone()), &Regions::PRODUCT);
    assert!(!app.meter_draw().mono, "no channel information: stereo");
    backend.set_output_channels(1);
    assert!(app.meter_draw().mono, "mono on the next frame");
    backend.set_output_channels(2);
    assert!(!app.meter_draw().mono, "stereo again");
}

/// A mono key draws its slot 0 alone — a key built by hand with
/// `mono: true` and slot 1 filled still gives one lit part and one hold mark, on the one track.
#[test]
fn mono_key_never_draws_slot_1() {
    let l = product(BIG);
    let mut mono = key_after(&l, 0.5).with_channels(1);
    mono.bars[1] = mono.bars[0];
    mono.holds[1] = mono.holds[0];
    mono.overs[1] = true;
    let parts = meter_parts(&l, &mono);
    assert_eq!(parts[1].map(|p| p.rect.x), Some(10.0));
    assert_eq!(parts[3].map(|p| p.rect.x), Some(10.0));
    assert_eq!(parts[2], None, "slot 1's lit part is not drawn");
    assert_eq!(parts[4], None, "slot 1's hold mark is not drawn");
}

/// Checked on the drawn frame: `output-meter-mono`'s used band (Bell 1 kHz
/// 0 dB) puts the flat curves across the meter's rows on the 0 dB row and the rows either side
/// (rows 278 … 280 at the scene's 1312 × 668, the 0 dB row 279; read in its render at 17 Hz,
/// x 99, between the 15 and 20 Hz lines and right of the analyzer labels); over those rows every column of the groove x 4 … 24 (the one track
/// x 10 … 17 and the stereo gap's column 14 inside it) shows what it shows 8 rows lower, where
/// no curve passes: no curve pixel through the one track or the groove. The places come through
/// the layout. Replaces `review_c2_no_curve_column_through_the_mono_track` (retired; it read the
/// groove on the right).
#[cfg(feature = "render")]
#[test]
fn no_curve_column_through_the_mono_track_on_the_level_side() {
    crate::theme::load_fonts();
    let scene = crate::scenes::output_meter_mono();
    let l = Layout::new(
        scene.size,
        scene.regions,
        scene.state.snapshot.display_range,
        FreqView::full(),
    );
    let groove = crate::graph::draw::scales::meter_groove(&l);
    let (x0, x1) = (groove.x as u32, (groove.x + groove.width) as u32 - 1);
    let (y0, y1) = (groove.y as u32, (groove.y + groove.height) as u32 - 1);
    assert_eq!((x0, x1), (4, 24), "A2P-02's groove columns");
    let zero = l.y_of_db(0.0) as u32;
    assert_eq!(zero, 279, "the 0 dB row at 1312 × 668");
    let image = crate::scenes::render::render(&scene).expect("render");
    assert_eq!((image.width, image.height), (1312, 668));
    let px = |x: u32, y: u32| {
        let i = ((y * image.width + x) * 4) as usize;
        [image.rgba[i], image.rgba[i + 1], image.rgba[i + 2]]
    };
    let probe = l.x_of_freq(17.0) as u32;
    let curve_rows: Vec<u32> = (y0..y1).filter(|&y| px(probe, y)[0] > 200).collect();
    assert_eq!(
        curve_rows,
        [zero - 1, zero, zero + 1],
        "the 0 dB curves cross at x {probe}"
    );
    for y in curve_rows {
        for x in x0..=x1 {
            assert_eq!(px(x, y), px(x, y + 8), "curve pixel at ({x}, {y})");
        }
    }
}
