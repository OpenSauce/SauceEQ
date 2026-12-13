//! The band controls' dynamics section: the 352 px the block widens by while the shown band is
//! dynamic, its parts' places, which of them take input, and what its switches do. Pure.
//!
//! Places are block-local px from the block's top-left (the panel origin). The section's value
//! wells, their gestures and the live line are drawn and handled by their own modules
//! ([`wells`]).

pub mod live;
pub mod wells;

use iced::Point;
use sauceeq_dsp::band::BandId;

use super::Model;
use super::buttons::{Cells, PanelButton, cells, selected};
use super::gesture::shown_band;
use crate::backend::params::BandDynamics;
use crate::backend::{BandParam, ParamId};
use crate::chrome::constants::{BLOCK_SIZE, DYN_BLOCK_W, DYN_RULE};
use crate::graph::interaction::Action;
use crate::model::EqState;
use crate::regions::{PanelBody, Regions};

/// The rule parting the section from the 441 part: its column x and its rows y 16 … 110.
pub const RULE_X: f32 = BLOCK_SIZE.0;
/// See [`RULE_X`]: the rule's top and bottom rows, `DYN_RULE.1` in from the block's.
pub const RULE_Y: (f32, f32) = (DYN_RULE.1, BLOCK_SIZE.1 - DYN_RULE.1);

/// A part of the section, left to right and top to bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// C4, a labelled value well.
    Range,
    /// C2, a toggle well.
    Auto,
    /// C3, a labelled value well.
    Threshold,
    /// C5, a labelled value well.
    Attack,
    /// C6, a labelled value well.
    Release,
    /// C10, a segmented well (`Input` | `Sidechain`): what the detector hears.
    Source,
    /// C7, a segmented well (`Band` | `Free`).
    Detector,
    /// C7a, a value well.
    Low,
    /// The order sign between the corners: no well, no press.
    Order,
    /// C7b, a value well.
    High,
}

impl Part {
    /// Every part.
    pub const ALL: [Part; 10] = [
        Part::Range,
        Part::Auto,
        Part::Threshold,
        Part::Attack,
        Part::Release,
        Part::Source,
        Part::Detector,
        Part::Low,
        Part::Order,
        Part::High,
    ];

    /// Its rectangle, block-local: x, y, width, height.
    #[must_use]
    pub const fn rect(self) -> [f32; 4] {
        match self {
            Part::Range => [449.0, 8.0, 120.0, 26.0],
            Part::Auto => [575.0, 8.0, 52.0, 26.0],
            Part::Threshold => [633.0, 8.0, 148.0, 26.0],
            Part::Attack => [449.0, 40.0, 98.0, 24.0],
            Part::Release => [553.0, 40.0, 104.0, 24.0],
            Part::Source => [663.0, 40.0, 120.0, 24.0],
            Part::Detector => [449.0, 70.0, 100.0, 24.0],
            Part::Low => [555.0, 70.0, 80.0, 24.0],
            Part::Order => [635.0, 70.0, 20.0, 24.0],
            Part::High => [655.0, 70.0, 80.0, 24.0],
        }
    }
}

/// The detector's two cells' widths, px: `Band` then `Free`.
pub const DETECTOR_CELLS: (f32, f32) = (52.0, 48.0);
/// The source's two cells' widths, px: `Input` then `Sidechain`.
pub const SOURCE_CELLS: (f32, f32) = (46.0, 74.0);
/// The source's two cells' words, left to right.
pub const SOURCE_WORDS: [&str; 2] = ["Input", "Sidechain"];
/// The live line's left and rows: x 449, y 100 … 118.
pub const LIVE_LINE: (f32, f32, f32) = (449.0, 100.0, 118.0);

/// After the block widens or narrows for the shown band and its left edge moves (its controls
/// move under the pointer), a press on the block does nothing for this long, ms,
/// on the app's frame clock.
pub const SETTLE_MS: u64 = 400;
const _: () = assert!(SETTLE_MS == 400);

