//! The help hints through the app (issue #33): the words, the rest, the dimmed controls, the
//! places and the window.
//!
//! The texts and their line counts are the approved words' table, letter for letter; the line
//! counts at the 111 px column are the table's measured ones. The widths of the one-line hints
//! are the shipped type's (`bar::hint::measure`, in whole px, + 41), measured here.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::mouse;
use iced::{Event, Point, Rectangle, Size, window};
use sauceeq_dsp::band::{BandParams, Shape};

use super::hints::Target;
use super::{Message, SauceApp};
use crate::backend::{BandSlot, EqSnapshot, MockBackend};
use crate::bar::hint::words::{Form, Hint, TABLE, form, text};
use crate::bar::hint::{layout_hint, measure};
use crate::hoverpanel::{Event as Panel, Which};
use crate::regions::Regions;
use crate::smoke_tests::{Rig, rgb};
use crate::theme;

const BIG: Size = Size::new(1187.0, 712.0);
const SMALL: Size = Size::new(920.0, 384.0);

/// Every id's text and its line count at the 111 px column (1: a one-line hint).
#[rustfmt::skip]
const WORDS: [(Hint, &str, usize); 57] = [
    (Hint::W110, "Undoes the last change (Ctrl+Z).", 1),
    (Hint::W111, "Redoes the last undone change (Ctrl+Y or Ctrl+Shift+Z).", 4),
    (Hint::W112, "A/B. Two slots, each with its own settings; click to switch.", 4),
    (Hint::W113, "Puts the live slot\u{2019}s settings into the other slot.", 3),
    (Hint::W114, "Preset. Click to load one; dims after a change in the window.", 4),
    (Hint::W115, "Saves over the loaded preset; with Flat loaded, asks for a name.", 4),
    (Hint::W116, "Help. Opens settings, window size and About SauceEQ.", 4),
    (Hint::W117, "Analyzer. Click for its settings.", 1),
    (Hint::W118, "Output. Click for its settings.", 1),
    (Hint::W119, "Bypasses all processing; the sound passes untouched.", 4),
    (Hint::W120, "Changes the window size and scaling.", 1),
    (Hint::W121ToDark, "Switches to dark mode.", 1),
    (Hint::W121ToLight, "Switches to light mode.", 1),
    (Hint::W122, "Display range. Expands on a drag out (Auto-expand range, ? menu).", 4),
    (Hint::W123, "Bypasses the selected bands; Alt+click on a dot bypasses one.", 4),
    (Hint::W124, "Shape. Click for the list (Ctrl+Alt+click on a dot steps it).", 3),
    (Hint::W125, "Slope. Click for the list; drag its tab for in-between values.", 3),
    (Hint::W126, "Frequency. Drag to set; double-click resets, or its number to type.", 4),
    (Hint::W127, "Gain. Drag to set; double-click resets, or its number to type.", 4),
    (Hint::W128, "Q. Drag to set; double-click resets, or its number to type.", 4),
    (Hint::W129, "Proportional Q. A dot drag away from 0 dB narrows a Bell band.", 4),
    (Hint::W130, "Previous band, by frequency.", 1),
    (Hint::W131, "Next band, by frequency.", 1),
    (Hint::W132, "Deletes the selected bands (Delete).", 1),
    (Hint::W133, "Frequency. Drag or wheel; double-click to type.", 3),
    (Hint::W134, "Gain. Drag or wheel; double-click to type.", 3),
    (Hint::W135, "Q. Drag or wheel; double-click to type.", 3),
    (Hint::W136, "Output gain. Drag to set; double-click resets to 0 dB.", 3),
    (Hint::W137, "Depth. Scales Bell, Low / High Shelf, Even Tilt gains; cuts stay.", 4),
    (Hint::W138, "Loads the list\u{2019}s previous preset.", 1),
    (Hint::W139, "Loads the list\u{2019}s next preset.", 1),
    (Hint::W157, "Pre. The spectrum before processing; click to show or hide it.", 4),
    (Hint::W158, "Post. The spectrum after processing; click to show or hide it.", 4),
    (Hint::W159, "Freeze. Click to stop the spectrum falling; it keeps its peaks.", 4),
    (Hint::W160, "Range. How far below 0 dB the spectrum shows; click for the list.", 4),
    (Hint::W161, "Resolution. Higher is finer but slower to rise; click for the list.", 4),
    (Hint::W162, "Speed. How fast the spectrum falls back; click for the list.", 4),
    (Hint::W163, "Tilt. Tilts the shown spectrum about 1 kHz; click for the list.", 4),
    (Hint::W164, "Auto gain. Offsets the average boost or cut of the bands.", 3),
    (Hint::W165, "Phase invert. Inverts the phase of the output.", 3),
    (Hint::W166, "Meter. Click to show or hide the level meter.", 3),
    (Hint::W167, "Slope. Click for the list; wheel to step, double-click to type.", 4),
    (Hint::W168, "Shape. Click for every shape (Ctrl+Alt+click on its dot steps it).", 4),
    (Hint::W169, "Peak level. The highest level so far; click to reset it.", 3),
    (Hint::W170, "Frequency scale. Drag to zoom and pan; double-click shows all.", 4),
    (Hint::W172, "Dynamic. The gain follows the level above a threshold.", 3),
    (Hint::W174, "Range. How far the gain may move: below 0 cuts, above boosts.", 4),
    (Hint::W176, "Auto. The threshold follows the signal by itself.", 3),
    (Hint::W178, "Threshold. The level above which the gain moves.", 3),
    (Hint::W180, "Attack. How fast the gain moves once over the threshold.", 4),
    (Hint::W182, "Release. How fast the gain comes back.", 3),
    (Hint::W184, "Detector. What the band listens to: its own area or a free range.", 4),
    (Hint::W185, "Low corner. Where the free range starts.", 3),
    (Hint::W186, "High corner. Where the free range ends.", 3),
    (Hint::W193, "Source. What the detector listens to: input or sidechain.", 3),
    (Hint::W189Low, "Low corner. At or above high, the detector hears a narrow band.", 4),
    (Hint::W189High, "High corner. At or below low, the detector hears a narrow band.", 4),
];

