//! The 12 dB/oct Band Pass's rule through the processor's own glides (the C6 bound; the
//! model is `tests/bell_glide.rs`). The processor
//! re-designs a moving band once per [`CHUNK`] samples with no crossfade (`process/mod.rs`), so a
//! jump between two neighbouring designs is a click. Each glide runs the processor's smoother
//! (one pole per chunk, τ = [`SMOOTH_TAU_S`], snapped as the processor snaps) and bounds every
//! chunk's largest response change, at the frequencies where the response is above −60 dB, by
//! the analog prototype's own: |Δ dB| ≤ max(2 × the analog's step, 0.02 dB).

use sauceeq_dsp::band::{BandParams, Shape, Slope};
use sauceeq_dsp::filter::{Design, design, prototype};
use sauceeq_dsp::process::{CHUNK, SMOOTH_TAU_S};

/// The processor's snap distances `[octaves, dB, ln Q]` (`process/mod.rs` `SNAP`, private
/// there; as `tests/bell_glide.rs`).
const SNAP: [f64; 3] = [1e-4, 1e-3, 1e-4];

/// Below this the response is not compared.
const FLOOR_DB: f64 = -60.0;

fn band_pass(hz: f64, q: f64) -> BandParams {
    BandParams {
        shape: Shape::BandPass,
        slope: Slope::DbPerOct(12.0),
        freq_hz: hz,
        gain_db: 0.0,
        q,
        enabled: true,
    }
}

