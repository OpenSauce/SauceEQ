//! Issue #37 through the whole app with real iced events: while a band's 🎧 is held on its
//! parameter box, dragging sideways sweeps the band's frequency (the dot drag's), with Ctrl its
//! Q instead; the release ends the solo, and the move is one undo step and one host gesture.
//!
//! The bands are `solo-bell-1k`'s (B1 Bell 1 kHz +6 dB Q 1, B2 Bell 200 Hz −4 dB, B3 High Shelf
//! 8 kHz +3 dB), nothing selected unless a test selects; the 🎧 cell comes from `param_display`'s
//! own layout ([`box_cell`] with [`SOLO`]). Every expected frequency is what a plain dot drag of
//! B1 by the same travel gives on the same rig ([`dot_drag`]), so no layout constant is copied.

use iced::keyboard::{self, Key, Modifiers, key, key::Code};
use sauceeq_dsp::band::BandId;

use super::context_menu::open;
use super::*;
use crate::graph::draw::Bands;
use crate::graph::draw::solo::Solo;
use crate::param_display::layout::{Cell, Item};

// ---- Helpers ----

/// The `solo-bell-1k` bands on the product rig.
fn bells() -> Rig {
    Rig::product_with(crate::scenes::solo_bell_1k_snapshot(false))
}

fn b1(rig: &Rig) -> BandId {
    rig.app.state().used_bands()[0]
}

fn params(rig: &Rig, b: BandId) -> BandParams {
    rig.app.state().snapshot.band(b).params
}

/// The shell's report of the held modifiers.
fn held(rig: &mut Rig, m: Modifiers) {
    rig.send_event(Event::Keyboard(keyboard::Event::ModifiersChanged(m)));
}

/// A press of Ctrl + the key printing `printed` at `at`, through the tree.
fn ctrl_key(rig: &mut Rig, printed: &str, at: Code) {
    let k = Key::Character(printed.into());
    rig.send_event(Event::Keyboard(keyboard::Event::KeyPressed {
        key: k.clone(),
        modified_key: k,
        physical_key: key::Physical::Code(at),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::COMMAND,
        text: None,
        repeat: false,
    }));
}

/// The pointer's pixel centre on `band`'s dot.
fn dot_at(rig: &Rig, band: &BandParams) -> (f32, f32) {
    let c = rig.centre(band);
    (c.0 as f32 + 0.5, c.1 as f32 + 0.5)
}

/// B1 hovered (the pointer on its dot, then on its box's 🎧): the 🎧 point.
fn on_headphones(rig: &mut Rig) -> (f32, f32) {
    let band = params(rig, b1(rig));
    let (x, y) = dot_at(rig, &band);
    rig.move_to(x, y);
    let (x, y) = box_cell(rig, &band, SOLO);
    rig.move_to(x, y);
    (x, y)
}

/// B1's 🎧 pressed with `m` held, the pointer moved by each offset from the press in turn
/// (not released). The 🎧 point.
fn hold_and_move(rig: &mut Rig, m: Modifiers, moves: &[(f32, f32)]) -> (f32, f32) {
    let (x, y) = on_headphones(rig);
    held(rig, m);
    rig.press();
    assert!(solo_of(rig, b1(rig)), "B1 soloed");
    for &(dx, dy) in moves {
        rig.move_to(x + dx, y + dy);
    }
    (x, y)
}

/// B1's frequency after a dot drag of `dx` px right with `m` held from the press, on a fresh
/// rig: the expected value of every sweep here.
fn dot_drag(dx: f32, m: Modifiers) -> f64 {
    let mut rig = bells();
    let id = b1(&rig);
    let (x, y) = dot_at(&rig, &params(&rig, id));
    rig.move_to(x, y);
    held(&mut rig, m);
    rig.press();
    rig.move_to(x + dx, y);
    rig.release();
    params(&rig, id).freq_hz
}

fn solo_of(rig: &Rig, b: BandId) -> bool {
    rig.app.state().snapshot.band(b).solo
}

/// The host calls on `b`'s parameters other than Solo.
fn band_calls(rig: &Rig, b: BandId) -> Vec<Call> {
    let ours = |p: &ParamId| matches!(p, ParamId::Band(x, bp) if *x == b && *bp != BandParam::Solo);
    (rig.mock.calls().into_iter())
        .filter(|c| match c {
            Call::Begin(p) | Call::Set(p, _) | Call::End(p) => ours(p),
            _ => false,
        })
        .collect()
}

