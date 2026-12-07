//! The solo picture through the whole app with real iced events:
//! 🎧 held on a band's parameter box puts the picture on in the next frame, its
//! release takes it off, and a host frequency change while held moves the region. The bands are
//! `solo-bell-1k`'s (B1 Bell 1 kHz +6 dB Q1, B2 Bell 200 Hz −4 dB, B3 High Shelf 8 kHz +3 dB),
//! nothing selected; the 🎧 cell comes from `param_display`'s own layout ([`box_cell_span`]),
//! and the pointer stands on that cell ([`solo_point`]), moved onto the moved cell before the release.
//!
//! Columns at the reference window (1 kHz at x 664.43, 324.17 px per decade): B1 at 1 kHz is
//! heard over 517.638–1931.852 Hz → lines on columns 572 and 757; moved to 2 kHz, over
//! 1035.276–3863.703 Hz → columns 669 and 855. Row 460 is plain background in every column read
//! here (no curve, fill, grid line, box or panel) but the two decade lines form V reads (100 Hz
//! and 1 kHz, columns 340 and 664), so with no solo picture two of its plain pixels match.

use super::{Px, Rig, SOLO, box_cell, box_cell_span, rgb};
use crate::app::Message;
use crate::backend::{BandParam, ParamId, ParamValue};
use crate::graph::draw::Bands;
use crate::graph::draw::grid::line_pixel;
use crate::graph::draw::solo::Solo;
use sauceeq_dsp::band::BandParams;

/// The pixel centre in the middle of `band`'s 🎧 cell, from the rig's own layout
/// (`param_display`'s, [`box_cell_span`]). The box follows its band, and a pointer a host move
/// leaves outside the box is handed back to the display at the release, so each test
/// moves the pointer onto the moved 🎧 well before its release (the orchestrator's
/// ruling): nothing here needs the cell to overlap the moved box.
fn solo_point(rig: &Rig, band: &BandParams) -> (f32, f32) {
    let cell = box_cell_span(rig, band, SOLO);
    let (lo, hi) = cell.x;
    let y = ((cell.y.0 + cell.y.1) / 2.0).floor();
    (((lo + hi) / 2.0).floor() + 0.5, y + 0.5)
}

/// A background row clear of the curves, the box and the panel: the −9.95 dB row (460 at the
/// reference) on `rig`'s layout.
fn row(rig: &Rig) -> u32 {
    rig.layout().y_of_db(-9.95).round() as u32
}

/// The window column `dx` px right of the plot's left edge.
fn column(rig: &Rig, dx: u32) -> u32 {
    rig.layout().plot_left() as u32 + dx
}

/// Rec. 601 luma of pixel `p`.
fn luma(img: &[u8], p: Px) -> f64 {
    let [r, g, b] = rgb(img, p).map(f64::from);
    0.299 * r + 0.587 * g + 0.114 * b
}

/// The solo picture the app's state gives the display (`graph::view`'s bands).
fn picture(rig: &Rig) -> Option<Solo> {
    let state = rig.app.state();
    Solo::of(&Bands::new(&state.snapshot, &state.selection))
}

/// The column of a region's edge at `hz` on `rig`'s layout (form L's k):
/// ⌊`x_of_freq(hz)`⌋.
fn edge_column(rig: &Rig, hz: f64) -> u32 {
    rig.layout().x_of_freq(hz).floor() as u32
}

/// The columns of the low and high edge of the region the model's solo picture has now
/// ([`picture`], [`edge_column`]).
fn edge_columns(rig: &Rig) -> [u32; 2] {
    let region = picture(rig).expect("soloed").region;
    [region.low_hz, region.high_hz].map(|hz| edge_column(rig, hz.expect("both edges")))
}

/// The column the decade grid line at `hz` lights on `rig`'s layout
/// (`Layout::vertical_lines`; a line lights `x.round()`).
fn decade_column(rig: &Rig, hz: f64) -> u32 {
    let line = rig
        .layout()
        .vertical_lines()
        .find(|l| (l.freq_hz - hz).abs() < 1e-6 && l.weight > 1.0)
        .expect("a decade line in the plot");
    line.x.round() as u32
}

