//! Bar tests. Expected boxes are the measured ink boxes
//! (1187 × 712 @ 100 %), literals here,
//! never read back from [`ITEMS`].

use std::sync::Arc;
use std::time::Instant;

use iced::advanced::clipboard;
use iced::advanced::renderer::{Headless, Style};
use iced::theme::Base;
use iced::{Pixels, Renderer, Size, Theme, mouse, window};
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface::Cache;

use super::layout::Tone;
use super::{BAR_TEXT, BAR_TEXT_MODIFIED};
use crate::app::SauceApp;
use crate::backend::MockBackend;
use crate::theme::ds2_tests::contrast;
use crate::theme::{self, Mode};
/// The app's first frame at `size` (whole logical px), RGBA.
fn render_at(size: Size) -> Vec<u8> {
    let mut app = SauceApp::new(Arc::new(MockBackend::default()));
    app.update(crate::app::Message::Resized(size));
    render_app(&app, size)
}

/// The headless tiny-skia renderer.
pub(crate) fn headless() -> Renderer {
    iced::futures::executor::block_on(<Renderer as Headless>::new(
        theme::FONT,
        Pixels(16.0),
        Some("tiny-skia"),
    ))
    .expect("headless tiny-skia renderer")
}

/// `app`'s frame at `size`, RGBA.
pub(crate) fn render_app(app: &SauceApp, size: Size) -> Vec<u8> {
    let mut renderer = headless();
    let mut ui = UserInterface::build(app.view(), size, Cache::default(), &mut renderer);
    let cursor = mouse::Cursor::Unavailable;
    let redraw = [iced::Event::Window(window::Event::RedrawRequested(
        Instant::now(),
    ))];
    let mut messages = Vec::new();
    let r = &mut renderer;
    let _ = ui.update(&redraw, cursor, r, &mut clipboard::Null, &mut messages);
    let theme = Theme::Dark;
    let text_color = theme.base().text_color;
    ui.draw(&mut renderer, &theme, &Style { text_color }, cursor);
    let px = Size::new(size.width as u32, size.height as u32);
    renderer.screenshot(px, 1.0, theme.base().background_color)
}

#[test]
fn a_window_below_the_bar_minimum_draws_without_panicking() {
    // A window below the 588 px minimum (MIN_WINDOW_WIDTH) still draws.
    assert_eq!(render_at(Size::new(300.0, 200.0)).len(), 300 * 200 * 4);
}

// Which item is lit when ([default-empty],
// [range-12db-empty], [create-click-25k] glyph peaks): undo 86 → 208 with something to undo, redo
// 86 → 208 with something to redo, "Copy" 84 → 200 once anything changed, the preset name
// 200 → 133 while the state is not the preset's; every other item keeps its fixed tone.
/// The look part of
/// [`tones_follow_the_flags`], word for word: the tones are today's
/// palette values and steps.
#[test]
fn the_tones_are_todays_palette_steps() {
    // The modified tone is `BAR_TEXT_MODIFIED`, between normal and disabled: against `BAR_BG`, in
    // both palettes, contrast(normal) > contrast(modified) > contrast(disabled), each step ≥ 1.2 ×
    // (dark 16.60 / 8.66 / 3.86, light 15.84 / 6.39 / 3.86).
    assert_eq!(super::draw::colour(Tone::Modified), BAR_TEXT_MODIFIED);
    for (mode, p) in [(Mode::Dark, &theme::DARK), (Mode::Light, &theme::LIGHT)] {
        let modified = theme::in_mode(mode, || super::draw::colour(Tone::Modified));
        assert_eq!(modified, p.bar_text_modified, "{mode:?}: the modified tone");
        let c = |tone| contrast(tone, p.bar_bg);
        let tones = [p.bar_text, p.bar_text_modified, p.bar_text_disabled].map(c);
        assert!(
            tones[0] >= 1.2 * tones[1] && tones[1] >= 1.2 * tones[2],
            "{mode:?}: {tones:?}"
        );
    }
}

