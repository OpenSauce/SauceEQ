//! The knob on the product:
//! one design test each, its expected values the
//! design's numbers. Every pixel is found
//! through the product's layout (`panel::widget::origin`, `KnobId::centre_on` on the scene's
//! regions). Until part c2 the knob centres are today's (pixel centres); `knob-states` puts its
//! knobs on pixel corners. Part b2 adds the default dot, the dimmed and the bypassed
//! forms and the 1.1 room (the bypassed block's knob group);
//! part b3 (hover, press, several bands) adds its clauses here.
//!
//! Colours: `--bc-well` = `--c-well` `#0B0B0B` dark / `#FFFFFF` light (drawn
//! from the interim `knob_body_top`); `--bc-dial-track` = `--c-dial-track` `#272727` /
//! `#E3DEE9`; `--bc-dial-arc` = band 1's line tone (91, 140, 255) dark, (47, 91, 216) light;
//! `--bc-dial-head` = `--c-ink` 242 dark, (29, 21, 36) light. A pixel wholly inside one part
//! matches its colour to ± 1 level a channel.

use iced::Point;
use sauceeq_dsp::units::{freq, gain, q};

use super::{ArcOrigin, DIAL_RADIUS, KnobGeometry, KnobSize, angle_deg, value_arc};
use crate::knob::constants::{SWEEP_END_DEG, SWEEP_START_DEG};
use crate::panel::KnobId;
use crate::theme;

/// The knob's tokens as the design writes them: the disc 50 (r 25), the track's
/// centre radius 19 and width 6, the head r 4.5, the shortest arc 0.05°, the sweep −140 … +140;
/// no outline in either palette, and the veil over a dimmed knob reaches no farther than r 25.
#[test]
fn knob_tokens() {
    assert_eq!(theme::KNOB_DISC_DIAMETER, 50.0, "--sz-dial");
    assert_eq!(DIAL_RADIUS, 25.0);
    assert!(
        (DIAL_RADIUS * theme::KNOB_ARC_RADIUS_R - 19.0).abs() < 1e-5,
        "--sz-dial-ring-r"
    );
    assert!(
        (DIAL_RADIUS * theme::KNOB_ARC_WIDTH_R - 6.0).abs() < 1e-5,
        "--sw-dial-ring"
    );
    assert_eq!(theme::KNOB_HEAD_PX, 4.5, "--sz-dial-head");
    assert_eq!(theme::KNOB_ARC_MIN_DEG, 0.05, "--ang-dial-arc-min");
    assert_eq!(
        (SWEEP_START_DEG, SWEEP_END_DEG),
        (-140.0, 140.0),
        "--ang-dial-*"
    );
    // (Both palettes' `knob_outline` α 0: the theme's colour-role test.)
    assert_eq!(crate::panel::constants::VEIL_OUTLINE_PX, 0.0);
}

/// Part b2's tokens: the
/// default dot r 1.8 (`--sz-dial-marker`) centred at r 23.6 (`--sz-dial-marker-at`, 0.944 of the
/// disc's radius); `--op-dim` 0.38; `--op-dim-text` 0.60 dark / 0.74 light; `--bc-ink-dim`
/// `#797979` dark / `#7F768A` light; `--bc-dial-default` = `--c-ink-2` `#B1B1B1` / `#5D5469`. A
/// knob label's colour: the dim ink when dimmed — each of the three cases, bypassed or not (a
/// text is never faded twice) — `--c-ink-2` at `--op-dim-text` when bypassed, else `--bc-text-2`.
/// Read here on the test thread's palette (dark); the light values are pinned on the light
/// renders (`drawn::knob_default_dot`, `knob_dimmed`, `knob_bypassed`'s labels
/// reaching T3's composite) and by the fields' rows in `theme::tests`.
#[test]
fn knob_dimmed_and_bypassed_tokens() {
    use super::{Dimmed, label_colour};
    let hex = |c: iced::Color| {
        let [r, g, b, _] = c.into_rgba8();
        u32::from_be_bytes([0, r, g, b])
    };
    assert_eq!(theme::KNOB_DEFAULT_DOT_PX, 1.8, "--sz-dial-marker");
    assert!(
        (DIAL_RADIUS * theme::KNOB_DEFAULT_DOT_AT_R - 23.6).abs() < 1e-5,
        "--sz-dial-marker-at"
    );
    assert_eq!(theme::DIM, 0.38, "--op-dim");
    let (ink_dim, ink_2, dim_text) = (0x79_79_79, 0xB1_B1_B1, 0.60);
    let p = theme::palette();
    assert_eq!(hex(p.panel_ink_dim), ink_dim, "--bc-ink-dim");
    assert_eq!(hex(p.ink_2), ink_2, "--bc-dial-default");
    assert_eq!(p.dim_text_alpha, dim_text, "--op-dim-text");
    for dimmed in [Dimmed::Marks, Dimmed::Whole, Dimmed::NoValue] {
        for bypassed in [false, true] {
            let c = label_colour(dimmed, bypassed);
            assert_eq!((hex(c), c.a), (ink_dim, 1.0), "{dimmed:?} {bypassed}");
        }
    }
    let c = label_colour(Dimmed::No, true);
    assert_eq!((hex(c), c.a), (ink_2, dim_text), "bypassed label");
    let c = label_colour(Dimmed::No, false);
    assert_eq!((hex(c), c.a), (ink_2, 1.0), "rest: --bc-text-2");
}

/// The bypassed form's split of the bypassed head and dot (pure): a point of a mark's outline is mapped
/// onto the track's band — r 16 … 22 inside the sweep, the round cap's r 3 past its ends — so
/// the part drawn over the track is the mark ∩ the track. A knob at (100, 100): inside the band a
/// point stays; at 0° r 23.5 → r 22, r 14.5 → r 16; past +140° the cap around the end's centre.
#[test]
fn bypassed_mark_onto_the_track() {
    use super::onto_track;
    /// The probe knob's centre.
    const C: Point = Point::new(100.0, 100.0);
    let c = C;
    let at = |deg: f64, r: f64| polar(c, deg, r);
    let near = |a: Point, b: Point, what: &str| {
        assert!(a.distance(b) < 1e-3, "{what}: {a:?}, want {b:?}");
    };
    near(
        onto_track(c, 19.0, 3.0, at(30.0, 20.0)),
        at(30.0, 20.0),
        "inside",
    );
    near(
        onto_track(c, 19.0, 3.0, at(0.0, 23.5)),
        at(0.0, 22.0),
        "outside",
    );
    near(
        onto_track(c, 19.0, 3.0, at(0.0, 14.5)),
        at(0.0, 16.0),
        "inside the band",
    );
    let end = at(140.0, 19.0);
    let past = at(150.0, 19.0);
    let want = Point::new(
        end.x + (past.x - end.x) * 3.0 / end.distance(past),
        end.y + (past.y - end.y) * 3.0 / end.distance(past),
    );
    near(
        onto_track(c, 19.0, 3.0, past),
        want,
        "past the end: the cap",
    );
    near(
        onto_track(c, 19.0, 3.0, at(145.0, 19.0)),
        at(145.0, 19.0),
        "in the cap",
    );
}

/// Each band knob is drawn in a 50 × 50 box centred on its centre
/// (centre (25, 25) of the box) — inside its press disc, which stays the function's: r 28
/// (Ø 56) for Freq and Q, r 32.48 (Ø 64.96) for Gain — and its widget box holds the
/// whole press disc. (The boxes' places in the block are part c2's, the texts c2's and c6's.)
#[test]
fn knob_parts_and_origin() {
    for (k, press) in [
        (KnobId::Freq, 28.0),
        (KnobId::Gain, 32.48),
        (KnobId::Q, 28.0),
    ] {
        let g = k.geometry();
        assert!(
            (g.radius - press).abs() < 1e-4,
            "{k:?} press disc {}",
            g.radius
        );
        assert_eq!(g.dial_radius, 25.0, "{k:?} drawn disc");
        assert!(
            g.dial_radius < g.radius,
            "{k:?}: drawn inside the press disc"
        );
        let box_holds = g.centre.x >= g.radius
            && g.size.width - g.centre.x >= g.radius
            && g.centre.y >= g.radius
            && g.size.height - g.centre.y >= g.radius;
        assert!(box_holds, "{k:?}: the widget box holds the press disc");
    }
    // The drawn disc is the same at every size class and base.
    for size in [KnobSize::Normal, KnobSize::Gain, KnobSize::Ring] {
        assert_eq!(KnobGeometry::new(size, 100.0).dial_radius, 25.0, "{size:?}");
    }
}

/// The law: v at 0, 0.5, 1 is drawn at −140°, 0°, +140°; frequency's v is the knob's
/// law, v = ln(f / 10) / ln 3000: 547.72 Hz → 0°, 100 Hz → −59.47°, 1 kHz →
/// 21.05°, 8 kHz → 93.78°.
#[test]
fn knob_sweep_law() {
    assert_eq!(angle_deg(0.0), -140.0);
    assert_eq!(angle_deg(0.5), 0.0);
    assert_eq!(angle_deg(1.0), 140.0);
    for (hz, want) in [
        (547.72, 0.0),
        (100.0, -59.47),
        (1_000.0, 21.05),
        (8_000.0, 93.78),
    ] {
        let got = angle_deg(freq::hz_to_normalized(hz));
        assert!((got - want).abs() < 0.01, "{hz} Hz: {got}°, want {want}°");
    }
}

/// From frequency's minimum, from gain's 0 dB and from Q's 1 to the value,
/// either way round; none shorter than 0.05° of sweep (a value on its origin shows the head
/// alone).
#[test]
fn knob_arc_spans() {
    let gain_0 = ArcOrigin::Default(gain::db_to_normalized(0.0));
    let q_1 = ArcOrigin::Default(q::q_to_normalized(q::Q_DEFAULT));
    let near = |got: Option<(f64, f64)>, want: (f64, f64), what: &str| {
        let (lo, hi) = got.unwrap_or_else(|| panic!("{what}: no arc"));
        let ok = (lo - want.0).abs() < 0.01 && (hi - want.1).abs() < 0.01;
        assert!(ok, "{what}: ({lo}, {hi}), want {want:?}");
    };
    assert_eq!(value_arc(ArcOrigin::Min, 0.0), None, "10.000 Hz");
    assert_eq!(
        value_arc(gain_0, gain::db_to_normalized(0.0)),
        None,
        "0.00 dB"
    );
    assert_eq!(value_arc(q_1, q::q_to_normalized(1.0)), None, "Q: 1.000");
    assert_eq!(value_arc(ArcOrigin::Min, 0.04 / 280.0), None, "0.04°");
    near(
        value_arc(ArcOrigin::Min, 0.06 / 280.0),
        (-140.0, -139.94),
        "0.06°",
    );
    let at = |v: f64| value_arc(ArcOrigin::Min, v);
    near(
        at(freq::hz_to_normalized(1_000.0)),
        (-140.0, 21.05),
        "1 kHz",
    );
    // Gain is linear over ±30 dB: −6 dB is v 0.4, −28°; Q 0.5 is v ln 20 / ln 1600, −26.30°.
    near(
        value_arc(gain_0, gain::db_to_normalized(-6.0)),
        (-28.0, 0.0),
        "−6 dB",
    );
    near(
        value_arc(q_1, q::q_to_normalized(0.5)),
        (-26.30, 0.0),
        "Q 0.5",
    );
}

/// Frequency `30000 Hz` the whole sweep, `10.000 Hz` none; gain
/// `+30.00 dB` / `-30.00 dB` from 0° to +140° / −140°; Q `40.000` to +140°, `0.025` to −140°.
#[test]
fn knob_arc_spans_at_a_limit() {
    let gain_0 = ArcOrigin::Default(gain::db_to_normalized(0.0));
    let q_1 = ArcOrigin::Default(q::q_to_normalized(q::Q_DEFAULT));
    let span = |o: ArcOrigin, v: f64| value_arc(o, v).map(|(lo, hi)| (lo.round(), hi.round()));
    let f = |hz: f64| freq::hz_to_normalized(hz);
    assert_eq!(span(ArcOrigin::Min, f(30_000.0)), Some((-140.0, 140.0)));
    assert_eq!(span(ArcOrigin::Min, f(10.0)), None);
    assert_eq!(
        span(gain_0, gain::db_to_normalized(30.0)),
        Some((0.0, 140.0))
    );
    assert_eq!(
        span(gain_0, gain::db_to_normalized(-30.0)),
        Some((-140.0, 0.0))
    );
    assert_eq!(span(q_1, q::q_to_normalized(40.0)), Some((0.0, 140.0)));
    assert_eq!(span(q_1, q::q_to_normalized(0.025)), Some((-140.0, 0.0)));
}

/// The palette `mode` applies, read as the product applies it (`SauceApp::view` applies its
/// app's mode).
fn palette_in(mode: theme::Mode) -> theme::Palette {
    let backend = std::sync::Arc::new(crate::backend::MockBackend::new(Default::default()));
    let app = crate::app::SauceApp::new(backend).with_mode(mode);
    let _ = app.view();
    *theme::palette()
}

