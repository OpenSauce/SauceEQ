//! Real-time safety of `Plugin::process` with the analyzer taps and the EQ
//! (the audio thread allocates, locks and blocks nowhere).
//!
//! How the allocation check is armed. `cargo test` builds `nice-plug`
//! with its `assert_process_allocs` feature (dev-dependency), which in
//! **debug** builds installs `nice_assert_no_alloc::AllocDisabler` as the
//! global allocator of every test binary in this crate. nice-plug only arms it
//! inside its own wrapper entry points, so every real-time section here is
//! wrapped in `nice_assert_no_alloc::assert_no_alloc` directly; a violation
//! (allocation **or** free) aborts the process, exactly as it would in a
//! debug plugin build. `control_debug_guard_aborts_on_allocation` proves the
//! guard is live by running itself as a child process that allocates inside
//! the guard and must die with SIGABRT.
//!
//! In **release** builds `nice-assert-no-alloc` is compiled with its default
//! `disable_release` feature (nice-plug enables it without
//! `default-features = false`, and cargo unifies features, so a
//! dev-dependency line cannot turn it off): `AllocDisabler` does not exist in
//! that build and `assert_no_alloc` is a pass-through. So this file installs
//! its own thread-local counting allocator there, counting allocations and
//! frees alike, and asserts that every real-time section's count is zero;
//! `control_release_counter_sees_box_and_free` is the in-process positive
//! control. Both profiles are therefore armed; the baseline for any change under `audio.rs` or
//! `process()` includes `cargo test --release -p sauceeq-plugin --test rt_safety -- --nocapture`.

use std::time::{Duration, Instant};

use nice_plug::context::process::SendEventError;
use nice_plug::prelude::*;
use sauceeq_dsp::analyzer::Resolution;
use sauceeq_dsp::units::q::q_to_normalized;
use sauceeq_plugin::SauceEq;
use sauceeq_plugin::audio::{AnalyzerTaps, NOTIFY_EVERY_SAMPLES, take_consumers, tap_capacity};
use sauceeq_ui::analyzer_view::{AnalyzerView, SampleSource};

/// Debug builds: nice-plug's `AllocDisabler` is the global allocator; the
/// guard is the crate's own, aborting on the first allocation or free.
#[cfg(debug_assertions)]
mod alloc_guard {
    pub const PROFILE: &str = "debug, nice_assert_no_alloc::AllocDisabler (abort on alloc/free)";

    pub fn assert_no_alloc<T>(f: impl FnOnce() -> T) -> T {
        nice_assert_no_alloc::assert_no_alloc(f)
    }
}

/// Release builds: a thread-local counter of allocations **and** frees as
/// the global allocator (nice-plug installs none without `debug_assertions`,
/// and `nice-assert-no-alloc` is compiled out there, see the module docs).
#[cfg(not(debug_assertions))]
mod alloc_guard {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    pub const PROFILE: &str = "release, test-local counting allocator (alloc + dealloc)";

    struct CountingAlloc;

    thread_local! {
        // Const-initialised `Cell<usize>`: a plain TLS slot, no allocation, no `Drop`.
        static CALLS: Cell<usize> = const { Cell::new(0) };
    }

    fn count() {
        let _ = CALLS.try_with(|c| c.set(c.get() + 1));
    }

    // `realloc` and `alloc_zeroed` keep their default implementations, which
    // route through `alloc`/`dealloc` below and are therefore counted too.
    unsafe impl GlobalAlloc for CountingAlloc {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            count();
            // SAFETY: forwards the same layout to the system allocator.
            unsafe { System.alloc(layout) }
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            count();
            // SAFETY: `ptr` came from `System.alloc` with this layout.
            unsafe { System.dealloc(ptr, layout) }
        }
    }

    #[global_allocator]
    static GLOBAL: CountingAlloc = CountingAlloc;

    /// Allocator calls (allocations + frees) on this thread so far.
    pub fn allocator_calls_on_this_thread() -> usize {
        CALLS.with(Cell::get)
    }

    /// Runs `f` and fails if it allocated or freed anything.
    pub fn assert_no_alloc<T>(f: impl FnOnce() -> T) -> T {
        let before = allocator_calls_on_this_thread();
        let result = f();
        let after = allocator_calls_on_this_thread();
        assert_eq!(
            after - before,
            0,
            "allocator called inside a real-time section"
        );
        result
    }
}

use alloc_guard::assert_no_alloc;

const SAMPLE_RATE: f32 = 48_000.0;
/// 64-sample buffers.
const BLOCK: usize = 64;
const SECONDS: usize = 10;
const CHANNELS: usize = 2;
/// 24 simultaneous bands.
const BANDS: usize = 24;

// --- nice-plug context stubs ------------------------------------------------

struct TestActivateContext;

impl ActivateContext<SauceEq> for TestActivateContext {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Standalone
    }
    fn execute(&self, _task: ()) {}
    fn set_latency_samples(&self, _samples: u32) {}
    fn set_current_voice_capacity(&self, _capacity: u32) {}
}

struct TestProcessContext {
    transport: Transport,
}

impl ProcessContext<SauceEq> for TestProcessContext {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Standalone
    }
    fn execute_background(&self, _task: ()) {}
    fn execute_gui(&self, _task: ()) {}
    fn transport(&self) -> &Transport {
        &self.transport
    }
    fn next_event(&mut self) -> Option<PluginNoteEvent<SauceEq>> {
        None
    }
    fn try_send_event(
        &mut self,
        _event: PluginNoteEvent<SauceEq>,
    ) -> Result<(), (PluginNoteEvent<SauceEq>, SendEventError)> {
        Ok(())
    }
    fn set_latency_samples(&self, _samples: u32) {}
    fn request_restart(&self) {}
    fn set_current_voice_capacity(&self, _capacity: u32) {}
}

fn stereo_layout() -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(CHANNELS as u32),
        main_output_channels: NonZeroU32::new(CHANNELS as u32),
        aux_input_ports: &[],
        aux_output_ports: &[],
        names: PortNames::const_default(),
    }
}

fn buffer_config(max_buffer_size: u32) -> BufferConfig {
    BufferConfig {
        sample_rate: SAMPLE_RATE,
        min_buffer_size: None,
        max_buffer_size,
        process_mode: ProcessMode::Realtime,
    }
}

fn activated() -> SauceEq {
    let mut plugin = SauceEq::starting_from(None);
    assert!(plugin.activate(
        &stereo_layout(),
        &buffer_config(BLOCK as u32),
        &mut TestActivateContext
    ));
    plugin.reset();
    plugin
}

