//! Solo is audible.
//!
//! Expected values come from the analytic response of the listen band
//! (`response::magnitude_db` of `solo_listen_band(band)`) or from a separate
//! processor that runs the listen band alone, started at rest at the sample
//! the solo path starts. Every scenario runs in one long block and in blocks
//! of 7, 64 and 100 samples, which must give the same bits, on two channels
//! (right = −left, which must come out as exactly −left).

use std::f64::consts::TAU;

use Shape::{Bell, HighCut, HighShelf, LowCut, LowShelf};
use sauceeq_dsp::band::{BandParams, Shape, Slope};
use sauceeq_dsp::filter::Design;
use sauceeq_dsp::process::{EqProcessor, solo_listen_band};
use sauceeq_dsp::response::magnitude_db;

const FS: f64 = 48_000.0;
/// The solo fade: round(10 ms · 48 kHz) = 480 samples, the processor's
/// topology fade (`process::FADE_S`, UNVERIFIED).
const L: usize = 480;
/// Fade samples may differ from the formula by f32 rounding only.
const FADE_TOL: f64 = 1e-6;

const fn b(shape: Shape, hz: f64, db: f64, q: f64, slope: f32) -> BandParams {
    BandParams {
        shape,
        slope: Slope::DbPerOct(slope),
        freq_hz: hz,
        gain_db: db,
        q,
        enabled: true,
    }
}

#[derive(Clone, Copy, Debug)]
enum Ev {
    Band(usize, Option<BandParams>),
    Solo(Option<usize>),
    Reset,
}

/// `input` (left; right = −left) through a processor whose slots `bands`
/// are set and reset before sample 0; each event applies before the sample
/// it names (events sorted, several per sample in order), the audio runs in
/// blocks of `block`. Returns the left output.
fn run(
    bands: &[(usize, BandParams)],
    events: &[(usize, Ev)],
    input: &[f32],
    block: usize,
) -> Vec<f32> {
    let mut p = EqProcessor::new(FS, 2);
    for &(i, band) in bands {
        p.set_band(i, Some(band));
    }
    p.reset();
    let mut left = input.to_vec();
    let mut right: Vec<f32> = input.iter().map(|v| -v).collect();
    let mut at = 0;
    let mut pending = events.iter().peekable();
    while at < input.len() {
        while let Some(&&(n, ev)) = pending.peek() {
            if n > at {
                break;
            }
            match ev {
                Ev::Band(i, band) => p.set_band(i, band),
                Ev::Solo(slot) => p.set_solo(slot),
                Ev::Reset => p.reset(),
            }
            pending.next();
        }
        let next = pending
            .peek()
            .map_or(input.len(), |&&(n, _)| n.min(input.len()));
        let end = next.min(at + block);
        p.process(&mut [&mut left[at..end], &mut right[at..end]]);
        at = end;
    }
    // Value equality: a zero may come out +0.0 on both channels.
    let first = left.iter().zip(&right).position(|(l, r)| *r != -*l);
    assert_eq!(first, None, "right channel = −left");
    left
}

/// [`run`] in one block and in blocks of 7, 64 and 100: identical bits.
fn run_all(bands: &[(usize, BandParams)], events: &[(usize, Ev)], input: &[f32]) -> Vec<f32> {
    let whole = run(bands, events, input, input.len());
    for block in [7, 64, 100] {
        let split = run(bands, events, input, block);
        same(&split, &whole, &format!("blocks of {block}"));
    }
    whole
}

/// Asserts `a` and `b` are the same bits; names the first difference.
fn same(a: &[f32], b: &[f32], what: &str) {
    assert_eq!(a.len(), b.len(), "{what}: lengths");
    let first = a
        .iter()
        .zip(b)
        .position(|(x, y)| x.to_bits() != y.to_bits());
    if let Some(n) = first {
        panic!("{what}: first difference at {n}: {} vs {}", a[n], b[n]);
    }
}

/// The events without the solo ones: what the EQ alone plays.
fn without_solo(events: &[(usize, Ev)]) -> Vec<(usize, Ev)> {
    events
        .iter()
        .copied()
        .filter(|(_, e)| !matches!(e, Ev::Solo(_)))
        .collect()
}

