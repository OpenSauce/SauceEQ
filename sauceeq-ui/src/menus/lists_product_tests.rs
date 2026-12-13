//! The layouts' menus and lists ("The two layouts" points 2 and 3):
//! the reference's `lists` are today's geometry, the product's equal them until parts b – d2 flip
//! their fields, and every reader takes its layout's. Part a's tests read no pixel; part b's
//! (`mod b`, the list form) read the product's frames through the app.
//!
//! Cites: the light box, the range list, the submenu, the shape menu and the
//! slope menu are measured; the right-click offset (1, 1) is SauceEQ's own.

use iced::{Point, Rectangle, Size};
use sauceeq_dsp::band::Shape;

use super::context::items::{Command, Row};
use super::context::{Laid, Place};
use super::{MenuKind, range};
use crate::regions::Regions;

/// The reference window, 1187 × 712.
pub(crate) const WINDOW: Size = Size::new(1187.0, 712.0);

/// Part b — the list form (its roles and
/// -27's sizes): the band, background and `?` menus and their submenus as the product draws them.
/// Expected values are the clauses' numbers, written out; every box comes from the layout
/// (`Laid::on`, `Place`, `widgets::list::row_parts`). (`list_pairs` and
/// `list_glyphs` go to a part b′: the brief's size rule.)
mod b {
    use std::sync::Arc;
    use std::time::Instant;

    use iced::advanced::clipboard;
    use iced::advanced::renderer::{Headless, Style};
    use iced::mouse::Button;
    use iced::theme::Base;
    use iced::{Color, Event, Pixels, Renderer, Theme, mouse, window};
    use iced_test::runtime::UserInterface;
    use iced_test::runtime::user_interface::Cache;
    use sauceeq_dsp::band::BandParams;

    use super::*;
    use crate::app::{Message, SauceApp};
    use crate::backend::{BandSlot, EqSnapshot, MockBackend};
    use crate::graph::draw::nodes;
    use crate::graph::layout::Layout;
    use crate::menus::context::{Target, items};
    use crate::menus::window_size::Lists;
    use crate::theme::{self, DARK, LIGHT, Mode, Palette};
    use crate::widgets::list::{self, row_parts};

    /// The product app in a 1187 × 712 window in `mode`, driven one event at a time as the shell
    /// drives it.
    struct Shell {
        app: SauceApp,
        mock: Arc<MockBackend>,
        renderer: Renderer,
        cache: Cache,
        cursor: mouse::Cursor,
        mode: Mode,
    }

    impl Shell {
        /// One band of `params` in band 1's slot, in `mode`.
        fn with(params: BandParams, mode: Mode) -> Self {
            let mut snapshot = EqSnapshot::default();
            let (used, solo) = (true, false);
            snapshot.bands[0] = BandSlot { used, params, solo };
            Self::of(snapshot, mode)
        }

        /// The app holding `snapshot`, in `mode`.
        fn of(snapshot: EqSnapshot, mode: Mode) -> Self {
            let mock = Arc::new(MockBackend::new(snapshot));
            let mut app = SauceApp::with_regions(mock.clone(), &Regions::PRODUCT).with_mode(mode);
            app.update(Message::Resized(WINDOW));
            let renderer = iced::futures::executor::block_on(<Renderer as Headless>::new(
                theme::FONT,
                Pixels(16.0),
                Some("tiny-skia"),
            ))
            .expect("headless renderer");
            let cursor = mouse::Cursor::Unavailable;
            let cache = Cache::default();
            Self {
                app,
                mock,
                renderer,
                cache,
                cursor,
                mode,
            }
        }

        fn send(&mut self, event: mouse::Event) {
            if let mouse::Event::CursorMoved { position } = event {
                self.cursor = mouse::Cursor::Available(position);
            }
            let (cache, cursor) = (std::mem::take(&mut self.cache), self.cursor);
            let mut messages = Vec::new();
            theme::in_mode(self.mode, || {
                let r = &mut self.renderer;
                let mut ui = UserInterface::build(self.app.view(), WINDOW, cache, r);
                let events = [Event::Mouse(event)];
                let _ = ui.update(&events, cursor, r, &mut clipboard::Null, &mut messages);
                self.cache = ui.into_cache();
            });
            for m in messages {
                self.app.update(m);
            }
        }

        fn to(&mut self, p: Point) {
            self.send(mouse::Event::CursorMoved { position: p });
        }

        fn click(&mut self, button: Button) {
            self.send(mouse::Event::ButtonPressed(button));
            self.send(mouse::Event::ButtonReleased(button));
        }

        /// A redraw pass and the frame's RGBA rows.
        fn frame(&mut self) -> Vec<u8> {
            let (cache, cursor) = (std::mem::take(&mut self.cache), self.cursor);
            theme::in_mode(self.mode, || {
                let r = &mut self.renderer;
                let mut ui = UserInterface::build(self.app.view(), WINDOW, cache, r);
                let redraw = [Event::Window(
                    window::Event::RedrawRequested(Instant::now()),
                )];
                let _ = ui.update(&redraw, cursor, r, &mut clipboard::Null, &mut Vec::new());
                let (theme, base) = (Theme::Dark, Theme::Dark.base());
                let style = Style {
                    text_color: base.text_color,
                };
                ui.draw(r, &theme, &style, cursor);
                let size = Size::new(WINDOW.width as u32, WINDOW.height as u32);
                let rgba = r.screenshot(size, 1.0, base.background_color);
                self.cache = ui.into_cache();
                rgba
            })
        }

        /// The band's dot centre.
        fn dot(&self) -> Point {
            let state = self.app.state();
            let layout = Layout::new(
                WINDOW,
                &Regions::PRODUCT,
                state.snapshot.display_range,
                state.view,
            );
            let band = state.snapshot.bands[0].params;
            let c = nodes::centre(&band, &layout);
            Point::new(c.x.floor() + 0.5, c.y.floor() + 0.5)
        }

        /// The open menu's rows, layout and place (the layer's own, `place_in_app`), row `sub`'s
        /// submenu open.
        fn menu(&self, sub: Option<usize>) -> (Vec<Row>, Laid, Place) {
            let open = self.app.context_menu().current().expect("a menu is open");
            let rows = items::rows(self.app.state(), open.target);
            let laid = Laid::on(&rows, &Regions::PRODUCT);
            let place = crate::menus::context::place_in_app(&self.app, &laid, sub, WINDOW);
            (rows, laid, place)
        }

        /// A right click on the band's dot: its band menu.
        fn band_menu(&mut self) -> (Vec<Row>, Laid, Place) {
            let dot = self.dot();
            self.to(dot);
            self.click(Button::Right);
            self.menu(None)
        }
    }

    /// A Bell at 1 kHz, +6 dB.
    fn bell() -> BandParams {
        BandParams {
            gain_db: 6.0,
            ..BandParams::default()
        }
    }

    /// The pixel at window (x, y) of `img`.
    fn px(img: &[u8], (x, y): (f32, f32)) -> [u8; 3] {
        let i = (y as usize * WINDOW.width as usize + x as usize) * 4;
        [img[i], img[i + 1], img[i + 2]]
    }

    /// `c` as the frame's bytes.
    fn rgb(c: Color) -> [u8; 3] {
        let [r, g, b, _] = c.into_rgba8();
        [r, g, b]
    }

    /// How close the pixel of `img` in `r` nearest to `c` comes to it: its largest channel
    /// difference (0: a pixel of exactly `c`). Text and glyph strokes are anti-aliased; their
    /// solid cores reach their ink.
    fn nearest(img: &[u8], r: Rectangle, c: Color) -> u8 {
        let want = rgb(c);
        let (xs, ys) = (
            r.x as u32..(r.x + r.width) as u32,
            r.y as u32..(r.y + r.height) as u32,
        );
        ys.flat_map(|y| xs.clone().map(move |x| (x as f32, y as f32)))
            .map(|p| {
                (0..3)
                    .map(|i| px(img, p)[i].abs_diff(want[i]))
                    .max()
                    .unwrap_or(0)
            })
            .min()
            .unwrap_or(u8::MAX)
    }

    /// The text line box of row `r` as a rectangle (from the text's left edge, 13 high).
    fn text_box(r: Rectangle, room: f32) -> Rectangle {
        let p = row_parts(r, false);
        Rectangle::new(
            Point::new(p.text_x, p.text_line.0),
            Size::new(room, p.text_line.1),
        )
    }

    /// The index of row `label` in `rows`.
    fn index(rows: &[Row], label: &str) -> usize {
        let i = rows.iter().position(|r| r.label() == Some(label));
        i.unwrap_or_else(|| panic!("no row {label}"))
    }

    /// Both modes and their palettes.
    const MODES: [(Mode, &Palette); 2] = [(Mode::Dark, &DARK), (Mode::Light, &LIGHT)];

    /// One form — h = 8 + Σ (21 · rows + 4) + 4 · (wells − 1) at the token widths: the
    /// band menu 150 × 225 (a Low Cut's 204), the background menu 155 × 183, the `?` menu 190 × 204,
    /// the shape submenu 150 × 222, the slope submenu 124 × 180 (eight slopes); the band menu's
    /// wells x 4 … 146 at y 4 … 71, 75 … 121, 125 … 192, 196 … 221.
    #[test]
    fn list_one_form_heights() {
        crate::theme::load_fonts();
        let p = &Regions::PRODUCT;
        let size = |rows: &[Row]| {
            let s = Laid::on(rows, p).size();
            (s.width, s.height)
        };
        let shell = Shell::with(bell(), Mode::Dark);
        let eq = shell.app.state();
        let band = eq.used_bands()[0];
        let band_rows = items::rows(eq, Target::Band(band));
        assert_eq!(size(&band_rows), (150.0, 225.0), "the band menu");
        let low_cut = Shell::with(BandParams::default_for(Shape::LowCut), Mode::Dark);
        let cut_rows = items::rows(low_cut.app.state(), Target::Band(band));
        assert_eq!(size(&cut_rows), (150.0, 204.0), "a Low Cut's");
        let background = items::rows(eq, Target::Background);
        assert_eq!(size(&background), (155.0, 183.0), "the background menu");
        let help = items::rows(eq, Target::Help(Some(Lists::fresh())));
        assert_eq!(size(&help), (190.0, 204.0), "the ? menu");
        let sub = |label: &str| band_rows[index(&band_rows, label)].submenu().expect("rows");
        assert_eq!(size(sub(items::SHAPE)), (150.0, 222.0), "the shape submenu");
        assert_eq!(size(sub(items::SLOPE)), (124.0, 180.0), "the slope submenu");
        let items = items::menu_items(&band_rows);
        let wells = list::wells(
            p.lists.form(),
            Rectangle::new(Point::ORIGIN, Size::new(150.0, 225.0)),
            &items,
        );
        let want = [(4.0, 67.0), (75.0, 46.0), (125.0, 67.0), (196.0, 25.0)]
            .map(|(y, h)| Rectangle::new(Point::new(4.0, y), Size::new(142.0, h)));
        assert_eq!(wells, want);
    }

    /// A row (w − 12) × 21 at list x 6; the check 14 × 14 at row x 5 … 19, y 3.5 …
    /// 17.5; the text from row x 26 (list x 32), its line box y 4 … 17; the submenu mark 13 × 13 at
    /// row x w − 33 … w − 20; a tag's right edge at row x w − 20; text room w − 46, 19 less on a
    /// submenu row — the band menu (w 150) opened at (500, 300).
    #[test]
    fn list_row_parts() {
        crate::theme::load_fonts();
        let shell = Shell::with(bell(), Mode::Dark);
        let eq = shell.app.state();
        let rows = items::rows(eq, Target::Band(eq.used_bands()[0]));
        let laid = Laid::on(&rows, &Regions::PRODUCT);
        let place = Place::new(Point::new(500.0, 300.0), &laid, None, WINDOW);
        let (x, y) = (place.outer.x, place.outer.y);
        let first = place.rows(&laid)[0];
        assert_eq!(
            first,
            Rectangle::new(Point::new(x + 6.0, y + 6.0), Size::new(138.0, 21.0))
        );
        let parts = row_parts(first, false);
        let (rx, ry) = (first.x, first.y);
        let at = |dx: f32, dy: f32, w: f32, h: f32| {
            Rectangle::new(Point::new(rx + dx, ry + dy), Size::new(w, h))
        };
        assert_eq!(parts.check, at(5.0, 3.5, 14.0, 14.0), "the check");
        assert_eq!(
            (parts.text_x, parts.text_line),
            (x + 32.0, (ry + 4.0, 13.0))
        );
        assert_eq!(
            parts.mark,
            at(150.0 - 33.0, 4.0, 13.0, 13.0),
            "the submenu mark"
        );
        assert_eq!(parts.tag_right, rx + 150.0 - 20.0, "the tag's right edge");
        assert_eq!(parts.text_room, 150.0 - 46.0);
        assert_eq!(row_parts(first, true).text_room, 150.0 - 46.0 - 19.0);
    }

    /// The eleven widths, and the five part b draws.
    #[test]
    fn list_widths() {
        use crate::widgets::list::*;
        assert_eq!(
            [
                MN_BG_W,
                MN_SIZE_W,
                MN_RANGE_W,
                MN_BAND_W,
                MN_SHAPE_W,
                MN_SLOPE_SUB_W
            ],
            [155.0, 132.0, 86.0, 150.0, 150.0, 124.0]
        );
        assert_eq!(
            [
                MN_HELP_W,
                MN_SCALE_W,
                MN_SLOPE_W,
                MN_CHOICE_W,
                MN_PRESET_MIN_W
            ],
            [190.0, 140.0, 120.0, 132.0, 138.0]
        );
        let t = TOKENS;
        assert_eq!(
            [t.band, t.background, t.shape_sub, t.slope_sub, t.help],
            [150.0, 155.0, 150.0, 124.0, 190.0]
        );
    }

    /// At rest the band menu's text in `--c-ink` and the `Shape` row's
    /// mark in `--c-ink-2` on the well, no row filled; between the wells the block's tone
    /// (`--mn-block`) on every pixel of the 4 px gap — no line.
    #[test]
    fn list_rest_and_gaps() {
        crate::theme::load_fonts();
        for (mode, p) in MODES {
            let mut shell = Shell::with(bell(), mode);
            let (rows, laid, place) = shell.band_menu();
            shell.to(Point::new(300.0, 650.0));
            let img = shell.frame();
            let rects = place.rows(&laid);
            let delete = rects[index(&rows, "Delete")];
            assert!(
                nearest(&img, text_box(delete, 40.0), p.menu_text) <= 8,
                "{mode:?}: ink"
            );
            let shape = rects[index(&rows, "Shape")];
            let mark = row_parts(shape, true).mark;
            assert!(nearest(&img, mark, p.ink_2) <= 8, "{mode:?}: the mark");
            for r in &rects {
                assert_eq!(
                    px(&img, (r.x + 2.0, r.y + 10.0)),
                    rgb(p.well),
                    "{mode:?}: no fill"
                );
            }
            // The gap under the first well: block y 71 … 74, list x 8 … 141.
            for dy in 71..75 {
                for dx in 8..142 {
                    let at = (place.outer.x + dx as f32, place.outer.y + dy as f32);
                    assert_eq!(px(&img, at), rgb(p.menu_bg), "{mode:?}: the gap at {at:?}");
                }
            }
        }
    }

    /// The pointed-at row fills `--mn-hover` (its pill at list x 14 on its centre
    /// line), its text `--mn-hover-text`; a left press held on it draws the same pixels. On the
    /// `?` menu a checked row's check is `--c-ink` at rest and `--mn-hover-text` pointed at.
    #[test]
    fn list_pointed_at_and_checked_rows() {
        crate::theme::load_fonts();
        for (mode, p) in MODES {
            let mut shell = Shell::with(bell(), mode);
            let (rows, laid, place) = shell.band_menu();
            let copy = place.rows(&laid)[index(&rows, "Copy")];
            shell.to(Point::new(copy.center_x(), copy.center_y()));
            let pointed = shell.frame();
            let pill = (place.outer.x + 14.0, copy.center_y());
            assert_eq!(
                px(&pointed, pill),
                rgb(p.menu_highlight),
                "{mode:?}: the pill"
            );
            let text = text_box(copy, 30.0);
            assert!(
                nearest(&pointed, text, p.menu_highlight_text) <= 8,
                "{mode:?}: text"
            );
            shell.send(mouse::Event::ButtonPressed(Button::Left));
            assert!(
                shell.app.context_menu().is_open(),
                "{mode:?}: chosen on the release"
            );
            assert!(
                shell.frame() == pointed,
                "{mode:?}: a held press draws the same pixels"
            );

            let mut shell = Shell::with(bell(), mode);
            shell.to(crate::bar::layout::help_rect(&Regions::PRODUCT, WINDOW).center());
            shell.click(Button::Left);
            let (_, laid, place) = shell.menu(None);
            let first = place.rows(&laid)[0];
            shell.to(Point::new(first.center_x(), place.outer.y + 2.0));
            let check = row_parts(first, false).check;
            assert!(
                nearest(&shell.frame(), check, p.menu_text) <= 8,
                "{mode:?}: the check"
            );
            shell.to(Point::new(first.center_x(), first.center_y()));
            let lit = shell.frame();
            assert!(
                nearest(&lit, check, p.menu_highlight_text) <= 8,
                "{mode:?}: lit check"
            );
        }
    }

    /// The open `?` menu in both modes: the `Hints` and `Frequency readout` rows (found by
    /// `help::row_of`, their labels read) each draw their check in `--c-ink` while the switch is
    /// on, and none while it is off; the other switch rows keep theirs either way.
    #[test]
    fn help_menu_hints_and_readout_checks_in_both_modes() {
        use crate::backend::DisplaySwitch::{Hints, ParamBox, Readout};
        use crate::menus::help;
        crate::theme::load_fonts();
        for (mode, p) in MODES {
            for on in [true, false] {
                let mut shell = Shell::with(bell(), mode);
                let switches = shell.app.state().switches;
                shell.app.state_mut().switches = switches.with(Hints, on).with(Readout, on);
                shell.to(crate::bar::layout::help_rect(&Regions::PRODUCT, WINDOW).center());
                shell.click(Button::Left);
                let (rows, laid, place) = shell.menu(None);
                shell.to(Point::new(place.outer.center_x(), place.outer.y + 2.0));
                let img = shell.frame();
                let rects = place.rows(&laid);
                for switch in [Hints, Readout, ParamBox] {
                    let i = help::row_of(switch);
                    assert_eq!(rows[i].label(), Some(help::label(switch)), "{mode:?}");
                    let check = row_parts(rects[i], false).check;
                    let d = nearest(&img, check, p.menu_text);
                    let want = on || switch == ParamBox;
                    assert_eq!(d <= 8, want, "{mode:?}, {switch:?} on {on}: {d}");
                }
            }
        }
    }

    /// `Paste` before a Copy is drawn in `--c-ink-3` and pointed at keeps that look: no
    /// pixel of its row changes from the pointer on the block's pad to the pointer on it.
    #[test]
    fn list_disabled_row_takes_no_fill() {
        crate::theme::load_fonts();
        for (mode, p) in MODES {
            let mut shell = Shell::with(bell(), mode);
            let (rows, laid, place) = shell.band_menu();
            let paste = place.rows(&laid)[index(&rows, items::PASTE)];
            shell.to(Point::new(paste.center_x(), place.outer.y + 2.0));
            let off = shell.frame();
            assert!(nearest(&off, text_box(paste, 34.0), p.menu_text_disabled) <= 8);
            shell.to(Point::new(paste.center_x(), paste.center_y()));
            let on = shell.frame();
            let (xs, ys) = (
                paste.x as u32..(paste.x + paste.width) as u32,
                paste.y as u32..(paste.y + paste.height) as u32,
            );
            for (x, y) in ys.flat_map(|y| xs.clone().map(move |x| (x as f32, y as f32))) {
                assert_eq!(px(&on, (x, y)), px(&off, (x, y)), "{mode:?}: at ({x}, {y})");
            }
        }
    }

    /// With the pointer moved into the shape submenu, the `Shape` row fills `--mn-open`
    /// (`theme::MENU_OPEN` = `--c-chip-hover`: the palette's `chip_hover`), its text `--c-ink`,
    /// its mark `--c-ink-2`.
    #[test]
    fn list_open_submenu_row() {
        crate::theme::load_fonts();
        assert_eq!(theme::MENU_OPEN, theme::CHIP_HOVER);
        for (mode, p) in MODES {
            let mut shell = Shell::with(bell(), mode);
            let (rows, laid, place) = shell.band_menu();
            let shape_i = index(&rows, "Shape");
            let shape = place.rows(&laid)[shape_i];
            shell.to(Point::new(shape.center_x(), shape.center_y()));
            let (_, laid, place) = shell.menu(Some(shape_i));
            let low_shelf = place.sub_rows(&laid)[1];
            shell.to(Point::new(
                low_shelf.center_x() + 20.0,
                low_shelf.center_y(),
            ));
            let img = shell.frame();
            let pill = (place.outer.x + 14.0, shape.center_y());
            assert_eq!(px(&img, pill), rgb(p.chip_hover), "{mode:?}: --mn-open");
            assert!(
                nearest(&img, text_box(shape, 30.0), p.menu_text) <= 8,
                "{mode:?}"
            );
            assert!(
                nearest(&img, row_parts(shape, true).mark, p.ink_2) <= 8,
                "{mode:?}"
            );
        }
    }

