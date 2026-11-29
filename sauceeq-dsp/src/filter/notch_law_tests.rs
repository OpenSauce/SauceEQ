//! `digital::notch`'s law without its hard switches: the review's
//! C6 (what the window and the a2 ≤ 0 side keep) and C8 (continuity at every boundary of the
//! law, independent of the glides), on the side and weight `digital::notch_probe` reads by the
//! code path `notch` takes (C4). The f0/fs grid is the approach note's §2 scan: 0.0005 –
//! 0.449·fs in steps of 0.0005 (898 points), Q 0.025 – 40 in 31 log steps, at 48 kHz (the law
//! depends on f0/fs and Q only).
// Tests may index and unwrap: a panic is a failed test, not an audio-path bug.
#![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::panic)]

use super::*;
use crate::band::{BandParams, Shape, Slope};
use crate::filter::{self, Design, Sections, Unsupported, prototype};

const FS: f64 = 48_000.0;

/// Every Notch slope with an even-order (`s² + 1`) section: the half orders' `Kind::Notch`
/// sections ride in 18 / 30, and 60 / 84 have the `[1, bw, 1]` section of 30 / 36.
const SLOPES: [f32; 10] = [12.0, 18.0, 24.0, 30.0, 36.0, 48.0, 60.0, 72.0, 84.0, 96.0];

/// The slopes whose frozen design (`filter::reference`, 24c0fbd) is the law before the current one
/// (`reference::tests::design_is_bit_identical_to_24c0fbd` held for them until then).
const FROZEN_SLOPES: [f32; 6] = [12.0, 24.0, 36.0, 48.0, 72.0, 96.0];

fn notch_band(slope: f32, f0: f64, q: f64) -> BandParams {
    BandParams {
        shape: Shape::Notch,
        slope: Slope::DbPerOct(slope),
        freq_hz: f0,
        gain_db: 0.0,
        q,
        enabled: true,
    }
}

fn qs() -> Vec<f64> {
    (0..31)
        .map(|i| 0.025 * 1600f64.powf(f64::from(i) / 30.0))
        .collect()
}

fn xs() -> impl Iterator<Item = f64> {
    (1..=898).map(|i| 0.0005 * f64::from(i))
}

/// The band's analog sections (the prototype is f0-free).
fn sections(slope: f32, q: f64) -> Vec<Analog> {
    prototype::sections(&notch_band(slope, 1000.0, q))
        .unwrap()
        .as_slice()
        .to_vec()
}

/// 512 frequencies, log-spaced from 10 Hz to 0.499·fs (as `tests/odd_slope_glide.rs`).
fn freqs() -> Vec<f64> {
    (0..512)
        .map(|i| 10.0 * (0.499 * FS / 10.0).powf(f64::from(i) / 511.0))
        .collect()
}

/// The largest |Δ dB| between two cascades over `f`, where either is above −60 dB.
fn step_db(a: &Result<Sections, Unsupported>, b: &Result<Sections, Unsupported>, f: &[f64]) -> f64 {
    let (a, b) = (a.as_ref().unwrap(), b.as_ref().unwrap());
    let mut most = 0.0f64;
    for &f in f {
        let (x, y) = (a.magnitude_db(FS, f), b.magnitude_db(FS, f));
        if x.max(y) > -60.0 {
            most = most.max((x - y).abs());
        }
    }
    most
}

/// The step of `design` across `x·fs·(1 ± 1e-9)` (C8).
fn step_across(
    design: &dyn Fn(&BandParams, Design, f64) -> Result<Sections, Unsupported>,
    slope: f32,
    q: f64,
    x: f64,
    f: &[f64],
) -> f64 {
    let at = |k: f64| design(&notch_band(slope, x * FS * k, q), Design::Matched, FS);
    step_db(&at(1.0 - 1e-9), &at(1.0 + 1e-9), f)
}

/// The boundaries of the law (C8, under the addendum's A2): m = 0, a2 = 0, ρ = ½ and
/// ρ = ½ − W. Each is a predicate on the probe that flips across its boundary.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Boundary {
    Margin,
    A2,
    RhoHalf,
    RhoWindowEnd,
}

impl Boundary {
    const ALL: [Boundary; 4] = [
        Boundary::Margin,
        Boundary::A2,
        Boundary::RhoHalf,
        Boundary::RhoWindowEnd,
    ];

