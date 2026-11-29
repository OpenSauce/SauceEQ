//! Gain-Q's two laws against measured rows. Every
//! expected value is a literal from the Gain-Q phi fit or printed by
//! its vector script (section 1 the Q → gain vectors, section 3 the
//! gain → Q rows), pasted as printed.
// Tests may index and panic: a panic is a failed test.
#![allow(clippy::indexing_slicing, clippy::panic)]

use super::*;

/// One read-back step (3.815e-6 dB) plus margin; the law's largest error on
/// the vectors is 2.25e-6 dB.
const TOL_DB: f64 = 4e-6;

/// The vector script's section 1, as printed: `(g0_db, q0, q, g_db, trace)`, a Q gesture's press gain and Q,
/// the Q read back and the gain read back (measured, Gain-Q on, repeat 1).
// The script's output is pasted verbatim, one row per line, so it can be diffed against the script.
#[rustfmt::skip]
const Q_TO_GAIN: [(f64, f64, f64, f64, &str); 29] = [
    (6.0, 1.0, 0.025, 5.545597076416016, "t6b-down r1 qdown-released"),
    (6.0, 1.0, 0.03233249270988923, 5.545597076416016, "t6b-floor r1 floor-released"),
    (6.0, 1.0, 0.29108639820653154, 5.545597076416016, "t6b-floor r1 floor-held-75"),
    (6.0, 1.0, 0.3148547146780357, 5.545734405517578, "t6b-floor r1 floor-held-70"),
    (6.0, 1.0, 0.3708718460437775, 5.553493499755859, "t6b-floor r1 floor-held-60"),
    (6.0, 1.0, 0.4368552217125641, 5.5731658935546875, "t6b-floor r1 floor-held-50"),
    (6.0, 1.0, 0.5194519003005333, 5.606925964355469, "t6b-down r1 qdown-held-02-40"),
    (6.0, 1.0, 0.7470475915059298, 5.7210693359375, "t6b-down r1 qdown-held-01-20"),
    (6.0, 1.0, 0.9371000976296595, 5.879230499267578, "t6b-path r1 a-released"),
    (6.0, 1.0, 0.9709201047968907, 5.9463348388671875, "t6b-wheel r1 dot-notch-up"),
    (6.0, 1.0, 0.9853527818994021, 5.973411560058594, "t6b-wheel r1 knob-notch-down"),
    (6.0, 1.0, 1.0148647250967704, 6.0261077880859375, "t6b-wheel r1 knob-notch-up"),
    (6.0, 1.0, 1.029950863165196, 6.051746368408203, "t6b-wheel r1 dot-notch-down"),
    (6.0, 1.0, 1.338602803047873, 6.437343597412109, "t6b-q1 r1 qup-held-01-20"),
    (6.0, 1.0, 2.76631482147393, 7.034942626953125, "t6b-q1 r1 qup-held-03-60"),
    (12.0, 1.0, 5.742611133128116, 14.559951782226562, "t6-qfine-g12 r1 qfine-held-01-60"),
    (-6.0, 1.0, 10.848652121625712, -7.371112823486328, "t6-qfine-gm6 r1 qfine-held-05-100"),
    (6.0, 1.0, 16.476069038260864, 7.40191650390625, "t6-qfine-g6 r1 qfine-held-08-130"),
    (6.0, 1.0, 40.0, 7.432300567626953, "t6b-q1 r1 qup-released"),
    (12.0, 1.0, 40.0, 14.864601135253906, "t6-qfine-g12 r1 qfine-released"),
    (-6.0, 1.0, 40.0, -7.432300567626953, "t6-qfine-gm6 r1 qfine-released"),
    (6.0, 0.5000000549618661, 0.6687848408545944, 6.0817413330078125, "t6b-q05 r1 qup-held-01-20"),
    (6.0, 0.5000000549618661, 0.9618101393161625, 6.330425262451172, "t6b-q05 r1 qup-held-02-40"),
    (6.0, 0.5000000549618661, 40.0, 7.833950042724609, "t6b-q05 r1 qup-released"),
    (6.0, 2.000000219901259, 2.675980613910582, 6.185798645019531, "t6b-q2 r1 qup-held-01-20"),
    (6.0, 2.000000219901259, 40.0, 6.600406646728516, "t6b-q2 r1 qup-released"),
    (6.0, 3.999999120610288, 11.052870261679848, 6.187129974365234, "t6b-q4 r1 qup-held-03-60"),
    (6.0, 3.999999120610288, 40.0, 6.246578216552734, "t6b-q4 r1 qup-released"),
    (7.423469543457031, 27.643113909071708, 1.006373272876725, 5.67626953125, "t6b-path r1 b-down-released"),
];