    /// The tag and the accent, drawn alone: a tag at the row's end in `--c-ink-2` (`--mn-hover-text`
    /// pointed at); a checked row's check in the accent when the list is given one (the shape and
    /// slope menus), in `--c-ink` in every context-layer list (none given).
    #[test]
    fn list_tag_and_accent() {
        use crate::widgets::menu::{MenuActionId, MenuItem};
        crate::theme::load_fonts();
        let row = |label: &str, checked| MenuItem::Action {
            label: label.to_owned(),
            checked,
            enabled: true,
            id: MenuActionId(0),
        };
        let items = vec![row("200%", false), row("100%", true)];
        let form = Regions::PRODUCT.lists.form();
        let outer = Rectangle::new(Point::new(100.0, 100.0), Size::new(140.0, 54.0));
        let rects: Vec<_> = crate::widgets::menu::item_rects_on(form, outer, &items).collect();
        let accent = Color::from_rgb8(0x20, 0xC0, 0x40);
        let draw = |state: list::ListState<'_>| {
            let program = Alone(|f: &mut iced::widget::canvas::Frame| {
                list::draw_list(f, form, outer, &items, state);
            });
            alone_frame(program)
        };
        let tag = Rectangle::new(
            Point::new(rects[0].x + 80.0, rects[0].y + 4.0),
            Size::new(42.0, 13.0),
        );
        let tags = [(0, "System")];
        let rest = draw(list::ListState {
            tags: &tags,
            ..Default::default()
        });
        assert!(nearest(&rest, tag, DARK.ink_2) <= 8, "the tag at rest");
        assert!(nearest(&rest, row_parts(rects[1], false).check, DARK.menu_text) <= 8);
        let lit = draw(list::ListState {
            lit: Some(0),
            tags: &tags,
            ..Default::default()
        });
        assert!(
            nearest(&lit, tag, DARK.menu_highlight_text) <= 8,
            "the tag pointed at"
        );
        let banded = draw(list::ListState {
            accent: Some(accent),
            ..Default::default()
        });
        assert!(
            nearest(&banded, row_parts(rects[1], false).check, accent) <= 8,
            "the accent"
        );
    }

    /// A canvas drawing `0` over the whole window, for [`alone_frame`].
    struct Alone<F>(F);

    impl<F: Fn(&mut iced::widget::canvas::Frame)> iced::widget::canvas::Program<()> for Alone<F> {
        type State = ();

        fn draw(
            &self,
            _: &(),
            renderer: &Renderer,
            _: &Theme,
            bounds: Rectangle,
            _: mouse::Cursor,
        ) -> Vec<iced::widget::canvas::Geometry> {
            let mut frame = iced::widget::canvas::Frame::new(renderer, bounds.size());
            (self.0)(&mut frame);
            vec![frame.into_geometry()]
        }
    }

    /// `program` drawn alone in a dark 1187 × 712 window: the frame's RGBA rows.
    fn alone_frame<F: Fn(&mut iced::widget::canvas::Frame)>(program: Alone<F>) -> Vec<u8> {
        let mut r = iced::futures::executor::block_on(<Renderer as Headless>::new(
            theme::FONT,
            Pixels(16.0),
            Some("tiny-skia"),
        ))
        .expect("headless renderer");
        let canvas = iced::widget::Canvas::new(program)
            .width(iced::Length::Fill)
            .height(iced::Length::Fill);
        let mut ui = UserInterface::build(
            iced::Element::<()>::from(canvas),
            WINDOW,
            Cache::default(),
            &mut r,
        );
        let base = Theme::Dark.base();
        let style = Style {
            text_color: base.text_color,
        };
        ui.draw(&mut r, &Theme::Dark, &style, mouse::Cursor::Unavailable);
        let size = Size::new(WINDOW.width as u32, WINDOW.height as u32);
        r.screenshot(size, 1.0, base.background_color)
    }

    /// A list appears with the press that opens it — the first frame after it
    /// shows the block and the disabled `Paste` already dim — and goes at once: the frame after
    /// Escape is the frame before the menu opened (the band already selected by a first opening),
    /// pixel for pixel.
    #[test]
    fn lists_at_once() {
        crate::theme::load_fonts();
        let p = &DARK;
        let mut shell = Shell::with(bell(), Mode::Dark);
        let dot = shell.dot();
        shell.to(dot);
        let close = |shell: &mut Shell| {
            // What Escape publishes (rule 5; `smoke_tests::context_menu` drives the key itself).
            let serial = shell.app.context_menu().current().expect("open").serial;
            let dismiss = crate::menus::context::Event::Dismiss(serial);
            shell.app.update(Message::ContextMenu(dismiss));
            assert!(shell.app.context_menu().current().is_none(), "closed");
        };
        shell.click(Button::Right);
        close(&mut shell);
        let before = shell.frame();
        shell.send(mouse::Event::ButtonPressed(Button::Right));
        let (rows, laid, place) = shell.menu(None);
        let first = shell.frame();
        let pad = (place.outer.center_x(), place.outer.y + 3.0);
        assert_eq!(
            px(&first, pad),
            rgb(p.menu_bg),
            "the block on the first frame"
        );
        let paste = place.rows(&laid)[index(&rows, items::PASTE)];
        assert!(nearest(&first, text_box(paste, 34.0), p.menu_text_disabled) <= 8);
        shell.send(mouse::Event::ButtonReleased(Button::Right));
        close(&mut shell);
        assert!(shell.frame() == before, "nothing of the list is left");
    }

    /// The lists' roles: `--c-well` dark `#0B0B0B`, light `#FFFFFF` (the palette's
    /// `well`); `--mn-open` = `--c-chip-hover`, dark `#2A2A2A`, light `#DDD6E6`.
    #[test]
    fn list_roles() {
        let hex = |c: Color| {
            let [r, g, b, _] = c.into_rgba8();
            (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
        };
        assert_eq!(
            (hex(DARK.well), hex(LIGHT.well)),
            (0x0B0B0B, 0xFFFFFF),
            "--c-well"
        );
        assert_eq!(hex(theme::MENU_OPEN), 0x2A2A2A, "--mn-open");
        assert_eq!(
            (hex(DARK.chip_hover), hex(LIGHT.chip_hover)),
            (0x2A2A2A, 0xDDD6E6)
        );
        assert_eq!(theme::MENU_EDGE_W, 1.5, "--sw-mn-edge");
    }

    /// Pairs M01 … M08, WCAG 2 contrast from the palette fields
    /// `draw_list` paints (± 0.005), light / dark: M01 the text and M02 the check, `--c-ink` on
    /// the well, 17.72 / 17.58; M03 `--c-ink-2` (submenu mark, tag) on the well, 7.15 / 9.18; M04
    /// `--mn-hover-text` on `--mn-hover`, 4.64 / 6.90; M05 `--mn-hover` on the well, 4.64 / 6.90;
    /// M06 `--c-ink` on `--mn-open`, 12.52 / 12.82; M07 `--c-ink-2` on `--mn-open`, 5.05 / 6.69;
    /// M08 `--c-ink-3` (disabled) on the well, 4.32 / 4.09 (floor 3, a dimmed state). The block
    /// over stacked fills is not a pair here: its dark 1.197 over a stack holding a bypassed
    /// band's fill (M34) is a named open case, for the user at
    /// the freeze.
    #[test]
    fn list_pairs() {
        use crate::theme::ds2_tests::contrast;
        type Pair = (
            &'static str,
            fn(&Palette) -> Color,
            fn(&Palette) -> Color,
            f64,
            f64,
            f64,
        );
        let pairs: [Pair; 8] = [
            (
                "M01 text / well",
                |p| p.menu_text,
                |p| p.well,
                17.72,
                17.58,
                4.5,
            ),
            (
                "M02 check / well",
                |p| p.menu_text,
                |p| p.well,
                17.72,
                17.58,
                3.0,
            ),
            ("M03 ink-2 / well", |p| p.ink_2, |p| p.well, 7.15, 9.18, 4.5),
            (
                "M04 hover text / hover",
                |p| p.menu_highlight_text,
                |p| p.menu_highlight,
                4.64,
                6.90,
                4.5,
            ),
            (
                "M05 hover / well",
                |p| p.menu_highlight,
                |p| p.well,
                4.64,
                6.90,
                3.0,
            ),
            (
                "M06 ink / open",
                |p| p.menu_text,
                |p| p.chip_hover,
                12.52,
                12.82,
                4.5,
            ),
            (
                "M07 ink-2 / open",
                |p| p.ink_2,
                |p| p.chip_hover,
                5.05,
                6.69,
                3.0,
            ),
            (
                "M08 ink-3 / well",
                |p| p.menu_text_disabled,
                |p| p.well,
                4.32,
                4.09,
                3.0,
            ),
        ];
        for (name, fg, bg, light, dark, floor) in pairs {
            for (p, want, mode) in [(&LIGHT, light, "light"), (&DARK, dark, "dark")] {
                let got = contrast(fg(p), bg(p));
                assert!(
                    (got - want).abs() <= 0.005,
                    "{name} {mode}: {got:.3} vs {want}"
                );
                assert!(got >= floor, "{name} {mode}: {got:.3} under {floor}");
            }
        }
    }

    /// The list glyphs: a list draws the glyph module's chevron right at 13
    /// px as a submenu row's mark and its check mark at 14 px in a checked row's check column,
    /// both stroked by `--sw-glyph` 2.2 per 16 units (1.7875 and 1.925 px); an unchecked action
    /// and a separator carry none. The path data are the clauses' (`M6 3.5 L10.5 8 L6 12.5`,
    /// `M3.4 8.6 L6.6 11.6 L12.6 4.6`, box 16 × 16), the boxes the row parts' (check at row x 5 … 19,
    /// y 3.5 … 17.5; mark at row x w − 33 … w − 20, y 4 … 17, for a list w wide: on the `?`
    /// menu's first row, w 190, the row x 999 … 1177).
    #[test]
    fn list_glyphs() {
        use crate::glyphs::{self, Op, Paint, Part, Shape};
        use crate::widgets::menu::{MenuActionId, MenuItem};
        let stroked = |d: &'static str| Part {
            shape: Shape::Path(d),
            paint: Paint::Stroke,
        };
        for (g, data) in [
            (&glyphs::CHEVRON_RIGHT, "M6 3.5 L10.5 8 L6 12.5"),
            (&glyphs::CHECK, "M3.4 8.6 L6.6 11.6 L12.6 4.6"),
        ] {
            assert_eq!((g.box_w, g.box_h), (16.0, 16.0), "{data}: box");
            assert_eq!(g.paths, &[stroked(data)][..]);
        }
        let action = |checked| MenuItem::Action {
            label: "Hover box".to_owned(),
            checked,
            enabled: true,
            id: MenuActionId(0),
        };
        let submenu = MenuItem::Submenu {
            label: "Shape".to_owned(),
            items: vec![action(false)],
        };
        // The `?` menu's first row on the product: 178 × 21 at (999, 33).
        let row = Rectangle::new(Point::new(999.0, 33.0), Size::new(178.0, 21.0));
        let parts = |item: &MenuItem| row_parts(row, matches!(item, MenuItem::Submenu { .. }));
        let cases = [
            (action(true), &glyphs::CHECK, (1004.0, 36.5, 14.0), 1.925),
            (
                submenu,
                &glyphs::CHEVRON_RIGHT,
                (1156.0, 37.0, 13.0),
                1.7875,
            ),
        ];
        for (item, want, (x, y, side), width) in cases {
            let (g, at) = list::row_glyph(&item, &parts(&item)).expect("a glyph");
            assert!(std::ptr::eq(g, want), "{item:?}: the glyph module's");
            assert_eq!(at, Rectangle::new(Point::new(x, y), Size::new(side, side)));
            let drawn: Vec<Op> = glyphs::ops(
                g,
                at.position(),
                at.size(),
                list::GLYPH_RULE,
                Color::WHITE,
                Color::BLACK,
            )
            .collect();
            assert_eq!(drawn.len(), 1, "{item:?}: one stroke");
            let Op::Stroke { width: got, .. } = &drawn[0] else {
                panic!("{item:?}: stroked");
            };
            assert!((*got - width).abs() < 1e-5, "{item:?}: {got} vs {width}");
        }
        for item in [action(false), MenuItem::Separator] {
            assert!(list::row_glyph(&item, &parts(&item)).is_none(), "{item:?}");
        }
    }

    /// The window margin (part b's cases are the sizes only; part c adds the places): each list part b
    /// draws fits 4 px inside every edge of the smallest window, 920 × 384.
    #[test]
    fn lists_inside_and_covering() {
        crate::theme::load_fonts();
        let shell = Shell::with(bell(), Mode::Dark);
        let eq = shell.app.state();
        let band = items::rows(eq, Target::Band(eq.used_bands()[0]));
        let mut lists = vec![
            band.clone(),
            items::rows(eq, Target::Background),
            items::rows(eq, Target::Help(Some(Lists::fresh()))),
        ];
        lists.extend(band.iter().filter_map(Row::submenu).map(<[Row]>::to_vec));
        assert_eq!(lists.len(), 5);
        for rows in lists {
            let s = Laid::on(&rows, &Regions::PRODUCT).size();
            assert!(s.width <= 920.0 - 8.0 && s.height <= 384.0 - 8.0, "{s:?}");
        }
    }

    /// The press areas of the band menu and the shape submenu on the product layout, through the
    /// app (the brief's item 3). Pressing and releasing on the block's 4 px pad, on a well's 2 px
    /// pad (a row's top − 1, a well's last row + 1, the well's side columns) or on any of a
    /// separator's 8 rows (well pad 2 + gap 4 + well pad 2) chooses nothing: no backend call, no
    /// undo state, no parameter change, and the list stays open. Pressing on a row's first or last
    /// column (list x 6, w − 7) or its first or last pixel row runs that row's command. The rows
    /// tested are the band menu's `Bypass`, `Flip gain` and `Delete` and the shape submenu's
    /// `Low Shelf`. The offsets are the clause's: the band menu is 150 × 225 (`Bypass`,
    /// `Dynamic`, `Flip gain` in its first well),
    /// with rows from y 6 at the 21 pitch in wells y 4 … 70, 75 … 120, 125 … 191 and 196 … 220,
    /// separators at y 69, 119 and 190; the shape submenu is 150 × 222, ten rows in one well.
    #[test]
    fn list_press_areas_on_the_product() {
        crate::theme::load_fonts();
        // The pixel at list (dx, dy) of the list at `o`, by its centre.
        let at = |o: Rectangle, dx: f32, dy: f32| Point::new(o.x + dx + 0.5, o.y + dy + 0.5);
        let undo = |s: &Shell| s.app.state().undo.past.len();
        let nothing = |s: &mut Shell, p: Point, what: &str| {
            let calls = s.mock.calls().len();
            let (depth, before) = (undo(s), s.app.state().snapshot.clone());
            s.to(p);
            s.click(Button::Left);
            assert!(s.app.context_menu().is_open(), "{what} {p:?}: still open");
            assert_eq!(s.mock.calls().len(), calls, "{what} {p:?}: no call");
            assert_eq!(undo(s), depth, "{what} {p:?}: no undo state");
            assert_eq!(s.app.state().snapshot, before, "{what} {p:?}: no change");
        };
        // A press and release at band-menu offset (dx, dy) on a fresh app; the band afterwards.
        let command = |dx: f32, dy: f32| {
            let mut s = Shell::with(bell(), Mode::Dark);
            let (_, _, place) = s.band_menu();
            s.to(at(place.outer, dx, dy));
            s.click(Button::Left);
            assert!(
                !s.app.context_menu().is_open(),
                "({dx}, {dy}): the row closes it"
            );
            assert_eq!(undo(&s), 1, "({dx}, {dy}): one undo state");
            s.mock.assert_bracketed();
            s.app.state().snapshot.bands[0]
        };

        // The band menu: what chooses nothing.
        let mut shell = Shell::with(bell(), Mode::Dark);
        let (rows, laid, place) = shell.band_menu();
        let o = place.outer;
        assert_eq!((o.width, o.height), (150.0, 225.0));
        let rects = place.rows(&laid);
        let seps: Vec<f32> = (0..rows.len())
            .filter(|&i| rows[i].label().is_none())
            .map(|i| {
                assert_eq!(rects[i].height, 8.0, "a separator's rows");
                rects[i].y - o.y
            })
            .collect();
        assert_eq!(seps, [69.0, 119.0, 190.0]);
        let pads = [
            ((2.0, 16.0), "the block's pad, left"),
            ((147.0, 16.0), "the block's pad, right"),
            ((75.0, 2.0), "the block's pad, top"),
            ((75.0, 222.0), "the block's pad, bottom"),
            ((5.0, 16.0), "a well's pad, left"),
            ((144.0, 16.0), "a well's pad, right"),
            ((75.0, 5.0), "a well's pad, a row's top − 1"),
            ((75.0, 219.0), "a well's pad, its last row + 1"),
        ];
        for ((dx, dy), what) in pads {
            nothing(&mut shell, at(o, dx, dy), what);
        }
        for y in seps {
            for dy in 0..8 {
                nothing(&mut shell, at(o, 75.0, y + dy as f32), "a separator");
            }
        }

        // The band menu: a row's first and last column and pixel row run its command.
        assert_eq!(rows[0].command(), Some(Command::Bypass));
        assert_eq!(rows[1].command(), Some(Command::Dynamic));
        assert_eq!(rows[2].command(), Some(Command::InvertGain));
        for (dx, dy) in [(6.0, 16.0), (143.0, 16.0), (75.0, 6.0), (75.0, 26.0)] {
            assert!(!command(dx, dy).params.enabled, "Bypass at ({dx}, {dy})");
        }
        for dy in [48.0, 68.0] {
            assert_eq!(command(75.0, dy).params.gain_db, -6.0, "Flip gain at {dy}");
        }
        assert_eq!(rows[11].command(), Some(Command::Delete));
        for dy in [198.0, 218.0] {
            assert!(!command(75.0, dy).used, "Delete at {dy}");
        }

        // The shape submenu, opened by pointing at the `Shape` row (y 77 … 97).
        let shape_i = index(&rows, items::SHAPE);
        let sub_rows = rows[shape_i].submenu().expect("the shape submenu");
        assert_eq!(sub_rows[1].command(), Some(Command::Shape(Shape::LowShelf)));
        let open_sub = |s: &mut Shell| {
            let (_, _, place) = s.menu(None);
            s.to(at(place.outer, 75.0, 87.0));
            let (_, _, place) = s.menu(Some(shape_i));
            place.sub.expect("the submenu is open").1
        };
        let sub = open_sub(&mut shell);
        assert_eq!((sub.width, sub.height), (150.0, 222.0));
        let pads = [
            ((2.0, 100.0), "the submenu's block pad, left"),
            ((147.0, 100.0), "the submenu's block pad, right"),
            ((75.0, 2.0), "the submenu's block pad, top"),
            ((75.0, 219.0), "the submenu's block pad, bottom"),
            ((5.0, 100.0), "the submenu's well pad, left"),
            ((144.0, 100.0), "the submenu's well pad, right"),
            ((75.0, 5.0), "the submenu's well pad, a row's top − 1"),
            ((75.0, 216.0), "the submenu's well pad, its last row + 1"),
        ];
        for ((dx, dy), what) in pads {
            let sub = open_sub(&mut shell);
            nothing(&mut shell, at(sub, dx, dy), what);
        }
        // `Low Shelf`, the submenu's row 2 (y 27 … 47).
        for (dx, dy) in [(6.0, 37.0), (143.0, 37.0), (75.0, 27.0), (75.0, 47.0)] {
            let mut s = Shell::with(bell(), Mode::Dark);
            s.band_menu();
            let sub = open_sub(&mut s);
            s.to(at(sub, dx, dy));
            s.click(Button::Left);
            let what = format!("Low Shelf at ({dx}, {dy})");
            assert!(!s.app.context_menu().is_open(), "{what}: closes");
            assert_eq!(undo(&s), 1, "{what}: one undo state");
            let shape = s.app.state().snapshot.bands[0].params.shape;
            assert_eq!(shape, Shape::LowShelf, "{what}");
        }
    }

    /// The built audit's renders (the brief's item 8): `<mode>-<state>.png` in the directory
    /// `MENU_REVIEW_RENDERS` names — the band menu at rest, a row pointed at, the shape submenu open
    /// (the pointer in it), a dimmed row pointed at; the background menu with a band and with
    /// none; the `?` menu with every switch on and with one off. Each cropped to its menus with a
    /// 24 px margin. Run by hand with `--ignored --features render`.
    #[cfg(feature = "render")]
    #[test]
    #[ignore = "writes review renders to $MENU_REVIEW_RENDERS"]
    fn menu_b_review_renders() {
        use crate::scenes::render::{self, Rendered};
        let dir =
            std::env::var("MENU_REVIEW_RENDERS").expect("MENU_REVIEW_RENDERS names the directory");
        let dir = std::path::Path::new(&dir);
        crate::theme::load_fonts();
        let save = |shell: &mut Shell, name: &str, tag: &str, area: Rectangle| {
            let img = shell.frame();
            let a = area
                .expand(24.0)
                .intersection(&Rectangle::with_size(WINDOW));
            let a = a.expect("on the window");
            let (x0, y0, w, h) = (a.x as u32, a.y as u32, a.width as u32, a.height as u32);
            let mut rgba = Vec::new();
            for y in y0..y0 + h {
                let row = (y * WINDOW.width as u32 + x0) as usize * 4;
                rgba.extend_from_slice(&img[row..row + w as usize * 4]);
            }
            let png = render::encode_png(&Rendered {
                width: w,
                height: h,
                rgba,
            })
            .expect("encoded");
            let path = dir.join(format!("{tag}-{name}.png"));
            render::write_png(&path, &png).expect("written");
        };
        let span = |place: &Place| {
            place
                .sub
                .map_or(place.outer, |(_, s)| place.outer.union(&s))
        };
        for (mode, tag) in [(Mode::Dark, "dark"), (Mode::Light, "light")] {
            let mut shell = Shell::with(bell(), mode);
            let (rows, laid, place) = shell.band_menu();
            shell.to(Point::new(place.outer.center_x(), place.outer.y + 2.0));
            save(&mut shell, "band-rest", tag, place.outer);
            let rects = place.rows(&laid);
            let copy = rects[index(&rows, items::COPY)];
            shell.to(Point::new(copy.center_x(), copy.center_y()));
            save(&mut shell, "band-pointed", tag, place.outer);
            let paste = rects[index(&rows, items::PASTE)];
            shell.to(Point::new(paste.center_x(), paste.center_y()));
            save(&mut shell, "band-dimmed", tag, place.outer);
            let shape_i = index(&rows, items::SHAPE);
            let shape = rects[shape_i];
            shell.to(Point::new(shape.center_x(), shape.center_y()));
            let (_, laid, place) = shell.menu(Some(shape_i));
            let low_shelf = place.sub_rows(&laid)[1];
            shell.to(Point::new(low_shelf.center_x(), low_shelf.center_y()));
            save(&mut shell, "band-shape-open", tag, span(&place));

            let mut shell = Shell::with(bell(), mode);
            shell.to(Point::new(250.0, 520.0));
            shell.click(Button::Right);
            let (_, _, place) = shell.menu(None);
            save(&mut shell, "background", tag, place.outer);
            let mut shell = Shell::of(EqSnapshot::default(), mode);
            shell.to(Point::new(250.0, 520.0));
            shell.click(Button::Right);
            let (_, _, place) = shell.menu(None);
            save(&mut shell, "background-no-band", tag, place.outer);

            let help = crate::bar::layout::help_rect(&Regions::PRODUCT, WINDOW).center();
            let mut shell = Shell::with(bell(), mode);
            shell.to(help);
            shell.click(Button::Left);
            let (_, laid, place) = shell.menu(None);
            save(&mut shell, "help-on", tag, place.outer);
            let second = place.rows(&laid)[1];
            shell.to(Point::new(second.center_x(), second.center_y()));
            shell.click(Button::Left);
            shell.to(help);
            shell.click(Button::Left);
            shell.to(Point::new(place.outer.center_x(), place.outer.y + 2.0));
            save(&mut shell, "help-one-off", tag, place.outer);
        }
    }

    /// Part c — the places and the menus' rows (the band,
    /// background and `?` menus' places) and the product checks of "Function that must not
    /// change" (c). Inside `b` for its app driver; expected values are the clauses' numbers.
    mod c {
        use super::*;
        use crate::backend::DisplaySwitch;
        use crate::menus::context::BoxAt;
        use crate::model::EqState;

        /// The smallest window.
        const SMALL: Size = Size::new(920.0, 384.0);

        /// A box at (x, y), 126 × 54 (the narrowest), its band-menu button at box (106, 34),
        /// 15 × 16; `below`: under its node.
        fn boxed(x: f32, y: f32, below: bool) -> BoxAt {
            let button = Rectangle::new(Point::new(x + 106.0, y + 34.0), Size::new(15.0, 16.0));
            BoxAt {
                rect: Rectangle::new(Point::new(x, y), Size::new(126.0, 54.0)),
                below,
                button: Some(button),
                takes_pointer: true,
            }
        }

        fn r(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
            Rectangle::new(Point::new(x, y), Size::new(w, h))
        }

        /// An EQ holding one band of `params`.
        fn eq_with(params: BandParams) -> EqState {
            let mut eq = EqState::default();
            eq.create_band(params).expect("a free band");
            eq
        }

        /// The band menu of `params`' band, laid out on the product.
        fn band_laid(params: BandParams) -> Laid {
            let eq = eq_with(params);
            let rows = items::rows(&eq, Target::Band(eq.used_bands()[0]));
            Laid::on(&rows, &Regions::PRODUCT)
        }

        /// The outer rect of `laid` opened at the pixel `(x, y)` in `window`, the box `shown`.
        fn at(laid: &Laid, (x, y): (f32, f32), window: Size, shown: Option<&BoxAt>) -> Rectangle {
            Place::opened(Point::new(x + 0.5, y + 0.5), laid, None, window, shown).outer
        }

        /// Whether `a` and `b` share no pixel.
        fn apart(a: Rectangle, b: Rectangle) -> bool {
            a.x >= b.x + b.width
                || a.x + a.width <= b.x
                || a.y >= b.y + b.height
                || a.y + a.height <= b.y
        }

        /// `O` keeps 4 px from every edge of `window`.
        fn inside(o: Rectangle, window: Size) -> bool {
            o.x >= 4.0
                && o.y >= 4.0
                && o.x + o.width <= window.width - 4.0
                && o.y + o.height <= window.height - 4.0
        }

        /// The band menu (Bell 150 × 225, Low Cut 150 × 204): from a dot, down while
        /// the press ≤ H − 229 (483; a Low Cut's 504) with the box above, up while it is ≥ 229
        /// with the box below, flipped left past W − 4 (press x > 1033), beside the box (its
        /// right edge + 4, else its left edge − 4) when that side has no room, its top the press
        /// row then the window margin; H 384: down while the press ≤ 155. From the button: its top 2 px
        /// under the box, its left at box x 106; over the box (bottom = its top − 2) with no room
        /// below; flipped to the button's right edge past W − 4; beside with no room either way.
        /// Never on the box, always 4 px inside.
        #[test]
        fn band_menu_places() {
            crate::theme::load_fonts();
            let bell = band_laid(bell());
            let cut = band_laid(BandParams::default_for(Shape::LowCut));
            assert_eq!(bell.size(), Size::new(150.0, 225.0));
            assert_eq!(cut.size(), Size::new(150.0, 204.0));
            let (above, below) = (boxed(300.0, 400.0, false), boxed(300.0, 230.0, true));
            let (right, far) = (boxed(900.0, 230.0, false), boxed(1000.0, 120.0, true));
            let (low, small) = (boxed(300.0, 460.0, false), boxed(300.0, 100.0, false));
            let (under, edge) = (boxed(300.0, 200.0, true), boxed(1000.0, 200.0, true));
            let tight = boxed(300.0, 160.0, true);
            let (b, c, w, s) = (&bell, &cut, WINDOW, SMALL);
            // (what, menu, the pressed pixel, window, box, the menu's top-left)
            let cases = [
                (
                    "down at H − 229",
                    b,
                    [320.0, 483.0],
                    w,
                    above,
                    [320.0, 483.0],
                ),
                ("beside at 484", b, [320.0, 484.0], w, above, [430.0, 483.0]),
                ("up at 229", b, [320.0, 229.0], w, below, [320.0, 4.0]),
                ("beside at 228", b, [320.0, 228.0], w, below, [430.0, 228.0]),
                (
                    "down at x 1033",
                    b,
                    [1033.0, 300.0],
                    w,
                    right,
                    [1033.0, 300.0],
                ),
                (
                    "flipped at x 1034",
                    b,
                    [1034.0, 300.0],
                    w,
                    right,
                    [884.0, 300.0],
                ),
                (
                    "beside, left of it",
                    b,
                    [1100.0, 100.0],
                    w,
                    far,
                    [846.0, 100.0],
                ),
                (
                    "Low Cut down at 504",
                    c,
                    [320.0, 504.0],
                    w,
                    above,
                    [320.0, 504.0],
                ),
                (
                    "Low Cut beside at 505",
                    c,
                    [320.0, 505.0],
                    w,
                    above,
                    [430.0, 504.0],
                ),
                (
                    "H 384: down at 155",
                    b,
                    [320.0, 155.0],
                    s,
                    small,
                    [320.0, 155.0],
                ),
                (
                    "H 384: beside at 156",
                    b,
                    [320.0, 156.0],
                    s,
                    small,
                    [430.0, 155.0],
                ),
                (
                    "button: under the box",
                    b,
                    [406.0, 250.0],
                    w,
                    under,
                    [406.0, 256.0],
                ),
                (
                    "button: over the box",
                    b,
                    [406.0, 510.0],
                    w,
                    low,
                    [406.0, 233.0],
                ),
                (
                    "button: flipped left",
                    b,
                    [1106.0, 250.0],
                    w,
                    edge,
                    [971.0, 256.0],
                ),
                (
                    "button: beside",
                    b,
                    [406.0, 210.0],
                    s,
                    tight,
                    [430.0, 155.0],
                ),
            ];
            for (what, laid, [x, y], window, shown, [left, top]) in cases {
                let o = at(laid, (x, y), window, Some(&shown));
                let want = Rectangle::new(Point::new(left, top), laid.size());
                assert_eq!(o, want, "{what}");
                assert!(apart(o, shown.rect), "{what}: on the box");
                assert!(inside(o, window), "{what}: inside");
            }
            // No box shown (the `Hover box` switch off): at the press, as the background menu.
            assert_eq!(
                at(&bell, (320.0, 505.0), WINDOW, None),
                r(320.0, 280.0, 150.0, 225.0)
            );
        }

        /// The background menu (155 × 183): top-left at the press, flipped left for
        /// x > W − 159 (1028; 761 at W 920), up for y > H − 187 (525; 197 at H 384); it reads no
        /// box; 4 px inside.
        #[test]
        fn background_menu_flips() {
            crate::theme::load_fonts();
            let eq = eq_with(bell());
            let laid = Laid::on(&items::rows(&eq, Target::Background), &Regions::PRODUCT);
            assert_eq!(laid.size(), Size::new(155.0, 183.0));
            let cases = [
                ((1028.0, 525.0), WINDOW, r(1028.0, 525.0, 155.0, 183.0)),
                ((1029.0, 300.0), WINDOW, r(874.0, 300.0, 155.0, 183.0)),
                ((300.0, 526.0), WINDOW, r(300.0, 343.0, 155.0, 183.0)),
                ((761.0, 197.0), SMALL, r(761.0, 197.0, 155.0, 183.0)),
                ((762.0, 198.0), SMALL, r(607.0, 15.0, 155.0, 183.0)),
            ];
            for (press, window, want) in cases {
                let o = at(&laid, press, window, None);
                assert_eq!(o, want, "{press:?} in {window:?}");
                assert!(inside(o, window), "{press:?}: inside");
            }
            let shown = boxed(300.0, 230.0, true);
            assert_eq!(
                at(&laid, (320.0, 300.0), WINDOW, Some(&shown)),
                r(320.0, 300.0, 155.0, 183.0),
                "no box read"
            );
        }

        /// The band menu's place through the app (the box stays shown): a right press on a Bell's dot
        /// at node heights from the plot's top to its bottom opens the menu on the side its box
        /// leaves, never on the box and 4 px inside the window.
        #[test]
        fn band_menu_through_the_app() {
            crate::theme::load_fonts();
            let mut seen = Vec::new();
            for gain_db in [11.5, 6.0, 0.0, -6.0, -11.5] {
                let params = BandParams {
                    gain_db,
                    ..BandParams::default()
                };
                let mut shell = Shell::with(params, Mode::Dark);
                let dot = shell.dot();
                let (_, _, place) = shell.band_menu();
                let open = shell.app.context_menu().current().expect("open");
                let shown =
                    BoxAt::for_menu(open.target, shell.app.param_display().as_ref(), WINDOW);
                let shown = shown.expect("the box stays shown");
                let (o, b) = (place.outer, shown.rect);
                assert!(apart(o, b), "{gain_db} dB: {o:?} on the box {b:?}");
                assert!(inside(o, WINDOW), "{gain_db} dB: inside");
                let (x, y) = (dot.x.floor(), dot.y.floor());
                let side = if o.x == b.x + b.width + 4.0 || o.x + o.width == b.x - 4.0 {
                    "beside"
                } else if o.x == x && o.y == y {
                    "down"
                } else if o.x == x && o.y + o.height == y {
                    "up"
                } else {
                    "elsewhere"
                };
                println!(
                    "{gain_db} dB: node y {y}, box {b:?} below {}, {side}",
                    shown.below
                );
                seen.push((y, shown.below, side));
            }
            // The clause's bands at H 712 (the press within 10.76 px of y_n): beside for a box
            // below a node at y_n < 135.5; down for a box above pressed at ≤ 504; up for a box
            // below a node at 301 < y_n < 450.5; beside for a box above pressed below 504.
            let want = [
                (88.0, true, "beside"),
                (190.0, false, "down"),
                (301.0, false, "down"),
                (412.0, true, "up"),
                (514.0, false, "beside"),
            ];
            assert_eq!(seen, want);
        }

        /// The box's band-menu button on the product (the slice's "Function that must not change", c): a click on
        /// the box's band-menu button opens the band menu at box bottom + 2, its left on the
        /// button's (box x 106), clear of the box.
        #[test]
        fn from_the_box_button() {
            crate::theme::load_fonts();
            let mut shell = Shell::with(bell(), Mode::Dark);
            let dot = shell.dot();
            shell.to(dot);
            let model = shell.app.param_display().expect("the box is shown");
            let shown = BoxAt::of(&model, WINDOW);
            let button = shown.button.expect("the band-menu button");
            assert_eq!(button.x - shown.rect.x, 106.0, "box x 106");
            shell.to(button.center());
            shell.click(Button::Left);
            let open = shell
                .app
                .context_menu()
                .current()
                .expect("the band menu opened");
            assert_eq!(open.target, Target::Band(model.band));
            let (_, _, place) = shell.menu(None);
            let b = shown.rect;
            assert_eq!(
                place.outer,
                r(button.x, b.y + b.height + 2.0, 150.0, 225.0),
                "under the box"
            );
        }

        /// Rule 2 on the product (the slice's "The two layouts", `context_offset` (0, 0)): the
        /// menu opens at the pressed pixel, so the opening right release lands on the block's
        /// pad where the menu lies under it, and chooses nothing either way: the menu stays open,
        /// no backend call, no undo state.
        #[test]
        fn the_opening_release_lands_on_the_pad() {
            crate::theme::load_fonts();
            for (gain_db, press) in [(6.0, None), (-11.5, None), (6.0, Some((250.5, 300.5)))] {
                let params = BandParams {
                    gain_db,
                    ..BandParams::default()
                };
                let mut shell = Shell::with(params, Mode::Dark);
                let p = press.map_or_else(|| shell.dot(), |(x, y)| Point::new(x, y));
                shell.to(p);
                shell.send(mouse::Event::ButtonPressed(Button::Right));
                let (rows, laid, place) = shell.menu(None);
                let o = place.outer;
                let on_block = o.contains(p);
                if on_block {
                    let (dx, dy) = (p.x - o.x, p.y - o.y);
                    assert!(dx < 4.0 || dy < 4.0, "{p:?}: on the block's pad");
                    assert!(!place.rows(&laid).iter().any(|r| r.contains(p)), "no row");
                }
                let (calls, depth) = (shell.mock.calls().len(), shell.app.state().undo.past.len());
                shell.send(mouse::Event::ButtonReleased(Button::Right));
                assert!(shell.app.context_menu().is_open(), "{p:?}: still open");
                assert_eq!(shell.mock.calls().len(), calls, "{p:?}: no call");
                assert_eq!(
                    shell.app.state().undo.past.len(),
                    depth,
                    "{p:?}: no undo state"
                );
                println!("{p:?}: on the block {on_block}, {} rows", rows.len());
                assert_eq!(
                    on_block,
                    gain_db > 0.0,
                    "{p:?}: down / right from the press"
                );
            }
        }

        /// A submenu's first row level with its parent row, 2 px right of the parent
        /// block (2 px left of it past W − 4); the shape submenu 150 × 222, the slope submenu 124
        /// × (21 n + 12) — a Bell's 8 rows 180, a Low Cut's 11 rows 243.
        #[test]
        fn submenus_open_level_with_their_parent_row() {
            crate::theme::load_fonts();
            for (params, label, size) in [
                (bell(), items::SHAPE, Size::new(150.0, 222.0)),
                (bell(), items::SLOPE, Size::new(124.0, 180.0)),
                (
                    BandParams::default_for(Shape::LowCut),
                    items::SLOPE,
                    Size::new(124.0, 243.0),
                ),
            ] {
                let mut shell = Shell::with(params, Mode::Dark);
                let (rows, laid, place) = shell.band_menu();
                let i = index(&rows, label);
                let parent = place.rows(&laid)[i];
                shell.to(parent.center());
                let (_, laid, place) = shell.menu(Some(i));
                let (_, sub) = place.sub.expect("the submenu is open");
                let o = place.outer;
                assert_eq!(sub.size(), size, "{label}");
                assert_eq!(
                    sub.x,
                    o.x + o.width + 2.0,
                    "{label}: 2 px right of the block"
                );
                assert_eq!(place.sub_rows(&laid)[0].y, parent.y, "{label}: level");
            }
            // Past W − 4: 2 px left of the parent block.
            let laid = band_laid(bell());
            let outer = r(1033.0, 200.0, 150.0, 225.0);
            let (_, sub) = Place::around(outer, &laid, Some(4), WINDOW)
                .sub
                .expect("open");
            assert_eq!(sub.x + sub.width, 1033.0 - 2.0, "2 px left");
            // The boundary pair at W − 4 (1183) for the 150-wide shape submenu: a parent at x 881
            // puts its right edge exactly on W − 4 (881 + 150 + 2 + 150) and it stays right; at
            // x 882 it would pass W − 4 by 1 px and flips 2 px left.
            let sub_at = |x: f32| {
                let outer = r(x, 200.0, 150.0, 225.0);
                let (_, sub) = Place::around(outer, &laid, Some(4), WINDOW)
                    .sub
                    .expect("open");
                sub
            };
            let (on, past) = (sub_at(881.0), sub_at(882.0));
            assert_eq!((on.x, on.x + on.width), (1033.0, 1183.0), "on W − 4: right");
            assert_eq!(past.x + past.width, 882.0 - 2.0, "past W − 4: left");
        }

        /// The band menu and the submenus ("the press rectangles move with the drawing"),
        /// through the app at each moved place: the band menu up, beside its box on the right and
        /// on the left, from the box's button; the background menu flipped at the right edge, the
        /// bottom edge and in the corner. A press on the block's pad does nothing; a press on
        /// `Flip gain` / `Flip all gains` flips the gain in one undo state, bracketed.
        #[test]
        fn presses_at_each_moved_place() {
            crate::theme::load_fonts();
            let at = |o: Rectangle, dx: f32, dy: f32| Point::new(o.x + dx + 0.5, o.y + dy + 0.5);
            let band = |freq_hz: f64, gain_db: f64| BandParams {
                freq_hz,
                gain_db,
                ..BandParams::default()
            };
            // (what, band, where the menu opens: None from the dot, Some(None) from the box's
            // button, Some(Some(p)) a right press on the ground at p; the row; the place)
            type Where = Option<Option<(f32, f32)>>;
            let cases: [(&str, BandParams, Where, &str); 7] = [
                ("band up", band(1000.0, -6.0), None, items::INVERT_GAIN),
                (
                    "beside, right",
                    band(1000.0, 11.5),
                    None,
                    items::INVERT_GAIN,
                ),
                (
                    "beside, left",
                    band(18000.0, 11.5),
                    None,
                    items::INVERT_GAIN,
                ),
                ("from the button", bell(), Some(None), items::INVERT_GAIN),
                (
                    "right edge",
                    band(60.0, -11.5),
                    Some(Some((1100.5, 300.5))),
                    items::INVERT_ALL,
                ),
                (
                    "bottom edge",
                    band(60.0, -11.5),
                    Some(Some((300.5, 650.5))),
                    items::INVERT_ALL,
                ),
                (
                    "corner",
                    band(60.0, -11.5),
                    Some(Some((1100.5, 650.5))),
                    items::INVERT_ALL,
                ),
            ];
            for (what, params, from, label) in cases {
                let mut shell = Shell::with(params, Mode::Dark);
                let dot = shell.dot();
                shell.to(dot);
                let shown = shell.app.param_display().map(|m| BoxAt::of(&m, WINDOW));
                let p = match from {
                    None => dot,
                    Some(None) => shown.and_then(|b| b.button).expect("the button").center(),
                    Some(Some((x, y))) => Point::new(x, y),
                };
                shell.to(p);
                shell.click(if from == Some(None) {
                    Button::Left
                } else {
                    Button::Right
                });
                let (rows, laid, place) = shell.menu(None);
                let (o, (x, y)) = (place.outer, (p.x.floor(), p.y.floor()));
                let b = shown.map(|b| b.rect).unwrap_or_default();
                let button = shown.and_then(|b| b.button).unwrap_or_default();
                // Both axes of each place (c review R3): beside the box its top on the
                // press row, from the button its left on the button's.
                let moved = match what {
                    "band up" => o.x == x && o.y + o.height == y,
                    "beside, right" => o.x == b.x + b.width + 4.0 && o.y == y,
                    "beside, left" => o.x + o.width == b.x - 4.0 && o.y == y,
                    "from the button" => o.x == button.x && o.y == b.y + b.height + 2.0,
                    "right edge" => o.x + o.width == x && o.y == y,
                    "bottom edge" => o.x == x && o.y + o.height == y,
                    _ => o.x + o.width == x && o.y + o.height == y,
                };
                assert!(moved, "{what}: {o:?} from {p:?}, the box {b:?}");
                let gain = shell.app.state().snapshot.bands[0].params.gain_db;
                let (calls, before) =
                    (shell.mock.calls().len(), shell.app.state().snapshot.clone());
                shell.to(at(o, 2.0, 16.0));
                shell.click(Button::Left);
                assert!(
                    shell.app.context_menu().is_open(),
                    "{what}: the pad, still open"
                );
                assert_eq!(shell.mock.calls().len(), calls, "{what}: the pad, no call");
                assert_eq!(
                    shell.app.state().undo.past.len(),
                    0,
                    "{what}: the pad, no undo"
                );
                assert_eq!(
                    shell.app.state().snapshot,
                    before,
                    "{what}: the pad, no change"
                );
                shell.to(place.rows(&laid)[index(&rows, label)].center());
                shell.click(Button::Left);
                assert!(
                    !shell.app.context_menu().is_open(),
                    "{what}: the row closes it"
                );
                assert_eq!(
                    shell.app.state().undo.past.len(),
                    1,
                    "{what}: one undo state"
                );
                shell.mock.assert_bracketed();
                let flipped = shell.app.state().snapshot.bands[0].params.gain_db;
                assert_eq!(flipped, -gain, "{what}: {label}");
            }
        }

        /// The submenus through the app, the submenu right of its parent and flipped left of it (a
        /// parent opened near the right edge): a press on its pad does nothing, a press on `Low
        /// Shelf` sets the shape in one undo state, bracketed; in the 2 px gap between the two
        /// blocks a move on to the submenu keeps it open (its row's press still runs), a press
        /// closes the menu and does nothing else.
        #[test]
        fn submenu_presses_and_the_gap() {
            crate::theme::load_fonts();
            let at = |o: Rectangle, dx: f32, dy: f32| Point::new(o.x + dx + 0.5, o.y + dy + 0.5);
            let flipped = BandParams {
                freq_hz: 18000.0,
                ..bell()
            };
            for (what, params) in [("right", bell()), ("flipped left", flipped)] {
                // The band menu opened from the dot, its shape submenu open: the shell, the
                // parent block, the submenu's block, its `Low Shelf` row, a gap pixel level
                // with the `Shape` row.
                let open = || {
                    let mut s = Shell::with(params, Mode::Dark);
                    let (rows, laid, place) = s.band_menu();
                    let i = index(&rows, items::SHAPE);
                    let parent = place.rows(&laid)[i];
                    s.to(parent.center());
                    let (_, laid, place) = s.menu(Some(i));
                    let (o, (_, sub)) = (place.outer, place.sub.expect("the submenu is open"));
                    let gap_x = if sub.x > o.x {
                        o.x + o.width
                    } else {
                        sub.x + sub.width
                    };
                    let gap = Point::new(gap_x + 1.5, parent.center_y());
                    (s, o, sub, place.sub_rows(&laid)[1], gap)
                };
                let (mut s, o, sub, low_shelf, gap) = open();
                if what == "right" {
                    assert_eq!(sub.x, o.x + o.width + 2.0, "{what}");
                } else {
                    assert_eq!(sub.x + sub.width, o.x - 2.0, "{what}");
                }
                let before = s.app.state().snapshot.clone();
                s.to(at(sub, 75.0, 2.0));
                s.click(Button::Left);
                assert!(
                    s.app.context_menu().is_open(),
                    "{what}: the pad, still open"
                );
                assert_eq!(s.mock.calls().len(), 0, "{what}: the pad, no call");
                assert_eq!(s.app.state().snapshot, before, "{what}: the pad, no change");
                // Through the gap on to the submenu's row: still open, the row runs.
                s.to(gap);
                s.to(low_shelf.center());
                s.click(Button::Left);
                assert!(
                    !s.app.context_menu().is_open(),
                    "{what}: Low Shelf closes it"
                );
                assert_eq!(s.app.state().undo.past.len(), 1, "{what}: one undo state");
                s.mock.assert_bracketed();
                let shape = s.app.state().snapshot.bands[0].params.shape;
                assert_eq!(shape, Shape::LowShelf, "{what}: Low Shelf");
                // A press in the gap: closed, nothing else.
                let (mut s, ..) = open();
                let before = s.app.state().snapshot.clone();
                s.to(gap);
                s.click(Button::Left);
                assert!(!s.app.context_menu().is_open(), "{what}: the gap closes it");
                assert_eq!(s.mock.calls().len(), 0, "{what}: the gap, no call");
                assert_eq!(s.app.state().undo.past.len(), 0, "{what}: the gap, no undo");
                assert_eq!(s.app.state().snapshot, before, "{what}: the gap, no change");
            }
        }

        /// The menu's place is fixed when it opens (rule 2; the place reads the box shown then):
        /// the band's gain changed from the host while its menu is open (`Message::HostChanged`)
        /// moves the box and the place worked out from the live box, not the menu — it draws
        /// where it opened, and a press on its `Flip gain` row there still flips the gain.
        #[test]
        fn place_fixed_when_the_menu_opens() {
            use crate::backend::{BandParam, ParamId, ParamValue};
            crate::theme::load_fonts();
            let mut shell = Shell::with(bell(), Mode::Dark);
            let (rows, laid, place) = shell.band_menu();
            let closed_frame = {
                let mut s = Shell::with(bell(), Mode::Dark);
                s.frame()
            };
            let band = sauceeq_dsp::band::BandId::new(0).expect("band 1");
            let gain = ParamId::Band(band, BandParam::Gain);
            assert!(shell.mock.host_set(gain, ParamValue::Float(11.5)));
            shell.app.update(Message::HostChanged);
            assert_eq!(shell.app.state().snapshot.bands[0].params.gain_db, 11.5);
            let (_, _, live) = shell.menu(None);
            assert_ne!(live.outer, place.outer, "the live box would move the menu");
            // The block drawn where it opened, not where the live box would put it.
            let img = shell.frame();
            let pad = |o: Rectangle| (o.center_x(), o.y + 2.0);
            assert_ne!(
                px(&img, pad(place.outer)),
                px(&closed_frame, pad(place.outer))
            );
            if !place.outer.contains(Point::from(pad(live.outer))) {
                let p = pad(live.outer);
                assert_eq!(px(&img, p), px(&closed_frame, p), "nothing at {p:?}");
            }
            shell.to(place.rows(&laid)[index(&rows, items::INVERT_GAIN)].center());
            shell.click(Button::Left);
            assert!(!shell.app.context_menu().is_open(), "the row closes it");
            assert_eq!(shell.app.state().snapshot.bands[0].params.gain_db, -11.5);
            assert_eq!(shell.app.state().undo.past.len(), 1, "one undo state");
            shell.mock.assert_bracketed();
        }

        /// The place rule 1's opener, read from where the menu opens: ⌄'s anchor
        /// (`PlacedBox::menu_anchor`, where its band menu opens) lies on a pixel of the box's
        /// rectangle, so `context::away_from_box` takes it for the button's — on the
        /// product's box with and without the note row, a Bell, a Low Cut, the widest box
        /// (1000 Hz at `21.7 dB/oct`) and a box below its node.
        #[test]
        fn menu_anchor_inside_the_box() {
            use crate::graph::layout::FreqView;
            use crate::param_display::Model;
            crate::theme::load_fonts();
            let cut = |hz: f64, slope: f32| BandParams {
                freq_hz: hz,
                slope: sauceeq_dsp::band::Slope::DbPerOct(slope),
                ..BandParams::default_for(Shape::LowCut)
            };
            let bell = |gain_db: f64| BandParams {
                gain_db,
                ..BandParams::default_for(Shape::Bell)
            };
            let states = [
                ("Bell", bell(6.0)),
                ("below its node", bell(11.5)),
                ("Low Cut", BandParams::default_for(Shape::LowCut)),
                ("widest", cut(1000.0, 21.7)),
            ];
            for (what, params) in states {
                for piano in [false, true] {
                    let m = Model {
                        band: sauceeq_dsp::band::BandId::new(0).expect("band 1"),
                        params,
                        solo: false,
                        alpha: 1.0,
                        piano,
                        range: crate::backend::DisplayRange::Db12,
                        view: FreqView::full(),
                        regions: &Regions::PRODUCT,
                    };
                    let anchor = crate::param_display::geometry(&m, WINDOW).menu_anchor();
                    let anchor = anchor.expect("⌄");
                    let b = BoxAt::of(&m, WINDOW);
                    assert!(
                        crate::menus::context::covers(b.rect, anchor),
                        "{what}, piano {piano}: {anchor:?} in {b:?}"
                    );
                    assert!(b.takes_pointer, "{what}: at full strength");
                    assert_eq!(b.below, what == "below its node", "{what}: its side");
                }
            }
        }

        /// The `?` menu in its full form, its four wells in the menu's order: the `?` menu 190 × 204 at
        /// x 993 … 1183, y 27 … 231 — `Hints` on y 33; then the four switches (rows 21 high from
        /// y 62) in the design's order (`Hover box`, `Frequency readout`, `New-band preview`,
        /// `Auto-expand range`), each checked while on; then the third well, `Window size ▸` on
        /// y 154 and `Analyzer colours ▸` its last row on y 175; then the last well,
        /// `About SauceEQ` on y 204. The order read twice: each row's text, and a press on each
        /// switch row through the app turning off that row's switch (and only it).
        #[test]
        fn help_menu_rows_and_switch_order() {
            crate::theme::load_fonts();
            let open = |shell: &mut Shell| {
                let help = crate::bar::layout::help_rect(&Regions::PRODUCT, WINDOW).center();
                shell.to(help);
                shell.click(Button::Left);
                shell.menu(None)
            };
            let mut shell = Shell::with(bell(), Mode::Dark);
            let (rows, laid, place) = open(&mut shell);
            assert_eq!(place.outer, r(993.0, 27.0, 190.0, 204.0));
            let ys: Vec<f32> = place.rows(&laid).iter().map(|r| r.y).collect();
            let want_ys = [
                33.0, 54.0, 62.0, 83.0, 104.0, 125.0, 146.0, 154.0, 175.0, 196.0, 204.0,
            ];
            assert_eq!(ys, want_ys, "four wells");
            let labels: Vec<_> = rows.iter().map(Row::label).collect();
            let want = [
                Some("Hints"),
                None,
                Some("Hover box"),
                Some("Frequency readout"),
                Some("New-band preview"),
                Some("Auto-expand range"),
                None,
                Some("Window size"),
                Some("Analyzer colours"),
                None,
                Some("About SauceEQ"),
            ];
            assert_eq!(labels, want);
            let switch_rows = [0, 2, 3, 4, 5];
            assert!(
                switch_rows
                    .iter()
                    .all(|&i| matches!(rows[i], Row::Action { checked: true, .. }))
            );
            assert!(rows[7].submenu().is_some(), "`Window size ▸`");
            assert!(rows[8].submenu().is_some(), "`Analyzer colours ▸`");
            let pressed = [
                DisplaySwitch::Hints,
                DisplaySwitch::ParamBox,
                DisplaySwitch::Readout,
                DisplaySwitch::Previews,
                DisplaySwitch::AutoRange,
            ];
            for (i, switch) in switch_rows.into_iter().zip(pressed) {
                let mut shell = Shell::with(bell(), Mode::Dark);
                let (_, laid, place) = open(&mut shell);
                shell.to(place.rows(&laid)[i].center());
                shell.click(Button::Left);
                let on = shell.app.state().switches;
                for other in DisplaySwitch::ALL.iter().copied() {
                    assert_eq!(on.get(other), other != switch, "row {i}: {other:?}");
                }
            }
        }

        /// `kind_of` tells every list the layer
        /// opens — so each takes its own token width — without its fallback: the band menu (a
        /// Bell, a bypassed Bell, a Low Cut), the background menu (bands, no band), the `?` menu,
        /// its analyzer colours list (its own `Choice`, not the size list's kind), the size list
        /// and their submenus; rows a command does not tell (only `Paste`) go by
        /// their submenu, and with none to go by, to the band menu.
        #[test]
        fn kind_of_tells_every_list_the_layer_opens() {
            use crate::menus::context::kind_of;
            use crate::menus::window_size::{self, Lists};
            use crate::regions::ListKind;
            use crate::window::WindowState;
            let bypassed = BandParams {
                enabled: false,
                ..bell()
            };
            let low_cut = BandParams::default_for(Shape::LowCut);
            for params in [bell(), bypassed, low_cut] {
                let eq = eq_with(params);
                let rows = items::band_rows(&eq, eq.used_bands()[0], &[]);
                assert_eq!(kind_of(&rows), ListKind::Band, "{params:?}");
                let shape = submenu_rows(&rows, items::SHAPE);
                assert_eq!(kind_of(shape), ListKind::ShapeSub);
                let slope = submenu_rows(&rows, items::SLOPE);
                assert_eq!(kind_of(slope), ListKind::SlopeSub);
                let background = items::background_rows(&eq, &[]);
                assert_eq!(kind_of(&background), ListKind::Background);
            }
            let empty = items::background_rows(&EqState::default(), &[]);
            assert_eq!(kind_of(&empty), ListKind::Background, "no band");
            let help = crate::menus::help::rows(Default::default(), Some(&Lists::fresh()));
            assert_eq!(kind_of(&help), ListKind::Help);
            let colours = submenu_rows(&help, "Analyzer colours");
            assert_eq!(
                kind_of(colours),
                ListKind::Choice,
                "the analyzer colours list"
            );
            let lists = Lists {
                state: WindowState::default(),
                monitor: None,
            };
            let size = window_size::rows(&lists);
            assert_eq!(kind_of(&size), ListKind::Size);
            assert_eq!(
                kind_of(&window_size::scaling_list(&lists)),
                ListKind::Scaling
            );
            let paste = Row::Action {
                label: items::PASTE.to_owned(),
                command: Command::Paste,
                enabled: false,
                checked: false,
            };
            let eq = eq_with(bell());
            let band = items::band_rows(&eq, eq.used_bands()[0], &[]);
            let shape = Row::Submenu {
                label: items::SHAPE.to_owned(),
                rows: submenu_rows(&band, items::SHAPE).to_vec(),
            };
            let scaling = Row::Submenu {
                label: "Scaling".to_owned(),
                rows: window_size::scaling_list(&lists),
            };
            let by_sub = [paste.clone(), Row::Separator, shape];
            assert_eq!(kind_of(&by_sub), ListKind::Band, "by the shape submenu");
            let by_sub = [paste.clone(), scaling];
            assert_eq!(kind_of(&by_sub), ListKind::Size, "by the scaling list");
            assert_eq!(kind_of(&[paste]), ListKind::Band, "the fallback");
        }

        /// The rows of `rows`' submenu labelled `label`.
        fn submenu_rows<'a>(rows: &'a [Row], label: &str) -> &'a [Row] {
            rows.iter()
                .find_map(|r| match r {
                    Row::Submenu { label: l, rows } if l == label => Some(&rows[..]),
                    _ => None,
                })
                .expect("the submenu")
        }

        /// The `?` menu's switches on the product (the slice's "Function that must not
        /// change", c): a click on each row of the `?` menu toggles its switch and closes it.
        #[test]
        fn the_help_rows_toggle_their_switches_on_the_product() {
            crate::theme::load_fonts();
            for switch in DisplaySwitch::ALL.iter().copied() {
                let mut shell = Shell::with(bell(), Mode::Dark);
                let help = crate::bar::layout::help_rect(&Regions::PRODUCT, WINDOW).center();
                shell.to(help);
                shell.click(Button::Left);
                let (rows, laid, place) = shell.menu(None);
                let wanted = Some(Command::Switch(switch));
                let i = rows.iter().position(|r| r.command() == wanted);
                let i = i.expect("a row per switch");
                shell.to(place.rows(&laid)[i].center());
                shell.click(Button::Left);
                assert!(!shell.app.context_menu().is_open(), "{switch:?}: closed");
                assert!(!shell.app.state().switches.get(switch), "{switch:?}: off");
            }
        }

        /// The band menu's four wells `Bypass`, `Dynamic`, `Flip gain` · `Shape` ▸, `Slope` ▸ ·
        /// `Cut`, `Copy`, `Paste` · `Delete`; `Paste` disabled until a Copy; a Low Cut drops
        /// `Flip gain` and keeps `Dynamic` disabled; a shape with no slope (`Even Tilt`) has its
        /// `Slope` ▸ disabled.
        #[test]
        fn band_menu_list() {
            let eq = eq_with(bell());
            let band = eq.used_bands()[0];
            let rows = items::band_rows(&eq, band, &[]);
            let labels: Vec<_> = rows.iter().map(Row::label).collect();
            let want = [
                Some("Bypass"),
                Some("Dynamic"),
                Some("Flip gain"),
                None,
                Some("Shape"),
                Some("Slope"),
                None,
                Some("Cut"),
                Some("Copy"),
                Some("Paste"),
                None,
                Some("Delete"),
            ];
            assert_eq!(labels, want);
            let paste = index(&rows, items::PASTE);
            assert_eq!(rows[paste].command(), None, "Paste disabled before a Copy");
            let copied = items::band_rows(&eq, band, &[bell().into()]);
            assert_eq!(
                copied[paste].command(),
                Some(Command::Paste),
                "after a Copy"
            );
            let cut = eq_with(BandParams::default_for(Shape::LowCut));
            let rows = items::band_rows(&cut, band, &[]);
            assert!(!rows.iter().any(|r| r.label() == Some("Flip gain")));
            assert_eq!(
                rows[index(&rows, items::DYNAMIC)].command(),
                None,
                "Dynamic disabled on a Low Cut"
            );
            let tilt = eq_with(BandParams::default_for(Shape::FlatTilt));
            let rows = items::band_rows(&tilt, band, &[]);
            assert_eq!(
                rows[index(&rows, items::SLOPE)].submenu(),
                None,
                "Slope ▸ disabled"
            );
        }

        /// The shape submenu's ten rows in the shape order, the
        /// current checked; each row's shape mark 20 × 12 at row x 26 … 46, y 4.5 … 16.5 in
        /// `--c-ink-2`, its name from row x 52 in `--c-ink`.
        #[test]
        fn shape_submenu_list() {
            crate::theme::load_fonts();
            let eq = eq_with(bell());
            let rows = items::band_rows(&eq, eq.used_bands()[0], &[]);
            let sub = rows[index(&rows, items::SHAPE)].submenu().expect("rows");
            let names: Vec<_> = sub.iter().filter_map(Row::label).collect();
            assert_eq!(names, Shape::ALL.map(Shape::name));
            let checked: Vec<bool> = sub
                .iter()
                .map(|r| matches!(r, Row::Action { checked: true, .. }))
                .collect();
            assert_eq!(checked.iter().position(|&c| c), Some(0), "Bell checked");
            assert_eq!(checked.iter().filter(|&&c| c).count(), 1);
            for (mode, p) in MODES {
                let mut shell = Shell::with(bell(), mode);
                let (rows, laid, place) = shell.band_menu();
                let shape_i = index(&rows, items::SHAPE);
                shell.to(place.rows(&laid)[shape_i].center());
                let (_, laid, place) = shell.menu(Some(shape_i));
                let row = place.sub_rows(&laid)[6];
                let (mark, text_x) = list::row_mark(row);
                assert_eq!(
                    mark,
                    r(row.x + 26.0, row.y + 4.5, 20.0, 12.0),
                    "the mark's box"
                );
                assert_eq!(text_x, row.x + 52.0, "the name from row x 52");
                shell.to(Point::new(place.outer.center_x(), place.outer.y + 2.0));
                let img = shell.frame();
                assert!(nearest(&img, mark, p.ink_2) <= 8, "{mode:?}: the mark");
                let name = r(text_x, row.y + 4.0, 50.0, 13.0);
                assert!(nearest(&img, name, p.menu_text) <= 8, "{mode:?}: the name");
                let gap = r(row.x + 20.0, row.y, 5.0, row.height);
                let ink = nearest(&img, gap, p.ink_2).min(nearest(&img, gap, p.menu_text));
                assert!(
                    ink > 8,
                    "{mode:?}: nothing between the check column and the mark"
                );
            }
        }

        /// The slope submenu is the shape's slope list steepest first — a Bell's eight
        /// rows `96 dB/oct` … `12 dB/oct`, a Low Cut's eleven from `Brickwall` — the current slope
        /// checked; no marks.
        #[test]
        fn slope_submenu_list() {
            for (params, first, last, n) in [
                (bell(), "96 dB/oct", "12 dB/oct", 8),
                (
                    BandParams::default_for(Shape::LowCut),
                    "Brickwall",
                    "0 dB/oct",
                    11,
                ),
            ] {
                let eq = eq_with(params);
                let rows = items::band_rows(&eq, eq.used_bands()[0], &[]);
                let sub = rows[index(&rows, items::SLOPE)].submenu().expect("rows");
                let labels: Vec<_> = sub.iter().filter_map(Row::label).collect();
                assert_eq!((labels.len(), labels[0], labels[n - 1]), (n, first, last));
                let checked = sub
                    .iter()
                    .filter(|r| matches!(r, Row::Action { checked: true, .. }));
                assert_eq!(checked.count(), 1, "{first}: the current checked");
            }
        }

        /// The background menu's four wells `Select all` · `Bypass all bands`,
        /// `Flip all gains` · `Cut all bands`, `Copy all bands`, `Paste` · `Delete all bands`,
        /// 155 × 183; `Paste` disabled until a Copy.
        #[test]
        fn background_menu_list() {
            crate::theme::load_fonts();
            let eq = eq_with(bell());
            let rows = items::background_rows(&eq, &[]);
            let labels: Vec<_> = rows.iter().map(Row::label).collect();
            let want = [
                Some("Select all"),
                None,
                Some("Bypass all bands"),
                Some("Flip all gains"),
                None,
                Some("Cut all bands"),
                Some("Copy all bands"),
                Some("Paste"),
                None,
                Some("Delete all bands"),
            ];
            assert_eq!(labels, want);
            assert_eq!(
                Laid::on(&rows, &Regions::PRODUCT).size(),
                Size::new(155.0, 183.0)
            );
            let paste = index(&rows, items::PASTE);
            assert_eq!(rows[paste].command(), None, "before a Copy");
            let copied = items::background_rows(&eq, &[bell().into()]);
            assert_eq!(
                copied[paste].command(),
                Some(Command::Paste),
                "after a Copy"
            );
        }

        /// The background menu with no band: the seven action rows stay, 155 × 183, each row in its
        /// place; the rows the build disables (all but `Paste`, which a Copy enables) are drawn
        /// in the disabled row's look (`--c-ink-3`) in both modes.
        #[test]
        fn background_menu_list_no_band() {
            crate::theme::load_fonts();
            let (with, none) = (eq_with(bell()), EqState::default());
            let (rows, empty) = (
                items::background_rows(&with, &[]),
                items::background_rows(&none, &[]),
            );
            let labels = |rows: &[Row]| -> Vec<Option<String>> {
                rows.iter().map(|r| r.label().map(str::to_owned)).collect()
            };
            assert_eq!(labels(&empty), labels(&rows), "the seven rows");
            let (a, b) = (
                Laid::on(&rows, &Regions::PRODUCT),
                Laid::on(&empty, &Regions::PRODUCT),
            );
            assert_eq!(b.size(), Size::new(155.0, 183.0));
            let at = Point::new(300.5, 300.5);
            let rects = |laid: &Laid| Place::new(at, laid, None, WINDOW).rows(laid);
            assert_eq!(rects(&b), rects(&a), "each row in its place");
            let enabled: Vec<_> = empty.iter().filter_map(Row::command).collect();
            assert!(
                enabled.is_empty(),
                "all disabled before a Copy: {enabled:?}"
            );
            let copied = items::background_rows(&none, &[bell().into()]);
            let enabled: Vec<_> = copied.iter().filter_map(Row::command).collect();
            assert_eq!(enabled, [Command::Paste], "only Paste after a Copy");
            for (mode, p) in MODES {
                let mut shell = Shell::of(EqSnapshot::default(), mode);
                shell.to(Point::new(250.5, 300.5));
                shell.click(Button::Right);
                let (rows, laid, place) = shell.menu(None);
                shell.to(Point::new(place.outer.center_x(), place.outer.y + 2.0));
                let img = shell.frame();
                for label in [
                    "Select all",
                    "Bypass all bands",
                    "Flip all gains",
                    "Delete all bands",
                ] {
                    let row = place.rows(&laid)[index(&rows, label)];
                    let text = text_box(row, 60.0);
                    assert!(
                        nearest(&img, text, p.menu_text_disabled) <= 8,
                        "{mode:?}: {label}"
                    );
                    assert!(
                        nearest(&img, text, p.menu_text) > 8,
                        "{mode:?}: {label} not at rest"
                    );
                }
            }
        }

        /// With no band the background menu's `Bypass all bands` and `Flip all
        /// gains` are disabled from the frame it opens (on the press).
        #[test]
        fn disabled_from_the_first_frame() {
            crate::theme::load_fonts();
            let p = &DARK;
            let mut shell = Shell::of(EqSnapshot::default(), Mode::Dark);
            shell.to(Point::new(250.5, 300.5));
            shell.send(mouse::Event::ButtonPressed(Button::Right));
            let (rows, laid, place) = shell.menu(None);
            let first = shell.frame();
            for label in ["Bypass all bands", "Flip all gains"] {
                let row = place.rows(&laid)[index(&rows, label)];
                assert!(
                    nearest(&first, text_box(row, 60.0), p.menu_text_disabled) <= 8,
                    "{label}"
                );
            }
        }

        /// The background menu on the product (the slice's "Function that must not
        /// change", c: only texts change): `Flip all gains` flips the band's gain in one undo state,
        /// `Copy all bands` then `Paste` makes a second band.
        #[test]
        fn the_background_commands_act_as_before_on_the_product() {
            crate::theme::load_fonts();
            let choose = |shell: &mut Shell, label: &str| {
                shell.to(Point::new(250.5, 300.5));
                shell.click(Button::Right);
                let (rows, laid, place) = shell.menu(None);
                shell.to(place.rows(&laid)[index(&rows, label)].center());
                shell.click(Button::Left);
                assert!(!shell.app.context_menu().is_open(), "{label}: closed");
            };
            let mut shell = Shell::with(bell(), Mode::Dark);
            choose(&mut shell, items::INVERT_ALL);
            assert_eq!(shell.app.state().snapshot.bands[0].params.gain_db, -6.0);
            assert_eq!(shell.app.state().undo.past.len(), 1, "one undo state");
            shell.mock.assert_bracketed();
            choose(&mut shell, items::COPY_ALL);
            choose(&mut shell, items::PASTE);
            assert_eq!(shell.app.state().used_bands().len(), 2, "pasted");
        }

        /// The built audit's renders (the brief's item 8): `<mode>-<state>.png` in the directory
        /// `MENU_REVIEW_RENDERS` names — the band menu down, up and beside its box (right and left)
        /// and from the box's button; the shape submenu beside its parent; the background menu
        /// flipped at the right and bottom edges and in the corner, and with no band. Each
        /// cropped to its menus, the box and the press with a 24 px margin. Run by hand with
        /// `--ignored --features render`.
        #[cfg(feature = "render")]
        #[test]
        #[ignore = "writes review renders to $MENU_REVIEW_RENDERS"]
        fn menu_c_review_renders() {
            use crate::scenes::render::{self, Rendered};
            let dir = std::env::var("MENU_REVIEW_RENDERS")
                .expect("MENU_REVIEW_RENDERS names the directory");
            let dir = std::path::Path::new(&dir);
            crate::theme::load_fonts();
            let save = |shell: &mut Shell, name: &str, tag: &str, area: Rectangle| {
                let img = shell.frame();
                let a = area
                    .expand(24.0)
                    .intersection(&Rectangle::with_size(WINDOW));
                let a = a.expect("on the window");
                let (x0, y0, w, h) = (a.x as u32, a.y as u32, a.width as u32, a.height as u32);
                let mut rgba = Vec::new();
                for y in y0..y0 + h {
                    let row = (y * WINDOW.width as u32 + x0) as usize * 4;
                    rgba.extend_from_slice(&img[row..row + w as usize * 4]);
                }
                let png = render::encode_png(&Rendered {
                    width: w,
                    height: h,
                    rgba,
                })
                .expect("encoded");
                render::write_png(&dir.join(format!("{tag}-{name}.png")), &png).expect("written");
            };
            // The menu's span with the box and the press point.
            let span = |shell: &Shell, place: &Place, p: Point| {
                let mut a = place
                    .sub
                    .map_or(place.outer, |(_, s)| place.outer.union(&s));
                a = a.union(&Rectangle::new(p, Size::new(1.0, 1.0)));
                let shown = shell
                    .app
                    .param_display()
                    .map(|m| BoxAt::of(&m, WINDOW).rect);
                shown.map_or(a, |b| a.union(&b))
            };
            let band = |freq_hz: f64, gain_db: f64| BandParams {
                freq_hz,
                gain_db,
                ..BandParams::default()
            };
            for (mode, tag) in [(Mode::Dark, "dark"), (Mode::Light, "light")] {
                let cases = [
                    ("band-down", band(1000.0, 6.0)),
                    ("band-up", band(1000.0, -6.0)),
                    ("band-beside-right", band(1000.0, 11.5)),
                    ("band-beside-left", band(18000.0, 11.5)),
                ];
                for (name, params) in cases {
                    let mut shell = Shell::with(params, mode);
                    let dot = shell.dot();
                    let (_, _, place) = shell.band_menu();
                    let area = span(&shell, &place, dot);
                    save(&mut shell, name, tag, area);
                }
                let mut shell = Shell::with(bell(), mode);
                let dot = shell.dot();
                shell.to(dot);
                let model = shell.app.param_display().expect("the box");
                let button = BoxAt::of(&model, WINDOW).button.expect("the button");
                shell.to(button.center());
                shell.click(Button::Left);
                let (_, _, place) = shell.menu(None);
                let area = span(&shell, &place, button.center());
                save(&mut shell, "band-from-button", tag, area);

                let mut shell = Shell::with(bell(), mode);
                let (rows, laid, place) = shell.band_menu();
                let shape_i = index(&rows, items::SHAPE);
                shell.to(place.rows(&laid)[shape_i].center());
                let (_, laid, place) = shell.menu(Some(shape_i));
                let low_shelf = place.sub_rows(&laid)[1];
                shell.to(low_shelf.center());
                let area = span(&shell, &place, low_shelf.center());
                save(&mut shell, "band-shape-open", tag, area);

                for (name, (x, y)) in [
                    ("background-right-edge", (1100.5, 300.5)),
                    ("background-bottom-edge", (300.5, 650.5)),
                    ("background-corner", (1100.5, 650.5)),
                ] {
                    let mut shell = Shell::with(band(60.0, -11.5), mode);
                    let p = Point::new(x, y);
                    shell.to(p);
                    shell.click(Button::Right);
                    let (_, _, place) = shell.menu(None);
                    save(&mut shell, name, tag, place.outer.union(&r(x, y, 1.0, 1.0)));
                }
                let mut shell = Shell::of(EqSnapshot::default(), mode);
                shell.to(Point::new(250.5, 300.5));
                shell.click(Button::Right);
                let (_, _, place) = shell.menu(None);
                save(&mut shell, "background-no-band", tag, place.outer);
            }
        }
    }

    /// Part e, the resize grip's path
    /// (review B1-3): the size list and its scaling list in the
    /// list form, the scaling list opened upward, its last row level with `Scaling`. Expected
    /// places are the design's numbers written out at 1187 × 712 and 920 × 384.
    mod e {
        use super::*;
        use crate::menus::context::{Open, place_of, third_of, third_rows};
        use crate::menus::window_size::{self, Lists};
        use crate::scenes::LIST_MONITOR;
        use crate::window::{SystemScale, UiSize, WindowState};

        /// The smallest window.
        const SMALL: Size = Size::new(920.0, 384.0);

        fn r(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
            Rectangle::new(Point::new(x, y), Size::new(w, h))
        }

        /// A product shell in `mode` whose mock plays `state` and [`LIST_MONITOR`], the size list
        /// opened by a press and release on the grip; its rows, layout and place.
        fn from_grip(mode: Mode, state: WindowState) -> (Shell, (Vec<Row>, Laid, Place)) {
            let mut shell = Shell::with(bell(), mode);
            shell.mock.set_window_state(state);
            shell.mock.set_monitor_size(Some(LIST_MONITOR));
            let grip = window_size::grip(&Regions::PRODUCT, WINDOW).expect("a grip");
            shell.to(grip.center());
            shell.send(mouse::Event::ButtonPressed(Button::Left));
            shell.send(mouse::Event::ButtonReleased(Button::Left));
            let menu = shell.menu(None);
            (shell, menu)
        }

        /// With the size list open: the pointer onto `Scaling ▸` (its list opens at once); the
        /// layout, the place with it open and the `Scaling` row's rect.
        fn onto_scaling(shell: &mut Shell) -> (Laid, Place, Rectangle) {
            let (rows, laid, place) = shell.menu(None);
            let s = index(&rows, window_size::SCALING);
            let scaling = place.rows(&laid)[s];
            shell.to(scaling.center());
            let (_, laid, place) = shell.menu(Some(s));
            (laid, place, scaling)
        }

        /// The grip's lists placed in a `window` window by the layer's own rule (`place_of`), the
        /// scaling list open or not, the window at `state`.
        fn placed(window: Size, state: WindowState, scaling: bool) -> Place {
            let lists = Lists {
                state,
                monitor: Some(LIST_MONITOR),
            };
            let rows = window_size::rows(&lists);
            let laid = Laid::on(&rows, &Regions::PRODUCT);
            let sub = scaling.then(|| index(&rows, window_size::SCALING));
            let open = Open {
                target: Target::WindowSize(lists),
                at: Point::ORIGIN,
                serial: 1,
            };
            place_of(open, &laid, sub, (&Regions::PRODUCT, window), None)
        }

        /// A window at the reference size 1187 × 712 (the default before A2P-02): the fixture
        /// the greying below is worked at.
        fn at_reference() -> WindowState {
            WindowState::default().resized(UiSize {
                width: 1187.0,
                height: 712.0,
            })
        }

        /// A fresh window's state at a system scale of 1.1: none of the eight steps.
        fn system_110() -> WindowState {
            WindowState::default().rescaled(SystemScale::new(1.1))
        }

        /// The grip's case: the size list 132 × 125 at x W − 136 … W − 4,
        /// y H − 149 … H − 24 — 1051 … 1183 × 563 … 688 at 1187 × 712, 784 … 916 × 235 … 360 at
        /// 920 × 384 — two wells (four sizes, `Scaling` on y H − 51 … H − 30), in the list form:
        /// the block's colour on the first frame in either mode (the old light box gone), the
        /// current size's check in the menu's text colour; no row checked at a size none of the
        /// five (the window resized by its edge; the orchestrator's note).
        #[test]
        fn size_list_rows() {
            crate::theme::load_fonts();
            for (mode, p) in [(Mode::Dark, &DARK), (Mode::Light, &LIGHT)] {
                let (mut shell, (rows, laid, place)) = from_grip(mode, WindowState::default());
                assert_eq!(place.outer, r(1051.0, 563.0, 132.0, 125.0), "{mode:?}");
                let ys: Vec<f32> = place.rows(&laid).iter().map(|r| r.y).collect();
                assert_eq!(ys, [569.0, 590.0, 611.0, 632.0, 653.0, 661.0]);
                let img = shell.frame();
                let pad = (place.outer.center_x(), place.outer.y + 3.0);
                assert_eq!(px(&img, pad), rgb(p.menu_bg), "{mode:?}: the list form");
                let at = index(&rows, "1312 × 668");
                let check = row_parts(place.rows(&laid)[at], false).check;
                assert!(nearest(&img, check, p.menu_text) <= 8, "{mode:?}: checked");
            }
            let small = placed(SMALL, WindowState::default(), false);
            assert_eq!(small.outer, r(784.0, 235.0, 132.0, 125.0));
            let edge = WindowState::default().resized(UiSize {
                width: 1000.0,
                height: 600.0,
            });
            let lists = Lists {
                state: edge,
                monitor: Some(LIST_MONITOR),
            };
            let checked = window_size::rows(&lists)
                .iter()
                .any(|r| matches!(r, Row::Action { checked: true, .. }));
            assert!(!checked, "no row checked off the four sizes");
        }

        /// The one departure (the grip's case): the scaling
        /// list 140 wide at x W − 278 … W − 138, upward, its last row level with `Scaling`:
        /// y H − 204 … H − 24 (508 … 688; 180 … 360 at H 384); with A-16's ninth row (system
        /// 1.1) 201 high, y H − 225 … H − 24 (487 … 688; 159 … 360). The system's step drawn as
        /// its percentage with the tag `System` at the row's end, in `--c-ink-2`.
        #[test]
        fn scaling_list_rows() {
            crate::theme::load_fonts();
            let cases = [
                (WindowState::default(), (508.0, 180.0), 8, 0),
                (system_110(), (487.0, 159.0), 9, 1),
            ];
            for (state, (top, small_top), n, tagged) in cases {
                let (mut shell, _) = from_grip(Mode::Dark, state);
                let (laid, place, scaling) = onto_scaling(&mut shell);
                let (_, sub) = place.sub.expect("the scaling list open");
                let h = if n == 8 { 180.0 } else { 201.0 };
                assert_eq!(sub, r(909.0, top, 140.0, h), "{n} rows");
                let steps = place.sub_rows(&laid);
                assert_eq!(steps.len(), n);
                assert_eq!((scaling.y, scaling.height), (661.0, 21.0));
                let last = steps[n - 1];
                assert_eq!((last.y, last.height), (661.0, 21.0), "level with Scaling");
                let img = shell.frame();
                let row = steps[tagged];
                // The tag's last letters, at the row's end, in `--c-ink-2` and nowhere the
                // row's text colour (one label `100%  System` drawn whole would put the text's
                // solid ink there).
                let parts = row_parts(row, false);
                let (line_top, line) = parts.text_line;
                let tag = r(parts.tag_right - 12.0, line_top, 12.0, line);
                assert!(nearest(&img, tag, DARK.ink_2) <= 8, "the tag, {n} rows");
                assert!(nearest(&img, tag, DARK.menu_text) > 8, "a tag, not text");
                let label = text_box(row, 40.0);
                assert!(nearest(&img, label, DARK.menu_text) <= 8, "the percentage");
                let small = placed(SMALL, state, true).sub.expect("open").1;
                assert_eq!(small, r(642.0, small_top, 140.0, h), "{n} rows at 384");
            }
        }

        /// On [`LIST_MONITOR`] at 1187 × 712 the steps 225 %, 250 %
        /// and 300 % are too large; they are drawn disabled on the first frame the scaling list
        /// is open, the others in the menu's text colour, and a press on one chooses nothing.
        #[test]
        fn too_large_disabled() {
            crate::theme::load_fonts();
            let p = &DARK;
            let (mut shell, _) = from_grip(Mode::Dark, at_reference());
            let (laid, place, _) = onto_scaling(&mut shell);
            let img = shell.frame();
            let steps = place.sub_rows(&laid);
            let disabled = [false, false, false, false, false, true, true, true];
            for (i, (row, off)) in steps.iter().zip(disabled).enumerate() {
                let ink = if off {
                    p.menu_text_disabled
                } else {
                    p.menu_text
                };
                assert!(nearest(&img, text_box(*row, 30.0), ink) <= 8, "step {i}");
            }
            shell.to(steps[7].center());
            shell.click(Button::Left);
            assert!(
                shell.mock.steps().is_empty(),
                "a disabled step chooses nothing"
            );
            let open = shell.app.context_menu().current().map(|o| o.target);
            assert!(matches!(open, Some(Target::WindowSize(_))), "still open");
        }

        /// A product shell in `mode` whose mock plays `state` and [`LIST_MONITOR`]: `?` opened by
        /// a click on its item and the pointer onto `Window size` (its size list opens at once);
        /// `?`'s rows, layout and place with the size list open, and `Window size`'s index.
        fn from_help(mode: Mode, state: WindowState) -> (Shell, (Vec<Row>, Laid, Place), usize) {
            let mut shell = Shell::with(bell(), mode);
            shell.mock.set_window_state(state);
            shell.mock.set_monitor_size(Some(LIST_MONITOR));
            let help = crate::bar::layout::help_rect(&Regions::PRODUCT, WINDOW).center();
            shell.to(help);
            shell.click(Button::Left);
            let (rows, laid, place) = shell.menu(None);
            let w = index(&rows, window_size::WINDOW_SIZE);
            shell.to(place.rows(&laid)[w].center());
            let menu = shell.menu(Some(w));
            (shell, menu, w)
        }

        /// The `?` path placed in a `window` window by the layer's own rules (`place_of`, then
        /// the third box, `third_of`), the window at `state`: `?` with its size list open, and the
        /// scaling list's rect if `scaling`.
        fn help_placed(
            window: Size,
            state: WindowState,
            scaling: bool,
        ) -> (Place, Option<Rectangle>) {
            let lists = Lists {
                state,
                monitor: Some(LIST_MONITOR),
            };
            let rows = crate::menus::help::rows(Default::default(), Some(&lists));
            let laid = Laid::on(&rows, &Regions::PRODUCT);
            let w = index(&rows, window_size::WINDOW_SIZE);
            let open = Open {
                target: Target::Help(Some(lists)),
                at: Point::ORIGIN,
                serial: 1,
            };
            let place = place_of(open, &laid, Some(w), (&Regions::PRODUCT, window), None);
            let s = index(&window_size::rows(&lists), window_size::SCALING);
            let third = scaling.then(|| third_of(place, &laid, s, window)).flatten();
            (place, third)
        }

        /// From `?`: the size
        /// list 132 × 125 beside `?` to its left, 2 px off — x W − 328 … W − 196 — its first row
        /// level with `Window size` (y 154), so its top 148 (6 above); 859 … 991 × 148 … 273 at
        /// 1187 × 712, 592 … 724 at 920 × 384. `?` (993 … 1183 × 27 … 231) stays open and drawn
        /// under it, `Window size` in the open look while the pointer is in the list;
        /// the list in the list form, `1312 × 668` (the default) checked.
        #[test]
        fn size_list_from_help() {
            crate::theme::load_fonts();
            for (mode, p) in [(Mode::Dark, &DARK), (Mode::Light, &LIGHT)] {
                let (mut shell, (_, laid, place), w) = from_help(mode, WindowState::default());
                assert_eq!(place.outer, r(993.0, 27.0, 190.0, 204.0), "{mode:?}: `?`");
                let (_, list) = place.sub.expect("the size list open");
                assert_eq!(list, r(859.0, 148.0, 132.0, 125.0), "{mode:?}");
                let parent = place.rows(&laid)[w];
                let sizes = place.sub_rows(&laid);
                assert_eq!(
                    (parent.y, sizes[0].y),
                    (154.0, 154.0),
                    "level with `Window size`"
                );
                shell.to(Point::new(sizes[2].center_x() + 20.0, sizes[2].center_y()));
                let img = shell.frame();
                let pad = |b: Rectangle| (b.center_x(), b.y + 3.0);
                assert_eq!(
                    px(&img, pad(place.outer)),
                    rgb(p.menu_bg),
                    "{mode:?}: `?` open"
                );
                assert_eq!(
                    px(&img, pad(list)),
                    rgb(p.menu_bg),
                    "{mode:?}: the list form"
                );
                let open = (place.outer.x + 14.0, parent.center_y());
                assert_eq!(px(&img, open), rgb(p.chip_hover), "{mode:?}: --mn-open");
                let check = row_parts(sizes[1], false).check;
                assert!(nearest(&img, check, p.menu_text) <= 8, "{mode:?}: checked");
            }
            let (small, _) = help_placed(SMALL, WindowState::default(), false);
            assert_eq!(small.outer, r(726.0, 27.0, 190.0, 204.0));
            assert_eq!(
                small.sub.map(|(_, s)| s),
                Some(r(592.0, 148.0, 132.0, 125.0))
            );
        }

        /// From `?`: the
        /// scaling list is the third box, continuing left — x W − 470 … W − 330 — its first row
        /// level with `Scaling` (y 246, the list's top 240), never upward: 717 … 857 × 240 … 420
        /// at 1187 × 712 (240 … 441 with A-16's ninth row); at 920 × 384 kept inside:
        /// x 450 … 590, y 200 … 380 (moved up from `Scaling`'s level since the `?` menu holds
        /// eight rows), 179 … 380 with the ninth row. `Window size` and `Scaling` both in the
        /// open look with the pointer in the scaling list.
        #[test]
        fn scaling_list_from_help() {
            crate::theme::load_fonts();
            let cases = [
                (WindowState::default(), 180.0, 200.0),
                (system_110(), 201.0, 179.0),
            ];
            for (state, h, small_top) in cases {
                let (mut shell, (_, laid, place), w) = from_help(Mode::Dark, state);
                let lists = Lists {
                    state,
                    monitor: Some(LIST_MONITOR),
                };
                let s = index(&window_size::rows(&lists), window_size::SCALING);
                let scaling = place.sub_rows(&laid)[s];
                assert_eq!((scaling.y, scaling.height), (246.0, 21.0));
                shell.to(scaling.center());
                let third = third_of(place, &laid, s, WINDOW).expect("the third box");
                assert_eq!(third, r(717.0, 240.0, 140.0, h), "{h}");
                let steps = third_rows(place, &laid, s, WINDOW);
                assert_eq!(steps[0].y, scaling.y, "level with `Scaling`");
                shell.to(Point::new(steps[1].center_x() + 20.0, steps[1].center_y()));
                let img = shell.frame();
                let p = &DARK;
                assert_eq!(px(&img, (third.center_x(), third.y + 3.0)), rgb(p.menu_bg));
                let (_, list) = place.sub.expect("the size list");
                let parent = place.rows(&laid)[w];
                for (x, y) in [
                    (place.outer.x, parent.center_y()),
                    (list.x, scaling.center_y()),
                ] {
                    assert_eq!(
                        px(&img, (x + 14.0, y)),
                        rgb(p.chip_hover),
                        "--mn-open at {y}"
                    );
                }
                let (_, small) = help_placed(SMALL, state, true);
                assert_eq!(small, Some(r(450.0, small_top, 140.0, h)), "{h} at 384");
            }
        }

        /// `scene` as the harness renders it, with its window `size` (its pointer and earlier
        /// moves re-found there: `scenes::help_path_centres_at`), in `mode`.
        #[cfg(feature = "render")]
        fn help_scene_at(scene: &crate::scenes::Scene, size: Size, mode: Mode) -> Vec<u8> {
            use crate::scenes::{self, render};
            let [window_size, scaling, step] = scenes::help_path_centres_at(size);
            let mut s = scene.clone();
            s.size = size;
            let deep = !s.state.moves.is_empty();
            s.state.moves = if deep {
                vec![window_size, scaling]
            } else {
                Vec::new()
            };
            s.state.cursor = Some(if deep { step } else { window_size });
            let backend = render::Backend::TinySkia;
            render::render_in(&s, backend, mode).expect("rendered").rgba
        }

        /// The A review's open-look condition, in the scene: in
        /// `help-scaling-list-open` as the harness renders it, `Window size` in `?` and `Scaling`
        /// in the size list are both drawn in the open look (`--mn-open`), the three
        /// boxes in the list form at their places (`scaling_list_from_help`).
        #[cfg(feature = "render")]
        #[test]
        fn both_open_rows_in_help_scaling_list_open() {
            crate::theme::load_fonts();
            let scene = crate::scenes::help_scaling_list_open();
            for (mode, p) in [(Mode::Dark, &DARK), (Mode::Light, &LIGHT)] {
                let img = help_scene_at(&scene, WINDOW, mode);
                // `Window size` (y 154 … 174 in `?` at x 993) and `Scaling` (246 … 266 in the
                // size list at x 859, `scaling_list_from_help`; 50 rows higher before the eight-row
                // `?` menu), each on its row's centre as the help path finds it.
                let [window_size, scaling, _] = crate::scenes::help_path_centres_at(WINDOW);
                for (x, y) in [(993.0, window_size.y), (859.0, scaling.y)] {
                    assert_eq!(
                        px(&img, (x + 14.0, y)),
                        rgb(p.chip_hover),
                        "{mode:?} at {y}"
                    );
                }
                // Each box's top pad, 3 px under its top: `?` 27, the size list 148, the third box
                // 240 (`scaling_list_from_help`; 98 and 190 before the eight-row `?` menu).
                for pad in [(1088.0, 30.0), (925.0, 151.0), (787.0, 243.0)] {
                    assert_eq!(px(&img, pad), rgb(p.menu_bg), "{mode:?}: a box at {pad:?}");
                }
            }
        }

        /// The state renders (dark and light, 1187 × 712 and 920 × 384) for the design audit:
        /// `help-size-list-open` and `help-scaling-list-open`, each the path's span + 24 px.
        #[cfg(feature = "render")]
        #[test]
        #[ignore = "writes review renders to $WSIH_B2_RENDERS"]
        fn wsih_b2_review_renders() {
            use crate::scenes::render::{self, Rendered};
            let dir =
                std::env::var("WSIH_B2_RENDERS").expect("WSIH_B2_RENDERS names the directory");
            let dir = std::path::Path::new(&dir);
            crate::theme::load_fonts();
            for size in [WINDOW, SMALL] {
                let (place, third) = help_placed(size, WindowState::default(), true);
                let list = place
                    .sub
                    .map_or(place.outer, |(_, s)| place.outer.union(&s));
                let spans = [list, third.map_or(list, |t| list.union(&t))];
                let scenes = [
                    crate::scenes::help_size_list_open(),
                    crate::scenes::help_scaling_list_open(),
                ];
                for (scene, span) in scenes.iter().zip(spans) {
                    for (mode, tag) in [(Mode::Dark, "dark"), (Mode::Light, "light")] {
                        let img = help_scene_at(scene, size, mode);
                        let a = span.expand(24.0).intersection(&Rectangle::with_size(size));
                        let a = a.expect("on the window");
                        let (x0, y0) = (a.x as u32, a.y as u32);
                        let (w, h) = (a.width as u32, a.height as u32);
                        let mut rgba = Vec::new();
                        for y in y0..y0 + h {
                            let row = (y * size.width as u32 + x0) as usize * 4;
                            rgba.extend_from_slice(&img[row..row + w as usize * 4]);
                        }
                        let image = Rendered {
                            width: w,
                            height: h,
                            rgba,
                        };
                        let png = render::encode_png(&image).expect("encoded");
                        let (sw, sh) = (size.width, size.height);
                        let id = scene.id.trim_start_matches("help-");
                        let file = format!("window-size-in-help-b2-{id}-{sw}x{sh}-{tag}.png");
                        render::write_png(&dir.join(file), &png).expect("written");
                    }
                }
            }
        }

        /// The state renders (dark and light) for the design audit: the size list, the scaling
        /// list, the scaling list with A-16's ninth row, each the lists' span + 24 px.
        #[cfg(feature = "render")]
        #[test]
        #[ignore = "writes review renders to $WSIH_B1_RENDERS"]
        fn wsih_b1_review_renders() {
            use crate::scenes::render::{self, Rendered};
            let dir =
                std::env::var("WSIH_B1_RENDERS").expect("WSIH_B1_RENDERS names the directory");
            let dir = std::path::Path::new(&dir);
            crate::theme::load_fonts();
            let save = |shell: &mut Shell, name: &str, area: Rectangle| {
                let img = shell.frame();
                let a = area
                    .expand(24.0)
                    .intersection(&Rectangle::with_size(WINDOW));
                let a = a.expect("on the window");
                let (x0, y0, w, h) = (a.x as u32, a.y as u32, a.width as u32, a.height as u32);
                let mut rgba = Vec::new();
                for y in y0..y0 + h {
                    let row = (y * WINDOW.width as u32 + x0) as usize * 4;
                    rgba.extend_from_slice(&img[row..row + w as usize * 4]);
                }
                let png = render::encode_png(&Rendered {
                    width: w,
                    height: h,
                    rgba,
                })
                .expect("encoded");
                let file = format!("window-size-in-help-b1-{name}.png");
                render::write_png(&dir.join(file), &png).expect("written");
            };
            for (mode, tag) in [(Mode::Dark, "dark"), (Mode::Light, "light")] {
                let (mut shell, (_, _, place)) = from_grip(mode, WindowState::default());
                save(&mut shell, &format!("size-list-{tag}"), place.outer);
                for (state, name) in [
                    (WindowState::default(), "scaling-list"),
                    (system_110(), "scaling-list-system-110"),
                ] {
                    let (mut shell, _) = from_grip(mode, state);
                    let (_, place, _) = onto_scaling(&mut shell);
                    let span = place
                        .sub
                        .map_or(place.outer, |(_, s)| place.outer.union(&s));
                    save(&mut shell, &format!("{name}-{tag}"), span);
                }
            }
        }
    }
}