const _: () = assert!(DETECTOR_CELLS.0 + DETECTOR_CELLS.1 == Part::Detector.rect()[2]);
const _: () = assert!(SOURCE_CELLS.0 + SOURCE_CELLS.1 == Part::Source.rect()[2]);
const _: () = assert!(SOURCE_CELLS.0 == 46.0 && SOURCE_CELLS.1 == 74.0);
// The last part ends at x 783, inside the block's 8 px inset.
const _: () = assert!(Part::Threshold.rect()[0] + Part::Threshold.rect()[2] <= DYN_BLOCK_W - 8.0);

/// The section's press cells, block-local and inclusive (each well's rectangle): Auto, the
/// source's two cells and the detector's two cells. Consulted only while the section is open
/// ([`open_on`]).
pub const CELLS: [(PanelButton, Cells); 5] = [
    (PanelButton::Auto, cells(575.0, 626.0, 8.0, 33.0)),
    (PanelButton::SourceInput, cells(663.0, 708.0, 40.0, 63.0)),
    (
        PanelButton::SourceSidechain,
        cells(709.0, 782.0, 40.0, 63.0),
    ),
    (PanelButton::DetectorBand, cells(449.0, 500.0, 70.0, 93.0)),
    (PanelButton::DetectorFree, cells(501.0, 548.0, 70.0, 93.0)),
];

/// Whether the shown band of `m` opens the section on `regions`: it is dynamic, on a layout
/// whose block widens ([`Regions::panel_wing`]), and the block is not held at a press of the
/// switch ([`Model::held_was_on`]).
#[must_use]
pub fn open_on(m: &Model, regions: &Regions) -> bool {
    m.held_was_on.is_none() && opens(m.dynamics.on, regions)
}

/// Whether a band whose switch is `on` opens the section on `regions`.
fn opens(on: bool, regions: &Regions) -> bool {
    on && regions.panel_body == PanelBody::Block && regions.panel_wing > 0.0
}

/// The block's width for `m` on `regions`: 441, or 793 while the section is open.
#[must_use]
pub fn block_width(m: &Model, regions: &Regions) -> f32 {
    width(open_on(m, regions), regions)
}

/// The width the block of `m` is placed by on `regions`: while it is held at a
/// press of the switch, the width it had before the press, so the switch and the 441
/// part stay where they were; otherwise its width ([`block_width`]).
#[must_use]
pub fn place_width(m: &Model, regions: &Regions) -> f32 {
    m.held_was_on.map_or_else(
        || block_width(m, regions),
        |on| width(opens(on, regions), regions),
    )
}

/// 441, or 793 with the section `open` on `regions`.
fn width(open: bool, regions: &Regions) -> f32 {
    BLOCK_SIZE.0 + if open { regions.panel_wing } else { 0.0 }
}

/// Whether the section of `m` is inactive: the shown band on a shape without gain, or
/// bypassed. Every well dims, values kept, nothing takes input; the Dynamic switch dims too.
#[must_use]
pub fn inactive(m: &Model) -> bool {
    m.dims.gain || m.dims.bypassed
}

/// Whether `part` of the open section of `m` takes input: none while the section is inactive;
/// Threshold, Attack and Release none while Auto is on; the corners only while the detector
/// is Free; the order sign never. The source is not dimmed by Auto.
#[must_use]
pub fn active(part: Part, m: &Model) -> bool {
    let d = m.dynamics;
    !inactive(m)
        && match part {
            Part::Threshold | Part::Attack | Part::Release => !d.auto,
            Part::Low | Part::High => d.free,
            Part::Order => false,
            Part::Range | Part::Auto | Part::Source | Part::Detector => true,
        }
}

/// The section's press cell under `p` for the panel at origin `o` while it is open.
#[must_use]
pub fn hit(p: Point, o: Point) -> Option<PanelButton> {
    super::buttons::hit_in(&CELLS, p, o.x, o.y)
}