// A left press and release on the same arrow clicks it (undo 483–494,
// redo 511–522, rows 15–21, hit boxes padded by 3 px); a release on the other arrow or off it,
// a press that began elsewhere, a right click, and a press before leaving the window click
// nothing. Every press on an arrow is still captured.
// INFERRED (on the press, as the range drop-down's button): a left
// press on "Help" (ink 961–980, rows 14–24, padded by 3 px) opens the Help menu; its release, a
// right press there and a left press beside its hit box do not. Every press on it is captured.
use super::output::{
    OUTPUT_DRAG_DB_PER_PX, OUTPUT_DRAG_FINE_RATIO, OUTPUT_DRAG_THRESHOLD_PX, OUTPUT_GAIN_FLOOR_DB,
    gain_scale_text, output_gain_text,
};

// The INFERRED rates, pinned: changing one is deliberate
// (the tests below use these literals); the floor is −100 dB.
const _: () = assert!(OUTPUT_DRAG_DB_PER_PX == 0.1);
const _: () = assert!(OUTPUT_DRAG_FINE_RATIO == 0.1);
const _: () = assert!(OUTPUT_DRAG_THRESHOLD_PX == 3.0);
const _: () = assert!(OUTPUT_GAIN_FLOOR_DB == -100.0);
// A left press and release on the Bypass icon clicks it, the
// Undo rule (press and release on the same item, hit box padded by 3 px); a release elsewhere,
// a press elsewhere and a right click click nothing, and every press on it is captured.
// Under the 3 px threshold a press does nothing (its moves are
// still captured); from 3 px of vertical travel the drag starts and the value follows the
// pointer by its whole displacement from the press point at 0.1 dB/px, up = louder.
// INFERRED: unmeasured — the threshold distance counts (as the dot drag:
// "5 px moves it by the full displacement from the press point"), so 10 px up is +1.0 dB, not
// the +0.7 dB of a drag measured from the threshold.
// With Shift: × the knob's fine ratio (0.1 × 0.1 = 0.01 dB/px). Held from the press the
// whole travel is fine; pressed mid-drag it re-bases at the previous row, so only the travel
// after it is fine, and released it re-bases again (as the dot drag).
// The value stops at +36 dB and is −∞ at or below −100 dB; a drag
// from −∞ starts at −100. INFERRED: a drag past an end comes back once the pointer
// does (the clamp is on what is sent, not on the travel).
// The drag goes on when the pointer leaves the bar and the window with the button held
// (the display's rule: the leave is not captured, the press stays held) and ends on its release
// outside, with or without a position. A new left press while it is held (its release lost)
// ends it first and reaches its own layer.
// Ctrl held while the pointer leaves the window and comes
// back is still held — the next press on the output-gain text is the reset, not a drag's start.
// User hands-on 2026-11-13 (output half: "Gain output also resets
// to 0"): a left press with Ctrl held on the output-gain text is the reset, on the press (INFERRED,
// as the panel knobs'), with Shift too (the knob's rule: Ctrl decides, `knob::interaction`). It
// starts no drag: its moves pass on and step nothing, its release is captured and ends nothing. A
// drag whose release was lost gives the reset, not its end (the app ends it first). Ctrl on
// Bypass or in the bar band: no reset. Ctrl on "100%" is Depth's reset (P4c, `depth_drag` below).
// The texts show the values: the gain with one decimal below 10 dB in magnitude, an integer
// from 10 dB.
#[test]
fn output_texts_show_the_values() {
    let gains = [
        (0.0, "0.0 dB"),
        (-3.0, "-3.0 dB"),
        (3.0, "+3.0 dB"),
        (-9.72, "-9.7 dB"),
        (9.96, "+10.0 dB"),
        (10.0, "+10 dB"),
        (-10.08, "-10 dB"),
        (-21.6, "-22 dB"),
        (36.0, "+36 dB"),
        (f64::NEG_INFINITY, "-INF dB"),
        (-100.0, "-INF dB"),
        (-0.04, "0.0 dB"),
        (2.96, "+3.0 dB"),
    ];
    for (db, text) in gains {
        assert_eq!(output_gain_text(db), text, "{db}");
    }
    for (scale, text) in [(1.0, "100%"), (0.5, "50%"), (2.0, "200%"), (0.004, "0%")] {
        assert_eq!(gain_scale_text(scale), text, "{scale}");
    }
}