/// Part b3's tokens: `--op-well-hover` 0.18
/// dark / 0.22 light and `--op-well-press` 0.32 / 0.40, the palette fields `well_hover` /
/// `well_press`; the tints' colour `--bc-hover` = `--b-pop`, the pop that goes with the
/// arc's line — band n's pop for band n's line, bands 9 – 24 their slot's ((n − 1) mod 8 + 1),
/// `--band-multi-pop` (`#6D6D6D` dark) for the several-bands line `--c-ink-2`; and what the
/// pointer shows ([`Lit::of`]): the hover in the press disc, the press tint from a press to its
/// release wherever the pointer is, none on a dimmed knob in any of the dimmed rule's three cases.
#[test]
fn knob_pointer_tint_tokens() {
    use super::{Dimmed, Lit};
    assert_eq!((theme::WELL_HOVER, theme::WELL_PRESS), (0.18, 0.32));
    let (d, l) = (
        palette_in(theme::Mode::Dark),
        palette_in(theme::Mode::Light),
    );
    assert_eq!((d.well_hover, d.well_press), (0.18, 0.32), "dark");
    assert_eq!((l.well_hover, l.well_press), (0.22, 0.40), "light");
    let hex = |c: iced::Color| {
        let [r, g, b, _] = c.into_rgba8();
        u32::from_be_bytes([0, r, g, b])
    };
    for p in [d, l] {
        for n in 1..=24_usize {
            let slot = (n - 1) % 8;
            let line = p.band_colour(n - 1);
            assert_eq!(p.pop_of(line), p.band_pops[slot], "band {n}");
        }
        assert_eq!(p.pop_of(p.ink_2), p.band_multi_pop, "several bands");
    }
    assert_eq!(hex(d.pop_of(d.ink_2)), 0x6D_6D_6D, "--band-multi-pop dark");
    assert_eq!(hex(d.pop_of(d.band_colour(0))), 0x5B_8C_FF, "--band-1-pop");
    assert_eq!(
        hex(d.pop_of(d.band_colour(10))),
        0x2F_D2_7A,
        "band 11 = --band-3-pop"
    );
    let table = [
        (false, false, Lit::Rest),
        (true, false, Lit::Hover),
        (true, true, Lit::Press),
        (false, true, Lit::Press),
    ];
    for (over, held, want) in table {
        assert_eq!(Lit::of(over, held, Dimmed::No), want, "{over} {held}");
    }
    for dimmed in [Dimmed::Marks, Dimmed::Whole, Dimmed::NoValue] {
        for (over, held, want) in [
            (false, false, Lit::Rest),
            (true, false, Lit::Hover),
            (true, true, Lit::Hover),
            (false, true, Lit::Rest),
        ] {
            assert_eq!(
                Lit::of(over, held, dimmed),
                want,
                "{dimmed:?} {over} {held}"
            );
        }
    }
}

/// The band knobs' pairs that b3's tints make, for
/// the eight hues and several bands in both modes, from the palette the knob draws with (a tinted
/// disc = the pop at `--op-well-hover` / `--op-well-press` over `--c-well`; a faded part = the
/// part at `--op-dim` over the block, light `--c-drawer`, dark `--c-surface` + the pop at
/// `--op-panel-tint`). Floors: the arc, the head and the default dot on the
/// hovered and on the pressed disc ≥ 3 (k11 – k13, k15 – k17, m06 – m09); the dimmed marks in
/// `--bc-ink-dim` on the lit faded disc and on (b)'s lit disc ≥ 3 (k39, k44); each state's step
/// from the one before it > 1.00 (k36, k38, k40, m12). Under their floor only the named
/// exception, the track on the tinted disc (k14, k18, m10, m11 < 1.3 where §5 says so). The
/// sheet's own numbers pin the computation (± 0.006, §5 rounds to two places).
#[test]
fn knob_tint_contrast() {
    use crate::theme::ds2_tests::contrast;
    use iced::Color;
    let mix = |under: Color, c: Color, a: f32| {
        let ch = |u: f32, v: f32| u + a * (v - u);
        Color::from_rgb(ch(under.r, c.r), ch(under.g, c.g), ch(under.b, c.b))
    };
    // (pair, mode light?, column 1 – 8 or 0 for several bands) → the sheet's value.
    let sheet: [(&str, bool, usize, f64); 24] = [
        ("k11", true, 1, 4.64),
        ("k11", false, 8, 9.58),
        ("k12", true, 1, 14.13),
        ("k13", false, 8, 6.14),
        ("k14", false, 2, 1.00),
        ("k14", true, 8, 1.22),
        ("k15", false, 1, 3.87),
        ("k16", false, 8, 7.50),
        ("k17", false, 8, 3.91),
        ("k18", true, 3, 1.01),
        ("k18", false, 8, 1.78),
        ("k36", false, 1, 1.25),
        ("k36", true, 8, 1.08),
        ("k38", true, 8, 1.06),
        ("k39", false, 8, 3.02),
        ("k39", true, 7, 3.22),
        ("k40", true, 8, 1.03),
        ("k44", false, 8, 3.02),
        ("m06", true, 0, 6.39),
        ("m07", false, 0, 6.66),
        ("m10", true, 0, 1.18),
        ("m11", false, 0, 1.05),
        ("m12", true, 0, 1.12),
        ("m12", false, 0, 1.16),
    ];
    let mut pinned = 0;
    let (d, l) = (
        palette_in(theme::Mode::Dark),
        palette_in(theme::Mode::Light),
    );
    for (light, p) in [(false, d), (true, l)] {
        for column in 0..=8_usize {
            let (line, pop) = if column == 0 {
                (p.ink_2, p.band_multi_pop)
            } else {
                (p.band_colour(column - 1), p.band_pops[column - 1])
            };
            assert_eq!(p.pop_of(line), pop, "the tint's colour");
            let well = p.knob_body_top;
            let hovered = mix(well, pop, p.well_hover);
            let pressed = mix(well, pop, p.well_press);
            let block = mix(p.panel_bg, pop, p.panel_tint);
            let faded = |c: Color| mix(block, c, theme::DIM);
            let mut pairs: Vec<(&str, f64, f64)> = vec![
                ("k11", contrast(line, hovered), 3.0),
                ("k12", contrast(p.ink, hovered), 3.0),
                ("k13", contrast(p.ink_2, hovered), 3.0),
                ("k15", contrast(line, pressed), 3.0),
                ("k16", contrast(p.ink, pressed), 3.0),
                ("k17", contrast(p.ink_2, pressed), 3.0),
                ("k36", contrast(hovered, well), 1.0 + 1e-6),
                ("k38", contrast(pressed, hovered), 1.0 + 1e-6),
            ];
            if column == 0 {
                for (id, k) in ["m06", "m07", "m08", "m09", "m12"]
                    .iter()
                    .zip(["k11", "k15", "k12", "k16", "k36"])
                {
                    let (_, v, floor) = *pairs.iter().find(|(n, ..)| *n == k).expect("pair");
                    pairs.push((id, v, floor));
                }
                pairs.push(("m10", contrast(p.knob_track, hovered), 0.0));
                pairs.push(("m11", contrast(p.knob_track, pressed), 0.0));
            } else {
                let lit_faded = faded(hovered);
                pairs.push(("k39", contrast(p.panel_ink_dim, lit_faded), 3.0));
                pairs.push(("k40", contrast(lit_faded, faded(well)), 1.0 + 1e-6));
                pairs.push(("k44", contrast(p.panel_ink_dim, hovered), 3.0));
                pairs.push(("k14", contrast(p.knob_track, hovered), 0.0));
                pairs.push(("k18", contrast(p.knob_track, pressed), 0.0));
            }
            for &(id, v, floor) in &pairs {
                let what = format!("{id} light {light} column {column}: {v:.3}");
                assert!(v >= floor, "{what} under its floor {floor}");
                if matches!(id, "k14" | "m10" | "m11") {
                    assert!(v < 1.3, "{what}: the named exception");
                }
                for &(sid, slight, scol, want) in &sheet {
                    if (sid, slight, scol) == (id, light, column) {
                        assert!((v - want).abs() <= 0.006, "{what}, the sheet {want}");
                        pinned += 1;
                    }
                }
            }
        }
    }
    assert_eq!(pinned, sheet.len(), "every sheet value met");
}

/// The drawn knobs (the render feature).
#[cfg(feature = "render")]
mod drawn {
    use iced::{Point, Size};
    use sauceeq_dsp::band::{BandId, BandParams, Shape, Slope};

    use super::polar;
    use crate::backend::{BandSlot, EqSnapshot};
    use crate::knob::widget::DIAL_RADIUS;
    use crate::panel::{KnobId, Model};
    use crate::regions::Regions;
    use crate::scenes::render::{Backend, Rendered, render_in};
    use crate::scenes::{REFERENCE_SIZE, SMALLEST_SIZE, Scene, SceneState};
    use crate::theme::Mode;

    type Rgb = [f64; 3];

    /// The two modes with each mode's expected values.
    const MODES: [Mode; 2] = [Mode::Dark, Mode::Light];

    /// The largest window the size rule names (1899 × 1139; the smallest is `SMALLEST_SIZE`).
    const LARGE: Size = Size::new(1899.0, 1139.0);

    /// The track's and arc's centre radius and half width; the head's radius.
    const ARC_R: f64 = 19.0;
    const HALF_W: f64 = 3.0;
    const HEAD_R: f64 = 4.5;

    /// One selected `shape` band (12 dB/oct) at `hz`, `db`, `q`, on the product at `size`, the
    /// pointer outside the window.
    fn scene_at(size: Size, shape: Shape, hz: f64, db: f64, q: f64) -> Scene {
        let params = BandParams {
            shape,
            slope: Slope::DbPerOct(12.0),
            freq_hz: hz,
            gain_db: db,
            q,
            enabled: true,
        };
        let mut snapshot = EqSnapshot::default();
        snapshot.bands[0] = BandSlot {
            used: true,
            params,
            solo: false,
        };
        Scene {
            id: "knob-b1-probe",
            size,
            scale: 1.0,
            state: SceneState {
                snapshot,
                selection: BandId::new(0).into_iter().collect(),
                ..SceneState::default()
            },
            demo: None,
            regions: &Regions::PRODUCT,
        }
    }

    /// [`scene_at`] at the reference window, a Bell.
    fn bell(hz: f64, db: f64, q: f64) -> Scene {
        scene_at(REFERENCE_SIZE, Shape::Bell, hz, db, q)
    }

    fn shot(scene: &Scene, mode: Mode) -> Rendered {
        render_in(scene, Backend::TinySkia, mode).expect("render")
    }

    /// The panel's origin in `scene` (`panel::widget::origin` on the scene's regions).
    fn origin(scene: &Scene) -> Point {
        let app = scene.app();
        let m = Model::of(app.state()).expect("a panel");
        crate::panel::widget::origin(&m, scene.size, scene.regions).expect("fits")
    }

    /// Knob `k`'s centre in `scene` (`KnobId::centre_on` on the scene's regions).
    fn centre(scene: &Scene, k: KnobId) -> Point {
        k.centre_on(origin(scene), scene.regions)
    }

    /// The pixel (x, y)'s colour in levels.
    fn px(img: &Rendered, (x, y): (i32, i32)) -> Rgb {
        let i = ((y as u32 * img.width + x as u32) * 4) as usize;
        [0, 1, 2].map(|k| f64::from(img.rgba[i + k]))
    }

    /// The pixel containing `p`.
    fn pixel(p: Point) -> (i32, i32) {
        (p.x.floor() as i32, p.y.floor() as i32)
    }

    /// The nearest and farthest distance of pixel `(x, y)`'s square from `c`.
    fn span(c: Point, (x, y): (i32, i32)) -> (f64, f64) {
        let (cx, cy) = (f64::from(c.x), f64::from(c.y));
        let (x0, y0) = (f64::from(x), f64::from(y));
        let near_1 = |lo: f64, v: f64| (lo - v).max(v - (lo + 1.0)).max(0.0);
        let far_1 = |lo: f64, v: f64| (v - lo).abs().max((v - lo - 1.0).abs());
        let near = near_1(x0, cx).hypot(near_1(y0, cy));
        let far = far_1(x0, cx).hypot(far_1(y0, cy));
        (near, far)
    }

    fn assert_near(got: Rgb, want: Rgb, tol: f64, what: &str) {
        let ok = (0..3).all(|k| (got[k] - want[k]).abs() <= tol);
        assert!(ok, "{what}: {got:?}, want {want:?} ± {tol}");
    }

    /// `--c-well`.
    fn well(mode: Mode) -> Rgb {
        match mode {
            Mode::Dark => [11.0; 3],
            Mode::Light => [255.0; 3],
        }
    }

    /// `--c-dial-track`.
    fn track(mode: Mode) -> Rgb {
        match mode {
            Mode::Dark => [39.0; 3],
            Mode::Light => [227.0, 222.0, 233.0],
        }
    }

    /// Band 1's line tone.
    fn line_1(mode: Mode) -> Rgb {
        match mode {
            Mode::Dark => [91.0, 140.0, 255.0],
            Mode::Light => [47.0, 91.0, 216.0],
        }
    }

    /// `--c-accent`, the knob's default arc colour (`Knob::new`; `#FF5CAA` dark,
    /// `#E0107A` light).
    fn accent(mode: Mode) -> Rgb {
        match mode {
            Mode::Dark => [255.0, 92.0, 170.0],
            Mode::Light => [224.0, 16.0, 122.0],
        }
    }

    /// `--c-ink`.
    fn ink(mode: Mode) -> Rgb {
        match mode {
            Mode::Dark => [242.0; 3],
            Mode::Light => [29.0, 21.0, 36.0],
        }
    }

    /// The pixel at clock angle `deg`, radius `r` from `c`, asserted to lie wholly inside the
    /// track's (or arc's) band r 16 … 22.
    fn on_ring(c: Point, deg: f64) -> (i32, i32) {
        let p = pixel(polar(c, deg, ARC_R));
        let (near, far) = span(c, p);
        assert!(
            near >= ARC_R - HALF_W && far <= ARC_R + HALF_W,
            "{p:?} lies inside r 16 … 22 ({near:.2} … {far:.2})"
        );
        p
    }

    /// The colour of the ring at `deg` around knob `k`.
    fn ring(img: &Rendered, scene: &Scene, k: KnobId, deg: f64) -> Rgb {
        px(img, on_ring(centre(scene, k), deg))
    }

    /// The pixels of the 70 × 70 box around `c` whose squares lie wholly in `near ..= far` px
    /// from `c` (r from `c`).
    fn ring_pixels(c: Point, near: f64, far: f64) -> Vec<(i32, i32)> {
        let (x0, y0) = pixel(c);
        (y0 - 35..=y0 + 35)
            .flat_map(|y| (x0 - 35..=x0 + 35).map(move |x| (x, y)))
            .filter(|&p| {
                let (n, f) = span(c, p);
                n >= near && f <= far
            })
            .collect()
    }

    /// The head's centre for knob `k` at clock angle `deg`.
    fn head(scene: &Scene, k: KnobId, deg: f64) -> Point {
        polar(centre(scene, k), deg, ARC_R)
    }

    /// The panel's bare ground pixel (`Regions::panel_bare_point`, a1).
    fn ground(img: &Rendered, scene: &Scene) -> Rgb {
        let o = origin(scene) + scene.regions.panel_bare_point;
        px(img, pixel(Point::new(o.x + 0.5, o.y + 0.5)))
    }

