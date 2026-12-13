//! Curves and fills: renders of the product layout, every
//! place found through `Layout`, never a literal. Expected opacities are the clauses' numbers:
//! the summed curve opaque `--c-ink` to x W and at `--op-dim` 0.38 while a band is
//! soloed, its fill at `--op-fill-sum` × 0.38 = 0.038 dark / 0.027 light; fills end
//! at x W at full strength — a selected fill 0.28 dark / 0.34 light, the summed
//! fill 0.10 / 0.07 — and another band soloed puts a fill at its α × 0.38; a bypassed
//! curve's dashes are drawn 6.5 on / 2.5 off at 1.5 px and 7 / 2 at 2 px, counted from x 0.
//! A blended pixel matches α · colour + (1 − α) · the same pixel of the empty
//! display to ± 1 level a channel.

use iced::widget::canvas::{self, Geometry};
use iced::{Color, Element, Length, Renderer, Size, Theme, mouse};
use sauceeq_dsp::band::{BandId, BandParams, Shape, Slope};

use super::*;
use crate::backend::{BandSlot, DisplayRange, EqSnapshot};
use crate::graph::draw::preview;
use crate::graph::layout::FreqView;

use crate::regions::Regions;
use crate::scenes::render::{Backend, Rendered, render_element, render_in};
use crate::scenes::{REFERENCE_SIZE, Scene, SceneState};
use crate::theme::Mode;

type Rgb = [u8; 3];

/// The two modes with their idle selected-fill and summed-fill opacities.
const MODES: [(Mode, f32, f32); 2] = [(Mode::Dark, 0.28, 0.10), (Mode::Light, 0.34, 0.07)];

/// The product layout of the reference window at the 12 dB range, full view.
fn layout() -> Layout {
    Layout::new(
        REFERENCE_SIZE,
        &Regions::PRODUCT,
        DisplayRange::Db12,
        FreqView::full(),
    )
}

/// A used Bell / shelf / cut slot, Q 1, 12 dB/oct.
fn slot(shape: Shape, freq_hz: f64, gain_db: f64, solo: bool) -> BandSlot {
    BandSlot {
        used: true,
        params: BandParams {
            shape,
            slope: Slope::DbPerOct(12.0),
            freq_hz,
            gain_db,
            q: 1.0,
            enabled: true,
        },
        solo,
    }
}

/// The product scene of `bands` (B1 first) with `selected` (0-based), pointer outside.
fn scene(bands: &[BandSlot], selected: &[u8]) -> Scene {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[..bands.len()].copy_from_slice(bands);
    Scene {
        id: "curves-probe",
        size: REFERENCE_SIZE,
        scale: 1.0,
        state: SceneState {
            snapshot,
            selection: selected.iter().filter_map(|&i| BandId::new(i)).collect(),
            ..SceneState::default()
        },
        demo: None,
        regions: &Regions::PRODUCT,
    }
}

fn shot(scene: &Scene, mode: Mode) -> Rendered {
    render_in(scene, Backend::TinySkia, mode).expect("render")
}

fn px(r: &Rendered, (x, y): (u32, u32)) -> Rgb {
    let i = ((y * r.width + x) * 4) as usize;
    [r.rgba[i], r.rgba[i + 1], r.rgba[i + 2]]
}

/// `colour` at α `a` over `under`, a channel each, unrounded.
fn over(colour: Color, a: f32, under: Rgb) -> [f32; 3] {
    let c = [colour.r, colour.g, colour.b];
    std::array::from_fn(|i| a * c[i] * 255.0 + (1.0 - a) * f32::from(under[i]))
}

fn within_1(got: Rgb, want: [f32; 3]) -> bool {
    got.iter()
        .zip(want)
        .all(|(&g, w)| (f32::from(g) - w).abs() <= 1.0)
}

/// The pixel row holding canvas row `y`.
fn cell(y: f64) -> u32 {
    y.floor() as u32
}

/// The pixel column holding the canvas column of `hz`.
fn column(l: &Layout, hz: f64) -> u32 {
    (l.x_of_freq(hz) + PIXEL_CENTRE).floor() as u32
}

/// The right-edge columns read at full strength: x W − 1 and x W − 40 (the
/// removed ramp's 0.02 and 0.80), both clear of the meter's groove.
fn edge_columns(l: &Layout) -> [u32; 2] {
    let w = l.plot().width as u32;
    [w - 1, w - 40]
}

/// The summed curve is opaque `--c-ink` from x 0 to x W — on the empty display its
/// 3 px stroke over the 0 dB row reads the ink at W / 4, W / 2, x W − 40 and x W − 1.
#[test]
fn summed_curve() {
    let l = layout();
    let y = cell(row(&l, 0.0)) - 1;
    for (mode, ..) in MODES {
        let r = shot(&scene(&[], &[]), mode);
        let ink = theme::in_mode(mode, || theme::palette().sum_curve);
        let w = l.plot().width as u32;
        for x in [w / 4, w / 2].into_iter().chain(edge_columns(&l)) {
            assert!(
                within_1(px(&r, (x, y)), over(ink, 1.0, [0; 3])),
                "{mode:?} x {x}: {:?}",
                px(&r, (x, y))
            );
        }
    }
}