/// The vector script's section 3, as printed: `(g0_db, q0, g_db, h, trace)`, a gain gesture's press gain and
/// Q, the gain read back and the Q host value read back (measured, Gain-Q on, both repeats).
// The script's output is pasted verbatim, one row per line, so it can be diffed against the script.
#[rustfmt::skip]
const GAIN_TO_Q: [(f64, f64, f64, f64, &str); 42] = [
    (12.0, 1.0, 10.91891860961914, 0.4956129789352417, "t6-g12-q1 r1 drag-m20"),
    (12.0, 1.0, 9.837837219238281, 0.4913545250892639, "t6-g12-q1 r1 drag-m40"),
    (12.0, 1.0, 7.6756744384765625, 0.48326441645622253, "t6-g12-q1 r1 drag-m80"),
    (12.0, 1.0, 13.08108139038086, 0.5045073628425598, "t6-g12-q1 r1 drag-p20"),
    (12.0, 1.0, 9.837837219238281, 0.4913545250892639, "t6-g12-q1 r1 rt-held-down40"),
    (12.0, 1.0, 12.0, 0.5, "t6-g12-q1 r1 rt-held-back"),
    (12.0, 1.0, 12.0, 0.5, "t6-g12-q1 r1 rt-released"),
    (12.0, 1.0, 10.91891860961914, 0.4956129789352417, "t6-g12-q1 r2 drag-m20"),
    (12.0, 1.0, 9.837837219238281, 0.4913545250892639, "t6-g12-q1 r2 drag-m40"),
    (12.0, 1.0, 7.6756744384765625, 0.48326441645622253, "t6-g12-q1 r2 drag-m80"),
    (12.0, 1.0, 13.08108139038086, 0.5045073628425598, "t6-g12-q1 r2 drag-p20"),
    (12.0, 1.0, 9.837837219238281, 0.4913545250892639, "t6-g12-q1 r2 rt-held-down40"),
    (12.0, 1.0, 12.0, 0.5, "t6-g12-q1 r2 rt-held-back"),
    (12.0, 1.0, 12.0, 0.5, "t6-g12-q1 r2 rt-released"),
    (12.0, 3.999999120610288, 10.91891860961914, 0.6835147738456726, "t6-g12-q4 r1 drag-m20"),
    (12.0, 3.999999120610288, 9.837837219238281, 0.6792563199996948, "t6-g12-q4 r1 drag-m40"),
    (12.0, 3.999999120610288, 7.6756744384765625, 0.6711662411689758, "t6-g12-q4 r1 drag-m80"),
    (12.0, 3.999999120610288, 13.08108139038086, 0.6924091577529907, "t6-g12-q4 r1 drag-p20"),
    (12.0, 3.999999120610288, 10.91891860961914, 0.6835147738456726, "t6-g12-q4 r2 drag-m20"),
    (12.0, 3.999999120610288, 9.837837219238281, 0.6792563199996948, "t6-g12-q4 r2 drag-m40"),
    (12.0, 3.999999120610288, 7.6756744384765625, 0.6711662411689758, "t6-g12-q4 r2 drag-m80"),
    (12.0, 3.999999120610288, 13.08108139038086, 0.6924091577529907, "t6-g12-q4 r2 drag-p20"),
    (12.0, 0.5000000549618661, 10.91891860961914, 0.40166208148002625, "t6-g12-q05 r1 drag-m20"),
    (12.0, 0.5000000549618661, 9.837837219238281, 0.39740362763404846, "t6-g12-q05 r1 drag-m40"),
    (12.0, 0.5000000549618661, 7.6756744384765625, 0.3893135190010071, "t6-g12-q05 r1 drag-m80"),
    (12.0, 0.5000000549618661, 13.08108139038086, 0.410556435585022, "t6-g12-q05 r1 drag-p20"),
    (12.0, 0.5000000549618661, 10.91891860961914, 0.40166208148002625, "t6-g12-q05 r2 drag-m20"),
    (12.0, 0.5000000549618661, 9.837837219238281, 0.39740362763404846, "t6-g12-q05 r2 drag-m40"),
    (12.0, 0.5000000549618661, 7.6756744384765625, 0.3893135190010071, "t6-g12-q05 r2 drag-m80"),
    (12.0, 0.5000000549618661, 13.08108139038086, 0.410556435585022, "t6-g12-q05 r2 drag-p20"),
    (0.0, 1.0, -1.0810813903808594, 0.5016621351242065, "t6-g0-q1 r1 drag-m20"),
    (0.0, 1.0, -2.1621627807617188, 0.5040926933288574, "t6-g0-q1 r1 drag-m40"),
    (0.0, 1.0, -4.324323654174805, 0.5100773572921753, "t6-g0-q1 r1 drag-m80"),
    (0.0, 1.0, 1.0810813903808594, 0.5016621351242065, "t6-g0-q1 r1 drag-p20"),
    (0.0, 1.0, -1.0810813903808594, 0.5016621351242065, "t6-g0-q1 r2 drag-m20"),
    (0.0, 1.0, -2.1621627807617188, 0.5040926933288574, "t6-g0-q1 r2 drag-m40"),
    (0.0, 1.0, -4.324323654174805, 0.5100773572921753, "t6-g0-q1 r2 drag-m80"),
    (0.0, 1.0, 1.0810813903808594, 0.5016621351242065, "t6-g0-q1 r2 drag-p20"),
    (12.0, 1.0, 12.200004577636719, 0.500825047492981, "t6-gestures r1 knob-notch-up"),
    (12.200004577636719, 1.0061055649307424, 12.0, 0.5, "t6-gestures r1 knob-notch-down"),
    (12.0, 1.0, 12.200004577636719, 0.500825047492981, "t6-gestures r2 knob-notch-up"),
    (12.200004577636719, 1.0061055649307424, 12.0, 0.5, "t6-gestures r2 knob-notch-down"),
];

