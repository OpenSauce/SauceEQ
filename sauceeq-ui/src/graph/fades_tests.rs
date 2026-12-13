//! The fade clock by event sequences, at fixed `t0 + Duration` frames (one `t0` per test). The
//! times are the design's (the constants' doc comments): the mark
//! full until 74 ms after the deselecting release's first frame, 0.5 at 189 ms, gone at 304 ms;
//! the summed fill 0 at 300 ms, 0.5 at 1400 ms, full at 2500 ms; the hover fill 0 at 50 ms, 0.5
//! at 250 ms, full at 450 ms; held 2109 ms after a leave, 0.5 at 2305 ms, gone at 2500 ms; idle
//! 0 at 2049 ms, 0.5 at 2800 ms, 1 at 3550 ms.

use std::time::{Duration, Instant};

use super::*;
use crate::graph::geometry::Point;
use crate::graph::interaction::Modifiers;

/// Bands 1 – 3 exist.
const USED: u32 = 0b111;

fn at(t0: Instant, ms: u64) -> Instant {
    t0 + Duration::from_millis(ms)
}

fn obs(selected: u32, hover: Option<usize>, input: Input) -> Observed {
    Observed {
        selected,
        used: USED,
        hover,
        range_open: false,
        covered: false,
        zone: Zone::On,
        input,
    }
}

fn near(got: f32, want: f32) -> bool {
    (got - want).abs() < 1e-4
}

/// The hover fill drawn (the clock observed every hover: `hover_now` is the observed one).
fn hover(c: &Clock, now: Option<usize>) -> Option<(usize, f32)> {
    match c.fills(now).hover {
        HoverFill::Shown(h) => h,
        HoverFill::AtOnce => panic!("the clock always names its hover fill"),
    }
}

const DESELECT: Input = Input::LeftRelease { deselect: true };

/// Band 1 selected, then the background click's press (nothing changes while held) and its
/// release, which empties the selection.
fn deselected() -> Clock {
    let mut c = Clock::default();
    c.observe(obs(1, None, Input::Pointer));
    c.observe(obs(1, None, Input::LeftPress));
    assert_eq!(c.fades(), Fades::default(), "held press: nothing changes");
    assert!(!c.animating());
    c.observe(obs(0, None, DESELECT));
    c
}

#[test]
fn deselect_sequence_mark_and_rest_form() {
    let t0 = Instant::now();
    let mut c = deselected();
    let f = c.fades();
    assert_eq!((f.leaving, f.mark), (1, 1.0), "full until the first frame");
    assert!(c.animating(), "the release starts the frames");
    for (ms, want) in [(0, 1.0), (74, 1.0), (189, 0.5), (303, 1.0 / 230.0)] {
        c.tick(at(t0, ms));
        let f = c.fades();
        assert_eq!(f.leaving, 1, "{ms} ms: still leaving");
        assert!(near(f.mark, want), "{ms} ms: mark {} want {want}", f.mark);
        assert!(f.leaving(0), "{ms} ms: the dot keeps its selected body");
    }
    c.tick(at(t0, 304));
    let f = c.fades();
    assert_eq!((f.leaving, f.mark), (0, 0.0), "304 ms: gone");
    assert!(!f.leaving(0), "304 ms: the dot's rest form");
    assert!(c.animating(), "the summed fill still rises");
}

#[test]
fn deselect_sequence_summed_fill() {
    let t0 = Instant::now();
    let mut c = deselected();
    assert_eq!(c.fills(None).sum, 0.0, "0 until the first frame");
    for (ms, want) in [
        (0, 0.0),
        (299, 0.0),
        (300, 0.0),
        (1400, 0.5),
        (2499, 1.0 - 1.0 / 2200.0),
    ] {
        c.tick(at(t0, ms));
        let sum = c.fills(None).sum;
        assert!(near(sum, want), "{ms} ms: sum {sum} want {want}");
        assert!(c.animating(), "{ms} ms: frames tick");
    }
    c.tick(at(t0, 2500));
    assert_eq!(c.fills(None).sum, 1.0, "2500 ms: full");
    assert!(!c.animating(), "2500 ms: every fade done");
}

