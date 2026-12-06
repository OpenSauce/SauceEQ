// Tests may index and unwrap: a panic is a failed test, not an audio-path bug.
#![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::panic)]

use super::*;
use crate::band::Shape::{BandPass, Bell, HighCut, HighShelf, LowCut, LowShelf};

const FS: f64 = 48_000.0;

fn b(shape: Shape, hz: f64, db: f64, q: f64, slope: f32) -> BandParams {
    BandParams {
        shape,
        slope: Slope::DbPerOct(slope),
        freq_hz: hz,
        gain_db: db,
        q,
        enabled: true,
    }
}

fn eq(bands: &[BandParams]) -> EqProcessor {
    let mut p = EqProcessor::new(FS, 2);
    for (i, band) in bands.iter().enumerate() {
        p.set_band(i, Some(*band));
    }
    p.reset();
    p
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

fn mono(p: &mut EqProcessor, x: &mut [f32], block: usize) {
    for chunk in x.chunks_mut(block) {
        p.process(&mut [chunk]);
    }
}

// τ = 20 ms stepped per 16 samples: coefficients hold for 16 samples, and
// after 960 samples (60 chunks) at 48 kHz a step has covered 1 − e⁻¹ =
// 0.632_120_56 of the way, in dB and in octaves. Afterwards the
// coefficients are design(target) verbatim and stay put.
#[test]
fn glide_covers_one_minus_inv_e_per_tau_then_snaps_verbatim() {
    let mut p = eq(&[b(Bell, 1000.0, 0.0, 1.0, 12.0)]);
    let target = b(Bell, 2000.0, 12.0, 1.0, 12.0);
    p.set_band(0, Some(target));
    mono(&mut p, &mut [0.0; 1], 1);
    let first = p.bands[0].active.sections;
    mono(&mut p, &mut [0.0; 15], 15);
    assert_eq!(p.bands[0].active.sections, first, "held within the chunk");
    mono(&mut p, &mut [0.0; 1], 1);
    assert_ne!(
        p.bands[0].active.sections, first,
        "re-designed at sample 16"
    );
    mono(&mut p, &mut [0.0; 943], 64);
    let s = p.bands[0].smoother;
    assert!((s.cur[1] - 7.585_446_7).abs() < 1e-6, "{}", s.cur[1]);
    assert!((s.cur[0] - 1000f64.log2() - 0.632_120_56).abs() < 1e-8);
    mono(&mut p, &mut [0.0; 48_000], 64);
    assert!(!p.bands[0].smoother.moving());
    let want = filter::design(&target, DESIGN, FS).unwrap();
    assert_eq!(p.bands[0].active.sections, want);
}

// Topology changes fade over round(10 ms · fs) = 480 samples at 48 kHz. A
// continuous change mid-fade moves the new set only; topology changes
// arriving mid-fade are held, the latest wins, and it starts at the sample
// the fade ends, even mid-chunk.
#[test]
fn fade_is_480_samples_and_mid_fade_changes_follow_the_rule() {
    let mut p = eq(&[b(Bell, 1000.0, 6.0, 1.0, 12.0)]);
    mono(&mut p, &mut [0.0; 5], 5);
    p.set_band(0, Some(b(LowShelf, 1000.0, 6.0, 1.0, 12.0)));
    assert_eq!(p.bands[0].fade_left, 480);
    mono(&mut p, &mut [0.0; 240], 64);
    let old = p.bands[0].old.sections;
    let ls9 = b(LowShelf, 1000.0, 9.0, 1.0, 12.0);
    p.set_band(0, Some(ls9));
    mono(&mut p, &mut [0.0; 32], 64);
    assert_eq!(
        p.bands[0].old.sections, old,
        "old set keeps its coefficients"
    );
    assert!(p.bands[0].smoother.moving(), "new set glides");
    p.set_band(0, Some(b(HighShelf, 8000.0, 3.0, 1.0, 12.0)));
    p.set_band(0, Some(b(HighCut, 8000.0, 0.0, 1.0, 24.0)));
    mono(&mut p, &mut [0.0; 207], 64);
    let ls = Topology::On(LowShelf, Slope::DbPerOct(12.0));
    assert_eq!((p.bands[0].fade_left, p.bands[0].active.topology), (1, ls));
    let band = &p.bands[0];
    assert!(band.smoother.moving(), "still gliding when the fade ends");
    let gliding = filter::design(&band.smoother.params(&ls9), DESIGN, FS).unwrap();
    assert_eq!(band.active.sections, gliding, "incoming set is still LS");
    assert_eq!(band.old.sections, old, "outgoing set is still the Bell");
    assert_eq!(p.chunk_pos, 4, "the fade ends mid-chunk");
    mono(&mut p, &mut [0.0; 2], 2);
    let hc = Topology::On(HighCut, Slope::DbPerOct(24.0));
    assert_eq!(
        (p.bands[0].fade_left, p.bands[0].active.topology),
        (479, hc)
    );
    assert_eq!(p.bands[0].active.count(), 2, "HC 24 = 2 sections");
}

// A held topology change leaves the output bit-identical to the run without
// it until the fade ends (sample 485), also while the incoming set is still
// gliding: for a held shape change (High Shelf, 1 section, state kept) and a
// held section-count change (High Cut 24, 2 sections). Afterwards it differs.
#[test]
fn held_change_is_bit_identical_until_the_fade_ends() {
    let run = |held: Option<BandParams>| {
        let mut p = eq(&[b(Bell, 1000.0, 6.0, 1.0, 12.0)]);
        let mut x = noise(2000, 8);
        let (a, rest) = x.split_at_mut(5);
        mono(&mut p, a, 5);
        p.set_band(0, Some(b(LowShelf, 1000.0, 6.0, 1.0, 12.0)));
        let (a, rest) = rest.split_at_mut(240);
        mono(&mut p, a, 64);
        p.set_band(0, Some(b(LowShelf, 1000.0, 9.0, 1.0, 12.0)));
        let (a, rest) = rest.split_at_mut(32);
        mono(&mut p, a, 64);
        if let Some(h) = held {
            p.set_band(0, Some(h));
        }
        mono(&mut p, rest, 64);
        x.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
    };
    let reference = run(None);
    for held in [
        b(HighShelf, 8000.0, 3.0, 1.0, 12.0),
        b(HighCut, 8000.0, 0.0, 1.0, 24.0),
    ] {
        let out = run(Some(held));
        let first = out.iter().zip(&reference).position(|(o, r)| o != r);
        assert!(
            matches!(first, Some(n) if n >= 485),
            "{held:?}: first difference at {first:?}"
        );
    }
}

// Re-enable after a fade-out: the state is zeroed, so silence in gives exact
// silence out (a frozen Bell 50 Hz Q 10 would ring for ~90 ms).
#[test]
fn reenable_does_not_replay_old_state() {
    let on = b(Bell, 50.0, 12.0, 10.0, 12.0);
    let mut p = eq(&[on]);
    mono(&mut p, &mut noise(4800, 1), 64);
    p.set_band(
        0,
        Some(BandParams {
            enabled: false,
            ..on
        }),
    );
    mono(&mut p, &mut noise(4800, 2), 64);
    p.set_band(0, Some(on));
    let mut x = vec![0.0f32; 4800];
    mono(&mut p, &mut x, 64);
    assert!(x.iter().all(|&v| v == 0.0));
    // The same for unused → used.
    p.set_band(0, None);
    mono(&mut p, &mut noise(4800, 3), 64);
    p.set_band(0, Some(on));
    mono(&mut p, &mut x, 64);
    assert!(x.iter().all(|&v| v == 0.0));
}

// The 16-sample counter persists across calls: any block split (0, 1, odd)
// gives bit-identical output while gliding and fading.
#[test]
fn any_block_split_is_bit_identical() {
    let input = noise(2000, 7);
    let mut outs = Vec::new();
    for block in [2000, 1, 7, 64, 333] {
        let mut p = eq(&[b(Bell, 300.0, -6.0, 2.0, 12.0)]);
        p.set_band(0, Some(b(Bell, 3000.0, 9.0, 0.5, 12.0)));
        p.set_band(1, Some(b(HighCut, 5000.0, 0.0, 1.0, 36.0)));
        let mut x = input.clone();
        p.process(&mut []);
        p.process(&mut [&mut []]);
        mono(&mut p, &mut x, block);
        outs.push(x);
    }
    assert!(outs.iter().all(|o| o == &outs[0]));
    assert_ne!(outs[0], input);
}

// Extra channels and unequal lengths: no panic; channels past max_channels
// and the tail past the common length are untouched.
#[test]
fn extra_and_unequal_channels() {
    let mut p = EqProcessor::new(FS, 9);
    assert_eq!(p.channels, MAX_CHANNELS);
    p.set_band(0, Some(b(Bell, 1000.0, 12.0, 1.0, 12.0)));
    p.reset();
    let src = noise(100, 4);
    let (mut a, mut c, mut d) = (src.clone(), src[..60].to_vec(), src.clone());
    p.process(&mut [&mut a, &mut c, &mut d]);
    assert_eq!(a[..60], c[..]);
    assert_ne!(a[..60], src[..60]);
    assert_eq!(a[60..], src[60..]);
    assert_eq!(d, src);
}

// ARCHITECTURE §4: state below 1e-20 is flushed after each block; non-finite
// state zeroes the band, which then recovers.
#[test]
fn denormal_and_non_finite_state_are_flushed() {
    let mut p = eq(&[b(LowShelf, 100.0, 6.0, 1.0, 24.0)]);
    p.bands[0].active.state[0][0] = [1e-21, -3e-25];
    p.bands[0].active.state[1][1] = [2e-20, 0.0];
    mono(&mut p, &mut [0.0; 1], 1);
    let st = p.bands[0].active.state;
    assert_eq!(st[0][0], [0.0, 0.0]);
    assert_ne!(st[1][1][0], 0.0, "2e-20 is above the floor");
    let mut x = noise(64, 5);
    x[10] = f32::NAN;
    mono(&mut p, &mut x, 64);
    assert!(
        p.bands[0]
            .active
            .state
            .iter()
            .flatten()
            .flatten()
            .all(|&z| z == 0.0)
    );
    let mut x = noise(64, 6);
    mono(&mut p, &mut x, 64);
    assert!(x.iter().all(|v| v.is_finite()));
}

// set_band clamps; reset() ends a fade, snaps the smoothers and applies the
// latest target at once; out-of-range slots are ignored.
#[test]
fn clamp_reset_and_bounds() {
    let mut p = eq(&[b(Bell, 1000.0, 0.0, 1.0, 12.0)]);
    p.set_band(0, Some(b(LowShelf, 1e6, 99.0, 1.0, 12.0)));
    let t = p.bands[0].target.unwrap();
    assert_eq!((t.freq_hz, t.gain_db), (30_000.0, 30.0));
    p.set_band(0, Some(b(HighCut, 500.0, 0.0, 2.0, 48.0)));
    p.reset();
    let band = &p.bands[0];
    assert_eq!(band.fade_left, 0);
    assert!(!band.smoother.moving());
    let want = filter::design(&band.target.unwrap(), DESIGN, FS).unwrap();
    assert_eq!(band.active.sections, want);
    p.set_band(MAX_BANDS, Some(t));
    assert_eq!(p.band_status(MAX_BANDS), None);
}

fn zero_state(path: &Path) -> bool {
    path.state.iter().flatten().flatten().all(|&z| z == 0.0)
}

// A solo starting from w = 0 puts the path at
// rest on design(listen) (zero state, smoothers snapped, no topology fade,
// nothing from `Off`); w then counts one per sample to fade_len = 480. On
// release the path keeps its target, w counts down to 0 and the path then
// stops running (its state is frozen).
#[test]
fn solo_starts_at_rest_and_stop_keeps_the_target() {
    let lc = b(LowCut, 100.0, 0.0, 1.0, 24.0);
    let listen = b(HighCut, 100.0, 0.0, 1.0, 24.0);
    let mut p = eq(&[lc]);
    mono(&mut p, &mut noise(5, 1), 5);
    p.set_solo(Some(0));
    let path = p.solo.path;
    assert!(p.solo.on);
    assert_eq!(p.solo.w, 0);
    assert_eq!(path.fade_left, 0, "no topology fade");
    assert_eq!(path.old.topology, Topology::Off);
    let hc24 = Topology::On(HighCut, Slope::DbPerOct(24.0));
    assert_eq!(path.active.topology, hc24);
    let want = filter::design(&listen, DESIGN, FS).unwrap();
    assert_eq!(path.active.sections, want);
    assert!(zero_state(&path.active) && !path.smoother.moving());
    mono(&mut p, &mut noise(100, 2), 7);
    assert_eq!(p.solo.w, 100);
    mono(&mut p, &mut noise(500, 3), 64);
    assert_eq!(p.solo.w, 480);
    p.set_solo(None);
    assert!(!p.solo.on);
    assert_eq!(p.solo.path.target, Some(listen), "keeps its target");
    mono(&mut p, &mut noise(479, 4), 100);
    assert_eq!(p.solo.w, 1);
    assert_eq!(p.solo.path.target, Some(listen));
    mono(&mut p, &mut noise(1, 5), 1);
    assert_eq!(p.solo.w, 0);
    // The rest of this chunk may still run the path; from the next chunk on
    // it is idle.
    mono(&mut p, &mut noise(16, 6), 16);
    let frozen = p.solo.path.active.state;
    mono(&mut p, &mut noise(640, 7), 64);
    assert_eq!(p.solo.path.active.state, frozen, "path not run at w = 0");
}

// A switch between soloed slots crossfades over fade_len to a set started at
// rest on the new listen design, smoothers snapped (no glide), even with the
// same listen topology. A switch during that fade is held and starts at the
// sample the fade ends.
#[test]
fn slot_switch_restarts_the_path_and_holds_during_a_fade() {
    let bands = [
        b(Bell, 300.0, 6.0, 1.0, 12.0),
        b(Bell, 3000.0, 6.0, 2.0, 12.0),
        b(Bell, 1000.0, 6.0, 4.0, 12.0),
    ];
    let listen = |i: usize| b(BandPass, bands[i].freq_hz, 0.0, bands[i].q, 12.0);
    let design = |i: usize| filter::design(&listen(i), DESIGN, FS).unwrap();
    let mut p = eq(&bands);
    p.set_solo(Some(0));
    p.reset();
    assert_eq!((p.solo.w, p.solo.path.fade_left), (480, 0));
    mono(&mut p, &mut noise(64, 1), 64);
    p.set_solo(Some(1));
    let path = p.solo.path;
    assert_eq!(path.fade_left, 480);
    assert!(!path.smoother.moving(), "no glide from 300 Hz to 3 kHz");
    assert_eq!(path.old.sections, design(0));
    assert_eq!(path.active.sections, design(1));
    assert!(zero_state(&path.active) && !path.restart);
    mono(&mut p, &mut noise(100, 2), 64);
    p.set_solo(Some(2));
    let path = p.solo.path;
    assert!(path.restart, "held");
    assert_eq!(path.fade_left, 380);
    assert_eq!(
        (path.glide, path.target),
        (Some(listen(1)), Some(listen(2)))
    );
    assert_eq!(path.active.sections, design(1));
    mono(&mut p, &mut noise(380, 3), 64);
    assert_eq!(p.solo.path.fade_left, 0);
    mono(&mut p, &mut noise(1, 4), 1);
    let path = p.solo.path;
    assert_eq!(path.fade_left, 479, "started at the sample the fade ended");
    assert!(!path.restart && !path.smoother.moving());
    assert_eq!(path.old.sections, design(1));
    assert_eq!(path.active.sections, design(2));
    assert_eq!(p.solo.w, 480);
}

// reset() and set_sample_rate() end the solo fade: w snaps to its target
// (the new fade_len at a new rate) and the path rests on the listen design;
// mid fade-out the path is cleared. set_solo(None) on a processor that never
// soloed leaves the path untouched.
#[test]
fn reset_and_rate_change_snap_the_solo_mix() {
    let mut p = eq(&[b(Bell, 1000.0, 6.0, 1.0, 12.0)]);
    for _ in 0..10 {
        p.set_solo(None);
        mono(&mut p, &mut noise(64, 1), 64);
    }
    assert_eq!(p.solo.path.target, None, "never touched");
    p.set_solo(Some(0));
    mono(&mut p, &mut noise(100, 2), 64);
    assert_eq!(p.solo.w, 100);
    p.reset();
    assert_eq!((p.solo.w, p.solo.path.fade_left), (480, 0));
    assert!(zero_state(&p.solo.path.active));
    p.set_sample_rate(96_000.0);
    assert_eq!(p.solo.w, 960);
    p.set_solo(None);
    mono(&mut p, &mut noise(100, 3), 64);
    assert_eq!(p.solo.w, 860);
    p.reset();
    assert_eq!((p.solo.w, p.solo.on, p.solo.path.target), (0, false, None));
    assert_eq!(p.solo.requested, None);
}

// ---- the slope glide (#20) ----

// The host index: exact at every node, linear between (7.75 dB/oct = index 1 + 1.75/6).
#[test]
fn slope_index_is_linear_between_the_nodes() {
    for (i, s) in SLOPE_NODES.iter().enumerate() {
        assert_eq!(slope_index(Slope::DbPerOct(*s as f32)), i as f64);
        assert_eq!(slope_from_index(i as f64), Slope::DbPerOct(*s as f32));
    }
    assert!((slope_index(Slope::DbPerOct(7.75)) - 1.291_666_666).abs() < 1e-6);
    assert!((slope_index(Slope::DbPerOct(60.0)) - 7.5).abs() < 1e-12);
    assert_eq!(slope_from_index(8.5), Slope::DbPerOct(84.0));
    assert_eq!(slope_index(Slope::Brickwall), 10.0);
}

// #41: the processor's map is the band's, and it returns the same bits the processor's own map
// returned (frozen below as it read at b1097c5) on every value the processor passes it: each
// dB/oct slope 0 … 96 (`BandParams::clamp`'s range; every 1009th f32 and ±8 ulps around each
// node), Brickwall, and each glide index 0 … 9 (steps of 1e-5 and ±8 ulps around each whole
// index). So the frozen reference (`reference.rs`) pins the same logic as before.
#[test]
fn the_slope_map_is_the_bands_bit_for_bit() {
    const NODES: [f64; 10] = [0.0, 6.0, 12.0, 18.0, 24.0, 30.0, 36.0, 48.0, 72.0, 96.0];
    fn old_index(slope: Slope) -> f64 {
        let Slope::DbPerOct(s) = slope else {
            return 10.0;
        };
        let s = f64::from(s);
        let mut index = 0.0;
        for (i, w) in NODES.windows(2).enumerate() {
            if let &[lo, hi] = w
                && s > lo
            {
                index = i as f64 + ((s - lo) / (hi - lo)).min(1.0);
            }
        }
        index
    }
    fn old_at(index: f64) -> Slope {
        let index = index.clamp(0.0, 9.0);
        let i = (index.floor() as usize).min(8);
        let (lo, hi) = match (NODES.get(i), NODES.get(i + 1)) {
            (Some(&lo), Some(&hi)) => (lo, hi),
            _ => (96.0, 96.0),
        };
        Slope::DbPerOct((lo + (index - i as f64) * (hi - lo)) as f32)
    }
    assert_eq!(SLOPE_NODES, NODES);
    let top = 96.0f32.to_bits();
    let mut slopes: Vec<f32> = (0..=top).step_by(1009).map(f32::from_bits).collect();
    for node in NODES {
        let bits = (node as f32).to_bits();
        let near = bits.saturating_sub(8)..=(bits + 8).min(top);
        slopes.extend(near.map(f32::from_bits));
    }
    slopes.push(96.0);
    assert!(slopes.len() > 1_000_000);
    for s in slopes {
        let (new, old) = (
            slope_index(Slope::DbPerOct(s)),
            old_index(Slope::DbPerOct(s)),
        );
        assert_eq!(new.to_bits(), old.to_bits(), "slope_index({s})");
    }
    assert_eq!(slope_index(Slope::Brickwall), old_index(Slope::Brickwall));
    let mut indices: Vec<f64> = (0..=900_000).map(|k| f64::from(k) * 1e-5).collect();
    for i in 0..=9u32 {
        let bits = f64::from(i).to_bits();
        let near = bits.saturating_sub(8)..=bits + 8;
        indices.extend(near.map(f64::from_bits).filter(|v| (0.0..=9.0).contains(v)));
    }
    for i in indices {
        let (Slope::DbPerOct(new), Slope::DbPerOct(old)) = (slope_from_index(i), old_at(i)) else {
            panic!("index {i}: a brickwall");
        };
        assert_eq!(new.to_bits(), old.to_bits(), "slope_from_index({i})");
    }
}

// A menu pick 6 → 96 on a 30 Hz Low Cut sweeps on the smoother with no crossfade: k =
// e^(−1/60) per chunk at 48 kHz, 8 index → within 0.01 after ⌈60·ln 800⌉ = 402 chunks
// (134 ms), when the design is design(target) verbatim; never a fade on the way.
#[test]
fn a_slope_pick_sweeps_to_the_snap_in_402_chunks() {
    let mut p = eq(&[b(LowCut, 30.0, 0.0, 1.0, 6.0)]);
    let target = b(LowCut, 30.0, 0.0, 1.0, 96.0);
    p.set_band(0, Some(target));
    let mut last = 0.0;
    for chunk in 1..=402 {
        mono(&mut p, &mut noise(CHUNK, chunk), CHUNK);
        assert_eq!(p.bands[0].fade_left, 0, "chunk {chunk} faded");
        let Topology::On(_, Slope::DbPerOct(s)) = p.bands[0].active.topology else {
            panic!("off");
        };
        assert!(f64::from(s) >= last, "chunk {chunk}: the slope went back");
        last = f64::from(s);
        assert_eq!(s == 96.0, chunk == 402, "chunk {chunk}: slope {s}");
    }
    let verbatim = filter::design(&target, DESIGN, FS).unwrap();
    assert_eq!(p.bands[0].active.sections, verbatim);
}

// A jump of half an index or more towards a gentler slope crossfades (10 ms at 48 kHz) to
// the target designed verbatim; 0.4 index (96 → 86.4) glides; towards a steeper slope even
// the whole range (6 → 96) glides. Mid-glide the jump is measured from the smoothed slope.
#[test]
fn a_jump_of_half_an_index_towards_a_gentler_slope_crossfades() {
    for (from, to, fades) in [
        (96.0, 84.0, true),
        (96.0, 86.4, false),
        (96.0, 6.0, true),
        (48.0, 42.0, true),
        (48.0, 43.2, false),
        (6.0, 96.0, false),
        (84.0, 96.0, false),
    ] {
        let mut p = eq(&[b(LowCut, 30.0, 0.0, 1.0, from)]);
        mono(&mut p, &mut noise(256, 3), CHUNK);
        let target = b(LowCut, 30.0, 0.0, 1.0, to);
        p.set_band(0, Some(target));
        let band = &p.bands[0];
        assert_eq!(band.fade_left, if fades { 480 } else { 0 }, "{from} → {to}");
        if fades {
            let verbatim = filter::design(&target, DESIGN, FS).unwrap();
            assert_eq!(band.active.sections, verbatim, "{from} → {to}");
            assert_eq!(
                band.active.topology,
                Topology::On(LowCut, Slope::DbPerOct(to))
            );
        }
    }
    // Gliding 6 → 96, then back to 36 once the slope passes index 7.5 (60 dB/oct): it fades.
    let mut p = eq(&[b(LowCut, 30.0, 0.0, 1.0, 6.0)]);
    p.set_band(0, Some(b(LowCut, 30.0, 0.0, 1.0, 96.0)));
    for chunk in 1..=402 {
        mono(&mut p, &mut noise(CHUNK, chunk), CHUNK);
        if p.bands[0].smoother.cur[3] >= 7.5 {
            break;
        }
    }
    p.set_band(0, Some(b(LowCut, 30.0, 0.0, 1.0, 36.0)));
    assert_eq!(
        p.bands[0].fade_left, 480,
        "the jump from the smoothed slope"
    );
}

// A Bell crossfades a jump of half an index or more either way (12 → 96 and 96 → 12; 0.4
// index, 96 → 86.4, glides), and still glides a 1 s ramp 12 → 96 in 64-sample host blocks.
#[test]
fn a_bell_crossfades_a_jump_either_way_and_glides_a_ramp() {
    for (from, to, fades) in [
        (12.0, 96.0, true),
        (96.0, 12.0, true),
        (84.0, 96.0, true),
        (86.4, 96.0, false),
        (96.0, 86.4, false),
    ] {
        let mut p = eq(&[b(Bell, 100.0, 12.0, 1.0, from)]);
        mono(&mut p, &mut noise(256, 3), CHUNK);
        let target = b(Bell, 100.0, 12.0, 1.0, to);
        p.set_band(0, Some(target));
        assert_eq!(
            p.bands[0].fade_left,
            if fades { 480 } else { 0 },
            "{from} → {to}"
        );
    }
    let mut p = eq(&[b(Bell, 100.0, 12.0, 1.0, 12.0)]);
    let blocks = 48_000 / 64;
    for k in 1..=blocks {
        let i = 1.0 + 8.0 * k as f64 / blocks as f64;
        let Slope::DbPerOct(s) = slope_from_index(i) else {
            panic!("index {i}");
        };
        p.set_band(0, Some(b(Bell, 100.0, 12.0, 1.0, s)));
        mono(&mut p, &mut noise(64, k), 64);
        assert_eq!(p.bands[0].fade_left, 0, "block {k} (slope {s}) faded");
    }
}

// Re-deriving the state from the recorded history (`Change::Step`) with the sections
// unchanged gives the kept state (the TDF-II state is a function of the last two inputs and
// outputs), so a step's re-derivation only changes what changed.
#[test]
fn rederived_state_is_the_kept_state_for_the_same_sections() {
    for band in [
        b(LowCut, 30.0, 0.0, 4.0, 96.0),
        b(Bell, 300.0, 12.0, 0.3, 42.0),
        b(BandPass, 1000.0, 0.0, 1.0, 30.0),
    ] {
        let mut p = eq(&[band]);
        mono(&mut p, &mut noise(4000, 7), 37);
        let path = &mut p.bands[0].active;
        let kept = path.state;
        path.replace(path.sections, Change::Step);
        let pairs = kept
            .iter()
            .flatten()
            .flatten()
            .zip(path.state.iter().flatten().flatten());
        for (a, b) in pairs {
            assert!(
                (a - b).abs() <= 1e-9 * a.abs().max(1e-6),
                "{band:?}: {a} vs {b}"
            );
        }
    }
}

/// A second change in the same tick (a held birth, then the glide's step) keeps the state the
/// first produced: after a shift or a regroup the history belongs to the old places, so the
/// second does not re-derive from it; a step keeps the history valid.
#[test]
fn a_second_change_before_a_run_does_not_rederive_from_the_old_history() {
    for change in [
        Change::Birth { at: 2, up: true },
        Change::Birth { at: 2, up: false },
        Change::Regroup,
        Change::LadderEnd,
    ] {
        let mut p = eq(&[b(LowCut, 30.0, 0.0, 1.0, 96.0)]);
        mono(&mut p, &mut noise(4000, 7), 37);
        let path = &mut p.bands[0].active;
        path.replace(path.sections, Change::Step);
        assert!(path.hist_valid, "a step keeps the history");
        path.replace(path.sections, change);
        assert!(!path.hist_valid, "{change:?} ends the history's validity");
        let first = path.state;
        path.replace(path.sections, Change::Step);
        assert_eq!(path.state, first, "{change:?}, then a step");
    }
}

/// Runs `s` (TDF-II) over `x` from rest.
fn biquad_run(s: &Biquad, x: &[f64]) -> Vec<f64> {
    let (mut z1, mut z2) = (0.0, 0.0);
    x.iter()
        .map(|&x| {
            let y = s.b0 * x + z1;
            z1 = s.b1 * x - s.a1 * y + z2;
            z2 = s.b2 * x - s.a2 * y;
            y
        })
        .collect()
}

/// The last four samples of `v`, newest first.
fn last4(v: &[f64]) -> [f64; HIST] {
    let n = v.len();
    [v[n - 1], v[n - 2], v[n - 3], v[n - 4]]
}

// Two sections regrouped (the same fourth-order system, poles and zeros traded between
// them, as a Bell's ζ = 1 crossing does): `split` recovers the signal between the new pair
// from four input and output samples of the old one, and the states it gives continue as
// the new grouping does.
#[test]
fn split_recovers_the_regrouped_pair_exactly() {
    let sec = |z: [f64; 2], p: [f64; 2]| Biquad {
        b0: 1.0,
        b1: -(z[0] + z[1]),
        b2: z[0] * z[1],
        a1: -(p[0] + p[1]),
        a2: p[0] * p[1],
    };
    let (za, zb, pa, pb) = ([0.9, 0.5], [0.7, -0.2], [0.99, 0.95], [0.97, 0.6]);
    let (a, b) = (sec(za, pa), sec(zb, pb));
    let (a2, b2) = (
        sec([za[0], zb[0]], [pa[0], pb[0]]),
        sec([za[1], zb[1]], [pa[1], pb[1]]),
    );
    let x: Vec<f64> = noise(3000, 9).iter().map(|v| f64::from(*v)).collect();
    let y = biquad_run(&b, &biquad_run(&a, &x));
    let v = biquad_run(&a2, &x);
    let y2 = biquad_run(&b2, &v);
    assert!(
        y.iter().zip(&y2).all(|(p, q)| (p - q).abs() < 1e-9),
        "the same system"
    );
    let got = split(&a2, &b2, &last4(&x), &last4(&y)).unwrap();
    let want = last4(&v);
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < 1e-9, "{got:?} vs {want:?}");
    }
    // The states from the split continue the new grouping: the next output is the same.
    let (za2, zb2) = (
        tdf2_state(&a2, &last4(&x), &got),
        tdf2_state(&b2, &got, &last4(&y)),
    );
    let next_v = a2.b0 * 0.25 + za2[0];
    let next_y = b2.b0 * next_v + zb2[0];
    let mut x_more = x.clone();
    x_more.push(0.25);
    let want = *biquad_run(&b2, &biquad_run(&a2, &x_more)).last().unwrap();
    assert!((next_y - want).abs() < 1e-9, "{next_y} vs {want}");
}

