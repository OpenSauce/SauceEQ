//! The grid slice's part d, "§5 at revision 4": the curves and fills at the
//! moments the motion clauses name, from real events through the product rig, and the
//! order of the band curves, the summed curve and the fills read where two of them cross.
//!
//! Every frame is the app's own (dark, its default mode; light is not reachable here without
//! `SauceApp::set_mode`, which writes the settings file). Every place comes from the rig's
//! layout. Expected opacities are the slice's literals (the fill table, dark column): selected
//! fill 0.28, hover layer 0.15, bypassed-and-selected fill 0.09, the hover layer under the
//! selected fill 0.388 = 1 − 0.85 · 0.72, under the bypassed one 0.227 = 1 − 0.85 · 0.91; a
//! bypassed and selected curve 2 px at 0.38, dashed 5 4 (drawn 7 on / 2 off, period 9 px). A
//! blended pixel is α · colour + (1 − α) · the same pixel without the blended element, ± 1
//! level a channel.

use iced::keyboard::{Event::ModifiersChanged, Modifiers};
use iced::{Color, Event};
use sauceeq_dsp::band::{BandParams, Shape, Slope};

use super::{Px, Rig, panel_button, panel_origin, rgb};
use crate::backend::{BandSlot, DisplayRange, EqSnapshot};
use crate::panel::PanelButton;
use crate::theme::{self, Mode};

/// A band of `shape` at `freq_hz`, `gain_db`, Q 0.71, 12 dB/oct.
fn band(shape: Shape, freq_hz: f64, gain_db: f64) -> BandParams {
    BandParams {
        shape,
        slope: Slope::DbPerOct(12.0),
        freq_hz,
        gain_db,
        q: 0.71,
        enabled: true,
    }
}

/// A High Shelf at `freq_hz`, `gain_db`.
fn shelf(freq_hz: f64, gain_db: f64) -> BandParams {
    band(Shape::HighShelf, freq_hz, gain_db)
}

/// B1 a High Shelf 200 Hz +7.5 dB, B2 a High Shelf 200 Hz −4.5 dB: above 5 kHz B1's curve is
/// flat at +7.5 dB, B2's at −4.5 dB and the summed curve at +3 dB, inside B1's fill — three
/// separate rows, none on a grid row of the 12 dB range.
fn pair() -> [BandParams; 2] {
    [shelf(200.0, 7.5), shelf(200.0, -4.5)]
}

/// B1 a Low Cut 1 kHz, B2 a Low Shelf 1 kHz +6 dB. Enabled, B1's curve falls below 1 kHz with
/// the summed curve 3 – 6 dB above it, and its fill runs from its curve to the plot's bottom;
/// bypassed, B1 is flat on 0 dB (a bypassed band's response) — its dashed curve
/// under the 0 dB line, its fill from 0 dB down — while below 150 Hz the summed curve and B2's
/// lie at +6 dB, clear of the 0 dB rows.
fn cut_pair() -> [BandParams; 2] {
    [
        band(Shape::LowCut, 1000.0, 0.0),
        band(Shape::LowShelf, 1000.0, 6.0),
    ]
}

/// `bands` used, at the 12 dB range, nothing selected.
fn snapshot(bands: &[BandParams]) -> EqSnapshot {
    let mut s = EqSnapshot {
        display_range: DisplayRange::Db12,
        ..EqSnapshot::default()
    };
    for (slot, &params) in s.bands.iter_mut().zip(bands) {
        let (used, solo) = (true, false);
        *slot = BandSlot { used, params, solo };
    }
    s
}

/// The product rig with `bands` at 12 dB and B1 selected alone.
fn selected(bands: &[BandParams]) -> Rig {
    let mut rig = Rig::product_with(snapshot(bands));
    let state = rig.app.state_mut();
    let b1 = state.used_bands()[0];
    state.select_only(b1);
    rig
}

/// The frame of the same layout without bands.
fn empty() -> Vec<u8> {
    Rig::product_with(snapshot(&[])).frame()
}

fn rgb_of(c: Color) -> [f64; 3] {
    [c.r, c.g, c.b].map(|v| f64::from(v) * 255.0)
}

/// `α · colour + (1 − α) · under`, per channel.
fn over(colour: Color, a: f64, under: [f64; 3]) -> [f64; 3] {
    let c = rgb_of(colour);
    [0, 1, 2].map(|i| a * c[i] + (1.0 - a) * under[i])
}

fn at(img: &[u8], p: Px) -> [f64; 3] {
    rgb(img, p).map(f64::from)
}