#[test]
fn deselect_on_the_summed_curve_starts_at_the_release() {
    let t0 = Instant::now();
    let mut c = Clock::default();
    c.observe(obs(1, None, Input::Pointer));
    // The press on the summed curve clears the selection on the press.
    c.observe(obs(0, None, Input::LeftPress));
    let f = c.fades();
    assert_eq!((f.leaving, f.mark, c.fills(None).sum), (1, 1.0, 0.0));
    assert!(!c.animating(), "no frames while the press is held");
    c.tick(at(t0, 500));
    assert_eq!(c.fades().mark, 1.0, "held: the sequence has not started");
    let released = at(t0, 1000);
    c.observe(obs(0, None, Input::LeftRelease { deselect: false }));
    assert!(c.animating(), "the release starts it");
    c.tick(released);
    c.tick(released + Duration::from_millis(189));
    assert!(near(c.fades().mark, 0.5));
}

#[test]
fn the_other_ways_a_selection_goes_are_at_once() {
    let inputs = [
        // The right press off any band (its batch's ClearSelection).
        Input::Pointer,
        // Delete, Undo / Redo, A/B, a preset load (no pointer event).
        Input::Other,
        // A Ctrl+click releasing the only selected band (a toggle, not the background click).
        Input::LeftRelease { deselect: false },
        Input::Leave,
    ];
    for input in inputs {
        let mut c = Clock::default();
        c.observe(obs(1, None, Input::Pointer));
        c.observe(obs(0, None, input));
        assert_eq!(c.fades(), Fades::default(), "{input:?}: no mark leaving");
        assert_eq!(c.fills(None).sum, 1.0, "{input:?}: the summed fill at once");
        assert!(!c.animating(), "{input:?}: no frames");
    }
    // A band leaving a selection that stays (Ctrl+click, a click on another dot).
    let mut c = Clock::default();
    c.observe(obs(0b11, None, Input::Pointer));
    c.observe(obs(0b10, None, DESELECT));
    assert_eq!(
        c.fades(),
        Fades::default(),
        "a selection that stays: at once"
    );
    assert!(!c.animating());
}

#[test]
fn a_new_selection_during_the_sequence_shows_at_once() {
    let t0 = Instant::now();
    for again in [0b10, 0b01, 0b11] {
        let mut c = deselected();
        c.tick(at(t0, 0));
        c.tick(at(t0, 189));
        c.observe(obs(again, None, Input::Pointer));
        let f = c.fades();
        assert_eq!((f.leaving, f.mark), (0, 0.0), "{again:b}: no mark leaving");
        assert_eq!(
            c.fills(None).sum,
            1.0,
            "{again:b}: no summed-fill fade left"
        );
        assert!(!c.animating(), "{again:b}");
    }
}

#[test]
fn a_deleted_band_stops_leaving_at_once() {
    let t0 = Instant::now();
    let mut c = Clock::default();
    c.observe(obs(0b11, None, Input::Pointer));
    c.observe(obs(0, None, DESELECT));
    c.tick(at(t0, 0));
    let mut gone = obs(0, None, Input::Other);
    gone.used = 0b110;
    c.observe(gone);
    assert_eq!(
        c.fades().leaving,
        0b10,
        "band 1 deleted: only band 2 leaves"
    );
}

#[test]
fn hover_fill_arrives() {
    let t0 = Instant::now();
    let mut c = Clock::default();
    c.observe(obs(0, Some(0), Input::Pointer));
    assert!(c.animating(), "the arrival ticks");
    assert_eq!(hover(&c, Some(0)), None, "0 until the first frame");
    assert_eq!(c.fills(Some(0)).sum, 1.0);
    for (ms, want) in [(0, 0.0), (50, 0.0), (250, 0.5), (449, 399.0 / 400.0)] {
        c.tick(at(t0, ms));
        let a = hover(&c, Some(0)).map_or(0.0, |(b, a)| {
            assert_eq!(b, 0);
            a
        });
        assert!(near(a, want), "{ms} ms: α {a} want {want}");
        assert!(c.animating(), "{ms} ms");
    }
    c.tick(at(t0, 450));
    assert_eq!(hover(&c, Some(0)), Some((0, 1.0)), "450 ms: full");
    assert!(!c.animating(), "full: at rest");
}

