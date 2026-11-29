//! The plugin window's renderer blends translucent layers like the
//! headless harness.
//!
//! The window draws with iced's wgpu renderer; every α in the theme is tuned and audited on
//! tiny-skia renders, which blend sRGB-coded values. With gamma correction on (iced built
//! without `web-colors`) wgpu blends in linear light and the same α looks about twice as
//! bright. These tests draw
//! through wgpu with no window — iced_wgpu's `renderer::Headless` path: an adapter requested
//! with no surface, an offscreen texture, MSAA ×4 as in the editor — and compare with the
//! tiny-skia render of the same tree.
//!
//! Needs a GPU adapter: without one each test prints `SKIPPED: …` to stderr and passes
//! (`-- --nocapture` shows it). Run all of them with
//! `cargo test -p sauceeq-ui --features render --test wgpu_blend -- --include-ignored --nocapture`.
//!
//! Which run where:
//! - [`white_alpha_patch_blends_like_the_audited_render`] runs in the default
//!   `cargo test -p sauceeq-ui --features render` (so in `cargo xtask verify`): it is the
//!   end-to-end guard on what `web-colors` delivers, takes ≈ 0.2 s, and gave the same pixels on
//!   every run on this machine (AMD RX 7900 XT, Mesa 26.2.6 RADV, Vulkan);
//! - the two `#[ignore]`d tests FAIL today on one cause outside this crate: iced_wgpu 0.14.0
//!   interpolates gradient stops with `smoothstep` (`shader/triangle/gradient.wgsl:74`,
//!   `shader/quad/gradient.wgsl:115`), tiny-skia linearly, so every gradient layer (band, warm,
//!   cut and analyzer fills, the display background) sits up to ≈ 10 % of its stop-to-stop
//!   change off the harness between stops. They are the failing tests for that fix.
#![cfg(feature = "render")]

use iced::widget::canvas::{self, Frame, Geometry, gradient::Linear};
use iced::widget::{Space, container, row};
use iced::{Color, Element, Point, Rectangle, Renderer, Size, Theme, mouse};

use sauceeq_ui::scenes::render::{self, Backend, Error, Rendered};
use sauceeq_ui::{scenes, theme};

/// What the probes of [`scene_probes`] sit on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layer {
    /// A layer drawn with α < 1 over the display: wgpu must match tiny-skia within
    /// [`TRANSLUCENT_TOLERANCE`].
    Translucent,
    /// Fully opaque paint: within [`OPAQUE_TOLERANCE`].
    Opaque,
}

/// One compared pixel (physical px, scale 1.0 scenes).
struct Probe {
    scene: &'static str,
    what: &'static str,
    x: u32,
    y: u32,
    layer: Layer,
}

/// Per-channel tolerance on translucent probes ("within ± 2").
const TRANSLUCENT_TOLERANCE: i16 = 2;
/// Per-channel tolerance on opaque probes (item 3b: "within ± 1").
const OPAQUE_TOLERANCE: i16 = 1;
/// A translucent probe must sit at least this far (luma) over the display background of its
/// row in the tiny-skia render, or a layout change has moved it off its layer.
const MIN_LAYER_CONTRAST: f32 = 5.0;

/// Positions picked on the scene renders (`analyzer-pink`,
/// `bell-1k-plus6-selected` at 1187×712 @ 1.0): fill interiors away from edges and grid
/// lines; the post line where a steep segment of the high-frequency zig-zag covers whole
/// pixels; opaque paint well inside its shape.
const PROBES: [Probe; 6] = [
    Probe {
        scene: "analyzer-pink",
        what: "analyzer pre+post fill",
        x: 300,
        y: 400,
        layer: Layer::Translucent,
    },
    Probe {
        scene: "bell-1k-plus6-selected",
        what: "selected-band fill",
        x: 620,
        y: 250,
        layer: Layer::Translucent,
    },
    Probe {
        scene: "analyzer-pink",
        what: "post line",
        x: 740,
        y: 228,
        layer: Layer::Translucent,
    },
    Probe {
        scene: "analyzer-pink",
        what: "display background",
        x: 60,
        y: 120,
        layer: Layer::Opaque,
    },
    Probe {
        scene: "bell-1k-plus6-selected",
        what: "band node centre",
        x: 664,
        y: 164,
        layer: Layer::Opaque,
    },
    Probe {
        scene: "bell-1k-plus6-selected",
        what: "panel body",
        x: 700,
        y: 600,
        layer: Layer::Opaque,
    },
];

