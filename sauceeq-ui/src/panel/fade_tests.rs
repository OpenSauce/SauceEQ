//! The band controls' hold and fades by event sequences on an `EqState`, at fixed `t0 + Duration`
//! frames (one `t0` per test). The times are the design's (the constants' doc comments): after a
//! deselecting release the block is full at 514 ms after its first frame, 0.5 at 615 ms and gone
//! at 715 ms; after a creating double-click nothing at 59 ms, 0.5 at 160 ms, full at 260 ms.

use std::time::{Duration, Instant};

use sauceeq_dsp::band::{BandId, BandParams};

use super::*;

fn at(t0: Instant, ms: u64) -> Instant {
    t0 + Duration::from_millis(ms)
}

fn id(i: u8) -> BandId {
    BandId::new(i).expect("id")
}

fn near(got: f32, want: f32) -> bool {
    (got - want).abs() < 1e-4
}

/// Bands 1 – 3 (1, 2 and 4 kHz Bells); band 1 selected.
fn eq3() -> EqState {
    let mut eq = EqState::default();
    for (i, hz) in [1000.0, 2000.0, 4000.0].into_iter().enumerate() {
        eq.snapshot.bands[i].used = true;
        eq.snapshot.bands[i].params = BandParams {
            freq_hz: hz,
            ..BandParams::default()
        };
    }
    eq.select_only(id(0));
    eq
}

const DESELECT: Input = Input::LeftRelease { deselect: true };

/// Band 1 selected and observed, then a background click: its press (nothing changes) and its
/// release, which empties the selection.
fn deselected() -> (EqState, BlockFade) {
    let mut eq = eq3();
    let mut f = BlockFade::default();
    f.observe(&eq, Input::Pointer, false);
    f.observe(&eq, Input::LeftPress, false);
    assert_eq!(f.value(&eq), 1.0, "held press: shown");
    eq.clear_selection();
    f.observe(&eq, DESELECT, false);
    (eq, f)
}

#[test]
fn a_deselecting_click_holds_then_fades_out() {
    let t0 = Instant::now();
    let (eq, mut f) = deselected();
    assert_eq!(f.value(&eq), 1.0, "the release: held, full");
    assert!(f.animating(), "the hold ticks");
    assert!(!f.live(&eq), "held: drawn only");
    assert_eq!(f.model(&eq).map(|m| m.band), Some(id(0)), "band 1's block");
    for (ms, want) in [(0, 1.0), (514, 1.0), (515, 1.0), (615, 0.5), (714, 0.005)] {
        f.tick(at(t0, ms));
        let k = f.value(&eq);
        assert!(near(k, want), "{ms} ms: {k} want {want}");
        assert!(f.animating(), "{ms} ms");
        assert!(f.model(&eq).is_some(), "{ms} ms: drawn");
        assert!(!f.live(&eq), "{ms} ms: drawn only");
    }
    f.tick(at(t0, 715));
    assert_eq!(f.value(&eq), 0.0, "715 ms: gone");
    assert!(f.model(&eq).is_none(), "715 ms: no block");
    assert!(!f.animating(), "gone: no frames");
}

#[test]
fn the_leaving_block_reads_the_current_state() {
    let t0 = Instant::now();
    let (mut eq, mut f) = deselected();
    f.tick(t0);
    eq.snapshot.bands[0].params.gain_db = 4.5;
    f.observe(&eq, Input::Other, false);
    let m = f.model(&eq).expect("held");
    assert_eq!(
        m.shown.gain_db, 4.5,
        "a value changed during the hold shows at once"
    );
    // Several bands: the several-bands content, kept until gone.
    let mut eq = eq3();
    eq.toggle_select(id(2));
    let mut f = BlockFade::default();
    f.observe(&eq, Input::LeftPress, false);
    eq.clear_selection();
    f.observe(&eq, DESELECT, false);
    f.tick(t0);
    f.tick(at(t0, 615));
    let m = f.model(&eq).expect("fading");
    assert!(m.multi, "the several-bands content");
    assert_eq!(m.band, id(0), "the shown band");
    let mean = (1000f64.log10() + 4000f64.log10()) / 2.0;
    assert!(
        (m.mean_hz - 10f64.powf(mean)).abs() < 1e-6,
        "the kept set's mean"
    );
}