/// `listen` alone, started at rest at sample `from`, over `input[from..]`;
/// index 0 is sample `from`.
fn listen_from(listen: BandParams, input: &[f32], from: usize) -> Vec<f32> {
    let mut p = EqProcessor::new(FS, 1);
    p.set_band(0, Some(listen));
    p.reset();
    let mut x = input[from..].to_vec();
    p.process(&mut [&mut x]);
    x
}

fn bits(x: &[f32]) -> Vec<u32> {
    x.iter().map(|v| v.to_bits()).collect()
}

fn sine(hz: f64, len: usize) -> Vec<f32> {
    (0..len)
        .map(|n| (0.5 * (TAU * hz * n as f64 / FS).sin()) as f32)
        .collect()
}

fn noise(len: usize, seed: u32) -> Vec<f32> {
    let mut s = seed;
    (0..len)
        .map(|_| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (s >> 8) as f32 / (1u32 << 24) as f32 - 0.5
        })
        .collect()
}

/// Asserts `out[n] = base[n] + w · (other[n] − base[n])` at the fade
/// samples k = 1..=L, n = at + k − 1, with w = k / L (`rising`) or
/// (L − k) / L.
fn assert_fade(what: &str, out: &[f32], at: usize, base: &[f32], other: &[f32], rising: bool) {
    for k in 1..=L {
        let n = at + k - 1;
        let w = if rising { k } else { L - k } as f64 / L as f64;
        let (a, z) = (f64::from(base[n]), f64::from(other[n]));
        let want = a + w * (z - a);
        let got = f64::from(out[n]);
        assert!(
            (got - want).abs() <= FADE_TOL,
            "{what}: fade sample {k} (n {n}): {got} vs {want}"
        );
    }
}

/// `x` shifted so that index `at` of the result is `x[0]` (pads the front).
fn aligned(x: &[f32], at: usize) -> Vec<f32> {
    let mut v = vec![f32::NAN; at];
    v.extend_from_slice(x);
    v
}

fn max_step(x: &[f32]) -> f32 {
    x.windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max)
}

// The soloed output for sines equals the listen band's
// analytic response within 0.05 dB at five frequencies (points ≥ −80 dB; the
// f32 floor ≤ −74 dB below, as in `processor_response`). A +12 dB Bell in a lower slot
// sits inside the listen passband and the soloed band has its own effect:
// neither is heard, so the solo path hears the input.
#[test]
fn soloed_output_is_the_listen_response() {
    let cases: [(&str, BandParams, BandParams, [f64; 5]); 4] = [
        (
            "Bell 1k Q1",
            b(Bell, 1000.0, -6.0, 1.0, 12.0),
            b(Bell, 1000.0, 12.0, 2.0, 12.0),
            [250.0, 500.0, 1000.0, 2000.0, 4000.0],
        ),
        (
            "Low Cut 100 24",
            b(LowCut, 100.0, 0.0, 1.0, 24.0),
            b(Bell, 50.0, 12.0, 1.0, 12.0),
            [25.0, 50.0, 100.0, 200.0, 400.0],
        ),
        (
            "High Cut 8k 12",
            b(HighCut, 8000.0, 0.0, 1.0, 12.0),
            b(Bell, 12_000.0, 12.0, 1.0, 12.0),
            [2000.0, 4000.0, 8000.0, 12_000.0, 20_000.0],
        ),
        (
            "Low Shelf 200",
            b(LowShelf, 200.0, 6.0, 1.0, 12.0),
            b(Bell, 80.0, 12.0, 1.0, 12.0),
            [50.0, 100.0, 200.0, 400.0, 800.0],
        ),
    ];
    const N: usize = 48_000;
    for (name, soloed, other, freqs) in cases {
        let listen = solo_listen_band(&soloed);
        let (mut checked, mut worst) = (0, 0.0f64);
        for f in freqs {
            let x = sine(f, 2 * N);
            // Soloed at rest from sample 0: the path's transient is gone
            // after the first second; the second second has f periods.
            let events = [(0, Ev::Solo(Some(1))), (0, Ev::Reset)];
            let y = run_all(&[(0, other), (1, soloed)], &events, &x);
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (n, &v) in y[N..].iter().enumerate() {
                let (s, c) = (TAU * f * n as f64 / FS).sin_cos();
                re += f64::from(v) * c;
                im += f64::from(v) * s;
            }
            let heard = 20.0 * (2.0 * re.hypot(im) / N as f64 / 0.5).log10();
            let want = magnitude_db(&listen, Design::Matched, FS, f);
            if want >= -80.0 {
                assert!(
                    (heard - want).abs() <= 0.05,
                    "{name} @ {f} Hz: {heard} dB vs {want} dB"
                );
                checked += 1;
                worst = worst.max((heard - want).abs());
            } else {
                assert!(heard <= -74.0, "{name} @ {f} Hz: {heard} dB");
            }
        }
        println!("{name}: max |Δ| {worst:.2e} dB over {checked} points");
        assert!(checked >= 4, "{name}: {checked} points above −80 dB");
    }
}