    /// Each band knob draws in its 50 × 50 box centred on the knob's
    /// centre — every pixel wholly inside r 25 differs from the block's ground, every pixel of
    /// the box wholly outside r 25 (its corners) is the ground — and its parts lie bottom to top
    /// (disc, track, value arc, head: the arc over the track; the head over the arc).
    /// Bell 1 kHz 0 dB Q 1, both modes.
    #[test]
    fn knob_parts_and_origin_drawn() {
        let s = bell(1_000.0, 0.0, 1.0);
        for mode in MODES {
            let img = shot(&s, mode);
            let g = ground(&img, &s);
            for k in KnobId::ALL {
                let c = centre(&s, k);
                let (mut inside, mut corners) = (0, 0);
                let (x0, y0) = pixel(Point::new(c.x - 25.0, c.y - 25.0));
                for y in y0..y0 + 50 {
                    for x in x0..x0 + 50 {
                        let (near, far) = span(c, (x, y));
                        let got = px(&img, (x, y));
                        if far <= f64::from(DIAL_RADIUS) {
                            inside += 1;
                            let differs = (0..3).any(|i| (got[i] - g[i]).abs() >= 3.0);
                            assert!(differs, "{mode:?} {k:?} {:?}: {got:?} ground {g:?}", (x, y));
                        } else if near >= f64::from(DIAL_RADIUS) {
                            corners += 1;
                            assert_near(got, g, 1.0, &format!("{mode:?} {k:?} {:?}", (x, y)));
                        }
                    }
                }
                assert!(inside > 1_800 && corners > 400, "{inside} {corners}");
            }
        }
    }

    /// One flat disc of r 25 in `--bc-well`, no outline, rim, sheen, gradient or glow:
    /// every pixel wholly inside r 15.5 and away from the head is the well, every pixel wholly
    /// in r 25 … 27.5 (the press disc's ring, r 28) is the block's ground — but those of the
    /// default dot's own footprint (GAIN's and Q's: r 1.8 at r 23.6, a mark over the
    /// disc reaching r 25.4; its circle grown by 1 px for antialiasing), which the knob centres on
    /// pixel corners put in that ring; and the veil over a
    /// dimmed knob covers r 25 exactly — a Low Cut's GAIN (dimmed) against a Bell's: every pixel
    /// wholly inside r 25 differs (but those across the track's or the head's edge, whose
    /// antialiased tones may lie near the veil's), every pixel wholly in r 25 … 31 is unchanged
    /// (but the default dot's footprint as above: the dimmed dot is in the dim ink).
    /// Both modes.
    #[test]
    fn knob_disc_without_edge() {
        let s = bell(1_000.0, 0.0, 1.0);
        for mode in MODES {
            let img = shot(&s, mode);
            let g = ground(&img, &s);
            for k in KnobId::ALL {
                let c = centre(&s, k);
                let h = head(&s, k, super::angle(k, &s));
                let inner = ring_pixels(c, 0.0, 15.5);
                let mut counted = 0;
                for p in inner {
                    if span(h, p).0 > HEAD_R {
                        counted += 1;
                        assert_near(
                            px(&img, p),
                            well(mode),
                            1.0,
                            &format!("{mode:?} {k:?} {p:?}"),
                        );
                    }
                }
                assert!(counted > 500, "{counted}");
                let edge = ring_pixels(c, 25.0, 27.5);
                assert!(edge.len() > 120, "{}", edge.len());
                let marked = !matches!(k, KnobId::Freq);
                let on_dot = |p| marked && span(dot(&s, k), p).0 <= DOT_R + 1.0;
                for p in edge.into_iter().filter(|&p| !on_dot(p)) {
                    assert_near(px(&img, p), g, 1.0, &format!("{mode:?} {k:?} edge {p:?}"));
                }
            }
            let cut = scene_at(REFERENCE_SIZE, Shape::LowCut, 1_000.0, 0.0, 1.0);
            let dimmed = shot(&cut, mode);
            let c = centre(&s, KnobId::Gain);
            assert_eq!(c, centre(&cut, KnobId::Gain), "the same place");
            let h = head(&s, KnobId::Gain, 0.0);
            let straddles = |p| {
                let ((n, f), (hn, hf)) = (span(c, p), span(h, p));
                let across = |edge: f64, n: f64, f: f64| n < edge && f > edge;
                across(16.0, n, f) || across(22.0, n, f) || across(HEAD_R, hn, hf)
            };
            let inside: Vec<_> = ring_pixels(c, 0.0, 25.0);
            assert!(inside.len() > 1_700, "{}", inside.len());
            for p in inside.into_iter().filter(|&p| !straddles(p)) {
                let (a, b) = (px(&img, p), px(&dimmed, p));
                let differs = (0..3).any(|i| (a[i] - b[i]).abs() >= 2.0);
                assert!(differs, "{mode:?} veiled {p:?}: {a:?} → {b:?}");
            }
            let off_dot = |&p: &(i32, i32)| span(dot(&s, KnobId::Gain), p).0 > DOT_R + 1.0;
            for p in ring_pixels(c, 25.0, 31.0).into_iter().filter(off_dot) {
                assert_near(
                    px(&dimmed, p),
                    px(&img, p),
                    1.0,
                    &format!("{mode:?} beyond {p:?}"),
                );
            }
        }
    }

    /// The frequency knob at 10 Hz (v 0: no arc, the head
    /// at −140°), at rest. The pixel at 12 o'clock on r 19 — wholly inside r 16 … 22 — is
    /// `--c-dial-track` `#272727` dark / `#E3DEE9` light, and so is the ring at −100°, −50°, 50°,
    /// 100°, 135°; the 80° gap at the bottom is the well (6 o'clock, ± 160°: 6.6 px of arc past
    /// either end, beyond the 3 px cap); the round cap carries the track past +140°: the pixel
    /// holding the point 1.4 px past the end along the track lies wholly within the cap's 3 px
    /// (track), the one 4.2 px past wholly beyond it (well). Both modes.
    #[test]
    fn knob_sweep_and_track() {
        let s = bell(10.0, 0.0, 1.0);
        for mode in MODES {
            let img = shot(&s, mode);
            for deg in [0.0, -100.0, -50.0, 50.0, 100.0, 135.0] {
                let got = ring(&img, &s, KnobId::Freq, deg);
                assert_near(got, track(mode), 1.0, &format!("{mode:?} track at {deg}°"));
            }
            for deg in [180.0, 160.0, -160.0] {
                let got = ring(&img, &s, KnobId::Freq, deg);
                assert_near(got, well(mode), 1.0, &format!("{mode:?} gap at {deg}°"));
            }
            let c = centre(&s, KnobId::Freq);
            let end = polar(c, 140.0, ARC_R);
            let t = 140f64.to_radians();
            let past = |d: f64| {
                let (dx, dy) = (t.cos() * d, t.sin() * d);
                Point::new(end.x + dx as f32, end.y + dy as f32)
            };
            let cap = pixel(past(1.4));
            assert!(span(end, cap).1 <= HALF_W, "the cap pixel lies in the cap");
            assert_near(px(&img, cap), track(mode), 1.0, &format!("{mode:?} cap"));
            let beyond = pixel(past(4.2));
            assert!(span(end, beyond).0 > HALF_W, "beyond the cap");
            assert_near(
                px(&img, beyond),
                well(mode),
                1.0,
                &format!("{mode:?} past the cap"),
            );
        }
    }

    /// The value arc over the track in `--bc-dial-arc` (band 1's line tone) from the
    /// origin to the value — Freq 1 kHz from −140° to 21.05° (line at −100°, −50°, 0°; track at
    /// 60°, 100°), Gain +6 dB from 0° to 28° (line at 10°, track at −30°), Q 0.5 from −26.30° to
    /// 0° (line at −8°, track at 30°); a value on its origin draws none — Gain 0 dB and Q 1 show
    /// the track at ± 20° beside the head. Both modes.
    #[test]
    fn knob_value_arc() {
        let s = bell(1_000.0, 6.0, 0.5);
        let on_origin = bell(1_000.0, 0.0, 1.0);
        for mode in MODES {
            let img = shot(&s, mode);
            for (k, line, tracked) in [
                (KnobId::Freq, &[-100.0, -50.0, 0.0][..], &[60.0, 100.0][..]),
                (KnobId::Gain, &[10.0][..], &[-30.0][..]),
                (KnobId::Q, &[-8.0][..], &[30.0][..]),
            ] {
                for &deg in line {
                    let got = ring(&img, &s, k, deg);
                    assert_near(
                        got,
                        line_1(mode),
                        1.0,
                        &format!("{mode:?} {k:?} arc {deg}°"),
                    );
                }
                for &deg in tracked {
                    let got = ring(&img, &s, k, deg);
                    assert_near(got, track(mode), 1.0, &format!("{mode:?} {k:?} {deg}°"));
                }
            }
            let img = shot(&on_origin, mode);
            for k in [KnobId::Gain, KnobId::Q] {
                for deg in [-20.0, 20.0] {
                    let got = ring(&img, &on_origin, k, deg);
                    assert_near(
                        got,
                        track(mode),
                        1.0,
                        &format!("{mode:?} {k:?} none {deg}°"),
                    );
                }
            }
        }
    }

    /// The head, a disc of r 4.5 in `--c-ink` centred on the value's angle at r 19,
    /// drawn last: every pixel wholly inside it is ink — over the arc and the track under it —
    /// for each knob of Bell 1 kHz +6 dB Q 0.5 (21.05°, 28°, −26.30°). Both modes.
    #[test]
    fn knob_head() {
        let s = bell(1_000.0, 6.0, 0.5);
        for mode in MODES {
            let img = shot(&s, mode);
            for k in KnobId::ALL {
                let h = head(&s, k, super::angle(k, &s));
                let inside = ring_pixels(h, 0.0, HEAD_R);
                assert!(inside.len() >= 36, "{k:?}: {} pixels", inside.len());
                for p in inside {
                    assert_near(
                        px(&img, p),
                        ink(mode),
                        1.0,
                        &format!("{mode:?} {k:?} {p:?}"),
                    );
                }
            }
        }
    }

    /// At rest every part (disc, track, arc, head) is at the shown band's value and no tint: the
    /// disc's middle is the well and the knobs' boxes are pixel for pixel those of a frame whose
    /// pointer rests on the block's bare ground (in the block, outside every press disc). Both
    /// modes.
    #[test]
    fn knob_at_rest() {
        let s = bell(1_000.0, 6.0, 0.5);
        let mut pointed = s.clone();
        let o = origin(&s) + s.regions.panel_bare_point;
        pointed.state.cursor = Some(Point::new(o.x + 0.5, o.y + 0.5));
        for mode in MODES {
            let (img, other) = (shot(&s, mode), shot(&pointed, mode));
            for k in KnobId::ALL {
                let c = centre(&s, k);
                let middle = pixel(Point::new(c.x, c.y + 10.0));
                assert_near(
                    px(&img, middle),
                    well(mode),
                    1.0,
                    &format!("{mode:?} {k:?}"),
                );
                for p in ring_pixels(c, 0.0, 28.0) {
                    assert_eq!(px(&img, p), px(&other, p), "{mode:?} {k:?} {p:?}");
                }
            }
        }
    }

    /// At a limit, as rest at the sweep's end — Freq `30000 Hz` the whole sweep (line at
    /// −100°, 0°, 100°; the gap stays the well), `10.000 Hz` no arc (track at −100°, 0°, 100°);
    /// Gain `+30.00 dB` / `-30.00 dB` from 0° to +140° / −140°; Q `40.000` to +140°, `0.025` to
    /// −140° (line at ± 70° on the value's side, track on the other). Both modes.
    #[test]
    fn knob_at_a_limit() {
        let high = bell(30_000.0, 30.0, 40.0);
        let low = bell(10.0, -30.0, 0.025);
        for mode in MODES {
            let (hi, lo) = (shot(&high, mode), shot(&low, mode));
            for deg in [-100.0, 0.0, 100.0] {
                let what = format!("{mode:?} Freq {deg}°");
                assert_near(
                    ring(&hi, &high, KnobId::Freq, deg),
                    line_1(mode),
                    1.0,
                    &what,
                );
                assert_near(ring(&lo, &low, KnobId::Freq, deg), track(mode), 1.0, &what);
            }
            let gap = ring(&hi, &high, KnobId::Freq, 180.0);
            assert_near(gap, well(mode), 1.0, &format!("{mode:?} the gap at 30 kHz"));
            for k in [KnobId::Gain, KnobId::Q] {
                let what = format!("{mode:?} {k:?}");
                assert_near(ring(&hi, &high, k, 70.0), line_1(mode), 1.0, &what);
                assert_near(ring(&hi, &high, k, -70.0), track(mode), 1.0, &what);
                assert_near(ring(&lo, &low, k, -70.0), line_1(mode), 1.0, &what);
                assert_near(ring(&lo, &low, k, 70.0), track(mode), 1.0, &what);
            }
        }
    }

    /// The same knob at every window size — the 70 × 70 pixels around each knob's
    /// centre are equal at 1187 × 712, 920 × 384 and 1899 × 1139 (Bell 1 kHz +6 dB Q 0.5) — and
    /// crisp where its centre falls on a pixel corner: in `knob-states` (centres on corners) the
    /// frequency knob's arc at 12 o'clock fills the rows 22 … 17 above its centre in the two
    /// columns beside it with one colour, its accent, and the rows 23 and 16 above are the well
    /// (no half-covered row). Both modes.
    #[test]
    fn knob_sizes() {
        for mode in MODES {
            let mut patches = Vec::new();
            for size in [REFERENCE_SIZE, SMALLEST_SIZE, LARGE] {
                let s = scene_at(size, Shape::Bell, 1_000.0, 6.0, 0.5);
                let img = shot(&s, mode);
                let patch: Vec<Vec<Rgb>> = KnobId::ALL
                    .iter()
                    .map(|&k| {
                        let (x0, y0) = pixel(centre(&s, k));
                        (-35..35)
                            .flat_map(|dy| (-35..35).map(move |dx| (x0 + dx, y0 + dy)))
                            .map(|p| px(&img, p))
                            .collect()
                    })
                    .collect();
                patches.push(patch);
            }
            assert!(patches[1] == patches[0], "{mode:?} 920 × 384");
            assert!(patches[2] == patches[0], "{mode:?} 1899 × 1139");

            let scene = crate::scenes::knob_states::knob_states();
            let img = shot(&scene, mode);
            let c = crate::scenes::knob_states::centres()[0];
            assert_eq!((c.x.fract(), c.y.fract()), (0.0, 0.0), "a pixel corner");
            let (cx, cy) = (c.x as i32, c.y as i32);
            for x in [cx - 1, cx] {
                for dy in 17..=22 {
                    let got = px(&img, (x, cy - dy));
                    assert_near(got, accent(mode), 1.0, &format!("{mode:?} row −{dy}"));
                }
                for dy in [16, 23] {
                    let got = px(&img, (x, cy - dy));
                    assert_near(got, well(mode), 1.0, &format!("{mode:?} row −{dy}"));
                }
            }
        }
    }

