//! The global bypass, its spectrum part: while the plug-in is
//! bypassed and the spectrum is still drawn, S1 is **one** area at `--op-dim` over what lies under
//! it and S2 / S3 are each at `--op-dim`; the twins `analyzer_bypassed` / `traces_bypassed` flip
//! with the flag on kept caches.
//!
//! Frames through the plot's real widget tree ([`crate::graph::element`], tiny-skia), on fixed
//! [`Spectra`] — the same spectra with the flag off and on, so the analyzer's stages (the function's)
//! never enter. The display has no bands, so of L5 – L9 only the 0 dB line draws (its rows are
//! left out of every probe); the grid and the scale texts over S1 are the same in every frame.

use iced::advanced::clipboard;
use iced::advanced::renderer::{Headless, Style};
use iced::{Renderer, Theme, mouse, window};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;

use super::*;
use crate::graph::{Display, Graph, element};
use crate::regions::Regions;
use crate::scenes::REFERENCE_SIZE;
use sauceeq_dsp::analyzer::Resolution;

/// `--op-dim` (0.38, both modes), the spectrum dim's opacity — the clause's literal.
const OP_DIM: f64 = 0.38;

/// The bypass renders' tolerance (`bypass_ds_tests`' `RENDER_TOLERANCE`: tiny-skia
/// rounds coverage × colour and then the blend): per channel and pixel; a probe set's mean signed
/// difference within [`MEAN_TOLERANCE`].
const RENDER_TOLERANCE: f64 = 2.5;
/// See [`RENDER_TOLERANCE`].
const MEAN_TOLERANCE: f64 = 1.0;

const RATE: f32 = 48_000.0;

/// The rows the spectra's levels put the lines on (window rows, product layout): the post line
/// over the highs, the pre line, the post line under it in the lows.
const POST_HIGH_ROW: u32 = 150;
const PRE_ROW: u32 = 300;
const POST_LOW_ROW: u32 = 500;

/// A headless tiny-skia renderer (as `graph::layer_tests`).
fn renderer() -> Renderer {
    crate::theme::load_fonts();
    let new =
        <Renderer as Headless>::new(crate::theme::FONT, iced::Pixels(16.0), Some("tiny-skia"));
    iced::futures::executor::block_on(new).expect("headless tiny-skia renderer")
}

/// Makes `mode`'s palette this thread's and returns it: an app in `mode` sets it in its view's
/// first statement (the pattern of `twotone_tests`' `palette_in`). [`Dark`] on drop puts the
/// dark one back.
fn use_palette(mode: theme::Mode) -> &'static Palette {
    let app = crate::scenes::analyzer_form(true, true)
        .app()
        .with_mode(mode);
    drop(app.view());
    theme::palette()
}

/// Puts the dark palette back when a test ends, also on a panic.
struct Dark;

impl Drop for Dark {
    fn drop(&mut self) {
        use_palette(theme::Mode::Dark);
    }
}

