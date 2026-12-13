//! [`MockBackend`]: a recording [`ParamBackend`] for tests and the render
//! harness. Holds an [`EqSnapshot`], applies every `set` to it immediately and
//! logs every UI call in order, so tests can assert the exact begin/set/end
//! sequence a gesture produced.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use sauceeq_dsp::band::{BandId, MAX_BANDS};

use super::{
    AbSlots, DisplaySwitches, DynamicsLive, EqSnapshot, ParamBackend, ParamId, ParamValue,
    PendingSwitch, PresetNamePort, SetOutcome,
};
use crate::window::{PhysicalSize, Scaling, UiSize, WindowState};

/// One recorded UI → host call.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Call {
    /// [`ParamBackend::begin_edit`].
    Begin(ParamId),
    /// [`ParamBackend::set`].
    Set(ParamId, ParamValue),
    /// [`ParamBackend::end_edit`].
    End(ParamId),
    /// [`ParamBackend::choose_size`]: the size asked for, rounded to whole UI units.
    Resize(u32, u32),
}

#[derive(Debug)]
struct Inner {
    snapshot: EqSnapshot,
    calls: Vec<Call>,
    generation: u64,
    /// [`ParamBackend::window_state`]: 1187 × 712 at the monitor's default, system scale 1.0, in
    /// a fresh mock; every choice is taken at once (a host that follows every resize).
    window: WindowState,
    /// [`ParamBackend::monitor_size`]: unknown unless a test sets it
    /// ([`MockBackend::set_monitor_size`]).
    monitor: Option<PhysicalSize>,
    preset: Option<String>,
    switches: DisplaySwitches,
    ab: AbSlots,
    /// [`ParamBackend::pending_switch`], kept beside the pair.
    pending_switch: Option<PendingSwitch>,
    /// What [`ParamBackend::writes_pending`] reports (the mock applies every write at once, so a
    /// test sets it to play a host that has not taken the writes yet).
    writes_pending: bool,
    /// The ids begun and not yet ended: a begin while none is open starts a set.
    open: Vec<ParamId>,
    /// [`ParamBackend::newest_set`].
    newest_set: u64,
    /// What [`ParamBackend::set_outcome`] reports for every set sent ([`SetOutcome::Applied`]
    /// until a test plays a host that drops writes).
    outcome: SetOutcome,
    /// Sets whose outcome the test plays one by one ([`MockBackend::set_outcome_of`]), over
    /// `outcome`.
    outcomes: Vec<(u64, SetOutcome)>,
    /// The output meter's peaks since the last [`ParamBackend::take_output_peaks`]
    /// ([`MockBackend::push_output_peaks`]); zeros unless a test pushed some.
    output_peaks: [f32; 2],
    /// [`ParamBackend::output_channels`]: 2 (stereo) unless a test plays a mono instance
    /// ([`MockBackend::set_output_channels`]).
    output_channels: usize,
    /// [`ParamBackend::gain_q`]: off in a fresh mock, as in a new instance.
    gain_q: bool,
    /// Every [`ParamBackend::choose_step`] asked, in order, taken or refused (not a
    /// [`Call`]: a step is no host call).
    steps: Vec<Scaling>,
    /// Every [`ParamBackend::slope_drag_began`], in order (not a [`Call`]: no host call).
    slope_drags: Vec<BandId>,
    /// [`ParamBackend::dynamics_live`] per band, indexed by `BandId::index`: `None` unless a test
    /// plays the audio thread's values ([`MockBackend::set_dynamics_live`]).
    dynamics_live: [Option<DynamicsLive>; MAX_BANDS],
    /// [`ParamBackend::sidechain_present`]: `true` unless a test plays a host that gives no
    /// sidechain ([`MockBackend::set_sidechain_present`]).
    sidechain_present: bool,
}

/// Recording backend. Cloning shares the same state (`Arc<Mutex<_>>`), so a
/// test can hand one clone to the app and inspect another.
#[derive(Clone, Debug)]
pub struct MockBackend {
    inner: Arc<Mutex<Inner>>,
}

/// The mock's [`PresetNamePort`]: its state's name, without the [`MockBackend`] handle itself
/// (so a test can see the backend it was taken from dropped while the port lives).
struct MockNamePort {
    inner: Arc<Mutex<Inner>>,
}