/// Band 1's hover fill at full strength, then the pointer off it.
fn left_after_full(t0: Instant) -> Clock {
    let mut c = Clock::default();
    c.observe(obs(0, Some(0), Input::Pointer));
    c.tick(t0);
    c.tick(at(t0, 450));
    c.observe(obs(0, None, Input::Pointer));
    c
}

#[test]
fn hover_fill_leaves_after_its_hold() {
    let t0 = Instant::now();
    let mut c = left_after_full(t0);
    assert!(c.animating(), "the leave ticks");
    assert_eq!(
        hover(&c, None),
        Some((0, 1.0)),
        "full until the first frame"
    );
    let t1 = at(t0, 1000);
    for (ms, want) in [(0, 1.0), (2109, 1.0), (2305, 0.5)] {
        c.tick(t1 + Duration::from_millis(ms));
        let a = hover(&c, None).expect("still shown").1;
        assert!(near(a, want), "{ms} ms: α {a} want {want}");
        assert_eq!(c.fills(None).sum, 1.0);
        assert!(c.animating(), "{ms} ms");
    }
    c.tick(t1 + Duration::from_millis(2500));
    assert_eq!(hover(&c, None), None, "2500 ms: gone");
    assert!(!c.animating(), "gone: at rest");
}

#[test]
fn hover_fill_back_on_the_same_band_is_full_at_once() {
    let t0 = Instant::now();
    for into in [1000, 2305] {
        let mut c = left_after_full(t0);
        let t1 = at(t0, 1000);
        c.tick(t1);
        c.tick(t1 + Duration::from_millis(into));
        c.observe(obs(0, Some(0), Input::Pointer));
        assert_eq!(
            hover(&c, Some(0)),
            Some((0, 1.0)),
            "{into} ms: full at once"
        );
        assert!(!c.animating(), "{into} ms");
    }
}

#[test]
fn hover_fill_on_another_band_swaps_at_once() {
    let t0 = Instant::now();
    let mut c = left_after_full(t0);
    c.tick(at(t0, 1000));
    c.observe(obs(0, Some(1), Input::Pointer));
    assert_eq!(
        hover(&c, Some(1)),
        None,
        "the old one gone, the new one at 0"
    );
    c.tick(at(t0, 1100));
    c.tick(at(t0, 1350));
    let (b, a) = hover(&c, Some(1)).expect("arriving");
    assert!(b == 1 && near(a, 0.5), "the new one arrives: {b} {a}");
}

#[test]
fn hover_fill_left_during_its_arrival_fades_from_there() {
    let t0 = Instant::now();
    let mut c = Clock::default();
    c.observe(obs(0, Some(0), Input::Pointer));
    c.tick(t0);
    c.tick(at(t0, 250));
    c.observe(obs(0, None, Input::Pointer));
    let t1 = at(t0, 300);
    c.tick(t1);
    c.tick(t1 + Duration::from_millis(2109));
    assert!(near(hover(&c, None).expect("held").1, 0.5), "held at 0.5");
    c.tick(t1 + Duration::from_millis(2305));
    assert!(
        near(hover(&c, None).expect("fading").1, 0.25),
        "half of 0.5"
    );
    // Left before its first frame: nothing to fade.
    let mut c = Clock::default();
    c.observe(obs(0, Some(0), Input::Pointer));
    c.observe(obs(0, None, Input::Pointer));
    assert_eq!(hover(&c, None), None);
    assert!(!c.animating(), "nothing shown, nothing ticks");
}

