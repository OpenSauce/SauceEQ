//! The spectrum's colour styles: the style value, Grey as a choice, Prism and Heat. Every
//! expected colour is the token table's literal; positions are the maps' own (the frequency map
//! for Prism, the analyzer's dB map at the chosen range for Heat), on the product layout.

use super::gradient::{self, Colours, STOPS};
use super::twotone_tests::{RATE, assert_inside, flat, layout_on, spectra};
use super::*;
use crate::backend::AnalyzerRange;
use crate::graph::layout::FreqView;
use crate::regions::Regions;
use crate::scenes::{PRODUCT_SIZE, SMALLEST_SIZE};
use iced::Size;
use iced::widget::canvas::{self, Gradient};

/// `--op-dim`, the bypassed spectrum's opacity (both modes).
const OP_DIM: f32 = 0.38;
/// Prism's frequencies, Hz (`--f-anlz-prism-1` … `-7`).
const PRISM_HZ: [f64; STOPS] = [20.0, 60.0, 180.0, 550.0, 1700.0, 5000.0, 15000.0];
/// Heat's levels, dB (`--db-anlz-heat-1` … `-7`).
const HEAT_DB: [f64; STOPS] = [0.0, -12.0, -24.0, -36.0, -50.0, -66.0, -90.0];
/// Prism's area, dark (`--c-anlz-prism-fill-2`, `-6`) and light.
const PRISM_FILL_2: (u32, u32) = (0x412308, 0xFFF0E6);
const PRISM_FILL_6: (u32, u32) = (0x112B46, 0xEBF4FF);
/// Heat's area at −12 dB, dark (`--c-anlz-heat-fill-2`) and light.
const HEAT_FILL_2: (u32, u32) = (0x401E00, 0xFFF1E8);

/// The palette an app in `mode` draws in: `theme::palette()` read right after that app's view
/// (its first statement sets this thread's palette); a dark app's view then puts the dark one
/// back.
fn palette(mode: theme::Mode) -> Palette {
    let read = |mode: theme::Mode| {
        let app = crate::scenes::analyzer_form(true, true)
            .app()
            .with_mode(mode);
        drop(app.view());
        *theme::palette()
    };
    let p = read(mode);
    read(theme::Mode::Dark);
    p
}