// The Bypass icon is drawn in a second tone while global bypass is on (SauceEQ's own,
// `theme::BYPASS_ON`); no other item follows it, and the icon ignores the undo flags.
/// The look part of [`the_bypass_icon_shows_the_state`],
/// word for word: the active tone is today's `BYPASS_ON`.
#[test]
fn the_active_tone_is_bypass_on() {
    assert_eq!(super::draw::colour(Tone::Active), theme::BYPASS_ON);
    assert_ne!(theme::BYPASS_ON, BAR_TEXT);
}

use super::layout::{ELLIPSIS, fit_name};
// A left press and release on "‹" or "›" clicks it (the Undo rule,
// hit boxes padded by 3 px), each always enabled and publishing its message; a press on the name
// is captured and clicks nothing (its menu is part b); a release on the other arrow clicks
// nothing.
// item 6, the cut: a name that fits is kept whole; a longer one keeps its longest start that
// fits with "…" (trailing spaces dropped), "…" alone when nothing more fits. 10 px per character.
#[test]
fn fit_name_keeps_what_fits_and_cuts_the_rest_with_an_ellipsis() {
    let per_char = |s: &str| 10.0 * s.chars().count() as f32;
    assert_eq!(ELLIPSIS, "\u{2026}");
    assert_eq!(fit_name("abcdef", 60.0, per_char), "abcdef");
    assert_eq!(fit_name("abcdefghij", 55.0, per_char), "abcd\u{2026}");
    assert_eq!(fit_name("ab  cdef", 45.0, per_char), "ab\u{2026}");
    assert_eq!(
        fit_name("éèêëēė", 40.0, per_char),
        "éèê\u{2026}",
        "characters, not bytes"
    );
    assert_eq!(fit_name("abcdef", 5.0, per_char), "\u{2026}");
    assert!(matches!(
        fit_name("abc", 30.0, per_char),
        std::borrow::Cow::Borrowed(_)
    ));
}

// item 6, the span: the name is centred on its item's centre (774.5) and may take the room
// between "‹" and "›" less 3 px from each one's ink, the same on both sides: columns 663–885 (‹'s
// ink ends at 659, ›'s starts at 898). A 77.2 px preset name (in Inter) is wider than
// the item's measured 71 px box, so the item's own box would cut it.
// item 6 end to end, through the widget tree with three presets: › loads the next entry and the
// bar draws its name, ‹ goes back and wraps to the last, each one undo state and one bracket; a
// click on the name changes nothing, creates no band and is never the display's.
// item 6: the name's press is taken wherever the drawn name is — its item's hit rectangle (736–812
// × 11–27), and a longer name's own columns on those rows (centred on 774.5, never past 663–885)
// — and clicks nothing; with no width only the item's rectangle; the arrows keep theirs.
// A left press and release on "A/B" (ink 559–574, rows 14–24,
// padded by 3 px) or "Copy" (587–610) clicks it, as the arrows do (a trace pressed them at
// (567, 19) and (598, 19)); A/B always acts, Copy only while lit — a click on a
// dim Copy does nothing (INFERRED, note §5, as every dim bar button). The live letter and Copy's
// lit state come from the `BarState`.
// The two hover panels' triggers.
// The triggers are the bar values' hit rects (behaviour, not look): "Pre+Post" padded by 3 px;
// the output value one rect from "100%"'s first hit column to the gain text's last, its gap
// included. Literals from `layout::ITEMS` and `HIT_PAD` 3.
// Item 3: the analyzer value is a BarButton clicking on the release, as Undo; its message is the
// analyzer panel's click.
// Item 3 / review condition 3: the output value's click comes only from an unstarted GainDrag
// released on the value (the gap and "100%" included): an unstarted `GainDrag` on either text;
// never from a started drag (DragEnd only), a Ctrl press (Reset only), a press whose
// release was lost, or a release outside the window or after the pointer left it.
// ---- Every product top-bar item takes presses on its whole block ----------------------------

pub(crate) mod fix_bar_press {
    use iced::mouse::Button::Left;
    use iced::mouse::Event::{ButtonPressed, ButtonReleased};
    use iced::{Point, Rectangle, Size};

