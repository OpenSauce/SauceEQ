// Tests may index and unwrap: a panic is a failed test, not an audio-path bug.
#![allow(clippy::indexing_slicing, clippy::unwrap_used)]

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
