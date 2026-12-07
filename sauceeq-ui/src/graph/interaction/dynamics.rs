//! The shown dynamic band's two press pieces on the display: the range handle and the Free
//! detector's corner tabs. Their places are the drawing's (`graph::dynamics`), read from the
//! bands' static values, so what a press hits never changes while the band moves.
//!
//! Precedence: a dot's reach, the bars, the corners, the frequency scale, the meter's readout and
//! the controls keep their presses ([`grab`] takes only a press [`hit`](super::hit) gives to the
//! summed curve, a band's area or the background); of the two, a tab wins over the handle.
//!
//! The handle: a drag (past the per-axis threshold, [`past_threshold`]) sets the range from the
//! press point, one display dB per dB at Depth 100 % (Δrange = Δdb / Depth), Shift at the gain
//! knob's fine factor, clamped to the range's limits; a click does what the press would have done
//! without it (a band's area selects as that area does), except a Ctrl+click or a double-click,
//! which reset the range. A tab: a horizontal drag of its corner alone on the pointer's frequency
//! map; a double-click resets that corner; a click does nothing. Each drag or reset is one host
//! gesture on its one parameter and one undo state; no drag expands the display range.

use sauceeq_dsp::band::BandId;

use super::drag::past_threshold;
use super::{Action, Modifiers, Target, select};
use crate::backend::params::BandDynamics;
use crate::backend::{BandParam, ParamId};
use crate::graph::draw::Bands;
use crate::graph::dynamics::{self as places, HANDLE_GRAB_HALF};
use crate::graph::geometry::{self, Point};
use crate::graph::layout::{Layout, PIXEL_CENTRE};
use crate::knob::constants::FINE_RATIO_PLACEHOLDER;
use crate::model::EqState;

use super::constants::{MULTI_DRAG_ZERO_DB, TAB_GRAB_CENTRE_BELOW_TOP, TAB_GRAB_HALF};

/// What a press holds: the range handle of a band, or one Free corner's tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grab {
    /// The band's range handle.
    Range(BandId),
    /// The band's low (`low`) or high Free corner.
    Corner { band: BandId, low: bool },
}

impl Grab {
    /// The band it belongs to.
    #[must_use]
    pub fn band(self) -> BandId {
        match self {
            Grab::Range(band) | Grab::Corner { band, .. } => band,
        }
    }

    /// The band parameter its drag or reset writes.
    #[must_use]
    pub fn band_param(self) -> BandParam {
        match self {
            Grab::Range(_) => BandParam::Range,
            Grab::Corner { low: true, .. } => BandParam::DetLow,
            Grab::Corner { low: false, .. } => BandParam::DetHigh,
        }
    }

    /// That parameter of its own band.
    #[must_use]
    pub fn param(self) -> ParamId {
        ParamId::Band(self.band(), self.band_param())
    }

    /// The cursor while it is pointed at or held.
    #[must_use]
    pub fn cursor(self) -> Cursor {
        match self {
            Grab::Range(_) => Cursor::ResizeVertical,
            Grab::Corner { .. } => Cursor::ResizeHorizontal,
        }
    }
}

/// The cursor a piece asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    /// The range handle: vertical resize.
    ResizeVertical,
    /// A corner tab: horizontal resize.
    ResizeHorizontal,
}

/// The piece under the pointer, and whether a press holds it (the handle's pointed and dragged
/// looks, the cursor).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pointer {
    /// The piece.
    pub grab: Grab,
    /// A press holds it.
    pub held: bool,
}

/// A left press on a piece, until its release.
#[derive(Clone, Debug, PartialEq)]
pub struct Gesture {
    /// The piece pressed.
    pub grab: Grab,
    /// The press point.
    origin: Point,
    /// What the press would have hit without the piece: a click acts on it.
    under: Target,
    /// The modifiers at the press.
    mods: Modifiers,
    /// Where the press is.
    phase: Phase,
    /// Every band the drag moves with its settings at the drag's begin, the pressed piece's band
    /// first (the handle: then the selection's other bands, [`bands_of`]); empty before.
    begun: Vec<(BandId, BandDynamics)>,
}