/// The table holds every id once, with its approved text and form; each fits at most 4 lines at
/// the 111 px column (each line no wider), no value split from its unit, and takes the table's
/// line count. A one-line text stays inside the 214 px seam.
#[test]
fn hint_texts_and_their_lines() {
    theme::load_fonts();
    assert_eq!(TABLE.len(), WORDS.len());
    for (hint, want, lines) in WORDS {
        assert_eq!(text(hint), want, "{hint:?}");
        assert_eq!(TABLE.iter().filter(|r| r.0 == hint).count(), 1, "{hint:?}");
        let (size, got) = layout_hint(hint);
        assert_eq!(got.len(), lines, "{hint:?}: {got:?}");
        assert!(got.len() <= theme::HINT_MAX_LINES, "{hint:?}");
        assert_eq!(form(hint) == Form::One, lines == 1, "{hint:?}");
        if lines == 1 {
            assert!(measure(want) <= theme::HINT_ONE_LINE_MAX, "{hint:?}");
            assert_eq!(size.height, 25.0, "{hint:?}");
        } else {
            assert_eq!(got.join(" "), want, "{hint:?}: the lines are the text");
            for line in &got {
                assert!(measure(line) <= theme::HINT_TEXT_W, "{hint:?}: {line}");
            }
            assert!(!got.iter().any(|l| l.ends_with(" 1") || l.ends_with(" 0")));
            assert_eq!(size, Size::new(152.0, 25.0 + 15.0 * (lines - 1) as f32));
        }
    }
    // The one-line widths, the shipped type's (text in whole px + 41).
    let widths = [
        (Hint::W110, 225.0),
        (Hint::W117, 213.0),
        (Hint::W118, 203.0),
        (Hint::W120, 254.0),
        (Hint::W121ToDark, 173.0),
        (Hint::W121ToLight, 174.0),
        (Hint::W132, 247.0),
    ];
    let got = widths.map(|(hint, _)| (hint, layout_hint(hint).0.width));
    let ones: Vec<_> = WORDS
        .iter()
        .filter(|w| w.2 == 1)
        .map(|w| (w.0, measure(w.1)))
        .collect();
    assert_eq!(got, widths, "the one-line texts: {ones:?}");
}