/// Part d1 — the range list (its keys, the re-press;
/// N1): its size, place, rows and drawing on the product, the button over its top rows
/// taking the presses there. Expected values are the clauses' numbers, written out (range button
/// (1097, 69, 45 × 20), re-pin 13); every box the app draws comes from the layout.
mod d1 {
    use std::sync::Arc;
    use std::time::Instant;

    use iced::advanced::clipboard;
    use iced::advanced::renderer::{Headless, Style};
    use iced::keyboard::{self, key};
    use iced::mouse::Button;
    use iced::theme::Base;
    use iced::{Color, Event, Pixels, Renderer, Theme, mouse, window};
    use iced_test::runtime::UserInterface;
    use iced_test::runtime::user_interface::Cache;
    use sauceeq_dsp::band::BandParams;

    use super::*;
    use crate::app::SauceApp;
    use crate::backend::DisplayRange::{self, Db6, Db12, Db30};
    use crate::backend::{BandSlot, EqSnapshot, MockBackend};
    use crate::graph::draw::nodes;
    use crate::graph::layout::{FreqView, Layout};
    use crate::menus::Spot;
    use crate::theme::{self, DARK};
    use crate::widgets::list;
    use crate::widgets::menu::MenuItem;

    /// The product app in a 1187 × 712 window, driven one event at a time as the shell drives it.
    struct Shell {
        app: SauceApp,
        mock: Arc<MockBackend>,
        renderer: Renderer,
        cache: Cache,
        cursor: mouse::Cursor,
    }

