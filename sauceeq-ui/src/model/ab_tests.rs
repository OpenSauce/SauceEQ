//! Model-level tests of the A/B switch and Copy.
//!
//! The expected readbacks are literals.
//! An edit is driven as the app's undo gate records one ([`edit`]); a host write as
//! [`EqState::apply_host_snapshot`]. Every test here except the one tagged "model S" must pass
//! under model P unchanged.

use sauceeq_dsp::band::{BandId, BandParams, Shape, Slope};

use super::undo::{SlotSwitch, UndoEntry, UndoStack, WheelSource};
use super::{EqState, slots_equal};
use crate::backend::{
    AbSlots, AnalyzerParam, AnalyzerRange, AnalyzerResolution, AnalyzerSpeed, BandParam,
    DisplayRange, EqSnapshot, OutputParam, ParamId, ParamValue, SlotLetter,
};
use crate::model::state::Hover;

fn b(i: u8) -> BandId {
    BandId::new(i).expect("band id")
}

/// A used Bell band as a readback prints it: "Bell <Hz> <dB> Q <q>".
fn bell(freq_hz: f64, gain_db: f64, q: f64) -> BandParams {
    BandParams {
        shape: Shape::Bell,
        freq_hz,
        gain_db,
        q,
        enabled: true,
        ..BandParams::default()
    }
}

/// `snapshot` with band `n` (1-based, as the bands are numbered) used and set to `params`.
fn with_band(mut snapshot: EqSnapshot, n: u8, params: BandParams) -> EqSnapshot {
    let slot = snapshot.band_mut(b(n - 1));
    slot.used = true;
    slot.params = params;
    snapshot
}

/// A0, the setup in slot A: "B1 Bell 1 kHz +6 dB, Q 1; range 12"; every other value at the
/// start's baseline (Bypass 0, Pre on).
fn a0() -> EqSnapshot {
    with_band(EqSnapshot::default(), 1, bell(1000.0, 6.0, 1.0))
}

/// An edit as the app's undo gate records it: one undo state from the snapshot before to the one
/// after.
fn edit(eq: &mut EqState, change: impl FnOnce(&mut EqSnapshot)) {
    let before = eq.snapshot.clone();
    change(&mut eq.snapshot);
    eq.undo.push(UndoEntry::between(&before, &eq.snapshot));
}

/// Asserts the live slot's used bands are exactly `bands` — (band number, Hz, dB, Q),
/// all Bell and on — within the host's storage precision (frequency and Q relative 1e-5, gain
/// 1e-4 dB: `preset::STORED_*`, pinned there).
#[track_caller]
fn assert_bands(snapshot: &EqSnapshot, bands: &[(u8, f64, f64, f64)], at: &str) {
    let used: Vec<u8> = (0..24u8)
        .filter(|&i| snapshot.bands[usize::from(i)].used)
        .map(|i| i + 1)
        .collect();
    let want: Vec<u8> = bands.iter().map(|&(n, ..)| n).collect();
    assert_eq!(used, want, "{at}: used bands");
    for &(n, hz, db, q) in bands {
        let p = snapshot.band(b(n - 1)).params;
        assert_eq!(
            (p.shape, p.enabled),
            (Shape::Bell, true),
            "{at}: B{n} Bell, on"
        );
        assert!(
            (p.freq_hz - hz).abs() <= 1e-5 * hz,
            "{at}: B{n} {} Hz",
            p.freq_hz
        );
        assert!(
            (p.gain_db - db).abs() <= 1e-4,
            "{at}: B{n} {} dB",
            p.gain_db
        );
        assert!((p.q - q).abs() <= 1e-5 * q, "{at}: B{n} Q {}", p.q);
    }
}

/// One readback of the sequence: the active letter, the bands and range, Copy and Redo where
/// the step states them.
struct Readback {
    active: SlotLetter,
    bands: &'static [(u8, f64, f64, f64)],
    range: Option<DisplayRange>,
    copy: Option<bool>,
    redo: Option<bool>,
}

#[track_caller]
fn assert_readback(eq: &EqState, want: &Readback, at: &str) {
    assert_eq!(eq.ab.active, want.active, "{at}: active slot");
    assert_bands(&eq.snapshot, want.bands, at);
    if let Some(range) = want.range {
        assert_eq!(eq.snapshot.display_range, range, "{at}: range");
    }
    if let Some(copy) = want.copy {
        assert_eq!(eq.copy_lit(), copy, "{at}: Copy bright");
    }
    if let Some(redo) = want.redo {
        assert_eq!(eq.undo.can_redo(), redo, "{at}: Redo bright");
    }
}

/// "B1 Bell 1 kHz +6 dB, Q 1".
const A_BANDS: &[(u8, f64, f64, f64)] = &[(1, 1000.0, 6.0, 1.0)];
/// B's drag: "B1 Bell 998.314 Hz +7.081 dB Q 3.389".
const B_DRAG: (u8, f64, f64, f64) = (1, 998.314, 7.081, 3.389);
/// B's double-click: "B2 Bell 75.201 Hz −9.405 dB Q 1".
const B_CLICK: (u8, f64, f64, f64) = (2, 75.201, -9.405, 1.0);
const B_BANDS: &[(u8, f64, f64, f64)] = &[B_DRAG, B_CLICK];

fn band_of((n, hz, db, q): (u8, f64, f64, f64)) -> (u8, BandParams) {
    (n, bell(hz, db, q))
}