#[test]
fn hover_fill_of_a_deleted_band_or_under_the_range_list_goes_at_once() {
    let t0 = Instant::now();
    let mut c = left_after_full(t0);
    let mut gone = obs(0, None, Input::Other);
    gone.used = 0b110;
    c.observe(gone);
    assert_eq!(hover(&c, None), None, "deleted: at once");
    let mut c = Clock::default();
    c.observe(obs(0, Some(0), Input::Pointer));
    c.tick(t0);
    c.tick(at(t0, 450));
    let mut open = obs(0, Some(0), Input::Other);
    open.range_open = true;
    c.observe(open);
    assert_eq!(hover(&c, None), None, "the range list: at once");
    assert!(!c.animating());
}

#[test]
fn hover_fill_of_a_band_deselected_while_pointed_at_stays() {
    let t0 = Instant::now();
    let mut c = Clock::default();
    c.observe(obs(1, Some(0), Input::Pointer));
    c.tick(t0);
    c.tick(at(t0, 450));
    c.observe(obs(0, Some(0), DESELECT));
    let t1 = at(t0, 500);
    c.tick(t1);
    c.tick(t1 + Duration::from_millis(189));
    assert_eq!(hover(&c, Some(0)), Some((0, 1.0)), "the layer stays");
    assert!(
        near(c.fades().mark, 0.5),
        "the selected fill fades with the mark"
    );
    // The summed fill's fade runs unseen; it is reported at what it has reached.
    c.tick(t1 + Duration::from_millis(1400));
    assert!(near(c.fills(Some(0)).sum, 0.5));
}

#[test]
fn a_hover_the_clock_has_not_observed_is_drawn_at_once() {
    let c = Clock::default();
    assert_eq!(hover(&c, Some(2)), Some((2, 1.0)));
    let t0 = Instant::now();
    let mut c = Clock::default();
    c.observe(obs(0, Some(0), Input::Pointer));
    c.tick(t0);
    c.tick(at(t0, 450));
    assert_eq!(hover(&c, None), None, "a hover dropped without an update");
}

const AWAY: Input = Input::Zone(Zone::Away);

/// Band 1 selected, the pointer goes away (out of the window, or onto the top bar), then the
/// display's leave.
fn away() -> Clock {
    let mut c = Clock::default();
    c.observe(obs(1, None, Input::Pointer));
    c.observe(obs(1, None, AWAY));
    c.observe(obs(1, None, Input::Leave));
    c
}

#[test]
fn idle_form_after_the_pointer_left() {
    let t0 = Instant::now();
    let mut c = away();
    assert!(c.animating(), "the wait ticks");
    for (ms, want) in [(0, 0.0), (2049, 0.0), (2800, 0.5), (3549, 1499.0 / 1500.0)] {
        c.tick(at(t0, ms));
        let idle = c.fades().idle;
        assert!(near(idle, want), "{ms} ms: idle {idle} want {want}");
        assert!(c.animating(), "{ms} ms");
    }
    c.tick(at(t0, 3550));
    assert_eq!(c.fades().idle, 1.0, "3550 ms: the idle form");
    assert!(!c.animating(), "the idle form: at rest");
    c.observe(obs(1, None, Input::Zone(Zone::On)));
    assert_eq!(
        c.fades().idle,
        0.0,
        "back on the display: the selected form at once"
    );
    assert!(!c.animating());
}

#[test]
fn idle_only_after_a_leave_with_no_button_held() {
    let t0 = Instant::now();
    let mut c = Clock::default();
    c.observe(obs(1, None, Input::Pointer));
    c.observe(obs(1, None, Input::LeftPress));
    c.observe(obs(1, None, AWAY));
    c.observe(obs(1, None, Input::LeaveHeld));
    c.observe(obs(1, None, Input::Pointer));
    c.tick(t0);
    c.tick(at(t0, 3550));
    assert_eq!(
        c.fades().idle,
        0.0,
        "away with a press held: a drag goes on"
    );
    assert!(!c.animating());
    // Back on the display during the wait ends it.
    let mut c = away();
    c.tick(t0);
    c.tick(at(t0, 2000));
    c.observe(obs(1, None, Input::Zone(Zone::On)));
    c.tick(at(t0, 2800));
    assert_eq!(c.fades().idle, 0.0, "back inside during the wait");
    assert!(!c.animating());
    // Nothing selected: nothing to settle, no frames.
    let mut c = Clock::default();
    c.observe(obs(0, None, AWAY));
    assert!(!c.animating(), "nothing selected");
}

