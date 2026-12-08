//! What a chosen row does: pure, [`EqState`] → the display's [`Action`]s, which
//! the app carries out with `Owner::OneShot` as it does a shape / slope row (`Message::Menu`), so
//! each item that changes a parameter is one host gesture and one undo state; the current shape
//! or slope, Select all, and an item with nothing to change make none.
//!
//! A band menu's item acts on its band, and on the other selected used bands when that band is
//! selected (the knobs' and ⏻'s rule, `crate::menus::choose`'s).
//!
//! The clipboard (`crate::clipboard`): [`copied`] is what Cut / Copy put on it,
//! [`selected`] what Ctrl+C puts on it, [`paste`] the creations of Paste and Ctrl+V. Copy makes no
//! action (no parameter, no host gesture, no undo state); Cut is Copy plus that menu's Delete.
// INFERRED: what the band-menu items do to a multi-selection is unmeasured.
// INFERRED: one undo state per item, as a shape / slope row and the range drop-down
// (one per menu action); the per-item count is unmeasured.

use std::iter;

use sauceeq_dsp::band::{BandId, BandParams, MAX_BANDS};

use super::Target;
use super::items::Command;
use crate::backend::{BandParam, ParamId};
use crate::clipboard::CopiedBand;
use crate::graph::interaction::Action;
use crate::menus::{self, Item};
use crate::model::EqState;
use crate::panel;

/// The actions of `command` chosen in the menu for `target` over `eq`, the clipboard holding
/// `clipboard`; none for a band no longer used, a command the menu does not have, or one with
/// nothing to change. What Cut and Copy put on the clipboard is [`copied`].
#[must_use]
pub fn of(eq: &EqState, target: Target, command: Command, clipboard: &[CopiedBand]) -> Vec<Action> {
    match target {
        Target::Band(band) if !eq.is_used(band) => Vec::new(),
        // The Help menu's switches and the window size lists' choices are the app's (`SauceApp`):
        // no parameter, no undo state.
        // The preset list's rows load or save through the app's paths (`SauceApp`).
        Target::Help(_) | Target::WindowSize(_) | Target::Presets => Vec::new(),
        // INFERRED (the band-menu Paste is unmeasured): the
        // band menu's Paste is the background menu's (it neither replaces nor moves the band).
        _ if command == Command::Paste => paste(eq, clipboard),
        Target::Band(band) => band_item(eq, band, command),
        Target::Background => background_item(eq, command),
    }
}

/// What `command` chosen in the menu for `target` over `eq` puts on the clipboard, replacing what
/// it held: Cut and Copy the values of the bands that menu's Delete deletes ([`bands`]), Cut all
/// and Copy all every band's, in ascending band number; `None` for every other command and for a
/// band no longer used.
// The manual, VERIFIED: Copy on a dot copies that band or the selection; Copy
// on the background copies all bands.
#[must_use]
pub fn copied(eq: &EqState, target: Target, command: Command) -> Option<Vec<CopiedBand>> {
    let mut copied = match (target, command) {
        (Target::Band(band), Command::Cut | Command::Copy) if eq.is_used(band) => bands(eq, band),
        (Target::Background, Command::CutAll | Command::CopyAll) => eq.used_bands(),
        _ => return None,
    };
    copied.sort_by_key(|b| b.get());
    (!copied.is_empty()).then(|| values(eq, &copied))
}

/// What Ctrl+C copies: the selected used bands' values in ascending band number; none
/// with nothing selected.
#[must_use]
pub fn selected(eq: &EqState) -> Vec<CopiedBand> {
    let used = eq.used_bands().into_iter();
    let bands: Vec<BandId> = used.filter(|&b| eq.selection.contains(b)).collect();
    values(eq, &bands)
}

/// Paste (both menus and Ctrl+V): each band of `clipboard`, in its order, created as a new band
/// with exactly its values and dynamics (a static copy's written switched off, even in a slot a
/// deleted dynamic band left), in the lowest free band numbers, then the created bands made the
/// selection (in band order, the lowest shown). The creations are the double-click's and the curve
/// drag's ([`Action::CreateBand`]): one host gesture per created band, and the app carries the
/// batch out as one undo state. With fewer free bands than copied ones the first that fit; with
/// none, or nothing copied, no action. The clipboard is left as it is (a second Paste makes
/// another copy).
#[must_use]
pub fn paste(eq: &EqState, clipboard: &[CopiedBand]) -> Vec<Action> {
    let ids = (0..MAX_BANDS).filter_map(|i| BandId::try_from(i).ok());
    // INFERRED (paste placement and "add or replace" are unmeasured):
    // the copies are added as new bands in the lowest free numbers, the free number
    // rule of every creation.
    let free: Vec<BandId> = ids.filter(|&b| !eq.is_used(b)).collect();
    // INFERRED (an open check): with fewer free bands than copied ones the first
    // copies that fit are pasted; with none nothing happens, as a creation with 24 bands used
    // (itself UNVERIFIED).
    let fit = clipboard.len().min(free.len());
    if fit == 0 {
        return Vec::new();
    }
    // `select: false`: the batch's selection comes last, as one selection of every copy.
    let create = |&CopiedBand { params, dynamics }: &CopiedBand| Action::CreateBand {
        params,
        dynamics,
        select: false,
    };
    let mut actions: Vec<Action> = clipboard[..fit].iter().map(create).collect();
    // INFERRED (the selection after Paste is unmeasured): the
    // pasted bands become the selection, the lowest shown (as a Redo of a creation).
    actions.push(Action::SetSelection(free[..fit].to_vec()));
    actions
}

