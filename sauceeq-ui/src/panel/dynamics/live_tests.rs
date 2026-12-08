//! The live line, the bars and the 100 ms number clock; the section's hints and the value
//! tooltip over its wells: product tests with SauceEQ's own numbers, on the product layout.

use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::{Point, Size};
use sauceeq_dsp::band::{BandId, BandParams, Shape};

use super::Part;
use super::live::*;
use super::wells::Well;
use crate::app::{Message, SauceApp};
use crate::backend::params::BandDynamics;
use crate::backend::params::{BandSlot, EqSnapshot};
use crate::backend::{DynamicsLive, MockBackend};
use crate::bar::hint::words::Hint;
use crate::panel::Model;
use crate::panel::widget;
use crate::regions::Regions;

/// The default window.
const SIZE: Size = Size::new(1312.0, 668.0);

fn id(i: u8) -> BandId {
    BandId::new(i).expect("band id")
}

fn live(move_db: f64, level_dbfs: f64, threshold_dbfs: f64) -> DynamicsLive {
    DynamicsLive {
        move_db,
        level_dbfs,
        threshold_dbfs,
    }
}

/// The app on the product layout: band 3 (slot 2) a `shape` at 1 kHz, +3 dB, Q 1, dynamic with
/// `d`, selected.
fn app(shape: Shape, d: BandDynamics) -> (SauceApp, MockBackend) {
    crate::theme::load_fonts();
    let mut snapshot = EqSnapshot::default();
    let params = BandParams {
        shape,
        freq_hz: 1000.0,
        gain_db: if shape.has_gain() { 3.0 } else { 0.0 },
        q: 1.0,
        ..BandParams::default()
    };
    snapshot.bands[2] = BandSlot {
        used: true,
        params,
        solo: false,
    };
    snapshot.dynamics[2] = BandDynamics { on: true, ..d };
    let mock = MockBackend::new(snapshot);
    let mut app = SauceApp::with_regions(Arc::new(mock.clone()), &Regions::PRODUCT);
    app.update(Message::Resized(SIZE));
    app.state_mut().select_only(id(2));
    (app, mock)
}

fn manual() -> BandDynamics {
    BandDynamics {
        on: true,
        auto: false,
        ..BandDynamics::default()
    }
}

fn shown_d(app: &SauceApp) -> BandDynamics {
    app.state().snapshot.dynamics[2]
}

/// The live line through the app: with `(move −4.0, level −22, threshold −30)` reported for band
/// 3 it reads `Level -22.0 dBFS`, `Threshold -30.0 dBFS`, `Move -4.00 dB`.
#[test]
fn the_live_line_reads_the_reported_values() {
    let (mut app, mock) = app(Shape::Bell, manual());
    mock.set_dynamics_live(id(2), Some(live(-4.0, -22.0, -30.0)));
    app.update(Message::Tick(Instant::now()));
    let numbers = app.dyn_numbers(id(2));
    assert_eq!(LABELS, ["Level", "Threshold", "Move"]);
    assert_eq!(
        values(&shown_d(&app), numbers),
        ["-22.0 dBFS", "-30.0 dBFS", "-4.00 dB"]
    );
}

/// Nothing reported: `-INF dBFS` · the threshold in use at rest · `0.00 dB`. Under Auto that is
/// the Auto threshold's floor −40 − |range| (`-46.0 dBFS` at −6, `-49.0 dBFS` at +9); with Auto
/// off the set threshold. A level at the detector's floor or not finite reads `-INF dBFS`.
#[test]
fn with_nothing_reported_the_line_reads_inf_the_resting_threshold_and_no_move() {
    let auto = BandDynamics {
        on: true,
        ..BandDynamics::default()
    };
    assert_eq!(values(&auto, None), ["-INF dBFS", "-46.0 dBFS", "0.00 dB"]);
    let boost = BandDynamics {
        range_db: 9.0,
        ..auto
    };
    assert_eq!(values(&boost, None)[1], "-49.0 dBFS");
    let set = BandDynamics {
        threshold_db: -50.0,
        ..manual()
    };
    assert_eq!(values(&set, None)[1], "-50.0 dBFS");
    assert_eq!(level_text(Some(-200.0)), "-INF dBFS");
    // Below the level bar's −80 dBFS floor: `-INF dBFS`, so the line keeps its widest width.
    assert_eq!(level_text(Some(-95.0)), "-INF dBFS");
    assert_eq!(level_text(Some(-80.04)), "-INF dBFS");
    assert_eq!(level_text(Some(-80.0)), "-80.0 dBFS");
    assert_eq!(level_text(Some(f64::NAN)), "-INF dBFS");
    assert_eq!(level_text(Some(-22.04)), "-22.0 dBFS");
}

