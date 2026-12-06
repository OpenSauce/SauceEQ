//! The arrow keys through `SauceApp::update` (issue #29): the steps on every selected
//! band, gainless shapes, the clamps, a hold as one host gesture and one undo state, taps as
//! separate states, an X11 release / press pair inside a hold, and what ends a hold. Messages
//! as the display delivers them (`graph`: `Message::Arrow`, each at its instant).

use std::sync::Arc;
use std::time::{Duration, Instant};

use sauceeq_dsp::band::{BandId, BandParams, Shape};

use super::{Message, SauceApp, arrow_hold_end};
use crate::backend::{BandParam, Call, EqSnapshot, MockBackend, ParamBackend, ParamId};
use crate::keys::{Arrow, ArrowEvent, KeyCommand, Nudge};

fn b(i: usize) -> BandId {
    BandId::new(u8::try_from(i).expect("a band index")).expect("id")
}

/// The app on a mock holding a band per `(shape, Hz, dB)`, bands 0, 1, …, with `selected` chosen.
fn app_with(bands: &[(Shape, f64, f64)], selected: &[usize]) -> (SauceApp, MockBackend) {
    let mut snapshot = EqSnapshot::default();
    for (slot, &(shape, freq_hz, gain_db)) in snapshot.bands.iter_mut().zip(bands) {
        slot.used = true;
        slot.params = BandParams {
            shape,
            freq_hz,
            gain_db,
            ..BandParams::default()
        };
    }
    let mock = MockBackend::new(snapshot);
    let mut app = SauceApp::new(Arc::new(mock.clone()));
    for &i in selected {
        app.state_mut().toggle_select(b(i));
    }
    (app, mock)
}

/// A clock: `ms(n)` is `n` ms after a fixed start.
fn clock() -> impl Fn(u64) -> Instant {
    let t0 = Instant::now();
    move |n| t0 + Duration::from_millis(n)
}

fn press(app: &mut SauceApp, arrow: Arrow, fine: bool, repeat: bool, at: Instant) {
    let nudge = Nudge { arrow, fine };
    app.update(Message::Arrow(ArrowEvent::Press { nudge, repeat, at }));
}

fn release(app: &mut SauceApp, arrow: Arrow, at: Instant) {
    app.update(Message::Arrow(ArrowEvent::Release { arrow, at }));
}

/// A tap: press, release, and the frame tick 25 ms later that ends the hold.
fn tap(app: &mut SauceApp, arrow: Arrow, fine: bool, at: Instant) {
    press(app, arrow, fine, false, at);
    release(app, arrow, at);
    app.update(Message::Tick(at + Duration::from_millis(25)));
}

fn gain(app: &SauceApp, i: usize) -> f64 {
    app.state().snapshot.band(b(i)).params.gain_db
}

fn freq(app: &SauceApp, i: usize) -> f64 {
    app.state().snapshot.band(b(i)).params.freq_hz
}

fn depth(app: &SauceApp) -> usize {
    app.state().undo.past.len()
}

fn near(got: f64, want: f64) -> bool {
    (got - want).abs() < 0.005
}

/// How many times `p` was begun and ended on the host.
fn brackets(mock: &MockBackend, p: ParamId) -> (usize, usize) {
    let calls = mock.calls();
    let begun = calls.iter().filter(|c| **c == Call::Begin(p)).count();
    let ended = calls.iter().filter(|c| **c == Call::End(p)).count();
    (begun, ended)
}

fn gain_of(i: usize) -> ParamId {
    ParamId::Band(b(i), BandParam::Gain)
}

/// Every selected band takes the step, an unselected one nothing: Up 0 → 1 and 3 → 4 dB, Right
/// 1 kHz → 1059.46 Hz and 2 kHz → 2118.93 Hz, Down and Left back; Shift: 0 → 0.1 dB, 1 kHz →
/// 1005.79 Hz. One undo state per tap; every host change bracketed.
#[test]
fn arrows_step_every_selected_band() {
    let ms = clock();
    let bands = [
        (Shape::Bell, 1000.0, 0.0),
        (Shape::Bell, 2000.0, 3.0),
        (Shape::Bell, 500.0, 0.0),
    ];
    let (mut app, mock) = app_with(&bands, &[0, 1]);
    tap(&mut app, Arrow::Up, false, ms(0));
    assert!(near(gain(&app, 0), 1.0) && near(gain(&app, 1), 4.0));
    assert!(near(gain(&app, 2), 0.0), "unselected");
    tap(&mut app, Arrow::Right, false, ms(100));
    assert!(near(freq(&app, 0), 1059.46), "{}", freq(&app, 0));
    assert!(near(freq(&app, 1), 2118.93), "{}", freq(&app, 1));
    assert!(near(freq(&app, 2), 500.0), "unselected");
    tap(&mut app, Arrow::Down, false, ms(200));
    tap(&mut app, Arrow::Left, false, ms(300));
    assert!(near(gain(&app, 0), 0.0) && near(gain(&app, 1), 3.0));
    assert!(near(freq(&app, 0), 1000.0) && near(freq(&app, 1), 2000.0));
    assert_eq!(depth(&app), 4, "a state per tap");
    mock.assert_bracketed();

    let (mut app, mock) = app_with(&bands, &[0]);
    tap(&mut app, Arrow::Up, true, ms(0));
    tap(&mut app, Arrow::Right, true, ms(100));
    assert!(near(gain(&app, 0), 0.1), "{}", gain(&app, 0));
    assert!(near(freq(&app, 0), 1005.79), "{}", freq(&app, 0));
    assert!(near(gain(&app, 1), 3.0), "unselected");
    mock.assert_bracketed();
}

