//! How the VST3 build answers the bus arrangements a host proposes (mono on a mono track, issue #5).
//!
//! Each test creates SauceEQ through its exported `GetPluginFactory()` in process, the way a host
//! does, and makes Ardour 9.10's exact `setBusArrangements` calls through nice-plug's re-export of
//! the `vst3` crate. What is asserted is the **layout state** afterwards: the channel count that
//! `IComponent::getBusInfo` reports (what Ardour's `query_io_config` re-reads) and the arrangement
//! `IAudioProcessor::getBusArrangement` reports. The return code alone cannot tell "adapted" from
//! "refused, kept": both are `kResultFalse` (VST3 `setBusArrangements` contract, review C1).
//!
//! The arrangement values are the literals Ardour 9.10 sends (`libs/ardour/vst3_plugin.cc`, master
//! `adeebb8f00`; the two facts marked "9.10" are confirmed in the installed 9.10 binary):
//! - `0x0`: `VST3PI::request_bus_layout(in = 1, ...)` builds `kMono` (`1 << 19`, `:2349-2354`)
//!   and masks it per bus with the width cached at load (`:2356-2375`, both 9.10):
//!   `0x80000 & 0b11 = 0`. This is a mono track.
//! - `0x3`: `request_bus_layout(in = 2, ...)`, `sa = (1 << 2) - 1` (`:2349`), a stereo track; also
//!   `enable_io([T, T])` (`:2449-2490`), Ardour's "Split" mapping.
//! - `0x80000`: `enable_io([T])`, the mono special case after the bits are collected
//!   (`:2465-2469`), and what a fixed `request_bus_layout` would send.
//!
//! Without the nice-plug fork's fallback (`[patch.crates-io]` in the workspace `Cargo.toml`),
//! `ardour_mono_track_request_gives_one_channel` fails: the empty request is refused and the
//! instance stays 2 / 2.

use std::ffi::c_void;
use std::ptr;

use nice_plug::wrapper::vst3::vst3::Steinberg::Vst::{
    BusDirection, BusDirections_, BusInfo, IAudioProcessor, IAudioProcessorTrait, IComponent,
    IComponentTrait, MediaType, MediaTypes_, ProcessModes_, ProcessSetup, SpeakerArrangement,
    SymbolicSampleSizes_,
};
use nice_plug::wrapper::vst3::vst3::Steinberg::{
    FIDString, IPluginBaseTrait, IPluginFactory, IPluginFactoryTrait, PClassInfo, kResultFalse,
    kResultOk, tresult,
};
use nice_plug::wrapper::vst3::vst3::{ComPtr, Interface};

/// The empty arrangement Ardour 9.10 sends for each main bus of a mono track: `kMono`
/// (`0x80000`) masked with the cached width 2 (`vst3_plugin.cc:2349-2375`).
const ARDOUR_MONO_TRACK: SpeakerArrangement = 0x0;
/// A stereo track's request (`vst3_plugin.cc:2349`, `(1 << 2) - 1`), and `enable_io([T, T])`.
const ARDOUR_STEREO: SpeakerArrangement = 0x3;
/// VST3 `kMono` (`kSpeakerM`, `1 << 19`), as `enable_io([T])` sends it (`vst3_plugin.cc:2465-2469`).
const K_MONO: SpeakerArrangement = 0x80000;
/// One speaker bit, what a stereo request would become if the cached width were 1 (a mono-first
/// layout list; why the list's order must not change).
const ONE_BIT: SpeakerArrangement = 0x1;

// The SDK's enum constants come with their own integer types; the calls take `int32` aliases.
#[allow(clippy::unnecessary_cast)] // the constant's type differs per bindings target
const AUDIO: MediaType = MediaTypes_::kAudio as MediaType;
#[allow(clippy::unnecessary_cast)] // as above
const INPUT: BusDirection = BusDirections_::kInput as BusDirection;
#[allow(clippy::unnecessary_cast)] // as above
const OUTPUT: BusDirection = BusDirections_::kOutput as BusDirection;

/// One plug-in instance as a host holds it.
struct Instance {
    component: ComPtr<IComponent>,
    processor: ComPtr<IAudioProcessor>,
}