/// The numbers refresh on the 100 ms clock: a value changed 50 ms after a tick shows at the next
/// tick (100 ms), not at 50 or 99 ms; the bars read it at the next frame.
#[test]
fn the_numbers_refresh_every_100_ms_and_the_bars_every_frame() {
    let (mut app, mock) = app(Shape::Bell, manual());
    let (first, second) = (live(-1.0, -29.0, -30.0), live(-4.0, -22.0, -30.0));
    let t0 = Instant::now();
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    mock.set_dynamics_live(id(2), Some(first));
    app.update(Message::Tick(t0));
    assert_eq!(app.dyn_numbers(id(2)), Some(first), "the first frame ticks");
    mock.set_dynamics_live(id(2), Some(second));
    for ms in [50, 99] {
        app.update(Message::Tick(at(ms)));
        assert_eq!(app.dyn_live(id(2)), Some(second), "{ms} ms: the bars");
        assert_eq!(
            app.dyn_numbers(id(2)),
            Some(first),
            "{ms} ms: the numbers held"
        );
    }
    app.update(Message::Tick(at(100)));
    assert_eq!(
        app.dyn_numbers(id(2)),
        Some(second),
        "100 ms: the next tick"
    );
}

/// While audio plays the bars redraw every frame and the line only at a number tick: frames
/// every 16 ms for 320 ms, a new value each frame, redraw the line at 0, 112, 208 and 304 ms.
#[test]
fn the_live_line_is_laid_out_on_its_clock_only() {
    let (mut app, mock) = app(Shape::Bell, manual());
    let t0 = Instant::now();
    let faces = Faces::default();
    let tones = (iced::Color::WHITE, iced::Color::BLACK);
    let (mut bars, mut lines) = (Vec::new(), Vec::new());
    for ms in (0..=320).step_by(16) {
        let level = -40.0 + ms as f64 / 16.0;
        mock.set_dynamics_live(id(2), Some(live(-1.0, level, -30.0)));
        app.update(Message::Tick(t0 + Duration::from_millis(ms)));
        let shown = Live {
            bars: app.dyn_live(id(2)),
            numbers: app.dyn_numbers(id(2)),
            no_sidechain: !app.sidechain_present(),
        };
        let m = Model::of(app.state()).expect("a panel");
        let (b, l) = faces.changed(&m, shown, tones);
        if b {
            bars.push(ms);
        }
        if l {
            lines.push(ms);
        }
    }
    assert_eq!(bars.len(), 21, "the bars every frame: {bars:?}");
    assert_eq!(lines, [0, 112, 208, 304]);
}

/// The live line's texts as the app would draw them for the shown band (`None`: no line).
fn line_texts(app: &SauceApp) -> Option<Vec<String>> {
    let m = Model::of(app.state()).expect("a panel");
    let numbers = app.dyn_numbers(m.band);
    line(&m, numbers, !app.sidechain_present()).map(|l| l.texts())
}

/// The notice's texts.
const NOTICE_TEXTS: [&str; 2] = ["No sidechain from the host", "\u{b7} the band stays static"];

fn sidechain() -> BandDynamics {
    BandDynamics {
        sidechain: true,
        ..manual()
    }
}

/// The shown band on Sidechain and the host giving no sidechain input: the live line is the
/// notice's two texts, no `Level`; with a sidechain present and nothing reported it is the line
/// as ever, `Level -INF dBFS`, no notice.
#[test]
fn row_c11_no_sidechain_shows_the_notice() {
    assert_eq!(NOTICE, NOTICE_TEXTS);
    let (mut app, mock) = app(Shape::Bell, sidechain());
    mock.set_sidechain_present(false);
    app.update(Message::Tick(Instant::now()));
    let texts = line_texts(&app).expect("a line");
    assert_eq!(texts, NOTICE_TEXTS);
    assert!(!texts.iter().any(|t| t == "Level"));
    mock.set_sidechain_present(true);
    app.update(Message::Tick(Instant::now()));
    let texts = line_texts(&app).expect("a line");
    assert_eq!(texts[..2], ["Level", "-INF dBFS"]);
    assert!(!texts.iter().any(|t| NOTICE_TEXTS.contains(&t.as_str())));
}