/// A product rig on `snapshot`.
fn product(snapshot: EqSnapshot) -> Rig {
    theme::load_fonts();
    Rig::with_regions(snapshot, &Regions::PRODUCT)
}

/// One used band with `params`, band 1.
fn one_band(params: BandParams) -> EqSnapshot {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[0] = BandSlot {
        used: true,
        params,
        solo: false,
    };
    snapshot
}

/// The band's dot clicked (selected) and the pointer left on it (its box shown).
fn selected_and_hovered(params: BandParams) -> Rig {
    let mut rig = product(one_band(params));
    let (x, y) = rig.centre(&params);
    let at = (x as f32 + 0.5, y as f32 + 0.5);
    crate::smoke_tests::click_dot(&mut rig, at);
    rig.move_to(at.0, at.1);
    rig
}

/// The drawer `which` opened and its fade run out.
fn open_drawer(app: &mut SauceApp, which: Which) {
    // Each opening 10 s after the last one on the clock it reads, so a panel the click closes
    // has faded out by the tick.
    static OPENINGS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = OPENINGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let at = crate::bar::highlight::fixed_instant() + Duration::from_secs(3600 + 10 * n);
    app.update(Message::HoverPanel(Panel::Click { which, at }));
    let at = at + Duration::from_secs(1);
    app.update(Message::HoverPanel(Panel::Tick { at }));
}

/// The hint the app shows for the control at `at` in `window`.
fn hint_at(app: &SauceApp, at: Point, window: Size) -> Option<(Target, Rectangle)> {
    theme::load_fonts();
    let target = app.hint_target(at, window)?;
    Some((target, app.hint_for(target, window).rect))
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
    Rectangle::new(Point::new(x, y), Size::new(w, h))
}

/// A frame at `t`, as the shell sends it.
fn frame_at(rig: &mut Rig, t: Instant) {
    rig.send_event(Event::Window(window::Event::RedrawRequested(t)));
}

/// Whether the frame shows a hint block whose badge sits at `block`'s badge place: the pixel
/// left of the "?" inside the badge is the brand colour.
fn badge_drawn(rig: &mut Rig, block: Rectangle) -> bool {
    let img = rig.frame();
    let (x, y) = ((block.x + 10.0) as u32, (block.y + 12.0) as u32);
    let brand = theme::palette().brand;
    let want = [brand.r, brand.g, brand.b].map(|c| (c * 255.0).round() as i32);
    let got = rgb(&img, (x, y));
    got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 2)
}

/// The output button's hint at rest: none 1.4 s after the frame that followed the move, shown
/// at 1.5 s; a press takes it at once; a leave too; on the next control the wait starts again.
#[test]
fn rest_1500_ms_press_leave_and_the_next_control() {
    let mut rig = product(EqSnapshot::default());
    // The output button's block 954 … 1099 × 3 … 21: its hint 203 × 25, right edge 1100, top 26.
    let output = rect(897.0, 26.0, 203.0, 25.0);
    let bypass_at = (1127.0, 12.0);
    let t0 = crate::bar::highlight::fixed_instant() + Duration::from_secs(60);
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    rig.move_to(1026.0, 12.0);
    frame_at(&mut rig, t0);
    frame_at(&mut rig, at(1400));
    assert!(!badge_drawn(&mut rig, output), "nothing at 1.4 s");
    frame_at(&mut rig, at(1500));
    assert!(badge_drawn(&mut rig, output), "the hint at 1.5 s");
    let shown = hint_at(&rig.app, Point::new(1026.0, 12.0), BIG).expect("W118");
    assert_eq!((shown.0.hint, shown.1), (Hint::W118, output));
    // A press: gone in that frame; the release starts the wait again.
    rig.send(mouse::Event::ButtonPressed(mouse::Button::Left));
    assert!(!badge_drawn(&mut rig, output), "gone on the press");
    rig.send(mouse::Event::ButtonReleased(mouse::Button::Left));
    // The output drawer opened on that click (its fade run on the app's frames): its hint goes
    // beside it (right edge 950).
    for s in [1, 2] {
        let tick = Instant::now() + Duration::from_secs(s);
        rig.app.update(Message::Tick(tick));
    }
    assert!(rig.app.hover.panels().shown(Which::Output).is_some());
    let beside = rect(747.0, 26.0, 203.0, 25.0);
    frame_at(&mut rig, at(2000));
    frame_at(&mut rig, at(3400));
    assert!(!badge_drawn(&mut rig, beside));
    frame_at(&mut rig, at(3500));
    assert!(
        badge_drawn(&mut rig, beside),
        "again after a rest, beside its drawer"
    );
    // The next control: gone at once, its own wait from the next frame.
    rig.move_to(bypass_at.0, bypass_at.1);
    frame_at(&mut rig, at(4000));
    assert!(!badge_drawn(&mut rig, beside), "gone on the move to bypass");
    let (target, block) = hint_at(&rig.app, Point::new(1127.0, 12.0), BIG).expect("W119");
    assert_eq!(target.hint, Hint::W119);
    frame_at(&mut rig, at(5400));
    assert!(!badge_drawn(&mut rig, block), "the wait restarted");
    frame_at(&mut rig, at(5500));
    assert!(badge_drawn(&mut rig, block), "bypass's hint at 1.5 s");
    // The pointer leaves the window: gone at once.
    rig.send(mouse::Event::CursorLeft);
    assert!(!badge_drawn(&mut rig, block), "gone on the leave");
}