    // ---- Part b2: the default dot, the dimmed and the bypassed knob
    // (the bypassed block's knob group). Colours: `--bc-dial-default` = `--c-ink-2` 177 /
    // (93, 84, 105); `--bc-ink-dim` `#797979` / `#7F768A`; `--op-dim` 0.38; `--op-dim-text` 0.60 /
    // 0.74. A faded part is the part at 0.38 over what lies under it (the block's ground G,
    // measured at `panel_bare_point`, or the disc / track), ± 1 level a channel.

    /// `--bc-ink-dim`.
    fn ink_dim(mode: Mode) -> Rgb {
        match mode {
            Mode::Dark => [121.0; 3],
            Mode::Light => [127.0, 118.0, 138.0],
        }
    }

    /// `--c-ink-2` (`--bc-dial-default`, `--bc-text-2`).
    fn ink_2(mode: Mode) -> Rgb {
        match mode {
            Mode::Dark => [177.0; 3],
            Mode::Light => [93.0, 84.0, 105.0],
        }
    }

    /// `--op-dim-text`.
    fn dim_text(mode: Mode) -> f64 {
        match mode {
            Mode::Dark => 0.60,
            Mode::Light => 0.74,
        }
    }

    /// `part` at opacity `a` over `under`.
    fn over(under: Rgb, part: Rgb, a: f64) -> Rgb {
        [0, 1, 2].map(|i| under[i] + a * (part[i] - under[i]))
    }

    /// `part` at `--op-dim` 0.38 over `under`.
    fn faded(under: Rgb, part: Rgb) -> Rgb {
        over(under, part, 0.38)
    }

    /// The default dot's centre radius and radius (`--sz-dial-marker-at`,
    /// `--sz-dial-marker`).
    const DOT_AT: f64 = 23.6;
    const DOT_R: f64 = 1.8;

    /// The pixels wholly inside the circle `at` / `r`.
    fn inside(at: Point, r: f64) -> Vec<(i32, i32)> {
        let (x0, y0) = pixel(at);
        (y0 - 6..=y0 + 6)
            .flat_map(|y| (x0 - 6..=x0 + 6).map(move |x| (x, y)))
            .filter(|&p| span(at, p).1 <= r)
            .collect()
    }

    /// Knob `k`'s default dot's centre in `scene`: r 23.6 at 12 o'clock.
    fn dot(scene: &Scene, k: KnobId) -> Point {
        polar(centre(scene, k), 0.0, DOT_AT)
    }

    /// `scene` with its band bypassed.
    fn bypassed(mut scene: Scene) -> Scene {
        scene.state.snapshot.bands[0].params.enabled = false;
        scene
    }

    /// `scene` with its band at `slope`.
    fn sloped(mut scene: Scene, slope: Slope) -> Scene {
        scene.state.snapshot.bands[0].params.slope = slope;
        scene
    }

    /// Asserts every pixel wholly inside the circle `at` / `r` is `want` (± `tol`), and that
    /// there is one.
    fn all_inside(img: &Rendered, at: Point, r: f64, want: Rgb, tol: f64, what: &str) {
        let pixels = inside(at, r);
        assert!(!pixels.is_empty(), "{what}: no pixel wholly inside");
        for p in pixels {
            assert_near(px(img, p), want, tol, &format!("{what} {p:?}"));
        }
    }

    /// Asserts knob `k`'s label in `img` is drawn in a colour whose full-coverage composite over
    /// the ground `g` is `full`: no channel of any pixel of its box lies beyond `full` from `g`
    /// (± 1.5), and its fullest pixel reaches 0.9 of the way: the label is drawn, and in that
    /// colour (a fainter one would stop short of it, a stronger one would pass it). The box: its
    /// line box's rows (`LABEL_PX`) × the columns of its advance from the line box's left edge
    /// (`KnobId::label_line`; the labels beside the knobs, where ± 16
    /// columns round a short label's middle would reach the next disc).
    fn label_in(img: &Rendered, scene: &Scene, k: KnobId, g: Rgb, full: Rgb, what: &str) {
        use crate::knob::widget::LABEL_PX;
        let o = origin(scene);
        let line = k.label_line(o, scene.regions);
        let w = crate::bar::draw::advance(k.label(), crate::theme::FONT_SEMIBOLD, LABEL_PX);
        let (x, y) = pixel(line);
        let (xs, ys) = (x..=(line.x + w).ceil() as i32, y..=y + LABEL_PX as i32);
        let main = (0..3)
            .max_by(|&a, &b| (full[a] - g[a]).abs().total_cmp(&(full[b] - g[b]).abs()))
            .expect("three channels");
        let mut most: f64 = 0.0;
        for y in ys {
            for x in xs.clone() {
                let got = px(img, (x, y));
                for i in 0..3 {
                    let (d, reach) = (got[i] - g[i], full[i] - g[i]);
                    let beyond = d * reach.signum() - reach.abs();
                    assert!(
                        beyond <= 1.5,
                        "{what} {k:?} ({x}, {y}): {got:?}, full {full:?}"
                    );
                }
                most = most.max((got[main] - g[main]) / (full[main] - g[main]));
            }
        }
        assert!(
            most >= 0.9,
            "{what} {k:?}: the label reaches {most:.2} of its colour"
        );
    }

    /// The gain and Q knobs draw a default dot of r 1.8 in `--bc-dial-default` at
    /// r 23.6 on the default's angle, 12 o'clock — every pixel wholly inside it is `--c-ink-2`;
    /// on r 23.6 at ± 15° the disc is the well (one dot); the frequency knob has none (the same
    /// pixels are the well). Bell 1 kHz +12 dB Q 8 (both heads away from 12 o'clock). On the
    /// default (0 dB, Q 1) the head covers the dot's lower rows and its top shows above: the
    /// pixels wholly inside the dot and wholly beyond r 23.5 (the head's reach) are `--c-ink-2`.
    /// A dimmed gain (Low Cut) takes `--bc-ink-dim`; a bypassed band's dots are `--c-ink-2` at
    /// `--op-dim` over the disc. Both modes.
    #[test]
    fn knob_default_dot() {
        let s = bell(1_000.0, 12.0, 8.0);
        let on_default = bell(1_000.0, 0.0, 1.0);
        let cut = scene_at(REFERENCE_SIZE, Shape::LowCut, 1_000.0, 12.0, 8.0);
        let off = bypassed(bell(1_000.0, 12.0, 8.0));
        for mode in MODES {
            let img = shot(&s, mode);
            for k in [KnobId::Gain, KnobId::Q] {
                let what = format!("{mode:?} {k:?} dot");
                all_inside(&img, dot(&s, k), DOT_R, ink_2(mode), 1.0, &what);
                for deg in [-15.0, 15.0] {
                    let p = pixel(polar(centre(&s, k), deg, DOT_AT));
                    let what = format!("{mode:?} {k:?} r 23.6 at {deg}°");
                    assert_near(px(&img, p), well(mode), 1.0, &what);
                }
            }
            let what = format!("{mode:?} Freq: no dot");
            all_inside(&img, dot(&s, KnobId::Freq), DOT_R, well(mode), 1.0, &what);
            let img = shot(&on_default, mode);
            for k in [KnobId::Gain, KnobId::Q] {
                let c = centre(&on_default, k);
                let top: Vec<_> = inside(dot(&on_default, k), DOT_R)
                    .into_iter()
                    .filter(|&p| span(c, p).0 >= 23.5)
                    .collect();
                assert!(!top.is_empty(), "{mode:?} {k:?}: the dot's top");
                for p in top {
                    let what = format!("{mode:?} {k:?} on the default, above the head {p:?}");
                    assert_near(px(&img, p), ink_2(mode), 2.0, &what);
                }
            }
            let img = shot(&cut, mode);
            let what = format!("{mode:?} dimmed Gain dot");
            all_inside(
                &img,
                dot(&cut, KnobId::Gain),
                DOT_R,
                ink_dim(mode),
                1.0,
                &what,
            );
            let img = shot(&off, mode);
            for k in [KnobId::Gain, KnobId::Q] {
                let want = faded(well(mode), ink_2(mode));
                let what = format!("{mode:?} {k:?} bypassed dot");
                all_inside(&img, dot(&off, k), DOT_R, want, 1.0, &what);
            }
        }
    }

    /// The one dimmed rule (part b2's lines; b3 adds the pointer's): what dims is the
    /// ground — disc, track and arc each at `--op-dim` over the block's ground G — and every mark
    /// on it takes `--bc-ink-dim` at full strength. (a) A Low Cut's GAIN (its gain +6 dB kept):
    /// the disc and the track faded, no arc and no head (the track faded at 14° and 28°, where a
    /// Bell's +6 dB arc and head lie), the dot and the label in the dim ink. Its Q, at 12 dB/oct,
    /// is lit (dot `--c-ink-2`). (b) Q at 6 dB/oct (Q 8): only the label and the dot dim — the
    /// disc the well, the arc band 1's line at 30°, the head `--c-ink`. (c) Q of a Brickwall Low
    /// Cut and of Even Tilt (Q 8): the disc, the track (−100°) and the arc (30°) faded, the head,
    /// the dot and the label in the dim ink. A label in the dim ink: no pixel beyond it from G.
    /// Both modes.
    #[test]
    fn knob_dimmed() {
        let cut = scene_at(REFERENCE_SIZE, Shape::LowCut, 1_000.0, 6.0, 8.0);
        let six = sloped(cut.clone(), Slope::DbPerOct(6.0));
        let wall = sloped(cut.clone(), Slope::Brickwall);
        let tilt = scene_at(REFERENCE_SIZE, Shape::FlatTilt, 1_000.0, 6.0, 8.0);
        for mode in MODES {
            // (a)
            let img = shot(&cut, mode);
            let g = ground(&img, &cut);
            let c = centre(&cut, KnobId::Gain);
            let middle = pixel(Point::new(c.x, c.y + 10.0));
            let what = format!("{mode:?} (a) disc");
            assert_near(px(&img, middle), faded(g, well(mode)), 1.0, &what);
            for deg in [14.0, 28.0, -100.0] {
                let got = ring(&img, &cut, KnobId::Gain, deg);
                let what = format!("{mode:?} (a) the track faded at {deg}°");
                assert_near(got, faded(g, track(mode)), 1.0, &what);
            }
            let what = format!("{mode:?} (a) dot");
            all_inside(
                &img,
                dot(&cut, KnobId::Gain),
                DOT_R,
                ink_dim(mode),
                1.0,
                &what,
            );
            label_in(&img, &cut, KnobId::Gain, g, ink_dim(mode), "(a) label");
            let what = format!("{mode:?} 12 dB/oct: Q's dot lit");
            all_inside(&img, dot(&cut, KnobId::Q), DOT_R, ink_2(mode), 1.0, &what);
            // (b)
            let img = shot(&six, mode);
            let q = centre(&six, KnobId::Q);
            let what = format!("{mode:?} (b) dot");
            all_inside(&img, dot(&six, KnobId::Q), DOT_R, ink_dim(mode), 1.0, &what);
            let h = head(&six, KnobId::Q, super::angle(KnobId::Q, &six));
            let what = format!("{mode:?} (b) head as at rest");
            all_inside(&img, h, HEAD_R, ink(mode), 1.0, &what);
            let middle = pixel(Point::new(q.x, q.y + 10.0));
            let what = format!("{mode:?} (b) disc as at rest");
            assert_near(px(&img, middle), well(mode), 1.0, &what);
            let what = format!("{mode:?} (b) arc as at rest");
            assert_near(ring(&img, &six, KnobId::Q, 30.0), line_1(mode), 1.0, &what);
            label_in(
                &img,
                &six,
                KnobId::Q,
                ground(&img, &six),
                ink_dim(mode),
                "(b)",
            );
            // (c)
            for (case, s) in [("Brickwall", &wall), ("Even Tilt", &tilt)] {
                let img = shot(s, mode);
                let g = ground(&img, s);
                let q = centre(s, KnobId::Q);
                let middle = pixel(Point::new(q.x, q.y + 10.0));
                let what = format!("{mode:?} (c) {case} disc");
                assert_near(px(&img, middle), faded(g, well(mode)), 1.0, &what);
                let what = format!("{mode:?} (c) {case} track");
                let got = ring(&img, s, KnobId::Q, -100.0);
                assert_near(got, faded(g, track(mode)), 1.0, &what);
                let what = format!("{mode:?} (c) {case} arc");
                let got = ring(&img, s, KnobId::Q, 30.0);
                assert_near(got, faded(g, line_1(mode)), 1.0, &what);
                let h = head(s, KnobId::Q, super::angle(KnobId::Q, s));
                let what = format!("{mode:?} (c) {case} head");
                all_inside(&img, h, HEAD_R, ink_dim(mode), 1.0, &what);
                let what = format!("{mode:?} (c) {case} dot");
                all_inside(&img, dot(s, KnobId::Q), DOT_R, ink_dim(mode), 1.0, &what);
                label_in(&img, s, KnobId::Q, g, ink_dim(mode), case);
            }
            // Part b3: the pointer's lines.
            b3::knob_dimmed_pointer_lines(mode);
        }
    }

