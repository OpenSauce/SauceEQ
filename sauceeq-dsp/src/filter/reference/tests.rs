//! The design pins, in two kinds:
//! - **against the frozen copy of commit 24c0fbd, bit for bit, except [`EXCLUDED`]:** every
//!   design of the grid, every prototype, and the design errors over a fine slope sweep. A task
//!   that changes designs on purpose adds exactly the (shape, slope) pairs it changes to
//!   [`EXCLUDED`], each claimed for it in [`CLAIMS`]. Where it claims equality instead (a port,
//!   a region its rule leaves alone), it pins the live design to the frozen one within a
//!   relative 1e-12 with [`assert_live_near_frozen`].
//! - **live against live, independent of the frozen copy, on every pair:** the processor's
//!   design (`filter::design_cached` with a band's kept cache) equals the uncached
//!   `filter::design` the UI draws, and the processor's band status (`filter::unsupported`)
//!   equals that design's `Err`. These keep their meaning when designs change; with the
//!   frozen pins they also make the frozen processor of `process/reference.rs`, which designs
//!   through `filter::design`, a pin of processor logic only.
// Tests may index and unwrap: a panic is a failed test, not an audio-path bug.
#![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::panic)]

use crate::band::Shape::{
    AllPass, BandPass, Bell, HighCut, HighShelf, LowCut, LowShelf, Notch, TiltShelf,
};
use crate::band::{BandParams, Shape, Slope};
use crate::filter::{self, Design, Sections, Unsupported, prototype};

// ---- the exclusion list: the one place a task names the designs it changes ----

/// Change → the (shape, slope dB/oct) pairs whose designs it may change on purpose (the rule
/// only for Band Pass / High Shelf / Tilt Shelf
/// at 12 dB/oct and for every High Cut 2nd-order section):
///
/// | change | pairs |
/// |---|---|
/// | band-pass-12 | Band Pass 12 |
/// | bell-12 | Bell 12 |
/// | high-cut | High Cut 12 – 96 in steps of 6 (every slope with a 2nd-order section) |
/// | shelf-12 | High Shelf 12, Tilt Shelf 12 |
/// | odd-slopes | Notch 6, 18, 30; Band Pass 18, 30 (no design before); Band Pass 6 |
/// | notch-law | Notch 12 – 96 in steps of 12 (`digital::notch`'s law; Notch 6, 18, 30 move too and are excluded for odd-slopes already) |
/// | shared-map-low-cut | Low Cut 54 – 96 in steps of 6 under `Design::Matched` (the shared map from 72, faded in from 48; `Design::Bilinear` keeps its bits: `low_cut_bilinear_keeps_its_frozen_bits`) |
///
/// A change that must change a pair not listed here adds it to this table in its own diff, where
/// review sees it.
const CLAIMS: &[(&str, Shape, &[f32])] = &[
    ("band-pass-12", BandPass, &[12.0]),
    ("bell-12", Bell, &[12.0]),
    (
        "high-cut",
        HighCut,
        &[
            12.0, 18.0, 24.0, 30.0, 36.0, 42.0, 48.0, 54.0, 60.0, 66.0, 72.0, 78.0, 84.0, 90.0,
            96.0,
        ],
    ),
    ("shelf-12", HighShelf, &[12.0]),
    ("shelf-12", TiltShelf, &[12.0]),
    ("odd-slopes", Notch, &[6.0, 18.0, 30.0]),
    ("odd-slopes", BandPass, &[6.0, 18.0, 30.0]),
    (
        "notch-law",
        Notch,
        &[12.0, 24.0, 36.0, 48.0, 60.0, 72.0, 84.0, 96.0],
    ),
    (
        "shared-map-low-cut",
        LowCut,
        &[54.0, 60.0, 66.0, 72.0, 78.0, 84.0, 90.0, 96.0],
    ),
];