// The Bell's merge segments as `bell_merge` reads them, against the live prototype: in
// 12 → 18 (+12 dB, Q 0.3: bw·ρ = 6.7 at ζ = 1) the merged pair's two sections are the
// real-root form `[1, c, 1] / [1, d, 1]` exactly while `pre` holds, and `band_pair`'s
// grouping after; the crossing regroups at Q 0.3, not at Q 4 (bw·ρ = 0.5); 24 → 30 has no
// merge.
#[test]
fn bell_merge_matches_the_prototype() {
    let mut flips = 0;
    let mut last = None;
    for i in 1..600 {
        let slope = 12.0 + i as f32 * 0.01;
        let p = b(Bell, 1000.0, 12.0, 0.3, slope);
        let Structure::Graded { pre, .. } = structure(&p) else {
            panic!("{slope}: not graded");
        };
        let proto = filter::prototype::sections(&p).unwrap();
        let s = proto.as_slice();
        let real_form = s[s.len() - 2..]
            .iter()
            .all(|a| a.num[0] == 1.0 && a.num[2] == 1.0 && a.den[0] == 1.0 && a.den[2] == 1.0);
        assert_eq!(pre, real_form, "slope {slope}");
        flips += usize::from(last.is_some_and(|l| l != pre));
        last = Some(pre);
    }
    assert_eq!(flips, 1, "one crossing in 12 → 18");
    let regroups = |q: f64| {
        bell_merge(&b(Bell, 1000.0, 12.0, q, 14.0), 14.0 / 6.0)
            .unwrap()
            .1
    };
    assert!(regroups(0.3) && !regroups(4.0));
    assert_eq!(
        bell_merge(&b(Bell, 1000.0, 12.0, 0.3, 26.0), 26.0 / 6.0),
        None
    );
}

