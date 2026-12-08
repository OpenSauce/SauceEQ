//! Curve-drag creation through iced: real mouse events into the live widget
//! tree, `SauceApp::update` for every message, the frame drawn by the headless renderer.

use sauceeq_dsp::units::format::{format_frequency, format_gain};

use super::*;

// The traced create-drag at 1 kHz (VERIFIED): on the empty display at the 12 dB range,
// the pointer on the flat curve at (664, 276), pressed, moved to y 246 and y 216, released →
// Bell 998.31 Hz +3.24 dB Q 1.000, the only selection, its panel drawn; one undo state
// (INFERRED, H1); the backend holds what the app shows, every edit bracketed.
#[test]
fn a_curve_drag_creates_and_drags_through_the_app() {
    let mut rig = Rig::product();
    // On the flat curve at 1 kHz ((664, 276) at the reference), then 30 and 60 px up.
    let (x, y) = rig.spot(1000.0, 0.0);
    rig.move_to(x, y);
    let before = rig.frame();
    rig.press();
    assert!(
        rig.app.state().used_bands().is_empty(),
        "the press creates nothing"
    );
    assert!(rig.mock.calls().is_empty());
    rig.move_to(x, y - 30.0);
    assert_eq!(
        rig.app.state().used_bands().len(),
        1,
        "held: the band exists"
    );
    rig.move_to(x, y - 60.0);
    rig.release();

    let band = rig.only();
    let id = rig.app.state().used_bands()[0];
    let readout = (format_frequency(band.freq_hz), format_gain(band.gain_db));
    let want = ("998.31 Hz".to_owned(), "+3.24 dB".to_owned());
    assert_eq!((band.shape, readout), (Shape::Bell, want), "{band:?}");
    assert_eq!(band.q, 1.0);
    assert_eq!(
        rig.app.state().selection.bands(),
        &[id],
        "the only selection"
    );
    let shown = crate::panel::Model::of(rig.app.state()).map(|m| m.band);
    assert_eq!(shown, Some(id), "the panel shows it");
    assert_eq!(rig.app.state().undo.past.len(), 1, "one undo state");
    rig.mock.assert_bracketed();
    assert_eq!(rig.mock.snapshot(), rig.app.state().snapshot);

    let after = rig.frame();
    // The panel of a band at 1 kHz spans its border columns, 444…884 at the reference
    // (`a_click_on_the_background_hides_the_panel`); the empty display has nothing there.
    let left = panel_origin(&rig).x as u32;
    let n = changed_in(&before, &after, left..=left + 440);
    assert!(n >= 30_000, "panel not drawn: {n} px");
    let at = rig.centre(&band);
    let n = node_pixels(&after, at);
    assert!(n >= 20, "node: {n} node pixels at {at:?} (≥ 20)");
}

/// A pixel inside `band`'s own area, clear of its dot, its curve and the 0 dB line: at its
/// frequency, a third of its gain above 0 dB (the window's pixel under that canvas point).
fn in_fill(rig: &Rig, band: &BandParams) -> Px {
    let l = rig.layout();
    let (x, y) = (l.x_of_freq(band.freq_hz), l.y_of_db(band.gain_db / 3.0));
    (x.floor() as u32, y.floor() as u32)
}

/// `ground` under `colour` at α `a`, rounded to 8 bits (one source-over step).
fn over(ground: [i32; 3], colour: iced::Color, a: f32) -> [i32; 3] {
    let c = rgb(&colour.into_rgba8(), (0, 0));
    let mix = |g: i32, p: i32| (g as f32 + (p - g) as f32 * a).round() as i32;
    [0, 1, 2].map(|i| mix(ground[i], c[i]))
}

/// The pixel `ground` under band `index`'s hover fill and then its selected fill (L5b,
/// in band order), the dark palette the rig draws in.
fn under_both_fills(ground: [i32; 3], index: usize) -> [i32; 3] {
    let palette = theme::palette();
    let pop = palette.band_pop(index);
    over(
        over(ground, pop, palette.fill_hover),
        pop,
        palette.fill_selected,
    )
}

/// Whether `a` and `b` differ by at most 2 levels on every channel.
fn near_2(a: [i32; 3], b: [i32; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() <= 2)
}

/// The held ring (dark): at (± 8, 0) and (0, − 8) from the dot's centre `c`, `--c-ink`
/// [242, 242, 242] ± 3 (`dots_product_tests::held_shows_through_the_app`).
fn held_ring(img: &[u8], c: Px) -> bool {
    let offsets = [(8, 0), (-8, 0), (0, -8)];
    offsets.into_iter().all(|(dx, dy)| {
        let p = (c.0.wrapping_add_signed(dx), c.1.wrapping_add_signed(dy));
        rgb(img, p).iter().all(|&v| (v - 242).abs() <= 3)
    })
}