/// The summed-curve scene: B1 and B2 Bell 1 kHz +5 dB, the sum +10 dB at 1 kHz, the
/// band curves at +5 dB; B1 soloed when `solo`; nothing selected (the summed fill shows).
fn doubled(solo: bool) -> Scene {
    scene(
        &[
            slot(Shape::Bell, 1000.0, 5.0, solo),
            slot(Shape::Bell, 1000.0, 5.0, false),
        ],
        &[],
    )
}

/// A band soloed, the summed curve at `--op-dim` 0.38 — read one row above its centre
/// at 1 kHz (stroke only, the fill below the centre) — and the summed fill at `--op-fill-sum` ×
/// 0.38 = 0.038 dark / 0.027 light, read midway between +5 and +10 dB;
/// without the solo the stroke reads the ink and the fill 0.10 / 0.07.
#[test]
fn summed_curve_states() {
    let l = layout();
    let x = column(&l, 1000.0);
    let stroke = (x, cell(row(&l, 10.0)) - 1);
    let fill = (x, cell(row(&l, 7.5)));
    for (mode, dimmed_fill) in [(Mode::Dark, 0.038), (Mode::Light, 0.0266)] {
        let (ink, sum_fill) = theme::in_mode(mode, || {
            let p = theme::palette();
            (p.sum_curve, p.sum_fill)
        });
        let empty = shot(&scene(&[], &[]), mode);
        let (on, off) = (shot(&doubled(true), mode), shot(&doubled(false), mode));
        let idle_fill = MODES.iter().find(|m| m.0 == mode).map_or(0.0, |m| m.2);
        let cases = [
            (&on, stroke, ink, 0.38),
            (&off, stroke, ink, 1.0),
            (&on, fill, sum_fill, dimmed_fill),
            (&off, fill, sum_fill, idle_fill),
        ];
        for (r, at, colour, a) in cases {
            let want = over(colour, a, px(&empty, at));
            assert!(
                within_1(px(r, at), want),
                "{mode:?} {at:?} α {a}: {:?} vs {want:?}",
                px(r, at)
            );
        }
    }
}

/// A selected band's fill runs to x W at full strength — a High Shelf 1 kHz
/// +6 dB between its curve and 0 dB (read at +4.5 dB), a Low Cut 100 Hz from its curve to the
/// plot's bottom (read at −7.5 dB) — at 0.28 dark / 0.34 light in x W − 1, x W − 40 and at
/// 15 kHz alike.
#[test]
fn curve_region() {
    let l = layout();
    let cases = [
        (slot(Shape::HighShelf, 1000.0, 6.0, false), 4.5),
        (slot(Shape::LowCut, 100.0, 0.0, false), -7.5),
    ];
    for (mode, selected, _) in MODES {
        let empty = shot(&scene(&[], &[]), mode);
        let pop = theme::in_mode(mode, || theme::palette().band_pop(0));
        for (band, db) in cases {
            let r = shot(&scene(&[band], &[0]), mode);
            let y = cell(row(&l, db));
            let xs = edge_columns(&l).into_iter().chain([column(&l, 15_000.0)]);
            for x in xs {
                let want = over(pop, selected, px(&empty, (x, y)));
                assert!(
                    within_1(px(&r, (x, y)), want),
                    "{mode:?} {:?} ({x}, {y}): {:?} vs {want:?}",
                    band.params.shape,
                    px(&r, (x, y))
                );
            }
        }
    }
}

/// The fill states, another band soloed: B2 (Bell 1 kHz −6 dB, selected) fills at its α × 0.38 —
/// 0.1064 dark, 0.1292 light — while B1 (Bell 1 kHz +5 dB) is soloed; read at 1 kHz, −4.5 dB,
/// inside B1's solo region.
#[test]
fn curve_fill_states() {
    let l = layout();
    let at = (column(&l, 1000.0), cell(row(&l, -4.5)));
    let bands = [
        slot(Shape::Bell, 1000.0, 5.0, true),
        slot(Shape::Bell, 1000.0, -6.0, false),
    ];
    for (mode, dimmed) in [(Mode::Dark, 0.1064), (Mode::Light, 0.1292)] {
        let empty = shot(&scene(&[], &[]), mode);
        let r = shot(&scene(&bands, &[1]), mode);
        let pop = theme::in_mode(mode, || theme::palette().band_pop(1));
        let want = over(pop, dimmed, px(&empty, at));
        assert!(
            within_1(px(&r, at), want),
            "{mode:?} {at:?}: {:?} vs {want:?}",
            px(&r, at)
        );
    }
}

/// The summed fill (nothing selected, a High Shelf 1 kHz +6 dB) runs to x W at
/// `--op-fill-sum` 0.10 dark / 0.07 light: x W − 1, x W − 40 and 15 kHz alike, at +4.5 dB.
#[test]
fn summed_curve_fill() {
    let l = layout();
    let y = cell(row(&l, 4.5));
    for (mode, _, sum) in MODES {
        let empty = shot(&scene(&[], &[]), mode);
        let r = shot(
            &scene(&[slot(Shape::HighShelf, 1000.0, 6.0, false)], &[]),
            mode,
        );
        let colour = theme::in_mode(mode, || theme::palette().sum_fill);
        for x in edge_columns(&l).into_iter().chain([column(&l, 15_000.0)]) {
            let want = over(colour, sum, px(&empty, (x, y)));
            assert!(
                within_1(px(&r, (x, y)), want),
                "{mode:?} ({x}, {y}): {:?} vs {want:?}",
                px(&r, (x, y))
            );
        }
    }
}

