//! The about view's tests. The expected numbers are the view's design values, written here as
//! literals. The live tests drive
//! `SauceApp::view`'s widget tree as `iced_baseview`'s shell does (one pass per event, then a
//! redraw pass, every message to `SauceApp::update`), on a recording URL opener: no test opens a
//! browser.

use std::ops::Range;
use std::sync::{Arc, Mutex};

use iced::advanced::clipboard;
use iced::advanced::renderer::{Headless, Style};
use iced::theme::Base;
use iced::{Event as IcedEvent, Point, Rectangle, Size, Theme, keyboard, mouse, window};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;
use sauceeq_dsp::band::{BandId, BandParams};

use super::*;
use crate::app::SauceApp;
use crate::backend::EqSnapshot;
use crate::backend::MockBackend;
use crate::graph::draw::nodes;
use crate::graph::interaction::Target as HitTarget;
use crate::graph::layout::{FreqView, Layout as GraphLayout};
use crate::layout_product_tests::{bell, with_bands};
use crate::menus::context::{self, Laid as MenuLaid, Target, items, place_in_app};
use crate::menus::help;
use crate::param_display::input::Target as BoxTarget;
use crate::scenes::{HELP_IN_ITEM, in_item};
use crate::smoke_tests::headless;
use crate::theme::Mode;

/// The reference window, 1187 × 712.
const REF: Size = Size::new(1187.0, 712.0);
/// The smallest window, 920 × 384.
const SMALL: Size = Size::new(920.0, 384.0);

// ---- the clauses' numbers ------------------------------------------------------------------

/// What the view shows: the four rows' texts letter for letter, the
/// version the workspace's, top to bottom head · licence · link · fonts on one column.
#[test]
fn what_the_view_shows() {
    assert_eq!(
        VERSION,
        env!("CARGO_PKG_VERSION"),
        "the workspace version (call 4)"
    );
    assert_eq!(LICENCE, "MIT License");
    assert_eq!(LINK, "github.com/OpenSauce/SauceEQ");
    assert_eq!(FONTS, "Nunito and Fredoka: SIL Open Font License 1.1");
    assert_eq!(URL, "https://github.com/OpenSauce/SauceEQ");
    let l = laid(place(REF, 286.0), 190.0);
    let rows = [l.head, l.licence, l.link, l.fonts];
    for pair in rows.windows(2) {
        assert!(
            pair[0].y + pair[0].height <= pair[1].y,
            "{pair:?}: top to bottom"
        );
    }
    assert!(rows.iter().all(|r| r.x == 458.0), "one column from x + 8");
}

/// The menu's block — `--r-box` 12, the menus' edge 1.5 inside the outline in
/// `--mn-edge`, the block `--mn-block` (drawn: the edge's pixel column and the block's middle).
#[test]
fn the_block() {
    assert_eq!(crate::widgets::list::BLOCK_RADIUS, 12.0, "--r-box");
    assert_eq!(theme::MENU_EDGE_W, 1.5, "--sw-mn-edge");
    let mut shell = Shell::product(EqSnapshot::default(), REF);
    shell.open_about();
    let img = shell.frame();
    let p = theme::palette();
    // The view x 450 … 736, y 315 … 421: its left column x 450 is the edge's whole pixel (1.5
    // inside the outline: the column fully, the next half), mid-height clear of the corners; the
    // gap under the head row (y + 28 … + 35) is the block's own tone.
    assert_eq!(shell.rgb(&img, 450, 368), rgb_of(p.menu_border), "the edge");
    assert_eq!(shell.rgb(&img, 600, 346), rgb_of(p.menu_bg), "the block");
    assert_ne!(
        shell.rgb(&img, 449, 368),
        rgb_of(p.menu_border),
        "nothing outside"
    );
}

/// Its size: 286 × 106 at today's texts; the width rule's worked numbers (the fonts
/// line 263.63, `MIT License` 66.44 → 286; the longest licence 269.58 → column 276 →
/// 292; never wider than 292); the height never changes.
#[test]
fn its_size() {
    theme::load_fonts();
    let fonts = advance(FONTS, TEXT_FACE, TEXT_PX);
    let licence = advance(LICENCE, TEXT_FACE, TEXT_PX);
    println!("fonts line {fonts:.3}, licence line {licence:.3}");
    let shown = Shown::measure();
    assert_eq!(shown.width, 286.0);
    assert_eq!(theme::ABOUT_H, 106.0);
    assert_eq!(width_for(263.63, 66.44), 286.0);
    assert_eq!(width_for(263.63, 269.58), 292.0);
    assert_eq!(width_for(263.63, 400.0), 292.0, "the bound");
    assert_eq!(width_for(10.0, 10.0), 286.0, "never under 270");
    assert_eq!(place(REF, 286.0).size(), Size::new(286.0, 106.0));
    assert_eq!(place(SMALL, 292.0).height, 106.0);
}