/// Low Cut 100 Hz 24 dB/oct under a 1 kHz sine, soloed at `S` (mid-chunk)
/// and released at `S2`: (output, EQ alone, listen band from rest at `S`
/// aligned to the output's indices).
const S: usize = 1003;
const S2: usize = S + 3000;

fn low_cut_solo() -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let lc = b(LowCut, 100.0, 0.0, 1.0, 24.0);
    let x = sine(1000.0, S2 + 2000);
    let events = [(S, Ev::Solo(Some(0))), (S2, Ev::Solo(None))];
    let out = run_all(&[(0, lc)], &events, &x);
    let eq = run_all(&[(0, lc)], &[], &x);
    let listen = aligned(&listen_from(solo_listen_band(&lc), &x, S), S);
    (out, eq, listen)
}

// Fade shape: fade sample k (1-based, the k-th sample
// after the solo request) is eq + (k / L) · (listen − eq), with `listen`
// started at rest at the request, L = 480; on release the path runs on and
// the weight falls as (L − k) / L. Between the fades the output is the
// listen band alone, bit for bit; before and after, the EQ alone.
#[test]
fn fade_shape_in_and_out() {
    let (out, eq, listen) = low_cut_solo();
    same(&out[..S], &eq[..S], "before the solo");
    assert_fade("solo on", &out, S, &eq, &listen, true);
    same(
        &out[S + L..S2],
        &listen[S + L..S2],
        "soloed: the listen band alone",
    );
    assert_fade("solo off", &out, S2, &eq, &listen, false);
    same(
        &out[S2 + L - 1..],
        &eq[S2 + L - 1..],
        "solo off again is bit-exact",
    );
    // The two signals differ: 1 kHz passes the Low Cut and not its listen
    // High Cut, so the fade is visible in the samples checked.
    let gap = (S..S + L)
        .map(|n| (eq[n] - listen[n]).abs())
        .fold(0.0, f32::max);
    assert!(gap > 0.4, "{gap}");
}

// No click: the largest sample-to-sample step during
// either fade stays below 1.5 × the largest step of the steady signals.
#[test]
fn solo_fades_do_not_click() {
    let (out, eq, listen) = low_cut_solo();
    let steady = max_step(&eq[S - 1000..S]).max(max_step(&listen[S + L..S2]));
    let fade_in = max_step(&out[S - 1..=S + L]);
    let fade_out = max_step(&out[S2 - 1..=S2 + L]);
    println!("largest step: steady {steady:.5}, fade in {fade_in:.5}, fade out {fade_out:.5}");
    assert!(steady > 0.06, "{steady}");
    assert!(fade_in < 1.5 * steady, "in: {fade_in} vs {steady}");
    assert!(fade_out < 1.5 * steady, "out: {fade_out} vs {steady}");
}

// No solo costs nothing: a processor that never had a solo and one given
// `set_solo(None)` before every block produce the same bits, through
// glides and topology fades, in blocks of 7, 64 and 100.
#[test]
fn no_solo_is_bit_identical_to_never_soloed() {
    let x = noise(6000, 3);
    for block in [7, 64, 100] {
        let mut outs = Vec::new();
        for call in [false, true] {
            let mut p = EqProcessor::new(FS, 2);
            p.set_band(0, Some(b(Bell, 300.0, 6.0, 2.0, 12.0)));
            p.set_band(1, Some(b(LowCut, 80.0, 0.0, 1.0, 24.0)));
            p.reset();
            let (mut l, mut r) = (x.clone(), x.clone());
            for (n, (a, c)) in l.chunks_mut(block).zip(r.chunks_mut(block)).enumerate() {
                if n == 5 {
                    p.set_band(0, Some(b(Bell, 3000.0, -9.0, 1.0, 12.0)));
                    p.set_band(1, Some(b(HighShelf, 5000.0, 3.0, 1.0, 12.0)));
                }
                if call {
                    p.set_solo(None);
                }
                p.process(&mut [a, c]);
            }
            outs.push((bits(&l), bits(&r)));
        }
        assert_eq!(outs[0], outs[1], "blocks of {block}");
        assert_ne!(outs[0].0, bits(&x));
    }
}