/// A [`Gesture`]'s progress.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    /// Below the drag threshold: a click if released now.
    Pending,
    /// Past it: the parameter follows the pointer from `anchor` (a pointer row or column) at
    /// `from` (the value there); `fine` the Shift state the anchor was taken with; `last` the
    /// pointer's place at the last move.
    Dragging {
        anchor: f64,
        from: f64,
        fine: bool,
        last: f64,
    },
    /// A reset on the press (a double-click's second press): nothing more until the release.
    Done,
}

/// The display's bands as the pieces are placed from: the drawing's own input.
fn bands(eq: &EqState) -> Bands {
    crate::graph::placed_bands(eq)
}

/// The piece whose grab holds `p` (pixel-index coordinates), by geometry alone: a tab
/// ([`TAB_GRAB_HALF`] round its centre) before the handle ([`HANDLE_GRAB_HALF`] round the pill).
#[must_use]
pub fn grab_at(eq: &EqState, layout: &Layout, p: Point) -> Option<Grab> {
    piece_at(&bands(eq), layout, p)
}

/// [`grab_at`] on `bands` placed as the display draws them ([`crate::graph::placed_bands`]).
fn piece_at(bands: &Bands, layout: &Layout, p: Point) -> Option<Grab> {
    // The places are canvas coordinates: a pixel's centre at its index + 0.5, as the dots.
    let (x, y) = (p.x + PIXEL_CENTRE, p.y + PIXEL_CENTRE);
    let within =
        |c: (f64, f64), half: (f64, f64)| (x - c.0).abs() <= half.0 && (y - c.1).abs() <= half.1;
    if let Some(det) = places::detector(layout, bands) {
        let row = layout.plot_top() + TAB_GRAB_CENTRE_BELOW_TOP;
        let band = BandId::try_from(det.band).ok()?;
        // The tab on top (drawn last) first: the high corner's.
        for tab in det.tabs.iter().rev() {
            if within((f64::from(tab.x), row), TAB_GRAB_HALF) {
                let low = tab.low;
                return Some(Grab::Corner { band, low });
            }
        }
    }
    let h = places::handle(layout, bands, places::block(layout, bands))?;
    let centre = (f64::from(h.at.x), f64::from(h.at.y));
    let band = BandId::try_from(h.band).ok()?;
    within(centre, HANDLE_GRAB_HALF).then_some(Grab::Range(band))
}

/// The piece a press at `p` that the hit test gave `target` takes: only from the summed curve,
/// a band's area and the background (every other target keeps its press).
#[must_use]
pub fn grab(eq: &EqState, layout: &Layout, p: Point, target: Target) -> Option<Grab> {
    grab_in(&bands(eq), layout, p, target)
}

/// [`grab`] on `bands` placed as the display draws them ([`crate::graph::placed_bands`]): the
/// one rule for the press, the range menu's layer, the range button's look and its hint.
#[must_use]
pub fn grab_in(bands: &Bands, layout: &Layout, p: Point, target: Target) -> Option<Grab> {
    match target {
        Target::CompositeCurve | Target::Area(_) | Target::Background => piece_at(bands, layout, p),
        // The handle draws over the frequency scale's rows and the range button, and takes their
        // press there (its grab wins over the button).
        Target::FreqScale => handle_at(bands, layout, p),
        Target::Control if geometry::covers(layout.range_button(), p) => {
            handle_at(bands, layout, p)
        }
        _ => None,
    }
}

/// The handle, if its grab holds `p` (a tab there wins and takes nothing of these targets).
fn handle_at(bands: &Bands, layout: &Layout, p: Point) -> Option<Grab> {
    piece_at(bands, layout, p).filter(|g| matches!(g, Grab::Range(_)))
}

/// The value `grab` sets now.
fn value(eq: &EqState, grab: Grab) -> f64 {
    let d = &eq.snapshot.dynamics[grab.band().index()];
    match grab {
        Grab::Range(_) => d.range_db,
        Grab::Corner { low: true, .. } => d.low_hz,
        Grab::Corner { low: false, .. } => d.high_hz,
    }
}

