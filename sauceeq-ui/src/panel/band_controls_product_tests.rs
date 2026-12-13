//! The band controls on the product layout (the design slice's
//! "For a `structure` slice: the reference layout", item 3). Parts a1 / a2:
//! the reference copies — [`crate::regions::Regions`]' band-controls fields read by every press,
//! place and drawing reader, the reference's equal to today's functions, the product's equal to
//! the reference's (no pixel moves). Parts c1 … c7 add the product's own values and their clause
//! tests here: c1 the block's place, press area and face (the block's rules,
//! the face lines, -14) and the reference's ⏻ press area.

use iced::{Point, Size};
use sauceeq_dsp::band::{BandParams, Shape};

use crate::menus::{self, MenuKind};
use crate::model::EqState;
use crate::panel::buttons;
use crate::panel::{self, KnobId, widget};
use crate::regions::Regions;

/// The windows the copies are checked at: the reference's, the smallest, a large one (the clause's
/// three sizes).
pub(crate) const WINDOWS: [Size; 3] = [
    Size::new(1187.0, 712.0),
    Size::new(920.0, 384.0),
    Size::new(1899.0, 1139.0),
];

/// Band frequencies from below the left clamp to past the right one.
pub(crate) const FREQS: [f64; 9] = [
    10.0, 20.0, 40.0, 300.0, 1000.0, 3000.0, 8000.0, 10_000.0, 20_000.0,
];

/// Runs the band controls' hold, fade out or arrival on `app` to its end: frames at `t0` and
/// `t0` + the hold and the fade out (715 ms; an arrival ends at 260 ms).
pub(crate) fn run_out_block(app: &mut crate::app::SauceApp) {
    let t0 = std::time::Instant::now();
    let end = std::time::Duration::from_millis(panel::fade::HOLD_MS + panel::fade::FADE_OUT_MS);
    for now in [t0, t0 + end] {
        app.update(crate::app::Message::Tick(now));
    }
}

/// An EQ with one used band of `params`, selected.
pub(crate) fn eq_with(params: BandParams) -> EqState {
    let mut eq = EqState::default();
    let id = eq.create_band(params).expect("a free slot");
    eq.selection.set_only(id);
    eq
}

/// `shape`'s defaults at `freq_hz`.
pub(crate) fn band(shape: Shape, freq_hz: f64) -> BandParams {
    BandParams {
        freq_hz,
        ..BandParams::default_for(shape)
    }
}

/// Re-stated by c1 (the a review's condition 1): the product's
/// `panel_bare_point` is the block's (436, 63) — a pixel of the 8 px inset the block keeps free of
/// every part (columns 433 … 440), its centre 3.0 px inside the edge stroke (x 439.5 … 441) — the
/// ground the look-free checks sample. For one selected 1 kHz band (a Bell and the three Low
/// Cuts F-a1 compares: 12, 6 dB/oct, Brickwall) the pixel at the panel origin plus the point reads
/// the same in every frame (no shape or slope draws there), and the pixels from 4 left to 2 right
/// of it on its row (434 … 438, short of the edge stroke) read within one level a channel of it.
/// Its row lies on the GAIN label's line box (block y 63 … 73.5, line
/// height 1) — on its top row, above the cap rows (64.3 … 71.7 in Nunito at 10.5 px), which a1's
/// form of the check asked for (reported to the design lead; the point is not moved).
#[cfg(feature = "render")]
#[test]
fn regions_panel_bare_point_is_bare_on_the_product() {
    use sauceeq_dsp::band::Slope;

    use crate::backend::{BandSlot, EqSnapshot};
    use crate::scenes::render::render;
    use crate::scenes::{REFERENCE_SIZE, Scene, SceneState};

    let r = &Regions::PRODUCT;
    let mut seen = None;
    for (shape, slope) in [
        (Shape::Bell, Slope::DbPerOct(12.0)),
        (Shape::LowCut, Slope::DbPerOct(12.0)),
        (Shape::LowCut, Slope::DbPerOct(6.0)),
        (Shape::LowCut, Slope::Brickwall),
    ] {
        let params = BandParams {
            slope,
            ..band(shape, 1000.0)
        };
        let mut snapshot = EqSnapshot::default();
        let (used, solo) = (true, false);
        snapshot.bands[0] = BandSlot { used, params, solo };
        let scene = Scene {
            id: "band-controls-a1-bare-point",
            size: REFERENCE_SIZE,
            scale: 1.0,
            state: SceneState {
                snapshot,
                selection: vec![sauceeq_dsp::band::BandId::new(0).expect("band 1")],
                ..SceneState::default()
            },
            demo: None,
            regions: r,
        };
        let app = scene.app();
        let model = panel::Model::of(app.state()).expect("a panel");
        let o = widget::origin(&model, REFERENCE_SIZE, r).expect("the panel fits");
        let at = o + r.panel_bare_point;
        let img = render(&scene).expect("renders");
        let px = |x: f32| {
            let i = 4 * (at.y as usize * img.width as usize + x as usize);
            [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]]
        };
        let ground = px(at.x);
        assert_eq!((r.panel_bare_point.x, r.panel_bare_point.y), (436.0, 63.0));
        for dx in -4..=2 {
            let p = px(at.x + dx as f32);
            let near = p.iter().zip(ground).all(|(&a, b)| a.abs_diff(b) <= 1);
            assert!(near, "{shape:?} {slope:?}: ({dx}) {p:?} vs {ground:?}");
        }
        assert_eq!(*seen.get_or_insert(ground), ground, "{shape:?} {slope:?}");
        let line = KnobId::Gain.label_line(o, r);
        let row = at.y + 0.5;
        let rows = line.y..=line.y + crate::knob::widget::LABEL_PX;
        assert!(
            rows.contains(&row),
            "row {row} outside the GAIN label's line box {rows:?}"
        );
    }
}

/// The panel layer of an app, driven by mouse events as the shell drives it, for its press
/// routing: whether a left press is captured, and which panel button the press and its release
/// report (⏻ on its press, the others on their click).
// Read by `render`-gated tests here and by a test without pixel reads that is not
// `render`-gated; a build without `render` and the private tree has no reader.
#[cfg_attr(not(feature = "render"), allow(dead_code))]
pub(crate) mod pressed {
    use iced::advanced::clipboard;
    use iced::advanced::renderer::Headless;
    use iced::{Event, Pixels, Point, Renderer, Size, event, mouse};
    use iced_test::runtime::UserInterface;
    use iced_test::runtime::user_interface::Cache;

    use crate::app::Message;
    use crate::model::EqState;
    use crate::panel::{self, PanelButton};
    use crate::regions::Regions;
    use crate::theme;

    /// One panel layer over `eq` on `regions` in a `size` window.
    pub(crate) struct Layer {
        renderer: Renderer,
        cache: Option<Cache>,
        eq: EqState,
        regions: &'static Regions,
        size: Size,
    }

    impl Layer {
        pub(crate) fn new(eq: EqState, regions: &'static Regions, size: Size) -> Self {
            let renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
                theme::FONT,
                Pixels(16.0),
                Some("tiny-skia"),
            ))
            .expect("headless renderer");
            let cache = Some(Cache::default());
            Self {
                renderer,
                cache,
                eq,
                regions,
                size,
            }
        }

        /// A move to `p`, a left press and its release there: whether the layer captured the
        /// press (nothing beneath gets it), and the panel button reported.
        pub(crate) fn click(&mut self, p: Point) -> (bool, Option<PanelButton>) {
            let cursor = mouse::Cursor::Available(p);
            let cache = self.cache.take().unwrap_or_default();
            let view = panel::view(&self.eq, self.regions, None);
            let r = &mut self.renderer;
            let mut ui = UserInterface::build(view, self.size, cache, r);
            let mut messages: Vec<Message> = Vec::new();
            let press = [
                Event::Mouse(mouse::Event::CursorMoved { position: p }),
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            ];
            let (_, status) = ui.update(&press, cursor, r, &mut clipboard::Null, &mut messages);
            let release = [Event::Mouse(mouse::Event::ButtonReleased(
                mouse::Button::Left,
            ))];
            let _ = ui.update(&release, cursor, r, &mut clipboard::Null, &mut messages);
            self.cache = Some(ui.into_cache());
            let button = messages.iter().find_map(|m| match m {
                Message::PanelPress { button, .. } | Message::PanelButton { button, .. } => {
                    Some(*button)
                }
                _ => None,
            });
            (status[1] == event::Status::Captured, button)
        }
    }
}

/// The block's rule ("press area = the drawn block less its corners of
/// radius 18; presses there never reach the plot"): through the panel layer's press path on the
/// product (1187 × 712, a 1 kHz Bell: block 444 … 884 × 555 … 680), a left press is captured
/// exactly where the point lies in the 441 × 126 rectangle and either inside the r 18 corners or
/// in a button's cell (the cells routed before the corner test) — over the four corners' 27 × 27
/// squares, the outline's rows and columns ± 3 and a grid inside; a press in a cell reports that
/// cell's button. Since c2 no cell reaches a cut corner (every part inside the 8 px
/// inset). A press off the block reaches what lies beneath.
#[cfg(feature = "render")]
#[test]
fn block_is_the_press_area() {
    let r = &Regions::PRODUCT;
    let eq = eq_with(band(Shape::Bell, 1000.0));
    let model = panel::Model::of(&eq).expect("a panel");
    let o = widget::origin(&model, WINDOWS[0], r).expect("fits");
    assert_eq!(o, Point::new(444.0, 555.0));
    let mut layer = pressed::Layer::new(eq, r, WINDOWS[0]);
    // The clause's block: 441 × 126, corners r 18 (pixel centres, block-local).
    let rounded = |x: f32, y: f32| {
        let inside = (0.0..441.0).contains(&x) && (0.0..126.0).contains(&y);
        let (cx, cy) = (x.clamp(18.0, 423.0), y.clamp(18.0, 108.0));
        inside && (x - cx).hypot(y - cy) <= 18.0
    };
    let mut points: Vec<(i32, i32)> = Vec::new();
    for (x0, y0) in [(-3, -3), (417, -3), (-3, 102), (417, 102)] {
        points.extend((y0..y0 + 27).flat_map(|y| (x0..x0 + 27).map(move |x| (x, y))));
    }
    for d in -3..=3 {
        points.extend((-3..444).flat_map(|x| [(x, d), (x, 125 + d)]));
        points.extend((-3..129).flat_map(|y| [(d, y), (440 + d, y)]));
    }
    points.extend(
        (0..441)
            .step_by(7)
            .flat_map(|x| (0..126).step_by(5).map(move |y| (x, y))),
    );
    let (mut taken, mut corner_cells) = (0, 0);
    for (dx, dy) in points {
        let (x, y) = (dx as f32 + 0.5, dy as f32 + 0.5);
        let p = Point::new(o.x + x, o.y + y);
        let cell = buttons::hit_in(r.panel_cells, p, o.x, o.y);
        let in_rect = (0.0..441.0).contains(&x) && (0.0..126.0).contains(&y);
        let want = in_rect && (cell.is_some() || rounded(x, y));
        let (captured, button) = layer.click(p);
        assert_eq!(captured, want, "block-local ({x}, {y})");
        taken += usize::from(captured);
        if want && cell.is_some() {
            assert_eq!(button, cell, "the cell's button ({x}, {y})");
        }
        if cell.is_some() && !rounded(x, y) {
            corner_cells += 1;
        }
    }
    assert!(taken > 5_000, "{taken}");
    assert_eq!(corner_cells, 0, "no cell reaches a cut corner");
}

/// The product's drawn block, read from renders of the product app.
#[cfg(feature = "render")]
mod drawn {
    use iced::{Point, Size};
    use sauceeq_dsp::band::{BandId, BandParams, Shape};

    use crate::backend::{BandSlot, EqSnapshot};
    use crate::panel::{Model, widget};
    use crate::regions::Regions;
    use crate::scenes::render::{Backend, Rendered, render_in};
    use crate::scenes::{REFERENCE_SIZE, Scene, SceneState};
    use crate::theme::Mode;

    type Rgb = [f64; 3];

    const MODES: [Mode; 2] = [Mode::Dark, Mode::Light];

    /// A Bell at `hz` (0 dB, Q 1, 12 dB/oct), enabled or bypassed.
    pub(super) fn bell(hz: f64, enabled: bool) -> BandParams {
        BandParams {
            freq_hz: hz,
            enabled,
            ..BandParams::default_for(Shape::Bell)
        }
    }

