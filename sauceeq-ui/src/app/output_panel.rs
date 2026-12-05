//! The output drawer's controls on the app side (#13): what the output knob, the Depth slider and
//! the three toggles change, and the drawer's look. A child of `app`, so it reaches the undo gate
//! and its owners without making them public.
//!
//! - **The output knob**: the band knobs' pure machine (`knob::interaction`:
//!   drag, Shift fine, Ctrl+click, wheel) on the output gain through [`knob`]'s map (C21: 0 dB
//!   at the centre, silence to +36 dB), its own owner [`Owner::OutputPanel`]. A drag is one host
//!   gesture and one undo state (begun at its first change, ended on its release, also through a
//!   window leave, C1); Ctrl+press: 0 dB as one whole gesture, nothing when already there; the
//!   wheel: one gesture and one undo state per event, as the band knobs (C20, decided). Each knob
//!   or Depth press first ends whatever drawer gesture is still open (its release lost, C2 / C19:
//!   the knob's turn and Depth share the owner, so neither may run into the other), and a
//!   gesture another source has closed (the bar's drag, Undo) takes no more values. A
//!   double-click (the machine's typed-entry request) does nothing: typed entry of the output
//!   value is not 0.3 (answers 2, C21).
//! - **Phase invert, Auto gain:** a click (a left press and its release on the same toggle,
//!   `controls::Acts::OnClick`) flips the host parameter as one bracketed gesture and one undo
//!   state ([`UndoGate::change`]; H-PANELS 7, #13).
//! - **Meter:** a click flips the metering switch: saved through the backend, bracketed, not a
//!   host parameter (the backend keeps it in its UI map), **no undo state** (answer 1, call 3);
//!   off hides the meter, as measured on the reference.
//! - **Depth** ([`slider`]'s law), its own owner [`Owner::OutputPanel`] (never `Owner::Bar`,
//!   review condition 5), following `on_bar_output`'s rules (the review's C17): the host gesture
//!   begins at the drag threshold, each move's value is recorded into the open gesture, the
//!   release ends it — one undo state per drag; a value whose gesture another source has closed
//!   is dropped. A window leave does not end it (C1: the layer keeps the press); a lost release
//!   is ended by the next press (C2: `Input::Cancel` first). Ctrl+press: any lost gesture
//!   ended first, then 100 % as one whole gesture, nothing when already there (the bar's
//!   `Reset` pattern; Ctrl+click resets a knob to its default). A press without a drag changes
//!   nothing (our own rule, not the reference's;
//!   call 2). The wheel: 2 % a notch (our own rule; call 2), one gesture and one undo
//!   state per event (C18's default, as the band knobs; kept by C20's decision).
//! - **The wheel while a drawer press is held** (P4b review K-2, decided: guard): a notch on the
//!   knob or on Depth does nothing while either control's press is held (the layer routes the
//!   wheel to the control under the pointer, not the held one); the held drag goes on as it was.

use std::time::Instant;

use iced::{keyboard, mouse};

use super::{Owner, SauceApp};
use crate::backend::{OutputParam, ParamId, ParamValue};
use crate::bar::output::OUTPUT_GAIN_RESET_DB;
use crate::graph::interaction::Action;
use crate::hoverpanel::output::OutputLook;
use crate::hoverpanel::output::knob;
use crate::hoverpanel::output::slider::{self, DepthDrag, DepthStep};
use crate::hoverpanel::{Control, Input};
use crate::knob::interaction::{self as machine, ClickCounter};
use crate::knob::{KnobAction, KnobConstants, KnobEvent, KnobState, Modifiers};

/// The Depth host parameter.
const DEPTH: ParamId = ParamId::Output(OutputParam::GainScale);
/// The output gain host parameter.
const GAIN: ParamId = ParamId::Output(OutputParam::Gain);

/// The output drawer's app-side state: the Depth press held, if any; the knob's machine, its
/// click counter and the counter's time origin (the first knob press).
#[derive(Debug)]
pub(super) struct OutputPanel {
    depth: Option<DepthDrag>,
    knob: KnobState,
    clicks: ClickCounter,
    epoch: Option<Instant>,
}

impl Default for OutputPanel {
    fn default() -> Self {
        Self {
            depth: None,
            knob: KnobState::new(knob::ZERO_DB_AT),
            clicks: ClickCounter::default(),
            epoch: None,
        }
    }
}

/// The knob machine's modifiers: Shift fine, Ctrl (Cmd on macOS) the reset.
fn knob_mods(mods: keyboard::Modifiers) -> Modifiers {
    Modifiers {
        shift: mods.shift(),
        command: mods.command(),
    }
}