// A switch / Copy sequence replayed against the model, 18 readbacks in order. The band values
// B's drag and double-click made come from the creation laws, not from A/B: the edits here set
// those values, and the switches must bring them back exactly.
#[test]
#[rustfmt::skip]
fn switch_and_copy_sequence_replayed_on_the_model() {
    use DisplayRange::{Db6, Db12};
    use SlotLetter::{A, B};
    let mut matched = 0;
    let mut check = |eq: &EqState, want: Readback, at: &str| {
        assert_readback(eq, &want, at);
        matched += 1;
    };

    // 1 `fresh`: the setup wrote A0 to the host ports; the editor opens on it.
    let mut eq = EqState::new(a0());
    check(&eq, Readback { active: A, bands: A_BANDS, range: Some(Db12), copy: Some(true), redo: Some(false) }, "fresh");

    // 2 `anchor`: two Alt+clicks on B1 (off, on). The readback is not printed (n2); the two
    // states cancel.
    edit(&mut eq, |s| s.band_mut(b(0)).params.enabled = false);
    edit(&mut eq, |s| s.band_mut(b(0)).params.enabled = true);
    check(&eq, Readback { active: A, bands: A_BANDS, range: None, copy: None, redo: None }, "anchor");
    assert_eq!(eq.undo.past.len(), 2);

    // 3 `ab1-b-initial`: "0 bands; every host value at the start's baseline" · B.
    let _ = eq.switch_slot();
    check(&eq, Readback { active: B, bands: &[], range: Some(Db12), copy: None, redo: None }, "ab1");
    assert_eq!(eq.snapshot, EqSnapshot::default(), "ab1: every value at the baseline");

    // 4 `b-after-drag`, 5 `b-after-create` (one readback states both; the step's own
    // `b-after-drag` readback holds B1 alone).
    let (n, drag) = band_of(B_DRAG);
    edit(&mut eq, |s| *s = with_band(s.clone(), n, drag));
    check(&eq, Readback { active: B, bands: &[B_DRAG], range: None, copy: None, redo: None }, "b-after-drag");
    let (n, click) = band_of(B_CLICK);
    edit(&mut eq, |s| *s = with_band(s.clone(), n, click));
    check(&eq, Readback { active: B, bands: B_BANDS, range: None, copy: None, redo: None }, "b-after-create");
    let bx = eq.snapshot.clone();

    // 6 `ab2-a`: "B1 Bell 1 kHz +6 dB, Q 1 (A as it was)" · A.
    let _ = eq.switch_slot();
    check(&eq, Readback { active: A, bands: A_BANDS, range: Some(Db12), copy: None, redo: None }, "ab2-a");
    assert_eq!(eq.snapshot, a0(), "ab2-a: A exactly as it was");

    // 7 `ab3-b`: "B's two bands as they were" · B.
    let _ = eq.switch_slot();
    check(&eq, Readback { active: B, bands: B_BANDS, range: None, copy: None, redo: None }, "ab3-b");
    assert_eq!(eq.snapshot, bx, "ab3-b: B exactly as it was");

    // 8 `undo1`: "B1 Bell 1 kHz +6 dB (A's state)" · A; Redo bright.
    let _ = eq.step_back().expect("a state");
    check(&eq, Readback { active: A, bands: A_BANDS, range: None, copy: None, redo: Some(true) }, "undo1");

    // 9 `undo2`: "B's two bands" · B.
    let _ = eq.step_back().expect("a state");
    check(&eq, Readback { active: B, bands: B_BANDS, range: None, copy: None, redo: None }, "undo2");
    assert_eq!(eq.snapshot, bx, "undo2: B exactly as it was");

    // 10 `redo1`: "A's state" · A.
    let _ = eq.step_forward().expect("a state");
    check(&eq, Readback { active: A, bands: A_BANDS, range: None, copy: None, redo: None }, "redo1");

    // 11 `after-copy`: "A's state (unchanged)" · A; Copy dim; Redo still bright.
    eq.copy_slot();
    check(&eq, Readback { active: A, bands: A_BANDS, range: None, copy: Some(false), redo: Some(true) }, "after-copy");

    // 12 `ab4-after-copy`: "A's state (1 band, 1 kHz +6 dB)" · B; Copy dim; Redo dim.
    let _ = eq.switch_slot();
    check(&eq, Readback { active: B, bands: A_BANDS, range: None, copy: Some(false), redo: Some(false) }, "ab4");

    // 13 `bypass-on`: the click changed no parameter: no input here.
    let unchanged = eq.clone();
    check(&eq, Readback { active: B, bands: A_BANDS, range: None, copy: None, redo: None }, "bypass-on");
    assert_eq!(eq, unchanged);

    // 14 `ab5-bypass`, 15 `ab6-bypass-back`: "A's state in both slots" · A, then B; Copy dim.
    let _ = eq.switch_slot();
    check(&eq, Readback { active: A, bands: A_BANDS, range: None, copy: Some(false), redo: None }, "ab5");
    let _ = eq.switch_slot();
    check(&eq, Readback { active: B, bands: A_BANDS, range: None, copy: Some(false), redo: None }, "ab6");

    // 16 `range-6`: "range 6 (port 573 = 1)" · B; Copy bright.
    edit(&mut eq, |s| s.display_range = Db6);
    check(&eq, Readback { active: B, bands: A_BANDS, range: Some(Db6), copy: Some(true), redo: None }, "range-6");

    // 17 `ab7-range`: "range 12" · A; Copy bright. 18 `ab8-range-back`: "range 6" · B.
    let _ = eq.switch_slot();
    check(&eq, Readback { active: A, bands: A_BANDS, range: Some(Db12), copy: Some(true), redo: None }, "ab7");
    let _ = eq.switch_slot();
    check(&eq, Readback { active: B, bands: A_BANDS, range: Some(Db6), copy: None, redo: None }, "ab8");

    assert_eq!(matched, 18, "18 of 18 readbacks");
}

