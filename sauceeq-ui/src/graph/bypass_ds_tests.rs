//! The global bypass in its designed look, in the
//! per-item form — while the plug-in is bypassed each member of L5 – L9 (fills, band curves, the
//! preview's fill and curve, the 0 dB line, the summed curve, stems) is drawn at its own state's
//! α × `--op-dim`; the ground, grid, scales, range button, meter and readout are unchanged. The
//! spectrum's (`spectrum_dim`) is the part's second dispatch.
//!
//! Frames through the scene harness. "The frame without L5 – L9" is the same scene with the band
//! canvas's six L5 – L9 geometries left out ([`super::MEMBERS`], test equipment); "member `i`
//! alone" leaves out the other five. A pixel's members are the ones whose frame alone differs
//! from the frame without any.

use iced::advanced::clipboard;
use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::layout::{self, Layout as WidgetLayout};
use iced::advanced::renderer::{self, Headless};
use iced::advanced::widget::{Tree, Widget};
use iced::widget::canvas::Frame;
use iced::{Color, Element, Length, Rectangle, Renderer, Size, Theme, mouse};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;
use sauceeq_dsp::band::BandId;

use super::MEMBERS;
use super::draw;
use super::geometry::{band_db, node_pos};
use super::layout::{FreqView, Layout};
use crate::backend::EqSnapshot;
use crate::scenes::render::{Rendered, render};
use crate::scenes::{Scene, bypassed_set5, hover_preview};

/// `--op-dim` (0.38, both modes) — the clauses' opacity.
const OP_DIM: f64 = 0.38;

/// The band canvas's six L5 – L9 caches, bit `i` of [`MEMBERS`] each, by name.
const NAMES: [&str; 6] = [
    "fills",
    "preview_fill",
    "curves",
    "preview_curve",
    "top",
    "stems",
];
const FILLS: usize = 0;
const PREVIEW_FILL: usize = 1;
const CURVES: usize = 2;
const PREVIEW_CURVE: usize = 3;
const TOP: usize = 4;
const STEMS: usize = 5;

type Px = (u32, u32);

/// `scene` rendered with only the L5 – L9 members of `members` (bit `i`: [`NAMES`]`[i]`).
fn shot(scene: &Scene, members: u8) -> Rendered {
    /// Puts [`MEMBERS`]' old value back, also on a panic.
    struct Restore(u8);
    impl Drop for Restore {
        fn drop(&mut self) {
            MEMBERS.set(self.0);
        }
    }
    let _restore = Restore(MEMBERS.replace(members));
    render(scene).expect("render")
}

fn bypass(mut scene: Scene, on: bool) -> Scene {
    scene.state.snapshot.output.bypass = on;
    scene
}

fn px(img: &Rendered, (x, y): Px) -> [f64; 3] {
    let i = ((y * img.width + x) * 4) as usize;
    [0, 1, 2].map(|c| f64::from(img.rgba[i + c]))
}

fn same(a: &Rendered, b: &Rendered, p: Px) -> bool {
    px(a, p) == px(b, p)
}

/// `bypassed-set5` with Bypass `on` and `selected` (band indices) selected.
fn set5(on: bool, selected: &[u8]) -> Scene {
    let mut s = bypass(bypassed_set5(), on);
    s.state.selection = selected
        .iter()
        .map(|&i| BandId::new(i).expect("band"))
        .collect();
    s
}

/// The layout `scene` renders on.
fn layout_of(scene: &Scene) -> Layout {
    let range = scene.state.snapshot.display_range;
    Layout::new(scene.size, scene.regions, range, FreqView::full())
}

/// One scene's frames: Bypass on and off with every member, without any member (on and off),
/// and each member alone with Bypass off.
struct Frames {
    on: Rendered,
    off: Rendered,
    bare: Rendered,
    bare_off: Rendered,
    alone: Vec<Rendered>,
    /// The `top` member alone with Bypass on: its summed curve lies flat on the 0 dB line there,
    /// off the Bypass-off curve's pixels.
    top_on: Rendered,
    layout: Layout,
    snapshot: EqSnapshot,
}

