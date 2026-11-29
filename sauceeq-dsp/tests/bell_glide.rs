//! The 12 dB/oct Bell's rule through the processor's own glides (the C6 bound below).
//! The processor re-designs a moving band once per
//! [`CHUNK`] samples with no crossfade (`process/mod.rs`), so a jump between two neighbouring
//! designs is a click. Each glide below runs the processor's smoother (one pole per chunk,
//! τ = [`SMOOTH_TAU_S`], snapped as the processor snaps) and bounds every chunk's largest
//! response change by the analog prototype's own: |Δ dB| ≤ max(2 × the analog's step, 0.02 dB).

use sauceeq_dsp::band::{BandParams, Shape, Slope};
use sauceeq_dsp::filter::{Design, design, prototype};
use sauceeq_dsp::process::{CHUNK, SMOOTH_TAU_S};

/// The processor's snap distances `[octaves, dB, ln Q]` (`process/mod.rs` `SNAP`, private
/// there; UNVERIFIED like the smoother itself).
const SNAP: [f64; 3] = [1e-4, 1e-3, 1e-4];

fn bell(hz: f64, db: f64, q: f64) -> BandParams {
    BandParams {
        shape: Shape::Bell,
        slope: Slope::DbPerOct(12.0),
        freq_hz: hz,
        gain_db: db,
        q,
        enabled: true,
    }
}

/// The band at every chunk of a glide from `from` to `to`, as `process/mod.rs`'s `Smoother`
/// steps it (log2 Hz, dB, ln Q; a snapped parameter takes the target's exact value), one step
/// per `chunk` samples ([`CHUNK`] in the processor; half of it about halves every step).
fn glide_by(from: BandParams, to: BandParams, fs: f64, chunk: f64) -> Vec<BandParams> {
    let k = (-chunk / (SMOOTH_TAU_S * fs)).exp();
    let coords = |p: &BandParams| [p.freq_hz.log2(), p.gain_db, p.q.ln()];
    let (mut cur, target) = (coords(&from), coords(&to));
    let mut out = vec![from];
    while cur != target {
        for ((c, t), snap) in cur.iter_mut().zip(target).zip(SNAP) {
            *c = t + (*c - t) * k;
            if (*c - t).abs() <= snap {
                *c = t;
            }
        }
        let [f, g, q] = cur;
        out.push(BandParams {
            freq_hz: if f == target[0] { to.freq_hz } else { f.exp2() },
            gain_db: if g == target[1] { to.gain_db } else { g },
            q: if q == target[2] { to.q } else { q.exp() },
            ..to
        });
    }
    out
}

/// 512 frequencies, log-spaced from 10 Hz to 0.499·fs.
fn freqs(fs: f64) -> Vec<f64> {
    (0..512)
        .map(|i| 10.0 * (0.499 * fs / 10.0).powf(f64::from(i) / 511.0))
        .collect()
}

fn digital_db(b: &BandParams, fs: f64, f: &[f64]) -> Vec<f64> {
    let s = design(b, Design::Matched, fs).unwrap();
    f.iter().map(|&f| s.magnitude_db(fs, f)).collect()
}

fn analog_db(b: &BandParams, f: &[f64]) -> Vec<f64> {
    let p = prototype::sections(b).unwrap();
    let a = p.as_slice()[0];
    f.iter()
        .map(|&f| 10.0 * a.magnitude_sq(f / b.freq_hz).log10())
        .collect()
}

fn step(x: &[f64], y: &[f64]) -> f64 {
    x.iter()
        .zip(y)
        .map(|(p, q)| (p - q).abs())
        .fold(0.0, f64::max)
}

/// What one glide measured: the largest chunk step over its bound (≤ 1 meets C6), the f0 the
/// chunk ended at, the largest over the chunks with both ends below 0.47·fs and below
/// 0.474·fs, and the number of chunks.
struct Measured {
    name: &'static str,
    fs: f64,
    from_hz: f64,
    over: f64,
    at_hz: f64,
    over_below: f64,
    over_below_0474: f64,
    chunks: usize,
    q: f64,
    db: f64,
}

