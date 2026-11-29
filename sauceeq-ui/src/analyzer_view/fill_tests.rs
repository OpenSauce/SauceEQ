//! The flat-EQ fill (issue #4): with a flat EQ the post signal is the pre signal sample for sample, so
//! the two spectra must be identical and the Two-tone areas draw no added (and no cut) fill
//! anywhere — also for very low-level content under 12 Hz, where a bin sits near its tilted
//! silence floor (High at 48 kHz: bin 1 is 11.72 Hz, floor −104 − 4.5·log2(0.01172) ≈ −75.1 dB).
//!
//! The rings are filled by the audio thread while the UI drains them, so a host block can land
//! between the UI's drain of the pre ring and its drain of the post ring. [`RaceHost`] models that
//! interleaving deterministically: every drain of the pre queue lets the "audio thread" push one
//! more block into both queues.

use std::cell::RefCell;
use std::rc::Rc;

use iced::Size;
use sauceeq_dsp::analyzer::Resolution;

use super::{AnalyzerView, SampleSource, pink_noise};
use crate::graph::draw::analyzer::{Columns, Part, Shape, Spectra, build};
use crate::graph::layout::{DisplayRange, FreqView, Layout};
use crate::regions::Regions;

const RATE: f32 = 48_000.0;
/// The host block, samples.
const BLOCK: usize = 512;
/// UI frame time, seconds: iced_baseview's poll interval.
const DT: f32 = 1.0 / 64.0;
/// Seconds of signal.
const SECONDS: f32 = 8.0;