/// A horizontal line from x 0 in `look`, opaque white over black, through [`stroke_masked`]
/// with the product layout's mask.
struct Dashed {
    look: CurveLook,
}

/// The probe line's canvas row (outside the meter tracks' rows).
const PROBE_Y: f64 = 50.5;

impl canvas::Program<()> for Dashed {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: iced::Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(iced::Point::ORIGIN, bounds.size(), Color::BLACK);
        let line = [(0.0, PROBE_Y), (200.0, PROBE_Y)];
        stroke_masked(&mut frame, &EdgeFade::new(&layout()), &line, self.look);
        vec![frame.into_geometry()]
    }
}

/// A bypassed curve's dashes — the look [`band_look`] gives a bypassed band (1.5 px)
/// and a bypassed, selected one (2 px), drawn white — read along the line's middle row at UI
/// scale 4 (one logical px = 4 pixels, so each length lands on whole pixels): drawn 6.5 on /
/// 2.5 off and 7 / 2, the k-th dash's ink from x 9k − w / 2 to 9k + 5 + w / 2 (from x 0).
#[test]
fn dash_drawn_lengths() {
    const SCALE: f32 = 4.0;
    for (selected, on, off) in [(false, 6.5, 2.5), (true, 7.0, 2.0)] {
        let band = BandCurve {
            index: 0,
            params: BandParams {
                enabled: false,
                ..BandParams::default_for(Shape::Bell)
            },
            selected,
            db: Vec::new(),
            trace: None,
        };
        let look = CurveLook {
            colour: Color::WHITE,
            ..band_look(&band, Dim::default())
        };
        let element: Element<'_, ()> = canvas::Canvas::new(Dashed { look })
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
        let r = render_element(element, Size::new(240.0, 100.0), SCALE, Backend::TinySkia)
            .expect("render");
        let y = (PROBE_Y as f32 * SCALE) as u32 - 1;
        let lit = |x: u32| px(&r, (x, y))[0] >= 128;
        let s = |v: f64| (v * f64::from(SCALE)) as u32;
        let half = f64::from(look.width) / 2.0;
        for k in 1..=4 {
            let start = 9.0 * f64::from(k) - half;
            let (a, b, c) = (s(start), s(start + on), s(start + on + off));
            assert!(
                (a..b).all(lit) && !(b..c).any(lit) && !lit(a - 1),
                "selected {selected} dash {k}: lit {:?}",
                (a - 2..c + 1).map(lit).collect::<Vec<_>>()
            );
        }
    }
}

/// An All Pass slot at 1 kHz, Q 1, 12 dB/oct.
fn all_pass() -> BandSlot {
    let mut s = slot(Shape::AllPass, 1000.0, 0.0, false);
    s.params = BandParams {
        q: 1.0,
        slope: Slope::DbPerOct(12.0),
        freq_hz: 1000.0,
        ..BandParams::default_for(Shape::AllPass)
    };
    s
}

/// An All Pass's jump is part of its one path, stroked as the band's curve — idle,
/// 1.5 px at 0.80 centred in f's column: that column at 0.80 over the empty display and each
/// neighbour at 0.80 × 0.25 (the stroke's 0.25 px beyond the column on each side), read at
/// ±5 dB, clear of the dot; a separate 1 px line leaves the neighbours empty.
#[test]
fn allpass_curve() {
    let l = layout();
    let c = column(&l, 1000.0);
    for (mode, ..) in MODES {
        let empty = shot(&scene(&[], &[]), mode);
        let r = shot(&scene(&[all_pass()], &[]), mode);
        let colour = theme::in_mode(mode, || theme::palette().band_colour(0));
        for db in [5.0, -5.0] {
            let y = cell(row(&l, db));
            for (x, a) in [(c, 0.80), (c - 1, 0.20), (c + 1, 0.20)] {
                let want = over(colour, a, px(&empty, (x, y)));
                assert!(
                    within_1(px(&r, (x, y)), want),
                    "{mode:?} ({x}, {y}) α {a}: {:?} vs {want:?}",
                    px(&r, (x, y))
                );
            }
        }
    }
}

/// [`draw_bands`] of `curves` over black, on the product layout.
struct BandsOnly {
    curves: Curves,
}

impl canvas::Program<()> for BandsOnly {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: iced::Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(iced::Point::ORIGIN, bounds.size(), Color::BLACK);
        draw_bands(&mut frame, &layout(), &self.curves, Dim::default());
        vec![frame.into_geometry()]
    }
}

/// The pixels of [`BandsOnly`] at the reference window's size, UI scale 1.
fn render(curves: Curves) -> Rendered {
    let element: Element<'_, ()> = canvas::Canvas::new(BandsOnly { curves })
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
    render_element(element, REFERENCE_SIZE, 1.0, Backend::TinySkia).expect("render")
}