// Switching from one soloed slot to another crossfades
// over L from the old listen output to the new one started at rest (no
// sweep from 300 Hz to 3 kHz), then plays the new one alone.
#[test]
fn slot_switch_crossfades_from_rest() {
    let (a, z) = (
        b(Bell, 300.0, 6.0, 1.0, 12.0),
        b(Bell, 3000.0, -6.0, 1.0, 12.0),
    );
    let x = noise(S + 3000, 4);
    let events = [
        (0, Ev::Solo(Some(0))),
        (0, Ev::Reset),
        (S, Ev::Solo(Some(1))),
    ];
    let out = run_all(&[(0, a), (1, z)], &events, &x);
    let from = listen_from(solo_listen_band(&a), &x, 0);
    let to = aligned(&listen_from(solo_listen_band(&z), &x, S), S);
    same(&out[..S], &from[..S], "slot 0 soloed");
    assert_fade("switch", &out, S, &from, &to, true);
    same(&out[S + L..], &to[S + L..], "slot 1 alone");
}

// A drag on the soloed slot moves the listen filter (a
// glide; settled = the new listen response); a change of listen topology
// with a new section count crossfades to the new set from rest; a change on
// another slot leaves the soloed output bit-identical.
#[test]
fn drag_moves_the_listen_filter_only_on_the_soloed_slot() {
    let other = b(Bell, 1000.0, -6.0, 1.0, 12.0);
    let soloed = b(Bell, 1000.0, 0.0, 1.0, 12.0);
    let dragged = b(Bell, 2000.0, 0.0, 2.0, 12.0);
    let x = noise(60_000, 5);
    let start = [(0, Ev::Solo(Some(1))), (0, Ev::Reset)];
    let drag = [start[0], start[1], (S, Ev::Band(1, Some(dragged)))];
    let out = run_all(&[(0, other), (1, soloed)], &drag, &x);
    let new = listen_from(solo_listen_band(&dragged), &x, 0);
    let old = listen_from(solo_listen_band(&soloed), &x, 0);
    let settled = S + 48_000..S + 52_800;
    for n in settled.clone() {
        let (got, want) = (out[n], new[n]);
        assert!((got - want).abs() <= 1e-6, "settled n {n}: {got} vs {want}");
    }
    let moved = settled.map(|n| (out[n] - old[n]).abs()).fold(0.0, f32::max);
    assert!(moved > 0.05, "the listen filter moved: {moved}");

    // Bell (Band Pass listen, 1 section) → Low Cut 24 (High Cut 24 listen,
    // 2 sections): the usual topology crossfade, new set from rest.
    let lc = b(LowCut, 1000.0, 0.0, 1.0, 24.0);
    let shape = [start[0], start[1], (S, Ev::Band(1, Some(lc)))];
    let out = run_all(&[(0, other), (1, soloed)], &shape, &x);
    let to = aligned(&listen_from(solo_listen_band(&lc), &x, S), S);
    assert_fade("listen topology", &out, S, &old, &to, true);
    same(&out[S + L..], &to[S + L..], "");

    // Another slot moves: the soloed output does not change by a bit.
    let still = run_all(&[(0, other), (1, soloed)], &start, &x);
    let moved_other = [
        start[0],
        start[1],
        (S, Ev::Band(0, Some(b(LowShelf, 500.0, 12.0, 1.0, 12.0)))),
        (S + 700, Ev::Band(0, None)),
    ];
    let out = run_all(&[(0, other), (1, soloed)], &moved_other, &x);
    same(&out, &still, "");
    same(&still, &old, "the listen band alone");
}