/// On Input the host's missing sidechain changes nothing: the line as today.
#[test]
fn row_c11_input_shows_the_line_without_a_sidechain() {
    let (mut app, mock) = app(Shape::Bell, manual());
    mock.set_sidechain_present(false);
    mock.set_dynamics_live(id(2), Some(live(-4.0, -22.0, -30.0)));
    app.update(Message::Tick(Instant::now()));
    let want = [
        "Level",
        "-22.0 dBFS",
        "Threshold",
        "-30.0 dBFS",
        "Move",
        "-4.00 dB",
    ];
    assert_eq!(line_texts(&app).expect("a line"), want);
}

/// Several bands selected, present false: the notice is the shown band's — the shown band on
/// Sidechain (another on Input) shows it, the shown band on Input (another on Sidechain) does not.
#[test]
fn row_c11_several_bands_show_the_shown_bands_notice() {
    for shown_sidechain in [true, false] {
        let (mut app, mock) = app(
            Shape::Bell,
            BandDynamics {
                sidechain: shown_sidechain,
                ..manual()
            },
        );
        let state = app.state_mut();
        state.snapshot.bands[4] = state.snapshot.bands[2];
        state.snapshot.bands[4].params.freq_hz = 3000.0;
        state.snapshot.dynamics[4] = BandDynamics {
            sidechain: !shown_sidechain,
            ..manual()
        };
        state.toggle_select(id(4));
        mock.set_sidechain_present(false);
        app.update(Message::Tick(Instant::now()));
        let m = Model::of(app.state()).expect("a panel");
        assert!(m.multi && m.band == id(2), "band 3 shown of two");
        let texts = line_texts(&app).expect("a line");
        assert_eq!(texts == NOTICE_TEXTS, shown_sidechain, "{texts:?}");
    }
}

/// On a shape without gain (and bypassed) there is no live line and so no notice.
#[test]
fn row_c11_no_notice_while_inactive() {
    let (mut gainless, mock) = app(Shape::LowCut, sidechain());
    mock.set_sidechain_present(false);
    gainless.update(Message::Tick(Instant::now()));
    assert_eq!(line_texts(&gainless), None);
    let (mut bypassed, mock) = app(Shape::Bell, sidechain());
    bypassed.state_mut().snapshot.bands[2].params.enabled = false;
    mock.set_sidechain_present(false);
    bypassed.update(Message::Tick(Instant::now()));
    assert_eq!(line_texts(&bypassed), None);
}

/// The app reads the host's sidechain on each frame tick (not between), and the live line's
/// cache redraws when it changes.
#[test]
fn row_c11_the_flag_is_read_on_the_frame_tick() {
    let (mut app, mock) = app(Shape::Bell, sidechain());
    assert!(app.sidechain_present());
    mock.set_sidechain_present(false);
    assert!(app.sidechain_present(), "read on the tick, not before");
    let faces = Faces::default();
    let tones = (iced::Color::WHITE, iced::Color::BLACK);
    let m = Model::of(app.state()).expect("a panel");
    let shown = |app: &SauceApp| Live {
        no_sidechain: !app.sidechain_present(),
        ..Live::default()
    };
    assert_eq!(faces.changed(&m, shown(&app), tones), (true, true));
    app.update(Message::Tick(Instant::now()));
    assert!(!app.sidechain_present());
    assert_eq!(faces.changed(&m, shown(&app), tones), (false, true));
    assert_eq!(faces.changed(&m, shown(&app), tones), (false, false));
}