/// A dimmed control shows none: undo and redo with nothing to undo, Copy with the slots alike,
/// a Low Cut's gain knob, Q at 6 dB/oct, the slope text of an Even Tilt, Proportional Q off a
/// Bell, and the band number; a rest on the dim undo draws nothing.
#[test]
fn none_on_a_dimmed_control() {
    let mut rig = product(EqSnapshot::default());
    let block = |c| {
        let items = Regions::PRODUCT.bar.items.iter();
        let mut it = items.filter(move |i| i.content == c);
        it.next().expect("item").block_rect(BIG)
    };
    use crate::bar::layout::{Content, Icon};
    for c in [
        Content::Icon(Icon::Undo),
        Content::Icon(Icon::Redo),
        Content::Text("Copy"),
    ] {
        let at = block(c).center();
        assert_eq!(rig.app.hint_target(at, BIG), None, "{c:?} is dim");
    }
    let undo = block(Content::Icon(Icon::Undo)).center();
    let t0 = crate::bar::highlight::fixed_instant() + Duration::from_secs(60);
    rig.move_to(undo.x, undo.y);
    frame_at(&mut rig, t0);
    let before = rig.frame();
    frame_at(&mut rig, t0 + Duration::from_secs(3));
    assert!(
        before == rig.frame(),
        "nothing drawn after a rest on the dim undo"
    );

    let low_cut = BandParams {
        shape: Shape::LowCut,
        slope: sauceeq_dsp::band::Slope::DbPerOct(6.0),
        ..BandParams::default()
    };
    let rig = selected_and_hovered(low_cut);
    let found = sweep(&rig.app, BIG);
    for dim in [Hint::W127, Hint::W128, Hint::W129, Hint::W135] {
        assert!(
            !found.contains_key(&dim),
            "{dim:?} is dim on a 6 dB/oct Low Cut"
        );
    }
    assert!(found.contains_key(&Hint::W126), "the frequency knob is not");
    assert!(
        found.contains_key(&Hint::W133),
        "the box's frequency is not"
    );
    let tilt = BandParams {
        shape: Shape::FlatTilt,
        ..BandParams::default()
    };
    let found = sweep(&selected_and_hovered(tilt).app, BIG);
    for dim in [Hint::W125, Hint::W135] {
        assert!(!found.contains_key(&dim), "{dim:?} is dim on an Even Tilt");
    }
    assert!(found.contains_key(&Hint::W124));
    assert!(
        found.contains_key(&Hint::W133),
        "the box's frequency is not"
    );
}

