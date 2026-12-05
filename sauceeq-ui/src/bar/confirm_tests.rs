//! The delete confirm's look and place (the preset-edit design's E-6, E-7). The slice's values were
//! measured on its boards; "the build's own shaping binds" (E-6, as the 0.2 looks' revision 1), so the
//! widths pinned here are the build's (`bar::draw::advance`, the bundled Nunito 750 at 12 px),
//! each beside the board's: `Cancel` 38 (board 39) and `Delete` 37 (39), their buttons 54 and 53
//! (55 each); `Drum bus` → q 173 (175), block 307 (312). The rules and the place are the slice's
//! exactly: (488, 26) at 1312 × 668, (222, 26) at 920 × 384; the `Delete` row's top 142 with none
//! saved.

use iced::{Point, Rectangle, Size};

use super::confirm::*;
use super::draw::{TEXT_FACE, TEXT_PX, advance};
use super::message::text_width;
use crate::hoverpanel::Which;
use crate::hoverpanel::layer::panel_rect;
use crate::menus::context::{self, Laid, Open, Target};
use crate::menus::presets::{Edits, rows_with};
use crate::menus::window_size::SIZES;
use crate::preset::store::Entry;
use crate::regions::Regions;
use crate::theme;

/// The default window.
const BIG: Size = Size::new(1312.0, 668.0);
/// The smallest window.
const SMALL: Size = Size::new(920.0, 384.0);
/// A 31-character name: wider than `--sz-ask-name-w` in the bar's type.
const LONG: &str = "Lead vocal air and breath bus 2";

/// The block drawn through the headless renderer, and its pixels read back.
#[cfg(feature = "render")]
mod drawn {
    use iced::widget::canvas::{self, Canvas, Frame, Geometry};
    use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, mouse};

    use crate::bar::confirm::{Button, Parts, draw, parts};
    use crate::scenes::render::{Backend, Rendered, render_element};
    use crate::theme::{self, Palette};

    /// A canvas drawing one block at `rect` for `name` with `lit` pointed at.
    struct Probe {
        rect: Rectangle,
        name: &'static str,
        lit: Option<Button>,
    }

    impl canvas::Program<()> for Probe {
        type State = ();

        fn draw(
            &self,
            _: &(),
            renderer: &Renderer,
            _: &Theme,
            bounds: Rectangle,
            _: mouse::Cursor,
        ) -> Vec<Geometry> {
            let mut frame = Frame::new(renderer, bounds.size());
            draw(&mut frame, self.rect, self.name, self.lit);
            vec![frame.into_geometry()]
        }
    }

    /// The block for `name` drawn at (20, 10) in a 460 × 50 window (dark), and its parts.
    pub fn painted(name: &'static str, lit: Option<Button>) -> (Rendered, Parts) {
        let parts = parts(Point::new(20.0, 10.0), name);
        let probe = Probe {
            rect: parts.block,
            name,
            lit,
        };
        let root: Element<'_, ()> = Canvas::new(probe)
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
        let img =
            render_element(root, Size::new(460.0, 50.0), 1.0, Backend::TinySkia).expect("render");
        (img, parts)
    }

    pub fn dark() -> &'static Palette {
        theme::in_mode(theme::Mode::Dark, theme::palette)
    }

    pub fn rgb(c: Color) -> [i32; 3] {
        [c.r, c.g, c.b].map(|v| (v * 255.0).round() as i32)
    }

    /// The pixel whose top-left is (`x`, `y`).
    pub fn px(img: &Rendered, x: f32, y: f32) -> [i32; 3] {
        let i = ((y as u32 * img.width + x as u32) * 4) as usize;
        [0, 1, 2].map(|k| i32::from(img.rgba[i + k]))
    }

    pub fn off(a: [i32; 3], b: [i32; 3]) -> i32 {
        (0..3).map(|k| (a[k] - b[k]).abs()).max().unwrap_or(0)
    }

    /// The nearest any pixel of `r` comes to `c`, per channel.
    pub fn nearest(img: &Rendered, r: Rectangle, c: Color) -> i32 {
        let want = rgb(c);
        let (x0, y0) = (r.x as u32, r.y as u32);
        let (x1, y1) = ((r.x + r.width) as u32, (r.y + r.height) as u32);
        (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| (x, y)))
            .map(|(x, y)| off(px(img, x as f32, y as f32), want))
            .min()
            .unwrap_or(i32::MAX)
    }

    /// A pixel inside button `b` clear of its corners and its label: 3 px in, on its middle row.
    pub fn inside(b: Rectangle) -> (f32, f32) {
        (b.x + 3.0, b.y + 9.0)
    }
}