/// One float32 step of `h` above it (numpy's `spacing`, as gainq-vectors.py §3 measures).
fn f32_step(h: f64) -> f64 {
    let x = h as f32;
    f64::from(f32::from_bits(x.to_bits() + 1)) - f64::from(x)
}

/// The Q → gain law with the press reference left off the knob's grid.
fn gain_unsnapped(g0_db: f64, q0: f64, q: f64) -> f64 {
    g0_db * (1.0 + phi(h(q)) - phi(h(q0)))
}

#[test]
fn q_to_gain_vectors() {
    for (g0, q0, q, g, trace) in Q_TO_GAIN {
        let got = gain_after_q(g0, q0, q);
        assert!(
            (got - g).abs() <= TOL_DB,
            "{trace}: ({g0}, {q0}, {q}) gave {got}, measured {g} (Δ {:e})",
            got - g
        );
    }
}

#[test]
fn q_to_gain_reference_is_snapped() {
    // Without the snap, each of vectors 22 – 28 (a typed start Q) misses, by
    // 9.6e-6 … 3.8e-5 dB, so the vectors see the snap.
    let misses = Q_TO_GAIN[21..28]
        .iter()
        .filter(|&&(g0, q0, q, g, _)| (gain_unsnapped(g0, q0, q) - g).abs() > TOL_DB)
        .count();
    assert_eq!(misses, 7, "the unsnapped law passes a typed-start vector");
    // §1.5: typed Q 0.5, 2 and 4 sit at 14617.7677, 21382.2334 and 24764.4646 / 36000.
    assert_eq!(snap(h(0.5000000549618661)), 14618.0 / 36000.0);
    assert_eq!(snap(h(2.000000219901259)), 21382.0 / 36000.0);
    assert_eq!(snap(h(3.999999120610288)), 24764.0 / 36000.0);
}

