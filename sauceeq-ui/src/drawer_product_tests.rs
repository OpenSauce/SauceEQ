//! The surfaces design slice's part f1 product tests (revision 3,
//! "Part f"; K-N9: the function track's file for them). The drawers' boxes come from the
//! product's layout (`panel_rect` on `Regions::PRODUCT`), at 1187 × 712 and 920 × 384.
//!
//! - `drawer_block`: the block — `--c-drawer`, top corners square, lower r 12, the edge
//!   1.5 `--mn-edge` inside along the left, bottom and right, none on top — in both modes, from
//!   the model and as drawn (a headless tiny-skia render of the block on the plot's ground).
//! - `drawer_one_opacity`: one α on the whole block (fill and edge), nothing moves during a fade,
//!   α 0 draws nothing.
//! - `drawer_roles`: the tokens f1 draws, per mode (`--c-drawer`, `--mn-edge`).
//!
//! Expected values are the clause's and §2's numbers ("New tokens": `--c-drawer` L
//! `#DFD9E7` D `#252525`, `--mn-edge` L `#BDB3CA` D `#3E3E3E`), never read off the constants.

use iced::advanced::clipboard;
use iced::advanced::renderer::Headless;
use iced::widget::canvas::{self, Canvas, Geometry};
use iced::{Color, Element, Event, Length, Pixels, Rectangle, Renderer, Size, Theme, mouse};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;

use crate::hoverpanel::Which;
use crate::hoverpanel::constants::{PANEL_FILL, PANEL_RADIUS};
use crate::hoverpanel::layer::{BLOCK_RADIUS, Block, panel_rect};
use crate::regions::Regions;
use crate::theme::{self, Mode};

/// The default window (the reference's, 1187 × 712) and the smallest (`window::MIN_UI_SIZE`).
const DEFAULT: Size = Size::new(1187.0, 712.0);
const SMALLEST: Size = Size::new(920.0, 384.0);
const _: () = assert!(
    DEFAULT.width == crate::scenes::REFERENCE_SIZE.width
        && DEFAULT.height == crate::scenes::REFERENCE_SIZE.height
);
const _: () = assert!(
    SMALLEST.width as f64 == crate::window::MIN_UI_SIZE.width
        && SMALLEST.height as f64 == crate::window::MIN_UI_SIZE.height
);

/// §2's values (the slice's "New tokens"): `--c-drawer` and `--mn-edge` per mode.
const DRAWER_DARK: [u8; 3] = [0x25, 0x25, 0x25];
const DRAWER_LIGHT: [u8; 3] = [0xDF, 0xD9, 0xE7];
const EDGE_DARK: [u8; 3] = [0x3E, 0x3E, 0x3E];
const EDGE_LIGHT: [u8; 3] = [0xBD, 0xB3, 0xCA];

/// Both modes with their (`--c-drawer`, `--mn-edge`).
const MODES: [(Mode, [u8; 3], [u8; 3]); 2] = [
    (Mode::Dark, DRAWER_DARK, EDGE_DARK),
    (Mode::Light, DRAWER_LIGHT, EDGE_LIGHT),
];

fn rgb8(c: Color) -> [u8; 3] {
    let [r, g, b, _] = c.into_rgba8();
    [r, g, b]
}

/// The product's drawer for `which` in `size` (the rectangle, from the layout).
fn drawer(which: Which, size: Size) -> Rectangle {
    panel_rect(which, &Regions::PRODUCT, size)
}

/// Draws one [`Block`] on a canvas filling the window.
struct OneBlock(Block);

impl canvas::Program<()> for OneBlock {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        self.0.draw(&mut frame);
        vec![frame.into_geometry()]
    }
}