impl Instance {
    /// A fresh instance through the exported factory, initialised as a host would.
    fn new() -> Self {
        // SAFETY: `GetPluginFactory` is nice-plug's VST3 entry point; it returns a new
        // `IPluginFactory` COM pointer with one reference, which `ComPtr` takes over and releases
        // on drop.
        let factory =
            unsafe { ComPtr::from_raw(sauceeq_plugin::GetPluginFactory() as *mut IPluginFactory) }
                .expect("GetPluginFactory returned null");

        // SAFETY: `PClassInfo` is a plain C struct (byte arrays and an integer), all-zero is a
        // valid value; `getClassInfo` writes it through the valid `&mut` pointer.
        let mut info: PClassInfo = unsafe { std::mem::zeroed() };
        assert_eq!(unsafe { factory.getClassInfo(0, &mut info) }, kResultOk);

        let mut obj: *mut c_void = ptr::null_mut();
        // SAFETY: `info.cid` is the 16-byte class id the factory just reported, the IID is
        // `IComponent`'s 16-byte GUID (both read as 16 bytes, not as C strings), and `obj` is a
        // valid out pointer. On success it holds an `IComponent` with one reference.
        let result = unsafe {
            factory.createInstance(
                info.cid.as_ptr(),
                IComponent::IID.as_ptr() as FIDString,
                &mut obj,
            )
        };
        assert_eq!(result, kResultOk, "createInstance");
        // SAFETY: `createInstance` succeeded for `IComponent`'s IID, so `obj` is a non-null
        // `IComponent` pointer carrying the one reference `ComPtr` takes over.
        let component = unsafe { ComPtr::from_raw(obj as *mut IComponent) }
            .expect("createInstance returned null");
        // SAFETY: a null host context is allowed; nice-plug's `initialize` does not read it.
        assert_eq!(unsafe { component.initialize(ptr::null_mut()) }, kResultOk);
        let processor = component
            .cast::<IAudioProcessor>()
            .expect("the component is also an IAudioProcessor");
        Self {
            component,
            processor,
        }
    }

    /// `setBusArrangements` with one main input and one main output arrangement.
    fn set_arrangements(&self, input: SpeakerArrangement, output: SpeakerArrangement) -> tresult {
        let mut ins = [input];
        let mut outs = [output];
        // SAFETY: both pointers point to arrays of exactly the count passed with them, live for
        // the call.
        unsafe {
            self.processor
                .setBusArrangements(ins.as_mut_ptr(), 1, outs.as_mut_ptr(), 1)
        }
    }

    /// Main input and output channel counts from `IComponent::getBusInfo`, as Ardour's
    /// `query_io_config` reads them.
    fn bus_channels(&self) -> (i32, i32) {
        let channels = |direction| {
            // SAFETY: `BusInfo` is a plain C struct (integers and a UTF-16 array), all-zero is
            // valid; `getBusInfo` writes it through the valid `&mut` pointer.
            let mut info: BusInfo = unsafe { std::mem::zeroed() };
            assert_eq!(
                unsafe { self.component.getBusInfo(AUDIO, direction, 0, &mut info) },
                kResultOk
            );
            info.channelCount
        };
        (channels(INPUT), channels(OUTPUT))
    }

    /// Main input and output arrangements from `IAudioProcessor::getBusArrangement`.
    fn arrangements(&self) -> (SpeakerArrangement, SpeakerArrangement) {
        let arrangement = |direction| {
            let mut arr: SpeakerArrangement = 0;
            // SAFETY: `arr` is a valid out pointer for one arrangement.
            assert_eq!(
                unsafe { self.processor.getBusArrangement(direction, 0, &mut arr) },
                kResultOk
            );
            arr
        };
        (arrangement(INPUT), arrangement(OUTPUT))
    }

    /// The instance's layout, both ways a host reads it.
    fn layout(&self) -> ((i32, i32), (SpeakerArrangement, SpeakerArrangement)) {
        (self.bus_channels(), self.arrangements())
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: plain calls on live COM pointers; `setActive(0)` on an inactive instance and
        // `terminate` are no-ops in nice-plug. The `ComPtr`s release their references afterwards.
        unsafe {
            self.processor.setProcessing(0);
            self.component.setActive(0);
            self.component.terminate();
        }
    }
}

const STEREO_LAYOUT: ((i32, i32), (SpeakerArrangement, SpeakerArrangement)) =
    ((2, 2), (ARDOUR_STEREO, ARDOUR_STEREO));
const MONO_LAYOUT: ((i32, i32), (SpeakerArrangement, SpeakerArrangement)) =
    ((1, 1), (K_MONO, K_MONO));

/// A fresh instance reports stereo: the bus width Ardour caches at load (`vst3_plugin.cc:1297-1312`).
#[test]
fn fresh_instance_is_stereo() {
    assert_eq!(Instance::new().layout(), STEREO_LAYOUT);
}

/// Ardour 9.10, mono track: `request_bus_layout(1, 0, 1)` sends `[0x0], [0x0]`. The instance adapts
/// to mono (1 / 1, `kMono`) and says so with `kResultFalse` (review C1).
#[test]
fn ardour_mono_track_request_gives_one_channel() {
    let plugin = Instance::new();
    let result = plugin.set_arrangements(ARDOUR_MONO_TRACK, ARDOUR_MONO_TRACK);
    assert_eq!(plugin.layout(), MONO_LAYOUT, "mono track request");
    assert_eq!(result, kResultFalse, "adapted, not accepted (C1)");
}