/// E-6: for `Drum bus` the block is 25 high and 10 + q + 10 + b₁ + 4 + b₂ + 3 wide (the build's
/// q 173, b₁ 54, b₂ 53: 307), the question at (10, 5) on its 15 px line, `Cancel` at
/// (10 + q + 10, 3, b₁, 19), `Delete` 4 px right of it, 3 px from the right edge, each button its
/// label + 2 × 8; a 31-character name is cut to ≤ 150 px ending in `…`; the widest block ≤ 407.
/// The fills, the edge and the pointed-at look: [`ds_v03_e6_confirm_block_drawn`].
#[test]
fn ds_v03_e6_confirm_block() {
    theme::load_fonts();
    // The words' widths (the board's 39 each, within 2) and the buttons, label + 2 × 8.
    assert_eq!(text_width(CANCEL), 38.0);
    assert_eq!(text_width(DELETE), 37.0);
    assert_eq!((button_width(CANCEL), button_width(DELETE)), (54.0, 53.0));

    // `Drum bus` (board `e3-confirm`: q 175, block 312), block coordinates.
    let drum = parts(Point::ORIGIN, "Drum bus");
    assert_eq!(text_width(&question("Drum bus")), 173.0);
    assert_eq!(
        drum.block,
        Rectangle::new(Point::ORIGIN, Size::new(307.0, 25.0))
    );
    assert_eq!(
        drum.question,
        Rectangle::new(Point::new(10.0, 5.0), Size::new(173.0, 15.0))
    );
    assert_eq!(
        drum.cancel,
        Rectangle::new(Point::new(193.0, 3.0), Size::new(54.0, 19.0))
    );
    assert_eq!(
        drum.delete,
        Rectangle::new(Point::new(251.0, 3.0), Size::new(53.0, 19.0))
    );
    assert_eq!(drum.block.width - (drum.delete.x + drum.delete.width), 3.0);
    assert_eq!(size_of("Drum bus"), Size::new(307.0, 25.0));
    // The formula at other names: width = drawn question + 10 + 10 + 54 + 4 + 53 + 3 (the
    // slice's + 137 with its 55-px buttons), height 25, the parts in place.
    for name in [
        "Drum bus",
        "a",
        "Mix. Final",
        LONG,
        "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW",
    ] {
        let q = text_width(&question(name));
        let p = parts(Point::new(7.0, 11.0), name);
        assert_eq!(p.block.size(), Size::new(q + 134.0, 25.0), "{name}");
        assert_eq!((p.question.x, p.question.width), (17.0, q), "{name}");
        assert_eq!((p.question.y, p.question.height), (16.0, 15.0), "{name}");
        assert_eq!(p.cancel.x, 7.0 + 10.0 + q + 10.0, "{name}");
        assert_eq!((p.cancel.y, p.delete.y), (14.0, 14.0), "{name}");
        assert_eq!((p.cancel.height, p.delete.height), (19.0, 19.0), "{name}");
        assert_eq!(p.delete.x, p.cancel.x + 54.0 + 4.0, "{name}");
        assert_eq!(p.block.x + p.block.width, p.delete.x + 53.0 + 3.0, "{name}");
    }

    // The name's cut: whole when it fits, else ≤ 150 px ending in the ellipsis.
    assert_eq!(name_shown("Drum bus"), "Drum bus");
    assert_eq!(LONG.chars().count(), 31);
    let cut = name_shown(LONG);
    assert!(cut.ends_with('\u{2026}') && cut.len() < LONG.len(), "{cut}");
    assert!(advance(&cut, TEXT_FACE, TEXT_PX) <= 150.0, "{cut}");
    assert!(LONG.starts_with(cut.trim_end_matches('\u{2026}')), "{cut}");
    // The widest block (407 at most: lead 109 + name ≤ 150 + `”?` 11 + 137; the build's: 396
    // for `Lead vocal air and breat…`, the board's 403).
    assert_eq!(cut, "Lead vocal air and breat\u{2026}");
    assert_eq!(size_of(LONG), Size::new(396.0, 25.0));
    let widest = size_of("WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW");
    assert!(widest.width <= 407.0, "{widest:?}");
}