/// The RGBA frame of `block` drawn over `ground` in a `size` window (headless tiny-skia).
fn render_block(block: Block, ground: Color, size: Size) -> Vec<u8> {
    use iced::advanced::renderer::Style;
    let mut renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
        theme::FONT,
        Pixels(16.0),
        Some("tiny-skia"),
    ))
    .expect("headless tiny-skia renderer");
    let element: Element<'_, (), Theme, Renderer> = Canvas::new(OneBlock(block))
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
    let mut ui = UserInterface::build(element, size, Cache::default(), &mut renderer);
    let cursor = mouse::Cursor::Unavailable;
    let redraw = [Event::Window(iced::window::Event::RedrawRequested(
        std::time::Instant::now(),
    ))];
    let mut messages = Vec::new();
    let r = &mut renderer;
    let _ = ui.update(&redraw, cursor, r, &mut clipboard::Null, &mut messages);
    let style = Style {
        text_color: Color::WHITE,
    };
    ui.draw(&mut renderer, &Theme::Dark, &style, cursor);
    let px = Size::new(size.width as u32, size.height as u32);
    renderer.screenshot(px, 1.0, ground)
}

/// Pixel (x, y) of a `width`-px-wide RGBA frame, its RGB.
fn px(rgba: &[u8], width: f32, x: f32, y: f32) -> [u8; 3] {
    let i = ((y as usize) * (width as usize) + x as usize) * 4;
    [rgba[i], rgba[i + 1], rgba[i + 2]]
}

/// Each drawer is one block on its rectangle (the analyzer's 236 × 166 at W − 475, the
/// output's 137 × 181 at W − 233, both from y 25), filled `--c-drawer` flat; top corners square,
/// the lower two r 12; its edge 1.5 px of `--mn-edge` inside the block along the left side, the
/// bottom and the right side, none along the top; nothing outside the rectangle (no shadow). In
/// both modes, at 1187 × 712 and 920 × 384.
///
/// Drawn, with the rectangle's edges on whole pixels: the edge covers the outermost column on
/// each side and the last row whole (1.5 px), so those pixels are `--mn-edge`; the second column
/// / row is half edge, half fill; the third is `--c-drawer`. The top row is `--c-drawer` (no
/// edge), the row above and the columns beside it the ground. A lower corner's pixel lies
/// outside the r 12 arc (ground) while the top corners' pixels are the edge (square corners);
/// 12 px in from a lower corner along the diagonal, inside the arc, the fill.
#[test]
fn drawer_block() {
    assert_eq!(PANEL_RADIUS, 12.0, "--r-box");
    assert_eq!(crate::theme::MENU_EDGE_W, 1.5, "--sw-mn-edge");
    assert_eq!(
        (BLOCK_RADIUS.top_left, BLOCK_RADIUS.top_right),
        (0.0, 0.0),
        "top corners square"
    );
    assert_eq!(
        (BLOCK_RADIUS.bottom_left, BLOCK_RADIUS.bottom_right),
        (12.0, 12.0),
        "lower corners r 12"
    );
    for size in [DEFAULT, SMALLEST] {
        let w = size.width;
        let a = drawer(Which::Analyzer, size);
        let o = drawer(Which::Output, size);
        assert_eq!(
            (a.x, a.y, a.width, a.height),
            (w - 475.0, 25.0, 236.0, 166.0)
        );
        assert_eq!(
            (o.x, o.y, o.width, o.height),
            (w - 233.0, 25.0, 137.0, 181.0)
        );
        for (mode, fill, edge) in MODES {
            theme::in_mode(mode, || {
                let ground = theme::palette().display_bg_top;
                for r in [a, o] {
                    let block = Block::at(r, 1.0);
                    assert_eq!(block.rect, r, "{mode:?}: on its rectangle");
                    assert_eq!(rgb8(block.fill), fill, "{mode:?}: --c-drawer");
                    assert_eq!(rgb8(block.edge), edge, "{mode:?}: --mn-edge");
                    assert_eq!((block.fill.a, block.edge.a), (1.0, 1.0), "{mode:?}: opaque");
                    let frame = render_block(block, ground, size);
                    let at = |x: f32, y: f32| px(&frame, w, x, y);
                    let g = rgb8(ground);
                    let (l, t) = (r.x, r.y);
                    let (rt, b) = (r.x + r.width - 1.0, r.y + r.height - 1.0);
                    let (cx, cy) = (
                        (r.x + r.width / 2.0).floor(),
                        (r.y + r.height / 2.0).floor(),
                    );
                    let what = format!("{mode:?} {size:?} {r:?}");
                    assert_eq!(at(cx, cy), fill, "{what}: the centre");
                    assert_eq!(
                        [at(l, cy), at(rt, cy), at(cx, b)],
                        [edge; 3],
                        "{what}: the edge on the left, right and bottom"
                    );
                    for half in [at(l + 1.0, cy), at(rt - 1.0, cy), at(cx, b - 1.0)] {
                        for c in 0..3 {
                            let (lo, hi) = (fill[c].min(edge[c]), fill[c].max(edge[c]));
                            assert!(
                                lo < half[c] && half[c] < hi || lo == hi,
                                "{what}: the edge's inner half pixel {half:?}"
                            );
                        }
                    }
                    assert_eq!(
                        [at(l + 2.0, cy), at(rt - 2.0, cy), at(cx, b - 2.0)],
                        [fill; 3],
                        "{what}: the fill inside the edge"
                    );
                    assert_eq!(
                        [at(cx, t), at(cx, t + 1.0)],
                        [fill; 2],
                        "{what}: none on top"
                    );
                    assert_eq!(
                        [
                            at(cx, t - 1.0),
                            at(l - 1.0, cy),
                            at(rt + 1.0, cy),
                            at(cx, b + 1.0)
                        ],
                        [g; 4],
                        "{what}: nothing outside"
                    );
                    assert_eq!(
                        [at(l, t), at(rt, t)],
                        [edge; 2],
                        "{what}: square top corners"
                    );
                    assert_eq!(
                        [at(l, b), at(rt, b)],
                        [g; 2],
                        "{what}: rounded lower corners"
                    );
                    assert_eq!(
                        [at(l + 6.0, b - 6.0), at(rt - 6.0, b - 6.0)],
                        [fill; 2],
                        "{what}: inside the lower arcs"
                    );
                    // Two px outside the r 12 arc, on its diagonal (the arc crosses it 3.5 px in
                    // from the corner's pixel): the ground.
                    assert_eq!(
                        [at(l + 1.0, b - 1.0), at(rt - 1.0, b - 1.0)],
                        [g; 2],
                        "{what}: the lower arcs' radius"
                    );
                }
            });
        }
    }
}