// The Notch / Band Pass births as `Change::Birth` maps them, against the live designs: the
// section at `2j` on N = 2j + 1 (slope 12·(2j + 1)) is the one at `2j + 1` just above
// (Q 1, bw < 2), within 0.01 dB at every frequency; the one at `2j` above is born flat.
#[test]
fn births_move_the_section_that_was_there_up_one() {
    let fs = 48_000.0;
    let mag = |s: &Biquad| -> Vec<f64> {
        (0..64)
            .map(|i| {
                let f = 20.0 * 1000f64.powf(f64::from(i) / 63.0);
                10.0 * s.magnitude_sq(std::f64::consts::TAU * f / fs).log10()
            })
            .collect()
    };
    let close = |a: &[f64], b: &[f64], tol: f64| a.iter().zip(b).all(|(a, b)| (a - b).abs() < tol);
    for (shape, js) in [(Shape::Notch, 0..4), (BandPass, 1..4)] {
        for j in js {
            let slope = 12.0 * (2 * j + 1) as f32;
            let (lo, hi) = (
                b(shape, 1000.0, 0.0, 1.0, slope),
                b(shape, 1000.0, 0.0, 1.0, slope + 0.01),
            );
            let at = filter::design(&lo, DESIGN, fs).unwrap();
            let up = filter::design(&hi, DESIGN, fs).unwrap();
            let (at, up) = (at.as_slice(), up.as_slice());
            assert_eq!(up.len(), at.len() + 1, "{shape:?} {slope}");
            let (old, moved, born) = (mag(&at[2 * j]), mag(&up[2 * j + 1]), mag(&up[2 * j]));
            assert!(
                close(&old, &moved, 0.01),
                "{shape:?} {slope}: the section moved"
            );
            assert!(
                close(&born, &[0.0; 64], 0.05),
                "{shape:?} {slope}: born flat"
            );
            let (c, fades) = change(structure(&lo), structure(&hi), &hi);
            assert_eq!(
                c,
                Change::Birth {
                    at: 2 * j,
                    up: true
                },
                "{shape:?} {slope}"
            );
            assert!(!fades);
            let lo3 = BandParams { q: 0.3, ..lo };
            let hi3 = BandParams { q: 0.3, ..hi };
            assert!(
                change(structure(&lo3), structure(&hi3), &hi3).1,
                "bw ≥ 2 fades"
            );
        }
    }
}