    /// `None` where the boundary is not defined (a2 only where m > 0, ρ only where a2 > 0).
    fn side(self, p: &NotchProbe) -> Option<bool> {
        match self {
            Boundary::Margin => Some(p.margin > 0.0),
            Boundary::A2 => (p.margin > 0.0).then_some(p.a2 > 0.0),
            Boundary::RhoHalf => (p.a2 > 0.0).then_some(p.rho >= 0.5),
            Boundary::RhoWindowEnd => (p.a2 > 0.0).then_some(p.rho > 0.5 - NOTCH_DECAY_WIDTH),
        }
    }
}

/// Bisects f0/fs in `[lo, hi]` to the point where `flip` changes (it differs at the ends).
fn bisect(mut lo: f64, mut hi: f64, flip: impl Fn(f64) -> bool) -> f64 {
    let at_lo = flip(lo);
    assert_ne!(at_lo, flip(hi));
    while hi - lo > 1e-13 * hi {
        let mid = 0.5 * (lo + hi);
        if flip(mid) == at_lo {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// One of the probe's continuous inputs.
type Read = fn(&NotchProbe) -> f64;

/// The crossing of `value(probe) = level` for section `k` of `(slope, q)` inside `[lo, hi]`.
fn crossing(slope: f32, q: f64, k: usize, lo: f64, hi: f64, value: Read, level: f64) -> f64 {
    let a = sections(slope, q)[k];
    bisect(lo, hi, |x| value(&notch_probe(&a, x * FS, FS)) > level)
}

// C8's fixtures, the approach note's §7 literals (f0/fs), on the real code within 1e-6·fs:
// Notch 12 Q 0.93 a2 = 0 at 0.310344; Q 0.707 a2 = 0 at 0.220336 and a2 = −0.1 at 0.358880
// (the dropped a2 window's end, kept as a fixture of a2 itself); Notch 24 Q 4 section 0 ρ = ½ at
// 0.397677 and ρ = ¼ at 0.433446. At the default slope's switch today's design steps by the
// note's 0.9347 dB (linear 0.0510); the law does not step.
#[test]
fn row_notch_glide_law_literals() {
    let a2 = |p: &NotchProbe| p.a2;
    let rho = |p: &NotchProbe| p.rho;
    let f = freqs();
    let cases: [(f32, f64, usize, Read, f64, f64); 5] = [
        (12.0, 0.93, 0, a2, 0.0, 0.310_344),
        (12.0, 0.707, 0, a2, 0.0, 0.220_336),
        (12.0, 0.707, 0, a2, -0.1, 0.358_880),
        (24.0, 4.0, 0, rho, 0.5, 0.397_677),
        (24.0, 4.0, 0, rho, 0.25, 0.433_446),
    ];
    for (slope, q, k, value, level, literal) in cases {
        let x = crossing(slope, q, k, literal - 0.01, literal + 0.01, value, level);
        eprintln!("Notch {slope} Q {q} section {k} crosses {level} at {x:.7}·fs (note {literal})");
        assert!(
            (x - literal).abs() <= 1e-6,
            "{slope} {q}: {x} against {literal}"
        );
    }
    // Today's step at Notch 12 Q 0.93's a2 = 0 (the frozen copy is today's law there), and the
    // law's.
    let x = crossing(12.0, 0.93, 0, 0.30, 0.32, a2, 0.0);
    let today = step_across(&filter::reference::design, 12.0, 0.93, x, &f);
    let live = step_across(&filter::design, 12.0, 0.93, x, &f);
    eprintln!("Notch 12 Q 0.93 at a2 = 0: today steps {today:.4} dB, the law {live:.2e} dB");
    assert!((today - 0.9347).abs() < 5e-4, "{today}");
    assert!(live < 1e-3, "{live}");
}

// C8: for every `Kind::Notch` section of Notch 12 – 96, Q 0.025 – 40, every crossing of m = 0,
// a2 = 0, ρ = ½ and ρ = ½ − W below the section's `BLEND_TO` edge (where `matched` still
// reaches `notch`), bisected on the probe: the cascade's |H| (512 frequencies, −60 dB mask)
// changes by ≤ 1e-3 dB across f0·(1 ± 1e-9). The frozen copy (today's law on the grid's even
// slopes) is run on the same points and must fail at a2 = 0 and at ρ = ½: the measure sees
// today's switches.
#[test]
fn row_notch_glide_continuous_at_every_boundary() {
    let f = freqs();
    let mut crossings = [0usize; 4];
    let mut worst: [(f64, String); 4] = Default::default();
    let mut today = [(0usize, 0.0f64); 4];
    for slope in SLOPES {
        for q in qs() {
            let list = sections(slope, q);
            for (k, a) in list.iter().enumerate() {
                if a.kind != Kind::Notch {
                    continue;
                }
                let probes: Vec<(f64, NotchProbe)> = xs()
                    .map(|x| (x, notch_probe(a, x * FS, FS)))
                    .take_while(|(_, p)| p.t_freq < 1.0)
                    .collect();
                for pair in probes.windows(2) {
                    let ((x0, p0), (x1, p1)) = (pair[0], pair[1]);
                    for (i, b) in Boundary::ALL.into_iter().enumerate() {
                        let (Some(s0), Some(s1)) = (b.side(&p0), b.side(&p1)) else {
                            continue;
                        };
                        if s0 == s1 {
                            continue;
                        }
                        let x = bisect(x0, x1, |x| {
                            b.side(&notch_probe(a, x * FS, FS)).unwrap_or(!s0) != s0
                        });
                        let live = step_across(&filter::design, slope, q, x, &f);
                        crossings[i] += 1;
                        if live > worst[i].0 {
                            worst[i] = (live, format!("Notch {slope} Q {q:.4} s{k} {x:.6}·fs"));
                        }
                        assert!(
                            live <= 1e-3,
                            "{b:?}: Notch {slope} Q {q} section {k} at {x}·fs steps {live} dB"
                        );
                        if FROZEN_SLOPES.contains(&slope) {
                            let old = step_across(&filter::reference::design, slope, q, x, &f);
                            if old > 1e-3 {
                                today[i].0 += 1;
                                today[i].1 = today[i].1.max(old);
                            }
                        }
                    }
                }
            }
        }
    }
    for (i, b) in Boundary::ALL.into_iter().enumerate() {
        eprintln!(
            "C8 {b:?}: {} crossings, the law's largest step {:.2e} dB ({}); today (frozen, even \
             slopes) steps > 1e-3 dB at {}, largest {:.4} dB",
            crossings[i], worst[i].0, worst[i].1, today[i].0, today[i].1
        );
    }
    // Every boundary is reached on the grid.
    for (i, n) in crossings.into_iter().enumerate() {
        assert!(n >= 10, "{:?}: {n} crossings", Boundary::ALL[i]);
    }
    // Today's code fails at a2 = 0 and ρ = ½, and nowhere else.
    assert!(today[1].0 > 0 && today[2].0 > 0, "{today:?}");
    assert!(today[0].0 == 0 && today[3].0 == 0, "{today:?}");
}

/// `(b0, b1, b2, a1, a2)` all finite.
fn finite(b: &Biquad) -> bool {
    [b.b0, b.b1, b.b2, b.a1, b.a2].iter().all(|v| v.is_finite())
}

/// The largest pole radius of `z² + a1·z + a2`.
fn pole_radius(b: &Biquad) -> f64 {
    let disc = b.a1 * b.a1 - 4.0 * b.a2;
    if disc < 0.0 {
        b.a2.sqrt()
    } else {
        0.5 * (b.a1.abs() + disc.sqrt())
    }
}

/// The analog section's slower pole's decay per sample at `f0`, `fs`.
fn analog_decay(a: &Analog, f0: f64, fs: f64) -> f64 {
    let [d0, d1, d2] = a.den;
    let disc = d1 * d1 - 4.0 * d0 * d2;
    let sigma = if disc < 0.0 {
        d1 / (2.0 * d0)
    } else {
        2.0 * d2 / (d1 + disc.sqrt())
    };
    sigma * TAU * f0 / fs
}

fn stable(b: &Biquad) -> bool {
    b.a2.abs() < 1.0 && b.a1.abs() < 1.0 + b.a2
}

/// |H| of `b` against the analog section's at DC and at fs/2, the larger relative miss.
fn ends_miss(b: &Biquad, a: &Analog, f0: f64, fs: f64) -> f64 {
    let rel = |d: f64, x: f64| (d.sqrt() / a.magnitude_sq(x).sqrt() - 1.0).abs();
    rel(b.magnitude_sq(0.0), 0.0).max(rel(b.magnitude_sq(PI), 0.5 * fs / f0))
}

// C6 under the addendum's A2, on the note's §2 scan (10 slopes × 31 Q × 898 f0). The ρ window
// (0 < t < 1): finite, t ∈ (0, 1), stable, largest pole radius ≤ the larger side's + 1e-12,
// numerator symmetric to 1e-6, |H| at DC and fs/2 the analog's to 1e-9, and per section and per
// frequency (512) |H| between the two sides' (± 1e-9 relative), so "at most today's jump" is
// tested. The a2 ≤ 0 side: finite, stable, the numerator exactly symmetric, DC and fs/2 to 1e-9.
// Figures, pinned: the window's least slowest-pole decay over the analog's over final designs
// (after `matched`'s `t_freq`); for a2 ≤ 0, the least a2, the largest pole radius and the least
// slowest-pole decay ratio over final designs.
#[test]
fn row_notch_glide_window_is_convex() {
    let f: Vec<f64> = freqs().iter().map(|&f| TAU * f / FS).collect();
    let (mut window, mut negative) = (0usize, 0usize);
    let mut window_decay = (f64::INFINITY, String::new());
    let mut window_below = 0usize;
    let mut least_a2 = (f64::INFINITY, String::new());
    let mut radius = (0.0f64, String::new());
    let mut negative_decay = (f64::INFINITY, String::new());
    for slope in SLOPES {
        for q in qs() {
            for (k, a) in sections(slope, q).iter().enumerate() {
                if a.kind != Kind::Notch {
                    continue;
                }
                for x in xs() {
                    let f0 = x * FS;
                    let p = notch_probe(a, f0, FS);
                    let at = || format!("Notch {slope} Q {q:.4} s{k} {x:.4}·fs");
                    if !matches!(p.side, NotchSide::Window | NotchSide::SolveNegativeA2) {
                        continue;
                    }
                    let out = notch(a, f0, FS);
                    let s = notch_solve(a, f0, FS);
                    let v = normalise([1.0, s.b1, 1.0], factor(s.big));
                    assert!(finite(&out) && stable(&out), "{}: {out:?}", at());
                    assert!(ends_miss(&out, a, f0, FS) <= 1e-9, "{}: ends", at());
                    // The final design (after `matched`'s `t_freq`) where the law reaches it,
                    // its slowest pole's decay over the analog's, and today's there (`warped`,
                    // which `t_freq` blends with itself).
                    let w = warped(a, f0, FS);
                    let decay = |b: &Biquad| -pole_radius(b).ln() / analog_decay(a, f0, FS);
                    let (ratio, old) = if p.t_freq < 1.0 {
                        let fin = matched(a, &Rate::new(f0, FS), &mut Trig::default());
                        (decay(&fin), decay(&w))
                    } else {
                        (f64::INFINITY, f64::INFINITY)
                    };
                    if p.side == NotchSide::SolveNegativeA2 {
                        negative += 1;
                        assert_eq!(out, v, "{}", at());
                        assert_eq!(out.b0.to_bits(), out.b2.to_bits(), "{}", at());
                        if out.a2 < least_a2.0 {
                            least_a2 = (out.a2, at());
                        }
                        if pole_radius(&out) > radius.0 {
                            radius = (pole_radius(&out), at());
                        }
                        if ratio < negative_decay.0 {
                            negative_decay = (
                                ratio,
                                format!("{} (t_freq {:.4}, today {old:.4})", at(), p.t_freq),
                            );
                        }
                        continue;
                    }
                    window += 1;
                    assert!(p.t > 0.0 && p.t < 1.0, "{}: t {}", at(), p.t);
                    let r = pole_radius(&v).max(pole_radius(&w));
                    assert!(pole_radius(&out) <= r + 1e-12, "{}: radius", at());
                    assert!(
                        (out.b2 - out.b0).abs() <= 1e-6 * out.b0.abs(),
                        "{}: numerator",
                        at()
                    );
                    for &wf in &f {
                        let h = out.magnitude_sq(wf).sqrt();
                        let (hv, hw) = (v.magnitude_sq(wf).sqrt(), w.magnitude_sq(wf).sqrt());
                        assert!(
                            h >= hv.min(hw) * (1.0 - 1e-9) && h <= hv.max(hw) * (1.0 + 1e-9),
                            "{}: |H| {h} outside [{hv}, {hw}] at {wf}",
                            at()
                        );
                    }
                    window_below += usize::from(ratio < 0.5f64.min(old) - 1e-12);
                    if ratio < window_decay.0 {
                        window_decay = (ratio, format!("{} (today {old:.4})", at()));
                    }
                }
            }
        }
    }
    eprintln!(
        "C6 window (W {NOTCH_DECAY_WIDTH}): {window} sections; least slowest-pole decay / analog \
         over final designs {:.4} at {}; {window_below} below min(½, today's)",
        window_decay.0, window_decay.1
    );
    eprintln!(
        "C6 a2 ≤ 0: {negative} sections; least a2 {:.4} at {}; largest pole radius {:.5} at {}; \
         least slowest-pole decay / analog over final designs {:.4} at {}",
        least_a2.0, least_a2.1, radius.0, radius.1, negative_decay.0, negative_decay.1
    );
    assert!(window > 1000 && negative > 10_000, "{window} {negative}");
    // The figures as measured (an earlier port in brackets). The
    // window: least ratio 0.4982 (Notch 60 Q 3.42 at 0.449·fs, today's 0.4983 there), two
    // sections below min(½, today's) [the port: one, 0.499]. a2 ≤ 0: least a2 −0.6737
    // [−0.6737], largest pole radius 0.99917 [0.99917: the analog's own low pole], least final
    // ratio 0.3799 (Notch 12 Q 0.782 at 0.449·fs, t_freq 0.995, today 0.3783) [0.341 at Q 0.707,
    // 0.443·fs, on the port's grid].
    assert!((window_decay.0 - 0.4982).abs() < 1e-4, "{window_decay:?}");
    assert_eq!(window_below, 2);
    assert!((least_a2.0 + 0.6737).abs() < 1e-4, "{least_a2:?}");
    assert!((radius.0 - 0.99917).abs() < 1e-5, "{radius:?}");
    assert!(
        (negative_decay.0 - 0.3799).abs() < 1e-4,
        "{negative_decay:?}"
    );
}

// The law's change against today (review C14, the note's §3 table), report figures pinned as
// measured: per slope with a frozen design, the largest |Δ dB| of the cascade (512 frequencies,
// −60 dB mask) between the live design and the frozen copy (today's law), over 11 Q × 900 f0
// (0.0005 – 0.45·fs) at 48 kHz, read only where the law changes the band (elsewhere the bits are
// the frozen copy's, `reference::tests::notch_is_the_frozen_copy_outside_its_changed_sides`).
#[test]
fn row_notch_glide_change_against_today() {
    let f = freqs();
    let qs = [0.025, 0.1, 0.3, 0.5, 0.707, 0.93, 1.0, 1.5, 4.0, 10.0, 40.0];
    let mut most = Vec::new();
    for slope in FROZEN_SLOPES {
        let mut worst = (0.0f64, String::new());
        for q in qs {
            let list = sections(slope, q);
            for i in 1..=900 {
                let x = 0.0005 * f64::from(i);
                let moves = list.iter().filter(|a| a.kind == Kind::Notch).any(|a| {
                    let p = notch_probe(a, x * FS, FS);
                    p.side.changed() && p.t_freq < 1.0
                });
                if !moves {
                    continue;
                }
                let b = notch_band(slope, x * FS, q);
                let live = filter::design(&b, Design::Matched, FS);
                let old = filter::reference::design(&b, Design::Matched, FS);
                let d = step_db(&live, &old, &f);
                if d > worst.0 {
                    worst = (d, format!("Q {q} at {x:.4}·fs"));
                }
            }
        }
        eprintln!(
            "Notch {slope}: the law's largest change against today {:.4} dB ({})",
            worst.0, worst.1
        );
        most.push(worst);
    }
    let measured = [1.0253, 0.7730, 3.2606, 4.5969, 6.0571, 6.5234];
    for (i, (d, at)) in most.iter().enumerate() {
        assert!(
            (d - measured[i]).abs() < 1e-3,
            "Notch {}: {d} at {at}",
            FROZEN_SLOPES[i]
        );
    }
}
