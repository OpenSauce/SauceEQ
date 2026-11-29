//! The flat-EQ fill (issue #4): the analyzer taps hand the UI two identical streams when the EQ is flat,
//! whatever the audio thread does between the UI's drains of the two rings — also when the rings
//! are full (the editor opened after playback started, or the UI stalled).

use std::cell::RefCell;
use std::rc::Rc;

use nice_plug_iced::iced::PollSubNotifier;
use sauceeq_dsp::analyzer::Resolution;
use sauceeq_ui::analyzer_view::{AnalyzerView, SampleSource, pink_noise};
use sauceeq_ui::regions::Regions;

use super::{AnalyzerTaps, RingSource};

const RATE: f32 = 48_000.0;
/// Host block, samples per channel.
const BLOCK: usize = 512;
/// iced_baseview's poll interval, seconds.
const DT: f32 = 1.0 / 64.0;

/// Very low-level sub-bass: a 7 Hz tone swept −84 … −64 dBFS (the High resolution's bin 1,
/// 11.72 Hz, has its tilted silence floor at ≈ −75 dB), a 40 Hz tone at −62 dBFS and pink noise
/// ≈ −60 dBFS RMS.
fn bus_signal(len: usize) -> Vec<f32> {
    use std::f64::consts::TAU;
    let pink = pink_noise(11, len);
    (0..len)
        .map(|i| {
            let t = i as f64 / f64::from(RATE);
            let sub_db = -74.0 + 10.0 * (TAU * 0.3 * t).sin();
            let sub = 10f64.powf(sub_db / 20.0) * (TAU * 7.0 * t).sin();
            let low = 10f64.powf(-62.0 / 20.0) * (TAU * 40.0 * t).sin();
            (sub + low) as f32 + 0.01 * pink[i]
        })
        .collect()
}

/// The audio thread with a flat EQ: each `process` taps the same stereo block before and after.
struct Audio {
    taps: AnalyzerTaps,
    signal: Vec<f32>,
    pos: usize,
}

impl Audio {
    fn process(&mut self) {
        let end = (self.pos + BLOCK).min(self.signal.len());
        let mut left = self.signal[self.pos..end].to_vec();
        let mut right = left.clone();
        self.taps.push_pre(&[&mut left[..], &mut right[..]]);
        self.taps.push_post(&[&mut left[..], &mut right[..]]);
        self.pos = end;
    }
}

/// A ring as the UI drains it; draining the pre ring lets the audio thread run one block (it
/// keeps running while the UI works on the pre spectrum).
struct Racing {
    ring: RingSource,
    audio: Rc<RefCell<Audio>>,
    post: bool,
}

impl SampleSource for Racing {
    fn queued(&self) -> usize {
        self.ring.queued()
    }

    fn drain_at_most(&mut self, max: usize, sink: &mut dyn FnMut(&[f32])) -> usize {
        let n = self.ring.drain_at_most(max, sink);
        if !self.post {
            self.audio.borrow_mut().process();
        }
        n
    }
}

/// Both rings full, the UI drains the pre ring, the audio thread pushes a block, the UI drains
/// the post ring: the two drained streams are the same samples (the block went to neither
/// ring), and so is everything after.
#[test]
fn a_full_ring_drops_the_same_block_on_both_sides() {
    let (taps, mut rings) = AnalyzerTaps::new(RATE, BLOCK as u32, 2, PollSubNotifier::new());
    let capacity = taps.capacity();
    let len = capacity + 8 * BLOCK;
    let signal: Vec<f32> = (0..len).map(|i| i as f32).collect();
    let mut audio = Audio {
        taps,
        signal,
        pos: 0,
    };
    while audio.pos < capacity + BLOCK {
        audio.process();
    }
    let (mut pre, mut post) = (Vec::new(), Vec::new());
    for _ in 0..4 {
        rings.pre.drain(&mut |s| pre.extend_from_slice(s));
        audio.process();
        rings.post.drain(&mut |s| post.extend_from_slice(s));
    }
    rings.pre.drain(&mut |s| pre.extend_from_slice(s));
    rings.post.drain(&mut |s| post.extend_from_slice(s));
    assert!(pre == post, "pre and post streams differ");
    assert_eq!(
        pre.len(),
        capacity + 3 * BLOCK,
        "the block pushed into full rings is dropped"
    );
}

/// The product path: the taps' rings, filled before the editor opens, drained by the analyzer
/// view while the audio thread keeps pushing between the two drains. With a flat EQ the pre and
/// post bins are bit-identical after every tick (High, 48 kHz).
#[test]
fn identical_taps_give_identical_spectra_through_full_rings_and_races() {
    let (taps, rings) = AnalyzerTaps::new(RATE, BLOCK as u32, 2, PollSubNotifier::new());
    let seconds = 6.0;
    let audio = Rc::new(RefCell::new(Audio {
        taps,
        signal: bus_signal((seconds * RATE) as usize),
        pos: 0,
    }));
    // Playback runs for half a second before the editor opens: both rings fill up and drop.
    while audio.borrow().pos < (0.5 * RATE) as usize {
        audio.borrow_mut().process();
    }
    assert!(
        audio.borrow().taps.dropped_samples() > 0,
        "the rings overflowed"
    );
    let racing = |ring, post| Racing {
        ring,
        audio: Rc::clone(&audio),
        post,
    };
    let mut view = AnalyzerView::new(
        racing(rings.pre, false),
        racing(rings.post, true),
        Resolution::High,
        RATE,
        &Regions::PRODUCT,
    );
    let ticks = ((seconds - 0.6) / DT) as usize;
    let mut differing = 0usize;
    for k in 1..=ticks {
        let due = ((0.5 + k as f32 * DT) * RATE) as usize;
        while audio.borrow().pos < due {
            audio.borrow_mut().process();
        }
        view.tick(DT);
        let same =
            (view.pre_bins().iter().zip(view.post_bins())).all(|(a, b)| a.to_bits() == b.to_bits());
        differing += usize::from(!same);
    }
    assert!(view.frames_computed().0 > 120, "the spectra were computed");
    assert_eq!(
        differing, 0,
        "pre ≠ post after {differing} of {ticks} ticks"
    );
}