/// A stereo `Buffer` over `real` (two BLOCK-sample channels).
fn stereo_buffer(real: &mut [Vec<f32>]) -> Buffer<'_> {
    let mut buffer = Buffer::default();
    // SAFETY: `real` outlives `buffer`, both slices are exactly BLOCK samples
    // long and are only reached through `buffer` from here on — the same
    // contract nice-plug's own wrappers uphold when they call `set_slices`.
    unsafe {
        buffer.set_slices(BLOCK, |slices| {
            let (left, right) = real.split_at_mut(1);
            *slices = vec![&mut left[0][..], &mut right[0][..]];
        });
    }
    buffer
}

// --- host parameters -----------------------------------------------------------

/// Parameter pointers by id, looked up once (`param_map` allocates). `set`
/// writes a plain value the way nice-plug's wrapper applies a host change
/// (nice-plug 0.4.2 `src/wrapper/clap/wrapper.rs:919`); call it between
/// blocks, outside the guard.
struct HostParams(Vec<(String, ParamPtr)>);

impl HostParams {
    fn of(plugin: &SauceEq) -> Self {
        let map = plugin.params().param_map();
        Self(map.into_iter().map(|(id, ptr, _)| (id, ptr)).collect())
    }

    fn set(&self, id: &str, plain: f32) {
        let (_, ptr) = self.0.iter().find(|(i, _)| i == id).expect(id);
        // SAFETY: `ptr` points into the plugin's `Arc<SauceEqParams>`, which
        // outlives `self` in every test; only the test thread touches it.
        unsafe {
            ptr._internal_set_normalized_value(ptr.preview_normalized(plain));
            ptr._internal_update_smoother(SAMPLE_RATE, false);
        }
    }

    /// All 24 slots used, 30 Hz … 12.5 kHz, ±3 dB. Shapes cycle all ten of
    /// the ten Shape indices 0–9 (Bell, Low Shelf, Low Cut, High Shelf,
    /// High Cut, Notch, Band Pass, Tilt Shelf, Even Tilt, All Pass; the last
    /// five designed later) at Slope index 9 (96 dB/oct), so cuts,
    /// shelves, Notch, Band Pass, All Pass and the Bell
    /// run 8-section cascades and Even Tilt its 6 steps. The three Bells are
    /// a 96 dB/oct boost (band 1), a 96 dB/oct cut (11) and a 30 dB/oct
    /// boost (21, Slope index 5: the half-order design); the Low Cut of band
    /// 13 runs 30 dB/oct (the first-order section). An earlier
    /// set had every Bell odd-numbered, so only the cut path ran.
    fn use_24_bands(&self) {
        for n in 1..=BANDS {
            let hz = 30.0 * 1.3f32.powi(n as i32 - 1);
            let boost = n % 2 == 0 || n == 1 || n == 21;
            let slope = if n == 13 || n == 21 { 5.0 } else { 9.0 };
            self.set(&format!("band_used_{n}"), 1.0);
            self.set(&format!("band_shape_{n}"), ((n - 1) % 10) as f32);
            self.set(&format!("band_slope_{n}"), slope);
            self.set(&format!("band_freq_{n}"), hz.log2());
            self.set(&format!("band_gain_{n}"), if boost { 3.0 } else { -3.0 });
        }
    }
}

/// Deterministic white noise at −12 dBFS, LCG driven.
struct Noise(u32);