    /// The product at `size` with `bands` used in slots 1, 2, …, those numbered in `selected`
    /// (0-based, the first the shown band) selected, the pointer outside the window.
    pub(super) fn scene(bands: &[BandParams], selected: &[u8], size: Size) -> Scene {
        let mut snapshot = EqSnapshot::default();
        for (slot, &params) in snapshot.bands.iter_mut().zip(bands) {
            *slot = BandSlot {
                used: true,
                params,
                solo: false,
            };
        }
        Scene {
            id: "band-controls-c1-probe",
            size,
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

    pub(super) fn shot(scene: &Scene, mode: Mode) -> Rendered {
        render_in(scene, Backend::TinySkia, mode).expect("render")
    }

    /// The block's top-left pixel in `scene` (`panel::widget::origin`).
    pub(super) fn origin(scene: &Scene) -> Point {
        let app = scene.app();
        let m = Model::of(app.state()).expect("a panel");
        widget::origin(&m, scene.size, scene.regions).expect("fits")
    }

    pub(super) fn px(img: &Rendered, (x, y): (f32, f32)) -> Rgb {
        let i = ((y as u32 * img.width + x as u32) * 4) as usize;
        [0, 1, 2].map(|k| f64::from(img.rgba[i + k]))
    }

    pub(super) fn assert_near(got: Rgb, want: Rgb, tol: f64, what: &str) {
        let ok = (0..3).all(|k| (got[k] - want[k]).abs() <= tol);
        assert!(ok, "{what}: {got:?}, want {want:?} ± {tol}");
    }

    /// `pop` at α over `--c-surface` `#151515` (dark); light: `--c-drawer` `#DFD9E7` (no tint,
    /// `--bc-tint-op` 0).
    pub(super) fn face(mode: Mode, pop: Rgb, a: f64) -> Rgb {
        match mode {
            Mode::Dark => pop.map(|c| (1.0 - a) * 21.0 + a * c),
            Mode::Light => [223.0, 217.0, 231.0],
        }
    }

    /// `--mn-edge`: dark `#3E3E3E`, light `#BDB3CA`.
    pub(super) fn edge(mode: Mode) -> Rgb {
        match mode {
            Mode::Dark => [62.0; 3],
            Mode::Light => [189.0, 179.0, 202.0],
        }
    }

    /// Band 1's pop `#5B8CFF`, band 2's `#FF8A3D`, the several-bands pop `#6D6D6D`.
    pub(super) const POP_1: Rgb = [91.0, 140.0, 255.0];
    pub(super) const POP_2: Rgb = [255.0, 138.0, 61.0];
    pub(super) const MULTI: Rgb = [109.0; 3];

    /// Block-local points clear of today's buttons, knobs and labels (and of the 8 px inset's
    /// edge): the bare point (436, 63), below the slope text (10, 115), below GAIN (220, 115).
    pub(super) const BARE: [(f32, f32); 3] = [(436.0, 63.0), (10.0, 115.0), (220.0, 115.0)];

    /// The face at the bare points of `scene` in `mode`.
    pub(super) fn faces(scene: &Scene, mode: Mode, want: Rgb, what: &str) {
        let (img, o) = (shot(scene, mode), origin(scene));
        for (x, y) in BARE {
            let got = px(&img, (o.x + x, o.y + y));
            assert_near(got, want, 1.0, &format!("{mode:?} {what} face ({x}, {y})"));
        }
    }

    /// Band 1 at 1 kHz selected — the block
    /// is opaque and flat: at three bare points `--c-surface` + band 1's pop at 0.14, (30.80,
    /// 37.66, 53.76) dark, `--c-drawer` (223, 217, 231) light, ± 1; its edge `--mn-edge` 1.5 px
    /// inside the outline: the outermost column and row are the edge, the next is half edge over
    /// the face (± 2), on all four sides; the corner pixel (outside the r 18 arc) and the pixel
    /// just outside each side read as the plot with no band selected (no shadow, no rim).
    #[test]
    fn band_controls_block() {
        let s = scene(&[bell(1000.0, true)], &[0], REFERENCE_SIZE);
        let none = scene(&[bell(1000.0, true)], &[], REFERENCE_SIZE);
        let o = origin(&s);
        assert_eq!(o, Point::new(444.0, 555.0));
        for mode in MODES {
            let want = face(mode, POP_1, 0.14);
            faces(&s, mode, want, "band 1");
            let (img, plot) = (shot(&s, mode), shot(&none, mode));
            let half = [0, 1, 2].map(|k| 0.5 * edge(mode)[k] + 0.5 * want[k]);
            // (outermost, next, outside) per side, block-local.
            let sides = [
                ((0.0, 100.0), (1.0, 100.0), (-1.0, 100.0)),
                ((440.0, 100.0), (439.0, 100.0), (441.0, 100.0)),
                ((220.0, 0.0), (220.0, 1.0), (220.0, -1.0)),
                ((220.0, 125.0), (220.0, 124.0), (220.0, 126.0)),
            ];
            for (outer, next, out) in sides {
                let at = |(x, y): (f32, f32)| (o.x + x, o.y + y);
                let what = format!("{mode:?} {outer:?}");
                assert_near(px(&img, at(outer)), edge(mode), 1.0, &what);
                assert_near(px(&img, at(next)), half, 2.0, &format!("{what}: next"));
                let (got, bare) = (px(&img, at(out)), px(&plot, at(out)));
                assert_near(got, bare, 0.0, &format!("{what}: outside"));
            }
            for (x, y) in [(0.0, 0.0), (440.0, 0.0), (0.0, 125.0), (440.0, 125.0)] {
                let at = (o.x + x, o.y + y);
                let what = format!("{mode:?} corner ({x}, {y})");
                assert_near(px(&img, at), px(&plot, at), 0.0, &what);
            }
        }
    }

    /// One band's accent is its own slot's pop — band 2 at 1 kHz selected
    /// alone, `#FF8A3D` at 0.14 over `#151515`, (53.76, 37.38, 26.60), dark; light `--c-drawer`.
    #[test]
    fn band_controls_accent() {
        let s = scene(
            &[bell(100.0, true), bell(1000.0, true)],
            &[1],
            REFERENCE_SIZE,
        );
        for mode in MODES {
            faces(&s, mode, face(mode, POP_2, 0.14), "band 2");
        }
    }

    /// Several bands —
    /// 1 kHz (shown) and 3 kHz — tint the block with `--band-multi-pop` `#6D6D6D` at 0.14 over
    /// `#151515`, 33.32 a channel, dark; light `--c-drawer`; the block placed by the shown band
    /// (left 444, as band 1 alone); c3: the several-bands mark in the number block, in its ink.
    #[test]
    fn band_controls_several_bands() {
        let s = scene(
            &[bell(1000.0, true), bell(3000.0, true)],
            &[0, 1],
            REFERENCE_SIZE,
        );
        assert_eq!(
            origin(&s),
            Point::new(444.0, 555.0),
            "the shown band places it"
        );
        for mode in MODES {
            faces(&s, mode, face(mode, MULTI, 0.14), "several bands");
        }
        // c3's lines: the several-bands mark in the number's place — both squares'
        // insides, block (25, 30) and (36, 41), in `--bc-id-text` (dark `--band-pop-text`
        // `#0B0B0B` on `--band-multi-pop`, light `--c-ink-2` `#5D5469` on the white tile), where
        // one band's number would leave the ground.
        let o = origin(&s);
        for (mode, ink) in [(Mode::Dark, [11.0; 3]), (Mode::Light, [93.0, 84.0, 105.0])] {
            let img = shot(&s, mode);
            for (x, y) in [(25.0, 30.0), (36.0, 41.0)] {
                let what = format!("{mode:?} the mark ({x}, {y})");
                assert_near(px(&img, (o.x + x, o.y + y)), ink, 1.0, &what);
            }
        }
    }

    /// The bypassed block (part b2 writes the test, `knob::knob_product_tests`: the knob group; these are c1's
    /// face lines, c4 adds the wells'): the shown band bypassed — the dark tint × `--op-dim`, band
    /// 1's pop at 0.14 × 0.38 = 0.0532 over `#151515`, (24.72, 27.33, 33.45); light unchanged
    /// `--c-drawer`; the edge unchanged (`--mn-edge` on the outermost column). c4's lines: ⏻
    /// engaged — its fill pixel (62, 20) `--c-chip-on` (`#F2F2F2` D / `#1D1524` L); the link
    /// dimmed — its fill (311, 20) `--c-well` at `--op-dim` over the bypassed face, (19.51,
    /// 21.12, 24.92) D, (235.16, 231.44, 240.12) L; no wash — the face beside ⏻, block (56, 20)
    /// and (88, 20), is the bypassed face; and, re-stating the nav-grounds test
    /// (since retired, the
    /// slice's sweep row 901), ✕'s well and the number block with its steps unchanged, bit for
    /// bit, inside their rounded corners (each's straight cross: ✕ the middle 10 columns and
    /// rows of its 26, the number block columns 20 … 41 and rows 20 … 105). c5's lines: the shape
    /// and slope wells unchanged too — their mark, name, chevron and slope text (re-stating L-a3,
    /// retired in c2) — each's straight cross inside its r 8 corners.
    #[test]
    fn band_controls_bypassed_block() {
        use crate::panel::constants as k;
        use crate::panel::widget::Well;
        let s = scene(&[bell(1000.0, false)], &[0], REFERENCE_SIZE);
        let enabled = scene(&[bell(1000.0, true)], &[0], REFERENCE_SIZE);
        let o = origin(&s);
        let mut same = Vec::new();
        let (dx, dy) = Well::Delete.at();
        let [nx, ny, nw, nh] = k::NUMBER_BLOCK;
        let ([sx, sy, sw, sh], [lx, ly, lw, lh]) = (k::WELL_SHAPE, k::WELL_SLOPE);
        let crosses = [
            (dx, dy, 26.0, 26.0, 8.0),
            (nx, ny, nw, nh, 12.0),
            (sx, sy, sw, sh, 8.0),
            (lx, ly, lw, lh, 8.0),
        ];
        for (x0, y0, w, h, r) in crosses {
            for j in 0..h as i32 {
                for i in 0..w as i32 {
                    let (i, j) = (i as f32, j as f32);
                    let cross = (r..w - r).contains(&i) || (r..h - r).contains(&j);
                    if cross {
                        same.push((x0 + i, y0 + j));
                    }
                }
            }
        }
        for mode in MODES {
            let bypassed = face(mode, POP_1, 0.14 * 0.38);
            faces(&s, mode, bypassed, "bypassed");
            let img = shot(&s, mode);
            let got = px(&img, (o.x, o.y + 100.0));
            assert_near(got, edge(mode), 1.0, &format!("{mode:?} bypassed: edge"));
            let at = |(x, y): (f32, f32)| px(&img, (o.x + x, o.y + y));
            let (on, well) = match mode {
                Mode::Dark => ([242.0; 3], [11.0; 3]),
                Mode::Light => ([29.0, 21.0, 36.0], [255.0; 3]),
            };
            assert_near(at((62.0, 20.0)), on, 1.0, &format!("{mode:?} ⏻ engaged"));
            let dimmed = [0, 1, 2].map(|i| 0.38 * well[i] + 0.62 * bypassed[i]);
            assert_near(
                at((311.0, 20.0)),
                dimmed,
                1.0,
                &format!("{mode:?} link dimmed"),
            );
            for p in [(56.0, 20.0), (88.0, 20.0)] {
                assert_near(at(p), bypassed, 1.0, &format!("{mode:?} no wash {p:?}"));
            }
            let before = shot(&enabled, mode);
            for (x, y) in &same {
                let p = (o.x + x, o.y + y);
                let what = format!("{mode:?} unchanged at block ({x}, {y})");
                assert_near(px(&img, p), px(&before, p), 0.0, &what);
            }
        }
    }

    /// The block lies over the plot's layers. Band 1, Bell
    /// 8 kHz 0 dB, selected alone at 1187 × 712: x_n 957.18 → round(736.68) = 737 > W − 487, so
    /// the block stands at its right clamp, 700 … 1140 × 555 … 680, over R3's columns 1097 …
    /// 1140. (a) Window row 650, columns 1129 … 1138 (block-local 429 … 438 × 95) and the face
    /// pixels (1136, 618) (= the bare point) and (1100, 667) (block-local (400, 112)) are the
    /// block's face — `--c-surface` + band 1's pop at 0.14 dark, `--c-drawer` light — with
    /// nothing of the analyzer's labels. (b) A dot under the block: band 2 unselected at
    /// 3736.3 Hz, −16.16 dB, its node at window (850, 600) (block-local (150, 45)): its 16 × 16
    /// reads the same with and without band 2 — the block hides it — and is the face colour. The
    /// face pixels (1100, 600), (1120, 600) (block-local (400, 45), (420, 45)) and the dot's face
    /// colour, which waited for c2 (today's stereo face and Freq knob stood there), complete T5.
    #[test]
    fn block_layer() {
        let one = bell(8000.0, true);
        let two = BandParams {
            gain_db: -16.16,
            ..bell(3736.3, true)
        };
        let s = scene(&[one, two], &[0], REFERENCE_SIZE);
        let alone = scene(&[one], &[0], REFERENCE_SIZE);
        assert_eq!(origin(&s), Point::new(700.0, 555.0), "the right clamp");
        let app = s.app();
        let m = Model::of(app.state()).expect("a panel");
        let layout =
            crate::graph::layout::Layout::new(REFERENCE_SIZE, &Regions::PRODUCT, m.range, m.view);
        let node = crate::graph::draw::nodes::centre(&two, &layout);
        assert_eq!(node, Point::new(850.5, 600.5), "band 2's node");
        for mode in MODES {
            let img = shot(&s, mode);
            let want = face(mode, POP_1, 0.14);
            let mut pixels: Vec<(f32, f32)> = (1129..=1138).map(|x| (x as f32, 650.0)).collect();
            pixels.extend([
                (1136.0, 618.0),
                (1100.0, 667.0),
                (1100.0, 600.0),
                (1120.0, 600.0),
            ]);
            for p in pixels {
                assert_near(px(&img, p), want, 1.0, &format!("{mode:?} face {p:?}"));
            }
            let without = shot(&alone, mode);
            for y in 592..608 {
                for x in 842..858 {
                    let p = (x as f32, y as f32);
                    let what = format!("{mode:?} dot {p:?}");
                    assert_near(px(&img, p), px(&without, p), 0.0, &what);
                    assert_near(px(&img, p), want, 1.0, &format!("{what}: the face"));
                }
            }
        }
    }

    /// The block at the left clamp in the smallest window — scene `range-12db-920x384` (SET5, B1
    /// Bell 40 Hz selected, range 12, 920 × 384), dark and light: the block's top-left at
    /// (64, 227); its edge (`--mn-edge`) on column 64 and column 504 (block-local row 63) and on
    /// row 227 and row 352 (block-local column 220); the analyzer labels `-60` … `-90`, beside
    /// the block on its rows, have their plates' right edges at 61.5 (left of 64), and every
    /// pixel on each plate's middle row clear of its rounded ends (plate and digits, opaque above
    /// the fills) is the frame's with no band selected: nothing of the block covers them.
    #[test]
    fn band_controls_at_the_left_clamp_at_920_by_384() {
        let s = crate::scenes::range_12db_smallest();
        assert_eq!((s.size.width, s.size.height), (920.0, 384.0));
        let none = Scene {
            state: SceneState {
                selection: vec![],
                ..s.state.clone()
            },
            ..s.clone()
        };
        let o = origin(&s);
        assert_eq!(o, Point::new(64.0, 227.0));
        let app = s.app();
        let st = app.state();
        let l = crate::graph::layout::Layout::new(
            s.size,
            s.regions,
            st.snapshot.display_range,
            st.view,
        )
        .with_analyzer_range(st.snapshot.analyzer.range);
        let beside: Vec<(&str, crate::graph::draw::scales::Plate)> =
            crate::graph::draw::scales::gray_labels(&l)
                .filter(|p| ["-60", "-70", "-80", "-90"].contains(&p.text))
                .map(|p| (p.text, p.plate))
                .collect();
        assert_eq!(beside.len(), 4, "the four labels");
        for (text, plate) in &beside {
            let r = plate.rect;
            assert_eq!(r.x + r.width, 61.5, "{text}'s plate's right edge");
            assert!(
                r.y >= 227.0 && r.y + r.height <= 353.0,
                "{text} on the block's rows: {r:?}"
            );
        }
        for mode in MODES {
            let (img, plot) = (shot(&s, mode), shot(&none, mode));
            for (x, y) in [
                (64.0, 290.0),
                (504.0, 290.0),
                (284.0, 227.0),
                (284.0, 352.0),
            ] {
                let what = format!("{mode:?} edge ({x}, {y})");
                assert_near(px(&img, (x, y)), edge(mode), 1.0, &what);
            }
            for (text, plate) in &beside {
                let y = (plate.rect.y + plate.rect.height / 2.0).floor();
                let x0 = plate.rect.x.ceil() as u32 + 3;
                let x1 = (plate.rect.x + plate.rect.width).floor() as u32 - 3;
                for x in x0..=x1 {
                    let p = (x as f32, y);
                    let what = format!("{mode:?} {text}'s plate {p:?}");
                    assert_near(px(&img, p), px(&plot, p), 0.0, &what);
                }
            }
        }
    }

    /// Not a check: writes the c1 states for the design audit — one band (1 kHz), several bands
    /// (1 kHz shown, 3 kHz), the shown band bypassed, the block at the left clamp (10 Hz) and at
    /// the right clamp (20 kHz) at the product's 1312 × 668 (A2P-02; 1187 × 712 before), and one
    /// band at 920 × 384 and at 1899 × 1139 —
    /// each the block and 24 px round it, both modes, to `$BAND_CONTROLS_C1_RENDERS/<mode>-<state>.png`
    /// (committed under `sauceeq-ui/scenes/panel-c1-states/`). By hand: `BAND_CONTROLS_C1_RENDERS=<dir>
    /// cargo test -p sauceeq-ui --features render -- --ignored c1_state_renders`.
    #[test]
    #[ignore = "writes the design audit's renders; run by hand"]
    fn c1_state_renders() {
        use crate::scenes::{PRODUCT_SIZE, SMALLEST_SIZE};
        let Some(dir) = std::env::var_os("BAND_CONTROLS_C1_RENDERS") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let large = Size::new(1899.0, 1139.0);
        let states = [
            ("one-band", scene(&[bell(1000.0, true)], &[0], PRODUCT_SIZE)),
            (
                "several-bands",
                scene(
                    &[bell(1000.0, true), bell(3000.0, true)],
                    &[0, 1],
                    PRODUCT_SIZE,
                ),
            ),
            (
                "bypassed",
                scene(&[bell(1000.0, false)], &[0], PRODUCT_SIZE),
            ),
            ("left-clamp", scene(&[bell(10.0, true)], &[0], PRODUCT_SIZE)),
            (
                "right-clamp",
                scene(&[bell(20_000.0, true)], &[0], PRODUCT_SIZE),
            ),
            ("920x384", scene(&[bell(1000.0, true)], &[0], SMALLEST_SIZE)),
            ("1899x1139", scene(&[bell(1000.0, true)], &[0], large)),
        ];
        let (w, h) = (441 + 48, 126 + 48);
        for mode in MODES {
            for (state, s) in &states {
                let (img, o) = (shot(s, mode), origin(s));
                let x0 = (o.x as u32 - 24).min(img.width - w);
                let y0 = (o.y as u32 - 24).min(img.height - h);
                let mut rgba = Vec::with_capacity((w * h * 4) as usize);
                for row in y0..y0 + h {
                    let i = ((row * img.width + x0) * 4) as usize;
                    rgba.extend_from_slice(&img.rgba[i..i + (w * 4) as usize]);
                }
                let (width, height) = (w, h);
                let crop = Rendered {
                    width,
                    height,
                    rgba,
                };
                let png = crate::scenes::render::encode_png(&crop).expect("png");
                let name = format!("{}-{state}.png", format!("{mode:?}").to_lowercase());
                crate::scenes::render::write_png(&dir.join(name), &png).expect("write");
            }
        }
    }

    /// Not a check: writes the c2 states for the design audit — c1's seven (one band, several
    /// bands, bypassed, both clamps, 920 × 384, 1899 × 1139) and the shape and slope menus open
    /// (`shape-menu-open`, `slope-menu-open-bell`) — each the block and 24 px round it, a menu's
    /// state also the 240 rows above it, both modes, to `$BAND_CONTROLS_C2_RENDERS/<mode>-<state>.png`
    /// (committed under `sauceeq-ui/scenes/panel-c2-states/`). By hand: `BAND_CONTROLS_C2_RENDERS=<dir>
    /// cargo test -p sauceeq-ui --features render -- --ignored c2_state_renders`.
    #[test]
    #[ignore = "writes the design audit's renders; run by hand"]
    fn c2_state_renders() {
        use crate::scenes::{PRODUCT_SIZE, SMALLEST_SIZE};
        let Some(dir) = std::env::var_os("BAND_CONTROLS_C2_RENDERS") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let large = Size::new(1899.0, 1139.0);
        let one = || scene(&[bell(1000.0, true)], &[0], PRODUCT_SIZE);
        let two = [bell(1000.0, true), bell(3000.0, true)];
        let [shape_menu, slope_menu, _] = crate::scenes::menu_scenes();
        let states = [
            ("one-band", one(), 0),
            ("several-bands", scene(&two, &[0, 1], PRODUCT_SIZE), 0),
            (
                "bypassed",
                scene(&[bell(1000.0, false)], &[0], PRODUCT_SIZE),
                0,
            ),
            (
                "left-clamp",
                scene(&[bell(10.0, true)], &[0], PRODUCT_SIZE),
                0,
            ),
            (
                "right-clamp",
                scene(&[bell(20_000.0, true)], &[0], PRODUCT_SIZE),
                0,
            ),
            (
                "920x384",
                scene(&[bell(1000.0, true)], &[0], SMALLEST_SIZE),
                0,
            ),
            ("1899x1139", scene(&[bell(1000.0, true)], &[0], large), 0),
            ("shape-menu-open", shape_menu, 240),
            ("slope-menu-open", slope_menu, 240),
        ];
        let w = 441 + 48;
        for mode in MODES {
            for (state, s, up) in &states {
                let (img, o) = (shot(s, mode), origin(s));
                let h = 126 + 48 + up;
                let x0 = (o.x as u32 - 24).min(img.width - w);
                let y0 = (o.y as u32 - 24 - up).min(img.height - h);
                let mut rgba = Vec::with_capacity((w * h * 4) as usize);
                for row in y0..y0 + h {
                    let i = ((row * img.width + x0) * 4) as usize;
                    rgba.extend_from_slice(&img.rgba[i..i + (w * 4) as usize]);
                }
                let (width, height) = (w, h);
                let crop = Rendered {
                    width,
                    height,
                    rgba,
                };
                let png = crate::scenes::render::encode_png(&crop).expect("png");
                let name = format!("{}-{state}.png", format!("{mode:?}").to_lowercase());
                crate::scenes::render::write_png(&dir.join(name), &png).expect("write");
            }
        }
    }
}

/// The product's block origin for one selected 1 kHz Bell in a `size` window.
pub(crate) fn product_origin(size: Size) -> Point {
    let eq = eq_with(band(Shape::Bell, 1000.0));
    let model = panel::Model::of(&eq).expect("a panel");
    widget::origin(&model, size, &Regions::PRODUCT).expect("fits")
}

/// The slope value's press area is anchored on its text's ink —
/// columns ink left − 18 … ink right + 19, rows ink top − 7 … ink bottom + 6 — and never outside
/// its button (block 223 … 302 × 9 … 32). For every slope text a band can show (each shape's
/// fixed slopes and Even Tilt's), drawn centred on the button's middle column x 263 (today's face,
/// `panel::constants::VALUE_TEXT_FACE` at 12.5 px), its ink (the glyph outlines,
/// `theme::ds2_tests::ink`) is at least 44 px wide, so the rule's columns cover the whole button
/// (ink left − 18 ≤ 223, ink right + 19 ≥ 302) — the layout's static cell is the rule's. Its rows,
/// measured on the product render of a 12 dB/oct Bell in both modes (the pixels of the button
/// that differ from the block's face), reach rows 16 … 26 or beyond, so the rule's rows cover
/// 9 … 32 too.
#[cfg(feature = "render")]
#[test]
fn slope_press_area_is_anchored_on_its_ink() {
    use sauceeq_dsp::band::Slope;
    use sauceeq_dsp::units::format::format_slope;

    use crate::panel::constants::VALUE_TEXT_FACE;
    use crate::theme::ds2_tests::ink;

    let mut texts: Vec<String> = Shape::ALL
        .iter()
        .flat_map(|s| s.fixed_slopes().iter().map(|&sl| format_slope(sl)))
        .collect();
    texts.push(format_slope(Slope::DbPerOct(6.0)));
    texts.sort();
    texts.dedup();
    assert!(texts.len() >= 8, "{texts:?}");
    for t in &texts {
        let i = ink(t, VALUE_TEXT_FACE, 12.5);
        let pen = 263.0 - f64::from(i.advance) / 2.0;
        let (left, right) = (pen + i.left, pen + i.right);
        assert!(right - left >= 44.0, "{t}: ink {:.2} wide", right - left);
        assert!(
            left - 18.0 <= 223.0 && right + 19.0 >= 302.0,
            "{t}: {left:.2} … {right:.2}"
        );
    }
    for mode in [crate::theme::Mode::Dark, crate::theme::Mode::Light] {
        let s = drawn::scene(&[drawn::bell(1000.0, true)], &[0], REFERENCE_SIZE_C2);
        let (img, o) = (drawn::shot(&s, mode), drawn::origin(&s));
        let face = drawn::px(&img, (o.x + 436.0, o.y + 63.0));
        let rows: Vec<u32> = (9..=32u32)
            .filter(|&y| {
                (223..=302u32).any(|x| {
                    let p = drawn::px(&img, (o.x + x as f32, o.y + y as f32));
                    (0..3).any(|k| (p[k] - face[k]).abs() > 8.0)
                })
            })
            .collect();
        let (top, bottom) = (rows[0], rows[rows.len() - 1]);
        assert!(
            top <= 16 && bottom >= 26,
            "{mode:?}: ink rows {top} … {bottom}"
        );
    }
}

/// The reference window for the c2 render checks.
#[cfg(feature = "render")]
const REFERENCE_SIZE_C2: Size = crate::scenes::REFERENCE_SIZE;

/// On the product both menus open upward from the block, the outline's
/// bottom row on block y 3 (its lower edge at y 4), the shape menu from block x 88, the slope
/// menu from block x 219, at the clause's sizes (150 × 222; 120 × (21n + 12)) —
/// at 1187 × 712 with a 1 kHz block at (444, 555): the shape menu 532 … 681 × 337 … 558
/// (window y 337 … 559), Bell's slope menu 663 … 782 × 379 … 558, Low Cut's 11 rows 663 … 782 ×
/// 316 … 558. Where the 11-row menu's top would come within 4 px of the window's top
/// (below H 400) it opens beside its button: from block x 320, its bottom row level with the
/// button's (block y 32).
/// In every window from 384 to 712
/// rows tall (widths 920 and 1187) and at 1899 × 1139, no menu covers its button's cell and
/// every menu stays 4 px inside the window's top.
#[test]
fn menus_never_cover_their_button() {
    use crate::menus::{Menus, Model as MenuModel};

    let r = &Regions::PRODUCT;
    let place = |eq: &EqState, kind: MenuKind, size: Size| {
        let mut menus = Menus::default();
        menus.toggle(eq, kind);
        let m = MenuModel::of(eq, r, &menus).expect("a menu");
        m.place(size).expect("placed")
    };
    let bell = eq_with(band(Shape::Bell, 1000.0));
    let cut = eq_with(band(Shape::LowCut, 1000.0));
    let window = |pl: menus::Place| {
        let b = pl.frame.outline_box();
        let o = pl.origin;
        (o.x + b.dx.0, o.x + b.dx.1, o.y + b.dy.0, o.y + b.dy.1)
    };
    let at = WINDOWS[0];
    assert_eq!(
        window(place(&bell, MenuKind::Shape, at)),
        (532.0, 681.0, 337.0, 558.0)
    );
    assert_eq!(
        window(place(&bell, MenuKind::Slope, at)),
        (663.0, 782.0, 379.0, 558.0)
    );
    assert_eq!(
        window(place(&cut, MenuKind::Slope, at)),
        (663.0, 782.0, 316.0, 558.0)
    );
    let mut sizes: Vec<Size> = (384..=712)
        .step_by(1)
        .flat_map(|h| [Size::new(920.0, h as f32), Size::new(1187.0, h as f32)])
        .collect();
    sizes.push(Size::new(1899.0, 1139.0));
    let mut beside = 0;
    for size in sizes {
        for (eq, kind) in [
            (&bell, MenuKind::Shape),
            (&bell, MenuKind::Slope),
            (&cut, MenuKind::Slope),
        ] {
            let pl = place(eq, kind, size);
            let panel = pl.panel.expect("hangs from the block");
            let (x0, x1, y0, y1) = window(pl);
            assert!(y0 >= 4.0, "{size:?} {kind:?}: top {y0}");
            let (_, cell) = r
                .panel_cells
                .iter()
                .copied()
                .find(|(b, _)| *b == kind.control())
                .expect("the control's cell");
            let c = cell.rect(panel.x, panel.y);
            let apart = x1 < c.x || x0 >= c.x + c.width || y1 < c.y || y0 >= c.y + c.height;
            assert!(apart, "{size:?} {kind:?} covers its button");
            let rows = pl.frame.rows;
            if y1 == panel.y + 3.0 {
                assert_eq!(
                    x0 - panel.x,
                    if kind == MenuKind::Shape { 88.0 } else { 219.0 }
                );
            } else {
                assert_eq!(
                    (kind, rows),
                    (MenuKind::Slope, 11),
                    "{size:?}: only the 11 rows"
                );
                assert_eq!(
                    (x0 - panel.x, y1 - panel.y),
                    (320.0, 32.0),
                    "{size:?} beside"
                );
                assert!(size.height < 400.0, "{size:?}");
                beside += 1;
            }
        }
    }
    assert_eq!(
        beside,
        2 * (400 - 384),
        "beside at H 384 … 399, both widths"
    );
}

/// The labels `Freq`, `Gain`, `Q` in Nunito 750
/// (`--fw-label`) at 10.5 px (`--fs-label`), one left-aligned line of line height 1 whose box's
/// top-left stands at the disc's origin + (57, 7) — block (117, 63), (241, 63), (365, 63) — in
/// `--bc-text-2` (`#B1B1B1` dark, `#5D5469` light) at rest; they take no presses (a press on a
/// label's pixel reaches no button and no knob disc). Drawn: in a 1 kHz Bell's frame, both modes,
/// every pixel of each label's box (its line box's rows 63 … 73, the columns of its advance + 1)
/// lies between the block's face and the label colour (± 1.5 a channel) and the fullest reaches
/// 0.9 of the way; the rows above and below the line box are the face.
#[test]
fn band_controls_label() {
    use crate::knob::widget::{Dimmed, LABEL_PX};
    use crate::theme::{FONT_SEMIBOLD, Mode};

    let r = &Regions::PRODUCT;
    let o = product_origin(WINDOWS[0]);
    let want = [("Freq", 117.0), ("Gain", 241.0), ("Q", 365.0)];
    for (k, (text, x)) in KnobId::ALL.into_iter().zip(want) {
        assert_eq!(k.label(), text);
        let line = k.label_line(o, r);
        assert_eq!((line.x - o.x, line.y - o.y), (x, 63.0), "{k:?} line box");
        let p = line + iced::Vector::new(1.5, 5.5);
        assert_eq!(
            buttons::hit_in(r.panel_cells, p, o.x, o.y),
            None,
            "{k:?} no button"
        );
        for kk in KnobId::ALL {
            let c = kk.centre_on(o, r);
            assert!(
                (p.x - c.x).hypot(p.y - c.y) > kk.geometry().radius,
                "{k:?} in {kk:?}'s disc"
            );
        }
    }
    assert_eq!(
        (LABEL_PX, FONT_SEMIBOLD),
        (10.5, iced::Font::with_name("Nunito 750"))
    );
    for (mode, hex) in [(Mode::Dark, 0xB1_B1_B1_u32), (Mode::Light, 0x5D_54_69)] {
        let c = crate::theme::in_mode(mode, || widget::label_ink(Dimmed::No, false));
        let [r8, g8, b8, _] = c.into_rgba8();
        assert_eq!(
            u32::from_be_bytes([0, r8, g8, b8]),
            hex,
            "{mode:?} --bc-text-2"
        );
        assert_eq!(c.a, 1.0);
    }
    #[cfg(feature = "render")]
    for (mode, ink) in [(Mode::Dark, [177.0; 3]), (Mode::Light, [93.0, 84.0, 105.0])] {
        let s = drawn::scene(&[drawn::bell(1000.0, true)], &[0], REFERENCE_SIZE_C2);
        let (img, so) = (drawn::shot(&s, mode), drawn::origin(&s));
        let g = drawn::px(&img, (so.x + 436.0, so.y + 63.0));
        let main = (0..3)
            .max_by(|&a, &b| (ink[a] - g[a]).abs().total_cmp(&(ink[b] - g[b]).abs()))
            .expect("a channel");
        for k in KnobId::ALL {
            let line = k.label_line(so, r);
            let w = crate::bar::draw::advance(k.label(), FONT_SEMIBOLD, LABEL_PX);
            let (x0, x1) = (line.x as i32 - 1, (line.x + w).ceil() as i32 + 1);
            let mut most: f64 = 0.0;
            for y in line.y as i32..line.y as i32 + 11 {
                for x in x0..=x1 {
                    let got = drawn::px(&img, (x as f32, y as f32));
                    for i in 0..3 {
                        let (d, reach) = (got[i] - g[i], ink[i] - g[i]);
                        let beyond = d * reach.signum() - reach.abs();
                        assert!(beyond <= 1.5, "{mode:?} {k:?} ({x}, {y}): {got:?}");
                    }
                    most = most.max((got[main] - g[main]) / (ink[main] - g[main]));
                }
            }
            assert!(most >= 0.9, "{mode:?} {k:?}: fullest {most:.2}");
            for y in [line.y as i32 - 1, line.y as i32 + 12] {
                for x in x0..=x1 {
                    let got = drawn::px(&img, (x as f32, y as f32));
                    drawn::assert_near(
                        got,
                        g,
                        1.0,
                        &format!("{mode:?} {k:?} off the line ({x}, {y})"),
                    );
                }
            }
        }
    }
}

/// Part c3 — the number block, the several-bands mark and the two steps (sheet 4c
/// the mark lines; §5; revision 5's T1 for
/// the steps and the `PANEL_STEP_FILL` entry). Expected values are the clauses' numbers and the
/// palette colours, written out (no expected value is read from the constant it
/// checks).
mod c3 {
    use iced::{Color, Point, Size, mouse};

    use crate::glyphs::{self, MULTI, Op, Paint, Part, Shape as GlyphShape, StrokeRule};
    use crate::menus::MenuKind;
    use crate::panel::PanelButton;
    use crate::panel::buttons::{self, BLOCK_CELLS};
    use crate::panel::constants as k;
    use crate::panel::widget::{Buttons, Lit, button_lit};
    use crate::theme::{DARK, LIGHT};

    /// The several-bands mark: a 30 × 26 box; two filled squares 15 × 15, corners 5,
    /// at (2, 2) and (13, 9); the front one also ringed 2.5 units wide (`--sw-multi-knockout`) in
    /// the ground's colour before its fill — drawn at 30 × 26 px the ring is 2.5 px, and the ink
    /// (the fills) spans box 2 … 28 × 2 … 24 (the 18 … 44 × 27 … 49 at block (16, 25)).
    #[test]
    fn several_bands_mark_glyph() {
        let rect = |x, y, paint| Part {
            shape: GlyphShape::Rect {
                x,
                y,
                w: 15.0,
                h: 15.0,
                rx: 5.0,
            },
            paint,
        };
        assert_eq!((MULTI.box_w, MULTI.box_h), (30.0, 26.0));
        assert_eq!(
            MULTI.paths,
            &[
                rect(2.0, 2.0, Paint::Fill),
                rect(13.0, 9.0, Paint::KnockOut(2.5))
            ]
        );
        let (ink, ground) = (
            Color::from_rgb(1.0, 0.0, 0.0),
            Color::from_rgb(0.0, 0.0, 1.0),
        );
        let rule = StrokeRule::PerUnits(2.2, 16.0);
        let at = Point::new(16.0, 25.0);
        let ops: Vec<Op> =
            glyphs::ops(&MULTI, at, Size::new(30.0, 26.0), rule, ink, ground).collect();
        let paints: Vec<(bool, Color, f32)> = ops
            .iter()
            .map(|op| match op {
                Op::Fill { colour, .. } => (true, *colour, 0.0),
                Op::Stroke { width, colour, .. } => (false, *colour, *width),
            })
            .collect();
        assert_eq!(
            paints,
            [(true, ink, 0.0), (false, ground, 2.5), (true, ink, 0.0)],
            "back square, the front's ring in the ground, the front square"
        );
        let placed = glyphs::placed_box(&MULTI, at, Size::new(30.0, 26.0));
        assert_eq!(
            (placed.x, placed.y, placed.width, placed.height),
            (16.0, 25.0, 30.0, 26.0),
            "1 : 1 at block (16, 25)"
        );
    }

    /// The steps drawn at the number block's
    /// (3, 82) and (25, 82), 18 × 22 — block (11, 90) and (33, 90) — stand exactly on c2's press
    /// cells 11 … 28 and 33 … 50 × 90 … 111 (`BLOCK_CELLS`, unmoved); the chevron's 14 px box sits
    /// at the button's + (2, 4).
    #[test]
    fn steps_stand_on_their_cells() {
        let [nx, ny, _, _] = k::NUMBER_BLOCK;
        let (sw, sh) = k::STEP_SIZE;
        let drawn = [0.0, 1.0].map(|i| {
            let x = nx + k::STEP_X + i * (sw + k::STEP_GAP);
            (x, ny + k::STEP_Y, x + sw - 1.0, ny + k::STEP_Y + sh - 1.0)
        });
        assert_eq!(
            drawn,
            [(11.0, 90.0, 28.0, 111.0), (33.0, 90.0, 50.0, 111.0)]
        );
        for (button, (x0, y0, x1, y1)) in [PanelButton::Previous, PanelButton::Next]
            .into_iter()
            .zip(drawn)
        {
            let cell = BLOCK_CELLS
                .iter()
                .find(|(b, _)| *b == button)
                .map(|&(_, c)| c)
                .expect("a cell");
            assert_eq!((cell.dx, cell.dy), ((x0, x1), (y0, y1)), "{button:?}");
        }
        let g = k::STEP_GLYPH_PX;
        assert_eq!(((sw - g) / 2.0, (sh - g) / 2.0), (2.0, 4.0));
    }

    /// The steps by the rule (A-12): a step is pointed at with the pointer on it,
    /// no menu open and no press held; pressed while the left press that landed on it is held and
    /// the pointer is on it (off it: neither; back on it: pressed again); nothing while a menu is
    /// open, or while a press held elsewhere — on the panel or
    /// passing over it from the display — goes on (the wells' looks: c4's
    /// `well_looks_follow_the_pointer_and_the_press`).
    #[test]
    fn step_looks_follow_the_pointer_and_the_press() {
        use mouse::Event::{ButtonPressed, ButtonReleased};
        let (prev, next) = (Some(PanelButton::Previous), Some(PanelButton::Next));
        let left = mouse::Button::Left;
        let rest = Buttons::default();
        assert_eq!(
            button_lit(&rest, None, next, false),
            Some(Lit::Pointed(PanelButton::Next))
        );
        assert_eq!(
            button_lit(&rest, None, prev, false),
            Some(Lit::Pointed(PanelButton::Previous))
        );
        assert_eq!(button_lit(&rest, Some(MenuKind::Shape), next, false), None);
        // The shape well has its own look since c5 (`c5::shape_slope_looks_follow_the_pointer`).
        assert_eq!(
            button_lit(&rest, None, Some(PanelButton::Shape), false),
            Some(Lit::Pointed(PanelButton::Shape))
        );
        assert_eq!(button_lit(&rest, None, None, false), None);

        let mut held = Buttons::default();
        let _ = held.route_button(&ButtonPressed(left), true, next);
        assert_eq!(
            button_lit(&held, None, next, false),
            Some(Lit::Pressed(PanelButton::Next))
        );
        assert_eq!(
            button_lit(&held, None, prev, false),
            None,
            "held on the other step"
        );
        assert_eq!(button_lit(&held, None, None, false), None, "moved off it");
        let _ = held.route_button(&ButtonReleased(left), true, next);
        assert_eq!(
            button_lit(&held, None, next, false),
            Some(Lit::Pointed(PanelButton::Next))
        );

        let mut knob = Buttons::default();
        let _ = knob.route_button(&ButtonPressed(left), true, None);
        assert_eq!(
            button_lit(&knob, None, next, false),
            None,
            "a knob's press held"
        );

        let mut passing = Buttons::default();
        let _ = passing.route_button(&ButtonPressed(left), false, None);
        assert_eq!(
            button_lit(&passing, None, next, false),
            None,
            "a display press held"
        );
    }

    /// Revision 5 §3: `PANEL_STEP_FILL` by bits — dark `--c-on-pop-overlay` rgba(11, 11, 11,
    /// 0.16), light `--c-on-neutral-overlay` rgba(29, 21, 36, 0.07).
    #[test]
    fn the_step_entry_by_bits() {
        let bits = |c: Color| [c.r, c.g, c.b, c.a].map(f32::to_bits);
        let rgba = |r: u8, g: u8, b: u8, a: f32| Color {
            a,
            ..Color::from_rgb8(r, g, b)
        };
        assert_eq!(bits(DARK.panel_step_fill), bits(rgba(11, 11, 11, 0.16)));
        assert_eq!(bits(LIGHT.panel_step_fill), bits(rgba(29, 21, 36, 0.07)));
    }

    /// The steps' and the number's cells: the number block holds no press cell but the steps'.
    #[test]
    fn the_number_block_holds_only_the_steps_cells() {
        for y in 8..118 {
            for x in 8..54 {
                let p = Point::new(x as f32 + 0.5, y as f32 + 0.5);
                let got = buttons::hit_in(&BLOCK_CELLS, p, 0.0, 0.0);
                let step =
                    (90..=111).contains(&y) && ((11..=28).contains(&x) || (33..=50).contains(&x));
                assert_eq!(got.is_some(), step, "block-local ({x}, {y})");
            }
        }
    }

    /// The renders: the product at 1187 × 712, or the panel layer alone for a held press.
    #[cfg(feature = "render")]
    pub(super) mod drawn_c3 {
        use iced::advanced::clipboard;
        use iced::advanced::renderer::{Headless, Style};
        use iced::{Color, Event, Pixels, Point, Renderer, Size, Theme, mouse};
        use iced_test::runtime::UserInterface;
        use iced_test::runtime::user_interface::Cache;

        use super::super::drawn::{MULTI, POP_1, assert_near, bell, face, origin, px, scene, shot};
        use super::super::pressed::Layer;
        use crate::app::Message;
        use crate::model::EqState;
        use crate::panel::buttons;
        use crate::panel::{self, PanelButton};
        use crate::regions::Regions;
        use crate::scenes::render::Rendered;
        use crate::scenes::{REFERENCE_SIZE, Scene, Step};
        use crate::theme::{self, Mode};

        type Rgb = [f64; 3];
        const MODES: [Mode; 2] = [Mode::Dark, Mode::Light];
        /// `--band-pop-text` dark `#0B0B0B`.
        const POP_TEXT: Rgb = [11.0; 3];
        /// `--c-ink-2` light `#5D5469`.
        const INK_2_LIGHT: Rgb = [93.0, 84.0, 105.0];
        /// Band 1's light line `#2F5BD8`.
        const LINE_1_LIGHT: Rgb = [47.0, 91.0, 216.0];
        /// `--c-well` light `#FFFFFF`.
        const WELL_LIGHT: Rgb = [255.0; 3];
        /// The number block's columns and rows above its steps clear of its r 12 corners
        /// (block 14 … 47 × 14 … 85): where the number or the mark may ink.
        const NUMBER_AREA: (std::ops::Range<i32>, std::ops::Range<i32>) = (14..48, 14..86);

        /// The number block's ground for band 1 (`--bc-id-bg`: dark the pop, light the well).
        fn ground_1(mode: Mode) -> Rgb {
            match mode {
                Mode::Dark => POP_1,
                Mode::Light => WELL_LIGHT,
            }
        }

        /// The block-local box (x0, y0, x1, y1, inclusive) of the pixels in block columns `xs`
        /// and rows `ys` of `img` (block at `o`) that differ from `ground` by more than 8 levels
        /// in a channel; `None` if none.
        pub(in super::super) fn ink_box(
            img: &Rendered,
            o: Point,
            (xs, ys): (std::ops::Range<i32>, std::ops::Range<i32>),
            ground: Rgb,
        ) -> Option<(i32, i32, i32, i32)> {
            let mut b: Option<(i32, i32, i32, i32)> = None;
            for y in ys {
                for x in xs.clone() {
                    let got = px(img, (o.x + x as f32, o.y + y as f32));
                    if (0..3).any(|i| (got[i] - ground[i]).abs() > 8.0) {
                        b = Some(b.map_or((x, y, x, y), |(x0, y0, x1, y1)| {
                            (x0.min(x), y0.min(y), x1.max(x), y1.max(y))
                        }));
                    }
                }
            }
            b
        }

        /// The fullest pixel of `img` in the block-local box toward `ink` from `ground`: its
        /// share of the way (1 = the ink itself) and the pixel.
        pub(in super::super) fn fullest(
            img: &Rendered,
            o: Point,
            b: (i32, i32, i32, i32),
            ground: Rgb,
            ink: Rgb,
        ) -> (f64, Rgb) {
            let main = (0..3)
                .max_by(|&a, &c| {
                    (ink[a] - ground[a])
                        .abs()
                        .total_cmp(&(ink[c] - ground[c]).abs())
                })
                .expect("a channel");
            let mut best = (0.0, ground);
            for y in b.1..=b.3 {
                for x in b.0..=b.2 {
                    let got = px(img, (o.x + x as f32, o.y + y as f32));
                    let share = (got[main] - ground[main]) / (ink[main] - ground[main]);
                    if share > best.0 {
                        best = (share, got);
                    }
                }
            }
            best
        }

        /// Band 1 at 1 kHz selected — the number
        /// block 8, 8, 46 × 110, r 12: its ground on its straight sides (block columns 8 and 53
        /// at row 60, the inside at (20, 70)) — dark band 1's pop `#5B8CFF`, light `#FFFFFF`; the
        /// block's face just outside them (columns 7 and 54) and at block (8, 8), outside the
        /// r 12 arc. The number "1" in `--bc-id-text` (dark `--band-pop-text` `#0B0B0B`, light
        /// band 1's line `#2F5BD8`; its fullest pixel within 2 levels) on cap rows 28 … 48 (ink
        /// rows exactly those), centred on x 31 (± 1); band 24's "24", the widest, within 31 px
        /// across, centred on x 31 (± 1), on the same rows.
        #[test]
        fn band_controls_number_block() {
            let one = scene(&[bell(1000.0, true)], &[0], REFERENCE_SIZE);
            let o = origin(&one);
            assert_eq!(o, Point::new(444.0, 555.0));
            let all = [bell(1000.0, true); 24];
            let twenty_four = scene(&all, &[23], REFERENCE_SIZE);
            for mode in MODES {
                let img = shot(&one, mode);
                let g = ground_1(mode);
                for (x, y) in [(8.0, 60.0), (53.0, 60.0), (20.0, 70.0)] {
                    let what = format!("{mode:?} ground ({x}, {y})");
                    assert_near(px(&img, (o.x + x, o.y + y)), g, 1.0, &what);
                }
                let outside = face(mode, POP_1, 0.14);
                for (x, y) in [(7.0, 60.0), (54.0, 60.0), (8.0, 8.0)] {
                    let what = format!("{mode:?} face ({x}, {y})");
                    assert_near(px(&img, (o.x + x, o.y + y)), outside, 1.0, &what);
                }
                let b = ink_box(&img, o, NUMBER_AREA, g).expect("the number");
                let (x0, y0, x1, y1) = b;
                assert_eq!((y0, y1), (28, 48), "{mode:?} \"1\" ink rows {b:?}");
                let centre = f64::from(x0 + x1 + 1) / 2.0;
                assert!(
                    (centre - 31.0).abs() <= 1.0,
                    "{mode:?} \"1\" centre {centre} {b:?}"
                );
                let ink = match mode {
                    Mode::Dark => POP_TEXT,
                    Mode::Light => LINE_1_LIGHT,
                };
                let (share, got) = fullest(&img, o, b, g, ink);
                assert_near(
                    got,
                    ink,
                    2.0,
                    &format!("{mode:?} \"1\" fullest ({share:.2})"),
                );

                let img = shot(&twenty_four, mode);
                let o24 = origin(&twenty_four);
                let g24 = px(&img, (o24.x + 20.0, o24.y + 70.0));
                let b = ink_box(&img, o24, NUMBER_AREA, g24).expect("the number");
                let (x0, y0, x1, y1) = b;
                assert_eq!((y0, y1), (28, 48), "{mode:?} \"24\" ink rows {b:?}");
                assert!(x1 - x0 < 31, "{mode:?} \"24\": {b:?} wider than 31 px");
                let centre = f64::from(x0 + x1 + 1) / 2.0;
                assert!(
                    (centre - 31.0).abs() <= 1.0,
                    "{mode:?} \"24\" centre {centre} {b:?}"
                );
            }
        }

        /// The c2 review's note for c3: the number's ink
        /// box (measured on the render, both modes) and the several-bands mark's (block
        /// 18 … 44 × 27 … 49) lie in none of the product's press cells, and a left press at the
        /// ink's centre lands on the block — captured, no button (no step, no band change).
        #[test]
        fn number_ink_in_no_press_cell() {
            let one = scene(&[bell(1000.0, true)], &[0], REFERENCE_SIZE);
            let o = origin(&one);
            let mut boxes = vec![(18, 27, 43, 48)];
            for mode in MODES {
                let img = shot(&one, mode);
                boxes.push(ink_box(&img, o, NUMBER_AREA, ground_1(mode)).expect("ink"));
            }
            let cells = Regions::PRODUCT.panel_cells;
            let eq = one.app().state().clone();
            let mut layer = Layer::new(eq, &Regions::PRODUCT, REFERENCE_SIZE);
            for (x0, y0, x1, y1) in boxes {
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        let p = Point::new(o.x + x as f32 + 0.5, o.y + y as f32 + 0.5);
                        let on = buttons::hit_in(cells, p, o.x, o.y);
                        assert_eq!(on, None, "block-local ({x}, {y})");
                    }
                }
                let mid = |a: i32, b: i32| (a + b + 1) as f32 / 2.0;
                let p = Point::new(o.x + mid(x0, x1), o.y + mid(y0, y1));
                assert_eq!(layer.click(p), (true, None), "a press at {p:?}");
            }
        }

        /// 1 kHz (shown) and 3 kHz
        /// selected — no number: the mark's ink exactly block 18 … 44 × 27 … 49 (pixel columns
        /// 18 … 43, rows 27 … 48) on the ground (dark `--band-multi-pop` `#6D6D6D`, light
        /// `#FFFFFF`); both squares' insides (25, 30) and (36, 41) in `--bc-id-text` (dark
        /// `#0B0B0B`, light `--c-ink-2` `#5D5469`, ± 1); the knock-out between them, (28, 40) —
        /// 1 px outside the front square's left side, in the back square — the ground (± 1).
        #[test]
        fn band_controls_several_bands_mark() {
            let two = scene(
                &[bell(1000.0, true), bell(3000.0, true)],
                &[0, 1],
                REFERENCE_SIZE,
            );
            let o = origin(&two);
            for mode in MODES {
                let img = shot(&two, mode);
                let (g, ink) = match mode {
                    Mode::Dark => (MULTI, POP_TEXT),
                    Mode::Light => (WELL_LIGHT, INK_2_LIGHT),
                };
                assert_near(px(&img, (o.x + 20.0, o.y + 70.0)), g, 1.0, "the ground");
                let b = ink_box(&img, o, NUMBER_AREA, g);
                assert_eq!(b, Some((18, 27, 43, 48)), "{mode:?} the mark's ink");
                for (x, y) in [(25.0, 30.0), (36.0, 41.0)] {
                    let what = format!("{mode:?} a square ({x}, {y})");
                    assert_near(px(&img, (o.x + x, o.y + y)), ink, 1.0, &what);
                }
                let what = format!("{mode:?} the knock-out");
                assert_near(px(&img, (o.x + 28.0, o.y + 40.0)), g, 1.0, &what);
            }
        }

        /// The panel layer alone over `eq` on the product at 1187 × 712 in `mode`, the pointer
        /// moved to `at` and, with `press`, a left press there held.
        pub(in super::super) fn layer_shot(
            eq: &EqState,
            mode: Mode,
            at: Point,
            press: bool,
        ) -> Rendered {
            theme::load_fonts();
            theme::in_mode(mode, || {
                let mut renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
                    theme::FONT,
                    Pixels(16.0),
                    Some("tiny-skia"),
                ))
                .expect("headless renderer");
                let size = REFERENCE_SIZE;
                let view = panel::view(eq, &Regions::PRODUCT, None);
                let mut ui = UserInterface::build(view, size, Cache::default(), &mut renderer);
                let cursor = mouse::Cursor::Available(at);
                let mut events = vec![Event::Mouse(mouse::Event::CursorMoved { position: at })];
                if press {
                    events.push(Event::Mouse(mouse::Event::ButtonPressed(
                        mouse::Button::Left,
                    )));
                }
                let mut messages: Vec<Message> = Vec::new();
                let r = &mut renderer;
                let _ = ui.update(&events, cursor, r, &mut clipboard::Null, &mut messages);
                let style = Style {
                    text_color: Color::WHITE,
                };
                ui.draw(r, &Theme::Dark, &style, cursor);
                let (width, height) = (size.width as u32, size.height as u32);
                let rgba = r.screenshot(Size::new(width, height), 1.0, Color::BLACK);
                Rendered {
                    width,
                    height,
                    rgba,
                }
            })
        }

        /// At rest the pixels
        /// block-local (12, 100) (previous, on its straight side, left of its chevron's box
        /// 13 … 26) and (34, 100) (next) are `--bc-id-step` over the ground — light
        /// rgba(29, 21, 36, 0.07) over `#FFFFFF`: (239.18, 238.62, 239.67), every band; dark
        /// rgba(11, 11, 11, 0.16) over band 1's pop: (78.20, 119.36, 215.96), over
        /// `--band-multi-pop`: (93.32, 93.32, 93.32). The pointer on the previous step: its
        /// pixel under band 1's pop `#5B8CFF` at `--op-well-hover` (0.18 D / 0.22 L): dark
        /// (80.50, 123.08, 222.99) = 0.82 · rest + 0.18 · pop, light (206.58, 216.92, 243.04) =
        /// 0.78 · rest + 0.22 · pop; pressed there, at `--op-well-press` (0.32 D / 0.40 L): dark
        /// (82.30, 125.96, 228.45), light (179.91, 199.17, 245.80); the next step at rest
        /// throughout (± 1.5). Each chevron's ink lies inside its 14 px box (button + (2, 4)), in
        /// `--bc-id-glyph` (dark `#0B0B0B`, light `--c-ink-2` `#5D5469`) at its fullest pixel
        /// (at least 0.7 of the way from the step's fill).
        #[test]
        fn step_buttons() {
            let one = scene(&[bell(1000.0, true)], &[0], REFERENCE_SIZE);
            let two = scene(
                &[bell(1000.0, true), bell(3000.0, true)],
                &[0, 1],
                REFERENCE_SIZE,
            );
            let o = origin(&one);
            let at = |img: &Rendered, x: f32| px(img, (o.x + x, o.y + 100.0));
            let rest_1 = |mode| match mode {
                Mode::Dark => [78.20, 119.36, 215.96],
                Mode::Light => [239.18, 238.62, 239.67],
            };
            for mode in MODES {
                let img = shot(&one, mode);
                for x in [12.0, 34.0] {
                    assert_near(
                        at(&img, x),
                        rest_1(mode),
                        1.5,
                        &format!("{mode:?} rest {x}"),
                    );
                }
                let img = shot(&two, mode);
                let rest_multi = match mode {
                    Mode::Dark => [93.32; 3],
                    Mode::Light => [239.18, 238.62, 239.67],
                };
                for x in [12.0, 34.0] {
                    let what = format!("{mode:?} several bands, rest {x}");
                    assert_near(at(&img, x), rest_multi, 1.5, &what);
                }
            }
            let eq = one.app().state().clone();
            let on_previous = Point::new(o.x + 15.0, o.y + 95.0);
            for (mode, hover, press) in [
                (Mode::Dark, [80.50, 123.08, 222.99], [82.30, 125.96, 228.45]),
                (
                    Mode::Light,
                    [206.58, 216.92, 243.04],
                    [179.91, 199.17, 245.80],
                ),
            ] {
                let pointed = layer_shot(&eq, mode, on_previous, false);
                assert_near(
                    at(&pointed, 12.0),
                    hover,
                    1.5,
                    &format!("{mode:?} pointed at"),
                );
                assert_near(
                    at(&pointed, 34.0),
                    rest_1(mode),
                    1.5,
                    &format!("{mode:?} next"),
                );
                let pressed = layer_shot(&eq, mode, on_previous, true);
                assert_near(at(&pressed, 12.0), press, 1.5, &format!("{mode:?} pressed"));
                assert_near(
                    at(&pressed, 34.0),
                    rest_1(mode),
                    1.5,
                    &format!("{mode:?} next"),
                );
                let away = layer_shot(&eq, mode, Point::new(o.x + 31.0, o.y + 60.0), false);
                assert_near(
                    at(&away, 12.0),
                    rest_1(mode),
                    1.5,
                    &format!("{mode:?} away"),
                );
            }
            for mode in MODES {
                let img = shot(&one, mode);
                let glyph = match mode {
                    Mode::Dark => POP_TEXT,
                    Mode::Light => INK_2_LIGHT,
                };
                for left in [11, 33] {
                    let fill = at(&img, left as f32 + 1.0);
                    let b = ink_box(&img, o, (left + 1..left + 17, 93..109), fill);
                    let (x0, y0, x1, y1) = b.expect("a chevron");
                    let what = format!("{mode:?} chevron at {left}: {b:?}");
                    assert!(x0 >= left + 2 && x1 <= left + 15, "{what}");
                    assert!(y0 >= 94 && y1 <= 107, "{what}");
                    let (share, _) = fullest(&img, o, (x0, y0, x1, y1), fill, glyph);
                    assert!(share >= 0.7, "{what}: fullest {share:.2}");
                }
            }
        }

        /// The number shown is the band's own and changes at once with the
        /// shown band — bands 1 kHz and 3 kHz, band 1 shown, then › (a panel click): the number
        /// block is pixel for pixel band 2's shown directly (no fade, no stale frame), and differs
        /// from band 1's.
        #[test]
        fn the_band_number() {
            let bands = [bell(1000.0, true), bell(3000.0, true)];
            let mut stepped = scene(&bands, &[0], REFERENCE_SIZE);
            stepped.state.steps = vec![Step::PanelButton(PanelButton::Next)];
            let direct = scene(&bands, &[1], REFERENCE_SIZE);
            let first = scene(&bands, &[0], REFERENCE_SIZE);
            let tile = |s: &Scene, mode| {
                let (img, o) = (shot(s, mode), origin(s));
                let mut out = Vec::new();
                for y in 8..118 {
                    for x in 8..54 {
                        out.push(px(&img, (o.x + x as f32, o.y + y as f32)));
                    }
                }
                out
            };
            for mode in MODES {
                let after = tile(&stepped, mode);
                assert!(
                    after == tile(&direct, mode),
                    "{mode:?}: › shows band 2 at once"
                );
                assert!(after != tile(&first, mode), "{mode:?}: and not band 1");
            }
        }

        /// Not a check: writes the c3 states for the design audit — one band, band 24, several
        /// bands, the shown band bypassed (each the block and 24 px round it, the product at
        /// 1187 × 712), and the steps at rest, the previous pointed at and pressed (the panel
        /// layer alone, the block), both modes, to `$BAND_CONTROLS_C3_RENDERS/<mode>-<state>.png`
        /// (committed under `sauceeq-ui/scenes/panel-c3-states/`). By hand:
        /// `BAND_CONTROLS_C3_RENDERS=<dir> cargo test -p sauceeq-ui --features render -- --ignored
        /// c3_state_renders`.
        #[test]
        #[ignore = "writes the design audit's renders; run by hand"]
        fn c3_state_renders() {
            let Some(dir) = std::env::var_os("BAND_CONTROLS_C3_RENDERS") else {
                return;
            };
            let dir = std::path::PathBuf::from(dir);
            let crop = |img: &Rendered, (x0, y0): (u32, u32), (w, h): (u32, u32)| {
                let mut rgba = Vec::with_capacity((w * h * 4) as usize);
                for row in y0..y0 + h {
                    let i = ((row * img.width + x0) * 4) as usize;
                    rgba.extend_from_slice(&img.rgba[i..i + (w * 4) as usize]);
                }
                Rendered {
                    width: w,
                    height: h,
                    rgba,
                }
            };
            let write = |mode: Mode, state: &str, img: &Rendered| {
                let png = crate::scenes::render::encode_png(img).expect("png");
                let name = format!("{}-{state}.png", format!("{mode:?}").to_lowercase());
                crate::scenes::render::write_png(&dir.join(name), &png).expect("write");
            };
            let one = scene(&[bell(1000.0, true)], &[0], REFERENCE_SIZE);
            let all = [bell(1000.0, true); 24];
            let states = [
                (
                    "one-band",
                    scene(&[bell(1000.0, true)], &[0], REFERENCE_SIZE),
                ),
                ("band-24", scene(&all, &[23], REFERENCE_SIZE)),
                (
                    "several-bands",
                    scene(
                        &[bell(1000.0, true), bell(3000.0, true)],
                        &[0, 1],
                        REFERENCE_SIZE,
                    ),
                ),
                (
                    "bypassed",
                    scene(&[bell(1000.0, false)], &[0], REFERENCE_SIZE),
                ),
            ];
            let o = origin(&one);
            let eq = one.app().state().clone();
            let on_previous = Point::new(o.x + 15.0, o.y + 95.0);
            let away = Point::new(o.x + 220.0, o.y + 115.0);
            for mode in MODES {
                for (state, s) in &states {
                    let (img, so) = (shot(s, mode), origin(s));
                    let at = (so.x as u32 - 24, so.y as u32 - 24);
                    write(mode, state, &crop(&img, at, (441 + 48, 126 + 48)));
                }
                for (state, at, press) in [
                    ("steps-rest", away, false),
                    ("steps-pointed-at", on_previous, false),
                    ("steps-pressed", on_previous, true),
                ] {
                    let img = layer_shot(&eq, mode, at, press);
                    write(
                        mode,
                        state,
                        &crop(&img, (o.x as u32, o.y as u32), (441, 126)),
                    );
                }
            }
        }
    }
}