// ---- fast slope drags (#40) ----

/// A host drag of band 0's Low Cut slope 96 → 6 dB/oct over `secs`, one value per host buffer
/// of `buffer` samples, as a host delivers a GUI drag: when `live`, the drag bit is set with
/// each value but the last, which lands one buffer after the release (the bit already clear).
/// Returns the processor, whether any fade ran, and the seconds from the drag's start until
/// the slope reached 6 dB/oct (smoother snapped, no fade), to the buffer.
fn drag_low_cut(f0: f64, secs: f64, live: bool, buffer: usize) -> (EqProcessor, bool, f64) {
    let mut p = eq(&[b(LowCut, f0, 0.0, 1.0, 96.0)]);
    mono(&mut p, &mut noise(256, 3), CHUNK);
    let values = (secs * FS / buffer as f64).ceil() as usize;
    let (mut faded, mut settled) = (false, None);
    for k in 1..=values + 8 * 48_000 / buffer {
        if k <= values {
            let index = 9.0 - 8.0 * k as f64 / values as f64;
            let Slope::DbPerOct(s) = slope_from_index(index) else {
                panic!("value {k}");
            };
            p.set_slope_drag(0, live && k < values);
            p.set_band(0, Some(b(LowCut, f0, 0.0, 1.0, s)));
            faded |= p.bands[0].fade_left > 0;
        }
        mono(&mut p, &mut noise(buffer, k as u32), buffer);
        faded |= p.bands[0].fade_left > 0;
        let band = &p.bands[0];
        if k >= values && !band.smoother.moving() && band.fade_left == 0 {
            settled = Some((k * buffer) as f64 / FS);
            break;
        }
    }
    let settled = settled.unwrap_or_else(|| panic!("the drag settles within 8 s"));
    (p, faded, settled)
}