/// Form L: a solo boundary line near column `k` on `row` — some column of
/// k − 1 … k + 1 is lighter in `img` than in `reference` (the same pointer, no solo picture)
/// by more than 2.
fn line_near(img: &[u8], reference: &[u8], row: u32, k: u32) -> bool {
    (k - 1..=k + 1).any(|c| luma(img, (c, row)) > luma(reference, (c, row)) + 2.0)
}

/// Form V's two Δ for the content pixel `p` and the bare ground pixel `g` of the
/// same row: luma(p) − luma(g) in `on`, then in `off`.
fn deltas(on: &[u8], off: &[u8], p: Px, g: Px) -> (f64, f64) {
    let delta = |img: &[u8]| luma(img, p) - luma(img, g);
    (delta(on), delta(off))
}

/// Solo through the app (b1-8): pointer on B1's 🎧 (frame A);
/// pressed → the next frame dims the content outside B1's region (the 100 Hz decade line
/// stands out less from the ground 4 columns to its left, and still stands out: form V), 700
/// is unchanged, and lines are drawn near the region's edge columns (form L against A, the
/// edges from the model's region); released → the frame is A again, bit for bit (Solo off: no
/// picture, no fade). Pressed again, the host moves B1 to 2 kHz → the region follows: lines
/// near its new edges, none near the old, the 1 kHz decade line (inside before) now dimmed
/// (form V against the held frame); released → nothing darkened, no lines. The look is
/// tested on its own.
#[test]
fn the_solo_picture_follows_the_headphones_through_the_app() {
    let mut rig = Rig::product_with(crate::scenes::solo_bell_1k_snapshot(false));
    let id = rig.app.state().used_bands()[0];
    let band = rig.app.state().snapshot.band(id).params;
    let on = rig.centre(&band);
    rig.move_to(on.0 as f32, on.1 as f32);
    let (x, y) = solo_point(&rig, &band);
    rig.move_to(x, y);
    let before = rig.frame();
    assert_eq!(picture(&rig), None);
    // Probe columns 600 and 700 (at the reference); form V's decade lines, each against the
    // ground 4 columns toward the plot's edge (both lie below the region they are read outside).
    let [c600, c700] = [600, 700].map(|dx| column(&rig, dx));
    let row = row(&rig);
    let [d100, d1k] = [100.0, 1000.0].map(|hz| decade_column(&rig, hz));
    let dimmed = |on: &[u8], off: &[u8], k: u32| {
        let (p, g) = ((k, row), (k - 4, row));
        let (d_on, d_off) = deltas(on, off, p, g);
        assert!(
            d_on.abs() < d_off.abs() - 1.0 && d_on.abs() >= 1.0,
            "line {p:?} against {g:?}: Δ {d_on:.1}, compared frame {d_off:.1}"
        );
    };

    rig.press();
    assert_eq!(picture(&rig).map(|s| s.index), Some(0), "B1 soloed");
    let held = rig.frame();
    let [lo, hi] = edge_columns(&rig);
    dimmed(&held, &before, d100);
    let c = c700;
    assert_eq!(rgb(&held, (c, row)), rgb(&before, (c, row)), "column {c}");
    assert!(
        line_near(&held, &before, row, lo) && line_near(&held, &before, row, hi),
        "lines near {lo} / {hi}"
    );

    rig.release();
    assert_eq!(picture(&rig), None, "released");
    let after = rig.frame();
    assert!(
        after == before,
        "released: the frame before the press, bit for bit"
    );

    rig.press();
    let freq = ParamId::Band(id, BandParam::Freq);
    assert!(rig.mock.host_set(freq, ParamValue::Float(2000.0)));
    rig.app.update(Message::HostChanged);
    let moved = picture(&rig).expect("still soloed");
    let low = moved.region.low_hz.unwrap_or(0.0);
    assert!((low / 1035.276 - 1.0).abs() < 1e-4, "{low} Hz");
    let followed = rig.frame();
    let [lo2, hi2] = edge_columns(&rig);
    assert!(
        line_near(&followed, &before, row, lo2) && line_near(&followed, &before, row, hi2),
        "lines near {lo2} / {hi2}"
    );
    assert!(
        !line_near(&followed, &before, row, lo) && !line_near(&followed, &before, row, hi),
        "old lines gone"
    );
    dimmed(&followed, &held, d1k);

    let now = rig.app.state().snapshot.band(id).params;
    let (mx, my) = box_cell(&rig, &now, SOLO);
    // The release first: a move while 🎧 is held sweeps the band (#37). Then the pointer goes
    // back onto the box, which moved with the band, so the frame draws it.
    rig.release();
    rig.move_to(mx, my);
    let off = rig.frame();
    assert_eq!(
        rgb(&off, (c600, row)),
        rgb(&off, (c700, row)),
        "nothing darkened"
    );
    assert!(
        !line_near(&off, &before, row, lo2) && !line_near(&off, &before, row, hi2),
        "no lines"
    );
    rig.mock.assert_bracketed();
}