#[test]
fn gain_to_q_rows() {
    for (g0, q0, g, h_read, trace) in GAIN_TO_Q {
        let got = h(q_after_gain(g0, q0, g));
        let step = f32_step(h_read);
        assert!(
            (got - h_read).abs() <= step,
            "{trace}: ({g0}, {q0}, {g}) gave h {got}, measured {h_read} ({:.2} steps)",
            (got - h_read) / step
        );
    }
}

#[test]
fn h_of_q() {
    // Q = 0.025 · 1600^h; Q 1 is h 0.5, Q 40 is h 1.
    assert!(h(0.025).abs() <= 1e-15);
    assert!((h(1.0) - 0.5).abs() <= 1e-15);
    assert!((h(40.0) - 1.0).abs() <= 1e-15);
    assert!((q_of_h(0.5) - 1.0).abs() <= 1e-15);
    assert_eq!(q_of_h(0.0), 0.025);
    assert_eq!(q_of_h(1.0), 40.0);
    assert_eq!(Q_MAX, 40.0);
}

#[test]
fn k_literal_and_formula() {
    // K = 0.317 · (1 − exp(−9.1 · 0.016)) / 0.146² = 2.0150314775634666. The
    // round 2.015 still passes the vectors at 4e-6 dB (§1.6), so K is pinned here.
    assert!((K - 2.0150314775634666).abs() <= 1e-12);
    let formula = -F * (1.0 - (-BETA * (H_X - H_E)).exp()) / ((H_X - H_F) * (H_X - H_F));
    assert!(
        (K - formula).abs() <= 1e-12,
        "K {K} against its formula {formula}"
    );
}

#[test]
fn phi_pieces() {
    // §1.4: the floor, −0.317, below h 0.34 (Q 0.307143), and the parabola's vertex on it.
    assert_eq!(phi(0.0), -0.317);
    assert_eq!(phi(0.2), -0.317);
    assert_eq!(phi(0.34), -0.317);
    // §1.3: the exponential's slope through Q 1 is 2.19552 per unit h.
    let d = 1e-7;
    let slope_q1 = (phi(0.5 + d) - phi(0.5 - d)) / (2.0 * d);
    assert!(
        (slope_q1 - 2.19552).abs() <= 6e-6,
        "slope at Q 1 {slope_q1}"
    );
    // §1.8: the parabola rises above the exponential again from h 0.7146; Φ stays on the
    // exponential there (vectors 19 – 28 reach Q 40).
    assert!(phi(0.9) < F + K * (0.9 - H_F) * (0.9 - H_F));
}

#[test]
fn phi_join_inferred() {
    // INFERRED: the join J1 at h 0.486 (trace D1).
    // §1.7: the pieces meet at h 0.486 with a kink, slope 0.58839 below and 2.49383 above.
    let d = 1e-8;
    let below = (phi(H_X - d) - phi(H_X - 2.0 * d)) / d;
    let above = (phi(H_X + 2.0 * d) - phi(H_X + d)) / d;
    assert!(
        (below - 0.58839).abs() <= 6e-6,
        "slope below the join {below}"
    );
    assert!(
        (above - 2.49383).abs() <= 6e-6,
        "slope above the join {above}"
    );
    assert!((phi(H_X) - (F + K * (H_X - H_F) * (H_X - H_F))).abs() <= 1e-15);
    // §1.7 (J2's numbers): at h 0.47 Φ is the parabola's −0.282946, not the floor.
    assert!((phi(0.47) - -0.282946).abs() <= 5e-7);
}

#[test]
fn d1_prediction_inferred() {
    // INFERRED: J1's predictions for trace D1 (gainq-vectors.py
    // §2): +24 dB at Q 1, Q-knob notches of 72 grid units down, each its own press. Notch 8
    // (h 0.484) +23.197074 dB, notch 15 (h 0.470) +23.018361 dB (printed to 6 decimals).
    let mut g = 24.0;
    let mut q_prev = 1.0;
    for n in 1..=15 {
        let q = q_of_h(f64::from(18000 - 72 * n) / 36000.0);
        g = gain_after_q(g, q_prev, q);
        q_prev = q;
        match n {
            8 => assert!((g - 23.197074).abs() <= 1e-6, "notch 8: {g}"),
            15 => assert!((g - 23.018361).abs() <= 1e-6, "notch 15: {g}"),
            _ => {}
        }
    }
}