/// The index of the first call `want` in the host's record.
fn index_of(rig: &Rig, want: &Call) -> usize {
    let calls = rig.mock.calls();
    (calls.iter().position(|c| c == want)).unwrap_or_else(|| panic!("{want:?} in {calls:?}"))
}

fn freq(b: BandId) -> ParamId {
    ParamId::Band(b, BandParam::Freq)
}

fn q_id(b: BandId) -> ParamId {
    ParamId::Band(b, BandParam::Q)
}

fn solo_id(b: BandId) -> ParamId {
    ParamId::Band(b, BandParam::Solo)
}

/// `calls` are one gesture per parameter: each `Begin` once, its `Set`s inside, one `End` after;
/// none left open, something began.
#[track_caller]
fn one_gesture(calls: &[Call]) {
    let mut open: Vec<ParamId> = Vec::new();
    let mut began: Vec<ParamId> = Vec::new();
    for c in calls {
        match c {
            Call::Begin(p) => {
                assert!(!began.contains(p), "{p:?} begun twice: {calls:?}");
                began.push(*p);
                open.push(*p);
            }
            Call::Set(p, _) => assert!(open.contains(p), "{p:?} set outside: {calls:?}"),
            Call::End(p) => {
                let at = open.iter().position(|q| q == p);
                open.remove(at.unwrap_or_else(|| panic!("{p:?} ended unbegun: {calls:?}")));
            }
            _ => {}
        }
    }
    assert!(!began.is_empty(), "a gesture began: {calls:?}");
    assert!(open.is_empty(), "left open {open:?}: {calls:?}");
}

/// Ctrl (the command key) held.
const CTRL: Modifiers = Modifiers::COMMAND;

/// The Ctrl dot drag's Q after 20 px up from Q 1 (the VERIFIED Ctrl trace,
/// `graph::interaction::drag::on_move`).
const Q_20_UP: f64 = 0.478_176;

// ---- Frequency ----

/// Hold 🎧, 30 px right → B1's frequency is the plain dot drag's 30 px right, to 1e-9 relative;
/// gain and Q unchanged; 30 px left the mirror; Shift held from the press the Shift dot drag's.
#[test]
fn a_sweep_moves_the_frequency_as_a_dot_drag() {
    for (dx, m) in [
        (30.0, Modifiers::empty()),
        (-30.0, Modifiers::empty()),
        (30.0, Modifiers::SHIFT),
    ] {
        let want = dot_drag(dx, m);
        assert!((want - 1000.0).abs() > 1.0, "the dot drag moved: {want}");
        let mut rig = bells();
        hold_and_move(&mut rig, m, &[(dx, 0.0)]);
        let p = params(&rig, b1(&rig));
        assert!(
            (p.freq_hz / want - 1.0).abs() < 1e-9,
            "{dx} {m:?}: {} Hz, the dot drag's {want} Hz",
            p.freq_hz
        );
        assert_eq!((p.gain_db, p.q), (6.0, 1.0), "{dx} {m:?}");
        rig.release();
        assert!(!solo_of(&rig, b1(&rig)), "released");
    }
}

/// 3 px right, released → no host call on B1's parameters, no undo state (the threshold).
#[test]
fn three_px_then_nothing() {
    let mut rig = bells();
    rig.mock.clear_calls();
    hold_and_move(&mut rig, Modifiers::empty(), &[(3.0, 0.0)]);
    rig.release();
    let id = b1(&rig);
    assert_eq!(band_calls(&rig, id), [], "no call");
    assert_eq!(params(&rig, id).freq_hz, 1000.0);
    assert_eq!(undo_depth(&rig), 0, "no undo state");
}

/// 30 px up, released → frequency, gain and Q unchanged, no Begin / Set on any of B1's
/// parameters, no undo state.
#[test]
fn vertical_travel_alone_changes_nothing() {
    let mut rig = bells();
    rig.mock.clear_calls();
    hold_and_move(&mut rig, Modifiers::empty(), &[(0.0, -15.0), (0.0, -30.0)]);
    rig.release();
    let id = b1(&rig);
    let p = params(&rig, id);
    assert_eq!((p.freq_hz, p.gain_db, p.q), (1000.0, 6.0, 1.0));
    assert_eq!(band_calls(&rig, id), [], "no call");
    assert_eq!(undo_depth(&rig), 0, "no undo state");
}

// ---- Ctrl ----

