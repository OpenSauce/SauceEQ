//! The solo overlay: one clause test each, its
//! expected values the clause's numbers — each edge 2 px (`--sw-solo-edge`) on the columns c − 1
//! and c, c the boundary frequency's column (`line_pixel(x_of_freq(hz))`), in the soloed band's
//! line tone; the veil `--c-plot` at `--op-solo-veil` 0.70 dark / 0.72 light over the plot outside
//! the range, from the edges' centre lines out. Where the boundaries stand is the function's
//! (`solo_region`); every pixel on the product layout is found through `Layout`'s accessors.
//!
//! Colour arithmetic: `--c-plot` (11, 11, 11) dark, (255, 255, 255) light;
//! `--band-1-line` (91, 140, 255) dark, (47, 91, 216) light. Under the veil a pixel v becomes
//! 0.30 · v + 0.70 · 11 dark (0.28 · v + 0.72 · 255 light) a channel; the plain ground stays the
//! ground exactly.

use super::*;

/// `solo-bell-1k`'s B1 (Bell 1 kHz +6 dB Q 1) region: 517.638 / 1931.852 Hz (`solo_region`'s
/// hand-worked edges).
pub(crate) fn bell_1k() -> SoloRegion {
    let band = crate::scenes::solo_bell_1k_snapshot(true).bands[0].params;
    solo_region(&band).expect("heard")
}

/// `--op-solo-veil` and `--sw-solo-edge`: the dark constant 0.70; 2 px. The
/// light 0.72 is read from the light render (`drawn::solo_overlay`).
#[test]
fn solo_tokens() {
    assert_eq!(theme::SOLO_VEIL.to_bits(), 0.70_f32.to_bits());
    assert_eq!(theme::SOLO_EDGE_PX, 2.0);
}

/// The drawn overlay (the render feature), on `solo-bell-1k` and its variants, product layout.
#[cfg(feature = "render")]
mod drawn {
    use iced::Size;
    use sauceeq_dsp::band::{BandParams, Shape, Slope};

    use super::bell_1k;
    use crate::backend::DisplayRange;
    use crate::graph::draw::grid::line_pixel;
    use crate::graph::draw::scales;
    use crate::graph::geometry::band_db;
    use crate::graph::layout::{FreqView, Layout};
    use crate::graph::solo_region::solo_region;
    use crate::regions::Regions;
    use crate::scenes::render::{Backend, Rendered, render_in};
    use crate::scenes::{AnalyzerFeed, REFERENCE_SIZE, Scene, solo_bell_1k, solo_bell_1k_snapshot};
    use crate::theme::Mode;

    type Rgb = [u8; 3];

    /// The sizes' smallest window, 920 × 384.
    const SMALL: Size = Size::new(920.0, 384.0);

    /// Per mode: `--c-plot`, `--band-1-line`, `--op-solo-veil` (the module's arithmetic).
    const MODES: [(Mode, Rgb, Rgb, f32); 2] = [
        (Mode::Dark, [11, 11, 11], [91, 140, 255], 0.70),
        (Mode::Light, [255, 255, 255], [47, 91, 216], 0.72),
    ];

    /// `solo-bell-1k` with B1's Solo `on`, in a `size` window at `scale`.
    fn scene(on: bool, size: Size, scale: f32) -> Scene {
        let mut s = solo_bell_1k();
        s.state.snapshot = solo_bell_1k_snapshot(on);
        s.size = size;
        s.scale = scale;
        s
    }

    /// The product layout of a `size` window at range 12, full view.
    fn layout(size: Size) -> Layout {
        Layout::new(
            size,
            &Regions::PRODUCT,
            DisplayRange::Db12,
            FreqView::full(),
        )
    }

    fn shot(scene: &Scene, mode: Mode) -> Rendered {
        render_in(scene, Backend::TinySkia, mode).expect("render")
    }