// The global Bypass is part of a slot. A second run in the same start with B left as the first
// left it reads the same.
#[test]
fn bypass_is_part_of_a_slot() {
    let a0b = || {
        let mut s = a0();
        s.output.bypass = true;
        s
    };
    let mut eq = EqState::new(a0b());
    let mut matched = 0;
    for repeat in 1..=2 {
        // The setup writes A0 with Bypass 1 to the host ports (the live slot).
        eq.apply_host_snapshot(a0b());
        // "A (setup)": B1 Bell 999.999853 Hz +6.000000 dB Q 1 · Bypass 1 · range 12.
        assert_eq!(eq.ab.active, SlotLetter::A, "repeat {repeat}");
        assert_bands(&eq.snapshot, &[(1, 999.999853, 6.0, 1.0)], "setup");
        assert!(eq.snapshot.output.bypass, "setup: Bypass 1");
        assert_eq!(eq.snapshot.display_range, DisplayRange::Db12);
        matched += 1;
        // "A/B → B": 0 bands · Bypass 0 · range 12 · every host value at the baseline.
        let _ = eq.switch_slot();
        assert_eq!(eq.ab.active, SlotLetter::B);
        assert!(!eq.snapshot.output.bypass, "B: Bypass 0");
        assert_eq!(eq.snapshot, EqSnapshot::default(), "B: the baseline");
        matched += 1;
        // "A/B → A": B1 as set · Bypass 1 · range 12 · no other port differs.
        let _ = eq.switch_slot();
        assert_eq!(eq.ab.active, SlotLetter::A);
        assert_bands(&eq.snapshot, &[(1, 999.999853, 6.0, 1.0)], "A again");
        assert!(eq.snapshot.output.bypass, "A again: Bypass 1");
        assert_eq!(eq.snapshot, a0b());
        matched += 1;
    }
    assert_eq!(matched, 6, "3 of 3, both repeats");
}

// The analyzer's Pre is part of a
// slot. SauceEQ has no control that writes `AnalyzerParam::Pre` yet, so Pre's click is
// driven as a change of the live slot from the host side.
#[test]
fn analyzer_pre_is_part_of_a_slot() {
    let mut eq = EqState::new(a0());
    let mut matched = 0;
    // "A, start": port 562 = 1.0 · B1.
    assert!(eq.snapshot.analyzer.pre);
    assert_bands(&eq.snapshot, A_BANDS, "A start");
    matched += 1;
    // "A, after the Pre click": 0.0 · B1.
    let mut pre_off = eq.snapshot.clone();
    pre_off.analyzer.pre = false;
    eq.apply_host_snapshot(pre_off);
    assert!(!eq.snapshot.analyzer.pre);
    assert_bands(&eq.snapshot, A_BANDS, "after the click");
    matched += 1;
    // "B": 1.0 · no bands · no port differs from the baseline.
    let _ = eq.switch_slot();
    assert_eq!(eq.ab.active, SlotLetter::B);
    assert!(eq.snapshot.analyzer.pre, "B: Pre 1");
    assert_eq!(eq.snapshot, EqSnapshot::default(), "B: the baseline");
    matched += 1;
    // "A again": 0.0 · B1.
    let _ = eq.switch_slot();
    assert_eq!(eq.ab.active, SlotLetter::A);
    assert!(!eq.snapshot.analyzer.pre, "A again: Pre 0");
    assert_bands(&eq.snapshot, A_BANDS, "A again");
    matched += 1;
    assert_eq!(matched, 4, "4 of 4");
}

// After Copy the slots are equal, and the 4th switch still turned Redo dim:
// a switch with equal slots is a history step, and it clears Redo.
#[test]
fn a_switch_with_equal_slots_is_a_step_and_clears_redo() {
    let mut eq = EqState::new(a0());
    edit(&mut eq, |s| s.output.gain_db = 3.0);
    let _ = eq.step_back().expect("a state");
    assert!(eq.undo.can_redo());
    eq.copy_slot();
    assert!(slots_equal(&eq.snapshot, &eq.ab.other));
    let sent = eq.switch_slot();
    assert!(sent.is_empty(), "equal slots: nothing to send");
    assert_eq!(eq.undo.past.len(), 1, "one state");
    assert!(eq.undo.past[0].is_switch());
    assert!(!eq.undo.can_redo(), "Redo cleared");
    assert_eq!(eq.ab.active, SlotLetter::B);
}

// Copy: "after Copy in A, B holds A's state", "the Copy button goes dim",
// "Redo still bright after Copy". The history is untouched,
// `past.len()` and `future` both.
#[test]
fn copy_keeps_the_history_and_turns_copy_off() {
    let mut eq = EqState::new(a0());
    let _ = eq.switch_slot();
    edit(&mut eq, |s| s.display_range = DisplayRange::Db30);
    let _ = eq.switch_slot();
    let _ = eq.step_back().expect("a state");
    assert!(eq.copy_lit());
    let (past, future) = (eq.undo.past.clone(), eq.undo.future.clone());
    assert!(!future.is_empty());
    let mut live = eq.snapshot.clone();
    live.bands[0].solo = true;
    eq.snapshot = live.clone();
    eq.copy_slot();
    assert_eq!(eq.undo.past, past, "past unchanged");
    assert_eq!(eq.undo.future, future, "future unchanged");
    assert!(eq.undo.can_redo(), "Redo still bright");
    assert_eq!(eq.snapshot, live, "the live slot unchanged");
    assert!(!eq.copy_lit(), "Copy dim");
    assert!(!eq.undo.changed_since_start(), "the flag off");
    live.bands[0].solo = false;
    assert_eq!(
        eq.ab.other, live,
        "the other slot holds the live one, Solo off"
    );
}

// A switch state is never a no-op, never dropped, never extended and never retracted.
#[test]
fn switch_entry_survives_discard_extend_retract_and_noop() {
    let mut eq = EqState::new(a0());
    edit(&mut eq, |s| s.output.gain_db = 2.0);
    let _ = eq.switch_slot();
    let marker = eq.undo.past[1].clone();
    assert!(marker.changes.is_empty());
    assert_eq!(
        marker.switch,
        Some(SlotSwitch {
            entered: SlotLetter::B
        })
    );
    assert!(!marker.is_noop(), "an empty switch is no no-op");
    assert!(!marker.is_back_in(&eq.snapshot));
    assert!(!eq.undo.discard_last_if_noop(), "not dropped");
    let before = eq.undo.clone();
    assert!(!eq.undo.retract_last(), "not retracted");
    assert_eq!(eq.undo, before, "the stack left alone");
    let from = eq.snapshot.clone();
    eq.snapshot.piano = true;
    eq.undo.extend_last(&from, &eq.snapshot);
    assert_eq!(
        eq.undo.past.len(),
        3,
        "a change after a switch is a state of its own"
    );
    assert_eq!(eq.undo.past[1], marker, "the marker unchanged");
    assert_eq!(eq.undo.past[2].changes.len(), 1);
}