/// Part c4: the square wells of the block's top row — ⏻, Proportional Q, ✕ — and
/// the one rule (the wells, -16;
/// A-12; A-17's on state, set directly: main has no Proportional Q switch).
mod c4 {
    use iced::{Color, Point, Size, mouse};
    use sauceeq_dsp::band::{BandParams, Shape, Slope};

    use super::{band, eq_with};
    use crate::glyphs::{self, DELETE, Glyph, LINK, Op, Paint, Part, Shape as GlyphShape};
    use crate::menus::MenuKind;
    use crate::model::EqState;
    use crate::panel::buttons::BLOCK_CELLS;
    use crate::panel::constants as k;
    use crate::panel::widget::{
        Buttons, Lit, Tint, Well, WellLook, WellState, button_lit, well_look, well_state,
    };
    use crate::panel::{Dims, Model, PanelButton};
    use crate::theme::{self, Mode};

    /// The three wells drawn at block (60, 8), (309, 8) and
    /// (407, 8), 26 × 26, stand exactly on c2's press cells 60 … 85, 309 … 334 and 407 … 432 ×
    /// 8 … 33 (`BLOCK_CELLS`, unmoved); each glyph's 16 px box lies centred in its well on the
    /// centre line y 21: x 65, 314, 412, rows 13 … 29.
    #[test]
    fn wells_stand_on_their_cells() {
        let s = k::WELL_SIZE;
        let drawn = Well::ALL.map(|w| {
            let (x, y) = w.at();
            (w.button(), (x, y, x + s - 1.0, y + s - 1.0))
        });
        assert_eq!(
            drawn,
            [
                (PanelButton::Bypass, (60.0, 8.0, 85.0, 33.0)),
                (PanelButton::ProportionalQ, (309.0, 8.0, 334.0, 33.0)),
                (PanelButton::Delete, (407.0, 8.0, 432.0, 33.0)),
            ]
        );
        for (button, (x0, y0, x1, y1)) in drawn {
            let cell = BLOCK_CELLS
                .iter()
                .find(|(b, _)| *b == button)
                .map(|&(_, c)| c)
                .expect("a cell");
            assert_eq!((cell.dx, cell.dy), ((x0, x1), (y0, y1)), "{button:?}");
        }
        assert_eq!(k::WELL_RADIUS, 8.0, "r 8");
        let g = k::WELL_GLYPH_PX;
        for (well, x) in Well::ALL.into_iter().zip([65.0, 314.0, 412.0]) {
            let (wx, wy) = well.at();
            let at = Point::new(wx + (s - g) / 2.0, wy + (s - g) / 2.0);
            let b = glyphs::placed_box(well.glyph(), at, Size::new(g, g));
            let got = (b.x, b.y, b.width, b.height, b.y + b.height / 2.0);
            assert_eq!(got, (x, 13.0, 16.0, 16.0, 21.0), "{well:?}");
        }
    }

    /// The rule, the pointer part (A-12): ⏻, the link and ✕ are pointed at with
    /// the pointer on them, no menu open and no press held — ⏻ also when engaged, after its click;
    /// ✕ and the link (a press that does not act at once) show pressed while the press that
    /// landed on them is held and the pointer is on them (off: neither; released there: pointed
    /// at); a held ⏻ (its press acts at once) shows no tint; a dimmed link no look at all; a
    /// press held elsewhere — on a knob or from the display — or an open menu: none.
    #[test]
    fn well_looks_follow_the_pointer_and_the_press() {
        use PanelButton::{Bypass, Delete, ProportionalQ};
        use mouse::Event::{ButtonPressed, ButtonReleased};
        let left = mouse::Button::Left;
        let rest = Buttons::default();
        for b in [Bypass, ProportionalQ, Delete] {
            let got = button_lit(&rest, None, Some(b), false);
            assert_eq!(got, Some(Lit::Pointed(b)), "{b:?}");
            let got = button_lit(&rest, Some(MenuKind::Slope), Some(b), false);
            assert_eq!(got, None, "{b:?}: a menu open");
        }
        assert_eq!(
            button_lit(&rest, None, Some(ProportionalQ), true),
            None,
            "dimmed"
        );
        for b in [Delete, ProportionalQ] {
            let mut held = Buttons::default();
            let _ = held.route_button(&ButtonPressed(left), true, Some(b));
            let got = button_lit(&held, None, Some(b), false);
            assert_eq!(got, Some(Lit::Pressed(b)), "{b:?} held");
            assert_eq!(button_lit(&held, None, None, false), None, "{b:?}: off it");
            let got = button_lit(&held, None, Some(Bypass), false);
            assert_eq!(got, None, "{b:?} held, over ⏻");
            let _ = held.route_button(&ButtonReleased(left), true, Some(b));
            let got = button_lit(&held, None, Some(b), false);
            assert_eq!(got, Some(Lit::Pointed(b)), "{b:?} released");
        }
        let mut dimmed = Buttons::default();
        let _ = dimmed.route_button(&ButtonPressed(left), true, Some(ProportionalQ));
        let got = button_lit(&dimmed, None, Some(ProportionalQ), true);
        assert_eq!(got, None, "a dimmed link pressed");
        let mut power = Buttons::default();
        let _ = power.route_button(&ButtonPressed(left), true, Some(Bypass));
        assert_eq!(
            button_lit(&power, None, Some(Bypass), false),
            None,
            "⏻ held"
        );
        let _ = power.route_button(&ButtonReleased(left), true, Some(Bypass));
        let got = button_lit(&power, None, Some(Bypass), false);
        assert_eq!(got, Some(Lit::Pointed(Bypass)), "⏻ clicked (A-12)");
        let mut knob = Buttons::default();
        let _ = knob.route_button(&ButtonPressed(left), true, None);
        assert_eq!(button_lit(&knob, None, Some(Delete), false), None, "a knob");
        let mut passing = Buttons::default();
        let _ = passing.route_button(&ButtonPressed(left), false, None);
        let got = button_lit(&passing, None, Some(Delete), false);
        assert_eq!(got, None, "a display press");
    }

    /// `#RRGGBB` at α.
    fn hex(rgb: u32, a: f32) -> Color {
        let [_, r, g, b] = rgb.to_be_bytes();
        Color {
            a,
            ..Color::from_rgb8(r, g, b)
        }
    }

    fn near(a: Color, b: Color) -> bool {
        let d = [a.r - b.r, a.g - b.g, a.b - b.b, a.a - b.a];
        d.iter().all(|d| d.abs() < 1e-6)
    }

