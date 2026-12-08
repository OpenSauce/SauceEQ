//! The panel's buttons: where each
//! sits, which one a point hits, and what a click (⏻: a press, [`BypassHold`]) does. Pure.
//!
//! Geometry is PB's: every element sits at a fixed
//! offset from the panel's left border column `P` and its top border row (554 of 712; the panel
//! never moves vertically). Boxes are inclusive cell ranges, `dx = x − P`, `dy = y − top`. The
//! hit rects are INFERRED from the drawn geometry.

use iced::{Point, Rectangle, Size};
use sauceeq_dsp::band::{BandId, BandParams};

use super::gesture::shown_band;
use crate::backend::{BandParam, ParamId, ParamValue};
use crate::graph::interaction::Action;
use crate::model::EqState;
use crate::regions::Regions;

/// Rows from the panel's top border row to the window bottom: the one anchor the panel's other
/// rows are stated from (the knob centres, `panel::placement`; the hump apex, the side rows and
/// the centre bottom, `chrome::constants`).
// PB coordinates: top border row 554 at 712.
pub const TOP_UP: f32 = 712.0 - 554.0;

/// An inclusive cell box relative to the panel's top-left border cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cells {
    /// First and last column, `dx`.
    pub dx: (f32, f32),
    /// First and last row, `dy`.
    pub dy: (f32, f32),
}

pub(crate) const fn cells(x0: f32, x1: f32, y0: f32, y1: f32) -> Cells {
    Cells {
        dx: (x0, x1),
        dy: (y0, y1),
    }
}

impl Cells {
    /// Whether cell (`dx`, `dy`) is inside.
    #[must_use]
    pub fn contains(self, dx: f32, dy: f32) -> bool {
        (self.dx.0..=self.dx.1).contains(&dx) && (self.dy.0..=self.dy.1).contains(&dy)
    }

    /// Its height in rows.
    #[must_use]
    pub fn rows(self) -> f32 {
        self.dy.1 - self.dy.0 + 1.0
    }

    /// The box's panel-local pixel edges `[x0, y0, x1, y1]`.
    #[must_use]
    pub fn edges(self) -> [f32; 4] {
        [self.dx.0, self.dy.0, self.dx.1 + 1.0, self.dy.1 + 1.0]
    }

    /// The box's pixel edges in the window for the panel at (`left`, `top`).
    #[must_use]
    pub fn rect(self, left: f32, top: f32) -> Rectangle {
        let size = Size::new(self.dx.1 - self.dx.0 + 1.0, self.dy.1 - self.dy.0 + 1.0);
        Rectangle::new(Point::new(left + self.dx.0, top + self.dy.0), size)
    }
}

/// A panel button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PanelButton {
    /// ⏻: bypass the selected bands.
    Bypass,
    /// The shape button: opens / closes the shape menu (`crate::menus`).
    Shape,
    /// The slope text: opens / closes the slope menu (`crate::menus`).
    Slope,
    /// The Proportional Q well (the gear's cell): its click toggles `EqState::gain_q`.
    ProportionalQ,
    /// ‹: the previous band.
    Previous,
    /// The band number (click UNVERIFIED; inert).
    Number,
    /// ›: the next band.
    Next,
    /// ✕: delete the selected bands.
    Delete,
    /// Stereo placement (extended; inert).
    Stereo,
    /// Split (extended; inert).
    Scissors,
    /// The Dynamic switch: makes the selected bands dynamic or static (`panel::dynamics`).
    Dynamic,
    /// The dynamics section's Auto toggle.
    Auto,
    /// The detector's `Band` cell.
    DetectorBand,
    /// The detector's `Free` cell.
    DetectorFree,
    /// The source's `Input` cell.
    SourceInput,
    /// The source's `Sidechain` cell.
    SourceSidechain,
}

impl PanelButton {
    /// Whether the button acts on its press rather than on its click: ⏻ and the dynamics
    /// section's switches (the Dynamic switch, Auto, the source's and the detector's cells;
    /// [`on_press`]). ‹ › ✕,
    /// the shape button and the slope text act on the release (rule 1).
    // VERIFIED for ⏻; press or
    // release for ‹ › ✕ UNVERIFIED, the release kept.
    #[must_use]
    pub fn acts_on_press(self) -> bool {
        matches!(
            self,
            Self::Bypass
                | Self::Dynamic
                | Self::Auto
                | Self::DetectorBand
                | Self::DetectorFree
                | Self::SourceInput
                | Self::SourceSidechain
        )
    }
}