    /// A bypassed band's knob group — value arc, default dot,
    /// head — is one layer at `--op-dim` over the disc and the track, each part opaque inside it;
    /// disc and track as at rest. Bell 1 kHz +3 dB Q 8, bypassed: every knob's disc middle is the
    /// well and the track at −100° on Q is the track; the Freq arc at −60° is band 1's line at
    /// 0.38 over the track; each head (the Gain head at 14°) is `--c-ink` at 0.38 over the track
    /// on its middle (the ≥ 30 pixels wholly inside it and wholly in r 16 … 22) and over the disc
    /// on its radial sides (the ≥ 2 of the three heads wholly inside one and wholly in r ≤ 16 or
    /// ≥ 22); the dots
    /// `--c-ink-2` at 0.38 over the disc. The labels: `--c-ink-2` at `--op-dim-text` — no pixel
    /// beyond its full-coverage composite over G; in light, over the unchanged `--c-drawer`
    /// `#DFD9E7`, that composite is T3's (126.80, 118.58, 137.76). (The value line,
    /// `--c-ink`, is part c6's.) Both modes.
    #[test]
    fn knob_bypassed() {
        let s = bypassed(bell(1_000.0, 3.0, 8.0));
        for mode in MODES {
            let img = shot(&s, mode);
            for k in KnobId::ALL {
                let c = centre(&s, k);
                let middle = pixel(Point::new(c.x, c.y + 10.0));
                let what = format!("{mode:?} {k:?} disc as at rest");
                assert_near(px(&img, middle), well(mode), 1.0, &what);
            }
            let what = format!("{mode:?} track as at rest");
            assert_near(ring(&img, &s, KnobId::Q, -100.0), track(mode), 1.0, &what);
            let want = faded(track(mode), line_1(mode));
            let what = format!("{mode:?} arc in the layer");
            assert_near(ring(&img, &s, KnobId::Freq, -60.0), want, 1.0, &what);
            // Every knob's head (with the knob centres on pixel corners, the
            // Gain head's radial sides hold one whole pixel; the three heads together hold the
            // ≥ 2 the check needs).
            let mut sides = 0;
            for k in KnobId::ALL {
                let c = centre(&s, k);
                let h = head(&s, k, super::angle(k, &s));
                let mut middle = 0;
                for p in inside(h, HEAD_R) {
                    let (near, far) = span(c, p);
                    let under = if near >= 16.0 && far <= 22.0 {
                        middle += 1;
                        track(mode)
                    } else if far <= 16.0 || near >= 22.0 {
                        sides += 1;
                        well(mode)
                    } else {
                        continue;
                    };
                    let what = format!("{mode:?} {k:?} head {p:?}");
                    assert_near(px(&img, p), faded(under, ink(mode)), 1.0, &what);
                }
                assert!(middle >= 30, "{k:?}: {middle}");
            }
            assert!(sides >= 2, "{sides}");
            for k in [KnobId::Gain, KnobId::Q] {
                let want = faded(well(mode), ink_2(mode));
                let what = format!("{mode:?} {k:?} dot in the layer");
                all_inside(&img, dot(&s, k), DOT_R, want, 1.0, &what);
            }
            let g = ground(&img, &s);
            let full = over(g, ink_2(mode), dim_text(mode));
            if mode == Mode::Light {
                assert_near(g, [223.0, 217.0, 231.0], 1.0, "the light block, unchanged");
                assert_near(full, [126.80, 118.58, 137.76], 1.0, "T3's composite");
            }
            for k in KnobId::ALL {
                label_in(&img, &s, k, g, full, &format!("{mode:?} bypassed label"));
            }
        }
    }

    /// The ring r 22 … 25 between the track and the disc's edge — the 1.1 control's
    /// room — holds nothing but the default dot (and the head's outer 1.5 px): on
    /// the Gain knob every pixel wholly in r 22 … 25 and wholly outside the dot and the head is
    /// the disc — the well, faded over G for a Low Cut's dimmed GAIN (which has no head). Bell
    /// 1 kHz at 0, +3, +30 and −30 dB, bypassed at +6 dB, and a Low Cut. Both modes.
    #[test]
    fn knob_room_kept_empty() {
        let states = [
            (bell(1_000.0, 0.0, 1.0), true),
            (bell(1_000.0, 3.0, 1.0), true),
            (bell(1_000.0, 30.0, 1.0), true),
            (bell(1_000.0, -30.0, 1.0), true),
            (bypassed(bell(1_000.0, 6.0, 1.0)), true),
            (
                scene_at(REFERENCE_SIZE, Shape::LowCut, 1_000.0, 0.0, 1.0),
                false,
            ),
        ];
        for mode in MODES {
            for (s, shows_value) in &states {
                let img = shot(s, mode);
                let c = centre(s, KnobId::Gain);
                let (d, h) = (
                    dot(s, KnobId::Gain),
                    head(s, KnobId::Gain, super::angle(KnobId::Gain, s)),
                );
                let disc = if *shows_value {
                    well(mode)
                } else {
                    faded(ground(&img, s), well(mode))
                };
                let room: Vec<_> = ring_pixels(c, 22.0, 25.0)
                    .into_iter()
                    .filter(|&p| span(d, p).0 >= DOT_R)
                    .filter(|&p| !*shows_value || span(h, p).0 >= HEAD_R)
                    .collect();
                assert!(room.len() > 120, "{}", room.len());
                for p in room {
                    let what = format!("{mode:?} room {p:?}");
                    assert_near(px(&img, p), disc, 1.0, &what);
                }
            }
        }
    }

    /// With the
    /// shown band bypassed the knob group is dimmed as the bypassed form draws it — and the same with
    /// several bands when the shown band (the first selected) is bypassed, the arc then
    /// in the several-bands tone `--c-ink-2`. Bell 1 kHz +3 dB Q 8 bypassed, alone and with a
    /// 3 kHz Bell also selected: every disc middle the well; the Freq arc at −60° the accent at
    /// 0.38 over the track; the Gain head's middle `--c-ink` at 0.38 over the track; the dots
    /// `--c-ink-2` at 0.38 over the disc; the labels `--c-ink-2` at `--op-dim-text`. Both modes.
    #[test]
    fn knob_group_in_the_bypassed_block() {
        let one = bypassed(bell(1_000.0, 3.0, 8.0));
        let mut several = one.clone();
        let other = BandParams {
            freq_hz: 3_000.0,
            enabled: true,
            ..several.state.snapshot.bands[0].params
        };
        several.state.snapshot.bands[1] = BandSlot {
            used: true,
            params: other,
            solo: false,
        };
        several.state.selection = [0, 1].into_iter().filter_map(BandId::new).collect();
        for mode in MODES {
            for (s, multi) in [(&one, false), (&several, true)] {
                let app = s.app();
                let m = Model::of(app.state()).expect("a panel");
                assert!(
                    m.dims.bypassed && m.multi == multi,
                    "{multi}: the shown band bypassed"
                );
                assert_eq!(m.band.index(), 0, "the shown band");
                let tone = if multi { ink_2(mode) } else { line_1(mode) };
                let img = shot(s, mode);
                let what = |part: &str| format!("{mode:?} several {multi}: {part}");
                for k in KnobId::ALL {
                    let c = centre(s, k);
                    let middle = pixel(Point::new(c.x, c.y + 10.0));
                    assert_near(px(&img, middle), well(mode), 1.0, &what("disc"));
                }
                let got = ring(&img, s, KnobId::Freq, -60.0);
                assert_near(got, faded(track(mode), tone), 1.0, &what("arc"));
                let c = centre(s, KnobId::Gain);
                let h = head(s, KnobId::Gain, super::angle(KnobId::Gain, s));
                let middle: Vec<_> = inside(h, HEAD_R)
                    .into_iter()
                    .filter(|&p| span(c, p).0 >= 16.0 && span(c, p).1 <= 22.0)
                    .collect();
                assert!(middle.len() >= 30, "{}", middle.len());
                for p in middle {
                    let want = faded(track(mode), ink(mode));
                    assert_near(px(&img, p), want, 1.0, &what("head"));
                }
                for k in [KnobId::Gain, KnobId::Q] {
                    let want = faded(well(mode), ink_2(mode));
                    all_inside(&img, dot(s, k), DOT_R, want, 1.0, &what("dot"));
                }
                let g = ground(&img, s);
                let full = over(g, ink_2(mode), dim_text(mode));
                for k in KnobId::ALL {
                    label_in(&img, s, k, g, full, &what("label"));
                }
            }
        }
    }

    /// Not a check: writes the b2 states for the design audit — each knob at rest with its
    /// default dot (Bell 1 kHz +12 dB Q 8) and on its default (0 dB, Q 1), a Low Cut's gainless
    /// GAIN with its Q lit, Q on a 6 dB/oct cut, Q on a Brickwall cut and on Even Tilt, a bypassed
    /// band, and the rest frame at 920 × 384 and 1899 × 1139 — each a 300 × 120 crop around the
    /// GAIN knob (the 1.1 room is the GAIN disc's ring r 22 … 25) — to
    /// `$KNOB_B2_RENDERS/<mode>-<state>.png` (committed under
    /// the scenes folder's b2 states). By hand: `KNOB_B2_RENDERS=<dir> cargo test -p
    /// sauceeq-ui --features render -- --ignored b2_state_renders`.
    #[test]
    #[ignore = "writes the design audit's renders; run by hand"]
    fn b2_state_renders() {
        let Some(dir) = std::env::var_os("KNOB_B2_RENDERS") else {
            return;
        };
        let cut = |slope: Slope| {
            sloped(
                scene_at(REFERENCE_SIZE, Shape::LowCut, 1_000.0, 0.0, 8.0),
                slope,
            )
        };
        let states = [
            ("rest", bell(1_000.0, 12.0, 8.0)),
            ("on-default", bell(1_000.0, 0.0, 1.0)),
            ("lowcut-gainless-gain", cut(Slope::DbPerOct(12.0))),
            ("lowcut-6db-dimmed-q", cut(Slope::DbPerOct(6.0))),
            ("lowcut-brickwall-dimmed-q", cut(Slope::Brickwall)),
            (
                "eventilt-dimmed-q",
                scene_at(REFERENCE_SIZE, Shape::FlatTilt, 1_000.0, 3.0, 8.0),
            ),
            ("bypassed", bypassed(bell(1_000.0, 3.0, 8.0))),
            (
                "size-920x384",
                scene_at(SMALLEST_SIZE, Shape::Bell, 1_000.0, 12.0, 8.0),
            ),
            (
                "size-1899x1139",
                scene_at(LARGE, Shape::Bell, 1_000.0, 12.0, 8.0),
            ),
        ];
        write_crops(&std::path::PathBuf::from(dir), &states);
    }

    /// Writes each state's 300 × 120 crop around its GAIN knob, both modes, as
    /// `<dir>/<mode>-<state>.png`.
    fn write_crops(dir: &std::path::Path, states: &[(&str, Scene)]) {
        let crop = |img: &Rendered, c: Point| {
            let (w, h) = (300_i32, 120_i32);
            let x0 = (c.x as i32 - w / 2).clamp(0, img.width as i32 - w);
            let y0 = (c.y as i32 - h / 2).clamp(0, img.height as i32 - h);
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for row in y0..y0 + h {
                let i = ((row as u32 * img.width + x0 as u32) * 4) as usize;
                rgba.extend_from_slice(&img.rgba[i..i + (w * 4) as usize]);
            }
            let (width, height) = (w as u32, h as u32);
            Rendered {
                width,
                height,
                rgba,
            }
        };
        for mode in MODES {
            for (state, s) in states {
                let img = crop(&shot(s, mode), centre(s, KnobId::Gain));
                let png = crate::scenes::render::encode_png(&img).expect("png");
                let name = format!("{}-{state}.png", format!("{mode:?}").to_lowercase());
                crate::scenes::render::write_png(&dir.join(name), &png).expect("write");
            }
        }
    }

    /// Not a check: writes the b1 states for the design audit — the three knobs at rest (Bell
    /// 1 kHz +6 dB Q 0.5), at both limits (30 kHz +30 dB Q 40; 10 Hz −30 dB Q 0.025), on their
    /// origins (10 Hz 0 dB Q 1), a Low Cut's dimmed GAIN (and a 6 dB/oct one's dimmed Q), and the
    /// rest frame at 920 × 384 and 1899 × 1139 — each a 300 × 120 crop around the GAIN knob — to
    /// `$KNOB_B1_RENDERS/<mode>-<state>.png` (committed under
    /// the scenes folder's b1 states). By hand: `KNOB_B1_RENDERS=<dir> cargo test -p
    /// sauceeq-ui --features render -- --ignored b1_state_renders`.
    #[test]
    #[ignore = "writes the design audit's renders; run by hand"]
    fn b1_state_renders() {
        let Some(dir) = std::env::var_os("KNOB_B1_RENDERS") else {
            return;
        };
        let six = |shape: Shape| {
            let mut s = scene_at(REFERENCE_SIZE, shape, 1_000.0, 0.0, 1.0);
            s.state.snapshot.bands[0].params.slope = Slope::DbPerOct(6.0);
            s
        };
        let states = [
            ("rest", bell(1_000.0, 6.0, 0.5)),
            ("limits-high", bell(30_000.0, 30.0, 40.0)),
            ("limits-low", bell(10.0, -30.0, 0.025)),
            ("on-origin", bell(10.0, 0.0, 1.0)),
            (
                "lowcut-dimmed-gain",
                scene_at(REFERENCE_SIZE, Shape::LowCut, 1_000.0, 0.0, 1.0),
            ),
            ("lowcut-6db-dimmed-gain-q", six(Shape::LowCut)),
            (
                "size-920x384",
                scene_at(SMALLEST_SIZE, Shape::Bell, 1_000.0, 6.0, 0.5),
            ),
            (
                "size-1899x1139",
                scene_at(LARGE, Shape::Bell, 1_000.0, 6.0, 0.5),
            ),
        ];
        write_crops(&std::path::PathBuf::from(dir), &states);
    }

    // ---- Part b3: hover, press, reset, several bands, 24 bands (the dimmed knob's
    // pointer lines). Colours:
    // band 1's pop `--band-1-pop` (91, 140, 255) and band 3's (47, 210, 122) in both
    // modes; `--band-multi-pop` (109, 109, 109) dark, (201, 193, 212) light; `--op-well-hover`
    // 0.18 dark / 0.22 light, `--op-well-press` 0.32 / 0.40. A tinted disc is the pop at that
    // opacity over `--c-well`, ± 1 level a channel.
    mod b3 {
        use std::sync::Arc;