    fn assert_look(got: WellLook, want: (Color, Option<Color>, Color), what: &str) {
        let tint = match (got.tint, want.1) {
            (Some(a), Some(b)) => near(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        let ok = near(got.fill, want.0) && tint && near(got.glyph, want.2);
        assert!(ok, "{what}: {got:?}, want {want:?}");
    }

    /// The seven states and the off rule, on the link (A-17's on states built here
    /// from `link_on`, the value `Model::gain_q` passes): a Bell's link off
    /// is the well `--c-well` with its rest ink; pointed at / pressed lay band 1's pop `#5B8CFF`
    /// over it at `--op-well-hover` (0.18 D / 0.22 L) / `--op-well-press` (0.32 / 0.40); on is
    /// engaged — `--c-chip-on` (`#F2F2F2` D / `#1D1524` L), glyph `--c-chip-on-text` (`#0B0B0B` /
    /// `#FFFFFF`) — with the same tints over it; a Low Cut's link is dimmed: no tint, the fill at
    /// `--op-dim` 0.38, the glyph `--bc-ink-dim` (`#797979` / `#7F768A`), or on and dimmed the
    /// engaged fill at 0.38 with `--c-chip-on-text` at full.
    #[test]
    fn well_seven_states() {
        let bell = Model::of(&eq_with(band(Shape::Bell, 1000.0))).expect("a panel");
        let cut = Model::of(&eq_with(band(Shape::LowCut, 1000.0))).expect("a panel");
        let (pointed, pressed) = (
            Some(Lit::Pointed(PanelButton::ProportionalQ)),
            Some(Lit::Pressed(PanelButton::ProportionalQ)),
        );
        let state = |m: &Model, lit, on| well_state(Well::Link, m, lit, on);
        let s = |engaged, dimmed, tint| WellState {
            engaged,
            dimmed,
            tint,
        };
        let (t, f, tp, tq) = (true, false, Some(Tint::Pointed), Some(Tint::Pressed));
        let states = [
            ("off", state(&bell, None, f), s(f, f, None)),
            ("pointed at", state(&bell, pointed, f), s(f, f, tp)),
            ("pressed", state(&bell, pressed, f), s(f, f, tq)),
            ("on", state(&bell, None, t), s(t, f, None)),
            ("on, pointed at", state(&bell, pointed, t), s(t, f, tp)),
            ("on, pressed", state(&bell, pressed, t), s(t, f, tq)),
            ("dimmed", state(&cut, pointed, f), s(f, t, None)),
            ("on and dimmed", state(&cut, pressed, t), s(t, t, None)),
        ];
        for (what, got, want) in states {
            assert_eq!(got, want, "{what}");
        }
        let pop = hex(0x5B8CFF, 1.0);
        let modes = [
            (
                Mode::Dark,
                [0x0B0B0B, 0xF2F2F2, 0x0B0B0B, 0xB1B1B1, 0x797979],
                0.18,
                0.32,
            ),
            (
                Mode::Light,
                [0xFFFFFF, 0x1D1524, 0xFFFFFF, 0x5D5469, 0x7F768A],
                0.22,
                0.40,
            ),
        ];
        for (mode, [well, on, on_text, rest, dim], hover, press) in modes {
            let (well, on, on_text, rest) = (
                hex(well, 1.0),
                hex(on, 1.0),
                hex(on_text, 1.0),
                hex(rest, 1.0),
            );
            let (dim, hover, press) = (
                hex(dim, 1.0),
                Some(hex(0x5B8CFF, hover)),
                Some(hex(0x5B8CFF, press)),
            );
            let wants = [
                (well, None, rest),
                (well, hover, rest),
                (well, press, rest),
                (on, None, on_text),
                (on, hover, on_text),
                (on, press, on_text),
                (Color { a: 0.38, ..well }, None, dim),
                (Color { a: 0.38, ..on }, None, on_text),
            ];
            theme::in_mode(mode, || {
                for ((what, st, _), want) in states.into_iter().zip(wants) {
                    let got = well_look(st, rest, pop);
                    assert_look(got, want, &format!("{mode:?} {what}"));
                }
            });
        }
        // Available for a Bell at every slope it has (12 … 96 dB/oct), dimmed
        // for every other shape, Even Tilt included.
        for slope in [12.0, 18.0, 24.0, 30.0, 36.0, 48.0, 72.0, 96.0] {
            let p = BandParams {
                slope: Slope::DbPerOct(slope),
                ..band(Shape::Bell, 1000.0)
            };
            assert!(!Dims::of(&p).gear, "a Bell at {slope} dB/oct");
        }
        for shape in [
            Shape::LowCut,
            Shape::Notch,
            Shape::FlatTilt,
            Shape::TiltShelf,
        ] {
            assert!(Dims::of(&band(shape, 1000.0)).gear, "{shape:?}");
        }
    }

    /// The toggle shows on or off — two states, engaged or not — for the
    /// shown band, a Bell only: a Bell shown with a Low Cut added by a Ctrl+click (the shown band
    /// unchanged) is available, off or on as its setting says; the Low Cut shown with the Bell
    /// added is dimmed, keeping its setting.
    #[test]
    fn the_link_toggle() {
        let two = |first: Shape, second: Shape| {
            let mut eq = EqState::default();
            let a = eq.create_band(band(first, 1000.0)).expect("a slot");
            let b = eq.create_band(band(second, 3000.0)).expect("a slot");
            eq.selection.set_only(a);
            eq.selection.toggle(b);
            Model::of(&eq).expect("a panel")
        };
        let bell = two(Shape::Bell, Shape::LowCut);
        let cut = two(Shape::LowCut, Shape::Bell);
        assert!(bell.multi && cut.multi, "several bands");
        for on in [false, true] {
            let got = well_state(Well::Link, &bell, None, on);
            assert_eq!(
                (got.engaged, got.dimmed),
                (on, false),
                "a Bell shown, on {on}"
            );
            let got = well_state(Well::Link, &cut, None, on);
            assert_eq!(
                (got.engaged, got.dimmed),
                (on, true),
                "a Low Cut shown, on {on}"
            );
        }
    }

    /// A 16-unit glyph of sheet 4o with `parts`, each stroked by `--sw-glyph`: drawn at 16 px
    /// every part is one 2.2 px stroke in the ink, no fill.
    pub(super) fn assert_stroked_glyph(glyph: &Glyph, parts: &[Part], what: &str) {
        assert_eq!((glyph.box_w, glyph.box_h), (16.0, 16.0), "{what}");
        assert_eq!(glyph.paths, parts, "{what}");
        let ink = Color::from_rgb(1.0, 0.0, 0.0);
        let rule = glyphs::StrokeRule::PerUnits(2.2, 16.0);
        let size = Size::new(16.0, 16.0);
        let ops = glyphs::ops(glyph, Point::ORIGIN, size, rule, ink, Color::BLACK);
        let paints: Vec<(f32, Color)> = ops
            .map(|op| match op {
                Op::Stroke { width, colour, .. } => (width, colour),
                Op::Fill { .. } => panic!("{what}: a fill"),
            })
            .collect();
        assert_eq!(paints, vec![(2.2, ink); parts.len()], "{what}");
    }

    /// Delete: a cross — `M4.6 4.6 L11.4 11.4 M11.4 4.6 L4.6 11.4`, stroked.
    #[test]
    fn delete_glyph() {
        let cross = Part {
            shape: GlyphShape::Path("M4.6 4.6 L11.4 11.4 M11.4 4.6 L4.6 11.4"),
            paint: Paint::Stroke,
        };
        assert_stroked_glyph(&DELETE, &[cross], "delete glyph");
    }

    /// Gain–Q link: two rounded rectangles 7.4 × 5.2, rx 2.6, at (1.8, 5.4) and
    /// (6.8, 5.4), stroked, no fill.
    #[test]
    fn link_glyph() {
        let rect = |x| Part {
            shape: GlyphShape::Rect {
                x,
                y: 5.4,
                w: 7.4,
                h: 5.2,
                rx: 2.6,
            },
            paint: Paint::Stroke,
        };
        assert_stroked_glyph(&LINK, &[rect(1.8), rect(6.8)], "link glyph");
    }

    /// The renders: the product at 1187 × 712 through the app.
    #[cfg(feature = "render")]
    mod drawn_c4 {
        use iced::Point;
        use sauceeq_dsp::band::{BandParams, Shape};

        use super::super::c3::drawn_c3::{fullest, ink_box, layer_shot};
        use super::super::drawn::{
            BARE, MULTI, POP_1, assert_near, bell, face, origin, px, scene, shot,
        };
        use crate::panel::constants as k;
        use crate::panel::widget::Well;
        use crate::regions::Regions;
        use crate::scenes::render::Rendered;
        use crate::scenes::{REFERENCE_SIZE, Scene};
        use crate::theme::Mode;

        type Rgb = [f64; 3];
        const MODES: [Mode; 2] = [Mode::Dark, Mode::Light];
        /// `--op-dim`.
        const DIM: f64 = 0.38;

        /// `--c-well` (`--bc-well`): `#0B0B0B` D / `#FFFFFF` L; also `--c-chip-on-text`.
        fn well(mode: Mode) -> Rgb {
            match mode {
                Mode::Dark => [11.0; 3],
                Mode::Light => [255.0; 3],
            }
        }

        /// `--c-chip-on`: `#F2F2F2` D / `#1D1524` L; also `--c-ink` (`--bc-glyph-on`).
        fn chip_on(mode: Mode) -> Rgb {
            match mode {
                Mode::Dark => [242.0; 3],
                Mode::Light => [29.0, 21.0, 36.0],
            }
        }

        /// `--bc-glyph` = `--c-ink-2`: `#B1B1B1` D / `#5D5469` L.
        fn ink_2(mode: Mode) -> Rgb {
            match mode {
                Mode::Dark => [177.0; 3],
                Mode::Light => [93.0, 84.0, 105.0],
            }
        }

        /// `--bc-ink-dim`: `#797979` D / `#7F768A` L.
        fn ink_dim(mode: Mode) -> Rgb {
            match mode {
                Mode::Dark => [121.0; 3],
                Mode::Light => [127.0, 118.0, 138.0],
            }
        }

        /// `--op-well-hover` and `--op-well-press`: 0.18 / 0.32 D, 0.22 / 0.40 L.
        fn tints(mode: Mode) -> (f64, f64) {
            match mode {
                Mode::Dark => (0.18, 0.32),
                Mode::Light => (0.22, 0.40),
            }
        }

        /// `c` under `top` at α `a`.
        fn over(c: Rgb, top: Rgb, a: f64) -> Rgb {
            [0, 1, 2].map(|i| (1.0 - a) * c[i] + a * top[i])
        }

        /// `w`'s fill pixel, block-local: 2 px inside its left side on row 20, on the straight
        /// side between the r 8 corners (revision 5 T1: ⏻'s (62, 20)).
        fn fill_at(w: Well) -> (f32, f32) {
            let (x, y) = w.at();
            (x + 2.0, y + 12.0)
        }

        fn fill(img: &Rendered, o: Point, w: Well) -> Rgb {
            let (x, y) = fill_at(w);
            px(img, (o.x + x, o.y + y))
        }

        /// `w`'s glyph box, block-local, inclusive.
        fn glyph_box(w: Well) -> (i32, i32, i32, i32) {
            let (x, y) = w.at();
            let inset = (k::WELL_SIZE - k::WELL_GLYPH_PX) / 2.0;
            let (x, y) = ((x + inset) as i32, (y + inset) as i32);
            (x, y, x + 15, y + 15)
        }

        /// The fullest pixel of `w`'s glyph toward `ink` from its well's `ground`, which must be
        /// `ink` within 2 levels a channel.
        fn glyph_ink(img: &Rendered, o: Point, w: Well, ground: Rgb, ink: Rgb, what: &str) {
            let (share, got) = fullest(img, o, glyph_box(w), ground, ink);
            assert_near(got, ink, 2.0, &format!("{what}: the glyph ({share:.2})"));
        }

        /// `w`'s centre, in the window of `s`.
        fn centre(s: &Scene, w: Well) -> Point {
            let (o, (x, y), half) = (origin(s), w.at(), k::WELL_SIZE / 2.0);
            Point::new(o.x + x + half, o.y + y + half)
        }

        /// `s` with the pointer resting at `p`.
        fn pointed(s: &Scene, p: Point) -> Scene {
            let mut s = s.clone();
            s.state.cursor = Some(p);
            s
        }

        /// The panel layer alone over `s`'s state in `mode`, the pointer at `p` and a left press
        /// held there (c3's `layer_shot`; a scene's steps press the display, not the panel): what
        /// the band controls draw while a press on them is held. What a press does to the state
        /// (⏻'s at once) is the app's, tested through it in `smoke_tests`.
        fn held(s: &Scene, p: Point, mode: Mode) -> Rendered {
            let app = s.app();
            layer_shot(app.state(), mode, p, true)
        }

        /// The bare block point of `s` (`Regions::panel_bare_point`), a pixel centre.
        fn bare(s: &Scene) -> Point {
            origin(s) + Regions::PRODUCT.panel_bare_point + iced::Vector::new(0.5, 0.5)
        }

        /// The pixels of `w` inside its r 8 corners (3 px in from each side), block-local, where
        /// its glyph may ink: columns and rows as ranges.
        fn inner(w: Well) -> (std::ops::Range<i32>, std::ops::Range<i32>) {
            let (x, y) = w.at();
            let (x, y) = (x as i32, y as i32);
            (x + 3..x + 23, y + 3..y + 23)
        }

        /// The pixels of `w` clear of its antialiased r 8 corners: its straight cross (the
        /// middle 10 columns over all 26 rows, the middle 10 rows over all 26 columns).
        fn well_cross(w: Well) -> Vec<(f32, f32)> {
            let (x, y) = w.at();
            let mut out = Vec::new();
            for j in 0..26 {
                for i in 0..26 {
                    if (8..18).contains(&i) || (8..18).contains(&j) {
                        out.push((x + i as f32, y + j as f32));
                    }
                }
            }
            out
        }

        fn one() -> Scene {
            scene(&[bell(1000.0, true)], &[0], REFERENCE_SIZE)
        }

        fn bypassed() -> Scene {
            scene(&[bell(1000.0, false)], &[0], REFERENCE_SIZE)
        }

        /// A Low Cut at 1 kHz, selected alone: the link dimmed (not a Bell).
        fn low_cut() -> Scene {
            let p = BandParams {
                freq_hz: 1000.0,
                ..BandParams::default_for(Shape::LowCut)
            };
            scene(&[p], &[0], REFERENCE_SIZE)
        }

        /// Band 1 at 1 kHz. At rest each well's
        /// fill pixel is `--c-well`; the pointer on a well lays band 1's pop over it at
        /// `--op-well-hover` — dark 0.82 · 11 + 0.18 · pop = (25.40, 34.22, 54.92), light
        /// (218.92, 229.70, 255.00) — the others at rest; a press held on ✕ or the link (it does
        /// not act at once) at `--op-well-press`: (36.60, 52.28, 89.08) D, (189.40, 209.00,
        /// 255.00) L. Engaged (the band bypassed; T1): ⏻'s fill (62, 20) `--c-chip-on` and its
        /// glyph's most-inked pixel `--c-chip-on-text`, ± 2; engaged and pointed at (A-12, after
        /// its click): the pop over the engaged fill at `--op-well-hover`, (214.82, 223.64,
        /// 244.34) D, (42.64, 47.18, 84.18) L; a press held on ⏻ (it acts at once, so the band is
        /// bypassed — the state the press made): engaged and no tint. Every fill ± 1. The held
        /// presses: the panel layer alone ([`held`]).
        #[test]
        fn the_well_rule() {
            let (one, off) = (one(), bypassed());
            let o = origin(&one);
            for mode in MODES {
                let (hover, press) = tints(mode);
                let img = shot(&one, mode);
                for w in Well::ALL {
                    let what = format!("{mode:?} {w:?} at rest");
                    assert_near(fill(&img, o, w), well(mode), 1.0, &what);
                }
                for w in Well::ALL {
                    let img = shot(&pointed(&one, centre(&one, w)), mode);
                    for v in Well::ALL {
                        let want = if v == w {
                            over(well(mode), POP_1, hover)
                        } else {
                            well(mode)
                        };
                        let what = format!("{mode:?} {w:?} pointed at: {v:?}");
                        assert_near(fill(&img, o, v), want, 1.0, &what);
                    }
                }
                for w in [Well::Link, Well::Delete] {
                    let img = held(&one, centre(&one, w), mode);
                    let want = over(well(mode), POP_1, press);
                    assert_near(
                        fill(&img, o, w),
                        want,
                        1.0,
                        &format!("{mode:?} {w:?} pressed"),
                    );
                }
                let img = shot(&off, mode);
                let what = format!("{mode:?} ⏻ engaged");
                assert_near(fill(&img, o, Well::Bypass), chip_on(mode), 1.0, &what);
                glyph_ink(&img, o, Well::Bypass, chip_on(mode), well(mode), &what);
                let img = shot(&pointed(&off, centre(&off, Well::Bypass)), mode);
                let want = over(chip_on(mode), POP_1, hover);
                let what = format!("{mode:?} ⏻ engaged, pointed at");
                assert_near(fill(&img, o, Well::Bypass), want, 1.0, &what);
                let img = held(&off, centre(&off, Well::Bypass), mode);
                let what = format!("{mode:?} ⏻ pressed: engaged, no tint");
                assert_near(fill(&img, o, Well::Bypass), chip_on(mode), 1.0, &what);
            }
        }

        /// ⏻'s well 60, 8, 26 × 26 — on row 20 column 85 is the
        /// well and column 86 the face (its drawn right edge x 86); on column 73 rows 8 and 33
        /// are the well, 7 and 34 the face; `BYPASS` inked only inside its 16 px box
        /// (65 … 80 × 13 … 28), its most-inked pixel `--bc-glyph` (`--c-ink-2`) ± 2. Pressed:
        /// engaged and the block in its bypassed form — with a press held on ⏻ over the state the
        /// press makes (the band bypassed at once, through the app in `smoke_tests`)
        /// the well is `--c-chip-on` with no tint and the face at the bare point is band 1's pop
        /// × 0.14 × 0.38 over `#151515`, (24.72, 27.33, 33.45) dark, `--c-drawer` light. Released
        /// off it: the state before the press, ⏻ at rest (the band enabled, the pointer away).
        #[test]
        fn band_controls_bypass() {
            let (one, off) = (one(), bypassed());
            let o = origin(&one);
            let away = bare(&one);
            for mode in MODES {
                let img = shot(&one, mode);
                let at = |x: f32, y: f32| px(&img, (o.x + x, o.y + y));
                let f = face(mode, POP_1, 0.14);
                for (x, y, want) in [
                    (85.0, 20.0, well(mode)),
                    (86.0, 20.0, f),
                    (73.0, 8.0, well(mode)),
                    (73.0, 33.0, well(mode)),
                    (73.0, 7.0, f),
                    (73.0, 34.0, f),
                ] {
                    assert_near(at(x, y), want, 1.0, &format!("{mode:?} ({x}, {y})"));
                }
                let b = ink_box(&img, o, inner(Well::Bypass), well(mode)).expect("the glyph");
                let inside = b.0 >= 65 && b.2 <= 80 && b.1 >= 13 && b.3 <= 28;
                assert!(inside, "{mode:?} the glyph's ink {b:?}");
                let what = format!("{mode:?} ⏻ at rest");
                glyph_ink(&img, o, Well::Bypass, well(mode), ink_2(mode), &what);

                let img = held(&off, centre(&off, Well::Bypass), mode);
                let what = format!("{mode:?} held");
                assert_near(fill(&img, o, Well::Bypass), chip_on(mode), 1.0, &what);
                let (bx, by) = BARE[0];
                let byp = face(mode, POP_1, 0.14 * 0.38);
                let got = px(&img, (o.x + bx, o.y + by));
                assert_near(got, byp, 1.0, &format!("{what}: the block bypassed"));
                let img = shot(&pointed(&one, away), mode);
                let what = format!("{mode:?} released off ⏻");
                assert_near(fill(&img, o, Well::Bypass), well(mode), 1.0, &what);
            }
        }

        /// The dimmed rest fill: `--c-well` at `--op-dim` over the block's face `ground`.
        fn dimmed_fill(mode: Mode, ground: Rgb) -> Rgb {
            over(ground, well(mode), DIM)
        }

        /// The link's well 309, 8 — a Bell's, available: `LINK` in
        /// `--bc-glyph-on` (`--c-ink`) on `--c-well`, ± 2; a Low Cut's and an Even Tilt's, and a
        /// bypassed Bell's, dimmed: its fill `--c-well` at 0.38 over the block — dark
        /// over (30.80, 37.66, 53.76): (23.28, 27.53, 37.51), over the bypassed (24.72, 27.33,
        /// 33.45): (19.51, 21.12, 24.92); light (235.16, 231.44, 240.12) — and its glyph
        /// `--bc-ink-dim`, ± 2. Several bands: the shown band's (a Bell shown with a Low Cut
        /// selected is available; the Low Cut shown, dimmed).
        #[test]
        fn proportional_q() {
            let (one, cut) = (one(), low_cut());
            let tilt = scene(
                &[BandParams {
                    freq_hz: 1000.0,
                    ..BandParams::default_for(Shape::FlatTilt)
                }],
                &[0],
                REFERENCE_SIZE,
            );
            let lc = BandParams {
                freq_hz: 3000.0,
                ..BandParams::default_for(Shape::LowCut)
            };
            let bell_shown = scene(&[bell(1000.0, true), lc], &[0, 1], REFERENCE_SIZE);
            let cut_shown = scene(&[bell(1000.0, true), lc], &[1, 0], REFERENCE_SIZE);
            let w = Well::Link;
            for mode in MODES {
                let o = origin(&one);
                let img = shot(&one, mode);
                let what = format!("{mode:?} a Bell's link");
                assert_near(fill(&img, o, w), well(mode), 1.0, &what);
                glyph_ink(&img, o, w, well(mode), chip_on(mode), &what);
                let ground = face(mode, POP_1, 0.14);
                for (what, s) in [("Low Cut", &cut), ("Even Tilt", &tilt)] {
                    let (img, o) = (shot(s, mode), origin(s));
                    let want = dimmed_fill(mode, ground);
                    let what = format!("{mode:?} {what}: dimmed");
                    assert_near(fill(&img, o, w), want, 1.0, &what);
                    glyph_ink(&img, o, w, want, ink_dim(mode), &what);
                }
                let s = bypassed();
                let (img, o) = (shot(&s, mode), origin(&s));
                let want = dimmed_fill(mode, face(mode, POP_1, 0.14 * 0.38));
                let what = format!("{mode:?} a bypassed Bell: dimmed");
                assert_near(fill(&img, o, w), want, 1.0, &what);
                glyph_ink(&img, o, w, want, ink_dim(mode), &what);
                let (img, o) = (shot(&bell_shown, mode), origin(&bell_shown));
                let what = format!("{mode:?} a Bell shown, a Low Cut too");
                assert_near(fill(&img, o, w), well(mode), 1.0, &what);
                let (img, o) = (shot(&cut_shown, mode), origin(&cut_shown));
                let ground = face(mode, MULTI, 0.14);
                let what = format!("{mode:?} the Low Cut shown, a Bell too");
                assert_near(fill(&img, o, w), dimmed_fill(mode, ground), 1.0, &what);
            }
        }

        /// ✕'s well 407, 8 — on row 20 column 432 the well, 433 the face; `DELETE`
        /// inked only inside its box 412 … 427 × 13 … 28, its most-inked pixel `--bc-glyph`
        /// (`--c-ink-2`) ± 2; pressed (a press held on it): the pop at `--op-well-press` over
        /// the well (± 1); the shown band bypassed: its well's straight cross unchanged, bit for
        /// bit.
        #[test]
        fn band_controls_delete() {
            let (one, off) = (one(), bypassed());
            let o = origin(&one);
            let w = Well::Delete;
            for mode in MODES {
                let img = shot(&one, mode);
                let at = |x: f32, y: f32| px(&img, (o.x + x, o.y + y));
                assert_near(at(432.0, 20.0), well(mode), 1.0, &format!("{mode:?} 432"));
                let f = face(mode, POP_1, 0.14);
                assert_near(at(433.0, 20.0), f, 1.0, &format!("{mode:?} 433"));
                let b = ink_box(&img, o, inner(w), well(mode)).expect("the glyph");
                let inside = b.0 >= 412 && b.2 <= 427 && b.1 >= 13 && b.3 <= 28;
                assert!(inside, "{mode:?} the glyph's ink {b:?}");
                glyph_ink(&img, o, w, well(mode), ink_2(mode), &format!("{mode:?} ✕"));
                let pressed = held(&one, centre(&one, w), mode);
                let want = over(well(mode), POP_1, tints(mode).1);
                assert_near(
                    fill(&pressed, o, w),
                    want,
                    1.0,
                    &format!("{mode:?} pressed"),
                );
                let byp = shot(&off, mode);
                for (x, y) in well_cross(w) {
                    let p = (o.x + x, o.y + y);
                    let what = format!("{mode:?} bypassed: ({x}, {y})");
                    assert_near(px(&byp, p), px(&img, p), 0.0, &what);
                }
            }
        }

        /// A dimmed well (the link of a Low Cut) takes no pointed-at and no pressed
        /// look — the pointer on it, or a press held there, leaves its 26 × 26 pixels as at rest;
        /// its fill is the dimmed one ((23.28, 27.53, 37.51) D, (235.16, 231.44, 240.12) L) and
        /// its glyph `--bc-ink-dim` (`#797979` D, `#7F768A` L), ± 2.
        #[test]
        fn dimmed_well() {
            let cut = low_cut();
            let (o, w) = (origin(&cut), Well::Link);
            let p = centre(&cut, w);
            for mode in MODES {
                let rest = shot(&cut, mode);
                let want = dimmed_fill(mode, face(mode, POP_1, 0.14));
                assert_near(fill(&rest, o, w), want, 1.0, &format!("{mode:?} the fill"));
                glyph_ink(&rest, o, w, want, ink_dim(mode), &format!("{mode:?}"));
                for (what, img) in [
                    ("pointed at", shot(&pointed(&cut, p), mode)),
                    ("pressed", held(&cut, p, mode)),
                ] {
                    let (x0, y0) = w.at();
                    for j in 0..26 {
                        for i in 0..26 {
                            let q = (o.x + x0 + i as f32, o.y + y0 + j as f32);
                            let at = format!("{mode:?} {what}: {q:?}");
                            assert_near(px(&img, q), px(&rest, q), 0.0, &at);
                        }
                    }
                }
            }
        }

        /// The room 373, 8, 26 × 26 between the Dynamic switch and ✕ draws nothing —
        /// every pixel is the block's face (± 1), at rest, the band bypassed, the pointer on the
        /// link, and with several bands.
        #[test]
        fn room_kept_empty() {
            let one = one();
            let multi = scene(
                &[bell(1000.0, true), bell(3000.0, true)],
                &[0, 1],
                REFERENCE_SIZE,
            );
            let multi_pop = MULTI;
            let states = [
                ("rest", one.clone(), POP_1, 0.14),
                ("bypassed", bypassed(), POP_1, 0.14 * 0.38),
                (
                    "link pointed at",
                    pointed(&one, centre(&one, Well::Link)),
                    POP_1,
                    0.14,
                ),
                ("several bands", multi, multi_pop, 0.14),
            ];
            for mode in MODES {
                for (what, s, pop, a) in &states {
                    let (img, o) = (shot(s, mode), origin(s));
                    let want = face(mode, *pop, *a);
                    for y in 8..34 {
                        for x in 373..399 {
                            let p = (o.x + x as f32, o.y + y as f32);
                            let at = format!("{mode:?} {what}: block ({x}, {y})");
                            assert_near(px(&img, p), want, 1.0, &at);
                        }
                    }
                }
            }
        }

        /// At once on the press the button shows the band
        /// bypassed — a frame with the press held over the state it makes (the band bypassed;
        /// [`held`]) draws ⏻'s 26 × 26 pixels exactly as the bypassed band's with no pointer
        /// (engaged, no tint: nothing of the press itself shows); a partly bypassed
        /// multi-selection shows the shown band's state (1 kHz shown enabled with 3 kHz
        /// bypassed: at rest; 1 kHz shown bypassed with 3 kHz enabled: engaged).
        #[test]
        fn the_bypass_button() {
            let (one, off) = (one(), bypassed());
            let o = origin(&one);
            let p = centre(&one, Well::Bypass);
            let (x0, y0) = Well::Bypass.at();
            let enabled_shown = scene(
                &[bell(1000.0, true), bell(3000.0, false)],
                &[0, 1],
                REFERENCE_SIZE,
            );
            let bypassed_shown = scene(
                &[bell(1000.0, false), bell(3000.0, true)],
                &[0, 1],
                REFERENCE_SIZE,
            );
            for mode in MODES {
                let (held, done) = (held(&off, p, mode), shot(&off, mode));
                for j in 0..26 {
                    for i in 0..26 {
                        let q = (o.x + x0 + i as f32, o.y + y0 + j as f32);
                        let what = format!("{mode:?} held: {q:?}");
                        assert_near(px(&held, q), px(&done, q), 0.0, &what);
                    }
                }
                let img = shot(&enabled_shown, mode);
                let o = origin(&enabled_shown);
                let what = format!("{mode:?} mixed, the shown band enabled");
                assert_near(fill(&img, o, Well::Bypass), well(mode), 1.0, &what);
                let img = shot(&bypassed_shown, mode);
                let o = origin(&bypassed_shown);
                let what = format!("{mode:?} mixed, the shown band bypassed");
                assert_near(fill(&img, o, Well::Bypass), chip_on(mode), 1.0, &what);
            }
        }

        /// Not a check: writes the c4 states for the design audit — the block at rest (one band,
        /// several bands), each well pointed at, ✕ and the link pressed, ⏻ held, the band
        /// bypassed (⏻ engaged, the link dimmed), bypassed with ⏻ pointed at (A-12), a Low Cut
        /// (the link dimmed) with the pointer on the link — each the block and 24 px round it,
        /// both modes, to `$BAND_CONTROLS_C4_RENDERS/<mode>-<state>.png` (committed under
        /// `sauceeq-ui/scenes/panel-c4-states/`). By hand: `BAND_CONTROLS_C4_RENDERS=<dir> cargo test
        /// -p sauceeq-ui --features render -- --ignored c4_state_renders`.
        #[test]
        #[ignore = "writes the design audit's renders; run by hand"]
        fn c4_state_renders() {
            let Some(dir) = std::env::var_os("BAND_CONTROLS_C4_RENDERS") else {
                return;
            };
            let dir = std::path::PathBuf::from(dir);
            let (one, off, cut) = (one(), bypassed(), low_cut());
            let multi = scene(
                &[bell(1000.0, true), bell(3000.0, true)],
                &[0, 1],
                REFERENCE_SIZE,
            );
            let c = |s: &Scene, w| centre(s, w);
            // (state, scene, a press held on this point: the panel layer alone, the block only).
            let states = [
                ("rest", one.clone(), None),
                ("several-bands", multi.clone(), None),
                (
                    "bypass-pointed-at",
                    pointed(&one, c(&one, Well::Bypass)),
                    None,
                ),
                ("link-pointed-at", pointed(&one, c(&one, Well::Link)), None),
                (
                    "delete-pointed-at",
                    pointed(&one, c(&one, Well::Delete)),
                    None,
                ),
                (
                    "several-bands-delete-pointed-at",
                    pointed(&multi, c(&multi, Well::Delete)),
                    None,
                ),
                ("link-pressed", one.clone(), Some(c(&one, Well::Link))),
                ("delete-pressed", one.clone(), Some(c(&one, Well::Delete))),
                ("bypass-held", off.clone(), Some(c(&off, Well::Bypass))),
                ("bypassed", off.clone(), None),
                (
                    "bypassed-bypass-pointed-at",
                    pointed(&off, c(&off, Well::Bypass)),
                    None,
                ),
                (
                    "low-cut-link-pointed-at",
                    pointed(&cut, c(&cut, Well::Link)),
                    None,
                ),
            ];
            for mode in MODES {
                for (state, s, press) in &states {
                    let o = origin(s);
                    let (img, margin) = match press {
                        Some(p) => (held(s, *p, mode), 0),
                        None => (shot(s, mode), 24),
                    };
                    let (w, h) = (441 + 2 * margin, 126 + 2 * margin);
                    let (x0, y0) = (o.x as u32 - margin, o.y as u32 - margin);
                    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
                    for row in y0..y0 + h {
                        let i = ((row * img.width + x0) * 4) as usize;
                        rgba.extend_from_slice(&img.rgba[i..i + (w * 4) as usize]);
                    }
                    let crop = Rendered {
                        width: w,
                        height: h,
                        rgba,
                    };
                    let png = crate::scenes::render::encode_png(&crop).expect("png");
                    let name = format!("{}-{state}.png", format!("{mode:?}").to_lowercase());
                    crate::scenes::render::write_png(&dir.join(name), &png).expect("write");
                }
            }
        }
    }
}

/// Part c5: the wide wells of the block's top row — the shape well and the slope
/// well — and their states (sheet 4c, by the rule and the off rule); the glyphs
/// c5 adds to `glyphs.rs`.
mod c5 {
    use iced::{Color, Point, Size, mouse};
    use sauceeq_dsp::band::{BandParams, Shape};

    use super::c4::assert_stroked_glyph;
    use super::{band, eq_with};
    use crate::glyphs::{
        self, CHEVRON_DOWN, CHEVRON_UP, Op, Paint, Part, SHAPE_MARKS, SLOPE_MARKS,
        Shape as GlyphShape, StrokeRule,
    };
    use crate::menus::MenuKind;
    use crate::panel::buttons::BLOCK_CELLS;
    use crate::panel::constants as k;
    use crate::panel::widget::{
        Buttons, Lit, Tint, WellState, WideWell, button_lit, press_acts_at_once, wide_state,
    };
    use crate::panel::{Model, PanelButton};

    /// Chevron down — `M5 6.5 L8 9.5 L11 6.5`, stroked by `--sw-glyph`.
    #[test]
    fn chevron_down_glyph() {
        let part = Part {
            shape: GlyphShape::Path("M5 6.5 L8 9.5 L11 6.5"),
            paint: Paint::Stroke,
        };
        assert_stroked_glyph(&CHEVRON_DOWN, &[part], "chevron down");
    }

    /// Chevron up — `M5 9.5 L8 6.5 L11 9.5`, stroked by `--sw-glyph`.
    #[test]
    fn chevron_up_glyph() {
        let part = Part {
            shape: GlyphShape::Path("M5 9.5 L8 6.5 L11 9.5"),
            paint: Paint::Stroke,
        };
        assert_stroked_glyph(&CHEVRON_UP, &[part], "chevron up");
    }

    /// The slope marks: eleven, in the sheet's order (Brickwall, 96, 72, 48, 36, 30,
    /// 24, 18, 12, 6, 0 dB/oct), each a 14 × 13 box holding one stroke from (2.5, 11), 10.5 units
    /// long, at the clause's angle — 90° for Brickwall, 90° × (1 − e^(−slope / 30)) otherwise —
    /// with the clause's path data; drawn by `--sw-glyph-own`, the stroke is 2.2 px at 14 × 13
    /// and at twice the size (it does not scale); `slope_mark` finds each by its slope and none
    /// for a slope between the steps (21.7 dB/oct).
    #[test]
    fn slope_marks() {
        let table: [(Option<f32>, &str, f64); 11] = [
            (None, "M2.5 11 L2.50 0.50", 90.00),
            (Some(96.0), "M2.5 11 L3.17 0.52", 86.33),
            (Some(72.0), "M2.5 11 L3.99 0.61", 81.84),
            (Some(48.0), "M2.5 11 L5.77 1.02", 71.83),
            (Some(36.0), "M2.5 11 L7.28 1.65", 62.89),
            (Some(30.0), "M2.5 11 L8.24 2.20", 56.89),
            (Some(24.0), "M2.5 11 L9.31 3.01", 49.56),
            (Some(18.0), "M2.5 11 L10.47 4.17", 40.61),
            (Some(12.0), "M2.5 11 L11.62 5.80", 29.67),
            (Some(6.0), "M2.5 11 L12.58 8.05", 16.31),
            (Some(0.0), "M2.5 11 L13.00 11.00", 0.00),
        ];
        let ink = Color::from_rgb(1.0, 0.0, 0.0);
        for (i, (slope, data, deg)) in table.into_iter().enumerate() {
            let what = format!("slope mark {slope:?}");
            let mark = &SLOPE_MARKS[i];
            assert_eq!((mark.box_w, mark.box_h), (14.0, 13.0), "{what}");
            let part = Part {
                shape: GlyphShape::Path(data),
                paint: Paint::Stroke,
            };
            assert_eq!(mark.paths, &[part], "{what}");
            assert!(std::ptr::eq(
                glyphs::slope_mark(slope).expect("a mark"),
                mark
            ));
            // The line's two points, from the path data.
            let n: Vec<f64> = data
                .split(['M', 'L', ' '])
                .filter(|t| !t.is_empty())
                .map(|t| t.parse().expect("a number"))
                .collect();
            let (dx, dy) = (n[2] - n[0], n[1] - n[3]);
            assert_eq!((n[0], n[1]), (2.5, 11.0), "{what}: from (2.5, 11)");
            assert!(((dx * dx + dy * dy).sqrt() - 10.5).abs() < 0.01, "{what}");
            let angle = dy.atan2(dx).to_degrees();
            // The end points are given to 0.01 units: the angle they make to 0.06°.
            assert!((angle - deg).abs() < 0.06, "{what}: {angle}°");
            let rule = slope.map_or(90.0, |s| 90.0 * (1.0 - (-f64::from(s) / 30.0).exp()));
            assert!((rule - deg).abs() < 0.005, "{what}: the rule's {rule}°");
            for size in [Size::new(14.0, 13.0), Size::new(28.0, 26.0)] {
                let own = StrokeRule::Own(glyphs::OWN_STROKE);
                let ops: Vec<(f32, Color)> =
                    glyphs::ops(mark, Point::ORIGIN, size, own, ink, Color::BLACK)
                        .map(|op| match op {
                            Op::Stroke { width, colour, .. } => (width, colour),
                            Op::Fill { .. } => panic!("{what}: a fill"),
                        })
                        .collect();
                assert_eq!(ops, vec![(2.2, ink)], "{what} at {size:?}");
            }
        }
        assert!(glyphs::slope_mark(Some(21.7)).is_none());
    }

    /// The ten shape marks, in the shape order (`Shape::ALL`),
    /// each a 20 × 12 box holding one filled path — the clause's data — and no stroke: drawn it
    /// is one fill in the host's colour. At 20 × 12 px the box is drawn 1 : 1; at 14 × 9 it
    /// scales by 0.7 and sits 0.30 px from the top and the bottom.
    #[test]
    fn shape_mark_glyphs() {
        let table: [(&str, Shape, &str); 10] = [
            (
                "Bell mark",
                Shape::Bell,
                "M0 12 C5 12 6.2 1.5 10 1.5 C13.8 1.5 15 12 20 12 Z",
            ),
            (
                "Low Shelf mark",
                Shape::LowShelf,
                "M0 12 L0 2.5 L6.5 2.5 C10 2.5 10 8.5 13.5 8.5 L20 8.5 L20 12 Z",
            ),
            (
                "Low Cut mark",
                Shape::LowCut,
                "M1.5 12 C3.5 5 6 2 10 2 L20 2 L20 12 Z",
            ),
            (
                "High Shelf mark",
                Shape::HighShelf,
                "M0 12 L0 8.5 L6.5 8.5 C10 8.5 10 2.5 13.5 2.5 L20 2.5 L20 12 Z",
            ),
            (
                "High Cut mark",
                Shape::HighCut,
                "M18.5 12 C16.5 5 14 2 10 2 L0 2 L0 12 Z",
            ),
            (
                "Notch mark",
                Shape::Notch,
                "M0 12 L0 4 L7 4 C8.6 4 9.1 11.6 10 11.6 C10.9 11.6 11.4 4 13 4 L20 4 L20 12 Z",
            ),
            (
                "Band Pass mark",
                Shape::BandPass,
                "M3.5 12 C5.8 12 6.6 2.5 8.8 2.5 L11.2 2.5 C13.4 2.5 14.2 12 16.5 12 Z",
            ),
            (
                "Tilt Shelf mark",
                Shape::TiltShelf,
                "M0 12 L0 10.5 L4 10.5 L16 1.5 L20 1.5 L20 12 Z",
            ),
            (
                "Even Tilt mark",
                Shape::FlatTilt,
                "M0 12 L0 8.5 L20 4 L20 12 Z",
            ),
            ("All Pass mark", Shape::AllPass, "M0 12 L0 6 L20 6 L20 12 Z"),
        ];
        assert_eq!(table.map(|(_, s, _)| s), Shape::ALL, "the shape order");
        assert_eq!(
            Shape::FlatTilt.name(),
            "Even Tilt",
            "the ninth shape's name"
        );
        let ink = Color::from_rgb(1.0, 0.0, 0.0);
        let rule = StrokeRule::PerUnits(glyphs::GLYPH_STROKE, glyphs::GLYPH_UNITS);
        for (i, (id, shape, data)) in table.into_iter().enumerate() {
            let mark = glyphs::shape_mark(shape.index());
            assert!(std::ptr::eq(mark, &SHAPE_MARKS[i]), "{id}");
            assert_eq!((mark.box_w, mark.box_h), (20.0, 12.0), "{id}");
            let part = Part {
                shape: GlyphShape::Path(data),
                paint: Paint::Fill,
            };
            assert_eq!(mark.paths, &[part], "{id}");
            let size = Size::new(20.0, 12.0);
            let ops: Vec<Color> = glyphs::ops(mark, Point::ORIGIN, size, rule, ink, Color::BLACK)
                .map(|op| match op {
                    Op::Fill { colour, .. } => colour,
                    Op::Stroke { .. } => panic!("{id}: a stroke"),
                })
                .collect();
            assert_eq!(ops, vec![ink], "{id}");
            let one = glyphs::fit(mark, size);
            assert_eq!((one.scale, one.offset), (1.0, iced::Vector::ZERO), "{id}");
            let small = glyphs::fit(mark, Size::new(14.0, 9.0));
            assert!((small.scale - 0.7).abs() < 1e-6, "{id}");
            assert!(small.offset.x.abs() < 1e-5, "{id}");
            assert!((small.offset.y - 0.3).abs() < 1e-5, "{id}");
        }
    }

    /// The shape well 92, 8, 125 × 26 and the slope well 223, 9,
    /// 80 × 24 stand exactly on c2's press cells 92 … 216 × 8 … 33 and 223 … 302 × 9 … 32
    /// (`BLOCK_CELLS`, unmoved); r 8; the shape mark's box 20 × 12 at (100, 15) — rows
    /// 15 … 27 about the centre line y 21 —, the name's pen at x 126, the chevron's 14 px box at
    /// (199, 14), its centre on y 21 and its right edge 4 px inside the well's (213 = 217 − 4).
    #[test]
    fn shape_slope_wells_stand_on_their_cells() {
        for (well, want) in [
            (WideWell::Shape, (92.0, 8.0, 216.0, 33.0)),
            (WideWell::Slope, (223.0, 9.0, 302.0, 32.0)),
        ] {
            let [x, y, w, h] = well.rect();
            assert_eq!((x, y, x + w - 1.0, y + h - 1.0), want, "{well:?}");
            let cell = BLOCK_CELLS
                .iter()
                .find(|(b, _)| *b == well.button())
                .map(|&(_, c)| c)
                .expect("a cell");
            assert_eq!((cell.dx, cell.dy), ((want.0, want.2), (want.1, want.3)));
        }
        assert_eq!(k::WELL_RADIUS, 8.0);
        let [sx, _, sw, _] = k::WELL_SHAPE;
        let (mw, mh) = k::SHAPE_MARK;
        let mark = (sx + k::SHAPE_MARK_DX, k::WELL_CENTRE_Y - mh / 2.0, mw, mh);
        assert_eq!(mark, (100.0, 15.0, 20.0, 12.0));
        assert_eq!(sx + k::SHAPE_NAME_DX, 126.0);
        let g = k::SHAPE_CHEVRON_PX;
        let at = Point::new(
            sx + sw - k::SHAPE_CHEVRON_PAD_R - g,
            k::WELL_CENTRE_Y - g / 2.0,
        );
        let b = glyphs::placed_box(&CHEVRON_DOWN, at, Size::new(g, g));
        let got = (b.x, b.y, b.width, b.y + b.height / 2.0, b.x + b.width);
        assert_eq!(got, (199.0, 14.0, 14.0, 21.0, 213.0));
        assert_eq!(k::VALUE_TEXT_PX, 12.5, "--fs-value");
        assert_eq!(k::VALUE_TEXT_FACE, crate::theme::FONT_VALUE, "Nunito 850");
    }

    /// The rule on the wide wells (-047, -048): pointed at with the
    /// pointer on them, no menu open and no press held; their press acts at once (the menu opens
    /// on it), so a held press shows no tint — nor does one held elsewhere; nothing while a menu
    /// is open. ⏻, the shape and the slope well act at once; the steps, the link and ✕ do not.
    #[test]
    fn shape_slope_looks_follow_the_pointer() {
        use PanelButton as B;
        use mouse::Event::{ButtonPressed, ButtonReleased};
        let left = mouse::Button::Left;
        let rest = Buttons::default();
        for b in [B::Shape, B::Slope] {
            let pointed = Some(Lit::Pointed(b));
            assert_eq!(button_lit(&rest, None, Some(b), false), pointed);
            for menu in [MenuKind::Shape, MenuKind::Slope] {
                assert_eq!(button_lit(&rest, Some(menu), Some(b), false), None);
            }
            let mut held = Buttons::default();
            let _ = held.route_button(&ButtonPressed(left), true, Some(b));
            assert_eq!(button_lit(&held, None, Some(b), false), None, "{b:?} held");
            let _ = held.route_button(&ButtonReleased(left), true, Some(b));
            assert_eq!(button_lit(&held, None, Some(b), false), pointed);
            let mut knob = Buttons::default();
            let _ = knob.route_button(&ButtonPressed(left), true, None);
            assert_eq!(button_lit(&knob, None, Some(b), false), None, "a knob's");
        }
        let at_once = [B::Bypass, B::Shape, B::Slope];
        for b in [
            B::Previous,
            B::Next,
            B::Bypass,
            B::Shape,
            B::Slope,
            B::ProportionalQ,
            B::Delete,
        ] {
            assert_eq!(press_acts_at_once(b), at_once.contains(&b), "{b:?}");
        }
    }

    /// Each well is engaged while its own menu is open (and only then);
    /// the slope well is dimmed for Even Tilt — no pointed-at look on it — and the shape well
    /// never; a bypassed band leaves both as they are; the pointed-at look follows `lit`.
    #[test]
    fn shape_slope_states() {
        let of = |p: BandParams, menu| {
            let m = Model::of(&eq_with(p)).expect("a panel");
            Model { menu, ..m }
        };
        let s = |engaged, dimmed, tint| WellState {
            engaged,
            dimmed,
            tint,
        };
        let bell = band(Shape::Bell, 1000.0);
        let even = band(Shape::FlatTilt, 1000.0);
        let off = BandParams {
            enabled: false,
            ..bell
        };
        let lit = |b| Some(Lit::Pointed(b));
        let (sh, sl, tp) = (WideWell::Shape, WideWell::Slope, Some(Tint::Pointed));
        let (shape, slope) = (Some(MenuKind::Shape), Some(MenuKind::Slope));
        let cases = [
            ("shape", sh, of(bell, None), None, s(false, false, None)),
            (
                "shape lit",
                sh,
                of(bell, None),
                lit(B::Shape),
                s(false, false, tp),
            ),
            (
                "shape open",
                sh,
                of(bell, shape),
                None,
                s(true, false, None),
            ),
            (
                "shape, slope open",
                sh,
                of(bell, slope),
                None,
                s(false, false, None),
            ),
            (
                "slope open",
                sl,
                of(bell, slope),
                None,
                s(true, false, None),
            ),
            (
                "slope, shape open",
                sl,
                of(bell, shape),
                None,
                s(false, false, None),
            ),
            (
                "slope lit",
                sl,
                of(bell, None),
                lit(B::Slope),
                s(false, false, tp),
            ),
            (
                "slope, shape lit",
                sl,
                of(bell, None),
                lit(B::Shape),
                s(false, false, None),
            ),
            (
                "Even Tilt slope",
                sl,
                of(even, None),
                lit(B::Slope),
                s(false, true, None),
            ),
            (
                "Even Tilt shape",
                sh,
                of(even, None),
                None,
                s(false, false, None),
            ),
            (
                "bypassed shape",
                sh,
                of(off, None),
                None,
                s(false, false, None),
            ),
            (
                "bypassed slope",
                sl,
                of(off, None),
                None,
                s(false, false, None),
            ),
        ];
        for (what, well, m, lit, want) in cases {
            assert_eq!(wide_state(well, &m, lit), want, "{what}");
        }
    }

    use PanelButton as B;

    /// The renders: the product at 1187 × 712 through the app.
    #[cfg(feature = "render")]
    mod drawn_c5 {
        use iced::Point;
        use sauceeq_dsp::band::{BandParams, Shape};

        use super::super::c3::drawn_c3::{fullest, ink_box, layer_shot};
        use super::super::drawn::{POP_1, assert_near, bell, face, origin, px, scene, shot};
        use crate::panel::PanelButton;
        use crate::panel::widget::WideWell;
        use crate::scenes::render::Rendered;
        use crate::scenes::{REFERENCE_SIZE, Scene, Step};
        use crate::theme::Mode;

        type Rgb = [f64; 3];
        const MODES: [Mode; 2] = [Mode::Dark, Mode::Light];

        /// `--c-well` (`--bc-well`), also `--c-chip-on-text`: `#0B0B0B` D / `#FFFFFF` L.
        fn well(mode: Mode) -> Rgb {
            match mode {
                Mode::Dark => [11.0; 3],
                Mode::Light => [255.0; 3],
            }
        }

        /// `--c-ink` (`--bc-text`), also `--c-chip-on`: `#F2F2F2` D / `#1D1524` L.
        fn ink(mode: Mode) -> Rgb {
            match mode {
                Mode::Dark => [242.0; 3],
                Mode::Light => [29.0, 21.0, 36.0],
            }
        }

        /// `--c-ink-2` (`--bc-glyph`; several bands' `--bc-mark`): `#B1B1B1` D / `#5D5469` L.
        fn ink_2(mode: Mode) -> Rgb {
            match mode {
                Mode::Dark => [177.0; 3],
                Mode::Light => [93.0, 84.0, 105.0],
            }
        }

        /// `--bc-ink-dim`: `#797979` D / `#7F768A` L.
        fn ink_dim(mode: Mode) -> Rgb {
            match mode {
                Mode::Dark => [121.0; 3],
                Mode::Light => [127.0, 118.0, 138.0],
            }
        }

        /// Band 1's line (`--band-1-line` = `--bc-mark`): `#5B8CFF` D / `#2F5BD8` L.
        fn line_1(mode: Mode) -> Rgb {
            match mode {
                Mode::Dark => [91.0, 140.0, 255.0],
                Mode::Light => [47.0, 91.0, 216.0],
            }
        }

        /// `--op-well-hover`: 0.18 D / 0.22 L.
        fn hover(mode: Mode) -> f64 {
            match mode {
                Mode::Dark => 0.18,
                Mode::Light => 0.22,
            }
        }

        fn over(c: Rgb, top: Rgb, a: f64) -> Rgb {
            [0, 1, 2].map(|i| (1.0 - a) * c[i] + a * top[i])
        }

        fn at(img: &Rendered, o: Point, (x, y): (f32, f32)) -> Rgb {
            px(img, (o.x + x, o.y + y))
        }

        /// `params` selected alone.
        fn one(params: BandParams) -> Scene {
            scene(&[params], &[0], REFERENCE_SIZE)
        }

        /// `shape`'s defaults at 1 kHz.
        fn shape_at(shape: Shape) -> BandParams {
            BandParams {
                freq_hz: 1000.0,
                ..BandParams::default_for(shape)
            }
        }

        /// `s` after a click on `button`: its menu open.
        fn opened(s: &Scene, button: PanelButton) -> Scene {
            let mut s = s.clone();
            s.state.steps.push(Step::PanelButton(button));
            s
        }

        /// `well`'s centre in the window of `s`.
        fn centre(s: &Scene, well: WideWell) -> Point {
            let ([x, y, w, h], o) = (well.rect(), origin(s));
            Point::new(o.x + x + w / 2.0, o.y + y + h / 2.0)
        }

        /// `s` with the pointer resting on `well`'s centre.
        fn pointed(s: &Scene, well: WideWell) -> Scene {
            let mut out = s.clone();
            out.state.cursor = Some(centre(s, well));
            out
        }

        /// The coverage edges of the ink toward `ink` from `ground` over the block-local
        /// columns `xs` and rows `ys`: the top edge (the first inked row + its uncovered share)
        /// and the bottom edge (the last inked row + its covered share), a row's coverage its
        /// fullest pixel's share.
        fn ink_edges(
            img: &Rendered,
            o: Point,
            (xs, ys): (std::ops::Range<i32>, std::ops::Range<i32>),
            ground: Rgb,
            ink: Rgb,
        ) -> (f64, f64) {
            let main = (0..3)
                .max_by(|&a, &c| {
                    (ink[a] - ground[a])
                        .abs()
                        .total_cmp(&(ink[c] - ground[c]).abs())
                })
                .expect("a channel");
            let rows: Vec<(i32, f64)> = ys
                .map(|y| {
                    let share = xs.clone().fold(0.0_f64, |m, x| {
                        let got = at(img, o, (x as f32, y as f32));
                        m.max((got[main] - ground[main]) / (ink[main] - ground[main]))
                    });
                    (y, share.min(1.0))
                })
                .filter(|&(_, share)| share > 0.05)
                .collect();
            let (first, last) = (rows[0], rows[rows.len() - 1]);
            (
                f64::from(first.0) + 1.0 - first.1,
                f64::from(last.0) + last.1,
            )
        }

        /// Band 1 at 1 kHz,
        /// each of the ten shapes, both modes — the well 92 … 216 × 8 … 33 in `--c-well` (its
        /// fill (94, 21); the block's face at columns 91, 217 and rows 7, 34); the mark's ink
        /// inside 100 … 119 × 15 … 26, its top row the shape's (15 + the path's least y), its
        /// bottom row 26, its fullest pixel band 1's line (`--bc-mark`) ± 2; the name's ink from
        /// column 126 or 127 (the pen at 126) to at most 196 (the 71 px name room), its fullest
        /// pixel `--bc-text` ± 2, the first letter's cap centre on y 21 ± 0.5 (columns
        /// 126 … 131, the coverage edges); the chevron's ink inside 201 … 210 × 17 … 24 (the
        /// 14 px box at (199, 14)), its fullest pixel `--bc-glyph` (`--c-ink-2`) ± 2. Several
        /// bands: the mark in `--c-ink-2`.
        #[test]
        fn shape_button() {
            let tops = [16, 17, 17, 17, 17, 19, 17, 16, 19, 21];
            for mode in MODES {
                let (g, blk) = (well(mode), face(mode, POP_1, 0.14));
                for (shape, top) in Shape::ALL.into_iter().zip(tops) {
                    let s = one(shape_at(shape));
                    let what = format!("{mode:?} {shape:?}");
                    let (img, o) = (shot(&s, mode), origin(&s));
                    assert_near(at(&img, o, (94.0, 21.0)), g, 1.0, &format!("{what}: fill"));
                    for p in [(92.0, 21.0), (216.0, 21.0), (150.0, 8.0), (150.0, 33.0)] {
                        assert_near(at(&img, o, p), g, 1.0, &format!("{what}: well {p:?}"));
                    }
                    for p in [(91.0, 21.0), (217.0, 21.0), (150.0, 7.0), (150.0, 34.0)] {
                        assert_near(at(&img, o, p), blk, 1.0, &format!("{what}: face {p:?}"));
                    }
                    let mark = ink_box(&img, o, (96..126, 13..29), g).expect("a mark");
                    assert!(
                        mark.0 >= 100 && mark.2 <= 119 && mark.1 == top && mark.3 == 26,
                        "{what}: the mark's ink {mark:?}, top {top}"
                    );
                    let (_, got) = fullest(&img, o, mark, g, line_1(mode));
                    assert_near(got, line_1(mode), 2.0, &format!("{what}: --bc-mark"));
                    let name = ink_box(&img, o, (122..198, 13..29), g).expect("a name");
                    assert!(
                        (126..=127).contains(&name.0) && name.2 <= 196,
                        "{what}: the name's ink {name:?}"
                    );
                    let (_, got) = fullest(&img, o, name, g, ink(mode));
                    assert_near(got, ink(mode), 2.0, &format!("{what}: --bc-text"));
                    let (top, bottom) = ink_edges(&img, o, (126..132, 13..29), g, ink(mode));
                    let cap = (top + bottom) / 2.0;
                    assert!(
                        (cap - 21.0).abs() <= 0.5,
                        "{what}: cap {top:.2} … {bottom:.2}, centre {cap:.2}"
                    );
                    let chevron = ink_box(&img, o, (198..212, 13..29), g).expect("a chevron");
                    let inside = chevron.0 >= 201 && chevron.2 <= 210;
                    assert!(
                        inside && chevron.1 >= 17 && chevron.3 <= 24,
                        "{what}: the chevron's ink {chevron:?}"
                    );
                    let (_, got) = fullest(&img, o, chevron, g, ink_2(mode));
                    assert_near(got, ink_2(mode), 2.0, &format!("{what}: --bc-glyph"));
                }
                let multi = scene(
                    &[bell(1000.0, true), bell(3000.0, true)],
                    &[0, 1],
                    REFERENCE_SIZE,
                );
                let (img, o) = (shot(&multi, mode), origin(&multi));
                let mark = ink_box(&img, o, (96..126, 13..29), g).expect("a mark");
                let (_, got) = fullest(&img, o, mark, g, ink_2(mode));
                assert_near(
                    got,
                    ink_2(mode),
                    2.0,
                    &format!("{mode:?} several: --c-ink-2"),
                );
            }
        }

        /// Pointed at — the fill under band 1's pop
        /// `#5B8CFF` at `--op-well-hover`; the shape menu open — engaged: the fill
        /// `--c-chip-on`, the mark, the name and the chevron each `--c-chip-on-text` at their
        /// fullest pixel (± 2); a left press held on it (the panel layer alone; main opens the
        /// menu on the release) — no tint: the well's pixels are those of the layer with the
        /// pointer away.
        #[test]
        fn shape_button_states() {
            let s = one(bell(1000.0, true));
            let o = origin(&s);
            let (lit, open) = (pointed(&s, WideWell::Shape), opened(&s, PanelButton::Shape));
            let app = s.app();
            for mode in MODES {
                let g = well(mode);
                let img = shot(&lit, mode);
                let want = over(g, POP_1, hover(mode));
                assert_near(
                    at(&img, o, (94.0, 21.0)),
                    want,
                    1.0,
                    &format!("{mode:?} lit"),
                );
                let img = shot(&open, mode);
                let on = ink(mode);
                let what = format!("{mode:?} engaged");
                assert_near(at(&img, o, (94.0, 21.0)), on, 1.0, &what);
                for (part, xs) in [("mark", 96..126), ("name", 122..198), ("chevron", 198..212)] {
                    let b = ink_box(&img, o, (xs, 13..29), on).expect("ink");
                    let (_, got) = fullest(&img, o, b, on, g);
                    assert_near(got, g, 2.0, &format!("{what} {part}"));
                }
                let held = layer_shot(app.state(), mode, centre(&s, WideWell::Shape), true);
                let away = layer_shot(app.state(), mode, Point::new(5.0, 5.0), false);
                for y in 10..32 {
                    for x in 94..215 {
                        let q = (o.x + x as f32, o.y + y as f32);
                        let what = format!("{mode:?} held ({x}, {y})");
                        assert_near(px(&held, q), px(&away, q), 0.0, &what);
                    }
                }
            }
        }

        /// Band 1, a 12 dB/oct Bell at 1 kHz, both modes —
        /// the well 223 … 302 × 9 … 32 in `--c-well` (fill (225, 21); the block's face at
        /// columns 222, 303 and rows 8, 33); its text `12 dB/oct` centred — its ink's middle
        /// within 1 of x 263 — and 1 px low: ink rows 16 … 26, 7 rows above it and 6 below; its
        /// fullest pixel `--bc-text` ± 2.
        #[test]
        fn slope_value() {
            let s = one(bell(1000.0, true));
            let o = origin(&s);
            for mode in MODES {
                let (img, g) = (shot(&s, mode), well(mode));
                let blk = face(mode, POP_1, 0.14);
                let what = format!("{mode:?}");
                assert_near(at(&img, o, (225.0, 21.0)), g, 1.0, &format!("{what} fill"));
                for p in [(223.0, 21.0), (302.0, 21.0), (263.0, 9.0), (263.0, 32.0)] {
                    assert_near(at(&img, o, p), g, 1.0, &format!("{what} well {p:?}"));
                }
                for p in [(222.0, 21.0), (303.0, 21.0), (263.0, 8.0), (263.0, 33.0)] {
                    assert_near(at(&img, o, p), blk, 1.0, &format!("{what} face {p:?}"));
                }
                let text = ink_box(&img, o, (228..298, 10..32), g).expect("the text");
                assert_eq!((text.1, text.3), (16, 26), "{what}: ink rows {text:?}");
                let mid = f64::from(text.0 + text.2 + 1) / 2.0;
                assert!(
                    (mid - 263.0).abs() <= 1.0,
                    "{what}: ink {text:?}, middle {mid}"
                );
                let (_, got) = fullest(&img, o, text, g, ink(mode));
                assert_near(got, ink(mode), 2.0, &format!("{what} --bc-text"));
            }
        }

        /// Pointed at — the fill under band 1's
        /// pop at `--op-well-hover`; the slope menu open — engaged (`--c-chip-on`, the text
        /// `--c-chip-on-text` ± 2); Even Tilt — dimmed: the fill `--c-well` at `--op-dim` 0.38
        /// over the face, the text (the slope it keeps: Even Tilt's 6 dB/oct) on ink rows 16 … 26 in
        /// `--bc-ink-dim` ± 2, and pointed at it draws the same pixels (no pointed-at look).
        #[test]
        fn slope_value_states() {
            let s = one(bell(1000.0, true));
            let o = origin(&s);
            let even = one(shape_at(Shape::FlatTilt));
            let open = opened(&s, PanelButton::Slope);
            for mode in MODES {
                let g = well(mode);
                let img = shot(&pointed(&s, WideWell::Slope), mode);
                let want = over(g, POP_1, hover(mode));
                assert_near(
                    at(&img, o, (225.0, 21.0)),
                    want,
                    1.0,
                    &format!("{mode:?} lit"),
                );
                let img = shot(&open, mode);
                let on = ink(mode);
                assert_near(
                    at(&img, o, (225.0, 21.0)),
                    on,
                    1.0,
                    &format!("{mode:?} engaged"),
                );
                let b = ink_box(&img, o, (228..298, 10..32), on).expect("ink");
                let (_, got) = fullest(&img, o, b, on, g);
                assert_near(got, g, 2.0, &format!("{mode:?} engaged text"));
                let img = shot(&even, mode);
                let dimmed = over(face(mode, POP_1, 0.14), g, 0.38);
                assert_near(
                    at(&img, o, (225.0, 21.0)),
                    dimmed,
                    1.0,
                    &format!("{mode:?} dim"),
                );
                let b = ink_box(&img, o, (228..298, 10..32), dimmed).expect("ink");
                assert_eq!((b.1, b.3), (16, 26), "{mode:?} Even Tilt: ink rows {b:?}");
                let (_, got) = fullest(&img, o, b, dimmed, ink_dim(mode));
                assert_near(got, ink_dim(mode), 2.0, &format!("{mode:?} --bc-ink-dim"));
                let lit = shot(&pointed(&even, WideWell::Slope), mode);
                for y in 9..33 {
                    for x in 223..303 {
                        let q = (o.x + x as f32, o.y + y as f32);
                        let what = format!("{mode:?} Even Tilt pointed at ({x}, {y})");
                        assert_near(px(&lit, q), px(&img, q), 0.0, &what);
                    }
                }
            }
        }

        /// Not a check: writes the c5 states for the design audit — the shape well for each of
        /// the ten shapes (the slope well at rest with them); the shape well pointed at, with
        /// its menu open and with a left press held on it (the panel layer alone); the slope
        /// well pointed at and with its menu open; Even Tilt's dimmed slope well, also pointed
        /// at; several bands; the band bypassed — each the block and 24 px round it (an open
        /// menu: 240 px above the block), both modes, to `$BAND_CONTROLS_C5_RENDERS/<mode>-<state>.png`
        /// (committed under `sauceeq-ui/scenes/panel-c5-states/`). By hand:
        /// `BAND_CONTROLS_C5_RENDERS=<dir> cargo test -p sauceeq-ui --features render -- --ignored
        /// c5_state_renders`.
        #[test]
        #[ignore = "writes the design audit's renders; run by hand"]
        fn c5_state_renders() {
            let Some(dir) = std::env::var_os("BAND_CONTROLS_C5_RENDERS") else {
                return;
            };
            let dir = std::path::PathBuf::from(dir);
            let rest = one(bell(1000.0, true));
            let mut states: Vec<(String, Scene, bool, u32)> = Shape::ALL
                .into_iter()
                .map(|sh| {
                    let name = sh.name().to_lowercase().replace(' ', "-");
                    (format!("shape-{name}"), one(shape_at(sh)), false, 24)
                })
                .collect();
            let cut = BandParams {
                freq_hz: 3000.0,
                ..BandParams::default_for(Shape::LowCut)
            };
            let multi = scene(&[bell(1000.0, true), cut], &[0, 1], REFERENCE_SIZE);
            let even = one(shape_at(Shape::FlatTilt));
            let (shape, slope) = (WideWell::Shape, WideWell::Slope);
            let more = [
                ("shape-pointed-at", pointed(&rest, shape), false, 24),
                (
                    "shape-menu-open",
                    opened(&rest, PanelButton::Shape),
                    false,
                    240,
                ),
                ("shape-press-held", rest.clone(), true, 24),
                ("slope-pointed-at", pointed(&rest, slope), false, 24),
                (
                    "slope-menu-open",
                    opened(&rest, PanelButton::Slope),
                    false,
                    240,
                ),
                ("even-tilt-dimmed", even.clone(), false, 24),
                (
                    "even-tilt-slope-pointed-at",
                    pointed(&even, slope),
                    false,
                    24,
                ),
                ("several-bands", multi, false, 24),
                ("bypassed", one(bell(1000.0, false)), false, 24),
            ];
            states.extend(more.map(|(n, s, p, m)| (n.to_owned(), s, p, m)));
            for mode in MODES {
                for (state, s, press, above) in &states {
                    let o = origin(s);
                    let img = if *press {
                        layer_shot(s.app().state(), mode, centre(s, shape), true)
                    } else {
                        shot(s, mode)
                    };
                    let side = 24;
                    let (w, h) = (441 + 2 * side, 126 + above + side);
                    let (x0, y0) = (o.x as u32 - side, o.y as u32 - above);
                    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
                    for row in y0..y0 + h {
                        let i = ((row * img.width + x0) * 4) as usize;
                        rgba.extend_from_slice(&img.rgba[i..i + (w * 4) as usize]);
                    }
                    let crop = Rendered {
                        width: w,
                        height: h,
                        rgba,
                    };
                    let png = crate::scenes::render::encode_png(&crop).expect("png");
                    let name = format!("{}-{state}.png", format!("{mode:?}").to_lowercase());
                    crate::scenes::render::write_png(&dir.join(name), &png).expect("write");
                }
            }
        }
    }
}

/// Part c6 — the value lines and the typed field (the cells'
/// value line, the band controls line; the place; revision 5's T6, A-01).
/// Expected values are the clauses' numbers and the palette colours, written out.
pub(crate) mod c6 {
    use iced::{Point, Rectangle};
    use sauceeq_dsp::band::{BandParams, Shape, Slope};

    use super::{FREQS, WINDOWS, band, eq_with};

    use crate::knob::widget::Dimmed;

    use crate::panel::{KnobId, Model, widget};
    use crate::regions::Regions;
    use crate::theme::Mode;

    /// `r` less the block origin `o`.
    pub(crate) fn local(r: Rectangle, o: Point) -> Rectangle {
        Rectangle::new(Point::new(r.x - o.x, r.y - o.y), r.size())
    }

    /// The value line, A-01: each value line's line box at block
    /// (117 | 241 | 365, 79) — the disc's origin + (57, 23) — at three windows; it shows the
    /// shown band's value, so the next model after a set shows the new value (the drawn frame
    /// during a drag:
    /// `c6_app::one_drag_step_draws_the_new_value`).
    #[test]
    fn value_lines_follow_the_value() {
        let r = &Regions::PRODUCT;
        for window in WINDOWS {
            for freq_hz in FREQS {
                let eq = eq_with(band(Shape::Bell, freq_hz));
                let model = Model::of(&eq).expect("a panel");
                let o = widget::origin(&model, window, r).expect("fits");
                for (k, x) in KnobId::ALL.into_iter().zip([117.0, 241.0, 365.0]) {
                    let line = k.value_line(o, r);
                    assert_eq!((line.x - o.x, line.y - o.y), (x, 79.0), "{k:?} {freq_hz}");
                }
                let (text, _) = widget::value_line(KnobId::Freq, &model).expect("shown");
                let want = sauceeq_dsp::units::format::format_frequency(freq_hz);
                assert_eq!(text, want, "the shown band's value");
            }
        }
        let eq = eq_with(band(Shape::Bell, 800.0));
        let model = Model::of(&eq).expect("a panel");
        let (text, _) = widget::value_line(KnobId::Freq, &model).expect("shown");
        assert_eq!(text, "800.00 Hz");
    }

    /// Revision 5's T6: the value lines' texts through
    /// the knob's formatter, letter for letter, and a Low Cut's gain line empty; the inks of
    /// `--bc-text` (`--c-ink`: dark `#F2F2F2`, light `#1D1524`) at rest, on
    /// Q at 0 / 6 dB/oct and bypassed; `--bc-ink-dim` (dark `#797979`, light `#7F768A`) on the
    /// whole dimmed Q (Brickwall, Even Tilt). The drawn frame after one drag step:
    /// `c6_app::one_drag_step_draws_the_new_value`.
    #[test]
    fn value_line_formats() {
        let text = |k: KnobId, p: BandParams| widget::value_text(k, &p);
        let base = BandParams::default_for(Shape::Bell);
        let freqs = [
            (10.0, "10.000 Hz"),
            (800.0, "800.00 Hz"),
            (1000.0, "1000.0 Hz"),
            (3000.0, "3000.0 Hz"),
            (12345.0, "12345 Hz"),
            (30000.0, "30000 Hz"),
        ];
        for (freq_hz, want) in freqs {
            assert_eq!(text(KnobId::Freq, BandParams { freq_hz, ..base }), want);
        }
        for (gain_db, want) in [(0.0, "0.00 dB"), (-4.0, "-4.00 dB"), (-0.5, "-0.50 dB")] {
            let got = text(KnobId::Gain, BandParams { gain_db, ..base });
            assert_eq!(got, want);
            assert!(gain_db == 0.0 || got.starts_with('\u{2D}'), "{got}: U+002D");
        }
        let qs = [
            (0.025, "Q: 0.025"),
            (0.707, "Q: 0.707"),
            (1.0, "Q: 1.000"),
            (2.5, "Q: 2.500"),
            (10.0, "Q: 10.000"),
            (40.0, "Q: 40.000"),
        ];
        for (q, want) in qs {
            assert_eq!(text(KnobId::Q, BandParams { q, ..base }), want);
        }
        // Empty, and the inks.
        let line = |p: BandParams, k: KnobId, mode: Mode| {
            let eq = eq_with(p);
            let m = Model::of(&eq).expect("a panel");
            crate::theme::in_mode(mode, || widget::value_line(k, &m))
                .map(|(t, c)| (t, c.into_rgba8()))
        };
        let cut = |slope: Slope| BandParams {
            slope,
            ..BandParams::default_for(Shape::LowCut)
        };
        let ink = |mode: Mode| match mode {
            Mode::Dark => [0xF2, 0xF2, 0xF2, 0xFF],
            Mode::Light => [0x1D, 0x15, 0x24, 0xFF],
        };
        let dim = |mode: Mode| match mode {
            Mode::Dark => [0x79, 0x79, 0x79, 0xFF],
            Mode::Light => [0x7F, 0x76, 0x8A, 0xFF],
        };
        for mode in [Mode::Dark, Mode::Light] {
            let what = format!("{mode:?}");
            let gainless = line(cut(Slope::DbPerOct(12.0)), KnobId::Gain, mode);
            assert_eq!(gainless, None, "{what}: a Low Cut's gain line");
            let rest = line(base, KnobId::Gain, mode).expect("shown");
            assert_eq!(rest, ("0.00 dB".to_owned(), ink(mode)), "{what} rest");
            let bypassed = BandParams {
                enabled: false,
                ..base
            };
            let got = line(bypassed, KnobId::Q, mode).expect("shown");
            assert_eq!(got.1, ink(mode), "{what} bypassed");
            let got = line(cut(Slope::DbPerOct(6.0)), KnobId::Q, mode).expect("shown");
            assert_eq!(got.1, ink(mode), "{what} Q at 6 dB/oct");
            // A brickwall cut has no Q: its Q line dimmed.
            let got = line(cut(Slope::Brickwall), KnobId::Q, mode).expect("shown");
            assert_eq!(got.1, dim(mode), "{what} Brickwall Q");
            let even = BandParams::default_for(Shape::FlatTilt);
            let got = line(even, KnobId::Q, mode).expect("shown");
            assert_eq!(got.1, dim(mode), "{what} Even Tilt Q");
        }
        assert_eq!(widget::value_ink(Dimmed::NoValue), None);
    }
}

/// Part c6 through the live widget tree: the product app on a recording backend, real mouse
/// and keyboard events, every message through `SauceApp::update`, frames from the headless
/// renderer (as `smoke_tests::Rig`, on the product). Points are found through the layout
/// (`panel::widget::origin`, `KnobId::centre_on`, `entry::rect`).
mod c6_app {
    use std::sync::Arc;
    use std::time::Instant;

    use iced::advanced::clipboard;
    use iced::advanced::renderer::{Headless, Style};
    use iced::event::Status;
    use iced::keyboard::{self, key};
    use iced::theme::Base;
    use iced::{Event, Pixels, Point, Renderer, Size, Theme, Vector, mouse, window};
    use iced_test::runtime::UserInterface;
    use iced_test::runtime::user_interface::Cache;
    use sauceeq_dsp::band::{BandId, BandParams, Shape};

    use crate::app::{Message, SauceApp};
    use crate::backend::{BandSlot, EqSnapshot, MockBackend};
    use crate::entry;
    use crate::panel::{KnobId, Model, widget};
    use crate::regions::Regions;
    use crate::theme::{self, Mode};
    use crate::widgets::entry_logic::{EntryEvent, FieldId};
    use crate::widgets::pairing::DOUBLE_CLICK_MS;

    pub(super) const WINDOW: Size = crate::scenes::REFERENCE_SIZE;

    /// The product app over `bands` in slots 1, 2, …, the first selected.
    pub(super) struct App {
        pub(super) app: SauceApp,
        pub(super) mock: MockBackend,
        renderer: Renderer,
        cache: Cache,
        cursor: mouse::Cursor,
    }

    impl App {
        pub(super) fn new(bands: &[BandParams]) -> Self {
            let mut snapshot = EqSnapshot::default();
            for (slot, &params) in snapshot.bands.iter_mut().zip(bands) {
                *slot = BandSlot {
                    used: true,
                    params,
                    solo: false,
                };
            }
            let mock = MockBackend::new(snapshot);
            let mut app = SauceApp::with_regions(Arc::new(mock.clone()), &Regions::PRODUCT);
            app.update(crate::app::Message::Resized(WINDOW));
            app.state_mut().select_only(BandId::new(0).expect("id"));
            let renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
                theme::FONT,
                Pixels(16.0),
                Some("tiny-skia"),
            ))
            .expect("headless renderer");
            Self {
                app,
                mock,
                renderer,
                cache: Cache::default(),
                cursor: mouse::Cursor::Unavailable,
            }
        }

        /// One shell iteration for `event` (the cursor following a move): its status and messages.
        pub(super) fn send(&mut self, event: Event) -> (Status, Vec<Message>) {
            if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
                self.cursor = mouse::Cursor::Available(position);
            }
            let cache = std::mem::take(&mut self.cache);
            let r = &mut self.renderer;
            let mut ui = UserInterface::build(self.app.view(), WINDOW, cache, r);
            let mut messages = Vec::new();
            let events = [event];
            let (_, status) =
                ui.update(&events, self.cursor, r, &mut clipboard::Null, &mut messages);
            self.cache = ui.into_cache();
            for m in &messages {
                self.app.update(m.clone());
            }
            (status[0], messages)
        }

