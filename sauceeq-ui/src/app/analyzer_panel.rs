//! The analyzer drawer's controls on the app side (#12): what a press, a click or a cancel on
//! Pre, Post, Freeze or a setting value changes, and the drawer's look. A child of `app`, so it
//! reaches the undo gate and its owners without making them public.
//!
//! - **Pre, Post**: a click (press and release on the same well,
//!   `controls::Acts::OnClick`) toggles the source through [`UndoGate::change`]: one undo state,
//!   written through the backend (saved with the session: UI-only ids, `backend.rs` `ui_key`), so
//!   it dims the preset name as any undo state does (answer 3). Both off: the bar's analyzer value
//!   reads "Off" (`bar::Sources::text`).
//! - **Freeze** (P2a): the press turns it on at once inside a held gesture of its own
//!   ([`Owner::Hold`], shared with ⏻; from on, nothing changes yet); the release ends it (kept,
//!   one undo state) or takes it back with no trace, by the press machine ([`FreezeHold`], its
//!   rules and the INFERRED one there); from on, any release turns it off with one undo state, a
//!   cancel leaves it on with none (call 1); from off, a cancel takes it back. The review's C13: a Freeze press first takes back a held ⏻; any
//!   other drawer press resolves a held Freeze first (taken back, as its `lost` cancel does,
//!   C2); a held Freeze whose gesture another source closed meanwhile (a ⏻ press, a one-shot
//!   change, Undo) is already resolved — kept as that source left it — and its release or cancel
//!   changes nothing more, so the value and the history always agree.
//! - **The setting values** (P2b-1): a press on one resolves a held Freeze first (C13) and opens
//!   its choice list (`menus::analyzer`; a press on another value while one is open closes that
//!   one first, by the list's press-outside rule). A row chosen sets the setting through
//!   [`UndoGate::change`], the path Pre and Post take: one host-visible change, one undo state
//!   (none for the current value), the list closed, the drawer left open. A choice for a list
//!   already closed (a stale message) does nothing.

use iced::Element;

use super::{Message, Owner, SauceApp, UndoGate};
use crate::backend::{AnalyzerParam, ParamBackend, ParamId, ParamValue};
use crate::graph::interaction::Action;
use crate::hoverpanel::Control;
use crate::hoverpanel::analyzer::AnalyzerLook;
use crate::hoverpanel::analyzer::freeze::Released;
use crate::hoverpanel::{Input, Phase, Which};
use crate::menus::analyzer as list;
use crate::model::EqState;

pub(super) use crate::hoverpanel::analyzer::freeze::FreezeHold;

/// Freeze's parameter (a UI-only id, saved with the session).
const FREEZE: ParamId = ParamId::Analyzer(AnalyzerParam::Freeze);

impl SauceApp {
    /// An analyzer drawer control's `input` (`Message::Drawer`).
    pub(super) fn on_analyzer_panel(&mut self, input: Input) {
        match input {
            Input::Press {
                control: Control::Freeze,
                at,
                ..
            } => self.press_freeze(at),
            Input::Press {
                control: Control::Setting(setting),
                ..
            } => {
                self.cancel_freeze();
                self.analyzer_list.open(setting);
            }
            // C13: any other press on the drawer resolves a held Freeze first.
            Input::Press { .. } => self.cancel_freeze(),
            // Time only, wherever it lands (`freeze::RELEASE_COUNTS_ANYWHERE`, INFERRED).
            Input::Release {
                control: Control::Freeze,
                at,
                ..
            } => self.release_freeze(at),
            Input::Release {
                control: control @ (Control::Pre | Control::Post),
                on,
                ..
            } if on == Some(control) => self.toggle_source(control),
            Input::Cancel {
                control: Control::Freeze,
            } => self.cancel_freeze(),
            _ => {}
        }
    }

    /// The setting whose choice list shows (open on a live drawer), as the drawer draws it.
    #[must_use]
    #[cfg(test)]
    pub(crate) fn analyzer_list_open(&self) -> Option<crate::hoverpanel::controls::Setting> {
        look(self).list_open
    }

