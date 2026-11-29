//! The lasso: one clause test each, its expected values the
//! clause's numbers — edge 1.5 px (`--sw-lasso`), corners r 4 (`--r-lasso`) at most half the
//! shorter side, interior `--c-lasso` at 0.14 dark / 0.10 light (`--op-lasso-fill`), a one-axis
//! drag a 1.5 px line with square ends, inside the plot by geometry. Every pixel on the product
//! layout is found through `Layout`'s accessors, never a literal place.
//!
//! Colour arithmetic: `--c-lasso` = `--c-brand`, (255, 92, 170) dark, (224, 16, 122) light; the
//! plot (11, 11, 11) dark, (255, 255, 255) light. The interior is α · brand + (1 − α) ·
//! plot a channel: 0.14 dark → (45.2, 22.3, 33.3), 0.10 light → (251.9, 231.1, 241.7). A pixel
//! matches to ± 1 level a channel.

use super::*;

/// A plot as big as the product's at the reference window (x 0 … 1187, y 25 … 712), for the
/// geometry checks that need no app.
fn plot() -> Rectangle {
    PLOT
}

/// See [`plot`].
const PLOT: Rectangle = Rectangle {
    x: 0.0,
    y: 25.0,
    width: 1187.0,
    height: 687.0,
};

/// [`lasso_form`]'s centre-line corner (the press pixel's centre), and the edge's outer and
/// inner corners 0.75 px out and in.
const CORNER: Point = Point::new(100.5, 100.5);
/// See [`CORNER`].
const OUTER_CORNER: Point = Point::new(99.75, 99.75);
/// See [`CORNER`].
const INNER_CORNER: Point = Point::new(101.25, 101.25);

/// The bounding box of `points`: (left, top, right, bottom).
fn bbox(points: &[Point]) -> (f32, f32, f32, f32) {
    points.iter().fold(
        (f32::MAX, f32::MAX, f32::MIN, f32::MIN),
        |(l, t, r, b), p| (l.min(p.x), t.min(p.y), r.max(p.x), b.max(p.y)),
    )
}