    impl Shell {
        /// A fresh product app holding `snapshot`.
        fn of(snapshot: EqSnapshot) -> Self {
            theme::load_fonts();
            let mock = Arc::new(MockBackend::new(snapshot));
            let mut app = SauceApp::with_regions(mock.clone(), &Regions::PRODUCT);
            app.update(crate::app::Message::Resized(WINDOW));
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

        /// An empty display at `range`.
        fn at(range: DisplayRange) -> Self {
            Self::of(EqSnapshot {
                display_range: range,
                ..EqSnapshot::default()
            })
        }

        /// The app replaced by a fresh one holding `snapshot` (the renderer kept).
        fn renew(&mut self, snapshot: EqSnapshot) {
            self.mock = Arc::new(MockBackend::new(snapshot));
            self.app = SauceApp::with_regions(self.mock.clone(), &Regions::PRODUCT);
            self.app.update(crate::app::Message::Resized(WINDOW));
            self.cache = Cache::default();
        }

        fn event(&mut self, event: Event) {
            let (cache, cursor) = (std::mem::take(&mut self.cache), self.cursor);
            let mut messages = Vec::new();
            let r = &mut self.renderer;
            let mut ui = UserInterface::build(self.app.view(), WINDOW, cache, r);
            let _ = ui.update(&[event], cursor, r, &mut clipboard::Null, &mut messages);
            self.cache = ui.into_cache();
            for m in messages {
                self.app.update(m);
            }
        }

        fn to(&mut self, p: Point) {
            self.cursor = mouse::Cursor::Available(p);
            self.event(Event::Mouse(mouse::Event::CursorMoved { position: p }));
        }

        fn press(&mut self) {
            self.event(Event::Mouse(mouse::Event::ButtonPressed(Button::Left)));
        }

        fn release(&mut self) {
            self.event(Event::Mouse(mouse::Event::ButtonReleased(Button::Left)));
        }

        fn click_at(&mut self, p: Point) {
            self.to(p);
            self.press();
            self.release();
        }

        fn key(&mut self, named: key::Named) {
            let k = keyboard::Key::Named(named);
            self.event(Event::Keyboard(keyboard::Event::KeyPressed {
                key: k.clone(),
                modified_key: k,
                physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
                location: keyboard::Location::Standard,
                modifiers: keyboard::Modifiers::empty(),
                text: None,
                repeat: false,
            }));
        }

        /// A redraw pass and the frame's RGBA rows (dark mode).
        fn frame(&mut self) -> Vec<u8> {
            let (cache, cursor) = (std::mem::take(&mut self.cache), self.cursor);
            let r = &mut self.renderer;
            let mut ui = UserInterface::build(self.app.view(), WINDOW, cache, r);
            let redraw = [Event::Window(
                window::Event::RedrawRequested(Instant::now()),
            )];
            let _ = ui.update(&redraw, cursor, r, &mut clipboard::Null, &mut Vec::new());
            let (theme, base) = (Theme::Dark, Theme::Dark.base());
            let style = Style {
                text_color: base.text_color,
            };
            ui.draw(r, &theme, &style, cursor);
            let size = Size::new(WINDOW.width as u32, WINDOW.height as u32);
            let rgba = r.screenshot(size, 1.0, base.background_color);
            self.cache = ui.into_cache();
            rgba
        }

        fn open(&self) -> bool {
            self.app.range_menu().is_open()
        }

        fn range(&self) -> DisplayRange {
            self.app.state().snapshot.display_range
        }

        /// Opens the list by a click on the button's middle.
        fn open_list(&mut self) {
            self.click_at(place().button.center());
            assert!(self.open(), "the list opens");
        }
    }