/// The head row y + 8 … + 28; the wordmark is the bar's drawing (its letters by the
/// bar's own `wordmark`, `Sauce` from x + 8, `EQ` inset 5 in its block at x + 54.88); the version
/// at x + 93.31 on the wordmark's baseline (drawn: its digits' ink ends on the row `Sauce`'s does).
#[test]
fn the_head_row() {
    let mut shell = Shell::product(EqSnapshot::default(), REF);
    shell.open_about();
    let view = place(REF, 286.0);
    let l = laid(view, 190.0);
    assert_eq!(
        (l.head.y - view.y, l.head.y + l.head.height - view.y),
        (8.0, 28.0)
    );
    let renderer = headless();
    let drawn = crate::bar::draw::drawn_texts::capture(|| {
        let mut frame = Frame::new(&renderer, REF);
        draw_view(&mut frame, &l, false, 1.0);
    });
    let letters: String = drawn.iter().map(|d| d.content.as_str()).collect();
    assert_eq!(letters, "SauceEQ", "the bar's wordmark, letter by letter");
    assert_eq!(
        drawn[0].at.x,
        view.x + 8.0,
        "`Sauce` from the column's left"
    );
    assert!(
        (drawn[5].at.x - (view.x + 54.88 + 5.0)).abs() < 0.01,
        "`EQ`"
    );
    let version = version_text(l.head);
    assert!((version.position.x - (view.x + 93.31)).abs() < 0.01);
    assert_eq!(version.content, env!("CARGO_PKG_VERSION"));
    // The ink's last row: `Sauce` in x + 8 … + 50, the version in x + 94 … + 125.
    let img = shell.frame();
    let ink_bottom = |shell: &Shell, x0: f32, x1: f32| {
        (view.y as u32 + 8..view.y as u32 + 28)
            .filter(|&y| (x0 as u32..x1 as u32).any(|x| shell.lum(&img, x, y) > 128))
            .max()
    };
    let sauce = ink_bottom(&shell, view.x + 8.0, view.x + 50.0);
    let digits = ink_bottom(&shell, view.x + 94.0, view.x + 125.0);
    assert!(sauce.is_some(), "Sauce drawn");
    assert_eq!(digits, sauce, "one baseline");
}

/// The licence row y + 35 … + 56, `--c-ink`, its cap centred on y + 45.5 (drawn: the
/// caps' ink rows centred within half a pixel), from x + 8.
#[test]
fn the_licence_row() {
    let view = place(REF, 286.0);
    let l = laid(view, 190.0);
    assert_eq!((l.licence.y - view.y, l.licence.height), (35.0, 21.0));
    let mut shell = Shell::product(EqSnapshot::default(), REF);
    shell.open_about();
    let img = shell.frame();
    // `MIT` in x + 8 … + 30: capitals only, no descender.
    let rows: Vec<u32> = (view.y as u32 + 35..view.y as u32 + 56)
        .filter(|&y| (458..480).any(|x| shell.lum(&img, x, y) > 128))
        .collect();
    let (top, bottom) = (rows[0] as f32, *rows.last().expect("ink") as f32 + 1.0);
    let middle = (top + bottom) / 2.0;
    assert!(
        (middle - (view.y + 45.5)).abs() <= 0.5,
        "cap middle {middle}"
    );
    let (text, _) = row_text(LICENCE, l.licence.x, l.licence, theme::palette().ink);
    assert_eq!(text.position.x, view.x + 8.0);
}

/// The fonts row y + 77 … + 98 in `--c-ink-2`; the link row y + 56 …
/// + 77 between the licence and the fonts.
#[test]
fn the_fonts_row() {
    let view = place(REF, 286.0);
    let l = laid(view, 190.0);
    assert_eq!((l.link.y - view.y, l.link.height), (56.0, 21.0));
    assert_eq!((l.fonts.y - view.y, l.fonts.height), (77.0, 21.0));
    assert_eq!(
        l.fonts.y + l.fonts.height + 8.0,
        view.y + view.height,
        "the bottom inset"
    );
    let ink_2 = theme::palette().ink_2;
    let (text, _) = row_text(FONTS, l.fonts.x, l.fonts, ink_2);
    assert_eq!(text.color, ink_2);
    // Drawn, both modes: the row's ink at full coverage is `--c-ink-2`; `N`'s stem (x + 9) has
    // its cap on rows + 84 … + 91, centred on + 87.5 within half a pixel.
    let (vx, vy) = (view.x as u32, view.y as u32);
    for (mode, p) in MODES {
        let mut shell = Shell::product_in(EqSnapshot::default(), REF, mode);
        shell.open_about();
        let img = shell.frame();
        let ground = rgb_of(p.menu_bg);
        let row = || vy + 77..vy + 98;
        let ink = shell.farthest(&img, (row(), vx + 8..vx + 278), ground);
        assert_eq!(ink, rgb_of(p.ink_2), "{mode:?}: the fonts row's ink");
        let stem = shell.inked_rows(&img, (row(), vx + 9..vx + 10), ground, ink);
        let want: Vec<u32> = (vy + 84..=vy + 91).collect();
        assert_eq!(stem, want, "{mode:?}: `N`'s stem");
        let middle = (stem[0] + want[want.len() - 1] + 1) as f32 / 2.0;
        assert!(
            (middle - (view.y + 87.5)).abs() <= 0.5,
            "{mode:?}: cap middle {middle}"
        );
    }
}

/// Both modes and their palettes.
const MODES: [(Mode, &theme::Palette); 2] =
    [(Mode::Dark, &theme::DARK), (Mode::Light, &theme::LIGHT)];

