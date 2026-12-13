//! The engine's CPU bench (#63): the per-block cost of every engine case, a breakdown of where
//! the time goes (measured by difference between rows of the same run), and the editor's
//! analyzer FFT. Std only, no new dependency; the engine is driven as the plug-in drives it.
//!
//! ```text
//! cargo bench -p sauceeq-dsp --bench engine                      all rows, printed
//! cargo bench -p sauceeq-dsp --bench engine -- --save            … and written to engine-results.tsv
//! cargo bench -p sauceeq-dsp --bench engine -- S5 --out target/bench-s5.tsv
//! ```
//!
//! `cargo bench` passes `--bench`: the full run (5 interleaved rounds per row, 1 s of audio
//! warm-up untimed, 10 s timed). Without it (as `cargo test` runs this target) it is the smoke
//! check: every row once for 0.3 s with no warm-up, every sanity check, nothing written. Bare
//! words run only the rows whose id starts with one of them (never with `--save`: a partial file is never
//! committed). A relative `--out` path is taken from the workspace root (cargo runs a bench in its
//! package's directory). A debug build refuses `--save` and `--out`.
//!
//! A host block of N frames is, inside the timed span: the block's changed-only `set_band` calls
//! (as `sync_bands`, `sauceeq-plugin/src/lib.rs:683-691`), `set_dynamic_depth` once, then
//! ⌈N / 64⌉ calls of `process_with_key` on consecutive 64-frame slices (the plug-in's pass loop,
//! `lib.rs:804-837`), with Auto Gain's rate-limited evaluation at the start of each pass where it
//! is on (`AutoGain::tick` / `count_down`, `lib.rs:378-398`). Signal generation, `black_box` of
//! the output and the sanity reads stay outside the span. No FTZ: the engine is called directly,
//! without the plug-in wrapper's denormal flush.
// A bench panics on a failed check by design, and indexes rows it built itself.
#![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

use sauceeq_dsp::analyzer::{Resolution, SpectrumAnalyzer};
use sauceeq_dsp::band::{BandParams, Dynamics, MAX_BANDS, Shape, Slope};
use sauceeq_dsp::filter::{self, Design};
use sauceeq_dsp::process::EqProcessor;
use std::f64::consts::TAU;
use std::fmt::Write as _;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

/// Frames per engine call.
const PASS: usize = 64; // = sauceeq-plugin/src/lib.rs:116
/// Auto Gain's rate limit: R = max(32, round(fs · 0.0053)) samples.
const AUTO_GAIN_HOLD_S: f64 = 0.0053; // = sauceeq-plugin/src/lib.rs:108
const AUTO_GAIN_HOLD_MIN: u32 = 32; // = sauceeq-plugin/src/lib.rs:111
const RATES: [f64; 3] = [44_100.0, 48_000.0, 96_000.0];
const BLOCKS: [usize; 2] = [64, 1024];
const ROUNDS: usize = 5;
const WARMUP_S: f64 = 1.0;
/// rt_safety's `SECONDS` (`sauceeq-plugin/tests/rt_safety.rs:112`).
const TIMED_S: f64 = 10.0;
/// The smoke run's length. The spec's 0.1 s is too short for Case II: its band 0 (a 12 Hz Bell
/// on its own detector) is still under +1 dB after 0.1 s from rest, so S5's move check could not
/// hold; at 0.3 s it does.
const SMOKE_S: f64 = 0.3;
/// S6's key-`None` twin.
const TWIN_S: f64 = 0.1;
/// A row whose round averages spread wider than this (% of its average) is listed as noisy.
const NOISY_PCT: f64 = 5.0;
/// One UI frame (`analyzer.rs:730-733`).
const UI_FRAME_S: f64 = 1.0 / 60.0;
/// Case I's gain shapes (rt_safety's `GAIN_SHAPES`, `rt_safety.rs:933`).
const GAIN_SHAPES: [Shape; 5] = [
    Shape::Bell,
    Shape::LowShelf,
    Shape::HighShelf,
    Shape::TiltShelf,
    Shape::FlatTilt,
];
const RESULTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/benches/engine-results.tsv");

type Set = [Option<BandParams>; MAX_BANDS];

/// The band sets of the engine rows (the spec's tables).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Case {
    /// SET5, set once.
    S1,
    /// 24 bands, every shape at its steepest, set once.
    S2,
    /// The stress set, every gain re-sent on a 2 s Depth ramp.
    S3,
    /// rt_safety Case I: 24 moving dynamic bands.
    S4,
    /// rt_safety Case II: 24 onset-bound dynamic boosts.
    S5,
    /// S4 with every band keyed by the sidechain.
    S6,
    /// S3 with Auto Gain on.
    S7,
    /// No band used.
    K0,
    /// The first N Bells at 96 dB/oct.
    Kn(usize),
    /// 24 Bells at this slope.
    Kb(f32),
    /// 24 Low Cuts at this slope (`None` = Brickwall).
    Kc(Option<f32>),
    /// KN24's Bells, f0 and Q gliding every block.
    Kg,
    /// S4's bands without their dynamics.
    Kd0,
}