/// **The exclusion list.** `(task, shape, slope dB/oct)`: the frozen pins skip every band of
/// that shape and slope (every f0, gain, Q, rate and `Design`), because the task changed its
/// design on purpose. Each task adds exactly the pairs it changes, each claimed for it in
/// [`CLAIMS`] (`every_excluded_pair_is_claimed_by_its_task`). Empty at first, where every
/// design was bit for bit 24c0fbd's.
const EXCLUDED: &[(&str, Shape, f32)] = &[
    // The port onto `filter::rule` (D normalised at f0) moves last bits: pinned within 1e-12 by
    // `bell_12_is_near_the_frozen_copy`.
    ("bell-12", Bell, 12.0),
    // The Band Pass 12 rule replaces (B)'s DC / f0 / Nyquist solve; steeper Band Passes stay
    // bit for bit (`Kind::BandPass` only at 12 dB/oct).
    ("band-pass-12", BandPass, 12.0),
    // 24c0fbd had no design for these (`Err(Slope)`); Notch 6 is now Notch 12
    // bit for bit (`prototype::tests::notch_6_is_notch_12_bit_for_bit`), 18 and 30
    // the half orders.
    ("odd-slopes", Notch, 6.0),
    ("odd-slopes", Notch, 18.0),
    ("odd-slopes", Notch, 30.0),
    ("odd-slopes", BandPass, 18.0),
    ("odd-slopes", BandPass, 30.0),
    // Band Pass 6 (no design at 24c0fbd), the ladder. Its `digital::poles`
    // closed form above ζ·wn 200 changes no other pair's bits (no other design reaches it:
    // `digital::tests::poles_switch_is_above_every_other_design`; these pins check the rest).
    ("odd-slopes", BandPass, 6.0),
    // `digital::notch` takes the solve for every a2 ≤ 0 and blends into `warped` below
    // ρ = ½; every other section keeps its bits (`notch_is_the_frozen_copy_outside_its_changed_sides`).
    // The grid's Notch slopes (it has no 60 / 84).
    ("notch-law", Notch, 12.0),
    ("notch-law", Notch, 24.0),
    ("notch-law", Notch, 36.0),
    ("notch-law", Notch, 48.0),
    ("notch-law", Notch, 72.0),
    ("notch-law", Notch, 96.0),
    // Low Cut from 72 dB/oct through one shared frequency map under `Design::Matched`
    // (`filter::map_rule`; the grid's slopes, it has no 54 … 90). `Design::Bilinear` is pinned
    // apart (`low_cut_bilinear_keeps_its_frozen_bits`); Low Cut 48 and below stay compared.
    ("shared-map-low-cut", LowCut, 72.0),
    ("shared-map-low-cut", LowCut, 96.0),
];

/// The shapes whose `Slope::Brickwall` the frozen pins skip: 24c0fbd had no design for a
/// brickwall (`Err(Brickwall)`); the cuts' elliptic brickwall is a new design, pinned by
/// `filter::brickwall`'s tests and `tests/brickwall.rs`. Brickwall on every other shape still
/// fails as at 24c0fbd and stays compared.
const EXCLUDED_BRICKWALL: &[Shape] = &[LowCut, HighCut];

/// The shapes that design between the 6 dB/oct steps (fractional-slopes): 24c0fbd had no design
/// there (`Err(Slope)`), and none for Notch / Band Pass at the odd LP orders 42, 54 … 90; the
/// in-between designs are new, pinned by `tests/fractional_cuts.rs`. Notch 0 (below its
/// minimum, unreachable) now runs the 12 like Notch 6. Every list entry keeps its bits
/// ([`entries_are_bit_identical_to_24c0fbd`]). Notch / Band Pass 30 move again (their zero on
/// the newborn real pole): already on [`EXCLUDED`] for odd-slopes. The gain shapes (Bell from
/// 12 dB/oct, shelves, Tilt Shelf, All Pass) design between the steps too, pinned by
/// `tests/fractional_gain_shapes.rs`; a Bell below 12 dB/oct still fails as at 24c0fbd and stays
/// compared.
const EXCLUDED_FRACTIONAL: &[Shape] = &[
    LowCut, HighCut, Notch, BandPass, Bell, LowShelf, HighShelf, TiltShelf, AllPass,
];

/// `true` for a band [`EXCLUDED_FRACTIONAL`] skips: one of its shapes at a slope off the
/// 6 dB/oct steps (a Bell from 12 dB/oct), Notch / Band Pass at an odd LP order from 42 dB/oct,
/// or Notch 0.
fn fractional(b: &BandParams) -> bool {
    let Slope::DbPerOct(s) = b.slope else {
        return false;
    };
    EXCLUDED_FRACTIONAL.contains(&b.shape)
        && !(b.shape == Bell && s < 12.0)
        && ((s / 6.0).fract() != 0.0
            || (b.shape == Notch && s == 0.0)
            || (matches!(b.shape, Notch | BandPass) && s >= 42.0 && (s / 6.0) % 2.0 == 1.0))
}

/// `true` when the frozen pins skip `b` (its shape and slope are on [`EXCLUDED`], it is a
/// brickwall on [`EXCLUDED_BRICKWALL`], or [`fractional`]).
fn excluded(b: &BandParams) -> bool {
    (b.slope == Slope::Brickwall && EXCLUDED_BRICKWALL.contains(&b.shape))
        || fractional(b)
        || EXCLUDED
            .iter()
            .any(|&(_, shape, db)| b.shape == shape && b.slope == Slope::DbPerOct(db))
}

/// The entries of `excluded` that their task has not claimed in `claims`, or that repeat.
fn unclaimed(
    excluded: &[(&str, Shape, f32)],
    claims: &[(&str, Shape, &[f32])],
) -> Vec<(String, Shape, f32)> {
    excluded
        .iter()
        .enumerate()
        .filter(|&(i, &(task, shape, db))| {
            let claimed = claims
                .iter()
                .any(|&(t, s, dbs)| t == task && s == shape && dbs.contains(&db));
            let repeated = excluded[..i].iter().any(|&(_, s, d)| s == shape && d == db);
            !claimed || repeated
        })
        .map(|(_, &(task, shape, db))| (task.to_owned(), shape, db))
        .collect()
}