/// A token's literal as 8-bit channels.
fn rgb(v: u32) -> [u8; 3] {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

fn bytes(c: Color) -> [u8; 3] {
    [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8)
}

/// The layout of `size` with analyzer `range` and frequency `view` (12 dB display range).
fn layout_at(size: Size, range: AnalyzerRange, view: FreqView) -> Layout {
    layout_on(&Regions::PRODUCT, size.width, size.height)
        .with_analyzer_range(range)
        .with_view(view)
}

/// The view zoomed in × 2 from the full view about `anchor_hz`, by the strip's own drag (100 px up).
fn zoomed(size: Size, anchor_hz: f64) -> FreqView {
    let full = layout_at(size, AnalyzerRange::Db90, FreqView::full());
    let view = full.zoom_by_drag(full.x_of_freq(anchor_hz), -100.0);
    assert!((view.zoom() - 2.0).abs() < 1e-6, "zoom {}", view.zoom());
    view
}

/// Every shape `style` builds of `s` on `layout`, in drawing order, at scale 1.
fn shapes_in(style: AnalyzerStyle, layout: &Layout, s: &Spectra<'_>) -> Vec<(Shape, Vec<Point>)> {
    shapes_at(style, 1.0, layout, s)
}

/// [`shapes_in`] at UI `scale`.
fn shapes_at(
    style: AnalyzerStyle,
    scale: f32,
    layout: &Layout,
    s: &Spectra<'_>,
) -> Vec<(Shape, Vec<Point>)> {
    let mut out = Vec::new();
    let mut columns = Columns::default();
    for part in [Part::Areas, Part::Lines] {
        let emit = &mut |shape, pts: &[Point]| out.push((shape, pts.to_vec()));
        build_in((style, scale), layout, s, &mut columns, part, emit);
    }
    out
}

/// The spectrum's form in every style — the form, extent, the four source forms, the overlap's
/// order, frozen as live (shapes from the levels alone), above 0 dB, the sizes at the smallest
/// window, one vertex per column — as Two-tone builds it: each style draws exactly Two-tone's
/// post area, pre line and post line, point for point and in the same order; Grey, Prism and
/// Heat draw no pre area and no added region (Grey's regions are read by its lines).
#[test]
fn every_style_keeps_the_spectrum_s_form() {
    let windows = [PRODUCT_SIZE, SMALLEST_SIZE];
    let hz = |i: usize| {
        i as f64 * f64::from(sauceeq_dsp::analyzer::Resolution::Medium.bin_width_hz(RATE))
    };
    // A cut and a boost: post under pre below 1 kHz, over it above.
    let (cut_pre, cut_post): (Vec<f32>, Vec<f32>) = (0..flat(0.0).len())
        .map(|i| match hz(i) < 1000.0 {
            true => (-30.0, -45.0),
            false => (-40.0, -25.0),
        })
        .unzip();
    let (above, low) = (flat(20.0), flat(-60.0));
    // (what, pre, post, sample rate).
    type Case<'a> = (&'a str, Option<&'a [f32]>, Option<&'a [f32]>, f32);
    let cases: [Case<'_>; 6] = [
        ("off", None, None, RATE),
        ("pre", Some(&low), None, RATE),
        ("post", None, Some(&low), RATE),
        ("pre + post", Some(&cut_pre), Some(&cut_post), RATE),
        ("above 0 dB", Some(&low), Some(&above), RATE),
        ("44.1 kHz", Some(&cut_pre), Some(&cut_post), 44_100.0),
    ];
    for size in windows {
        let layout = layout_on(&Regions::PRODUCT, size.width, size.height);
        for (what, pre, post, rate) in cases {
            let s = spectra(pre, post, rate);
            let two_tone = shapes_in(AnalyzerStyle::TwoTone, &layout, &s);
            let traces: Vec<_> = two_tone
                .iter()
                .filter(|(k, _)| !matches!(k, Shape::PreArea | Shape::Added))
                .cloned()
                .collect();
            for style in AnalyzerStyle::ALL {
                let got = shapes_in(style, &layout, &s);
                let want = match style {
                    AnalyzerStyle::TwoTone => &two_tone,
                    _ => &traces,
                };
                assert_eq!(&got, want, "{style:?} {what} at {size:?}");
                assert_inside(&layout, &got, what);
                let kinds: Vec<Shape> = got.iter().map(|(k, _)| *k).collect();
                let lines_last = kinds.iter().skip_while(|k| k.width().is_none());
                assert!(
                    lines_last.clone().all(|k| k.width().is_some()),
                    "{style:?} {what}"
                );
                if style != AnalyzerStyle::TwoTone {
                    assert!(
                        !kinds.contains(&Shape::PreArea) && !kinds.contains(&Shape::Added),
                        "{style:?} {what}: no pre area, no added region"
                    );
                }
            }
            let has = |k: Shape| traces.iter().any(|(s, _)| *s == k);
            assert_eq!(has(Shape::PreLine), pre.is_some(), "{what}: the pre line");
            // Above 0 dB the post line leaves the plot (cut at its top), the area stays.
            let line_shown = post.is_some() && what != "above 0 dB";
            assert_eq!(has(Shape::PostLine), line_shown, "{what}: the post line");
            assert_eq!(
                has(Shape::PostArea),
                post.is_some(),
                "{what}: the post area"
            );
        }
    }
    // One vertex per column, the first on x 0, in every style (the post line at 48 kHz on the
    // default window: every column up to Nyquist's, 48 kHz Medium bins).
    let layout = layout_on(&Regions::PRODUCT, PRODUCT_SIZE.width, PRODUCT_SIZE.height);
    let nyquist = layout.x_of_freq(f64::from(RATE) / 2.0).round();
    for style in AnalyzerStyle::ALL {
        let s = spectra(None, Some(&low), RATE);
        let line: Vec<Point> = shapes_in(style, &layout, &s)
            .into_iter()
            .filter(|(k, _)| *k == Shape::PostLine)
            .flat_map(|(_, p)| p)
            .collect();
        assert_eq!(line[0].x, 0.0, "{style:?}: the first vertex on x 0");
        let columns = line.windows(2).filter(|w| w[1].x > w[0].x).count() + 1;
        assert!(
            (columns as f64 - (nyquist + 1.0)).abs() <= 1.0,
            "{style:?}: {columns} vertices, Nyquist's column {nyquist}"
        );
    }
}

/// The gradient a shape's paint holds (panics on a flat paint).
fn linear(style: Style) -> iced::widget::canvas::gradient::Linear {
    match style {
        Style::Gradient(Gradient::Linear(l)) => l,
        Style::Solid(c) => panic!("a flat paint {c:?}"),
    }
}

/// Where stop `k` of `l` lies along its axis (x when `along_x`, else y), and its colour.
fn stop_at(l: &iced::widget::canvas::gradient::Linear, k: usize, along_x: bool) -> (f32, Color) {
    let stop = l.stops[k].expect("seven stops");
    let (a, b) = match along_x {
        true => (l.start.x, l.end.x),
        false => (l.start.y, l.end.y),
    };
    (a + stop.offset * (b - a), stop.color)
}

/// Prism's stops lie on the frequency map: each stop of the area's, the post line's and the pre
/// line's gradient within 0.5 px of the x of its frequency (60 Hz and 5 kHz among them), at the
/// default and the smallest window and zoomed in × 2; stops 2 and 6 of the area are
/// `--c-anlz-prism-fill-2` and `-6`, both modes; no eighth stop.
#[test]
fn prism_stops_on_the_frequency_map() {
    let mut maps = Vec::new();
    for size in [PRODUCT_SIZE, SMALLEST_SIZE] {
        maps.push(layout_at(size, AnalyzerRange::Db90, FreqView::full()));
        maps.push(layout_at(size, AnalyzerRange::Db90, zoomed(size, 550.0)));
    }
    for (p, (fill_2, fill_6)) in [
        (
            &palette(theme::Mode::Dark),
            (PRISM_FILL_2.0, PRISM_FILL_6.0),
        ),
        (
            &palette(theme::Mode::Light),
            (PRISM_FILL_2.1, PRISM_FILL_6.1),
        ),
    ] {
        for layout in &maps {
            let set = Paints::default().sync(AnalyzerStyle::Prism, p, layout);
            for shape in [Shape::PostArea, Shape::PostLine, Shape::PreLine] {
                let l = linear(set.of(shape, false));
                assert!(l.stops[STOPS].is_none(), "seven stops");
                for (k, hz) in PRISM_HZ.iter().enumerate() {
                    let (x, _) = stop_at(&l, k, true);
                    let want = layout.x_of_freq(*hz) as f32;
                    assert!(
                        (x - want).abs() <= 0.5,
                        "{shape:?} stop {k}: x {x}, {hz} Hz at {want}"
                    );
                }
            }
            let l = linear(set.of(Shape::PostArea, false));
            assert_eq!(bytes(stop_at(&l, 1, true).1), rgb(fill_2), "stop 2");
            assert_eq!(bytes(stop_at(&l, 5, true).1), rgb(fill_6), "stop 6");
        }
    }
}