/// A bypassed All Pass is dashed along its one
/// path, the dashes counted from x 0 running on through the jump in one phase — the band's
/// trace kept and its band bypassed (the app keeps it too,
/// [`fix_allpass_bypassed_draws_its_trace`]). On the jump's vertical, a row whose centre lies
/// at path length s from x 0 is inked where s mod 9 is in [0.75, 4.25] (inside a 5 px dash)
/// and bare where it is in [6.5, 7.5] (inside the 4 px gap, clear of the 0.75 px round caps).
#[test]
fn slice_keeps_a_dash_through_a_vertical_segment() {
    let l = layout();
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[0] = all_pass();
    let bands = Bands::new(&snapshot, &crate::model::Selection::default());
    let mut curves = Curves::new(&l, &bands, 1.0);
    curves.bands[0].params.enabled = false;
    let band = &curves.bands[0];
    let line = stroked_line(&l, &curves, band);
    let j = band.trace.as_ref().expect("a trace").jumps[0];
    let length: f64 = line[..j]
        .windows(2)
        .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
        .sum();
    let ((x, bottom), top) = (line[j - 1], line[j].1);
    assert_eq!(
        x.floor() as u32,
        column(&l, 1000.0),
        "the vertical in f's column"
    );
    let r = render(curves.clone());
    let (mut inked, mut bare) = (0, 0);
    for y in (top as u32 + 2)..(bottom as u32 - 2) {
        let p = (length + bottom - (f64::from(y) + 0.5)).rem_euclid(9.0);
        let level = px(&r, (x as u32, y)).into_iter().max().unwrap_or(0);
        if (0.75..=4.25).contains(&p) {
            assert!(level >= 40, "row {y} at {p:.2} into the period: {level}");
            inked += 1;
        } else if (6.5..=7.5).contains(&p) {
            assert!(level <= 4, "row {y} at {p:.2} into the period: {level}");
            bare += 1;
        }
    }
    assert!(
        inked > 100 && bare > 20,
        "{inked} inked, {bare} bare rows checked"
    );
}

/// Band n's curve takes hue ((n − 1) mod 8) + 1 for n = 1 … 24, no tier — its colour
/// the line tone of slot m (dark `#5B8CFF`, `#FF8A3D`, `#2FD27A`, `#B07CFF`, `#FFD23F`,
/// `#2BD5E6`, `#FF5C64`, `#B6EE3C`; light `#2F5BD8`, `#B84A00`, `#127A40`, `#7A3CE0`, `#8A6300`,
/// `#00748A`, `#C42B3A`, `#4C7800`) — and its fill slot m's pop tone. Likewise
/// the hover preview of band n (the lowest free band) takes the same line tone, at the idle
/// curve's α (`--op-curve-idle` 0.80 in both modes), and its fill (A-05) the same pop.
#[test]
fn curve_hues() {
    const DARK: [u32; 8] = [
        0x5B8CFF, 0xFF8A3D, 0x2FD27A, 0xB07CFF, 0xFFD23F, 0x2BD5E6, 0xFF5C64, 0xB6EE3C,
    ];
    const LIGHT: [u32; 8] = [
        0x2F5BD8, 0xB84A00, 0x127A40, 0x7A3CE0, 0x8A6300, 0x00748A, 0xC42B3A, 0x4C7800,
    ];
    for (mode, lines) in [(Mode::Dark, DARK), (Mode::Light, LIGHT)] {
        for n in 1..=24 {
            let m = (n - 1) % 8;
            let band = BandCurve {
                index: n - 1,
                params: BandParams::default_for(Shape::Bell),
                selected: false,
                db: Vec::new(),
                trace: None,
            };
            let (line, pop, pop_m, preview) = theme::in_mode(mode, || {
                let p = theme::palette();
                let c = band_look(&band, Dim::default()).colour;
                let preview = (preview::line(n - 1), preview::fill_colour(n - 1));
                (c, p.band_pop(n - 1), p.band_pop(m), preview)
            });
            let rgb = |c: Color| [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u32);
            let v = lines[m];
            let want = [v >> 16, v >> 8 & 0xFF, v & 0xFF];
            assert_eq!(rgb(line), want, "{mode:?} band {n}");
            assert_eq!(pop, pop_m, "{mode:?} band {n}'s fill");
            assert_eq!(rgb(preview.0), want, "{mode:?} band {n}'s preview");
            assert_eq!(preview.0.a, 0.80, "{mode:?} band {n}'s preview α");
            let fill = Color {
                a: 1.0,
                ..preview.1
            };
            assert_eq!(fill, pop_m, "{mode:?} band {n}'s preview fill");
        }
    }
}

/// Stroke widths keep their UI size × the scale; the window changes only the map. On
/// the empty display the summed curve (3 px) inks 3 whole rows at scale 1 — at 1187 × 712,
/// 920 × 384 and a window 1000.5 px wide (the plot's right edge mid-pixel) — and 4 at scale 1.5
/// (4.5 px wide, its edges half a pixel into the rows beside them), in the plot's middle column
/// and in its last whole column alike (to x W at full strength).
#[test]
fn curve_sizes() {
    for (w, h, scale, rows) in [
        (1187.0, 712.0, 1.0, 3),
        (920.0, 384.0, 1.0, 3),
        (1000.5, 712.0, 1.0, 3),
        (1187.0, 712.0, 1.5, 4),
        (1187.0, 712.0, 2.0, 6),
        (1187.0, 712.0, 3.0, 9),
    ] {
        let size = Size::new(w, h);
        let l = Layout::new(
            size,
            &Regions::PRODUCT,
            DisplayRange::Db12,
            FreqView::full(),
        );
        let s = Scene {
            size,
            scale,
            ..scene(&[], &[])
        };
        let r = shot(&s, Mode::Dark);
        let ink = theme::in_mode(Mode::Dark, || theme::palette().sum_curve);
        let plot = l.plot();
        let last = (plot.x + plot.width).floor() - 1.0;
        for x in [plot.x + plot.width / 2.0, last] {
            let xd = (x * scale) as u32;
            let n = (0..r.height)
                .filter(|&y| within_1(px(&r, (xd, y)), over(ink, 1.0, [0; 3])))
                .count();
            assert_eq!(n, rows, "{w} × {h} at {scale}: column {xd}");
        }
    }
}