    /// The product's range list in the reference-sized window.
    fn place() -> range::Place {
        range::Place::new(WINDOW, &Regions::PRODUCT)
    }

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
        Rectangle::new(Point::new(x, y), Size::new(w, h))
    }

    /// The pixel at window (x, y) of `img`.
    fn px(img: &[u8], (x, y): (f32, f32)) -> [u8; 3] {
        let i = (y as usize * WINDOW.width as usize + x as usize) * 4;
        [img[i], img[i + 1], img[i + 2]]
    }

    /// `c` as the frame's bytes.
    fn rgb(c: Color) -> [u8; 3] {
        let [r, g, b, _] = c.into_rgba8();
        [r, g, b]
    }

    /// The pixels whose centres lie in `r`.
    fn pixels(r: Rectangle) -> impl Iterator<Item = (f32, f32)> {
        let first = |v: f32| (v - 0.5).ceil().max(0.0) as u32;
        let (x0, x1) = (first(r.x), first(r.x + r.width));
        let (y0, y1) = (first(r.y), first(r.y + r.height));
        (y0..y1).flat_map(move |y| (x0..x1).map(move |x| (x as f32, y as f32)))
    }

    /// How many pixels of `r` differ between `a` and `b`.
    fn differ(a: &[u8], b: &[u8], r: Rectangle) -> usize {
        pixels(r).filter(|&p| px(a, p) != px(b, p)).count()
    }