/// The clock alone: on the beat while frames run, from the frame after a pause.
#[test]
fn the_number_clock_keeps_its_beat() {
    let t0 = Instant::now();
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    let mut clock = NumberClock::default();
    let mut latest = [None; sauceeq_dsp::band::MAX_BANDS];
    let ticks: Vec<u64> = [0, 16, 99, 100, 116, 199, 216, 1000, 1099, 1100]
        .into_iter()
        .filter(|&ms| {
            latest[0] = Some(live(0.0, -(ms as f64) / 10.0, -30.0));
            clock.frame(at(ms), &latest)
        })
        .collect();
    assert_eq!(ticks, [0, 100, 216, 1000, 1100]);
    assert_eq!(clock.shown(id(0)), latest[0], "each the latest at its tick");
}

/// The move bar: its track x 8 … w − 8 of Range (457 … 561), 3 high, bottom 3 above the well's
/// (rows 28 … 31); at move −4 of range −6 it fills 2/3; full when used up (or past), empty at
/// range 0 or with nothing reported.
#[test]
fn the_move_bar_fills_its_share_of_the_range() {
    assert_eq!(track(Well::Range), [457.0, 28.0, 104.0, 3.0]);
    let d = manual();
    let frac = move_fraction(&d, Some(live(-4.0, -22.0, -30.0)));
    assert!((frac - 2.0 / 3.0).abs() < 1e-6, "{frac}");
    assert_eq!(move_fraction(&d, Some(live(-6.0, -10.0, -30.0))), 1.0);
    assert_eq!(move_fraction(&d, Some(live(-9.0, -10.0, -30.0))), 1.0);
    assert_eq!(move_fraction(&d, None), 0.0);
    let zero = BandDynamics { range_db: 0.0, ..d };
    assert_eq!(move_fraction(&zero, Some(live(0.0, -10.0, -30.0))), 0.0);
}

/// The level bar: −80 … 0 dBFS linear over its track x 641 … 773 (rows 28 … 31); the tick 2 × 7
/// centred on the threshold in use, its bottom 1 px above the well's: at −30 dBFS x 722.5 … 724.5,
/// rows 26 … 33; clamped at the ends.
#[test]
fn the_level_bar_and_its_tick() {
    assert_eq!(track(Well::Threshold), [641.0, 28.0, 132.0, 3.0]);
    assert_eq!(level_fraction(-80.0), 0.0);
    assert_eq!(level_fraction(-40.0), 0.5);
    assert_eq!(level_fraction(-120.0), 0.0);
    assert_eq!(level_fraction(6.0), 1.0);
    assert_eq!(tick(-30.0), [722.5, 26.0, 2.0, 7.0]);
    assert_eq!(tick(-80.0), [640.0, 26.0, 2.0, 7.0]);
}

/// The widest line, `Level -80.0 dBFS · Threshold -80.0 dBFS · Move -30.00 dB`, ends inside the
/// block's 8 px inset (x ≤ 785).
#[test]
fn the_widest_live_line_fits_the_section() {
    crate::theme::load_fonts();
    let widest = ["-80.0 dBFS", "-80.0 dBFS", "-30.00 dB"].map(str::to_owned);
    let end = line_end(&widest);
    assert!(end <= 785.0, "{end}");
}

/// The window point at block-local `p` of the shown band's block.
fn on_block(app: &SauceApp, p: Point) -> Point {
    let m = Model::of(app.state()).expect("a panel");
    let o = widget::origin(&m, SIZE, &Regions::PRODUCT).expect("fits");
    Point::new(o.x + p.x, o.y + p.y)
}

/// The centre of `part`, block-local.
fn centre(part: Part) -> Point {
    let [x, y, w, h] = part.rect();
    Point::new(x + w / 2.0, y + h / 2.0)
}

fn hint_at(app: &SauceApp, p: Point) -> Option<Hint> {
    app.hint_target(on_block(app, p), SIZE).map(|t| t.hint)
}

