//! Headless rasteriser for [`Scene`]s (feature `render`).
//!
//! Mechanism: the same one `iced_test::Simulator::snapshot` uses — build an
//! `iced_runtime::UserInterface` from the scene's root element, draw it with
//! the headless `iced_renderer::Renderer`, and read the pixels back through
//! `iced::advanced::renderer::Headless::screenshot`. The `Simulator` itself is
//! not used because its `snapshot()` hard-codes a scale factor of 2.0, while a
//! scene must come out at its own logical size and scale (1187×712 at 1.0 for
//! the reference window).
//!
//! Determinism choices (all explicit so a golden-image test can rely on them):
//! - backend forced to `tiny-skia` for [`render`] (CPU rasteriser; `wgpu` output
//!   would depend on the GPU driver). [`render_with`]`(…, `[`Backend::Wgpu`]`)`
//!   draws the same tree through iced's wgpu renderer into an offscreen texture
//!   (no window, no surface) to compare the plugin window's blending with the
//!   harness; it never feeds a
//!   scene PNG or `HASHES`;
//! - default font SauceEQ's embedded Nunito 750 ([`theme::FONT`]), installed by
//!   [`theme::load_fonts`] before the renderer is built; it also makes the
//!   generic sans-serif family (`Font::DEFAULT`, canvas `Text`) Nunito 750, so
//!   glyph shapes do not depend on the system font set;
//! - `UserInterface` built fresh per render, so no cache state leaks between
//!   scenes;
//! - the screenshot is taken while that `UserInterface` is alive: iced
//!   `text` / `text_input` glyphs reach the renderer as weak references to
//!   paragraphs owned by the widget tree (iced_tiny_skia 0.14.1 `text.rs`
//!   skips one it cannot upgrade), so rasterising after dropping the UI
//!   loses them;
//! - PNG written as 8-bit RGBA, no interlace, fixed filter/compression.
//!
//! Scene widgets must take time from scene state, never from the
//! `RedrawRequested(Instant)` this harness passes (it carries the wall clock),
//! or renders stop being deterministic.
//!
//! What is rendered is [`SauceApp::view`](crate::app::SauceApp::view) of the
//! app [`Scene::app`] builds, or, for a widget scene, its [`Scene::demo`]
//! element; the harness has no view function of its own.

use std::fmt;
use std::fs;
use std::io;
use std::path::Path;
use std::time::Instant;

use iced::advanced::clipboard;
use iced::advanced::renderer::{Headless, Style};
use iced::mouse;
use iced::theme::Base;
use iced::{Event, Font, Pixels, Point, Renderer, Size, Theme, window};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;

use super::{Demo, Scene, bar_states};
use crate::theme;

/// The rasteriser a scene is drawn with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    /// iced's CPU rasteriser: the harness, every scene PNG and `HASHES`.
    TinySkia,
    /// iced's wgpu renderer through its headless path (`iced_wgpu` `renderer::Headless`:
    /// adapter with no compatible surface, offscreen texture, MSAA ×4, read back): the
    /// renderer, blending and antialiasing of the plugin window, with no window. Output
    /// depends on the GPU and driver.
    Wgpu,
}

impl Backend {
    /// The name iced's [`Headless::new`] and [`Headless::name`] use.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::TinySkia => "tiny-skia",
            Self::Wgpu => "wgpu",
        }
    }
}
/// Default font family; see the module docs.
const DEFAULT_FONT: Font = theme::FONT;
/// iced's default text size; widgets that set their own size are unaffected.
const DEFAULT_TEXT_SIZE: Pixels = Pixels(16.0);

/// A rendered scene: tightly packed 8-bit RGBA, row-major, `width × height` physical px.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendered {
    /// Physical width in px.
    pub width: u32,
    /// Physical height in px.
    pub height: u32,
    /// RGBA bytes, `width * height * 4` long.
    pub rgba: Vec<u8>,
}