/// Heat's stops lie on the analyzer's map at the chosen range: each stop within 0.5 px of the y
/// of its level (−12 dB among them), at Range 90 and 120, at the default and the smallest window's
/// height; stop 2 of the area is `--c-anlz-heat-fill-2`, both modes.
#[test]
fn heat_stops_on_the_analyzer_map() {
    for (p, fill_2) in [
        (&palette(theme::Mode::Dark), HEAT_FILL_2.0),
        (&palette(theme::Mode::Light), HEAT_FILL_2.1),
    ] {
        for size in [PRODUCT_SIZE, SMALLEST_SIZE] {
            for range in [AnalyzerRange::Db90, AnalyzerRange::Db120] {
                let layout = layout_at(size, range, FreqView::full());
                let set = Paints::default().sync(AnalyzerStyle::Heat, p, &layout);
                for shape in [Shape::PostArea, Shape::PostLine, Shape::PreLine] {
                    let l = linear(set.of(shape, false));
                    for (k, db) in HEAT_DB.iter().enumerate() {
                        let (y, _) = stop_at(&l, k, false);
                        let want = layout.y_of_analyzer_db(*db) as f32;
                        assert!(
                            (y - want).abs() <= 0.5,
                            "{shape:?} stop {k}: y {y}, {db} dB at {want}"
                        );
                    }
                }
                let l = linear(set.of(Shape::PostArea, false));
                assert_eq!(bytes(stop_at(&l, 1, false).1), rgb(fill_2), "stop 2");
            }
        }
    }
}

/// The gradients are a cache value keyed on the map: an update with the map unchanged (the
/// backdrop's next spectrum frame draws through [`Paints::sync`] again) rebuilds none; a change of
/// range, height, width or zoom rebuilds them once, as does a change of style or palette.
#[test]
fn gradient_cache_keyed_on_the_map() {
    let mut paints = Paints::default();
    let (dark, light) = (palette(theme::Mode::Dark), palette(theme::Mode::Light));
    let p = &dark;
    let base = layout_at(PRODUCT_SIZE, AnalyzerRange::Db90, FreqView::full());
    let mut sync = |style, p: &Palette, layout: &Layout| {
        paints.sync(style, p, layout);
        paints.builds()
    };
    assert_eq!(sync(AnalyzerStyle::Prism, p, &base), 1, "the first draw");
    for _ in 0..3 {
        assert_eq!(
            sync(AnalyzerStyle::Prism, p, &base),
            1,
            "an update, the map unchanged"
        );
    }
    let taller = Size::new(PRODUCT_SIZE.width, PRODUCT_SIZE.height + 40.0);
    let wider = Size::new(PRODUCT_SIZE.width + 40.0, PRODUCT_SIZE.height);
    let changes = [
        ("range", base.with_analyzer_range(AnalyzerRange::Db120)),
        (
            "height",
            layout_at(taller, AnalyzerRange::Db90, FreqView::full()),
        ),
        (
            "width",
            layout_at(wider, AnalyzerRange::Db90, FreqView::full()),
        ),
        ("zoom", base.with_view(zoomed(PRODUCT_SIZE, 550.0))),
    ];
    let mut builds = 1;
    for (what, layout) in changes {
        builds += 1;
        assert_eq!(sync(AnalyzerStyle::Prism, p, &layout), builds, "{what}");
        assert_eq!(
            sync(AnalyzerStyle::Prism, p, &layout),
            builds,
            "{what}, again"
        );
    }
    assert_eq!(sync(AnalyzerStyle::Heat, p, &base), builds + 1, "the style");
    assert_eq!(
        sync(AnalyzerStyle::Heat, &light, &base),
        builds + 2,
        "the palette"
    );
    assert_eq!(sync(AnalyzerStyle::Heat, &light, &base), builds + 2, "kept");
}

/// A style change redraws the spectrum only: the backdrop's `analyzer` and `traces` caches (and
/// their bypassed twins) clear; the band canvas's, the marks' and the readouts' caches do not.
#[test]
fn style_redraws_only_the_spectrum() {
    use crate::graph::plot_layers::{MarkLayers, ReadoutLayers};
    use crate::graph::{BackdropLayers, Cleared, Display, Layers};
    let (band, back) = (Layers::default(), BackdropLayers::default());
    let (marks, readouts) = (MarkLayers::default(), ReadoutLayers::default());
    let bins = flat(-30.0);
    let s = spectra(Some(&bins), Some(&bins), RATE);
    // In the thread's palette, dark (no change of mode between the draws).
    let sync = |d: &Display| {
        [
            back.sync(d, Some(&s)),
            band.sync(d),
            marks.sync(d),
            readouts.sync(d),
        ]
    };
    let none = Cleared::default();
    let d = Display::default();
    assert_eq!(
        d.analyzer_style,
        AnalyzerStyle::TwoTone,
        "Two-tone by default"
    );
    sync(&d);
    assert_eq!(sync(&d), [none; 4], "unchanged");
    let spectrum = Cleared {
        analyzer: true,
        ..none
    };
    for style in [
        AnalyzerStyle::Grey,
        AnalyzerStyle::Prism,
        AnalyzerStyle::Heat,
        AnalyzerStyle::TwoTone,
    ] {
        let d = Display {
            analyzer_style: style,
            ..d
        };
        assert_eq!(sync(&d), [spectrum, none, none, none], "to {style:?}");
        assert_eq!(sync(&d), [none; 4], "{style:?}, unchanged");
    }
}