    /// A point inside row `r`'s pill, clear of its round corners, its check and its text: 6 in and
    /// 8 down from its corner (the check column ends at row x 20, the text starts at 26).
    fn pill(r: Rectangle) -> (f32, f32) {
        (r.x + list::ROW_RADIUS, r.y + 8.0)
    }

    /// The pixels of row `r`'s check box (14 × 14 at row x 5, centred on the row) that
    /// are nearer the menu ink than the well (dark mode).
    fn check_ink(img: &[u8], r: Rectangle) -> usize {
        let check = list::row_parts(r, false).check;
        let luma = |c: [u8; 3]| c.iter().map(|&v| f32::from(v)).sum::<f32>();
        let mid = (luma(rgb(DARK.menu_text)) + luma(rgb(DARK.well))) / 2.0;
        pixels(check).filter(|&p| luma(px(img, p)) > mid).count()
    }

    /// The range list's cases: 86 × 96 with
    /// its right edge on the button's (W − 8, A2P-02), x 1093 … 1179, block y 82 … 178, one well, rows 21
    /// high from y 88 / 109 / 130 / 151 (row x 6, 74 wide); x 826 … 912 at W 920; `3 dB` … `30 dB`,
    /// the current checked; ≥ 4 px inside every edge at 1187 × 712 and 920 × 384. Drawn through
    /// the app: its edge on the layout's columns and rows and no wider, every row's text drawn,
    /// the check only on the current row, and the button drawn over the list's rows 82 … 88.
    #[test]
    fn range_list_beside_its_button() {
        let p = place();
        assert_eq!(
            p.button,
            rect(1134.0, 69.0, 45.0, 20.0),
            "re-pin 13 (A2P-02: W − 53)"
        );
        assert_eq!(p.outer, rect(1093.0, 82.0, 86.0, 96.0));
        let want = [88.0, 109.0, 130.0, 151.0].map(|y| rect(1099.0, y, 74.0, 21.0));
        assert_eq!(p.rows().collect::<Vec<_>>(), want);
        let items = range::items(Db12);
        let wells = list::wells(Regions::PRODUCT.lists.range_form(), p.outer, &items);
        assert_eq!(wells, [rect(1097.0, 86.0, 78.0, 88.0)], "one well");
        let labels: Vec<_> = items.iter().filter_map(MenuItem::label).collect();
        assert_eq!(labels, ["3 dB", "6 dB", "12 dB", "30 dB"]);
        let narrow = range::Place::new(Size::new(920.0, 712.0), &Regions::PRODUCT);
        assert_eq!(narrow.outer, rect(826.0, 82.0, 86.0, 96.0), "W 920");
        for window in [WINDOW, Size::new(920.0, 384.0)] {
            let o = range::Place::new(window, &Regions::PRODUCT).outer;
            let inside = o.x >= 4.0
                && o.y >= 4.0
                && o.x + o.width <= window.width - 4.0
                && o.y + o.height <= window.height - 4.0;
            assert!(inside, "window margin at {window:?}: {o:?}");
        }

        let mut s = Shell::at(Db12);
        s.to(p.button.center());
        let closed = s.frame();
        s.press();
        s.release();
        assert!(s.open());
        let open = s.frame();
        // The probes through the list's place (A2P-02 moved it 37 px right): its left and right
        // edge columns, a column 14 in from its left.
        let (o, b) = (p.outer, p.button);
        let (first_x, last_x) = (o.x, o.x + o.width - 1.0);
        let (edge, mid_y, left_x) = (rgb(DARK.menu_border), 130.0, o.x + 14.0);
        for at in [
            (first_x, mid_y),
            (last_x, mid_y),
            (left_x, 82.0),
            (left_x, 177.0),
        ] {
            assert_eq!(px(&open, at), edge, "the edge at {at:?}");
        }
        for at in [
            (first_x - 1.0, mid_y),
            (last_x + 1.0, mid_y),
            (left_x, 81.0),
            (left_x, 178.0),
        ] {
            assert_eq!(px(&open, at), px(&closed, at), "no wider at {at:?}");
        }
        for (k, r) in p.rows().enumerate() {
            let drawn = differ(&open, &closed, r);
            assert!(drawn >= 20, "row {k}'s text drawn: {drawn} px");
            let ink = check_ink(&open, r);
            assert_eq!(ink > 0, k == 2, "the check on 12 dB only: row {k} {ink} px");
        }
        // The button over the list: its rows 82 … 87 are the open button's, as at row 75 above
        // the list — read 4 px in from each side, whole face pixels beside the radius-7 corners
        // and clear of the value (the outline column 1096 is gone and the
        // face column 1100 lies on the corner's edge at row 87).
        for y in 82..=87 {
            for x in [b.x + 4.0, b.x + b.width - 5.0] {
                let (over, above) = (px(&open, (x, y as f32)), px(&open, (x, 75.0)));
                assert_eq!(over, above, "the button over the list at ({x}, {y})");
            }
        }
    }