/// The values and dynamics of `bands` (Solo is no band value: never copied).
fn values(eq: &EqState, bands: &[BandId]) -> Vec<CopiedBand> {
    let copy = |&b: &BandId| CopiedBand {
        params: eq.snapshot.band(b).params,
        dynamics: eq.snapshot.dynamics[b.index()],
    };
    bands.iter().map(copy).collect()
}

/// The bands a band-menu item acts on: `band`, then the other selected used bands when `band` is
/// selected, in selection order (`menus::choose`'s order).
#[must_use]
pub fn bands(eq: &EqState, band: BandId) -> Vec<BandId> {
    let selected = eq.selection.contains(band);
    let others = eq.selection.bands().iter().copied();
    let others = others.filter(|&b| selected && b != band && eq.is_used(b));
    iter::once(band).chain(others).collect()
}

fn band_item(eq: &EqState, band: BandId, command: Command) -> Vec<Action> {
    let selected = eq.selection.contains(band);
    let item = |item: Item| {
        if selected {
            menus::choose(eq, band, item)
        } else {
            gesture(eq, &[band], |p| item.apply(p))
        }
    };
    match command {
        // INFERRED: "Disable" on a bypassed band (it reads "Enable" here) and on a
        // mixed selection: every band to the opposite of the menu band's state, the panel ⏻'s
        // rule (an open check).
        Command::Bypass => {
            let enabled = !eq.snapshot.band(band).params.enabled;
            gesture(eq, &bands(eq, band), |p| BandParams { enabled, ..p })
        }
        Command::InvertGain => gesture(eq, &bands(eq, band), inverted),
        // The Dynamic switch's act for the menu's band and the selection with it; nothing where
        // the switch is dimmed, a shape without gain or the band bypassed (the row is dimmed).
        Command::Dynamic
            if eq.snapshot.band(band).params.shape.has_gain()
                && eq.snapshot.band(band).params.enabled =>
        {
            let on = !eq.snapshot.dynamics[band.index()].on;
            panel::dynamics::set_on(eq, &bands(eq, band), on)
        }
        Command::Shape(shape) => item(Item::Shape(shape)),
        Command::Slope(slope) => item(Item::Slope(slope)),
        // INFERRED: the panel's ✕: the selection deleted and the band
        // after the shown one selected (an open check). Cut is Copy ([`copied`]) and this Delete.
        Command::Delete | Command::Cut if selected => panel::buttons::delete(eq),
        Command::Delete | Command::Cut => vec![Action::DeleteBands(vec![band])],
        // Copy changes nothing ([`copied`]); Paste is both menus' ([`of`]). The background menu's
        // items are not a band menu's.
        _ => Vec::new(),
    }
}

fn background_item(eq: &EqState, command: Command) -> Vec<Action> {
    let used = eq.used_bands();
    if used.is_empty() {
        return Vec::new();
    }
    match command {
        // Ctrl+A's action (`SauceApp::on_key`): the selection, no parameter, no undo state.
        Command::SelectAll => vec![Action::SetSelection(used)],
        // INFERRED: "Disable All" with mixed states is unmeasured; here any
        // enabled band → every band bypassed, else every band enabled.
        Command::BypassAll => {
            let enabled = !used.iter().any(|&b| eq.snapshot.band(b).params.enabled);
            gesture(eq, &used, |p| BandParams { enabled, ..p })
        }
        Command::InvertAllGains => gesture(eq, &used, inverted),
        // Cut all is Copy all ([`copied`]) and Delete all.
        Command::DeleteAll | Command::CutAll => vec![Action::DeleteBands(used)],
        // Copy all changes nothing ([`copied`]); Paste is both menus' ([`of`]). A band menu's
        // items are not the background's.
        _ => Vec::new(),
    }
}

/// `p` with its gain inverted where its shape has gain; a band at 0 dB, or without
/// gain, stays as it is. The gain range is symmetric (±30 dB), so the inverse is in range.
// INFERRED: "Flip gain" on a shape without gain in a selection and on 0 dB
// is unmeasured; such bands are left out.
fn inverted(p: BandParams) -> BandParams {
    if p.shape.has_gain() && p.gain_db != 0.0 {
        BandParams {
            gain_db: -p.gain_db,
            ..p
        }
    } else {
        p
    }
}

/// One host gesture setting each of `bands` to `to` of its parameters, on the parameters that
/// change, the bands in order (`menus::choose`'s form: Begin, a `SetBand` per changed band, End);
/// nothing when no band changes.
fn gesture(eq: &EqState, bands: &[BandId], to: impl Fn(BandParams) -> BandParams) -> Vec<Action> {
    let (mut ids, mut sets) = (Vec::new(), Vec::new());
    for &b in bands {
        let from = eq.snapshot.band(b).params;
        let new = to(from);
        let changed = [
            (BandParam::Enabled, from.enabled != new.enabled),
            (BandParam::Shape, from.shape != new.shape),
            (BandParam::Slope, from.slope != new.slope),
            (BandParam::Freq, from.freq_hz != new.freq_hz),
            (BandParam::Gain, from.gain_db != new.gain_db),
            (BandParam::Q, from.q != new.q),
        ];
        let changed = changed.into_iter().filter(|&(_, c)| c);
        let changed: Vec<ParamId> = changed.map(|(p, _)| ParamId::Band(b, p)).collect();
        if !changed.is_empty() {
            ids.extend(changed);
            sets.push(Action::SetBand(b, new));
        }
    }
    if sets.is_empty() {
        return Vec::new();
    }
    let mut actions = vec![Action::BeginGesture(ids.clone())];
    actions.extend(sets);
    actions.push(Action::EndGesture(ids));
    actions
}