/// The product window's layout (1312 × 668, the 12 dB range, full view).
fn product_layout() -> Layout {
    Layout::new(
        crate::scenes::PRODUCT_SIZE,
        &Regions::PRODUCT,
        DisplayRange::Db12,
        FreqView::full(),
    )
}

/// The curves' sample columns at UI scale s: the plot's left edge −0.5, every device column's
/// centre, the right edge W − 0.5 — round(W × s) + 2 columns, the interior 1 / s apart. On the
/// product window (W 1312) 1314, 1642, 1970, 2626, 3938 at 1, 1.25, 1.5, 2, 3; at 1 the
/// logical columns −0.5, 0, 1, … 1311, 1311.5. The creation preview takes as many; a scale
/// that is not finite and positive samples as 1.
#[test]
fn curve_columns_one_per_device_column() {
    let l = product_layout();
    assert_eq!(l.plot().width, 1312.0, "the plot spans the product window");
    let bell = slot(Shape::Bell, 1000.0, 6.0, false);
    let mut bands = Bands::default();
    bands.slots[0] = bell;
    for (scale, count) in [
        (1.0, 1314),
        (1.25, 1642),
        (1.5, 1970),
        (2.0, 2626),
        (3.0, 3938),
    ] {
        let xs = Curves::new(&l, &bands, scale).xs;
        assert_eq!(xs.len(), count, "scale {scale}: columns");
        assert_eq!(xs[0], -0.5, "scale {scale}: the left edge");
        assert_eq!(xs[count - 1], 1311.5, "scale {scale}: the right edge");
        assert!(
            (xs[1] - (0.5 / scale - 0.5)).abs() < 1e-9,
            "scale {scale}: the first device column's centre {}",
            xs[1]
        );
        for w in xs[1..count - 1].windows(2) {
            assert!(
                (w[1] - w[0] - 1.0 / scale).abs() < 1e-9,
                "scale {scale}: columns {} and {} not one device pixel apart",
                w[0],
                w[1]
            );
        }
        let (preview, _) = preview::stroke(&l, &bell.params, (false, 1), scale);
        assert_eq!(preview.len(), count, "scale {scale}: the preview's points");
    }
    let logical: Vec<f64> = std::iter::once(-0.5)
        .chain((0..1312).map(f64::from))
        .chain(std::iter::once(1311.5))
        .collect();
    assert_eq!(
        Curves::new(&l, &bands, 1.0).xs,
        logical,
        "scale 1: the logical columns"
    );
    for bad in [f64::NAN, 0.0, -2.0, f64::INFINITY] {
        assert_eq!(
            Curves::new(&l, &bands, bad).xs,
            logical,
            "scale {bad} samples as 1"
        );
        let (preview, _) = preview::stroke(&l, &bell.params, (false, 1), bad);
        assert_eq!(preview.len(), 1314, "scale {bad}: the preview samples as 1");
    }
}

/// A change of UI scale clears the six band-canvas caches built from the sample columns
/// (`fills`, `preview_fill`, `curves`, `preview_curve`, `top`, `stems`); the same scale again
/// clears none.
#[test]
fn a_scale_change_clears_the_curve_caches() {
    let layers = crate::graph::Layers::default();
    let r = crate::smoke_tests::headless();
    let size = crate::scenes::PRODUCT_SIZE;
    let draws = std::cell::Cell::new(0_u32);
    // `Cache::draw` by its path (the layout guard resolves a `.draw(` call by name).
    let draw_all = || {
        for cache in [
            &layers.fills,
            &layers.preview_fill,
            &layers.curves,
            &layers.preview_curve,
            &layers.top,
            &layers.stems,
        ] {
            let _ = canvas::Cache::draw(cache, &r, size, |_| draws.set(draws.get() + 1));
        }
    };
    let at = |scale: f32| {
        layers.scale.given.set(Some(scale));
        assert_eq!(layers.sync_scale(), scale);
        draw_all();
        draws.get()
    };
    assert_eq!(at(1.0), 6, "first draw: all six built");
    assert_eq!(at(1.0), 6, "the same scale: none rebuilt");
    assert_eq!(at(2.0), 12, "scale 2: all six rebuilt");
    assert_eq!(at(2.0), 12, "scale 2 again: none rebuilt");
    assert_eq!(at(3.0), 18, "scale 3: all six rebuilt");
}