#[test]
fn a_selection_during_the_hold_or_the_fade_shows_at_once() {
    let t0 = Instant::now();
    for ms in [300, 615] {
        let (mut eq, mut f) = deselected();
        f.tick(t0);
        f.tick(at(t0, ms));
        eq.select_only(id(1));
        f.observe(&eq, Input::LeftPress, false);
        assert_eq!(f.value(&eq), 1.0, "{ms} ms: the new selection full at once");
        assert_eq!(
            f.model(&eq).map(|m| m.band),
            Some(id(1)),
            "{ms} ms: its content"
        );
        assert!(f.live(&eq), "{ms} ms: live");
        assert!(!f.animating(), "{ms} ms: no fade runs");
    }
}

#[test]
fn a_band_deleted_during_the_hold_goes_at_once() {
    let t0 = Instant::now();
    let (mut eq, mut f) = deselected();
    f.tick(t0);
    f.tick(at(t0, 200));
    eq.delete_bands(&[id(0)]);
    f.observe(&eq, Input::Other, false);
    assert_eq!(f.value(&eq), 0.0, "gone at once");
    assert!(f.model(&eq).is_none());
    assert!(!f.animating());
    // Unobserved (a draw before the update's observation): gone too.
    let (mut eq, f) = deselected();
    eq.delete_bands(&[id(0)]);
    assert_eq!((f.value(&eq), f.model(&eq)), (0.0, None));
}

#[test]
fn the_other_ways_the_block_goes_are_at_once() {
    // A right press off any band, Delete / Undo / A/B / a preset (no pointer input), a left press
    // that does not end in a deselecting release.
    for input in [
        Input::RightPress,
        Input::Pointer,
        Input::Other,
        Input::Leave,
        Input::LeftRelease { deselect: false },
    ] {
        let mut eq = eq3();
        let mut f = BlockFade::default();
        f.observe(&eq, Input::Pointer, false);
        eq.clear_selection();
        f.observe(&eq, input, false);
        assert_eq!(f.value(&eq), 0.0, "{input:?}: gone at once");
        assert!(f.model(&eq).is_none(), "{input:?}");
        assert!(!f.animating(), "{input:?}: no frames");
    }
}

#[test]
fn a_press_on_the_summed_curve_holds_from_its_release() {
    let t0 = Instant::now();
    let mut eq = eq3();
    let mut f = BlockFade::default();
    f.observe(&eq, Input::Pointer, false);
    eq.clear_selection();
    f.observe(&eq, Input::LeftPress, false);
    assert_eq!(f.value(&eq), 1.0, "held press: full");
    assert!(!f.animating(), "nothing ticks while held");
    assert!(!f.live(&eq), "drawn only");
    f.observe(&eq, Input::LeftRelease { deselect: false }, false);
    assert!(f.animating(), "the release starts the hold");
    f.tick(t0);
    f.tick(at(t0, 615));
    assert!(near(f.value(&eq), 0.5), "615 ms after the release");
}

/// A double-click on the background with nothing selected: its first click adds a band
/// unselected (on its release), its second press selects it.
#[test]
fn a_creating_double_click_fades_the_block_in() {
    let t0 = Instant::now();
    let mut eq = eq3();
    eq.clear_selection();
    let mut f = BlockFade::default();
    f.observe(&eq, Input::Pointer, false);
    f.observe(&eq, Input::LeftPress, false);
    let new = eq.create_band_with(BandParams::default(), Default::default());
    let new = new.expect("created");
    f.observe(&eq, Input::LeftRelease { deselect: false }, false);
    assert_eq!(f.value(&eq), 0.0, "unselected: no block");
    eq.select_only(new);
    f.observe(&eq, Input::LeftPress, true);
    assert!(f.live(&eq), "arriving: live");
    assert!(f.animating(), "the wait ticks");
    assert_eq!(f.value(&eq), 0.0, "nothing before the first frame");
    for (ms, want) in [(0, 0.0), (59, 0.0), (160, 0.5), (259, 0.995)] {
        f.tick(at(t0, ms));
        let k = f.value(&eq);
        assert!(near(k, want), "{ms} ms: {k} want {want}");
        assert!(f.live(&eq), "{ms} ms: live");
    }
    f.observe(&eq, Input::LeftRelease { deselect: false }, false);
    assert!(f.animating(), "the second release keeps the arrival");
    f.tick(at(t0, 260));
    assert_eq!(f.value(&eq), 1.0, "260 ms: full");
    assert!(!f.animating(), "full: no frames");
}