#[test]
fn zero_db_stays_zero() {
    // Measured: a Q drag from 0 dB leaves the gain at 0.
    for q in [0.025, 0.3, 0.9, 1.5, 40.0] {
        assert_eq!(
            gain_after_q(0.0, 1.0, q).to_bits(),
            0.0_f64.to_bits(),
            "Q {q}"
        );
    }
}

#[test]
fn zero_travel_is_identity() {
    // Review §C condition 2: a driving value equal to its press value returns the press's
    // coupled value bit for bit, with Q off the 1/36000 grid (SauceEQ's Q is any f64).
    let gains = [12.0, -6.0, 30.0, -30.0, 0.0, -0.0, 7.423469543457031, 0.1];
    let qs = [
        1.0,
        1.2345678901234,
        0.7,
        0.3333333,
        2.000000219901259,
        39.9,
        0.025,
        40.0,
    ];
    for g0 in gains {
        for q0 in qs {
            assert_eq!(
                gain_after_q(g0, q0, q0).to_bits(),
                g0.to_bits(),
                "Q → gain, ({g0}, {q0})"
            );
            assert_eq!(
                q_after_gain(g0, q0, g0).to_bits(),
                q0.to_bits(),
                "gain → Q, ({g0}, {q0})"
            );
        }
    }
}

#[test]
fn driving_value_clamped_first() {
    // Review §C condition 1: the law takes the driving value after its clamp.
    // INFERRED: the driving value's clamp (trace: a dot drag past +30 dB).
    for (g0, q0) in [(6.0, 1.0), (-12.0, 0.5), (24.0, 3.0)] {
        assert_eq!(
            gain_after_q(g0, q0, 100.0).to_bits(),
            gain_after_q(g0, q0, 40.0).to_bits()
        );
        assert_eq!(
            gain_after_q(g0, q0, 0.001).to_bits(),
            gain_after_q(g0, q0, 0.025).to_bits()
        );
        assert_eq!(
            q_after_gain(g0, q0, 45.0).to_bits(),
            q_after_gain(g0, q0, 30.0).to_bits()
        );
        assert_eq!(
            q_after_gain(g0, q0, -45.0).to_bits(),
            q_after_gain(g0, q0, -30.0).to_bits()
        );
    }
    // From +30 dB a gain driven past +30 is no travel: Q stays bit for bit.
    assert_eq!(
        q_after_gain(30.0, 1.2345, 35.0).to_bits(),
        1.2345_f64.to_bits()
    );
    // From Q 40 a Q driven past 40 is no travel: the gain stays bit for bit.
    assert_eq!(gain_after_q(12.5, 40.0, 50.0).to_bits(), 12.5_f64.to_bits());
}

#[test]
fn result_clamped_inferred() {
    // INFERRED: the coupled value's clamp (trace D5).
    // §3 D5: +28 dB at Q 1 dragged to Q 40 — the law gives +34.684073, +30 is kept.
    assert!((gain_unsnapped(28.0, 1.0, 40.0) - 34.684073).abs() <= 1e-6);
    assert_eq!(gain_after_q(28.0, 1.0, 40.0), 30.0);
    assert_eq!(gain_after_q(-28.0, 1.0, 40.0), -30.0);
    // D5's second press, from the clamped +30 at Q 40 back to Q 1: +22.838493.
    assert!((gain_after_q(30.0, 40.0, 1.0) - 22.838493).abs() <= 1e-6);
    // gain → Q: 0 → 30 dB moves h by 1 / 8, past h 1 from Q 39 and below h 0 from Q 0.03.
    assert_eq!(q_after_gain(0.0, 39.0, 30.0), 40.0);
    assert_eq!(q_after_gain(30.0, 0.03, 0.0), 0.025);
}

#[test]
fn nan_driving_value_moves_nothing() {
    assert_eq!(
        gain_after_q(6.0, 1.0, f64::NAN).to_bits(),
        6.0_f64.to_bits()
    );
    assert_eq!(
        q_after_gain(6.0, 1.0, f64::NAN).to_bits(),
        1.0_f64.to_bits()
    );
}