#[derive(Clone, Copy)]
enum Kind {
    Engine(Case),
    Analyzer(Resolution),
}

struct Row {
    id: String,
    kind: Kind,
    fs: f64,
    /// Frames per host block (per UI frame for an analyzer row).
    block: usize,
}

fn rate_tag(fs: f64) -> &'static str {
    match fs as u32 {
        44_100 => "44k1",
        48_000 => "48k",
        _ => "96k",
    }
}

/// 42 S rows (set-major, then rate, then block), 16 K rows, 12 A rows.
fn rows() -> Vec<Row> {
    let mut rows = Vec::new();
    let sets = [
        ("S1", Case::S1),
        ("S2", Case::S2),
        ("S3", Case::S3),
        ("S4", Case::S4),
        ("S5", Case::S5),
        ("S6", Case::S6),
        ("S7", Case::S7),
    ];
    for (set, case) in sets {
        for fs in RATES {
            for block in BLOCKS {
                rows.push(Row {
                    id: format!("{set}-{}-{block}", rate_tag(fs)),
                    kind: Kind::Engine(case),
                    fs,
                    block,
                });
            }
        }
    }
    let mut k = |id: String, case| {
        rows.push(Row {
            id,
            kind: Kind::Engine(case),
            fs: 48_000.0,
            block: 64,
        });
    };
    k("K0".into(), Case::K0);
    for n in [1, 4, 8, 16, 24] {
        k(format!("KN{n}"), Case::Kn(n));
    }
    for s in [12.0, 24.0, 48.0, 96.0] {
        k(format!("KB{s}"), Case::Kb(s));
    }
    for (name, s) in [
        ("12", Some(12.0)),
        ("48", Some(48.0)),
        ("96", Some(96.0)),
        ("BW", None),
    ] {
        k(format!("KC{name}"), Case::Kc(s));
    }
    k("KG".into(), Case::Kg);
    k("KD0".into(), Case::Kd0);
    let resolutions = [
        ("low", Resolution::Low),
        ("med", Resolution::Medium),
        ("high", Resolution::High),
        ("max", Resolution::Maximum),
    ];
    for (name, res) in resolutions {
        for fs in RATES {
            rows.push(Row {
                id: format!("A-{name}-{}", rate_tag(fs)),
                kind: Kind::Analyzer(res),
                fs,
                block: (fs * UI_FRAME_S).round() as usize,
            });
        }
    }
    rows
}

// --- band sets ------------------------------------------------------------------------------

fn band(shape: Shape, slope: Slope, freq_hz: f64, gain_db: f64, q: f64) -> BandParams {
    BandParams {
        shape,
        slope: shape.clamp_slope(slope),
        freq_hz,
        gain_db,
        q,
        enabled: true,
    }
}

/// 30 Hz · 1.3^i, in `f32` as the stress set computes it (`process/timing.rs:78`).
fn spread(i: usize) -> f64 {
    f64::from(30.0f32 * 1.3f32.powi(i as i32))
}

/// The stress set's gains: +3 dB for n = i + 1 even or n ∈ {1, 21}, else −3 (`timing.rs:73-79`).
fn stress_gain(i: usize) -> f64 {
    let n = i + 1;
    if n.is_multiple_of(2) || n == 1 || n == 21 {
        3.0
    } else {
        -3.0
    }
}

/// The KN / KB / KG Bells: f = 30·1.3^i, +3 dB if i is even else −3, Q 1.
fn bell(i: usize, slope: f32) -> BandParams {
    let gain = if i.is_multiple_of(2) { 3.0 } else { -3.0 };
    band(Shape::Bell, Slope::DbPerOct(slope), spread(i), gain, 1.0)
}

/// Case I's band set and detector centres (`rt_safety.rs:938-971`).
fn case_i_band(i: usize) -> BandParams {
    let gain = if i % 2 == 1 { 3.0 } else { -3.0 };
    band(
        GAIN_SHAPES[i % 5],
        Slope::DbPerOct(96.0),
        spread(i),
        gain,
        1.0,
    )
}

fn case_i_hz(k: usize) -> f64 {
    1000.0 * 1.12f64.powi(k as i32)
}

fn case_ii_hz(k: usize) -> f64 {
    12.0 * 1.08f64.powi(k as i32)
}