/// The section's hints: the switch, Range, Auto, Threshold, Attack, Release, the detector and
/// the source each its own, the corners theirs (their crossed words while low ≥ high); none
/// on a dimmed control, none on the live line or the rule (a point of the block: nothing under
/// it either).
#[test]
fn the_section_hints() {
    let free = BandDynamics {
        free: true,
        ..manual()
    };
    let (app, _) = app(Shape::Bell, free);
    let switch = Point::new(354.0, 21.0);
    let detector = Point::new(470.0, 82.0);
    let expect = [
        (switch, Some(Hint::W172)),
        (centre(Part::Range), Some(Hint::W174)),
        (centre(Part::Auto), Some(Hint::W176)),
        (centre(Part::Threshold), Some(Hint::W178)),
        (centre(Part::Attack), Some(Hint::W180)),
        (centre(Part::Release), Some(Hint::W182)),
        (detector, Some(Hint::W184)),
        (centre(Part::Low), Some(Hint::W185)),
        (centre(Part::High), Some(Hint::W186)),
        (centre(Part::Order), None),
        (Point::new(500.0, 109.0), None),
        (Point::new(441.0, 60.0), None),
        (Point::new(680.0, 52.0), Some(Hint::W193)),
        (Point::new(780.0, 60.0), Some(Hint::W193)),
        (Point::new(785.0, 52.0), None),
    ];
    for (p, want) in expect {
        assert_eq!(hint_at(&app, p), want, "{p:?}");
    }
    let crossed = BandDynamics {
        low_hz: 12_000.0,
        ..free
    };
    let (app, _) = self::app(Shape::Bell, crossed);
    assert_eq!(hint_at(&app, centre(Part::Low)), Some(Hint::W189Low));
    assert_eq!(hint_at(&app, centre(Part::High)), Some(Hint::W189High));
}

/// None on a dimmed control: under Auto Threshold, Attack and Release; following the band, the
/// corners; on a shape without gain and bypassed, every part and the switch.
#[test]
fn no_hint_on_a_dimmed_control() {
    let auto = BandDynamics {
        on: true,
        ..BandDynamics::default()
    };
    let (app, _) = app(Shape::Bell, auto);
    for part in [
        Part::Threshold,
        Part::Attack,
        Part::Release,
        Part::Low,
        Part::High,
    ] {
        assert_eq!(hint_at(&app, centre(part)), None, "{part:?}");
    }
    assert_eq!(hint_at(&app, centre(Part::Range)), Some(Hint::W174));
    let (gainless, _) = self::app(Shape::Notch, manual());
    let (mut bypassed, _) = self::app(Shape::Bell, manual());
    bypassed.state_mut().snapshot.bands[2].params.enabled = false;
    for app in [&gainless, &bypassed] {
        for p in Part::ALL
            .map(centre)
            .into_iter()
            .chain([Point::new(354.0, 21.0)])
        {
            assert_eq!(hint_at(app, p), None, "{p:?}");
        }
    }
}

/// The `?` menu's `Hints` off turns off hints only: the wells keep their value tooltip.
#[test]
fn hints_off_keeps_the_wells_value_tooltip() {
    let (mut app, _) = app(Shape::Bell, manual());
    app.state_mut().switches.hints = false;
    for part in [Part::Range, Part::Threshold, Part::Attack, Part::Release] {
        let at = on_block(&app, centre(part));
        assert!(app.value_tip(Some(at), SIZE).is_some(), "{part:?}");
        assert_eq!(app.hint_target(at, SIZE), None, "{part:?}: no hint");
    }
}

/// The value tooltip over a labelled value well pointed at: above it, centred, 8 px clear;
/// Range and Threshold their value; Attack / Release `Attack · 50%` over t90 of a −12 dB move at
/// the band's shape, frequency and Q: `7.9 ms` and `622 ms` at a 1 kHz Bell, Q 1, 50 % (the
/// step through the band's own detector). None over the corners, a dimmed well or Auto on.
#[test]
fn the_value_tooltip_over_the_wells() {
    let (app, _) = app(Shape::Bell, manual());
    let tip = |part: Part| app.value_tip(Some(on_block(&app, centre(part))), SIZE);
    let texts = |part| tip(part).map(|(t, _)| (t.title, t.value.unwrap_or_default()));
    let pair = |a: &str, b: &str| Some((a.to_owned(), b.to_owned()));
    // The band knobs' title form: `Band n · ` and the label.
    assert_eq!(texts(Part::Range), pair("Band 3 \u{b7} Range", "-6.00 dB"));
    assert_eq!(
        texts(Part::Threshold),
        pair("Band 3 \u{b7} Threshold", "-30.0 dBFS")
    );
    assert_eq!(texts(Part::Attack), pair("Attack \u{b7} 50%", "7.9 ms"));
    assert_eq!(texts(Part::Release), pair("Release \u{b7} 50%", "622 ms"));
    for part in [Part::Low, Part::High, Part::Auto, Part::Order] {
        assert_eq!(texts(part), None, "{part:?}");
    }
    // Above the well, centred on it, its bottom 8 px over the well's top.
    let (_, rect) = tip(Part::Attack).expect("a tooltip");
    let well = on_block(&app, Point::new(449.0, 40.0));
    assert_eq!(rect.x + rect.width / 2.0, well.x + 49.0);
    assert_eq!(rect.y + rect.height, well.y - 8.0);
    let auto = BandDynamics {
        on: true,
        ..BandDynamics::default()
    };
    let (app, _) = self::app(Shape::Bell, auto);
    for part in [Part::Threshold, Part::Attack, Part::Release] {
        let at = on_block(&app, centre(part));
        assert!(
            app.value_tip(Some(at), SIZE).is_none(),
            "{part:?} under Auto"
        );
    }
}