/// While bypassed a gradient style dims as Two-tone does, stop by stop: each stop of the area's
/// gradient is its colour at `--op-dim` over the plot's ground, each line's stop its colour at α
/// `--op-dim`; the stops lie where they lie unbypassed. One stop of each style read as a literal
/// (Prism's stop 2, Heat's stop 2: the token at 0.38 over the ground, each channel rounded), every
/// stop against the plain one, both modes. Drawn (tiny-skia), the bypassed area 2 px right of the
/// 60 Hz column (Prism) and 2 px below the −12 dB row (Heat) reads that dimmed stop within 3
/// levels a channel.
#[test]
fn gradient_styles_dim_under_bypass() {
    let layout = layout_at(PRODUCT_SIZE, AnalyzerRange::Db90, FreqView::full());
    for (p, prism, heat, ground) in [
        (
            &palette(theme::Mode::Dark),
            PRISM_FILL_2.0,
            HEAT_FILL_2.0,
            0x0B0B0B,
        ),
        (
            &palette(theme::Mode::Light),
            PRISM_FILL_2.1,
            HEAT_FILL_2.1,
            0xFFFFFF,
        ),
    ] {
        let over = |c: u32| {
            let (c, g) = (rgb(c), rgb(ground));
            [0, 1, 2].map(|i| {
                (OP_DIM * f32::from(c[i]) + (1.0 - OP_DIM) * f32::from(g[i])).round() as u8
            })
        };
        for (style, literal, along_x) in [
            (AnalyzerStyle::Prism, prism, true),
            (AnalyzerStyle::Heat, heat, false),
        ] {
            let set = Paints::default().sync(style, p, &layout);
            let dim = linear(set.of(Shape::PostArea, true));
            assert_eq!(
                bytes(stop_at(&dim, 1, along_x).1),
                over(literal),
                "{style:?} stop 2"
            );
            for shape in [Shape::PostArea, Shape::PreLine, Shape::PostLine] {
                let (plain, dim) = (linear(set.of(shape, false)), linear(set.of(shape, true)));
                for k in 0..STOPS {
                    let ((at, c), (dim_at, d)) =
                        (stop_at(&plain, k, along_x), stop_at(&dim, k, along_x));
                    assert_eq!(at, dim_at, "{style:?} {shape:?} stop {k}: in place");
                    let want = match shape.width() {
                        None => one_area(c, p.display_bg_mid),
                        Some(_) => Color {
                            a: c.a * OP_DIM,
                            ..c
                        },
                    };
                    assert_eq!(d, want, "{style:?} {shape:?} stop {k}");
                }
            }
            // Grey and Two-tone keep their flat paints, dimmed as before.
            for flat_style in [AnalyzerStyle::Grey, AnalyzerStyle::TwoTone] {
                let set = Paints::default().sync(flat_style, p, &layout);
                let Colours::Flat(c) = gradient::colours(flat_style, Shape::PostArea, p) else {
                    panic!("{flat_style:?} is flat");
                };
                assert_eq!(
                    set.of(Shape::PostArea, true),
                    Style::Solid(one_area(c, p.display_bg_mid))
                );
            }
        }
    }
    #[cfg(feature = "render")]
    drawn::bypassed_gradients_read_their_dimmed_stops();
}

#[cfg(feature = "render")]
mod drawn {
    //! The styles as drawn (tiny-skia, the harness's renderer), on a test-local frame: the
    //! plot's ground, then the spectrum's two parts, no grid.

    use super::*;
    use crate::scenes::render::{Backend, Rendered, render_element};
    use iced::widget::canvas;