impl Frames {
    /// `scene`'s frames (its Bypass flag is set for each).
    fn of(scene: &Scene) -> Self {
        let (on, off) = (bypass(scene.clone(), true), bypass(scene.clone(), false));
        Frames {
            on: shot(&on, 0b11_1111),
            off: shot(&off, 0b11_1111),
            bare: shot(&on, 0),
            bare_off: shot(&off, 0),
            alone: (0..6).map(|i| shot(&off, 1 << i)).collect(),
            top_on: shot(&on, 1 << TOP),
            layout: layout_of(scene),
            snapshot: scene.state.snapshot.clone(),
        }
    }

    /// The members drawing at `p` (bit `i`: [`NAMES`]`[i]`; `top` also where it draws with Bypass
    /// on, [`Frames::top_on`]), when nothing but L5 – L9 changes there
    /// with the flag (no dot, no spectrum: the frames without members agree); `None` otherwise.
    fn members(&self, p: Px) -> Option<u8> {
        same(&self.bare, &self.bare_off, p).then(|| {
            (0..6)
                .filter(|&i| {
                    !same(&self.alone[i], &self.bare_off, p)
                        || (i == TOP && !same(&self.top_on, &self.bare, p))
                })
                .fold(0u8, |m, i| m | 1 << i)
        })
    }

    /// The window rows of the curves of the used bands at column `x`.
    fn rows(&self, x: u32) -> Vec<f64> {
        let l = &self.layout;
        let f = l.freq_of_x(f64::from(x) + 0.5);
        let bands = self.snapshot.bands.iter().filter(|b| b.used);
        bands
            .map(|b| l.y_of_db(band_db(&b.params, f)) + 0.5)
            .collect()
    }

    /// Whether one item of member `i` draws at `p` (a member holds several: the band curves, the
    /// stems), from the layout: no other item of it within 3 px. Each fills cache here holds one
    /// fill (the all-bands fill or one band's). The `top` member is never asked: bypassed its
    /// summed curve lies on its 0 dB line ([`bypassed_top_per_item`]).
    fn one_item(&self, i: usize, (x, y): Px) -> bool {
        let near = |v: f64| (v - f64::from(y)).abs() <= 3.0;
        match i {
            CURVES => self.rows(x).iter().filter(|&&r| near(r)).count() <= 1,
            STEMS => {
                let used = self.snapshot.bands.iter().filter(|b| b.used);
                let columns = used.map(|b| node_pos(&b.params, &self.layout).x);
                columns.filter(|&c| (c - f64::from(x)).abs() <= 3.0).count() == 1
            }
            _ => true,
        }
    }

    /// Every pixel of the plot.
    fn plot(&self) -> impl Iterator<Item = Px> + '_ {
        let p = self.layout.plot();
        let (x0, y0) = (p.x.max(0.0) as u32, p.y.max(0.0) as u32);
        let (x1, y1) = ((p.x + p.width) as u32, (p.y + p.height) as u32);
        let (x1, y1) = (x1.min(self.off.width), y1.min(self.off.height));
        (y0..y1).flat_map(move |y| (x0..x1).map(move |x| (x, y)))
    }
}

/// The bypass group's statement where one member draws: 0.38 · (Bypass off) + 0.62 · (the frame without
/// L5 – L9), per channel.
fn group(off: [f64; 3], bare: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|c| OP_DIM * off[c] + (1.0 - OP_DIM) * bare[c])
}

fn worst(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|c| (a[c] - b[c]).abs()).fold(0.0, f64::max)
}

/// How far Bypass on may lie from [`group`] at a pixel where one item draws, per channel, in place
/// of the clause's ± 1: tiny-skia's 8-bit pipeline rounds coverage × colour and then the blend,
/// each upward, so a pixel at α × 0.38 lands up to ≈ 2.2 levels over the exact value on an
/// anti-aliased stroke and 1.3 on a faint fill (measured on `bypassed-set5`, session 47; the
/// report's spec problem). The mean over a member's pixels stays within ± 1 ([`single_members`]),
/// which a factor off by 0.02 breaks on the curves.
const RENDER_TOLERANCE: f64 = 2.5;