#[test]
fn every_excluded_pair_is_claimed_by_its_task() {
    let bad = unclaimed(EXCLUDED, CLAIMS);
    assert!(bad.is_empty(), "unclaimed or repeated exclusions: {bad:?}");
    // The brickwall exclusion: the cuts only, which design now where 24c0fbd refused; every
    // other shape's Brickwall still fails, live and frozen alike (Even Tilt ignores its slope).
    for shape in Shape::ALL.into_iter().filter(|&s| s != Shape::FlatTilt) {
        let b = BandParams {
            shape,
            slope: Slope::Brickwall,
            freq_hz: 1000.0,
            gain_db: 6.0,
            q: 1.0,
            enabled: true,
        };
        let cut = matches!(shape, LowCut | HighCut);
        assert_eq!(excluded(&b), cut, "{shape:?}");
        assert_eq!(filter::unsupported(&b).is_none(), cut, "{shape:?}");
        let frozen = super::design(&b, Design::Matched, 48e3).err();
        assert_eq!(frozen, Some(Unsupported::Brickwall), "{shape:?}");
    }
    // Every claim names a pair that designs (a typo such as 13 dB/oct would claim nothing).
    for &(task, shape, dbs) in CLAIMS {
        for &db in dbs {
            let b = BandParams {
                shape,
                slope: Slope::DbPerOct(db),
                freq_hz: 1000.0,
                gain_db: 6.0,
                q: 1.0,
                enabled: true,
            };
            assert_eq!(filter::unsupported(&b), None, "{task}: {shape:?} {db}");
        }
    }
    // The check itself: a pair claimed by another task, a task that claims nothing, a slope
    // outside the claim and a repeat are each caught; a claimed pair is not.
    let ok = ("bell-12", Bell, 12.0);
    assert!(unclaimed(&[ok], CLAIMS).is_empty());
    for bad in [
        ("bell-12", HighCut, 12.0),
        ("unknown", Bell, 12.0),
        ("bell-12", Bell, 18.0),
    ] {
        assert_eq!(unclaimed(&[ok, bad], CLAIMS).len(), 1, "{bad:?}");
    }
    assert_eq!(unclaimed(&[ok, ok], CLAIMS).len(), 1, "repeat");
}

// ---- the grid ----

/// `true` when both results are the same bits: the same sections with every coefficient's
/// bits equal, or the same error.
fn same(a: &Result<Sections, Unsupported>, b: &Result<Sections, Unsupported>) -> bool {
    match (a, b) {
        (Ok(a), Ok(b)) => {
            a.as_slice().len() == b.as_slice().len()
                && a.as_slice().iter().zip(b.as_slice()).all(|(x, y)| {
                    [x.b0, x.b1, x.b2, x.a1, x.a2]
                        .iter()
                        .zip([y.b0, y.b1, y.b2, y.a1, y.a2])
                        .all(|(p, q)| p.to_bits() == q.to_bits())
                })
        }
        (Err(a), Err(b)) => a == b,
        _ => false,
    }
}

const SLOPES: [Slope; 13] = [
    Slope::DbPerOct(0.0),
    Slope::DbPerOct(6.0),
    Slope::DbPerOct(12.0),
    Slope::DbPerOct(18.0),
    Slope::DbPerOct(24.0),
    Slope::DbPerOct(30.0),
    Slope::DbPerOct(36.0),
    Slope::DbPerOct(42.0),
    Slope::DbPerOct(48.0),
    Slope::DbPerOct(72.0),
    Slope::DbPerOct(96.0),
    Slope::DbPerOct(30.5),
    Slope::Brickwall,
];
const GAINS: [f64; 13] = [
    -30.0, -18.0, -6.0, -0.5, -1e-6, -0.0, 0.0, 1e-6, 0.5, 3.0, 6.0, 18.0, 30.0,
];
const QS: [f64; 5] = [0.025, 0.3, 1.0, 4.5, 40.0];
const RATES: [f64; 4] = [44_100.0, 48_000.0, 96_000.0, 192_000.0];

/// Every band of the grid: all shapes and slopes above, Q 0.025–40, f0 10 Hz–30 kHz in half
/// octaves (the last 30 kHz), gains ±30 … ±1e-6 and ±0 dB (two gains for shapes without gain).
fn grid(mut each: impl FnMut(BandParams)) {
    let f0s = (0..=24).map(|k| (10.0 * 2f64.powf(f64::from(k) / 2.0)).min(30_000.0));
    let f0s: Vec<f64> = f0s.collect();
    for shape in Shape::ALL {
        let gains: &[f64] = if shape.has_gain() {
            &GAINS
        } else {
            &[0.0, -6.0]
        };
        for slope in SLOPES {
            for &q in &QS {
                for &gain_db in gains {
                    for &freq_hz in &f0s {
                        each(BandParams {
                            shape,
                            slope,
                            freq_hz,
                            gain_db,
                            q,
                            enabled: true,
                        });
                    }
                }
            }
        }
    }
}