    /// A frame of `size`: the ground, then `pre` and `post` (48 kHz Medium bins, tilt 0) in
    /// `style` and `palette`, on the analyzer `range` (`bypassed`: the bypassed look).
    struct Probe {
        pre: Option<Vec<f32>>,
        post: Option<Vec<f32>>,
        style: AnalyzerStyle,
        palette: Palette,
        range: AnalyzerRange,
        bypassed: bool,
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
            let p = &self.palette;
            let layout = layout_at(bounds.size(), self.range, FreqView::full());
            let mut f = Frame::new(renderer, bounds.size());
            f.fill_rectangle(Point::ORIGIN, bounds.size(), p.display_bg_mid);
            let s = spectra(self.pre.as_deref(), self.post.as_deref(), RATE);
            let (mut columns, mut paints) = (Columns::default(), Paints::default());
            for part in [Part::Areas, Part::Lines] {
                let scratch = (&s, &mut columns, &mut paints);
                paint(
                    &mut f,
                    p,
                    &layout,
                    scratch,
                    (part, self.style, self.bypassed),
                    1.0,
                );
            }
            vec![f.into_geometry()]
        }
    }

    fn render(probe: Probe, size: Size) -> Rendered {
        let full = iced::Length::Fill;
        let root = iced::Element::from(canvas::Canvas::new(probe).width(full).height(full));
        render_element(root, size, 1.0, Backend::TinySkia).expect("render")
    }

    fn pixel(img: &Rendered, (x, y): (u32, u32)) -> [u8; 3] {
        let i = ((y * img.width + x) * 4) as usize;
        [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]]
    }

    fn within(got: [u8; 3], want: [u8; 3], levels: u8) -> bool {
        got.iter().zip(want).all(|(&g, w)| g.abs_diff(w) <= levels)
    }

    /// The post spectrum flat at −5 dB (above −10 dB), with the pre spectrum, in `style`.
    fn probe(
        style: AnalyzerStyle,
        palette: Palette,
        range: AnalyzerRange,
        bypassed: bool,
    ) -> Probe {
        Probe {
            pre: Some(flat(-60.0)),
            post: Some(flat(-5.0)),
            style,
            palette,
            range,
            bypassed,
        }
    }

    /// Prism as drawn: the area 2 px right of the 60 Hz and the 5 kHz column, on a row between
    /// the post line and the plot's bottom, reads stop 2's and stop 6's fill within 3 levels a
    /// channel (2 for the stop, 1 for the ramp's drift over 2 px), at the default and the
    /// smallest window, both modes.
    #[test]
    fn prism_stops_as_drawn() {
        for (p, (fill_2, fill_6)) in [
            (palette(theme::Mode::Dark), (PRISM_FILL_2.0, PRISM_FILL_6.0)),
            (
                palette(theme::Mode::Light),
                (PRISM_FILL_2.1, PRISM_FILL_6.1),
            ),
        ] {
            for size in [PRODUCT_SIZE, SMALLEST_SIZE] {
                let layout = layout_at(size, AnalyzerRange::Db90, FreqView::full());
                let img = render(
                    probe(AnalyzerStyle::Prism, p, AnalyzerRange::Db90, false),
                    size,
                );
                let row = ((layout.y_of_analyzer_db(-5.0) + layout.plot_bottom()) / 2.0) as u32;
                for (hz, fill) in [(60.0, fill_2), (5000.0, fill_6)] {
                    let x = layout.x_of_freq(hz).round() as u32 + 2;
                    let got = pixel(&img, (x, row));
                    assert!(
                        within(got, rgb(fill), 3),
                        "{hz} Hz at {size:?}: {got:?}, want {fill:06X}"
                    );
                }
            }
        }
    }

    /// Heat as drawn: the area 2 px below the −12 dB row, on a column whose post level is above
    /// −10 dB, reads stop 2's fill within 3 levels a channel, at Range 90 and 120, at the default
    /// and the smallest window's height, both modes.
    #[test]
    fn heat_stops_as_drawn() {
        for (p, fill) in [
            (palette(theme::Mode::Dark), HEAT_FILL_2.0),
            (palette(theme::Mode::Light), HEAT_FILL_2.1),
        ] {
            for size in [PRODUCT_SIZE, SMALLEST_SIZE] {
                for range in [AnalyzerRange::Db90, AnalyzerRange::Db120] {
                    let layout = layout_at(size, range, FreqView::full());
                    let img = render(probe(AnalyzerStyle::Heat, p, range, false), size);
                    let y = layout.y_of_analyzer_db(-12.0).round() as u32 + 2;
                    let x = layout.x_of_freq(300.0).round() as u32;
                    let got = pixel(&img, (x, y));
                    assert!(
                        within(got, rgb(fill), 3),
                        "{range:?} at {size:?}: {got:?}, want {fill:06X}"
                    );
                }
            }
        }
    }

    /// Grey is sheet 4k as frozen: its paints are its three tokens, bit for bit, both modes; and
    /// drawn at known columns — the area at x 300 exactly, the post line on a row it covers
    /// fully within 1 level, the pre line (1 px, tiny-skia's hairline, coverage ≈ 0.75 measured
    /// over the dark and the light plot's ground) within 2 levels: the renderer's hairline blend
    /// is not linear in the ground by up to 2 levels, measured; the paint check above is the
    /// exact one — the pre line reading through the post area, and no pre area (below the pre
    /// line in form Pre the plot's ground).
    #[test]
    fn grey_is_sheet_4k() {
        // (palette, post fill, post line, pre line) — `--c-anlz-post-fill`, `--c-anlz-post-line`,
        // `--c-anlz-pre-line`.
        let (dark, light) = (palette(theme::Mode::Dark), palette(theme::Mode::Light));
        for (p, fill, post_line, pre_line) in [
            (dark, 0x131313, 0x949494, 0x686868),
            (light, 0xF3F0F7, 0x6F6482, 0x8B819C),
        ] {
            let size = PRODUCT_SIZE;
            let layout = layout_at(size, AnalyzerRange::Db90, FreqView::full());
            let level = |row: f64| {
                let (y0, y90) = (layout.y_of_analyzer_db(0.0), layout.y_of_analyzer_db(-90.0));
                (-90.0 * (row - 0.001 - y0) / (y90 - y0)) as f32
            };
            let (post_row, pre_row) = (200u32, 400u32);
            let draw = |p: Palette, pre: Option<f32>, post: Option<f32>| {
                let probe = Probe {
                    pre: pre.map(flat),
                    post: post.map(flat),
                    style: AnalyzerStyle::Grey,
                    palette: p,
                    range: AnalyzerRange::Db90,
                    bypassed: false,
                };
                render(probe, size)
            };
            let (pre, post) = (level(f64::from(pre_row)), level(f64::from(post_row)));
            let img = draw(p, Some(pre), Some(post));
            let set = Paints::default().sync(AnalyzerStyle::Grey, &p, &layout);
            for (shape, token) in [
                (Shape::PostArea, fill),
                (Shape::PostLine, post_line),
                (Shape::PreLine, pre_line),
            ] {
                let Style::Solid(c) = set.of(shape, false) else {
                    panic!("Grey's {shape:?} is flat");
                };
                assert_eq!((bytes(c), c.a), (rgb(token), 1.0), "Grey's {shape:?}");
            }
            let x = 300;
            assert_eq!(pixel(&img, (x, 300)), rgb(fill), "the post area");
            assert!(
                within(pixel(&img, (x, post_row)), rgb(post_line), 1),
                "the post line"
            );
            // The pre line in form Pre (no area) over the plot's ground in the light plot's colour
            // and in the dark one's: pixel = c · line + (1 − c) · ground per channel.
            let on_ground = |ground: Color| {
                let mut q = p;
                q.display_bg_mid = ground;
                pixel(&draw(q, Some(pre), None), (x, pre_row))
            };
            let (hi, lo) = (light.display_bg_mid, dark.display_bg_mid);
            let (on_hi, on_lo) = (on_ground(hi), on_ground(lo));
            let cover = 1.0
                - (f32::from(on_hi[0]) - f32::from(on_lo[0]))
                    / (f32::from(bytes(hi)[0]) - f32::from(bytes(lo)[0]));
            assert!((0.5..=1.0).contains(&cover), "coverage {cover}");
            let (g, t) = (bytes(p.display_bg_mid), rgb(pre_line));
            let want: [u8; 3] = [0, 1, 2]
                .map(|i| (cover * f32::from(t[i]) + (1.0 - cover) * f32::from(g[i])).round() as u8);
            let got = on_ground(p.display_bg_mid);
            assert!(
                within(got, want, 2),
                "the pre line: {got:?}, want {want:?} at {cover}"
            );
            // Inside the post area the pre line reads through it (the regions read by their lines).
            let inside = pixel(&img, (x, pre_row));
            assert!(
                !within(inside, rgb(fill), 2),
                "the pre line in the area: {inside:?}"
            );
            let pre_only = draw(p, Some(pre), None);
            assert_eq!(
                pixel(&pre_only, (x, 600)),
                bytes(p.display_bg_mid),
                "no pre area"
            );
        }
    }

    /// Render risk 6, read: the bypassed gradient styles as drawn take their dimmed stops — the
    /// area 2 px right of the 60 Hz column (Prism) and 2 px below the −12 dB row (Heat) within 3
    /// levels a channel of stop 2 at 0.38 over the ground, both modes.
    pub(super) fn bypassed_gradients_read_their_dimmed_stops() {
        let size = PRODUCT_SIZE;
        let layout = layout_at(size, AnalyzerRange::Db90, FreqView::full());
        let row = ((layout.y_of_analyzer_db(-5.0) + layout.plot_bottom()) / 2.0) as u32;
        for (p, prism, heat, ground) in [
            (
                palette(theme::Mode::Dark),
                PRISM_FILL_2.0,
                HEAT_FILL_2.0,
                0x0B0B0B,
            ),
            (
                palette(theme::Mode::Light),
                PRISM_FILL_2.1,
                HEAT_FILL_2.1,
                0xFFFFFF,
            ),
        ] {
            let dim = |c: u32| {
                let (c, g) = (rgb(c), rgb(ground));
                [0, 1, 2].map(|i| {
                    (OP_DIM * f32::from(c[i]) + (1.0 - OP_DIM) * f32::from(g[i])).round() as u8
                })
            };
            let at_60 = (layout.x_of_freq(60.0).round() as u32 + 2, row);
            let below_12 = (
                layout.x_of_freq(300.0).round() as u32,
                layout.y_of_analyzer_db(-12.0).round() as u32 + 2,
            );
            for (style, at, stop) in [
                (AnalyzerStyle::Prism, at_60, prism),
                (AnalyzerStyle::Heat, below_12, heat),
            ] {
                let img = render(probe(style, p, AnalyzerRange::Db90, true), size);
                let got = pixel(&img, at);
                assert!(
                    within(got, dim(stop), 3),
                    "{style:?} bypassed: {got:?}, want {:?}",
                    dim(stop)
                );
            }
        }
    }
}