#[test]
fn at_rest_nothing_ticks() {
    let t0 = Instant::now();
    let mut c = Clock::default();
    assert!(!c.animating());
    assert_eq!(c.fades(), Fades::default());
    assert_eq!(
        c.fills(None),
        Fills {
            hover: HoverFill::Shown(None),
            sum: 1.0
        }
    );
    c.observe(obs(1, None, Input::Pointer));
    c.tick(t0);
    assert!(!c.animating(), "selected, pointer in: at rest");
}

#[test]
fn settle_ends_every_fill_fade_and_the_idle_wait() {
    let t0 = Instant::now();
    let mut c = deselected();
    c.observe(obs(0, Some(1), AWAY));
    c.tick(t0);
    c.settle();
    assert_eq!(c.fades(), Fades::default());
    assert_eq!(c.fills(Some(1)).sum, 1.0);
    assert_eq!(hover(&c, Some(1)), Some((1, 1.0)));
    assert!(!c.animating());
}

/// Where the events of [`input_of_the_display_events`] happen (any display point).
const AT: Point = Point::new(10.0, 10.0);

#[test]
fn input_of_the_display_events() {
    let pos = AT;
    let mods = Modifiers::default();
    let deselect = Mode::BackgroundPress {
        origin: pos,
        mods,
        click: BackgroundClick::Deselect,
    };
    let create = Mode::BackgroundPress {
        origin: pos,
        mods,
        click: BackgroundClick::Create { select: false },
    };
    let release = |button| InputEvent::Release { button, pos, mods };
    let press = |button| InputEvent::Press {
        button,
        pos,
        mods,
        clicks: 1,
        t_ms: 0,
    };
    let cases = [
        (release(Button::Left), &deselect, DESELECT),
        (
            release(Button::Left),
            &create,
            Input::LeftRelease { deselect: false },
        ),
        (
            release(Button::Left),
            &Mode::Idle,
            Input::LeftRelease { deselect: false },
        ),
        (release(Button::Right), &deselect, Input::Pointer),
        (press(Button::Left), &Mode::Idle, Input::LeftPress),
        (press(Button::Right), &Mode::Idle, Input::RightPress),
        (InputEvent::Leave, &Mode::Idle, Input::Leave),
        (InputEvent::LeaveHeld, &Mode::Idle, Input::LeaveHeld),
        (
            InputEvent::Move { pos, mods, t_ms: 0 },
            &Mode::Idle,
            Input::Move,
        ),
    ];
    for (event, mode, want) in cases {
        assert_eq!(Input::of(event, mode), want, "{event:?} after {mode:?}");
    }
}

/// The idle form's "away" is the pointer outside the window or over the top bar only: the
/// display's leave (onto the band controls, the hover box, a menu, a drawer, the bottom strip)
/// starts no wait, and nor does the pointer back on the display.
#[test]
fn a_display_leave_alone_starts_no_idle_wait() {
    let t0 = Instant::now();
    let mut c = Clock::default();
    c.observe(obs(1, None, Input::Pointer));
    c.observe(obs(1, None, Input::Leave));
    assert!(!c.animating(), "the leave alone: no wait");
    c.tick(t0);
    c.tick(at(t0, 3550));
    assert_eq!(
        c.fades().idle,
        0.0,
        "3550 ms after the leave: still the selected form"
    );
    c.observe(obs(1, None, Input::Zone(Zone::On)));
    c.tick(at(t0, 7100));
    assert_eq!(c.fades().idle, 0.0, "on the display");
}