/// E-6 drawn (the render feature's headless renderer): at rest the `--mn-block` fill, the
/// `--mn-edge` edge, no badge, the question in `--c-ink`, `Cancel` filled `--c-chip-on` with its
/// label in `--c-chip-on-text`, `Delete` filled `--c-fail` with its label in `--c-fail-on`;
/// pointed at, each fills `--mn-hover` with its label in `--mn-hover-text`, the other as at rest.
#[cfg(feature = "render")]
#[test]
fn ds_v03_e6_confirm_block_drawn() {
    use drawn::*;
    theme::load_fonts();
    let p = dark();
    let (img, at) = painted("Drum bus", None);
    let b = at.block;
    assert!(
        off(px(&img, b.x + 5.0, b.y + 12.0), rgb(p.menu_bg)) <= 1,
        "the fill"
    );
    assert!(
        off(px(&img, b.x + 40.0, b.y), rgb(p.menu_border)) <= 2,
        "the edge"
    );
    assert!(
        off(px(&img, b.x + 40.0, b.y + 24.0), rgb(p.menu_border)) <= 2,
        "the edge"
    );
    let lead = Rectangle::new(b.position(), Size::new(theme::HINT_TEXT_IN, b.height));
    assert!(nearest(&img, lead, p.fail()) > 40, "no badge");
    assert!(
        nearest(&img, at.question, p.ink) <= 24,
        "the question in ink"
    );
    let (cx, cy) = inside(at.cancel);
    assert!(
        off(px(&img, cx, cy), rgb(p.bar_chip_on)) <= 1,
        "Cancel engaged"
    );
    assert!(
        nearest(&img, at.cancel, p.bar_chip_on_text) <= 24,
        "Cancel's label"
    );
    let (dx, dy) = inside(at.delete);
    assert!(
        off(px(&img, dx, dy), rgb(p.fail())) <= 1,
        "Delete in the red"
    );
    assert!(
        nearest(&img, at.delete, p.fail_on()) <= 24,
        "Delete's label"
    );

    // Pointed at or pressed: that button `--mn-hover`, its label `--mn-hover-text`; the other
    // as at rest.
    let (img, at) = painted("Drum bus", Some(Button::Cancel));
    assert!(
        off(px(&img, cx, cy), rgb(p.menu_highlight)) <= 1,
        "Cancel lit"
    );
    assert!(nearest(&img, at.cancel, p.menu_highlight_text) <= 24);
    assert!(
        off(px(&img, dx, dy), rgb(p.fail())) <= 1,
        "Delete as at rest"
    );
    let (img, at) = painted("Drum bus", Some(Button::Delete));
    assert!(
        off(px(&img, dx, dy), rgb(p.menu_highlight)) <= 1,
        "Delete lit"
    );
    assert!(nearest(&img, at.delete, p.menu_highlight_text) <= 24);
    assert!(
        off(px(&img, cx, cy), rgb(p.bar_chip_on)) <= 1,
        "Cancel as at rest"
    );
}

/// The `Delete` row's top in the preset list listing `saved` presets at `window`, the rows the
/// list carries with both edit rows (E-1).
fn delete_row_top(saved: usize, window: Size) -> f32 {
    let r = &Regions::PRODUCT;
    let entries: Vec<Entry> = (0..saved)
        .map(|i| Entry {
            name: format!("Preset {i:02}"),
            unreadable: None,
        })
        .collect();
    let rows = rows_with(&entries, "Preset 00", false, Edits::BOTH);
    let laid = Laid::presets(&rows, r, window, None);
    let open = Open {
        target: Target::Presets,
        at: Point::ORIGIN,
        serial: 0,
    };
    let place = context::place_of(open, &laid, None, (r, window), None);
    let row = place
        .row_rect(&laid, rows.len() - 1)
        .expect("the Delete row");
    row.y
}