/// Times `Curves::new` for 24 Bells across the product window at scale 1 and 3 (a report's
/// numbers; no budget asserted). `cargo test -p sauceeq-ui --lib curves_time -- --ignored
/// --nocapture`.
#[test]
#[ignore = "a timing for the report, not a check"]
fn curves_time_24_bands() {
    let l = product_layout();
    let mut bands = Bands::default();
    for (i, slot_) in bands.slots.iter_mut().enumerate().take(24) {
        let hz = 20.0 * 1000.0_f64.powf(i as f64 / 23.0);
        *slot_ = slot(Shape::Bell, hz, if i % 2 == 0 { 6.0 } else { -6.0 }, false);
    }
    for scale in [1.0, 2.0, 3.0] {
        let runs = 20;
        let t = std::time::Instant::now();
        for _ in 0..runs {
            std::hint::black_box(Curves::new(&l, &bands, scale));
        }
        let ms = t.elapsed().as_secs_f64() * 1000.0 / f64::from(runs);
        println!("Curves::new, 24 bands, 1312 x 668, scale {scale}: {ms:.2} ms");
    }
}

/// The scene of `bands` with `selected` and band `hovered`'s dot pointed at (its hover fill).
fn hovered(bands: &[BandSlot], selected: &[u8], hovered: u8) -> Scene {
    let mut s = scene(bands, selected);
    s.state.hover = Some(crate::model::Hover {
        band: BandId::new(hovered),
        part: crate::model::state::BandPart::Dot,
        ..crate::model::Hover::default()
    });
    s
}

/// The fill states' other rows: a High Shelf 1 kHz +6 dB
/// hovered — unselected 0.15 dark / 0.18 light, selected (the hover layer under the selected
/// fill) 0.388 / 0.459 — read at 15 kHz, +4.5 dB; a bypassed Low Cut 100 Hz (its fill the whole
/// plot below 0 dB) selected 0.09 / 0.10, hovered and unselected the hover fill 0.15 / 0.18,
/// hovered and selected 0.227 / 0.262 — read at 15 kHz, −7.5 dB; both far from the dot and box.
#[test]
fn fill_states_hovered_and_bypassed() {
    let l = layout();
    let shelf = slot(Shape::HighShelf, 1000.0, 6.0, false);
    let mut cut = slot(Shape::LowCut, 100.0, 0.0, false);
    cut.params.enabled = false;
    let x = column(&l, 15_000.0);
    let cases = [
        (shelf, 4.5, None, [0.15, 0.18]),
        (shelf, 4.5, Some(0), [0.388, 0.459]),
        (cut, -7.5, Some(0), [0.09, 0.10]),
        (cut, -7.5, None, [0.15, 0.18]),
        (cut, -7.5, Some(0), [0.227, 0.262]),
    ];
    for (i, (mode, ..)) in MODES.into_iter().enumerate() {
        let empty = shot(&scene(&[], &[]), mode);
        let pop = theme::in_mode(mode, || theme::palette().band_pop(0));
        for (k, (band, db, selected, alphas)) in cases.into_iter().enumerate() {
            let selected: Vec<u8> = selected.into_iter().collect();
            let s = if k == 2 {
                scene(&[band], &selected)
            } else {
                hovered(&[band], &selected, 0)
            };
            let at = (x, cell(row(&l, db)));
            let want = over(pop, alphas[i], px(&empty, at));
            let got = px(&shot(&s, mode), at);
            // Two layers (cases 1, 4) are two 8-bit composites, each rounding by up to 1.
            let tolerance = if k == 1 || k == 4 { 2.0 } else { 1.0 };
            let off = got
                .iter()
                .zip(want)
                .map(|(&g, w)| (f32::from(g) - w).abs())
                .fold(0.0, f32::max);
            assert!(off <= tolerance, "{mode:?} case {k}: {got:?} vs {want:?}");
        }
    }
}