/// Why a render or a PNG write failed.
#[derive(Debug)]
pub enum Error {
    /// The scene definition is invalid ([`Scene::check`]).
    InvalidScene(String),
    /// No headless renderer could be created for this backend (for [`Backend::Wgpu`]:
    /// no usable GPU adapter or device).
    NoRenderer(Backend),
    /// The renderer returned a buffer of the wrong length.
    BadBufferLength {
        /// Bytes expected (`width * height * 4`).
        expected: usize,
        /// Bytes received.
        got: usize,
    },
    /// PNG encoding failed.
    Png(png::EncodingError),
    /// Filesystem failure.
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidScene(msg) => write!(f, "invalid scene: {msg}"),
            Self::NoRenderer(backend) => write!(
                f,
                "could not create the headless `{}` renderer",
                backend.name()
            ),
            Self::BadBufferLength { expected, got } => {
                write!(f, "renderer returned {got} bytes, expected {expected}")
            }
            Self::Png(e) => write!(f, "PNG encoding failed: {e}"),
            Self::Io(e) => write!(f, "I/O error: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<png::EncodingError> for Error {
    fn from(e: png::EncodingError) -> Self {
        Self::Png(e)
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// The iced theme every scene is drawn with. Placeholder until the theme task
/// supplies SauceEQ's own `Theme::custom`; the canvas paints its own
/// background, so only widget chrome outside the graph would show this.
fn theme() -> Theme {
    Theme::Dark
}

/// Rasterises `scene` at `scene.size × scene.scale` physical pixels with the
/// harness backend ([`Backend::TinySkia`]).
/// Refuses a scene that fails [`Scene::check`].
pub fn render(scene: &Scene) -> Result<Rendered, Error> {
    render_with(scene, Backend::TinySkia)
}

/// [`render`] through `backend`. [`Error::NoRenderer`] when iced cannot create a
/// headless renderer for it (for [`Backend::Wgpu`]: no GPU adapter or device).
/// The dark mode, whatever was rendered before ([`render_in`]).
pub fn render_with(scene: &Scene, backend: Backend) -> Result<Rendered, Error> {
    render_in(scene, backend, theme::Mode::Dark)
}

/// [`render_with`] in colour mode `mode`: the scene's app is built
/// [`with_mode`](crate::app::SauceApp::with_mode)`(mode)` and
/// [`with_scale`](crate::app::SauceApp::with_scale)`(scene.scale)`, and its tree — or the demo
/// element — is built and drawn inside one [`theme::in_mode`] scope, which puts back this
/// thread's palette afterwards, also on a panic.
pub fn render_in(scene: &Scene, backend: Backend, mode: theme::Mode) -> Result<Rendered, Error> {
    scene.check().map_err(Error::InvalidScene)?;
    let cursor = scene
        .state
        .cursor
        .map_or(mouse::Cursor::Unavailable, mouse::Cursor::Available);
    let held = scene.state.held_press;
    theme::in_mode(mode, || {
        let app = scene.app().with_mode(mode).with_scale(scene.scale);
        let (size, scale) = (scene.size, scene.scale);
        match scene.demo {
            // The bar strips draw their exact-coverage blocks per device pixel of the scale.
            Some(Demo::BarStates) => {
                let root = bar_states::widgets_demo_in(mode, scale);
                rasterise(root, size, scale, (cursor, None, &[]), backend)
            }
            Some(demo) => rasterise(demo.element(), size, scale, (cursor, None, &[]), backend),
            None => {
                let pointer = (cursor, held, &scene.state.moves[..]);
                rasterise(app.view(), size, scale, pointer, backend)
            }
        }
    })
}

/// Rasterises any element at `size × scale` (no cursor) through `backend`, for
/// probes of a layer no scene isolates (the blend test's α patches). The draw reads
/// the dark palette (`theme::Mode::Dark`), whatever was rendered before; `root` was
/// built by the caller with the palette then in effect on its thread, so an element
/// built by a light app would mix light reads at build time with dark reads at draw.
pub fn render_element<M>(
    root: iced::Element<'_, M>,
    size: Size,
    scale: f32,
    backend: Backend,
) -> Result<Rendered, Error> {
    theme::in_mode(theme::Mode::Dark, || {
        rasterise(
            root,
            size,
            scale,
            (mouse::Cursor::Unavailable, None, &[]),
            backend,
        )
    })
}

/// The shared path of [`render_with`] and [`render_element`]: `cursor` the pointer and `held` a
/// left press held there ([`SceneState::held_press`](crate::scenes::SceneState::held_press)),
/// after the pointer's earlier moves ([`SceneState::moves`](crate::scenes::SceneState::moves)).
fn rasterise<M>(
    root: iced::Element<'_, M>,
    size: Size,
    scale: f32,
    pointer: (mouse::Cursor, Option<Point>, &[Point]),
    backend: Backend,
) -> Result<Rendered, Error> {
    theme::load_fonts();
    let mut renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
        DEFAULT_FONT,
        DEFAULT_TEXT_SIZE,
        Some(backend.name()),
    ))
    .filter(|renderer| renderer.name() == backend.name())
    .ok_or(Error::NoRenderer(backend))?;

    let theme = theme();
    let base = theme.base();
    let width = (size.width * scale).round() as u32;
    let height = (size.height * scale).round() as u32;
    let shot = |renderer: &mut Renderer| {
        renderer.screenshot(Size::new(width, height), scale, base.background_color)
    };
    let rgba = draw_root(root, size, pointer, &theme, &mut renderer, shot);

    let expected = width as usize * height as usize * 4;
    if rgba.len() != expected {
        return Err(Error::BadBufferLength {
            expected,
            got: rgba.len(),
        });
    }

    Ok(Rendered {
        width,
        height,
        rgba,
    })
}

/// Builds a `UserInterface` from `root`, runs one redraw-requested pass and
/// draws it into `renderer` (generic over the root's message type so a
/// scene's demo element and `SauceApp::view` share the path).
fn draw_root<M>(
    root: iced::Element<'_, M>,
    size: Size,
    (cursor, held, moves): (mouse::Cursor, Option<Point>, &[Point]),
    theme: &Theme,
    renderer: &mut Renderer,
    screenshot: impl FnOnce(&mut Renderer) -> Vec<u8>,
) -> Vec<u8> {
    let base = theme.base();
    let mut ui = UserInterface::build(root, size, Cache::default(), renderer);

    // Mirror `Simulator::snapshot`: one redraw-requested pass before drawing so
    // widgets that lay out on redraw (canvas caches, animations) are current. A scene with a
    // pointer sends the widget tree its move there first, so widget state that follows the
    // pointer (the grid's near tint) shows; the app already has it (`Scene::app`)
    // and the messages are dropped. A held press (`ld-button-pressed`) follows the move, before
    // the redraw; with none the events are the move and the redraw, as always.
    // Earlier moves (`help-scaling-list-open`) go first, each in a pass of its own with the
    // pointer there (a widget reads the pass's cursor, not the event's position); with none the
    // events are as before.
    let mut messages = Vec::new();
    let move_to = |position: Point| Event::Mouse(mouse::Event::CursorMoved { position });
    for &p in moves {
        let at = mouse::Cursor::Available(p);
        let _ = ui.update(
            &[move_to(p)],
            at,
            renderer,
            &mut clipboard::Null,
            &mut messages,
        );
    }
    let moved = cursor.position().map(move_to);
    let pressed = held.map(|_| Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)));
    let redraw = Event::Window(window::Event::RedrawRequested(Instant::now()));
    let events: Vec<Event> = moved.into_iter().chain(pressed).chain([redraw]).collect();
    let _ = ui.update(
        &events,
        cursor,
        renderer,
        &mut clipboard::Null,
        &mut messages,
    );

    ui.draw(
        renderer,
        theme,
        &Style {
            text_color: base.text_color,
        },
        cursor,
    );
    // Rasterise while `ui` is alive: paragraph primitives (iced `text`,
    // `text_input`, …) reach the renderer as weak references to text owned by
    // the widget tree, and iced_tiny_skia skips any it can no longer upgrade.
    screenshot(renderer)
}