/// `Some(wgpu render)`, or `None` after printing why the GPU half is skipped.
fn wgpu_or_skip(what: &str, render: Result<Rendered, Error>) -> Option<Rendered> {
    match render {
        Ok(rendered) => Some(rendered),
        Err(Error::NoRenderer(Backend::Wgpu)) => {
            eprintln!(
                "SKIPPED {what}: iced_wgpu found no adapter/device on this machine \
                 (renderer::Headless::new returned None); the window-blend proof needs a GPU"
            );
            None
        }
        Err(e) => panic!("{what}: wgpu render failed: {e}"),
    }
}

fn rgb(r: &Rendered, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * r.width + x) * 4) as usize;
    [r.rgba[i], r.rgba[i + 1], r.rgba[i + 2]]
}

fn luma([r, g, b]: [u8; 3]) -> f32 {
    0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b)
}

/// Largest per-channel |a − b|.
fn max_diff(a: [u8; 3], b: [u8; 3]) -> i16 {
    (0..3)
        .map(|c| (i16::from(a[c]) - i16::from(b[c])).abs())
        .max()
        .unwrap_or(0)
}

#[test]
#[ignore = "FAILS until iced_wgpu interpolates gradient stops linearly: the selected-band fill \
            probe is a gradient (wgpu smoothstep, tiny-skia linear), Δ 4 > 2; module docs"]
fn scene_probes_match_the_harness() {
    let mut table = Vec::new();
    let mut failures = Vec::new();
    for id in ["analyzer-pink", "bell-1k-plus6-selected"] {
        let scene = scenes::by_id(id).expect("scene registered");
        let tiny = render::render(&scene).expect("tiny-skia render");
        let Some(gpu) = wgpu_or_skip(id, render::render_with(&scene, Backend::Wgpu)) else {
            return;
        };
        assert_eq!((gpu.width, gpu.height), (tiny.width, tiny.height), "{id}");
        for p in PROBES.iter().filter(|p| p.scene == id) {
            let (t, g) = (rgb(&tiny, p.x, p.y), rgb(&gpu, p.x, p.y));
            let d = max_diff(t, g);
            let tolerance = match p.layer {
                Layer::Translucent => TRANSLUCENT_TOLERANCE,
                Layer::Opaque => OPAQUE_TOLERANCE,
            };
            table.push(format!(
                "{:<24} {:<22} ({:>4},{:>3})  tiny-skia {:>3?}  wgpu {:>3?}  max|Δ| {d}",
                p.scene, p.what, p.x, p.y, t, g
            ));
            if p.layer == Layer::Translucent {
                let bg = theme::display_bg_at(p.y as f32 / tiny.height as f32).into_rgba8();
                let contrast = luma(t) - luma([bg[0], bg[1], bg[2]]);
                assert!(
                    contrast.abs() >= MIN_LAYER_CONTRAST,
                    "{} probe ({}, {}) is {contrast:.1} L over the background: off its layer, \
                     re-pick it",
                    p.what,
                    p.x,
                    p.y
                );
            }
            if d > tolerance {
                failures.push(format!("{} (Δ {d} > {tolerance})", p.what));
            }
        }
    }
    println!("{}", table.join("\n"));
    assert!(
        failures.is_empty(),
        "wgpu differs from the harness at: {}\n{}",
        failures.join(", "),
        table.join("\n")
    );
}