fn near(got: [f64; 3], want: [f64; 3]) -> bool {
    (0..3).all(|i| (got[i] - want[i]).abs() <= 1.0)
}

/// Dark-mode palette colours: band `i`'s curve tone, its fill tone, the summed curve's ink.
fn tones(i: usize) -> (Color, Color, Color) {
    theme::in_mode(Mode::Dark, || {
        let p = theme::palette();
        (p.band_colour(i), p.band_pop(i), p.sum_curve)
    })
}

/// The pixel of `hz`, `db` on the rig's layout.
fn spot(rig: &Rig, hz: f64, db: f64) -> Px {
    let l = rig.layout();
    (l.x_of_freq(hz) as u32, l.y_of_db(db) as u32)
}

/// A fill's α (dark) and the levels a channel its pixel may stand off: 1 for one
/// layer; 2 for the hover layer under another fill, two 8-bit composites each rounding by up to
/// 1 (as `graph::draw::curves::ds_tests::fill_states_hovered_and_bypassed`).
type Fill = (f64, f64);
/// No fill: the empty frame's pixel.
const NONE: Fill = (0.0, 1.0);
const SELECTED: Fill = (0.28, 1.0);
const HOVER: Fill = (0.15, 1.0);
const BYPASSED: Fill = (0.09, 1.0);
/// 1 − (1 − 0.15)(1 − 0.28).
const HOVER_SELECTED: Fill = (0.388, 2.0);
/// 1 − (1 − 0.15)(1 − 0.09).
const HOVER_BYPASSED: Fill = (0.227, 2.0);

/// Asserts pixel `p` of `img` is B1's fill at `a` over the empty frame, ± `tol` a channel.
fn assert_fill(img: &[u8], ground: &[u8], p: Px, (a, tol): Fill, what: &str) {
    let want = over(tones(0).1, a, at(ground, p));
    let got = at(img, p);
    let off = (0..3).map(|i| (got[i] - want[i]).abs()).fold(0.0, f64::max);
    assert!(
        off <= tol,
        "{what}: fill {p:?} {got:?}, want α {a} ± {tol}: {want:?}"
    );
}

/// [`pair`]'s fill probe: 6 kHz at +5.5 dB — inside B1's fill (0 … +7.5 dB), 2.5 dB above the
/// summed curve, 2 dB off B1's curve, 0.5 dB off the +6 dB grid row.
fn shelf_probe(rig: &Rig) -> Px {
    spot(rig, 6000.0, 5.5)
}

/// [`cut_pair`]'s fill probes at −3.5 dB, off the grid's columns: 120 Hz (enabled, B1's curve is far below the plot
/// there, so no fill; bypassed, inside the flat fill) and 6 kHz (inside the fill either way).
fn cut_probes(rig: &Rig) -> [Px; 2] {
    [spot(rig, 120.0, -3.5), spot(rig, 6000.0, -3.5)]
}

/// Whether column `x` of `img`, rows `rows`, holds a pixel of `tone` exactly (± 1): with an
/// opaque stroke, a pixel it covers whole.
fn holds(img: &[u8], x: u32, rows: std::ops::RangeInclusive<u32>, tone: Color) -> Option<u32> {
    let t = rgb_of(tone);
    rows.into_iter().find(|&y| near(at(img, (x, y)), t))
}

/// The columns of [`cut_pair`]'s B1 slope: 600 … 850 Hz, every 10th, where enabled B1 lies at
/// ≈ −9 … −4 dB, the summed curve 3 – 4 dB above it and both dots ≥ 25 px away.
fn slope_columns(rig: &Rig) -> Vec<u32> {
    let l = rig.layout();
    let (a, b) = (l.x_of_freq(600.0) as u32, l.x_of_freq(850.0) as u32);
    (a..=b).step_by(10).collect()
}

/// Rows −12 … −1 dB: where B1's slope crosses the slope columns.
fn slope_rows(rig: &Rig) -> std::ops::RangeInclusive<u32> {
    let l = rig.layout();
    l.y_of_db(-1.0) as u32..=l.y_of_db(-12.0) as u32
}

/// [`cut_pair`]'s B1 in the selected form: its sloped curve at α 1 — a pixel of its tone
/// exactly in every slope column — and the fill probes: none at 120 Hz, `a` at 6 kHz.
fn assert_selected(rig: &Rig, img: &[u8], ground: &[u8], a: Fill, what: &str) {
    let tone = tones(0).0;
    for x in slope_columns(rig) {
        let found = holds(img, x, slope_rows(rig), tone);
        assert!(found.is_some(), "{what}: column {x}: B1's curve not at α 1");
    }
    let [low, high] = cut_probes(rig);
    assert_fill(img, ground, low, NONE, what);
    assert_fill(img, ground, high, a, what);
}