    fn px(img: &Rendered, (x, y): (u32, u32)) -> Rgb {
        let i = ((y * img.width + x) * 4) as usize;
        [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]]
    }

    fn near(got: Rgb, want: Rgb, tol: u8) -> bool {
        got.iter().zip(want).all(|(&g, w)| g.abs_diff(w) <= tol)
    }

    /// `v` under the veil: `--c-plot` at `op` over it, a channel.
    fn veiled(v: Rgb, plot: Rgb, op: f32) -> Rgb {
        [0, 1, 2].map(|k| {
            let (v, g) = (f32::from(v[k]), f32::from(plot[k]));
            (v * (1.0 - op) + g * op).round() as u8
        })
    }

    /// The pixel column or row of coordinate `v` (the shared snapping rule).
    fn cell(v: f64) -> u32 {
        line_pixel(v) as u32
    }

    /// The boundary columns c of B1's region on `l` (`line_pixel(x_of_freq(hz))`).
    fn edges(l: &Layout) -> [u32; 2] {
        let r = bell_1k();
        [r.low_hz, r.high_hz].map(|hz| cell(l.x_of_freq(hz.expect("both edges"))))
    }

    /// The −9.95 dB row: plain ground in every column read here (no curve, fill, grid line,
    /// box or panel; `smoke_tests::solo_view`'s row).
    fn bare_row(l: &Layout) -> u32 {
        cell(l.y_of_db(-9.95))
    }

    /// B1's curve pixel at `hz` in `img` (the frame without Solo): of the rows ± 2 around its
    /// curve's row on that column, the one farthest from the plot's ground `plot`.
    fn b1_curve(img: &Rendered, l: &Layout, hz: f64, plot: Rgb) -> (u32, u32) {
        let band = solo_bell_1k_snapshot(false).bands[0].params;
        let (x, y) = (cell(l.x_of_freq(hz)), cell(l.y_of_db(band_db(&band, hz))));
        let sum = |p| {
            let c = px(img, p);
            (0..3)
                .map(|k| u32::from(c[k].abs_diff(plot[k])))
                .sum::<u32>()
        };
        (y - 2..=y + 2)
            .map(|y| (x, y))
            .max_by_key(|&p| sum(p))
            .expect("five rows")
    }

    /// The solo overlay on `solo-bell-1k` (product layout, reference window), in each mode: each edge's
    /// two columns c − 1 and c are `--band-1-line` (B1 is band 1), the column outside them the
    /// plain ground (the veil leaves it as it is; ± 1 dark, the rasteriser), the column inside them the frame
    /// without Solo; an empty ground pixel outside (150 Hz) is the ground (exactly light, ± 1 dark); B1's curve
    /// pixel outside (400 Hz) is 0.30 · curve + 0.70 · ground ± 1 dark (0.28 / 0.72 light).
    #[test]
    fn solo_overlay() {
        let l = layout(REFERENCE_SIZE);
        let [lo, hi] = edges(&l);
        let y = bare_row(&l);
        for (mode, plot, line, op) in MODES {
            let (on, off) = (
                shot(&scene(true, REFERENCE_SIZE, 1.0), mode),
                shot(&scene(false, REFERENCE_SIZE, 1.0), mode),
            );
            let m = format!("{mode:?}");
            // The plain ground under the veil: exactly the ground in light; in dark tiny-skia's
            // 8-bit source-over rounds 0.70 · 11 + 0.30 · 11 up to 12 (premultiplied 7.7 → 8,
            // then (11 · 76 + 255) >> 8 = 4) — the harness's rasteriser, reported.
            let tol = u8::from(mode == Mode::Dark);
            for c in [lo, hi] {
                for x in [c - 1, c] {
                    assert_eq!(px(&on, (x, y)), line, "{m}: edge column {x} (c {c})");
                }
            }
            for (out, inside) in [(lo - 2, lo + 1), (hi + 1, hi - 2)] {
                assert_eq!(px(&off, (out, y)), plot, "{m}: {out} is bare ground");
                let got = px(&on, (out, y));
                assert!(near(got, plot, tol), "{m}: outside the edge {out}: {got:?}");
                assert_eq!(px(&on, (inside, y)), px(&off, (inside, y)), "{m}: {inside}");
            }
            let ground = (cell(l.x_of_freq(150.0)), y);
            assert_eq!(px(&off, ground), plot, "{m}: {ground:?} is bare ground");
            let got = px(&on, ground);
            assert!(near(got, plot, tol), "{m}: the plain ground stays: {got:?}");
            let p = b1_curve(&off, &l, 400.0, plot);
            let curve = px(&off, p);
            assert!(
                !near(curve, plot, 30),
                "{m}: B1's curve at {p:?}: {curve:?}"
            );
            let want = veiled(curve, plot, op);
            assert!(
                near(px(&on, p), want, 1),
                "{m}: curve {curve:?} at {p:?} under the veil: {:?}, want {want:?}",
                px(&on, p)
            );
        }
    }

    /// The solo states and layers: absent with Solo off — no edge on c − 1, c, and the curve
    /// pixel outside is the curve; shown with Solo held, in its whole form (`solo_overlay`); the
    /// scale labels lie over it (L12 over L10): every pixel inside the 100 Hz label's plate
    /// (outside the range, low side; its corners' radius left out) is the same with Solo as
    /// without.
    #[test]
    fn solo_states() {
        let l = layout(REFERENCE_SIZE);
        let [lo, hi] = edges(&l);
        let y = bare_row(&l);
        let (mode, plot, line, _) = MODES[0];
        let (on, off) = (
            shot(&scene(true, REFERENCE_SIZE, 1.0), mode),
            shot(&scene(false, REFERENCE_SIZE, 1.0), mode),
        );
        for c in [lo, hi] {
            for x in [c - 1, c] {
                assert_eq!(px(&off, (x, y)), plot, "absent: column {x}");
                assert_eq!(px(&on, (x, y)), line, "shown: column {x}");
            }
        }
        let label = scales::freq_labels(&l, None)
            .find(|p| p.text == "100")
            .expect("the 100 Hz label");
        let plate = label.plate.rect;
        let inset = crate::theme::LABEL_RADIUS;
        let (x0, x1) = (
            (plate.x + inset).ceil() as u32,
            (plate.x + plate.width - inset).floor() as u32,
        );
        let (y0, y1) = (
            plate.y.ceil() as u32,
            (plate.y + plate.height).floor() as u32,
        );
        assert!(x1 < lo - 1, "the label lies outside the range");
        let mut ink = 0;
        for x in x0..x1 {
            for yy in y0..y1 {
                assert_eq!(px(&on, (x, yy)), px(&off, (x, yy)), "label at ({x}, {yy})");
                ink += usize::from(px(&on, (x, yy)) != plot);
            }
        }
        assert!(ink > 0, "the label's text lies inside the rectangle read");
    }

    /// The solo sizes (the edges' part): at scale 2 each edge is 4 device columns, 2 (c − 1) … 2 c + 1,
    /// `--band-1-line`, the device columns beside it not; at 920 × 384 the edges stand on c − 1
    /// and c of that window's map.
    #[test]
    fn solo_sizes() {
        let (mode, _, line, _) = MODES[0];
        let l = layout(REFERENCE_SIZE);
        let [lo, hi] = edges(&l);
        let y = 2 * bare_row(&l);
        let two = shot(&scene(true, REFERENCE_SIZE, 2.0), mode);
        for c in [lo, hi] {
            for x in 2 * (c - 1)..2 * (c + 1) {
                assert_eq!(px(&two, (x, y)), line, "scale 2: device column {x}");
            }
            for x in [2 * (c - 1) - 1, 2 * (c + 1)] {
                assert_ne!(px(&two, (x, y)), line, "scale 2: beside, device column {x}");
            }
        }
        let s = layout(SMALL);
        let [lo, hi] = edges(&s);
        let y = bare_row(&s);
        let small = shot(&scene(true, SMALL, 1.0), mode);
        for c in [lo, hi] {
            for x in [c - 1, c] {
                assert_eq!(px(&small, (x, y)), line, "920 × 384: column {x}");
            }
            for x in [c - 2, c + 1] {
                assert_ne!(px(&small, (x, y)), line, "920 × 384: beside, column {x}");
            }
        }
    }

    /// The bands of `solo-bell-1k` with B1 a Low Shelf at 200 Hz +6 dB Q 1 (its listen filter a
    /// High Cut: one boundary; the low side open, running off the plot's left edge).
    fn low_shelf() -> Scene {
        let mut s = scene(true, REFERENCE_SIZE, 1.0);
        s.state.snapshot.bands[0].params = BandParams {
            shape: Shape::LowShelf,
            slope: Slope::DbPerOct(12.0),
            freq_hz: 200.0,
            gain_db: 6.0,
            q: 1.0,
            enabled: true,
        };
        s
    }

    /// Not a check: writes g2's state crops for the design audit (≤ 400 × 300, each mode) — a
    /// soloed Bell (its low edge), a soloed Low Shelf (its one edge, the open side to the plot's
    /// left edge), a solo over the spectrum (the pink feed) — each `<mode>-<state>.png` in
    /// `$SOLO_G2_RENDERS`. By hand: `SOLO_G2_RENDERS=<dir> cargo test -p sauceeq-ui
    /// --features render -- --ignored g2_state_renders`.
    #[test]
    #[ignore = "writes the design audit's renders; run by hand"]
    fn g2_state_renders() {
        let Some(dir) = std::env::var_os("SOLO_G2_RENDERS") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let l = layout(REFERENCE_SIZE);
        let [lo, hi] = edges(&l);
        let top = l.plot_top() as u32 + 40;
        let mut spectrum = scene(true, REFERENCE_SIZE, 1.0);
        spectrum.state.analyzer = AnalyzerFeed::Pink;
        let shelf = low_shelf();
        let shelf_band = shelf.state.snapshot.bands[0].params;
        let shelf_edge = solo_region(&shelf_band)
            .and_then(|r| r.high_hz)
            .expect("one edge");
        let shelf_c = cell(l.x_of_freq(shelf_edge));
        let states = [
            ("bell", scene(true, REFERENCE_SIZE, 1.0), lo - 200, top),
            (
                "bell-high-edge",
                scene(true, REFERENCE_SIZE, 1.0),
                hi - 200,
                top,
            ),
            ("low-shelf", shelf, shelf_c.saturating_sub(300), top),
            ("spectrum", spectrum, lo - 200, top),
        ];
        for (mode, ..) in MODES {
            for (name, s, x0, y0) in &states {
                let img = shot(s, mode);
                let (w, h) = (400.min(img.width - x0), 300.min(img.height - y0));
                let mut rgba = Vec::with_capacity((w * h * 4) as usize);
                for y in *y0..y0 + h {
                    let i = ((y * img.width + x0) * 4) as usize;
                    rgba.extend_from_slice(&img.rgba[i..i + (w * 4) as usize]);
                }
                let crop = Rendered {
                    width: w,
                    height: h,
                    rgba,
                };
                let png = crate::scenes::render::encode_png(&crop).expect("png");
                let file = dir.join(format!("{mode:?}-{name}.png").to_lowercase());
                crate::scenes::render::write_png(&file, &png).expect("write");
            }
        }
    }
}