/// Where it is: x 450 … 736, y 315 … 421 at 1187 × 712; x 317 … 603, y 151 … 257 at
/// 920 × 384; at the bound 292 x 447 … 739 and 314 … 606; placed again for a new size.
#[test]
fn where_it_is() {
    let edges = |r: Rectangle| (r.x, r.x + r.width, r.y, r.y + r.height);
    assert_eq!(edges(place(REF, 286.0)), (450.0, 736.0, 315.0, 421.0));
    assert_eq!(edges(place(SMALL, 286.0)), (317.0, 603.0, 151.0, 257.0));
    assert_eq!(edges(place(REF, 292.0)), (447.0, 739.0, 315.0, 421.0));
    assert_eq!(edges(place(SMALL, 292.0)), (314.0, 606.0, 151.0, 257.0));
    // Resized while it shows: the layer places it by its bounds each time.
    let mut shell = Shell::product(EqSnapshot::default(), REF);
    shell.open_about();
    shell.resize(SMALL);
    let img = shell.frame();
    let p = theme::palette();
    assert_eq!(
        shell.rgb(&img, 317, 200),
        rgb_of(p.menu_border),
        "left edge at 317"
    );
    assert_eq!(shell.app.about().map(|s| s.width), Some(286.0));
}

/// Its layer: drawn above everything; outside its rectangle the window is drawn as without it;
/// the link drawn pointed at (`--c-ink`) while the pointer is on its text, `--c-ink-2` at rest,
/// its underline in the text's ink at baseline + 2 under its advance.
#[test]
fn its_layer_and_the_links_look() {
    let snapshot = with_bands(&[bell(0.0)]);
    let mut without = Shell::product(snapshot.clone(), REF);
    let plain = without.frame();
    let mut shell = Shell::product(snapshot, REF);
    shell.open_about();
    let view = place(REF, 286.0);
    let shown = shell.frame();
    let mut differs = 0;
    for y in 0..REF.height as u32 {
        for x in 0..REF.width as u32 {
            let inside = holds(view, Point::new(x as f32 + 0.5, y as f32 + 0.5));
            if !inside && shell.rgb(&shown, x, y) != shell.rgb(&plain, x, y) {
                differs += 1;
            }
        }
    }
    assert_eq!(differs, 0, "outside the view as without it");
    // The link's underline row: baseline + 2, from x + 8 under the advance.
    let l = laid(view, Shown::measure().link_advance);
    let (_, baseline) = row_text(LINK, l.link.x, l.link, theme::palette().ink_2);
    let underline = (baseline + 2.0) as u32;
    let p = theme::palette();
    assert_eq!(
        shell.rgb(&shown, 470, underline),
        rgb_of(p.ink_2),
        "at rest"
    );
    shell.move_to(Point::new(l.link_text.center_x(), l.link_text.center_y()));
    let pointed = shell.frame();
    assert_eq!(
        shell.rgb(&pointed, 470, underline),
        rgb_of(p.ink),
        "pointed at"
    );
    assert!(shell.app.about().is_some(), "a move closes nothing");
    // Drawn, both modes, at rest and pointed at: the link's glyphs (rows + 56 … + 72, above the
    // underline) at full coverage in the state's ink, 170 such pixels either way; `E`'s stem
    // (x + 178) with its cap on + 63 … + 70; the underline the whole row + 73 = baseline + 2,
    // exactly x + 8 … + 192 (185 px, the advance) in the same ink; nothing under it.
    let (vx, vy) = (view.x as u32, view.y as u32);
    assert_eq!(underline, vy + 73, "baseline + 2");
    let link = Point::new(l.link_text.center_x(), l.link_text.center_y());
    let column = || vx + 8..vx + 278;
    for (mode, p) in MODES {
        let mut shell = Shell::product_in(EqSnapshot::default(), REF, mode);
        shell.open_about();
        let ground = rgb_of(p.menu_bg);
        for (state, ink) in [("at rest", p.ink_2), ("pointed at", p.ink)] {
            if ink == p.ink {
                shell.move_to(link);
            }
            let img = shell.frame();
            let ink = rgb_of(ink);
            let glyphs = || (vy + 56..vy + 73, column());
            let far = shell.farthest(&img, glyphs(), ground);
            assert_eq!(far, ink, "{mode:?} {state}: the glyphs' ink");
            let full = shell.exactly(&img, glyphs(), ink).len();
            assert_eq!(full, 170, "{mode:?} {state}: full-coverage glyph pixels");
            let stem = shell.inked_rows(&img, (vy + 56..vy + 73, vx + 178..vx + 179), ground, ink);
            let want: Vec<u32> = (vy + 63..=vy + 70).collect();
            assert_eq!(stem, want, "{mode:?} {state}: `E`'s stem");
            let line: Vec<u32> = shell
                .exactly(&img, (vy + 73..vy + 74, column()), ink)
                .iter()
                .map(|&(x, _)| x - vx)
                .collect();
            let want: Vec<u32> = (8..=192).collect();
            assert_eq!(line, want, "{mode:?} {state}: the underline");
            let under = shell.farthest(&img, (vy + 74..vy + 77, column()), ground);
            assert_eq!(under, ground, "{mode:?} {state}: nothing under it");
            assert!(shell.app.about().is_some(), "{mode:?}: still open");
        }
    }
}