/// One frame of `display` with `spectra` through iced on `cache` (which keeps the canvases'
/// layers across frames, as the shell does), in the palette [`use_palette`] last set: the pixels
/// and the next frame's cache.
fn frame(
    r: &mut Renderer,
    cache: Cache,
    (display, spectra): (Display, Option<Spectra<'_>>),
) -> (Vec<u8>, Cache) {
    let root = element(Graph {
        display,
        spectra,
        regions: &Regions::PRODUCT,
    });
    let mut ui = UserInterface::build(root, REFERENCE_SIZE, cache, r);
    let redraw = [iced::Event::Window(window::Event::RedrawRequested(
        std::time::Instant::now(),
    ))];
    let none = mouse::Cursor::Unavailable;
    let _ = ui.update(&redraw, none, r, &mut clipboard::Null, &mut Vec::new());
    // The canvases draw their own colours and the ground covers the window: neither the default
    // text colour nor the screenshot's clear colour shows (both the palette's ground).
    let ground = theme::palette().display_bg_mid;
    let style = Style { text_color: ground };
    ui.draw(r, &Theme::Dark, &style, none);
    let size = iced::Size::new(REFERENCE_SIZE.width as u32, REFERENCE_SIZE.height as u32);
    let shot = r.screenshot(size, 1.0, ground);
    (shot, ui.into_cache())
}

/// A fresh frame (empty cache).
fn fresh(r: &mut Renderer, input: (Display, Option<Spectra<'_>>)) -> Vec<u8> {
    frame(r, Cache::default(), input).0
}

/// The layout the frames are drawn on (the default display's ranges, the product regions).
fn layout() -> Layout {
    let d = Display::default();
    Layout::new(REFERENCE_SIZE, &Regions::PRODUCT, d.range, d.view)
        .with_analyzer_range(d.analyzer_range)
}

/// The level whose line [`build`] centres on window row `row`'s top edge (y = `row`: the
/// analyzer's y of the level is `row` − ½, [`y_of`] adds the half pixel), so the area under it
/// starts on that edge and the row above holds only the line's upper half.
fn level_on_edge(layout: &Layout, row: u32) -> f32 {
    let (y0, y90) = (layout.y_of_analyzer_db(0.0), layout.y_of_analyzer_db(-90.0));
    (-90.0 * (f64::from(row) - 0.5 - y0) / (y90 - y0)) as f32
}

/// Medium bins at 48 kHz: `low` below 1 kHz, `high` from it.
fn bins(low: f32, high: f32) -> Vec<f32> {
    let n = Resolution::Medium.bin_count();
    let bin_hz = f64::from(RATE) / (2 * (n - 1)) as f64;
    (0..n)
        .map(|i| {
            if (i as f64) * bin_hz < 1000.0 {
                low
            } else {
                high
            }
        })
        .collect()
}

fn spectra<'a>(pre: &'a [f32], post: &'a [f32], frame: u64) -> Spectra<'a> {
    Spectra {
        pre: Some(pre),
        post: Some(post),
        sample_rate: RATE,
        tilt_db_per_oct: 0.0,
        frame,
    }
}

type Px = (u32, u32);

fn px(img: &[u8], (x, y): Px) -> [f64; 3] {
    let i = ((y * REFERENCE_SIZE.width as u32 + x) * 4) as usize;
    [0, 1, 2].map(|c| f64::from(img[i + c]))
}

/// Window columns from `lo` to `hi` Hz (inclusive of both ends' columns).
fn columns_between(layout: &Layout, lo: f64, hi: f64) -> std::ops::RangeInclusive<u32> {
    let x = |hz: f64| layout.x_of_freq(hz).round() as u32;
    x(lo)..=x(hi)
}

/// Every pixel of `cols` × `rows` but the rows within 4 of the 0 dB line (a member of L5 – L9,
/// which the flag dims in its own way).
fn pixels(
    layout: &Layout,
    cols: std::ops::RangeInclusive<u32>,
    rows: std::ops::Range<u32>,
) -> Vec<Px> {
    let zero = layout.y_of_db(0.0);
    rows.filter(|&y| (f64::from(y) - zero).abs() > 4.0)
        .flat_map(|y| cols.clone().map(move |x| (x, y)))
        .collect()
}

/// The worst per-channel difference and the mean signed difference of `on` from the spectrum dim's
/// composite `OP_DIM · off + (1 − OP_DIM) · without` over `at`.
fn errors(on: &[u8], off: &[u8], without: &[u8], at: &[Px]) -> (f64, f64) {
    let (mut worst, mut sum) = (0.0_f64, 0.0);
    for &p in at {
        let (a, b, c) = (px(on, p), px(off, p), px(without, p));
        for ch in 0..3 {
            let d = a[ch] - (OP_DIM * b[ch] + (1.0 - OP_DIM) * c[ch]);
            worst = worst.max(d.abs());
            sum += d;
        }
    }
    (worst, sum / (3 * at.len()) as f64)
}

/// The spectra and the frames one mode's checks read: off and on with the spectra, on without.
struct Frames {
    off: Vec<u8>,
    on: Vec<u8>,
    without: Vec<u8>,
}

/// The [`Frames`] in `mode`'s palette, which stays this thread's ([`use_palette`]).
fn frames_in(mode: theme::Mode) -> Frames {
    use_palette(mode);
    let layout = layout();
    let pre = bins(
        level_on_edge(&layout, PRE_ROW),
        level_on_edge(&layout, PRE_ROW),
    );
    let post = bins(
        level_on_edge(&layout, POST_LOW_ROW),
        level_on_edge(&layout, POST_HIGH_ROW),
    );
    let s = spectra(&pre, &post, 1);
    let off = Display::default();
    let on = Display {
        bypassed: true,
        ..off
    };
    let mut r = renderer();
    let frames = Frames {
        off: fresh(&mut r, (off, Some(s))),
        on: fresh(&mut r, (on, Some(s))),
        without: fresh(&mut r, (on, None)),
    };
    if let Some(dir) = std::env::var_os("SAUCEEQ_H2_RENDERS") {
        let name = match mode {
            theme::Mode::Dark => "dark",
            theme::Mode::Light => "light",
        };
        let img = crate::scenes::render::Rendered {
            width: REFERENCE_SIZE.width as u32,
            height: REFERENCE_SIZE.height as u32,
            rgba: frames.on.clone(),
        };
        let png = crate::scenes::render::encode_png(&img).expect("png");
        let path = std::path::Path::new(&dir).join(format!("{name}-spectrum-bypassed-full.png"));
        crate::scenes::render::write_png(&path, &png).expect("write");
    }
    frames
}

/// With Bypass on, the spectrum dims — at
/// every probe pixel `bypassed = 0.38 · (the same spectra, Bypass off) + 0.62 · (the bypassed
/// frame without the spectrum)`, ± [`RENDER_TOLERANCE`] per channel, each set's mean within ±
/// [`MEAN_TOLERANCE`], in both modes. The spectra: pre flat with its line on row 300; post with
/// its line on row 500 under 1 kHz and on row 150 from 1 kHz. Probe sets, each a block of whole
/// pixels clear of the lines and the step:
/// - S1 only — the pre area alone (40 … 400 Hz, rows 303 … 496);
/// - S1a / S1b overlap — the post area over the pre area (40 … 400 Hz, rows 503 … 708; 3 … 15
///   kHz, rows 303 … 708), and the added region over both (3 … 15 kHz, rows 153 … 296);
/// - a trace over the ground — the row above each line's area (the post line's upper half on
///   row 149 at 3 … 15 kHz, the pre line's on row 299 at 40 … 400 Hz).
///
/// First, in each mode, [`one_area`]'s precondition: the ground is one colour.
///
/// The per-shape interim (each S1 shape at α × 0.38) gave the post area 0.38 · S1b over 0.38 ·
/// S1a: 0.2356 · (cut fill − ground) too light per channel; the test states that amount for the
/// palette and requires it ≥ 3 levels, so the overlap set tells the two forms apart.
#[test]
fn spectrum_dim() {
    let layout = layout();
    let bottom = layout.plot_bottom() as u32;
    let (lows, highs) = (
        columns_between(&layout, 40.0, 400.0),
        columns_between(&layout, 3000.0, 15000.0),
    );
    let sets: [(&str, Vec<Px>); 4] = [
        (
            "S1 only (the pre area alone)",
            pixels(&layout, lows.clone(), PRE_ROW + 3..POST_LOW_ROW - 3),
        ),
        (
            "S1a / S1b overlap (the post area over the pre area)",
            [
                pixels(&layout, lows.clone(), POST_LOW_ROW + 3..bottom - 3),
                pixels(&layout, highs.clone(), PRE_ROW + 3..bottom - 3),
            ]
            .concat(),
        ),
        (
            "the added region over both areas",
            pixels(&layout, highs.clone(), POST_HIGH_ROW + 3..PRE_ROW - 3),
        ),
        (
            "a trace over the ground (each line's upper half)",
            [
                pixels(&layout, highs, POST_HIGH_ROW - 1..POST_HIGH_ROW),
                pixels(&layout, lows, PRE_ROW - 1..PRE_ROW),
            ]
            .concat(),
        ),
    ];
    let _dark = Dark;
    for mode in [theme::Mode::Dark, theme::Mode::Light] {
        let f = frames_in(mode);
        let p = theme::palette();
        // [`one_area`]'s precondition: S1 lies on the ground alone, and the ground is one colour,
        // every stop `--c-plot` (`display_bg_mid`). A ground with a gradient would need each S1
        // shape filled with that gradient mixed the same way.
        for (at, c) in p.display_bg_stops {
            assert_eq!(c, p.display_bg_mid, "{mode:?}: the ground's stop at {at}");
        }
        for (what, at) in &sets {
            assert!(at.len() > 100, "{what}: {} probe pixels", at.len());
            let moved = at.iter().filter(|&&q| px(&f.off, q) != px(&f.without, q));
            assert!(
                moved.count() * 10 >= at.len() * 9,
                "{mode:?} {what}: the spectrum draws at the probes"
            );
            let (worst, mean) = errors(&f.on, &f.off, &f.without, at);
            eprintln!("{mode:?} {what}: worst {worst:.2}, mean {mean:+.3}");
            assert!(
                worst <= RENDER_TOLERANCE && mean.abs() <= MEAN_TOLERANCE,
                "{mode:?} {what}: worst {worst:.2}, mean {mean:+.3}"
            );
        }
        let (cut, ground) = (p.analyzer_twotone_cut_fill, p.display_bg_mid);
        let interim = [cut.r - ground.r, cut.g - ground.g, cut.b - ground.b]
            .map(|d| (OP_DIM * (1.0 - OP_DIM) * f64::from(d) * 255.0).abs())
            .into_iter()
            .fold(0.0, f64::max);
        eprintln!("{mode:?}: the per-shape interim's overlap error {interim:.2} levels");
        assert!(
            interim >= 3.0,
            "{mode:?}: the overlap tells the forms apart ({interim:.2} levels)"
        );
    }
}

/// The spectrum's twins flip with the flag on kept
/// caches — Bypass off, on, on, off with one spectrum, then a new spectrum frame arriving while
/// bypassed, off, and on again, all on one widget state: every frame equals a fresh frame of its
/// display and spectra, the flag's frame differs from the one before it, and the frame after off
/// is the first one bit for bit.
#[test]
fn twins_flip_on_kept_caches() {
    let layout = layout();
    let pre = bins(
        level_on_edge(&layout, PRE_ROW),
        level_on_edge(&layout, PRE_ROW),
    );
    let post = bins(
        level_on_edge(&layout, POST_LOW_ROW),
        level_on_edge(&layout, POST_HIGH_ROW),
    );
    let next = bins(
        level_on_edge(&layout, POST_HIGH_ROW),
        level_on_edge(&layout, POST_LOW_ROW),
    );
    let (one, two) = (spectra(&pre, &post, 1), spectra(&pre, &next, 2));
    let off = Display::default();
    let on = Display {
        bypassed: true,
        ..off
    };
    let steps = [
        (off, one),
        (on, one),
        (on, one),
        (off, one),
        (on, two),
        (off, two),
        (on, two),
    ];
    let _dark = Dark;
    for mode in [theme::Mode::Dark, theme::Mode::Light] {
        use_palette(mode);
        let mut r = renderer();
        let mut cache = Cache::default();
        let mut shots = Vec::new();
        for (i, &(d, s)) in steps.iter().enumerate() {
            let (shot, kept) = frame(&mut r, cache, (d, Some(s)));
            cache = kept;
            let want = fresh(&mut r, (d, Some(s)));
            assert!(shot == want, "{mode:?} step {i}: equals a fresh frame");
            shots.push(shot);
        }
        assert!(shots[1] != shots[0], "{mode:?}: the flag's frame dims");
        assert!(shots[2] == shots[1], "{mode:?}: and stays");
        assert!(shots[3] == shots[0], "{mode:?}: off, the first frame");
        assert!(
            shots[4] != shots[1],
            "{mode:?}: the new frame while bypassed"
        );
        assert!(shots[6] != shots[5], "{mode:?}: the flag's frame dims");
    }
}