/// Every shape at every slope 0–96 dB/oct in 0.5 steps, a few off-grid slopes and Brickwall,
/// either gain sign, at 1 kHz and Q 1: where designs fail (fractional, odd-order Notch / Band
/// Pass, sub-12 Bell, Brickwall).
fn slope_sweep(mut each: impl FnMut(BandParams)) {
    let mut slopes: Vec<Slope> = (0..=192).map(|k| Slope::DbPerOct(k as f32 / 2.0)).collect();
    slopes.extend([7.7, 30.25, 95.9, 1e-7, 100.0].map(Slope::DbPerOct));
    slopes.push(Slope::Brickwall);
    for shape in Shape::ALL {
        for &slope in &slopes {
            for gain_db in [-6.0, 6.0] {
                each(BandParams {
                    shape,
                    slope,
                    freq_hz: 1000.0,
                    gain_db,
                    q: 1.0,
                    enabled: true,
                });
            }
        }
    }
}

// ---- against the frozen copy, bit for bit, except EXCLUDED ----

// `filter::design` (the UI's curves and every design the processor runs) equals the frozen
// design on the whole grid, both `Design` variants, four rates, `Err` included.
#[test]
fn design_is_bit_identical_to_24c0fbd() {
    let (mut count, mut skipped) = (0usize, 0usize);
    grid(|b| {
        if excluded(&b) {
            skipped += 1;
            return;
        }
        for fs in RATES {
            for d in Design::ALL {
                let (live, frozen) = (filter::design(&b, d, fs), super::design(&b, d, fs));
                assert!(
                    same(&live, &frozen),
                    "{b:?} {d:?} @ {fs}: {live:?} vs {frozen:?}"
                );
                count += 1;
            }
        }
    });
    assert!(count > 300_000, "{count} ({skipped} bands excluded)");
}

// The same comparison on the list entries only (every slope a multiple of 6 dB/oct, and
// Brickwall): the in-between designs are new, the entries keep their bits (only Notch / Band
// Pass 30 change, their zero moved to the newborn real pole, and they are on `EXCLUDED`).
#[test]
fn entries_are_bit_identical_to_24c0fbd() {
    let (mut count, mut skipped) = (0usize, 0usize);
    grid(|b| {
        let off_step = matches!(b.slope, Slope::DbPerOct(s) if (s / 6.0).fract() != 0.0);
        if excluded(&b) || off_step {
            skipped += 1;
            return;
        }
        for fs in RATES {
            for d in Design::ALL {
                let (live, frozen) = (filter::design(&b, d, fs), super::design(&b, d, fs));
                assert!(
                    same(&live, &frozen),
                    "{b:?} {d:?} @ {fs}: {live:?} vs {frozen:?}"
                );
                count += 1;
            }
        }
    });
    assert!(count > 100_000, "{count} ({skipped} bands skipped)");
}

// The shared-map exclusion is `Design::Matched`'s only: Low Cut 72 / 96 on the grid under
// `Design::Bilinear` (every f0, Q, gain and rate) is the frozen design bit for bit.
#[test]
fn low_cut_bilinear_keeps_its_frozen_bits() {
    let mut count = 0usize;
    grid(|b| {
        if b.shape != LowCut || !matches!(b.slope, Slope::DbPerOct(s) if s == 72.0 || s == 96.0) {
            return;
        }
        for fs in RATES {
            let (live, frozen) = (
                filter::design(&b, Design::Bilinear, fs),
                super::design(&b, Design::Bilinear, fs),
            );
            assert!(same(&live, &frozen), "{b:?} @ {fs}: {live:?} vs {frozen:?}");
            count += 1;
        }
    });
    assert!(count > 1_000, "{count}");
}

// `prototype::sections` (the UI's analog curves) equals the frozen prototype on the grid.
#[test]
fn sections_are_bit_identical_to_24c0fbd() {
    let mut count = 0usize;
    grid(|b| {
        if excluded(&b) {
            return;
        }
        let (live, frozen) = (prototype::sections(&b), super::prototype::sections(&b));
        match (&live, &frozen) {
            (Ok(l), Ok(f)) => {
                assert_eq!(l.as_slice().len(), f.as_slice().len(), "{b:?}");
                for (x, y) in l.as_slice().iter().zip(f.as_slice()) {
                    let bits = |a: [f64; 3]| a.map(f64::to_bits);
                    assert_eq!(bits(x.num), bits(y.num), "{b:?}");
                    assert_eq!(bits(x.den), bits(y.den), "{b:?}");
                    assert_eq!(format!("{:?}", x.kind), format!("{:?}", y.kind), "{b:?}");
                }
            }
            (Err(l), Err(f)) => assert_eq!(l, f, "{b:?}"),
            _ => panic!("{b:?}: {:?} vs {:?}", live.err(), frozen.err()),
        }
        count += 1;
    });
    assert!(count > 10_000, "{count}");
}