/// Every control's hint found on a 4 px grid over the window of `app`, with its place; each place
/// checked: inside the window by 4 px, off its control (and off the box for a box value), and off
/// the shown drawer.
fn sweep(app: &SauceApp, window: Size) -> HashMap<Hint, Vec<(Rectangle, Rectangle)>> {
    theme::load_fonts();
    let drawers: Vec<Rectangle> = [Which::Analyzer, Which::Output]
        .into_iter()
        .filter(|&w| app.hover.panels().shown(w).is_some())
        .map(|w| crate::hoverpanel::layer::panel_rect(w, app.regions(), window))
        .collect();
    assert!(drawers.len() <= 1, "one drawer at a time");
    let drawer = drawers.first().copied();
    let mut found: HashMap<Hint, Vec<(Rectangle, Rectangle)>> = HashMap::new();
    let (mut x, mut y) = (0.5_f32, 0.5_f32);
    while y < window.height {
        while x < window.width {
            if let Some(target) = app.hint_target(Point::new(x, y), window) {
                let seen = found.entry(target.hint).or_default();
                if !seen.iter().any(|(c, _)| *c == target.control) {
                    let r = app.hint_for(target, window).rect;
                    let what = format!("{:?} at ({x}, {y}) in {window:?}: {r:?}", target.hint);
                    assert!(r.x >= 4.0 && r.y >= 4.0, "{what}: inside");
                    assert!(r.x + r.width <= window.width - 4.0, "{what}: inside");
                    assert!(r.y + r.height <= window.height - 4.0, "{what}: inside");
                    assert!(!r.intersects(&target.control), "{what}: on its control");
                    if let Some(b) = target.beside_box {
                        assert!(!r.intersects(&b), "{what}: on its box");
                    }
                    if let Some(d) = drawer {
                        assert!(!r.intersects(&d), "{what}: on the shown drawer {d:?}");
                    }
                    seen.push((target.control, r));
                }
            }
            x += 4.0;
        }
        (x, y) = (0.5, y + 4.0);
    }
    found
}

/// Every control in the words' table shows its hint somewhere, inside the window at 1187 × 712
/// and at the 920 × 384 minimum, never on its control, its box or the shown drawer.
#[test]
fn every_hint_found_inside_the_window_off_its_control() {
    let mut all: HashMap<Hint, usize> = HashMap::new();
    let mut count = |found: HashMap<Hint, Vec<(Rectangle, Rectangle)>>| {
        for (h, v) in found {
            *all.entry(h).or_default() += v.len();
        }
    };
    let bell = BandParams {
        gain_db: 6.0,
        ..BandParams::default()
    };
    let cut = BandParams {
        shape: Shape::LowCut,
        ..BandParams::default()
    };
    for window in [BIG, SMALL] {
        // The bars, the display, the band controls and a Bell's box.
        let mut rig = selected_and_hovered(bell);
        count(sweep(&rig.app, window));
        // A cut's box (its slope value), and each drawer open.
        count(sweep(&selected_and_hovered(cut).app, window));
        open_drawer(&mut rig.app, Which::Analyzer);
        count(sweep(&rig.app, window));
        open_drawer(&mut rig.app, Which::Output);
        count(sweep(&rig.app, window));
        // Undo, redo and Copy lit: two bands made, one undone.
        let mut rig = product(EqSnapshot::default());
        for x in [400.0, 700.0] {
            rig.move_to(x, 300.0);
            rig.double_click();
            crate::smoke_tests::past_double_click_window();
        }
        rig.app.update(Message::Undo);
        count(sweep(&rig.app, window));
        // Light mode: the light / dark button's other text.
        let light = SauceApp::new(Arc::new(MockBackend::new(EqSnapshot::default())))
            .with_mode(theme::Mode::Light);
        count(sweep(&light, window));
        // A dynamic band's section, Auto off and Free, then with its corners crossed.
        for low_hz in [100.0, 12_000.0] {
            let mut snapshot = one_band(bell);
            snapshot.dynamics[0] = crate::backend::params::BandDynamics {
                on: true,
                auto: false,
                free: true,
                low_hz,
                ..Default::default()
            };
            let mut rig = product(snapshot);
            let first = sauceeq_dsp::band::BandId::new(0).expect("band 1");
            rig.app.state_mut().select_only(first);
            count(sweep(&rig.app, window));
        }
    }
    let missing: Vec<_> = TABLE.iter().filter(|r| !all.contains_key(&r.0)).collect();
    assert!(missing.is_empty(), "never found: {missing:?}");
}