/// A double-click whose first click deselected (the hold starts) and whose second press creates
/// the band, selected: the old block goes in that frame and the new one arrives.
#[test]
fn a_double_click_creating_on_its_second_press_fades_in() {
    let t0 = Instant::now();
    let (mut eq, mut f) = deselected();
    f.tick(t0);
    let new = eq.create_band_with(BandParams::default(), Default::default());
    eq.select_only(new.expect("created"));
    f.observe(&eq, Input::LeftPress, true);
    assert_eq!(f.model(&eq).map(|m| m.band), new, "the new band's block");
    for (ms, want) in [(0, 0.0), (59, 0.0), (160, 0.5), (260, 1.0)] {
        f.tick(at(t0, 100 + ms));
        let k = f.value(&eq);
        assert!(near(k, want), "{ms} ms: {k} want {want}");
    }
}

#[test]
fn a_ctrl_click_creation_and_other_selections_show_at_once() {
    // Ctrl+click: created and selected on the release.
    let mut eq = eq3();
    eq.clear_selection();
    let mut f = BlockFade::default();
    f.observe(&eq, Input::LeftPress, false);
    let new = eq.create_band_with(BandParams::default(), Default::default());
    eq.select_only(new.expect("created"));
    f.observe(&eq, Input::LeftRelease { deselect: false }, false);
    assert_eq!(f.value(&eq), 1.0, "Ctrl+click: at once");
    assert!(!f.animating());
    // A double-click's second press on an existing band (its first press selected it).
    let mut eq = eq3();
    eq.clear_selection();
    let mut f = BlockFade::default();
    f.observe(&eq, Input::Pointer, false);
    eq.select_only(id(1));
    f.observe(&eq, Input::LeftPress, false);
    f.observe(&eq, Input::LeftRelease { deselect: false }, false);
    f.observe(&eq, Input::LeftPress, true);
    assert_eq!(f.value(&eq), 1.0, "an existing band: at once");
    // A click on a dot with nothing selected.
    let mut eq = eq3();
    eq.clear_selection();
    let mut f = BlockFade::default();
    f.observe(&eq, Input::Pointer, false);
    eq.select_only(id(2));
    f.observe(&eq, Input::LeftPress, false);
    assert_eq!(f.value(&eq), 1.0, "a dot click: at once");
    assert!(!f.animating());
}

#[test]
fn settle_ends_a_hold_and_an_arrival() {
    let (eq, mut f) = deselected();
    f.settle();
    assert_eq!(
        (f.value(&eq), f.animating()),
        (0.0, false),
        "the hold: gone"
    );
    let mut eq = eq3();
    eq.clear_selection();
    let mut f = BlockFade::default();
    f.observe(&eq, Input::Pointer, false);
    let new = eq.create_band_with(BandParams::default(), Default::default());
    eq.select_only(new.expect("created"));
    f.observe(&eq, Input::LeftPress, true);
    f.settle();
    assert_eq!(
        (f.value(&eq), f.animating()),
        (1.0, false),
        "the arrival: full"
    );
}

#[test]
fn a_selection_the_machine_has_not_observed_shows_full_and_live() {
    let eq = eq3();
    let f = BlockFade::default();
    assert_eq!(f.value(&eq), 1.0);
    assert!(f.live(&eq));
    assert_eq!(f.model(&eq), super::super::Model::of(&eq));
}

#[test]
fn ink_scales_every_alpha_by_the_fade_value_in_effect() {
    let c = crate::chrome::draw::alpha(crate::theme::palette().ink, 0.8);
    assert_eq!(ink(c), c, "outside a draw: unchanged");
    drawn_at(0.5, || {
        let got = ink(c);
        assert_eq!((got.r, got.g, got.b), (c.r, c.g, c.b), "the colour kept");
        assert!(near(got.a, 0.4), "alpha × 0.5: {}", got.a);
        drawn_at(0.25, || assert!(near(ink(c).a, 0.2)));
        assert!(near(ink(c).a, 0.4), "the inner scope put back");
    });
    assert_eq!(ink(c), c, "put back after the draw");
    assert_eq!(faded(c, 1.0), c, "at 1 exactly unchanged");
    assert_eq!(faded(c, 0.0).a, 0.0);
}