impl PresetNamePort for MockNamePort {
    fn preset_name(&self) -> Option<String> {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .preset
            .clone()
    }

    fn set_preset_name(&self, name: Option<&str>) {
        // As `MockBackend::set_preset_name`: no call logged, no generation bump.
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .preset = name.map(str::to_owned);
    }
}

impl Default for MockBackend {
    fn default() -> Self {
        Self::new(EqSnapshot::default())
    }
}

impl MockBackend {
    /// A mock holding `snapshot`, generation 0, empty log, reference window.
    pub fn new(snapshot: EqSnapshot) -> Self {
        MockBackend {
            inner: Arc::new(Mutex::new(Inner {
                snapshot,
                calls: Vec::new(),
                generation: 0,
                window: WindowState::default(),
                monitor: None,
                preset: None,
                switches: DisplaySwitches::default(),
                ab: AbSlots::default(),
                pending_switch: None,
                writes_pending: false,
                open: Vec::new(),
                newest_set: 0,
                outcome: SetOutcome::Applied,
                outcomes: Vec::new(),
                output_peaks: [0.0; 2],
                output_channels: 2,
                gain_q: false,
                steps: Vec::new(),
                slope_drags: Vec::new(),
                dynamics_live: [None; MAX_BANDS],
                sidechain_present: true,
            })),
        }
    }

    /// Plays the window's model: [`ParamBackend::window_state`] reports `state` from now on (a
    /// test sets another system scale or size, as a resize or a reopen would).
    pub fn set_window_state(&self, state: WindowState) {
        self.lock().window = state;
    }

    /// Plays the monitor: [`ParamBackend::monitor_size`] reports `size` from now on.
    pub fn set_monitor_size(&self, size: Option<PhysicalSize>) {
        self.lock().monitor = size;
    }

    /// Plays a host that has (`true`) or has not yet taken every write the UI sent:
    /// [`ParamBackend::writes_pending`] reports it from now on.
    pub fn set_writes_pending(&self, pending: bool) {
        self.lock().writes_pending = pending;
    }

    /// Plays what became of the host writes: [`ParamBackend::set_outcome`] reports `outcome` for
    /// every set sent so far and from now on. Pair it with
    /// [`MockBackend::host_replace`] for the host's own values winning after the echo timeout.
    pub fn set_host_outcome(&self, outcome: SetOutcome) {
        self.lock().outcome = outcome;
    }

    /// Plays what became of the one set `set` ([`ParamBackend::newest_set`]'s serial):
    /// [`ParamBackend::set_outcome`] reports `outcome` for it from now on, whatever
    /// [`MockBackend::set_host_outcome`] plays for the others — a switch the host dropped while
    /// an edit made on top of it is still pending, say.
    pub fn set_outcome_of(&self, set: u64, outcome: SetOutcome) {
        let mut inner = self.lock();
        inner.outcomes.retain(|&(s, _)| s != set);
        inner.outcomes.push((set, outcome));
    }

    /// Plays the audio thread publishing one block's output peaks (L, R; linear, finite, ≥ 0):
    /// max-merged into what [`ParamBackend::take_output_peaks`] returns next.
    pub fn push_output_peaks(&self, peaks: [f32; 2]) {
        let mut inner = self.lock();
        for (slot, p) in inner.output_peaks.iter_mut().zip(peaks) {
            *slot = slot.max(p);
        }
    }

    /// Plays the plug-in's activation with `channels` main-output channels: what
    /// [`ParamBackend::output_channels`] reports from now on.
    pub fn set_output_channels(&self, channels: usize) {
        self.lock().output_channels = channels;
    }

    /// Plays the audio thread publishing `band`'s live dynamics values (`None`: static, nothing
    /// published): what [`ParamBackend::dynamics_live`] reports for it from now on. No call
    /// logged, no generation bump.
    pub fn set_dynamics_live(&self, band: BandId, value: Option<DynamicsLive>) {
        self.lock().dynamics_live[band.index()] = value;
    }

