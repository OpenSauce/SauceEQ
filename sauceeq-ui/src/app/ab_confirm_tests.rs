//! A/B while the host has not taken the UI's writes, through
//! `SauceApp::update` on a mock backend. Part 1, the guard: while
//! [`ParamBackend::writes_pending`] is true (`MockBackend::set_writes_pending`), A/B, Copy, an
//! Undo / Redo of a switch and a preset load do nothing. Part 2, the rollback: when the host took
//! none of a slot transition's writes ([`SetOutcome::Ignored`], `MockBackend::set_host_outcome`,
//! with `host_replace` for the host's old values winning) and the switch entry is still in its
//! history, `HostChanged` takes the transition back, with every edit made on top of it.
//! A transition's pending-switch record, and
//! the next editor (`SauceApp::new`) resolving one left by an editor closed before the outcome.
//! Throughout a SauceEQ safety rule for a host that drops its writes. The plug-in's own backend
//! is tested in `sauceeq-plugin/src/backend.rs`
//! (`fix_ab_confirm_*`, `fix_ab_close_*`, `risk_ab_*`).

use sauceeq_dsp::band::{BandParams, Shape};

use crate::backend::{BandSlot, EqSnapshot, ParamId, ParamValue};

pub(crate) fn bell(freq_hz: f64, gain_db: f64) -> BandSlot {
    let params = BandParams {
        freq_hz,
        gain_db,
        q: 1.0,
        ..BandParams::default_for(Shape::Bell)
    };
    BandSlot {
        used: true,
        params,
        solo: false,
    }
}

/// Slot A: B1 Bell 1 kHz +6 dB, Q 1 (A0, as `ab_tests.rs`).
pub(crate) fn a0() -> EqSnapshot {
    let mut s = EqSnapshot::default();
    s.bands[0] = bell(1000.0, 6.0);
    s
}

// The per-parameter comparison is `slots_equal`'s, parameter by
// parameter: for every host parameter, a slot moved in that parameter alone — by 0.5e-4 and 2e-4
// (absolute), by 0.5e-5 and 2e-5 (relative), a switch flipped, another shape, a slope one f32 step
// or 0.01 dB/oct off or Brickwall — compares the same both ways (band 1 and 2 used, the rest unused: their parameters but `Used` never count).
#[test]
fn fix_ab_close_r1_host_value_same_is_slots_equal_per_parameter() {
    use super::host_value_same;
    use crate::backend::ab::through_host;
    use crate::model::slots_equal;
    use sauceeq_dsp::band::Slope;
    let mut base = a0();
    base.bands[1] = bell(5000.0, 2.0);
    let mut checked = 0;
    for p in ParamId::all().into_iter().filter(|&p| through_host(p)) {
        let moved: Vec<ParamValue> = match base.get(p) {
            ParamValue::Float(x) => [x + 0.5e-4, x + 2e-4, x * (1.0 + 0.5e-5), x * (1.0 + 2e-5)]
                .map(ParamValue::Float)
                .to_vec(),
            ParamValue::Bool(x) => vec![ParamValue::Bool(!x)],
            ParamValue::Shape(_) => vec![ParamValue::Shape(Shape::HighShelf)],
            // One f32 step off (a host re-read: the same), 0.01 dB/oct off (a change).
            ParamValue::Slope(Slope::DbPerOct(x)) => vec![
                ParamValue::Slope(Slope::DbPerOct(x.next_up())),
                ParamValue::Slope(Slope::DbPerOct(x + 0.01)),
                ParamValue::Slope(Slope::Brickwall),
            ],
            ParamValue::Slope(_) => vec![ParamValue::Slope(Slope::Brickwall)],
            ParamValue::Int(x) => vec![ParamValue::Int(x + 1)],
        };
        for v in moved {
            let mut other = base.clone();
            assert!(other.set(p, v), "{p:?} {v:?}");
            let (one, all) = (
                host_value_same(p, &base, &other),
                slots_equal(&base, &other),
            );
            assert_eq!(one, all, "{p:?} moved to {v:?}");
            assert!(
                ParamId::all()
                    .into_iter()
                    .all(|q| q == p || host_value_same(q, &base, &other))
            );
            checked += usize::from(!one);
        }
    }
    // Band 1's and 2's frequency, gain and Q outside the tolerance, their five switches and enums,
    // and the output's two gains and three switches, at least.
    assert!(checked >= 2 * 6 + 2 + 3, "{checked} differing moves");
}

// The left switch read by slope alone: the left slot at an in-between slope (61.2), the entered
// one at 90.001. A host holding the left slope one f32 step off (its slope index's round-off) is
// the switch that never landed; holding the entered slope one step off, it landed; a slope
// 0.01 dB/oct from the left one is neither (rewritten since): the pair as stored.
#[test]
fn a_slope_one_f32_step_off_reads_as_the_slot_it_came_from() {
    use super::{LeftSwitch, left_switch_seen};
    use sauceeq_dsp::band::Slope;
    let with_slope = |db: f32| {
        let mut s = a0();
        s.bands[0].params.slope = Slope::DbPerOct(db);
        s
    };
    let (left, entered) = (with_slope(61.2), with_slope(90.001));
    for (live, seen) in [
        (61.2f32.next_up(), LeftSwitch::NeverLanded),
        (61.2f32.next_down(), LeftSwitch::NeverLanded),
        (90.001f32.next_up(), LeftSwitch::Landed),
        (90.001f32.next_down(), LeftSwitch::Landed),
        (61.21, LeftSwitch::Landed),
        (61.19, LeftSwitch::Landed),
    ] {
        let live_slot = with_slope(live);
        assert_eq!(
            left_switch_seen(&live_slot, &left, &entered),
            seen,
            "{live}"
        );
    }
    let one_step = with_slope(61.2f32.next_up());
    assert_eq!(
        left_switch_seen(&left, &left, &one_step),
        LeftSwitch::Tie,
        "two slots one f32 step apart hold the same host values"
    );
}
