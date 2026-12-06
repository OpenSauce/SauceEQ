//! The Notch / Band Pass designs through the processor's own glides (the model is
//! `tests/band_pass_glide.rs`), and the notch
//! jump measure. The processor re-designs a
//! moving band once per [`CHUNK`] samples with no crossfade (`process/mod.rs`), so a jump between
//! two neighbouring designs is a click, and a change in section count forces a fade. Each glide
//! runs the processor's smoother (one pole per chunk, τ = [`SMOOTH_TAU_S`], snapped as the
//! processor snaps) and judges every chunk on two measures, at the frequencies where the response
//! is above −60 dB:
//! - **the dB measure (C6):** the chunk's largest response change |Δ dB| ≤ max(2 × the analog's
//!   step, 0.02 dB); a group that misses it is a counted record in [`C6_MISSES`];
//! - **the jump measure (C9):** the largest change in linear magnitude `L` against
//!   `B = max(2 × the analog's, ε)`, ε = [`EPS_LIN`]; a chunk over `B` is cut into [`SUB`]
//!   parameter sub-steps (log2 f0, ln Q) and is a **jump** if one sub-step alone still exceeds
//!   `B` (continuous motion refined 16× stays inside the chunk's bound; a jump keeps its step in
//!   one sub-step). Jumps are counted per group; a group with any is a record in [`C6_JUMPS`].
//!
//! The designs: Notch 6, 18, 30 and Band Pass 6, 18, 30 at 44.1 / 48 / 96 kHz,
//! Notch 24, 36, 48, 72, 96 at 48 / 96 kHz (the law depends on f0/fs and Q
//! only; what the rate changes is chunk granularity and the F_MAX clamp). Notch 12 is Notch 6 bit
//! for bit (`prototype::tests::notch_6_is_notch_12_bit_for_bit`). One `#[test]` per
//! design and glide, so they run in parallel. Crossed: ζ = 1 (Q 0.707: the 30 dB/oct real pole's
//! section `[1, √2/Q, 1]`, Notch 6's one section and the ladder's step k = 0,
//! `[g, √2/Q, g] / [1, √2/Q, 1]`), (B)'s 0.25 – 0.45·fs blend of every section
//! (`digital::BLEND_FROM` / `BLEND_TO` of Nyquist at the section's own frequency), the zero and
//! fit blends on the way up to 0.5·fs, `digital::poles`' switch to its closed form at ζ·wn =
//! [`POLES_SWITCH`] (the ladder's later steps reach it inside the grid), and `digital::notch`'s
//! own law on its `Kind::Notch` sections.

use sauceeq_dsp::band::{BandParams, Shape, Slope};
use sauceeq_dsp::filter::{Design, design, prototype};
use sauceeq_dsp::process::{CHUNK, SMOOTH_TAU_S};

/// The processor's snap distances `[octaves, dB, ln Q]` (`process/mod.rs` `SNAP`, private
/// there; as `tests/bell_glide.rs`).
const SNAP: [f64; 3] = [1e-4, 1e-3, 1e-4];

/// Below this the response is not compared (as `tests/band_pass_glide.rs`).
const FLOOR_DB: f64 = -60.0;

/// The product's highest band frequency (`units::freq::FREQ_MAX`).
const F_MAX: f64 = 30_000.0;

/// `digital::POLES_CLOSED_FORM_FROM` (private there): the ζ·wn above which `poles` takes its
/// closed form.
const POLES_SWITCH: f64 = 200.0;

/// ε of the jump measure: the dB measure's 0.02 dB floor at unity in linear magnitude,
/// 10^(0.02/20) − 1 (approach note §4; `eps_is_the_db_floor_at_unity`).
const EPS_LIN: f64 = 0.002_305_238_077_899_618;

/// Sub-steps per chunk of the jump measure.
const SUB: usize = 16;

/// An earlier reading of a sub-stepped chunk:
/// a jump when one sub-step holds more than this share of the chunk's linear
/// step. Reported only, never judged: the measure is [`SUB`]'s against `B`.
const SHARE_JUMP: f64 = 0.25;