    /// The setting whose choice list the app holds open, whether or not its drawer is live.
    #[must_use]
    #[cfg(test)]
    pub(crate) fn analyzer_list_held(&self) -> Option<crate::hoverpanel::controls::Setting> {
        self.analyzer_list.setting()
    }

    /// What the analyzer drawer's inside is drawn from ([`look`]).
    #[must_use]
    #[cfg(test)]
    pub(crate) fn analyzer_look(&self) -> AnalyzerLook {
        look(self)
    }

    /// The choice list's `event` (`Message::AnalyzerList`).
    pub(super) fn on_analyzer_list(&mut self, event: list::Event) {
        match event {
            list::Event::Dismiss => self.analyzer_list.close(),
            list::Event::Choose(setting, row) if self.analyzer_list.setting() == Some(setting) => {
                self.analyzer_list.close();
                let backend = self.backend.as_ref();
                self.undo.change(&mut self.state, backend, |eq| {
                    list::choose(&mut eq.snapshot.analyzer, setting, row);
                });
            }
            list::Event::Choose(..) => {}
        }
    }

    /// The open choice list closed once its drawer is not live (rule 2: it closes with its
    /// drawer), so a drawer shown again shows none and nothing reads a list no one sees; run
    /// after every message. The opening click's own frame (fading in at α 0, not live yet, but
    /// opened: `sticky`) keeps it — the drawer is about to show, not gone.
    pub(super) fn close_hidden_analyzer_list(&mut self) {
        let opening = self.hover.panels().sticky(Which::Analyzer);
        if !analyzer_live(self) && !opening {
            self.analyzer_list.close();
        }
    }

    /// Pre or Post clicked: the source toggled, one undo state.
    fn toggle_source(&mut self, control: Control) {
        let backend = self.backend.as_ref();
        self.undo.change(&mut self.state, backend, |eq| {
            let a = &mut eq.snapshot.analyzer;
            match control {
                Control::Pre => a.pre = !a.pre,
                _ => a.post = !a.post,
            }
        });
    }

    /// Freeze pressed at `at`: a held press still open is taken back first, and a held ⏻ (C13);
    /// then on, shown at once, in a held gesture (from on: nothing changes yet).
    fn press_freeze(&mut self, at: std::time::Instant) {
        self.cancel_freeze();
        self.cancel_bypass(false);
        let to = self.freeze.press(at, self.state.snapshot.analyzer.freeze);
        let backend = self.backend.as_ref();
        self.undo
            .hold_ui(FREEZE, ParamValue::Bool(to), &mut self.state, backend);
    }

    /// Freeze released at `at`: its gesture ended, kept (a click from off; from on, Freeze set off
    /// inside it first) or taken back (a hold from off).
    fn release_freeze(&mut self, at: std::time::Instant) {
        let end = [Action::EndGesture(vec![FREEZE])];
        match self.freeze.release(at) {
            Some(Released::Latched) if self.undo.holds(FREEZE) => {
                let backend = self.backend.as_ref();
                self.undo.apply(Owner::Hold, &end, &mut self.state, backend);
            }
            // The guard is load-bearing: with Freeze's gesture closed by another source,
            // `set_held` would record Freeze's change into that source's state, unbracketed.
            Some(Released::Off) if self.undo.holds(FREEZE) => {
                let backend = self.backend.as_ref();
                let off = ParamValue::Bool(false);
                self.undo.set_held(FREEZE, off, &mut self.state, backend);
                self.undo.apply(Owner::Hold, &end, &mut self.state, backend);
            }
            Some(Released::Momentary) => self.take_freeze_back(false),
            _ => {}
        }
    }

    /// A held Freeze press cancelled (a leave, a lost release, another press): taken back.
    /// Nothing with no press held.
    pub(super) fn cancel_freeze(&mut self) {
        if let Some(was) = self.freeze.cancel() {
            self.take_freeze_back(was);
        }
    }