impl Noise {
    fn fill(&mut self, slice: &mut [f32]) {
        for s in slice {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *s = ((self.0 >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * 0.25;
        }
    }
}

// --- tests --------------------------------------------------------------------

/// Depth for block `block` of an automation ramp: a 2 s sine between
/// 0 and 2 (the whole range), so every block carries a new value and every
/// gain band is re-sent and re-designed.
fn gain_scale_ramp(block: usize) -> f32 {
    1.0 + (std::f32::consts::TAU * block as f32 / 1500.0).sin()
}

/// No dropouts at 64-sample buffers: 10 s of audio at
/// 48 kHz in 64-sample blocks through `Plugin::process` with 24 used bands
/// (`HostParams::use_24_bands`), every block inside
/// `assert_no_alloc`; between blocks the UI side drains the rings (every 16
/// blocks ≈ 21 ms of audio) through the real `AnalyzerView` at Maximum
/// resolution, and at the end every sample must have arrived (nothing
/// dropped, nothing blocked). The drain runs on this same thread, so the
/// SPSC rings are exercised for capacity and ordering, not for concurrent
/// producer/consumer timing. Depth is automated on every block
/// ([`gain_scale_ramp`]) and Phase Invert toggles every second, so the
/// timing limits cover a moving Depth and invert toggles
/// (instant). Per-block timing is printed
/// for the report.
#[test]
fn process_10s_at_64_samples_under_assert_no_alloc() {
    stress_10s(false);
}

/// The Auto-Gain-on twin of
/// [`process_10s_at_64_samples_under_assert_no_alloc`]
/// (review condition C5): the same 24
/// bands, Depth moving every block (so the gain bands change every
/// block and the law is evaluated as often as the rate limit lets it, every
/// 4th block at R = 254) and Phase Invert toggling, with Auto Gain on. The
/// limits are the unchanged ones: average < budget / 10, p99 < budget / 2,
/// in debug and in release.
#[test]
fn process_10s_with_auto_gain_on_under_assert_no_alloc() {
    stress_10s(true);
}

/// The 10 s stress run, Auto Gain `auto_gain`.
fn stress_10s(auto_gain: bool) {
    let mut plugin = activated();
    let params = HostParams::of(&plugin);
    params.use_24_bands();
    params.set("auto_gain", f32::from(u8::from(auto_gain)));

    let consumers = take_consumers(plugin.analyzer_consumers()).expect("activate published them");
    assert!(
        take_consumers(plugin.analyzer_consumers()).is_none(),
        "consumers are taken exactly once"
    );
    assert_eq!(consumers.sample_rate, SAMPLE_RATE);
    let mut view = AnalyzerView::new(
        consumers.pre,
        consumers.post,
        Resolution::Maximum,
        consumers.sample_rate,
        &sauceeq_ui::regions::Regions::PRODUCT,
    );

    let mut real = vec![vec![0.0f32; BLOCK]; CHANNELS];
    let mut buffer = stereo_buffer(&mut real);
    let mut aux = AuxiliaryBuffers {
        inputs: &mut [],
        outputs: &mut [],
    };
    let mut context = TestProcessContext {
        transport: Transport::new(SAMPLE_RATE),
    };
    let mut noise = Noise(7);

    let blocks = SECONDS * SAMPLE_RATE as usize / BLOCK;
    // Per-block wall time, preallocated so recording it never allocates.
    let mut timings: Vec<Duration> = Vec::with_capacity(blocks);
    for block in 0..blocks {
        params.set("gain_scale", gain_scale_ramp(block));
        if block % 750 == 0 {
            params.set("phase_invert", f32::from(u8::from(block % 1500 == 0)));
        }
        for channel in buffer.as_slice().iter_mut() {
            noise.fill(channel);
        }
        let elapsed = assert_no_alloc(|| {
            let started = Instant::now();
            plugin.process(&mut buffer, &mut aux, &mut context);
            started.elapsed()
        });
        timings.push(elapsed);
        if block % 16 == 15 {
            view.tick(16.0 * BLOCK as f32 / SAMPLE_RATE);
        }
    }
    view.tick(0.0);

    let expected = (blocks * BLOCK) as u64;
    assert_eq!(
        view.drained_samples(),
        (expected, expected),
        "every sample reached the UI: nothing dropped"
    );
    let (pre_frames, post_frames) = view.frames_computed();
    assert_eq!(
        pre_frames,
        expected / sauceeq_dsp::analyzer::analysis_step_samples(SAMPLE_RATE) as u64
    );
    assert_eq!(pre_frames, post_frames);
    let budget = Duration::from_secs_f32(BLOCK as f32 / SAMPLE_RATE);
    let (max_index, max_block) = timings
        .iter()
        .copied()
        .enumerate()
        .max_by_key(|&(_, d)| d)
        .expect("blocks were processed");
    let total: Duration = timings.iter().sum();
    let mut sorted = timings.clone();
    sorted.sort_unstable();
    let percentile = |p: f64| sorted[((sorted.len() - 1) as f64 * p) as usize];
    let p50 = percentile(0.50);
    let p99 = percentile(0.99);
    let over_budget = timings.iter().filter(|&&d| d >= budget).count();
    eprintln!(
        "stress (Auto Gain {}): {blocks} blocks of {BLOCK} @ {SAMPLE_RATE} Hz, {BANDS} bands × \
         {CHANNELS} ch + taps (guard: {}): avg {:.1} us, p50 {:.1} us, p99 {:.1} us, max {:.1} us at block {max_index}, \
         {over_budget} block(s) at or over the {:.1} us budget",
        if auto_gain { "on" } else { "off" },
        alloc_guard::PROFILE,
        total.as_secs_f64() * 1e6 / blocks as f64,
        p50.as_secs_f64() * 1e6,
        p99.as_secs_f64() * 1e6,
        max_block.as_secs_f64() * 1e6,
        budget.as_secs_f64() * 1e6,
    );
    // A non-real-time test thread cannot prove scheduling, only cost: the
    // typical and the 99th-percentile block must sit far inside the budget.
    // The absolute maximum is reported, not asserted: the cause of an
    // occasional long block on an ordinary, preemptible thread (other tests
    // in this binary, other processes, frequency scaling) is not identified
    // by this test, and nothing here can tell it apart from a cost spike.
    // On a shared CI runner (`CI` set, as GitHub does) an unoptimised build ran at 0.108 of the
    // budget, so the margin there is a half; elsewhere it stays a tenth. The p99 margin is a
    // half, on CI the whole budget (GitHub's macOS runner: p99 at 0.60 of it).
    let ci = std::env::var_os("CI").is_some();
    let (margin, p99_margin): (u32, u32) = if ci { (2, 1) } else { (10, 2) };
    assert!(
        total / blocks as u32 * margin < budget,
        "average block cost {:?} is not under 1 / {margin} of the {budget:?} budget",
        total / blocks as u32
    );
    assert!(
        p99 * p99_margin < budget,
        "p99 block {p99:?} is not under 1 / {p99_margin} of the {budget:?} budget"
    );
}

/// Under host churn: 24 used bands; before every block the
/// host moves three bands (frequency, gain, Q) and Depth (all
/// gain bands re-sent), every 3rd block changes a band's shape (a topology
/// crossfade), every 5th toggles Phase Invert (instant) and every
/// [`CHURN_BYPASS_EVERY`] = 50th toggles Bypass on blocks 49, 99, 149 and 199
/// (each also an invert toggle): two full cycles of the 2400-sample (50 ms)
/// crossfade into Bypass, settled Bypass with the EQ idle (blocks
/// 87 – 98 and 187 – 198, asserted bit-exact dry, so the branch provably ran)
/// and the restart from rest (`processor.reset()`) under the fade back
/// (review condition 11). Output Level steps (the
/// ramp of N1 − d ≤ 7199 samples) at block 10 (−12 dB), 90 (+6 dB, mid-ramp, in settled Bypass), 99 (+36 dB,
/// d = 25, in the call that ends Bypass: retarget and settle), 130 (silence) and 170 (0 dB, mid-ramp, in the fade back).
/// [`CHURN_BLOCKS`] = 240 blocks of 64 samples, so the last fade back ends
/// inside the run; every `process` inside `assert_no_alloc`; the output stays
/// finite.
#[test]
fn all_24_bands_changing_every_block_under_assert_no_alloc() {
    churn(false);
}

/// The churn test with Auto Gain on and toggling every 7th block (review
/// conditions C1, C9): the law is evaluated on the audio
/// thread for this set (unlimited it reads about +798 dB, clamped to +30 dB,
/// C1), inside the guard, and the output stays finite.
#[test]
fn churn_with_auto_gain_on_and_toggling_under_assert_no_alloc() {
    churn(true);
}

/// Blocks of the churn run.
const CHURN_BLOCKS: usize = 240;
/// The churn run's Bypass toggle period in blocks: at least 40 (review
/// condition 11), so the 2400-sample crossfade (37.5 blocks) settles.
const CHURN_BYPASS_EVERY: usize = 50;
const _: () = assert!(CHURN_BYPASS_EVERY >= 40 && CHURN_BLOCKS >= 4 * CHURN_BYPASS_EVERY);

/// The churn run; with `auto_gain` Auto Gain starts on and toggles.
fn churn(auto_gain: bool) {
    let mut plugin = activated();
    let _consumers = take_consumers(plugin.analyzer_consumers()).expect("activate published them");
    let params = HostParams::of(&plugin);
    params.use_24_bands();
    let mut auto_gain_on = auto_gain;
    params.set("auto_gain", f32::from(u8::from(auto_gain_on)));
    let mut real = vec![vec![0.0f32; BLOCK]; CHANNELS];
    let mut buffer = stereo_buffer(&mut real);
    let mut aux = AuxiliaryBuffers {
        inputs: &mut [],
        outputs: &mut [],
    };
    let mut context = TestProcessContext {
        transport: Transport::new(SAMPLE_RATE),
    };
    let mut noise = Noise(11);
    // The block's input, kept to check settled Bypass (allocated here, once).
    let mut input = vec![vec![0.0f32; BLOCK]; CHANNELS];
    let mut bypass = false;
    let mut invert = false;
    let mut dry_blocks = 0;
    let started = Instant::now();
    for block in 0..CHURN_BLOCKS {
        let t = block as f32 / CHURN_BLOCKS as f32;
        let slot = |offset: usize| (block + offset) % BANDS + 1;
        params.set(
            &format!("band_freq_{}", slot(0)),
            (40.0 + 15_000.0 * t).log2(),
        );
        params.set(&format!("band_gain_{}", slot(7)), 12.0 * (6.0 * t).sin());
        params.set(&format!("band_q_{}", slot(13)), t);
        // A new value on every block, over the whole 0 … 2 range.
        params.set("gain_scale", 1.0 + (11.0 * t).sin());
        if block % 3 == 0 {
            params.set(&format!("band_shape_{}", slot(5)), (block % 10) as f32);
        }
        if block % 5 == 4 {
            invert = !invert;
            params.set("phase_invert", f32::from(u8::from(invert)));
        }
        if block % CHURN_BYPASS_EVERY == CHURN_BYPASS_EVERY - 1 {
            bypass = !bypass;
            params.set("bypass", f32::from(u8::from(bypass)));
        }
        let output_db = match block {
            10 => Some(-12.0),
            90 => Some(6.0),
            99 => Some(36.0),
            130 => Some(util::MINUS_INFINITY_DB),
            170 => Some(0.0),
            _ => None,
        };
        if let Some(db) = output_db {
            params.set("output_gain", db);
        }
        if auto_gain && block % 7 == 6 {
            auto_gain_on = !auto_gain_on;
            params.set("auto_gain", f32::from(u8::from(auto_gain_on)));
        }
        for (channel, kept) in buffer.as_slice().iter_mut().zip(input.iter_mut()) {
            noise.fill(channel);
            kept.copy_from_slice(channel);
        }
        assert_no_alloc(|| plugin.process(&mut buffer, &mut aux, &mut context));
        assert!(
            buffer
                .as_slice()
                .iter()
                .flat_map(|c| c.iter())
                .all(|s| s.is_finite()),
            "block {block}"
        );
        // Settled Bypass: the 2400-sample fade from blocks 49 and 149 has
        // ended (37.5 blocks), the EQ is idle and the input passes bit for bit.
        if (87..=98).contains(&block) || (187..=198).contains(&block) {
            for (channel, kept) in buffer.as_slice().iter().zip(&input) {
                let bits = |x: &[f32]| x.iter().map(|s| s.to_bits()).collect::<Vec<_>>();
                assert_eq!(bits(channel), bits(kept), "block {block}: settled Bypass");
            }
            dry_blocks += 1;
        }
    }
    assert_eq!(dry_blocks, 24, "two settled Bypass stretches");
    eprintln!(
        "churn (Auto Gain {}): {CHURN_BLOCKS} blocks of {BLOCK} in {:.1} us (guard: {})",
        if auto_gain { "toggling" } else { "off" },
        started.elapsed().as_secs_f64() * 1e6,
        alloc_guard::PROFILE
    );
}

/// Blocks of the dynamic run: 2 s.
const DYNAMIC_BLOCKS: usize = 1500;

/// 24 used bands, all dynamic (#49), every `process` inside `assert_no_alloc`: the dynamics
/// sync and the publication of every band's live values run on the audio thread without
/// allocating. Odd bands manual (threshold −40 dBFS), even bands Auto; ranges ±12 dB. The noise
/// is gated on and off every 20 blocks so moves attack and release; Depth and one slot's Range
/// change every block; one slot's Dynamic toggles every 10th block (the release path, then the
/// fade back in); a Bypass round trip settles in between (every band published `None`). The
/// output stays finite; outside the guard the published values are read as the editor reads
/// them. The timing limits for this load are #49's second part, not this run's.
#[test]
fn all_24_bands_dynamic_under_assert_no_alloc() {
    let mut plugin = activated();
    let _consumers = take_consumers(plugin.analyzer_consumers()).expect("activate published them");
    let live = plugin.dynamics_live();
    let params = HostParams::of(&plugin);
    params.use_24_bands();
    for n in 1..=BANDS {
        params.set(&format!("band_dyn_{n}"), 1.0);
        params.set(&format!("band_auto_{n}"), f32::from(u8::from(n % 2 == 0)));
        params.set(&format!("band_threshold_{n}"), -40.0);
        params.set(
            &format!("band_range_{n}"),
            if n % 3 == 0 { 12.0 } else { -12.0 },
        );
        params.set(&format!("band_attack_{n}"), (n * 4) as f32);
        params.set(&format!("band_release_{n}"), 100.0 - (n * 4) as f32);
    }
    let mut real = vec![vec![0.0f32; BLOCK]; CHANNELS];
    let mut buffer = stereo_buffer(&mut real);
    let mut aux = AuxiliaryBuffers {
        inputs: &mut [],
        outputs: &mut [],
    };
    let mut context = TestProcessContext {
        transport: Transport::new(SAMPLE_RATE),
    };
    let mut noise = Noise(23);
    let (mut reported, mut bypassed_none) = (0, 0);
    for block in 0..DYNAMIC_BLOCKS {
        let t = block as f32 / DYNAMIC_BLOCKS as f32;
        params.set("gain_scale", 1.0 + (7.0 * t).sin());
        params.set(
            &format!("band_range_{}", block % BANDS + 1),
            30.0 * (5.0 * t).sin(),
        );
        if block % 10 == 9 {
            let n = (block / 10) % BANDS + 1;
            params.set(
                &format!("band_dyn_{n}"),
                f32::from(u8::from(block % 20 == 9)),
            );
        }
        match block {
            600 => params.set("bypass", 1.0),
            700 => params.set("bypass", 0.0),
            _ => {}
        }
        for channel in buffer.as_slice().iter_mut() {
            if (block / 20) % 2 == 0 {
                noise.fill(channel);
            } else {
                channel.fill(0.0);
            }
        }
        assert_no_alloc(|| plugin.process(&mut buffer, &mut aux, &mut context));
        assert!(
            buffer
                .as_slice()
                .iter()
                .flat_map(|c| c.iter())
                .all(|s| s.is_finite()),
            "block {block}"
        );
        let some = (0..BANDS).filter(|&i| live.read(i).is_some()).count();
        reported += usize::from(some > 0);
        // Settled Bypass: the 2400-sample fade from block 600 has ended (37.5 blocks).
        if (640..700).contains(&block) {
            assert_eq!(some, 0, "block {block}: settled Bypass publishes nothing");
            bypassed_none += 1;
        }
    }
    assert_eq!(bypassed_none, 60);
    assert!(
        reported > DYNAMIC_BLOCKS - 100,
        "{reported} blocks reported"
    );
}

// --- 24 moving dynamic bands against the real-time limits (#49) ----------------------------

/// The engine's re-design ticks per 64-sample block: one every `REDESIGN_STRIDE` (2) chunks of
/// `CHUNK` (16) samples.
const TICKS_PER_BLOCK: u64 = (BLOCK / 32) as u64;
/// Every band re-designs on every tick: the per-block count of a band set that never rests
/// (the skip lets a band rest between ticks, so no case asserts it as a floor).
const REDESIGNS_MIN: u64 = BANDS as u64 * TICKS_PER_BLOCK;
/// Every tick of every band designs twice (the onset bound designed the move once more at a
/// smaller step): the per-block ceiling.
const REDESIGNS_MAX: u64 = 2 * REDESIGNS_MIN;
const _: () = assert!(REDESIGNS_MIN == 48 && REDESIGNS_MAX == 96);

/// One timed case: per-block wall time and re-design count over [`SECONDS`] s.
struct DynamicRun {
    times: Vec<Duration>,
    redesigns: Vec<u64>,
}

/// `tones` sine tones, tone `k` at `hz[k]` with amplitude `amp(k, t)` (t in seconds), summed
/// into both channels of one block starting at sample `from`. Phases run from sample 0.
fn tones(buffer: &mut Buffer, from: usize, hz: &[f64], amp: impl Fn(usize, f64) -> f64) {
    let fs = f64::from(SAMPLE_RATE);
    let [left, right] = buffer.as_slice() else {
        panic!("stereo");
    };
    for (j, (l, r)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
        let n = (from + j) as f64;
        let t = n / fs;
        let x: f64 = hz
            .iter()
            .enumerate()
            .map(|(k, &f)| amp(k, t) * (std::f64::consts::TAU * f * t).sin())
            .sum();
        *l = x as f32;
        *r = x as f32;
    }
}

/// [`SECONDS`] s of `signal` through `Plugin::process` ([`timed_dynamic_run_for`]).
fn timed_dynamic_run(plugin: &mut SauceEq, signal: impl Fn(&mut Buffer, usize)) -> DynamicRun {
    timed_blocks(plugin, SECONDS * SAMPLE_RATE as usize / BLOCK, signal)
}

/// `blocks` blocks of `signal`: each block's re-design count.
fn timed_dynamic_run_for(
    plugin: &mut SauceEq,
    blocks: usize,
    signal: impl Fn(&mut Buffer, usize),
) -> Vec<u64> {
    timed_blocks(plugin, blocks, signal).redesigns
}

/// Runs `blocks` blocks of `signal` (given the block's buffer and its first sample's index)
/// through `Plugin::process`, every call inside `assert_no_alloc`, recording each block's time
/// and the engine's re-design count delta; the output stays finite.
fn timed_blocks(
    plugin: &mut SauceEq,
    blocks: usize,
    signal: impl Fn(&mut Buffer, usize),
) -> DynamicRun {
    let mut real = vec![vec![0.0f32; BLOCK]; CHANNELS];
    let mut buffer = stereo_buffer(&mut real);
    let mut aux = AuxiliaryBuffers {
        inputs: &mut [],
        outputs: &mut [],
    };
    let mut context = TestProcessContext {
        transport: Transport::new(SAMPLE_RATE),
    };
    let mut times = Vec::with_capacity(blocks);
    let mut redesigns = Vec::with_capacity(blocks);
    for block in 0..blocks {
        signal(&mut buffer, block * BLOCK);
        let before = plugin.redesigns();
        let elapsed = assert_no_alloc(|| {
            let started = Instant::now();
            plugin.process(&mut buffer, &mut aux, &mut context);
            started.elapsed()
        });
        times.push(elapsed);
        redesigns.push(plugin.redesigns().wrapping_sub(before));
        assert!(
            buffer
                .as_slice()
                .iter()
                .flat_map(|c| c.iter())
                .all(|s| s.is_finite()),
            "block {block}"
        );
    }
    DynamicRun { times, redesigns }
}

impl DynamicRun {
    /// Prints the times and the count distribution after `warmup` blocks, asserts no block
    /// after it re-designs more than [`REDESIGNS_MAX`] times, and the time limits: a release
    /// build off CI average < budget / 10, p99 < budget / 2 (on CI the stress run's margins); a
    /// debug build reports its times only. Returns the counts after the warm-up.
    fn check(&self, name: &str, warmup: usize) -> &[u64] {
        let budget = Duration::from_secs_f32(BLOCK as f32 / SAMPLE_RATE);
        let blocks = self.times.len();
        let total: Duration = self.times.iter().sum();
        let mut sorted = self.times.clone();
        sorted.sort_unstable();
        let p99 = sorted[((sorted.len() - 1) as f64 * 0.99) as usize];
        let max = sorted[sorted.len() - 1];
        let avg = total / blocks as u32;
        let counted = self
            .redesigns
            .get(warmup..)
            .expect("warm-up inside the run");
        let lo = counted.iter().copied().min().expect("blocks");
        let hi = counted.iter().copied().max().expect("blocks");
        let mean = counted.iter().sum::<u64>() as f64 / counted.len() as f64;
        let at_max = counted.iter().filter(|&&n| n == REDESIGNS_MAX).count();
        let at_min = counted.iter().filter(|&&n| n == REDESIGNS_MIN).count();
        let mut deciles = counted.to_vec();
        deciles.sort_unstable();
        let dec: Vec<u64> = (0..=10)
            .map(|d| deciles[(deciles.len() - 1) * d / 10])
            .collect();
        eprintln!(
            "{name} ({}): {blocks} blocks of {BLOCK} @ {SAMPLE_RATE} Hz, {BANDS} dynamic bands: \
             avg {:.1} us, p99 {:.1} us, max {:.1} us (budget {:.1} us); re-designs per block \
             after {warmup} warm-up blocks: min {lo}, max {hi}, mean {mean:.2}, deciles {dec:?}, \
             {at_min} blocks at {REDESIGNS_MIN}, {at_max} at {REDESIGNS_MAX}, first blocks {:?}",
            alloc_guard::PROFILE,
            avg.as_secs_f64() * 1e6,
            p99.as_secs_f64() * 1e6,
            max.as_secs_f64() * 1e6,
            budget.as_secs_f64() * 1e6,
            &self.redesigns[..warmup.min(blocks)],
        );
        for (i, &n) in counted.iter().enumerate() {
            assert!(
                n <= REDESIGNS_MAX,
                "{name}: block {}: {n} re-designs",
                i + warmup
            );
        }
        if cfg!(not(debug_assertions)) {
            let ci = std::env::var_os("CI").is_some();
            let (margin, p99_margin): (u32, u32) = if ci { (2, 1) } else { (10, 2) };
            assert!(
                avg * margin < budget,
                "{name}: average block {avg:?} is not under 1 / {margin} of the {budget:?} budget"
            );
            assert!(
                p99 * p99_margin < budget,
                "{name}: p99 block {p99:?} is not under 1 / {p99_margin} of the {budget:?} budget"
            );
        }
        counted
    }
}

/// The gain shapes Case I cycles: Bell, Low Shelf, High Shelf, Tilt Shelf, Even Tilt.
const GAIN_SHAPES: [f32; 5] = [0.0, 1.0, 3.0, 7.0, 8.0];
/// Blocks before the count is asserted: the 10 ms fade-in from Off (7.5 blocks) and the first
/// attack.
const DYNAMIC_WARMUP: usize = 40;

/// Case I's mean re-designs per block after the warm-up lies in this range (measured 2.29;
/// 3.08 with stride 1, 96.30 without the skip): the skip leaves a slowly moving band
/// un-designed for ticks at a time, and a block may design nothing at all (measured min 0).
const CASE_I_MEAN: std::ops::Range<f64> = 1.5..2.75;

/// Case I (#49): 24 bands of gain shapes only ([`GAIN_SHAPES`] in turn) at 96 dB/oct,
/// 30 Hz … 12.5 kHz (×1.3), ±3 dB, all Dynamic with Free detectors, odd bands on a manual
/// threshold of −35 dBFS with Range −30 dB, even bands on Auto with Range +30 dB, attack and
/// release 100 %. Band n's Free detector hears 0.95 … 1.06 × 1 kHz · 1.12^(n−1), and the input is
/// one tone per band at that frequency: on the manual bands rising from −42 to −18 dBFS over the
/// 10 s, on the Auto bands falling from −18 to −42 dBFS, so every detector's level keeps
/// changing inside the law's 1:1 region (the Auto threshold's estimate falls slower than the
/// level) and no move settles. The detectors sit at 1 kHz and up because a detector's hold is a
/// period of its lowest frequency: below a few hundred Hz a held level lets a move settle for
/// whole blocks. After the warm-up no block re-designs more than 96 times (measured max 48,
/// deciles 0 0 0 1 1 1 2 2 3 5 48) and the mean is [`CASE_I_MEAN`]'s: with the skip on there is
/// no per-block floor.
/// Times: see [`DynamicRun::check`].
#[test]
fn case_i_24_moving_dynamic_bands_fit_the_budget() {
    let mut plugin = activated();
    let _consumers = take_consumers(plugin.analyzer_consumers()).expect("activate published them");
    let params = HostParams::of(&plugin);
    let mut hz = [0.0f64; BANDS];
    for n in 1..=BANDS {
        let f = 30.0 * 1.3f64.powi(n as i32 - 1);
        let det = 1000.0 * 1.12f64.powi(n as i32 - 1);
        hz[n - 1] = det;
        params.set(&format!("band_used_{n}"), 1.0);
        params.set(&format!("band_shape_{n}"), GAIN_SHAPES[(n - 1) % 5]);
        params.set(&format!("band_slope_{n}"), 9.0);
        params.set(&format!("band_freq_{n}"), (f as f32).log2());
        params.set(
            &format!("band_gain_{n}"),
            if n % 2 == 0 { 3.0 } else { -3.0 },
        );
        params.set(&format!("band_dyn_{n}"), 1.0);
        params.set(&format!("band_auto_{n}"), f32::from(u8::from(n % 2 == 0)));
        params.set(&format!("band_threshold_{n}"), -35.0);
        params.set(
            &format!("band_range_{n}"),
            if n % 2 == 0 { 30.0 } else { -30.0 },
        );
        params.set(&format!("band_det_free_{n}"), 1.0);
        params.set(&format!("band_det_low_{n}"), (det * 0.95).log2() as f32);
        params.set(&format!("band_det_high_{n}"), (det * 1.06).log2() as f32);
        params.set(&format!("band_attack_{n}"), 100.0);
        params.set(&format!("band_release_{n}"), 100.0);
    }
    let run = timed_dynamic_run(&mut plugin, |buffer, from| {
        tones(buffer, from, &hz, |k, t| {
            let ramp = t / SECONDS as f64;
            let db = if k % 2 == 0 {
                -42.0 + 24.0 * ramp
            } else {
                -18.0 - 24.0 * ramp
            };
            10f64.powf(db / 20.0)
        });
    });
    let counted = run.check("Case I", DYNAMIC_WARMUP);
    let mean = counted.iter().sum::<u64>() as f64 / counted.len() as f64;
    assert!(CASE_I_MEAN.contains(&mean), "Case I: mean {mean:.2}");
}

/// Case II (the worst: the onset bound limiting the attack): 24 Bells at 96 dB/oct,
/// 12 Hz … 70 Hz (×1.08), Q 10 … 38 (×1.06), all boosting (+3 dB, Range +30 dB), attack 0 %,
/// release 50 %, manual threshold −57 dBFS, on their own detectors. The input is one tone per
/// band at its frequency, its level swinging between −51 and −33 dBFS on a 0.7 Hz sine (a
/// different phase per band). A boost that grows slows its own design's poles, so while a
/// band's move grows the onset bound designs each tick twice, and these slow designs keep the
/// designed move trailing by more than the skip on most ticks. After the warm-up every block
/// re-designs at least [`CASE_II_FLOOR`] times, at most twice per band and tick (≤ 96); the
/// ceiling is reached in more than a fifth of the blocks and the mean is above 75 (measured
/// 2078 of 7460, mean 78.47; without the fallbacks 2083 at 192, mean 159.93).
/// Times: see [`DynamicRun::check`].
#[test]
fn case_ii_24_bounded_boosts_fit_the_budget() {
    let mut plugin = activated();
    let _consumers = take_consumers(plugin.analyzer_consumers()).expect("activate published them");
    let params = HostParams::of(&plugin);
    let mut hz = [0.0f64; BANDS];
    for n in 1..=BANDS {
        let f = 12.0 * 1.08f64.powi(n as i32 - 1);
        hz[n - 1] = f;
        let q = 10.0 * 1.06f64.powi(n as i32 - 1);
        params.set(&format!("band_used_{n}"), 1.0);
        params.set(&format!("band_shape_{n}"), 0.0);
        params.set(&format!("band_slope_{n}"), 9.0);
        params.set(&format!("band_freq_{n}"), (f as f32).log2());
        params.set(&format!("band_q_{n}"), q_to_normalized(q) as f32);
        params.set(&format!("band_gain_{n}"), 3.0);
        params.set(&format!("band_dyn_{n}"), 1.0);
        params.set(&format!("band_auto_{n}"), 0.0);
        params.set(&format!("band_threshold_{n}"), -57.0);
        params.set(&format!("band_range_{n}"), 30.0);
        params.set(&format!("band_attack_{n}"), 0.0);
        params.set(&format!("band_release_{n}"), 50.0);
    }
    let run = timed_dynamic_run(&mut plugin, |buffer, from| {
        tones(buffer, from, &hz, |k, t| {
            let db = -42.0 + 9.0 * (std::f64::consts::TAU * (0.7 * t + k as f64 / 5.0)).sin();
            10f64.powf(db / 20.0)
        });
    });
    let counted = run.check("Case II", DYNAMIC_WARMUP);
    for (i, &n) in counted.iter().enumerate() {
        assert!(
            n >= CASE_II_FLOOR,
            "Case II: block {}: {n} re-designs",
            i + DYNAMIC_WARMUP
        );
    }
    let at_max = counted.iter().filter(|&&n| n == REDESIGNS_MAX).count();
    let total: u64 = counted.iter().sum();
    assert!(
        at_max * 5 > counted.len(),
        "Case II: {at_max} of {} blocks at the ceiling",
        counted.len()
    );
    assert!(
        total > 75 * counted.len() as u64,
        "Case II: mean {} re-designs per block",
        total as f64 / counted.len() as f64
    );
}

/// Case II's per-block floor as measured (min 44; 89 with stride 1, 100 without the skip): the
/// skip lets a band that came within 0.05 dB of its move rest a tick.
const CASE_II_FLOOR: u64 = 44;

/// The re-design counter itself: a static instance (24 Bells, no Dynamic) designs nothing per
/// block once settled; one dynamic Bell boosting at 12 Hz, Q 10, 96 dB/oct, attack 0 %, under
/// a steady tone far over its threshold, re-designs twice per tick while the onset bound
/// limits its attack: after Dynamic turns on (the band was already on, so nothing fades in),
/// blocks 0 and 1 design nothing (no level yet, then a first move under the skip's 0.05 dB)
/// and blocks 2 – 101 exactly 4 each: two re-design ticks (stride 2) of two designs
/// (measured; without the fallbacks block 1 counted 4 and the others 8).
#[test]
fn the_redesign_counter_counts_both_designs_of_a_bounded_tick() {
    let mut plugin = activated();
    let _consumers = take_consumers(plugin.analyzer_consumers()).expect("activate published them");
    let params = HostParams::of(&plugin);
    for n in 1..=BANDS {
        params.set(&format!("band_used_{n}"), 1.0);
        params.set(&format!("band_shape_{n}"), 0.0);
        params.set(&format!("band_slope_{n}"), 9.0);
        params.set(&format!("band_freq_{n}"), (100.0f32 * n as f32).log2());
        params.set(&format!("band_gain_{n}"), 3.0);
    }
    params.set("band_freq_1", 12.0f32.log2());
    params.set("band_q_1", q_to_normalized(10.0) as f32);
    let still = timed_dynamic_run_for(&mut plugin, 100, |buffer, from| {
        tones(buffer, from, &[12.0], |_, _| 0.1);
    });
    assert!(still.iter().all(|&n| n == 0), "{still:?}");
    params.set("band_dyn_1", 1.0);
    params.set("band_auto_1", 0.0);
    params.set("band_threshold_1", -60.0);
    params.set("band_range_1", 30.0);
    params.set("band_attack_1", 0.0);
    let moving = timed_dynamic_run_for(&mut plugin, 300, |buffer, from| {
        tones(buffer, from, &[12.0], |_, _| 0.1);
    });
    assert_eq!(moving[..2], [0, 0], "{moving:?}");
    assert!(
        moving[2..102].iter().all(|&n| n == 4),
        "{:?}",
        &moving[..102]
    );
}

/// Solo on, slot changes (one inside the previous
/// switch's fade), a soloed slot turned unused and back, Solo off, all with
/// 24 used bands and every `process` inside `assert_no_alloc`: starting the
/// solo path at rest, re-targeting it and the crossfades design filters on
/// the audio thread without allocating. The output stays finite.
#[test]
fn solo_changes_under_assert_no_alloc() {
    let mut plugin = activated();
    let _consumers = take_consumers(plugin.analyzer_consumers()).expect("activate published them");
    let params = HostParams::of(&plugin);
    params.use_24_bands();
    let mut real = vec![vec![0.0f32; BLOCK]; CHANNELS];
    let mut buffer = stereo_buffer(&mut real);
    let mut aux = AuxiliaryBuffers {
        inputs: &mut [],
        outputs: &mut [],
    };
    let mut context = TestProcessContext {
        transport: Transport::new(SAMPLE_RATE),
    };
    let mut noise = Noise(13);
    // (block, solo value): 0 = none, n = band n.
    let changes = [
        (10, 1),
        (40, 5),
        (43, 13),
        (80, 3),
        (120, 0),
        (130, 24),
        (170, 0),
    ];
    for block in 0..200usize {
        if let Some(&(_, solo)) = changes.iter().find(|(b, _)| *b == block) {
            plugin
                .solo()
                .store(solo, std::sync::atomic::Ordering::Relaxed);
        }
        match block {
            90 => params.set("band_used_3", 0.0),
            100 => params.set("band_used_3", 1.0),
            140 => params.set("band_freq_24", 5000f32.log2()),
            _ => {}
        }
        for channel in buffer.as_slice().iter_mut() {
            noise.fill(channel);
        }
        assert_no_alloc(|| plugin.process(&mut buffer, &mut aux, &mut context));
        assert!(
            buffer
                .as_slice()
                .iter()
                .flat_map(|c| c.iter())
                .all(|s| s.is_finite()),
            "block {block}"
        );
    }
}

/// The ring drops when full: with no consumer draining, pushing more than
/// the capacity neither blocks nor allocates; the surplus is counted and the
/// consumer later finds exactly `capacity` samples (the oldest ones).
#[test]
fn full_ring_drops_samples_instead_of_blocking() {
    let notifier = nice_plug_iced::iced::PollSubNotifier::new();
    let (mut taps, mut consumers) =
        AnalyzerTaps::new(SAMPLE_RATE, BLOCK as u32, CHANNELS, notifier);
    let capacity = taps.capacity();
    assert_eq!(capacity, tap_capacity(BLOCK as u32, CHANNELS, SAMPLE_RATE));
    assert!(capacity >= 4 * BLOCK * CHANNELS, "spec lower bound");

    let mut left = vec![0.0f32; BLOCK];
    let mut right = vec![0.0f32; BLOCK];
    let blocks = capacity / BLOCK + 3;
    let started = Instant::now();
    assert_no_alloc(|| {
        for block in 0..blocks {
            for (i, (l, r)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
                // Mono sum encodes the block index so order can be checked.
                *l = block as f32;
                *r = block as f32 + 2.0 * i as f32;
            }
            taps.push_pre(&[&mut left[..], &mut right[..]]);
            taps.push_post(&[&mut left[..], &mut right[..]]);
        }
    });
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_millis(50),
        "did not block: {elapsed:?}"
    );

    let pushed = blocks * BLOCK;
    assert_eq!(
        taps.dropped_samples(),
        2 * (pushed - capacity) as u64,
        "both rings dropped the overflow"
    );

    let mut received = Vec::new();
    let drained = consumers.pre.drain(&mut |s| received.extend_from_slice(s));
    assert_eq!(drained, capacity);
    assert_eq!(received.len(), capacity);
    assert_eq!(received[0], 0.0, "oldest sample first (block 0, i = 0)");
    assert_eq!(received[1], 1.0, "mono sum (0 + 2)/2 of block 0, i = 1");
    // Mono sum of (block, block + 2i) is block + i: the newest kept sample
    // is sample `(capacity − 1) % BLOCK` of block `(capacity − 1) / BLOCK`.
    let last = capacity - 1;
    assert_eq!(
        received[last],
        (last / BLOCK + last % BLOCK) as f32,
        "newest kept sample is the last one that fit, in order"
    );
    assert_eq!(consumers.post.drain(&mut |_| {}), capacity);
    assert_eq!(consumers.pre.drain(&mut |_| {}), 0, "empty now");
}

/// Global bypass disables the analyzer: nothing is pushed
/// and the UI is not notified while bypassed; samples flow again after.
#[test]
fn bypass_pushes_nothing() {
    let notifier = nice_plug_iced::iced::PollSubNotifier::new();
    let (mut taps, mut consumers) =
        AnalyzerTaps::new(SAMPLE_RATE, BLOCK as u32, CHANNELS, notifier);
    let mut left = vec![0.5f32; NOTIFY_EVERY_SAMPLES];
    let mut right = vec![0.5f32; NOTIFY_EVERY_SAMPLES];

    taps.set_bypass(true);
    assert!(taps.is_bypassed());
    taps.push_pre(&[&mut left[..], &mut right[..]]);
    taps.push_post(&[&mut left[..], &mut right[..]]);
    assert_eq!(consumers.pre.queued(), 0);
    assert_eq!(consumers.post.queued(), 0);
    assert_eq!(
        taps.dropped_samples(),
        0,
        "bypassed samples are not 'dropped', they are not tapped"
    );

    taps.set_bypass(false);
    taps.push_pre(&[&mut left[..], &mut right[..]]);
    taps.push_post(&[&mut left[..], &mut right[..]]);
    assert_eq!(consumers.pre.queued(), NOTIFY_EVERY_SAMPLES);
    assert_eq!(consumers.post.queued(), NOTIFY_EVERY_SAMPLES);
    let mut sum = 0.0;
    consumers.pre.drain(&mut |s| sum += s.iter().sum::<f32>());
    assert!(
        (sum - 0.5 * NOTIFY_EVERY_SAMPLES as f32).abs() < 1e-3,
        "mono sum of 0.5/0.5"
    );
}

#[test]
fn mono_sum_is_the_channel_mean_and_ignores_length_mismatch() {
    let notifier = nice_plug_iced::iced::PollSubNotifier::new();
    let (mut taps, mut consumers) = AnalyzerTaps::new(SAMPLE_RATE, 16, CHANNELS, notifier);
    let mut left = [1.0f32, -1.0, 0.5, 0.0];
    let mut right = [0.0f32, -1.0, 0.5];
    taps.push_pre(&[&mut left[..], &mut right[..]]);
    let mut got = Vec::new();
    consumers.pre.drain(&mut |s| got.extend_from_slice(s));
    assert_eq!(got, [0.5, -1.0, 0.5], "shortest channel bounds the count");
    let mut empty: [f32; 0] = [];
    taps.push_pre(&[&mut empty[..]]);
    taps.push_pre(&[]);
    assert_eq!(consumers.pre.queued(), 0);
}

/// Positive control, release: the counting allocator is the global allocator,
/// it counts a `Box` and its free, and `assert_no_alloc` fails on either.
#[cfg(not(debug_assertions))]
#[test]
fn control_release_counter_sees_box_and_free() {
    use alloc_guard::allocator_calls_on_this_thread;

    let before = allocator_calls_on_this_thread();
    let boxed = Box::new(std::hint::black_box(42u64));
    let after_alloc = allocator_calls_on_this_thread();
    assert!(
        after_alloc > before,
        "the counting allocator is not the global allocator"
    );
    drop(boxed);
    let after_free = allocator_calls_on_this_thread();
    assert!(after_free > after_alloc, "the free was not counted");

    let allocating = std::panic::catch_unwind(|| {
        assert_no_alloc(|| std::mem::forget(Box::new(std::hint::black_box(7u8))))
    });
    assert!(
        allocating.is_err(),
        "assert_no_alloc must fail on an allocation"
    );
    let freeing = std::panic::catch_unwind(|| {
        let boxed = Box::new(std::hint::black_box(9u8));
        assert_no_alloc(move || drop(boxed));
    });
    assert!(freeing.is_err(), "assert_no_alloc must fail on a free");
}

/// Set in the environment of the child process spawned by
/// [`control_debug_guard_aborts_on_allocation`].
const CHILD_ENV: &str = "SAUCEEQ_RT_SAFETY_CHILD";

/// Positive control, debug: nice-plug's `AllocDisabler` is the global
/// allocator of this binary and an allocation inside `assert_no_alloc` aborts
/// the process. An abort cannot be caught in-process, so the test re-runs
/// itself as a child with [`CHILD_ENV`] set; the child allocates inside the
/// guard and must die with SIGABRT (`std::alloc::handle_alloc_error`).
#[cfg(debug_assertions)]
#[test]
fn control_debug_guard_aborts_on_allocation() {
    use std::process::Command;

    if std::env::var_os(CHILD_ENV).is_some() {
        // Child: this must abort before returning.
        let leaked = assert_no_alloc(|| Box::new(std::hint::black_box(7u8)));
        std::mem::forget(leaked);
        panic!("the allocation inside assert_no_alloc did not abort the child");
    }

    let exe = std::env::current_exe().expect("test binary path");
    let output = Command::new(exe)
        .args([
            "--exact",
            "control_debug_guard_aborts_on_allocation",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD_ENV, "1")
        .output()
        .expect("spawn the child test");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "child exited successfully: the debug guard is not armed\n{stderr}"
    );
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        const SIGABRT: i32 = 6;
        assert_eq!(
            output.status.signal(),
            Some(SIGABRT),
            "child did not die of SIGABRT: {:?}\n{stderr}",
            output.status
        );
    }
    assert!(
        !stderr.contains("did not abort the child"),
        "child survived the guarded allocation\n{stderr}"
    );
}