/// [`cut_pair`]'s B1 in the bypassed-and-selected form, read against `plain`, a frame of the
/// same view with B1 selected and enabled (its curve and fill away from these pixels): no
/// pixel of its tone on the slope any more; the fill probes both at `a`; and its dashed curve on
/// 0 dB, 40 … 150 Hz, on row r, the first row below the 0 dB line the 2 px stroke reaches (the
/// line, L7, lies over the band curves): the curve's row is yc = y(0 dB) + 0.5 (the pixel
/// centre, `curves::row`), its stroke yc ± 1, so r covers `cov` = yc + 1 − r of it and a dash's
/// pixel there is α 0.38 · cov over the fill (`a` over `plain`'s pixel), a gap's pixel the fill
/// alone: dash columns at 0.38 · cov ± 0.02 on the channel where the tone stands furthest, gap
/// columns under 0.03, the gaps' starts 9 ± 1 columns apart (5 on, 4 off). A 1.5 px stroke would
/// cover r by cov − 0.25; α 1 or 0.80 would read 2.6 or 2.1 times as much.
fn assert_bypassed(rig: &Rig, img: &[u8], plain: &[u8], ground: &[u8], a: Fill, what: &str) {
    let (tone, pop, _) = tones(0);
    for x in slope_columns(rig) {
        let found = holds(img, x, slope_rows(rig), tone);
        assert!(
            found.is_none(),
            "{what}: column {x}: B1's tone at {found:?}"
        );
    }
    for p in cut_probes(rig) {
        assert_fill(img, ground, p, a, what);
    }
    let l = rig.layout();
    let yc = l.y_of_db(0.0) + 0.5;
    let r = (yc + 1.0).floor();
    let cov = yc + 1.0 - r;
    assert!(cov >= 0.25, "{what}: row {r} covers {cov}");
    let r = r as u32;
    let c = rgb_of(tone);
    let (x0, x1) = (l.x_of_freq(40.0) as u32, l.x_of_freq(150.0) as u32);
    let xs: Vec<u32> = (x0..=x1).collect();
    let alpha = |x: u32| {
        let u = over(pop, a.0, at(plain, (x, r)));
        let k = (0..3)
            .max_by(|&i, &j| (c[i] - u[i]).abs().total_cmp(&(c[j] - u[j]).abs()))
            .expect("a channel");
        (at(img, (x, r))[k] - u[k]) / (c[k] - u[k])
    };
    let alphas: Vec<f64> = xs.iter().map(|&x| alpha(x)).collect();
    let dash = 0.38 * cov;
    let dashes = alphas.iter().filter(|a| (*a - dash).abs() <= 0.02).count();
    let peak = alphas.iter().copied().fold(f64::MIN, f64::max);
    assert!(
        (peak - dash).abs() <= 0.02 && dashes >= xs.len() / 3,
        "{what}: row {r}: dash α peak {peak:.3}, {dashes} of {} columns at {dash:.3}",
        xs.len()
    );
    let starts: Vec<u32> = (1..xs.len())
        .filter(|&j| alphas[j] < 0.03 && alphas[j - 1] >= 0.03)
        .map(|j| xs[j])
        .collect();
    assert!(starts.len() >= 3, "{what}: gaps start at {starts:?}");
    for w in starts.windows(2) {
        assert!(
            (8..=10).contains(&(w[1] - w[0])),
            "{what}: gaps start at {starts:?}"
        );
    }
}

impl Rig {
    /// B1's parameters as the app holds them.
    fn b1(&self) -> BandParams {
        let state = self.app.state();
        state.snapshot.band(state.used_bands()[0]).params
    }
}

/// Holds `keys` from before the next press.
fn hold(rig: &mut Rig, keys: Modifiers) {
    rig.send_event(Event::Keyboard(ModifiersChanged(keys)));
}

