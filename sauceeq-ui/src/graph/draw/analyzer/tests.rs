//! Clause tests of the spectrum's look: the traces in Two-tone, the three
//! regions, inside the plot by geometry. Every expected number is the clause's literal; pixels
//! are on the product layout (1187 × 712, `Regions::PRODUCT`: the plot x 0 … 1187, y 25 … 712).

use super::*;
use crate::backend::{AnalyzerRange, DisplayRange};
use crate::graph::layout::FreqView;
use crate::regions::Regions;
use iced::Size;
use sauceeq_dsp::analyzer::Resolution;

pub(crate) const RATE: f32 = 48_000.0;

/// The layout on `regions` at `w × h`, 12 dB, analyzer Range 90 (the scenes' state).
pub(crate) fn layout_on(regions: &'static Regions, w: f32, h: f32) -> Layout {
    Layout::new(
        Size::new(w, h),
        regions,
        DisplayRange::Db12,
        FreqView::full(),
    )
    .with_analyzer_range(AnalyzerRange::Db90)
}

/// Medium bins at `db`, flat.
pub(crate) fn flat(db: f32) -> Vec<f32> {
    vec![db; Resolution::Medium.bin_count()]
}

/// Spectra of `pre` and `post` at `rate`, tilt 0 (each column the bins' own level).
pub(crate) fn spectra<'a>(
    pre: Option<&'a [f32]>,
    post: Option<&'a [f32]>,
    rate: f32,
) -> Spectra<'a> {
    Spectra {
        pre,
        post,
        sample_rate: rate,
        tilt_db_per_oct: 0.0,
        frame: 1,
    }
}

/// Every shape of both parts, in drawing order.
pub(crate) fn shapes(layout: &Layout, s: &Spectra<'_>) -> Vec<(Shape, Vec<Point>)> {
    let mut out = Vec::new();
    let mut columns = Columns::default();
    for part in [Part::Areas, Part::Lines] {
        build(layout, s, &mut columns, part, &mut |shape, pts| {
            out.push((shape, pts.to_vec()));
        });
    }
    out
}

/// Each point of `shapes` inside the plot rectangle of `layout`.
pub(crate) fn assert_inside(layout: &Layout, shapes: &[(Shape, Vec<Point>)], what: &str) {
    let plot = layout.plot();
    for (shape, pts) in shapes {
        for p in pts {
            let inside = p.x >= plot.x
                && p.x <= plot.x + plot.width
                && p.y >= plot.y
                && p.y <= plot.y + plot.height;
            assert!(inside, "{what}: {shape:?} point {p:?} outside {plot:?}");
        }
    }
}

/// The columns of `layout` where `post` lies above `pre` (pre read at the floor where it has no
/// run), as in [`added`]: `Some(true)` added, `Some(false)` not, `None` where post has no run.
fn added_columns(layout: &Layout, pre: &Columns, post: &Columns) -> Vec<Option<bool>> {
    let bottom = layout.analyzer_bottom_db() as f32;
    let h = layout.plot_bottom() as f32;
    (0..post.db.len())
        .map(|c| {
            let y_pre = if pre.db[c] > bottom {
                y_of(layout, pre.db[c])
            } else {
                h
            };
            (post.db[c] > bottom).then(|| y_pre > y_of(layout, post.db[c]))
        })
        .collect()
}