/// The band's dynamics with `grab`'s parameter at `v` (clamped on apply).
fn with_value(eq: &EqState, grab: Grab, v: f64) -> BandDynamics {
    let d = eq.snapshot.dynamics[grab.band().index()];
    match grab {
        Grab::Range(_) => BandDynamics { range_db: v, ..d },
        Grab::Corner { low: true, .. } => BandDynamics { low_hz: v, ..d },
        Grab::Corner { low: false, .. } => BandDynamics { high_hz: v, ..d },
    }
}

/// The bands `grab` moves: a tab its own band; the handle its band, then the selection's other
/// used bands, as the Range well moves them.
fn bands_of(eq: &EqState, grab: Grab) -> Vec<BandId> {
    let band = grab.band();
    let others = match grab {
        Grab::Range(_) => crate::panel::buttons::selected(eq),
        Grab::Corner { .. } => Vec::new(),
    };
    std::iter::once(band)
        .chain(others.into_iter().filter(|&b| b != band))
        .collect()
}

/// `grab`'s parameter back to its default on every band it moves, as one gesture (the Range
/// well's reset; nothing when none changes).
fn reset(eq: &EqState, grab: Grab) -> Vec<Action> {
    let d = BandDynamics::default();
    let to = move |now: BandDynamics| match grab {
        Grab::Range(_) => BandDynamics {
            range_db: d.range_db,
            ..now
        },
        Grab::Corner { low: true, .. } => BandDynamics {
            low_hz: d.low_hz,
            ..now
        },
        Grab::Corner { low: false, .. } => BandDynamics {
            high_hz: d.high_hz,
            ..now
        },
    };
    crate::panel::dynamics::write(eq, &bands_of(eq, grab), grab.band_param(), to)
}

/// Another band's settings `d` as the handle's band goes from `from` to `to` (both clamped): as
/// the gain knob moves the others' gains — by the ratio, or adding the change while `from` is
/// within [`MULTI_DRAG_ZERO_DB`] of 0 dB (the Range well's rule).
fn follow_other(d: BandDynamics, from: f64, to: f64) -> BandDynamics {
    let g = d.range_db;
    let range_db = if from.abs() < MULTI_DRAG_ZERO_DB {
        g + (to - from)
    } else {
        g * (to / from)
    };
    BandDynamics { range_db, ..d }.clamp()
}

/// A left press at `p` on `grab`, where `under` is what it would have hit without it: the
/// gesture it starts, and what the press does now (a double-click's second press resets).
#[must_use]
pub fn press(
    eq: &EqState,
    grab: Grab,
    p: Point,
    (under, mods, clicks): (Target, Modifiers, u8),
) -> (Gesture, Vec<Action>) {
    let double = clicks >= 2;
    let phase = if double { Phase::Done } else { Phase::Pending };
    let gesture = Gesture {
        grab,
        origin: p,
        under,
        mods,
        phase,
        begun: Vec::new(),
    };
    let actions = if double { reset(eq, grab) } else { Vec::new() };
    (gesture, actions)
}

/// Where the pointer `p` is on `grab`'s axis: the display dB of its row for the handle, its
/// column on the pointer's frequency map for a tab.
fn axis(layout: &Layout, grab: Grab, p: Point) -> f64 {
    match grab {
        Grab::Range(_) => layout.db_of_y(p.y),
        Grab::Corner { .. } => p.x,
    }
}

/// The value at axis position `at` for a drag anchored at `anchor` with value `from`.
fn follow(
    eq: &EqState,
    layout: &Layout,
    grab: Grab,
    (anchor, from, fine): (f64, f64, bool),
    at: f64,
) -> f64 {
    match grab {
        Grab::Range(_) => {
            let k = if fine { FINE_RATIO_PLACEHOLDER } else { 1.0 };
            let depth = eq.snapshot.output.gain_scale;
            // Depth automated to 0 mid-drag: the range holds (no ÷ 0).
            if depth == 0.0 {
                return from;
            }
            from + (at - anchor) * k / depth
        }
        Grab::Corner { .. } => layout.freq_of_pointer(layout.pointer_x_of_freq(from) + at - anchor),
    }
}