    use super::super::layout::{
        BarButton, Content, HELP, Icon, Press, Readout, button_at, on_gain_scale, on_help,
        on_output_gain, on_output_text, on_preset_name, output_trigger,
    };
    use super::super::{Held, OUTPUT_BUTTON, Output, on_mouse, press_at};
    use crate::regions::Regions;

    const PRODUCT: &Regions = &Regions::PRODUCT;

    /// Every product item with a block and its block's inclusive columns at 1187 × 712 and at
    /// 920 × 384 (at 920 the preset group at g 200 with n 85, and the
    /// right group 267 px left), all on rows 3 … 21 — literals, never read back from `ITEMS`. The
    /// two readouts share the output block, each taking its part: 954 … 995 | 996 … 1099 at 1187.
    /// Inclusive first and last column.
    type Cols = (f32, f32);
    #[rustfmt::skip] // One row per item, like table B1; rustfmt would split each row.
    const BLOCKS: [(Content, Cols, Cols); 13] = [
        (Content::Icon(Icon::Undo), (128.0, 151.0), (128.0, 151.0)),
        (Content::Icon(Icon::Redo), (156.0, 179.0), (156.0, 179.0)),
        (Content::Icon(Icon::Previous), (372.0, 393.0), (200.0, 221.0)),
        (Content::PresetName, (394.0, 573.0), (222.0, 306.0)),
        (Content::Icon(Icon::Next), (574.0, 595.0), (307.0, 328.0)),
        (Content::Text("Save"), (602.0, 643.0), (335.0, 376.0)),
        (Content::AB, (658.0, 703.0), (391.0, 436.0)),
        (Content::Text("Copy"), (708.0, 749.0), (441.0, 482.0)),
        (Content::Text("Pre+Post"), (860.0, 947.0), (593.0, 680.0)),
        (Content::Readout(Readout::GainScale), (954.0, 995.0), (687.0, 728.0)),
        (Content::Readout(Readout::OutputGain), (996.0, 1099.0), (729.0, 832.0)),
        (Content::Icon(Icon::Bypass), (1106.0, 1149.0), (839.0, 882.0)),
        (HELP, (1157.0, 1182.0), (890.0, 915.0)),
    ];
    /// The rows every block lies on, inclusive (y 3, h 19).
    const ROWS: (f32, f32) = (3.0, 21.0);
    pub(crate) const WINDOWS: [Size; 2] = [Size::new(1187.0, 712.0), Size::new(920.0, 384.0)];

    /// An inclusive pixel box (first and last column, first and last row) as a rectangle.
    pub(crate) fn cols_rows((x0, x1): (f32, f32), (y0, y1): (f32, f32)) -> Rectangle {
        Rectangle::new(Point::new(x0, y0), Size::new(x1 - x0 + 1.0, y1 - y0 + 1.0))
    }

    /// The button a click (left press and release) at `p` completes through `on_mouse`.
    fn clicked(window: Size, p: Point) -> Option<BarButton> {
        let mut held = Held::default();
        let at = Some(p);
        let _ = on_mouse(
            &mut held,
            &ButtonPressed(Left),
            PRODUCT,
            window,
            at,
            Output::default(),
        );
        on_mouse(
            &mut held,
            &ButtonReleased(Left),
            PRODUCT,
            window,
            at,
            Output::default(),
        )
        .click
    }

    /// The button the item showing `content` is, if it is one.
    fn button(content: Content) -> Option<BarButton> {
        match content {
            Content::Icon(Icon::Undo) => Some(BarButton::Undo),
            Content::Icon(Icon::Redo) => Some(BarButton::Redo),
            Content::Icon(Icon::Previous) => Some(BarButton::Previous),
            Content::Icon(Icon::Next) => Some(BarButton::Next),
            Content::AB => Some(BarButton::Slot),
            Content::Text("Copy") => Some(BarButton::Copy),
            Content::Text("Pre+Post") => Some(BarButton::Analyzer),
            Content::Icon(Icon::Bypass) => Some(BarButton::Bypass),
            Content::Text("Save") => Some(BarButton::Save),
            _ => None,
        }
    }