/// "the selected fill arrives on top at once
/// while the layer shows". [`pair`], nothing selected; the pointer on B1's dot — the hover layer
/// shows, B1's fill at 0.15 at the probe; a press on the dot selects B1 and in the frame of the
/// press the selected fill lies on the layer, 0.388 combined, with no time passed; the release's
/// frame the same.
#[test]
fn selected_fill_at_once() {
    let ground = empty();
    let mut rig = Rig::product_with(snapshot(&pair()));
    assert_eq!(rig.app.mode(), Mode::Dark);
    let b1 = rig.app.state().used_bands()[0];
    let c = rig.centre(&rig.b1());
    rig.move_to(c.0 as f32 + 0.5, c.1 as f32 + 0.5);
    // The hover fill's arrival run out (`graph::fades`).
    crate::graph::fades_product_tests::run_out(&mut rig.app);
    assert!(rig.app.state().selection.is_empty());
    let p = shelf_probe(&rig);
    let shown = rig.frame();
    assert_fill(&shown, &ground, p, HOVER, "pointed at: the hover layer");
    rig.press();
    assert!(
        rig.app.state().selection.contains(b1),
        "the press selects B1"
    );
    let pressed = rig.frame();
    assert_fill(
        &pressed,
        &ground,
        p,
        HOVER_SELECTED,
        "the frame of the press",
    );
    rig.release();
    let released = rig.frame();
    assert_fill(&released, &ground, p, HOVER_SELECTED, "the release");
}

/// The band controls' ⏻:
/// [`cut_pair`], B1 selected — the selected form, fill 0.28. The press on ⏻ bypasses B1 and the
/// frame of the press shows the bypassed-and-selected form — 2 px at 0.38, dashed 5 4 — and the
/// fill at 0.09; released off the button (the release point) the frame of the release
/// shows the selected form and 0.28 again at once. A click on ⏻ keeps the bypass; the next press
/// undoes it and its frame shows the selected form at once.
#[test]
fn bypass_at_once() {
    let ground = empty();
    let mut rig = selected(&cut_pair());
    assert_eq!(rig.app.mode(), Mode::Dark);
    let (bx, by) = panel_button(&rig, PanelButton::Bypass);
    let away = panel_origin(&rig) + rig.app.regions().panel_bare_point;
    rig.move_to(bx, by);
    let before = rig.frame();
    assert_selected(&rig, &before, &ground, SELECTED, "before");

    rig.press();
    assert!(!rig.b1().enabled, "bypassed on the press");
    let held = rig.frame();
    assert_bypassed(
        &rig,
        &held,
        &before,
        &ground,
        BYPASSED,
        "the frame of the press",
    );
    rig.move_to(away.x + 0.5, away.y + 0.5);
    rig.release();
    assert!(rig.b1().enabled, "released off ⏻");
    let back = rig.frame();
    assert_selected(&rig, &back, &ground, SELECTED, "released off ⏻");

    rig.move_to(bx, by);
    rig.press();
    rig.release();
    assert!(!rig.b1().enabled, "a click keeps the bypass");
    let kept = rig.frame();
    assert_bypassed(&rig, &kept, &before, &ground, BYPASSED, "after the click");
    rig.press();
    assert!(rig.b1().enabled, "the next press undoes it");
    let undone = rig.frame();
    assert_selected(&rig, &undone, &ground, SELECTED, "undone");
    rig.release();
    rig.mock.assert_bracketed();
}

/// An Alt+click on B1's dot (the Alt read at the press, the toggle on the
/// click — a press that moves 5 px is a drag with Enabled unchanged, so the press alone decides
/// nothing): [`cut_pair`], B1 selected and pointed at, so its fill is the hover layer under the
/// selected fill, 0.388. The frame of the Alt+press is unchanged; the frame of the release shows
/// the bypassed-and-selected form at once — 2 px at 0.38, dashed 5 4 — and the hover layer under
/// the bypassed fill, 0.227; the second Alt+click's release shows the selected form and 0.388
/// at once.
#[test]
fn alt_click_bypass_at_once() {
    let ground = empty();
    let mut rig = selected(&cut_pair());
    let plain = rig.frame();
    let b1 = rig.app.state().used_bands()[0];
    let c = rig.centre(&rig.b1());
    rig.move_to(c.0 as f32 + 0.5, c.1 as f32 + 0.5);
    // The hover fill's arrival run out (`graph::fades`).
    crate::graph::fades_product_tests::run_out(&mut rig.app);
    let pointed = rig.frame();
    assert_selected(&rig, &pointed, &ground, HOVER_SELECTED, "pointed at");

    hold(&mut rig, Modifiers::ALT);
    rig.press();
    assert!(rig.b1().enabled, "the Alt+press alone");
    let pressed = rig.frame();
    assert_selected(&rig, &pressed, &ground, HOVER_SELECTED, "the Alt+press");
    rig.release();
    assert!(!rig.b1().enabled, "the Alt+click bypasses B1");
    assert!(rig.app.state().selection.contains(b1), "still selected");
    let clicked = rig.frame();
    let what = "the Alt+click's release";
    assert_bypassed(&rig, &clicked, &plain, &ground, HOVER_BYPASSED, what);

    rig.press();
    rig.release();
    hold(&mut rig, Modifiers::empty());
    assert!(rig.b1().enabled, "the second Alt+click");
    let undone = rig.frame();
    assert_selected(&rig, &undone, &ground, HOVER_SELECTED, "undone");
    rig.mock.assert_bracketed();
}