// As far as the model shows it: a wheel notch right after a switch cannot join the burst
// before it (the switch ends it), and its change lands in a state of its own.
#[test]
fn a_wheel_notch_right_after_a_switch_pushes_its_own_state() {
    let gain = ParamId::Output(OutputParam::Gain);
    let mut eq = EqState::new(a0());
    edit(&mut eq, |s| s.output.gain_db = 1.0);
    eq.undo.open_wheel_group(WheelSource::Display, &[gain], 100);
    assert!(eq.undo.wheel_group().is_some());
    let _ = eq.switch_slot();
    assert_eq!(eq.undo.wheel_group(), None, "the switch ends the burst");
    // The next notch, 10 ms later: with no burst open the gate pushes; `extend_last` (its join
    // path) pushes as well rather than extend the marker.
    let from = eq.snapshot.clone();
    eq.snapshot.output.gain_db = 0.5;
    eq.undo.extend_last(&from, &eq.snapshot);
    assert_eq!(eq.undo.past.len(), 3);
    assert!(eq.undo.past[1].is_switch() && eq.undo.past[1].changes.is_empty());
    assert_eq!(eq.undo.past[2].changes[0].param, gain);
}

// As far as the model shows it: a ⏻ hold pushed its state, its release was lost, A/B was
// pressed, then the release came: the gate's two paths (retract the hold's own state, or drop
// a no-op) both leave the marker, and the hold's state below it.
#[test]
fn a_lost_hold_release_after_a_switch_leaves_the_marker() {
    let mut eq = EqState::new(a0());
    edit(&mut eq, |s| s.band_mut(b(0)).params.enabled = false);
    let _ = eq.switch_slot();
    let past = eq.undo.past.clone();
    assert!(
        !eq.undo
            .past
            .last()
            .expect("a state")
            .is_back_in(&eq.snapshot)
    );
    assert!(!eq.undo.retract_last());
    assert!(!eq.undo.discard_last_if_noop());
    assert_eq!(eq.undo.past, past);
    assert!(eq.undo.past[1].is_switch());
}

// A switch, its Undo and its Redo clear the selection, the active band and the hover, and
// never select the bands the entered slot uses (the Redo-of-a-creation rule would), as a preset
// load does.
#[test]
fn a_slot_transition_clears_the_selection_and_selects_nothing() {
    let used = |n: u8, on: bool| (ParamId::Band(b(n), BandParam::Used), ParamValue::Bool(on));
    let cleared =
        |eq: &EqState| eq.selection.is_empty() && eq.active_band.is_none() && eq.hover.is_none();
    let mut eq = EqState::new(a0());
    eq.select_only(b(0));
    eq.hover = Some(Hover::band(b(0)));
    let _ = eq.switch_slot();
    assert!(cleared(&eq), "a switch");
    let (n, click) = band_of(B_CLICK);
    edit(&mut eq, |s| *s = with_band(s.clone(), n, click));
    let _ = eq.switch_slot();
    // Undo of the switch with B1 selected in A: the Undo rule would select B2, the band after
    // the shown one, which the step makes used.
    eq.select_only(b(0));
    eq.hover = Some(Hover::band(b(0)));
    let sent = eq.step_back().expect("the switch");
    assert!(sent.contains(&used(1, true)) && sent.contains(&used(0, false)));
    assert!(cleared(&eq), "a switch's Undo");
    // Redo of the switch: the Redo-of-a-creation rule would select B1, which it makes used.
    eq.hover = Some(Hover::band(b(1)));
    let sent = eq.step_forward().expect("the switch");
    assert!(sent.contains(&used(0, true)) && sent.contains(&used(1, false)));
    assert!(cleared(&eq), "a switch's Redo");
}

// The transition returns exactly the parameters that differ between the two
// slots, with the entered slot's values, in `ParamId::all` order; Solo is outside a slot, never
// sent, and the stored slot has it off.
#[test]
fn a_switch_sends_the_differing_parameters_only() {
    let mut a = with_band(EqSnapshot::default(), 1, bell(2000.0, 6.0, 2.0));
    a.bands[0].solo = true;
    let mut eq = EqState::new(a);
    let d = EqSnapshot::default();
    let band = [
        BandParam::Used,
        BandParam::Enabled,
        BandParam::Freq,
        BandParam::Gain,
        BandParam::Q,
    ];
    let want: Vec<(ParamId, ParamValue)> = ParamId::all()
        .into_iter()
        .filter(|p| band.iter().any(|&bp| *p == ParamId::Band(b(0), bp)))
        .map(|p| (p, d.get(p)))
        .collect();
    let sent = eq.switch_slot();
    assert_eq!(sent, want);
    assert!(!eq.ab.other.bands[0].solo, "the stored slot has Solo off");
    assert!(eq.snapshot.bands[0].solo, "the live Solo is not the slot's");
    let back = eq.switch_slot();
    assert!(
        back.iter()
            .all(|(p, _)| !matches!(p, ParamId::Band(_, BandParam::Solo)))
    );
    assert_eq!(back.len(), want.len());
}

// "Copy" is lit when the flag is on or the slots differ.
#[test]
fn copy_is_lit_when_the_flag_is_on_or_the_slots_differ() {
    // A fresh instance: both slots at the defaults, flag off — dim.
    let eq = EqState::default();
    assert!(!eq.copy_lit());
    // `fresh`: A holds a band, B the defaults — bright.
    assert!(EqState::new(a0()).copy_lit());

    // Undoing to the start of a fresh instance (A = B again) leaves Copy lit.
    let mut eq = EqState::default();
    edit(&mut eq, |s| *s = a0());
    let _ = eq.step_back().expect("a state");
    assert_eq!(eq.snapshot, eq.ab.other);
    assert!(eq.copy_lit(), "still lit after undoing to the start");

    // After Copy: the global Bypass toggled (written outside the undo gate) lights Copy.
    let mut eq = EqState::new(a0());
    eq.copy_slot();
    assert!(!eq.copy_lit());
    eq.snapshot.output.bypass = true;
    assert!(eq.copy_lit(), "Bypass after Copy");

    // After Copy: a host change that makes the slots differ lights it.
    let mut eq = EqState::new(a0());
    eq.copy_slot();
    let mut host = eq.snapshot.clone();
    host.band_mut(b(0)).params.gain_db = 7.0;
    eq.apply_host_snapshot(host);
    assert!(eq.copy_lit(), "host change after Copy");

    // After Copy: the host's f32 re-read of the same values keeps it dim — 1 kHz reads back as
    // 999.999853 Hz and +6 dB as +6.000000.
    let mut eq = EqState::new(a0());
    eq.copy_slot();
    let mut reread = eq.snapshot.clone();
    reread.band_mut(b(0)).params.freq_hz = 999.999853;
    eq.apply_host_snapshot(reread);
    assert!(!eq.copy_lit(), "an f32 re-read after Copy");
}

