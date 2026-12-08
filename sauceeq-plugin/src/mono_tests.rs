//! The mono layout end to end on the plug-in side — the layout list, the CLAP
//! features, `activate`'s channel count (processor and meter) and a one-channel block through
//! `process_channels` (EQ'd, metered, tapped). The product is stereo and mono.

use std::num::NonZeroU32;
use std::sync::Arc;

use nice_plug::prelude::*;
use sauceeq_ui::analyzer_view::SampleSource;

use crate::SauceEq;
use crate::audio::take_consumers;
use crate::params::SauceEqParams;

/// 10^(−6/20): a −6 dBFS sine's amplitude.
const MINUS_6_DB: f32 = 0.501_187_2;
/// 10^(+6/20): a +12 dB Bell at its centre on a −6 dBFS sine (the stereo meter test's figure).
const PLUS_6_DB: f32 = 1.995_262_3;
/// 200 ms at 48 kHz: past the processor's fades and the band's settling.
const SETTLE: usize = 9600;
const BLOCK: usize = 64;

struct Activate;

impl ActivateContext<SauceEq> for Activate {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Standalone
    }
    fn execute(&self, _task: ()) {}
    fn set_latency_samples(&self, _samples: u32) {}
    fn set_current_voice_capacity(&self, _capacity: u32) {}
}

/// `channels` in → `channels` out, no aux.
fn layout(channels: u32) -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(channels),
        main_output_channels: NonZeroU32::new(channels),
        aux_input_ports: &[],
        aux_output_ports: &[],
        names: PortNames::const_default(),
    }
}

/// `len` samples of a 1 kHz sine of amplitude `amp` at 48 kHz (sample 12 of each period is the
/// crest, so the sample peak is `amp`).
fn sine(amp: f32, len: usize) -> Vec<f32> {
    (0..len)
        .map(|n| amp * (std::f32::consts::TAU * n as f32 / 48.0).sin())
        .collect()
}

/// A plug-in with band 1 a used Bell 1 kHz (the default band) at +12 dB, activated at 48 kHz
/// with `channels` in and out, then reset.
fn bell_plugin(channels: u32) -> SauceEq {
    let mut p = SauceEqParams::default();
    let range = p.bands[0].gain.range();
    p.bands[0].used = BoolParam::new("u", true);
    p.bands[0].gain = FloatParam::new("g", 12.0, range);
    let mut plugin = SauceEq {
        params: Arc::new(p),
        ..SauceEq::starting_from(None)
    };
    activate(&mut plugin, channels);
    plugin
}

fn activate(plugin: &mut SauceEq, channels: u32) {
    let config = BufferConfig {
        sample_rate: 48_000.0,
        min_buffer_size: None,
        max_buffer_size: BLOCK as u32,
        process_mode: ProcessMode::Realtime,
    };
    assert!(plugin.activate(&layout(channels), &config, &mut Activate));
    plugin.reset();
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0f32, |m, x| m.max(x.abs()))
}

/// Everything queued in `source`, in order.
fn drained(source: &mut impl SampleSource) -> Vec<f32> {
    let mut out = Vec::new();
    source.drain(&mut |s| out.extend_from_slice(s));
    out
}

/// The layouts are exactly stereo → stereo, then mono → mono (stereo first: hosts take the
/// first as the default), each with its sidechain (2 and 1 channels, #53), then the same two
/// without one; no aux output anywhere.
///
/// The order is load-bearing (mono first, issue #5): Ardour caches the default layout's bus
/// width when the plug-in loads and masks every later `setBusArrangements` request with it. With
/// mono first the cached width is 1, a stereo track's request `0x3` arrives as `0x1` and matches
/// mono, and Ardour runs two mono instances side by side. Do not reorder.
#[test]
fn layouts_are_stereo_then_mono() {
    let io: Vec<_> = SauceEq::AUDIO_IO_LAYOUTS
        .iter()
        .map(|l| {
            (
                l.main_input_channels.map(NonZeroU32::get),
                l.main_output_channels.map(NonZeroU32::get),
                l.aux_input_ports.len(),
                l.aux_output_ports.len(),
            )
        })
        .collect();
    assert_eq!(
        io,
        [
            (Some(2), Some(2), 1, 0),
            (Some(1), Some(1), 1, 0),
            (Some(2), Some(2), 0, 0),
            (Some(1), Some(1), 0, 0)
        ]
    );
}