/// The set as sent at rest (before any motion).
fn base_set(case: Case) -> Set {
    use Shape::{HighCut, LowCut};
    std::array::from_fn(|i| match case {
        Case::S1 => {
            // SET5 (`sauceeq-dsp/tests/processor_response.rs:31-37`).
            let set5 = [
                (Shape::LowCut, 40.0, 0.0, 1.0, 24.0),
                (Shape::Bell, 120.0, 3.0, 1.0, 12.0),
                (Shape::Bell, 800.0, -4.0, 2.5, 12.0),
                (Shape::Bell, 3000.0, 2.0, 1.0, 12.0),
                (Shape::HighShelf, 10_000.0, 2.0, 1.0, 12.0),
            ];
            set5.get(i)
                .map(|&(shape, f, g, q, s)| band(shape, Slope::DbPerOct(s), f, g, q))
        }
        Case::S2 => {
            let shape = Shape::ALL[i % 10];
            let slope = if matches!(shape, LowCut | HighCut) {
                Slope::Brickwall
            } else {
                Slope::DbPerOct(96.0)
            };
            Some(band(shape, slope, spread(i), stress_gain(i), 1.0))
        }
        Case::S3 | Case::S7 => {
            let n = i + 1;
            let slope = if n == 13 || n == 21 { 30.0 } else { 96.0 };
            Some(band(
                Shape::ALL[i % 10],
                Slope::DbPerOct(slope),
                spread(i),
                stress_gain(i),
                1.0,
            ))
        }
        Case::S4 | Case::S6 | Case::Kd0 => Some(case_i_band(i)),
        Case::S5 => Some(band(
            Shape::Bell,
            Slope::DbPerOct(96.0),
            case_ii_hz(i),
            3.0,
            10.0 * 1.06f64.powi(i as i32),
        )),
        Case::K0 => None,
        Case::Kn(n) => (i < n).then(|| bell(i, 96.0)),
        Case::Kb(s) => Some(bell(i, s)),
        Case::Kc(s) => {
            let slope = s.map_or(Slope::Brickwall, Slope::DbPerOct);
            Some(band(LowCut, slope, 20.0 * 1.05f64.powi(i as i32), 0.0, 1.0))
        }
        Case::Kg => Some(bell(i, 96.0)),
    })
}

/// Band `i`'s dynamics, set once before the run.
fn dynamics(case: Case, i: usize) -> Option<Dynamics> {
    match case {
        // Case I (`rt_safety.rs:938-971`), attack and release 0 %.
        Case::S4 | Case::S6 => {
            let odd = i % 2 == 1;
            let d = case_i_hz(i);
            Some(Dynamics {
                range_db: if odd { 30.0 } else { -30.0 },
                threshold_db: -35.0,
                auto: odd,
                attack_pct: 0.0,
                release_pct: 0.0,
                free: Some((d * 0.95, d * 1.06)),
            })
        }
        // Case II (`rt_safety.rs:1055-1077`).
        Case::S5 => Some(Dynamics {
            range_db: 30.0,
            threshold_db: -57.0,
            auto: false,
            attack_pct: 0.0,
            release_pct: 50.0,
            free: None,
        }),
        _ => None,
    }
}

/// The set the block starting at `t` s sends.
fn target(case: Case, base: &Set, t: f64, fs: f64) -> Set {
    match case {
        // The Depth ramp: a 2 s sine between 0 and 2 (`rt_safety.rs:267-269`).
        Case::S3 | Case::S7 => {
            let scale = 1.0 + (TAU * t / 2.0).sin();
            base.map(|b| b.map(|b| b.with_gain_scale(scale)))
        }
        // `glide_run`'s law (`timing.rs:279-296`): 8 sweeps per 10 s, phase offset i/24.
        Case::Kg => std::array::from_fn(|i| {
            base[i].map(|b| {
                let phase = (8.0 * t / TIMED_S + i as f64 / MAX_BANDS as f64).fract();
                let tri = 1.0 - (2.0 * phase - 1.0).abs();
                BandParams {
                    freq_hz: (spread(i) * (tri - 0.5).exp2()).min(0.45 * fs),
                    q: 0.3 + 6.0 * tri,
                    ..b
                }
            })
        }),
        _ => *base,
    }
}

/// Σ sections over the used, enabled bands at their set values, as the engine designs them.
fn sections(set: &Set, fs: f64) -> usize {
    set.iter()
        .flatten()
        .filter(|b| b.enabled)
        .map(|b| {
            filter::design(&b.clamp(), Design::Matched, fs)
                .map(|s| s.as_slice().len())
                .unwrap_or(0)
        })
        .sum()
}