    /// Whether a press at `p` lands on the item showing `content`, by every path the bars route a
    /// press through: `button_at` and the click for the buttons, `on_help`, `on_preset_name`,
    /// `on_output_text` / `on_output_gain` / `on_gain_scale` for the two readouts, and `press_at` (the pressed look)
    /// for all.
    fn lands_on(content: Content, window: Size, p: Point) -> bool {
        let routed = match content {
            Content::PresetName => on_preset_name(PRODUCT, window, p, 0.0),
            c if c == HELP => on_help(PRODUCT, window, p),
            Content::Readout(r) => {
                on_output_text(PRODUCT, window, p)
                    && on_output_gain(PRODUCT, window, p) == (r == Readout::OutputGain)
                    && on_gain_scale(PRODUCT, window, p) == (r == Readout::GainScale)
            }
            c => {
                let want = button(c);
                want.is_some()
                    && button_at(PRODUCT, window, p) == want
                    && clicked(window, p) == want
            }
        };
        let shown = press_at(PRODUCT, window, p, 0.0);
        let shown = match content {
            Content::Readout(_) => shown == Some(OUTPUT_BUTTON),
            c => shown == Some(c),
        };
        routed && shown
    }

    /// Whether a press at `p` lands on no bar item by any path.
    fn lands_on_none(window: Size, p: Point) -> bool {
        button_at(PRODUCT, window, p).is_none()
            && clicked(window, p).is_none()
            && !on_help(PRODUCT, window, p)
            && !on_preset_name(PRODUCT, window, p, 0.0)
            && !on_output_text(PRODUCT, window, p)
            && press_at(PRODUCT, window, p, 0.0).is_none()
    }

    /// A user report ("towards the bottom the click doesn't register"): at
    /// 1187 × 712 and 920 × 384 a press at each corner of every item's block (0.5 px in) and at
    /// its middle column on rows 3 and 21 lands on that item; one on row 2 or 22 above or below
    /// the block lands on none.
    #[test]
    fn every_product_item_takes_presses_on_its_whole_block() {
        for (i, window) in WINDOWS.into_iter().enumerate() {
            for (content, at_1187, at_920) in BLOCKS {
                let (x0, x1) = if i == 0 { at_1187 } else { at_920 };
                let (y0, y1) = ROWS;
                let mid = (x0 + x1 + 1.0) / 2.0;
                for (x, y) in [
                    (x0 + 0.5, y0 + 0.5),
                    (x1 + 0.5, y0 + 0.5),
                    (x0 + 0.5, y1 + 0.5),
                    (x1 + 0.5, y1 + 0.5),
                    (mid, y0 + 0.5),
                    (mid, y1 + 0.5),
                ] {
                    let p = Point::new(x, y);
                    let on = lands_on(content, window, p);
                    assert!(on, "{window:?} {content:?} at {p:?}");
                }
                for y in [y0 - 0.5, y1 + 1.5] {
                    let p = Point::new(mid, y);
                    let none = lands_on_none(window, p);
                    assert!(none, "{window:?} {content:?} off at {p:?}");
                }
            }
        }
    }

    /// The output block splits between its readouts at 995 | 996 (728 | 729 at
    /// 920): left of it a press is "100%"'s (the output click, no gain drag), right of it the
    /// output gain's (its drag); both are the output button, whose trigger is the whole block.
    #[test]
    fn the_output_block_splits_at_995_996() {
        for (window, last_scale, block) in [
            (WINDOWS[0], 995.0, (954.0, 1099.0)),
            (WINDOWS[1], 728.0, (687.0, 832.0)),
        ] {
            let y = 12.5;
            let scale = Point::new(last_scale + 0.5, y);
            let gain = Point::new(last_scale + 1.5, y);
            let on_text = |p| on_output_text(PRODUCT, window, p);
            let on_gain = |p| on_output_gain(PRODUCT, window, p);
            assert!(on_text(scale) && !on_gain(scale), "{window:?}: 100%");
            assert!(on_text(gain) && on_gain(gain), "{window:?}: the gain");
            let trigger = output_trigger(PRODUCT, window);
            assert_eq!(trigger, cols_rows(block, ROWS), "{window:?}");
        }
    }