// Which slopes design at all is 24c0fbd's, on the fine sweep the grid's 13 slopes do not cover.
#[test]
fn design_errors_on_the_slope_sweep_are_24c0fbds() {
    let mut errors = 0;
    slope_sweep(|b| {
        if excluded(&b) {
            return;
        }
        for fs in [44_100.0, 96_000.0] {
            for d in Design::ALL {
                let (live, frozen) = (
                    filter::design(&b, d, fs).err(),
                    super::design(&b, d, fs).err(),
                );
                assert_eq!(live, frozen, "{b:?} {d:?} @ {fs}");
                errors += usize::from(frozen.is_some());
            }
        }
    });
    // The failures that remain (sub-12 Bell, above 96 dB/oct, Brickwall on a shape that is no cut).
    assert!(errors >= 264, "{errors}");
}

// ---- live against live, on every pair ----

// The processor sets a band's status from `filter::unsupported` instead of a
// design. It equals the live design's `Err` on the fine slope sweep at two rates and on the
// whole grid at four, both `Design` variants.
#[test]
fn unsupported_is_the_live_designs_err() {
    let mut errors = 0;
    slope_sweep(|b| {
        for fs in [44_100.0, 96_000.0] {
            for d in Design::ALL {
                let want = filter::design(&b, d, fs).err();
                assert_eq!(filter::unsupported(&b), want, "{b:?} {d:?} @ {fs}");
                errors += usize::from(want.is_some());
            }
        }
    });
    // Both kinds of failure ran (sub-12 Bell, above 96 dB/oct, Brickwall on a shape that is no
    // cut: 41 bands × 8; every shape designs between the steps).
    assert!(errors >= 328, "{errors}");
    let mut count = 0usize;
    grid(|b| {
        let status = filter::unsupported(&b);
        for fs in RATES {
            for d in Design::ALL {
                assert_eq!(
                    status,
                    filter::design(&b, d, fs).err(),
                    "{b:?} {d:?} @ {fs}"
                );
                count += 1;
            }
        }
    });
    assert!(count > 300_000, "{count}");
}

// One cache kept through the whole grid in two orders, as a band keeps its
// own: frequency innermost (gain, Q, slope and shape change between runs of it), then shape
// innermost (every shape and slope, the Low Cut ↔ Low Shelf switch with a shared (n, k, q)
// among them, at one f0, gain and Q at a time) with the rate changing every pass. Every
// design equals the uncached `filter::design`.
#[test]
fn a_kept_cache_designs_like_filter_design() {
    let mut cache = filter::Cache::new();
    let mut count = 0usize;
    grid(|b| {
        let fs = RATES[count % RATES.len()];
        let cached = filter::design_cached(&b, Design::Matched, fs, &mut cache);
        let uncached = filter::design(&b, Design::Matched, fs);
        assert!(
            same(&cached, &uncached),
            "{b:?} @ {fs}: {cached:?} vs {uncached:?}"
        );
        count += 1;
    });
    let mut bands = Vec::new();
    grid(|b| bands.push(b));
    bands.sort_by(|x, y| {
        let key = |b: &BandParams| [b.freq_hz, b.gain_db, b.q];
        key(x).partial_cmp(&key(y)).unwrap()
    });
    for (i, b) in bands.iter().enumerate() {
        for d in Design::ALL {
            let fs = RATES[(i / 997) % RATES.len()];
            let cached = filter::design_cached(b, d, fs, &mut cache);
            let uncached = filter::design(b, d, fs);
            assert!(
                same(&cached, &uncached),
                "{b:?} {d:?} @ {fs}: {cached:?} vs {uncached:?}"
            );
        }
    }
    assert!(count > 100_000, "{count}");
}

// The 18 dB/oct Bell's root angle moves with the gain (`half_order_18_damping`): a cache keyed
// on anything but the angle's bits would return a stale `sin_cos` while only the gain moves.
#[test]
fn a_kept_cache_follows_the_18_db_bells_moving_angle() {
    let mut cache = filter::Cache::new();
    for k in -3000..=3000 {
        let b = BandParams {
            shape: Shape::Bell,
            slope: Slope::DbPerOct(18.0),
            freq_hz: 1000.0,
            gain_db: f64::from(k) * 0.01,
            q: 1.0,
            enabled: true,
        };
        for fs in [44_100.0, 48_000.0] {
            let cached = filter::design_cached(&b, Design::Matched, fs, &mut cache);
            assert!(
                same(&cached, &filter::design(&b, Design::Matched, fs)),
                "{b:?} @ {fs}"
            );
        }
    }
}