/// The product's press cells in the band-control block,
/// block-local and inclusive, the first match taking a press: ⏻ 60, 8, 26 × 26 (its right edge
/// x 86, within 2 px of the drawn button); the shape button 92, 8, 125 × 26; the slope
/// value's press area columns 223 … 302 × rows 9 … 32 — the text's ink − 18 … ink + 19 clamped
/// to its button, which is the whole button for every slope text whose ink is ≥ 44 px wide, as
/// each one drawn is (the band controls' press-area test measures
/// them); the Gain–Q link (the gear's cell) 309, 8, 26 × 26; the Dynamic switch 341, 8, 26 × 26;
/// the steps 11, 90 / 33, 90, 18 × 22; delete 407, 8, 26 × 26. The band number, stereo and scissors take no press of their own: a
/// press there lands on the block, which takes it and does nothing (as their inert cells did).
// The slope's press area stays inside the measured 81 × 24 bound (80 × 24).
pub const BLOCK_CELLS: [(PanelButton, Cells); 8] = [
    (PanelButton::Bypass, cells(60.0, 85.0, 8.0, 33.0)),
    (PanelButton::Shape, cells(92.0, 216.0, 8.0, 33.0)),
    (PanelButton::Slope, cells(223.0, 302.0, 9.0, 32.0)),
    (PanelButton::ProportionalQ, cells(309.0, 334.0, 8.0, 33.0)),
    (PanelButton::Dynamic, cells(341.0, 366.0, 8.0, 33.0)),
    (PanelButton::Previous, cells(11.0, 28.0, 90.0, 111.0)),
    (PanelButton::Next, cells(33.0, 50.0, 90.0, 111.0)),
    (PanelButton::Delete, cells(407.0, 432.0, 8.0, 33.0)),
];

/// ⏻ ring and bar.
pub const POWER_RING: Cells = cells(8.0, 17.0, 8.0, 17.0);
/// See [`POWER_RING`].
pub const POWER_BAR: Cells = cells(12.0, 13.0, 7.0, 12.0);
/// Band number: centre column (between cells 380 and 381) and digit rows.
pub const NUMBER_CENTRE: f32 = 381.0;
/// See [`NUMBER_CENTRE`].
pub const NUMBER_ROWS: Cells = cells(375.0, 388.0, 9.0, 16.0);
/// Shape icon rows and the name's cap rows (Bell icon 44–51, "B" 44–52).
pub const SHAPE_ICON_ROWS: Cells = cells(0.0, 85.0, 44.0, 51.0);
/// See [`SHAPE_ICON_ROWS`].
pub const NAME_ROWS: Cells = cells(0.0, 85.0, 44.0, 52.0);
/// Slope digits (8 px at dy 70–77), centred under the shape button.
pub const SLOPE_ROWS: Cells = cells(0.0, 85.0, 70.0, 77.0);
/// Stereo rings, dot and text start.
pub const STEREO_RINGS: Cells = cells(366.0, 379.0, 44.0, 52.0);
/// See [`STEREO_RINGS`].
pub const STEREO_DOT: Cells = cells(387.0, 391.0, 46.0, 50.0);
/// See [`STEREO_RINGS`]: "Stereo" from column 399, cap rows 44–51 (43–52 with the S's
/// overshoot rows).
pub const STEREO_TEXT_ROWS: Cells = cells(399.0, 432.0, 44.0, 51.0);

/// The panel's top border row in a window `h` tall, at today's [`TOP_UP`] (the reference
/// layout's: `Regions::REFERENCE.panel_top_up`); the app reads its layout's, [`top_row_on`].
#[must_use]
pub fn top_row(h: f32) -> f32 {
    h.round() - TOP_UP
}

/// The panel's top border row in a window `h` tall on `regions`
/// ([`Regions::panel_top_up`]).
#[must_use]
pub fn top_row_on(h: f32, regions: &Regions) -> f32 {
    h.round() - regions.panel_top_up
}