// Requested vs effective: a request for an unused slot plays the EQ and
// starts the solo (fade from rest) when the band arrives; the soloed slot
// becoming unused fades back to the EQ while the path runs on; afterwards
// the output is the EQ's, bit for bit.
#[test]
fn solo_request_takes_effect_when_the_band_appears_and_ends_when_it_goes() {
    let bell = b(Bell, 500.0, 9.0, 1.0, 12.0);
    let lc = b(LowCut, 200.0, 0.0, 1.0, 24.0);
    let x = noise(S2 + 2000, 6);
    let events = [
        (0, Ev::Solo(Some(3))),
        (S, Ev::Band(3, Some(lc))),
        (S2, Ev::Band(3, None)),
    ];
    let out = run_all(&[(0, bell)], &events, &x);
    let eq = run_all(&[(0, bell)], &without_solo(&events), &x);
    let listen = aligned(&listen_from(solo_listen_band(&lc), &x, S), S);
    same(&out[..S], &eq[..S], "slot 3 unused: no solo");
    assert_fade("band appears", &out, S, &eq, &listen, true);
    same(&out[S + L..S2], &listen[S + L..S2], "");
    assert_fade("band goes", &out, S2, &eq, &listen, false);
    same(&out[S2 + L - 1..], &eq[S2 + L - 1..], "");
}

// INFERRED: a disabled band can be soloed; its listen band is
// heard as for an enabled one.
#[test]
fn disabled_band_can_be_soloed() {
    let off = BandParams {
        enabled: false,
        ..b(HighCut, 2000.0, 0.0, 1.0, 12.0)
    };
    let x = noise(4000, 7);
    let events = [(0, Ev::Solo(Some(2))), (0, Ev::Reset)];
    let out = run_all(&[(2, off)], &events, &x);
    let listen = listen_from(solo_listen_band(&off), &x, 0);
    same(&out, &listen, "");
    assert_ne!(bits(&out), bits(&x));
}

// Requests that are not heard leave the EQ's output bit-identical: an
// out-of-range slot, an unused slot, and (INFERRED) a cut whose
// listen band is flat (0 dB/oct) or has no design (30.5 dB/oct).
#[test]
fn unheard_requests_leave_the_eq_output_unchanged() {
    let bell = b(Bell, 700.0, 6.0, 2.0, 12.0);
    let x = noise(3000, 8);
    let cases: [(&str, BandParams, Option<usize>); 4] = [
        ("slot 24", b(LowCut, 100.0, 0.0, 1.0, 12.0), Some(24)),
        (
            "slot usize::MAX",
            b(LowCut, 100.0, 0.0, 1.0, 12.0),
            Some(usize::MAX),
        ),
        ("unused slot 9", b(LowCut, 100.0, 0.0, 1.0, 12.0), Some(9)),
        ("Low Cut 0 dB/oct", b(LowCut, 100.0, 0.0, 1.0, 0.0), Some(1)),
    ];
    for (name, band, slot) in cases {
        let bands = [(0, bell), (1, band)];
        let events = [(0, Ev::Solo(slot)), (S, Ev::Solo(slot)), (S + 5, Ev::Reset)];
        let out = run_all(&bands, &events, &x);
        let eq = run_all(&bands, &without_solo(&events), &x);
        same(&out, &eq, name);
    }
    // Control: a Brickwall cut is heard, through the opposite brickwall cut (a High Cut
    // Brickwall at the Low Cut's frequency), not through 96 dB/oct. At 3 kHz: a cut started
    // from rest far below its corner holds state under the 1e-20 flush floor for its first
    // samples, and the per-block flush (an ordinary band's too) then depends on the block split.
    let bw = BandParams {
        slope: Slope::Brickwall,
        ..b(LowCut, 3000.0, 0.0, 1.0, 12.0)
    };
    assert_eq!(solo_listen_band(&bw).shape, HighCut);
    assert_eq!(solo_listen_band(&bw).slope, Slope::Brickwall);
    let events = [(0, Ev::Solo(Some(1))), (0, Ev::Reset)];
    let out = run_all(&[(0, bell), (1, bw)], &events, &x);
    let listen = listen_from(solo_listen_band(&bw), &x, 0);
    same(
        &out,
        &listen,
        "Brickwall heard through the opposite brickwall",
    );
    assert_ne!(bits(&out), bits(&x));
    // Control: a cut between the slope steps is heard through its own slope (it was unheard
    // while fractional slopes had no design).
    let hc = b(HighCut, 3000.0, 0.0, 1.0, 30.5);
    let out = run_all(&[(0, bell), (1, hc)], &events, &x);
    let listen = listen_from(solo_listen_band(&hc), &x, 0);
    same(
        &out,
        &listen,
        "High Cut 30.5 dB/oct heard through Low Cut 30.5",
    );
    assert_ne!(bits(&out), bits(&x));
}