// ---- equality claims within 1e-12, for the filter-rule tasks ----

/// The tolerance of an equality claim against the frozen copy: relative 1e-12.
const NEAR: f64 = 1e-12;

/// `‖x − y‖∞ / ‖y‖∞`; 0 when both are 0; NaN when any value on either side is not finite
/// (`f64::max` would drop a NaN difference, and inf − inf is one).
fn rel(x: &[f64], y: &[f64]) -> f64 {
    if !x.iter().chain(y).all(|v| v.is_finite()) {
        return f64::NAN;
    }
    let diff = x
        .iter()
        .zip(y)
        .map(|(p, q)| (p - q).abs())
        .fold(0.0, f64::max);
    let size = y.iter().map(|q| q.abs()).fold(0.0, f64::max);
    if diff == 0.0 { 0.0 } else { diff / size }
}

/// How far `a` is from `b`, relative: per section the larger of the numerator's
/// `‖Δ(b0, b1, b2)‖∞ / ‖(b0, b1, b2)‖∞` and the denominator's `‖Δ(1, a1, a2)‖∞ / ‖(1, a1, a2)‖∞`
/// (each polynomial against its own size, so a coefficient that is 0 in one and 1e-17 in the
/// other does not count, and a numerator of 1e-8 is not judged against the denominator's 1),
/// the largest over the sections. 0 for the same error; `None` when they do not compare (an
/// `Err` and an `Ok`, two different errors, other section counts, or any coefficient on either
/// side that is NaN or infinite).
fn distance(a: &Result<Sections, Unsupported>, b: &Result<Sections, Unsupported>) -> Option<f64> {
    match (a, b) {
        (Err(x), Err(y)) => (x == y).then_some(0.0),
        (Ok(x), Ok(y)) if x.as_slice().len() == y.as_slice().len() => {
            let mut worst = 0.0f64;
            for (p, q) in x.as_slice().iter().zip(y.as_slice()) {
                let num = rel(&[p.b0, p.b1, p.b2], &[q.b0, q.b1, q.b2]);
                let den = rel(&[1.0, p.a1, p.a2], &[1.0, q.a1, q.a2]);
                if !(num.is_finite() && den.is_finite()) {
                    return None;
                }
                worst = worst.max(num).max(den);
            }
            Some(worst)
        }
        _ => None,
    }
}

type DesignFn<'a> = &'a dyn Fn(&BandParams, Design, f64) -> Result<Sections, Unsupported>;

/// `live` against `frozen` on every `(band, rate)` of `region`, both `Design`s: the number of
/// designs compared and the largest [`distance`], or the first pair further apart than
/// [`NEAR`] (or not comparable).
fn near(
    region: &[(BandParams, f64)],
    live: DesignFn<'_>,
    frozen: DesignFn<'_>,
) -> Result<(usize, f64), String> {
    let mut worst = 0.0f64;
    for &(b, fs) in region {
        for d in Design::ALL {
            let (l, f) = (live(&b, d, fs), frozen(&b, d, fs));
            match distance(&l, &f) {
                Some(x) if x <= NEAR => worst = worst.max(x),
                x => return Err(format!("{b:?} {d:?} @ {fs}: {x:?}: {l:?} vs {f:?}")),
            }
        }
    }
    Ok((region.len() * Design::ALL.len(), worst))
}

/// The grid's bands × [`RATES`] that `keep` admits: a region for [`assert_live_near_frozen`].
fn grid_region(keep: impl Fn(&BandParams, f64) -> bool) -> Vec<(BandParams, f64)> {
    let mut region = Vec::new();
    grid(|b| region.extend(RATES.iter().filter(|&&fs| keep(&b, fs)).map(|&fs| (b, fs))));
    region
}

/// **For a task's equality claim:** the live design equals the frozen copy within a relative
/// [`NEAR`] (= 1e-12, [`distance`]) on every `(band, rate)` of `region`, both `Design`s.
/// Panics naming the first band outside; returns the number of designs compared (assert a
/// floor on it, so an empty region cannot pass).
fn assert_live_near_frozen(region: &[(BandParams, f64)]) -> usize {
    match near(region, &filter::design, &super::design) {
        Ok((count, _)) => count,
        Err(e) => panic!("not within {NEAR:e} of 24c0fbd: {e}"),
    }
}