    /// No two product press areas overlap (the preset arrows abut the name's
    /// block: 372 … 393 | 394 … 573 | 574 … 595 at 1187), the logo takes none of its own and the
    /// grip keeps its padded mark box (1167 … 1183 × 692 … 708 at 1187 × 712).
    #[test]
    fn product_press_areas_abut_and_never_overlap() {
        for window in WINDOWS {
            let areas: Vec<(Content, Rectangle)> = (PRODUCT.bar.items.iter())
                .filter(|i| i.press != Press::None)
                .map(|i| (i.content, i.hit_rect(window)))
                .collect();
            for (n, (a, ra)) in areas.iter().enumerate() {
                for (b, rb) in &areas[n + 1..] {
                    let overlap = ra
                        .intersection(rb)
                        .is_some_and(|r| r.width > 0.0 && r.height > 0.0);
                    assert!(!overlap, "{window:?}: {a:?} {ra:?} overlaps {b:?} {rb:?}");
                }
            }
        }
        let item = |c: Content| PRODUCT.bar.items.iter().find(|i| i.content == c);
        let logo = item(Content::Logo).expect("the mark");
        assert_eq!(logo.press, Press::None);
        assert!(!logo.hit(WINDOWS[0], Point::new(48.0, 12.5)));
        let grip = item(Content::Icon(Icon::Resize)).expect("the grip");
        assert_eq!(grip.press, Press::Box);
        assert_eq!(
            grip.hit_rect(WINDOWS[0]),
            cols_rows((1167.0, 1183.0), (692.0, 708.0))
        );
    }
}

use super::{BarLook, Sources};
use crate::backend::{AnalyzerParam, ParamId, ParamValue};

/// The analyzer value's text for each state of the two sources: the sources on joined by `+`,
/// "Off" with none; the bars start at Pre+Post (both on, the analyzer's default).
#[test]
fn the_analyzer_text_names_the_sources_on() {
    let cases = [
        (true, true, "Pre+Post"),
        (true, false, "Pre"),
        (false, true, "Post"),
        (false, false, "Off"),
    ];
    for (pre, post, want) in cases {
        assert_eq!(Sources { pre, post }.text(), want, "pre {pre} post {post}");
    }
    assert_eq!(BarLook::default().sources.text(), "Pre+Post");
}

/// The bar's analyzer text follows the pre / post switches the spectrum drawing reads, also when
/// the host changes them: the drawn bar shows that state's text and none of the other three.
#[test]
fn the_drawn_analyzer_text_follows_the_host_switches() {
    let size = Size::new(1187.0, 712.0);
    let mock = Arc::new(MockBackend::default());
    let mut app = SauceApp::new(mock.clone());
    app.update(crate::app::Message::Resized(size));
    let all = ["Pre+Post", "Pre", "Post", "Off"];
    let cases = [
        (false, true, "Post"),
        (false, false, "Off"),
        (true, false, "Pre"),
        (true, true, "Pre+Post"),
    ];
    for (pre, post, want) in cases {
        mock.host_set(ParamId::Analyzer(AnalyzerParam::Pre), ParamValue::Bool(pre));
        mock.host_set(
            ParamId::Analyzer(AnalyzerParam::Post),
            ParamValue::Bool(post),
        );
        app.update(crate::app::Message::HostChanged);
        let settings = &app.state().snapshot.analyzer;
        assert_eq!(
            (settings.pre, settings.post),
            (pre, post),
            "the spectrum's switches"
        );
        assert_eq!(app.bar_look().sources.text(), want);
        let drawn = super::draw::drawn_texts::capture(|| {
            let _ = render_app(&app, size);
        });
        let shown: Vec<&str> = (drawn.iter())
            .map(|d| d.content.as_str())
            .filter(|t| all.contains(t))
            .collect();
        assert_eq!(shown, [want], "pre {pre} post {post}");
    }
}

// ---- #13 P4c: the "100%" text drags Depth (our own rule) ---------------------------------------