// After Copy, the host's re-read of a slope one f32 step off (an in-between slope through the
// host's slope index: 61.2, 90.001; a slope typed with 4 decimals: 37.1234) keeps Copy dim; a
// slope 0.01 dB/oct away lights it. `slots_equal` agrees both ways.
#[test]
fn a_slope_one_f32_step_off_keeps_copy_dim() {
    for written in [61.2f32, 90.001, 37.1234] {
        let a = with_band(EqSnapshot::default(), 1, slope_band(written));
        for read in [written.next_up(), written.next_down()] {
            let mut eq = EqState::new(a.clone());
            eq.copy_slot();
            let mut reread = eq.snapshot.clone();
            reread.band_mut(b(0)).params.slope = Slope::DbPerOct(read);
            assert!(slots_equal(&a, &reread) && slots_equal(&reread, &a));
            eq.apply_host_snapshot(reread);
            assert!(!eq.copy_lit(), "{written} read back as {read}");
        }
        for changed in [written - 0.01, written + 0.01] {
            let mut eq = EqState::new(a.clone());
            eq.copy_slot();
            let mut host = eq.snapshot.clone();
            host.band_mut(b(0)).params.slope = Slope::DbPerOct(changed);
            assert!(!slots_equal(&a, &host) && !slots_equal(&host, &a));
            eq.apply_host_snapshot(host);
            assert!(eq.copy_lit(), "{written} changed to {changed}");
        }
    }
    let mut cut = slope_band(96.0);
    cut.slope = Slope::Brickwall;
    let a = with_band(EqSnapshot::default(), 1, cut);
    let x = with_band(EqSnapshot::default(), 1, slope_band(96.0));
    assert!(
        !slots_equal(&a, &x) && !slots_equal(&x, &a),
        "Brickwall is not 96"
    );
}

/// A used Low Cut at 100 Hz with slope `db_per_oct`.
fn slope_band(db_per_oct: f32) -> BandParams {
    BandParams {
        shape: Shape::LowCut,
        freq_hz: 100.0,
        slope: Slope::DbPerOct(db_per_oct),
        enabled: true,
        ..BandParams::default()
    }
}

// `slots_equal` compares every slot member but Solo — used bands within the host's storage
// precision (frequency and Q relative 1e-5, gains 1e-4 dB), unused band slots on `used` alone,
// output gain and Depth within 1e-4, everything else exactly.
#[test]
fn slots_equal_compares_every_member_but_solo() {
    let a = a0();
    let differs = |change: &dyn Fn(&mut EqSnapshot)| {
        let mut x = a.clone();
        change(&mut x);
        !slots_equal(&a, &x) && !slots_equal(&x, &a)
    };
    let same = |change: &dyn Fn(&mut EqSnapshot)| {
        let mut x = a.clone();
        change(&mut x);
        slots_equal(&a, &x) && slots_equal(&x, &a)
    };
    let band = |f: fn(&mut BandParams)| move |s: &mut EqSnapshot| f(&mut s.bands[0].params);
    assert!(same(&|_| {}));
    assert!(same(&band(|p| p.freq_hz = 1000.009)), "9e-6 relative");
    assert!(differs(&band(|p| p.freq_hz = 1000.011)), "1.1e-5 relative");
    assert!(same(&band(|p| p.q = 1.000_009)));
    assert!(differs(&band(|p| p.q = 1.000_011)));
    assert!(same(&band(|p| p.gain_db = 6.000_09)));
    assert!(differs(&band(|p| p.gain_db = 6.000_11)));
    assert!(differs(&band(|p| p.shape = Shape::LowShelf)));
    assert!(differs(&band(|p| p.slope = Slope::DbPerOct(24.0))));
    assert!(differs(&band(|p| p.enabled = false)));
    assert!(differs(&|s| s.bands[0].used = false));
    assert!(differs(&|s| s.bands[5].used = true));
    assert!(same(&|s| s.bands[0].solo = true), "Solo is outside a slot");
    assert!(
        same(&|s| s.bands[5].params = bell(50.0, -3.0, 4.0)),
        "an unused slot's leftovers"
    );
    assert!(same(&|s| s.output.gain_db = 0.000_09));
    assert!(differs(&|s| s.output.gain_db = 0.000_11));
    assert!(differs(&|s| s.output.gain_db = f64::NEG_INFINITY));
    let minus_inf = |s: &mut EqSnapshot| s.output.gain_db = f64::NEG_INFINITY;
    let mut x = a.clone();
    minus_inf(&mut x);
    let mut y = a.clone();
    minus_inf(&mut y);
    assert!(slots_equal(&x, &y), "−∞ equals −∞");
    assert!(same(&|s| s.output.gain_scale = 1.000_09));
    assert!(differs(&|s| s.output.gain_scale = 1.000_11));
    assert!(differs(&|s| s.output.auto_gain = true));
    assert!(differs(&|s| s.output.phase_invert = true));
    assert!(differs(&|s| s.output.bypass = true));
    assert!(differs(&|s| s.output.metering = false));
    assert!(differs(&|s| s.analyzer.pre = false));
    assert!(differs(&|s| s.analyzer.post = false));
    assert!(differs(&|s| s.analyzer.range = AnalyzerRange::Db120));
    assert!(differs(&|s| s.analyzer.resolution = AnalyzerResolution::Low));
    assert!(differs(&|s| s.analyzer.speed = AnalyzerSpeed::Fast));
    assert!(
        differs(&|s| s.analyzer.tilt_db_per_oct = 4.500_000_001),
        "exact"
    );
    assert!(differs(&|s| s.analyzer.freeze = true));
    assert!(differs(&|s| s.display_range = DisplayRange::Db6));
    assert!(differs(&|s| s.piano = true));
}