/// A bypassed All Pass (measured): the display draws a
/// bypassed All Pass 1 kHz Q 1's phase trace, dimmed, its jump at 1 kHz as the vertical, no
/// fill, the summed curve flat at 0 dB; selected, the same (plus the ring and panel); enabled,
/// the trace brighter and, selected, a fill. Read on the product layout, dark mode, against the
/// empty display, at the trace's rows from 250 Hz to 600 Hz (−2.8 … −7.1 dB, clear of the dot):
/// bypassed, the trace is inked in the band's line tone at `--op-dim` 0.38 along on
/// and off runs (its dashes), the pixel halfway between it and 0 dB bare, the 0 dB row as the
/// empty display's; the jump's column inked between ±10 dB, with gaps; enabled and unselected
/// the trace solid at the idle 0.80; enabled and selected the halfway pixel filled.
#[test]
fn fix_allpass_bypassed_draws_its_trace() {
    let l = layout();
    let mode = Mode::Dark;
    let empty = shot(&scene(&[], &[]), mode);
    let colour = theme::in_mode(mode, || theme::palette().band_colour(0));
    let on = all_pass();
    let mut off = on;
    off.params.enabled = false;
    // The trace's line, from the enabled band (the same shape parameters).
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[0] = on;
    let bands = Bands::new(&snapshot, &crate::model::Selection::default());
    let curves = Curves::new(&l, &bands, 1.0);
    let line = stroked_line(&l, &curves, &curves.bands[0]);
    let y0 = row(&l, 0.0);
    let diff = |r: &Rendered, at: (u32, u32)| {
        (px(r, at).iter().zip(px(&empty, at)))
            .map(|(&a, b)| (i32::from(a) - i32::from(b)).abs())
            .max()
            .unwrap_or(0)
    };
    let columns = column(&l, 250.0)..=column(&l, 600.0);
    let n = columns.clone().count();
    for (band, selected) in [(off, false), (off, true), (on, false), (on, true)] {
        let bypassed = !band.params.enabled;
        let sel: Vec<u8> = if selected { vec![0] } else { Vec::new() };
        let r = shot(&scene(&[band], &sel), mode);
        let tag = format!("bypassed {bypassed} selected {selected}");
        let (mut inked, mut bare, mut brightest) = (0, 0, (0, [0u8; 3], [0u8; 3]));
        for x in columns.clone() {
            let y = y_at(&line, f64::from(x) + PIXEL_CENTRE);
            assert!(y - y0 > 40.0, "{tag}: x {x} is {} px below 0 dB", y - y0);
            let rows = (cell(y) - 1)..=(cell(y) + 1);
            let best = rows.map(|y| (diff(&r, (x, y)), y)).max().unwrap_or((0, 0));
            if best.0 >= 24 {
                inked += 1;
            } else if diff(&r, (x, cell(y))) <= 3 {
                bare += 1;
            }
            if best.0 > brightest.0 {
                let at = (x, best.1);
                brightest = (best.0, px(&r, at), px(&empty, at));
            }
            // Halfway between the trace and 0 dB: bare unless the band is enabled and selected.
            let mid = (x, cell(0.5 * (y + y0)));
            let filled = diff(&r, mid) > 3;
            assert_eq!(filled, !bypassed && selected, "{tag}: fill at {mid:?}");
            // The summed curve's row: as on the empty display.
            assert!(diff(&r, (x, cell(y0))) <= 1, "{tag}: 0 dB row at x {x}");
        }
        if bypassed || !selected {
            let alpha = if bypassed { 0.38 } else { 0.80 };
            let (_, got, under) = brightest;
            let want = over(colour, alpha, under);
            assert!(
                within_2(got, want),
                "{tag}: brightest trace pixel {got:?} vs α {alpha} {want:?}"
            );
        }
        if bypassed {
            assert!(
                inked >= n / 3 && bare >= n / 10,
                "{tag}: dashed — {inked} inked, {bare} bare of {n} columns"
            );
        } else {
            assert_eq!(inked, n, "{tag}: solid — {inked} inked of {n} columns");
        }
        // The jump: the vertical in f's column, inked between ±10 dB (bypassed: with gaps).
        let c = column(&l, 1000.0);
        let rows = cell(row(&l, 10.0))..=cell(row(&l, -10.0));
        let total = rows.clone().count();
        let jump = rows.clone().filter(|&y| diff(&r, (c, y)) >= 24).count();
        let gaps = rows.filter(|&y| diff(&r, (c, y)) <= 3).count();
        let gapped = if bypassed {
            gaps >= total / 10
        } else {
            gaps == 0
        };
        assert!(
            jump >= total / 3 && gapped,
            "{tag}: the jump — {jump} inked, {gaps} bare of {total} rows"
        );
    }
}

fn within_2(got: Rgb, want: [f32; 3]) -> bool {
    got.iter()
        .zip(want)
        .all(|(&g, w)| (f32::from(g) - w).abs() <= 2.0)
}

/// The meter tracks' rows on the product layout at the reference window, canvas px: plot top 25
/// + track top 50, and 712 − 26 (#74's brief).
const SEAM_ROWS: (f64, f64) = (75.0, 686.0);
/// Rows within this many logical px of a seam edge are the seam's (as the carve-out measured).
const SEAM_REACH: f64 = 3.0;
/// One blend of white at `theme::DIM` 0.38 plus the render tolerance 2.5: 0.38 · 255 + 2.5.
const ONE_BLEND_MAX: u8 = 99;
/// The probe lines across the seams, canvas points: vertical, steep, and shallow (row 75 at ≈ 2°).
const SEAM_LINES: [[(f64, f64); 2]; 3] = [
    [(200.5, 40.5), (200.5, 700.5)],
    [(100.5, 40.5), (400.5, 700.5)],
    [(100.5, 60.5), (1000.5, 90.5)],
];

/// Polylines in `look` over black, each through [`stroke_masked`] with the product layout's mask,
/// on a canvas the size of the reference window.
struct Lines {
    lines: Vec<Vec<(f64, f64)>>,
    look: CurveLook,
}

impl canvas::Program<()> for Lines {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: iced::Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(iced::Point::ORIGIN, bounds.size(), Color::BLACK);
        let mask = EdgeFade::new(&layout());
        for line in &self.lines {
            stroke_masked(&mut frame, &mask, line, self.look);
        }
        vec![frame.into_geometry()]
    }
}

fn render_lines(lines: Vec<Vec<(f64, f64)>>, look: CurveLook, scale: f32) -> Rendered {
    let element: Element<'_, ()> = canvas::Canvas::new(Lines { lines, look })
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
    render_element(element, REFERENCE_SIZE, scale, Backend::TinySkia).expect("render")
}