/// The CLAP features name both channel configurations.
#[test]
fn clap_features_name_mono_and_stereo() {
    let features = SauceEq::CLAP_FEATURES;
    for want in ["mono", "stereo", "audio-effect", "equalizer"] {
        assert!(
            features.iter().any(|f| f.as_str() == want),
            "{want} in {:?}",
            features.iter().map(ClapFeature::as_str).collect::<Vec<_>>()
        );
    }
}

/// A one-channel block through `process_channels`: the output is the EQ'd input (+12 dB Bell at
/// 1 kHz on a −6 dBFS sine → +6 dBFS peak, within the stereo meter test's 0.5 %), the meter's
/// slot 0 holds exactly that output's peak, and the analyzer taps receive the channel itself
/// (pre = the input, post = the output, sample for sample).
#[test]
fn mono_block_is_eqd_metered_and_tapped() {
    let mut plugin = bell_plugin(1);
    let mut consumers = take_consumers(plugin.analyzer_consumers()).expect("activate's rings");
    let mut out_peak = 0.0f32;
    for pass in 0..2 {
        let input = sine(MINUS_6_DB, SETTLE);
        let mut output = input.clone();
        let (mut pre, mut post) = (Vec::new(), Vec::new());
        for chunk in output.chunks_mut(BLOCK) {
            plugin.process_channels(&mut [chunk]);
            pre.extend(drained(&mut consumers.pre));
            post.extend(drained(&mut consumers.post));
        }
        assert_eq!(pre, input, "pass {pass}: the pre tap is the input channel");
        assert_eq!(
            post, output,
            "pass {pass}: the post tap is the output channel"
        );
        let slots = plugin.meter.shared().take();
        if pass == 1 {
            out_peak = peak(&output);
            assert_eq!(slots[0], out_peak, "slot 0 holds the block's peak");
        }
    }
    assert!(
        (out_peak / PLUS_6_DB - 1.0).abs() < 0.005,
        "+6 dBFS: {out_peak}"
    );
}

/// `activate` takes the channel count from the layout: mono sets the meter's count to 1 and
/// builds a one-channel processor (a probe's second channel passes dry: `EqProcessor::process`
/// runs its own count of channels); stereo sets 2 and EQs both; and back to mono again.
#[test]
fn activate_sets_the_processor_and_meter_channel_count() {
    let mut plugin = bell_plugin(1);
    let processed = |plugin: &mut SauceEq| {
        let (mut l, mut r) = (sine(MINUS_6_DB, SETTLE), sine(MINUS_6_DB, SETTLE));
        for (l, r) in l.chunks_mut(BLOCK).zip(r.chunks_mut(BLOCK)) {
            plugin.process_channels(&mut [l, r]);
        }
        let tail = SETTLE / 2..;
        (peak(&l[tail.clone()]), peak(&r[tail]))
    };
    let near = |x: f32, want: f32| (x / want - 1.0).abs() < 0.005;
    for (channels, eqd_right) in [(1, false), (2, true), (1, false)] {
        activate(&mut plugin, channels);
        assert_eq!(plugin.meter.shared().channels(), channels as usize);
        let (l, r) = processed(&mut plugin);
        assert!(near(l, PLUS_6_DB), "{channels} ch: left {l}");
        let want_r = if eqd_right { PLUS_6_DB } else { MINUS_6_DB };
        assert!(near(r, want_r), "{channels} ch: right {r}");
    }
}

/// The allocation guard of `meter::tests::publish_and_take_do_not_allocate`
/// on a one-channel block — a mono instance's `process_channels` (EQ, analyzer taps, meter
/// publish) and the UI's take run under `nice_assert_no_alloc::assert_no_alloc` (debug builds
/// abort on any allocation or free).
#[test]
fn mono_process_does_not_allocate() {
    let mut plugin = bell_plugin(1);
    let shared = plugin.meter.shared();
    let mut output = sine(MINUS_6_DB, SETTLE);
    let slots = nice_assert_no_alloc::assert_no_alloc(|| {
        for chunk in output.chunks_mut(BLOCK) {
            plugin.process_channels(&mut [chunk]);
        }
        shared.take()
    });
    assert!(slots[0] > 0.0, "the block was metered: {slots:?}");
}