/// It opens and closes at once — in the update that chooses the row, and in
/// the one Escape publishes.
#[test]
fn opens_and_closes_at_once() {
    let mut shell = Shell::product(EqSnapshot::default(), REF);
    assert!(
        shell.app.about().is_none(),
        "a new instance opens without it"
    );
    shell.app.update(Message::OpenHelp);
    let open = shell.app.context_menu().current().expect("the Help menu");
    let choose = context::Event::Choose(open.serial, context::Command::About);
    shell.app.update(Message::ContextMenu(choose));
    assert!(shell.app.about().is_some());
    assert!(!shell.app.context_menu().is_open(), "the menu closed");
    shell.key_escape();
    assert!(shell.app.about().is_none());
}

// ---- call 1: how it closes ------------------------------------------------------------------

/// What a press sequence did: the selection, the used bands, the open right-click layer menu's
/// target, the about view.
#[derive(Debug, PartialEq)]
struct Outcome {
    selected: Vec<BandId>,
    used: Vec<BandId>,
    menu: Option<Target>,
    about: bool,
    /// The used bands' parameters, in band order.
    params: Vec<BandParams>,
    /// Whether a parameter box shows.
    shows_box: bool,
}

impl Shell {
    fn outcome(&self) -> Outcome {
        let state = self.app.state();
        Outcome {
            selected: state.selection.bands().to_vec(),
            used: state.used_bands(),
            menu: self.app.context_menu().current().map(|o| o.target),
            about: self.app.about().is_some(),
            params: state
                .used_bands()
                .iter()
                .map(|&b| state.snapshot.bands[b.index()].params)
                .collect(),
            shows_box: self.app.param_display().is_some(),
        }
    }
}

/// `act` with the about view open and, as the control, with the Help menu open (a light menu of
/// the right-click layer), on `snapshot` with B1 selected: both outcomes, which call 1 makes the
/// same, the view closed in the first.
fn against_help(snapshot: &EqSnapshot, act: impl Fn(&mut Shell)) -> (Outcome, Outcome) {
    against_help_after(snapshot, |_| {}, act)
}

/// [`against_help`] with `before` run ahead of opening the view or the Help menu (B1 selected).
fn against_help_after(
    snapshot: &EqSnapshot,
    before: impl Fn(&mut Shell),
    act: impl Fn(&mut Shell),
) -> (Outcome, Outcome) {
    let b1 = BandId::new(0).expect("B1");
    let run = |about: bool| {
        let mut shell = Shell::product(snapshot.clone(), REF);
        shell.app.state_mut().select_only(b1);
        before(&mut shell);
        if about {
            shell.open_about();
        } else {
            shell.app.update(Message::OpenHelp);
        }
        act(&mut shell);
        shell.outcome()
    };
    (run(true), run(false))
}

/// Two bells, B1 1 kHz +6 dB (selected) and B2 100 Hz −6 dB, both off the view.
fn two_bells() -> EqSnapshot {
    let b2 = BandParams {
        freq_hz: 100.0,
        gain_db: -6.0,
        ..bell(0.0)
    };
    with_bands(&[bell(6.0), b2])
}

/// The display's layout at `window` for `snapshot`.
fn layout_of(snapshot: &EqSnapshot, window: Size) -> GraphLayout {
    GraphLayout::new(
        window,
        &Regions::PRODUCT,
        snapshot.display_range,
        FreqView::full(),
    )
}

/// The window point of `band`'s dot.
fn dot_of(band: &BandParams, layout: &GraphLayout) -> Point {
    let c = nodes::centre(band, layout);
    Point::new(c.x.round(), c.y.round())
}

/// Call 1: a left click outside on the empty display closes the view and goes on to the display
/// exactly as with the Help menu open (a held click there deselects).
#[test]
fn call_1_press_outside_on_the_empty_display_goes_on_as_with_a_menu() {
    let snapshot = two_bells();
    let layout = layout_of(&snapshot, REF);
    // 5 kHz, 12 dB under the curve's 0: empty display, off the view.
    let at = Point::new(
        layout.pointer_x_of_freq(5000.0).round() as f32,
        layout.y_of_db(-10.0).round() as f32,
    );
    assert!(!holds(place(REF, 286.0), at), "off the view: {at:?}");
    let (about, control) = against_help(&snapshot, |s| s.click(at));
    assert!(!about.about, "closed");
    assert_eq!(about, control);
    assert!(
        control.selected.is_empty(),
        "the control deselects: {control:?}"
    );
}

/// Call 1: a press outside on a dot selects that band, as with a menu open.
#[test]
fn call_1_press_outside_on_a_dot_selects_it() {
    let snapshot = two_bells();
    let layout = layout_of(&snapshot, REF);
    let b2 = dot_of(&snapshot.bands[1].params, &layout);
    assert!(!holds(place(REF, 286.0), b2), "B2 off the view: {b2:?}");
    let (about, control) = against_help(&snapshot, |s| s.click(b2));
    assert_eq!(about, control);
    assert_eq!(about.selected, vec![BandId::new(1).expect("B2")]);
    assert!(!about.about);
}