// The drag's lines (without the mark) through the app, as measured:
// the product sets
// `Display::drawn_out` from the machine (`Interaction::drawing_out`). A curve drag from the flat
// curve at 1 kHz, 30 then 60 px up: on each frame while the button is held, inside the new band's
// area the pixel is the empty display's under the band's hover fill and selected fill (± 2) and
// its dot is in the held form; on the frame after the release the same fills, the dot no longer
// held.
#[test]
fn a_curve_drag_shows_the_fill_during_the_hold_through_the_app() {
    let empty = Rig::product().frame();
    let mut rig = Rig::product();
    let (x, y) = rig.spot(1000.0, 0.0);
    rig.move_to(x, y);
    rig.press();
    for dy in [30.0, 60.0] {
        rig.move_to(x, y - dy);
        // The hover fill's arrival run out (`graph::fades`).
        crate::graph::fades_product_tests::run_out(&mut rig.app);
        let frame = rig.frame();
        let band = rig.only();
        let p = in_fill(&rig, &band);
        let (got, want) = (rgb(&frame, p), under_both_fills(rgb(&empty, p), 0));
        assert!(
            near_2(got, want),
            "{dy} px up: the fills at {p:?}: {got:?}, want {want:?}"
        );
        let c = rig.centre(&band);
        assert!(held_ring(&frame, c), "{dy} px up: the held dot at {c:?}");
    }
    rig.release();
    let after = rig.frame();
    let band = rig.only();
    let p = in_fill(&rig, &band);
    let (got, want) = (rgb(&after, p), under_both_fills(rgb(&empty, p), 0));
    assert!(
        near_2(got, want),
        "released: the fills at {p:?}: {got:?}, want {want:?}"
    );
    let c = rig.centre(&band);
    assert!(!held_ring(&after, c), "released: the dot not held at {c:?}");
}

/// The held dot's box: ± this many px around the new dot's drawn centre, where the held
/// form (SauceEQ's own look; `held_ring` at 8 px) differs from the released dot's.
const HELD_DOT_REACH: u32 = 12;

/// A held creation drag from the summed curve at 1 kHz, 60 then 120 px up, on `rig`: the frame
/// during the hold, the band drawn out, the creation-shape mark's block in that frame
/// (the mark stays during the drag), and the frame after the release with the pointer resting on
/// the new dot (the dot follows the pointer).
fn held_creation(rig: &mut Rig) -> (Vec<u8>, sauceeq_dsp::band::BandId, iced::Rectangle, Vec<u8>) {
    let (x, y) = rig.spot(1000.0, 0.0);
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 60.0);
    rig.move_to(x, y - 120.0);
    // The hover fill's arrival run out (`graph::fades`).
    crate::graph::fades_product_tests::run_out(&mut rig.app);
    let hold = rig.frame();
    let before: Vec<_> = rig.app.state().used_bands();
    let id = *before.last().expect("the drawn-out band");
    let l = rig.layout();
    let display = crate::graph::Display {
        drawn_out: Some(id),
        ..crate::graph::display_of(rig.app.state())
    };
    let above = crate::graph::plot_layers::box_above(&display, &l);
    let mark = crate::graph::draw::preview::drag_mark(&l, &display.bands, Some(id), above)
        .expect("the creation-shape mark during the hold")
        .block;
    rig.release();
    let released = rig.frame();
    assert_eq!(
        rig.app.state().used_bands(),
        before,
        "the release adds none"
    );
    (hold, id, mark, released)
}

/// The pixels of the plot (the product layout's `Layout::plot`) at which `a` and `b` differ,
/// outside `masks`.
fn plot_differences(rig: &Rig, a: &[u8], b: &[u8], masks: &[iced::Rectangle]) -> Vec<Px> {
    let plot = rig.layout().plot();
    let (x0, x1) = (plot.x.ceil() as u32, (plot.x + plot.width).floor() as u32);
    let (y0, y1) = (plot.y.ceil() as u32, (plot.y + plot.height).floor() as u32);
    let masked = |(x, y): Px| {
        let p = Point::new(x as f32 + 0.5, y as f32 + 0.5);
        masks.iter().any(|m| m.contains(p))
    };
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&p| !masked(p) && rgb(a, p) != rgb(b, p))
        .collect()
}

/// The held dot's box around `band`'s drawn centre on `rig`.
fn held_dot_box(rig: &Rig, band: &BandParams) -> iced::Rectangle {
    let (cx, cy) = rig.centre(band);
    let r = HELD_DOT_REACH as f32;
    iced::Rectangle::new(
        Point::new(cx as f32 - r, cy as f32 - r),
        Size::new(2.0 * r + 1.0, 2.0 * r + 1.0),
    )
}