        use iced::advanced::clipboard;
        use iced::advanced::renderer::{Headless, Style};
        use iced::keyboard::{self, Modifiers};
        use iced::theme::Base;
        use iced::widget::container;
        use iced::{Element, Event, Length, Padding, Pixels, Point, Renderer, Size, Theme, mouse};
        use iced_test::runtime::UserInterface;
        use iced_test::runtime::user_interface::Cache;
        use sauceeq_dsp::band::{BandId, BandParams, Shape, Slope};
        use sauceeq_dsp::units::{freq, q};

        use super::{
            DOT_R, HEAD_R, MODES, Rgb, all_inside, assert_near, bell, centre, dot, faded, ink,
            ink_2, line_1, over, pixel, polar, px, ring, shot, span, track, well,
        };
        use crate::app::{Message, SauceApp};
        use crate::backend::{BandSlot, EqSnapshot, MockBackend};
        use crate::graph::draw::nodes;
        use crate::graph::layout::Layout;
        use crate::knob::widget::{
            ArcOrigin, Dimmed, Knob, KnobGeometry, KnobOutput, KnobSize, REFERENCE_BASE_DIAMETER,
            angle_deg,
        };
        use crate::panel::{KnobId, Model, PanelButton};
        use crate::regions::Regions;
        use crate::scenes::render::Rendered;
        use crate::scenes::{REFERENCE_SIZE, Scene};
        use crate::theme::{self, Mode};

        /// Band 1's pop, both modes.
        const POP_1: Rgb = [91.0, 140.0, 255.0];
        /// Band 3's pop, both modes.
        const POP_3: Rgb = [47.0, 210.0, 122.0];

        /// `--band-multi-pop` (dark `#6D6D6D`).
        fn multi_pop(mode: Mode) -> Rgb {
            match mode {
                Mode::Dark => [109.0; 3],
                Mode::Light => [201.0, 193.0, 212.0],
            }
        }

        /// `--op-well-hover` (0.22 light / 0.18 dark).
        fn op_hover(mode: Mode) -> f64 {
            match mode {
                Mode::Dark => 0.18,
                Mode::Light => 0.22,
            }
        }

        /// `--op-well-press` (0.40 light / 0.32 dark).
        fn op_press(mode: Mode) -> f64 {
            match mode {
                Mode::Dark => 0.32,
                Mode::Light => 0.40,
            }
        }

        /// The disc lit by `pop` at `op` over the well.
        fn lit(mode: Mode, pop: Rgb, op: f64) -> Rgb {
            over(well(mode), pop, op)
        }

        /// The press disc's radius of knob `k` (Ø 56, 64.96 for gain).
        fn press_r(k: KnobId) -> f32 {
            match k {
                KnobId::Gain => 32.48,
                KnobId::Freq | KnobId::Q => 28.0,
            }
        }

        /// The disc's middle sample: 10 px below the centre (inside r 14.5, clear of the track,
        /// the head and the default dot).
        fn middle(c: Point) -> (i32, i32) {
            pixel(Point::new(c.x, c.y + 10.0))
        }

        /// The 70 × 70 pixels around `c`.
        fn patch(img: &Rendered, c: Point) -> Vec<Rgb> {
            let (x0, y0) = pixel(c);
            (-35..35)
                .flat_map(|dy| (-35..35).map(move |dx| (x0 + dx, y0 + dy)))
                .map(|p| px(img, p))
                .collect()
        }

        /// `scene` with the pointer at `p`.
        fn pointed(mut scene: Scene, p: Point) -> Scene {
            scene.state.cursor = Some(p);
            scene
        }

        /// `scene` with a second Bell (3 kHz, the shown band's gain and Q) used and selected
        /// after the first: several bands, the first shown.
        fn several(mut scene: Scene) -> Scene {
            let other = BandParams {
                freq_hz: 3_000.0,
                shape: Shape::Bell,
                slope: Slope::DbPerOct(12.0),
                enabled: true,
                ..scene.state.snapshot.bands[0].params
            };
            scene.state.snapshot.bands[1] = BandSlot {
                used: true,
                params: other,
                solo: false,
            };
            scene.state.selection = [0, 1].into_iter().filter_map(BandId::new).collect();
            scene
        }

        /// `scene` with its one band moved to slot `index` (0-based) and selected there.
        fn in_slot(mut scene: Scene, index: u8) -> Scene {
            let slot = scene.state.snapshot.bands[0];
            scene.state.snapshot.bands[0] = BandSlot::default();
            scene.state.snapshot.bands[usize::from(index)] = slot;
            scene.state.selection = BandId::new(index).into_iter().collect();
            scene
        }

        /// The headless tiny-skia renderer.
        fn headless() -> Renderer {
            iced::futures::executor::block_on(<Renderer as Headless>::new(
                theme::FONT,
                Pixels(16.0),
                Some("tiny-skia"),
            ))
            .expect("headless renderer")
        }

        /// What a [`Rig`] drives: an element built for every pass, and what its messages do.
        trait Host {
            type Msg: Clone + std::fmt::Debug;
            fn element(&self) -> Element<'_, Self::Msg>;
            fn handle(&mut self, message: Self::Msg);
        }

        /// The product app (`SauceApp` on `Regions::PRODUCT`).
        impl Host for SauceApp {
            type Msg = Message;
            fn element(&self) -> Element<'_, Message> {
                self.view()
            }
            fn handle(&mut self, message: Message) {
                self.update(message);
            }
        }

        /// A lone knob (Q 8 on Q's origin, band 1's colours) on a flat ground in a window of its
        /// own: the knob's own drawing, without the panel's routing.
        struct Lone {
            dimmed: Dimmed,
            /// An app in the window's mode: its view applies the mode the knob is drawn in.
            app: SauceApp,
        }

        /// The lone knob's window and its box's offset from the window's corner.
        const LONE_SIZE: Size = Size::new(300.0, 120.0);
        const LONE_PAD: f32 = 40.0;

        impl Lone {
            /// The lone knob's centre in its window.
            fn centre() -> Point {
                let g = KnobGeometry::new(KnobSize::Normal, REFERENCE_BASE_DIAMETER);
                Point::new(LONE_PAD + g.centre.x, LONE_PAD + g.centre.y)
            }
        }