/// The other rows of the approach's §4 table, each on a fresh instance: requests that match a
/// layout are accepted with `kResultOk` and give that layout.
#[test]
fn matching_requests_are_accepted_unchanged() {
    let rows = [
        // `enable_io([T, T])`, Ardour's "Split" on a mono track (`vst3_plugin.cc:2449-2490`).
        (ARDOUR_STEREO, ARDOUR_STEREO, STEREO_LAYOUT),
        // A correct `kMono` request (`enable_io([T])`, `vst3_plugin.cc:2465-2469`).
        (K_MONO, K_MONO, MONO_LAYOUT),
        // A stereo track: `request_bus_layout(2, 0, 2)` (`vst3_plugin.cc:2349`).
        (ARDOUR_STEREO, ARDOUR_STEREO, STEREO_LAYOUT),
        // One bit per bus matches mono by channel count: what a stereo track would send if the
        // cached width were 1. This is why stereo stays first in the layout list.
        (ONE_BIT, ONE_BIT, MONO_LAYOUT),
    ];
    for (input, output, want) in rows {
        let plugin = Instance::new();
        let result = plugin.set_arrangements(input, output);
        assert_eq!(plugin.layout(), want, "request {input:#x}, {output:#x}");
        assert_eq!(result, kResultOk, "request {input:#x}, {output:#x}");
    }
}

/// Review C4.1: a request with one non-empty main bus never takes the fallback; it is refused and
/// the instance stays 2 / 2. `[0], [0x3]` is what Ardour sends for a custom pin configuration of
/// 1 in / 2 out (`plugin_insert.cc:2280-2302`: `request_in = 1` masked to 0, `request_out = 2`).
#[test]
fn half_empty_requests_are_refused_and_stay_stereo() {
    for (input, output) in [(ARDOUR_STEREO, 0x0), (0x0, ARDOUR_STEREO)] {
        let plugin = Instance::new();
        let result = plugin.set_arrangements(input, output);
        assert_eq!(
            plugin.layout(),
            STEREO_LAYOUT,
            "request {input:#x}, {output:#x}"
        );
        assert_eq!(result, kResultFalse, "request {input:#x}, {output:#x}");
    }
}

/// Review C4.2: after the fallback the wrapper activates with one channel: `getBusInfo` and
/// `getBusArrangement` say mono, then `setupProcessing` and `setActive(1)` succeed.
#[test]
fn adapted_mono_instance_activates() {
    let plugin = Instance::new();
    plugin.set_arrangements(ARDOUR_MONO_TRACK, ARDOUR_MONO_TRACK);
    assert_eq!(plugin.layout(), MONO_LAYOUT);

    #[allow(clippy::unnecessary_cast)] // the constant's type differs per bindings target
    let mut setup = ProcessSetup {
        processMode: ProcessModes_::kRealtime as i32,
        symbolicSampleSize: SymbolicSampleSizes_::kSample32 as i32,
        maxSamplesPerBlock: 512,
        sampleRate: 48_000.0,
    };
    // SAFETY: `setup` is a valid `ProcessSetup` that lives for the call.
    assert_eq!(
        unsafe { plugin.processor.setupProcessing(&mut setup) },
        kResultOk
    );
    // SAFETY: plain call on a live COM pointer, after `setupProcessing` as the SDK requires.
    assert_eq!(unsafe { plugin.component.setActive(1) }, kResultOk);
    assert_eq!(plugin.layout(), MONO_LAYOUT, "still mono once active");
}

/// Review C4.3: recovery on one instance. `[0], [0]` (also what `enable_io` sends with every pin
/// disconnected, `vst3_plugin.cc:2449-2490`) gives 1 / 1, then `[0x3], [0x3]` gives 2 / 2 again.
#[test]
fn empty_then_stereo_recovers_stereo() {
    let plugin = Instance::new();
    plugin.set_arrangements(0x0, 0x0);
    assert_eq!(plugin.layout(), MONO_LAYOUT, "after [0], [0]");
    assert_eq!(
        plugin.set_arrangements(ARDOUR_STEREO, ARDOUR_STEREO),
        kResultOk
    );
    assert_eq!(plugin.layout(), STEREO_LAYOUT, "after [0x3], [0x3]");
}

/// Approach §8.2: Ardour's whole mono flow on one instance, then the track turns stereo. The
/// mono request adapts to 1 / 1; Ardour re-reads 1 / 1, so its match becomes exact and
/// `reconfigure_io` → `enable_io([T])` sends `kMono`, accepted; a later stereo request (masked
/// with the width cached at load, still 2) sends `0x3` and gives stereo.
#[test]
fn mono_track_flow_then_track_turns_stereo() {
    let plugin = Instance::new();
    plugin.set_arrangements(ARDOUR_MONO_TRACK, ARDOUR_MONO_TRACK);
    assert_eq!(plugin.layout(), MONO_LAYOUT, "request_bus_layout(1, 0, 1)");
    assert_eq!(plugin.set_arrangements(K_MONO, K_MONO), kResultOk);
    assert_eq!(plugin.layout(), MONO_LAYOUT, "enable_io([T])");
    assert_eq!(
        plugin.set_arrangements(ARDOUR_STEREO, ARDOUR_STEREO),
        kResultOk
    );
    assert_eq!(
        plugin.layout(),
        STEREO_LAYOUT,
        "request_bus_layout(2, 0, 2)"
    );
}