/// One test per remaining slot member: the value changed in A, B shows its own default after
/// A/B, A shows the change after A/B back.
macro_rules! inferred_slot_member {
    ($name:ident, $param:expr, $value:expr) => {
        // A slot member, as the bands, the range, Bypass and Pre are.
        #[test]
        fn $name() {
            let (param, value): (ParamId, ParamValue) = ($param, $value);
            let default = EqSnapshot::default().get(param);
            assert!(!default.same_as(value), "the test value is not the default");
            let mut eq = EqState::default();
            edit(&mut eq, |s| assert!(s.set(param, value)));
            let to_b = eq.switch_slot();
            assert_eq!(to_b, [(param, default)], "B's own value is sent");
            assert!(eq.snapshot.get(param).same_as(default), "B at its default");
            let _ = eq.switch_slot();
            assert!(eq.snapshot.get(param).same_as(value), "A keeps its value");
        }
    };
}

inferred_slot_member!(
    inferred_ab_slot_holds_output_gain,
    ParamId::Output(OutputParam::Gain),
    ParamValue::Float(-4.5)
);
inferred_slot_member!(
    inferred_ab_slot_holds_gain_scale,
    ParamId::Output(OutputParam::GainScale),
    ParamValue::Float(0.5)
);
inferred_slot_member!(
    inferred_ab_slot_holds_auto_gain,
    ParamId::Output(OutputParam::AutoGain),
    ParamValue::Bool(true)
);
inferred_slot_member!(
    inferred_ab_slot_holds_phase_invert,
    ParamId::Output(OutputParam::PhaseInvert),
    ParamValue::Bool(true)
);
inferred_slot_member!(
    inferred_ab_slot_holds_metering,
    ParamId::Output(OutputParam::Metering),
    ParamValue::Bool(false)
);
inferred_slot_member!(
    inferred_ab_slot_holds_piano,
    ParamId::PianoDisplay,
    ParamValue::Bool(true)
);
inferred_slot_member!(
    inferred_ab_slot_holds_analyzer_post,
    ParamId::Analyzer(AnalyzerParam::Post),
    ParamValue::Bool(false)
);
inferred_slot_member!(
    inferred_ab_slot_holds_analyzer_range,
    ParamId::Analyzer(AnalyzerParam::Range),
    ParamValue::Int(AnalyzerRange::Db120.index())
);
inferred_slot_member!(
    inferred_ab_slot_holds_analyzer_resolution,
    ParamId::Analyzer(AnalyzerParam::Resolution),
    ParamValue::Int(AnalyzerResolution::Maximum.index())
);
inferred_slot_member!(
    inferred_ab_slot_holds_analyzer_speed,
    ParamId::Analyzer(AnalyzerParam::Speed),
    ParamValue::Int(AnalyzerSpeed::Slow.index())
);
inferred_slot_member!(
    inferred_ab_slot_holds_analyzer_tilt,
    ParamId::Analyzer(AnalyzerParam::Tilt),
    ParamValue::Float(0.0)
);
inferred_slot_member!(
    inferred_ab_slot_holds_analyzer_freeze,
    ParamId::Analyzer(AnalyzerParam::Freeze),
    ParamValue::Bool(true)
);

// Note §4.3: one linear history shared by both slots — an edit state is only ever undone or
// redone in the slot it was recorded in. A seeded sequence of edits, switches, Copies, Undos and
// Redos over a short limit; the slot of each state is kept by the test, next to the history.
#[test]
fn an_edit_is_undone_in_its_own_slot() {
    const LIMIT: usize = 12;
    let mut eq = EqState {
        undo: UndoStack::with_limit(LIMIT),
        ..EqState::default()
    };
    // `None` for a switch state, `Some(slot)` for an edit.
    let (mut past, mut future): (Vec<Option<SlotLetter>>, Vec<Option<SlotLetter>>) =
        (vec![], vec![]);
    let mut seed: u64 = 0x5EED_AB01;
    let mut next = |n: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    let (mut undone_edits, mut switches) = (0, 0);
    for step in 0..2000 {
        match next(10) {
            0..=2 => {
                let gain = f64::from(u32::try_from(next(48)).expect("small")) - 24.0;
                let band = u8::try_from(next(3)).expect("small");
                let mut after = eq.snapshot.clone();
                let slot = after.band_mut(b(band));
                (slot.used, slot.params.enabled, slot.params.gain_db) = (true, true, gain);
                if after == eq.snapshot {
                    // No change: the gate records nothing.
                    continue;
                }
                edit(&mut eq, |s| *s = after);
                future.clear();
                past.push(Some(eq.ab.active));
            }
            3..=4 => {
                let _ = eq.switch_slot();
                future.clear();
                past.push(None);
                switches += 1;
            }
            5 => eq.copy_slot(),
            6..=7 => {
                let Some(tag) = past.pop() else {
                    assert!(eq.step_back().is_none());
                    continue;
                };
                if let Some(slot) = tag {
                    assert_eq!(eq.ab.active, slot, "step {step}: Undo in the edit's slot");
                    undone_edits += 1;
                }
                let _ = eq.step_back().expect("a state");
                future.push(tag);
            }
            _ => {
                let Some(tag) = future.pop() else {
                    assert!(eq.step_forward().is_none());
                    continue;
                };
                if let Some(slot) = tag {
                    assert_eq!(eq.ab.active, slot, "step {step}: Redo in the edit's slot");
                }
                let _ = eq.step_forward().expect("a state");
                past.push(tag);
            }
        }
        if past.len() > LIMIT {
            past.remove(0);
        }
        assert_eq!(past.len(), eq.undo.past.len(), "step {step}");
        assert_eq!(future.len(), eq.undo.future.len(), "step {step}");
        let switch_tags = past.iter().map(Option::is_none);
        assert!(switch_tags.eq(eq.undo.past.iter().map(UndoEntry::is_switch)));
    }
    assert!(
        undone_edits > 50 && switches > 100,
        "the sequence exercised both"
    );
}