/// Call 1, review condition C1: a left click outside on a band's coloured area (B2's, 100 Hz
/// −3 dB) — a target the light menus' shield takes — closes the view and ends exactly as with the
/// Help menu open: B1 stays selected. (Without the about shield's arming, B2 is selected.)
#[test]
fn call_1_press_outside_on_a_bands_area_goes_on_as_with_a_menu() {
    let snapshot = two_bells();
    let layout = layout_of(&snapshot, REF);
    let at = Point::new(
        layout.pointer_x_of_freq(100.0).round() as f32,
        layout.y_of_db(-3.0).round() as f32,
    );
    assert!(!holds(place(REF, 286.0), at), "off the view: {at:?}");
    let shell = Shell::product(snapshot.clone(), REF);
    let b2 = BandId::new(1).expect("B2");
    let hit = crate::menus::range::hit(shell.app.state(), REF, &Regions::PRODUCT, at);
    assert_eq!(hit, HitTarget::Area(b2), "B2's area");
    let (about, control) = against_help(&snapshot, |s| s.click(at));
    assert!(!about.about, "closed");
    assert_eq!(about, control);
    assert_eq!(control.selected, vec![BandId::new(0).expect("B1")]);
}

/// Call 1, review condition C2: with B1's box shown (hovered on its dot before the view opens)
/// a click on the box's ✕ while the view shows ends exactly as with the Help menu open: no band
/// deleted, no value changed, the view closed.
#[test]
fn call_1_press_outside_on_the_box_only_closes() {
    let snapshot = two_bells();
    let layout = layout_of(&snapshot, REF);
    let b1 = dot_of(&snapshot.bands[0].params, &layout);
    let hover = |s: &mut Shell| {
        s.move_to(b1);
        assert!(s.app.param_display().is_some(), "B1's box shows");
    };
    let delete = |s: &mut Shell| {
        let model = s.app.param_display().expect("the box still shows");
        let placed = crate::param_display::geometry(&model, REF);
        let at = crate::box_product_tests::area(&placed, BoxTarget::Delete)
            .rect()
            .center();
        assert!(!holds(place(REF, 286.0), at), "the ✕ off the view: {at:?}");
        s.click(at);
    };
    let (about, control) = against_help_after(&snapshot, hover, delete);
    assert!(!about.about, "closed");
    assert_eq!(about, control);
    assert_eq!(about.used.len(), 2, "no band deleted: {about:?}");
    let want: Vec<BandParams> = snapshot.bands[..2].iter().map(|b| b.params).collect();
    assert_eq!(about.params, want, "no value changed");
}

/// Call 1: a right press outside on the display closes the view and goes on unshielded, as past
/// the right-click layer's open Help menu: the background menu opens there.
#[test]
fn call_1_right_press_outside_goes_on() {
    let snapshot = two_bells();
    let layout = layout_of(&snapshot, REF);
    let at = Point::new(
        layout.pointer_x_of_freq(5000.0).round() as f32,
        layout.y_of_db(-10.0).round() as f32,
    );
    let (about, control) = against_help(&snapshot, |s| {
        s.move_to(at);
        s.press(mouse::Button::Right);
        s.release(mouse::Button::Right);
    });
    assert_eq!(about, control);
    assert!(!about.about);
}

/// Call 1: a press on the bar's Help item closes the view and opens the Help menu.
#[test]
fn call_1_press_on_help_closes_and_opens_help() {
    let mut shell = Shell::product(EqSnapshot::default(), REF);
    shell.open_about();
    let regions = &Regions::PRODUCT;
    let help = in_item(regions, crate::bar::layout::HELP, HELP_IN_ITEM, REF);
    shell.click(help);
    assert!(shell.app.about().is_none(), "closed");
    let target = shell.app.context_menu().current().map(|o| o.target);
    assert!(matches!(target, Some(Target::Help(_))), "{target:?}");
}

/// Call 1: a press inside only closes the view and is used up with its release — a click on a
/// dot under the view, which selects that band with no view (the control), selects nothing.
#[test]
fn call_1_press_inside_only_closes() {
    let b1 = BandParams {
        gain_db: -3.0,
        ..bell(0.0)
    };
    let snapshot = with_bands(&[b1]);
    let view = place(REF, 286.0);
    let at = dot_of(&b1, &layout_of(&snapshot, REF));
    assert!(holds(view, at), "the dot under the view: {at:?}");
    assert!(!holds(laid(view, 190.0).link_text, at), "off the link");
    let mut control = Shell::product(snapshot.clone(), REF);
    control.click(at);
    assert_eq!(
        control.app.state().selection.len(),
        1,
        "the control selects"
    );
    let mut shell = Shell::product(snapshot, REF);
    shell.open_about();
    shell.click(at);
    assert!(shell.app.about().is_none(), "closed");
    assert!(shell.app.state().selection.is_empty(), "used up");
    assert_eq!(shell.app.state().used_bands().len(), 1, "nothing created");
    assert!(shell.opened().is_empty());
}

/// Call 1 (right press): inside it only closes too.
#[test]
fn call_1_right_press_inside_only_closes() {
    let mut shell = Shell::product(EqSnapshot::default(), REF);
    shell.open_about();
    shell.move_to(Point::new(600.0, 330.0));
    shell.press(mouse::Button::Right);
    shell.release(mouse::Button::Right);
    assert_eq!(
        shell.outcome(),
        Outcome {
            selected: vec![],
            used: vec![],
            menu: None,
            about: false,
            params: vec![],
            shows_box: false,
        }
    );
}