        pub(super) fn move_to(&mut self, p: Point) {
            let _ = self.send(Event::Mouse(mouse::Event::CursorMoved { position: p }));
        }

        pub(super) fn left(&mut self, pressed: bool) -> (Status, Vec<Message>) {
            let b = mouse::Button::Left;
            self.send(Event::Mouse(match pressed {
                true => mouse::Event::ButtonPressed(b),
                false => mouse::Event::ButtonReleased(b),
            }))
        }

        pub(super) fn named(&mut self, k: key::Named) {
            let k = keyboard::Key::Named(k);
            let _ = self.send(Event::Keyboard(keyboard::Event::KeyPressed {
                key: k.clone(),
                modified_key: k,
                physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
                location: keyboard::Location::Standard,
                modifiers: keyboard::Modifiers::empty(),
                text: None,
                repeat: false,
            }));
        }

        /// One redraw pass whose messages go through `SauceApp::update`, as the shell takes them
        /// (the plot re-reads the pointer on a redraw after the bands change: an `Interaction`
        /// move at the pointer's place).
        #[cfg(feature = "render")]
        pub(super) fn settle(&mut self) {
            let cache = std::mem::take(&mut self.cache);
            let r = &mut self.renderer;
            let mut ui = UserInterface::build(self.app.view(), WINDOW, cache, r);
            let mut messages = Vec::new();
            let redraw = [Event::Window(
                window::Event::RedrawRequested(Instant::now()),
            )];
            let _ = ui.update(&redraw, self.cursor, r, &mut clipboard::Null, &mut messages);
            self.cache = ui.into_cache();
            for m in messages {
                self.app.update(m);
            }
        }