    /// N1: the button, drawn over the list's top rows, takes the press
    /// there. On the model with the list open (points through the button b, 1134 … 1178 since
    /// A2P-02): `Control` at (b.x + 22, y) for y 69 … 88 and at b.x /
    /// b.x + 44 for y 82 … 88, `Row(0)` at (b.x + 22, 89) and (list x + 24, 88), `Row(1)` at
    /// (b.x + 28, 109). Through
    /// the app: a press and release at each of those button points leaves the list open, the range
    /// unchanged, no undo state, no host call; a second press and release there is the
    /// re-press (open after it, the list drawn), the range unchanged; then Escape closes it.
    #[test]
    fn the_button_takes_the_press_over_its_open_list() {
        let p = place();
        let b = p.button;
        let button_points: Vec<Point> = (69..=88)
            .map(|y| Point::new(b.x + 22.0, y as f32))
            .chain((82..=88).flat_map(|y| [b.x, b.x + 44.0].map(|x| Point::new(x, y as f32))))
            .collect();
        for &at in &button_points {
            assert_eq!(p.spot(at), Spot::Control, "{at:?}");
        }
        assert_eq!(p.spot(Point::new(b.x + 22.0, 89.0)), Spot::Row(0));
        assert_eq!(p.spot(Point::new(p.outer.x + 24.0, 88.0)), Spot::Row(0));
        assert_eq!(p.spot(Point::new(b.x + 28.0, 109.0)), Spot::Row(1));

        let mut s = Shell::at(Db12);
        let (edge, hover) = (rgb(DARK.menu_border), rgb(DARK.menu_highlight));
        for &at in &button_points {
            // The opening click itself (released on the button it stays open) — its
            // release lands on the overlap rows too (review C1).
            assert!(!s.open(), "closed before the click at {at:?}");
            s.click_at(at);
            assert!(s.open(), "open after a click at {at:?}");
            assert_eq!(s.range(), Db12, "{at:?}");
            assert!(!s.app.state().undo.can_undo(), "{at:?}");
            assert!(s.mock.calls().is_empty(), "{at:?}: {:?}", s.mock.calls());
            s.click_at(at);
            assert!(s.open(), "open after a second press at {at:?}");
            assert_eq!(s.range(), Db12, "{at:?}");
            if at.y == 88.0 {
                // The list drawn, and the lit row follows the same spot: none under the button.
                let img = s.frame();
                assert_eq!(px(&img, (p.outer.x, 130.0)), edge, "the list drawn, {at:?}");
                let first = p.rows().next().expect("four rows");
                assert_ne!(px(&img, pill(first)), hover, "no row lit, {at:?}");
            }
            s.key(key::Named::Escape);
            assert!(!s.open(), "Escape after {at:?}");
        }
        assert!(s.mock.calls().is_empty(), "{:?}", s.mock.calls());
    }

    /// A press on any row of the range button (69 … 88) dragged
    /// 40 px down and released lands in row 2 (`6 dB`, y 109 … 129): 6 dB chosen, the list closed,
    /// one undo state.
    #[test]
    fn forty_px_lands_in_row_2() {
        let mut s = Shell::at(Db12);
        for y in 69..=88 {
            s.renew(EqSnapshot::default());
            let at = Point::new(place().button.x + 22.0, y as f32);
            s.to(at);
            s.press();
            assert!(s.open(), "opens on the press at row {y}");
            s.to(Point::new(at.x, at.y + 40.0));
            s.release();
            assert_eq!(s.range(), Db6, "from row {y}");
            assert!(!s.open(), "closed, from row {y}");
            assert_eq!(s.app.state().undo.past.len(), 1, "from row {y}");
        }
    }

    /// The range list's keys: Down from none marks the first row
    /// at once, a second Down the next, in the marked look — the marked row's pixels are the
    /// pointed-at row's; Enter chooses it (Down, Down, Enter: 6 dB), the list closed.
    #[test]
    fn range_list_keys() {
        let p = place();
        let rows: Vec<Rectangle> = p.rows().collect();
        let hover = rgb(DARK.menu_highlight);
        let mut pointed = Shell::at(Db12);
        pointed.open_list();
        pointed.to(rows[1].center());
        let by_pointer = pointed.frame();
        assert_eq!(px(&by_pointer, pill(rows[1])), hover, "pointed at");

        let mut s = Shell::at(Db12);
        s.open_list();
        let none = s.frame();
        assert!(
            rows.iter().all(|&r| px(&none, pill(r)) != hover),
            "none lit"
        );
        s.key(key::Named::ArrowDown);
        let first = s.frame();
        let lit: Vec<bool> = rows.iter().map(|&r| px(&first, pill(r)) == hover).collect();
        assert_eq!(lit, [true, false, false, false], "Down marks the first row");
        s.key(key::Named::ArrowDown);
        let second = s.frame();
        let lit: Vec<bool> = rows
            .iter()
            .map(|&r| px(&second, pill(r)) == hover)
            .collect();
        assert_eq!(lit, [false, true, false, false], "a second Down the next");
        assert_eq!(differ(&second, &by_pointer, rows[1]), 0, "one look");
        s.key(key::Named::Enter);
        assert_eq!((s.range(), s.open()), (Db6, false), "Enter chooses 6 dB");
    }

    /// Re-pin 9: a second press on the button with the list open
    /// leaves it open, the range unchanged. Re-pin 9 as built: the build draws the list in the
    /// frame after the second press and after its release — no frame without it (the
    /// flicker frame is not built).
    #[test]
    fn re_press_flicker() {
        let mut s = Shell::at(Db12);
        s.open_list();
        let edge = rgb(DARK.menu_border);
        let on = (place().outer.x, 130.0);
        s.press();
        assert!(s.open(), "open on the second press");
        assert_eq!(px(&s.frame(), on), edge, "the frame after the press");
        s.release();
        assert!(s.open(), "open after its release");
        assert_eq!(px(&s.frame(), on), edge, "the frame after the release");
        assert_eq!(s.range(), Db12);
        assert!(!s.app.state().undo.can_undo());
    }

    /// After an expanding drag (a 12 dB display's dot
    /// dragged above the window and released there) the list's check is on the expanded range,
    /// 30 dB — the model's rows and the drawn check.
    #[test]
    fn check_follows_expand() {
        let params = BandParams {
            freq_hz: 1000.0,
            gain_db: 0.0,
            ..BandParams::default_for(sauceeq_dsp::band::Shape::Bell)
        };
        let mut snapshot = EqSnapshot::default();
        let (used, solo) = (true, false);
        snapshot.bands[0] = BandSlot { used, params, solo };
        let mut s = Shell::of(snapshot);
        let layout = Layout::new(WINDOW, &Regions::PRODUCT, Db12, FreqView::full());
        let c = nodes::centre(&params, &layout);
        let dot = Point::new(c.x.floor() + 0.5, c.y.floor() + 0.5);
        s.to(dot);
        s.press();
        s.to(Point::new(dot.x, dot.y - 76.0));
        s.event(Event::Mouse(mouse::Event::CursorLeft));
        s.to(Point::new(dot.x, dot.y - 306.0));
        s.to(Point::new(dot.x, dot.y - 336.0));
        assert_eq!(s.app.state().drawn_range(), Db30, "expanded while held");
        s.release();
        assert_eq!(s.range(), Db30, "the expanded range stays");
        s.open_list();
        let checked: Vec<bool> = range::items(s.range())
            .iter()
            .map(|i| matches!(i, MenuItem::Action { checked: true, .. }))
            .collect();
        assert_eq!(checked, [false, false, false, true]);
        let img = s.frame();
        let ink: Vec<bool> = place().rows().map(|r| check_ink(&img, r) > 0).collect();
        assert_eq!(ink, [false, false, false, true], "the drawn check on 30 dB");
    }
}

/// Part d2 — the shape and slope menus in the list form (their
/// fades and sizes) as the product draws them, through the app with the frame clock in
/// the test's hand. Expected values are the clauses' numbers, written out; every box comes from
/// the layout (`menus::Model::place`, `MenuBox::row`).
mod d2 {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use iced::advanced::clipboard;
    use iced::advanced::renderer::{Headless, Style};
    use iced::keyboard::{self, key};
    use iced::mouse::Button;
    use iced::theme::Base;
    use iced::widget::canvas;
    use iced::{Color, Event, Pixels, Renderer, Theme, mouse, window};
    use iced_test::runtime::UserInterface;
    use iced_test::runtime::user_interface::Cache;
    use sauceeq_dsp::band::{BandParams, Slope};

    use super::*;
    use crate::app::{Message, SauceApp};
    use crate::backend::{BandSlot, EqSnapshot, MockBackend};
    use crate::glyphs;
    use crate::menus::{
        FADE_IN_DELAY_MS, FADE_IN_MS, FADE_OUT_DELAY_MS, FADE_OUT_MS, Fade, Item, Model, Spot,
        shape, slope,
    };
    use crate::panel::PanelButton;
    use crate::theme::{self, DARK, LIGHT, Mode, Palette};
    use crate::widgets::list;

    /// One frame at 60 Hz, ms: The fade times hold to ± this.
    const FRAME_MS: f64 = 16.7;

    /// The product app in a 1187 × 712 window, one band selected, driven one event at a time as
    /// the shell drives it, every redraw at an instant the test names.
    struct Shell {
        app: SauceApp,
        renderer: Renderer,
        cache: Cache,
        cursor: mouse::Cursor,
        mode: Mode,
    }

    impl Shell {
        fn with(params: BandParams, mode: Mode) -> Self {
            let mut snapshot = EqSnapshot::default();
            let (used, solo) = (true, false);
            snapshot.bands[0] = BandSlot { used, params, solo };
            let mock = Arc::new(MockBackend::new(snapshot));
            let mut app = SauceApp::with_regions(mock, &Regions::PRODUCT).with_mode(mode);
            app.update(Message::Resized(WINDOW));
            let id = app.state().used_bands()[0];
            app.state_mut().select_only(id);
            let (cache, cursor) = (Cache::default(), mouse::Cursor::Unavailable);
            Self {
                app,
                renderer: renderer(),
                cache,
                cursor,
                mode,
            }
        }

        fn event(&mut self, event: Event) {
            if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
                self.cursor = mouse::Cursor::Available(position);
            }
            let (cache, cursor) = (std::mem::take(&mut self.cache), self.cursor);
            let mut messages = Vec::new();
            theme::in_mode(self.mode, || {
                let r = &mut self.renderer;
                let mut ui = UserInterface::build(self.app.view(), WINDOW, cache, r);
                let _ = ui.update(&[event], cursor, r, &mut clipboard::Null, &mut messages);
                self.cache = ui.into_cache();
            });
            for m in messages {
                self.app.update(m);
            }
        }

        fn to(&mut self, p: Point) {
            self.event(Event::Mouse(mouse::Event::CursorMoved { position: p }));
        }

        fn click_at(&mut self, p: Point) {
            self.to(p);
            self.event(Event::Mouse(mouse::Event::ButtonPressed(Button::Left)));
            self.event(Event::Mouse(mouse::Event::ButtonReleased(Button::Left)));
        }