/// Very low-level sub-bass under 12 Hz (a 7 Hz tone swept −84 … −64 dBFS at 0.3 Hz, so bin 1
/// crosses its silence floor), a 40 Hz tone at −62 dBFS and pink noise ≈ −60 dBFS RMS.
fn bus_signal(len: usize) -> Vec<f32> {
    use std::f64::consts::TAU;
    let pink = pink_noise(3, len);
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

/// The audio thread and the two rings: `push_block` writes the next block of `signal` into both
/// queues, as `push_pre` then `push_post` do in one `process` call.
struct RaceHost {
    signal: Vec<f32>,
    pos: usize,
    pre: Vec<f32>,
    post: Vec<f32>,
}

impl RaceHost {
    fn push_block(&mut self) {
        let end = (self.pos + BLOCK).min(self.signal.len());
        let (pre, post) = (&mut self.pre, &mut self.post);
        pre.extend_from_slice(&self.signal[self.pos..end]);
        post.extend_from_slice(&self.signal[self.pos..end]);
        self.pos = end;
    }
}

/// One ring of a [`RaceHost`]. Draining the pre ring lets the audio thread run one block.
struct RaceSource {
    host: Rc<RefCell<RaceHost>>,
    post: bool,
}

impl RaceSource {
    fn queue(host: &mut RaceHost, post: bool) -> &mut Vec<f32> {
        if post { &mut host.post } else { &mut host.pre }
    }
}

impl SampleSource for RaceSource {
    fn queued(&self) -> usize {
        let mut host = self.host.borrow_mut();
        Self::queue(&mut host, self.post).len()
    }

    fn drain_at_most(&mut self, max: usize, sink: &mut dyn FnMut(&[f32])) -> usize {
        let mut host = self.host.borrow_mut();
        let queue = Self::queue(&mut host, self.post);
        let n = queue.len().min(max);
        if n > 0 {
            sink(&queue[..n]);
            queue.drain(..n);
        }
        if !self.post {
            // The audio thread runs while the UI works on the pre spectrum.
            host.push_block();
        }
        n
    }
}

fn product_layout() -> Layout {
    let (w, h) = crate::window::PRODUCT_WINDOW;
    Layout::new(
        Size::new(w, h),
        &Regions::PRODUCT,
        DisplayRange::default(),
        FreqView::full(),
    )
}

/// Identical pre and post samples, drained while the audio thread keeps pushing: after every UI
/// tick the two spectra are bit-identical and the areas hold no added region (High, the default
/// resolution, at 48 kHz).
#[test]
fn identical_pre_and_post_draw_no_added_fill() {
    let signal = bus_signal((SECONDS * RATE) as usize);
    let host = Rc::new(RefCell::new(RaceHost {
        signal,
        pos: 0,
        pre: Vec::new(),
        post: Vec::new(),
    }));
    let source = |post| RaceSource {
        host: Rc::clone(&host),
        post,
    };
    let mut view = AnalyzerView::new(
        source(false),
        source(true),
        Resolution::High,
        RATE,
        &Regions::PRODUCT,
    );
    let layout = product_layout();
    let mut columns = Columns::default();
    let ticks = (SECONDS / DT) as usize - 2;
    let (mut differing, mut added_ticks) = (0usize, 0usize);
    let mut added_hz = (f64::INFINITY, 0.0f64);
    for k in 1..=ticks {
        // The audio thread catches up with the UI clock, a block at a time.
        let due = (k as f32 * DT * RATE) as usize;
        while host.borrow().pos < due {
            host.borrow_mut().push_block();
        }
        view.tick(DT);
        if view
            .pre_bins()
            .iter()
            .zip(view.post_bins())
            .any(|(a, b)| a.to_bits() != b.to_bits())
        {
            differing += 1;
        }
        let spectra = Spectra {
            pre: Some(view.pre_bins()),
            post: Some(view.post_bins()),
            sample_rate: RATE,
            tilt_db_per_oct: view.tilt_db_per_oct(),
            frame: k as u64,
        };
        let mut added = false;
        build(
            &layout,
            &spectra,
            &mut columns,
            Part::Areas,
            &mut |shape, pts| {
                if shape == Shape::Added {
                    added = true;
                    for p in pts {
                        let hz = layout.freq_of_x(f64::from(p.x));
                        added_hz = (added_hz.0.min(hz), added_hz.1.max(hz));
                    }
                }
            },
        );
        added_ticks += usize::from(added);
    }
    assert!(view.frames_computed().0 > 200, "the spectra were computed");
    assert_eq!(
        (differing, added_ticks),
        (0, 0),
        "{ticks} ticks: pre ≠ post on {differing}, an added fill on {added_ticks} \
         ({:.1} … {:.1} Hz)",
        added_hz.0,
        added_hz.1
    );
}

/// Whether the Two-tone areas of `view`'s current spectra hold an added region.
fn draws_added_fill<S: SampleSource>(
    view: &AnalyzerView<S>,
    layout: &Layout,
    columns: &mut Columns,
    frame: u64,
) -> bool {
    let spectra = Spectra {
        pre: Some(view.pre_bins()),
        post: Some(view.post_bins()),
        sample_rate: RATE,
        tilt_db_per_oct: view.tilt_db_per_oct(),
        frame,
    };
    let mut added = false;
    build(layout, &spectra, columns, Part::Areas, &mut |shape, _| {
        added |= shape == Shape::Added;
    });
    added
}

/// Review M1: in the host a UI tick can run between `push_pre` and `push_post` of one
/// `process` call, so the pre ring holds a block more than the post ring when the tick reads
/// the counts. Here every tick runs at that point. Both sides must hand over the same count (the
/// `min` of the two), so the streams stay in step: equal drained totals after every tick,
/// bit-identical bins and no added fill. Taking the pre count alone would hand pre a block the
/// post side only gets a tick later, for good.
#[test]
fn a_tick_between_push_pre_and_push_post_drains_the_same_count() {
    let signal = bus_signal((SECONDS * RATE) as usize);
    let (pre, post) = (super::SharedSource::new(), super::SharedSource::new());
    let mut view = AnalyzerView::new(
        pre.clone(),
        post.clone(),
        Resolution::High,
        RATE,
        &Regions::PRODUCT,
    );
    let layout = product_layout();
    let mut columns = Columns::default();
    let ticks = (SECONDS / DT) as usize - 2;
    let mut pos = 0usize;
    let (mut ahead, mut uneven, mut differing, mut added_ticks) = (0usize, 0usize, 0usize, 0usize);
    for k in 1..=ticks {
        // Whole `process` calls up to the UI clock …
        let due = (k as f32 * DT * RATE) as usize;
        while pos + BLOCK <= due {
            pre.push(&signal[pos..pos + BLOCK]);
            post.push(&signal[pos..pos + BLOCK]);
            pos += BLOCK;
        }
        // … then one more whose `push_pre` has run and whose `push_post` has not.
        let block = &signal[pos..pos + BLOCK];
        pre.push(block);
        // In step, pre holds exactly this block more than post when the tick starts.
        ahead += usize::from(pre.queued() == post.queued() + BLOCK);
        view.tick(DT);
        post.push(block);
        pos += BLOCK;

        let (drained_pre, drained_post) = view.drained_samples();
        uneven += usize::from(drained_pre != drained_post);
        differing += usize::from(
            view.pre_bins()
                .iter()
                .zip(view.post_bins())
                .any(|(a, b)| a.to_bits() != b.to_bits()),
        );
        added_ticks += usize::from(draws_added_fill(&view, &layout, &mut columns, k as u64));
    }
    assert!(view.frames_computed().0 > 200, "the spectra were computed");
    assert_eq!(
        (ahead, uneven, differing, added_ticks),
        (ticks, 0, 0, 0),
        "{ticks} ticks: pre a block ahead at the start of {ahead}, drained counts unequal on \
         {uneven}, pre ≠ post on {differing}, an added fill on {added_ticks}"
    );
}