/// The added regions `s` builds on `layout` (more than `at_least`), each ending within one
/// column of where the two lines cross or on a run's edge; every shape inside the plot.
pub(crate) fn added_regions_end_at_crossings(layout: &Layout, s: &Spectra<'_>, at_least: usize) {
    let all = shapes(layout, s);
    assert_inside(layout, &all, "the spectra");
    let prepare = |bins: &[f32]| {
        let mut c = Columns::default();
        c.fill(layout, (bins, s.sample_rate), DB_FLOOR, 1.0);
        c.tilt(layout, s.tilt_db_per_oct, 1.0);
        c
    };
    let (pre, post) = (s.pre.expect("pre"), s.post.expect("post"));
    let marks = added_columns(layout, &prepare(pre), &prepare(post));
    // Where a run of added columns starts or ends: x between the two columns' vertices.
    let edges: Vec<f32> = (1..marks.len())
        .filter(|&c| marks[c] != marks[c - 1])
        .map(|c| c as f32)
        .collect();
    let added: Vec<_> = all.iter().filter(|(k, _)| *k == Shape::Added).collect();
    assert!(added.len() >= at_least, "added regions: {}", added.len());
    for (_, pts) in &added {
        let lo = pts.iter().map(|p| p.x).fold(f32::MAX, f32::min);
        let hi = pts.iter().map(|p| p.x).fold(f32::MIN, f32::max);
        for end in [lo, hi] {
            let near = edges.iter().any(|&e| (end - e).abs() <= 1.0) || end == 0.0;
            assert!(
                near,
                "an added region ends at x {end}, no crossing within a column"
            );
        }
    }
}

#[cfg(feature = "render")]
mod drawn {
    //! The clauses as drawn (tiny-skia, the harness's renderer).

    use super::*;
    use crate::scenes::render::{Backend, Rendered, render_element, render_in};
    use iced::widget::canvas;

    /// [`crate::scenes::analyzer_form`] in Two-tone, the style these clauses are about (Grey is
    /// the default).
    fn two_tone(pre: bool, post: bool) -> crate::scenes::Scene {
        let mut scene = crate::scenes::analyzer_form(pre, post);
        scene.state.analyzer_style = AnalyzerStyle::TwoTone;
        scene
    }

    /// The scenes' window: the product layout at 1187 × 712 (pixels on the product).
    fn window() -> Layout {
        layout_on(&Regions::PRODUCT, 1187.0, 712.0)
    }

    /// The level whose gray-scale y is `row` (a line there is centred on the row's centre:
    /// [`y_of`] adds the half pixel), set 1/1000 px high so that the f32 level's rounding never
    /// moves the line's top edge below the row's top edge, where tiny-skia's first sub-scanline
    /// samples.
    fn level_on_row(layout: &Layout, row: f64) -> f32 {
        let (y0, y90) = (layout.y_of_analyzer_db(0.0), layout.y_of_analyzer_db(-90.0));
        (-90.0 * (row - 0.001 - y0) / (y90 - y0)) as f32
    }

    /// A test-local frame (unhashed): `ground` (the plot's when `None`), then the spectrum's two
    /// parts of `pre` and `post` (48 kHz Medium bins, tilt 0) on [`window`] — only the lines
    /// when `lines_only` — in `mode`'s palette ([`render_probe`] reads it, [`palette_in`]: the
    /// harness's element path draws in the dark palette only).
    #[derive(Default)]
    struct Probe {
        pre: Option<Vec<f32>>,
        post: Option<Vec<f32>>,
        mode: theme::Mode,
        ground: Option<iced::Color>,
        lines_only: bool,
        palette: Option<&'static Palette>,
    }