/// The first of `cells` (a layout's [`Regions::panel_cells`]) whose box holds `p`, for
/// the panel whose left border column is `panel_left` and top border row `top`.
#[must_use]
pub fn hit_in(
    cells: &[(PanelButton, Cells)],
    p: Point,
    panel_left: f32,
    top: f32,
) -> Option<PanelButton> {
    let (dx, dy) = ((p.x - panel_left).floor(), (p.y - top).floor());
    cells
        .iter()
        .find(|(_, c)| c.contains(dx, dy))
        .map(|&(b, _)| b)
}

/// The nav text: the band's number (`BandId` + 1, not its frequency rank), "#" for several.
// VERIFIED (measured after a delete: B23 reads "23").
#[must_use]
pub fn nav_text(band: BandId, multi: bool) -> String {
    if multi {
        "#".to_owned()
    } else {
        (band.index() + 1).to_string()
    }
}

/// What a click on `button` does to `eq`: rules 3–4; the rest changes no parameter (the shape
/// and slope buttons open their menus in `SauceApp::update`, `crate::menus`). ⏻ acts on its
/// press instead ([`BypassHold`]).
#[must_use]
pub fn on_click(eq: &EqState, button: PanelButton) -> Vec<Action> {
    match button {
        PanelButton::Previous => step(eq, false),
        PanelButton::Next => step(eq, true),
        PanelButton::Delete => delete(eq),
        // ⏻ (its press), the number (UNVERIFIED), stereo, scissors; Proportional Q is no
        // parameter (`SauceApp` toggles `EqState::gain_q`).
        _ => Vec::new(),
    }
}

/// What a press on `button` does to `eq` when it acts on its press: the dynamics section's
/// switches ([`super::dynamics`]); ⏻'s press is [`BypassHold::press`]; nothing for the rest.
#[must_use]
pub fn on_press(eq: &EqState, button: PanelButton) -> Vec<Action> {
    use super::dynamics;
    match button {
        PanelButton::Dynamic => dynamics::switch(eq),
        PanelButton::Auto => dynamics::auto(eq),
        PanelButton::DetectorBand => dynamics::detector(eq, false),
        PanelButton::DetectorFree => dynamics::detector(eq, true),
        PanelButton::SourceInput => dynamics::source(eq, false),
        PanelButton::SourceSidechain => dynamics::source(eq, true),
        _ => Vec::new(),
    }
}

/// The selected used bands, ascending by number.
pub(crate) fn selected(eq: &EqState) -> Vec<BandId> {
    let used = eq.selection.bands().iter().copied();
    used.filter(|&b| eq.is_used(b)).collect()
}

/// ⏻: every selected band to the shown band's opposite, one host gesture on the `Enabled`s that
/// change. Its press sends all but the end ([`BypassHold`]).
// The manual: "bypasses the selected bands"; mixed states INFERRED.
#[must_use]
pub fn bypass(eq: &EqState) -> Vec<Action> {
    let Some(shown) = shown_band(eq) else {
        return Vec::new();
    };
    let p = |b: BandId| eq.snapshot.band(b).params;
    let to = !p(shown).enabled;
    let bands: Vec<BandId> = selected(eq)
        .into_iter()
        .filter(|&b| p(b).enabled != to)
        .collect();
    let ids: Vec<ParamId> = bands.iter().map(|&b| enabled(b)).collect();
    let sets = bands.iter().map(|&b| {
        let enabled = to;
        Action::SetBand(b, BandParams { enabled, ..p(b) })
    });
    let mut actions = vec![Action::BeginGesture(ids.clone())];
    actions.extend(sets);
    actions.push(Action::EndGesture(ids));
    actions
}

/// ‹ / ›: selects only the band before / after the shown band ([`shown_band`]) in display
/// (frequency) order, wrapping at the ends; nothing with one band.
// The manual; the wrap INFERRED.
// VERIFIED (measured): B3 1 kHz clicked, B1
// 5 kHz Ctrl+clicked, › → B1 alone, the step from B3 (the panel band); from B1 it would be B4.
// That a step always starts from the panel band is INFERRED from this one case.
#[must_use]
pub fn step(eq: &EqState, forward: bool) -> Vec<Action> {
    let next = shown_band(eq).and_then(|start| neighbour(eq, start, forward));
    next.map(Action::SelectOnly).into_iter().collect()
}