/// Ctrl held, 20 px up → Q 0.478176, frequency and gain unchanged; 20 px right with Ctrl →
/// nothing changes.
#[test]
fn ctrl_sweeps_the_q_only() {
    let mut rig = bells();
    hold_and_move(&mut rig, CTRL, &[(0.0, -10.0), (0.0, -20.0)]);
    let p = params(&rig, b1(&rig));
    assert!((p.q - Q_20_UP).abs() < 1e-5, "{p:?}");
    assert_eq!((p.freq_hz, p.gain_db), (1000.0, 6.0));
    rig.release();

    let mut rig = bells();
    rig.mock.clear_calls();
    hold_and_move(&mut rig, CTRL, &[(10.0, 0.0), (20.0, 0.0)]);
    let p = params(&rig, b1(&rig));
    assert_eq!((p.freq_hz, p.gain_db, p.q), (1000.0, 6.0, 1.0));
    rig.release();
    assert_eq!(band_calls(&rig, b1(&rig)), [], "no call");
    assert_eq!(undo_depth(&rig), 0);
}

/// Ctrl pressed after 30 px right, then 20 px up → the frequency stays at the 30 px value, Q
/// 0.478176; Ctrl released, 30 px more right → Q stays, the frequency moves on from where it
/// was by those 30 px only (the first move after the change, no jump). One gesture on both
/// parameters (the Solo's own beside it), one undo state; Undo restores 1 kHz / Q 1, solo off.
#[test]
fn a_ctrl_change_rebases_with_no_jump() {
    let f30 = dot_drag(30.0, Modifiers::empty());
    let mut rig = bells();
    let id = b1(&rig);
    rig.mock.clear_calls();
    let (x, y) = hold_and_move(&mut rig, Modifiers::empty(), &[(30.0, 0.0)]);
    assert!((params(&rig, id).freq_hz / f30 - 1.0).abs() < 1e-9);
    held(&mut rig, CTRL);
    rig.move_to(x + 30.0, y - 10.0);
    rig.move_to(x + 30.0, y - 20.0);
    let p = params(&rig, id);
    assert!(
        (p.freq_hz / f30 - 1.0).abs() < 1e-9,
        "frequency kept: {p:?}"
    );
    assert!((p.q - Q_20_UP).abs() < 1e-5, "{p:?}");
    held(&mut rig, Modifiers::empty());
    rig.move_to(x + 60.0, y - 20.0);
    let p = params(&rig, id);
    assert!((p.q - Q_20_UP).abs() < 1e-5, "Q kept: {p:?}");
    let want = f30 * (f30 / 1000.0);
    assert!(
        (p.freq_hz / want - 1.0).abs() < 1e-9,
        "{} Hz, {want}",
        p.freq_hz
    );
    assert_eq!(p.gain_db, 6.0);
    rig.release();

    let calls = band_calls(&rig, id);
    one_gesture(&calls);
    let begun = |p| calls.contains(&Call::Begin(p));
    assert!(begun(freq(id)) && begun(q_id(id)), "{calls:?}");
    rig.mock.assert_bracketed();
    let s = solo_id(id);
    assert!(index_of(&rig, &Call::End(freq(id))) < index_of(&rig, &Call::End(s)));
    assert_eq!(undo_depth(&rig), 1, "one undo state");
    ctrl_key(&mut rig, "z", Code::KeyZ);
    let p = params(&rig, id);
    assert_eq!((p.freq_hz, p.gain_db, p.q), (1000.0, 6.0, 1.0), "undone");
    assert!(!solo_of(&rig, id), "solo stays off");
}

// ---- One gesture, one undo state ----

/// A plain sweep: the host calls on B1's parameters are Begin(freq), Set*, End(freq) (the
/// Solo parameter's own begin / end beside them, ending after it), one undo state; Undo restores
/// 1 kHz and solo stays off.
#[test]
fn a_sweep_is_one_gesture_and_one_undo_state() {
    let mut rig = bells();
    let id = b1(&rig);
    rig.mock.clear_calls();
    hold_and_move(
        &mut rig,
        Modifiers::empty(),
        &[(10.0, 0.0), (20.0, 2.0), (30.0, -3.0)],
    );
    rig.release();
    let calls = band_calls(&rig, id);
    one_gesture(&calls);
    assert_eq!(calls.first(), Some(&Call::Begin(freq(id))));
    assert_eq!(calls.last(), Some(&Call::End(freq(id))));
    let sets = calls.iter().filter(|c| matches!(c, Call::Set(..))).count();
    assert!(sets >= 3, "{calls:?}");
    rig.mock.assert_bracketed();
    let s = solo_id(id);
    let end = index_of(&rig, &Call::End(freq(id)));
    assert!(index_of(&rig, &Call::Begin(s)) < index_of(&rig, &Call::Begin(freq(id))));
    assert!(end < index_of(&rig, &Call::Set(s, ParamValue::Bool(false))));
    assert_eq!(undo_depth(&rig), 1, "one undo state");
    ctrl_key(&mut rig, "z", Code::KeyZ);
    assert_eq!(params(&rig, id).freq_hz, 1000.0, "undone");
    assert!(!solo_of(&rig, id), "solo stays off");
}