/// The Depth drag's pure rule and its routing: one [`super::output::GainDrag`] on either text
/// (review C22), the parameter named in every message.
mod depth_drag {
    use iced::mouse::Button::Left;
    use iced::mouse::Event::{ButtonPressed, ButtonReleased, CursorMoved};
    use iced::{Point, Size, mouse};

    use super::super::layout::{Content, Readout};
    use super::super::output::{
        Dragged, GAIN_SCALE_RESET, GainDrag, OUTPUT_DRAG_SCALE_PER_PX, Step,
    };
    use super::super::{Held, Output, OutputEvent, Routed, on_mouse};
    use crate::regions::Regions;

    // Call 4's values, pinned: 1 % per px, the reset at 100 %.
    const _: () = assert!(OUTPUT_DRAG_SCALE_PER_PX == 0.01);
    const _: () = assert!(GAIN_SCALE_RESET == 1.0);

    const PRODUCT: &Regions = &Regions::PRODUCT;
    const WINDOW: Size = Size::new(1187.0, 712.0);

    /// The value of a Depth `Start` / `To`, `None` for anything else.
    fn depth(e: Option<OutputEvent>) -> Option<f64> {
        match e {
            Some(OutputEvent::Depth(Step::Start(v) | Step::To(v))) => Some(v),
            _ => None,
        }
    }

    #[track_caller]
    fn near(got: Option<f64>, want: f64) {
        let ok = got.is_some_and(|g| (g - want).abs() < 1e-9);
        assert!(ok, "got {got:?}, want {want}");
    }

    /// Under 3 px nothing; from 3 px the whole travel at 0.01 per px, up = more (1.03 at the
    /// threshold, 1.20 at 20 px); Shift re-bases at the previous row and applies 0.001 per px
    /// to the travel after it, released it re-bases again.
    #[test]
    fn depth_drag_follows_the_pointer_at_one_percent_per_px() {
        let mut drag = GainDrag::press(Dragged::Depth, 100.0, 1.0);
        assert_eq!(drag.moved(98.0, false), None, "2 px");
        assert_eq!(drag.moved(102.0, false), None, "2 px down");
        let start = drag.moved(97.0, false);
        let started = matches!(start, Some(OutputEvent::Depth(Step::Start(_))));
        assert!(started, "{start:?}");
        near(depth(start), 1.03);
        near(depth(drag.moved(80.0, false)), 1.20);
        near(depth(drag.moved(70.0, true)), 1.21);
        near(depth(drag.moved(60.0, false)), 1.31);
        near(depth(drag.moved(110.0, false)), 0.81);
    }

    /// Shift held from the press: the whole travel fine, 20 px → 1.02.
    #[test]
    fn depth_drag_with_shift_from_the_press_is_fine_throughout() {
        let mut drag = GainDrag::press(Dragged::Depth, 100.0, 1.0);
        near(depth(drag.moved(80.0, true)), 1.02);
    }

    /// Clamped to 0 … 2 only in what is sent: 250 px up is 2.0 (3.5 unclamped), 190 px up still
    /// 2.0, 90 px up 1.9; 200 px down 0.0, 150 px down 0.0, 50 px down 0.5.
    #[test]
    fn depth_drag_clamps_only_what_is_sent() {
        let mut drag = GainDrag::press(Dragged::Depth, 500.0, 1.0);
        let cases = [
            (250.0, 2.0),
            (310.0, 2.0),
            (410.0, 1.9),
            (700.0, 0.0),
            (650.0, 0.0),
            (550.0, 0.5),
        ];
        for (y, want) in cases {
            near(depth(drag.moved(y, false)), want);
        }
    }

    /// The centre of the hit rect of the product item showing `content`.
    fn centre(content: Content) -> Point {
        let item = PRODUCT.bar.items.iter().find(|i| i.content == content);
        item.expect("an item").hit_rect(WINDOW).center()
    }

    fn send(held: &mut Held, event: mouse::Event, at: Point, values: Output) -> Routed {
        on_mouse(held, &event, PRODUCT, WINDOW, Some(at), values)
    }