    /// Plays a host that gives SauceEQ a sidechain input (`true`, a fresh mock's) or none: what
    /// [`ParamBackend::sidechain_present`] reports from now on. No call logged, no generation
    /// bump.
    pub fn set_sidechain_present(&self, present: bool) {
        self.lock().sidechain_present = present;
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // A panicking test thread must not hide the log from the assertion
        // that follows; the data is plain values, always consistent.
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The recorded calls, in order.
    pub fn calls(&self) -> Vec<Call> {
        self.lock().calls.clone()
    }

    /// Every [`ParamBackend::slope_drag_began`] so far, in order.
    pub fn slope_drags(&self) -> Vec<BandId> {
        self.lock().slope_drags.clone()
    }

    /// Every [`ParamBackend::choose_step`] asked so far, in order, taken or refused.
    pub fn steps(&self) -> Vec<Scaling> {
        self.lock().steps.clone()
    }

    /// Clears the call log (the snapshot and generation are kept).
    pub fn clear_calls(&self) {
        self.lock().calls.clear();
    }

    /// The current snapshot (same as [`ParamBackend::read_all`]).
    pub fn snapshot(&self) -> EqSnapshot {
        self.lock().snapshot.clone()
    }

    /// Simulates a host-side change (automation, preset load): applies `v`
    /// without logging a [`Call`] and bumps the generation. Returns whether
    /// the value was accepted ([`EqSnapshot::set`]); a rejected value changes
    /// nothing, generation included.
    pub fn host_set(&self, p: ParamId, v: ParamValue) -> bool {
        let mut inner = self.lock();
        let ok = inner.snapshot.set(p, v);
        if ok {
            inner.generation += 1;
        }
        ok
    }

    /// Simulates a host-side replacement of the whole state (preset load):
    /// stores `snapshot` and bumps the generation once.
    pub fn host_replace(&self, snapshot: EqSnapshot) {
        let mut inner = self.lock();
        inner.snapshot = snapshot;
        inner.generation += 1;
    }

    /// Simulates a host restoring a session that names preset `name`: stores it and bumps the
    /// generation.
    pub fn host_set_preset_name(&self, name: Option<&str>) {
        let mut inner = self.lock();
        inner.preset = name.map(str::to_owned);
        inner.generation += 1;
    }

    /// Simulates a host restoring a session that holds the Help menu's `switches`: stores them
    /// and bumps the generation.
    pub fn host_set_display_switches(&self, switches: DisplaySwitches) {
        let mut inner = self.lock();
        inner.switches = switches;
        inner.generation += 1;
    }

    /// `Ok` if every [`Call::Set`] in the log lies between a
    /// [`Call::Begin`] and an [`Call::End`] of the same id, no id is begun
    /// twice without an end in between, every `End` closes an open `Begin`,
    /// and nothing is left open. `Err` describes the first violation.
    pub fn check_bracketed(&self) -> Result<(), String> {
        check_bracketed(&self.calls())
    }

    /// Panics with the violation unless [`MockBackend::check_bracketed`] is `Ok`.
    #[track_caller]
    pub fn assert_bracketed(&self) {
        if let Err(msg) = self.check_bracketed() {
            panic!(
                "unbracketed parameter edits: {msg}\ncalls: {:#?}",
                self.calls()
            );
        }
    }
}

/// The rule behind [`MockBackend::check_bracketed`], on any call list.
pub fn check_bracketed(calls: &[Call]) -> Result<(), String> {
    let mut open: Vec<ParamId> = Vec::new();
    for (i, call) in calls.iter().enumerate() {
        match *call {
            Call::Begin(p) => {
                if open.contains(&p) {
                    return Err(format!("call {i}: Begin({p:?}) while already open"));
                }
                open.push(p);
            }
            Call::Set(p, _) => {
                if !open.contains(&p) {
                    return Err(format!("call {i}: Set({p:?}) outside Begin/End"));
                }
            }
            Call::End(p) => match open.iter().position(|&o| o == p) {
                Some(k) => {
                    open.remove(k);
                }
                None => return Err(format!("call {i}: End({p:?}) without Begin")),
            },
            Call::Resize(..) => {}
        }
    }
    match open.first() {
        Some(p) => Err(format!("Begin({p:?}) never ended")),
        None => Ok(()),
    }
}

impl ParamBackend for MockBackend {
    fn read_all(&self) -> EqSnapshot {
        self.snapshot()
    }