/// The overlay arrives at once with the press on B1's 🎧 —
/// in the frame of the press each edge stands whole on its columns c − 1 and c
/// (`line_pixel(x_of_freq(hz))` of the model's region; `--band-1-line` (91, 140, 255), B1 being
/// band 1) and the 100 Hz decade line outside the range lies under the veil (`--c-plot`
/// (11, 11, 11) at `--op-solo-veil` 0.70: 0.30 · line + 0.70 · ground ± 1); it leaves at once —
/// the frame of the release is the frame before the press, bit for bit; pressed again, a host
/// move to 2 kHz moves the edges in the next frame, the old columns no longer the
/// edge's tone.
#[test]
fn solo_edges_move_at_once() {
    const LINE: [i32; 3] = [91, 140, 255];
    const PLOT: [i32; 3] = [11, 11, 11];
    let mut rig = Rig::product_with(crate::scenes::solo_bell_1k_snapshot(false));
    let id = rig.app.state().used_bands()[0];
    let band = rig.app.state().snapshot.band(id).params;
    let on = rig.centre(&band);
    rig.move_to(on.0 as f32, on.1 as f32);
    let (x, y) = solo_point(&rig, &band);
    rig.move_to(x, y);
    let before = rig.frame();
    let row = row(&rig);
    let d100 = decade_column(&rig, 100.0);
    let edges = |rig: &Rig| {
        let region = picture(rig).expect("soloed").region;
        [region.low_hz, region.high_hz]
            .map(|hz| line_pixel(rig.layout().x_of_freq(hz.expect("both edges"))) as u32)
    };

    rig.press();
    let held = rig.frame();
    let cs = edges(&rig);
    for c in cs {
        for x in [c - 1, c] {
            assert_eq!(rgb(&held, (x, row)), LINE, "the press: edge column {x}");
        }
    }
    let line = rgb(&before, (d100, row));
    assert_ne!(line, PLOT, "the 100 Hz line at {d100}");
    let want = line.map(|v| (f64::from(v) * 0.30 + 11.0 * 0.70).round() as i32);
    let got = rgb(&held, (d100, row));
    assert!(
        got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 1),
        "the press: the 100 Hz line {line:?} under the veil {got:?}, want {want:?}"
    );

    rig.release();
    assert!(
        rig.frame() == before,
        "the release: the frame before the press"
    );

    rig.press();
    let freq = ParamId::Band(id, BandParam::Freq);
    assert!(rig.mock.host_set(freq, ParamValue::Float(2000.0)));
    rig.app.update(Message::HostChanged);
    let followed = rig.frame();
    for c in edges(&rig) {
        for x in [c - 1, c] {
            assert_eq!(rgb(&followed, (x, row)), LINE, "moved: edge column {x}");
        }
    }
    for c in cs {
        for x in [c - 1, c] {
            assert_ne!(rgb(&followed, (x, row)), LINE, "moved: old column {x}");
        }
    }
    let now = rig.app.state().snapshot.band(id).params;
    let (mx, my) = box_cell(&rig, &now, SOLO);
    rig.move_to(mx, my);
    rig.release();
    rig.mock.assert_bracketed();
}
