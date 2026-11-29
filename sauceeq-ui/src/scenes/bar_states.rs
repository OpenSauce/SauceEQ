//! Scene `bar-states` (Q-L8): the product's bar strip in the states no
//! other scene shows, one strip per row, each **one state of the bar as the app can hold it** —
//! at most one pressed item and at most one open panel — drawn by the product's own bar
//! drawing ([`draw::bars`]) with that strip's [`Bars`] and shown press, no app around it.
//!
//! 1. fresh: undo, redo and the slot copy dim, A live, the metering tag;
//! 2. undo, redo and the copy lit, B live, the name modified;
//! 3. undo pressed; 4. ‹ pressed; 5. A/B pressed; 6. bypass off, pressed;
//! 7. bypass on; 8. bypass on, pressed;
//! 9. phase invert, Auto Gain and metering on, freeze on;
//! 10. `?` open; 11. the analyzer panel open;
//! 12. the output panel open, the output gain pressed (its drag held);
//! 13. the 920-wide bar (n 85) with the long example name;
//! 14. every item pointed at, at α 1 (look L1);
//! 15. the same with bypass on (its block `brand_hover`);
//! 16. the grip's cell: the window's bottom rows, the grip pointed at (α 1);
//! 17. the grip's cell with its size list open (pressed looks the same).
//!
//! Its light twin is a render-pass output (`render-scenes --mode light --out-dir …`), not a test.
//!
//! Scene `ld-button-pointed-at` (rev-ld "Parts a1, b, c"): one strip,
//! dark, the pointer resting on the light / dark button at (108, 12), in the steady state its
//! highlight reaches through the product's own `Bars::update` ([`pointed_steady`]).

use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::widget::canvas::{self, Canvas, Event, Frame, Geometry};
use iced::widget::{Column, container};
use iced::{Element, Length, Point, Rectangle, Renderer, Size, Theme, Vector, mouse, window};

use super::{Demo, Scene, SceneState};
use crate::app::Message;
use crate::backend::SlotLetter;
use crate::bar::highlight::Highlights;
use crate::bar::layout::{Content, Icon};
use crate::bar::{BarLook, BarState, Bars, BarsState, GRIP, OUTPUT_BUTTON, Output, Surface, draw};
use crate::hoverpanel::Which;
use crate::preset::BUILT_IN;
use crate::regions::Regions;
use crate::theme;

/// Scene id (directory under `sauceeq-ui/scenes/`).
pub const ID: &str = "bar-states";
/// The strips' rows (the product's bar: 25) and the plot's rows between two strips.
pub const STRIP: (f32, f32) = (25.0, 5.0);
/// The number of strips.
pub const STRIPS: usize = 17;
/// The window the strips are laid out in: the product's default width, every strip's rows.
pub const SIZE: Size = Size::new(
    super::PRODUCT_SIZE.width,
    STRIPS as f32 * (STRIP.0 + STRIP.1) - STRIP.1,
);
/// The height of the window each strip's bar is laid out for. Only the grip, the one item anchored
/// to the bottom, reads it: it falls below a top strip, and a grip cell is translated so the
/// window's bottom rows show, so the sheet does not depend on it. 712, the height of the full
/// 1187 × 712 frame `bar_glyphs_product_tests` draws a top strip into, keeps that frame's grip
/// where its window's is.
const WINDOW_HEIGHT: f32 = 712.0;
/// The name strips 2 – 12 show, and the long one of strip 13 (the words list's two examples).
const NAMES: (&str, &str) = ("Vocal air and presence", "Vocal air and presence, warm mix");

/// One strip: the bar's state, the press shown and the window width it is laid out at.
#[derive(Debug, Clone)]
pub struct Strip {
    /// What the bar shows.
    pub bars: Bars,
    /// The press shown (`BarsState::shown`).
    pub shown: Option<Content>,
    /// The window width, px.
    pub width: f32,
    /// The pointed-at highlights drawn ([`Highlights::NONE`] but in the pointed-at strips).
    pub lit: Highlights,
    /// Whether the strip shows the window's bottom rows (the grip's cell) instead of its top.
    pub bottom: bool,
}