    fn generation(&self) -> u64 {
        self.lock().generation
    }

    fn begin_edit(&self, p: ParamId) {
        let mut inner = self.lock();
        inner.calls.push(Call::Begin(p));
        if inner.open.is_empty() {
            inner.newest_set += 1;
        }
        if !inner.open.contains(&p) {
            inner.open.push(p);
        }
    }

    fn set(&self, p: ParamId, v: ParamValue) {
        let mut inner = self.lock();
        inner.calls.push(Call::Set(p, v));
        // A UI edit is not a host change: no generation bump.
        let _accepted = inner.snapshot.set(p, v);
    }

    fn end_edit(&self, p: ParamId) {
        let mut inner = self.lock();
        inner.calls.push(Call::End(p));
        inner.open.retain(|&o| o != p);
    }

    fn slope_drag_began(&self, band: BandId) {
        self.lock().slope_drags.push(band);
    }

    fn dynamics_live(&self, band: BandId) -> Option<DynamicsLive> {
        self.lock().dynamics_live[band.index()]
    }

    fn sidechain_present(&self) -> bool {
        self.lock().sidechain_present
    }

    fn window_state(&self) -> WindowState {
        self.lock().window
    }

    fn choose_step(&self, scaling: Scaling) -> bool {
        let mut inner = self.lock();
        inner.steps.push(scaling);
        let Some(state) = inner.window.with_scaling(scaling) else {
            return false;
        };
        inner.window = state;
        true
    }

    fn choose_size(&self, size: UiSize) -> WindowState {
        let mut inner = self.lock();
        // Whole UI units for the log; a size that is not one logs 0 (the cast saturates).
        let whole = |v: f64| v.round() as u32;
        inner
            .calls
            .push(Call::Resize(whole(size.width), whole(size.height)));
        inner.window = inner.window.resized(size);
        inner.window
    }

    fn monitor_size(&self) -> Option<PhysicalSize> {
        self.lock().monitor
    }

    fn preset_name(&self) -> Option<String> {
        self.lock().preset.clone()
    }

    fn set_preset_name(&self, name: Option<&str>) {
        // Not a parameter: no call logged, no generation bump.
        self.lock().preset = name.map(str::to_owned);
    }

    fn preset_name_port(&self) -> Arc<dyn PresetNamePort> {
        Arc::new(MockNamePort {
            inner: Arc::clone(&self.inner),
        })
    }

    fn display_switches(&self) -> DisplaySwitches {
        self.lock().switches
    }

    fn set_display_switches(&self, switches: DisplaySwitches) {
        // Not a parameter: no call logged, no generation bump.
        self.lock().switches = switches;
    }

    fn ab_slots(&self) -> AbSlots {
        self.lock().ab.clone()
    }

    fn set_ab_slots(&self, slots: &AbSlots) {
        // Not a parameter: no call logged, no generation bump (C1).
        self.lock().ab.clone_from(slots);
    }

    fn pending_switch(&self) -> Option<PendingSwitch> {
        self.lock().pending_switch.clone()
    }

    fn set_pending_switch(&self, record: Option<&PendingSwitch>) {
        // Not a parameter: no call logged, no generation bump (C1).
        self.lock().pending_switch = record.cloned();
    }

    fn writes_pending(&self) -> bool {
        self.lock().writes_pending
    }

    fn newest_set(&self) -> u64 {
        self.lock().newest_set
    }

    fn set_outcome(&self, set: u64) -> SetOutcome {
        let inner = self.lock();
        if set == 0 || set > inner.newest_set {
            SetOutcome::Superseded
        } else {
            let played = inner.outcomes.iter().find(|&&(s, _)| s == set);
            played.map_or(inner.outcome, |&(_, outcome)| outcome)
        }
    }

    fn take_output_peaks(&self) -> [f32; 2] {
        // Not a parameter: no call logged, no generation bump.
        std::mem::take(&mut self.lock().output_peaks)
    }

    fn output_channels(&self) -> usize {
        self.lock().output_channels
    }

    fn gain_q(&self) -> bool {
        self.lock().gain_q
    }