// A live drag never crossfades, and its slope arrives at most DRAG_SLEW·f0/100 index/s:
// a full 0.1 s drag 96 → 6 (8 index) settles 8 / (0.08·f0) s after it starts plus the
// one-pole's last 0.05 index (≈ 32 ms): 3.33 + 0.03 s at 30 Hz, 1.0 + 0.03 s at 100 Hz —
// with a value per 64 samples, per 512, per 16 ms (768) and per 1024, the last one landing
// after the release. The same host values with no drag live (automation) keep the
// crossfades of JUMP_INDEX.
#[test]
fn a_live_slope_drag_is_rate_limited_and_never_crossfades() {
    for buffer in [64, 512, 768, 1024] {
        for (f0, lo, hi) in [(30.0, 3.30, 3.40), (100.0, 0.98, 1.06)] {
            let at = format!("{f0} Hz, a value per {buffer}");
            let (p, faded, settled) = drag_low_cut(f0, 0.1, true, buffer);
            assert!(!faded, "{at}: a live drag crossfaded");
            assert!(
                (lo..=hi).contains(&settled),
                "{at}: settled after {settled:.3} s"
            );
            let band = &p.bands[0];
            let verbatim = filter::design(&b(LowCut, f0, 0.0, 1.0, 6.0), DESIGN, FS).unwrap();
            assert_eq!(band.active.sections, verbatim);
            assert!(!band.slewing);
            let (_, faded, settled) = drag_low_cut(f0, 0.1, false, buffer);
            assert!(faded, "{at}: automation lost its crossfade");
            assert!(
                settled < 0.2,
                "{at}: automation settled after {settled:.3} s"
            );
        }
    }
}