        /// The held modifiers become `m` (one shell iteration).
        #[cfg(feature = "render")]
        pub(super) fn modifiers(&mut self, m: keyboard::Modifiers) {
            let _ = self.send(Event::Keyboard(keyboard::Event::ModifiersChanged(m)));
        }

        /// The letter `letter` pressed with `m` held (`m` first, then the key, one shell
        /// iteration each); the modifiers stay held until [`Self::modifiers`].
        #[cfg(feature = "render")]
        pub(super) fn chord(&mut self, letter: &str, m: keyboard::Modifiers) {
            self.modifiers(m);
            let k = keyboard::Key::Character(letter.into());
            let _ = self.send(Event::Keyboard(keyboard::Event::KeyPressed {
                key: k.clone(),
                modified_key: k,
                physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
                location: keyboard::Location::Standard,
                modifiers: m,
                text: None,
                repeat: false,
            }));
        }

        pub(super) fn type_text(&mut self, text: &str) {
            for c in text.chars() {
                let c: keyboard::Key = keyboard::Key::Character(c.to_string().into());
                let text = match &c {
                    keyboard::Key::Character(s) => Some(s.clone()),
                    _ => None,
                };
                let (status, _) = self.send(Event::Keyboard(keyboard::Event::KeyPressed {
                    key: c.clone(),
                    modified_key: c,
                    physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
                    location: keyboard::Location::Standard,
                    modifiers: keyboard::Modifiers::empty(),
                    text,
                    repeat: false,
                }));
                assert_eq!(status, Status::Captured, "a key goes to the field");
            }
        }

        /// The block's top-left pixel.
        pub(super) fn origin(&self) -> Point {
            let m = Model::of(self.app.state()).expect("a panel");
            widget::origin(&m, WINDOW, &Regions::PRODUCT).expect("fits")
        }

        /// The open field's field and text.
        pub(super) fn field(&self) -> Option<(FieldId, String)> {
            let s = self.app.entry()?.session();
            Some((s.field(), s.text().to_owned()))
        }

        /// The open field's rectangle, block-local.
        pub(super) fn field_box(&self) -> iced::Rectangle {
            let open = self.app.entry().expect("open");
            let r = entry::rect(self.app.state(), open, WINDOW, &Regions::PRODUCT);
            super::c6::local(r.expect("placed"), self.origin())
        }

        /// Double-clicks knob `k`'s value text of the shown band (`entry::value_area`): its
        /// field opens on the second press and stays open after the second release.
        pub(super) fn open(&mut self, k: KnobId) {
            let area = entry::value_area(&Regions::PRODUCT, k);
            let c = k.centre_on(self.origin(), &Regions::PRODUCT) + (area.center() - Point::ORIGIN);
            self.move_to(c);
            let start = Instant::now();
            let _ = self.left(true);
            let _ = self.left(false);
            let _ = self.left(true);
            let took = start.elapsed().as_secs_f64() * 1000.0;
            assert!(took <= DOUBLE_CLICK_MS, "double-click took {took} ms");
            assert!(self.app.entry().is_some(), "open after the second press");
            let _ = self.left(false);
            assert!(self.app.entry().is_some(), "open after the second release");
        }

        /// The shell's draw in `mode`: one redraw pass, `draw`, screenshot (RGBA, 1187 × 712).
        pub(super) fn frame(&mut self, mode: Mode) -> Vec<u8> {
            self.app.set_mode(mode);
            let cache = std::mem::take(&mut self.cache);
            let r = &mut self.renderer;
            let mut ui = UserInterface::build(self.app.view(), WINDOW, cache, r);
            let mut messages = Vec::new();
            let redraw = [Event::Window(
                window::Event::RedrawRequested(Instant::now()),
            )];
            let _ = ui.update(&redraw, self.cursor, r, &mut clipboard::Null, &mut messages);
            assert!(
                messages.is_empty(),
                "a redraw publishes nothing: {messages:?}"
            );
            let theme = Theme::Dark;
            let base = theme.base();
            let style = Style {
                text_color: base.text_color,
            };
            ui.draw(r, &theme, &style, self.cursor);
            let rgba = r.screenshot(Size::new(1187, 712), 1.0, base.background_color);
            self.cache = ui.into_cache();
            rgba
        }
    }

    /// The pixel at block-local (x, y) of a frame whose block origin is `o`.
    pub(super) fn at(img: &[u8], o: Point, (x, y): (i32, i32)) -> [u8; 3] {
        let (px, py) = (o.x as i32 + x, o.y as i32 + y);
        let i = ((py * WINDOW.width as i32 + px) * 4) as usize;
        [img[i], img[i + 1], img[i + 2]]
    }

    /// Whether the block-local box `cols` × `rows` reads the same in frames `a` and `b`.
    fn same(a: &[u8], b: &[u8], o: Point, cols: (i32, i32), rows: (i32, i32)) -> bool {
        (rows.0..=rows.1).all(|y| (cols.0..=cols.1).all(|x| at(a, o, (x, y)) == at(b, o, (x, y))))
    }

    fn bell_1k() -> BandParams {
        BandParams {
            freq_hz: 1000.0,
            ..BandParams::default_for(Shape::Bell)
        }
    }

    /// The open field's layer (band controls;
    /// the typed entry's own function rows hold for the rest): an open field lies above its host's controls and takes
    /// every press on its rectangle — also where the gain knob's press disc (r 32.48 on (209, 81))
    /// reaches under the frequency field (block 112 … 179 × 75 … 95). With "500" typed, a press at
    /// three pixels of that overlap (178, 85), (179, 94), (179, 75) — each inside the field's
    /// rectangle and inside the gain disc — is captured, publishes no knob or entry message, keeps
    /// the field open with its text, commits nothing, and a drag from it moves no gain (no host
    /// call). A press just outside, (180, 85) — still in the gain disc —, is the press away:
    /// it commits "500" (500 Hz, one undo state, balanced host calls), closes the field and is
    /// swallowed (no gain drag).
    #[test]
    fn open_field_takes_its_rectangle() {
        let mut app = App::new(&[bell_1k()]);
        app.open(KnobId::Freq);
        app.type_text("500");
        assert_eq!(app.field(), Some((FieldId::Frequency, "500".into())));
        let field = app.field_box();
        assert_eq!(
            (field.x, field.y, field.width, field.height),
            (112.0, 75.0, 68.0, 21.0)
        );
        let o = app.origin();
        let gain = KnobId::Gain.centre_on(o, &Regions::PRODUCT);
        let radius = KnobId::Gain.geometry().radius;
        assert!((radius - 32.48).abs() < 1e-3, "gain press disc r {radius}");
        let in_gain = |p: Point| (p.x - gain.x).hypot(p.y - gain.y) <= radius;
        let in_field = |p: Point| {
            let (x, y) = (p.x - o.x, p.y - o.y);
            (112.0..180.0).contains(&x) && (75.0..96.0).contains(&y)
        };
        let gain_db = |app: &App| app.app.state().snapshot.bands[0].params.gain_db;
        let freq_hz = |app: &App| app.app.state().snapshot.bands[0].params.freq_hz;
        for (x, y) in [(178.5, 85.5), (179.5, 94.5), (179.5, 75.5)] {
            let p = o + Vector::new(x, y);
            assert!(
                in_field(p) && in_gain(p),
                "({x}, {y}) in the field and the gain disc"
            );
            app.move_to(p);
            let (status, messages) = app.left(true);
            assert_eq!(status, Status::Captured, "({x}, {y})");
            assert!(
                messages
                    .iter()
                    .all(|m| !matches!(m, Message::Panel { .. } | Message::Entry(_))),
                "({x}, {y}): {messages:?}"
            );
            app.move_to(p - Vector::new(0.0, 30.0));
            let _ = app.left(false);
            assert_eq!(
                app.field(),
                Some((FieldId::Frequency, "500".into())),
                "({x}, {y}) open"
            );
            assert_eq!((freq_hz(&app), gain_db(&app)), (1000.0, 0.0), "({x}, {y})");
            assert_eq!(
                app.app.state().undo.past.len(),
                0,
                "({x}, {y}) nothing commits"
            );
            assert!(app.mock.calls().is_empty(), "({x}, {y}) no host call");
        }
        let p = o + Vector::new(180.5, 85.5);
        assert!(!in_field(p) && in_gain(p), "just outside, in the gain disc");
        app.move_to(p);
        let (status, messages) = app.left(true);
        assert_eq!(status, Status::Captured);
        let away = EntryEvent::FocusLost(FieldId::Frequency, "500".into());
        assert_eq!(messages, [Message::Entry(entry::Event::Field(away))]);
        assert_eq!(app.field(), None, "closed");
        app.move_to(p - Vector::new(0.0, 30.0));
        let _ = app.left(false);
        assert_eq!((freq_hz(&app), gain_db(&app)), (500.0, 0.0));
        assert_eq!(app.app.state().undo.past.len(), 1);
        app.mock.assert_bracketed();
    }

    /// The value line "live", A-01, revision 5's T6 last line: one drag step of the
    /// frequency knob — the next frame draws the new value's text in the value line, no frame
    /// between: the line's box (block 112 … 179 × 75 … 95) in the frame during the drag differs
    /// from the frame before and equals the frame after the release at the same value, whose
    /// text is the new frequency's.
    #[test]
    fn one_drag_step_draws_the_new_value() {
        let mut app = App::new(&[bell_1k()]);
        let o0 = app.origin();
        let c = KnobId::Freq.centre_on(o0, &Regions::PRODUCT);
        app.move_to(c);
        let before = app.frame(Mode::Dark);
        let _ = app.left(true);
        app.move_to(c - Vector::new(0.0, 6.0));
        let during = app.frame(Mode::Dark);
        let o1 = app.origin();
        let hz = app.app.state().snapshot.bands[0].params.freq_hz;
        assert!(hz > 1000.0, "the step raised the frequency: {hz}");
        let m = Model::of(app.app.state()).expect("a panel");
        let (text, _) = widget::value_line(KnobId::Freq, &m).expect("shown");
        assert_eq!(text, sauceeq_dsp::units::format::format_frequency(hz));
        assert_ne!(text, "1000.0 Hz");
        let _ = app.left(false);
        let after = app.frame(Mode::Dark);
        let o2 = app.origin();
        assert_eq!(app.app.state().snapshot.bands[0].params.freq_hz, hz);
        // The line's box, each frame at its own block (the block follows the shown band).
        let line = |img: &[u8], o: Point| -> Vec<[u8; 3]> {
            (75..=95)
                .flat_map(|y| (112..=179).map(move |x| (x, y)))
                .map(|p| at(img, o, p))
                .collect()
        };
        assert_ne!(line(&before, o0), line(&during, o1), "the line changed");
        assert_eq!(line(&during, o1), line(&after, o2), "at once, whole");
    }

    /// With the frequency field open the field takes the value line's
    /// place — none of the block's face is left in the field's rectangle (block 112 … 179 ×
    /// 75 … 95), its corners the field's ground — while the label, the knob and the other knobs
    /// and their lines draw as they do once the field has closed (Escape, unchanged text: nothing
    /// applied) with the pointer in the same place (away from the block): the knob as rest. The
    /// same with a text typed into the field ("500", not applied): the knob, its label and the
    /// other knobs do not follow the typed text — they draw as the closed field's frame of the
    /// band at 1 kHz. (Escape applies a typed text, so the typed case is compared with
    /// the untyped case's closed frame.)
    #[test]
    fn typed_entry_open() {
        for mode in [Mode::Dark, Mode::Light] {
            let mut app = App::new(&[bell_1k()]);
            app.open(KnobId::Freq);
            app.move_to(Point::new(300.0, 200.0));
            let open = app.frame(mode);
            let o = app.origin();
            let face = at(&open, o, (436, 63));
            // Re-stated by the field's part c: the field is a block rounded 7 in the well,
            // so its ground is read at its four edges' middles (112 / 179, 85;
            // 145, 75 / 95), and "covered" holds for every pixel whose square lies inside the
            // rounded block (its corners show the block's face).
            let ground = theme::in_mode(mode, || theme::palette().well.into_rgba8());
            let inside = |x: i32, y: i32| {
                let (cx, cy) = ((x - 112).min(179 - x), (y - 75).min(95 - y));
                let (dx, dy) = ((7 - cx).max(0), (7 - cy).max(0));
                dx * dx + dy * dy <= 6 * 6
            };
            let covered = |img: &[u8], what: &str| {
                for edge in [(112, 85), (179, 85), (145, 75), (145, 95)] {
                    assert_eq!(at(img, o, edge), ground[..3], "{what} {edge:?}");
                }
                for y in 75..=95 {
                    for x in (112..=179).filter(|&x| inside(x, y)) {
                        assert_ne!(at(img, o, (x, y)), face, "{what} ({x}, {y}) covered");
                    }
                }
            };
            covered(&open, &format!("{mode:?}"));
            app.named(key::Named::Escape);
            assert_eq!(app.field(), None, "{mode:?} closed");
            assert_eq!(
                app.app.state().undo.past.len(),
                0,
                "{mode:?} nothing applied"
            );
            let closed = app.frame(mode);
            let inked = (79..=91).any(|y| (117..=178).any(|x| at(&closed, o, (x, y)) != face));
            assert!(inked, "{mode:?}: the line is drawn once the field closes");
            let parts = [
                ((55, 111), (40, 125), "the frequency knob"),
                ((112, 179), (55, 74), "the label"),
                ((180, 440), (40, 125), "the other knobs"),
            ];
            for (cols, rows, what) in parts {
                assert!(same(&open, &closed, o, cols, rows), "{mode:?} {what}");
            }
            // The text typed.
            let mut typed = App::new(&[bell_1k()]);
            typed.open(KnobId::Freq);
            typed.type_text("500");
            assert_eq!(typed.field(), Some((FieldId::Frequency, "500".into())));
            typed.move_to(Point::new(300.0, 200.0));
            let open = typed.frame(mode);
            assert_eq!(typed.origin(), o);
            assert_eq!(typed.app.state().snapshot.bands[0].params.freq_hz, 1000.0);
            assert_eq!(typed.app.state().undo.past.len(), 0, "{mode:?} typed");
            covered(&open, &format!("{mode:?} typed"));
            // Re-stated by the field's part c: the caret is drawn in the field's rectangle, so column
            // 180 (iced's caret, one right of the field's 68 px before part c) is the closed
            // frame's on every row — the carve-out for rows 79 … 91 is gone.
            let typed_parts = [
                ((55, 111), (40, 125), "the frequency knob"),
                ((112, 179), (55, 74), "the label"),
                ((180, 440), (40, 125), "the other knobs"),
            ];
            for (cols, rows, what) in typed_parts {
                assert!(
                    same(&open, &closed, o, cols, rows),
                    "{mode:?} typed: {what}"
                );
            }
        }
    }
}

/// The drawn value lines on renders of the product.
#[cfg(feature = "render")]
mod c6_drawn {
    use iced::Point;
    use sauceeq_dsp::band::{BandParams, Shape, Slope};

    use super::drawn::{assert_near, bell, origin, px, scene, shot};
    use crate::bar::draw::advance;
    use crate::panel::KnobId;
    use crate::regions::Regions;
    use crate::scenes::REFERENCE_SIZE;
    use crate::scenes::render::Rendered;
    use crate::theme::{FONT_VALUE, Mode};

    type Rgb = [f64; 3];

    /// `--c-ink` and `--bc-ink-dim`: dark `#F2F2F2`, `#797979`; light `#1D1524`,
    /// `#7F768A`.
    fn ink(mode: Mode) -> Rgb {
        match mode {
            Mode::Dark => [242.0; 3],
            Mode::Light => [29.0, 21.0, 36.0],
        }
    }
    fn dim(mode: Mode) -> Rgb {
        match mode {
            Mode::Dark => [121.0; 3],
            Mode::Light => [127.0, 118.0, 138.0],
        }
    }

    /// The line `text` in `want` with its line box's top-left at `line` in `img` over the face
    /// `g`: every pixel of the field's box (the line's x − 5 … + 62, y − 4 … + 16)
    /// between the face and `want` (± 1.5 a channel), the fullest 0.9 of the way or more inside
    /// the text's columns; the face (± 1) right of the text to the field's edge and on the rows
    /// just outside the field. `want` `None`: the whole box is the face (an empty line).
    fn line(img: &Rendered, line: Point, text: &str, want: Option<Rgb>, g: Rgb, what: &str) {
        let (lx, ly) = (line.x as i32, line.y as i32);
        let w = advance(text, FONT_VALUE, 12.5);
        let x1 = (line.x + w).ceil() as i32 + 1;
        let mut most: f64 = 0.0;
        for y in ly - 4..=ly + 16 {
            for x in lx - 5..=lx + 62 {
                let got = px(img, (x as f32, y as f32));
                let Some(ink) = want.filter(|_| (lx - 1..=x1).contains(&x)) else {
                    assert_near(got, g, 1.0, &format!("{what} face ({x}, {y})"));
                    continue;
                };
                let main = (0..3)
                    .max_by(|&a, &b| (ink[a] - g[a]).abs().total_cmp(&(ink[b] - g[b]).abs()))
                    .expect("a channel");
                for i in 0..3 {
                    let (d, reach) = (got[i] - g[i], ink[i] - g[i]);
                    let beyond = d * reach.signum() - reach.abs();
                    assert!(beyond <= 1.5, "{what} ({x}, {y}): {got:?}");
                }
                most = most.max((got[main] - g[main]) / (ink[main] - g[main]));
            }
        }
        if want.is_some() {
            assert!(most >= 0.9, "{what}: fullest {most:.2}");
        }
        // The row under the field's (the row above is the label's: `Q`'s tail reaches it).
        for y in [ly + 17] {
            for x in lx - 5..=lx + 62 {
                let got = px(img, (x as f32, y as f32));
                assert_near(
                    got,
                    g,
                    1.0,
                    &format!("{what} off the field's rows ({x}, {y})"),
                );
            }
        }
    }

    /// The value lines (A-01, the value format (a) – (c)), both modes, the band
    /// selected alone, its line boxes at block (117 | 241 | 365, 79): a 1 kHz Bell's
    /// `1000.0 Hz` / `0.00 dB` / `Q: 1.000` and an 800 Hz −4 dB Q 2.5 Bell's `800.00 Hz` /
    /// `-4.00 dB` / `Q: 2.500` in `--c-ink`, the ink inside the field's box; the bypassed Bell's
    /// in `--c-ink`; a 12 dB/oct Low Cut's gain line empty; a 6 dB/oct Low Cut's Q line in
    /// `--c-ink`; Brickwall's and Even Tilt's Q lines in `--bc-ink-dim`.
    #[test]
    fn band_controls_value_line() {
        let r = &Regions::PRODUCT;
        let w035 = BandParams {
            freq_hz: 800.0,
            gain_db: -4.0,
            q: 2.5,
            ..bell(800.0, true)
        };
        let cut = |slope: Slope| BandParams {
            freq_hz: 1000.0,
            slope,
            ..BandParams::default_for(Shape::LowCut)
        };
        let even = BandParams {
            freq_hz: 1000.0,
            ..BandParams::default_for(Shape::FlatTilt)
        };
        type Lines = [(KnobId, &'static str, bool); 3];
        let cases: [(&str, BandParams, Lines); 5] = [
            (
                "1 kHz Bell",
                bell(1000.0, true),
                [
                    (KnobId::Freq, "1000.0 Hz", false),
                    (KnobId::Gain, "0.00 dB", false),
                    (KnobId::Q, "Q: 1.000", false),
                ],
            ),
            (
                "800 Hz Bell",
                w035,
                [
                    (KnobId::Freq, "800.00 Hz", false),
                    (KnobId::Gain, "-4.00 dB", false),
                    (KnobId::Q, "Q: 2.500", false),
                ],
            ),
            (
                "bypassed Bell",
                bell(1000.0, false),
                [
                    (KnobId::Freq, "1000.0 Hz", false),
                    (KnobId::Gain, "0.00 dB", false),
                    (KnobId::Q, "Q: 1.000", false),
                ],
            ),
            (
                "6 dB/oct Low Cut",
                cut(Slope::DbPerOct(6.0)),
                [
                    (KnobId::Freq, "1000.0 Hz", false),
                    (KnobId::Gain, "", false),
                    (KnobId::Q, "Q: 0.707", false),
                ],
            ),
            (
                "Brickwall Low Cut",
                cut(Slope::Brickwall),
                [
                    (KnobId::Freq, "1000.0 Hz", false),
                    (KnobId::Gain, "", false),
                    (KnobId::Q, "Q: 0.707", true),
                ],
            ),
        ];
        for mode in [Mode::Dark, Mode::Light] {
            for (what, params, lines) in cases {
                let s = scene(&[params], &[0], REFERENCE_SIZE);
                let (img, o) = (shot(&s, mode), origin(&s));
                let g = px(&img, (o.x + 436.0, o.y + 63.0));
                for (k, text, dimmed) in lines {
                    let at = k.value_line(o, r);
                    let colour = match (text.is_empty(), dimmed) {
                        (true, _) => None,
                        (false, true) => Some(dim(mode)),
                        (false, false) => Some(ink(mode)),
                    };
                    line(&img, at, text, colour, g, &format!("{mode:?} {what} {k:?}"));
                }
            }
            let s = scene(&[even], &[0], REFERENCE_SIZE);
            let (img, o) = (shot(&s, mode), origin(&s));
            let g = px(&img, (o.x + 436.0, o.y + 63.0));
            let at = KnobId::Q.value_line(o, r);
            let q = super::widget::value_text(KnobId::Q, &even);
            line(
                &img,
                at,
                &q,
                Some(dim(mode)),
                g,
                &format!("{mode:?} Even Tilt Q"),
            );
        }
    }

    /// Not a check: writes the c6 states for the design audit — the value lines at rest, with
    /// the values, during a drag of the frequency knob, a gainless Low Cut, Q at 6 dB/oct,
    /// Brickwall's and Even Tilt's dimmed Q, the band bypassed; each field open (frequency, gain,
    /// Q on a Bell; the slope on a Low Cut, reached by Tab) — each the block and 24 px round it,
    /// both modes, to `$BAND_CONTROLS_C6_RENDERS/<mode>-<state>.png` (committed under
    /// `sauceeq-ui/scenes/panel-c6-states/`). By hand: `BAND_CONTROLS_C6_RENDERS=<dir> cargo test -p
    /// sauceeq-ui --features render -- --ignored c6_state_renders`.
    #[test]
    #[ignore = "writes the design audit's renders; run by hand"]
    fn c6_state_renders() {
        use iced::Vector;
        use iced::keyboard::key;

        use super::c6_app::{App, WINDOW};

        let Some(dir) = std::env::var_os("BAND_CONTROLS_C6_RENDERS") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let write = |mode: Mode, state: &str, rgba: &[u8], o: Point| {
            let side = 24;
            let (w, h) = (441 + 2 * side, 126 + 2 * side);
            let (x0, y0) = (o.x as u32 - side, o.y as u32 - side);
            let width = WINDOW.width as u32;
            let mut crop = Vec::with_capacity((w * h * 4) as usize);
            for row in y0..y0 + h {
                let i = ((row * width + x0) * 4) as usize;
                crop.extend_from_slice(&rgba[i..i + (w * 4) as usize]);
            }
            let img = Rendered {
                width: w,
                height: h,
                rgba: crop,
            };
            let png = crate::scenes::render::encode_png(&img).expect("png");
            let name = format!("{}-{state}.png", format!("{mode:?}").to_lowercase());
            crate::scenes::render::write_png(&dir.join(name), &png).expect("write");
        };
        let cut = |slope: Slope| BandParams {
            freq_hz: 1000.0,
            slope,
            ..BandParams::default_for(Shape::LowCut)
        };
        let scenes = [
            ("rest", bell(1000.0, true)),
            (
                "w035-values",
                BandParams {
                    gain_db: -4.0,
                    q: 2.5,
                    ..bell(800.0, true)
                },
            ),
            ("gainless-low-cut", cut(Slope::DbPerOct(12.0))),
            ("q-at-6-db-oct", cut(Slope::DbPerOct(6.0))),
            ("brickwall-dimmed-q", cut(Slope::Brickwall)),
            (
                "even-tilt-dimmed-q",
                BandParams {
                    freq_hz: 1000.0,
                    ..BandParams::default_for(Shape::FlatTilt)
                },
            ),
            ("bypassed", bell(1000.0, false)),
        ];
        for mode in [Mode::Dark, Mode::Light] {
            for (state, params) in scenes {
                let s = scene(&[params], &[0], REFERENCE_SIZE);
                write(mode, state, &shot(&s, mode).rgba, origin(&s));
            }
            let mut app = App::new(&[bell(1000.0, true)]);
            let c = KnobId::Freq.centre_on(app.origin(), &Regions::PRODUCT);
            app.move_to(c);
            let _ = app.left(true);
            app.move_to(c - Vector::new(0.0, 12.0));
            let o = app.origin();
            write(mode, "frequency-drag", &app.frame(mode), o);
            for k in KnobId::ALL {
                let mut app = App::new(&[bell(1000.0, true)]);
                app.open(k);
                app.move_to(Point::new(300.0, 200.0));
                let o = app.origin();
                let name = format!("{}-field-open", format!("{k:?}").to_lowercase());
                write(mode, &name, &app.frame(mode), o);
            }
            let mut app = App::new(&[cut(Slope::DbPerOct(12.0))]);
            app.open(KnobId::Freq);
            app.named(key::Named::Tab);
            app.named(key::Named::Tab);
            app.move_to(Point::new(300.0, 200.0));
            let o = app.origin();
            write(mode, "slope-field-open", &app.frame(mode), o);
        }
    }
}

/// The block appears and goes as one layer at the fade value the build gives at once,
/// the same block at the three window sizes, no
/// solo control in it, and every contrast pair it draws on its own ground, computed
/// from the palette (revision 5 §2 T2, the contrast tables B and C, sheet 4c "Numbers").
#[cfg(feature = "render")]
mod c7 {
    use iced::advanced::clipboard;
    use iced::advanced::renderer::{Headless, Style};
    use iced::keyboard::Modifiers;
    use iced::{Color, Event, Pixels, Point, Renderer, Size, Theme, mouse};
    use iced_test::runtime::UserInterface;
    use iced_test::runtime::user_interface::Cache;
    use sauceeq_dsp::band::{BandId, BandParams};

    use super::c6_app::{self, App};
    use super::drawn::{BARE, assert_near, bell, origin, px, scene, shot};
    use crate::app::Message;
    use crate::chrome::constants::{BLOCK_RADIUS, BLOCK_SIZE};
    use crate::knob::widget::{Dimmed, label_colour};
    use crate::model::EqState;
    use crate::panel::constants as k;
    use crate::panel::widget::{self, Tint, WellState, well_look};
    use crate::panel::{Model, Panel, PanelButton};
    use crate::regions::Regions;
    use crate::scenes::render::Rendered;
    use crate::scenes::{REFERENCE_SIZE, SMALLEST_SIZE};
    use crate::theme::{self, Mode, Palette};

    const MODES: [Mode; 2] = [Mode::Dark, Mode::Light];
    const LARGE: Size = Size::new(1899.0, 1139.0);

    /// The block's pixels, block-local, without the four corner squares the r 18 outline cuts
    /// (where what lies under the block shows).
    fn block_pixels() -> impl Iterator<Item = (u32, u32)> {
        let (w, h, r) = (
            BLOCK_SIZE.0 as u32,
            BLOCK_SIZE.1 as u32,
            BLOCK_RADIUS as u32,
        );
        (0..h)
            .flat_map(move |y| (0..w).map(move |x| (x, y)))
            .filter(move |&(x, y)| {
                let edge = |v: u32, n: u32| v < r || v >= n - r;
                !(edge(x, w) && edge(y, h))
            })
    }

    /// Whether the block at `o` reads the same in the RGBA frames `a` and `b` (each `w` wide).
    fn block_same(a: &[u8], b: &[u8], w: u32, o: Point) -> Option<(u32, u32)> {
        block_pixels().find(|&(x, y)| {
            let i = (((o.y as u32 + y) * w + o.x as u32 + x) * 4) as usize;
            a[i..i + 3] != b[i..i + 3]
        })
    }

    /// The panel layer alone over `eq` on the product at 1187 × 712, drawn at `fade` (`None`: no
    /// model), the pointer outside the window: its RGBA.
    fn layer(eq: &EqState, fade: Option<f32>, mode: Mode) -> Vec<u8> {
        panel_shot(mode, || {
            let model = fade.and(Model::of(eq));
            Panel::new(model, &Regions::PRODUCT).faded(fade.unwrap_or(1.0))
        })
    }

    /// The panel layer `build` makes (in `mode`'s palette) alone on the product at 1187 × 712,
    /// the pointer outside the window: its RGBA.
    fn panel_shot(mode: Mode, build: impl FnOnce() -> Panel) -> Vec<u8> {
        theme::load_fonts();
        theme::in_mode(mode, || {
            let mut renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
                theme::FONT,
                Pixels(16.0),
                Some("tiny-skia"),
            ))
            .expect("headless renderer");
            let panel = build();
            let mut ui =
                UserInterface::build(panel, REFERENCE_SIZE, Cache::default(), &mut renderer);
            let style = Style {
                text_color: Color::WHITE,
            };
            ui.draw(
                &mut renderer,
                &Theme::Dark,
                &style,
                mouse::Cursor::Unavailable,
            );
            renderer.screenshot(Size::new(1187, 712), 1.0, Color::BLACK)
        })
    }