// reset() mid-fade leaves no fade: mid fade-in the output is at once the
// listen band from rest; mid fade-out it is at once the EQ (also reset).
#[test]
fn reset_mid_fade_ends_the_fade() {
    let lc = b(LowCut, 100.0, 0.0, 1.0, 24.0);
    let x = noise(S2 + 1000, 9);
    let (r1, r2) = (S + 100, S2 + 100);
    let events = [
        (S, Ev::Solo(Some(0))),
        (r1, Ev::Reset),
        (S2, Ev::Solo(None)),
        (r2, Ev::Reset),
    ];
    let out = run_all(&[(0, lc)], &events, &x);
    let eq = run_all(&[(0, lc)], &without_solo(&events), &x);
    let listen = aligned(&listen_from(solo_listen_band(&lc), &x, r1), r1);
    assert_ne!(bits(&out[S..r1]), bits(&eq[S..r1]), "fading in");
    same(&out[r1..S2], &listen[r1..S2], "reset mid fade-in");
    assert_ne!(bits(&out[S2..r2]), bits(&eq[S2..r2]), "fading out");
    same(&out[r2..], &eq[r2..], "reset mid fade-out");
}

// Review follow-up (session 17): a solo asked for again
// while the release fade still runs (w > 0) does not restart the path from
// rest. The same slot: the listen path runs on and the weight turns round
// where it stood. Another slot: the path crossfades from the old listen
// output to the new one started at rest, under the rising weight. Neither
// steps more than a steady signal does. (The button writes false then true,
// and the audio thread can read between the two.)
#[test]
fn solo_again_during_the_release_fade_does_not_restart() {
    const BACK: usize = 200;
    let lc = b(LowCut, 100.0, 0.0, 1.0, 24.0);
    let bell = b(Bell, 3000.0, 6.0, 1.0, 12.0);
    let bands = [(0, lc), (1, bell)];
    let x = sine(1000.0, S2 + 3000);
    let again = S2 + BACK;
    let eq = run_all(&bands, &[], &x);
    let listen = aligned(&listen_from(solo_listen_band(&lc), &x, S), S);
    let to = aligned(&listen_from(solo_listen_band(&bell), &x, again), again);
    let steady = max_step(&eq[S - 1000..S]).max(max_step(&listen[S + L..S2]));
    for slot in [0, 1] {
        let events = [
            (S, Ev::Solo(Some(0))),
            (S2, Ev::Solo(None)),
            (again, Ev::Solo(Some(slot))),
        ];
        let out = run_all(&bands, &events, &x);
        for k in 1..=BACK {
            let n = S2 + k - 1;
            let base = f64::from(eq[n]);
            let want = base + (L - k) as f64 / L as f64 * (f64::from(listen[n]) - base);
            let got = f64::from(out[n]);
            assert!(
                (got - want).abs() <= FADE_TOL,
                "slot {slot}: release sample {k}: {got} vs {want}"
            );
        }
        for j in 1..=L {
            let n = again + j - 1;
            let w = (L - BACK + j).min(L) as f64 / L as f64;
            let old = f64::from(listen[n]);
            let path = match slot {
                0 => old,
                _ => old + j as f64 / L as f64 * (f64::from(to[n]) - old),
            };
            let base = f64::from(eq[n]);
            let want = base + w * (path - base);
            let got = f64::from(out[n]);
            assert!(
                (got - want).abs() <= FADE_TOL,
                "slot {slot}: sample {j} after the second request (n {n}): {got} vs {want}"
            );
        }
        let step = max_step(&out[S2 - 1..=again + L]);
        println!("slot {slot}: largest step {step:.5}, steady {steady:.5}");
        assert!(step < 1.5 * steady, "slot {slot}: {step} vs {steady}");
    }
}