/// Whether the shown band of `eq` takes the section's switches: a used band on a gain shape,
/// not bypassed (the switch and the section dim otherwise, and a press on them does nothing).
fn takes(eq: &EqState) -> Option<BandId> {
    let band = shown_band(eq)?;
    let p = eq.snapshot.band(band).params;
    (p.shape.has_gain() && p.enabled).then_some(band)
}

/// One host gesture on `param` of each of `bands` whose dynamics `to` changes, and the
/// `SetDynamics` of each; nothing when none changes.
#[must_use]
pub fn write(
    eq: &EqState,
    bands: &[BandId],
    param: BandParam,
    to: impl Fn(BandDynamics) -> BandDynamics,
) -> Vec<Action> {
    let now = |b: BandId| eq.snapshot.dynamics[b.index()];
    let changed: Vec<(BandId, BandDynamics)> = bands
        .iter()
        .map(|&b| (b, to(now(b))))
        .filter(|&(b, d)| d != now(b))
        .collect();
    if changed.is_empty() {
        return Vec::new();
    }
    let ids: Vec<ParamId> = changed
        .iter()
        .map(|&(b, _)| ParamId::Band(b, param))
        .collect();
    let mut actions = vec![Action::BeginGesture(ids.clone())];
    actions.extend(changed.into_iter().map(|(b, d)| Action::SetDynamics(b, d)));
    actions.push(Action::EndGesture(ids));
    actions
}

/// `bands` made dynamic (`on`) or static: only the switch is written, so a band made dynamic
/// opens with its kept settings (a band never made dynamic: the defaults, Auto on, range
/// −6 dB) and one made static keeps them all.
#[must_use]
pub fn set_on(eq: &EqState, bands: &[BandId], on: bool) -> Vec<Action> {
    write(eq, bands, BandParam::Dynamic, |d| BandDynamics { on, ..d })
}

/// The Dynamic switch pressed: every selected used band to the shown band's opposite (⏻'s
/// rule for several bands), one host gesture and one undo state; nothing while the switch is
/// dimmed (a shape without gain, the band bypassed).
#[must_use]
pub fn switch(eq: &EqState) -> Vec<Action> {
    let Some(band) = takes(eq) else {
        return Vec::new();
    };
    let on = !eq.snapshot.dynamics[band.index()].on;
    set_on(eq, &selected(eq), on)
}

/// Auto pressed: every selected used band's Auto to the shown band's opposite; nothing while
/// the section is closed or inactive.
#[must_use]
pub fn auto(eq: &EqState) -> Vec<Action> {
    let Some(band) = takes(eq).filter(|b| eq.snapshot.dynamics[b.index()].on) else {
        return Vec::new();
    };
    let auto = !eq.snapshot.dynamics[band.index()].auto;
    write(eq, &selected(eq), BandParam::Auto, |d| BandDynamics {
        auto,
        ..d
    })
}

/// A detector cell pressed: every selected used band's detector to Free (`free`) or following
/// the band; a press on the cell already chosen changes no band that has it. Nothing while the
/// section is closed or inactive.
#[must_use]
pub fn detector(eq: &EqState, free: bool) -> Vec<Action> {
    if takes(eq).is_none_or(|b| !eq.snapshot.dynamics[b.index()].on) {
        return Vec::new();
    }
    write(eq, &selected(eq), BandParam::DetFree, |d| BandDynamics {
        free,
        ..d
    })
}

/// A source cell pressed: every selected used band's detector to the sidechain (`sidechain`) or
/// the main input; a press on the cell already chosen changes no band that has it. Nothing while
/// the section is closed or inactive.
#[must_use]
pub fn source(eq: &EqState, sidechain: bool) -> Vec<Action> {
    if takes(eq).is_none_or(|b| !eq.snapshot.dynamics[b.index()].on) {
        return Vec::new();
    }
    write(eq, &selected(eq), BandParam::Sidechain, |d| BandDynamics {
        sidechain,
        ..d
    })
}

#[cfg(test)]
mod live_tests;
#[cfg(test)]
mod tests;