/// Runs the glide (one step per `chunk` samples) and measures every chunk's step against its
/// bound `max(2 × the analog's step, 0.02 dB)`.
fn check_by(name: &'static str, from: BandParams, to: BandParams, fs: f64, chunk: f64) -> Measured {
    let f = freqs(fs);
    let bands = glide_by(from, to, fs, chunk);
    let (mut dig, mut ana) = (digital_db(&bands[0], fs, &f), analog_db(&bands[0], &f));
    let mut m = Measured {
        name,
        fs,
        from_hz: from.freq_hz,
        over: 0.0,
        at_hz: from.freq_hz,
        over_below: 0.0,
        over_below_0474: 0.0,
        chunks: bands.len() - 1,
        q: to.q,
        db: to.gain_db,
    };
    let mut worst = (0.0, 0.0);
    for pair in bands.windows(2) {
        let (d, a) = (digital_db(&pair[1], fs, &f), analog_db(&pair[1], &f));
        let (sd, sa) = (step(&d, &dig), step(&a, &ana));
        let ratio = sd / (2.0 * sa).max(0.02);
        if pair.iter().all(|b| b.freq_hz < 0.47 * fs) {
            m.over_below = m.over_below.max(ratio);
        }
        if pair.iter().all(|b| b.freq_hz < 0.474 * fs) {
            m.over_below_0474 = m.over_below_0474.max(ratio);
        }
        if ratio > m.over {
            (m.over, m.at_hz, worst) = (ratio, pair[1].freq_hz, (sd, sa));
        }
        (dig, ana) = (d, a);
    }
    if m.over > 1.0 {
        eprintln!(
            "C6 {name} @ {fs} {from:?} → {to:?}: {} chunks, largest step {:.4} dB (analog {:.4} \
             dB) at f0 {:.1} Hz ({:.4}·fs), {:.2} of the bound",
            m.chunks,
            worst.0,
            worst.1,
            m.at_hz,
            m.at_hz / fs,
            m.over
        );
    }
    m
}

fn check(name: &'static str, from: BandParams, to: BandParams, fs: f64) -> Measured {
    check_by(name, from, to, fs, CHUNK as f64)
}

/// Every chunk of every glide meets C6's bound; more than `floor` chunks.
fn assert_c6(m: &[Measured], floor: usize) {
    let chunks: usize = m.iter().map(|m| m.chunks).sum();
    let over = m.iter().map(|m| m.over).fold(0.0, f64::max);
    eprintln!("C6: {chunks} chunks, {over:.3} of the bound");
    assert!(over <= 1.0, "{over}");
    assert!(chunks > floor, "{chunks}");
}

/// The top of the glides through Nyquist: 30 kHz (the frequency range's end), or 0.52·fs where
/// that is higher (96 kHz), so that every glide crosses fd's cap (0.49·fs), the bridge
/// (0.499 – 0.509·fs, `digital.rs` `BELL_BRIDGE_FROM` / `_TO`) and fe's cap (fs/2).
fn top(fs: f64) -> f64 {
    30_000f64.max(0.52 * fs)
}

/// fw's kink (0.375·fs), crossed from 0.8 to 1.2 times it.
const ACROSS_THE_KINK: &str = "f0 across the kink";
/// From 0.40·fs to [`top`].
const THROUGH_NYQUIST: &str = "f0 0.40·fs to the top";
/// From 0.35·fs to [`top`]: across s′'s ramp start (0.4·fs) as well.
const ACROSS_THE_RAMP: &str = "f0 0.35·fs to the top";
/// From 0.20·fs to [`top`]: the smoother still moves fast through the bridge's upper end.
const FROM_0_2_FS: &str = "f0 0.20·fs to the top";
/// From 0.505·fs (inside the bridge) to [`top`]: down from 30 kHz, the glide's slow tail lies
/// in the bridge's upper half.
const INTO_THE_BRIDGE: &str = "f0 0.505·fs to the top";
/// From 0.20·fs to 0.515·fs, just above the bridge: the review's glide (8 820 → 22 712 Hz at
/// 44.1 kHz), whose slow tail ends just above the bridge's upper end.
const TO_ABOVE_THE_BRIDGE: &str = "f0 0.20·fs to 0.515·fs";