/// White at `theme::DIM`: solid at [`BAND_PX`], and dashed in a bypassed band's look.
fn translucent_looks() -> [(&'static str, CurveLook); 2] {
    let white = Color {
        a: theme::DIM,
        ..Color::WHITE
    };
    let bypassed = BandCurve {
        index: 0,
        params: BandParams {
            enabled: false,
            ..BandParams::default_for(Shape::Bell)
        },
        selected: false,
        db: Vec::new(),
        trace: None,
    };
    [
        (
            "solid",
            CurveLook {
                colour: white,
                width: BAND_PX,
                dash: None,
            },
        ),
        (
            "dashed",
            CurveLook {
                colour: white,
                ..band_look(&bypassed, Dim::default())
            },
        ),
    ]
}

/// Whether pixel row `y` at UI `scale` lies within [`SEAM_REACH`] of a seam edge.
fn on_seam(y: u32, scale: f32) -> bool {
    let y = (f64::from(y) + 0.5) / f64::from(scale);
    (y - SEAM_ROWS.0).abs() <= SEAM_REACH || (y - SEAM_ROWS.1).abs() <= SEAM_REACH
}

#[test]
fn seam_rows_are_the_briefs() {
    assert_eq!(EdgeFade::new(&layout()).rows, SEAM_ROWS);
}

/// #74: a partly transparent curve entering or leaving the meter tracks' rows blends each pixel
/// once — no pixel on the seam rows brighter than the stroke's brightest pixel off them + 1, nor
/// than one blend (99). One doubled full pixel gives 157, one with 0.2 overlap 109.
#[test]
fn row_seam_no_doubled_pixel() {
    for scale in [1.0, 1.5] {
        for (name, look) in translucent_looks() {
            for line in SEAM_LINES {
                let r = render_lines(vec![line.to_vec()], look, scale);
                let (mut off, mut on) = (0u8, (0u8, (0, 0)));
                for y in 0..r.height {
                    for x in 0..r.width {
                        let v = px(&r, (x, y))[0];
                        if on_seam(y, scale) {
                            if v > on.0 {
                                on = (v, (x, y));
                            }
                        } else {
                            off = off.max(v);
                        }
                    }
                }
                println!("{name} {line:?} @ {scale}: seam {on:?}, off the seams {off}");
                assert!(off > 0, "{name} {line:?} @ {scale}: not drawn");
                assert!(
                    on.0 <= off.saturating_add(1) && on.0 <= ONE_BLEND_MAX,
                    "{name} {line:?} @ {scale}: seam pixel {on:?} over {off} + 1 / {ONE_BLEND_MAX}"
                );
            }
        }
    }
}

/// #74: no gap either — the vertical probe's ink summed over x 190 … 211 on each seam row is
/// that of a row of the same region away from the edge (above 55, inside 95 and 666, below 696)
/// ± 3 levels.
#[test]
fn row_seam_no_gap() {
    let (_, look) = translucent_looks()[0];
    let (top, bottom) = SEAM_ROWS;
    for scale in [1.0f32, 1.5] {
        let s = f64::from(scale);
        let r = render_lines(vec![SEAM_LINES[0].to_vec()], look, scale);
        let row = |logical: f64| ((logical + 0.5) * s) as u32;
        let (x0, x1) = (row(190.0), row(211.0));
        let sum = |y: u32| (x0..=x1).map(|x| i32::from(px(&r, (x, y))[0])).sum::<i32>();
        for y in (0..r.height).filter(|&y| on_seam(y, scale)) {
            let at = (f64::from(y) + 0.5) / s;
            let away = if at < top {
                55.0
            } else if at < (top + bottom) / 2.0 {
                95.0
            } else if at < bottom {
                666.0
            } else {
                696.0
            };
            let (got, want) = (sum(y), sum(row(away)));
            assert!(
                want > 0 && (got - want).abs() <= 3,
                "@ {scale}: row {y} sums {got}, row {} (canvas {away}) {want}",
                row(away)
            );
        }
    }
}

/// #74: the mask still masks a partly transparent curve — a line across x 0 … 40 is 0 on the
/// track columns inside the tracks' rows (canvas y 300.5) and lit on every column outside them
/// (y 50.5, as [`PROBE_Y`]), one blend each.
#[test]
fn row_seam_mask_still_masks() {
    let (_, look) = translucent_looks()[0];
    let mask = EdgeFade::new(&layout());
    let hidden: Vec<u32> = (0..40u32)
        .filter(|&x| mask.at(f64::from(x) + 0.5) == 0.0)
        .collect();
    assert!(!hidden.is_empty(), "no track column in x 0 … 40");
    let lines = [300.5, PROBE_Y].map(|y| vec![(0.0, y), (40.0, y)]);
    let r = render_lines(lines.to_vec(), look, 1.0);
    for x in 0..40u32 {
        let inside = px(&r, (x, cell(300.5)))[0];
        let outside = px(&r, (x, cell(PROBE_Y)))[0];
        if hidden.contains(&x) {
            assert_eq!(inside, 0, "x {x}: drawn on a track column inside the rows");
        } else {
            assert!(inside >= 94, "x {x}: {inside} inside the rows");
        }
        assert!(
            (94..=ONE_BLEND_MAX).contains(&outside),
            "x {x}: {outside} outside the rows (hidden {})",
            hidden.contains(&x)
        );
    }
}