/// Encodes a [`Rendered`] image as PNG bytes (8-bit RGBA, no interlace).
pub fn encode_png(image: &Rendered) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, image.width, image.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Balanced);
        encoder.set_filter(png::Filter::Adaptive);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&image.rgba)?;
        writer.finish()?;
    }
    Ok(out)
}

/// Writes `png` to `path`, creating parent directories.
pub fn write_png(path: &Path, png: &[u8]) -> Result<(), Error> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, png)?;
    Ok(())
}

#[cfg(test)]
mod mode_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenes::default_empty;

    #[test]
    fn default_empty_renders_at_logical_size() {
        let r = render(&default_empty()).expect("render");
        // The product's default window is 1312 × 668 @ 100 % (slice A2P-02).
        assert_eq!((r.width, r.height), (1312, 668));
        assert_eq!(r.rgba.len(), 1312 * 668 * 4);
    }

    #[test]
    fn invalid_scene_is_refused_before_rendering() {
        let mut scene = default_empty();
        scene.state.selection = vec![sauceeq_dsp::band::BandId::new(0).expect("id")];
        match render(&scene) {
            Err(Error::InvalidScene(msg)) => assert!(msg.contains("not used"), "{msg}"),
            other => panic!("expected InvalidScene, got {other:?}"),
        }
    }

    #[test]
    fn two_in_process_renders_are_byte_identical() {
        let scene = default_empty();
        let a = render(&scene).expect("render a");
        let b = render(&scene).expect("render b");
        assert_eq!(a, b);
        assert_eq!(encode_png(&a).expect("png"), encode_png(&b).expect("png"));
    }

    #[test]
    fn render_is_not_blank_and_contains_accent() {
        let r = render(&default_empty()).expect("render");
        let distinct: std::collections::HashSet<&[u8; 4]> =
            r.rgba.as_chunks::<4>().0.iter().collect();
        assert!(
            distinct.len() > 16,
            "only {} distinct colours",
            distinct.len()
        );
        // The theme accent must appear fully opaque somewhere (dB labels, range-button text).
        let accent = crate::theme::ACCENT.into_rgba8();
        assert_eq!(accent[3], 0xFF, "accent is opaque");
        assert!(
            r.rgba.as_chunks::<4>().0.contains(&accent),
            "accent colour {accent:02X?} missing"
        );
    }
}