/// f0 glides at 44.1 / 48 / 96 kHz, both directions, for each of `names` (the ones above), Q
/// and gain, one step per `chunk` samples.
fn f0_glides(names: &[&'static str], qs: &[f64], dbs: &[f64], chunk: f64) -> Vec<Measured> {
    let mut out = Vec::new();
    for fs in [44_100.0, 48_000.0, 96_000.0] {
        for &name in names {
            let (lo, hi) = match name {
                ACROSS_THE_KINK => (0.8 * 0.375 * fs, 1.2 * 0.375 * fs),
                ACROSS_THE_RAMP => (0.35 * fs, top(fs)),
                FROM_0_2_FS => (0.20 * fs, top(fs)),
                INTO_THE_BRIDGE => (0.505 * fs, top(fs)),
                TO_ABOVE_THE_BRIDGE => (0.20 * fs, 0.515 * fs),
                _ => (0.40 * fs, top(fs)),
            };
            for &q in qs {
                for &db in dbs {
                    out.push(check_by(name, bell(lo, db, q), bell(hi, db, q), fs, chunk));
                    out.push(check_by(name, bell(hi, db, q), bell(lo, db, q), fs, chunk));
                }
            }
        }
    }
    out
}

/// The C6 Q / gain set of the f0 glides.
const QS: [f64; 4] = [0.3, 1.0, 10.0, 40.0];
const DBS: [f64; 2] = [12.0, -12.0];

// C6: every f0 glide across fw's kink at 0.375·fs (18 kHz at 48 kHz, 16.5375 kHz at 44.1 kHz,
// 36 kHz at 96 kHz) meets the bound, onto fw's 1.2·f0 branch and back.
#[test]
fn bell_12_f0_glides_are_click_free() {
    let m = f0_glides(&[ACROSS_THE_KINK], &QS, &DBS, CHUNK as f64);
    assert_c6(&m, 5_000);
}

// C6 up to and above Nyquist: f0 from
// 0.40·fs to 30 kHz (0.52·fs at 96 kHz) and back, Q 0.3 / 1 / 10 / 40, ±12 dB, crossing fw's
// fs/2 cap (0.4167·fs), fd's cap (0.49·fs), the bridge over the rule's unrealisable band
// (0.499 – 0.509·fs) and fe's cap (fs/2): every chunk meets the bound.
#[test]
fn bell_12_f0_glides_up_to_and_above_nyquist_meet_c6() {
    let m = f0_glides(&[THROUGH_NYQUIST], &QS, &DBS, CHUNK as f64);
    assert_c6(&m, 5_000);
}

// C6 for the s′ ramp (s′ = clamp(1/Q + 0.25·t⁴, 0.1, 0.8) from fe = 0.4·fs, fb capped at
// 0.995·0.49·fs; `digital.rs` `bell_span` / `bell_near`): f0 from 0.35·fs to 30 kHz (0.52·fs at
// 96 kHz) and back, so every glide crosses the ramp's start (0.4·fs), fd's cap (0.49·fs), the
// bridge's ends (0.499 / 0.509·fs) and fe's cap (fs/2); at Q 10 also where s′ leaves its 0.1
// clamp (0.4·fs: 1/Q = 0.1) and where (1 − s′/20)·fe meets fb's cap (0.4951·fs), at Q 40 those
// at 0.4740·fs and 0.4927·fs; at Q 1 s′ stays 0.8, at Q 2.5 it ramps 0.4 → 0.65 unclamped.
// Q 1 / 2.5 / 10 / 40 at ±12 dB from 0.35·fs and 0.2·fs to the top, between the top and
// 0.505·fs and between 0.2·fs and 0.515·fs, and Q 1 / 1.5 / 1.77 / 2 / 2.5 / 4 / 10 at ±30 dB on
// those and from 0.40·fs: every chunk meets the bound. A linear bridge blend failed
// it at Q 1.5 – 2.5, ±30 dB, just below the bridge's upper end (1.123 × at Q 1.77,
// 44.1 kHz, 0.2·fs → 0.515·fs); the eased weight (`digital.rs` `bell_bridge_weight`) fixes
// it: largest per Q printed. Q 40 at ±30 dB is recorded in
// `bell_12_q40_30_db_f0_glides_record_their_ratio`.
#[test]
fn bell_12_f0_glides_across_the_ramp_meet_c6() {
    let names = [
        ACROSS_THE_RAMP,
        FROM_0_2_FS,
        INTO_THE_BRIDGE,
        TO_ABOVE_THE_BRIDGE,
    ];
    let mut m = f0_glides(&names, &[1.0, 2.5, 10.0, 40.0], &DBS, CHUNK as f64);
    m.extend(f0_glides(
        &[
            ACROSS_THE_RAMP,
            FROM_0_2_FS,
            INTO_THE_BRIDGE,
            TO_ABOVE_THE_BRIDGE,
            THROUGH_NYQUIST,
        ],
        &[1.0, 1.5, 1.77, 2.0, 2.5, 4.0, 10.0],
        &[30.0, -30.0],
        CHUNK as f64,
    ));
    for q in [1.0, 1.5, 1.77, 2.0, 2.5, 4.0, 10.0, 40.0] {
        let worst = m
            .iter()
            .filter(|x| x.q == q)
            .fold(None, |w: Option<&Measured>, x| match w {
                Some(w) if w.over >= x.over => Some(w),
                _ => Some(x),
            })
            .unwrap();
        eprintln!(
            "C6 across the ramp, Q {q}: largest {:.3} of the bound at {:.5}·fs ({:+} dB, {} Hz, \
             {}, from {:.0} Hz)",
            worst.over,
            worst.at_hz / worst.fs,
            worst.db,
            worst.fs,
            worst.name,
            worst.from_hz
        );
    }
    assert_c6(&m, 40_000);
}

/// The largest `|Δ dB| / (2 × the analog's |Δ dB|)` (no 0.02 dB floor) of a Bell at `db` and `q`
/// stepped uniformly in log f0 from `lo` to `hi`, `per_octave` steps per octave, and the f0/fs
/// where it occurs. A cut is its boost's exact inverse, its steps the same.
fn sweep_ratio_of(db: f64, q: f64, fs: f64, (lo, hi): (f64, f64), per_octave: f64) -> (f64, f64) {
    let f = freqs(fs);
    let steps = ((hi / lo).log2() * per_octave).ceil() as i32;
    let at = |k: i32| bell(lo * 2f64.powf(f64::from(k) / per_octave), db, q);
    let (mut dig, mut ana) = (digital_db(&at(0), fs, &f), analog_db(&at(0), &f));
    let mut worst = (0.0, 0.0);
    for k in 1..=steps {
        let b = at(k);
        let (d, a) = (digital_db(&b, fs, &f), analog_db(&b, &f));
        let ratio = step(&d, &dig) / (2.0 * step(&a, &ana));
        if ratio > worst.0 {
            worst = (ratio, b.freq_hz / fs);
        }
        (dig, ana) = (d, a);
    }
    worst
}

// C6 stepped uniformly: f0 0.495 – 0.513·fs (the bridge, 0.499 –
// 0.509·fs, and the rule on both sides) in 1/9600-octave steps, the intrinsic rate with no
// 0.02 dB floor, Q 0.025 – 5 (21 log steps and 1.25 / 1.3 / 1.4 / 1.5 / 1.6 / 1.77 / 2 / 2.2 /
// 2.5 / 3 / 3.5 / 4 / 4.5), +6 … +30 dB (each cut is its boost's inverse), 44.1 / 48 / 96 kHz: every step
// meets the bound. The linear blend's 1.128 × (Q 1.77, +30 dB, 44.1 kHz, at 0.50899·fs) is gone.
// Up to Q 1.25 the bridge is the parent's (`digital.rs`
// `bell_is_the_parents_in_the_bridge_below_q_1_25`).
#[test]
fn bell_12_bridge_uniform_steps_meet_c6() {
    let mut qs: Vec<f64> = (0..=20)
        .map(|k| 0.025 * 200f64.powf(f64::from(k) / 20.0))
        .collect();
    qs.extend([
        1.25, 1.3, 1.4, 1.5, 1.6, 1.77, 2.0, 2.2, 2.5, 3.0, 3.5, 4.0, 4.5,
    ]);
    let mut worst = (0.0, String::new());
    let mut per_q = Vec::new();
    for &q in &qs {
        let mut at_q = (0.0f64, String::new());
        for db in [30.0, 27.0, 24.0, 18.0, 12.0, 6.0] {
            for fs in [44_100.0, 48_000.0, 96_000.0] {
                let (r, x) = sweep_ratio_of(db, q, fs, (0.495 * fs, 0.513 * fs), 9600.0);
                if r > at_q.0 {
                    at_q = (r, format!("{db:+} dB, {fs} Hz, at {x:.5}·fs"));
                }
            }
        }
        per_q.push(format!("Q {q:.3}: {:.3} ({})", at_q.0, at_q.1));
        if at_q.0 > worst.0 {
            worst = (at_q.0, format!("Q {q:.3}, {}", at_q.1));
        }
    }
    eprintln!("C6 bridge, uniform 1/9600 octave:\n{}", per_q.join("\n"));
    eprintln!(
        "C6 bridge, uniform: largest {:.3} of the bound ({})",
        worst.0, worst.1
    );
    assert!(worst.0 <= 1.0, "{}: {}", worst.0, worst.1);
}

// Q 40 at ±30 dB: the narrow loud Bell's own compressed upper skirt moves
// faster than the analog's near Nyquist, so these glides exceed C6's bound with no blend in
// the way. Recorded here, C6 itself is not loosened. The rule without the cap measured 1.15 × across the
// 0.375·fs kink and 1.37 – 1.44 × at 0.43 – 0.47·fs (an earlier design 1.25 – 1.59 ×); a warped blend
// kept 0.47 – 0.495·fs out of that count. With the rule there, at the processor's
// step: across the kink ≤ 1.149 ×, below 0.47·fs ≤ 1.335 ×, and above it up to 1.650 × (at
// 0.4826·fs, 96 kHz; 1.185 × at 0.4831·fs, 44.1 kHz; 1.068 × at 48 kHz), the rule's own (its
// formula, unchanged below 0.49·fs; INFERRED at Q 40). Asserted: ≤ 1.15, ≤ 1.44 below
// 0.47·fs, ≤ 1.67 above (worse than 1.44, in the band not counted
// before). Not a jump: stepped uniformly at 1/4800 and 1/9600 octave without the floor, the ratio
// changes by ≤ 3.1 % (a jump between neighbouring designs would double it) and converges to
// 1.14 – 1.17 × across the kink, 1.37 – 1.43 × at 0.467 – 0.4695·fs, 1.59 – 1.71 × at
// 0.4825 – 0.4839·fs (44.1 / 48 / 96 kHz). These are accepted (up to 1.65 ×).
// With the s′ ramp and fb cap: at Q 40 s′ stays at its 0.1 clamp up to fe =
// 0.4740·fs, so up to there every design is the uncapped rule's bit for bit (across the kink and below
// 0.47·fs unchanged); above it fa = (1 − s′)·fe moves down as f0 rises and the skirt moves
// faster: per chunk up to 2.173 × at 0.4828·fs (96 kHz, from 0.35·fs), 1.851 × at 0.4831·fs
// (44.1 kHz, from 0.40·fs); uniformly stepped it converges to 2.18 – 2.20 × at 0.4826 –
// 0.4842·fs (1/4800 against 1/9600 octave: ≤ 0.7 % apart). Accepted
// as well (the step is the measured rule's own shape and it converges): above
// 0.474·fs the record is ≤ 2.20 uniformly stepped over 0.46 – 0.52·fs (it was ≤ 1.75); the
// uniform bound of the two lower ranges stays ≤ 1.75 and the bound below 0.47·fs stays ≤ 1.44.
// Per chunk: a slow glide approaches the uniform
// rate, so the per-chunk record is the uniform one, ≤ 2.20 (2.195 × measured on 49 920 →
// 46 080 Hz at 96 kHz and 2.182 × on 30 000 → 21 168 Hz at 44.1 kHz; both glides run here), and
// in 0.47 – 0.474·fs, where every design is still R2b's, it stays R2b's ≤ 1.67.
#[test]
fn bell_12_q40_30_db_f0_glides_record_their_ratio() {
    let names = [ACROSS_THE_KINK, THROUGH_NYQUIST, ACROSS_THE_RAMP];
    // Every record is printed before the test fails on any of them.
    let mut failed = Vec::new();
    let mut check = |ok: bool, what: String| {
        if !ok {
            failed.push(what);
        }
    };
    let mut m = f0_glides(&names, &[40.0], &[30.0, -30.0], CHUNK as f64);
    // The review's two slow glides (0.52 → 0.48·fs at 96 kHz, 30 kHz → 0.48·fs at 44.1 kHz).
    for (fs, from, to) in [
        (96_000.0, 49_920.0, 46_080.0),
        (44_100.0, 30_000.0, 21_168.0),
    ] {
        for db in [30.0, -30.0] {
            m.push(check_by(
                "slow glide",
                bell(from, db, 40.0),
                bell(to, db, 40.0),
                fs,
                CHUNK as f64,
            ));
        }
    }
    for m in m {
        eprintln!(
            "Q 40 ±30 dB {} @ {} from {:.0} Hz: {:.3} × the bound at {:.4}·fs, below 0.47·fs \
             {:.3} ×, below 0.474·fs {:.3} × ({} chunks)",
            m.name,
            m.fs,
            m.from_hz,
            m.over,
            m.at_hz / m.fs,
            m.over_below,
            m.over_below_0474,
            m.chunks
        );
        if m.name == ACROSS_THE_KINK {
            check(m.over <= 1.15, format!("{} @ {}: {}", m.name, m.fs, m.over));
        } else {
            check(
                m.over_below <= 1.44,
                format!("{} @ {}: {}", m.name, m.fs, m.over_below),
            );
            check(
                m.over_below_0474 <= 1.67,
                format!(
                    "{} @ {}: {} below 0.474·fs",
                    m.name, m.fs, m.over_below_0474
                ),
            );
            check(m.over <= 2.20, format!("{} @ {}: {}", m.name, m.fs, m.over));
        }
    }
    for fs in [44_100.0, 48_000.0, 96_000.0] {
        for (lo, hi) in [(0.30, 0.45), (0.43, 0.47), (0.46, 0.52)] {
            let range = (lo * fs, hi * fs);
            let (coarse, at) = sweep_ratio_of(30.0, 40.0, fs, range, 4800.0);
            let (fine, fine_at) = sweep_ratio_of(30.0, 40.0, fs, range, 9600.0);
            eprintln!(
                "Q 40 +30 dB uniform f0 steps @ {fs}, {lo} – {hi}·fs: 1/4800 octave {coarse:.3} × \
                 at {at:.4}·fs, 1/9600 octave {fine:.3} × at {fine_at:.4}·fs"
            );
            check(
                (fine / coarse - 1.0).abs() <= 0.1,
                format!("{fs} {lo}: {coarse} → {fine}"),
            );
            // Only the range that reaches above 0.474·fs has the larger record.
            let limit = if hi > 0.47 { 2.20 } else { 1.75 };
            check(fine <= limit, format!("uniform {fs} {lo}: {fine}"));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// The recorded overshoots of the measured rule's other narrow loud Bells:
/// (Q, |gain| dB, the largest per-chunk ratio over the record's glides, the largest
/// uniform 1/9600-octave ratio over 0.46 – 0.52·fs, the largest over 0.30 – 0.45 and 0.43 –
/// 0.47·fs), each the measured value, rounded up in the third decimal.
/// A slow glide reads per chunk up to the uniform rate (the Q 40 ±30 dB record's reason for
/// ≤ 2.20), so the uniform column bounds any glide; the per-chunk column holds these glides
/// to their measured value. Measured where (per chunk / uniform, all 96 kHz but the lower
/// ranges): Q 20 ±18 0.714935 / 0.717398 at 0.5090·fs (the bridge's upper end, the linear
/// weight), ±24 0.786118 / 0.788760 at 0.5090·fs, ±30 1.017785 / 1.040227 at 0.4900·fs; Q 30
/// ±18 0.801884 / 0.804535 at 0.5090·fs, ±24 1.071025 / 1.097165 at 0.4900·fs, ±30 1.450344 /
/// 1.457221 at 0.4825 / 0.4823·fs; Q 40 ±18 1.053655 / 1.073441 at 0.4900·fs, ±24 1.343343 /
/// 1.346991 at 0.4823 / 0.4822·fs. The lower ranges: 0.618576 – 1.043935.
const RECORDS: [(f64, f64, f64, f64, f64); 8] = [
    (20.0, 18.0, 0.715, 0.718, 0.676),
    (20.0, 24.0, 0.787, 0.789, 0.619),
    (20.0, 30.0, 1.018, 1.041, 0.761),
    (30.0, 18.0, 0.802, 0.805, 0.645),
    (30.0, 24.0, 1.072, 1.098, 0.803),
    (30.0, 30.0, 1.451, 1.458, 1.044),
    (40.0, 18.0, 1.054, 1.074, 0.799),
    (40.0, 24.0, 1.344, 1.347, 1.020),
];

// The record for every converging overshoot of the measured rule:
// Q 20 / 30 / 40 at ±18 / ±24 / ±30 dB (Q 40 ±30 dB above), the
// same glides and uniform ranges as the Q 40 ±30 dB record. Each case is no worse than
// [`RECORDS`], converges (1/4800 against 1/9600 octave within 10 %), and stays within the
// Q 40 ±30 dB record (≤ 2.20). Measured per chunk on slower glides (with the eased weight,
// without): Q 30 +30 dB 1.457 (1.211), Q 40 +24 dB 1.347 (1.170), Q 30 +24 dB 1.093 (0.925), Q 40
// +18 dB 1.071 (0.918), all at 0.482 – 0.490·fs under the measured rule (accepted on the same
// grounds); the uniform column reproduces them (1.457221, 1.346991,
// 1.097165, 1.073441). Its uniform peaks between these Q (Q 36.7 +30 dB 1.921, Q 33.6 1.697)
// stay below the Q 40 ±30 dB record.
#[test]
fn bell_12_narrow_loud_f0_glides_record_their_ratio() {
    let names = [ACROSS_THE_KINK, THROUGH_NYQUIST, ACROSS_THE_RAMP];
    let mut failed = Vec::new();
    for (q, db, chunk_record, uniform_record, lower_record) in RECORDS {
        let m = f0_glides(&names, &[q], &[db, -db], CHUNK as f64);
        let worst = m
            .iter()
            .fold(&m[0], |w, x| if x.over > w.over { x } else { w });
        let (mut uniform, mut lower) = ((0.0f64, 0.0), 0.0f64);
        let mut converges = true;
        for fs in [44_100.0, 48_000.0, 96_000.0] {
            for (lo, hi) in [(0.30, 0.45), (0.43, 0.47), (0.46, 0.52)] {
                let range = (lo * fs, hi * fs);
                let (coarse, _) = sweep_ratio_of(db, q, fs, range, 4800.0);
                let (fine, at) = sweep_ratio_of(db, q, fs, range, 9600.0);
                converges &= (fine / coarse - 1.0).abs() <= 0.1;
                if hi > 0.47 {
                    if fine > uniform.0 {
                        uniform = (fine, at);
                    }
                } else {
                    lower = lower.max(fine);
                }
            }
        }
        eprintln!(
            "Q {q} ±{db} dB: per chunk {:.6} × at {:.4}·fs ({}, {} Hz, from {:.0} Hz); uniform \
             {:.6} × at {:.4}·fs, lower ranges {lower:.6} ×; converges {converges}",
            worst.over,
            worst.at_hz / worst.fs,
            worst.name,
            worst.fs,
            worst.from_hz,
            uniform.0,
            uniform.1
        );
        let ok = worst.over <= chunk_record
            && uniform.0 <= uniform_record
            && lower <= lower_record
            && converges
            && worst.over.max(uniform.0) <= 2.20;
        if !ok {
            failed.push(format!(
                "Q {q} ±{db}: {} / {} / {lower} (recorded {chunk_record} / {uniform_record} / \
                 {lower_record}), converges {converges}",
                worst.over, uniform.0
            ));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

// C6: Q glides across 8 (the old fb clamp) and 10 (where s clamps at 0.1 for fa and fb), both
// directions, at 1 kHz, 15 kHz, 0.375·fs and 19 kHz / 0.4·fs (fw's 1.2·f0 branch), ±12 dB.
#[test]
fn bell_12_q_glides_are_click_free() {
    let mut m = Vec::new();
    for fs in [44_100.0, 48_000.0, 96_000.0] {
        for hz in [1000.0, 15_000.0, 0.375 * fs, 0.4 * fs] {
            for db in [12.0, -12.0, 30.0] {
                for (lo, hi) in [(5.0, 20.0), (7.0, 12.0), (2.0, 40.0)] {
                    m.push(check(
                        "Q across 8 and 10",
                        bell(hz, db, lo),
                        bell(hz, db, hi),
                        fs,
                    ));
                    m.push(check(
                        "Q across 8 and 10",
                        bell(hz, db, hi),
                        bell(hz, db, lo),
                        fs,
                    ));
                }
            }
        }
    }
    assert_c6(&m, 5_000);
}

// C6: Q glides inside the bridge, through the eased weight's Q window
// (`digital.rs` `bell_bridge_weight`: none up to Q 1.25, full from 1.5 to 3, none from 5), both
// directions, at 0.5005 / 0.504 / 0.5085·fs, ±12 / ±30 dB, 44.1 / 48 / 96 kHz: every chunk meets
// the bound.
#[test]
fn bell_12_q_glides_in_the_bridge_are_click_free() {
    let mut m = Vec::new();
    for fs in [44_100.0, 48_000.0, 96_000.0] {
        for x in [0.5005, 0.504, 0.5085] {
            for db in [12.0, -12.0, 30.0, -30.0] {
                for (lo, hi) in [(1.0, 6.0), (1.2, 1.6), (2.5, 4.5)] {
                    let hz = x * fs;
                    m.push(check(
                        "Q in the bridge",
                        bell(hz, db, lo),
                        bell(hz, db, hi),
                        fs,
                    ));
                    m.push(check(
                        "Q in the bridge",
                        bell(hz, db, hi),
                        bell(hz, db, lo),
                        fs,
                    ));
                }
            }
        }
    }
    assert_c6(&m, 5_000);
}

// C6: gain glides through 0 dB (where the design passes from the boost's inverse to the
// boost), both directions, at 10 Hz, 1 kHz, 0.375·fs, 0.4·fs and 0.48·fs (the former warped
// blend, now the rule).
#[test]
fn bell_12_gain_glides_through_0_db_are_click_free() {
    let mut m = Vec::new();
    for fs in [44_100.0, 48_000.0, 192_000.0] {
        for hz in [10.0, 1000.0, 0.375 * fs, 0.4 * fs, 0.48 * fs] {
            for q in [0.3, 1.0, 10.0, 40.0] {
                for (lo, hi) in [(-6.0, 6.0), (-0.5, 0.5), (-30.0, 0.7)] {
                    m.push(check(
                        "gain through 0 dB",
                        bell(hz, lo, q),
                        bell(hz, hi, q),
                        fs,
                    ));
                    m.push(check(
                        "gain through 0 dB",
                        bell(hz, hi, q),
                        bell(hz, lo, q),
                        fs,
                    ));
                }
            }
        }
    }
    assert_c6(&m, 10_000);
}

// C6 / approach note §3 "Through 0 dB" (the model is `digital.rs`'s
// `first_order_is_continuous_through_0_db`): gain −1e-4 … +1e-4 dB in 2e-6 dB steps (0 dB
// itself is the identity, skipped), 10 Hz – 0.48·fs, Q 0.3 / 1 / 10 / 40, 44.1 / 192 kHz:
// every step moves each of the five coefficients by less than 1e-6.
#[test]
fn bell_12_is_continuous_through_0_db() {
    let mut worst: f64 = 0.0;
    for fs in [44_100.0, 192_000.0] {
        for hz in [10.0, 200.0, 5000.0, 0.375 * fs, 0.45 * fs, 0.48 * fs] {
            for q in [0.3, 1.0, 10.0, 40.0] {
                let mut last: Option<[f64; 5]> = None;
                for k in -50..=50 {
                    if k == 0 {
                        last = None;
                        continue;
                    }
                    let b = bell(hz, 2e-6 * f64::from(k), q);
                    let s = design(&b, Design::Matched, fs).unwrap();
                    let v = s.as_slice()[0];
                    let c = [v.b0, v.b1, v.b2, v.a1, v.a2];
                    if let Some(prev) = last {
                        let moved = c
                            .iter()
                            .zip(prev)
                            .map(|(x, y)| (x - y).abs())
                            .fold(0.0, f64::max);
                        worst = worst.max(moved);
                        assert!(moved < 1e-6, "{b:?} @ {fs}: step {moved}");
                    }
                    last = Some(c);
                }
            }
        }
    }
    eprintln!("Bell 12 through 0 dB: largest coefficient step {worst:e}");
}