/// A left press and release on the link's text opens the URL once and closes.
#[test]
fn call_1_click_on_the_link_opens_it_once_and_closes() {
    let mut shell = Shell::product(EqSnapshot::default(), REF);
    shell.open_about();
    let l = laid(place(REF, 286.0), Shown::measure().link_advance);
    let on = Point::new(l.link_text.x + 5.0, l.link_text.center_y());
    shell.move_to(on);
    shell.press(mouse::Button::Left);
    assert!(shell.app.about().is_some(), "open while the press is held");
    assert!(shell.opened().is_empty());
    shell.release(mouse::Button::Left);
    assert_eq!(shell.opened(), vec![URL.to_owned()]);
    assert!(shell.app.about().is_none(), "closed");
    // Beside the text on its row is not the link.
    let mut shell = Shell::product(EqSnapshot::default(), REF);
    shell.open_about();
    shell.click(Point::new(l.link_text.x + l.link_text.width + 4.0, on.y));
    assert!(shell.opened().is_empty() && shell.app.about().is_none());
}

/// A press on the link released off it opens nothing and closes.
#[test]
fn call_1_link_press_released_off_only_closes() {
    let mut shell = Shell::product(EqSnapshot::default(), REF);
    shell.open_about();
    let l = laid(place(REF, 286.0), Shown::measure().link_advance);
    shell.move_to(Point::new(l.link_text.x + 5.0, l.link_text.center_y()));
    shell.press(mouse::Button::Left);
    shell.move_to(Point::new(l.link_text.x + 5.0, l.fonts.center_y()));
    shell.release(mouse::Button::Left);
    assert!(shell.opened().is_empty());
    assert!(shell.app.about().is_none());
}

/// Call 1: Escape closes it.
#[test]
fn call_1_escape_closes() {
    let mut shell = Shell::product(EqSnapshot::default(), REF);
    shell.open_about();
    shell.key_escape();
    assert!(shell.app.about().is_none());
}

/// Call 1: the window losing focus closes it.
#[test]
fn call_1_focus_loss_closes() {
    let mut shell = Shell::product(EqSnapshot::default(), REF);
    shell.open_about();
    shell.send(IcedEvent::Window(window::Event::Unfocused));
    assert!(shell.app.about().is_none());
}

/// A press inside closes the view and its release is lost (Alt+Tab, a host dialog): the next
/// press, a drag of a band's dot, ends on its own release — the dot stays where the release left
/// it (the hidden layer takes only the release of a press it took, as the light menus' shield).
/// PR #11 review, should-fix.
#[test]
fn a_lost_release_of_a_closing_press_does_not_hold_the_next_drag() {
    let b1 = BandParams {
        gain_db: -3.0,
        ..bell(0.0)
    };
    let snapshot = with_bands(&[b1]);
    let at = dot_of(&b1, &layout_of(&snapshot, REF));
    assert!(
        holds(place(REF, 286.0), at),
        "the dot under the view: {at:?}"
    );
    let gain = |s: &Shell| s.app.state().snapshot.bands[0].params.gain_db;
    let mut shell = Shell::product(snapshot, REF);
    shell.open_about();
    shell.move_to(at);
    shell.press(mouse::Button::Left);
    assert!(shell.app.about().is_none(), "the press inside closes");
    // Its release never comes. The dot is dragged up 40 px and released. It passes the drag
    // threshold at 6 px first: a move that passes it later than the full-travel time after the
    // press loses the travel up to it (`drag::travel_from`), so a slow test thread costs at
    // most those 6 px, never the whole 40.
    shell.press(mouse::Button::Left);
    shell.move_to(Point::new(at.x, at.y - 6.0));
    shell.move_to(Point::new(at.x, at.y - 40.0));
    let dragged = gain(&shell);
    assert!(dragged > -3.0 + 1.0, "the drag moves the dot: {dragged}");
    shell.release(mouse::Button::Left);
    shell.move_to(Point::new(at.x, at.y - 80.0));
    assert_eq!(gain(&shell), dragged, "the drag ended on its release");
}

/// One pass of `events` through the about layer alone (`shown`; hidden: `None`) over `eq` in a
/// [`REF`] window with the pointer at `cursor`: each event's status.
fn layer_pass(
    eq: &EqState,
    shown: Option<Shown>,
    (cursor, events): (Point, &[IcedEvent]),
    cache: &mut Cache,
    renderer: &mut Renderer,
) -> Vec<iced::event::Status> {
    let (layer, _) = view(shown, eq, &Regions::PRODUCT, None, 1.0);
    let mut ui = UserInterface::build(layer, REF, std::mem::take(cache), renderer);
    let mut messages = Vec::new();
    let cursor = mouse::Cursor::Available(cursor);
    let (_, statuses) = ui.update(
        events,
        cursor,
        renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    *cache = ui.into_cache();
    statuses
}

/// The window losing focus ends the release a press inside still owes, also once the view has
/// closed on that press (the release may never come): a later release goes on to the layers
/// beneath. Without the focus loss the hidden layer takes it (the control).
#[test]
fn focus_loss_ends_an_owed_release_also_while_hidden() {
    use iced::event::Status;
    theme::load_fonts();
    let eq = EqState::new(EqSnapshot::default());
    let inside = Point::new(600.0, 330.0);
    assert!(holds(place(REF, 286.0), inside));
    let press = [IcedEvent::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Left,
    ))];
    let release = [IcedEvent::Mouse(mouse::Event::ButtonReleased(
        mouse::Button::Left,
    ))];
    let unfocused = [IcedEvent::Window(window::Event::Unfocused)];
    let run = |lose_focus: bool| {
        let (mut r, mut cache) = (headless(), Cache::default());
        let shown = Some(Shown::measure());
        let pressed = layer_pass(&eq, shown, (inside, &press), &mut cache, &mut r);
        assert_eq!(pressed, [Status::Captured], "the press inside is taken");
        if lose_focus {
            layer_pass(&eq, None, (inside, &unfocused), &mut cache, &mut r);
        }
        layer_pass(&eq, None, (inside, &release), &mut cache, &mut r)
    };
    assert_eq!(run(false), [Status::Captured], "the control: still owed");
    assert_eq!(run(true), [Status::Ignored], "focus loss ended it");
}