// The helper's self-test, on a region no task claims (Bell 24 at Q ≤ 8, f0 ≤ 0.375·fs; the
// approach note §5 leaves steep Bells untouched), so it keeps holding while the filter-rule
// tasks change their pairs: the live design is the frozen one there (distance 0), and the
// comparison catches a 2e-12 relative change in one coefficient of one section while passing
// 5e-13; it also catches a NaN or infinite coefficient on either side, an `Err` against an
// `Ok` and another section count.
#[test]
fn near_frozen_holds_today_and_catches_a_2e_12_change() {
    let pair = (Bell, 24.0);
    assert!(
        !CLAIMS
            .iter()
            .any(|&(_, s, dbs)| s == pair.0 && dbs.contains(&pair.1)),
        "the self-test's region must stay unclaimed: move it"
    );
    let region = grid_region(|b, fs| {
        b.shape == pair.0
            && b.slope == Slope::DbPerOct(pair.1)
            && b.q <= 8.0
            && b.freq_hz <= 0.375 * fs
    });
    assert!(assert_live_near_frozen(&region) > 5_000);
    assert_eq!(
        near(&region, &filter::design, &super::design).unwrap().1,
        0.0
    );

    let scaled = |by: f64| {
        move |b: &BandParams, d: Design, fs: f64| {
            filter::design(b, d, fs).map(|mut s| {
                s.sections[0].a2 *= 1.0 + by;
                s
            })
        }
    };
    assert!(near(&region, &scaled(5e-13), &super::design).is_ok());
    assert!(near(&region, &scaled(2e-12), &super::design).is_err());

    // A coefficient that is not finite never compares, on either side or on both.
    for bad in [f64::NAN, f64::INFINITY] {
        let broken = move |b: &BandParams, d: Design, fs: f64| {
            filter::design(b, d, fs).map(|mut s| {
                s.sections[0].b1 = bad;
                s
            })
        };
        assert!(near(&region[..1], &broken, &super::design).is_err());
        assert!(near(&region[..1], &filter::design, &broken).is_err());
        assert!(near(&region[..1], &broken, &broken).is_err());
    }

    let one = &region[..1];
    let failed = |_: &BandParams, _: Design, _: f64| -> Result<Sections, Unsupported> {
        Err(Unsupported::Brickwall)
    };
    assert!(near(one, &failed, &super::design).is_err());
    let shorter = |b: &BandParams, d: Design, fs: f64| {
        filter::design(b, d, fs).map(|mut s| {
            s.len -= 1;
            s
        })
    };
    assert!(near(one, &shorter, &super::design).is_err());
}

// bell-12's equality claim: where the rule's law is unchanged, Bell 12 at Q ≤ 8
// (the fb clamp, 0.995·f0, binds from Q 10; the old one from Q 8) and f0 ≤ 0.375·fs (fw's
// kink: below it fw = 0.45·fs, as the old Nyquist source below its ramp from 0.38·fs), the live
// design is within a relative 1e-12 of the frozen copy (both `Design`s, every gain and rate).
// The port onto `filter::rule` (D normalised at f0 instead of DC) is what moves last bits here.
// On the port commit the claim held on the whole grid except where the 4×4 system is worst
// conditioned (Q 40 above 0.125·fs, Q 0.025 above 0.375·fs: up to 4.8e-11, and there the frozen
// copy was the one off the rule's exact 60-digit solution).
#[test]
fn bell_12_is_near_the_frozen_copy() {
    let region = grid_region(|b, fs| {
        b.shape == Bell && b.slope == Slope::DbPerOct(12.0) && b.q <= 8.0 && b.freq_hz <= 0.375 * fs
    });
    let (count, worst) = near(&region, &filter::design, &super::design)
        .unwrap_or_else(|e| panic!("not within {NEAR:e} of 24c0fbd: {e}"));
    eprintln!("bell-12 Bell 12 against 24c0fbd: {count} designs, largest distance {worst:e}");
    assert!(count >= 9_000, "{count}");
}

// ---- notch-law: the Notch law's bits outside its changed sides ----

/// The grid's Notch slopes claimed by notch-law.
const NOTCH_SLOPES: [f32; 6] = [12.0, 24.0, 36.0, 48.0, 72.0, 96.0];

/// `true` when `notch`'s law changes the design of `b` at `fs` (review C7, A2): a `Kind::Notch`
/// section on the a2 ≤ 0 side or inside the ρ window that `matched` still hands to `notch`
/// (`t_freq` < 1), by `digital::notch_probe` (the code path `notch` takes).
fn notch_law_changes(b: &BandParams, fs: f64) -> bool {
    let proto = prototype::sections(b).unwrap();
    proto
        .as_slice()
        .iter()
        .filter(|a| a.kind == prototype::Kind::Notch)
        .any(|a| {
            let p = super::super::digital::notch_probe(a, b.freq_hz, fs);
            p.side.changed() && p.t_freq < 1.0
        })
}