/// Up / Down move only the selected bands that have a gain, and only their gains are begun; a
/// selection of gainless bands takes no Up at all (no host call, no state, no hold), but Right
/// moves it.
#[test]
fn gainless_bands_take_no_gain_step() {
    let ms = clock();
    let bands = [(Shape::LowCut, 100.0, 0.0), (Shape::Bell, 1000.0, 0.0)];
    let (mut app, mock) = app_with(&bands, &[0, 1]);
    tap(&mut app, Arrow::Up, false, ms(0));
    assert!(near(gain(&app, 1), 1.0));
    assert_eq!(gain(&app, 0), 0.0);
    assert_eq!(brackets(&mock, gain_of(0)), (0, 0), "the cut's gain");
    assert_eq!(brackets(&mock, gain_of(1)), (1, 1));

    let (mut app, mock) = app_with(&bands, &[0]);
    press(&mut app, Arrow::Up, false, false, ms(0));
    assert!(mock.calls().is_empty() && depth(&app) == 0);
    assert!(!app.arrows.active(), "no hold");
    release(&mut app, Arrow::Up, ms(10));
    tap(&mut app, Arrow::Right, false, ms(100));
    assert!(near(freq(&app, 0), 105.95), "{}", freq(&app, 0));
}

/// The clamps through the app: +29.5 dB Up → +30, then a repeat stays at +30 (it sets nothing);
/// 29 kHz Right → 30 kHz.
#[test]
fn steps_clamp_through_the_app() {
    let ms = clock();
    let (mut app, _mock) = app_with(&[(Shape::Bell, 29_000.0, 29.5)], &[0]);
    press(&mut app, Arrow::Up, false, false, ms(0));
    assert!(near(gain(&app, 0), 30.0));
    press(&mut app, Arrow::Up, false, true, ms(30));
    assert!(near(gain(&app, 0), 30.0));
    release(&mut app, Arrow::Up, ms(40));
    app.update(Message::Tick(ms(70)));
    tap(&mut app, Arrow::Right, false, ms(100));
    assert!(near(freq(&app, 0), 30_000.0));
}

/// A hold of 6 presses — the first, then 5 X11 release / press pairs at one instant, a tick inside
/// the pair window between them — is one host gesture (one begin, one end, after the last release's
/// window) and one undo state; Undo takes all 6 dB back.
#[test]
fn a_hold_is_one_gesture_and_one_undo_state() {
    let ms = clock();
    let (mut app, mock) = app_with(&[(Shape::Bell, 1000.0, 0.0)], &[0]);
    press(&mut app, Arrow::Up, false, false, ms(0));
    for n in 1..=5 {
        let t = ms(30 * n);
        release(&mut app, Arrow::Up, t);
        app.update(Message::Tick(t));
        press(&mut app, Arrow::Up, false, true, t);
        app.update(Message::Tick(t + Duration::from_millis(15)));
    }
    assert!(near(gain(&app, 0), 6.0), "{}", gain(&app, 0));
    assert_eq!(brackets(&mock, gain_of(0)), (1, 0), "still open");
    release(&mut app, Arrow::Up, ms(200));
    app.update(Message::Tick(ms(220)));
    assert_eq!(brackets(&mock, gain_of(0)), (1, 0), "20 ms: held back");
    app.update(Message::Tick(ms(221)));
    assert_eq!(brackets(&mock, gain_of(0)), (1, 1), "ended");
    assert_eq!(depth(&app), 1);
    mock.assert_bracketed();
    app.update(Message::Key(KeyCommand::Undo));
    assert!(near(gain(&app, 0), 0.0), "{}", gain(&app, 0));
}