// ---- calls 2 and 3 --------------------------------------------------------------------------

/// Call 2: choosing `About SauceEQ` closes the menu, not an open analyzer panel.
#[test]
fn call_2_about_closes_menus_not_panels() {
    use crate::hoverpanel::{Event as PanelEvent, Which};
    let mut shell = Shell::product(EqSnapshot::default(), REF);
    let at = crate::bar::highlight::fixed_instant();
    let click = PanelEvent::Click {
        which: Which::Analyzer,
        at,
    };
    shell.app.update(Message::HoverPanel(click));
    let later = at + std::time::Duration::from_secs(1);
    shell
        .app
        .update(Message::HoverPanel(PanelEvent::Tick { at: later }));
    assert!(shell.app.hover.panels().shown(Which::Analyzer).is_some());
    shell.open_about();
    assert!(shell.app.about().is_some());
    assert!(!shell.app.context_menu().is_open() && !shell.app.range_menu().is_open());
    assert!(
        shell.app.hover.panels().shown(Which::Analyzer).is_some(),
        "stays"
    );
}

/// The product's Help menu ends with a separator and
/// `About SauceEQ`; a left press and release on that row opens the view and closes the menu.
#[test]
fn call_3_the_help_rows_click_opens_the_view() {
    let mut shell = Shell::product(EqSnapshot::default(), REF);
    let regions = &Regions::PRODUCT;
    shell.click(in_item(
        regions,
        crate::bar::layout::HELP,
        HELP_IN_ITEM,
        REF,
    ));
    let open = shell.app.context_menu().current().expect("the Help menu");
    let rows = items::rows(shell.app.state(), open.target);
    let n = rows.len();
    assert_eq!(rows[n - 2], context::Row::Separator);
    assert_eq!(rows[n - 1].label(), Some("About SauceEQ"));
    assert_eq!(rows[n - 1].command(), Some(context::Command::About));
    let laid = MenuLaid::on(&rows, regions);
    let place = place_in_app(&shell.app, &laid, None, REF);
    let row = place.rows(&laid)[n - 1];
    shell.click(Point::new(row.center_x().round(), row.center_y().round()));
    assert!(shell.app.about().is_some(), "opened");
    assert!(!shell.app.context_menu().is_open(), "the menu closed");
    assert_eq!(help::ABOUT, "About SauceEQ");
}

/// While it shows the keyboard's shortcuts are taken, as under a light menu (`keyboard_taken`,
/// the one gate the display's shortcuts pass).
#[test]
fn shortcuts_are_taken_while_it_shows() {
    let mut shell = Shell::product(with_bands(&[bell(0.0)]), REF);
    shell.open_about();
    assert!(shell.app.keyboard_taken());
}

// ---- the shell ------------------------------------------------------------------------------

/// What the recording opener was asked to open.
#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<String>>>);

impl UrlOpener for Recorder {
    fn open(&self, url: &str) {
        self.0.lock().expect("lock").push(url.to_owned());
    }
}

/// The product app on a recording backend and opener in a `window` window, driven as the shell
/// drives it.
struct Shell {
    app: SauceApp,
    renderer: Renderer,
    cache: Cache,
    cursor: mouse::Cursor,
    window: Size,
    opened: Recorder,
}

impl Shell {
    fn product(snapshot: EqSnapshot, window: Size) -> Self {
        theme::load_fonts();
        let opened = Recorder::default();
        let mock = MockBackend::new(snapshot);
        let mut app = SauceApp::new(Arc::new(mock)).with_opener(Arc::new(opened.clone()));
        app.update(Message::Resized(window));
        Shell {
            app,
            renderer: headless(),
            cache: Cache::default(),
            cursor: mouse::Cursor::Unavailable,
            window,
            opened,
        }
    }

    /// [`Shell::product`] in `mode`.
    fn product_in(snapshot: EqSnapshot, window: Size, mode: Mode) -> Self {
        let mut shell = Shell::product(snapshot, window);
        shell.app = std::mem::replace(
            &mut shell.app,
            SauceApp::new(Arc::new(MockBackend::new(EqSnapshot::default()))),
        )
        .with_mode(mode);
        shell
    }

    fn opened(&self) -> Vec<String> {
        self.opened.0.lock().expect("lock").clone()
    }

    /// The Help menu opened and its `About SauceEQ` chosen, as the layer publishes the choice.
    fn open_about(&mut self) {
        self.app.update(Message::OpenHelp);
        let open = self.app.context_menu().current().expect("the Help menu");
        let choose = context::Event::Choose(open.serial, context::Command::About);
        self.app.update(Message::ContextMenu(choose));
        assert!(self.app.about().is_some(), "the view shows");
    }