    /// The palette an app in `mode` draws in: `theme::palette()` read right after that app's
    /// view (`SauceApp::view` sets this thread's palette, its first statement); a dark app's
    /// view then puts the dark one back (as `dots_product_tests`' `palette_in`).
    fn palette_in(mode: theme::Mode) -> &'static Palette {
        let read = |mode: theme::Mode| {
            let app = two_tone(true, true).app().with_mode(mode);
            drop(app.view());
            theme::palette()
        };
        let p = read(mode);
        read(theme::Mode::Dark);
        p
    }

    impl canvas::Program<()> for Probe {
        type State = ();

        fn draw(
            &self,
            _state: &(),
            renderer: &iced::Renderer,
            _theme: &iced::Theme,
            bounds: iced::Rectangle,
            _cursor: iced::mouse::Cursor,
        ) -> Vec<canvas::Geometry> {
            let p = self.palette.expect("render_probe sets the palette");
            let layout = window();
            let mut f = Frame::new(renderer, bounds.size());
            let ground = self.ground.unwrap_or(p.display_bg_mid);
            f.fill_rectangle(Point::ORIGIN, bounds.size(), ground);
            let s = spectra(self.pre.as_deref(), self.post.as_deref(), RATE);
            let mut columns = Columns::default();
            if !self.lines_only {
                draw_with(&mut f, p, &layout, &s, &mut columns, Part::Areas);
            }
            draw_with(&mut f, p, &layout, &s, &mut columns, Part::Lines);
            vec![f.into_geometry()]
        }
    }

    fn probe(pre: Option<Vec<f32>>, post: Option<Vec<f32>>, mode: theme::Mode) -> Rendered {
        render_probe(Probe {
            pre,
            post,
            mode,
            ..Probe::default()
        })
    }

    fn render_probe(mut p: Probe) -> Rendered {
        p.palette = Some(p.palette.unwrap_or_else(|| palette_in(p.mode)));
        let full = iced::Length::Fill;
        let root = iced::Element::from(canvas::Canvas::new(p).width(full).height(full));
        render_element(root, crate::scenes::REFERENCE_SIZE, 1.0, Backend::TinySkia).expect("render")
    }

    fn pixel(img: &Rendered, (x, y): (u32, u32)) -> [u8; 3] {
        let i = ((y * img.width + x) * 4) as usize;
        [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]]
    }

    fn rgb(v: u32) -> [u8; 3] {
        [(v >> 16) as u8, (v >> 8) as u8, v as u8]
    }

    fn within_1(got: [u8; 3], want: [u8; 3]) -> bool {
        got.iter().zip(want).all(|(&g, w)| g.abs_diff(w) <= 1)
    }

    /// `colour` at α `a` over `ground`, each channel rounded.
    fn over(colour: [u8; 3], a: f32, ground: [u8; 3]) -> [u8; 3] {
        let mix = |c: u8, g: u8| (f32::from(g) + (f32::from(c) - f32::from(g)) * a).round() as u8;
        [
            mix(colour[0], ground[0]),
            mix(colour[1], ground[1]),
            mix(colour[2], ground[2]),
        ]
    }

    /// The pixel at `at`, after checking every pixel within 3 px of it has its colour (no line or
    /// grid line within 3 px).
    fn clear_pixel(img: &Rendered, (x, y): (u32, u32), what: &str) -> [u8; 3] {
        let c = pixel(img, (x, y));
        for j in y - 3..=y + 3 {
            for i in x - 3..=x + 3 {
                assert_eq!(pixel(img, (i, j)), c, "{what}: ({i}, {j}) near ({x}, {y})");
            }
        }
        c
    }

    /// The pre line as drawn on row 400 of the plot's ground in `l`'s mode, and what a line of
    /// the Two-tone pre-line token gives there at the renderer's coverage of a 1 px line. tiny-skia
    /// draws a stroke 1 px wide as an anti-aliased hairline, which covers the row it is centred
    /// on by about 0.75, never fully; the coverage is measured from the line alone over the dark
    /// and over the light plot (pixel = c · colour + (1 − c) · ground per channel).
    fn pre_line_drawn(level: f32, l: &Literals) -> ([u8; 3], [u8; 3]) {
        let on = |ground: iced::Color| {
            let p = Probe {
                pre: Some(flat(level)),
                mode: l.mode,
                ground: Some(ground),
                lines_only: true,
                ..Probe::default()
            };
            pixel(&render_probe(p), (300, 400))
        };
        let bytes = |c: iced::Color| [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8);
        let (dark, light) = (
            palette_in(theme::Mode::Dark).display_bg_mid,
            palette_in(theme::Mode::Light).display_bg_mid,
        );
        let (on_dark, on_light) = (on(dark), on(light));
        let (gd, gl) = (bytes(dark), bytes(light));
        let c: f32 = (0..3)
            .map(|i| {
                let drawn = f32::from(on_light[i]) - f32::from(on_dark[i]);
                1.0 - drawn / (f32::from(gl[i]) - f32::from(gd[i]))
            })
            .sum::<f32>()
            / 3.0;
        assert!((0.5..=1.0).contains(&c), "coverage {c}");
        let plot = palette_in(l.mode).display_bg_mid;
        (on(plot), over(rgb(l.pre_line), c, bytes(plot)))
    }

    /// The form's scene in [`window`]'s 1187 × 712, where these points were read (the scene itself
    /// renders at the product's default window).
    ///
    /// The cut fill's probe point there: midway between the 15 and 20 Hz lines (x 93) on the
    /// analyzer's −55 dB row (428), between the −50 and −60 labels' plates. It was (50, 450) until
    /// A2P-02 put the analyzer labels' plates (x 37.5 … 61.5, the −60 one over rows 452 … 467) and
    /// the meter's groove (x 4 … 24) on the level side.
    fn cut_point(layout: &Layout) -> (u32, u32) {
        let x = (layout.x_of_freq(15.0) + layout.x_of_freq(20.0)) / 2.0;
        (x as u32, layout.y_of_analyzer_db(-55.0) as u32)
    }
    fn scene(pre: bool, post: bool, mode: theme::Mode) -> Rendered {
        render_in(
            &crate::scenes::Scene {
                size: crate::scenes::REFERENCE_SIZE,
                ..two_tone(pre, post)
            },
            Backend::TinySkia,
            mode,
        )
        .expect("render")
    }

    /// The light and the dark literals of the Two-tone tokens (pre line, post line, post
    /// fill, added fill, cut fill) and of the summed curve's ink and area opacity
    /// the scene's cut region lies under.
    struct Literals {
        mode: theme::Mode,
        pre_line: u32,
        post_line: u32,
        post: u32,
        add: u32,
        cut: u32,
        ink: u32,
        sum: f32,
    }

    const MODES: [Literals; 2] = [
        Literals {
            mode: theme::Mode::Dark,
            pre_line: 0x9E6E3C,
            post_line: 0x648DB0,
            post: 0x0A1823,
            add: 0x002A48,
            cut: 0x361D00,
            ink: 0xF2F2F2,
            sum: 0.10,
        },
        Literals {
            mode: theme::Mode::Light,
            pre_line: 0xA18061,
            post_line: 0x546F88,
            post: 0xF6FBFF,
            add: 0xE9F5FF,
            cut: 0xFFF1E5,
            ink: 0x1D1524,
            sum: 0.07,
        },
    ];

    /// Two-tone's five colours as drawn, within 1 level a channel, both modes. The fills at
    /// pixels of `analyzer-pre-post` 3 px clear of every line and grid line: the post fill under
    /// both lines at (257, 519), the added fill at the 120 Hz boost (389, 311), the cut fill in
    /// the low cut at [`cut_point`] (93, 428) — where SET5's summed curve's area lies over it, so read as that
    /// area's ink at its opacity over the cut fill. The lines in a test-local frame of flat
    /// spectra, each line centred on a pixel row (post on row 300: a fully covered pixel at
    /// x 300; pre on row 400, read through the renderer's 1 px coverage, [`pre_line_drawn`]),
    /// and the cut fill bare there, pre above post (rows 300 / 400).
    #[test]
    fn twotone_colours() {
        let layout = window();
        let (r300, r400) = (level_on_row(&layout, 300.0), level_on_row(&layout, 400.0));
        for l in &MODES {
            let img = scene(true, true, l.mode);
            let mode = l.mode;
            let post = clear_pixel(&img, (257, 519), "post fill");
            assert!(within_1(post, rgb(l.post)), "post fill {mode:?}: {post:?}");
            let add = clear_pixel(&img, (389, 311), "added fill");
            assert!(within_1(add, rgb(l.add)), "added fill {mode:?}: {add:?}");
            let cut = clear_pixel(&img, cut_point(&layout), "cut fill");
            let want = over(rgb(l.ink), l.sum, rgb(l.cut));
            assert!(
                within_1(cut, want),
                "cut fill {mode:?}: {cut:?}, want {want:?}"
            );
            let img = probe(Some(flat(r400)), Some(flat(r300)), l.mode);
            let pre_line = pre_line_drawn(r400, l);
            assert!(
                within_1(pre_line.0, pre_line.1),
                "pre line {mode:?}: {pre_line:?}"
            );
            let post_line = pixel(&img, (300, 300));
            assert!(
                within_1(post_line, rgb(l.post_line)),
                "post line {mode:?}: {post_line:?}"
            );
            let img = probe(Some(flat(r300)), Some(flat(r400)), l.mode);
            let cut = clear_pixel(&img, (300, 350), "bare cut fill");
            assert!(within_1(cut, rgb(l.cut)), "bare cut fill {mode:?}: {cut:?}");
        }
    }

    /// Two-tone's three regions as drawn (`analyzer-pre-post`, dark): a pixel of each region is
    /// its fill — cut (under the summed curve's area), added, post; the 15 Hz grid line (x 73)
    /// crossing the cut region (on [`cut_point`]'s row, 428) reads as it does over the post region
    /// below (row 620; S1 under L3), unlike the fill beside it. Until A2P-02 the line was the
    /// 10 Hz one (x 16) on row 450; the meter's groove now covers that column. A test-local frame (gate answer 4): post flat on row 300, pre on row
    /// 400 but resting (below the floor) from 2 to 4 kHz and post resting from 200 to 400 Hz and
    /// both from 10 to 15 kHz — at 3 kHz, row 500 reads the added fill (pre read at y H), at
    /// 280 Hz the cut fill, at 12 kHz the ground; at x 300 row 500 the post fill and row 350
    /// the added fill; rows 0 … 24 hold the ground in a spectrum 20 dB over full scale (nothing
    /// outside the plot, by geometry).
    #[test]
    fn twotone_three_regions() {
        let img = scene(true, true, theme::Mode::Dark);
        let p = palette_in(theme::Mode::Dark);
        let px = |c: iced::Color| [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8);
        assert!(within_1(
            clear_pixel(&img, (257, 519), "post"),
            px(p.analyzer_twotone_post_fill)
        ));
        assert!(within_1(
            clear_pixel(&img, (389, 311), "added"),
            px(p.analyzer_twotone_add_fill)
        ));
        let cut = over(px(p.ink), p.fill_sum, px(p.analyzer_twotone_cut_fill));
        let (cx, cy) = cut_point(&window());
        assert!(within_1(clear_pixel(&img, (cx, cy), "cut"), cut));
        let line = window().x_of_freq(15.0) as u32;
        let (on_cut, on_post) = (pixel(&img, (line, cy)), pixel(&img, (line, 620)));
        assert_eq!(
            on_cut, on_post,
            "the grid line over the cut and the post region"
        );
        assert_ne!(
            on_cut,
            pixel(&img, (line - 1, cy)),
            "the grid line over the cut fill"
        );
        assert_ne!(
            on_post,
            pixel(&img, (line - 1, 620)),
            "the grid line over the post fill"
        );
        // The scene's own spectra (SET5's 800 Hz cut, its 120 Hz, 3 kHz, 10 kHz boosts): every
        // added region ends at a crossing, every shape inside the plot.
        let app = two_tone(true, true).app();
        let view = app.analyzer().expect("sources");
        let s = Spectra {
            pre: Some(view.pre_bins()),
            post: Some(view.post_bins()),
            sample_rate: view.sample_rate(),
            tilt_db_per_oct: view.tilt_db_per_oct(),
            frame: 1,
        };
        added_regions_end_at_crossings(&window(), &s, 2);

        let layout = window();
        let (r300, r400) = (level_on_row(&layout, 300.0), level_on_row(&layout, 400.0));
        let hz = |i: usize| i as f64 * f64::from(Resolution::Medium.bin_width_hz(RATE));
        let mut pre = flat(r400);
        let mut post = flat(r300);
        for i in 0..pre.len() {
            let f = hz(i);
            if (2000.0..=4000.0).contains(&f) || (10_000.0..=15_000.0).contains(&f) {
                pre[i] = DB_FLOOR;
            }
            if (200.0..=400.0).contains(&f) || (10_000.0..=15_000.0).contains(&f) {
                post[i] = DB_FLOOR;
            }
        }
        let img = probe(Some(pre), Some(post), theme::Mode::Dark);
        let col = |f: f64| layout.x_of_freq(f).round() as u32;
        let ground = px(p.display_bg_mid);
        for (what, at, want) in [
            (
                "no pre run: added",
                (col(3000.0), 500),
                px(p.analyzer_twotone_add_fill),
            ),
            (
                "no post run: cut",
                (col(280.0), 500),
                px(p.analyzer_twotone_cut_fill),
            ),
            ("neither: ground", (col(12_000.0), 500), ground),
            (
                "below both: post",
                (300, 500),
                px(p.analyzer_twotone_post_fill),
            ),
            (
                "between: added",
                (300, 350),
                px(p.analyzer_twotone_add_fill),
            ),
        ] {
            assert!(
                within_1(clear_pixel(&img, at, what), want),
                "{what} at {at:?}"
            );
        }
        let img = probe(Some(flat(-10.0)), Some(flat(20.0)), theme::Mode::Dark);
        for y in 0..25 {
            for x in 0..1187 {
                assert_eq!(pixel(&img, (x, y)), ground, "({x}, {y}) outside the plot");
            }
        }
        assert!(within_1(
            pixel(&img, (300, 25)),
            px(p.analyzer_twotone_add_fill)
        ));
    }

    /// The three form scenes as drawn, both modes: Pre draws its pre area (a pixel
    /// below the pre line, (300, 600), reads the cut fill) and no post or added fill; Post its
    /// post area there and no cut or added fill; Pre+Post all three fills somewhere (counted by
    /// colour over the plot).
    #[test]
    fn analyzer_forms() {
        for l in &MODES {
            let count = |img: &Rendered, c: u32| {
                let want = rgb(c);
                (0..img.width * img.height)
                    .filter(|i| pixel(img, (i % img.width, i / img.width)) == want)
                    .count()
            };
            let mode = l.mode;
            let pre = scene(true, false, mode);
            let below = clear_pixel(&pre, (300, 600), "pre area");
            assert!(within_1(below, rgb(l.cut)), "Pre {mode:?}: {below:?}");
            assert_eq!(
                (count(&pre, l.post), count(&pre, l.add)),
                (0, 0),
                "Pre {mode:?}"
            );
            let post = scene(false, true, mode);
            let below = clear_pixel(&post, (300, 600), "post area");
            assert!(within_1(below, rgb(l.post)), "Post {mode:?}: {below:?}");
            assert_eq!(
                (count(&post, l.cut), count(&post, l.add)),
                (0, 0),
                "Post {mode:?}"
            );
            let both = scene(true, true, mode);
            for (what, c) in [("post", l.post), ("added", l.add)] {
                assert!(count(&both, c) > 1000, "Pre+Post {mode:?}: the {what} fill");
            }
        }
    }

    /// No fade at the bottom rows, as drawn — in `analyzer-post-only` the post fill at
    /// (300, 700), in the plot's last rows, is the post fill at (300, 450), both exactly the
    /// token (dark `#0A1823`).
    #[test]
    fn analyzer_no_fade_drawn() {
        let img = scene(false, true, theme::Mode::Dark);
        let top = clear_pixel(&img, (300, 450), "post area");
        let bottom = clear_pixel(&img, (300, 705), "post area, last rows");
        assert_eq!(top, rgb(0x0A1823));
        assert_eq!(bottom, top, "no fade towards the bottom rows");
    }
}