// ---- Ends with the solo ----

/// Released off the box and outside the window (after the pointer left) → the sweep's End,
/// then solo off; the moves outside still swept.
#[test]
fn the_release_anywhere_ends_the_sweep() {
    let mut rig = bells();
    let id = b1(&rig);
    let (x, _) = hold_and_move(&mut rig, Modifiers::empty(), &[(30.0, 0.0)]);
    rig.cursor = mouse::Cursor::Unavailable;
    rig.send_event(Event::Mouse(mouse::Event::CursorLeft));
    // The held button still delivers its moves outside the window.
    rig.send(mouse::Event::CursorMoved {
        position: Point::new(x + 40.0, -60.0),
    });
    let want = dot_drag(40.0, Modifiers::empty());
    assert!(
        (params(&rig, id).freq_hz / want - 1.0).abs() < 1e-9,
        "outside"
    );
    rig.cursor = mouse::Cursor::Unavailable;
    rig.release();
    assert!(!solo_of(&rig, id), "solo off");
    one_gesture(&band_calls(&rig, id));
    let s = Call::Set(solo_id(id), ParamValue::Bool(false));
    assert!(index_of(&rig, &Call::End(freq(id))) < index_of(&rig, &s));
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 1);
}

/// A new left press while the sweep is held (its release lost) → the sweep's End comes before
/// that press acts (here a new solo on the same 🎧, the box having stayed at its press place),
/// one undo state for the sweep. The way back onto 🎧 is swept at Shift's fine rate, so the
/// sweep still ends 27 px from 1 kHz.
#[test]
fn a_lost_release_ends_the_sweep_before_the_next_press() {
    let mut rig = bells();
    let id = b1(&rig);
    let (x, y) = hold_and_move(&mut rig, Modifiers::empty(), &[(30.0, 0.0)]);
    held(&mut rig, Modifiers::SHIFT);
    rig.move_to(x, y);
    assert_ne!(params(&rig, id).freq_hz, 1000.0, "still swept");
    rig.mock.clear_calls();
    rig.press();
    let s = solo_id(id);
    let calls = rig.mock.calls();
    let end = index_of(&rig, &Call::End(freq(id)));
    let again = index_of(&rig, &Call::Begin(s));
    assert!(
        end < index_of(&rig, &Call::End(s)) && end < again,
        "{calls:?}"
    );
    assert!(solo_of(&rig, id), "the new press solos");
    assert_eq!(undo_depth(&rig), 1, "the sweep's state");
    rig.release();
}

/// B1 selected; Delete during a held sweep → the sweep's End, then solo off, then the delete;
/// two undo states (the sweep's, the delete's).
#[test]
fn delete_during_a_sweep_ends_it_first() {
    let mut rig = bells();
    let id = b1(&rig);
    rig.app.state_mut().select_only(id);
    hold_and_move(&mut rig, Modifiers::empty(), &[(30.0, 0.0)]);
    key_press(&mut rig, iced::keyboard::key::Named::Delete);
    assert!(!rig.app.state().is_used(id), "deleted");
    let end = index_of(&rig, &Call::End(freq(id)));
    let off = index_of(&rig, &Call::Set(solo_id(id), ParamValue::Bool(false)));
    let used = ParamId::Band(id, BandParam::Used);
    assert!(end < off && off < index_of(&rig, &Call::Begin(used)));
    assert_eq!(undo_depth(&rig), 2, "the sweep's state and the delete's");
    rig.release();
    rig.mock.assert_bracketed();
}

