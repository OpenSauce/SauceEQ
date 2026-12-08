//! The sidechain input through `Plugin::process` (#53): the layouts offered, a band's detector
//! keyed from the aux input ("Band n Sidechain"), and the editor's "has a sidechain" flag.
//!
//! Each test drives the plug-in as a host does: `activate` with one of
//! `SauceEq::AUDIO_IO_LAYOUTS`, then `reset`; parameters written as nice-plug's wrapper writes
//! a host change (`ParamPtr::_internal_set_normalized_value`, `_internal_update_smoother`); the
//! main buffer and the aux buffers built with `Buffer::set_slices` as the wrapper builds them.
//! 48 kHz, 512-sample blocks unless a test names others; band 1 a Bell at 1 kHz, Q 1, 0 dB,
//! dynamic with range −12 dB, manual threshold −30 dBFS, attack and release 50 %. Output Level
//! 0 dB, Phase Invert and Auto Gain off and Bypass settled off.

use std::f64::consts::TAU;

use nice_plug::context::process::SendEventError;
use nice_plug::prelude::*;
use sauceeq_dsp::units::q::q_to_normalized;
use sauceeq_plugin::SauceEq;

const FS: f32 = 48_000.0;
const BLOCK: usize = 512;
/// 2 s in whole 512-sample blocks (48 128 samples).
const BLOCKS: usize = 94;
/// A 1 kHz tone at −10 dBFS (peak): 20 dB over the threshold.
const LOUD_DBFS: f64 = -10.0;
/// A 1 kHz tone at −40 dBFS (peak): 10 dB under the threshold.
const QUIET_DBFS: f64 = -40.0;
/// The band's range: the move a key far over the threshold reaches.
const RANGE_DB: f64 = -12.0;
/// The layouts by index (`AUDIO_IO_LAYOUTS`): stereo + 2-channel sidechain, mono + 1-channel
/// sidechain, stereo, mono.
const STEREO_SC: usize = 0;
const STEREO: usize = 2;

struct Activate;

impl ActivateContext<SauceEq> for Activate {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Standalone
    }
    fn execute(&self, _task: ()) {}
    fn set_latency_samples(&self, _samples: u32) {}
    fn set_current_voice_capacity(&self, _capacity: u32) {}
}

struct Context(Transport);