    /// The panel layer's form (one layer, at once; the selection rows for the parity
    /// auditor — no hold or fade of ours): (a) the panel layer is one layer at its fade value: at
    /// 0 not one pixel of it is drawn — block, labels, wells, number block, value lines and the
    /// three knobs alike (the frame equals the layer with no band) — and at 1 it is the build's
    /// layer (equal to the default, unfaded panel); (b) through the app, the fade value is 1 in
    /// the update that selects a band; after the deselecting click it holds (1 in the click's
    /// update and at 514 ms after its first frame), is 0.5 at 615 ms and 0 at 715 ms
    /// (`panel::fade`) — then its rectangle reads as the app with nothing selected — and the block
    /// comes back whole on the next selecting click (its rectangle equal to the first frame's); (c) a
    /// new shown band (the next step) is drawn at once: the frame after the click shows the same
    /// block as an app that had band 2 shown from the start, the pointer at the same place.
    #[test]
    fn appearing_and_going() {
        let mut eq = EqState::default();
        eq.snapshot.bands[0].used = true;
        eq.snapshot.bands[0].params = bell(1000.0, true);
        eq.select_only(BandId::new(0).expect("id"));
        let o = Point::new(444.0, 555.0);
        for mode in MODES {
            let none = layer(&eq, None, mode);
            let gone = layer(&eq, Some(0.0), mode);
            let full = layer(&eq, Some(1.0), mode);
            assert_eq!(
                gone, none,
                "{mode:?}: at fade 0 no pixel of the layer is drawn"
            );
            assert_ne!(full, none, "{mode:?}: at fade 1 the block is drawn");
            assert!(block_same(&full, &none, 1187, o).is_some());
        }
        // (b) through the app.
        let away = Point::new(300.0, 150.0);
        let mut app = App::new(&[bell(1000.0, true)]);
        assert_eq!(app.app.panel_fade(), 1.0, "a band selected: shown");
        let o = app.origin();
        let m0 = Model::of(app.app.state()).expect("a panel");
        let layout =
            crate::graph::layout::Layout::new(c6_app::WINDOW, &Regions::PRODUCT, m0.range, m0.view);
        app.move_to(away);
        let shown = app.frame(Mode::Dark);
        let _ = app.left(true);
        let _ = app.left(false);
        assert!(app.app.state().selection.is_empty(), "the click deselected");
        assert_eq!(app.app.panel_fade(), 1.0, "held in the update of the click");
        let t0 = std::time::Instant::now();
        for (ms, want) in [(0, 1.0), (514, 1.0), (615, 0.5), (715, 0.0)] {
            let now = t0 + std::time::Duration::from_millis(ms);
            app.app.update(crate::app::Message::Tick(now));
            let k = app.app.panel_fade();
            assert!((k - want).abs() < 1e-4, "{ms} ms: fade {k} want {want}");
        }
        let gone = app.frame(Mode::Dark);
        let mut empty = App::new(&[bell(1000.0, true)]);
        empty.app.state_mut().clear_selection();
        assert_eq!(empty.app.panel_fade(), 0.0);
        empty.move_to(away);
        let nothing = empty.frame(Mode::Dark);
        let w = c6_app::WINDOW.width as u32;
        assert_eq!(
            block_same(&gone, &nothing, w, o),
            None,
            "nothing of the block stays"
        );
        assert!(Model::of(app.app.state()).is_none());
        let node = crate::graph::draw::nodes::centre(&bell(1000.0, true), &layout);
        app.move_to(node);
        let _ = app.left(true);
        let _ = app.left(false);
        assert_eq!(app.app.panel_fade(), 1.0, "back in the update of the click");
        assert_eq!(app.origin(), o);
        let back = app.frame(Mode::Dark);
        assert_eq!(
            block_same(&back, &shown, w, o),
            None,
            "the whole block at once"
        );
        // (c) a new shown band at once.
        let two = [bell(1000.0, true), bell(3000.0, true)];
        let mut app = App::new(&two);
        let cell = |o: Point| {
            let cells = Regions::PRODUCT.panel_cells;
            let (_, next) = cells
                .iter()
                .find(|(b, _)| *b == PanelButton::Next)
                .expect("cell");
            next.rect(o.x, o.y).center()
        };
        let at = cell(app.origin());
        app.move_to(at);
        let _ = app.left(true);
        let _ = app.left(false);
        let shown_band = Model::of(app.app.state()).expect("a panel").band;
        assert_eq!(shown_band.index(), 1, "the step showed band 2");
        let mut fresh = App::new(&two);
        fresh
            .app
            .state_mut()
            .select_only(BandId::new(1).expect("id"));
        assert_eq!(fresh.origin(), app.origin());
        fresh.move_to(at);
        for mode in MODES {
            let (a, b) = (app.frame(mode), fresh.frame(mode));
            let o = app.origin();
            assert_eq!(
                block_same(&a, &b, w, o),
                None,
                "{mode:?}: the new content at once"
            );
        }
    }

    /// The form (c7 "the forms at t 0, 0.5, 1"; the selection rows for
    /// the parity auditor) at its two ends: t 0 (a fade-in's start, a fade-out's end) — the
    /// layer at fade 0 draws not one pixel, the frame equals the layer with no band; t 1 (a
    /// fade-in's end, a fade-out's start) — the layer at fade 1 is the whole block, equal pixel
    /// for pixel to the panel drawn without a fade value. For one band, a bypassed band and two
    /// bands selected, in both modes. The form between (t 0.5: the one layer at opacity 0.5)
    /// is not tested: it needs a group-opacity primitive iced 0.14 lacks, and stays the panel's
    /// fade task with the times (the build draws any value above 0 as 1).
    #[test]
    fn the_forms_at_t_0_and_t_1() {
        let bypassed = BandParams {
            enabled: false,
            ..bell(1000.0, true)
        };
        let cases: [(&str, Vec<BandParams>, usize); 3] = [
            ("one band", vec![bell(1000.0, true)], 1),
            ("a bypassed band", vec![bypassed], 1),
            ("two bands", vec![bell(1000.0, true), bell(3000.0, true)], 2),
        ];
        for (what, bands, selected) in cases {
            let mut eq = EqState::default();
            for (i, &params) in bands.iter().enumerate() {
                eq.snapshot.bands[i].used = true;
                eq.snapshot.bands[i].params = params;
            }
            eq.select_only(BandId::new(0).expect("id"));
            for i in 1..selected {
                eq.toggle_select(BandId::new(i as u8).expect("id"));
            }
            assert_eq!(eq.selection.len(), selected, "{what}");
            for mode in MODES {
                let none = layer(&eq, None, mode);
                let t0 = layer(&eq, Some(0.0), mode);
                let t1 = layer(&eq, Some(1.0), mode);
                let unfaded = panel_shot(mode, || Panel::new(Model::of(&eq), &Regions::PRODUCT));
                assert_ne!(unfaded, none, "{what} {mode:?}: the block is drawn");
                assert!(
                    t0 == none,
                    "{what} {mode:?}: t 0, not one pixel of the layer"
                );
                assert!(t1 == unfaded, "{what} {mode:?}: t 1, the whole block");
            }
        }
    }

    /// At once (c7 "at once"; the undo rows for the parity auditor) in
    /// c7's style, through the app: B1 (1 kHz Bell) selected, a creating double-click on the
    /// plot makes B2, selected. (a) Undo of the creation (Ctrl+Z) re-selects B1 and shows B1's
    /// block at once: the fade value is 1 in the update of the Undo and the block's rectangle
    /// reads as an app that had B1 alone, selected, from the start, the pointer at the same
    /// place. (b) Redo of the creation (Ctrl+Shift+Z) brings B2 back selected and shows its
    /// block whole in the update of the Redo: fade 1, the rectangle as an app with B1 and B2 and
    /// B2 selected from the start. (c) From no block — Undo again, then a deselecting click on
    /// the plot (fade 0 once its hold and fade out ran, nothing of the block in the rectangle, as an app with nothing
    /// selected) — the Redo shows B2's block whole in the update of the Redo. (An Undo of a
    /// creation with nothing selected before it still selects the band left, so "no
    /// block" is reached by the click.) Frames are taken after one redraw pass whose messages
    /// the app takes, as the shell does ([`App::settle`]).
    #[test]
    fn the_block_after_undo_and_redo() {
        let ctrl = Modifiers::CTRL;
        let w = c6_app::WINDOW.width as u32;
        let plot = Point::new(300.0, 150.0);
        // A double-click at `plot`: the band it created (the only new used slot).
        let create = |app: &mut App| -> usize {
            let before = app.app.state().used_bands();
            app.move_to(plot);
            for pressed in [true, false, true, false] {
                let _ = app.left(pressed);
            }
            let after = app.app.state().used_bands();
            assert_eq!(after.len(), before.len() + 1, "one band created");
            let new = after.iter().find(|b| !before.contains(b)).expect("new");
            assert_eq!(
                app.app.state().selection.bands(),
                [*new],
                "created, selected"
            );
            new.index()
        };
        // A fresh app over `bands`, `shown` selected (none: nothing), the pointer at `plot`.
        let fresh = |bands: &[BandParams], shown: Option<usize>| {
            let mut app = App::new(bands);
            match shown {
                Some(i) => app
                    .app
                    .state_mut()
                    .select_only(BandId::new(i as u8).expect("id")),
                None => app.app.state_mut().clear_selection(),
            }
            app.move_to(plot);
            app.settle();
            app
        };
        let b1 = bell(1000.0, true);
        let mut app = App::new(&[b1]);
        let new = create(&mut app);
        let b2 = app.app.state().snapshot.bands[new].params;
        assert_eq!(new, 1, "B2");
        // (a) Undo.
        app.chord("z", ctrl);
        assert!(!app.app.state().snapshot.bands[new].used, "Undo removed B2");
        let shown = Model::of(app.app.state()).expect("a panel").band;
        assert_eq!(shown.index(), 0, "B1 re-selected");
        assert_eq!(app.app.panel_fade(), 1.0, "shown in the update of the Undo");
        app.modifiers(Modifiers::empty());
        app.settle();
        let mut only_b1 = fresh(&[b1], Some(0));
        assert_eq!(only_b1.origin(), app.origin());
        for mode in MODES {
            let (a, b) = (app.frame(mode), only_b1.frame(mode));
            let o = app.origin();
            assert_eq!(
                block_same(&a, &b, w, o),
                None,
                "{mode:?}: B1's block at once"
            );
        }
        // (b) Redo.
        app.chord("z", ctrl | Modifiers::SHIFT);
        let shown = Model::of(app.app.state()).expect("a panel").band;
        assert_eq!(shown.index(), new, "B2 back, shown");
        assert_eq!(app.app.state().selection.len(), 1, "B2 alone selected");
        assert_eq!(app.app.panel_fade(), 1.0, "shown in the update of the Redo");
        app.modifiers(Modifiers::empty());
        app.settle();
        let mut both = fresh(&[b1, b2], Some(new));
        assert_eq!(both.origin(), app.origin());
        for mode in MODES {
            let (a, b) = (app.frame(mode), both.frame(mode));
            let o = app.origin();
            assert_eq!(
                block_same(&a, &b, w, o),
                None,
                "{mode:?}: B2's whole block at once"
            );
        }
        // (c) From no block: Undo again (B1 shown), a click on the plot deselects (no undo
        // state, the Redo stays), then the Redo.
        let o = app.origin();
        app.chord("z", ctrl);
        app.modifiers(Modifiers::empty());
        app.move_to(plot);
        let _ = app.left(true);
        let _ = app.left(false);
        assert!(app.app.state().selection.is_empty(), "the click deselected");
        assert_eq!(app.app.panel_fade(), 1.0, "held in the update of the click");
        super::run_out_block(&mut app.app);
        assert_eq!(
            app.app.panel_fade(),
            0.0,
            "no block once held and faded out"
        );
        app.settle();
        let mut nothing = fresh(&[b1], None);
        let (gone, empty) = (app.frame(Mode::Dark), nothing.frame(Mode::Dark));
        assert_eq!(
            block_same(&gone, &empty, w, o),
            None,
            "nothing of the block"
        );
        app.chord("z", ctrl | Modifiers::SHIFT);
        let shown = Model::of(app.app.state()).expect("a panel").band;
        assert_eq!(shown.index(), new, "B2 back, shown");
        assert_eq!(app.app.panel_fade(), 1.0, "whole in the update of the Redo");
        app.modifiers(Modifiers::empty());
        app.settle();
        assert_eq!(app.origin(), both.origin());
        for mode in MODES {
            let (a, b) = (app.frame(mode), both.frame(mode));
            assert_eq!(
                block_same(&a, &b, w, app.origin()),
                None,
                "{mode:?}: from no block, B2's whole block at once"
            );
        }
    }

    /// No stretch (the panel rows for the
    /// parity auditor): nothing in the block stretches. A Bell at 1 kHz selected alone at
    /// 920 × 384, 1187 × 712 and 1899 × 1139: the block's top row is H − 157 — **227 at
    /// 920 × 384, so the block lies on rows 227 … 352 (y 227 … 353)** — 555 and 982; its 441 ×
    /// 126 pixels (less the four r 18 corner squares, where what lies under it shows) read the
    /// same at the three sizes, block-relative, in both modes — but for at most 4 anti-aliased
    /// pixels within ± 16 levels, each inside ⏻'s glyph box (block 65 … 80 × 13 … 28; measured:
    /// 1 – 2 pixels of ⏻'s arc at block (80, 19), (80, 21), 10 levels — the rasteriser's
    /// flattening of the same arc at another absolute position; a stretched part would differ in
    /// hundreds); the rows just above and below it are not its edge.
    #[test]
    fn band_controls_sizes() {
        let tops = [
            (SMALLEST_SIZE, 227.0),
            (REFERENCE_SIZE, 555.0),
            (LARGE, 982.0),
        ];
        for mode in MODES {
            let mut first: Option<(Rendered, Point)> = None;
            for (size, top) in tops {
                let s = scene(&[bell(1000.0, true)], &[0], size);
                let (img, o) = (shot(&s, mode), origin(&s));
                assert_eq!(o.y, top, "{mode:?} {size:?}: top row H − 157");
                assert_eq!(o.y + BLOCK_SIZE.1, size.height - 31.0, "bottom edge H − 31");
                let mid = o.x + 220.0;
                let edge = px(&img, (mid, o.y));
                for y in [o.y - 1.0, o.y + BLOCK_SIZE.1] {
                    assert_ne!(
                        px(&img, (mid, y)),
                        edge,
                        "{mode:?} {size:?}: row {y} off it"
                    );
                }
                match &first {
                    None => first = Some((img, o)),
                    Some((a, ao)) => {
                        let mut diffs = Vec::new();
                        for (x, y) in block_pixels() {
                            let (x, y) = (x as f32, y as f32);
                            let p = px(a, (ao.x + x, ao.y + y));
                            let q = px(&img, (o.x + x, o.y + y));
                            if p != q {
                                diffs.push((x, y, p, q));
                            }
                        }
                        let what = format!("{mode:?} {size:?}: {diffs:?}");
                        assert!(diffs.len() <= 4, "{what}");
                        for &(x, y, p, q) in &diffs {
                            assert!((0..3).all(|k| (p[k] - q[k]).abs() <= 16.0), "{what}");
                            // ⏻'s glyph box: the 16 px box centred in the bypass well at
                            // block (60, 8), 26 × 26: columns 65 … 80, rows
                            // 13 … 28.
                            let in_glyph = (65.0..=80.0).contains(&x) && (13.0..=28.0).contains(&y);
                            assert!(in_glyph, "{what}: ({x}, {y}) outside ⏻'s glyph box");
                        }
                    }
                }
            }
        }
    }