impl SauceApp {
    /// An output drawer control's `input` (`Message::Drawer`; module text).
    pub(super) fn on_output_panel(&mut self, input: Input) {
        match input {
            Input::Press {
                control: Control::OutputKnob,
                at,
                pos,
                mods,
                ..
            } => self.knob_press(at, pos.y, knob_mods(mods)),
            // No speed term: the speed curve is the identity until it is measured
            // (`knob::constants::speed_gain`), and a move carries no time.
            Input::Move {
                control: Control::OutputKnob,
                pos,
                mods,
            } => self.knob_event(KnobEvent::Move {
                y: pos.y,
                dt_s: 0.0,
                mods: knob_mods(mods),
            }),
            Input::Release {
                control: Control::OutputKnob,
                ..
            }
            | Input::Cancel {
                control: Control::OutputKnob,
            } => self.knob_event(KnobEvent::Release),
            Input::Wheel {
                control: Control::OutputKnob,
                delta,
                mods,
            } if !self.drawer_held() => {
                let notches = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => f64::from(y),
                    mouse::ScrollDelta::Pixels { y, .. } => {
                        f64::from(y) / KnobConstants::default().wheel_px_per_notch
                    }
                };
                self.knob_sync();
                let mods = knob_mods(mods);
                self.knob_event(KnobEvent::Wheel { notches, mods });
            }
            Input::Press {
                control: Control::Depth,
                pos,
                mods,
                ..
            } => self.depth_press(pos.x, mods.command()),
            Input::Move {
                control: Control::Depth,
                pos,
                mods,
            } => self.depth_move(pos.x, mods.shift()),
            Input::Release {
                control: Control::Depth,
                ..
            }
            | Input::Cancel {
                control: Control::Depth,
            } => self.depth_end(),
            Input::Wheel {
                control: Control::Depth,
                delta,
                mods,
            } => {
                let scale = self.state.snapshot.output.gain_scale;
                let next = slider::wheel(scale, delta, mods.shift());
                if let Some(v) = next.filter(|_| !self.drawer_held()) {
                    self.depth_whole(v);
                }
            }
            Input::Release {
                control,
                on: Some(on),
                ..
            } if on == control => self.output_toggle(control),
            _ => {}
        }
    }

    /// Whether a knob or Depth press is held: the drawer then takes no wheel (K-2).
    fn drawer_held(&self) -> bool {
        self.output_panel.depth.is_some() || self.output_panel.knob.dragging.is_some()
    }

    /// A left press on the slider: a knob turn and any Depth gesture still open are ended (their
    /// release lost; C2, C19); Ctrl resets to 100 %, otherwise the press may become a drag.
    fn depth_press(&mut self, x: f32, ctrl: bool) {
        self.knob_event(KnobEvent::Release);
        self.depth_end();
        if ctrl {
            self.depth_whole(slider::DEPTH_RESET);
        } else {
            let scale = self.state.snapshot.output.gain_scale;
            self.output_panel.depth = Some(DepthDrag::press(x, scale));
        }
    }

    /// The held slider press moved to column `x`: the gesture begins at the threshold, then a
    /// value per move.
    fn depth_move(&mut self, x: f32, fine: bool) {
        let Some(drag) = self.output_panel.depth.as_mut() else {
            return;
        };
        let v = match drag.moved(x, fine) {
            None => return,
            Some(DepthStep::Start(v)) => {
                let begin = [Action::BeginGesture(vec![DEPTH])];
                let backend = self.backend.as_ref();
                self.undo
                    .apply(Owner::OutputPanel, &begin, &mut self.state, backend);
                v
            }
            Some(DepthStep::To(v)) => v,
        };
        self.depth_value(v);
    }

    /// The slider press ended (released, cancelled, or lost and ended by the next press): its
    /// gesture ends — dropped when another source closed it, or when none began.
    fn depth_end(&mut self) {
        self.output_panel.depth = None;
        self.drawer_end(DEPTH);
    }

    /// `v` into the open Depth gesture ([`SauceApp::drawer_value`]).
    fn depth_value(&mut self, v: f64) {
        self.drawer_value(DEPTH, v);
    }

    /// The Depth to `v` as one whole gesture ([`SauceApp::drawer_whole`]).
    fn depth_whole(&mut self, v: f64) {
        self.drawer_whole(DEPTH, v);
    }

    /// A left press on the knob at `at`, row `y`: a knob turn still open (its release lost) and
    /// any Depth gesture are ended first (C2, C19), the machine takes the gain's travel as it is
    /// now, then the press with its click count.
    fn knob_press(&mut self, at: Instant, y: f32, mods: Modifiers) {
        self.knob_event(KnobEvent::Release);
        self.depth_end();
        self.knob_sync();
        let epoch = *self.output_panel.epoch.get_or_insert(at);
        let t_ms = at.saturating_duration_since(epoch).as_secs_f64() * 1000.0;
        let consts = KnobConstants::default();
        let clicks = self.output_panel.clicks.press(t_ms, &consts);
        self.knob_event(KnobEvent::Press { y, mods, clicks });
    }

    /// Between turns the machine's travel follows the gain (a host change, Undo, the bar's drag).
    fn knob_sync(&mut self) {
        if self.output_panel.knob.dragging.is_none() {
            let gain = self.state.snapshot.output.gain_db;
            self.output_panel.knob.normalised = knob::normalised_of(gain);
        }
    }

    /// `event` through the knob's machine, its actions onto the output gain (module text).
    fn knob_event(&mut self, event: KnobEvent) {
        let consts = KnobConstants::default();
        let (next, actions) = machine::handle(self.output_panel.knob, event, &consts);
        self.output_panel.knob = next;
        for action in actions {
            match action {
                KnobAction::BeginEdit => {
                    let begin = [Action::BeginGesture(vec![GAIN])];
                    let backend = self.backend.as_ref();
                    self.undo
                        .apply(Owner::OutputPanel, &begin, &mut self.state, backend);
                }
                KnobAction::Set(n) => self.drawer_value(GAIN, knob::written_db(n)),
                KnobAction::EndEdit => self.drawer_end(GAIN),
                KnobAction::ResetToDefault => self.drawer_whole(GAIN, OUTPUT_GAIN_RESET_DB),
                // Typed entry of the output value is not 0.3 (answers 2); the knob shows no
                // hover readout (its tooltip belongs to the planned tooltips work).
                KnobAction::RequestTextEntry | KnobAction::Hover(_) => {}
            }
        }
    }

    /// The drawer's gesture on `p` ends — dropped when another source closed it, or when none
    /// began.
    fn drawer_end(&mut self, p: ParamId) {
        let end = [Action::EndGesture(vec![p])];
        let backend = self.backend.as_ref();
        self.undo
            .apply(Owner::OutputPanel, &end, &mut self.state, backend);
    }

    /// `v` into the drawer's open gesture on `p`: dropped unless the gesture is this owner's and
    /// still holds `p` (C17, C19), or when `p` is already there.
    fn drawer_value(&mut self, p: ParamId, v: f64) {
        let v = ParamValue::Float(v);
        let open = self.undo.owner == Some(Owner::OutputPanel) && self.undo.open.contains(&p);
        if !open || self.state.snapshot.get(p).same_as(v) {
            return;
        }
        let before = self.state.snapshot.clone();
        if self.state.snapshot.set(p, v) {
            self.backend.set(p, v);
            self.undo.record(&mut self.state, &before);
        }
    }

    /// `p` to `v` as one whole gesture (begin, the value, end: one undo state), nothing when
    /// already there.
    fn drawer_whole(&mut self, p: ParamId, v: f64) {
        if self.state.snapshot.get(p).same_as(ParamValue::Float(v)) {
            return;
        }
        let begin = [Action::BeginGesture(vec![p])];
        let backend = self.backend.as_ref();
        self.undo
            .apply(Owner::OutputPanel, &begin, &mut self.state, backend);
        self.drawer_value(p, v);
        self.drawer_end(p);
    }

    /// A click on a toggle: its switch flipped as one bracketed one-shot. Phase invert and Auto
    /// gain make one undo state; Meter is saved through the backend, bracketed, not a host
    /// parameter, **no undo state** (answer 1, call 3); off hides the meter.
    fn output_toggle(&mut self, control: Control) {
        if control == Control::Meter {
            let id = ParamId::Output(OutputParam::Metering);
            let on = ParamValue::Bool(!self.state.snapshot.output.metering);
            self.state.snapshot.set(id, on);
            crate::model::apply::apply_changes_through(self.backend.as_ref(), &[(id, on)]);
            return;
        }
        let backend = self.backend.as_ref();
        self.undo.change(&mut self.state, backend, |eq| {
            let o = &mut eq.snapshot.output;
            match control {
                Control::PhaseInvert => o.phase_invert = !o.phase_invert,
                Control::AutoGain => o.auto_gain = !o.auto_gain,
                _ => {}
            }
        });
    }
}

/// What the output drawer's inside is drawn from, read from `app`'s snapshot.
pub(super) fn look(app: &SauceApp) -> OutputLook {
    let o = &app.state.snapshot.output;
    OutputLook {
        gain_db: o.gain_db,
        gain_scale: o.gain_scale,
        phase_invert: o.phase_invert,
        auto_gain: o.auto_gain,
        metering: o.metering,
    }
}