/// E-7: (488, 26) at 1312 × 668 and (222, 26) at 920 × 384; the widest block with the analyzer
/// drawer shown at 920 ends at 441 (x 34 for 407, the build's shaping); at every size of the size
/// list and the smallest, with and without each drawer, inside the window, its top > 22, not
/// meeting a shown drawer; the buttons' bottom edge ≥ 94 px above the `Delete` row's top (48 vs
/// 142 with none saved) for s = 0 … 23 at 1312 × 668 and s = 0 … 9 at 920 × 384.
#[test]
fn ds_v03_e7_confirm_place() {
    theme::load_fonts();
    let r = &Regions::PRODUCT;
    let at = |window, name, drawers: &[Rectangle]| place(r, window, name, drawers).expect("name");
    assert_eq!(
        at(BIG, "Drum bus", &[]).block.position(),
        Point::new(488.0, 26.0)
    );
    assert_eq!(
        at(SMALL, "Drum bus", &[]).block.position(),
        Point::new(222.0, 26.0)
    );
    // The buttons at 1312 × 668 (the board's, its shaping: `Cancel` 683 … 738 × 29 … 48,
    // `Delete` 742 … 797, the block to 800): the build's `Cancel` 681 … 735, `Delete` 739 … 792.
    let big = at(BIG, "Drum bus", &[]);
    assert_eq!(
        big.cancel,
        Rectangle::new(Point::new(681.0, 29.0), Size::new(54.0, 19.0))
    );
    assert_eq!((big.delete.x, big.delete.y), (739.0, 29.0));
    assert_eq!(big.block.x + big.block.width, 795.0);

    // The widest block beside the analyzer drawer at 920: right edge 441, x = W − 479 − w (34 for
    // the slice's 407; 45 for the build's 396).
    let drawer = panel_rect(Which::Analyzer, r, SMALL);
    let widest = at(SMALL, LONG, &[drawer]).block;
    assert_eq!(widest.width, 396.0);
    assert_eq!(widest.x + widest.width, 441.0);
    assert_eq!(widest.x, 920.0 - 479.0 - widest.width);
    assert_eq!(widest.position(), Point::new(45.0, 26.0));
    assert!(widest.x >= 34.0, "the clamp at 4 never acts");
    // Without a drawer it ends by g + 22 + its width.
    assert_eq!(at(SMALL, LONG, &[]).block.x, 222.0);

    let mut windows: Vec<Size> = SIZES
        .iter()
        .map(|s| Size::new(s.width as f32, s.height as f32))
        .collect();
    windows.push(SMALL);
    for window in windows {
        let both = [Which::Analyzer, Which::Output].map(|w| panel_rect(w, r, window));
        for drawers in [&[][..], &both[..1], &both[1..], &both[..]] {
            for name in ["Drum bus", "a", LONG, "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW"] {
                let b = at(window, name, drawers).block;
                let what = format!("{name} at {window:?}, {} drawers", drawers.len());
                assert!(
                    b.x >= 4.0 && b.x + b.width <= window.width - 4.0,
                    "{what}: {b:?}"
                );
                assert!(
                    b.y > 22.0 && b.y + b.height <= window.height - 4.0,
                    "{what}"
                );
                for d in drawers {
                    assert!(b.intersection(d).is_none(), "{what}: meets {d:?}");
                    assert!(b.x + b.width <= d.x - 4.0 || b.x >= d.x + d.width, "{what}");
                }
            }
        }
    }

    // The quantity (gate row 12): a press where the `Delete` row was can never confirm.
    assert_eq!(delete_row_top(0, BIG), 142.0, "none saved");
    assert_eq!(delete_row_top(0, SMALL), 142.0, "none saved");
    assert_eq!(delete_row_top(1, BIG), 171.0, "150 + 21");
    let bottom = big.cancel.y + big.cancel.height;
    assert_eq!(bottom, 48.0);
    for (window, most) in [(BIG, 23), (SMALL, 9)] {
        let p = at(window, "Drum bus", &[]);
        let bottom = (p.cancel.y + p.cancel.height).max(p.delete.y + p.delete.height);
        for s in 0..=most {
            let top = delete_row_top(s, window);
            assert!(
                top - bottom >= 94.0,
                "{s} saved at {window:?}: {bottom} vs {top}"
            );
        }
    }
}

/// What each input does while the block is open (E-8, E-9; the approach's §2.5 "Pure core", rule
/// for rule; review N6, N8): one table per group of rules, every step of each row checked.
mod input {
    use iced::keyboard::{self, Key, Location, Modifiers, key};
    use iced::{Event, Point, mouse, window};

    use crate::bar::confirm::{Button, Capture, Core, Spot, parts};

    use Capture::{Passed, Taken};
    use Spot::{Cancel, Delete, Ground, Outside};

    const L: mouse::Button = mouse::Button::Left;
    const R: mouse::Button = mouse::Button::Right;
    const M: mouse::Button = mouse::Button::Middle;
    const NONE: Option<Button> = None;
    const CANCEL: Option<Button> = Some(Button::Cancel);
    const DELETE: Option<Button> = Some(Button::Delete);

    /// One step of a row: an event at a spot and what it must give, or the app's own act.
    enum Step {
        /// The event at the spot → this choice, this capture.
        On(Event, Spot, Option<Button>, Capture),
        /// The app closes the block itself (it already handled the choice; the lists close).
        Close,
        /// The app opens the block with the pointer at the spot.
        Open(Spot),
    }
    use Step::{Close, On, Open};