/// A dot drag released away (the pointer left the window with the button held): the wait
/// starts from the release — idle 0 at 2049 ms, 0.5 at 2800 ms after its first frame.
#[test]
fn a_drag_released_away_starts_the_wait_at_the_release() {
    let t0 = Instant::now();
    let mut c = Clock::default();
    c.observe(obs(1, None, Input::Pointer));
    c.observe(obs(1, None, Input::LeftPress));
    c.observe(obs(1, None, Input::LeaveHeld));
    c.observe(obs(1, None, AWAY));
    c.observe(obs(1, None, Input::Pointer));
    assert!(!c.animating(), "held: no wait");
    c.observe(obs(1, None, Input::LeftRelease { deselect: false }));
    assert!(c.animating(), "the release away starts the wait");
    for (ms, want) in [(0, 0.0), (2049, 0.0), (2800, 0.5)] {
        c.tick(at(t0, ms));
        let idle = c.fades().idle;
        assert!(near(idle, want), "{ms} ms: idle {idle} want {want}");
    }
}

/// A band created under the pointer selected (a curve drag, a double-click; the update that
/// made it names it hovered): its fill full at once, no wait and no rise.
#[test]
fn a_band_created_under_the_pointer_shows_its_fill_at_once() {
    let mut c = Clock::default();
    let o = |selected: u32, used: u32, hover: Option<usize>, input: Input| Observed {
        selected,
        used,
        hover,
        range_open: false,
        covered: false,
        zone: Zone::On,
        input,
    };
    c.observe(o(0, 0b1, None, Input::Pointer));
    c.observe(o(0b10, 0b11, Some(1), Input::Move));
    assert_eq!(
        hover(&c, Some(1)),
        Some((1, 1.0)),
        "full in the creating update"
    );
    assert!(!c.animating(), "no arrival runs");
    // An existing band reached later arrives as ever.
    c.observe(o(0, 0b11, Some(0), Input::Move));
    assert_eq!(hover(&c, Some(0)), None, "an existing band: 0 until 50 ms");
}

/// A band a single click created, unselected, under the pointer: no hover fill and the summed
/// fill full while the pointer stays (a key, a frame); the first move on it starts the arrival:
/// 0 until 50 ms after its first frame, 0.5 at 250 ms, full at 450 ms. Left without a move: no
/// fill and nothing to fade.
#[test]
fn a_band_a_single_click_created_waits_for_the_first_move() {
    let t0 = Instant::now();
    let o = |used: u32, hover: Option<usize>, input: Input| Observed {
        selected: 0,
        used,
        hover,
        range_open: false,
        covered: false,
        zone: Zone::On,
        input,
    };
    let mut c = Clock::default();
    c.observe(o(0b1, None, Input::Move));
    c.observe(o(0b11, Some(1), Input::LeftRelease { deselect: false }));
    c.observe(o(0b11, Some(1), Input::Other));
    c.tick(t0);
    c.tick(at(t0, 1000));
    assert_eq!(hover(&c, Some(1)), None, "no hover fill while still");
    assert_eq!(c.fills(Some(1)).sum, 1.0, "the summed fill stays");
    assert!(!c.animating(), "nothing ticks while still");
    c.observe(o(0b11, Some(1), Input::Move));
    assert!(c.animating(), "the first move starts the arrival");
    let t1 = at(t0, 2000);
    for (ms, want) in [(0, 0.0), (50, 0.0), (250, 0.5), (450, 1.0)] {
        c.tick(t1 + Duration::from_millis(ms));
        let got = hover(&c, Some(1)).map_or(0.0, |(_, a)| a);
        assert!(near(got, want), "{ms} ms: {got} want {want}");
    }
    let mut c = Clock::default();
    c.observe(o(0b1, None, Input::Move));
    c.observe(o(0b11, Some(1), Input::LeftRelease { deselect: false }));
    c.observe(o(0b11, None, Input::Move));
    assert_eq!(hover(&c, None), None, "moved off it: nothing");
    assert!(!c.animating(), "nothing to fade");
}