// Measured (the
// frames ≈ 1.3 s and 2.5 – 3.8 s into a held creation drag are pixel-identical to the frames after
// the release with the pointer still on the dot — from zero bands and from one selected band).
// Through the app, a creation drag at 1 kHz 120 px up, held: over the plot, the frame during the
// hold is the frame after the release pixel for pixel — the new band's fills, curve, hover box and
// everything else — but for the two parts SauceEQ draws on its own: the held dot's form (± 12 px
// around the dot) and the creation-shape mark (an addition). From one selected
// band (B1 Bell 50 Hz −4 dB, selected by a click on its dot), the earlier selection's ring and
// fill are gone in both frames: the release frame is, over the plot, the frame of a rig where B1
// was never selected and the new band is selected by a click on its dot with the pointer resting
// there.
#[test]
fn fix_e1b_fill_drawn_during_the_hold() {
    // From zero bands.
    let mut rig = Rig::product();
    let (hold, id, mark, released) = held_creation(&mut rig);
    let band = rig.app.state().snapshot.band(id).params;
    assert_eq!(
        rig.app.state().selection.bands(),
        &[id],
        "the only selection"
    );
    let dot = held_dot_box(&rig, &band);
    let differ = plot_differences(&rig, &hold, &released, &[dot, mark]);
    assert!(
        differ.is_empty(),
        "zero bands: {} px differ: {:?}",
        differ.len(),
        &differ[..differ.len().min(8)]
    );
    // The fill is in both (not a frame without one on each side): inside the band's area.
    let empty = Rig::product().frame();
    let p = in_fill(&rig, &band);
    let want = under_both_fills(rgb(&empty, p), id.index());
    assert!(
        near_2(rgb(&hold, p), want),
        "zero bands: the fills during the hold at {p:?}"
    );

    // From one selected band.
    let mut snapshot = EqSnapshot::default();
    let b1 = BandParams {
        freq_hz: 50.0,
        gain_db: -4.0,
        ..BandParams::default()
    };
    snapshot.bands[0] = BandSlot {
        used: true,
        params: b1,
        solo: false,
    };
    let mut rig = Rig::product_with(snapshot.clone());
    let (cx, cy) = rig.centre(&b1);
    click_dot(&mut rig, (cx as f32 + 0.5, cy as f32 + 0.5));
    let (hold, id, mark, released) = held_creation(&mut rig);
    assert_ne!(id.index(), 0, "a second band");
    let band = rig.app.state().snapshot.band(id).params;
    assert_eq!(
        rig.app.state().selection.bands(),
        &[id],
        "the only selection"
    );
    let dot = held_dot_box(&rig, &band);
    let differ = plot_differences(&rig, &hold, &released, &[dot, mark]);
    assert!(
        differ.is_empty(),
        "one selected band: {} px differ: {:?}",
        differ.len(),
        &differ[..differ.len().min(8)]
    );
    snapshot.bands[id.index()] = BandSlot {
        used: true,
        params: band,
        solo: false,
    };
    let mut never = Rig::product_with(snapshot);
    let (x, y) = rig.spot(1000.0, 0.0);
    never.move_to(x, y - 120.0);
    never.press();
    never.release();
    assert_eq!(
        never.app.state().selection.bands(),
        &[id],
        "the click selects it"
    );
    crate::graph::fades_product_tests::run_out(&mut never.app);
    let rest = never.frame();
    let differ = plot_differences(&rig, &released, &rest, &[]);
    assert!(
        differ.is_empty(),
        "the earlier selection gone: {} px differ: {:?}",
        differ.len(),
        &differ[..differ.len().min(8)]
    );
}

// The second case of the e1b revision: a drag of an existing band's dot draws nothing out
// (`Interaction::drawing_out` is `None`: the unit row
// `drawing_out_is_none_during_a_dot_drag_of_an_existing_band`), so its fills are drawn during the
// drag as before the part: a Bell 1 kHz +6 dB, its dot pressed and moved 20 px up — on the drag
// frame the dot is held and inside the band's area the pixel is the empty display's under its
// hover fill and selected fill (± 2), the same pixel as on the frame after the release.
#[test]
fn a_dot_drag_of_an_existing_band_keeps_its_fill_through_the_app() {
    let empty = Rig::product().frame();
    let (mut rig, _, (x, y)) = rig_with_bell_by(Rig::product_with, 6.0);
    rig.move_to(x, y);
    rig.press();
    rig.move_to(x, y - 20.0);
    // The hover fill's arrival run out (`graph::fades`).
    crate::graph::fades_product_tests::run_out(&mut rig.app);
    let drag = rig.frame();
    let band = rig.only();
    assert!(band.gain_db > 6.5, "dragged up: {band:?}");
    let p = in_fill(&rig, &band);
    let (got, want) = (rgb(&drag, p), under_both_fills(rgb(&empty, p), 0));
    assert!(
        near_2(got, want),
        "the drag: the fills at {p:?}: {got:?}, want {want:?}"
    );
    let c = rig.centre(&band);
    assert!(held_ring(&drag, c), "the drag: the held dot at {c:?}");
    rig.release();
    let after = rig.frame();
    assert_eq!(rgb(&after, p), got, "released: the same fills at {p:?}");
}