/// Taps are separate states and gestures — also a fresh press while the last release is still
/// held back (no tick yet); a repeat after the hold ended steps nothing.
#[test]
fn taps_are_separate_steps() {
    let ms = clock();
    let (mut app, mock) = app_with(&[(Shape::Bell, 1000.0, 0.0)], &[0]);
    for n in 0..3 {
        tap(&mut app, Arrow::Up, false, ms(100 * n));
    }
    assert_eq!(brackets(&mock, gain_of(0)), (3, 3));
    assert_eq!(depth(&app), 3);
    press(&mut app, Arrow::Up, false, false, ms(400));
    release(&mut app, Arrow::Up, ms(450));
    press(&mut app, Arrow::Up, false, false, ms(480));
    assert_eq!(
        brackets(&mock, gain_of(0)),
        (5, 4),
        "the first ended, the second open"
    );
    release(&mut app, Arrow::Up, ms(500));
    app.update(Message::Tick(ms(530)));
    assert_eq!(depth(&app), 5);
    press(&mut app, Arrow::Up, false, true, ms(540));
    assert!(near(gain(&app, 0), 5.0), "{}", gain(&app, 0));
    mock.assert_bracketed();
}

/// Shift pressed during a hold makes the next repeats fine steps in the same gesture.
#[test]
fn shift_during_a_hold_steps_finely_in_the_same_gesture() {
    let ms = clock();
    let (mut app, mock) = app_with(&[(Shape::Bell, 1000.0, 0.0)], &[0]);
    press(&mut app, Arrow::Up, false, false, ms(0));
    press(&mut app, Arrow::Up, true, true, ms(30));
    press(&mut app, Arrow::Up, true, true, ms(60));
    assert!(near(gain(&app, 0), 1.2), "{}", gain(&app, 0));
    release(&mut app, Arrow::Up, ms(90));
    app.update(Message::Tick(ms(120)));
    assert_eq!(brackets(&mock, gain_of(0)), (1, 1));
    assert_eq!(depth(&app), 1);
}

/// The focus loss and a mouse press (`End`, from the subscription) end a hold at once: its
/// gesture ends, its state stays, and the repeats that follow step nothing. Another shortcut
/// ends it before it acts: Ctrl+A, which opens no gesture of its own, ends it before any release.
/// The subscription's mapping gives `End` for a press and the focus loss only.
#[test]
fn focus_loss_a_mouse_press_and_a_shortcut_end_the_hold() {
    use iced::event::Status;
    use iced::{Event, mouse, window};
    let ms = clock();
    let (mut app, mock) = app_with(&[(Shape::Bell, 1000.0, 0.0)], &[0]);
    press(&mut app, Arrow::Up, false, false, ms(0));
    press(&mut app, Arrow::Up, false, true, ms(30));
    app.update(Message::Arrow(ArrowEvent::End));
    assert_eq!(brackets(&mock, gain_of(0)), (1, 1));
    press(&mut app, Arrow::Up, false, true, ms(60));
    assert!(near(gain(&app, 0), 2.0), "{}", gain(&app, 0));
    assert_eq!(depth(&app), 1);
    assert!(!app.arrows.active());

    press(&mut app, Arrow::Up, false, false, ms(100));
    press(&mut app, Arrow::Up, false, true, ms(130));
    app.update(Message::Key(KeyCommand::SelectAll));
    assert_eq!(brackets(&mock, gain_of(0)), (2, 2), "Ctrl+A ended the hold");
    assert!(!app.arrows.active());
    press(&mut app, Arrow::Up, false, true, ms(160));
    assert!(near(gain(&app, 0), 4.0), "a repeat after the end");
    assert_eq!(depth(&app), 2);
    mock.assert_bracketed();

    let id = window::Id::unique();
    let end = Some(Message::Arrow(ArrowEvent::End));
    let pressed = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right));
    assert_eq!(arrow_hold_end(pressed, Status::Captured, id), end);
    let lost = Event::Window(window::Event::Unfocused);
    assert_eq!(arrow_hold_end(lost, Status::Ignored, id), end);
    let back = Event::Window(window::Event::Focused);
    assert_eq!(arrow_hold_end(back, Status::Ignored, id), None);
}

/// A held release keeps the frame ticks coming (`animating`) until it is due.
#[test]
fn a_held_back_release_animates() {
    let ms = clock();
    let (mut app, _mock) = app_with(&[(Shape::Bell, 1000.0, 0.0)], &[0]);
    press(&mut app, Arrow::Up, false, false, ms(0));
    assert!(!app.animating());
    release(&mut app, Arrow::Up, ms(10));
    assert!(app.animating());
    app.update(Message::Tick(ms(31)));
    assert!(!app.animating() && !app.arrows.active());
}