// --- signals --------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Signal {
    /// rt_safety's LCG noise at −12 dBFS (`rt_safety.rs:251-258`), channels drawn in turn.
    Noise,
    /// Case I's 24 tones, each a triangle in dB, −30 ± 15 dBFS at 6 Hz (`rt_safety.rs:974-1011`).
    CaseI,
    /// Case II's 24 tones, −42 + 9·sin(2π(0.7 t + k/5)) dBFS (`rt_safety.rs:1080-1101`).
    CaseII,
}

fn noise(state: &mut u32, buf: &mut [f32]) {
    for x in buf {
        *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *x = ((*state >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * 0.25;
    }
}

/// Fills `l` and `r` from sample `from` of the run (t counts from its first sample).
fn fill(signal: Signal, state: &mut u32, from: usize, fs: f64, l: &mut [f32], r: &mut [f32]) {
    if signal == Signal::Noise {
        noise(state, l);
        noise(state, r);
        return;
    }
    for (j, (l, r)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
        let t = (from + j) as f64 / fs;
        let x: f64 = (0..MAX_BANDS)
            .map(|k| {
                let (hz, db) = if signal == Signal::CaseI {
                    let turn = (6.0 * t).fract();
                    let tri = if turn < 0.5 {
                        4.0 * turn - 1.0
                    } else {
                        3.0 - 4.0 * turn
                    };
                    (case_i_hz(k), -30.0 + 15.0 * tri)
                } else {
                    let db = -42.0 + 9.0 * (TAU * (0.7 * t + k as f64 / 5.0)).sin();
                    (case_ii_hz(k), db)
                };
                10f64.powf(db / 20.0) * (TAU * hz * t).sin()
            })
            .sum();
        *l = x as f32;
        *r = x as f32;
    }
}

// --- runs -----------------------------------------------------------------------------------

/// What one run of one row measured.
struct Round {
    /// Per timed block, µs.
    times: Vec<f64>,
    /// Re-designs per timed block, mean.
    redesigns: f64,
    /// `auto_gain_target` calls in the timed blocks, total.
    evals: u64,
    /// Engine calls in the timed blocks, total.
    passes: u64,
    /// Timed blocks after which band 0's move was past ±1 dB (below for a cut, above for a boost).
    moves: usize,
    /// Every dynamic band at rest (readout `None` or move 0) after every block.
    at_rest: bool,
}

fn auto_gain_hold(fs: f64) -> u32 {
    ((fs * AUTO_GAIN_HOLD_S).round() as u32).max(AUTO_GAIN_HOLD_MIN)
}

/// `warm` untimed blocks, then `timed` timed ones; `keyed`: S6 hands the engine its key.
fn run_engine(case: Case, fs: f64, block: usize, warm: usize, timed: usize, keyed: bool) -> Round {
    let mut eq = EqProcessor::new(fs, 2);
    let base = base_set(case);
    let mut sent = target(case, &base, 0.0, fs);
    for (i, b) in sent.iter().enumerate() {
        eq.set_band(i, *b);
        eq.set_dynamics(i, dynamics(case, i));
        if case == Case::S6 {
            eq.set_dynamic_source(i, true);
        }
    }
    let signal = match case {
        Case::S4 => Signal::CaseI,
        Case::S5 => Signal::CaseII,
        _ => Signal::Noise,
    };
    let key_signal = (case == Case::S6).then_some(Signal::CaseI);
    let auto_gain = case == Case::S7;
    let hold_len = auto_gain_hold(fs);
    let boost = case == Case::S5;
    let (mut l, mut r) = (vec![0.0f32; block], vec![0.0f32; block]);
    let (mut kl, mut kr) = (vec![0.0f32; block], vec![0.0f32; block]);
    let (mut state, mut key_state) = (7u32, 7u32);
    let mut times = Vec::with_capacity(timed);
    let (mut redesigns, mut evals, mut passes, mut moves) = (0u64, 0u64, 0u64, 0usize);
    let mut hold = 0u32;
    let mut at_rest = true;
    for b in 0..warm + timed {
        let from = b * block;
        let t = from as f64 / fs;
        let set = target(case, &base, t, fs);
        fill(signal, &mut state, from, fs, &mut l, &mut r);
        if let Some(k) = key_signal {
            fill(k, &mut key_state, from, fs, &mut kl, &mut kr);
        }
        let designs_before = eq.redesigns();
        let (mut handed, mut widest, mut calls, mut block_evals) = (0usize, 0usize, 0u64, 0u64);
        let started = Instant::now();
        for (i, (s, b)) in sent.iter_mut().zip(&set).enumerate() {
            if *b != *s {
                eq.set_band(i, *b);
                *s = *b;
            }
        }
        eq.set_dynamic_depth(1.0);
        let mut at = 0;
        while at < block {
            if auto_gain && hold == 0 && eq.auto_gain_pending() {
                black_box(eq.auto_gain_target());
                hold = hold_len;
                block_evals += 1;
            }
            let to = block.min(at + PASS);
            let key: [&[f32]; 2] = [&kl[at..to], &kr[at..to]];
            let key = (keyed && key_signal.is_some()).then_some(&key[..]);
            eq.process_with_key(&mut [&mut l[at..to], &mut r[at..to]], key);
            if auto_gain {
                hold = hold.saturating_sub((to - at) as u32);
            }
            handed += to - at;
            widest = widest.max(to - at);
            calls += 1;
            at = to;
        }
        let elapsed = started.elapsed();
        black_box((&l, &r));
        assert!(
            l.iter().chain(&r).all(|x| x.is_finite()),
            "{case:?} @ {fs}: block {b}: a non-finite output sample"
        );
        assert_eq!(
            handed, block,
            "{case:?}: frames handed to the engine per block"
        );
        assert!(
            widest <= PASS,
            "{case:?}: {widest} frames in one engine call"
        );
        at_rest &= (0..MAX_BANDS).all(|i| eq.dynamic_state(i).is_none_or(|d| d.move_db == 0.0));
        if b >= warm {
            times.push(elapsed.as_secs_f64() * 1e6);
            redesigns += eq.redesigns().wrapping_sub(designs_before);
            evals += block_evals;
            passes += calls;
            let moved = eq.dynamic_state(0).is_some_and(|d| {
                if boost {
                    d.move_db > 1.0
                } else {
                    d.move_db < -1.0
                }
            });
            moves += usize::from(moved);
        }
    }
    Round {
        redesigns: redesigns as f64 / timed.max(1) as f64,
        times,
        evals,
        passes,
        moves,
        at_rest,
    }
}

/// Two analyzers (pre, post) at `res`: per UI frame `frame` samples of noise into pre and the
/// same × 0.5 into post, then `poll(1/60)` each.
fn run_analyzer(res: Resolution, fs: f64, frame: usize, warm: usize, timed: usize) -> Round {
    let mut pre = SpectrumAnalyzer::new(res, fs as f32);
    let mut post = SpectrumAnalyzer::new(res, fs as f32);
    let (mut a, mut b) = (vec![0.0f32; frame], vec![0.0f32; frame]);
    let mut state = 7u32;
    let mut times = Vec::with_capacity(timed);
    for f in 0..warm + timed {
        noise(&mut state, &mut a);
        for (b, a) in b.iter_mut().zip(&a) {
            *b = a * 0.5;
        }
        let started = Instant::now();
        pre.push(&a);
        post.push(&b);
        black_box(pre.poll(UI_FRAME_S as f32));
        black_box(post.poll(UI_FRAME_S as f32));
        let elapsed = started.elapsed();
        if f >= warm {
            times.push(elapsed.as_secs_f64() * 1e6);
        }
    }
    Round {
        times,
        redesigns: 0.0,
        evals: 0,
        passes: 0,
        moves: 0,
        at_rest: true,
    }
}

fn blocks_in(seconds: f64, row: &Row) -> usize {
    (seconds * row.fs / row.block as f64).floor() as usize
}

fn run_row(row: &Row, warm_s: f64, timed_s: f64) -> Round {
    let (warm, timed) = (
        (warm_s * row.fs / row.block as f64).ceil() as usize,
        blocks_in(timed_s, row),
    );
    match row.kind {
        Kind::Engine(case) => run_engine(case, row.fs, row.block, warm, timed, true),
        Kind::Analyzer(res) => run_analyzer(res, row.fs, row.block, warm, timed),
    }
}

/// The sanity checks on one round (panic = a failed run).
fn check(row: &Row, round: &Round, first: bool) {
    let Kind::Engine(case) = row.kind else {
        return;
    };
    let id = &row.id;
    let timed = round.times.len();
    match case {
        Case::S1 | Case::S2 | Case::K0 | Case::Kn(_) | Case::Kb(_) | Case::Kc(_) | Case::Kd0 => {
            assert!(
                round.redesigns == 0.0,
                "{id}: {} re-designs per block, 0 expected",
                round.redesigns
            );
        }
        Case::S3 | Case::Kg => assert!(round.redesigns > 0.0, "{id}: no re-design"),
        Case::S4 | Case::S5 | Case::S6 => {
            // Both checks are evaluated, and every one that fails is named.
            let mut failed = Vec::new();
            if round.redesigns == 0.0 {
                failed.push("no re-design".to_owned());
            }
            if round.moves <= timed / 4 {
                failed.push(format!(
                    "band 0 moved past 1 dB in {} of {timed} blocks",
                    round.moves
                ));
            }
            assert!(failed.is_empty(), "{id}: {}", failed.join("; "));
        }
        Case::S7 => {
            assert!(round.evals > 0, "{id}: Auto Gain never evaluated");
            let every = u64::from(auto_gain_hold(row.fs)).div_ceil(PASS as u64);
            let most = round.passes.div_ceil(every) + 1;
            assert!(
                round.evals <= most,
                "{id}: {} evaluations in {} passes, at most {most}",
                round.evals,
                round.passes
            );
        }
    }
    // S6's twin: the same bands with no key hear silence and stay at rest (`mod.rs:1601-1602`).
    if case == Case::S6 && first {
        let twin = run_engine(case, row.fs, row.block, 0, blocks_in(TWIN_S, row), false);
        assert!(twin.at_rest, "{id}: a keyed band moved with no key");
    }
}

// --- statistics -----------------------------------------------------------------------------

/// The real time of `block` frames at `fs`, µs.
fn real_time_us(block: usize, fs: f64) -> f64 {
    block as f64 / fs * 1e6
}

/// avg, p50, p99, max; percentile index ⌊(len − 1)·p⌋ (`rt_safety.rs:449`).
fn stats(times: &[f64]) -> (f64, f64, f64, f64) {
    let mut sorted = times.to_vec();
    sorted.sort_unstable_by(f64::total_cmp);
    let at = |p: f64| sorted[((sorted.len() - 1) as f64 * p) as usize];
    let avg = times.iter().sum::<f64>() / times.len() as f64;
    (avg, at(0.5), at(0.99), sorted[sorted.len() - 1])
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_unstable_by(f64::total_cmp);
    v[v.len() / 2]
}

/// The bench's own arithmetic, pinned to literals.
fn self_check() {
    let ramp: Vec<f64> = (1..=100).map(f64::from).collect();
    let (avg, p50, p99, max) = stats(&ramp);
    assert!((avg - 50.5).abs() < 1e-9, "stats avg {avg}");
    assert_eq!((p50, p99, max), (50.0, 99.0, 100.0), "stats percentiles");
    assert!((real_time_us(64, 48_000.0) - 1333.33).abs() < 0.005);
    assert!((real_time_us(1024, 44_100.0) - 23_219.95).abs() < 0.005);
    let holds = RATES.map(auto_gain_hold);
    assert_eq!(holds, [234, 254, 509], "Auto Gain's R");
}

struct Summary {
    blocks: usize,
    avg: f64,
    p50: f64,
    p99: f64,
    max: f64,
    real_us: f64,
    spread: f64,
    redesigns: f64,
    sections: Option<usize>,
    evals: f64,
}

fn summarise(row: &Row, rounds: &[Round]) -> Summary {
    let per: Vec<_> = rounds.iter().map(|r| stats(&r.times)).collect();
    let avgs: Vec<f64> = per.iter().map(|s| s.0).collect();
    let avg = median(avgs.clone());
    let lo = avgs.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = avgs.iter().copied().fold(0.0, f64::max);
    let blocks = rounds[0].times.len();
    let n = rounds.len() as f64;
    let (sections, real_us) = match row.kind {
        Kind::Engine(case) => (
            Some(sections(&base_set(case), row.fs)),
            real_time_us(row.block, row.fs),
        ),
        Kind::Analyzer(_) => (None, UI_FRAME_S * 1e6),
    };
    Summary {
        blocks,
        avg,
        p50: median(per.iter().map(|s| s.1).collect()),
        p99: median(per.iter().map(|s| s.2).collect()),
        max: per.iter().map(|s| s.3).fold(0.0, f64::max),
        real_us,
        spread: (hi - lo) / avg * 100.0,
        redesigns: rounds.iter().map(|r| r.redesigns).sum::<f64>() / n,
        sections,
        evals: rounds.iter().map(|r| r.evals as f64).sum::<f64>() / n / blocks.max(1) as f64,
    }
}

/// Least-squares slope of y over x.
fn slope(points: &[(f64, f64)]) -> Option<f64> {
    if points.len() < 2 {
        return None;
    }
    let n = points.len() as f64;
    let (mx, my) = points
        .iter()
        .fold((0.0, 0.0), |(x, y), p| (x + p.0 / n, y + p.1 / n));
    let sxy: f64 = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let sxx: f64 = points.iter().map(|p| (p.0 - mx).powi(2)).sum();
    (sxx > 0.0).then(|| sxy / sxx)
}

/// The "Hot spots" table: id, value, unit, decimals.
fn derived(rows: &[Row], summaries: &[Summary]) -> Vec<(&'static str, Option<f64>, &'static str)> {
    let get = |id: &str| rows.iter().position(|r| r.id == id).map(|i| &summaries[i]);
    let avg = |id: &str| get(id).map(|s| s.avg);
    let sec = |id: &str| get(id).and_then(|s| s.sections).map(|n| n as f64);
    let fixed = avg("K0");
    let points = |ids: &[&str], x: &dyn Fn(&str) -> Option<f64>| -> Option<Vec<(f64, f64)>> {
        ids.iter().map(|id| Some((x(id)?, avg(id)?))).collect()
    };
    let band = points(&["KN1", "KN4", "KN8", "KN16", "KN24"], &|id| {
        id[2..].parse().ok()
    })
    .and_then(|p| slope(&p));
    let slope_ids = [
        "KB12", "KB24", "KB48", "KB96", "KC12", "KC48", "KC96", "KCBW",
    ];
    let section_ns = points(&slope_ids, &sec)
        .and_then(|p| slope(&p))
        .map(|s| s * 1000.0 / (64.0 * 2.0));
    let redesign = (|| {
        let kg = get("KG")?;
        Some((kg.avg - avg("KN24")?) / kg.redesigns)
    })();
    let s4 = get("S4-48k-64");
    let dynamic = (|| {
        let s4 = s4?;
        Some((s4.avg - avg("KD0")? - s4.redesigns * redesign?) / 24.0)
    })();
    let eval = (|| {
        let s7 = get("S7-48k-64")?;
        Some((s7.avg - avg("S3-48k-64")?) / s7.evals)
    })();
    let rate = (|| Some(avg("S2-96k-64")? / avg("S2-48k-64")?))();
    let big = (|| Some(avg("S2-48k-1024")? / (16.0 * avg("S2-48k-64")?)))();
    let model = |s: &Summary| Some(fixed? + s.sections? as f64 * 128.0 * section_ns? / 1000.0);
    let residual_s2 = (|| {
        let s2 = get("S2-48k-64")?;
        Some((s2.avg - model(s2)?) / s2.avg * 100.0)
    })();
    let residual_s5 = (|| {
        let s5 = get("S5-48k-64")?;
        let rest = model(s5)? + s5.redesigns * redesign? + 24.0 * dynamic?;
        Some((s5.avg - rest) / s5.avg * 100.0)
    })();
    vec![
        ("fixed_block_us", fixed, "us/block"),
        ("band_us", band, "us/band/block"),
        ("section_sample_ns", section_ns, "ns/section/channel-sample"),
        ("redesign_us", redesign, "us/re-design"),
        ("dynamic_band_us", dynamic, "us/dynamic-band/block"),
        ("auto_gain_eval_us", eval, "us/evaluation"),
        ("rate_96_48", rate, "ratio"),
        ("block_1024_64", big, "ratio"),
        ("residual_S2_pct", residual_s2, "%"),
        ("residual_S5_pct", residual_s5, "%"),
    ]
}

// --- the run's header -----------------------------------------------------------------------

fn read(path: &str) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

fn load() -> String {
    read("/proc/loadavg")
        .and_then(|s| s.split_whitespace().next().map(str::to_owned))
        .unwrap_or_else(|| "?".into())
}

fn command(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn commit() -> String {
    let dir = env!("CARGO_MANIFEST_DIR");
    let Some(sha) = command("git", &["-C", dir, "rev-parse", "--short", "HEAD"]) else {
        return "?".into();
    };
    match command("git", &["-C", dir, "status", "--porcelain"]) {
        Some(s) if s.is_empty() => sha,
        Some(_) => format!("{sha}-dirty"),
        None => format!("{sha}-?"),
    }
}

fn cpu() -> String {
    read("/proc/cpuinfo")
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("model name"))
                .and_then(|l| l.split_once(':'))
                .map(|(_, m)| m.trim().to_owned())
        })
        .unwrap_or_else(|| "?".into())
}