impl ProcessContext<SauceEq> for Context {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Standalone
    }
    fn execute_background(&self, _task: ()) {}
    fn execute_gui(&self, _task: ()) {}
    fn transport(&self) -> &Transport {
        &self.0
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

/// What the aux input carries in a block.
#[derive(Clone, Copy)]
enum Key {
    /// The layout has no aux port: `aux.inputs` is empty.
    Absent,
    /// Every aux channel zero (the wrapper's fill when the host passes nothing).
    Silent,
    /// The tone at this level on every aux channel.
    Tone(f64),
    /// The tone on aux channel 0, channel 1 zero (a 1-channel host bus on the stereo layout).
    MonoTone(f64),
}

/// A 1 kHz tone at `dbfs` peak, samples `from .. from + n` (phase from sample 0).
fn tone(dbfs: f64, from: usize, n: usize) -> Vec<f32> {
    let amp = 10f64.powf(dbfs / 20.0);
    (from..from + n)
        .map(|k| (amp * (TAU * 1000.0 * k as f64 / f64::from(FS)).sin()) as f32)
        .collect()
}

fn bits(x: &[f32]) -> Vec<u32> {
    x.iter().map(|v| v.to_bits()).collect()
}

struct Host {
    plugin: SauceEq,
    context: Context,
    /// The active layout's index.
    layout: usize,
    /// Samples processed since the plug-in was made (the tone's phase).
    at: usize,
}

impl Host {
    /// A plug-in activated with layout `layout` and reset; band 1 the test band, Dynamic
    /// `dynamic`, Sidechain `sidechain`.
    fn new(layout: usize, dynamic: bool, sidechain: bool) -> Self {
        let mut host = Self {
            plugin: SauceEq::starting_from(None),
            context: Context(Transport::new(FS)),
            layout,
            at: 0,
        };
        host.set("band_used_1", 1.0);
        host.set("band_shape_1", 0.0);
        host.set("band_slope_1", 2.0);
        host.set("band_freq_1", 1000f32.log2());
        host.set("band_gain_1", 0.0);
        host.set("band_q_1", q_to_normalized(1.0) as f32);
        host.set("band_dyn_1", f32::from(u8::from(dynamic)));
        host.set("band_auto_1", 0.0);
        host.set("band_range_1", RANGE_DB as f32);
        host.set("band_threshold_1", -30.0);
        host.set("band_attack_1", 50.0);
        host.set("band_release_1", 50.0);
        host.set("band_sidechain_1", f32::from(u8::from(sidechain)));
        host.activate(layout);
        host
    }

    /// `activate` with layout `layout` (max block 512), then `reset`, as a host does.
    fn activate(&mut self, layout: usize) {
        let config = BufferConfig {
            sample_rate: FS,
            min_buffer_size: None,
            max_buffer_size: BLOCK as u32,
            process_mode: ProcessMode::Realtime,
        };
        let layouts = <SauceEq as Plugin>::AUDIO_IO_LAYOUTS;
        assert!(
            self.plugin
                .activate(&layouts[layout], &config, &mut Activate)
        );
        self.plugin.reset();
        self.layout = layout;
    }

    /// A host parameter write, as nice-plug's wrapper makes it.
    fn set(&self, id: &str, plain: f32) {
        let params = self.plugin.params();
        let map = params.param_map();
        let (_, ptr, _) = map.iter().find(|(i, _, _)| i == id).expect(id);
        // SAFETY: `ptr` points into the plug-in's parameters, alive for this call; nothing else
        // touches them concurrently. These are the calls nice-plug's wrapper makes.
        unsafe {
            ptr._internal_set_normalized_value(ptr.preview_normalized(plain));
            ptr._internal_update_smoother(FS, false);
        }
    }

    /// One block of `n` samples: the tone at `input_dbfs` on every main channel, `key` on the
    /// aux input (as many channels as the layout's aux port). Returns every main channel.
    fn block(&mut self, n: usize, input_dbfs: f64, key: Key) -> Vec<Vec<f32>> {
        let layout = &<SauceEq as Plugin>::AUDIO_IO_LAYOUTS[self.layout];
        let channels = layout.main_input_channels.map_or(0, |c| c.get() as usize);
        let mut main = vec![tone(input_dbfs, self.at, n); channels];
        let aux_channels = layout.aux_input_ports.first().map(|c| c.get() as usize);
        let mut aux_real: Vec<Vec<f32>> = match (key, aux_channels) {
            (Key::Absent, _) | (_, None) => Vec::new(),
            (Key::Silent, Some(c)) => vec![vec![0.0; n]; c],
            (Key::Tone(db), Some(c)) => vec![tone(db, self.at, n); c],
            (Key::MonoTone(db), Some(c)) => {
                let mut v = vec![vec![0.0; n]; c];
                v[0] = tone(db, self.at, n);
                v
            }
        };
        assert!(
            matches!(key, Key::Absent) || aux_channels.is_some(),
            "a key on a layout without an aux port"
        );
        {
            let mut buffer = Buffer::default();
            // SAFETY: every slice is `n` samples long, outlives `buffer` and is reached only
            // through it until it drops — the contract nice-plug's wrappers uphold.
            unsafe {
                buffer.set_slices(n, |slices| {
                    *slices = main.iter_mut().map(Vec::as_mut_slice).collect();
                });
            }
            let mut inputs = Vec::new();
            if aux_channels.is_some() && !matches!(key, Key::Absent) {
                let mut sidechain = Buffer::default();
                // SAFETY: as for `buffer`.
                unsafe {
                    sidechain.set_slices(n, |slices| {
                        *slices = aux_real.iter_mut().map(Vec::as_mut_slice).collect();
                    });
                }
                inputs.push(sidechain);
            }
            let mut aux = AuxiliaryBuffers {
                inputs: &mut inputs,
                outputs: &mut [],
            };
            self.plugin
                .process(&mut buffer, &mut aux, &mut self.context);
        }
        self.at += n;
        main
    }

    /// `blocks` blocks of [`BLOCK`]: every main channel's output, concatenated per channel.
    fn run(&mut self, blocks: usize, input_dbfs: f64, key: Key) -> Vec<Vec<f32>> {
        self.run_sizes(&vec![BLOCK; blocks], input_dbfs, key)
    }

    /// One block per entry of `sizes`; the outputs concatenated per channel.
    fn run_sizes(&mut self, sizes: &[usize], input_dbfs: f64, key: Key) -> Vec<Vec<f32>> {
        let mut out: Vec<Vec<f32>> = Vec::new();
        for &n in sizes {
            let block = self.block(n, input_dbfs, key);
            out.resize(block.len(), Vec::new());
            for (o, b) in out.iter_mut().zip(block) {
                o.extend(b);
            }
        }
        out
    }

    /// Band 1's published move (dB), `None` while it is static.
    fn move_db(&self) -> Option<f64> {
        self.plugin.dynamics_live().read(0).map(|l| l.move_db)
    }

    /// The editor's "has a sidechain".
    fn sidechain_present(&self) -> bool {
        self.plugin.dynamics_live().sidechain()
    }
}

/// Every channel of `a` and `b` bit for bit.
fn assert_bits(a: &[Vec<f32>], b: &[Vec<f32>], what: &str) {
    assert_eq!(a.len(), b.len(), "{what}: channel count");
    for (c, (x, y)) in a.iter().zip(b).enumerate() {
        assert_eq!(x.len(), y.len(), "{what}: channel {c} length");
        let first = bits(x).iter().zip(bits(y)).position(|(p, q)| *p != q);
        assert_eq!(
            first, None,
            "{what}: channel {c} differs from sample {first:?}"
        );
    }
}

/// The move reached the range: −12.00 ± 0.05 dB.
fn assert_full_move(host: &Host, what: &str) {
    let m = host
        .move_db()
        .unwrap_or_else(|| panic!("{what}: band 1 static"));
    assert!(
        (m - RANGE_DB).abs() <= 0.05,
        "{what}: move {m} dB, want −12.00 ± 0.05"
    );
}

// Layouts: 0 stereo + 2-channel "Sidechain", 1 mono + 1-channel "Sidechain", 2 stereo, 3 mono;
// no aux outputs anywhere; the main widths of 0 and 1 are the two layouts SauceEQ had before.
#[test]
fn layouts_offer_the_sidechain_first_and_keep_the_main_widths() {
    let layouts = <SauceEq as Plugin>::AUDIO_IO_LAYOUTS;
    assert_eq!(layouts.len(), 4);
    let width = |c: Option<std::num::NonZeroU32>| c.map_or(0, |c| c.get());
    let mains: Vec<(u32, u32)> = layouts
        .iter()
        .map(|l| (width(l.main_input_channels), width(l.main_output_channels)))
        .collect();
    assert_eq!(mains, [(2, 2), (1, 1), (2, 2), (1, 1)]);
    let aux: Vec<Vec<u32>> = layouts
        .iter()
        .map(|l| l.aux_input_ports.iter().map(|c| c.get()).collect())
        .collect();
    assert_eq!(aux, [vec![2], vec![1], vec![], vec![]]);
    assert!(layouts.iter().all(|l| l.aux_output_ports.is_empty()));
    assert_eq!(layouts[0].names.aux_inputs, ["Sidechain"]);
    assert_eq!(layouts[1].names.aux_inputs, ["Sidechain"]);
}

// Key = input: the tone at −10 dBFS in both the input and the aux, Sidechain on, gives the
// output of the same band with Sidechain off and a silent aux, bit for bit, over 2 s; the band
// moves all the way (−12.00 ± 0.05 dB), so the comparison is not of two static bands.
#[test]
fn a_key_equal_to_the_input_is_bit_identical_to_the_input() {
    let mut keyed = Host::new(STEREO_SC, true, true);
    let mut plain = Host::new(STEREO_SC, true, false);
    let a = keyed.run(BLOCKS, LOUD_DBFS, Key::Tone(LOUD_DBFS));
    let b = plain.run(BLOCKS, LOUD_DBFS, Key::Silent);
    assert_full_move(&keyed, "keyed");
    assert_full_move(&plain, "plain");
    assert_bits(&a, &b, "key = input");
}

// The same with the blocks a host splits around parameter changes (the key follows the same
// split): 2 s in a cycle of 512, 300, 212, 37, 475 and 1 samples.
#[test]
fn a_key_equal_to_the_input_holds_over_split_blocks() {
    let sizes: Vec<usize> = [512, 300, 212, 37, 475, 1].repeat(62);
    let mut keyed = Host::new(STEREO_SC, true, true);
    let mut plain = Host::new(STEREO_SC, true, false);
    let a = keyed.run_sizes(&sizes, LOUD_DBFS, Key::Tone(LOUD_DBFS));
    let b = plain.run_sizes(&sizes, LOUD_DBFS, Key::Silent);
    assert_full_move(&keyed, "keyed");
    assert_bits(&a, &b, "key = input, split blocks");
}

// Silent key: a loud input, a silent aux and Sidechain on: the band stays at rest, its output
// bit-identical to the band with Dynamic off for the whole 2 s (no fallback to the input).
#[test]
fn a_silent_key_leaves_the_band_at_rest() {
    let mut keyed = Host::new(STEREO_SC, true, true);
    let mut fixed = Host::new(STEREO_SC, false, true);
    let a = keyed.run(BLOCKS, LOUD_DBFS, Key::Silent);
    let b = fixed.run(BLOCKS, LOUD_DBFS, Key::Silent);
    assert_bits(&a, &b, "silent key");
    assert!(keyed.move_db().is_none_or(|m| m == 0.0), "at rest");
}

// Sidechain off ignores the key: the input under the threshold (−40 dBFS), the aux far over it
// (−10 dBFS): with Sidechain off the output is the one with a silent aux, bit for bit; with it
// on the band moves to −12.00 ± 0.05 dB.
#[test]
fn sidechain_off_ignores_a_loud_key_and_on_follows_it() {
    let mut off = Host::new(STEREO_SC, true, false);
    let mut silent = Host::new(STEREO_SC, true, false);
    let a = off.run(BLOCKS, QUIET_DBFS, Key::Tone(LOUD_DBFS));
    let b = silent.run(BLOCKS, QUIET_DBFS, Key::Silent);
    assert_bits(&a, &b, "Sidechain off");
    let mut on = Host::new(STEREO_SC, true, true);
    let c = on.run(BLOCKS, QUIET_DBFS, Key::Tone(LOUD_DBFS));
    assert_full_move(&on, "Sidechain on");
    assert_ne!(bits(&c[0]), bits(&a[0]), "the keyed band changes the sound");
}

// Mono key into the stereo layout: the tone on aux channel 0 and zeros on channel 1 (the
// wrapper's fill for a 1-channel host bus) key the band as the tone on both channels, bit for
// bit (the detector takes the louder channel).
#[test]
fn a_mono_key_on_the_stereo_layout_keys_as_both_channels() {
    let mut mono = Host::new(STEREO_SC, true, true);
    let mut both = Host::new(STEREO_SC, true, true);
    let a = mono.run(BLOCKS, QUIET_DBFS, Key::MonoTone(LOUD_DBFS));
    let b = both.run(BLOCKS, QUIET_DBFS, Key::Tone(LOUD_DBFS));
    assert_full_move(&mono, "mono key");
    assert_bits(&a, &b, "mono key");
}

// The mono layout's 1-channel sidechain keys the band too (a quiet input, a loud key).
#[test]
fn the_mono_layout_keys_from_its_one_channel() {
    let mut mono = Host::new(1, true, true);
    let out = mono.run(BLOCKS, QUIET_DBFS, Key::Tone(LOUD_DBFS));
    assert_eq!(out.len(), 1);
    assert_full_move(&mono, "mono layout");
    assert!(mono.sidechain_present());
}

// No-aux layout: layout 2 with an empty `aux.inputs` and a keyed band: static, bit-identical to
// Dynamic off; "has a sidechain" false (also before the first activation); re-activated with
// layout 0 it is true, and back on layout 2 false again.
#[test]
fn the_layout_without_an_aux_port_leaves_a_keyed_band_static() {
    assert!(
        !SauceEq::starting_from(None).dynamics_live().sidechain(),
        "nothing activated"
    );
    let mut keyed = Host::new(STEREO, true, true);
    let mut fixed = Host::new(STEREO, false, true);
    assert!(!keyed.sidechain_present());
    let a = keyed.run(BLOCKS, LOUD_DBFS, Key::Absent);
    let b = fixed.run(BLOCKS, LOUD_DBFS, Key::Absent);
    assert_bits(&a, &b, "no aux port");
    keyed.activate(STEREO_SC);
    assert!(keyed.sidechain_present(), "layout 0");
    keyed.activate(STEREO);
    assert!(!keyed.sidechain_present(), "layout 2 again");
}

// Source after activate: Sidechain on, a quiet input and a loud key; the band moves. `activate`
// again (a new processor, every detector on the input) and the next blocks key from the aux
// again: the move returns to −12.00 ± 0.05 dB and the output is a fresh instance's, bit for bit.
#[test]
fn the_source_is_sent_again_after_activate() {
    let mut host = Host::new(STEREO_SC, true, true);
    host.run(20, QUIET_DBFS, Key::Tone(LOUD_DBFS));
    assert!(host.move_db().is_some_and(|m| m < -1.0), "moving before");
    host.activate(STEREO_SC);
    let mut fresh = Host::new(STEREO_SC, true, true);
    fresh.at = host.at;
    let a = host.run(BLOCKS, QUIET_DBFS, Key::Tone(LOUD_DBFS));
    let b = fresh.run(BLOCKS, QUIET_DBFS, Key::Tone(LOUD_DBFS));
    assert_full_move(&host, "after activate");
    assert_bits(&a, &b, "after activate");
}