        impl Host for Lone {
            type Msg = KnobOutput;
            fn element(&self) -> Element<'_, KnobOutput> {
                let _ = self.app.view();
                let palette = theme::palette();
                let ground = palette.panel_bg;
                let knob = Knob::new("Q", q::q_to_normalized(8.0), |o| o)
                    .size(KnobSize::Normal, REFERENCE_BASE_DIAMETER)
                    .arc_origin(ArcOrigin::Default(q::q_to_normalized(q::Q_DEFAULT)))
                    .accent(palette.band_colour(0))
                    .dimmed(self.dimmed)
                    .ground(ground);
                container(knob)
                    .padding(Padding::default().top(LONE_PAD).left(LONE_PAD))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(ground.into()),
                        ..container::Style::default()
                    })
                    .into()
            }
            fn handle(&mut self, _message: KnobOutput) {}
        }

        /// `host` driven one event at a time as the shell drives it (build from its element with
        /// the last cache, update with the event and the cursor, then each message), in `mode`.
        struct Rig<H: Host> {
            host: H,
            renderer: Renderer,
            cache: Cache,
            cursor: mouse::Cursor,
            size: Size,
        }

        impl<H: Host> Rig<H> {
            /// `host` in a `size` window (its element applies its own mode).
            fn hosting(host: H, size: Size) -> Self {
                Rig {
                    host,
                    renderer: headless(),
                    cache: Cache::default(),
                    cursor: mouse::Cursor::Unavailable,
                    size,
                }
            }

            fn send(&mut self, event: Event) {
                if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
                    self.cursor = mouse::Cursor::Available(position);
                }
                let cache = std::mem::take(&mut self.cache);
                let (size, cursor) = (self.size, self.cursor);
                let mut messages = Vec::new();
                let r = &mut self.renderer;
                let mut ui = UserInterface::build(self.host.element(), size, cache, r);
                let events = [event];
                let _ = ui.update(&events, cursor, r, &mut clipboard::Null, &mut messages);
                self.cache = ui.into_cache();
                for m in messages {
                    self.host.handle(m);
                }
            }

            fn move_to(&mut self, p: Point) {
                self.send(Event::Mouse(mouse::Event::CursorMoved { position: p }));
            }

            fn press(&mut self) {
                self.send(Event::Mouse(mouse::Event::ButtonPressed(
                    mouse::Button::Left,
                )));
            }

            fn release(&mut self) {
                self.send(Event::Mouse(mouse::Event::ButtonReleased(
                    mouse::Button::Left,
                )));
            }

            fn mods(&mut self, m: Modifiers) {
                self.send(Event::Keyboard(keyboard::Event::ModifiersChanged(m)));
            }

            /// A click where the pointer is, with `m` held.
            fn click_with(&mut self, m: Modifiers) {
                self.mods(m);
                self.press();
                self.release();
                self.mods(Modifiers::empty());
            }

            /// One redraw pass, `draw` and a tiny-skia screenshot.
            fn frame(&mut self) -> Rendered {
                let cache = std::mem::take(&mut self.cache);
                let (size, cursor) = (self.size, self.cursor);
                let r = &mut self.renderer;
                let mut ui = UserInterface::build(self.host.element(), size, cache, r);
                let mut messages = Vec::new();
                let redraw = [Event::Window(iced::window::Event::RedrawRequested(
                    std::time::Instant::now(),
                ))];
                let _ = ui.update(&redraw, cursor, r, &mut clipboard::Null, &mut messages);
                assert!(messages.is_empty(), "a redraw publishes nothing");
                let theme = Theme::Dark;
                let base = theme.base();
                let text_color = base.text_color;
                ui.draw(r, &theme, &Style { text_color }, cursor);
                let (width, height) = (size.width as u32, size.height as u32);
                let rgba = r.screenshot(Size::new(width, height), 1.0, base.background_color);
                self.cache = ui.into_cache();
                Rendered {
                    width,
                    height,
                    rgba,
                }
            }
        }

        /// The product app holding `bands` (all used), the first `selected` of them selected.
        fn app(bands: &[BandParams], selected: usize, mode: Mode) -> Rig<SauceApp> {
            let mut snapshot = EqSnapshot::default();
            for (slot, &params) in snapshot.bands.iter_mut().zip(bands) {
                *slot = BandSlot {
                    used: true,
                    params,
                    solo: false,
                };
            }
            let mock = MockBackend::new(snapshot);
            let app = SauceApp::with_regions(Arc::new(mock), &Regions::PRODUCT).with_mode(mode);
            let mut rig = Rig::hosting(app, REFERENCE_SIZE);
            rig.host.handle(Message::Resized(REFERENCE_SIZE));
            let ids = rig.host.state().used_bands();
            for (i, &id) in ids.iter().take(selected).enumerate() {
                if i == 0 {
                    rig.host.state_mut().select_only(id);
                } else {
                    rig.host.state_mut().toggle_select(id);
                }
            }
            rig
        }

        /// The lone knob, dimmed as `dimmed`, in `mode`.
        fn lone(dimmed: Dimmed, mode: Mode) -> Rig<Lone> {
            let backend = Arc::new(MockBackend::new(EqSnapshot::default()));
            let app = SauceApp::with_regions(backend, &Regions::PRODUCT).with_mode(mode);
            Rig::hosting(Lone { dimmed, app }, LONE_SIZE)
        }

        /// The panel's model in the app.
        fn model(rig: &Rig<SauceApp>) -> Model {
            Model::of(rig.host.state()).expect("a panel")
        }

        /// Knob `k`'s centre in the app (the product layout's accessors).
        fn knob_at(rig: &Rig<SauceApp>, k: KnobId) -> Point {
            let regions = rig.host.regions();
            let o =
                crate::panel::widget::origin(&model(rig), REFERENCE_SIZE, regions).expect("fits");
            k.centre_on(o, regions)
        }

        /// Knob `k`'s value angle in the app (the shown band's value at the function's law).
        fn angle_in(rig: &Rig<SauceApp>, k: KnobId) -> f64 {
            angle_deg(crate::panel::gesture::normalised(k, &model(rig).shown))
        }

        /// The shown band's values in the app.
        fn shown(rig: &Rig<SauceApp>) -> BandParams {
            model(rig).shown
        }

        /// The drawn centre of `band`'s dot in the app (`nodes::centre` on the app's layout).
        fn dot_at(rig: &Rig<SauceApp>, band: &BandParams) -> Point {
            let state = rig.host.state();
            let layout = Layout::new(
                REFERENCE_SIZE,
                rig.host.regions(),
                state.snapshot.display_range,
                state.view,
            );
            nodes::centre(band, &layout)
        }

        /// A Bell at `hz`, `db`, `q` (12 dB/oct).
        fn bell_at(hz: f64, db: f64, q: f64) -> BandParams {
            BandParams {
                shape: Shape::Bell,
                slope: Slope::DbPerOct(12.0),
                freq_hz: hz,
                gain_db: db,
                q,
                enabled: true,
            }
        }

        /// Asserts the head lies at `deg` on knob `c` in `img`: every pixel wholly inside r 4.0
        /// around its centre (r 19 at `deg`) is `--c-ink` — the head found ± 0.5 px.
        fn head_at(img: &Rendered, c: Point, deg: f64, mode: Mode, what: &str) {
            all_inside(img, polar(c, deg, 19.0), HEAD_R - 0.5, ink(mode), 2.0, what);
        }

        /// With the pointer in a knob's press disc — on its centre, and in the ring of
        /// the press disc outside the drawn disc (r 27 of 28; r 31.48 of 32.48 for gain) — a
        /// disc of r 25 in band 1's pop at `--op-well-hover` lies over the well and under the
        /// track: the disc's middle is the lit disc, the track past the value's arc and the arc
        /// at −60° keep their colours, and of the three knobs' 70 × 70 pixels every one that
        /// differs from the rest frame lies inside r 25 of that knob (the other knobs unchanged;
        /// the value tooltip is drawn apart). Just outside the press disc (r 29; 33.48) the
        /// knob is at rest. Bell 1 kHz +6 dB Q 0.5, both modes.
        #[test]
        fn knob_hover_tint() {
            let rest = bell(1_000.0, 6.0, 0.5);
            for mode in MODES {
                let base = shot(&rest, mode);
                for k in KnobId::ALL {
                    let c = centre(&rest, k);
                    let ring_point = Point::new(c.x, c.y + press_r(k) - 1.0);
                    for p in [c, ring_point] {
                        let s = pointed(rest.clone(), p);
                        let img = shot(&s, mode);
                        let what = format!("{mode:?} {k:?} pointer at {p:?}");
                        let want = lit(mode, POP_1, op_hover(mode));
                        assert_near(px(&img, middle(c)), want, 1.0, &format!("{what}: disc"));
                        // The track beyond the value's arc (Freq 1 kHz and Q 0.5: +100°; Gain
                        // +6 dB: −100°).
                        let away = if k == KnobId::Gain { -100.0 } else { 100.0 };
                        let got = ring(&img, &s, k, away);
                        assert_near(got, track(mode), 1.0, &format!("{what}: track"));
                        if k == KnobId::Freq {
                            let got = ring(&img, &s, k, -60.0);
                            assert_near(got, line_1(mode), 1.0, &format!("{what}: arc"));
                        }
                        let mut changed = 0;
                        for other in KnobId::ALL {
                            let (x0, y0) = pixel(centre(&rest, other));
                            for (x, y) in (y0 - 35..y0 + 35)
                                .flat_map(|y| (x0 - 35..x0 + 35).map(move |x| (x, y)))
                            {
                                if px(&img, (x, y)) != px(&base, (x, y)) {
                                    changed += 1;
                                    let near = span(c, (x, y)).0;
                                    let inside = other == k && near < 25.0;
                                    assert!(inside, "{what}: {other:?} ({x}, {y}) changed");
                                }
                            }
                        }
                        assert!(changed > 1_000, "{what}: {changed} pixels lit");
                    }
                    let away = Point::new(c.x, c.y + press_r(k) + 1.0);
                    let img = shot(&pointed(rest.clone(), away), mode);
                    let what = format!("{mode:?} {k:?} outside the press disc");
                    assert!(patch(&img, c) == patch(&base, c), "{what}");
                }
            }
        }

        /// From the press to the release, wherever the pointer goes, the disc is band
        /// 1's pop at `--op-well-press` over the well — on the press, 40 px up the drag (the
        /// pointer outside the press disc), 120 px right with Shift held (fine adjust looks the
        /// same) — and at rest after a release away from the knob, the hover after one over it.
        /// Bell 1 kHz +6 dB Q 0.5, each knob, both modes.
        #[test]
        fn knob_pressed() {
            for mode in MODES {
                let pressed = lit(mode, POP_1, op_press(mode));
                for k in KnobId::ALL {
                    let mut rig = app(&[bell_at(1_000.0, 6.0, 0.5)], 1, mode);
                    let c = knob_at(&rig, k);
                    let what = |step: &str| format!("{mode:?} {k:?} {step}");
                    rig.move_to(c);
                    rig.press();
                    assert_near(px(&rig.frame(), middle(c)), pressed, 1.0, &what("press"));
                    rig.move_to(Point::new(c.x, c.y - 40.0));
                    let now = knob_at(&rig, k);
                    assert_near(px(&rig.frame(), middle(now)), pressed, 1.0, &what("drag"));
                    rig.mods(Modifiers::SHIFT);
                    rig.move_to(Point::new(c.x + 120.0, c.y - 50.0));
                    let now = knob_at(&rig, k);
                    assert_near(px(&rig.frame(), middle(now)), pressed, 1.0, &what("fine"));
                    rig.mods(Modifiers::empty());
                    rig.release();
                    let now = knob_at(&rig, k);
                    let what_away = what("released away");
                    assert_near(px(&rig.frame(), middle(now)), well(mode), 1.0, &what_away);
                    // A fresh knob (a second click this soon would be a double-click: the entry
                    // field would open over the pointer).
                    let mut rig = app(&[bell_at(1_000.0, 6.0, 0.5)], 1, mode);
                    rig.move_to(c);
                    rig.press();
                    rig.release();
                    let hover = lit(mode, POP_1, op_hover(mode));
                    let img = rig.frame();
                    assert_near(px(&img, middle(c)), hover, 1.0, &what("released over"));
                }
            }
        }

        /// The press tint also shows while a Ctrl+click or either press of
        /// a double-click is held, and goes on its release (the pointer over the knob: the
        /// hover). The Ctrl+click and the double-click's second press reset on the press, drawn
        /// at once: frequency
        /// 1000.0 Hz — the head at 21.05° (v 0.5752); gain 0.00 dB and Q 1.000 on their origins —
        /// no arc (the track at ± 40°), the head on the default dot at 0°. A dimmed Q (a
        /// 6 dB/oct Low Cut, Q 2) shows nothing on a Ctrl+click: no reset, its 70 × 70 pixels as
        /// before the press while held and after. Bell 3 kHz +6 dB Q 4, both modes.
        #[test]
        fn knob_reset_tint() {
            assert!((angle_deg(freq::hz_to_normalized(1_000.0)) - 21.05).abs() < 0.01);
            for mode in MODES {
                let pressed = lit(mode, POP_1, op_press(mode));
                let hover = lit(mode, POP_1, op_hover(mode));
                for (k, deg) in [(KnobId::Freq, 21.05), (KnobId::Gain, 0.0), (KnobId::Q, 0.0)] {
                    let mut rig = app(&[bell_at(3_000.0, 6.0, 4.0)], 1, mode);
                    let what = |step: &str| format!("{mode:?} {k:?} {step}");
                    rig.move_to(knob_at(&rig, k));
                    rig.mods(Modifiers::CTRL);
                    rig.press();
                    let s = shown(&rig);
                    let reset = match k {
                        KnobId::Freq => s.freq_hz == 1_000.0,
                        KnobId::Gain => s.gain_db == 0.0,
                        KnobId::Q => s.q == 1.0,
                    };
                    assert!(reset, "{}: {s:?}", what("reset on the press"));
                    // The frequency's reset moves the block under the pointer.
                    let c = knob_at(&rig, k);
                    let img = rig.frame();
                    assert_near(px(&img, middle(c)), pressed, 1.0, &what("Ctrl held"));
                    assert!((angle_in(&rig, k) - deg).abs() < 0.01, "{}", what("angle"));
                    head_at(&img, c, deg, mode, &what("head"));
                    if k != KnobId::Freq {
                        for d in [40.0, -40.0] {
                            let p = pixel(polar(c, d, 19.0));
                            assert_near(px(&img, p), track(mode), 1.0, &what("no arc"));
                        }
                    }
                    rig.release();
                    rig.mods(Modifiers::empty());
                    let img = rig.frame();
                    let want = if k == KnobId::Freq { well(mode) } else { hover };
                    assert_near(px(&img, middle(c)), want, 1.0, &what("released"));
                    // Either press of a double-click on a fresh knob, the pointer on it (the
                    // second press resets, as the Ctrl+click: the frequency's moves the block,
                    // and after the release the knob shows the same as after the Ctrl+click).
                    let mut rig = app(&[bell_at(3_000.0, 6.0, 4.0)], 1, mode);
                    let c = knob_at(&rig, k);
                    rig.move_to(c);
                    rig.press();
                    assert_near(
                        px(&rig.frame(), middle(c)),
                        pressed,
                        1.0,
                        &what("1st press"),
                    );
                    rig.release();
                    rig.press();
                    let c = knob_at(&rig, k);
                    assert_near(
                        px(&rig.frame(), middle(c)),
                        pressed,
                        1.0,
                        &what("2nd press"),
                    );
                    assert!(
                        (angle_in(&rig, k) - deg).abs() < 0.01,
                        "{}",
                        what("2nd: angle")
                    );
                    rig.release();
                    assert!(rig.host.entry().is_none(), "{}", what("no field opens"));
                    let img = rig.frame();
                    assert_near(px(&img, middle(c)), want, 1.0, &what("2nd released"));
                }
                let cut = BandParams {
                    slope: Slope::DbPerOct(6.0),
                    q: 2.0,
                    ..BandParams::default_for(Shape::LowCut)
                };
                let mut rig = app(&[cut], 1, mode);
                let c = knob_at(&rig, KnobId::Q);
                rig.move_to(c);
                let before = patch(&rig.frame(), c);
                rig.mods(Modifiers::CTRL);
                rig.press();
                assert!(patch(&rig.frame(), c) == before, "{mode:?} dimmed Q held");
                rig.release();
                rig.mods(Modifiers::empty());
                assert!(patch(&rig.frame(), c) == before, "{mode:?} dimmed Q after");
                assert_eq!(shown(&rig), cut, "{mode:?} no reset");
            }
        }

        /// The dimmed knob's pointer lines, run by `knob_dimmed`
        /// (part b2 writes the test, b3 adds them): a dimmed knob lights under
        /// the pointer like any knob and takes no pressed look — pressed, it stays as pointed at.
        /// The knob's own drawing (a lone Q knob in band 1's colours on the block's ground G):
        /// (a) / (c), the ground faded — the lit disc lies inside the faded layer, band 1's pop at
        /// `--op-well-hover` over the well, all at `--op-dim` over G; the track inside it reads as
        /// at rest (the track at 0.38 over G); (b), the ground as rest — the lit disc as on a live
        /// knob. A press held gives the same pixels as the hover; with the pointer away, rest.
        /// On the product, with several bands selected the shown band's dimmed Q takes input
        /// (`Model::locked`), so the panel draws it under the pointer: a Brickwall Low Cut shown,
        /// its Q (c) lit inside the faded layer in `--band-multi-pop`. Both modes.
        pub(super) fn knob_dimmed_pointer_lines(mode: Mode) {
            for dimmed in [Dimmed::NoValue, Dimmed::Whole, Dimmed::Marks] {
                let mut rig = lone(dimmed, mode);
                let c = Lone::centre();
                let what = |step: &str| format!("{mode:?} {dimmed:?} {step}");
                rig.move_to(Point::new(c.x + 60.0, c.y));
                let rest = rig.frame();
                let g = px(&rest, (1, 1));
                rig.move_to(c);
                let img = rig.frame();
                let lit_disc = lit(mode, POP_1, op_hover(mode));
                let (disc, track_at) = if dimmed == Dimmed::Marks {
                    (lit_disc, track(mode))
                } else {
                    (faded(g, lit_disc), faded(g, track(mode)))
                };
                assert_near(px(&img, middle(c)), disc, 1.0, &what("lit disc"));
                let p = pixel(polar(c, -100.0, 19.0));
                assert_near(px(&img, p), track_at, 1.0, &what("track"));
                rig.press();
                let held = rig.frame();
                assert!(
                    patch(&held, c) == patch(&img, c),
                    "{}",
                    what("no pressed look")
                );
                rig.move_to(Point::new(c.x, c.y - 40.0));
                rig.move_to(c);
                assert!(
                    patch(&rig.frame(), c) == patch(&img, c),
                    "{}",
                    what("dragged")
                );
                rig.release();
                rig.move_to(Point::new(c.x + 60.0, c.y));
                assert!(
                    patch(&rig.frame(), c) == patch(&rest, c),
                    "{}",
                    what("away")
                );
            }
            let wall = BandParams {
                slope: Slope::Brickwall,
                q: 8.0,
                ..BandParams::default_for(Shape::LowCut)
            };
            let mut rig = app(&[wall, bell_at(3_000.0, 3.0, 1.0)], 2, mode);
            assert!(
                !model(&rig).locked(KnobId::Q),
                "several bands: Q takes input"
            );
            let c = knob_at(&rig, KnobId::Q);
            let o = crate::panel::widget::origin(&model(&rig), REFERENCE_SIZE, rig.host.regions())
                .expect("fits");
            rig.move_to(c);
            let img = rig.frame();
            let bare = o + rig.host.regions().panel_bare_point;
            let g = px(&img, pixel(Point::new(bare.x + 0.5, bare.y + 0.5)));
            let want = faded(g, lit(mode, multi_pop(mode), op_hover(mode)));
            let what = format!("{mode:?} several bands, Brickwall Q (c) lit");
            assert_near(px(&img, middle(c)), want, 1.0, &what);
            // One band: its Brickwall Q is locked (takes no input) and still lights under the
            // pointer, in its band's pop (the panel hands every knob the cursor; Q-F4).
            let mut rig = app(&[wall], 1, mode);
            assert!(
                model(&rig).locked(KnobId::Q),
                "one band: a Brickwall Q is locked"
            );
            let c = knob_at(&rig, KnobId::Q);
            let o = crate::panel::widget::origin(&model(&rig), REFERENCE_SIZE, rig.host.regions())
                .expect("fits");
            rig.move_to(c);
            let img = rig.frame();
            let bare = o + rig.host.regions().panel_bare_point;
            let g = px(&img, pixel(Point::new(bare.x + 0.5, bare.y + 0.5)));
            let want = faded(g, lit(mode, POP_1, op_hover(mode)));
            let what = format!("{mode:?} one band, locked Brickwall Q (c) lit");
            assert_near(px(&img, middle(c)), want, 1.0, &what);
        }

        /// With several bands selected the knob takes the several-bands roles — the
        /// value arc in `--c-ink-2` (Freq at −60°), the hover and press tints in
        /// `--band-multi-pop` — and the head and default dot as for one band (`--c-ink`,
        /// `--c-ink-2`), the values the shown band's (the first selected). Bell 1 kHz +6 dB Q 0.5
        /// with a 3 kHz Bell, both modes.
        #[test]
        fn knob_several_bands() {
            let s = several(bell(1_000.0, 6.0, 0.5));
            for mode in MODES {
                let img = shot(&s, mode);
                let what = |part: &str| format!("{mode:?} several bands: {part}");
                assert_near(
                    ring(&img, &s, KnobId::Freq, -60.0),
                    ink_2(mode),
                    1.0,
                    &what("arc"),
                );
                for k in KnobId::ALL {
                    let c = centre(&s, k);
                    head_at(&img, c, super::super::angle(k, &s), mode, &what("head"));
                    let lit_img = shot(&pointed(s.clone(), c), mode);
                    let want = lit(mode, multi_pop(mode), op_hover(mode));
                    assert_near(px(&lit_img, middle(c)), want, 1.0, &what("hover"));
                }
                for k in [KnobId::Gain, KnobId::Q] {
                    all_inside(&img, dot(&s, k), DOT_R, ink_2(mode), 1.0, &what("dot"));
                }
                let mut rig = app(
                    &[bell_at(1_000.0, 6.0, 0.5), bell_at(3_000.0, 6.0, 0.5)],
                    2,
                    mode,
                );
                for k in KnobId::ALL {
                    let c = knob_at(&rig, k);
                    rig.move_to(c);
                    rig.press();
                    let want = lit(mode, multi_pop(mode), op_press(mode));
                    assert_near(px(&rig.frame(), middle(c)), want, 1.0, &what("press"));
                    rig.release();
                }
            }
        }

        /// With the shape menu open, a press on the frequency knob closes the
        /// menu and is consumed — no value change, no press tint: the knob as hover (the pointer
        /// in its press disc), from the press to the release. Bell 1 kHz +6 dB Q 0.5, both modes.
        #[test]
        fn knob_menu_open_press() {
            for mode in MODES {
                let mut rig = app(&[bell_at(1_000.0, 6.0, 0.5)], 1, mode);
                let regions = rig.host.regions();
                let o = crate::panel::widget::origin(&model(&rig), REFERENCE_SIZE, regions)
                    .expect("fits");
                let (_, shape) = *regions
                    .panel_cells
                    .iter()
                    .find(|(b, _)| *b == PanelButton::Shape)
                    .expect("a shape cell");
                rig.move_to(shape.rect(o.x, o.y).center());
                rig.press();
                rig.release();
                assert!(
                    rig.host.menus().kind().is_some(),
                    "{mode:?}: the menu opens"
                );
                let before = shown(&rig);
                let c = knob_at(&rig, KnobId::Freq);
                rig.move_to(c);
                rig.press();
                assert!(
                    rig.host.menus().kind().is_none(),
                    "{mode:?}: the menu closes"
                );
                let hover = lit(mode, POP_1, op_hover(mode));
                let what = format!("{mode:?} pressed with the menu open");
                assert_near(px(&rig.frame(), middle(c)), hover, 1.0, &what);
                rig.move_to(Point::new(c.x, c.y - 20.0));
                rig.release();
                assert_eq!(shown(&rig), before, "{mode:?}: no value change");
            }
        }

        /// Bands 9 – 24 take the hues of bands 1 – 8 in order, (n − 1) mod 8 + 1: band
        /// 11's and band 19's knobs are band 3's — the 70 × 70 pixels around each knob equal band
        /// 3's at rest and under the pointer, the lit disc band 3's pop at `--op-well-hover`.
        /// Bell 1 kHz +6 dB Q 0.5, both modes.
        #[test]
        fn knob_twenty_four_bands() {
            let three = in_slot(bell(1_000.0, 6.0, 0.5), 2);
            for mode in MODES {
                for k in KnobId::ALL {
                    let c = centre(&three, k);
                    let rest = patch(&shot(&three, mode), c);
                    let lit_img = shot(&pointed(three.clone(), c), mode);
                    let want = lit(mode, POP_3, op_hover(mode));
                    let what = format!("{mode:?} band 3 {k:?} lit");
                    assert_near(px(&lit_img, middle(c)), want, 1.0, &what);
                    for n in [11, 19] {
                        let s = in_slot(bell(1_000.0, 6.0, 0.5), n - 1);
                        assert_eq!(centre(&s, k), c, "the same place");
                        let what = format!("{mode:?} band {n} {k:?}");
                        assert!(patch(&shot(&s, mode), c) == rest, "{what} at rest");
                        let lit_n = shot(&pointed(s, c), mode);
                        assert!(patch(&lit_n, c) == patch(&lit_img, c), "{what} lit");
                    }
                }
            }
        }

        /// The hover mark comes at once when the pointer enters the press disc and
        /// goes at once when it leaves (the first frame after each move); during a drag the value
        /// mark follows the value at once each frame (the head at the dragged value's angle in
        /// the first frame after each move). Bell 1 kHz +6 dB Q 0.5, the frequency knob, both
        /// modes.
        #[test]
        fn a_knob_pointed_at_and_dragged() {
            for mode in MODES {
                let mut rig = app(&[bell_at(1_000.0, 6.0, 0.5)], 1, mode);
                let c = knob_at(&rig, KnobId::Gain);
                let hover = lit(mode, POP_1, op_hover(mode));
                let what = |step: &str| format!("{mode:?} {step}");
                rig.move_to(Point::new(c.x, c.y + press_r(KnobId::Gain) + 2.0));
                assert_near(
                    px(&rig.frame(), middle(c)),
                    well(mode),
                    1.0,
                    &what("outside"),
                );
                rig.move_to(Point::new(c.x, c.y + press_r(KnobId::Gain) - 2.0));
                assert_near(px(&rig.frame(), middle(c)), hover, 1.0, &what("entered"));
                rig.move_to(Point::new(c.x, c.y + press_r(KnobId::Gain) + 2.0));
                assert_near(px(&rig.frame(), middle(c)), well(mode), 1.0, &what("left"));
                rig.move_to(c);
                rig.press();
                let mut last = angle_in(&rig, KnobId::Gain);
                for step in 1..=3 {
                    rig.move_to(Point::new(c.x, c.y - 12.0 * step as f32));
                    let deg = angle_in(&rig, KnobId::Gain);
                    assert!(deg > last, "{}", what("the drag turns the knob"));
                    let img = rig.frame();
                    head_at(&img, c, deg, mode, &what(&format!("drag step {step}")));
                    last = deg;
                }
                rig.release();
            }
        }

        /// Revision 5 §2 T7: the knobs show the shown band. Three Bells at range 12:
        /// 1 at 100 Hz +6 dB Q 1, 2 at 1 kHz −4 dB Q 2.5, 3 at 8 kHz +3 dB Q 0.707; presses at
        /// the dots' product positions (`nodes::centre` on the app's layout). (1) click 1,
        /// Ctrl+click 2 → band 1's values; (2) click 1, Shift+click 3 → band 3's; (3) click 1,
        /// Ctrl+click 2 twice → band 1's; (4) from (1), click 3 → the first frame after it draws
        /// band 3's value marks. A value mark is the head, r 19 at θ = −140 + 280 v, found ± 0.5
        /// px; frequency's θ by the knob's law, v = ln(f / 10) / ln 3000: 100 Hz −59.47°, 1 kHz
        /// 21.05°, 8 kHz 93.78°; gain's and Q's from the knob's own map. Both modes.
        #[test]
        fn knobs_show_the_shown_band() {
            let bands = [
                bell_at(100.0, 6.0, 1.0),
                bell_at(1_000.0, -4.0, 2.5),
                bell_at(8_000.0, 3.0, 0.707),
            ];
            let freq_deg = [-59.47, 21.05, 93.78];
            for (b, deg) in bands.iter().zip(freq_deg) {
                let got = angle_deg(freq::hz_to_normalized(b.freq_hz));
                assert!((got - deg).abs() < 0.01, "{} Hz: {got}", b.freq_hz);
            }
            for mode in MODES {
                let fresh = || {
                    let rig = app(&bands, 0, mode);
                    assert_eq!(rig.host.state().snapshot.display_range.db(), 12.0);
                    rig
                };
                let click = |rig: &mut Rig<SauceApp>, n: usize, m: Modifiers| {
                    let p = dot_at(rig, &bands[n]);
                    rig.move_to(p);
                    rig.click_with(m);
                };
                let shows = |rig: &mut Rig<SauceApp>, n: usize, what: &str| {
                    assert_eq!(shown(rig), bands[n], "{mode:?} {what}: the shown band");
                    let img = rig.frame();
                    for k in KnobId::ALL {
                        let deg = match k {
                            KnobId::Freq => freq_deg[n],
                            _ => angle_in(rig, k),
                        };
                        let what = format!("{mode:?} {what}: {k:?} at band {}'s value", n + 1);
                        head_at(&img, knob_at(rig, k), deg, mode, &what);
                    }
                };
                let mut rig = fresh();
                click(&mut rig, 0, Modifiers::empty());
                click(&mut rig, 1, Modifiers::CTRL);
                shows(&mut rig, 0, "(1)");
                click(&mut rig, 2, Modifiers::empty());
                shows(&mut rig, 2, "(4)");
                let mut rig = fresh();
                click(&mut rig, 0, Modifiers::empty());
                click(&mut rig, 2, Modifiers::SHIFT);
                shows(&mut rig, 2, "(2)");
                let mut rig = fresh();
                click(&mut rig, 0, Modifiers::empty());
                click(&mut rig, 1, Modifiers::CTRL);
                click(&mut rig, 1, Modifiers::CTRL);
                shows(&mut rig, 0, "(3)");
            }
        }

        /// Not a check: writes the b3 states for the design audit — each knob under the pointer;
        /// the press (Freq), the Ctrl+click reset held (Gain), several bands under the pointer and
        /// pressed; bands 3, 11 and 19 under the pointer; the dimmed knobs under the pointer
        /// (the lone knob, (a), (b), (c); on the product a Brickwall's Q with several bands) —
        /// each a 300 × 120 crop around the knob — to `$KNOB_B3_RENDERS/<mode>-<state>.png`
        /// (committed under the scenes folder's b3 states). By hand:
        /// `KNOB_B3_RENDERS=<dir> cargo test -p sauceeq-ui --features render -- --ignored
        /// b3_state_renders`.
        #[test]
        #[ignore = "writes the design audit's renders; run by hand"]
        fn b3_state_renders() {
            let Some(dir) = std::env::var_os("KNOB_B3_RENDERS") else {
                return;
            };
            let dir = std::path::PathBuf::from(dir);
            let crop = |img: &Rendered, c: Point| {
                let (w, h) = (300_i32, 120_i32);
                let x0 = (c.x as i32 - w / 2).clamp(0, img.width as i32 - w);
                let y0 = (c.y as i32 - h / 2).clamp(0, img.height as i32 - h);
                let mut rgba = Vec::with_capacity((w * h * 4) as usize);
                for row in y0..y0 + h {
                    let i = ((row as u32 * img.width + x0 as u32) * 4) as usize;
                    rgba.extend_from_slice(&img.rgba[i..i + (w * 4) as usize]);
                }
                let (width, height) = (w as u32, h as u32);
                Rendered {
                    width,
                    height,
                    rgba,
                }
            };
            let s = bell(1_000.0, 6.0, 0.5);
            for mode in MODES {
                let mut out: Vec<(String, Rendered, Point)> = Vec::new();
                for k in KnobId::ALL {
                    let c = centre(&s, k);
                    let name = format!("hover-{k:?}").to_lowercase();
                    out.push((name, shot(&pointed(s.clone(), c), mode), c));
                }
                let mut rig = app(&[bell_at(1_000.0, 6.0, 0.5)], 1, mode);
                let c = knob_at(&rig, KnobId::Freq);
                rig.move_to(c);
                rig.press();
                out.push(("pressed-freq".into(), rig.frame(), c));
                let mut rig = app(&[bell_at(1_000.0, 6.0, 4.0)], 1, mode);
                let c = knob_at(&rig, KnobId::Gain);
                rig.move_to(c);
                rig.mods(Modifiers::CTRL);
                rig.press();
                out.push(("ctrl-click-reset-gain-held".into(), rig.frame(), c));
                let m = several(s.clone());
                let c = centre(&m, KnobId::Gain);
                out.push(("several-hover-gain".into(), shot(&pointed(m, c), mode), c));
                let mut rig = app(
                    &[bell_at(1_000.0, 6.0, 0.5), bell_at(3_000.0, 6.0, 0.5)],
                    2,
                    mode,
                );
                let c = knob_at(&rig, KnobId::Freq);
                rig.move_to(c);
                rig.press();
                out.push(("several-pressed-freq".into(), rig.frame(), c));
                for n in [3, 11, 19] {
                    let b = in_slot(s.clone(), n - 1);
                    let c = centre(&b, KnobId::Gain);
                    let name = format!("band-{n}-hover-gain");
                    out.push((name, shot(&pointed(b, c), mode), c));
                }
                for (case, dimmed) in [
                    ("a-novalue", Dimmed::NoValue),
                    ("b-marks", Dimmed::Marks),
                    ("c-whole", Dimmed::Whole),
                ] {
                    let mut rig = lone(dimmed, mode);
                    let c = Lone::centre();
                    rig.move_to(c);
                    out.push((format!("lone-dimmed-{case}-hover"), rig.frame(), c));
                    rig.move_to(Point::new(c.x + 60.0, c.y));
                    out.push((format!("lone-dimmed-{case}-rest"), rig.frame(), c));
                }
                let wall = BandParams {
                    slope: Slope::Brickwall,
                    q: 8.0,
                    ..BandParams::default_for(Shape::LowCut)
                };
                let mut rig = app(&[wall, bell_at(3_000.0, 3.0, 1.0)], 2, mode);
                let c = knob_at(&rig, KnobId::Q);
                rig.move_to(c);
                out.push(("several-brickwall-dimmed-q-hover".into(), rig.frame(), c));
                for (state, img, c) in &out {
                    let png = crate::scenes::render::encode_png(&crop(img, *c)).expect("png");
                    let name = format!("{}-{state}.png", format!("{mode:?}").to_lowercase());
                    crate::scenes::render::write_png(&dir.join(name), &png).expect("write");
                }
            }
        }
    }
}

/// The point at clock angle `deg` (clockwise from 12 o'clock), radius `r` from `c`.
fn polar(c: Point, deg: f64, r: f64) -> Point {
    let (sin, cos) = deg.to_radians().sin_cos();
    Point::new(c.x + (r * sin) as f32, c.y - (r * cos) as f32)
}

/// Knob `k`'s value angle in `scene` (the shown band's value at the function's law).
#[cfg(feature = "render")]
fn angle(k: KnobId, scene: &crate::scenes::Scene) -> f64 {
    let app = scene.app();
    let m = crate::panel::Model::of(app.state()).expect("a panel");
    angle_deg(crate::panel::gesture::normalised(k, &m.shown))
}