    /// The block has no solo control.
    /// The product's cells are the eight of the cell table — none a solo — and through the panel
    /// layer's press path a click (press and release) at every third pixel centre of the block
    /// (1 kHz Bell, 1187 × 712) publishes only the panel's own messages (a knob's, a button's
    /// click or press or cancel), never one that reaches solo (the hover box's `SoloPress`, the
    /// only way to solo a band).
    #[test]
    fn band_controls_no_solo() {
        let cells: Vec<PanelButton> = Regions::PRODUCT.panel_cells.iter().map(|c| c.0).collect();
        let want = [
            PanelButton::Bypass,
            PanelButton::Shape,
            PanelButton::Slope,
            PanelButton::ProportionalQ,
            PanelButton::Dynamic,
            PanelButton::Previous,
            PanelButton::Next,
            PanelButton::Delete,
        ];
        assert_eq!(cells, want, "the eight cells");
        let mut eq = EqState::default();
        eq.snapshot.bands[0].used = true;
        eq.snapshot.bands[0].params = bell(1000.0, true);
        eq.select_only(BandId::new(0).expect("id"));
        let m = Model::of(&eq).expect("a panel");
        let o = widget::origin(&m, REFERENCE_SIZE, &Regions::PRODUCT).expect("fits");
        let mut renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
            theme::FONT,
            Pixels(16.0),
            Some("tiny-skia"),
        ))
        .expect("headless renderer");
        let mut cache = Cache::default();
        let (mut clicks, mut panel_messages) = (0, 0);
        for y in (0..BLOCK_SIZE.1 as u32).step_by(3) {
            for x in (0..BLOCK_SIZE.0 as u32).step_by(3) {
                let p = Point::new(o.x + x as f32 + 0.5, o.y + y as f32 + 0.5);
                let view = crate::panel::view(&eq, &Regions::PRODUCT, None);
                let mut ui = UserInterface::build(view, REFERENCE_SIZE, cache, &mut renderer);
                let cursor = mouse::Cursor::Available(p);
                let left = mouse::Button::Left;
                let events = [
                    Event::Mouse(mouse::Event::CursorMoved { position: p }),
                    Event::Mouse(mouse::Event::ButtonPressed(left)),
                    Event::Mouse(mouse::Event::ButtonReleased(left)),
                ];
                let mut messages: Vec<Message> = Vec::new();
                let r = &mut renderer;
                let _ = ui.update(&events, cursor, r, &mut clipboard::Null, &mut messages);
                cache = ui.into_cache();
                clicks += 1;
                for m in &messages {
                    let panel = matches!(
                        m,
                        Message::Panel { .. }
                            | Message::PanelButton { .. }
                            | Message::PanelPress { .. }
                            | Message::PanelCancel { .. }
                    );
                    assert!(panel, "block ({x}, {y}): {m:?}");
                    panel_messages += 1;
                }
            }
        }
        assert_eq!(clicks, 147 * 42);
        assert!(panel_messages > 0, "the clicks reached the panel");
    }

    type Rgb = [f64; 3];

    /// An sRGB colour in 8-bit levels, unrounded.
    fn rgb(c: Color) -> Rgb {
        [c.r, c.g, c.b].map(|v| f64::from(v) * 255.0)
    }

    /// `c` at its own α × `a` over the opaque `g`: α · c + (1 − α) · g a channel (DS-2's rule,
    /// alphas first, no rounding).
    fn over(c: Color, a: f64, g: Rgb) -> Rgb {
        let (a, c) = (a * f64::from(c.a), rgb(c));
        [0, 1, 2].map(|k| a * c[k] + (1.0 - a) * g[k])
    }

    /// WCAG 2 contrast of two opaque colours (sRGB linearised, L = 0.2126 R + 0.7152 G +
    /// 0.0722 B).
    fn cr(a: Rgb, b: Rgb) -> f64 {
        let lum = |c: Rgb| {
            let lin = |v: f64| {
                let v = v / 255.0;
                if v <= 0.040_45 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
        };
        let (la, lb) = (lum(a), lum(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    /// The block's grounds and inks for hue `n` (0 … 7 bands 1 … 8, 8 several bands) in one
    /// mode, each from the colour role the part draws with as the build's palette holds it, every
    /// ground composited by DS-2's rule (sheet 4c `gen.py`'s `grounds`).
    struct Block {
        plot: Rgb,
        edge: Rgb,
        panel: Rgb,
        panel_b: Rgb,
        idb: Rgb,
        step: Rgb,
        step_hv: Rgb,
        step_pr: Rgb,
        well: Rgb,
        hv: Rgb,
        pr: Rgb,
        on: Rgb,
        on_b: Rgb,
        on_hv: Rgb,
        dwell: Rgb,
        dwell_b: Rgb,
        don: Rgb,
        disc: Rgb,
        disc_hv: Rgb,
        id_text: Rgb,
        id_glyph: Rgb,
        glyph: Rgb,
        glyph_on: Rgb,
        mark: Rgb,
        text: Rgb,
        on_text: Rgb,
        ink_dim: Rgb,
        dim_on_text: Rgb,
        label: Rgb,
        value: Rgb,
        arc: Rgb,
        track: Rgb,
        head: Rgb,
    }

    fn block(mode: Mode, n: usize) -> Block {
        theme::in_mode(mode, || {
            let p: &Palette = theme::palette();
            let multi = n == 8;
            let accent = p.panel_accent((!multi).then(|| p.band_colour(n)));
            let pop = if multi {
                p.band_multi_pop
            } else {
                p.band_pop(n)
            };
            let d = f64::from(theme::DIM);
            let tone = |a: f64| over(pop, a, rgb(p.panel_bg));
            let (panel, panel_b) = (
                tone(f64::from(p.panel_tint)),
                tone(f64::from(p.panel_tint) * d),
            );
            let look = |engaged, dimmed, tint, rest| {
                well_look(
                    WellState {
                        engaged,
                        dimmed,
                        tint,
                    },
                    rest,
                    pop,
                )
            };
            let laid = |l: widget::WellLook, g: Rgb| {
                let f = over(l.fill, 1.0, g);
                l.tint.map_or(f, |t| over(t, 1.0, f))
            };
            let rest = look(false, false, None, p.ink_2);
            let engaged = look(true, false, None, p.ink_2);
            let dimmed = look(false, true, None, p.ink);
            let dimmed_on = look(true, true, None, p.ink);
            let nb = p.number_block(accent, pop);
            let idb = over(nb.ground, 1.0, panel);
            let step = over(nb.step, 1.0, idb);
            let disc = over(p.knob_body_top, 1.0, panel);
            Block {
                plot: rgb(p.display_bg_mid),
                edge: rgb(p.menu_border),
                panel,
                panel_b,
                idb,
                step,
                step_hv: over(pop, f64::from(p.well_hover), step),
                step_pr: over(pop, f64::from(p.well_press), step),
                well: laid(rest, panel),
                hv: laid(look(false, false, Some(Tint::Pointed), p.ink_2), panel),
                pr: laid(look(false, false, Some(Tint::Pressed), p.ink_2), panel),
                on: laid(engaged, panel),
                on_b: laid(engaged, panel_b),
                on_hv: laid(look(true, false, Some(Tint::Pointed), p.ink_2), panel),
                dwell: laid(dimmed, panel),
                dwell_b: laid(dimmed, panel_b),
                don: laid(dimmed_on, panel),
                disc,
                disc_hv: over(p.pop_of(accent), f64::from(p.well_hover), disc),
                id_text: rgb(nb.text),
                id_glyph: rgb(nb.glyph),
                glyph: rgb(rest.glyph),
                glyph_on: rgb(look(false, false, None, p.ink).glyph),
                mark: rgb(look(false, false, None, accent).glyph),
                text: rgb(look(false, false, None, p.ink).glyph),
                on_text: rgb(engaged.glyph),
                ink_dim: rgb(dimmed.glyph),
                dim_on_text: rgb(dimmed_on.glyph),
                label: rgb(label_colour(Dimmed::No, false)),
                value: rgb(widget::value_ink(Dimmed::No).expect("a value line")),
                arc: rgb(accent),
                track: rgb(p.knob_track),
                head: rgb(p.ink),
            }
        })
    }

    /// The pair `key` on `b` as its table defines it: sheet 4c `gen.py`'s `pair_fns` (keys as
    /// there) and the contrast tables B and C (the column names below).
    fn pair(key: &str, b: &Block) -> f64 {
        let worst = |inks: &[Rgb], g: Rgb| inks.iter().map(|&i| cr(i, g)).fold(f64::MAX, f64::min);
        match key {
            "e_plot" => cr(b.edge, b.plot),
            "e_block" => cr(b.edge, b.panel).min(cr(b.edge, b.panel_b)),
            "sep" | "panel_plot" => cr(b.panel, b.plot),
            "sep_b" => cr(b.panel_b, b.plot),
            "well" => cr(b.well, b.panel),
            "num" | "mmark" | "number" => cr(b.id_text, b.idb),
            "idb" => cr(b.idb, b.panel),
            "step" => cr(b.id_glyph, b.step),
            "step_hv" => cr(b.id_glyph, b.step_hv),
            "step_pr" => cr(b.id_glyph, b.step_pr),
            "glyph" => cr(b.glyph, b.well),
            "mark" => cr(b.mark, b.well),
            "text" => cr(b.text, b.well),
            "link" => cr(b.glyph_on, b.well),
            "hv_glyph" => worst(&[b.glyph, b.mark, b.glyph_on], b.hv),
            "hv_text" | "text_hv" => cr(b.text, b.hv),
            "pr_glyph" => worst(&[b.glyph, b.glyph_on], b.pr),
            "on_text" => cr(b.on_text, b.on),
            "on_block" => cr(b.on, b.panel),
            "on_block_b" => cr(b.on_b, b.panel_b),
            "on_hv" => cr(b.on_text, b.on_hv),
            "dim_text" | "dim_link" => cr(b.ink_dim, b.dwell),
            "dim_link_b" => cr(b.ink_dim, b.dwell_b),
            "dim_on" => cr(b.dim_on_text, b.don),
            "dim_well" => cr(b.dwell, b.panel),
            "hv_step" => cr(b.hv, b.well),
            // Table B: "values / panel, well" — the value lines on the block, the slope value
            // and shape name in a well; "knob value mark / disc, track"; "knob head / what it
            // sits on" (the disc); "glyphs, shape mark / well".
            "values" => cr(b.value, b.panel).min(cr(b.text, b.well)),
            "labels" => cr(b.label, b.panel),
            "arc" => worst(&[b.disc, b.track], b.arc),
            "head" => cr(b.head, b.disc),
            "glyphs" => worst(&[b.glyph, b.mark], b.well),
            // Table C: the glyph columns are the worse of the glyph in `--c-ink-2` and the mark
            // in the line tone.
            "glyph_hv" => worst(&[b.glyph, b.mark], b.hv),
            "arc_hv" => cr(b.arc, b.disc_hv),
            "text_pr" => cr(b.text, b.pr),
            "glyph_pr" => worst(&[b.glyph, b.mark], b.pr),
            _ => panic!("no pair {key}"),
        }
    }

    /// Sheet 4c "Numbers", per hue (`<!-- gen:hues -->`, design `3c0d51a2`): the 22 columns
    /// whose ground the block draws itself (left out: `e_eot`, `e_bound`, `sep_f`, `sep_fill2`,
    /// `sep_b_fill` — plot fills, the spectrum fill, stacked fills; r5 Known r5-6), light
    /// then dark, bands 1 … 8 and several bands (NaN: no cell). **Light band 8's `num`, `mark`
    /// and `hv_glyph` are §2's values, not the sheet's stale 5.11, 5.11, 4.74** (generated with
    /// the withdrawn line `#4E7A00`; §2 rev 3b `#4C7800`; r5 B2 / Known r5-5).
    #[allow(clippy::approx_constant)] // 3.14 is a contrast ratio of the sheet, not π.
    const PER_HUE: [(&str, [f64; 9], [f64; 9]); 22] = [
        (
            "e_block",
            [1.45, 1.45, 1.45, 1.45, 1.45, 1.45, 1.45, 1.45, 1.45],
            [1.42, 1.36, 1.33, 1.40, 1.24, 1.30, 1.43, 1.23, 1.50],
        ),
        (
            "sep",
            [1.38, 1.38, 1.38, 1.38, 1.38, 1.38, 1.38, 1.38, 1.38],
            [1.30, 1.35, 1.39, 1.31, 1.49, 1.41, 1.29, 1.50, 1.23],
        ),
        (
            "sep_b",
            [1.38, 1.38, 1.38, 1.38, 1.38, 1.38, 1.38, 1.38, 1.38],
            [1.15, 1.16, 1.17, 1.15, 1.20, 1.18, 1.14, 1.20, 1.13],
        ),
        (
            "well",
            [1.38, 1.38, 1.38, 1.38, 1.38, 1.38, 1.38, 1.38, 1.38],
            [1.30, 1.35, 1.39, 1.31, 1.49, 1.41, 1.29, 1.50, 1.23],
        ),
        (
            "num",
            [5.82, 5.23, 5.41, 5.92, 5.43, 5.43, 5.59, 5.26, f64::NAN],
            [6.22, 8.39, 9.95, 6.72, 13.63, 11.03, 6.53, 14.33, f64::NAN],
        ),
        (
            "idb",
            [1.38, 1.38, 1.38, 1.38, 1.38, 1.38, 1.38, 1.38, 1.38],
            [4.80, 6.22, 7.18, 5.12, 9.17, 7.81, 5.08, 9.55, 3.10],
        ),
        (
            "step",
            [6.21, 6.21, 6.21, 6.21, 6.21, 6.21, 6.21, 6.21, 6.21],
            [4.66, 6.14, 7.20, 5.00, 9.70, 7.92, 4.85, 10.17, 3.00],
        ),
        (
            "step_hv",
            [5.06, 5.28, 5.42, 5.13, 5.86, 5.53, 4.96, 5.91, 5.70],
            [4.92, 6.51, 7.65, 5.29, 10.35, 8.43, 5.12, 10.86, 3.14],
        ),
        (
            "step_pr",
            [4.24, 4.62, 4.87, 4.35, 5.61, 5.06, 4.13, 5.71, 5.30],
            [5.13, 6.81, 8.01, 5.52, 10.87, 8.84, 5.35, 11.41, 3.24],
        ),
        (
            "mark",
            [5.82, 5.23, 5.41, 5.92, 5.43, 5.43, 5.59, 5.26, 7.15],
            [6.22, 8.39, 9.95, 6.72, 13.63, 11.03, 6.53, 14.33, 9.18],
        ),
        (
            "hv_glyph",
            [4.64, 4.34, 4.61, 4.78, 4.99, 4.71, 4.38, 4.87, 6.39],
            [5.00, 6.40, 6.76, 5.32, 6.21, 6.61, 5.27, 6.14, 7.89],
        ),
        (
            "hv_text",
            [
                14.13, 14.72, 15.09, 14.32, 16.27, 15.38, 13.88, 16.41, 15.84,
            ],
            [
                14.12, 13.41, 12.95, 13.92, 11.90, 12.65, 14.19, 11.75, 15.12,
            ],
        ),
        (
            "pr_glyph",
            [4.68, 5.08, 5.35, 4.80, 6.13, 5.54, 4.55, 6.23, 5.80],
            [5.70, 5.08, 4.72, 5.53, 4.01, 4.50, 5.70, 3.91, 6.66],
        ),
        (
            "on_block",
            [
                12.84, 12.84, 12.84, 12.84, 12.84, 12.84, 12.84, 12.84, 12.84,
            ],
            [
                13.56, 13.02, 12.68, 13.40, 11.83, 12.45, 13.67, 11.72, 14.33,
            ],
        ),
        (
            "on_block_b",
            [
                12.84, 12.84, 12.84, 12.84, 12.84, 12.84, 12.84, 12.84, 12.84,
            ],
            [
                15.34, 15.16, 15.05, 15.28, 14.71, 14.96, 15.41, 14.67, 15.60,
            ],
        ),
        (
            "on_hv",
            [
                12.81, 11.90, 11.53, 12.47, 10.17, 11.11, 12.83, 10.07, 10.71,
            ],
            [
                14.83, 15.34, 15.67, 14.99, 16.70, 15.91, 14.60, 16.82, 14.09,
            ],
        ),
        (
            "dim_text",
            [3.55, 3.55, 3.55, 3.55, 3.55, 3.55, 3.55, 3.55, 3.55],
            [3.93, 3.86, 3.80, 3.91, 3.67, 3.77, 3.96, 3.65, 4.05],
        ),
        (
            "dim_link",
            [3.55, 3.55, 3.55, 3.55, 3.55, 3.55, 3.55, 3.55, 3.55],
            [3.93, 3.86, 3.80, 3.91, 3.67, 3.77, 3.96, 3.65, 4.05],
        ),
        (
            "dim_link_b",
            [3.55, 3.55, 3.55, 3.55, 3.55, 3.55, 3.55, 3.55, 3.55],
            [4.19, 4.17, 4.15, 4.18, 4.10, 4.14, 4.20, 4.10, 4.23],
        ),
        (
            "dim_on",
            [3.15, 3.15, 3.15, 3.15, 3.15, 3.15, 3.15, 3.15, 3.15],
            [4.16, 4.27, 4.33, 4.20, 4.55, 4.38, 4.11, 4.57, 4.01],
        ),
        (
            "dim_well",
            [1.14, 1.14, 1.14, 1.14, 1.14, 1.14, 1.14, 1.14, 1.14],
            [1.13, 1.15, 1.17, 1.13, 1.20, 1.18, 1.13, 1.21, 1.10],
        ),
        (
            "hv_step",
            [1.25, 1.20, 1.17, 1.24, 1.09, 1.15, 1.28, 1.08, 1.12],
            [1.25, 1.31, 1.36, 1.26, 1.48, 1.39, 1.24, 1.50, 1.16],
        ),
    ];

    /// A summary cell of sheet 4c: one figure (lowest and highest within 0.005), or lowest …
    /// highest with the hue of the lowest (0 … 7 bands 1 … 8, 8 several bands).
    #[derive(Clone, Copy)]
    enum Fig {
        One(f64),
        R(f64, f64, usize),
    }
    use Fig::{One, R};

    /// Sheet 4c's summary rows (`<!-- gen:summary -->`) in scope — 28 of 38 (the ten left out
    /// lie over plot fills, the spectrum fill or stacked fills) — with their floors, light then
    /// dark. **Light "band number / number block" and "shape mark / well" are §2's: 5.23 …
    /// (band 2), not the sheet's 5.11 (band 8)** (the sheet l. 360, 367; r5 B2).
    #[allow(clippy::approx_constant)] // 3.14 is a contrast ratio of the sheet, not π.
    const SUMMARY: [(&str, Option<f64>, Fig, Fig); 28] = [
        ("e_plot", Some(1.2), One(2.01), One(1.84)),
        ("e_block", None, One(1.45), R(1.23, 1.50, 7)),
        ("sep", None, One(1.38), R(1.23, 1.50, 8)),
        ("sep_b", None, One(1.38), R(1.13, 1.20, 8)),
        ("well", None, One(1.38), R(1.23, 1.50, 8)),
        ("num", Some(4.5), R(5.23, 5.92, 1), R(6.22, 14.33, 0)),
        ("mmark", Some(3.0), One(7.15), One(3.80)),
        ("idb", None, One(1.38), R(3.10, 9.55, 8)),
        ("step", Some(3.0), One(6.21), R(3.00, 10.17, 8)),
        ("step_hv", Some(3.0), R(4.96, 5.91, 6), R(3.14, 10.86, 8)),
        ("step_pr", Some(3.0), R(4.13, 5.71, 6), R(3.24, 11.41, 8)),
        ("glyph", Some(3.0), One(7.15), One(9.18)),
        ("mark", Some(3.0), R(5.23, 7.15, 1), R(6.22, 14.33, 0)),
        ("text", Some(4.5), One(17.72), One(17.58)),
        ("link", Some(3.0), One(17.72), One(17.58)),
        ("hv_glyph", Some(3.0), R(4.34, 6.39, 1), R(5.00, 7.89, 0)),
        ("hv_text", Some(4.5), R(13.88, 16.41, 6), R(11.75, 15.12, 7)),
        ("pr_glyph", Some(3.0), R(4.55, 6.23, 6), R(3.91, 6.66, 7)),
        ("on_text", Some(4.5), One(17.72), One(17.58)),
        ("on_block", Some(3.0), One(12.84), R(11.72, 14.33, 7)),
        ("on_block_b", Some(3.0), One(12.84), R(14.67, 15.60, 7)),
        ("on_hv", Some(3.0), R(10.07, 12.83, 7), R(14.09, 16.82, 8)),
        ("dim_text", Some(3.0), One(3.55), R(3.65, 4.05, 7)),
        ("dim_link", Some(3.0), One(3.55), R(3.65, 4.05, 7)),
        ("dim_link_b", Some(3.0), One(3.55), R(4.10, 4.23, 7)),
        ("dim_on", Some(3.0), One(3.15), R(4.01, 4.57, 8)),
        ("dim_well", None, One(1.14), R(1.10, 1.21, 8)),
        ("hv_step", None, R(1.08, 1.28, 7), R(1.16, 1.50, 8)),
    ];

    /// Contrast table B (the band controls' columns; the value box's four are the box's) and
    /// table C (the band's states on the block; the dot, curve, solo and selection columns are
    /// d1's and other sheets'), light then dark, bands 1 … 8, one decimal.
    const TABLES_B_C: [(&str, [f64; 8], [f64; 8]); 14] = [
        (
            "values",
            [12.8, 12.8, 12.8, 12.8, 12.8, 12.8, 12.8, 12.8],
            [13.6, 13.0, 12.7, 13.4, 11.8, 12.5, 13.7, 11.7],
        ),
        (
            "labels",
            [5.2, 5.2, 5.2, 5.2, 5.2, 5.2, 5.2, 5.2],
            [7.1, 6.8, 6.6, 7.0, 6.2, 6.5, 7.1, 6.1],
        ),
        (
            "number",
            [5.8, 5.2, 5.4, 5.9, 5.4, 5.4, 5.6, 5.3],
            [6.2, 8.4, 10.0, 6.7, 13.6, 11.0, 6.5, 14.3],
        ),
        (
            "arc",
            [4.4, 4.0, 4.1, 4.5, 4.1, 4.1, 4.2, 4.0],
            [4.7, 6.4, 7.6, 5.1, 10.3, 8.4, 5.0, 10.9],
        ),
        (
            "head",
            [17.7, 17.7, 17.7, 17.7, 17.7, 17.7, 17.7, 17.7],
            [17.6, 17.6, 17.6, 17.6, 17.6, 17.6, 17.6, 17.6],
        ),
        (
            "glyphs",
            [5.8, 5.2, 5.4, 5.9, 5.4, 5.4, 5.6, 5.3],
            [6.2, 8.4, 9.2, 6.7, 9.2, 9.2, 6.5, 9.2],
        ),
        (
            "panel_plot",
            [1.4, 1.4, 1.4, 1.4, 1.4, 1.4, 1.4, 1.4],
            [1.3, 1.4, 1.4, 1.3, 1.5, 1.4, 1.3, 1.5],
        ),
        (
            "text_hv",
            [14.1, 14.7, 15.1, 14.3, 16.3, 15.4, 13.9, 16.4],
            [14.1, 13.4, 13.0, 13.9, 11.9, 12.7, 14.2, 11.8],
        ),
        (
            "glyph_hv",
            [4.6, 4.3, 4.6, 4.8, 5.0, 4.7, 4.4, 4.9],
            [5.0, 6.4, 6.8, 5.3, 6.2, 6.6, 5.3, 6.1],
        ),
        (
            "arc_hv",
            [4.6, 4.3, 4.6, 4.8, 5.0, 4.7, 4.4, 4.9],
            [5.0, 6.4, 7.3, 5.3, 9.2, 7.9, 5.3, 9.6],
        ),
        (
            "text_pr",
            [11.6, 12.6, 13.3, 11.9, 15.2, 13.7, 11.3, 15.5],
            [10.9, 9.7, 9.0, 10.6, 7.7, 8.6, 10.9, 7.5],
        ),
        (
            "glyph_pr",
            [3.8, 3.7, 4.0, 4.0, 4.7, 4.2, 3.6, 4.6],
            [3.9, 4.6, 4.7, 4.1, 4.0, 4.5, 4.1, 3.9],
        ),
        (
            "on_text",
            [17.7, 17.7, 17.7, 17.7, 17.7, 17.7, 17.7, 17.7],
            [17.6, 17.6, 17.6, 17.6, 17.6, 17.6, 17.6, 17.6],
        ),
        (
            "on_block",
            [12.8, 12.8, 12.8, 12.8, 12.8, 12.8, 12.8, 12.8],
            [13.6, 13.0, 12.7, 13.4, 11.8, 12.5, 13.7, 11.7],
        ),
    ];

    /// The hues a summary row covers: the band number bands only, the several-bands mark the
    /// several-bands accent only, every other pair all nine.
    fn hues_of(key: &str) -> Vec<usize> {
        match key {
            "num" => (0..8).collect(),
            "mmark" => vec![8],
            _ => (0..9).collect(),
        }
    }

    /// Revision 5 §2 **T2** (c7; the contrast tables B and C, sheet 4c "Numbers"): every pair
    /// the block draws on its own ground, dark and light, bands 1 … 8 and several bands, computed
    /// from the palette's values unrounded (each colour role the part draws with — `well_look`,
    /// `Palette::number_block`, the knob's and the labels' and value lines' inks — every ground
    /// composited by DS-2's rule; never from a sampled pixel): (a) sheet 4c's 22 per-hue columns
    /// (394 cells) equal to ± 0.005; (b) its 28 summary rows: lowest, highest (± 0.005) and the
    /// hue of the lowest, each ≥ its floor; (c) "Lowest per mode" for text and for marks and text
    /// in a dimmed state — light text 5.23 (band 2, §2's, not the sheet's 5.11 band 8), light
    /// dimmed 3.15 (Proportional Q on and dimmed), dark text 6.22 (band 1), dark dimmed 3.00
    /// (the several-bands step chevron, 3.0039 on its composite); (d) tables B and C's 14
    /// columns (224 cells) to ± 0.05; (e) the render matches the composites to ± 1 level a
    /// channel: in every hue and mode the face at the bare point, a rest well (delete), the
    /// number block and a step; with the shown band bypassed the dimmed face and the engaged ⏻.
    #[test]
    fn band_controls_pairs() {
        let tol = |t: f64| t + 1e-9;
        let blocks: Vec<[Block; 9]> = MODES
            .iter()
            .map(|&m| std::array::from_fn(|n| block(m, n)))
            .collect();
        let (dark, light) = (&blocks[0], &blocks[1]);
        // (a) per hue.
        let mut cells = 0;
        for (key, l, d) in PER_HUE {
            for (mode, b, want) in [("light", light, l), ("dark", dark, d)] {
                for (n, w) in want.into_iter().enumerate().filter(|(_, w)| !w.is_nan()) {
                    let got = pair(key, &b[n]);
                    assert!(
                        (got - w).abs() <= tol(0.005),
                        "{mode} {key} hue {n}: {got}, sheet {w}"
                    );
                    cells += 1;
                }
            }
        }
        assert_eq!(cells, 394);
        // (b) the summary rows.
        let row = |key: &str, b: &[Block; 9]| -> (f64, f64, usize) {
            let vals: Vec<(usize, f64)> = hues_of(key)
                .into_iter()
                .map(|n| (n, pair(key, &b[n])))
                .collect();
            let lo = vals
                .iter()
                .copied()
                .fold((9, f64::MAX), |a, v| if v.1 < a.1 { v } else { a });
            let hi = vals.iter().map(|v| v.1).fold(f64::MIN, f64::max);
            (lo.1, hi, lo.0)
        };
        for (key, floor, l, d) in SUMMARY {
            for (mode, b, fig) in [("light", light, l), ("dark", dark, d)] {
                let (lo, hi, at) = row(key, b);
                let what = format!("{mode} {key}: {lo} … {hi} (hue {at})");
                match fig {
                    One(v) => {
                        assert!(hi - lo < 0.005, "{what}: one figure");
                        assert!((lo - v).abs() <= tol(0.005), "{what}, sheet {v}");
                    }
                    R(l0, h0, n0) => {
                        assert!((lo - l0).abs() <= tol(0.005), "{what}, sheet {l0}");
                        assert!((hi - h0).abs() <= tol(0.005), "{what}, sheet … {h0}");
                        assert_eq!(at, n0, "{what}: where lowest");
                    }
                }
                if let Some(f) = floor {
                    assert!(lo >= f, "{what}: under its floor {f}");
                }
            }
        }
        // (c) lowest per mode, text (floor 4.5) and marks and text dimmed (floor 3).
        let lowest = |b: &[Block; 9], floor: f64| {
            SUMMARY
                .iter()
                .filter(|r| r.1 == Some(floor))
                .map(|r| (row(r.0, b), r.0))
                .fold(
                    ((f64::MAX, 0.0, 9), ""),
                    |a, v| if v.0.0 < a.0.0 { v } else { a },
                )
        };
        for (b, floor, want, key, hue) in [
            (light, 4.5, 5.23, "num", 1),
            (light, 3.0, 3.15, "dim_on", 0),
            (dark, 4.5, 6.22, "num", 0),
            (dark, 3.0, 3.00, "step", 8),
        ] {
            let ((lo, _, at), k) = lowest(b, floor);
            let what = format!("floor {floor}: {k} {lo} (hue {at})");
            assert!(
                (lo - want).abs() <= tol(0.005) && k == key && at == hue,
                "{what}"
            );
        }
        let chevron = pair("step", &dark[8]);
        assert!(
            (chevron - 3.0039).abs() < 5e-5,
            "the several-bands step chevron {chevron}"
        );
        // (d) tables B and C.
        for (key, l, d) in TABLES_B_C {
            for (mode, b, want) in [("light", light, l), ("dark", dark, d)] {
                for (n, w) in want.into_iter().enumerate() {
                    let got = pair(key, &b[n]);
                    assert!(
                        (got - w).abs() <= tol(0.05),
                        "{mode} {key} band {}: {got}, table {w}",
                        n + 1
                    );
                }
            }
        }
        // (e) the render against the composites.
        let well = (k::WELL_DELETE.0 + 2.0, k::WELL_DELETE.1 + 13.0);
        let bypass = (k::WELL_BYPASS.0 + 2.0, k::WELL_BYPASS.1 + 12.0);
        let [tx, ty, ..] = k::NUMBER_BLOCK;
        let tile = (tx + 2.0, ty + 62.0);
        let step = (tx + k::STEP_X + 1.0, ty + k::STEP_Y + 10.0);
        let freqs = |count: usize| {
            (0..count)
                .map(|i| 100.0 * 2f64.powi(i as i32))
                .collect::<Vec<_>>()
        };
        for (mi, &mode) in MODES.iter().enumerate() {
            for n in 0..9 {
                let b = &blocks[mi][n];
                let enabled: Vec<BandParams> = freqs(n.max(1) + 1)
                    .into_iter()
                    .map(|f| bell(f, true))
                    .collect();
                let selected: Vec<u8> = if n == 8 { vec![0, 1] } else { vec![n as u8] };
                let s = scene(&enabled, &selected, REFERENCE_SIZE);
                let (img, o) = (shot(&s, mode), origin(&s));
                let at = |(x, y): (f32, f32)| px(&img, (o.x + x, o.y + y));
                let what = |part: &str| format!("{mode:?} hue {n} {part}");
                assert_near(at(BARE[0]), b.panel, 1.0, &what("face"));
                assert_near(at(well), b.well, 1.0, &what("rest well"));
                assert_near(at(tile), b.idb, 1.0, &what("number block"));
                assert_near(at(step), b.step, 1.0, &what("step"));
                if n < 8 {
                    let mut bypassed = enabled.clone();
                    bypassed[n].enabled = false;
                    let s = scene(&bypassed, &selected, REFERENCE_SIZE);
                    let (img, o) = (shot(&s, mode), origin(&s));
                    let at = |(x, y): (f32, f32)| px(&img, (o.x + x, o.y + y));
                    assert_near(at(BARE[0]), b.panel_b, 1.0, &what("bypassed face"));
                    assert_near(
                        at(bypass),
                        b.on_b,
                        1.0,
                        &what("engaged ⏻ on the bypassed block"),
                    );
                }
            }
        }
    }

    /// Not a check: writes the c7 states for the design audit, both modes, to
    /// `$BAND_CONTROLS_C7_RENDERS/<mode>-<state>.png` (committed under
    /// `sauceeq-ui/scenes/panel-c7-states/`): one band (1 kHz) selected, the whole window at
    /// 920 × 384, 1187 × 712 and 1899 × 1139; and through the app at 1187 × 712, the
    /// block and 24 px round it — nothing selected (`appear-before`), the frame after the click
    /// on the dot (`appear-after`), the frame after the deselecting click (`go-after`), and with
    /// two bands the frame after the next step (`step-after`, the content at once). By
    /// hand: `BAND_CONTROLS_C7_RENDERS=<dir> cargo test -p sauceeq-ui --features render --
    /// --ignored c7_state_renders`.
    #[test]
    #[ignore = "writes the design audit's renders; run by hand"]
    fn c7_state_renders() {
        let Some(dir) = std::env::var_os("BAND_CONTROLS_C7_RENDERS") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let write = |mode: Mode, state: &str, img: &Rendered| {
            let png = crate::scenes::render::encode_png(img).expect("png");
            let name = format!("{}-{state}.png", format!("{mode:?}").to_lowercase());
            crate::scenes::render::write_png(&dir.join(name), &png).expect("write");
        };
        let crop = |rgba: &[u8], o: Point| {
            let side = 24;
            let (w, h) = (441 + 2 * side, 126 + 2 * side);
            let (x0, y0) = (o.x as u32 - side, o.y as u32 - side);
            let width = c6_app::WINDOW.width as u32;
            let mut out = Vec::with_capacity((w * h * 4) as usize);
            for row in y0..y0 + h {
                let i = ((row * width + x0) * 4) as usize;
                out.extend_from_slice(&rgba[i..i + (w * 4) as usize]);
            }
            Rendered {
                width: w,
                height: h,
                rgba: out,
            }
        };
        for mode in MODES {
            for size in [SMALLEST_SIZE, REFERENCE_SIZE, LARGE] {
                let s = scene(&[bell(1000.0, true)], &[0], size);
                let state = format!("{}x{}", size.width, size.height);
                write(mode, &state, &shot(&s, mode));
            }
            let mut app = App::new(&[bell(1000.0, true)]);
            let o = app.origin();
            let m = Model::of(app.app.state()).expect("a panel");
            let layout = crate::graph::layout::Layout::new(
                c6_app::WINDOW,
                &Regions::PRODUCT,
                m.range,
                m.view,
            );
            let node = crate::graph::draw::nodes::centre(&bell(1000.0, true), &layout);
            app.app.state_mut().clear_selection();
            app.move_to(Point::new(300.0, 150.0));
            write(mode, "appear-before", &crop(&app.frame(mode), o));
            app.move_to(node);
            let _ = app.left(true);
            let _ = app.left(false);
            write(mode, "appear-after", &crop(&app.frame(mode), o));
            app.move_to(Point::new(300.0, 150.0));
            let _ = app.left(true);
            let _ = app.left(false);
            write(mode, "go-after", &crop(&app.frame(mode), o));
            let mut app = App::new(&[bell(1000.0, true), bell(3000.0, true)]);
            let (_, next) = Regions::PRODUCT
                .panel_cells
                .iter()
                .find(|(b, _)| *b == PanelButton::Next)
                .expect("cell");
            app.move_to(next.rect(app.origin().x, app.origin().y).center());
            let _ = app.left(true);
            let _ = app.left(false);
            let o = app.origin();
            write(mode, "step-after", &crop(&app.frame(mode), o));
        }
    }
}

/// The band controls' hold and fades through the product app (`panel::fade`): what a leaving
/// block takes (nothing: drawn only) and what an arriving one takes (everything: live).
mod c8 {
    use std::time::{Duration, Instant};

    use iced::Point;
    use sauceeq_dsp::band::BandParams;

    use super::c6_app::App;
    use crate::app::Message;
    use crate::graph::interaction::InputEvent;
    use crate::panel::KnobId;
    use crate::regions::Regions;

    fn bell(hz: f64) -> BandParams {
        BandParams {
            freq_hz: hz,
            ..BandParams::default_for(sauceeq_dsp::band::Shape::Bell)
        }
    }

    /// A message the band controls publish (a knob, a cell, a well).
    fn from_the_block(m: &Message) -> bool {
        matches!(
            m,
            Message::Panel { .. }
                | Message::PanelButton { .. }
                | Message::PanelPress { .. }
                | Message::PanelWell { .. }
                | Message::PanelSlopeWheel { .. }
        )
    }

    fn presses_the_display(m: &Message) -> bool {
        matches!(
            m,
            Message::Interaction {
                event: InputEvent::Press { .. },
                ..
            }
        )
    }

    /// Frames at `t0` and `t0` + `ms`.
    fn frames(app: &mut App, ms: u64) {
        let t0 = Instant::now();
        for now in [t0, t0 + Duration::from_millis(ms)] {
            app.app.update(Message::Tick(now));
        }
    }

    /// A 40 px drag up from `from`: every message its events published.
    fn drag_up(app: &mut App, from: Point) -> Vec<Message> {
        app.move_to(from);
        let (_, mut seen) = app.left(true);
        let to = Point::new(from.x, from.y - 40.0);
        let (_, m) = app.send(iced::Event::Mouse(iced::mouse::Event::CursorMoved {
            position: to,
        }));
        seen.extend(m);
        let (_, m) = app.left(false);
        seen.extend(m);
        seen
    }

    /// During the hold (300 ms after the deselecting click's first frame, the block drawn full)
    /// the block takes nothing: a 40 px drag up from its FREQ knob's centre reaches the display —
    /// its press is the display's, no message comes from the block, band 1's frequency stays
    /// 1 kHz; a click there then does what the display does with nothing selected and no block
    /// (a fresh app with nothing selected given the same click ends with the same bands).
    #[test]
    fn a_press_on_the_held_block_reaches_the_display() {
        let mut app = App::new(&[bell(1000.0)]);
        let o = app.origin();
        let knob = KnobId::Freq.centre_on(o, &Regions::PRODUCT);
        app.move_to(Point::new(300.0, 150.0));
        let _ = app.left(true);
        let _ = app.left(false);
        assert!(app.app.state().selection.is_empty(), "the click deselected");
        frames(&mut app, 300);
        assert_eq!(app.app.panel_fade(), 1.0, "300 ms: held, full");
        let seen = drag_up(&mut app, knob);
        assert!(
            seen.iter().any(presses_the_display),
            "the press reaches the display"
        );
        assert!(
            !seen.iter().any(from_the_block),
            "nothing from the block: {seen:?}"
        );
        let freq = app.app.state().snapshot.bands[0].params.freq_hz;
        assert_eq!(freq, 1000.0, "no knob moved");
        // A click there: the display's, as with no block.
        app.move_to(knob);
        let (_, a) = app.left(true);
        let (_, b) = app.left(false);
        assert!(
            a.iter().any(presses_the_display),
            "the click's press: the display's"
        );
        assert!(
            !a.iter().chain(&b).any(from_the_block),
            "the click: not the block's"
        );
        let mut fresh = App::new(&[bell(1000.0)]);
        fresh.app.state_mut().clear_selection();
        fresh.move_to(knob);
        let _ = fresh.left(true);
        let _ = fresh.left(false);
        assert_eq!(
            app.app.state().snapshot.bands,
            fresh.app.state().snapshot.bands,
            "the click did what the display does"
        );
    }

    /// During the fade in after a creating double-click (100 ms after its first frame: 0.2) the
    /// block is live: a 40 px drag up on its FREQ knob turns the new band's frequency up.
    #[test]
    fn a_knob_drag_works_during_the_fade_in() {
        let mut app = App::new(&[bell(1000.0)]);
        app.app.state_mut().clear_selection();
        app.move_to(Point::new(300.0, 150.0));
        for pressed in [true, false, true, false] {
            let _ = app.left(pressed);
        }
        let selected = app.app.state().selection.bands().to_vec();
        let new = *selected.first().expect("created, selected");
        assert_eq!(app.app.panel_fade(), 0.0, "nothing before the first frame");
        frames(&mut app, 100);
        let k = app.app.panel_fade();
        assert!((k - 0.2).abs() < 1e-4, "100 ms: fading in at {k}");
        let before = app.app.state().snapshot.band(new).params.freq_hz;
        let knob = KnobId::Freq.centre_on(app.origin(), &Regions::PRODUCT);
        let seen = drag_up(&mut app, knob);
        assert!(seen.iter().any(from_the_block), "the knob takes the drag");
        let after = app.app.state().snapshot.band(new).params.freq_hz;
        assert!(after > before, "the frequency rose: {before} → {after}");
    }
}

/// The band controls' fade, the pads drawn part by part (`panel::fade`), through the product
/// app, both modes, 615 ms after the deselecting click's first frame (k 0.5): (a) a pixel of the block's
/// ground with no part over it (the bare point, block-local (436, 63)) reads 0.5 · the ground +
/// 0.5 · the display's pixel (± 2 levels); (b) the FREQ label's pixel of most contrast and (c)
/// the FREQ knob's ring pixel nearest the band's accent (its value arc) differ from the full block
/// (300 ms, held) toward the display by at least a third of their contrast with it. The display's
/// pixel is the same app at 615 ms with the block's fade ended (`BlockFade::settle`).
#[cfg(feature = "render")]
mod c8_drawn {
    use std::time::{Duration, Instant};

    use iced::Point;

    use super::c6_app::{App, at};
    use super::drawn::bell;
    use crate::app::Message;
    use crate::knob::widget::LABEL_PX;
    use crate::panel::{KnobId, Model};
    use crate::regions::Regions;
    use crate::theme::Mode;

    const MODES: [Mode; 2] = [Mode::Dark, Mode::Light];

    fn dist(a: [u8; 3], b: [u8; 3]) -> i32 {
        (0..3)
            .map(|i| (i32::from(a[i]) - i32::from(b[i])).abs())
            .sum()
    }

    #[test]
    fn the_fade_draws_every_part_at_half() {
        let regions = &Regions::PRODUCT;
        for mode in MODES {
            let mut app = App::new(&[bell(1000.0, true)]);
            let o = app.origin();
            let accent = Model::of(app.app.state()).expect("a panel").accent;
            app.move_to(Point::new(300.0, 150.0));
            let _ = app.left(true);
            let _ = app.left(false);
            let t0 = Instant::now();
            let tick = |app: &mut App, ms: u64| {
                app.app
                    .update(Message::Tick(t0 + Duration::from_millis(ms)));
            };
            tick(&mut app, 0);
            tick(&mut app, 300);
            assert_eq!(app.app.panel_fade(), 1.0);
            let full = app.frame(mode);
            tick(&mut app, 615);
            assert!((app.app.panel_fade() - 0.5).abs() < 1e-4);
            let mid = app.frame(mode);
            app.app.block_fade.settle();
            let under = app.frame(mode);
            // (a) The ground.
            let bare = (436, 63);
            let (g, d, m) = (at(&full, o, bare), at(&under, o, bare), at(&mid, o, bare));
            for i in 0..3 {
                let want = 0.5 * f32::from(g[i]) + 0.5 * f32::from(d[i]);
                let got = f32::from(m[i]);
                assert!(
                    (got - want).abs() <= 2.0,
                    "{mode:?} ground ch {i}: {got} want {want} (ground {g:?}, display {d:?})"
                );
            }
            // (b) The label, (c) the arc.
            let line = KnobId::Freq.label_line(o, regions);
            let w = crate::bar::draw::advance("Freq", crate::theme::FONT_SEMIBOLD, LABEL_PX);
            let local = |p: Point| ((p.x - o.x) as i32, (p.y - o.y) as i32);
            let (lx, ly) = local(line);
            let label = (lx..lx + w.ceil() as i32)
                .flat_map(|x| (ly..ly + LABEL_PX as i32).map(move |y| (x, y)))
                .max_by_key(|&p| dist(at(&full, o, p), g))
                .expect("label pixels");
            let c = local(KnobId::Freq.centre_on(o, regions));
            let a8 = accent.into_rgba8();
            let accent = [a8[0], a8[1], a8[2]];
            let ring = (c.0 - 22..=c.0 + 22)
                .flat_map(|x| (c.1 - 22..=c.1 + 22).map(move |y| (x, y)))
                .filter(|&(x, y)| {
                    let r = f64::from((x - c.0).pow(2) + (y - c.1).pow(2)).sqrt();
                    (17.0..=21.0).contains(&r)
                })
                .min_by_key(|&p| dist(at(&full, o, p), accent))
                .expect("ring pixels");
            for (what, p) in [("label", label), ("arc", ring)] {
                let (f, m, u) = (at(&full, o, p), at(&mid, o, p), at(&under, o, p));
                let contrast = dist(f, u);
                assert!(contrast >= 30, "{mode:?} {what} {p:?}: contrast {contrast}");
                let moved = dist(m, f);
                assert!(
                    3 * moved >= contrast,
                    "{mode:?} {what} {p:?}: moved {moved} of {contrast} (full {f:?} mid {m:?} display {u:?})"
                );
                assert!(dist(m, u) < contrast, "{mode:?} {what}: toward the display");
            }
        }
    }
}