/// The tooltip block is at least 92 px and grows to its title plus 8.5 px each side, in whole
/// px, never clipping it: `Band 24 · Threshold` (95.15 px) takes 113; a short title keeps 92;
/// the grown block stays centred above its well.
#[test]
fn the_tooltip_grows_to_a_long_title() {
    use crate::widgets::tooltip::{TITLE_FONT, TITLE_SIZE, Tooltip};
    crate::theme::load_fonts();
    let title = "Band 24 \u{b7} Threshold";
    let w = crate::bar::draw::advance(title, TITLE_FONT, TITLE_SIZE);
    assert!((w - 95.15).abs() <= 0.01, "{title}: {w}");
    let long = Tooltip::new(title, "-80.0 dBFS").size();
    assert_eq!((long.width, long.height), (113.0, 34.0));
    assert!(long.width - w >= 17.0, "the title keeps its insets");
    for short in [
        Tooltip::new("Band 3 \u{b7} Range", "-6.00 dB"),
        Tooltip::new("Band 24 \u{b7} Slope", "21.7 dB/oct"),
        Tooltip::title_only("Attack \u{b7} 100%"),
    ] {
        assert_eq!(short.size().width, 92.0, "{}", short.title);
    }
    // In the app: band 3's Threshold title (89.15 px) grows its block to 107, centred on the
    // well, its bottom 8 px over the well's top.
    let (app, _) = app(Shape::Bell, manual());
    let (tip, rect) = app
        .value_tip(Some(on_block(&app, centre(Part::Threshold))), SIZE)
        .expect("a tooltip");
    assert_eq!(tip.title, "Band 3 \u{b7} Threshold");
    assert_eq!(rect.width, 107.0);
    let [x, y, w, _] = Well::Threshold.rect();
    let well = on_block(&app, Point::new(x, y));
    assert_eq!(rect.x + rect.width / 2.0, well.x + w / 2.0);
    assert_eq!(rect.y + rect.height, well.y - 8.0);
}

/// With a Free detector the step plays between the corners; crossed corners give the setting
/// with no time.
#[test]
fn the_t90_tooltip_with_a_free_detector() {
    let free = |low_hz, high_hz| BandDynamics {
        free: true,
        low_hz,
        high_hz,
        ..manual()
    };
    let texts = |d| {
        let (app, _) = app(Shape::Bell, d);
        [Part::Attack, Part::Release].map(|part| {
            let (t, _) = app
                .value_tip(Some(on_block(&app, centre(part))), SIZE)
                .expect("a tooltip");
            (t.title, t.value)
        })
    };
    let some = |a: &str, b: &str| (a.to_owned(), Some(b.to_owned()));
    // 2 k – 20 k on the 1 kHz Bell: heard at 6.3 kHz (4.84 / 619 ms in the DSP test).
    assert_eq!(
        texts(free(2_000.0, 20_000.0)),
        [
            some("Attack \u{b7} 50%", "4.8 ms"),
            some("Release \u{b7} 50%", "619 ms")
        ]
    );
    let none = |a: &str| (a.to_owned(), None);
    assert_eq!(
        texts(free(2_400.0, 900.0)),
        [none("Attack \u{b7} 50%"), none("Release \u{b7} 50%")]
    );
}