// (a) on the grid's Notch 12 – 96 bands, every (band, rate)
// whose every `Kind::Notch` section takes the solve with ρ ≥ ½, `warped` past the ρ window or at
// m ≤ 0, or sits behind `t_freq` = 1, is the frozen copy bit for bit, both `Design`s; (b) every
// design that differs has a section on the a2 ≤ 0 side or inside the ρ window, with a floor per
// slope on how many differ (measured). The frozen copy
// (`reference/digital.rs`) is not edited.
#[test]
fn notch_is_the_frozen_copy_outside_its_changed_sides() {
    let (mut kept, mut changed) = (0usize, [0usize; 6]);
    let mut differing = [0usize; 6];
    grid(|b| {
        let Some(i) = NOTCH_SLOPES
            .iter()
            .position(|&s| b.shape == Notch && b.slope == Slope::DbPerOct(s))
        else {
            return;
        };
        for fs in RATES {
            let moves = notch_law_changes(&b, fs);
            changed[i] += usize::from(moves);
            for d in Design::ALL {
                let (live, frozen) = (filter::design(&b, d, fs), super::design(&b, d, fs));
                if same(&live, &frozen) {
                    kept += usize::from(!moves);
                    continue;
                }
                assert!(
                    moves,
                    "{b:?} {d:?} @ {fs}: differs outside the changed sides"
                );
                differing[i] += 1;
            }
        }
    });
    eprintln!(
        "notch-law grid, Notch {NOTCH_SLOPES:?}: {kept} designs kept bit for bit; \
         (band, rate) pairs on a changed side {changed:?}; designs that differ {differing:?}"
    );
    assert!(kept >= 11_356, "{kept}");
    // Measured. Notch 24 has none on the grid: its ρ windows
    // (Q ≥ 1.5, ≈ 0.38 – 0.43·fs, 0.10 of ρ wide) fall between the grid's points and its a2 < 0
    // only near Q 0.1; `digital::notch_law_tests` and the glides cover it off the grid.
    let floors = [126, 0, 128, 16, 20, 32];
    for i in 0..6 {
        assert!(
            differing[i] >= floors[i],
            "Notch {}: {} differ, floor {}",
            NOTCH_SLOPES[i],
            differing[i],
            floors[i]
        );
    }
}

// The scenes listed as unchanged by the Notch law
// (all at 48 kHz): no `Kind::Notch` section is on a changed side,
// and the designs that the frozen copy has are its bits. The 21 listing scenes with a Notch
// (curve-notch-1k-q1-autogain is curve-notch-1k-q1's band), OUT_OF_SCOPE curve-notch-3k-q1-slope96,
// and curve-notch-10k-q0.707, -6800-q0.5, -16k-q1, -18500-q4-slope24, -20200-q4-slope24,
// -21200-q4-slope24, -10700-q1-slope96.
#[test]
fn notch_scenes_the_ruling_keeps_are_unchanged() {
    let scenes: [(f32, f64, f64); 29] = [
        (12.0, 1000.0, 1.0),
        (12.0, 1000.0, 0.5),
        (12.0, 1000.0, 4.0),
        (12.0, 3000.0, 1.0),
        (12.0, 3000.0, 10.0),
        (24.0, 3000.0, 1.0),
        (36.0, 1000.0, 1.0),
        (48.0, 1000.0, 1.0),
        (72.0, 1000.0, 1.0),
        (96.0, 1000.0, 1.0),
        (96.0, 2000.0, 1.0),
        (96.0, 10_000.0, 1.0),
        (6.0, 1000.0, 1.0),
        (6.0, 3000.0, 1.0),
        (6.0, 1000.0, 4.0),
        (18.0, 3000.0, 1.0),
        (18.0, 1000.0, 4.0),
        (18.0, 10_000.0, 1.0),
        (30.0, 1000.0, 1.0),
        (30.0, 3000.0, 1.0),
        (30.0, 1000.0, 4.0),
        (96.0, 3000.0, 1.0),
        (12.0, 10_000.0, 0.707),
        (12.0, 6_800.0, 0.5),
        (12.0, 16_000.0, 1.0),
        (24.0, 18_500.0, 4.0),
        (24.0, 20_200.0, 4.0),
        (24.0, 21_200.0, 4.0),
        (96.0, 10_700.0, 1.0),
    ];
    let fs = 48_000.0;
    let mut frozen_compared = 0;
    for (slope, freq_hz, q) in scenes {
        let b = BandParams {
            shape: Notch,
            slope: Slope::DbPerOct(slope),
            freq_hz,
            gain_db: 0.0,
            q,
            enabled: true,
        };
        assert!(!notch_law_changes(&b, fs), "{b:?}: on a changed side");
        let frozen = super::design(&b, Design::Matched, fs);
        if frozen.is_ok() {
            let live = filter::design(&b, Design::Matched, fs);
            assert!(same(&live, &frozen), "{b:?}: {live:?} vs {frozen:?}");
            frozen_compared += 1;
        }
    }
    // Notch 6 / 18 / 30 had no design at 24c0fbd; Notch 6 is Notch 12 bit for bit.
    assert_eq!(frozen_compared, 20);
}