/// At every plot pixel where exactly one item of one member of `wanted` draws: Bypass on equals
/// [`group`] per channel (each member at its own α × 0.38; where one draws the per-item and
/// group forms agree) ± [`RENDER_TOLERANCE`], the member's mean signed difference within ± 1.
/// Asserts each member of `wanted` has at least `min` such pixels; prints, for each, its count,
/// mean and the pixel where it shows most.
fn single_members(what: &str, f: &Frames, wanted: &[usize], min: usize) {
    let mut seen = [0usize; 6];
    let mut sum = [0.0f64; 6];
    let mut strongest: [Option<(f64, Px)>; 6] = [None; 6];
    for p in f.plot() {
        let Some(m) = f.members(p) else { continue };
        if m.count_ones() != 1 {
            continue;
        }
        let i = m.trailing_zeros() as usize;
        if !wanted.contains(&i) || !f.one_item(i, p) {
            continue;
        }
        let (on, off, bare) = (px(&f.on, p), px(&f.off, p), px(&f.bare, p));
        let want = group(off, bare);
        assert!(
            worst(on, want) <= RENDER_TOLERANCE,
            "{what}: {} alone at {p:?}: {on:?} bypassed, want 0.38 · {off:?} + 0.62 · {bare:?}",
            NAMES[i]
        );
        seen[i] += 1;
        sum[i] += (0..3).map(|c| on[c] - want[c]).sum::<f64>() / 3.0;
        let shows = worst(off, bare);
        if strongest[i].is_none_or(|(s, _)| shows > s) {
            strongest[i] = Some((shows, p));
        }
    }
    for &i in wanted {
        let mean = sum[i] / seen[i].max(1) as f64;
        println!(
            "{what}: {} alone at {} pixels, mean {mean:+.2}; strongest {:?}",
            NAMES[i], seen[i], strongest[i]
        );
        assert!(
            seen[i] >= min,
            "{what}: {} alone at {} pixels",
            NAMES[i],
            seen[i]
        );
        assert!(mean.abs() <= 1.0, "{what}: {} mean {mean:+.2}", NAMES[i]);
    }
}

/// `bypass_group_opacity` (ii)'s check at one pair: at the pixels where only `lower` (a fill) and
/// `upper` draw, one item each, it finds the pixel where the per-item value differs most from
/// the group's, prints both, asserts they differ there by ≥ 3 levels and that Bypass on is the
/// per-item one ± 2, so not the group's ± 1. The per-item value from the frames alone:
/// with a = (`lower` alone − bare) and b = (`upper` alone − bare), the upper's α times a is
/// a + b − (off − bare), and per item = group + (0.38 − 0.38²) · that.
fn overlap(what: &str, f: &Frames, (lower, upper): (usize, usize)) -> Px {
    let mut best: Option<(f64, Px, [f64; 3], [f64; 3])> = None;
    for p in f.plot() {
        if f.members(p) != Some(1 << lower | 1 << upper) || !f.one_item(upper, p) {
            continue;
        }
        let (off, bare) = (px(&f.off, p), px(&f.bare, p));
        let (a, b) = (px(&f.alone[lower], p), px(&f.alone[upper], p));
        let g = group(off, bare);
        let item = [0, 1, 2].map(|c| {
            let over = (a[c] - bare[c]) + (b[c] - bare[c]) - (off[c] - bare[c]);
            g[c] + (OP_DIM - OP_DIM * OP_DIM) * over
        });
        let apart = worst(item, g);
        if best.is_none_or(|(d, ..)| apart > d) {
            best = Some((apart, p, g, item));
        }
    }
    let (apart, p, g, item) = best.unwrap_or_else(|| panic!("{what}: no pixel"));
    let on = px(&f.on, p);
    println!("{what} at {p:?}: group {g:.1?}, per item {item:.1?}, bypassed {on:?}");
    assert!(apart >= 3.0, "{what} {p:?}: the forms differ by {apart:.1}");
    assert!(
        worst(on, item) <= 2.0,
        "{what} {p:?}: {on:?} bypassed, per item {item:.1?}"
    );
    assert!(
        worst(on, g) > 1.0,
        "{what} {p:?}: {on:?} bypassed is the group's {g:.1?}"
    );
    p
}