// Inside a live drag every value slews, however far it moves (a host hands one per buffer);
// after the release a late value still slews until the slope has arrived (the latch); then a
// slope change (a pick, a typed value, automation) takes the JUMP_INDEX path again.
#[test]
fn a_drag_slews_every_value_until_it_arrives_then_a_pick_jumps() {
    let mut p = eq(&[b(LowCut, 30.0, 0.0, 1.0, 96.0)]);
    mono(&mut p, &mut noise(256, 3), CHUNK);
    p.set_slope_drag(0, true);
    p.set_band(0, Some(b(LowCut, 30.0, 0.0, 1.0, 24.0)));
    assert_eq!(p.bands[0].fade_left, 0, "a far value from a still slope");
    assert!(p.bands[0].slewing);
    p.set_slope_drag(0, false);
    for k in 0..100 {
        mono(&mut p, &mut noise(64, k), 64);
    }
    let band = &p.bands[0];
    assert!(band.slewing && band.fade_left == 0 && band.smoother.cur[3] > 8.5);
    p.set_band(0, Some(b(LowCut, 30.0, 0.0, 1.0, 12.0)));
    assert_eq!(p.bands[0].fade_left, 0, "a late value after the release");
    assert!(p.bands[0].slewing);
    for k in 0..4000 {
        if !p.bands[0].smoother.moving() {
            break;
        }
        mono(&mut p, &mut noise(64, k), 64);
    }
    assert!(
        !p.bands[0].smoother.moving() && !p.bands[0].slewing,
        "arrived"
    );
    p.set_band(0, Some(b(LowCut, 30.0, 0.0, 1.0, 6.0)));
    assert_eq!(p.bands[0].fade_left, 480, "a pick after the arrival");
}