/// Every product item's highlight key at α 1 (the readouts one key, [`OUTPUT_BUTTON`]; no mark;
/// the grip only where `grip`): look L1's "every item pointed at".
#[must_use]
pub fn every_item_lit(grip: bool) -> Highlights {
    let keys = Regions::PRODUCT.bar.items.iter().map(|i| i.content);
    let blocks = keys.filter(|c| !matches!(c, Content::Logo | Content::Readout(_)));
    let shown = blocks.filter(move |&c| grip || c != GRIP);
    Highlights::from_lit(shown.chain([OUTPUT_BUTTON]).map(|c| (c, 1.0)))
}

/// The thirteen strips, top to bottom (the module's list).
#[must_use]
pub fn strips() -> Vec<Strip> {
    let lit = BarState {
        can_undo: true,
        can_redo: true,
        copy_lit: true,
        ..BarState::default()
    };
    let on = Output {
        bypass: true,
        ..Output::default()
    };
    let modes = Output {
        phase_invert: true,
        auto_gain: true,
        metering: true,
        ..Output::default()
    };
    let open = |panel| BarLook {
        panel: Some(panel),
        ..BarLook::default()
    };
    let frozen = BarLook {
        freeze: true,
        ..BarLook::default()
    };
    let help = BarState {
        help_open: true,
        ..lit
    };
    let modified = BarState {
        active_slot: SlotLetter::B,
        differs_from_preset: true,
        ..lit
    };
    let rest = BarLook::default();
    let bypass = Content::Icon(Icon::Bypass);
    let strip = |state, output, look, shown, name: &str, width| Strip {
        bars: Bars(
            state,
            output,
            Arc::from(name),
            &Regions::PRODUCT,
            look,
            Surface::default(),
        ),
        shown,
        width,
        lit: Highlights::NONE,
        bottom: false,
    };
    let pointed = |output| Strip {
        lit: every_item_lit(false),
        ..strip(lit, output, rest, None, NAMES.0, SIZE.width)
    };
    // The grip's cell: no name (its clipped draft is not translated with the frame), only the
    // grip lit.
    let grip = Strip {
        lit: Highlights::from_lit([(GRIP, 1.0)]),
        bottom: true,
        ..strip(lit, Output::default(), rest, None, "", SIZE.width)
    };
    let grip_open = BarLook {
        grip_open: true,
        ..rest
    };
    let open_grip = Strip {
        bottom: true,
        ..strip(lit, Output::default(), grip_open, None, "", SIZE.width)
    };
    let (name, long) = NAMES;
    let off = Output::default();
    let w = SIZE.width;
    vec![
        strip(BarState::default(), off, rest, None, BUILT_IN, w),
        strip(modified, off, rest, None, name, w),
        strip(lit, off, rest, Some(Content::Icon(Icon::Undo)), name, w),
        strip(lit, off, rest, Some(Content::Icon(Icon::Previous)), name, w),
        strip(lit, off, rest, Some(Content::AB), name, w),
        strip(lit, off, rest, Some(bypass), name, w),
        strip(lit, on, rest, None, name, w),
        strip(lit, on, rest, Some(bypass), name, w),
        strip(lit, modes, frozen, None, name, w),
        strip(help, off, rest, None, name, w),
        strip(lit, off, open(Which::Analyzer), None, name, w),
        strip(lit, off, open(Which::Output), Some(OUTPUT_BUTTON), name, w),
        strip(lit, off, rest, None, long, 920.0),
        pointed(off),
        pointed(on),
        grip,
        open_grip,
    ]
}

/// Where strip `i`'s top row lies in the scene.
#[must_use]
pub fn strip_top(i: usize) -> f32 {
    i as f32 * (STRIP.0 + STRIP.1)
}