/// With nothing selected the arrows do nothing; while another source's gesture is open (a knob
/// turn, here) a fresh press does nothing and leaves that gesture open.
#[test]
fn nothing_selected_or_another_gesture_open_does_nothing() {
    let ms = clock();
    let (mut app, mock) = app_with(&[(Shape::Bell, 1000.0, 0.0)], &[]);
    tap(&mut app, Arrow::Up, false, ms(0));
    assert!(mock.calls().is_empty() && depth(&app) == 0);

    let (mut app, mock) = app_with(&[(Shape::Bell, 1000.0, 0.0)], &[0]);
    let q = ParamId::Band(b(0), BandParam::Q);
    let begin = [super::Action::BeginGesture(vec![q])];
    let backend: Arc<dyn ParamBackend> = Arc::new(mock.clone());
    app.undo.apply(
        super::Owner::Panel,
        &begin,
        &mut app.state,
        backend.as_ref(),
    );
    tap(&mut app, Arrow::Up, false, ms(100));
    assert!(near(gain(&app, 0), 0.0));
    assert_eq!(
        mock.calls(),
        vec![Call::Begin(q)],
        "the knob's gesture alone"
    );
}

/// The app on one Bell at 1 kHz with `gain_db` and `q`, selected, Proportional Q `on`.
fn bell_with_gain_q(gain_db: f64, q: f64, on: bool) -> (SauceApp, MockBackend) {
    let mut snapshot = EqSnapshot::default();
    snapshot.bands[0].used = true;
    snapshot.bands[0].params = BandParams {
        shape: Shape::Bell,
        freq_hz: 1000.0,
        gain_db,
        q,
        ..BandParams::default()
    };
    let mock = MockBackend::new(snapshot);
    let mut app = SauceApp::new(Arc::new(mock.clone()));
    app.state_mut().select_only(b(0));
    app.state_mut().gain_q = on;
    (app, mock)
}

/// A hold of `n` Up presses (the first and `n - 1` repeats), released and ended by a tick.
fn hold_up(app: &mut SauceApp, n: u64, ms: &impl Fn(u64) -> Instant) {
    for i in 0..n {
        press(app, Arrow::Up, false, i > 0, ms(30 * i));
    }
    release(app, Arrow::Up, ms(30 * n));
    app.update(Message::Tick(ms(30 * n + 25)));
}

/// Proportional Q on: Up ×3 on a Bell at 0 dB, Q 1 moves the gain to +3 dB and Q to 1.0473 by the
/// gain → Q law (h + (|3 / 30|^1.3 − 0) / 8), Q begun and ended once with the gain, one undo state;
/// off, Q stays 1 and is never begun.
#[test]
fn proportional_q_couples_a_gain_hold() {
    let ms = clock();
    let q_of = |i: usize| ParamId::Band(b(i), BandParam::Q);
    let (mut app, mock) = bell_with_gain_q(0.0, 1.0, true);
    hold_up(&mut app, 3, &ms);
    let p = app.state().snapshot.band(b(0)).params;
    assert!(near(p.gain_db, 3.0), "{}", p.gain_db);
    assert!((p.q - 1.047_305).abs() < 1e-5, "{}", p.q);
    assert_eq!(brackets(&mock, q_of(0)), (1, 1));
    assert_eq!(brackets(&mock, gain_of(0)), (1, 1));
    assert_eq!(depth(&app), 1);
    mock.assert_bracketed();

    let (mut app, mock) = bell_with_gain_q(0.0, 1.0, false);
    hold_up(&mut app, 3, &ms);
    let p = app.state().snapshot.band(b(0)).params;
    assert!(near(p.gain_db, 3.0) && p.q == 1.0, "{p:?}");
    assert_eq!(brackets(&mock, q_of(0)), (0, 0));
}

/// The coupling counts from the hold's first press, not from step to step: from −3 dB at the
/// lowest Q (0.025), Up ×6 to +3 dB brings Q back to 0.025 (|−3| = |3|), where chaining each step
/// from the last would have lost the clamped way down and ended at 0.02618.
#[test]
fn proportional_q_counts_from_the_hold_s_first_press() {
    let ms = clock();
    let (mut app, _mock) = bell_with_gain_q(-3.0, 0.025, true);
    hold_up(&mut app, 6, &ms);
    let p = app.state().snapshot.band(b(0)).params;
    assert!(near(p.gain_db, 3.0), "{}", p.gain_db);
    assert!((p.q - 0.025).abs() < 1e-9, "{}", p.q);
}