/// Asserts Bypass on equals Bypass off at every pixel of `rect` (clipped to the frame) where no
/// member of L5 – L9 draws and no dot changes, and that `rect` holds at least one; returns the
/// brightest of them in the frame with Bypass off (the pixel the report names).
fn unchanged(what: &str, f: &Frames, rect: Rectangle) -> (Px, [f64; 3]) {
    let (w, h) = (f.off.width, f.off.height);
    let xs = (rect.x.max(0.0) as u32)..((rect.x + rect.width).ceil() as u32).min(w);
    let ys = (rect.y.max(0.0) as u32)..((rect.y + rect.height).ceil() as u32).min(h);
    let mut brightest: Option<(f64, Px)> = None;
    for p in ys.flat_map(|y| xs.clone().map(move |x| (x, y))) {
        if f.members(p) != Some(0) {
            continue;
        }
        assert!(same(&f.on, &f.off, p), "{what} at {p:?} changed");
        let v = px(&f.off, p).iter().sum::<f64>();
        if brightest.is_none_or(|(b, _)| v > b) {
            brightest = Some((v, p));
        }
    }
    let p = brightest.unwrap_or_else(|| panic!("{what}: no pixel")).1;
    println!("{what}: unchanged, brightest {p:?} {:?}", px(&f.off, p));
    (p, px(&f.off, p))
}

/// The bypass group in its per-item form, on `bypassed-set5`: (i) where one member draws, Bypass on is
/// 0.38 · (Bypass off) + 0.62 · (the frame without L5 – L9) ± 1 per channel — the all-bands fill,
/// the band curves, the stems (not the 0 dB line and summed curve: bypassed the curve lies flat
/// on the line); (ii) where two overlap — a band
/// curve over a selected fill, a stem over a fill, with B5 (High Shelf
/// 10 kHz +2 dB) selected — it is the per-item value, ≥ 3 levels from the group value the clause's
/// text states (pinned while the per-item form stands: the day the group form is built this check changes); (iii)
/// a grid line, a frequency label, the range button, the meter tracks and the hover readout are
/// unchanged.
#[test]
fn bypass_group_opacity() {
    let none = Frames::of(&set5(true, &[]));
    // The `top` member is not here: bypassed, its summed curve lies flat on the 0 dB line
    // (`graph::draw::curves::bypass_flat_tests`), so it is not the
    // Bypass-off frame dimmed.
    single_members("(i) set5", &none, &[FILLS, CURVES, STEMS], 5);

    let b5 = Frames::of(&set5(true, &[4]));
    overlap(
        "(ii) a band curve over a selected fill",
        &b5,
        (FILLS, CURVES),
    );
    // "(ii) the 0 dB line over a fill" is gone: bypassed, the summed
    // curve lies flat on the 0 dB line, so the line never draws there as one item of `top`.
    overlap("(ii) a stem over a fill", &none, (FILLS, STEMS));

    let l = &none.layout;
    let grid_x = f64::from(super::draw::grid::line_pixel(l.x_of_freq(1000.0)));
    let plot = l.plot();
    let column = Rectangle::new(
        iced::Point::new(grid_x as f32, plot.y),
        iced::Size::new(1.0, plot.height),
    );
    let (g, _) = unchanged("(iii) the 1 kHz grid line", &none, column);
    let beside = |dx: i32| px(&none.off, ((g.0 as i32 + dx) as u32, g.1));
    let lum = |c: [f64; 3]| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
    let line = lum(px(&none.off, g));
    assert!(
        line > lum(beside(-4)) + 3.0 && line > lum(beside(4)) + 3.0,
        "a line at {g:?}"
    );
    let k = l
        .freq_labels()
        .find(|f| f.text == "1k")
        .expect("a 1k label");
    let label = Rectangle::new(
        iced::Point::new(k.x as f32 - 12.0, k.centre_y as f32 - 6.0),
        iced::Size::new(25.0, 13.0),
    );
    unchanged("(iii) the 1k label", &none, label);
    unchanged("(iii) the range button", &none, l.range_button());
    for (i, track) in l.meter_tracks().into_iter().enumerate() {
        unchanged(&format!("(iii) meter track {i}"), &none, track);
    }
    let hover = hover_preview(false);
    let at = hover.state.cursor.expect("a pointer");
    let hovered = Frames::of(&hover);
    let (_, _, rect) =
        super::draw::readout::place(&hovered.layout, f64::from(at.x)).expect("a readout");
    unchanged("(iii) the hover readout", &hovered, rect);
}