/// One opacity on the whole drawer — at every α of a fade the fill and the edge carry
/// the same α (their colours' own, × α) and keep their colours; the rectangle does not move or
/// change size; at α 0 nothing is drawn (every pixel the ground). Drawn at α ½, the centre is the
/// fill half over the ground (± 1 level) and nothing lies above the block.
#[test]
fn drawer_one_opacity() {
    for (mode, fill, edge) in MODES {
        theme::in_mode(mode, || {
            let ground = theme::palette().display_bg_top;
            let r = drawer(Which::Analyzer, DEFAULT);
            for alpha in [0.0, 0.1, 0.25, 0.5, 0.9, 1.0] {
                let block = Block::at(r, alpha);
                assert_eq!(block.rect, r, "{mode:?} α {alpha}: nothing moves");
                assert_eq!(
                    (block.fill.a, block.edge.a),
                    (alpha, alpha),
                    "{mode:?}: one α"
                );
                assert_eq!((rgb8(block.fill), rgb8(block.edge)), (fill, edge));
            }
            let g = rgb8(ground);
            let gone = render_block(Block::at(r, 0.0), ground, DEFAULT);
            assert!(
                gone.chunks(4).all(|p| p[..3] == g),
                "{mode:?}: α 0 draws nothing"
            );
            let half = render_block(Block::at(r, 0.5), ground, DEFAULT);
            let over = |c: [u8; 3]| {
                let (c, g) = (c.map(f32::from), g.map(f32::from));
                [0, 1, 2].map(|i| 0.5 * c[i] + 0.5 * g[i])
            };
            let near = |got: [u8; 3], want: [f32; 3], what: &str| {
                for i in 0..3 {
                    assert!(
                        (f32::from(got[i]) - want[i]).abs() <= 1.0,
                        "{mode:?} {what}: {got:?} vs {want:?}"
                    );
                }
            };
            let cy = (r.y + r.height / 2.0).floor();
            near(
                px(&half, DEFAULT.width, (r.x + 118.0).floor(), cy),
                over(fill),
                "the centre at α ½",
            );
            let top = px(&half, DEFAULT.width, r.x + 100.0, r.y - 1.0);
            assert_eq!(top, g, "{mode:?}: nothing above at α ½");
        });
    }
}