// While a slope glides (a live drag, its rate-limited tail, a pick up) the index the smoother
// hands `slope_from_index` stays within 0 … 9 at every chunk, unclamped, so the heard slope is
// always a dB/oct slope (the band map turns 9.5 and up into Brickwall).
#[test]
fn a_gliding_slope_index_stays_within_0_to_9() {
    for (shape, db, lo) in [
        (LowCut, 0.0, 0.0f32),
        (Bell, 12.0, 12.0),
        (BandPass, 0.0, 6.0),
    ] {
        for (from, to, live) in [(lo, 96.0, true), (96.0, lo, true), (lo, 96.0, false)] {
            let mut p = eq(&[b(shape, 30.0, db, 1.0, from)]);
            mono(&mut p, &mut noise(256, 3), CHUNK);
            let blocks = 75;
            for k in 1..=blocks + 12_000 {
                if k <= blocks {
                    let (i0, i1) = (
                        slope_index(Slope::DbPerOct(from)),
                        slope_index(Slope::DbPerOct(to)),
                    );
                    let at = if live { k as f64 / blocks as f64 } else { 1.0 };
                    p.set_slope_drag(0, live);
                    p.set_band(
                        0,
                        Some(b(shape, 30.0, db, 1.0, 0.0)).map(|mut v| {
                            v.slope = slope_from_index(i0 + (i1 - i0) * at);
                            v
                        }),
                    );
                } else if k == blocks + 1 {
                    p.set_slope_drag(0, false);
                }
                mono(&mut p, &mut noise(16, k as u32), 16);
                let band = &p.bands[0];
                let s = band.smoother.cur[3];
                assert!(
                    (0.0..=9.0).contains(&s),
                    "{shape:?} {from} → {to}: index {s}"
                );
                let target = band.glide.unwrap();
                assert!(matches!(
                    band.smoother.params(&target).slope,
                    Slope::DbPerOct(_)
                ));
                if !band.smoother.moving() && band.fade_left == 0 {
                    break;
                }
            }
        }
    }
}