        fn escape(&mut self) {
            let escape = key::Named::Escape;
            self.event(Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(escape),
                modified_key: keyboard::Key::Named(escape),
                physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
                location: keyboard::Location::Standard,
                modifiers: keyboard::Modifiers::empty(),
                text: None,
                repeat: false,
            }));
        }

        /// The shell's frame at `t`: its `RedrawRequested(t)` pass, drawn; the RGBA rows.
        fn frame(&mut self, t: Instant) -> Vec<u8> {
            let (cache, cursor) = (std::mem::take(&mut self.cache), self.cursor);
            theme::in_mode(self.mode, || {
                let r = &mut self.renderer;
                let mut ui = UserInterface::build(self.app.view(), WINDOW, cache, r);
                let redraw = [Event::Window(window::Event::RedrawRequested(t))];
                let mut messages: Vec<Message> = Vec::new();
                let _ = ui.update(&redraw, cursor, r, &mut clipboard::Null, &mut messages);
                assert!(messages.is_empty(), "a redraw publishes nothing");
                let (theme, base) = (Theme::Dark, Theme::Dark.base());
                let style = Style {
                    text_color: base.text_color,
                };
                ui.draw(r, &theme, &style, cursor);
                let size = Size::new(WINDOW.width as u32, WINDOW.height as u32);
                let rgba = r.screenshot(size, 1.0, base.background_color);
                self.cache = ui.into_cache();
                rgba
            })
        }

        /// The centre of the band controls' `button` cell on the product layout.
        fn button(&self, button: PanelButton) -> Point {
            let m = crate::panel::Model::of(self.app.state()).expect("a panel");
            let o = crate::panel::widget::origin(&m, WINDOW, &Regions::PRODUCT).expect("fits");
            let (_, cell) = (Regions::PRODUCT.panel_cells.iter().copied())
                .find(|(b, _)| *b == button)
                .expect("the cell");
            cell.rect(o.x, o.y).center()
        }

        /// The open menu's model and place on the product layout.
        fn menu(&self) -> (Model, crate::menus::Place) {
            let state = self.app.state();
            let m = Model::of(state, &Regions::PRODUCT, self.app.menus()).expect("a menu");
            let place = m.place(WINDOW).expect("placed");
            (m, place)
        }

        /// The open menu's block and row `i` in the window.
        fn boxes(&self, i: usize) -> (Rectangle, Rectangle) {
            let (_, pl) = self.menu();
            let o = pl.origin;
            let (block, row) = (pl.frame.outline_box(), pl.frame.row(i));
            (block.rect(o.x, o.y), row.rect(o.x, o.y))
        }

        /// Opens `button`'s menu with a click, its first frame at `t0`, and frames it after its
        /// fade-in.
        fn open_settled(&mut self, button: PanelButton, t0: Instant) -> Vec<u8> {
            let at = self.button(button);
            self.click_at(at);
            let _ = self.frame(t0);
            self.frame(t0 + Duration::from_millis(300))
        }
    }

    fn renderer() -> Renderer {
        iced::futures::executor::block_on(<Renderer as Headless>::new(
            theme::FONT,
            Pixels(16.0),
            Some("tiny-skia"),
        ))
        .expect("headless renderer")
    }

    /// A canvas drawing `0` over the whole window, for [`alone`].
    struct Alone<F>(F);

    impl<F: Fn(&mut canvas::Frame)> canvas::Program<()> for Alone<F> {
        type State = ();

        fn draw(
            &self,
            _: &(),
            renderer: &Renderer,
            _: &Theme,
            bounds: Rectangle,
            _: mouse::Cursor,
        ) -> Vec<canvas::Geometry> {
            let mut frame = canvas::Frame::new(renderer, bounds.size());
            (self.0)(&mut frame);
            vec![frame.into_geometry()]
        }
    }

    /// `draw` alone in a dark 1187 × 712 window: the frame's RGBA rows.
    fn alone<F: Fn(&mut canvas::Frame)>(draw: F) -> Vec<u8> {
        let mut r = renderer();
        let canvas = iced::widget::Canvas::new(Alone(draw))
            .width(iced::Length::Fill)
            .height(iced::Length::Fill);
        let root = iced::Element::<()>::from(canvas);
        let mut ui = UserInterface::build(root, WINDOW, Cache::default(), &mut r);
        let base = Theme::Dark.base();
        let style = Style {
            text_color: base.text_color,
        };
        ui.draw(&mut r, &Theme::Dark, &style, mouse::Cursor::Unavailable);
        let size = Size::new(WINDOW.width as u32, WINDOW.height as u32);
        r.screenshot(size, 1.0, base.background_color)
    }

    fn rgb(c: Color) -> [u8; 3] {
        let [r, g, b, _] = c.into_rgba8();
        [r, g, b]
    }

    fn px(img: &[u8], (x, y): (f32, f32)) -> [u8; 3] {
        let i = (y as usize * WINDOW.width as usize + x as usize) * 4;
        [img[i], img[i + 1], img[i + 2]]
    }

    /// The largest channel difference between two pixels.
    fn dist(a: [u8; 3], b: [u8; 3]) -> u8 {
        (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0)
    }

    /// Every pixel of `r` (its whole-pixel span).
    fn pixels(r: Rectangle) -> impl Iterator<Item = (f32, f32)> {
        let (xs, ys) = (
            r.x.floor() as u32..(r.x + r.width).ceil() as u32,
            r.y.floor() as u32..(r.y + r.height).ceil() as u32,
        );
        ys.flat_map(move |y| xs.clone().map(move |x| (x as f32, y as f32)))
    }

    /// How close the pixel of `img` in `r` nearest to `c` comes to it (0: exactly `c`).
    fn nearest(img: &[u8], r: Rectangle, c: Color) -> u8 {
        pixels(r)
            .map(|p| dist(px(img, p), rgb(c)))
            .min()
            .unwrap_or(u8::MAX)
    }

    /// The pixels of `r` that differ between `a` and `b`.
    fn changed(a: &[u8], b: &[u8], r: Rectangle) -> usize {
        pixels(r).filter(|&p| px(a, p) != px(b, p)).count()
    }

    /// The `w` × `h` rectangle at (x, y) of the rectangle `of`.
    fn inside(of: Rectangle, x: f32, y: f32, w: f32, h: f32) -> Rectangle {
        Rectangle::new(Point::new(of.x + x, of.y + y), Size::new(w, h))
    }

    const MODES: [(Mode, &Palette); 2] = [(Mode::Dark, &DARK), (Mode::Light, &LIGHT)];

    /// The band colour (`--b-line`) of band 1, the one the menus open for.
    fn band(p: &Palette) -> Color {
        p.band_colour(0)
    }

    /// The shape menu 150 × 222 (`--sz-mn-shape-w`, ten rows of 21 + 12) at the
    /// anchor — block x 88, its bottom edge at block y 4 — one well, ten rows from block (6, 6);
    /// at rest the mark (row x 4 … 24) `--c-ink-2` and the name (from row x 30) `--c-ink`; the
    /// current row's name heavier (`--fw-value`), it, the mark and a check at row x w − 34 … w − 20
    /// in `--b-line`; the row pointed at — the current one too — the `--mn-hover` fill, its name,
    /// mark and check `--mn-hover-text`. Both modes.
    #[test]
    fn shape_menu_rows() {
        crate::theme::load_fonts();
        for (mode, p) in MODES {
            let what = |s: &str| format!("{mode:?}: {s}");
            let mut sh = Shell::with(BandParams::default(), mode);
            let t0 = Instant::now();
            let img = sh.open_settled(PanelButton::Shape, t0);
            let (m, pl) = sh.menu();
            let panel = pl.panel.expect("hangs from the band controls");
            let (block, row0) = sh.boxes(0);
            assert_eq!(block.size(), Size::new(150.0, 222.0), "{}", what("size"));
            let bottom = block.y + block.height;
            assert_eq!((block.x - panel.x, bottom - panel.y), (88.0, 4.0), "anchor");
            let want = inside(block, 6.0, 6.0, 138.0, 21.0);
            assert_eq!(row0, want, "{}", what("row 0"));
            assert_eq!(m.rows.len(), 10);
            let (_, row9) = sh.boxes(9);
            assert_eq!(row9.y + row9.height, bottom - 6.0, "row 9");
            // The block's pad, the well.
            let pad = (block.x + 3.0, row0.y + 30.0);
            assert!(
                dist(px(&img, pad), rgb(p.menu_bg)) <= 1,
                "{}",
                what("block")
            );
            let well = (row0.x - 1.0, row0.y + 30.0);
            assert!(dist(px(&img, well), rgb(p.well)) <= 1, "{}", what("well"));
            // A row at rest (Low Shelf, row 1): its mark and name; no fill, no check.
            let (_, r1) = sh.boxes(1);
            let mark = inside(r1, 4.0, 4.5, 20.0, 12.0);
            assert_eq!(shape::mark_box(r1), mark);
            assert!(
                nearest(&img, mark, p.ink_2) <= 8,
                "{}",
                what("mark at rest")
            );
            let name = inside(r1, 30.0, 4.0, 60.0, 13.0);
            assert!(nearest(&img, name, p.menu_text) <= 8, "{}", what("name"));
            assert!(dist(px(&img, (r1.x + 1.0, r1.y + 10.0)), rgb(p.well)) <= 1);
            let check1 = inside(r1, 116.0, 3.5, 14.0, 14.0);
            let bare = pixels(check1).all(|q| dist(px(&img, q), rgb(p.well)) <= 1);
            assert!(bare, "{}", what("no check at rest"));
            // The current row (Bell, row 0): mark, name and check in the band colour.
            let b = band(p);
            assert!(nearest(&img, inside(row0, 4.0, 4.5, 20.0, 12.0), b) <= 8);
            assert!(nearest(&img, inside(row0, 30.0, 4.0, 40.0, 13.0), b) <= 8);
            let check = shape::check_box(row0);
            // Row x w − 34 … w − 20 at w 150: 116 … 130.
            assert_eq!(check, inside(row0, 116.0, 3.5, 14.0, 14.0), "row x w − 34");
            assert!(nearest(&img, check, b) <= 8, "{}", what("the check"));
            // Heavier: "Bell" current inks more than "Bell" at rest (a Low Shelf's menu).
            let mut other = Shell::with(BandParams::default_for(Shape::LowShelf), mode);
            let rest = other.open_settled(PanelButton::Shape, t0);
            let (_, o0) = other.boxes(0);
            let inked = |img: &[u8], r: Rectangle| {
                let r = inside(r, 30.0, 4.0, 60.0, 13.0);
                pixels(r)
                    .filter(|&q| dist(px(img, q), rgb(p.well)) > 40)
                    .count()
            };
            let (heavy, light) = (inked(&img, row0), inked(&rest, o0));
            assert!(heavy > light, "{}: {heavy} > {light}", what("850 over 750"));
            // Pointed at: row 2, then the current row 0.
            for (i, current) in [(2, false), (0, true)] {
                let (_, r) = sh.boxes(i);
                sh.to(r.center());
                let lit = sh.frame(t0 + Duration::from_millis(400));
                let fill = (r.x + 1.0, r.y + 10.0);
                let hover = rgb(p.menu_highlight);
                assert!(dist(px(&lit, fill), hover) <= 1, "{}", what("the fill"));
                let text = p.menu_highlight_text;
                assert!(nearest(&lit, inside(r, 30.0, 4.0, 40.0, 13.0), text) <= 8);
                assert!(nearest(&lit, inside(r, 4.0, 4.5, 20.0, 12.0), text) <= 8);
                if current {
                    assert!(nearest(&lit, shape::check_box(r), text) <= 8, "lit check");
                }
            }
        }
    }

    /// The slope menu 120 × (21 · rows + 12) (`--sz-mn-slope-w`; Bell's 8: 180, a cut's
    /// 11: 243) at block x 219, its bottom edge at block y 4; each row the marker (row x 4 … 18,
    /// y 4 … 17) and the text from row x 24, both `--c-ink-2` at rest; the current row and the
    /// row pointed at alike — the text `--c-ink`, the marker `--b-line` — and the row pointed at
    /// gets no fill. Both modes.
    #[test]
    fn slope_menu_rows() {
        crate::theme::load_fonts();
        for (mode, p) in MODES {
            let what = |s: &str| format!("{mode:?}: {s}");
            for (shape, rows, height) in [(Shape::Bell, 8, 180.0), (Shape::LowCut, 11, 243.0)] {
                let mut sh = Shell::with(BandParams::default_for(shape), mode);
                let _ = sh.open_settled(PanelButton::Slope, Instant::now());
                let (m, pl) = sh.menu();
                let panel = pl.panel.expect("hangs from the band controls");
                let (block, _) = sh.boxes(0);
                assert_eq!(m.rows.len(), rows);
                assert_eq!(block.size(), Size::new(120.0, height), "{}", what("size"));
                let bottom = block.y + block.height;
                assert_eq!((block.x - panel.x, bottom - panel.y), (219.0, 4.0));
            }
            let mut sh = Shell::with(BandParams::default(), mode);
            let t0 = Instant::now();
            let img = sh.open_settled(PanelButton::Slope, t0);
            let (m, _) = sh.menu();
            let current = m.rows.iter().position(|r| r.current).expect("current");
            assert_eq!(m.rows[current].item, Item::Slope(Slope::DbPerOct(12.0)));
            let (_, r1) = sh.boxes(1);
            let marker = slope::marker_box(r1);
            assert_eq!(marker, inside(r1, 4.0, 4.0, 14.0, 13.0));
            assert!(
                nearest(&img, marker, p.ink_2) <= 8,
                "{}",
                what("marker at rest")
            );
            let text = inside(r1, 24.0, 4.0, 50.0, 13.0);
            assert!(
                nearest(&img, text, p.ink_2) <= 8,
                "{}",
                what("text at rest")
            );
            assert!(
                nearest(&img, text, p.menu_text) > 24,
                "{}",
                what("not --c-ink")
            );
            let b = band(p);
            let (_, rc) = sh.boxes(current);
            assert!(
                nearest(&img, slope::marker_box(rc), b) <= 8,
                "{}",
                what("marker")
            );
            let ct = inside(rc, 24.0, 4.0, 50.0, 13.0);
            assert!(
                nearest(&img, ct, p.menu_text) <= 8,
                "{}",
                what("current text")
            );
            // Pointed at (row 2): as the current row, no fill.
            let (_, r2) = sh.boxes(2);
            sh.to(Point::new(r2.x + r2.width - 4.0, r2.center_y()));
            let lit = sh.frame(t0 + Duration::from_millis(400));
            assert!(
                nearest(&lit, slope::marker_box(r2), b) <= 8,
                "{}",
                what("marker")
            );
            let lt = inside(r2, 24.0, 4.0, 50.0, 13.0);
            assert!(nearest(&lit, lt, p.menu_text) <= 8, "{}", what("lit text"));
            let bare = (r2.x + r2.width - 3.0, r2.y + 10.0);
            assert!(
                dist(px(&lit, bare), rgb(p.well)) <= 1,
                "{}",
                what("no fill")
            );
        }
    }

    /// The current row's tab at rest — 22 × 17, corner 5, `--b-line`, its left 11 px
    /// left of the menu's, centred on the current row; two grips 2 × 7, 2 apart, centred,
    /// `--b-on` (`--c-plot`). Its press area is the whole tab (#81): a click on its outer 11 px,
    /// outside the block, keeps the menu open, nothing chosen; one on its inner 11 px lies on the
    /// block's pad (no row: the menu stays open, nothing chosen).
    #[test]
    fn slope_menu_tab_at_rest() {
        crate::theme::load_fonts();
        for (mode, p) in MODES {
            let what = |s: &str| format!("{mode:?}: {s}");
            let mut sh = Shell::with(BandParams::default(), mode);
            let t0 = Instant::now();
            let img = sh.open_settled(PanelButton::Slope, t0);
            let (m, _) = sh.menu();
            let current = m.rows.iter().position(|r| r.current).expect("current");
            let (block, rc) = sh.boxes(current);
            let tab = slope::tab_box(block.x, rc);
            let want = Rectangle::new(
                Point::new(block.x - 11.0, rc.y + 2.0),
                Size::new(22.0, 17.0),
            );
            assert_eq!(tab, want, "{}", what("place"));
            let b = band(p);
            for q in [(tab.x + 4.0, tab.y + 8.0), (tab.x + 17.0, tab.y + 3.0)] {
                assert!(dist(px(&img, q), rgb(b)) <= 2, "{}", what("the tab"));
            }
            let [g0, g1] = slope::grips(tab);
            let want = (
                inside(tab, 8.0, 5.0, 2.0, 7.0),
                inside(tab, 12.0, 5.0, 2.0, 7.0),
            );
            assert_eq!((g0, g1), want, "{}", what("grips"));
            for g in [g0, g1] {
                assert!(nearest(&img, g, p.display_bg_mid) <= 24, "{}", what("grip"));
            }
            let beside = (tab.x - 2.0, tab.y + 8.0);
            assert!(
                dist(px(&img, beside), rgb(b)) > 24,
                "{}",
                what("its left edge")
            );
            // The tab's press area (#81): the outer part is the tab's, not the outside.
            let before = sh.app.state().snapshot.bands[0].params;
            sh.click_at(Point::new(tab.x + 2.0, rc.center_y()));
            assert_eq!(
                sh.app.menus().kind(),
                Some(MenuKind::Slope),
                "{}",
                what("outer part: the tab's, the menu open")
            );
            assert_eq!(sh.app.state().snapshot.bands[0].params, before);
            sh.escape();
            assert_eq!(
                sh.app.menus().kind(),
                None,
                "{}",
                what("closed for the reopen")
            );
            let _ = sh.open_settled(PanelButton::Slope, t0 + Duration::from_millis(1000));
            let (_, pl) = sh.menu();
            let inner = Point::new(block.x + 3.0, rc.center_y());
            assert_eq!(
                pl.spot(inner),
                Spot::Frame,
                "{}",
                what("inner part: the pad")
            );
            sh.click_at(inner);
            assert!(sh.app.menus().kind().is_some(), "{}", what("stays open"));
            assert_eq!(sh.app.state().snapshot.bands[0].params, before);
        }
    }

    /// Each row draws its shape's mark from the glyph module at
    /// 20 × 12 in the shape order — row i's mark box pixel for pixel the glyph module's
    /// `shape_mark(i)` drawn alone at the same box on the well, in the row's ink.
    #[test]
    fn shape_marks_in_rows() {
        crate::theme::load_fonts();
        let p = &DARK;
        let mut sh = Shell::with(BandParams::default(), Mode::Dark);
        let img = sh.open_settled(PanelButton::Shape, Instant::now());
        let (m, _) = sh.menu();
        let boxes: Vec<Rectangle> = (0..10).map(|i| shape::mark_box(sh.boxes(i).1)).collect();
        for (i, row) in m.rows.iter().enumerate() {
            assert_eq!(row.item, Item::Shape(Shape::ALL[i]), "row {i}");
        }
        let marks = alone(|f| {
            for (i, at) in boxes.iter().enumerate() {
                let ink = if i == 0 { band(p) } else { p.ink_2 };
                let ground = inside(*at, -2.0, -2.0, at.width + 4.0, at.height + 4.0);
                f.fill_rectangle(ground.position(), ground.size(), p.well);
                let g = glyphs::shape_mark(Shape::ALL[i].index());
                let (pos, size) = (at.position(), at.size());
                glyphs::draw(f, g, pos, size, list::GLYPH_RULE, ink, p.well);
            }
        });
        for (i, at) in boxes.iter().enumerate() {
            assert_eq!(
                changed(&img, &marks, *at),
                0,
                "row {i}: {:?}",
                Shape::ALL[i]
            );
            let inked = pixels(*at).filter(|&q| px(&img, q) != rgb(p.well)).count();
            assert!(inked > 20, "row {i} draws its mark");
        }
    }

    /// The fades on an injected clock, ± one frame (16.7 ms) on each time. The layer's fade
    /// ([`Fade`]): after the opening press, nothing until 76 ms, opacity 0.5 ± 0.03 at 166 ms,
    /// 1 at 256 ms (linear); after a click on a row, unchanged until 69 ms, gone at 269 ms. Through
    /// the app (the slope menu's tab, a solid band-coloured patch outside the block): the same
    /// times on its pixels, and Escape, a press outside and a double-click on a row draw nothing
    /// on the next frame. (The release ending a press-drag: main opens the menus on the
    /// release — no such release to time.)
    #[test]
    fn menu_fades_open_and_close() {
        crate::theme::load_fonts();
        let ms = |t: Instant, v: f64| t + Duration::from_secs_f64(v / 1000.0);
        let (early, late) = (-FRAME_MS, FRAME_MS);
        let t0 = Instant::now();
        let mut f = Fade::default();
        f.see(None);
        f.pressed();
        f.see(Some(1));
        f.frame(t0);
        let opening = |mut f: Fade, v: f64| {
            f.frame(ms(t0, v));
            f.opening()
        };
        let first = FADE_IN_DELAY_MS as f64;
        let full = (FADE_IN_DELAY_MS + FADE_IN_MS) as f64;
        assert_eq!((first, full), (76.0, 256.0));
        assert_eq!(opening(f, first + early), 0.0, "nothing before 76 ms");
        assert!(opening(f, first + late) > 0.0, "drawn by 76 ms");
        let half = opening(f, 166.0);
        assert!((half - 0.5).abs() <= 0.03, "0.5 at 166 ms: {half}");
        assert!(opening(f, full + early) < 1.0);
        assert_eq!(opening(f, full + late), 1.0, "1 at 256 ms");
        let mut out = f;
        out.frame(ms(t0, 400.0));
        assert!(!out.animating(), "settled");
        out.clicked();
        out.see(None);
        let tc = ms(t0, 1000.0);
        out.frame(tc);
        let closing = |mut f: Fade, v: f64| {
            f.frame(ms(tc, v));
            f.closing()
        };
        let still = FADE_OUT_DELAY_MS as f64;
        let gone = (FADE_OUT_DELAY_MS + FADE_OUT_MS) as f64;
        assert_eq!((still, gone), (69.0, 269.0));
        assert_eq!(closing(out, still + early), Some(1.0), "unchanged");
        assert!(closing(out, still + late).is_some_and(|o| o < 1.0));
        assert!(closing(out, gone + early).is_some());
        assert_eq!(closing(out, gone + late), None, "gone at 269 ms");
        // Opened with no press (the app's messages, a fresh interface): settled at once.
        let mut quiet = Fade::default();
        quiet.see(None);
        quiet.see(Some(2));
        quiet.frame(t0);
        assert_eq!(quiet.opening(), 1.0);

        // Through the app: the tab's patch at block x − 9, the current row's middle.
        let b = rgb(band(&DARK));
        let mut sh = Shell::with(BandParams::default(), Mode::Dark);
        let t0 = Instant::now();
        let closed = sh.frame(t0);
        let slope_at = sh.button(PanelButton::Slope);
        sh.click_at(slope_at);
        let t1 = ms(t0, 1000.0);
        let opened = sh.frame(t1);
        let (m, _) = sh.menu();
        let current = m.rows.iter().position(|r| r.current).expect("current");
        let (block, rc) = sh.boxes(current);
        let patch = (block.x - 9.0, rc.center_y().floor());
        let bg = px(&closed, patch);
        assert_eq!(changed(&closed, &opened, block), 0, "the opening frame");
        let at = |sh: &mut Shell, v: f64| px(&sh.frame(ms(t1, v)), patch);
        assert_eq!(at(&mut sh, first + early), bg, "nothing before 76 ms");
        assert_ne!(at(&mut sh, first + late), bg, "drawn by 76 ms");
        let share = |q: [u8; 3]| {
            let i = (0..3).max_by_key(|&i| b[i].abs_diff(bg[i])).unwrap_or(0);
            (f64::from(q[i]) - f64::from(bg[i])) / (f64::from(b[i]) - f64::from(bg[i]))
        };
        let half = share(at(&mut sh, 166.0));
        assert!(
            (half - 0.5).abs() <= 0.03 + 1.0 / 128.0,
            "0.5 at 166 ms: {half}"
        );
        assert_eq!(at(&mut sh, full + late), b, "1 at 256 ms");
        // A click on another row: the menu drawn unchanged until 69 ms, gone at 269.
        let settled = sh.frame(ms(t1, 500.0));
        let (_, r2) = sh.boxes(2);
        sh.click_at(r2.center());
        assert_eq!(sh.app.menus().kind(), None, "closed by the click");
        let t2 = ms(t1, 2000.0);
        let after = |sh: &mut Shell, v: f64| sh.frame(ms(t2, v));
        let _ = after(&mut sh, 0.0);
        let held = after(&mut sh, still + early);
        assert_eq!(
            px(&held, patch),
            px(&settled, patch),
            "unchanged until 69 ms"
        );
        assert_ne!(
            px(&after(&mut sh, still + late), patch),
            b,
            "fading by 69 ms"
        );
        assert_eq!(
            px(&after(&mut sh, gone + late), patch),
            bg,
            "gone at 269 ms"
        );

        // At once: Escape, a press outside, a double-click on a row.
        let mut sh = Shell::with(BandParams::default(), Mode::Dark);
        let t0 = Instant::now();
        let closed = sh.frame(t0);
        let _ = sh.open_settled(PanelButton::Slope, ms(t0, 10.0));
        let (block, _) = sh.boxes(0);
        sh.escape();
        assert_eq!(sh.app.menus().kind(), None);
        let next = sh.frame(ms(t0, 400.0));
        assert_eq!(changed(&closed, &next, block), 0, "Escape: nothing drawn");
        let _ = sh.open_settled(PanelButton::Slope, ms(t0, 1000.0));
        sh.click_at(Point::new(100.0, 200.0));
        assert_eq!(sh.app.menus().kind(), None);
        let next = sh.frame(ms(t0, 1400.0));
        assert_eq!(changed(&closed, &next, block), 0, "outside: nothing drawn");
        let _ = sh.open_settled(PanelButton::Slope, ms(t0, 2000.0));
        let (_, r) = sh.boxes(2);
        sh.click_at(r.center());
        sh.click_at(r.center());
        let next = sh.frame(ms(t0, 2400.0));
        let later = sh.frame(ms(t0, 3000.0));
        assert_eq!(
            changed(&later, &next, block),
            0,
            "double-click: nothing drawn"
        );
    }

    /// "Function that must not change" (d2), on the product: a click on the shape well opens the
    /// menu and the release of that click chooses nothing; a click on the block's pad chooses
    /// nothing and leaves it open; a click on each row then chooses its shape; a click on each
    /// row of a cut's slope menu its slope. Escape closes it with no menu on the next frame
    /// (`menu_fades_open_and_close`). (The press-drag — press on the well, drag to a row, release — is
    /// not built on main: the menus open on the release.)
    #[test]
    fn the_shape_and_slope_rows_choose_on_the_product() {
        crate::theme::load_fonts();
        for (i, want) in Shape::ALL.into_iter().enumerate() {
            let mut sh = Shell::with(BandParams::default(), Mode::Dark);
            let at = sh.button(PanelButton::Shape);
            sh.click_at(at);
            assert_eq!(sh.app.menus().kind(), Some(MenuKind::Shape));
            assert_eq!(sh.app.state().snapshot.bands[0].params.shape, Shape::Bell);
            let (block, r) = sh.boxes(i);
            sh.click_at(Point::new(block.x + 2.0, block.y + 2.0));
            assert_eq!(sh.app.menus().kind(), Some(MenuKind::Shape), "the pad");
            sh.click_at(r.center());
            assert_eq!(sh.app.menus().kind(), None);
            assert_eq!(sh.app.state().snapshot.bands[0].params.shape, want);
        }
        let cut = BandParams::default_for(Shape::LowCut);
        for (i, want) in Shape::LowCut.fixed_slopes().iter().enumerate() {
            let mut sh = Shell::with(cut, Mode::Dark);
            let at = sh.button(PanelButton::Slope);
            sh.click_at(at);
            let (_, r) = sh.boxes(i);
            sh.click_at(r.center());
            assert_eq!(sh.app.menus().kind(), None);
            let got = sh.app.state().snapshot.bands[0].params.slope;
            assert_eq!(got, Shape::LowCut.clamp_slope(*want), "row {i}");
        }
    }
}