/// `--c-drawer` is the drawer's own role — the palette's
/// `hoverpanel_fill`, dark `DRAWER` (= `PANEL_FILL`, the role's item) `#252525`, light `#DFD9E7`
/// — and the edge `--mn-edge` is the menus' `menu_border`, dark `#3E3E3E`, light `#BDB3CA`.
#[test]
fn drawer_roles() {
    assert_eq!(rgb8(theme::DRAWER), DRAWER_DARK, "theme::DRAWER");
    assert_eq!(rgb8(PANEL_FILL), DRAWER_DARK, "PANEL_FILL");
    assert_eq!((theme::DRAWER.a, PANEL_FILL.a), (1.0, 1.0));
    for (mode, fill, edge) in MODES {
        theme::in_mode(mode, || {
            let p = theme::palette();
            assert_eq!(rgb8(p.hoverpanel_fill), fill, "{mode:?}: --c-drawer");
            assert_eq!(rgb8(p.menu_border), edge, "{mode:?}: --mn-edge");
        });
    }
}

/// The drawers' ink during a fade (#85, part 1): `drawer_ink_fades_as_one_layer`.
#[cfg(feature = "render")]
mod ink_fade {
    use iced::Vector;

    use super::*;

    /// A drawer as the layer draws it: the block at `alpha`, then its inside (no pointer, no press).
    struct OneDrawer {
        which: Which,
        rect: Rectangle,
        alpha: f32,
    }

    impl canvas::Program<()> for OneDrawer {
        type State = ();

        fn draw(
            &self,
            _state: &(),
            renderer: &Renderer,
            _theme: &Theme,
            bounds: Rectangle,
            _cursor: mouse::Cursor,
        ) -> Vec<Geometry> {
            use crate::hoverpanel::{analyzer, output};
            let mut frame = canvas::Frame::new(renderer, bounds.size());
            Block::at(self.rect, self.alpha).draw(&mut frame);
            match self.which {
                Which::Analyzer => {
                    analyzer::draw(
                        &mut frame,
                        self.rect,
                        &analyzer_look(),
                        self.alpha,
                        None,
                        None,
                    );
                }
                Which::Output => {
                    output::draw(
                        &mut frame,
                        self.rect,
                        &output_look(),
                        self.alpha,
                        None,
                        None,
                    );
                }
            }
            vec![frame.into_geometry()]
        }
    }

    /// The analyzer drawer's defaults: Pre and Post on.
    fn analyzer_look() -> crate::hoverpanel::analyzer::AnalyzerLook {
        crate::hoverpanel::analyzer::AnalyzerLook {
            pre: true,
            post: true,
            ..Default::default()
        }
    }

    /// The output drawer at +36 dB with Phase invert, Auto gain and Meter on, Depth 150 % (the
    /// slider's head on its brand fill).
    fn output_look() -> crate::hoverpanel::output::OutputLook {
        crate::hoverpanel::output::OutputLook {
            gain_db: crate::backend::params::OUTPUT_GAIN_MAX_DB,
            gain_scale: 1.5,
            phase_invert: true,
            auto_gain: true,
            metering: true,
        }
    }