    /// A press on "100%" drags Depth from its value (never the gain); one on the output-gain text
    /// drags the gain (never Depth); each started drag's release is its own end.
    #[test]
    fn each_text_drags_its_own_parameter() {
        let values = Output {
            gain_db: 3.0,
            gain_scale: 0.5,
            ..Output::default()
        };
        let mut held = Held::default();
        let up = |p: Point, px: f32| Point::new(p.x, p.y - px);
        let moved = |p| CursorMoved { position: p };
        let scale = centre(Content::Readout(Readout::GainScale));
        let r = send(&mut held, ButtonPressed(Left), scale, values);
        assert_eq!(r.output, None, "the press steps nothing");
        let r = send(&mut held, moved(up(scale, 20.0)), up(scale, 20.0), values);
        assert!(r.capture, "its moves are captured");
        near(depth(r.output), 0.7);
        let r = send(&mut held, ButtonReleased(Left), up(scale, 20.0), values);
        assert_eq!(r.output, Some(OutputEvent::Depth(Step::End)));
        assert!(!r.output_click, "a started drag is no click");

        let gain = centre(Content::Readout(Readout::OutputGain));
        let r = send(&mut held, ButtonPressed(Left), gain, values);
        assert_eq!(r.output, None, "the press steps nothing");
        let r = send(&mut held, moved(up(gain, 20.0)), up(gain, 20.0), values);
        assert_eq!(
            r.output,
            Some(OutputEvent::DragStart(5.0)),
            "3 dB + 20 × 0.1"
        );
        let r = send(&mut held, ButtonReleased(Left), up(gain, 20.0), values);
        assert_eq!(r.output, Some(OutputEvent::DragEnd));
    }

    /// Ctrl+press on "100%" is Depth's reset and starts no drag (its moves step nothing); on the
    /// gain text the gain's. A plain click on "100%" (no drag started, also after 2 px) is the
    /// output value's click; a Ctrl click is not.
    #[test]
    fn ctrl_press_on_100_resets_depth_and_a_click_toggles() {
        let values = Output::default();
        let scale = centre(Content::Readout(Readout::GainScale));
        let mut held = Held {
            command: true,
            ..Held::default()
        };
        let r = send(&mut held, ButtonPressed(Left), scale, values);
        assert_eq!(r.output, Some(OutputEvent::Depth(Step::Reset)));
        let off = Point::new(scale.x, scale.y - 30.0);
        let r = send(&mut held, CursorMoved { position: off }, off, values);
        assert_eq!(r.output, None, "no drag after the reset");
        let r = send(&mut held, ButtonReleased(Left), scale, values);
        assert_eq!((r.output, r.output_click), (None, false));
        let gain = centre(Content::Readout(Readout::OutputGain));
        let r = send(&mut held, ButtonPressed(Left), gain, values);
        assert_eq!(r.output, Some(OutputEvent::Reset));
        let _ = send(&mut held, ButtonReleased(Left), gain, values);

        held.command = false;
        let _ = send(&mut held, ButtonPressed(Left), scale, values);
        let near_by = Point::new(scale.x, scale.y - 2.0);
        let r = send(
            &mut held,
            CursorMoved { position: near_by },
            near_by,
            values,
        );
        assert_eq!(r.output, None, "under the threshold");
        let r = send(&mut held, ButtonReleased(Left), near_by, values);
        assert_eq!((r.output, r.output_click), (None, true));
    }

    /// A Depth drag whose release was lost is ended by the next left press (its own end, before
    /// anything that press starts).
    #[test]
    fn a_lost_release_on_100_ends_on_the_next_press() {
        let values = Output::default();
        let scale = centre(Content::Readout(Readout::GainScale));
        let up = Point::new(scale.x, scale.y - 10.0);
        let mut held = Held::default();
        let _ = send(&mut held, ButtonPressed(Left), scale, values);
        let r = send(&mut held, CursorMoved { position: up }, up, values);
        near(depth(r.output), 1.1);
        let gain = centre(Content::Readout(Readout::OutputGain));
        let r = send(&mut held, ButtonPressed(Left), gain, values);
        assert_eq!(r.output, Some(OutputEvent::Depth(Step::End)));
        assert_eq!(held.drag.map(|d| d.dragged()), Some(Dragged::Gain));
    }
}
