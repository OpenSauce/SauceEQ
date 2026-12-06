//! Dot clicks with Alt. A click is a left press on a dot
//! released before the drag threshold, 5 px on one axis
//! ([`past_threshold`](super::drag::past_threshold)), with the modifiers held at the press: Alt
//! toggles the band's bypass, Ctrl+Alt steps its shape, Alt+Shift steps its slope one entry
//! steeper (on a Even Tilt nothing). Each click is one host gesture on the
//! parameters it changes. Only the clicked band changes, also inside a multi-selection, and the
//! selection stays as it is (both INFERRED).

use sauceeq_dsp::band::{BandId, BandParams, Shape, Slope, SlopeStep};

use super::{Action, Modifiers};
use crate::backend::{BandParam, ParamId};
use crate::model::EqState;

/// What an Alt click on a dot does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AltClick {
    /// Alt: toggle the bypass.
    Bypass,
    /// Ctrl+Alt: the next shape.
    CycleShape,
    /// Alt+Shift: one slope entry steeper.
    StepSlope,
}

impl AltClick {
    /// The click `mods` make; `None` without Alt, and for Ctrl+Alt+Shift (INFERRED: nothing).
    #[must_use]
    pub fn of(mods: Modifiers) -> Option<Self> {
        match (mods.alt, mods.ctrl, mods.shift) {
            (true, false, false) => Some(Self::Bypass),
            (true, true, false) => Some(Self::CycleShape),
            (true, false, true) => Some(Self::StepSlope),
            _ => None,
        }
    }

    /// `p` after the click. A new shape keeps frequency, gain, Q and the slope, clamped when
    /// the shape cannot hold it (INFERRED; the verified run kept 12 dB/oct).
    #[must_use]
    pub fn apply(self, p: BandParams) -> BandParams {
        match self {
            Self::Bypass => BandParams {
                enabled: !p.enabled,
                ..p
            },
            Self::CycleShape => {
                let shape = next_shape(p.shape);
                let slope = shape.clamp_slope(p.slope);
                BandParams { shape, slope, ..p }
            }
            // VERIFIED: Alt+Shift+click on a Flat
            // Tilt's dot, twelve clicks, changes nothing (it has no slope: its slope text dimmed),
            // so no host gesture ([`on_click`]: nothing changed).
            Self::StepSlope if p.shape == Shape::FlatTilt => p,
            Self::StepSlope => BandParams {
                slope: steeper_slope(p.shape, p.slope),
                ..p
            },
        }
    }
}

/// The shape after `shape` in shape-menu order ([`Shape::ALL`]), All Pass wrapping to Bell.
#[must_use]
pub fn next_shape(shape: Shape) -> Shape {
    let next = (usize::from(shape.index()) + 1) % Shape::ALL.len();
    Shape::ALL[next]
}

/// One fixed slope steeper ([`Slope::next_fixed`]); from the steepest entry (the step leaves
/// the shown slope as it is), the shallowest entry of `shape.fixed_slopes()` above 0 dB/oct.
// The cut wrap from the list's top to 6: Brickwall → 6 (96 → Brickwall first); other shapes
// 96 → their shallowest above 0.
#[must_use]
pub fn steeper_slope(shape: Shape, slope: Slope) -> Slope {
    let next = slope.next_fixed(shape, SlopeStep::Steeper);
    if next.quantised() != slope.quantised() {
        return next;
    }
    let above_zero = |s: &Slope| s.db_per_oct().is_none_or(|db| db > 0.0);
    let list = shape.fixed_slopes().iter().rev();
    list.copied().find(above_zero).unwrap_or(next)
}

/// An Alt click on `band`'s dot with the press's `mods`: one gesture on the parameters it
/// changes (`BeginGesture` → `SetBand` → `EndGesture`), or nothing.
#[must_use]
pub fn on_click(eq: &EqState, band: BandId, mods: Modifiers) -> Vec<Action> {
    let Some(click) = AltClick::of(mods) else {
        return Vec::new();
    };
    let from = eq.snapshot.band(band).params;
    let to = click.apply(from);
    // The snapshot holds no NaN slope (`EqSnapshot::set`), so `!=` is a real change.
    let ids: Vec<ParamId> = [
        (BandParam::Enabled, from.enabled != to.enabled),
        (BandParam::Shape, from.shape != to.shape),
        (BandParam::Slope, from.slope != to.slope),
    ]
    .into_iter()
    .filter_map(|(p, changed)| changed.then_some(ParamId::Band(band, p)))
    .collect();
    if ids.is_empty() {
        return Vec::new();
    }
    vec![
        Action::BeginGesture(ids.clone()),
        Action::SetBand(band, to),
        Action::EndGesture(ids),
    ]
}

#[cfg(test)]
pub(crate) mod tests {
    use sauceeq_dsp::band::Shape::{AllPass, BandPass, Bell, HighCut, LowCut, LowShelf, Notch};

    use super::*;
    pub(crate) const DB: fn(f32) -> Slope = Slope::DbPerOct;

    /// Rule 3 ends per shape: from the steepest entry (Brickwall on the cuts, 96 dB/oct on every
    /// other list) to the shallowest above 0 dB/oct; 0 dB/oct steps to 6; a fractional slope
    /// shown "96" steps on (to Brickwall on a cut).
    #[test]
    fn steeper_slope_wraps_at_each_shapes_end() {
        let cases = [
            (Bell, DB(96.0), DB(12.0)),
            (Notch, DB(96.0), DB(12.0)),
            (LowShelf, DB(96.0), DB(6.0)),
            (AllPass, DB(96.0), DB(6.0)),
            (BandPass, DB(96.0), DB(6.0)),
            (BandPass, DB(0.0), DB(6.0)),
            (LowCut, DB(96.0), Slope::Brickwall),
            (LowCut, Slope::Brickwall, DB(6.0)),
            (HighCut, Slope::Brickwall, DB(6.0)),
            (HighCut, DB(0.0), DB(6.0)),
            (HighCut, DB(95.96), Slope::Brickwall),
            (Bell, DB(14.3), DB(18.0)),
        ];
        for (shape, from, want) in cases {
            assert_eq!(steeper_slope(shape, from), want, "{shape:?} {from:?}");
        }
        assert_eq!(next_shape(AllPass), Bell);
    }
}