    fn resize(&mut self, window: Size) {
        self.window = window;
        self.app.update(Message::Resized(window));
    }

    /// One pass for `events`, every message to the app.
    fn pass(&mut self, events: &[IcedEvent]) {
        let cache = std::mem::take(&mut self.cache);
        let mut ui = UserInterface::build(self.app.view(), self.window, cache, &mut self.renderer);
        let mut messages = Vec::new();
        let r = &mut self.renderer;
        let _ = ui.update(events, self.cursor, r, &mut clipboard::Null, &mut messages);
        self.cache = ui.into_cache();
        for message in messages {
            self.app.update(message);
        }
    }

    /// `event`, then a redraw pass, as the shell runs them.
    fn send(&mut self, event: IcedEvent) {
        if let IcedEvent::Mouse(mouse::Event::CursorMoved { position }) = event {
            self.cursor = mouse::Cursor::Available(position);
        }
        self.pass(&[event]);
        let redraw = window::Event::RedrawRequested(crate::bar::highlight::fixed_instant());
        self.pass(&[IcedEvent::Window(redraw)]);
    }

    fn move_to(&mut self, position: Point) {
        self.send(IcedEvent::Mouse(mouse::Event::CursorMoved { position }));
    }

    fn press(&mut self, b: mouse::Button) {
        self.send(IcedEvent::Mouse(mouse::Event::ButtonPressed(b)));
    }

    fn release(&mut self, b: mouse::Button) {
        self.send(IcedEvent::Mouse(mouse::Event::ButtonReleased(b)));
    }

    fn click(&mut self, at: Point) {
        self.move_to(at);
        self.press(mouse::Button::Left);
        self.release(mouse::Button::Left);
    }

    fn key_escape(&mut self) {
        let key = keyboard::Key::Named(keyboard::key::Named::Escape);
        self.send(IcedEvent::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key.clone(),
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        }));
    }

    /// The window drawn as the shell draws it, RGBA.
    fn frame(&mut self) -> Vec<u8> {
        let cache = std::mem::take(&mut self.cache);
        let mut ui = UserInterface::build(self.app.view(), self.window, cache, &mut self.renderer);
        let redraw = window::Event::RedrawRequested(crate::bar::highlight::fixed_instant());
        let mut messages = Vec::new();
        let r = &mut self.renderer;
        let events = [IcedEvent::Window(redraw)];
        let _ = ui.update(&events, self.cursor, r, &mut clipboard::Null, &mut messages);
        let theme = Theme::Dark;
        let base = theme.base();
        let style = Style {
            text_color: base.text_color,
        };
        ui.draw(&mut self.renderer, &theme, &style, self.cursor);
        let rgba = self
            .renderer
            .screenshot(self.pixels(), 1.0, base.background_color);
        self.cache = ui.into_cache();
        rgba
    }

    /// The window's size in whole pixels.
    fn pixels(&self) -> Size<u32> {
        Size::new(self.window.width as u32, self.window.height as u32)
    }

    fn rgb(&self, img: &[u8], x: u32, y: u32) -> [u8; 3] {
        let i = ((y * self.window.width as u32 + x) * 4) as usize;
        [img[i], img[i + 1], img[i + 2]]
    }

    fn lum(&self, img: &[u8], x: u32, y: u32) -> u32 {
        let [r, g, b] = self.rgb(img, x, y);
        (u32::from(r) + u32::from(g) + u32::from(b)) / 3
    }
}

/// How far apart two colours are: the channels' differences summed.
fn apart(a: [u8; 3], b: [u8; 3]) -> u32 {
    (0..3).map(|i| u32::from(a[i].abs_diff(b[i]))).sum()
}

impl Shell {
    /// The pixel of `img` in `rows` × `cols` farthest from `ground`: the ink at full coverage.
    fn farthest(
        &self,
        img: &[u8],
        (rows, cols): (Range<u32>, Range<u32>),
        ground: [u8; 3],
    ) -> [u8; 3] {
        let all = rows.flat_map(|y| cols.clone().map(move |x| (x, y)));
        let px = all.map(|(x, y)| self.rgb(img, x, y));
        px.max_by_key(|&c| apart(c, ground)).expect("a pixel")
    }

    /// The pixels of `img` in `rows` × `cols` exactly `colour`, as (x, y).
    fn exactly(
        &self,
        img: &[u8],
        (rows, cols): (Range<u32>, Range<u32>),
        colour: [u8; 3],
    ) -> Vec<(u32, u32)> {
        let all = rows.flat_map(|y| cols.clone().map(move |x| (x, y)));
        all.filter(|&(x, y)| self.rgb(img, x, y) == colour)
            .collect()
    }

    /// The rows of `img` in `rows` where a pixel of `cols` is more than half way from `ground`
    /// to `ink`.
    fn inked_rows(
        &self,
        img: &[u8],
        (rows, cols): (Range<u32>, Range<u32>),
        ground: [u8; 3],
        ink: [u8; 3],
    ) -> Vec<u32> {
        let half = apart(ink, ground) / 2;
        rows.filter(|&y| {
            cols.clone()
                .any(|x| apart(self.rgb(img, x, y), ground) > half)
        })
        .collect()
    }
}

/// A palette colour's channels.
fn rgb_of(c: Color) -> [u8; 3] {
    let [r, g, b, _] = c.into_rgba8();
    [r, g, b]
}