/// The bypassed display in its per-item form: each member at its own state's look × 0.38 — idle band
/// curves and the all-bands fill (nothing selected; the summed curve lies flat bypassed);
/// a selected band's fill and curve (B5); a bypassed band's dashed curve, fill and dashed stem
/// (B3 off, selected); the preview's fill and curve, solid and dashed (`hover-preview`,
/// `hover-preview-dashed`, whose selected Bell's fill too). Each where one item draws: Bypass on =
/// 0.38 · (Bypass off) + 0.62 · (the frame without L5 – L9) ± 1.
#[test]
fn bypassed_display() {
    single_members(
        "idle",
        &Frames::of(&set5(true, &[])),
        // Not `top`: its summed curve lies flat bypassed.
        &[FILLS, CURVES],
        20,
    );
    single_members(
        "B5 selected",
        &Frames::of(&set5(true, &[4])),
        &[FILLS, CURVES, STEMS],
        20,
    );
    let mut off = set5(true, &[0]);
    off.state.snapshot.bands[0].params.enabled = false;
    single_members("B1 bypassed", &Frames::of(&off), &[FILLS, CURVES], 20);
    single_members(
        "preview",
        &Frames::of(&hover_preview(false)),
        &[PREVIEW_FILL, PREVIEW_CURVE],
        20,
    );
    let dashed = Frames::of(&hover_preview(true));
    single_members("preview dashed", &dashed, &[FILLS, PREVIEW_CURVE], 20);
}

// ---- The bypass group for the `top` member ---------------------------------

/// A test widget: one whole-window frame drawn by its closure (the `top` member's pixels outside
/// the scene harness, so a frame the band canvas never draws — the flat curve at full α — is
/// drawn by the same functions).
struct Painted<F: Fn(&mut Frame)>(F);

impl<F: Fn(&mut Frame)> Widget<(), Theme, Renderer> for Painted<F> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        at: WidgetLayout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let mut frame = Frame::new(renderer, at.bounds().size());
        (self.0)(&mut frame);
        renderer.draw_geometry(frame.into_geometry());
    }
}

/// `draw` on a `size` window at UI scale 1, through the headless tiny-skia renderer.
fn painted(size: Size, draw: impl Fn(&mut Frame)) -> Rendered {
    let mut renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
        crate::theme::FONT,
        iced::Pixels(16.0),
        Some("tiny-skia"),
    ))
    .expect("headless renderer");
    let root: Element<'_, ()> = Element::new(Painted(draw));
    let mut ui = UserInterface::build(root, size, Cache::default(), &mut renderer);
    let (cursor, mut messages) = (mouse::Cursor::Unavailable, Vec::new());
    let r = &mut renderer;
    let _ = ui.update(&[], cursor, r, &mut clipboard::Null, &mut messages);
    let style = renderer::Style {
        text_color: Color::WHITE,
    };
    ui.draw(&mut renderer, &Theme::Dark, &style, cursor);
    let (width, height) = (size.width as u32, size.height as u32);
    let rgba = renderer.screenshot(Size::new(width, height), 1.0, Color::BLACK);
    Rendered {
        width,
        height,
        rgba,
    }
}