/// The scene definition (no pointer: each strip's press is its `shown`).
#[must_use]
pub fn bar_states() -> Scene {
    Scene {
        id: ID,
        size: SIZE,
        scale: 1.0,
        state: SceneState::default(),
        demo: Some(Demo::BarStates),
        regions: &Regions::PRODUCT,
    }
}

/// The scene's element: one canvas a strip, [`STRIP`]'s rows apart on the plot's ground (each
/// strip in a frame of its own: a translated frame would not carry the preset name's clipped
/// draft along in tiny-skia). At scale 1 ([`widgets_demo_at`]).
#[must_use]
pub fn widgets_demo() -> Element<'static, ()> {
    widgets_demo_at(1.0)
}

/// [`widgets_demo`] rasterised at `scale` device pixels per logical pixel: each strip's bars are
/// told it ([`Surface`]'s scale; the render harness passes the scene's), in the dark mode
/// ([`widgets_demo_in`] with [`theme::Mode::Dark`]).
#[must_use]
pub fn widgets_demo_at(scale: f32) -> Element<'static, ()> {
    widgets_demo_in(theme::Mode::Dark, scale)
}

/// The strips with each one's bars told colour mode `mode` and UI scale `scale` ([`Surface`]'s;
/// a render pass in light passes its mode, so the light bar is drawn — the
/// mode button's glyph included — not `Surface::default()`'s dark).
#[must_use]
pub fn strips_in(mode: theme::Mode, scale: f32) -> Vec<Strip> {
    let mut all = strips();
    for s in &mut all {
        s.bars.5.mode = mode;
        s.bars.5.scale = scale;
    }
    all
}

/// [`widgets_demo_at`] in colour mode `mode`: the render pass's ([`strips_in`]).
#[must_use]
pub fn widgets_demo_in(mode: theme::Mode, scale: f32) -> Element<'static, ()> {
    let rows = strips_in(mode, scale).into_iter().map(|s| {
        Canvas::new(s)
            .width(Length::Fill)
            .height(Length::Fixed(STRIP.0))
            .into()
    });
    container(Column::with_children(rows).spacing(STRIP.1))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(theme::palette().display_bg_top.into()),
            ..container::Style::default()
        })
        .into()
}

impl canvas::Program<()> for Strip {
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
        let window = Size::new(self.width, WINDOW_HEIGHT);
        if self.bottom {
            frame.translate(Vector::new(0.0, bounds.height - WINDOW_HEIGHT));
        }
        draw::bars(&mut frame, window, &self.bars, self.shown, &self.lit);
        vec![frame.into_geometry()]
    }
}

const _: () = assert!(STRIPS == 17 && SIZE.height == 505.0);

/// Scene id of the light / dark button pointed at.
pub const LD_POINTED_ID: &str = "ld-button-pointed-at";
/// Where its pointer rests: the button's centre column, row 12 (rev-ld: "at (108, 12)").
pub const LD_POINTED_AT: Point = Point::new(108.0, 12.0);
/// Its window: one strip at the product's default width.
pub const LD_POINTED_SIZE: Size = Size::new(super::PRODUCT_SIZE.width, STRIP.0);

/// The highlights `bars` draw in a window `width` wide with the pointer resting at `at` in the
/// steady state: the product's
/// own `Bars::update` given the pointer's move and two frames 1 s apart (the arrival's 0.1 s
/// run out), then the skip rules ([`draw::highlights`]). Deterministic: only the frames'
/// difference counts.
#[must_use]
pub fn pointed_steady(bars: &Bars, width: f32, at: Point) -> Highlights {
    let mut state = BarsState::default();
    let bounds = Rectangle::with_size(Size::new(width, WINDOW_HEIGHT));
    let cursor = mouse::Cursor::Available(at);
    let t0 = Instant::now();
    let frame = |t| Event::Window(window::Event::RedrawRequested(t));
    let moved = Event::Mouse(mouse::Event::CursorMoved { position: at });
    for event in [moved, frame(t0), frame(t0 + Duration::from_secs(1))] {
        let _ = canvas::Program::<Message>::update(bars, &mut state, &event, bounds, cursor);
    }
    draw::highlights(bars, state.shown(), state.clock())
}