fn governor() -> String {
    read("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor")
        .map(|s| s.trim().to_owned())
        .unwrap_or_else(|| "?".into())
}

// --- main -----------------------------------------------------------------------------------

struct Args {
    full: bool,
    save: bool,
    out: Option<PathBuf>,
    /// Row-id prefixes (a row runs if any matches; none = every row).
    prefixes: Vec<String>,
}

fn args() -> Result<Args, String> {
    let mut args = Args {
        full: false,
        save: false,
        out: None,
        prefixes: Vec::new(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--bench" => args.full = true,
            "--save" => args.save = true,
            "--out" => {
                let path = PathBuf::from(it.next().ok_or("--out needs a path")?);
                let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
                args.out = Some(if path.is_relative() {
                    root.join(path)
                } else {
                    path
                });
            }
            flag if flag.starts_with('-') => eprintln!("engine bench: ignoring {flag}"),
            word => args.prefixes.push(word.to_owned()),
        }
    }
    if args.save && !args.prefixes.is_empty() {
        return Err("--save writes the whole file: no row prefix".into());
    }
    if (args.save || args.out.is_some()) && (cfg!(debug_assertions) || !args.full) {
        return Err("--save / --out need a full release run (cargo bench)".into());
    }
    Ok(args)
}

fn main() {
    let args = args().unwrap_or_else(|e| {
        eprintln!("engine bench: {e}");
        std::process::exit(2);
    });
    self_check();
    let rows: Vec<Row> = rows()
        .into_iter()
        .filter(|r| args.prefixes.is_empty() || args.prefixes.iter().any(|p| r.id.starts_with(p)))
        .collect();
    let (rounds, warm_s, timed_s) = if args.full {
        (ROUNDS, WARMUP_S, TIMED_S)
    } else {
        (1, 0.0, SMOKE_S)
    };
    let load_start = load();
    let started = Instant::now();
    let mut runs: Vec<Vec<Round>> = rows.iter().map(|_| Vec::new()).collect();
    // Interleaved: round r runs every row once before round r + 1 starts.
    for r in 0..rounds {
        for (row, runs) in rows.iter().zip(&mut runs) {
            let round = run_row(row, warm_s, timed_s);
            check(row, &round, r == 0);
            runs.push(round);
        }
        if args.full {
            eprintln!(
                "engine bench: round {}/{rounds} done, {:.0} s",
                r + 1,
                started.elapsed().as_secs_f64()
            );
        }
    }
    let elapsed = started.elapsed().as_secs_f64();
    let load_end = load();
    let summaries: Vec<Summary> = rows
        .iter()
        .zip(&runs)
        .map(|(r, x)| summarise(r, x))
        .collect();
    let noisy: Vec<&str> = rows
        .iter()
        .zip(&summaries)
        .filter(|(_, s)| s.spread > NOISY_PCT)
        .map(|(r, _)| r.id.as_str())
        .collect();
    let mut text = String::new();
    let _ = writeln!(
        text,
        "# SauceEQ engine bench (cargo bench -p sauceeq-dsp --bench engine -- --save)"
    );
    let _ = writeln!(
        text,
        "# commit {}  date {}  cpu {}  governor {}  load {load_start}/{load_end}",
        commit(),
        command("date", &["-u", "+%FT%TZ"]).unwrap_or_else(|| "?".into()),
        cpu(),
        governor(),
    );
    let _ = writeln!(
        text,
        "# rounds {rounds}  warm-up {warm_s} s  timed {timed_s} s  passes of {PASS}  no FTZ  \
         noisy rows (spread > {NOISY_PCT} %): {}",
        if noisy.is_empty() {
            "none".to_owned()
        } else {
            noisy.join(" ")
        }
    );
    let _ = writeln!(
        text,
        "id\tfs\tblock\tblocks\tavg_us\tp50_us\tp99_us\tmax_us\tavg_pct\tp99_pct\tspread_pct\t\
         redesigns\tsections\tevals"
    );
    for (row, s) in rows.iter().zip(&summaries) {
        let counts = match s.sections {
            Some(n) => format!("{:.2}\t{n}.00\t{:.2}", s.redesigns, s.evals),
            None => "-\t-\t-".into(),
        };
        let _ = writeln!(
            text,
            "{}\t{}\t{}\t{}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{counts}",
            row.id,
            row.fs,
            row.block,
            s.blocks,
            s.avg,
            s.p50,
            s.p99,
            s.max,
            s.avg / s.real_us * 100.0,
            s.p99 / s.real_us * 100.0,
            s.spread,
        );
    }
    let _ = writeln!(
        text,
        "\n# derived (from the rows above, same run)\nid\tvalue\tunit"
    );
    for (id, value, unit) in derived(&rows, &summaries) {
        let decimals = if unit.starts_with("us") || unit == "%" {
            2
        } else {
            3
        };
        let value = value.map_or_else(|| "?".into(), |v| format!("{v:.decimals$}"));
        let _ = writeln!(text, "{id}\t{value}\t{unit}");
    }
    if args.full {
        print!("{text}");
    } else {
        println!(
            "engine bench smoke: {} rows, every check passed, {elapsed:.1} s",
            rows.len()
        );
    }
    let mut targets: Vec<PathBuf> = args.out.into_iter().collect();
    if args.save {
        targets.push(PathBuf::from(RESULTS));
    }
    for path in targets {
        std::fs::write(&path, &text)
            .unwrap_or_else(|e| panic!("engine bench: writing {}: {e}", path.display()));
        eprintln!("engine bench: wrote {}", path.display());
    }
    if !noisy.is_empty() {
        eprintln!("engine bench: noisy rows: {}", noisy.join(" "));
    }
    eprintln!("engine bench: {} rows in {elapsed:.1} s", rows.len());
}