// A preset load writes the live slot only, and the preset name's modified mark follows the
// history position — a switch moves it (modified), its Undo moves it back (unmodified). Undo
// across a switch across a preset load.
#[test]
fn undo_across_a_switch_and_a_preset_load() {
    let preset = with_band(EqSnapshot::default(), 3, bell(250.0, -2.0, 0.7));
    let mut eq = EqState::default();
    let _ = eq.switch_slot();
    let (n, click) = band_of(B_CLICK);
    edit(&mut eq, |s| *s = with_band(s.clone(), n, click));
    let b_slot = eq.snapshot.clone();
    let _ = eq.switch_slot();
    // The preset load: one state, then the position is the preset's.
    edit(&mut eq, |s| *s = preset.clone());
    eq.undo.mark_preset(true);
    assert!(!eq.undo.differs_from_preset());
    assert_eq!(eq.ab.other, b_slot, "the load left B alone");
    let _ = eq.switch_slot();
    assert_eq!(eq.snapshot, b_slot);
    assert!(eq.undo.differs_from_preset(), "modified after the switch");
    let _ = eq.step_back().expect("the switch");
    assert_eq!((eq.ab.active, &eq.snapshot), (SlotLetter::A, &preset));
    assert!(!eq.undo.differs_from_preset(), "back at the preset");
    let _ = eq.step_back().expect("the load");
    assert_eq!(eq.snapshot, EqSnapshot::default());
    assert!(eq.undo.differs_from_preset());
    let _ = eq.step_back().expect("the switch before");
    assert_eq!((eq.ab.active, &eq.snapshot), (SlotLetter::B, &b_slot));
    let _ = eq.step_forward().expect("the switch before");
    let _ = eq.step_forward().expect("the load");
    assert_eq!((eq.ab.active, &eq.snapshot), (SlotLetter::A, &preset));
    assert!(!eq.undo.differs_from_preset(), "redone to the preset");
}

// The one test that holds model S's own expectation. Setup A0 · A/B (→ B, the defaults) ·
// double-click (B1 Bell 75.201 Hz
// −9.405 dB Q 1) · A/B (→ A) · Copy · Undo: under S, B is live holding A0, the content Copy left
// there (under P it would hold its own 75 Hz band); Redo → A; A/B → B, A0 again. The cost: a
// further Undo applies B's old creation to the copied content and deletes the
// copied A0 band from B.
#[test]
fn inferred_model_s_copy_then_undo_enters_the_copied_slot() {
    let mut eq = EqState::new(a0());
    let _ = eq.switch_slot();
    edit(&mut eq, |s| {
        *s = with_band(s.clone(), 1, bell(75.201, -9.405, 1.0))
    });
    let _ = eq.switch_slot();
    eq.copy_slot();
    let _ = eq.step_back().expect("the switch");
    assert_eq!((eq.ab.active, &eq.snapshot), (SlotLetter::B, &a0()));
    assert!(
        !eq.copy_lit(),
        "a switch's Undo leaves the flag; the slots are equal"
    );
    let mut cost = eq.clone();
    let _ = cost.step_back().expect("the creation");
    assert_eq!(
        cost.used_bands(),
        Vec::<BandId>::new(),
        "the copied A0 band is gone from B"
    );
    let _ = eq.step_forward().expect("the switch");
    assert_eq!((eq.ab.active, &eq.snapshot), (SlotLetter::A, &a0()));
    let _ = eq.switch_slot();
    assert_eq!((eq.ab.active, &eq.snapshot), (SlotLetter::B, &a0()));
}

// Undo or Redo of an edit turns the Copy flag on; of a switch it leaves it. Holds under S and P
// alike.
#[test]
fn inferred_undo_of_an_edit_turns_the_copy_flag_on() {
    let mut eq = EqState::new(a0());
    edit(&mut eq, |s| s.piano = true);
    let _ = eq.switch_slot();
    let _ = eq.step_back().expect("the switch");
    eq.copy_slot();
    assert!(!eq.undo.changed_since_start());
    let _ = eq.step_back().expect("the edit");
    assert!(eq.undo.changed_since_start(), "Undo of an edit");
    eq.copy_slot();
    let _ = eq.step_forward().expect("the edit");
    assert!(eq.undo.changed_since_start(), "Redo of an edit");
    eq.copy_slot();
    let _ = eq.step_forward().expect("the switch");
    assert!(!eq.undo.changed_since_start(), "Redo of a switch leaves it");
    let _ = eq.step_back().expect("the switch");
    assert!(!eq.undo.changed_since_start(), "Undo of a switch leaves it");
}

