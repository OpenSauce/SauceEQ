//! The output drawer's controls on the app side (#13): what the output knob, the Depth slider and
//! the three toggles change, and the drawer's look. A child of `app`, so it reaches the undo gate
//! and its owners without making them public.
//!
//! - **The output knob**: the band knobs' pure machine (`knob::interaction`:
//!   drag, Shift fine, Ctrl+click or double-click, wheel) on the output gain through [`knob`]'s map (C21: 0 dB
//!   at the centre, silence to +36 dB), its own owner [`Owner::OutputPanel`]. A drag is one host
//!   gesture and one undo state (begun at its first change, ended on its release, also through a
//!   window leave, C1); Ctrl+press or a double-click's second press: 0 dB as one whole gesture,
//!   nothing when already there, and no turn until the release; the
//!   wheel: one gesture and one undo state per event, as the band knobs (C20, decided). Each knob
//!   or Depth press first ends whatever drawer gesture is still open (its release lost, C2 / C19:
//!   the knob's turn and Depth share the owner, so neither may run into the other), and a
//!   gesture another source has closed (the bar's drag, Undo) takes no more values.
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
//!   is ended by the next press (C2: `Input::Cancel` first). Ctrl+press, or the second press of
//!   a double-click (the knob's window, `knob::constants::DOUBLE_CLICK_MS`): any lost gesture
//!   ended first, then 100 % as one whole gesture, nothing when already there (the bar's
//!   `Reset` pattern, as a knob's reset); that press starts no drag. A press is the second of a
//!   double-click by the app's one rule (`widgets::pairing`: under 500 ms, at most 1 px from the
//!   first on each axis); a press whose drag changed the value (the knob's turn began, Depth
//!   passed its threshold) never starts a pair, so a quick press after a drag is a fresh press.
//!   The knob and Depth pair their presses apart: a press on one breaks a double-click on the
//!   other. A press without a drag changes
//!   nothing (our own rule, not the reference's;
//!   call 2). The wheel: 2 % a notch (our own rule; call 2), one gesture and one undo
//!   state per event (C18's default, as the band knobs; kept by C20's decision).
//! - **The wheel while a drawer press is held** (P4b review K-2, decided: guard): a notch on the
//!   knob or on Depth does nothing while either control's press is held (the layer routes the
//!   wheel to the control under the pointer, not the held one); the held drag goes on as it was.

use std::time::Instant;

use iced::{Point, keyboard, mouse};

use super::{Owner, SauceApp};
use crate::backend::{OutputParam, ParamId, ParamValue};
use crate::bar::output::OUTPUT_GAIN_RESET_DB;
use crate::entry::output::OutputField;
use crate::entry::{self, Then};
use crate::graph::interaction::Action;
use crate::hoverpanel::output::OutputLook;
use crate::hoverpanel::output::knob;
use crate::hoverpanel::output::slider::{self, DepthDrag, DepthStep};
use crate::hoverpanel::{Control, Input};
use crate::knob::interaction as machine;
use crate::knob::{KnobAction, KnobConstants, KnobEvent, KnobState, Modifiers};
use crate::widgets::pairing::Pairing;

/// The Depth host parameter.
const DEPTH: ParamId = ParamId::Output(OutputParam::GainScale);
/// The output gain host parameter.
const GAIN: ParamId = ParamId::Output(OutputParam::Gain);

/// The output drawer's app-side state: the Depth press held, if any; the knob's machine, the
/// knob's and Depth's press pairings (`widgets::pairing`).
#[derive(Debug)]
pub(super) struct OutputPanel {
    depth: Option<DepthDrag>,
    knob: KnobState,
    clicks: Pairing,
    depth_clicks: Pairing,
    /// The presses on the two numbers (`Control::GainValue` / `DepthValue`), and the number the
    /// last one landed on: a double-click on a number opens its field.
    value_clicks: Pairing,
    value_last: Option<Control>,
}