/// White at this α over [`PATCH_BG`] is the measured case.
const PATCH_ALPHA: f32 = 0.14;
/// The analyzer's background in the audit's measurement, (23, 29, 35).
const PATCH_BG: Color = Color::from_rgb(23.0 / 255.0, 29.0 / 255.0, 35.0 / 255.0);
/// Measured: the harness drew white α 0.14 over (23,29,35) as (55,60,65); the live
/// window as (107,108,109) (the linear-light model gives (107,108,110)).
const HARNESS_PATCH: [u8; 3] = [55, 60, 65];
/// Patch edge in logical px.
const PATCH: f32 = 32.0;

/// A canvas filled edge to edge with white at [`PATCH_ALPHA`], as a solid colour (iced's
/// solid mesh pipeline) or as a two-stop gradient of that colour (the gradient pipeline the
/// analyzer and band fills use).
struct Patch {
    gradient: bool,
}

impl<Message> canvas::Program<Message> for Patch {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let white = Color {
            a: PATCH_ALPHA,
            ..Color::WHITE
        };
        let mut frame = Frame::new(renderer, bounds.size());
        if self.gradient {
            let fill = Linear::new(Point::ORIGIN, Point::new(0.0, bounds.height))
                .add_stop(0.0, white)
                .add_stop(1.0, white);
            frame.fill_rectangle(Point::ORIGIN, bounds.size(), fill);
        } else {
            frame.fill_rectangle(Point::ORIGIN, bounds.size(), white);
        }
        vec![frame.into_geometry()]
    }
}

/// Three white α 0.14 patches over [`PATCH_BG`]: a container background (quad pipeline), a
/// solid canvas fill and a gradient canvas fill (mesh pipelines).
fn patches() -> Element<'static, ()> {
    let quad = container(Space::new().width(PATCH).height(PATCH)).style(|_| container::Style {
        background: Some(
            Color {
                a: PATCH_ALPHA,
                ..Color::WHITE
            }
            .into(),
        ),
        ..container::Style::default()
    });
    let solid = canvas::Canvas::new(Patch { gradient: false })
        .width(PATCH)
        .height(PATCH);
    let gradient = canvas::Canvas::new(Patch { gradient: true })
        .width(PATCH)
        .height(PATCH);
    container(row![quad, solid, gradient])
        .style(|_| container::Style {
            background: Some(PATCH_BG.into()),
            ..container::Style::default()
        })
        .into()
}

#[test]
fn white_alpha_patch_blends_like_the_audited_render() {
    let size = Size::new(3.0 * PATCH, PATCH);
    let tiny =
        render::render_element(patches(), size, 1.0, Backend::TinySkia).expect("tiny-skia render");
    let render = render::render_element(patches(), size, 1.0, Backend::Wgpu);
    let Some(gpu) = wgpu_or_skip("α patches", render) else {
        return;
    };
    let mut rows = Vec::new();
    let mut failures = Vec::new();
    for (i, what) in ["quad", "solid mesh", "gradient mesh"]
        .into_iter()
        .enumerate()
    {
        let (x, y) = ((i as f32 + 0.5) * PATCH, 0.5 * PATCH);
        let (t, g) = (
            rgb(&tiny, x as u32, y as u32),
            rgb(&gpu, x as u32, y as u32),
        );
        rows.push(format!(
            "{what:<14} tiny-skia {t:>3?}  wgpu {g:>3?}  audit render {HARNESS_PATCH:?}"
        ));
        for (renderer, px) in [("tiny-skia", t), ("wgpu", g)] {
            if max_diff(px, HARNESS_PATCH) > OPAQUE_TOLERANCE {
                failures.push(format!("{renderer} {what} {px:?}"));
            }
        }
    }
    println!("{}", rows.join("\n"));
    assert!(
        failures.is_empty(),
        "white α {PATCH_ALPHA} over (23,29,35) must read {HARNESS_PATCH:?} ± \
         {OPAQUE_TOLERANCE}: {}\n{}",
        failures.join(", "),
        rows.join("\n")
    );
}