/// The plateau columns of [`pair`]: 5 kHz … 9 kHz on the rig's layout.
fn plateau(rig: &Rig) -> std::ops::Range<u32> {
    let l = rig.layout();
    l.x_of_freq(5000.0).ceil() as u32..l.x_of_freq(9000.0) as u32
}

/// Fills under the band curves under the summed curve, read at
/// crossings — every stroke here is opaque, so a pixel the upper stroke covers whole is its tone
/// exactly, and the same pixel with the order turned is another colour by far more than 1 level.
///
/// 1. Band curve over a band fill: B1 a High Shelf 200 Hz +7.5 dB and B2 a Bell 1 kHz +3 dB,
///    Q 1, both selected (curves at α 1, fills 0.28). In each column 560 … 800 Hz B2's rising
///    flank (+1.5 … +2.8 dB) lies inside B1's fill (B1 at ≈ +7 dB) and over B2's own: a pixel
///    there reads B2's tone exactly; with a fill over it it would read 0.28 · pop + 0.72 · tone.
/// 2. Summed curve over a band curve: B1 alone, selected — the summed curve is B1's curve, 3 px
///    of ink over its 2 px: on the plateau (5 … 9 kHz) a pixel within ± 4 rows of +7.5 dB reads
///    the ink exactly and none reads B1's tone (the band stroke lies wholly inside the ink's).
/// 3. Summed curve over a band fill: [`pair`], B1 selected — the summed curve at +3 dB inside
///    B1's fill: the ink exactly within ± 3 rows of +3 dB, B1's fill (0.28) 5 rows above it.
/// 4. Summed curve over the summed fill: [`pair`], nothing selected (the warm fill shown) — the
///    ink exactly within ± 3 rows of +3 dB.
#[test]
fn curve_order() {
    let ground = empty();
    let (tone2, _, _) = tones(1);
    let (tone1, pop1, ink) = tones(0);
    let bell = BandParams {
        q: 1.0,
        ..band(Shape::Bell, 1000.0, 3.0)
    };

    let mut rig = selected(&[shelf(200.0, 7.5), bell]);
    let b2 = rig.app.state().used_bands()[1];
    rig.app.state_mut().toggle_select(b2);
    assert_eq!(rig.app.state().selection.len(), 2);
    let img = rig.frame();
    let l = rig.layout();
    let (zero, top) = (l.y_of_db(0.0) as u32 - 3, l.y_of_db(6.5) as u32);
    for hz in [560.0, 620.0, 680.0, 740.0, 800.0] {
        let x = l.x_of_freq(hz) as u32;
        assert!(
            holds(&img, x, top..=zero, tone2).is_some(),
            "1. {hz} Hz: B2's curve under a fill (column {x}, rows {top} … {zero})"
        );
    }

    let mut rig = selected(&[shelf(200.0, 7.5)]);
    let img = rig.frame();
    let yc = rig.layout().y_of_db(7.5).round() as u32;
    for x in plateau(&rig) {
        let rows = yc - 4..=yc + 4;
        let sum = holds(&img, x, rows.clone(), ink);
        assert!(sum.is_some(), "2. column {x}: no ink");
        let under = holds(&img, x, rows, tone1);
        assert!(under.is_none(), "2. column {x}: B1's tone at {under:?}");
    }

    let mut rig = selected(&pair());
    let img = rig.frame();
    let sum = rig.layout().y_of_db(3.0).round() as u32;
    for x in plateau(&rig) {
        let y = holds(&img, x, sum - 3..=sum + 3, ink);
        let y = y.unwrap_or_else(|| panic!("3. column {x}: no ink"));
        let fill = over(pop1, 0.28, at(&ground, (x, y - 5)));
        assert!(near(at(&img, (x, y - 5)), fill), "3. column {x}: B1's fill");
    }

    let mut rig = Rig::product_with(snapshot(&pair()));
    let img = rig.frame();
    for x in plateau(&rig) {
        let y = holds(&img, x, sum - 3..=sum + 3, ink);
        assert!(y.is_some(), "4. column {x}: no ink over the warm fill");
    }
}