    fn set_gain_q(&self, on: bool) {
        // Not a parameter: no call logged, no generation bump, no set opened.
        self.lock().gain_q = on;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{BandParam, OutputParam};
    use crate::window::Step;
    use sauceeq_dsp::band::BandId;

    fn freq(i: u8) -> ParamId {
        ParamId::Band(BandId::new(i).expect("id"), BandParam::Freq)
    }

    #[test]
    fn records_calls_in_order_and_applies_sets() {
        let m = MockBackend::default();
        m.begin_edit(freq(0));
        m.set(freq(0), ParamValue::Float(200.0));
        m.set(freq(0), ParamValue::Float(300.0));
        m.end_edit(freq(0));
        // Below the minimum (920 × 384): asked for as is, given the minimum's height.
        let given = m.choose_size(UiSize {
            width: 1000.0,
            height: 300.0,
        });
        assert_eq!(
            m.calls(),
            vec![
                Call::Begin(freq(0)),
                Call::Set(freq(0), ParamValue::Float(200.0)),
                Call::Set(freq(0), ParamValue::Float(300.0)),
                Call::End(freq(0)),
                Call::Resize(1000, 300),
            ]
        );
        assert_eq!(m.read_all().bands[0].params.freq_hz, 300.0);
        let size = m.window_state().size();
        assert_eq!((size.width, size.height), (1000.0, 384.0));
        assert_eq!(given, m.window_state());
        assert_eq!(m.generation(), 0, "UI edits do not bump the generation");
        m.assert_bracketed();
        m.clear_calls();
        assert!(m.calls().is_empty());
    }

    #[test]
    fn clones_share_state() {
        let a = MockBackend::default();
        let b = a.clone();
        b.choose_size(UiSize {
            width: 1400.0,
            height: 800.0,
        });
        let size = a.window_state().size();
        assert_eq!((size.width, size.height), (1400.0, 800.0));
    }

    // A fresh mock is a new instance's window (1312 × 668 at the monitor's
    // default, system scale 1.0, no monitor known); a step the ceiling allows is taken, one past
    // it refused; the monitor is what the test plays.
    #[test]
    fn the_window_choices_and_the_monitor() {
        let m = MockBackend::default();
        let st = m.window_state();
        assert_eq!((st.size().width, st.size().height), (1312.0, 668.0));
        assert_eq!(st.scaling(), Scaling::MonitorDefault);
        assert_eq!(st.system().get(), 1.0);
        assert_eq!(m.monitor_size(), None);
        let s300 = Scaling::Step(Step::from_percent(300).expect("on the list"));
        assert!(m.choose_step(s300));
        assert_eq!(m.window_state().scaling(), s300);
        assert_eq!(m.window_state().physical_size().width, 3936.0, "1312 × 3");
        // A window 3000 UI units wide at 100 % would be 9000 px at 300 %.
        m.set_window_state(WindowState::default().resized(UiSize {
            width: 3000.0,
            height: 700.0,
        }));
        assert!(!m.choose_step(s300), "3000 × 3 = 9000 px: past the ceiling");
        assert_eq!(m.window_state().scaling(), Scaling::MonitorDefault);
        assert!(m.calls().is_empty(), "a step logs no host call");
        // The B2 review's minor 4: each step asked is logged, the refused one too.
        assert_eq!(m.steps(), [s300, s300]);
        let monitor = PhysicalSize {
            width: 2560.0,
            height: 1440.0,
        };
        m.set_monitor_size(Some(monitor));
        assert_eq!(m.monitor_size(), Some(monitor));
    }

    // The mock keeps the preset name in memory; the UI's write logs no
    // call and bumps nothing, a host restore bumps the generation.
    #[test]
    fn keeps_the_preset_name() {
        let m = MockBackend::default();
        assert_eq!(m.preset_name(), None);
        m.set_preset_name(Some("Warm"));
        assert_eq!(m.clone().preset_name().as_deref(), Some("Warm"));
        assert!(m.calls().is_empty() && m.generation() == 0);
        m.host_set_preset_name(None);
        assert_eq!((m.preset_name(), m.generation()), (None, 1));
        let port = m.preset_name_port();
        port.set_preset_name(Some("Air"));
        assert_eq!(
            (m.preset_name().as_deref(), m.generation()),
            (Some("Air"), 1)
        );
        m.set_preset_name(Some("Warm"));
        assert_eq!(port.preset_name().as_deref(), Some("Warm"));
    }

    // All on in a fresh mock (a session without the keys); the UI's write logs
    // no call and bumps nothing, a host restore bumps the generation.
    #[test]
    fn keeps_the_display_switches() {
        use crate::backend::DisplaySwitch;
        let m = MockBackend::default();
        let on = DisplaySwitches {
            auto_range: true,
            previews: true,
            param_box: true,
            hints: true,
            readout: true,
        };
        assert_eq!(m.display_switches(), on);
        let off = on.with(DisplaySwitch::Previews, false);
        m.set_display_switches(off);
        assert_eq!(m.clone().display_switches(), off);
        assert!(m.calls().is_empty() && m.generation() == 0);
        m.host_set_display_switches(on);
        assert_eq!((m.display_switches(), m.generation()), (on, 1));
        for w in [DisplaySwitch::Hints, DisplaySwitch::Readout] {
            m.set_display_switches(on.with(w, false));
            assert!(!m.clone().display_switches().get(w), "{w:?} kept off");
        }
    }

    // A new mock holds A live and B at defaults; the UI's write is
    // kept (a clone, as a second editor on the same instance, reads it), logs no call and bumps
    // no generation; a host change to the live slot leaves the pair alone.
    #[test]
    fn keeps_the_ab_pair() {
        use crate::backend::{AbSlots, SlotLetter};
        let m = MockBackend::default();
        assert_eq!(m.ab_slots().active, SlotLetter::A);
        assert_eq!(m.ab_slots().other, EqSnapshot::default());
        let b = EqSnapshot {
            display_range: crate::backend::DisplayRange::Db6,
            ..EqSnapshot::default()
        };
        let pair = AbSlots {
            active: SlotLetter::B,
            other: b,
        };
        m.set_ab_slots(&pair);
        assert_eq!(m.clone().ab_slots(), pair);
        assert!(m.calls().is_empty() && m.generation() == 0);
        assert!(m.host_set(ParamId::PianoDisplay, ParamValue::Bool(true)));
        assert_eq!(
            m.ab_slots(),
            pair,
            "a host change writes the live slot only"
        );
    }

    // The flag starts clear (every existing test runs on a host that
    // has taken its writes), is shared by clones, and logs no call.
    #[test]
    fn keeps_the_writes_pending_flag() {
        let m = MockBackend::default();
        assert!(!m.writes_pending());
        m.set_writes_pending(true);
        assert!(m.clone().writes_pending());
        m.set_writes_pending(false);
        assert!(!m.writes_pending());
        assert!(m.calls().is_empty() && m.generation() == 0);
    }

    // A begin while nothing is open starts a set (so one
    // `apply_changes_through` is one set, a lone set and end start none); every set sent reports
    // the outcome the test plays, Applied until it plays another; a serial never given is
    // Superseded.
    #[test]
    fn numbers_sets_and_reports_the_outcome_played() {
        let m = MockBackend::default();
        assert_eq!(m.newest_set(), 0);
        assert_eq!(m.set_outcome(0), SetOutcome::Superseded);
        crate::model::apply::apply_changes_through(
            &m,
            &[
                (freq(0), ParamValue::Float(100.0)),
                (freq(1), ParamValue::Float(200.0)),
            ],
        );
        assert_eq!(m.newest_set(), 1, "one call, one set");
        m.begin_edit(freq(0));
        m.begin_edit(freq(1));
        m.end_edit(freq(0));
        m.begin_edit(freq(2));
        assert_eq!(m.newest_set(), 2, "a begin while one is open joins its set");
        m.end_edit(freq(1));
        m.end_edit(freq(2));
        m.set(freq(0), ParamValue::Float(300.0));
        assert_eq!(m.newest_set(), 2, "a set without a begin starts none");
        assert_eq!(m.set_outcome(1), SetOutcome::Applied);
        m.set_host_outcome(SetOutcome::Ignored);
        assert_eq!(
            (m.clone().set_outcome(1), m.set_outcome(2), m.set_outcome(3)),
            (
                SetOutcome::Ignored,
                SetOutcome::Ignored,
                SetOutcome::Superseded
            )
        );
    }

    // One set's outcome played on its own wins over the one played for every
    // set, for that set only; a serial never given stays Superseded. The pending-switch record is
    // kept beside the pair, shared by clones, with no call logged and no generation bump.
    #[test]
    fn plays_one_sets_outcome_and_keeps_the_pending_switch() {
        use crate::backend::{PendingSwitch, SlotLetter};
        let m = MockBackend::default();
        for f in [100.0, 200.0, 300.0] {
            crate::model::apply::apply_changes_through(&m, &[(freq(0), ParamValue::Float(f))]);
        }
        m.set_host_outcome(SetOutcome::Pending);
        m.set_outcome_of(2, SetOutcome::Mixed);
        m.set_outcome_of(2, SetOutcome::Ignored);
        m.set_outcome_of(9, SetOutcome::Applied);
        let outcomes = [1, 2, 3, 9].map(|s| m.set_outcome(s));
        use SetOutcome::{Ignored, Pending, Superseded};
        assert_eq!(outcomes, [Pending, Ignored, Pending, Superseded]);
        m.clear_calls();
        assert_eq!(m.pending_switch(), None, "none in a new mock");
        let record = PendingSwitch {
            left: SlotLetter::A,
            entered: EqSnapshot::default(),
        };
        m.set_pending_switch(Some(&record));
        assert_eq!(m.clone().pending_switch(), Some(record));
        m.set_pending_switch(None);
        assert_eq!(m.pending_switch(), None);
        assert!(m.calls().is_empty() && m.generation() == 0);
    }

    #[test]
    fn assert_bracketed_catches_unbracketed_set() {
        let m = MockBackend::default();
        m.set(freq(0), ParamValue::Float(200.0));
        let err = m.check_bracketed().expect_err("must be caught");
        assert!(err.contains("outside Begin/End"), "{err}");
    }

    #[test]
    #[should_panic(expected = "unbracketed parameter edits")]
    fn assert_bracketed_panics_on_unbracketed_set() {
        let m = MockBackend::default();
        m.set(freq(0), ParamValue::Float(200.0));
        m.assert_bracketed();
    }

    #[test]
    fn bracketing_is_per_id() {
        let gain = ParamId::Output(OutputParam::Gain);
        // Set on a different id than the open one.
        let calls = [
            Call::Begin(freq(0)),
            Call::Set(gain, ParamValue::Float(1.0)),
            Call::End(freq(0)),
        ];
        assert!(check_bracketed(&calls).is_err());
        // Set after End.
        let calls = [
            Call::Begin(freq(0)),
            Call::End(freq(0)),
            Call::Set(freq(0), ParamValue::Float(1.0)),
        ];
        assert!(check_bracketed(&calls).is_err());
        // Unclosed, double begin, stray end.
        assert!(check_bracketed(&[Call::Begin(freq(0))]).is_err());
        assert!(check_bracketed(&[Call::Begin(freq(0)), Call::Begin(freq(0))]).is_err());
        assert!(check_bracketed(&[Call::End(freq(0))]).is_err());
        // Interleaved gestures on different ids are fine.
        let calls = [
            Call::Begin(freq(0)),
            Call::Begin(gain),
            Call::Set(freq(0), ParamValue::Float(1.0)),
            Call::Set(gain, ParamValue::Float(1.0)),
            Call::End(freq(0)),
            Call::End(gain),
        ];
        assert_eq!(check_bracketed(&calls), Ok(()));
    }

    // The switch is off in a fresh mock, as in a new
    // instance (measured); the UI's write is kept (a clone, as a second editor on the same
    // instance, reads it) and a host sees nothing of it — no begin / set / end, no generation
    // bump, no set opened, no parameter changed. A host state load leaves it as it was.
    #[test]
    fn the_gain_q_switch_is_kept_and_reaches_no_host() {
        let m = MockBackend::default();
        assert!(!m.gain_q(), "off in a new instance");
        m.set_gain_q(true);
        assert!(m.clone().gain_q());
        assert_eq!(m.calls(), [], "no begin / set / end");
        assert_eq!((m.generation(), m.newest_set()), (0, 0));
        assert_eq!(m.read_all(), EqSnapshot::default(), "no parameter");
        m.host_replace(EqSnapshot::default());
        assert!(m.gain_q(), "a host state load leaves it");
        // Inside an open gesture: the gesture's log is its own, the set the same one.
        m.clear_calls();
        m.begin_edit(freq(0));
        let set = m.newest_set();
        m.set_gain_q(false);
        m.end_edit(freq(0));
        assert_eq!(m.calls(), [Call::Begin(freq(0)), Call::End(freq(0))]);
        assert_eq!((m.newest_set(), m.gain_q()), (set, false));
        m.assert_bracketed();
    }

    /// The live-values port: `None` for every band of a fresh mock; each band reports what
    /// `set_dynamics_live` stored for it and no other band's; nothing reaches the host.
    #[test]
    fn dynamics_live_is_none_until_set_per_band() {
        let m = MockBackend::default();
        let band = |i: u8| BandId::new(i).expect("id");
        assert!((0..24).all(|i| m.dynamics_live(band(i)).is_none()));
        let b3 = DynamicsLive {
            move_db: -4.5,
            level_dbfs: -18.0,
            threshold_dbfs: -30.0,
        };
        let b24 = DynamicsLive {
            move_db: 2.0,
            level_dbfs: -6.0,
            threshold_dbfs: -12.5,
        };
        m.set_dynamics_live(band(2), Some(b3));
        m.set_dynamics_live(band(23), Some(b24));
        assert_eq!(m.clone().dynamics_live(band(2)), Some(b3));
        assert_eq!(m.dynamics_live(band(23)), Some(b24));
        let mut others = (0..24).filter(|i| ![2, 23].contains(i));
        assert!(others.all(|i| m.dynamics_live(band(i)).is_none()));
        m.set_dynamics_live(band(2), None);
        assert_eq!(m.dynamics_live(band(2)), None, "cleared");
        assert_eq!(m.dynamics_live(band(23)), Some(b24));
        assert_eq!(m.calls(), [], "no host call");
        assert_eq!(m.generation(), 0, "no generation bump");
    }

    /// A fresh mock plays a host that gives a sidechain (so every scene and test that sets
    /// nothing is unchanged); `set_sidechain_present(false)` plays one that gives none, shared by
    /// clones; nothing reaches the host.
    #[test]
    fn sidechain_present_until_set_false() {
        let m = MockBackend::default();
        assert!(m.sidechain_present(), "a fresh mock has a sidechain");
        m.set_sidechain_present(false);
        assert!(!m.clone().sidechain_present());
        m.set_sidechain_present(true);
        assert!(m.sidechain_present());
        assert_eq!(m.calls(), [], "no host call");
        assert_eq!(m.generation(), 0, "no generation bump");
    }

    #[test]
    fn host_set_bumps_generation_without_logging() {
        let m = MockBackend::default();
        assert_eq!(m.generation(), 0);
        assert!(m.host_set(freq(2), ParamValue::Float(5000.0)));
        assert_eq!(m.generation(), 1);
        assert!(m.calls().is_empty());
        assert_eq!(m.read_all().bands[2].params.freq_hz, 5000.0);
        m.host_replace(EqSnapshot::default());
        assert_eq!(m.generation(), 2);
        assert_eq!(m.read_all(), EqSnapshot::default());
    }

    #[test]
    fn rejected_host_set_changes_nothing() {
        let m = MockBackend::default();
        assert!(m.host_set(freq(0), ParamValue::Float(250.0)));
        let generation = m.generation();
        let before = m.read_all();
        // Wrong type, NaN, bad enum index: all rejected.
        assert!(!m.host_set(freq(0), ParamValue::Bool(true)));
        assert!(!m.host_set(freq(0), ParamValue::Float(f64::NAN)));
        assert!(!m.host_set(ParamId::DisplayRange, ParamValue::Int(9)));
        assert_eq!(m.generation(), generation, "no bump on rejection");
        assert_eq!(m.read_all(), before);
        assert!(m.calls().is_empty());
    }
}