// Copy is lit by a change flag, not a value compare. No bands; a double-click
// creates B1 Bell 998.3143 Hz 0 dB Q 1; Copy (dim); one wheel notch up on B1's dot
// (Q 0.970920, lit); Undo (Q 1, every value bit-identical to the Copy row): lit.
// Copy again; one notch up; one notch down more than 1.2 s later, past the wheel's
// burst window (Q 1, bit-identical): lit. Only Copy dimmed it. A notch is driven as the
// app's gate records one: a pushed state, then a burst opened on it at the notch's time. The
// case inside one burst is tested on the app's wheel grouping.
#[test]
fn copy_stays_lit_after_an_undo_and_a_reversed_notch() {
    use crate::graph::interaction::constants::WHEEL_UNDO_GROUP_MS;
    let q = ParamId::Band(b(0), BandParam::Q);
    let notch = |eq: &mut EqState, to_q: f64, t_ms: u64| {
        edit(eq, |s| s.band_mut(b(0)).params.q = to_q);
        eq.undo.open_wheel_group(WheelSource::Display, &[q], t_ms);
    };
    let mut eq = EqState::new(EqSnapshot::default());
    edit(&mut eq, |s| {
        *s = with_band(s.clone(), 1, bell(998.3143, 0.0, 1.0));
    });
    // The first sequence: Copy, a notch, Undo.
    eq.copy_slot();
    let copied = eq.snapshot.clone();
    assert!(!eq.copy_lit(), "Copy dims it (84)");
    notch(&mut eq, 0.970_920, 0);
    assert!(eq.copy_lit(), "one notch up lights it (200)");
    let _ = eq.step_back().expect("the notch");
    assert_eq!(eq.snapshot, copied, "Undo: every value as Copy copied it");
    assert!(slots_equal(&eq.snapshot, &eq.ab.other));
    assert!(eq.undo.changed_since_start(), "the change flag holds");
    assert!(eq.copy_lit(), "after Undo, Copy stays lit (200)");
    // The second: Copy, a notch, a notch back after the burst window (> 1.2 s), which the
    // gate does not join to the first one's state: a state of its own.
    const GAP_MS: u64 = 1_300;
    const _: () = assert!(GAP_MS > WHEEL_UNDO_GROUP_MS);
    eq.copy_slot();
    assert!(!eq.copy_lit(), "Copy again dims it (84)");
    notch(&mut eq, 0.970_920, 10_000);
    assert!(eq.copy_lit(), "one notch up lights it (200)");
    notch(&mut eq, 1.0, 10_000 + GAP_MS);
    assert_eq!(eq.snapshot, copied, "the notch back: every value as copied");
    assert!(slots_equal(&eq.snapshot, &eq.ab.other));
    assert!(eq.undo.changed_since_start(), "the change flag holds");
    assert!(
        eq.copy_lit(),
        "after the reversed notch, Copy stays lit (200)"
    );
}

// A new state, as a new instance or a session reload, holds A live and B at the
// defaults ("B starts as the default state").
#[test]
fn a_new_state_has_a_live_and_b_at_defaults() {
    let eq = EqState::new(a0());
    assert_eq!(eq.ab, AbSlots::default());
    assert_eq!(eq.ab.active, SlotLetter::A);
    assert_eq!(eq.ab.other, EqSnapshot::default());
}

/// Band 3's dynamics in the dynamics tests: on, range +9 dB, Auto off, Free on.
fn dynamic_band3() -> crate::backend::params::BandDynamics {
    crate::backend::params::BandDynamics {
        on: true,
        auto: false,
        range_db: 9.0,
        free: true,
        ..Default::default()
    }
}

// A band's dynamics are part of a slot: a switch from a live slot whose band 3 is dynamic
// into the default slot sends band 3's Dynamic off and the other changed settings at their
// defaults, and the entered snapshot has band 3 static; switching back sends them back; the
// Undo of a switch brings them back in one step.
#[test]
fn a_switch_sends_and_restores_band_dynamics() {
    use crate::backend::params::BandDynamics;
    let mut live = with_band(EqSnapshot::default(), 3, bell(1000.0, 4.0, 1.5));
    live.dynamics[2] = dynamic_band3();
    let dynamics_of = |sent: &[(ParamId, ParamValue)]| -> Vec<(BandParam, ParamValue)> {
        sent.iter()
            .filter_map(|&(p, v)| match p {
                ParamId::Band(band, bp) if band == b(2) && BandParam::ALL[8..].contains(&bp) => {
                    Some((bp, v))
                }
                _ => None,
            })
            .collect()
    };
    let off = [
        (BandParam::Dynamic, ParamValue::Bool(false)),
        (BandParam::Auto, ParamValue::Bool(true)),
        (BandParam::Range, ParamValue::Float(-6.0)),
        (BandParam::DetFree, ParamValue::Bool(false)),
    ];
    let on = [
        (BandParam::Dynamic, ParamValue::Bool(true)),
        (BandParam::Auto, ParamValue::Bool(false)),
        (BandParam::Range, ParamValue::Float(9.0)),
        (BandParam::DetFree, ParamValue::Bool(true)),
    ];
    let mut eq = EqState::new(live.clone());
    assert_eq!(dynamics_of(&eq.switch_slot()), off);
    assert_eq!(
        eq.snapshot.dynamics[2],
        BandDynamics::default(),
        "entered B: static"
    );
    assert_eq!(eq.ab.other.dynamics[2], dynamic_band3(), "A keeps them");
    assert_eq!(dynamics_of(&eq.switch_slot()), on);
    assert_eq!(eq.snapshot, live, "back in A: as it was");

    let mut eq = EqState::new(live.clone());
    let _ = eq.switch_slot();
    let past = eq.undo.past.len();
    let undone = eq.step_back().expect("the switch");
    assert_eq!(dynamics_of(&undone), on);
    assert_eq!(eq.undo.past.len(), past - 1, "one undo step");
    assert_eq!((eq.ab.active, &eq.snapshot), (SlotLetter::A, &live));
}

// `slots_equal` compares a used band's dynamics at the host's storage precision (range within
// 1e-4 dB) and the switches exactly; an unused band's dynamics never count.
#[test]
fn slots_equal_compares_a_used_bands_dynamics() {
    let a = a0();
    let with = |change: fn(&mut crate::backend::params::BandDynamics), band: usize| {
        let mut x = a.clone();
        change(&mut x.dynamics[band]);
        (slots_equal(&a, &x), slots_equal(&x, &a))
    };
    assert_eq!(with(|d| d.range_db = -6.0 + 2e-4, 0), (false, false));
    assert_eq!(with(|d| d.range_db = -6.0 + 0.5e-4, 0), (true, true));
    assert_eq!(with(|d| d.on = true, 0), (false, false));
    assert_eq!(with(|d| d.low_hz = 100.002, 0), (false, false));
    assert_eq!(with(|d| d.low_hz = 100.0005, 0), (true, true));
    assert_eq!(
        with(|d| *d = dynamic_band3(), 5),
        (true, true),
        "band 6 unused"
    );
    assert_eq!(with(|d| d.range_db = -6.0 + 2e-4, 5), (true, true));
}