const RATES: [f64; 3] = [44_100.0, 48_000.0, 96_000.0];

/// The rates of the even-order Notches (review C11, Q-C).
const RATES_EVEN: [f64; 2] = [48_000.0, 96_000.0];

const QS: [f64; 5] = [0.3, 0.707, 1.0, 4.0, 10.0];

fn band(shape: Shape, slope: f32, hz: f64, q: f64) -> BandParams {
    BandParams {
        shape,
        slope: Slope::DbPerOct(slope),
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

/// The digital cascade's dB at `f`, and its section count.
fn digital_db(b: &BandParams, fs: f64, f: &[f64]) -> (Vec<f64>, usize) {
    let s = design(b, Design::Matched, fs).unwrap();
    let db = f.iter().map(|&f| s.magnitude_db(fs, f)).collect();
    (db, s.as_slice().len())
}

/// The analog cascade's dB at `f` (every section).
fn analog_db(b: &BandParams, f: &[f64]) -> Vec<f64> {
    let p = prototype::sections(b).unwrap();
    f.iter()
        .map(|&f| {
            let sq: f64 = p
                .as_slice()
                .iter()
                .map(|a| a.magnitude_sq(f / b.freq_hz))
                .product();
            10.0 * sq.log10()
        })
        .collect()
}

/// The largest change in linear magnitude between two digital responses (dB) at the
/// frequencies where either is above [`FLOOR_DB`], and the same change of `analog` (dB, the
/// same frequencies; pass the digital pair again to ignore it).
fn linear_steps(d0: &[f64], d1: &[f64], a0: &[f64], a1: &[f64]) -> (f64, f64) {
    let lin = |db: f64| 10f64.powf(db / 20.0);
    let (mut l, mut la) = (0.0f64, 0.0f64);
    for i in 0..d0.len() {
        if d0[i].max(d1[i]) > FLOOR_DB {
            l = l.max((lin(d1[i]) - lin(d0[i])).abs());
            la = la.max((lin(a1[i]) - lin(a0[i])).abs());
        }
    }
    (l, la)
}

/// The largest of [`SUB`] parameter sub-steps (log2 f0, ln Q from `prev` to `next`) in linear
/// magnitude, each over the frequencies where either side is above [`FLOOR_DB`]. A jump puts
/// the chunk's step into one sub-step; continuous motion ≈ 1/16 of it into each.
fn largest_substep(prev: &BandParams, next: &BandParams, fs: f64, f: &[f64], d0: &[f64]) -> f64 {
    let at = |j: usize| {
        if j == SUB {
            return *next;
        }
        let t = j as f64 / SUB as f64;
        let mix = |a: f64, b: f64| a + (b - a) * t;
        BandParams {
            freq_hz: mix(prev.freq_hz.log2(), next.freq_hz.log2()).exp2(),
            q: mix(prev.q.ln(), next.q.ln()).exp(),
            ..*next
        }
    };
    let mut last = d0.to_vec();
    let mut most = 0.0f64;
    for j in 1..=SUB {
        let (cur, _) = digital_db(&at(j), fs, f);
        most = most.max(linear_steps(&last, &cur, &last, &last).0);
        last = cur;
    }
    most
}

/// One glide group's figures on both measures.
#[derive(Default)]
struct Group {
    chunks: usize,
    /// The dB measure: the largest chunk step over its bound, the step and the analog's there,
    /// where, and how many chunks are over it.
    over: f64,
    step: f64,
    analog: f64,
    at: String,
    over_count: usize,
    /// The jump measure: chunks over `B` (sub-stepped), jumps among them, the largest sub-step
    /// over `B` of a jump and of a chunk that is not one, and where.
    linear_over: usize,
    jumps: usize,
    jump: f64,
    jump_at: String,
    substep: f64,
    substep_at: String,
    /// The earlier review's reading (C10): chunks over the dB bound whose largest sub-step holds
    /// more than [`SHARE_JUMP`] of the chunk's linear step, and the largest share.
    share_jumps: usize,
    share: f64,
}

fn place(b: &BandParams, fs: f64) -> String {
    format!(
        "{:?} {:?} {:.1} Hz ({:.5}·fs) Q {:.4} @ {fs}",
        b.shape,
        b.slope,
        b.freq_hz,
        b.freq_hz / fs,
        b.q
    )
}

/// Runs the glide `from` → `to` and folds every chunk into `g`; the section count must not
/// change on the way.
fn check(g: &mut Group, from: BandParams, to: BandParams, fs: f64) {
    let f = freqs(fs);
    let bands = glide(from, to, fs);
    let ((mut dig, count), mut ana) = (digital_db(&bands[0], fs, &f), analog_db(&bands[0], &f));
    for pair in bands.windows(2) {
        let ((d, n), a) = (digital_db(&pair[1], fs, &f), analog_db(&pair[1], &f));
        assert_eq!(n, count, "{:?} @ {fs}: section count changed", pair[1]);
        let (mut sd, mut sa) = (0.0f64, 0.0f64);
        for i in 0..f.len() {
            if d[i].max(dig[i]) > FLOOR_DB {
                sd = sd.max((d[i] - dig[i]).abs());
                sa = sa.max((a[i] - ana[i]).abs());
            }
        }
        let ratio = sd / (2.0 * sa).max(0.02);
        if ratio > g.over {
            (g.over, g.step, g.analog) = (ratio, sd, sa);
            g.at = place(&pair[1], fs);
        }
        g.over_count += usize::from(ratio > 1.0);
        let (l, la) = linear_steps(&dig, &d, &ana, &a);
        let bound = (2.0 * la).max(EPS_LIN);
        if l > bound || ratio > 1.0 {
            let most = largest_substep(&pair[0], &pair[1], fs, &f, &dig);
            if l > bound {
                g.linear_over += 1;
                if most > bound {
                    g.jumps += 1;
                    if most / bound > g.jump {
                        g.jump = most / bound;
                        g.jump_at = place(&pair[1], fs);
                    }
                } else if most / bound > g.substep {
                    g.substep = most / bound;
                    g.substep_at = place(&pair[1], fs);
                }
            }
            if ratio > 1.0 && l > 0.0 {
                g.share = g.share.max(most / l);
                g.share_jumps += usize::from(most / l > SHARE_JUMP);
            }
        }
        g.chunks += 1;
        (dig, ana) = (d, a);
    }
}

fn report(name: &str, g: &Group) {
    eprintln!(
        "C6 {name}: {} chunks | dB measure: largest {:.4} of the bound (step {:.4} dB, analog \
         {:.4} dB, at {}), {} chunks over | jump measure: {} chunks over B, {} jumps (largest \
         {:.3} × B at {}), largest sub-step of the rest {:.3} × B (at {}) | earlier review's \
         reading: {} of the {} chunks over the dB bound with a sub-step share > {SHARE_JUMP} \
         (largest {:.3})",
        g.chunks,
        g.over,
        g.step,
        g.analog,
        g.at,
        g.over_count,
        g.linear_over,
        g.jumps,
        g.jump,
        g.jump_at,
        g.substep,
        g.substep_at,
        g.share_jumps,
        g.over_count,
        g.share,
    );
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Glide {
    F0,
    Q,
}

/// **The dB measure (C6) is not met** where this lists a group: `(shape, slope, glide, ratio,
/// count)`, the largest ratio to the bound (printed to four decimals, plus 0.0001) and the number
/// of chunks over the bound. Every listed group has no jump (the jump measure, [`C6_JUMPS`]
/// empty); the causes:
/// - **Continuous null motion near fs/2 (every Notch f0 record):** the largest ratios sit at
///   0.449 – 0.498·fs, where the null sweeps past the top frequencies faster than twice the
///   analog's step; Notch 6 and 18 at 0.494 / 0.488·fs, where `notch()` is not reached ((B)
///   hands over to `warped` from 0.45·fs). A bound in dB over-weights it.
/// - **Continuous, no step (Band Pass):** Band Pass 18 / 30 f0 move faster than twice the analog
///   near 0.44·fs (Band Pass 24 / 36 read 1.231 / 1.332 on the same f0 glides); Band Pass 6 f0
///   (19 030.7 Hz, 0.396·fs, Q 4 @ 48 kHz) and Q (30 kHz, 0.3125·fs, Q 2.02 @ 96 kHz), inside
///   (B)'s blend into `warped`. `poles`' switch is continuous itself (≤ 2e-10 dB,
///   `digital::tests::poles_closed_form_above_the_switch`).
///
/// Before the current law `notch` had two hard switches to `warped`: the NaN switch
/// where the solve's pole radius² a2 turned negative (Notch 6 / 12 / 18 / 30 and the `[1, bw, 1]`
/// sections of the steeper Notches) and the decay switch at ρ = ½ (Notch 24 – 96 at Q ≥ 1.5).
/// They jumped in every Notch group but Notch 24 Q (6 F0 10 jumps, Q 15; 18 11 / 9; 30 15 / 9;
/// 24 3 / 0; 36 19 / 12; 48 49 / 4; 72 78 / 11; 96 81 / 10) and put every Notch Q group over the
/// dB bound; the law left them all continuous and every Notch Q group within it.
///
/// A recorded miss may not grow, in its ratio or its count, and a group that meets C6 must
/// leave the list (so a fix in `digital.rs` shows here).
const C6_MISSES: &[(Shape, f32, Glide, f64, usize)] = &[
    (Shape::Notch, 6.0, Glide::F0, 48.1828, 2582),
    (Shape::Notch, 18.0, Glide::F0, 40.6275, 2229),
    (Shape::Notch, 30.0, Glide::F0, 3.3519, 565),
    (Shape::Notch, 24.0, Glide::F0, 4.6908, 316),
    (Shape::Notch, 36.0, Glide::F0, 1.9790, 261),
    (Shape::Notch, 48.0, Glide::F0, 1.4280, 329),
    (Shape::Notch, 72.0, Glide::F0, 1.3111, 216),
    (Shape::Notch, 96.0, Glide::F0, 1.3482, 532),
    // Notch 30 Q: recorded when its zero moved from the first pair's section to the newborn
    // real pole's (the in-between design's zero rule, continuous from 24 to 36 dB/oct): one
    // chunk over at 30 kHz of 96 kHz (0.3125·fs), Q 0.42. Before that move it met the measure.
    (Shape::Notch, 30.0, Glide::Q, 1.0119, 1),
    (Shape::BandPass, 6.0, Glide::F0, 4.7279, 5297),
    (Shape::BandPass, 6.0, Glide::Q, 2.3130, 10),
    (Shape::BandPass, 18.0, Glide::F0, 3.5498, 1963),
    (Shape::BandPass, 30.0, Glide::F0, 3.5183, 3427),
];

/// **Jumps** (the jump measure): `(shape, slope, glide, jumps)`. Empty: no group
/// may jump. A group that does is recorded here only with a reason, may not grow, and must
/// leave the list when it no longer jumps.
const C6_JUMPS: &[(Shape, f32, Glide, usize)] = &[];

/// The Notch groups' largest sub-step of a chunk over `B` that is not a jump, as a share of `B`:
/// at most this, the ≥ 2× margin asked of `digital::NOTCH_DECAY_WIDTH`
/// (measured 0.333 at width 0.10, Notch 72 f0).
const SUBSTEP_MARGIN: f64 = 0.5;

/// Every group meets both measures or its records; collects every failure before panicking.
fn judge(shape: Shape, slope: f32, glide: Glide, g: &Group) {
    let mut bad = Vec::new();
    let name = format!("{shape:?} {slope} {glide:?}");
    let record = C6_MISSES
        .iter()
        .find(|&&(s, d, gl, ..)| s == shape && d == slope && gl == glide);
    match record {
        None if g.over > 1.0 => bad.push(format!(
            "{name}: dB measure {:.4} ({} chunks over) at {}",
            g.over, g.over_count, g.at
        )),
        None => {}
        Some(_) if g.over <= 1.0 => bad.push(format!(
            "{name}: meets the dB measure ({:.4}), leave C6_MISSES",
            g.over
        )),
        Some(&(.., ratio, count)) if g.over > ratio || g.over_count > count => {
            bad.push(format!(
                "{name}: dB measure {:.4} with {} chunks over at {}, recorded {ratio} / {count}",
                g.over, g.over_count, g.at
            ));
        }
        Some(_) => {}
    }
    let record = C6_JUMPS
        .iter()
        .find(|&&(s, d, gl, _)| s == shape && d == slope && gl == glide);
    match record {
        None if g.jumps > 0 => bad.push(format!(
            "{name}: {} jumps (largest {:.3} × B at {})",
            g.jumps, g.jump, g.jump_at
        )),
        None => {}
        Some(_) if g.jumps == 0 => bad.push(format!("{name}: no jump, leave C6_JUMPS")),
        Some(&(.., jumps)) if g.jumps > jumps => {
            bad.push(format!(
                "{name}: {} jumps (largest {:.3} × B at {}), recorded {jumps}",
                g.jumps, g.jump, g.jump_at
            ));
        }
        Some(_) => {}
    }
    if shape == Shape::Notch && g.substep > SUBSTEP_MARGIN {
        bad.push(format!(
            "{name}: largest sub-step {:.3} × B at {}, above {SUBSTEP_MARGIN}",
            g.substep, g.substep_at
        ));
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The f0 (Hz) at which each second-order section's ζ·wn (wn = 2π·f0/fs·pole radius, as
/// `digital::matched_second` hands them to `poles`) reaches [`POLES_SWITCH`], where ζ > 1.
fn switch_edges(shape: Shape, slope: f32, q: f64, fs: f64) -> Vec<f64> {
    let p = prototype::sections(&band(shape, slope, 1.0, q)).unwrap();
    p.as_slice()
        .iter()
        .filter(|a| a.den[0] != 0.0)
        .filter_map(|a| {
            let pole = (a.den[2] / a.den[0]).sqrt();
            let zeta = a.den[1] / (2.0 * (a.den[0] * a.den[2]).sqrt());
            (zeta > 1.0).then(|| POLES_SWITCH * fs / (std::f64::consts::TAU * zeta * pole))
        })
        .collect()
}

/// The f0 (Hz) at which each section's own frequency (the larger of its pole and zero radii,
/// as `digital::matched` reads it) reaches `x·fs`, for every section of the band at `q`.
fn section_edges(shape: Shape, slope: f32, q: f64, fs: f64, x: f64) -> Vec<f64> {
    let p = prototype::sections(&band(shape, slope, 1.0, q)).unwrap();
    p.as_slice()
        .iter()
        .map(|a| {
            let pole = (a.den[2] / a.den[0]).sqrt();
            let zero = if a.num[0] == 0.0 {
                0.0
            } else {
                (a.num[2] / a.num[0]).sqrt()
            };
            x * fs / pole.max(zero)
        })
        .collect()
}

// C6 across (B)'s blend: for every section, f0 glides from 0.9 to 1.1 times the f0 at which the
// section's own frequency reaches 0.25·fs (the blend's start) and 0.45·fs (its end), and the f0
// at which its ζ·wn reaches `poles`' switch, both directions; and two long glides, 0.02 →
// 0.12·fs and 0.12·fs → min(0.5·fs, 30 kHz), that pass every blend (zero and fit included) and
// every switch point of `notch`'s law at once. Q 0.3 – 10.
fn f0_group(shape: Shape, slope: f32, rates: &[f64]) {
    let mut g = Group::default();
    for &fs in rates {
        for q in QS {
            let mut spans = vec![(0.02 * fs, 0.12 * fs), (0.12 * fs, (0.5 * fs).min(F_MAX))];
            let mut edges = switch_edges(shape, slope, q, fs);
            for x in [0.25, 0.45] {
                edges.extend(section_edges(shape, slope, q, fs, x));
            }
            for e in edges {
                if (10.0..=F_MAX / 1.1).contains(&(0.9 * e)) {
                    spans.push((0.9 * e, 1.1 * e));
                }
            }
            for (lo, hi) in spans {
                let (a, b) = (band(shape, slope, lo, q), band(shape, slope, hi, q));
                check(&mut g, a, b, fs);
                check(&mut g, b, a, fs);
            }
        }
    }
    report(&format!("{shape:?} {slope} f0"), &g);
    judge(shape, slope, Glide::F0, &g);
}

// C6 for Q: across ζ = 1 (Q 0.5 ↔ 1, the 30 dB/oct real pole's section `[1, √2/Q, 1]` and the
// ladder's step k = 0 cross critical damping at Q 1/√2) and wide (Q 0.1 ↔ 10, which takes the
// ladder's later steps across `poles`' switch), with f0 at 0.05, 0.2 and 0.35·fs, both
// directions.
fn q_group(shape: Shape, slope: f32, rates: &[f64]) {
    let mut g = Group::default();
    for &fs in rates {
        for x in [0.05, 0.2, 0.35] {
            let f0 = (x * fs).min(F_MAX);
            for (lo, hi) in [(0.5, 1.0), (0.1, 10.0)] {
                let (a, b) = (band(shape, slope, f0, lo), band(shape, slope, f0, hi));
                check(&mut g, a, b, fs);
                check(&mut g, b, a, fs);
            }
        }
    }
    report(&format!("{shape:?} {slope} Q"), &g);
    judge(shape, slope, Glide::Q, &g);
}

/// One test per design and glide (they run in parallel).
macro_rules! glide_tests {
    ($($f0:ident, $q:ident: $shape:expr, $slope:expr, $rates:expr;)*) => {$(
        #[test]
        fn $f0() {
            f0_group($shape, $slope, &$rates);
        }

        #[test]
        fn $q() {
            q_group($shape, $slope, &$rates);
        }
    )*};
}

glide_tests! {
    notch_6_f0_glides, notch_6_q_glides: Shape::Notch, 6.0, RATES;
    notch_18_f0_glides, notch_18_q_glides: Shape::Notch, 18.0, RATES;
    notch_30_f0_glides, notch_30_q_glides: Shape::Notch, 30.0, RATES;
    band_pass_6_f0_glides, band_pass_6_q_glides: Shape::BandPass, 6.0, RATES;
    band_pass_18_f0_glides, band_pass_18_q_glides: Shape::BandPass, 18.0, RATES;
    band_pass_30_f0_glides, band_pass_30_q_glides: Shape::BandPass, 30.0, RATES;
    notch_24_f0_glides, notch_24_q_glides: Shape::Notch, 24.0, RATES_EVEN;
    notch_36_f0_glides, notch_36_q_glides: Shape::Notch, 36.0, RATES_EVEN;
    notch_48_f0_glides, notch_48_q_glides: Shape::Notch, 48.0, RATES_EVEN;
    notch_72_f0_glides, notch_72_q_glides: Shape::Notch, 72.0, RATES_EVEN;
    notch_96_f0_glides, notch_96_q_glides: Shape::Notch, 96.0, RATES_EVEN;
}

#[test]
fn eps_is_the_db_floor_at_unity() {
    let eps = 10f64.powf(0.02 / 20.0) - 1.0;
    assert!((EPS_LIN - eps).abs() < 1e-17, "{eps:e}");
    // At unity a linear step of ε is the dB measure's floor.
    assert!((20.0 * (1.0 + EPS_LIN).log10() - 0.02).abs() < 1e-12);
}