/// α of the ramp's bottom stop (its top stop is α 0), white over [`PATCH_BG`]: large enough that
/// the two interpolations differ by ≈ 11 levels at the ramp's 21 % row.
const RAMP_ALPHA: f32 = 0.5;
/// Ramp height in logical px (one row per 1 % of the gradient).
const RAMP_H: f32 = 100.0;
/// Sampled rows: the two rows where smoothstep and linear interpolation differ most
/// (t = 0.5 ∓ 1 / (2√3) ≈ 0.211 and 0.789), the midpoint where they agree, and two rows near
/// the stops.
const RAMP_ROWS: [u32; 5] = [10, 21, 50, 79, 90];

/// A canvas filled with a vertical two-stop gradient, white α 0 at the top to white
/// [`RAMP_ALPHA`] at the bottom.
struct Ramp;

impl<Message> canvas::Program<Message> for Ramp {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let fill = Linear::new(Point::ORIGIN, Point::new(0.0, bounds.height))
            .add_stop(
                0.0,
                Color {
                    a: 0.0,
                    ..Color::WHITE
                },
            )
            .add_stop(
                1.0,
                Color {
                    a: RAMP_ALPHA,
                    ..Color::WHITE
                },
            );
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), fill);
        vec![frame.into_geometry()]
    }
}

/// White at α `a` over [`PATCH_BG`], blended on sRGB-coded values (the harness's blending, and
/// the window's once gamma correction is off), rounded per channel.
fn over_bg(a: f64) -> [u8; 3] {
    let bg = PATCH_BG.into_rgba8();
    [0, 1, 2].map(|c| {
        let b = f64::from(bg[c]);
        (b + a * (255.0 - b)).round() as u8
    })
}

#[test]
#[ignore = "FAILS until iced_wgpu interpolates gradient stops linearly (wgpu smoothstep, \
            tiny-skia linear: Δ ≈ 11 levels at the 21 % row); module docs"]
fn gradient_stops_interpolate_like_the_harness() {
    let root = || {
        container(canvas::Canvas::new(Ramp).width(PATCH).height(RAMP_H))
            .style(|_| container::Style {
                background: Some(PATCH_BG.into()),
                ..container::Style::default()
            })
            .into()
    };
    let size = Size::new(PATCH, RAMP_H);
    let tiny = render::render_element::<()>(root(), size, 1.0, Backend::TinySkia)
        .expect("tiny-skia render");
    let render = render::render_element::<()>(root(), size, 1.0, Backend::Wgpu);
    let Some(gpu) = wgpu_or_skip("gradient ramp", render) else {
        return;
    };
    let alpha = f64::from(RAMP_ALPHA);
    let mut rows = Vec::new();
    let mut failures = Vec::new();
    for y in RAMP_ROWS {
        // The gradient is evaluated at the pixel centre.
        let t = (f64::from(y) + 0.5) / f64::from(RAMP_H);
        let smooth = t * t * (3.0 - 2.0 * t);
        let (linear_model, smooth_model) = (over_bg(alpha * t), over_bg(alpha * smooth));
        let x = (PATCH / 2.0) as u32;
        let (t_px, g_px) = (rgb(&tiny, x, y), rgb(&gpu, x, y));
        rows.push(format!(
            "row {y:>2} (t {t:.3})  linear model {linear_model:>3?}  smoothstep model \
             {smooth_model:>3?}  tiny-skia {t_px:>3?}  wgpu {g_px:>3?}  |wgpu − smoothstep| {}",
            max_diff(g_px, smooth_model)
        ));
        assert!(
            max_diff(t_px, linear_model) <= OPAQUE_TOLERANCE,
            "the harness no longer interpolates linearly at row {y}: {t_px:?} vs \
             {linear_model:?}"
        );
        let d = max_diff(g_px, t_px);
        if d > TRANSLUCENT_TOLERANCE {
            failures.push(format!("row {y} (Δ {d} > {TRANSLUCENT_TOLERANCE})"));
        }
    }
    println!("{}", rows.join("\n"));
    assert!(
        failures.is_empty(),
        "wgpu gradient differs from the harness at: {}\n{}",
        failures.join(", "),
        rows.join("\n")
    );
}