/// The least distance from `c` to the closed polygon `points` (its sides).
fn nearest(points: &[Point], c: Point) -> f32 {
    let n = points.len();
    (0..n)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let len2 = dx * dx + dy * dy;
            let t = if len2 > 0.0 {
                (((c.x - a.x) * dx + (c.y - a.y) * dy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (a.x + dx * t - c.x).hypot(a.y + dy * t - c.y)
        })
        .fold(f32::MAX, f32::min)
}

/// The lasso's form: press (100, 100), pointer (200, 150) — whichever corner the drag started
/// from — give the interior on the edge's centre line through the two pixels' centres (100.5 …
/// 200.5 × 100.5 … 150.5), the edge 1.5 px about it (outer 99.75 … 201.25, inner 101.25 …
/// 199.75), the corners r 4 on the centre line (a corner point lies 4 √2 − 4 from its arc),
/// r 4.75 outside and 3.25 inside; a 6 px wide lasso has r 3. The arcs are flattened to within
/// 0.05 px (`ARC_TOLERANCE`), so a corner lies that much farther at most.
#[test]
fn lasso_form() {
    for (x0, y0, x1, y1) in [(100.0, 100.0, 200.0, 150.0), (200.0, 150.0, 100.0, 100.0)] {
        let shape = Shape::new(LassoRect { x0, y0, x1, y1 }, plot());
        let interior = shape.interior.expect("an interior");
        assert_eq!(bbox(&interior), (100.5, 100.5, 200.5, 150.5));
        assert_eq!(shape.edge.len(), 2, "outer and inner contours");
        assert_eq!(bbox(&shape.edge[0]), (99.75, 99.75, 201.25, 151.25));
        assert_eq!(bbox(&shape.edge[1]), (101.25, 101.25, 199.75, 149.75));
        let corner = CORNER;
        let arc = |r: f32| r * 2.0_f32.sqrt() - r;
        assert!((nearest(&interior, corner) - arc(4.0) - 0.025).abs() <= 0.026);
        let outer = OUTER_CORNER;
        assert!((nearest(&shape.edge[0], outer) - arc(4.75) - 0.025).abs() <= 0.026);
        let inner = INNER_CORNER;
        assert!((nearest(&shape.edge[1], inner) - arc(3.25) - 0.025).abs() <= 0.026);
    }
    let narrow = Shape::new(
        LassoRect {
            x0: 100.0,
            y0: 100.0,
            x1: 106.0,
            y1: 150.0,
        },
        plot(),
    );
    let interior = narrow.interior.expect("an interior");
    let corner = CORNER;
    assert!((nearest(&interior, corner) - (3.0 * 2.0_f32.sqrt() - 3.0) - 0.025).abs() <= 0.026);
}

/// One axis: a drag along one column or one row draws the edge alone, a 1.5 px line
/// from the press point to the pointer with square ends at those points, no interior: press
/// (100, 100), pointer (100, 140) → x 99.75 … 101.25, y 99.75 … 141.25; press (100, 100),
/// pointer (60, 100) → x 59.75 … 101.25, y 99.75 … 101.25. Press and pointer on one pixel: nothing.
#[test]
fn lasso_one_axis() {
    let cases = [
        ((100.0, 140.0), (99.75, 99.75, 101.25, 141.25)),
        ((60.0, 100.0), (59.75, 99.75, 101.25, 101.25)),
    ];
    for ((x1, y1), want) in cases {
        let rect = LassoRect {
            x0: 100.0,
            y0: 100.0,
            x1,
            y1,
        };
        let shape = Shape::new(rect, plot());
        assert_eq!(shape.interior, None, "no interior");
        assert_eq!(shape.edge.len(), 1, "one line");
        assert_eq!(bbox(&shape.edge[0]), want);
        assert_eq!(shape.edge[0].len(), 4, "square ends");
    }
    let rect = LassoRect {
        x0: 100.0,
        y0: 100.0,
        x1: 100.2,
        y1: 99.9,
    };
    let none = Shape::new(rect, plot());
    assert_eq!((none.interior, none.edge.len()), (None, 0));
}

/// Render risk 6 (inside the plot by geometry, no clip): a rectangle on the plot's
/// first row and last column (the lasso logic's clamp) — and one reaching past both —
/// has every vertex of every polygon inside the plot: the edge's outer half past row 25 and
/// column 1186 is cut away (top 25, right 1187), the far edges' rest stays.
#[test]
fn lasso_inside_the_plot_by_geometry() {
    for (x1, y1) in [(1186.0, 25.0), (1300.0, 0.0)] {
        let rect = LassoRect {
            x0: 600.0,
            y0: 300.0,
            x1,
            y1,
        };
        let shape = Shape::new(rect, plot());
        let interior = shape.interior.expect("an interior");
        let all = shape.edge.iter().chain([&interior]);
        for contour in all {
            let (l, t, r, b) = bbox(contour);
            assert!(
                l >= 0.0 && t >= 25.0 && r <= 1187.0 && b <= 712.0,
                "{x1}, {y1}"
            );
        }
        let (_, t, r, b) = bbox(&shape.edge[0]);
        assert_eq!((t, r, b), (25.0, 1187.0, 301.25), "{x1}, {y1}");
    }
}

/// The lasso states, the draw's part: the states the lasso logic gives without a rectangle
/// draw nothing (`draw` is called only with one); a rectangle below the threshold cannot reach
/// the draw (the function's), and press and pointer on one pixel draw no polygon.
#[test]
fn lasso_states() {
    let rect = LassoRect {
        x0: 300.0,
        y0: 300.0,
        x1: 300.0,
        y1: 300.0,
    };
    let shape = Shape::new(rect, plot());
    assert_eq!((shape.interior, shape.edge.len()), (None, 0));
}

/// The drawn lasso (the render feature), through the app on the product layout.
#[cfg(feature = "render")]
mod drawn {
    use iced::{Point, Size};
    use sauceeq_dsp::band::{BandParams, Shape as BandShape, Slope};

    use crate::backend::{BandSlot, DisplayRange, EqSnapshot};
    use crate::graph::draw::grid::line_pixel;
    use crate::graph::layout::{FreqView, Layout};
    use crate::regions::Regions;
    use crate::scenes::render::{Backend, Rendered, render_in};
    use crate::scenes::{REFERENCE_SIZE, Scene, SceneState, Step};
    use crate::theme::Mode;

    type Rgb = [u8; 3];

    /// The sizes' smallest window, 920 × 384.
    const SMALL: Size = Size::new(920.0, 384.0);

    /// Per mode: `--c-lasso`, the plot, the interior over the plot (the module's arithmetic).
    const MODES: [(Mode, Rgb, Rgb, Rgb); 2] = [
        (Mode::Dark, [255, 92, 170], [11, 11, 11], [45, 22, 33]),
        (
            Mode::Light,
            [224, 16, 122],
            [255, 255, 255],
            [252, 231, 242],
        ),
    ];

    /// A Bell slot, 12 dB/oct, Q 1.
    fn bell_slot(freq_hz: f64, gain_db: f64) -> BandSlot {
        let params = BandParams {
            shape: BandShape::Bell,
            slope: Slope::DbPerOct(12.0),
            freq_hz,
            gain_db,
            q: 1.0,
            enabled: true,
        };
        BandSlot {
            used: true,
            params,
            solo: false,
        }
    }

    /// The lasso set (B1 Bell 1 kHz 0 dB, B2 Bell 3 kHz +6 dB) at range 12 in a `size` window at
    /// `scale`, `step` replayed, the pointer then outside the window (no hover anywhere).
    fn scene(size: Size, scale: f32, step: Step) -> Scene {
        let mut snapshot = EqSnapshot::default();
        snapshot.bands[0] = bell_slot(1000.0, 0.0);
        snapshot.bands[1] = bell_slot(3000.0, 6.0);
        snapshot.display_range = DisplayRange::Db12;
        Scene {
            id: "lasso-probe",
            size,
            scale,
            state: SceneState {
                snapshot,
                steps: vec![step],
                ..SceneState::default()
            },
            demo: None,
            regions: &Regions::PRODUCT,
        }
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

    /// The window point of (`hz`, `db`) on `layout`.
    fn at(layout: &Layout, hz: f64, db: f64) -> Point {
        Point::new(layout.x_of_freq(hz) as f32, layout.y_of_db(db) as f32)
    }

    /// The pixel column or row of window coordinate `v`.
    fn cell(v: f32) -> u32 {
        line_pixel(f64::from(v)) as u32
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

    /// `brand` at coverage `c` over `ground`, a channel.
    fn cover(brand: Rgb, ground: Rgb, c: f32) -> Rgb {
        [0, 1, 2].map(|k| {
            let (b, g) = (f32::from(brand[k]), f32::from(ground[k]));
            (g + (b - g) * c).round() as u8
        })
    }

    /// The lasso on the product layout: the press at (200 Hz, +9 dB), the pointer at
    /// (2 kHz, −6 dB), range 12, held. The edge's centre line lies on the press point's and the
    /// pointer's columns and rows: those pixels are `--c-lasso` (a 1.5 px edge centred on a
    /// pixel covers it whole), the pixel beside the edge outside it 0.25 · `--c-lasso` over the
    /// plot (± 2: the renderer's coverage); an interior pixel off every line and curve (250 Hz,
    /// +7.5 dB) is 0.14 · `--c-lasso` over the plot dark, 0.10 light; the corner pixel at the
    /// press point is the plot (r 4: the arc passes 1.66 px inside it); the released frame
    /// draws nothing of it.
    #[test]
    fn lasso_drawn_and_released() {
        let l = layout(REFERENCE_SIZE);
        let (from, to) = (at(&l, 200.0, 9.0), at(&l, 2000.0, -6.0));
        let held = scene(REFERENCE_SIZE, 1.0, Step::HeldDrag { from, to });
        let released = scene(REFERENCE_SIZE, 1.0, Step::Drag { from, to });
        let app = held.app();
        let rect = app.state().lasso.expect("a lasso held");
        assert_eq!(
            (cell(rect.x0 as f32), cell(rect.y1 as f32)),
            (cell(from.x), cell(to.y))
        );
        let (x0, x1, y0, y1) = (cell(from.x), cell(to.x), cell(from.y), cell(to.y));
        let (mid_x, mid_y) = ((x0 + x1) / 2, (y0 + y1) / 2);
        let probe = (cell(l.x_of_freq(250.0) as f32), cell(l.y_of_db(7.5) as f32));
        for (mode, brand, plot, interior) in MODES {
            let img = shot(&held, mode);
            let after = shot(&released, mode);
            let m = format!("{mode:?}");
            assert_eq!(px(&after, probe), plot, "{m}: the probe is off every line");
            assert!(
                near(px(&img, probe), interior, 1),
                "{m}: interior {:?}",
                px(&img, probe)
            );
            for p in [(x0, mid_y), (x1, mid_y), (mid_x, y0), (mid_x, y1)] {
                assert!(
                    near(px(&img, p), brand, 1),
                    "{m}: edge at {p:?} {:?}",
                    px(&img, p)
                );
                assert!(!near(px(&after, p), brand, 8), "{m}: released at {p:?}");
            }
            let quarter = cover(brand, plot, 0.25);
            for p in [(x0 - 1, probe.1), (mid_x, y0 - 1)] {
                assert_eq!(px(&after, p), plot, "{m}: {p:?} off every line");
                let got = px(&img, p);
                assert!(near(got, quarter, 2), "{m}: outside the edge {p:?} {got:?}");
            }
            assert_eq!(px(&img, (x0, y0)), px(&after, (x0, y0)), "{m}: corner");
            assert!(near(px(&img, (x0, y0 + 4)), brand, 1), "{m}: the side");
        }
    }

    /// One axis, arriving at once at the 5 px threshold: a press at
    /// (300 Hz, +9 dB) moved 5 px right and held draws, in that frame, a line along the row at
    /// full strength from the press pixel to the pointer pixel; the square ends reach 0.75 px
    /// past the points (the pixel beyond each end pixel partly covered); no interior (the rows
    /// beside it at 0.25 coverage only). Moved 4 px: nothing of the lasso (below the threshold).
    #[test]
    fn lasso_at_once() {
        let l = layout(REFERENCE_SIZE);
        let from = at(&l, 300.0, 9.0);
        let from = Point::new(from.x.round(), from.y.round());
        let (x, y) = (cell(from.x), cell(from.y));
        let ends = [[79, 38, 58], [236, 181, 212]];
        for ((mode, brand, plot, _), end) in MODES.into_iter().zip(ends) {
            let m = format!("{mode:?}");
            let to = Point::new(from.x + 5.0, from.y);
            let img = shot(
                &scene(REFERENCE_SIZE, 1.0, Step::HeldDrag { from, to }),
                mode,
            );
            for cx in x..=x + 5 {
                assert!(near(px(&img, (cx, y)), brand, 1), "{m}: line at {cx}");
            }
            // The rows beside the line: 0.25 coverage. The square ends' 0.25 px past the end
            // pixels: the renderer's coverage of that short edge, measured (dark (79, 38, 58),
            // light (236, 181, 212)), ± 2.
            let quarter = cover(brand, plot, 0.25);
            for p in [(x + 2, y - 1), (x + 2, y + 1)] {
                let got = px(&img, p);
                assert!(near(got, quarter, 2), "{m}: beside {p:?} {got:?}");
            }
            for p in [(x - 1, y), (x + 6, y)] {
                let got = px(&img, p);
                assert!(near(got, end, 2), "{m}: end {p:?} {got:?}");
            }
            let to = Point::new(from.x + 4.0, from.y);
            let below = shot(
                &scene(REFERENCE_SIZE, 1.0, Step::HeldDrag { from, to }),
                mode,
            );
            for cx in x..=x + 4 {
                assert!(!near(px(&below, (cx, y)), brand, 8), "{m}: below at {cx}");
            }
        }
    }

    /// The pointer past the edge, held: the pointer above the plot (in the top bar's
    /// rows) — the lasso logic clamps it to the plot's first row — draws the far
    /// edge on that row and nothing above the plot: every pixel above the plot's top is the
    /// released frame's.
    #[test]
    fn lasso_pointer_past_the_edge() {
        let l = layout(REFERENCE_SIZE);
        let from = at(&l, 200.0, -3.0);
        let top = l.plot_top() as f32;
        let to = Point::new(at(&l, 2000.0, 0.0).x, top - 15.0);
        let held = scene(REFERENCE_SIZE, 1.0, Step::HeldDrag { from, to });
        let released = scene(REFERENCE_SIZE, 1.0, Step::Drag { from, to });
        let mid = (cell(from.x) + cell(to.x)) / 2;
        for (mode, brand, _, _) in MODES {
            let (img, after) = (shot(&held, mode), shot(&released, mode));
            let m = format!("{mode:?}");
            assert!(near(px(&img, (mid, cell(top))), brand, 1), "{m}: far edge");
            let above = (0..cell(top)).flat_map(|y| (0..img.width).map(move |x| (x, y)));
            let changed = above.filter(|&p| px(&img, p) != px(&after, p)).count();
            assert_eq!(changed, 0, "{m}: drawn above the plot");
        }
    }

    /// Sizes and scaling: at scale 2 the edge is 3 device px about the centre line
    /// (device columns 2c and 2c + 1 whole) and the corner's arc r 8 device px leaves the corner
    /// pixels the plot; at 920 × 384 the form is the same — edge on the press column, interior
    /// 0.14 · `--c-lasso` over the plot (dark).
    #[test]
    fn lasso_sizes() {
        let l = layout(REFERENCE_SIZE);
        let (from, to) = (at(&l, 200.0, 9.0), at(&l, 2000.0, -6.0));
        let (mode, brand, _, interior) = MODES[0];
        let two = shot(
            &scene(REFERENCE_SIZE, 2.0, Step::HeldDrag { from, to }),
            mode,
        );
        let after = shot(&scene(REFERENCE_SIZE, 2.0, Step::Drag { from, to }), mode);
        let (c, mid) = (cell(from.x), cell((from.y + to.y) / 2.0));
        for dx in [0, 1] {
            let p = (2 * c + dx, 2 * mid);
            assert!(
                near(px(&two, p), brand, 1),
                "scale 2: {p:?} {:?}",
                px(&two, p)
            );
        }
        let corner = (2 * c, 2 * cell(from.y));
        assert_eq!(px(&two, corner), px(&after, corner), "scale 2: corner");
        let small = SMALL;
        let s = layout(small);
        let (from, to) = (at(&s, 200.0, 9.0), at(&s, 2000.0, -6.0));
        let img = shot(&scene(small, 1.0, Step::HeldDrag { from, to }), mode);
        let p = (cell(from.x), cell((from.y + to.y) / 2.0));
        assert!(near(px(&img, p), brand, 1), "920 × 384: edge");
        let probe = (cell(s.x_of_freq(250.0) as f32), cell(s.y_of_db(7.5) as f32));
        assert!(near(px(&img, probe), interior, 1), "920 × 384: interior");
    }

    /// Not a check: writes the lasso's states for the design audit (the g1 renders,
    /// kept under `sauceeq-ui/scenes/lasso-two-bands-held/g1-states/`) — held two-axis
    /// (200 Hz +9 dB to 2 kHz −6 dB), one-axis (the same row), the pointer past the plot's top,
    /// and released — each `<mode>-<state>.png` in `$LASSO_G1_RENDERS`. By hand:
    /// `LASSO_G1_RENDERS=<dir> cargo test -p sauceeq-ui --features render -- --ignored
    /// g1_state_renders`.
    #[test]
    #[ignore = "writes the design audit's renders; run by hand"]
    fn g1_state_renders() {
        let Some(dir) = std::env::var_os("LASSO_G1_RENDERS") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let l = layout(REFERENCE_SIZE);
        let from = at(&l, 200.0, 9.0);
        let corner = at(&l, 2000.0, -6.0);
        let row = Point::new(corner.x, from.y);
        let past = Point::new(corner.x, l.plot_top() as f32 - 15.0);
        let states = [
            ("two-axis", Step::HeldDrag { from, to: corner }),
            ("one-axis", Step::HeldDrag { from, to: row }),
            ("past-the-top", Step::HeldDrag { from, to: past }),
            ("released", Step::Drag { from, to: corner }),
        ];
        for (mode, ..) in MODES {
            for (name, step) in states {
                let img = shot(&scene(REFERENCE_SIZE, 1.0, step), mode);
                let png = crate::scenes::render::encode_png(&img).expect("png");
                let file = dir.join(format!("{mode:?}-{name}.png").to_lowercase());
                crate::scenes::render::write_png(&file, &png).expect("write");
            }
        }
    }
}