/// A right press off any band during the hold (514 ms: full) or the fade-out (615 ms: 0.5), and
/// while the press that cleared the selection is held: the block goes at once, no frames.
#[test]
fn a_right_press_during_the_hold_or_the_fade_ends_the_block() {
    let t0 = Instant::now();
    for ms in [None, Some(514), Some(615)] {
        let mut eq = eq3();
        let mut f = BlockFade::default();
        f.observe(&eq, Input::Pointer, false);
        eq.clear_selection();
        match ms {
            None => f.observe(&eq, Input::LeftPress, false),
            Some(ms) => {
                f.observe(&eq, Input::LeftRelease { deselect: true }, false);
                f.tick(t0);
                f.tick(t0 + Duration::from_millis(ms));
            }
        }
        assert!(f.value(&eq) > 0.0, "{ms:?}: shown before the press");
        f.observe(&eq, Input::RightPress, false);
        assert_eq!(f.value(&eq), 0.0, "{ms:?}: gone at once");
        assert!(f.model(&eq).is_none(), "{ms:?}");
        assert!(!f.animating(), "{ms:?}: no frames");
    }
}

/// `rgb` in 0 … 255 at alpha `a`.
fn c8(rgb: [f32; 3], a: f32) -> Color {
    Color::from_rgba(rgb[0] / 255.0, rgb[1] / 255.0, rgb[2] / 255.0, a)
}

/// `got` is the opaque `want` (0 … 255 per channel) within 0.01 of a level.
fn is_rgb(got: Color, want: [f32; 3], what: &str) {
    let got8 = [got.r, got.g, got.b].map(|v| v * 255.0);
    let off = (0..3)
        .map(|i| (got8[i] - want[i]).abs())
        .fold(0.0, f32::max);
    assert!(
        off < 0.01 && got.a == 1.0,
        "{what}: {got8:?} a {} want {want:?}",
        got.a
    );
}

/// The solid ink (85a, the spec's test 1) is the one-layer colour, by hand from the numbers:
/// an opaque ink (200, 100, 50) over the ground (10, 10, 10) at t 0.5 is (105, 55, 30) and at
/// t 0.25 (57.5, 32.5, 20), α 1; at t 1 and above the ink itself, at t 0 and below transparent;
/// an ink at α 0.6 over the pad (40, 60, 80) is (136, 84, 62) at rest, so at t 0.5 (73, 47, 36);
/// `solid_ink` inside a draw at 0.5 is over the plot ground, dark #0B0B0B.
#[test]
fn solid_is_the_one_layer_colour() {
    let (ink, ground) = (c8([200.0, 100.0, 50.0], 1.0), c8([10.0, 10.0, 10.0], 1.0));
    is_rgb(solid(ink, &[], ground, 0.5), [105.0, 55.0, 30.0], "t 0.5");
    is_rgb(solid(ink, &[], ground, 0.25), [57.5, 32.5, 20.0], "t 0.25");
    let pad = c8([40.0, 60.0, 80.0], 1.0);
    is_rgb(
        solid(ink, &[pad], ground, 0.5),
        [105.0, 55.0, 30.0],
        "opaque: no pad",
    );
    for t in [1.0, 1.5] {
        assert_eq!(solid(ink, &[pad], ground, t), ink, "t {t}: the ink itself");
    }
    for t in [0.0, -1.0] {
        assert_eq!(solid(ink, &[pad], ground, t).a, 0.0, "t {t}: nothing drawn");
    }
    let thin = c8([200.0, 100.0, 50.0], 0.6);
    is_rgb(
        solid(thin, &[pad], ground, 0.5),
        [73.0, 47.0, 36.0],
        "α 0.6 on its pad",
    );
    // Two pads, the lower one covered by the opaque upper one: only the upper counts.
    let lower = c8([250.0, 0.0, 0.0], 1.0);
    is_rgb(
        solid(thin, &[lower, pad], ground, 0.5),
        [73.0, 47.0, 36.0],
        "bottom first",
    );
    // Over the plot ground: dark #0B0B0B (the default palette; light: `fade_ink_tests`).
    drawn_at(0.5, || {
        let want = [0, 1, 2].map(|i| 0.5 * [200.0, 100.0, 50.0][i] + 0.5 * 11.0);
        is_rgb(solid_ink(ink, &[pad]), want, "solid_ink");
        is_rgb(solid_at(ink, &[pad], 0.5), want, "solid_at");
    });
    assert_eq!(solid_ink(ink, &[pad]), ink, "outside a draw, unchanged");
}