/// A double-click with nothing selected: its first click creates the band unselected (no fill),
/// its second press selects it: the fill shows at once, full — with the band named hovered, and
/// with the press naming no hover (held then as after any hover: full until 2109 ms).
#[test]
fn a_double_click_creation_shows_the_fill_at_its_second_press() {
    let t0 = Instant::now();
    for on_press in [Some(1), None] {
        let o = |selected: u32, hover: Option<usize>, input: Input| Observed {
            selected,
            used: 0b11,
            hover,
            range_open: false,
            covered: false,
            zone: Zone::On,
            input,
        };
        let mut c = Clock::default();
        c.observe(Observed {
            used: 0b1,
            ..o(0, None, Input::Move)
        });
        c.observe(o(0, Some(1), Input::LeftRelease { deselect: false }));
        assert_eq!(hover(&c, Some(1)), None, "the first click: none yet");
        c.observe(o(0b10, on_press, Input::LeftPress));
        let want = Some((1, 1.0));
        assert_eq!(
            hover(&c, on_press),
            want,
            "{on_press:?}: the second press: full"
        );
        c.tick(t0);
        c.tick(at(t0, 2109));
        assert_eq!(hover(&c, on_press), want, "{on_press:?}: still full");
    }
}

/// An open menu or list counts as on the display: away under it starts no wait, however long;
/// at its close the zone is the one the window's root saw then ([`Observed::zone`]): on the
/// display — no wait; away — the wait starts from the close (0.5 at 2800 ms after it).
#[test]
fn an_open_menu_counts_as_on_the_display() {
    let t0 = Instant::now();
    for zone in [Zone::On, Zone::Away] {
        let covered = |input: Input| Observed {
            covered: true,
            ..obs(1, None, input)
        };
        let mut c = Clock::default();
        c.observe(covered(Input::RightPress));
        c.observe(covered(AWAY));
        c.observe(covered(Input::Leave));
        c.tick(t0);
        c.tick(at(t0, 4000));
        assert_eq!(c.fades().idle, 0.0, "a menu open: no wait");
        assert!(!c.animating(), "nothing ticks under the menu");
        c.observe(Observed {
            zone,
            ..obs(1, None, Input::Other)
        });
        assert_eq!(c.animating(), zone == Zone::Away, "closed {zone:?}");
        let t1 = at(t0, 5000);
        let want = if zone == Zone::Away { 0.5 } else { 0.0 };
        for (ms, want) in [(0, 0.0), (2049, 0.0), (2800, want)] {
            c.tick(t1 + Duration::from_millis(ms));
            let idle = c.fades().idle;
            assert!(
                near(idle, want),
                "{zone:?} {ms} ms: idle {idle} want {want}"
            );
        }
    }
}

/// A selection that comes with no pointer event (Ctrl+A, Redo) takes the zone the window's root
/// last saw ([`Observed::zone`]), whatever the clock was told before: on the display — no wait;
/// away — the wait starts from the selection, whatever frames ran before.
#[test]
fn a_selection_by_key_takes_the_zone_last_seen() {
    let t0 = Instant::now();
    let seen = |selected: u32, zone: Zone| Observed {
        zone,
        ..obs(selected, None, Input::Other)
    };
    let mut c = Clock::default();
    c.observe(obs(0, None, AWAY));
    c.observe(seen(1, Zone::On));
    c.tick(t0);
    c.tick(at(t0, 4000));
    assert_eq!(c.fades().idle, 0.0, "on the display: no wait");
    assert!(!c.animating());
    let mut c = Clock::default();
    c.observe(obs(0, None, AWAY));
    c.tick(t0);
    c.tick(at(t0, 5000));
    c.observe(seen(1, Zone::Away));
    assert_eq!(c.fades().idle, 0.0, "the selected form first");
    assert!(c.animating(), "away: the wait ticks");
    let t1 = at(t0, 6000);
    for (ms, want) in [(0, 0.0), (2049, 0.0), (2800, 0.5)] {
        c.tick(t1 + Duration::from_millis(ms));
        let idle = c.fades().idle;
        assert!(near(idle, want), "{ms} ms: idle {idle} want {want}");
    }
}