/// The band at every chunk of a glide from `from` to `to`, as `process/mod.rs`'s `Smoother`
/// steps it (log2 Hz, dB, ln Q; a snapped parameter takes the target's exact value).
fn glide(from: BandParams, to: BandParams, fs: f64) -> Vec<BandParams> {
    let k = (-(CHUNK as f64) / (SMOOTH_TAU_S * fs)).exp();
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

/// One glide group's largest chunk step over its bound, the step and the analog's there.
#[derive(Default)]
struct Worst {
    over: f64,
    step: f64,
    analog: f64,
    at: String,
    chunks: usize,
}

/// Runs the glide `from` → `to` and folds every chunk's step into `w`.
fn check(w: &mut Worst, from: BandParams, to: BandParams, fs: f64) {
    let f = freqs(fs);
    let bands = glide(from, to, fs);
    let (mut dig, mut ana) = (digital_db(&bands[0], fs, &f), analog_db(&bands[0], &f));
    for pair in bands.windows(2) {
        let (d, a) = (digital_db(&pair[1], fs, &f), analog_db(&pair[1], &f));
        let (mut sd, mut sa) = (0.0f64, 0.0f64);
        for i in 0..f.len() {
            if d[i].max(dig[i]) > FLOOR_DB {
                sd = sd.max((d[i] - dig[i]).abs());
                sa = sa.max((a[i] - ana[i]).abs());
            }
        }
        let ratio = sd / (2.0 * sa).max(0.02);
        if ratio > w.over {
            *w = Worst {
                over: ratio,
                step: sd,
                analog: sa,
                at: format!(
                    "{:.1} Hz ({:.5}·fs) Q {:.4} @ {fs}",
                    pair[1].freq_hz,
                    pair[1].freq_hz / fs,
                    pair[1].q
                ),
                chunks: w.chunks,
            };
        }
        w.chunks += 1;
        (dig, ana) = (d, a);
    }
}

fn report(name: &str, w: &Worst) {
    eprintln!(
        "C6 Band Pass 12 {name}: {} chunks, largest {:.4} of the bound (step {:.4} dB, analog \
         {:.4} dB, at {})",
        w.chunks, w.over, w.step, w.analog, w.at
    );
}

const RATES: [f64; 3] = [44_100.0, 48_000.0, 96_000.0];

/// f0 glides from 0.9 to 1.1 times `edge(fs, q)` (as a fraction of fs, `None` to skip) and back,
/// at each rate and Q.
fn f0_glides(name: &str, qs: &[f64], edge: impl Fn(f64) -> Option<f64>) -> Worst {
    let mut w = Worst::default();
    for fs in RATES {
        for &q in qs {
            let Some(x) = edge(q) else { continue };
            let (lo, hi) = (0.9 * x * fs, 1.1 * x * fs);
            check(&mut w, band_pass(lo, q), band_pass(hi, q), fs);
            check(&mut w, band_pass(hi, q), band_pass(lo, q), fs);
        }
    }
    report(name, &w);
    w
}

const QS: [f64; 5] = [0.025, 0.3, 1.0, 10.0, 40.0];

// C6 across fwb's kink (0.34·fs: 1.25·f0 passes 0.425·fs) and its fs/2 cap (0.40·fs), fd's
// cap (0.49·fs) and point 3's min (0.995·0.49·fs over fbp/f0: 0.488038·fs at Q ≥ 1, higher
// below; up to 0.70·fs), Q 0.025 / 0.3 / 1 / 10 / 40, 44.1 / 48 / 96 kHz, both directions.
#[test]
fn band_pass_12_f0_glides_across_the_rule_edges_meet_c6() {
    let third = |q: f64| 0.995 * 0.49 / (0.999 - 0.5 * (1.0 - q.min(1.0)).powi(2));
    let all = [
        f0_glides("f0 across 0.34·fs", &QS, |_| Some(0.34)),
        f0_glides("f0 across 0.40·fs", &QS, |_| Some(0.40)),
        f0_glides("f0 across point 3's min", &QS, |q| {
            Some(third(q)).filter(|&x| x <= 0.70)
        }),
        f0_glides("f0 across 0.49·fs", &QS, |_| Some(0.49)),
    ];
    for w in &all {
        assert!(w.over <= 1.0, "{:.4} at {}", w.over, w.at);
    }
}

// C6 across both ends of the bridge (0.499·fs and (0.509 + 0.048·max(0, 0.85 − Q))·fs) at Q 1
// and Q 0.3 (and Q 0.025, 10, 40), 44.1 / 48 / 96 kHz, both directions.
#[test]
fn band_pass_12_f0_glides_across_the_bridge_meet_c6() {
    let qs = [0.025, 0.3, 1.0, 10.0, 40.0];
    let to = |q: f64| 0.509 + 0.048 * (0.85 - q).max(0.0);
    let all = [
        f0_glides("f0 across the bridge's lower end", &qs, |_| Some(0.499)),
        f0_glides("f0 across the bridge's upper end", &qs, |q| Some(to(q))),
    ];
    for w in &all {
        assert!(w.over <= 1.0, "{:.4} at {}", w.over, w.at);
    }
}

// C6 without the luck of where a chunk ends: the glides above meet the bound, but a chunk that
// happens to end just below the bridge's upper end reads the bridge's own rate there. So the
// rate itself is bounded: from 0.49 to 0.55·fs (every 1e-4·fs, and 1e-6 – 1e-4·fs either side of
// both bridge ends), Q 0.3 – 40, 44.1 / 48 / 96 kHz, a 1e-7·fs step of f0 moves the response
// (above −60 dB) by at most twice the analog's own step. With the bridge's linear weight this
// read 1.07 per chunk at Q 40 (48 and 96 kHz); with `BP_BRIDGE_EASE` its largest is printed.
#[test]
fn band_pass_12_rate_near_fs_2_stays_under_twice_the_analog() {
    let mut worst = (0.0f64, String::new());
    for fs in RATES {
        let f = freqs(fs);
        for q in [0.025, 0.1, 0.3, 1.0, 2.5, 5.0, 10.0, 20.0, 40.0] {
            let to = 0.509 + 0.048 * (0.85f64 - q).max(0.0);
            let mut xs: Vec<f64> = (0..=600).map(|i| 0.49 + f64::from(i) * 1e-4).collect();
            for d in [1e-4, 3e-5, 1e-5, 3e-6, 1e-6] {
                xs.extend([to - d, to + d, 0.499 - d, 0.499 + d]);
            }
            for x in xs {
                let (b0, b1) = (band_pass(x * fs, q), band_pass((x + 1e-7) * fs, q));
                let (d0, d1) = (digital_db(&b0, fs, &f), digital_db(&b1, fs, &f));
                let (a0, a1) = (analog_db(&b0, &f), analog_db(&b1, &f));
                let (mut sd, mut sa) = (0.0f64, 0.0f64);
                for i in 0..f.len() {
                    if d0[i].max(d1[i]) > FLOOR_DB {
                        sd = sd.max((d1[i] - d0[i]).abs());
                        sa = sa.max((a1[i] - a0[i]).abs());
                    }
                }
                let ratio = sd / (2.0 * sa);
                if ratio > worst.0 {
                    worst = (ratio, format!("{x:.6}·fs Q {q} @ {fs} (to {to:.4})"));
                }
            }
        }
    }
    eprintln!(
        "C6 Band Pass 12 rate near fs/2: largest {:.3} of twice the analog's, at {}",
        worst.0, worst.1
    );
    assert!(worst.0 <= 1.0, "{:.4} at {}", worst.0, worst.1);
}

// C6 for Q glides across 1 (fbp's min(Q, 1)) and across 0.85 (the bridge's widening), with f0
// at 0.3·fs and at 0.52·fs (where the bridge's upper end passes f0 as Q moves), 44.1 / 48 /
// 96 kHz, both directions.
#[test]
fn band_pass_12_q_glides_meet_c6() {
    let mut all = Vec::new();
    for (name, lo, hi) in [("Q across 1", 0.7, 1.4), ("Q across 0.85", 0.6, 1.2)] {
        let mut w = Worst::default();
        for fs in RATES {
            for x in [0.3, 0.52] {
                let f0 = x * fs;
                check(&mut w, band_pass(f0, lo), band_pass(f0, hi), fs);
                check(&mut w, band_pass(f0, hi), band_pass(f0, lo), fs);
            }
        }
        report(name, &w);
        all.push(w);
    }
    for w in &all {
        assert!(w.over <= 1.0, "{:.4} at {}", w.over, w.at);
    }
}