/// The places: the output button (right edge 1100, top 26), light / dark (left 96, top 26), the
/// grip (right W − 4, bottom H − 26), the range button (W − 160 … W − 8 × 93 … 163), the analyzer
/// button with its panel closed (right edge 948) and open (right edge 708; 441 at 920), the output
/// button with its own panel open (right edge 950; 683 at 920) and with the analyzer panel open
/// (left edge 954), a band-controls button below itself, and a box value beside the box.
#[test]
fn hint_places_through_the_app() {
    let mut app = SauceApp::new(Arc::new(MockBackend::new(EqSnapshot::default())));
    let dark = app.mode() == theme::Mode::Dark;
    let ld_w = if dark { 174.0 } else { 173.0 };
    let cases = [
        (
            (1026.0, 12.0),
            BIG,
            Hint::W118,
            rect(897.0, 26.0, 203.0, 25.0),
        ),
        (
            (108.0, 12.0),
            BIG,
            if dark {
                Hint::W121ToLight
            } else {
                Hint::W121ToDark
            },
            rect(96.0, 26.0, ld_w, 25.0),
        ),
        (
            (1175.0, 700.0),
            BIG,
            Hint::W120,
            rect(929.0, 661.0, 254.0, 25.0),
        ),
        (
            (1160.0, 78.0),
            BIG,
            Hint::W122,
            rect(1027.0, 93.0, 152.0, 70.0),
        ),
        (
            (900.0, 12.0),
            BIG,
            Hint::W117,
            rect(735.0, 26.0, 213.0, 25.0),
        ),
        (
            (759.0, 12.0),
            SMALL,
            Hint::W118,
            rect(630.0, 26.0, 203.0, 25.0),
        ),
    ];
    for ((x, y), window, hint, want) in cases {
        let got = hint_at(&app, Point::new(x, y), window).expect("a hint");
        assert_eq!(
            (got.0.hint, got.1),
            (hint, want),
            "at ({x}, {y}) in {window:?}"
        );
    }
    open_drawer(&mut app, Which::Analyzer);
    let own = hint_at(&app, Point::new(900.0, 12.0), BIG).expect("W117");
    assert_eq!(
        own.1,
        rect(495.0, 26.0, 213.0, 25.0),
        "analyzer, own panel open"
    );
    let small = hint_at(&app, Point::new(900.0 - 267.0, 12.0), SMALL).expect("W117");
    assert_eq!(small.1, rect(228.0, 26.0, 213.0, 25.0), "at 920");
    let other = hint_at(&app, Point::new(1026.0, 12.0), BIG).expect("W118");
    assert_eq!(
        other.1,
        rect(954.0, 26.0, 203.0, 25.0),
        "output, analyzer open: (i)"
    );
    open_drawer(&mut app, Which::Output);
    let own = hint_at(&app, Point::new(1026.0, 12.0), BIG).expect("W118");
    assert_eq!(
        own.1,
        rect(747.0, 26.0, 203.0, 25.0),
        "output, own panel open"
    );
    let small = hint_at(&app, Point::new(1026.0 - 267.0, 12.0), SMALL).expect("W118");
    assert_eq!(small.1, rect(480.0, 26.0, 203.0, 25.0), "at 920");

    // The band controls' bypass: below its cell, left-aligned in the left half; a box value
    // beside the box (left = its right edge + 4, top = its top).
    let bell = BandParams {
        gain_db: 6.0,
        freq_hz: 300.0,
        ..BandParams::default()
    };
    let rig = selected_and_hovered(bell);
    let found = sweep(&rig.app, BIG);
    let (bypass, block) = found[&Hint::W123][0];
    assert_eq!(
        (block.x, block.y),
        (bypass.x, bypass.y + bypass.height + 4.0)
    );
    let model = rig.app.param_display().expect("the box");
    let placed = crate::param_display::geometry(&model, BIG).rect();
    let (_, block) = found[&Hint::W134][0];
    assert_eq!(
        block,
        rect(placed.x + placed.width + 4.0, placed.y, 152.0, 55.0)
    );
}