/// t90's text: below 10 ms one decimal, from 10 ms whole ms.
#[test]
fn t90_text_one_decimal_below_10_ms() {
    let cases = [
        (2.8, "2.8 ms"),
        (7.906, "7.9 ms"),
        (9.94, "9.9 ms"),
        (9.96, "10 ms"),
        (18.19, "18 ms"),
        (622.05, "622 ms"),
        (1633.66, "1634 ms"),
    ];
    for (ms, want) in cases {
        assert_eq!(t90_text(ms), want, "{ms}");
    }
}

/// The no-sidechain notice as drawn, by its ink columns (the `key` glyph 14 px, 6 px,
/// the words, 6 px, the tail, in the live line's place from 449 on rows 100 … 118), both modes.
#[cfg(feature = "render")]
mod notice_pixels {
    use iced::{Color, Point};

    use crate::panel::{Model, widget};
    use crate::scenes::Scene;
    use crate::scenes::panel_dyn::scene;
    use crate::scenes::render::{Backend, Rendered, render_in};
    use crate::theme::{self, Mode};

    type Rgb = [i32; 3];

    /// A pixel is ink when one channel stands more than this off the block's ground.
    const INK_STEP: i32 = 24;

    fn rgb(c: Color) -> Rgb {
        [c.r, c.g, c.b].map(|v| (v * 255.0).round() as i32)
    }

    /// The notice of a scene rendered in one mode, read column by column.
    struct Notice {
        img: Rendered,
        /// The block's origin, image px.
        o: Point,
        scale: f32,
        ground: Rgb,
        words: Rgb,
    }

    impl Notice {
        fn of(s: &Scene, mode: Mode) -> Self {
            theme::load_fonts();
            let img = render_in(s, Backend::TinySkia, mode).expect("render");
            let m = theme::in_mode(mode, || Model::of(s.app().state())).expect("a panel");
            let o = widget::origin(&m, s.size, s.regions).expect("fits");
            let scale = s.scale;
            let words = rgb(theme::in_mode(mode, theme::palette).panel_text);
            let mut n = Notice {
                img,
                o: Point::new(o.x * scale, o.y * scale),
                scale,
                ground: [0; 3],
                words,
            };
            n.ground = n.px(n.col(446.0), n.row(109.0));
            n
        }

        /// The image column of block-local `x`.
        fn col(&self, x: f32) -> u32 {
            (self.o.x + x * self.scale).floor() as u32
        }

        /// The image row of block-local `y`.
        fn row(&self, y: f32) -> u32 {
            (self.o.y + y * self.scale).floor() as u32
        }

        /// Block-local `x` of image column `c`'s left edge, in the block's px (image px from the
        /// block's left edge over the scale).
        fn local(&self, c: u32) -> f32 {
            (c as f32 - self.o.x) / self.scale
        }

        fn px(&self, c: u32, r: u32) -> Rgb {
            let i = ((r * self.img.width + c) * 4) as usize;
            [0, 1, 2].map(|k| i32::from(self.img.rgba[i + k]))
        }

        /// The live line's rows of image column `c`.
        fn column(&self, c: u32) -> impl Iterator<Item = Rgb> + '_ {
            (self.row(100.0)..self.row(118.0)).map(move |r| self.px(c, r))
        }

        /// Whether column `c` holds ink.
        fn ink(&self, c: u32) -> bool {
            let g = self.ground;
            self.column(c)
                .any(|p| (0..3).any(|k| (p[k] - g[k]).abs() > INK_STEP))
        }

        /// Whether column `c` holds a pixel in the words' colour (`--bc-text`, within 6).
        fn full(&self, c: u32) -> bool {
            let w = self.words;
            self.column(c)
                .any(|p| (0..3).all(|k| (p[k] - w[k]).abs() <= 6))
        }