/// One case of [`form_cases`]: (what, pre, post, sample rate).
type FormCase = (&'static str, Option<Vec<f32>>, Option<Vec<f32>>, f32);

/// The bins of [`every_style_keeps_the_spectrum_s_form`]'s six cases, owned.
fn form_cases() -> Vec<FormCase> {
    let hz = |i: usize| {
        i as f64 * f64::from(sauceeq_dsp::analyzer::Resolution::Medium.bin_width_hz(RATE))
    };
    let (cut_pre, cut_post): (Vec<f32>, Vec<f32>) = (0..flat(0.0).len())
        .map(|i| match hz(i) < 1000.0 {
            true => (-30.0, -45.0),
            false => (-40.0, -25.0),
        })
        .unzip();
    let (above, low) = (flat(20.0), flat(-60.0));
    vec![
        ("off", None, None, RATE),
        ("pre", Some(low.clone()), None, RATE),
        ("post", None, Some(low.clone()), RATE),
        (
            "pre + post",
            Some(cut_pre.clone()),
            Some(cut_post.clone()),
            RATE,
        ),
        ("above 0 dB", Some(low), Some(above), RATE),
        ("44.1 kHz", Some(cut_pre), Some(cut_post), 44_100.0),
    ]
}

/// FNV-1a over every shape's kind and its points' bits, in order.
fn fingerprint(shapes: &[(Shape, Vec<Point>)]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |v: u32| {
        for b in v.to_le_bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    for (shape, pts) in shapes {
        eat(shape.index() as u32);
        eat(pts.len() as u32);
        for p in pts {
            eat(p.x.to_bits());
            eat(p.y.to_bits());
        }
    }
    h
}

/// At scale 1 every style builds today's shapes point for point: the fingerprint of the six
/// cases of [`every_style_keeps_the_spectrum_s_form`] on both windows, in all four styles, is the
/// one the logical-grid build gave before the device grid existed (pinned from that build).
#[test]
fn scale_one_is_unchanged() {
    let mut all = Vec::new();
    for size in [PRODUCT_SIZE, SMALLEST_SIZE] {
        let layout = layout_on(&Regions::PRODUCT, size.width, size.height);
        for (_, pre, post, rate) in form_cases() {
            let s = spectra(pre.as_deref(), post.as_deref(), rate);
            for style in AnalyzerStyle::ALL {
                all.extend(shapes_in(style, &layout, &s));
            }
        }
    }
    let points: usize = all.iter().map(|(_, p)| p.len()).sum();
    assert_eq!(
        (all.len(), points, fingerprint(&all)),
        (102, 101_348, 12_003_104_222_762_260_748),
        "the logical-grid build's shapes"
    );
}

/// The post line's vertices, its pieces joined, of `s` in Two-tone at `scale`.
fn post_line_at(scale: f32, layout: &Layout, s: &Spectra<'_>) -> Vec<Point> {
    shapes_at(AnalyzerStyle::TwoTone, scale, layout, s)
        .into_iter()
        .filter(|(k, _)| *k == Shape::PostLine)
        .flat_map(|(_, p)| p)
        .collect()
}

/// At scale 2 a line gets one vertex per device column (twice as many). On the product window
/// the post line (48 kHz, Medium bins, flat at −60 dB) has `round(nyquist column × s) + 1`
/// distinct vertex x at scale 1, 1.25, 1.5, 2 and 3 (± 1), the first on x 0, and its interior
/// vertices lie `1 / s` apart (one device pixel).
#[test]
fn one_vertex_per_device_column() {
    let layout = layout_on(&Regions::PRODUCT, PRODUCT_SIZE.width, PRODUCT_SIZE.height);
    let nyquist = layout.x_of_freq(f64::from(RATE) / 2.0).round();
    let low = flat(-60.0);
    let s = spectra(None, Some(&low), RATE);
    let mut counts = Vec::new();
    for scale in [1.0_f32, 1.25, 1.5, 2.0, 3.0] {
        let line = post_line_at(scale, &layout, &s);
        assert_eq!(line[0].x, 0.0, "scale {scale}: the first vertex on x 0");
        let mut xs: Vec<f32> = line.iter().map(|p| p.x).collect();
        xs.sort_by(f32::total_cmp);
        xs.dedup();
        let want = (nyquist * f64::from(scale)).round() + 1.0;
        assert!(
            (xs.len() as f64 - want).abs() <= 1.0,
            "scale {scale}: {} vertices, want {want}",
            xs.len()
        );
        let step = 1.0 / scale;
        for w in xs[1..xs.len() - 1].windows(2) {
            assert!(
                (w[1] - w[0] - step).abs() < 1e-3,
                "scale {scale}: vertices {} and {} not one device pixel apart",
                w[0],
                w[1]
            );
        }
        counts.push(xs.len());
    }
    // Measured on the product window: 48 kHz's Nyquist lies on logical column 1233, at x
    // 1233.25 … 1233.5, so its device column round(x × s) is 1233, 1542, 1850, 2467, 3700 and
    // the vertex count one more.
    assert_eq!(nyquist, 1233.0, "Nyquist's column");
    let exact = layout.x_of_freq(f64::from(RATE) / 2.0);
    assert!((1233.25..1233.5).contains(&exact), "Nyquist's x {exact}");
    assert_eq!(
        counts,
        [1234, 1543, 1851, 2468, 3701],
        "vertices at scale 1, 1.25, 1.5, 2, 3"
    );
}

/// The areas are built from the same device columns as the lines: at scale 2 the post area's
/// top edge (its polygon without the two bottom corners) is the post line, vertex for vertex,
/// on a flat and on a stepped spectrum.
#[test]
fn areas_follow_the_device_lines() {
    let layout = layout_on(&Regions::PRODUCT, PRODUCT_SIZE.width, PRODUCT_SIZE.height);
    let cases = form_cases();
    let low = flat(-60.0);
    let stepped = cases[3].2.clone().expect("the cut case's post bins");
    for (what, bins) in [("flat", &low), ("stepped", &stepped)] {
        let s = spectra(None, Some(bins), RATE);
        let shapes = shapes_at(AnalyzerStyle::TwoTone, 2.0, &layout, &s);
        let areas: Vec<&Vec<Point>> = shapes
            .iter()
            .filter(|(k, _)| *k == Shape::PostArea)
            .map(|(_, p)| p)
            .collect();
        let lines = shapes.iter().filter(|(k, _)| *k == Shape::PostLine).count();
        assert_eq!((areas.len(), lines), (1, 1), "{what}: one area, one line");
        let area = areas[0];
        let bottom = layout.plot_bottom() as f32;
        assert_eq!(
            area[0].y, bottom,
            "{what}: the area starts on the bottom edge"
        );
        assert_eq!(area[area.len() - 1].y, bottom, "{what}: and ends on it");
        let top = &area[1..area.len() - 1];
        assert_eq!(top, post_line_at(2.0, &layout, &s), "{what}");
        let one = post_line_at(1.0, &layout, &s).len();
        assert!(top.len() >= 2 * one - 2, "{what}: {} vs {one}", top.len());
    }
}

/// The tilt on the device grid: at scale 1.5 and 2 device column `d` of a flat −30 dB spectrum
/// is raised by the tilt at its own frequency, `tilt_offset_db(4.5, f(d / s))` (within 1e-3 dB),
/// and spans the same 1 kHz-pivoted slope as at scale 1 over the same logical x.
#[test]
fn the_tilt_follows_each_device_column_s_frequency() {
    let layout = layout_on(&Regions::PRODUCT, PRODUCT_SIZE.width, PRODUCT_SIZE.height);
    let bins = flat(-30.0);
    for scale in [1.5_f64, 2.0] {
        let mut c = Columns::default();
        c.fill(&layout, (&bins, RATE), DB_FLOOR, scale);
        c.tilt(&layout, 4.5, scale);
        let n = c.db.len();
        assert_eq!(n, device_columns(&layout, scale), "scale {scale}");
        for d in [0, 1, n / 7, n / 3, n / 2, 2 * n / 3] {
            let want = -30.0 + tilt_offset_db(4.5, layout.freq_of_x(d as f64 / scale));
            assert!(
                (c.db[d] - want).abs() < 1e-3,
                "scale {scale}, column {d}: {} vs {want}",
                c.db[d]
            );
        }
    }
}

/// A change of UI scale clears the four spectrum caches (the areas, the lines and their bypassed
/// twins); the same scale again clears nothing.
#[test]
fn a_scale_change_clears_the_spectrum_caches() {
    use crate::graph::BackdropLayers;
    let layers = BackdropLayers::default();
    let r = headless();
    let size = PRODUCT_SIZE;
    let draws = std::cell::Cell::new(0_u32);
    // `Cache::draw` by its path (the layout guard resolves a `.draw(` call by name).
    let draw_all = || {
        for cache in [
            &layers.analyzer,
            &layers.traces,
            &layers.analyzer_bypassed,
            &layers.traces_bypassed,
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
    assert_eq!(at(1.0), 4, "first draw: all four built");
    assert_eq!(at(1.0), 4, "the same scale: none rebuilt");
    assert_eq!(at(2.0), 8, "scale 2: all four rebuilt");
    assert_eq!(at(2.0), 8, "scale 2 again: none rebuilt");
    assert_eq!(at(1.5), 12, "scale 1.5: all four rebuilt");
}

/// The scale reaches the spectrum through the backdrop's own draw: drawn at 1, then at 2, the
/// spectrum layers are rebuilt on the device grid (the scratch columns grow from the plot's
/// logical columns to twice as many device columns), and drawn at 2 again nothing is rebuilt.
#[test]
fn the_backdrop_draws_the_spectrum_at_the_ui_scale() {
    use crate::app::Message;
    use crate::graph::{Backdrop, BackdropLayers, Display, Graph};
    let low = flat(-60.0);
    let backdrop = Backdrop(Graph {
        display: Display::default(),
        spectra: Some(spectra(None, Some(&low), RATE)),
        regions: &Regions::PRODUCT,
    });
    let layers = BackdropLayers::default();
    let r = headless();
    let bounds = iced::Rectangle::new(Point::ORIGIN, PRODUCT_SIZE);
    // The columns the spectrum layers built in this draw (0: none rebuilt).
    let draw_at = |scale: f32| {
        layers.scale.given.set(Some(scale));
        layers.columns.borrow_mut().db.clear();
        let cursor = iced::mouse::Cursor::Unavailable;
        let theme = iced::Theme::Dark;
        let _ = <Backdrop<'_> as canvas::Program<Message>>::draw(
            &backdrop, &layers, &r, &theme, bounds, cursor,
        );
        layers.columns.borrow().db.len()
    };
    let width = PRODUCT_SIZE.width as usize;
    assert_eq!(draw_at(1.0), width, "scale 1: one column per logical pixel");
    assert_eq!(draw_at(1.0), 0, "scale 1 again: cached");
    assert_eq!(
        draw_at(2.0),
        2 * width,
        "scale 2: rebuilt on the device grid"
    );
    assert_eq!(draw_at(2.0), 0, "scale 2 again: cached");
}

/// A headless tiny-skia renderer.
fn headless() -> iced::Renderer {
    use iced::advanced::renderer::Headless;
    theme::load_fonts();
    let new = <iced::Renderer as Headless>::new(theme::FONT, iced::Pixels(16.0), Some("tiny-skia"));
    iced::futures::executor::block_on(new).expect("headless tiny-skia renderer")
}