/// The scene `ld-button-pointed-at` (a widget scene; the pointer is its strip's highlight).
#[must_use]
pub fn ld_button_pointed_at() -> Scene {
    let state = SceneState {
        cursor: Some(LD_POINTED_AT),
        ..SceneState::default()
    };
    Scene {
        id: LD_POINTED_ID,
        size: LD_POINTED_SIZE,
        scale: 1.0,
        state,
        demo: Some(Demo::LdButtonPointedAt),
        regions: &Regions::PRODUCT,
    }
}

/// [`ld_button_pointed_at`]'s element: the fresh product's bar (undo, redo and Copy dim), the
/// button pointed at. Dark (rev-ld: "dark, hashed"): its bars are told the dark mode, so the
/// button shows the sun; a light render pass draws the light palette's blocks under that glyph
/// (no twin is asked for: the element cannot read the pass's mode without a second setter).
#[must_use]
pub fn ld_button_pointed_at_demo() -> Element<'static, ()> {
    let surface = Surface::default();
    let name: Arc<str> = Arc::from(BUILT_IN);
    let state = BarState::default();
    let bars = Bars(
        state,
        Output::default(),
        name,
        &Regions::PRODUCT,
        BarLook::default(),
        surface,
    );
    let lit = pointed_steady(&bars, LD_POINTED_SIZE.width, LD_POINTED_AT);
    let strip = Strip {
        bars,
        shown: None,
        width: LD_POINTED_SIZE.width,
        lit,
        bottom: false,
    };
    Canvas::new(strip)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every strip is told the mode and scale it is drawn in, not
    /// `Surface::default()`'s dark at 1.
    #[test]
    fn the_strips_take_the_render_pass_s_mode() {
        for (mode, scale) in [(theme::Mode::Dark, 1.0), (theme::Mode::Light, 1.5)] {
            let all = strips_in(mode, scale);
            assert_eq!(all.len(), STRIPS);
            for s in &all {
                assert_eq!((s.bars.5.mode, s.bars.5.scale), (mode, scale));
            }
        }
    }

    const LIGHT_DARK: Content = Content::Icon(Icon::LightDark);

    /// Look L1: strips 14 and 15 light every block item at α 1 (the readouts one key, never the
    /// mark; bypass off, then on), strip 16 only the grip and shows the window's bottom rows; the
    /// thirteen strips before them light nothing.
    #[test]
    fn the_pointed_at_strips() {
        let all = strips();
        let same = crate::bar::same_press;
        for item in Regions::PRODUCT.bar.items {
            let c = item.content;
            let want = match c {
                Content::Logo => 0.0,
                _ if c == GRIP => 0.0,
                _ => 1.0,
            };
            for i in [13, 14] {
                assert_eq!(
                    all[i].lit.alpha(|k| same(k, c)),
                    want,
                    "strip {}: {c:?}",
                    i + 1
                );
            }
        }
        assert!(
            !all[13].bars.1.bypass && all[14].bars.1.bypass,
            "bypass off, then on"
        );
        let grip = &all[15];
        assert!(grip.bottom, "the grip's cell shows the bottom rows");
        assert_eq!(
            grip.lit,
            Highlights::from_lit([(GRIP, 1.0)]),
            "only the grip"
        );
        // Strip 17: the grip's cell with its size list open, nothing lit.
        let open = &all[16];
        assert!(open.bottom && open.bars.4.grip_open, "the grip open");
        assert_eq!(open.lit, Highlights::NONE);
        assert!(all[..16].iter().all(|s| !s.bars.4.grip_open));
        for s in &all[..13] {
            assert_eq!((s.lit, s.bottom), (Highlights::NONE, false));
        }
    }

    /// `ld-button-pointed-at` (rev-ld): the pointer at (108, 12) on the fresh bar reaches, through
    /// `Bars::update`, the light / dark button at α 1 and nothing else (undo and redo dim, under
    /// no pointer); the scene is registered, one strip, its pointer at (108, 12).
    #[test]
    fn ld_button_pointed_at_is_the_steady_state() {
        let bars = Bars(
            BarState::default(),
            Output::default(),
            Arc::from(BUILT_IN),
            &Regions::PRODUCT,
            BarLook::default(),
            Surface::default(),
        );
        let lit = pointed_steady(&bars, SIZE.width, Point::new(108.0, 12.0));
        assert_eq!(lit, Highlights::from_lit([(LIGHT_DARK, 1.0)]));
        let scenes = crate::scenes::all();
        let scene = scenes.iter().find(|s| s.id == "ld-button-pointed-at");
        let scene = scene.expect("registered");
        assert_eq!(scene.demo, Some(Demo::LdButtonPointedAt));
        assert_eq!(
            (scene.size, scene.scale),
            (Size::new(SIZE.width, 25.0), 1.0)
        );
        assert_eq!(scene.state.cursor, Some(Point::new(108.0, 12.0)));
        assert_eq!(scene.check(), Ok(()));
    }

    /// The renders: the button's block in `ld-button-pointed-at` (dark) and, both modes, undo's in
    /// `bar-states`' strip 14 are `chip_hover`, the bypass block in strip 15 `brand_hover`, at
    /// their probe (centre column, row 1.5 into the block); the grip's cell has the grip's
    /// rectangle `chip_hover` 2, 18 px into it.
    #[cfg(feature = "render")]
    #[test]
    fn the_pointed_at_renders() {
        use crate::scenes::render::{Backend, Rendered, render_in};
        let probe = |c: Content, top: f32| {
            let mut items = Regions::PRODUCT.bar.items.iter();
            let item = items.find(|i| i.content == c).expect("an item");
            let b = item.block_rect(Size::new(SIZE.width, WINDOW_HEIGHT));
            let (x, y) = (b.x + b.width / 2.0, top + b.y + 1.5);
            (x.floor() as u32, y.floor() as u32)
        };
        let px = |r: &Rendered, (x, y): (u32, u32)| {
            let i = ((y * r.width + x) * 4) as usize;
            [0, 1, 2].map(|k| i32::from(r.rgba[i + k]))
        };
        let near = |got: [i32; 3], want: iced::Color, what: &str| {
            let [r, g, b, _] = want.into_rgba8();
            let w = [r, g, b].map(i32::from);
            let ok = got.iter().zip(w).all(|(g, w)| (g - w).abs() <= 1);
            assert!(ok, "{what}: {got:?}, want {w:?} ± 1");
        };
        for mode in [theme::Mode::Dark, theme::Mode::Light] {
            let p = theme::in_mode(mode, theme::palette);
            let m = format!("{mode:?}");
            if mode == theme::Mode::Dark {
                let ld = render_in(&ld_button_pointed_at(), Backend::TinySkia, mode);
                let ld = ld.expect("ld");
                near(px(&ld, probe(LIGHT_DARK, 0.0)), p.chip_hover, &m);
            }
            let bs = render_in(&bar_states(), Backend::TinySkia, mode).expect("bar-states");
            let undo = Content::Icon(Icon::Undo);
            near(px(&bs, probe(undo, strip_top(13))), p.chip_hover, &m);
            let bypass = Content::Icon(Icon::Bypass);
            near(px(&bs, probe(bypass, strip_top(14))), p.brand_hover, &m);
            let g = crate::menus::window_size::grip(
                &Regions::PRODUCT,
                Size::new(SIZE.width, WINDOW_HEIGHT),
            );
            let g = g.expect("a grip");
            let top = strip_top(15) + STRIP.0 - (WINDOW_HEIGHT - g.y);
            near(
                px(&bs, (g.x as u32 + 2, (top + 18.0) as u32)),
                p.chip_hover,
                &m,
            );
        }
    }
}