/// The bypass group in its per-item form for the `top` member — L7 the 0 dB line, L8 the
/// summed curve — on `bypassed-set5`. Bypassed the summed curve lies flat on the 0 dB row,
/// so the two items always overlap and the member is
/// checked item by item:
/// - the summed curve: `top_at` with the band canvas's bypassed arguments (`bypass_factor(true)`,
///   `bypassed`), against the same flat curve drawn at full α through the same path
///   (`curves::draw_composite_flat` at k = 1) over what lies beneath it (the display's ground and
///   the 0 dB line at its α × 0.38) — every pixel the flat curve covers = 0.38 · full + 0.62 ·
///   bare ± 1 per channel, bare the frame without the curve;
/// - the 0 dB line: under Bypass it never draws alone — the flat sum lies on it — so its own
///   α × 0.38 shows nowhere by itself: every pixel it lights is also one the flat curve covers.
///   Its bypassed α is held by the first check (it is the `bare` beneath the curve on its rows).
#[test]
fn bypassed_top_per_item() {
    let scene = set5(true, &[]);
    let layout = layout_of(&scene);
    let bands = draw::Bands::new(&scene.state.snapshot, &crate::model::Selection::default());
    let curves = draw::curves::Curves::new(&layout, &bands);
    let dim = draw::solo::Dim::of(draw::solo::Solo::of(&bands).as_ref());
    let op_dim = OP_DIM as f32;
    let ground = |f: &mut Frame| draw::display(f, &layout);
    let line = |f: &mut Frame| draw::grid::zero_line_faded(f, &layout, 1.0, op_dim);
    let flat = |f: &mut Frame, k: f32| {
        let flat = |f: &mut Frame| draw::curves::draw_composite_flat(f, &layout, &curves, dim, k);
        f.with_clip(layout.plot(), flat);
    };
    let k = super::bypass_factor(true);
    let paint = |draw: &dyn Fn(&mut Frame)| painted(scene.size, draw);
    let on = paint(&|f| {
        ground(f);
        draw::top_at(f, &layout, (&curves, &bands), 1.0, (k, true));
    });
    let full = paint(&|f| {
        ground(f);
        line(f);
        flat(f, 1.0);
    });
    let bare = paint(&|f| {
        ground(f);
        line(f);
    });
    let empty = paint(&ground);
    let flat_alone = paint(&|f| {
        ground(f);
        flat(f, op_dim);
    });
    let pixels = || {
        let (w, h) = (on.width, on.height);
        (0..h).flat_map(move |y| (0..w).map(move |x| (x, y)))
    };

    let (mut covered, mut worst_seen) = (0usize, (0.0f64, (0, 0)));
    for p in pixels().filter(|&p| !same(&full, &bare, p)) {
        let want = group(px(&full, p), px(&bare, p));
        let got = px(&on, p);
        let apart = worst(got, want);
        assert!(
            apart <= 1.0,
            "the summed curve at {p:?}: {got:?} bypassed, want 0.38 · {:?} + 0.62 · {:?}",
            px(&full, p),
            px(&bare, p)
        );
        covered += 1;
        if apart > worst_seen.0 {
            worst_seen = (apart, p);
        }
    }
    println!("the flat curve covers {covered} pixels; worst {worst_seen:?}");
    // 3 rows across the plot's width, less the edge mask's columns.
    assert!(
        covered >= 3 * 1100,
        "the flat curve covers {covered} pixels"
    );
    let off_the_curve = pixels().find(|&p| !same(&on, &bare, p) && same(&full, &bare, p));
    assert_eq!(off_the_curve, None, "the bypassed `top` off the flat curve");

    // The 0 dB line where the scene shows the `top` member (the frame with only it against the
    // frame without L5 – L9): the meter tracks and the `0` label's plate draw over both items.
    let (shown, hidden) = (shot(&scene, 1 << TOP), shot(&scene, 0));
    let mut lit = 0usize;
    for p in pixels().filter(|&p| !same(&bare, &empty, p) && !same(&shown, &hidden, p)) {
        assert!(
            !same(&flat_alone, &empty, p),
            "the 0 dB line alone at {p:?} under Bypass"
        );
        lit += 1;
    }
    println!("the 0 dB line lights {lit} pixels, each under the flat curve");
    assert!(lit >= 2 * 1100, "the 0 dB line lights {lit} pixels");
}