/// Undo (Ctrl+Z) during a held sweep → the sweep's End, then Undo of that sweep: 1 kHz again,
/// solo off; the later moves of the held button sweep nothing.
#[test]
fn undo_during_a_sweep_ends_it_first() {
    let mut rig = bells();
    let id = b1(&rig);
    let (x, y) = hold_and_move(&mut rig, Modifiers::empty(), &[(30.0, 0.0)]);
    ctrl_key(&mut rig, "z", Code::KeyZ);
    assert_eq!(params(&rig, id).freq_hz, 1000.0, "undone");
    assert!(!solo_of(&rig, id), "solo off");
    let end = index_of(&rig, &Call::End(freq(id)));
    assert!(end < index_of(&rig, &Call::End(solo_id(id))));
    rig.move_to(x + 60.0, y);
    assert_eq!(params(&rig, id).freq_hz, 1000.0, "the solo ended: no sweep");
    rig.release();
    rig.mock.assert_bracketed();
    assert_eq!(undo_depth(&rig), 0, "the sweep's state undone");
}

/// ⌄ pressed during a held sweep (its release lost; the box stayed at its press place) → the
/// sweep's End, then solo off, then the band menu opens.
#[test]
fn a_menu_opening_ends_the_sweep_first() {
    let mut rig = bells();
    let id = b1(&rig);
    let at_press = params(&rig, id);
    hold_and_move(&mut rig, Modifiers::empty(), &[(30.0, 0.0)]);
    let menu: fn(&Item) -> Option<Cell> = |i| match i {
        Item::Menu(c) => Some(*c),
        _ => None,
    };
    let (mx, my) = box_cell(&rig, &at_press, menu);
    rig.move_to(mx, my);
    rig.press();
    assert!(open(&rig).is_some(), "the band menu opened");
    assert!(!solo_of(&rig, id), "solo off");
    let end = index_of(&rig, &Call::End(freq(id)));
    assert!(end < index_of(&rig, &Call::End(solo_id(id))));
    assert_eq!(undo_depth(&rig), 1, "the sweep's state");
}

// ---- The selection ----

/// B1 and B2 selected, B1 swept → B2 unchanged, the selection unchanged; B2 alone selected,
/// B1 swept → the selection unchanged.
#[test]
fn a_sweep_moves_the_soloed_band_alone() {
    for both in [true, false] {
        let mut rig = bells();
        let ids = rig.app.state().used_bands();
        let (b1, b2) = (ids[0], ids[1]);
        let state = rig.app.state_mut();
        state.select_only(b2);
        if both {
            state.toggle_select(b1);
        }
        let selection = rig.app.state().selection.clone();
        let before = params(&rig, b2);
        hold_and_move(&mut rig, Modifiers::empty(), &[(30.0, 0.0)]);
        rig.release();
        assert_ne!(params(&rig, b1).freq_hz, 1000.0, "{both}: B1 swept");
        assert_eq!(params(&rig, b2), before, "{both}: B2 unchanged");
        assert_eq!(rig.app.state().selection, selection, "{both}");
        assert_eq!(band_calls(&rig, b2), [], "{both}: no call on B2");
    }
}

// ---- Feedback ----

/// After a 30 px sweep the solo picture's region is at the moved band's edges (B1 heard over
/// 0.517638 … 1.931852 × its frequency, as at 1 kHz: 517.638–1931.852 Hz), and the box stays at
/// its press place until the release: the 🎧 cell's pixels are those of the frame of the press.
#[test]
fn the_picture_follows_the_sweep_and_the_box_stays() {
    let mut rig = bells();
    let id = b1(&rig);
    let at_press = params(&rig, id);
    let (x, y) = hold_and_move(&mut rig, Modifiers::empty(), &[]);
    let pressed = rig.frame();
    rig.move_to(x + 30.0, y);
    let swept = rig.frame();
    let f = params(&rig, id).freq_hz;
    assert!((f - 1000.0).abs() > 1.0, "swept: {f}");
    let state = rig.app.state();
    let solo = Solo::of(&Bands::new(&state.snapshot, &state.selection)).expect("soloed");
    let (lo, hi) = (solo.region.low_hz, solo.region.high_hz);
    let (lo, hi) = (lo.expect("low"), hi.expect("high"));
    assert!(
        (lo / (f * 0.517_638) - 1.0).abs() < 1e-5,
        "{lo} Hz at {f} Hz"
    );
    assert!(
        (hi / (f * 1.931_852) - 1.0).abs() < 1e-5,
        "{hi} Hz at {f} Hz"
    );
    let cell = box_cell_span(&rig, &at_press, SOLO);
    let (x0, x1) = (cell.x.0 as u32, cell.x.1 as u32);
    let (y0, y1) = (cell.y.0 as u32, cell.y.1 as u32);
    for py in y0..=y1 {
        for px in x0..=x1 {
            let p = (px, py);
            assert_eq!(rgb(&swept, p), rgb(&pressed, p), "🎧 pixel {p:?}");
        }
    }
    rig.release();
}