        /// Block-local: the words' first ink column after the glyph's box (449 + 14),
        /// the tail's first ink column (past the gap after the last column in the words' colour)
        /// and the line's last ink column, up to 786 (the block's rounded corner reaches 789 on
        /// rows 116 … 117 and its edge is 792).
        fn columns(&self) -> (Option<f32>, Option<f32>, Option<f32>) {
            let span = self.col(449.0 + 14.0)..self.col(787.0);
            let first = span.clone().find(|&c| self.ink(c));
            let last_full = span.clone().rev().find(|&c| self.full(c));
            let gap = last_full.and_then(|f| (f + 1..span.end).find(|&c| !self.ink(c)));
            let tail = gap.and_then(|g| (g..span.end).find(|&c| self.ink(c)));
            let last = span.rev().find(|&c| self.ink(c));
            let local = |c: Option<u32>| c.map(|c| self.local(c));
            (local(first), local(tail), local(last))
        }
    }

    fn within(got: Option<f32>, want: f32, tol: f32) -> bool {
        got.is_some_and(|g| (g - want).abs() <= tol)
    }

    /// At 1312 × 668 (`panel-dyn-no-sidechain`, `panel-dyn-several-no-sidechain`) the words' first
    /// ink column is block-local 469 ± 1 (449 + the glyph's 14 + 6) and the tail's 624 ± 1 (the
    /// words' last ink 617, a space and 6 px). Both modes.
    #[test]
    fn row_c11_the_notice_gaps_as_drawn() {
        for mode in [Mode::Dark, Mode::Light] {
            for id in ["panel-dyn-no-sidechain", "panel-dyn-several-no-sidechain"] {
                let n = Notice::of(&scene(id), mode);
                let (words, tail, last) = n.columns();
                let at = format!("{mode:?} {id}: words {words:?} tail {tail:?} last {last:?}");
                assert!(within(words, 469.0, 1.0), "{at}");
                assert!(within(tail, 624.0, 1.0), "{at}");
            }
        }
    }

    /// The notice in the smallest window (`panel-dyn-no-sidechain-920x384`) and at 150 %
    /// (`panel-dyn-no-sidechain-150`, read in the block's px: image px over 1.5, the words'
    /// 469 at image px 469 × 1.5 = 703.5 from the block's edge): the words from 469 ± 1, the tail
    /// from 624 ± 1, its last ink at or before 785 (inside the block). Both modes.
    #[test]
    fn row_c11_the_notice_at_other_sizes() {
        for mode in [Mode::Dark, Mode::Light] {
            let n = Notice::of(&scene("panel-dyn-no-sidechain-920x384"), mode);
            let (words, tail, last) = n.columns();
            let at = format!("{mode:?} 920: words {words:?} tail {tail:?} last {last:?}");
            assert!(within(words, 469.0, 1.0), "{at}");
            assert!(within(tail, 624.0, 1.0), "{at}");
            assert!(last.is_some_and(|l| l <= 785.0), "{at}");
            let n = Notice::of(&scene("panel-dyn-no-sidechain-150"), mode);
            let (words, tail, last) = n.columns();
            let at = format!("{mode:?} 150: words {words:?} tail {tail:?} last {last:?}");
            assert!(within(words, 469.0, 1.0), "{at}");
            assert!(within(tail, 624.0, 1.0), "{at}");
            assert!(last.is_some_and(|l| l <= 785.0), "{at}");
        }
    }

    /// The live line has no shape branch: on a High Shelf, a Tilt Shelf and an Even Tilt band
    /// (`panel-dyn-no-sidechain` with band 2 as in `panel-dyn-high-shelf`, `-tilt-shelf`,
    /// `-even-tilt`) the notice's rows 100 … 118, x 449 … 786, are the Bell's pixel for pixel.
    /// Both modes.
    #[test]
    fn row_c11_the_notice_on_every_gain_shape() {
        let line = |n: &Notice| -> Vec<Rgb> {
            let rows = n.row(100.0)..n.row(118.0);
            rows.flat_map(|r| (n.col(449.0)..n.col(787.0)).map(move |c| (c, r)))
                .map(|(c, r)| n.px(c, r))
                .collect()
        };
        for mode in [Mode::Dark, Mode::Light] {
            let bell = Notice::of(&scene("panel-dyn-no-sidechain"), mode);
            let want = line(&bell);
            for other in [
                "panel-dyn-high-shelf",
                "panel-dyn-tilt-shelf",
                "panel-dyn-even-tilt",
            ] {
                let mut s = scene("panel-dyn-no-sidechain");
                let slot = scene(other).state.snapshot.bands[1];
                s.state.snapshot.bands[1] = slot;
                let n = Notice::of(&s, mode);
                assert!(n.ink(n.col(470.0)), "{mode:?} {other}: the notice drawn");
                assert!(line(&n) == want, "{mode:?} {other}: the Bell's pixels");
            }
        }
    }
}