/// The band before / after `start` in display order, wrapping at the ends; `None` if that is
/// `start` itself.
fn neighbour(eq: &EqState, start: BandId, forward: bool) -> Option<BandId> {
    let order = eq.bands_in_display_order();
    let (n, i) = (order.len(), order.iter().position(|&b| b == start)?);
    let j = if forward {
        (i + 1) % n
    } else {
        (i + n - 1) % n
    };
    (j != i).then(|| order[j])
}

/// ✕: deletes every selected band, then makes one remaining band the only selection, so the
/// panel stays on it: [`EqState::next_band_after`] the shown band. With no band left nothing is
/// selected and the panel hides. One batch, so one undo state (the selection is no parameter).
// The manual.
// VERIFIED; the rule, shared with Undo / Redo,
// is `EqState::next_band_after` (INFERRED, see there).
#[must_use]
pub fn delete(eq: &EqState) -> Vec<Action> {
    let bands = selected(eq);
    let Some(shown) = shown_band(eq) else {
        return Vec::new();
    };
    let next = eq.next_band_after(shown, &bands);
    let mut actions = vec![Action::DeleteBands(bands)];
    actions.extend(next.map(Action::SelectOnly));
    actions
}

/// ⏻ held (rule 2): the band the panel showed at the press, and each band the press changed with
/// its `Enabled` before the press. The press opens [`bypass`]'s gesture and sets the values at
/// once, so the node, panel and curve show the new state while the button is held; a release on
/// ⏻ ends it (one undo state, as a click); a release anywhere else, the pointer leaving the
/// window or the panel hiding or moving to another band takes it back.
// VERIFIED: held, the band already shows bypassed;
// released 54 px below, nothing toggled.
// Held off the button the bypassed look stays until the
// release (INFERRED: no capture between the two).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BypassHold {
    /// The band the panel showed at the press ([`shown_band`]).
    shown: Option<BandId>,
    /// Each band the press changed, with its `Enabled` before the press; empty when no press is
    /// held.
    was: Vec<(BandId, bool)>,
}

impl BypassHold {
    /// Whether a press is held.
    #[must_use]
    pub fn is_held(&self) -> bool {
        !self.was.is_empty()
    }

    /// ⏻ pressed: [`bypass`]'s begin and sets, its end held back for [`BypassHold::release`].
    /// A press still held (its release lost) must be taken back first ([`BypassHold::cancel`]).
    pub fn press(&mut self, eq: &EqState) -> Vec<Action> {
        let mut actions = bypass(eq);
        actions.pop();
        let was = |b: BandId| (b, eq.snapshot.band(b).params.enabled);
        self.shown = shown_band(eq);
        self.was = actions
            .iter()
            .filter_map(|a| match a {
                Action::SetBand(b, _) => Some(was(*b)),
                _ => None,
            })
            .collect();
        actions
    }

    /// Released on ⏻: the press's gesture ends. Nothing when no press is held (taken back).
    pub fn release(&mut self) -> Vec<Action> {
        self.shown = None;
        let ids: Vec<ParamId> = self.was.drain(..).map(|(b, _)| enabled(b)).collect();
        if ids.is_empty() {
            Vec::new()
        } else {
            vec![Action::EndGesture(ids)]
        }
    }

    /// Taken back: each changed `Enabled` with its value before the press, to be set inside the
    /// gesture before it ends (`SauceApp`'s undo gate), so no undo state and no net change remain;
    /// `None` when no press is held.
    pub fn cancel(&mut self) -> Option<Vec<(ParamId, ParamValue)>> {
        if !self.is_held() {
            return None;
        }
        self.shown = None;
        let back = self.was.drain(..);
        Some(
            back.map(|(b, on)| (enabled(b), ParamValue::Bool(on)))
                .collect(),
        )
    }

    /// [`BypassHold::cancel`] once the panel no longer shows the band it showed at the press: it
    /// hid (no used band selected any more) or moved to another band (a right press on another
    /// dot selects that band).
    // INFERRED: a second button during a held ⏻ is not measured
    pub fn cancel_if_band_not_shown(&mut self, eq: &EqState) -> Option<Vec<(ParamId, ParamValue)>> {
        if shown_band(eq) == self.shown {
            return None;
        }
        self.cancel()
    }
}

/// `band`'s `Enabled` parameter.
fn enabled(band: BandId) -> ParamId {
    ParamId::Band(band, BandParam::Enabled)
}