    /// The RGBA frame of `which`'s drawer at `alpha` over the flat `ground` at 1187 × 712.
    fn render_drawer(which: Which, alpha: f32, ground: Color) -> Vec<u8> {
        use iced::advanced::renderer::Style;
        theme::load_fonts();
        let mut renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
            theme::FONT,
            Pixels(16.0),
            Some("tiny-skia"),
        ))
        .expect("headless tiny-skia renderer");
        let rect = drawer(which, DEFAULT);
        let program = OneDrawer { which, rect, alpha };
        let element: Element<'_, (), Theme, Renderer> = Canvas::new(program)
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
        let mut ui = UserInterface::build(element, DEFAULT, Cache::default(), &mut renderer);
        let style = Style {
            text_color: Color::WHITE,
        };
        ui.draw(
            &mut renderer,
            &Theme::Dark,
            &style,
            mouse::Cursor::Unavailable,
        );
        renderer.screenshot(Size::new(1187, 712), 1.0, ground)
    }

    /// The solid inks of `which`'s drawer (in the palette in effect), their pads read off `shown`.
    fn drawer_inks(
        which: Which,
        shown: &[u8],
        mode: Mode,
    ) -> Vec<crate::panel::fade_ink_tests::Ink> {
        use crate::hoverpanel::controls::Control;
        use crate::hoverpanel::{analyzer, output};
        use crate::panel::fade_ink_tests::{Ink, R_PAD, rgb8};
        let palette = theme::palette();
        let rect = drawer(which, DEFAULT);
        let o = rect.position();
        let read = |x: f32, y: f32| px(shown, DEFAULT.width, x.floor(), y.floor());
        let mut out = Vec::new();
        let mut add = |what: String, r: Rectangle, inset: f32, ink: Color, pad: [u8; 3], floor| {
            let (x0, y0) = ((r.x + inset) as i32, (r.y + inset) as i32);
            let (x1, y1) = (
                (r.x + r.width - inset) as i32,
                (r.y + r.height - inset) as i32,
            );
            out.push(Ink {
                what: format!("{mode:?} {which:?} {what}"),
                rect: (x0, y0, x1, y1),
                ink: rgb8(ink),
                pad,
                residue: R_PAD,
                floor,
            });
        };
        let probe = |r: Rectangle| read(r.x + 3.0, r.y + r.height / 2.0);
        match which {
            Which::Analyzer => {
                let look = analyzer_look();
                for control in [Control::Pre, Control::Post] {
                    let area = control.area();
                    let well = Rectangle::new(o + Vector::new(area.x, area.y), area.size());
                    let ink = analyzer::well_colours(&look, control, None, None).glyph;
                    add(
                        format!("{control:?}"),
                        well,
                        3.0,
                        ink,
                        probe(well),
                        Some(30.0),
                    );
                }
                for row in analyzer::rows::rows(o, &look, None, None) {
                    let (well, pad) = (row.well, probe(row.well));
                    // The value left of the chevron's box, the chevron in its box (+ 2).
                    let value = Rectangle::new(
                        well.position(),
                        Size::new(row.chevron.x - well.x, well.height),
                    );
                    let what = format!("{:?} value", row.setting);
                    add(what, value, 3.0, row.value_ink, pad, None);
                    let c = row.chevron;
                    let chevron = Rectangle::new(
                        c.position() - Vector::new(2.0, 2.0),
                        Size::new(c.width + 4.0, c.height + 4.0),
                    );
                    let what = format!("{:?} chevron", row.setting);
                    add(what, chevron, 0.0, row.chevron_ink, pad, None);
                }
            }
            Which::Output => {
                let look = output_look();
                let d = output::knob::dial(o, look.gain_db, None);
                let disc =
                    Rectangle::new(d.centre - Vector::new(25.0, 25.0), Size::new(51.0, 51.0));
                add(
                    "head".into(),
                    disc,
                    0.0,
                    palette.ink,
                    rgb8(d.arc_colour),
                    Some(30.0),
                );
                let s = output::slider(o, &look, None, None);
                let head = Rectangle::new(s.head - Vector::new(8.0, 8.0), Size::new(17.0, 17.0));
                let fill = (mode == Mode::Dark).then_some(30.0);
                add(
                    "slider head".into(),
                    head,
                    0.0,
                    palette.ink,
                    rgb8(palette.brand),
                    fill,
                );
                for t in output::toggles(o, &look, None, None) {
                    let r = t.well.rect;
                    add(
                        format!("{:?}", t.control),
                        r,
                        3.0,
                        t.ink,
                        probe(r),
                        Some(30.0),
                    );
                }
            }
        }
        out
    }

    /// The drawers' ink fades as one layer (#85, part 1; the band controls' tests 2 – 4 in
    /// `panel::fade_ink_tests`): the analyzer drawer (defaults, Pre and Post on) and the output drawer
    /// (+36 dB, Phase invert on, Depth 150 %) at α 1 and α ½ over the plot ground, both modes — inside each solid
    /// ink one layer ± 1 (today's per-part value misses, by ≥ 30 on the engaged wells and the arcs);
    /// its edges its ink mixed with its pad as drawn ± 2; a well's pixel clear of ink the per-part
    /// composite of the block and the well ± 2; and at α 0 every pixel the ground (`--c-ink` here,
    /// not the plot's: nothing may be drawn in the plot's colour either).
    #[test]
    fn drawer_ink_fades_as_one_layer() {
        use crate::panel::fade_ink_tests::{Check, Frames, T, check};
        for mode in [Mode::Dark, Mode::Light] {
            theme::in_mode(mode, || {
                let p = theme::palette();
                let ground = rgb8(p.display_bg_mid);
                for which in [Which::Analyzer, Which::Output] {
                    // At α 0 nothing, over a ground other than the plot's too (an ink drawn
                    // opaque in the plot's colour would show there).
                    let other = p.ink;
                    let gone = render_drawer(which, 0.0, other);
                    assert!(
                        gone.chunks(4).all(|q| q[..3] == rgb8(other)),
                        "{mode:?} {which:?}: α 0 draws nothing"
                    );
                    let plot = p.display_bg_mid;
                    let (shown, mid) = (
                        render_drawer(which, 1.0, plot),
                        render_drawer(which, T, plot),
                    );
                    let f = Frames {
                        shown: &shown,
                        mid: &mid,
                        width: DEFAULT.width as i32,
                        ground,
                    };
                    for ink in drawer_inks(which, &shown, mode) {
                        let inside = check(&f, &ink, Check::Inside);
                        let edges = check(&f, &ink, Check::Edges);
                        println!("{}: {inside:?} {edges:?}", ink.what);
                    }
                    // A well's pixel clear of ink: the block at α ½ then the engaged well at α ½.
                    let o = drawer(which, DEFAULT).position();
                    let well = match which {
                        Which::Analyzer => {
                            let a = crate::hoverpanel::controls::Control::Pre.area();
                            Rectangle::new(o + Vector::new(a.x, a.y), a.size())
                        }
                        Which::Output => {
                            let look = output_look();
                            let toggles = crate::hoverpanel::output::toggles(o, &look, None, None);
                            toggles.first().expect("a toggle").well.rect
                        }
                    };
                    let at = (well.x + 3.0, (well.y + well.height / 2.0).floor());
                    let got = px(&mid, DEFAULT.width, at.0, at.1).map(f32::from);
                    let per_part = [p.hoverpanel_fill, p.bar_chip_on].iter().fold(
                        ground.map(f32::from),
                        |b, c| {
                            let a = c.a * T;
                            let c = rgb8(*c).map(f32::from);
                            [0, 1, 2].map(|i| (a * c[i] + (1.0 - a) * b[i]).round())
                        },
                    );
                    for i in 0..3 {
                        assert!(
                            (got[i] - per_part[i]).abs() <= 2.0,
                            "{mode:?} {which:?} the well per part: {got:?} vs {per_part:?}"
                        );
                    }
                }
            });
        }
    }
}