impl Default for OutputPanel {
    fn default() -> Self {
        Self {
            depth: None,
            knob: KnobState::new(knob::ZERO_DB_AT),
            clicks: Pairing::default(),
            depth_clicks: Pairing::default(),
            value_clicks: Pairing::default(),
            value_last: None,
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
            } => self.knob_press(at, pos, knob_mods(mods)),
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
                at,
                pos,
                mods,
                ..
            } => self.depth_press(at, pos, mods.command()),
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
            Input::Press {
                control: control @ (Control::GainValue | Control::DepthValue),
                at,
                pos,
                ..
            } => self.value_press(control, at, pos),
            Input::Release {
                control,
                on: Some(on),
                ..
            } if on == control => self.output_toggle(control),
            _ => {}
        }
    }

    /// A left press on a number at `pos` at `at`: a knob turn and any Depth gesture still open
    /// are ended (their release lost, C2 / C19), the knob's and Depth's pairings broken; the
    /// second press of a double-click on the same number (`widgets::pairing`) opens its field.
    /// A single press changes nothing.
    fn value_press(&mut self, control: Control, at: Instant, pos: Point) {
        self.knob_event(KnobEvent::Release);
        self.depth_end();
        self.output_panel.clicks = Pairing::default();
        self.output_panel.depth_clicks = Pairing::default();
        let panel = &mut self.output_panel;
        let same = panel.value_last.replace(control) == Some(control);
        let paired = panel.value_clicks.press(mouse::Button::Left, pos, at) && same;
        if paired {
            let field = match control {
                Control::DepthValue => OutputField::Depth,
                _ => OutputField::Gain,
            };
            self.open_output_entry(field);
        }
    }

    /// Opens `field`'s typed field in the output drawer on its number as shown, selected
    /// (`entry::output::open`); nothing where the layout gives it no place, or while the save
    /// field is open. A band's value field closes (only one field is open at a time).
    pub(super) fn open_output_entry(&mut self, field: OutputField) {
        if self.save_field.is_some() {
            return;
        }
        let output = &self.state.snapshot.output;
        if let Some(open) = entry::output::open(self.regions, output, field) {
            self.entry = None;
            self.output_entry = Some(open);
        }
    }

    /// The open output field's events (`entry::output::handle`): text kept as typed, nothing
    /// applied; a commit applied first as one whole gesture and one undo state
    /// ([`Self::drawer_whole`]: nothing when the value is already there), then the field closes,
    /// stays (invalid text, selected again) or Tab opens the drawer's next field.
    pub(super) fn on_output_entry(&mut self, event: entry::output::Event) {
        use entry::output::Event;
        let regions = self.regions;
        let Some(open) = self.output_entry.as_mut() else {
            return;
        };
        let handled = match event {
            Event::Input(text) => return open.set_text(text),
            Event::Field(event) => entry::output::handle(open, regions, &event),
            Event::Away => entry::output::away(open, regions),
        };
        if let Some((field, v)) = handled.apply {
            self.drawer_whole(field.param(), v);
        }
        let output = &self.state.snapshot.output;
        let keep = match handled.then {
            Then::Stay => true,
            Then::Close => false,
            Then::Tab(direction) => (self.output_entry.as_mut())
                .is_some_and(|open| entry::output::tab(open, regions, output, direction)),
        };
        if !keep {
            self.output_entry = None;
        }
    }

    /// A double-click on the bar's number of `field` (`OutputEvent::Field`): the drawer opens
    /// with that field open. A drawer already open stays open; one the double-click's first
    /// click closed (its toggle) opens again, so the net result is always the drawer open with
    /// the field open. Nothing where the layout gives the field no place (the bar's click
    /// already did what it does).
    pub(super) fn open_output_entry_from_bar(&mut self, field: OutputField, at: Instant) {
        use crate::hoverpanel::{Event, Which};
        if self.save_field.is_some() || entry::output::place(self.regions, field).is_none() {
            return;
        }
        if !self.hover.panels().sticky(Which::Output) {
            let which = Which::Output;
            self.hover.update(Event::Click { which, at });
        }
        self.open_output_entry(field);
    }

    /// Whether the open output field `open` must close untouched: the drawer is no longer open,
    /// or the field has no place in this window.
    pub(super) fn output_entry_stale(&self, open: &entry::output::Open) -> bool {
        let drawer_gone = !self.hover.panels().sticky(crate::hoverpanel::Which::Output);
        drawer_gone || entry::output::rect(self.regions, self.window, open).is_none()
    }

    /// The open output gain or Depth field.
    #[must_use]
    pub fn output_entry(&self) -> Option<&entry::output::Open> {
        self.output_entry.as_ref()
    }

    /// Whether a knob or Depth press is held: the drawer then takes no wheel (K-2).
    fn drawer_held(&self) -> bool {
        self.output_panel.depth.is_some() || self.output_panel.knob.dragging.is_some()
    }

    /// The drawer control whose press is held, if any: the knob while its turn is held, Depth
    /// while its press is (the value tooltip stays on it, issue #36).
    pub(super) fn drawer_held_control(&self) -> Option<Control> {
        if self.output_panel.knob.dragging.is_some() {
            Some(Control::OutputKnob)
        } else {
            self.output_panel.depth.is_some().then_some(Control::Depth)
        }
    }

    /// A left press on the slider at `pos` at `at`: a knob turn and any Depth gesture still open
    /// are ended (their release lost; C2, C19); Ctrl or a double-click's second press resets to
    /// 100 %, otherwise the press may become a drag.
    fn depth_press(&mut self, at: Instant, pos: Point, ctrl: bool) {
        self.knob_event(KnobEvent::Release);
        self.depth_end();
        self.output_panel.clicks = Pairing::default();
        self.output_panel.value_clicks = Pairing::default();
        let double = (self.output_panel.depth_clicks).press(mouse::Button::Left, pos, at);
        if ctrl || double {
            self.depth_whole(slider::DEPTH_RESET);
        } else {
            let scale = self.state.snapshot.output.gain_scale;
            self.output_panel.depth = Some(DepthDrag::press(pos.x, scale));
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
                // A press that drags is no first click of a double-click.
                self.output_panel.depth_clicks = Pairing::default();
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

    /// A left press on the knob at `pos` at `at`: a knob turn still open (its release lost) and
    /// any Depth gesture are ended first (C2, C19), the machine takes the gain's travel as it is
    /// now, then the press with its click count (2 when it pairs with the knob's last press).
    fn knob_press(&mut self, at: Instant, pos: Point, mods: Modifiers) {
        self.knob_event(KnobEvent::Release);
        self.depth_end();
        self.knob_sync();
        self.output_panel.depth_clicks = Pairing::default();
        self.output_panel.value_clicks = Pairing::default();
        let paired = self.output_panel.clicks.press(mouse::Button::Left, pos, at);
        let clicks = if paired { 2 } else { 1 };
        let y = pos.y;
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
                KnobAction::EndEdit => {
                    // A turn that changed the gain is no first click of a double-click.
                    self.output_panel.clicks = Pairing::default();
                    self.drawer_end(GAIN);
                }
                KnobAction::ResetToDefault => self.drawer_whole(GAIN, OUTPUT_GAIN_RESET_DB),
                // The machine never asks for entry (a double-click resets); the knob shows no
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