/// A move to `p` with `mods` held: past the threshold the drag begins (its travel from the
/// press point) and the parameter follows the pointer; Shift changes re-anchor the handle (no
/// jump).
pub fn on_move(
    g: &mut Gesture,
    eq: &EqState,
    layout: &Layout,
    p: Point,
    mods: Modifiers,
) -> Vec<Action> {
    let fine = mods.shift && matches!(g.grab, Grab::Range(_));
    let now = axis(layout, g.grab, p);
    if g.phase == Phase::Pending && past_threshold(g.origin, p) {
        let now = |b: BandId| (b, eq.snapshot.dynamics[b.index()]);
        g.begun = bands_of(eq, g.grab).into_iter().map(now).collect();
    }
    let ids = ids(g);
    let (open, drag) = match g.phase {
        Phase::Done => return Vec::new(),
        Phase::Pending if !past_threshold(g.origin, p) => return Vec::new(),
        Phase::Pending => {
            let anchor = axis(layout, g.grab, g.origin);
            let start = (anchor, value(eq, g.grab), fine);
            (Action::BeginGesture(ids), start)
        }
        // A move carries the modifiers held now: its travel is at the new rate, from where the
        // last move left the value.
        Phase::Dragging {
            anchor,
            from,
            fine: was,
            last,
        } if was != fine => {
            let held = follow(eq, layout, g.grab, (anchor, from, was), last);
            let start = (last, clamped(g.grab, held), fine);
            (Action::ContinueGesture(ids), start)
        }
        Phase::Dragging { anchor, from, .. } => {
            (Action::ContinueGesture(ids), (anchor, from, fine))
        }
    };
    g.phase = Phase::Dragging {
        anchor: drag.0,
        from: drag.1,
        fine: drag.2,
        last: now,
    };
    let v = follow(eq, layout, g.grab, drag, now);
    let mut actions = vec![
        open,
        Action::SetDynamics(g.grab.band(), with_value(eq, g.grab, v)),
    ];
    if let Some(&(_, shown)) = g.begun.first() {
        let (from, to) = (shown.range_db, clamped(g.grab, v));
        let others = g.begun.iter().skip(1);
        actions.extend(others.map(|&(b, d)| Action::SetDynamics(b, follow_other(d, from, to))));
    }
    actions
}

/// The parameters `g`'s drag holds: its piece's parameter on every band it moves.
fn ids(g: &Gesture) -> Vec<ParamId> {
    let bp = g.grab.band_param();
    g.begun.iter().map(|&(b, _)| ParamId::Band(b, bp)).collect()
}

/// `v` inside `grab`'s parameter range (a re-anchored drag resumes from the limit it reached).
fn clamped(grab: Grab, v: f64) -> f64 {
    let d = BandDynamics::default();
    match grab {
        Grab::Range(_) => BandDynamics { range_db: v, ..d }.clamp().range_db,
        Grab::Corner { low: true, .. } => BandDynamics { low_hz: v, ..d }.clamp().low_hz,
        Grab::Corner { low: false, .. } => BandDynamics { high_hz: v, ..d }.clamp().high_hz,
    }
}

/// The release at `p`: a drag's gesture ends; a click (below the threshold) on the handle resets
/// it with Ctrl, else over its own band's area selects as that area's click does; over anything
/// else (another band's area, the summed curve, the background) it changes nothing, so the handle
/// stays under the pointer and a double-click can follow; a click on a tab does nothing.
#[must_use]
pub fn on_release(g: Gesture, eq: &EqState, p: Point) -> Vec<Action> {
    let click = !past_threshold(g.origin, p);
    match (g.phase, g.grab) {
        (Phase::Dragging { .. }, _) => end(g),
        (Phase::Pending, Grab::Range(_)) if click && g.mods.ctrl => reset(eq, g.grab),
        (Phase::Pending, Grab::Range(own)) if click => match g.under {
            Target::Area(band) if band == own && !g.mods.alt => select::on_click(eq, band, g.mods),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// The gesture ended without a click (a lost release, the pointer leaving): a drag's
/// `EndGesture`, nothing otherwise.
#[must_use]
pub fn end(g: Gesture) -> Vec<Action> {
    match g.phase {
        Phase::Dragging { .. } => vec![Action::EndGesture(ids(&g))],
        _ => Vec::new(),
    }
}

impl Gesture {
    /// Whether the drag has begun (past the threshold).
    #[must_use]
    pub fn dragging(&self) -> bool {
        matches!(self.phase, Phase::Dragging { .. })
    }
}