    /// Freeze's held gesture retracted with no trace, Freeze back at `was` ([`UndoGate::revert`]);
    /// nothing when another source closed the gesture meanwhile (module text).
    fn take_freeze_back(&mut self, was: bool) {
        if self.undo.holds(FREEZE) {
            let backend = self.backend.as_ref();
            let back = [(FREEZE, ParamValue::Bool(was))];
            self.undo.revert(&back, &mut self.state, backend);
        }
    }
}

impl UndoGate {
    /// Whether the open gesture is a held press's ([`Owner::Hold`]) on `id`.
    fn holds(&self, id: ParamId) -> bool {
        self.owner == Some(Owner::Hold) && self.open.contains(&id)
    }

    /// Opens a held press's gesture ([`Owner::Hold`]) on the UI-only `id` and gives it `value`
    /// inside it: a stale gesture closed first (the owner rule), `begin_edit`, the value set and
    /// its undo state pushed, the gesture left open for its end ([`UndoGate::finish`], kept) or
    /// its take-back ([`UndoGate::revert`]). It may change nothing (from on): the gesture is open
    /// with no state yet. As a `BeginGesture` from another source does, it ends an open wheel
    /// burst.
    fn hold_ui(
        &mut self,
        id: ParamId,
        value: ParamValue,
        eq: &mut EqState,
        backend: &dyn ParamBackend,
    ) {
        if self.stale_for(Owner::Hold, &[id]) {
            self.close(eq, backend);
        }
        eq.undo.end_wheel_group();
        self.owner = Some(Owner::Hold);
        self.open.push(id);
        backend.begin_edit(id);
        self.set_held(id, value, eq, backend);
    }

    /// Sets the UI-only `id` to `value` inside the open held gesture and records it in that
    /// gesture's state, with no new bracket ([`UndoGate::hold_ui`]'s gesture; the caller checks
    /// `holds(id)`). The value it already has is not sent again (`EqSnapshot::set` reports a
    /// valid value, not a change; as [`UndoGate::revert`]). The gesture is open, so `record`
    /// pushes (its first change) and does not finish it.
    fn set_held(
        &mut self,
        id: ParamId,
        value: ParamValue,
        eq: &mut EqState,
        backend: &dyn ParamBackend,
    ) {
        let before = eq.snapshot.clone();
        if !eq.snapshot.get(id).same_as(value) && eq.snapshot.set(id, value) {
            backend.set(id, value);
        }
        self.record(eq, &before);
    }
}

/// What the analyzer drawer's inside is drawn from, read from `app`: the sources, Freeze and the
/// four settings the app holds (the ones the bar reads), and the open choice list while its
/// drawer is live.
pub(super) fn look(app: &SauceApp) -> AnalyzerLook {
    let a = &app.state.snapshot.analyzer;
    AnalyzerLook {
        pre: a.pre,
        post: a.post,
        freeze: a.freeze,
        range: a.range,
        resolution: a.resolution,
        speed: a.speed,
        tilt_db_per_oct: a.tilt_db_per_oct,
        list_open: app.analyzer_list.shown(analyzer_live(app)),
    }
}

/// Whether the analyzer drawer is live (drawn and taking input: appearing or shown).
fn analyzer_live(app: &SauceApp) -> bool {
    let phase = app.hover.panels().phase(Which::Analyzer);
    matches!(phase, Phase::Appearing | Phase::Shown)
}

/// The choice list's layer, its shield and the look at its per-press cell
/// (`menus::analyzer::view`) for `SauceApp::view`, over the parameter box `shown_box`.
pub(super) fn list_view(
    app: &SauceApp,
    shown_box: Option<crate::param_display::Model>,
) -> (
    Element<'_, Message>,
    Element<'_, Message>,
    crate::menus::range::Passed,
) {
    let live = analyzer_live(app);
    list::view(
        app.analyzer_list,
        live,
        look(app),
        &app.state,
        app.regions,
        shown_box,
    )
}