    /// A table row: what it is, its steps, whether the block is open at its end.
    type Row = (&'static str, Vec<Step>, bool);

    /// A pointer row: what it is, and each event at its spot with the button lit after it.
    type LitRow = (&'static str, Vec<(Event, Spot, Option<Button>)>);

    fn press(b: mouse::Button) -> Event {
        Event::Mouse(mouse::Event::ButtonPressed(b))
    }
    fn release(b: mouse::Button) -> Event {
        Event::Mouse(mouse::Event::ButtonReleased(b))
    }
    fn moved() -> Event {
        Event::Mouse(mouse::Event::CursorMoved {
            position: Point::ORIGIN,
        })
    }
    fn wheel() -> Event {
        Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
        })
    }
    fn unfocused() -> Event {
        Event::Window(window::Event::Unfocused)
    }
    fn key_with(k: Key, modifiers: Modifiers, location: Location, repeat: bool) -> Event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: k.clone(),
            modified_key: k,
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location,
            modifiers,
            text: None,
            repeat,
        })
    }
    fn named(n: key::Named) -> Event {
        key_with(Key::Named(n), Modifiers::empty(), Location::Standard, false)
    }
    fn letter(c: &str, modifiers: Modifiers) -> Event {
        key_with(
            Key::Character(c.into()),
            modifiers,
            Location::Standard,
            false,
        )
    }
    fn key_released(n: key::Named) -> Event {
        let k = Key::Named(n);
        Event::Keyboard(keyboard::Event::KeyReleased {
            key: k.clone(),
            modified_key: k,
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: Location::Standard,
            modifiers: Modifiers::empty(),
        })
    }

    /// Runs each row from a block just opened with the pointer outside it, checking every step,
    /// and whether the block is open at the row's end.
    fn table(rows: Vec<Row>) {
        for (what, steps, open_after) in rows {
            let mut core = Core::default();
            core.open(Outside);
            for (i, step) in steps.into_iter().enumerate() {
                match step {
                    On(event, spot, choice, capture) => {
                        let (got, cap) = core.on(&event, spot);
                        assert_eq!(
                            (got.choice, cap),
                            (choice, capture),
                            "{what}: step {i}, {event:?} at {spot:?}"
                        );
                    }
                    Close => core.close(),
                    Open(spot) => core.open(spot),
                }
            }
            assert_eq!(core.is_open(), open_after, "{what}: open at the end");
        }
    }

    #[test]
    fn spot_reads_the_parts() {
        let p = parts(Point::new(488.0, 26.0), "Drum bus");
        let mid = |r: iced::Rectangle| r.center();
        assert_eq!(Spot::at(&p, mid(p.cancel)), Cancel);
        assert_eq!(Spot::at(&p, mid(p.delete)), Delete);
        assert_eq!(Spot::at(&p, mid(p.question)), Ground);
        let gap = Point::new(p.cancel.x + p.cancel.width + 2.0, mid(p.cancel).y);
        assert_eq!(Spot::at(&p, gap), Ground, "between the buttons");
        let below = Point::new(mid(p.cancel).x, p.block.y + p.block.height - 1.0);
        assert_eq!(Spot::at(&p, below), Ground, "under Cancel, on the block");
        assert_eq!(
            Spot::at(&p, Point::new(487.0, 30.0)),
            Outside,
            "left of the block"
        );
        assert_eq!(
            Spot::at(&p, Point::new(600.0, 142.0)),
            Outside,
            "the Delete row"
        );
    }

    #[test]
    fn buttons_a_left_press_arms_its_release_on_the_same_button_chooses() {
        table(vec![
            (
                "press and release on Cancel",
                vec![
                    On(press(L), Cancel, NONE, Taken),
                    On(release(L), Cancel, CANCEL, Taken),
                ],
                false,
            ),
            (
                "press and release on Delete",
                vec![
                    On(press(L), Delete, NONE, Taken),
                    On(release(L), Delete, DELETE, Taken),
                ],
                false,
            ),
            (
                "press on Delete, release on Cancel",
                vec![
                    On(press(L), Delete, NONE, Taken),
                    On(release(L), Cancel, NONE, Taken),
                ],
                true,
            ),
            (
                "press on Cancel, release on Delete",
                vec![
                    On(press(L), Cancel, NONE, Taken),
                    On(release(L), Delete, NONE, Taken),
                ],
                true,
            ),
            (
                "press on Delete, release on the ground",
                vec![
                    On(press(L), Delete, NONE, Taken),
                    On(release(L), Ground, NONE, Taken),
                ],
                true,
            ),
            (
                "press on Delete, release outside",
                vec![
                    On(press(L), Delete, NONE, Taken),
                    On(release(L), Outside, NONE, Taken),
                ],
                true,
            ),
            (
                "press on Delete, off and back, release on Delete",
                vec![
                    On(press(L), Delete, NONE, Taken),
                    On(moved(), Cancel, NONE, Taken),
                    On(moved(), Delete, NONE, Taken),
                    On(release(L), Delete, DELETE, Taken),
                ],
                false,
            ),
            (
                "press on the ground, release on Delete",
                vec![
                    On(press(L), Ground, NONE, Taken),
                    On(release(L), Delete, NONE, Taken),
                ],
                true,
            ),
            (
                "right press and release on Delete",
                vec![
                    On(press(R), Delete, NONE, Taken),
                    On(release(R), Delete, NONE, Taken),
                ],
                true,
            ),
            (
                "right press and release on Cancel",
                vec![
                    On(press(R), Cancel, NONE, Taken),
                    On(release(R), Cancel, NONE, Taken),
                ],
                true,
            ),
            (
                "middle press and release on Delete",
                vec![
                    On(press(M), Delete, NONE, Taken),
                    On(release(M), Delete, NONE, Taken),
                ],
                true,
            ),
            (
                "a right press while Delete is armed: the left release still chooses",
                vec![
                    On(press(L), Delete, NONE, Taken),
                    On(press(R), Delete, NONE, Taken),
                    On(release(R), Delete, NONE, Taken),
                    On(release(L), Delete, DELETE, Taken),
                ],
                false,
            ),
        ]);
    }

    #[test]
    fn the_ground_takes_a_press_and_does_nothing() {
        let rows = [L, R, M]
            .into_iter()
            .map(|b| -> Row {
                (
                    "a press and release on the ground",
                    vec![
                        On(press(b), Ground, NONE, Taken),
                        On(release(b), Ground, NONE, Taken),
                    ],
                    true,
                )
            })
            .collect();
        table(rows);
    }

    #[test]
    fn outside_a_press_cancels_and_is_consumed_with_its_release() {
        let mut rows: Vec<Row> = [L, R, M]
            .into_iter()
            .map(|b| -> Row {
                (
                    "a press outside, its release, then the next press acts as usual",
                    vec![
                        On(press(b), Outside, CANCEL, Taken),
                        On(release(b), Outside, NONE, Taken),
                        On(press(b), Outside, NONE, Passed),
                        On(release(b), Outside, NONE, Passed),
                    ],
                    false,
                )
            })
            .collect();
        rows.push((
            "its release on where Delete was chooses nothing",
            vec![
                On(press(L), Outside, CANCEL, Taken),
                On(release(L), Delete, NONE, Taken),
            ],
            false,
        ));
        // answers 1: the list's `Delete` row double-clicked — its second press lands outside.
        rows.push((
            "a double-click's second press, on where the Delete row was",
            vec![
                On(press(L), Outside, CANCEL, Taken),
                On(release(L), Outside, NONE, Taken),
            ],
            false,
        ));
        rows.push((
            "a right press outside while Delete is armed: the left release chooses nothing",
            vec![
                On(press(L), Delete, NONE, Taken),
                On(press(R), Outside, CANCEL, Taken),
                On(release(L), Delete, NONE, Taken),
                On(release(R), Delete, NONE, Taken),
            ],
            false,
        ));
        table(rows);
    }

    #[test]
    fn keys_enter_and_escape_cancel_every_other_press_is_taken() {
        use key::Named::{
            ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Backspace, Enter, Escape, Space, Tab,
        };
        let ctrl = Modifiers::CTRL;
        let held_delete = key_with(
            Key::Named(key::Named::Delete),
            Modifiers::empty(),
            Location::Standard,
            true,
        );
        let keypad_enter = key_with(
            Key::Named(Enter),
            Modifiers::empty(),
            Location::Numpad,
            false,
        );
        let mut rows: Vec<Row> = vec![
            (
                "Enter",
                vec![On(named(Enter), Ground, CANCEL, Taken)],
                false,
            ),
            (
                "Escape",
                vec![On(named(Escape), Cancel, CANCEL, Taken)],
                false,
            ),
            (
                "the keypad's Enter",
                vec![On(keypad_enter, Outside, CANCEL, Taken)],
                false,
            ),
            (
                "Enter with the pointer on Delete",
                vec![On(named(Enter), Delete, CANCEL, Taken)],
                false,
            ),
            (
                "Tab, the four arrows, then Enter: still Cancel (F-3)",
                vec![
                    On(named(Tab), Outside, NONE, Taken),
                    On(named(ArrowUp), Outside, NONE, Taken),
                    On(named(ArrowDown), Outside, NONE, Taken),
                    On(named(ArrowLeft), Outside, NONE, Taken),
                    On(named(ArrowRight), Outside, NONE, Taken),
                    On(named(Enter), Outside, CANCEL, Taken),
                ],
                false,
            ),
            (
                "a key release and a modifier change go on",
                vec![
                    On(key_released(key::Named::Delete), Outside, NONE, Passed),
                    On(
                        Event::Keyboard(keyboard::Event::ModifiersChanged(ctrl)),
                        Outside,
                        NONE,
                        Passed,
                    ),
                ],
                true,
            ),
            (
                "N8: the Delete key held — press, a repeat, release, press",
                vec![
                    On(named(key::Named::Delete), Outside, NONE, Taken),
                    On(held_delete, Outside, NONE, Taken),
                    On(key_released(key::Named::Delete), Outside, NONE, Passed),
                    On(named(key::Named::Delete), Outside, NONE, Taken),
                ],
                true,
            ),
        ];
        let others = [
            ("Tab", named(Tab)),
            ("Up", named(ArrowUp)),
            ("Down", named(ArrowDown)),
            ("Left", named(ArrowLeft)),
            ("Right", named(ArrowRight)),
            ("Delete", named(key::Named::Delete)),
            ("Backspace", named(Backspace)),
            ("Space", named(Space)),
            ("a", letter("a", Modifiers::empty())),
            ("Ctrl+Z", letter("z", ctrl)),
            ("Ctrl+S", letter("s", ctrl)),
        ];
        for (what, event) in others {
            rows.push((what, vec![On(event, Cancel, NONE, Taken)], true));
        }
        table(rows);

        // Closed, every key goes on.
        let mut core = Core::default();
        for event in [named(Enter), named(key::Named::Delete), key_released(Enter)] {
            assert_eq!(core.on(&event, Outside).1, Passed, "closed: {event:?}");
        }
    }

    #[test]
    fn the_pointer_is_taken_and_lights_the_button_a_release_would_choose() {
        let left = Event::Mouse(mouse::Event::CursorLeft);
        let entered = Event::Mouse(mouse::Event::CursorEntered);
        // (events from a block opened with the pointer outside, the lit button after each)
        let rows: Vec<LitRow> = vec![
            (
                "moves over each part, then out of the window and back",
                vec![
                    (moved(), Cancel, CANCEL),
                    (moved(), Delete, DELETE),
                    (moved(), Ground, NONE),
                    (moved(), Outside, NONE),
                    (moved(), Cancel, CANCEL),
                    (left, Outside, NONE),
                    (entered, Delete, DELETE),
                ],
            ),
            (
                "Cancel pressed: lit while the pointer is on it",
                vec![
                    (press(L), Cancel, CANCEL),
                    (moved(), Delete, NONE),
                    (moved(), Ground, NONE),
                    (moved(), Cancel, CANCEL),
                    (release(L), Delete, DELETE),
                ],
            ),
            (
                "a left press held from the ground lights nothing",
                vec![
                    (press(L), Ground, NONE),
                    (moved(), Cancel, NONE),
                    (release(L), Cancel, CANCEL),
                ],
            ),
            (
                "a right press held lights as the pointer",
                vec![(press(R), Delete, DELETE), (moved(), Cancel, CANCEL)],
            ),
            (
                "a key moves nothing",
                vec![
                    (moved(), Delete, DELETE),
                    (named(key::Named::Tab), Delete, DELETE),
                    (named(key::Named::ArrowLeft), Cancel, DELETE),
                ],
            ),
        ];
        for (what, steps) in rows {
            let mut core = Core::default();
            core.open(Outside);
            for (i, (event, spot, lit)) in steps.into_iter().enumerate() {
                let mouse = matches!(event, Event::Mouse(_));
                let (out, cap) = core.on(&event, spot);
                assert_eq!(out.lit, lit, "{what}: step {i}, {event:?} at {spot:?}");
                assert_eq!(out.lit, core.lit(), "{what}: step {i}");
                if mouse {
                    assert_eq!(cap, Taken, "{what}: step {i}");
                }
            }
        }

        // Opened under the pointer: lit at once. Closed: nothing lit, every move goes on.
        let mut core = Core::default();
        core.open(Cancel);
        assert_eq!(core.lit(), CANCEL);
        core.close();
        let (out, cap) = core.on(&moved(), Delete);
        assert_eq!((out.lit, cap), (NONE, Passed));
        // A left press held from before the opening lights nothing (its release chooses nothing).
        let mut core = Core::default();
        assert_eq!(core.on(&press(L), Outside).1, Passed);
        core.open(Outside);
        assert_eq!(core.on(&moved(), Cancel).0.lit, NONE);
        let (out, cap) = core.on(&release(L), Cancel);
        assert_eq!((out.choice, out.lit, cap), (NONE, CANCEL, Passed));
    }

    #[test]
    fn the_wheel_is_taken_anywhere() {
        let rows = [Cancel, Delete, Ground, Outside]
            .into_iter()
            .map(|spot| -> Row { ("the wheel", vec![On(wheel(), spot, NONE, Taken)], true) })
            .collect();
        table(rows);
        assert_eq!(Core::default().on(&wheel(), Outside).1, Passed, "closed");
    }

    #[test]
    fn unfocused_cancels_and_goes_on() {
        let frame = Event::Window(window::Event::RedrawRequested(std::time::Instant::now()));
        let resized = Event::Window(window::Event::Resized(iced::Size::new(920.0, 384.0)));
        table(vec![
            (
                "the window loses the focus",
                vec![On(unfocused(), Ground, CANCEL, Passed)],
                false,
            ),
            (
                "a frame and a resize are no input",
                vec![
                    On(frame, Cancel, NONE, Passed),
                    On(resized, Cancel, NONE, Passed),
                ],
                true,
            ),
        ]);
        let (out, cap) = Core::default().on(&unfocused(), Outside);
        assert_eq!((out.choice, cap), (NONE, Passed), "closed");
    }

    #[test]
    fn releases_of_buttons_held_from_before_the_opening_go_on() {
        for b in [L, R, M] {
            for spot in [Cancel, Delete, Ground, Outside] {
                let mut core = Core::default();
                assert_eq!(core.on(&press(b), Outside).1, Passed, "{b:?}: closed");
                core.open(Outside);
                let (out, cap) = core.on(&release(b), spot);
                assert_eq!((out.choice, cap), (NONE, Passed), "{b:?} at {spot:?}");
                assert!(core.is_open(), "{b:?} at {spot:?}");
            }
        }
    }

    #[test]
    fn n6_the_release_after_a_cancelling_press_is_taken_after_the_close() {
        let mut rows: Vec<Row> = [L, R, M]
            .into_iter()
            .map(|b| -> Row {
                (
                    "a press outside, the app closes, its release",
                    vec![
                        On(press(b), Outside, CANCEL, Taken),
                        Close,
                        On(moved(), Outside, NONE, Passed),
                        On(release(b), Ground, NONE, Taken),
                        On(press(b), Outside, NONE, Passed),
                    ],
                    false,
                )
            })
            .collect();
        // A release lost (outside the window): the next press of that button goes on, and so
        // does its release.
        rows.push((
            "the owed release lost",
            vec![
                On(press(L), Outside, CANCEL, Taken),
                Close,
                On(press(L), Outside, NONE, Passed),
                On(release(L), Outside, NONE, Passed),
            ],
            false,
        ));
        table(rows);
    }

    #[test]
    fn n6_an_unfocused_cancel_with_a_button_held_owes_its_release() {
        table(vec![
            (
                "Delete armed, the focus lost, the app closes, released on Delete",
                vec![
                    On(press(L), Delete, NONE, Taken),
                    On(unfocused(), Delete, CANCEL, Passed),
                    Close,
                    On(release(L), Delete, NONE, Taken),
                ],
                false,
            ),
            (
                "a right press on the ground, the focus lost, released outside",
                vec![
                    On(press(R), Ground, NONE, Taken),
                    On(unfocused(), Ground, CANCEL, Passed),
                    On(release(R), Outside, NONE, Taken),
                ],
                false,
            ),
        ]);
    }

    #[test]
    fn n6_the_choosing_release_is_taken_and_a_closed_block_chooses_nothing() {
        table(vec![
            (
                "the choosing release, then the app closes",
                vec![
                    On(press(L), Delete, NONE, Taken),
                    On(release(L), Delete, DELETE, Taken),
                    Close,
                    On(moved(), Delete, NONE, Passed),
                    On(press(L), Delete, NONE, Passed),
                    On(release(L), Delete, NONE, Passed),
                ],
                false,
            ),
            (
                "Delete armed, the app closes it (N7), released on Delete",
                vec![
                    On(press(L), Delete, NONE, Taken),
                    Close,
                    On(release(L), Delete, NONE, Taken),
                ],
                false,
            ),
            (
                "Delete armed, closed and opened again, released on Delete",
                vec![
                    On(press(L), Delete, NONE, Taken),
                    Close,
                    Open(Delete),
                    On(release(L), Delete, NONE, Taken),
                ],
                true,
            ),
        ]);
    }
}
