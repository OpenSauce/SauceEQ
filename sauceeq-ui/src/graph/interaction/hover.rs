//! Hover: what the pointer is over with no button down, and what the preview
//! layer draws for it. Pure: [`at`] is the hit test of [`hit`](super::hit) read for feedback,
//! [`look`] turns a [`Hover`] into the preview to draw.
//!
//! - The hovered band is the one whose dot or coloured area is under the pointer,
//!   with the part of it the pointer is on ([`BandPart`]): the draw code shows its fill, or with
//!   nothing selected and the pointer on its curve keeps the warm fill (
//!   `graph::draw::hover_fill_band`). On the overall curve just outside a band's area, near its
//!   own curve, that band is hovered for its parameter display but no fill shows
//!   ([`BandPart::NearCurve`]).
//! - The preview is the band a click would create: its curve off the overall curve
//!   (dashed with a selection), the ghost node on it. On the overall curve over a band's
//!   area both show (VERIFIED, the wheel target on B2's curve: B2's fill and box, and the
//!   ghost node at the pointer); inside an area off the curve only the fill
//!   (a Bell at 1 kHz +6 dB selected: no preview 60 px below the dot).
//! - The readout: the pointer's x, whose frequency the label row
//!   shows ([`readout_x`]), over a band or not, never on a dot; the machine drops it while a
//!   button is held (`Hover::while_held`), but for a background or curve press before its drag.

use super::{Target, create, hit};
use crate::graph::draw::preview::Look;
use crate::graph::draw::{Bands, readout};
use crate::graph::geometry::Point;
use crate::graph::layout::Layout;
use crate::model::state::{BandPart, Preview};
use crate::model::{EqState, Hover};

/// The hover with the pointer at `p` and no button down; `None` where it shows nothing (no band,
/// no preview, no readout). No preview with all 24 bands used (a click creates nothing
/// there); the readout still shows there. No preview on the background within
/// [`PREVIEW_CLEAR_PX`](super::constants::PREVIEW_CLEAR_PX) of the overall curve (
/// [`hit::in_clear`]); the readout shows there. The scale's press rows next to the strip hover as
/// the strip, the plot's last row as a control: nothing shows there ([`hit::hit`]).
// VERIFIED (both repeats): at (764, 684)
// no readout and no creation preview, as at (764, 678) on the strip. INFERRED: the same on row
// 672 (the change lies in y (670, 678]) and on the plot's last row.
#[must_use]
pub fn at(eq: &EqState, layout: &Layout, p: Point) -> Option<Hover> {
    let target = hit::hit(eq, layout, p);
    let (band, part, mut preview) = match target {
        Target::Node(band) | Target::Area(band) => (Some(band), part(eq, layout, p, target), None),
        // A press here is the curve's, but a band area under it still shows its fill (Curve).
        // On the curve's outer side, the band whose own curve it is (NearCurve: a
        // band's curve is drawn through the grid map, so the pointer that created it may sit a
        // fraction of a px outside its area): its parameter display reads it, no fill shows.
        // The ghost only on the curve as drawn: under Bypass a band's own curve is the curve's
        // target too (`hit::hit`), with that band's hover and no ghost (measured at
        // (580, 214): B1's box, no node).
        Target::CompositeCurve => {
            let ghost = hit::on_composite(eq, layout, p).then_some(Preview::Curve { x: p.x });
            let (band, part) = if let Some(band) = hit::area_at(eq, layout, p) {
                (Some(band), BandPart::Curve)
            } else if let Some(band) = hit::band_curve_at(eq, layout, p) {
                (Some(band), BandPart::NearCurve)
            } else {
                (None, BandPart::default())
            };
            (band, part, ghost)
        }
        // See `PREVIEW_CLEAR_PX` (flat and sloped; INFERRED
        // with a selection). A single click without Ctrl there creates nothing either (the release
        // of a background click, `mod.rs`).
        Target::Background => {
            let clear = hit::in_clear(eq, layout, p);
            let preview = Preview::Background { x: p.x, y: p.y };
            (None, BandPart::default(), (!clear).then_some(preview))
        }
        Target::FreqScale | Target::Control | Target::MeterReadout => {
            (None, BandPart::default(), None)
        }
    };
    if eq.next_free_band().is_none() {
        preview = None;
    }
    let readout_x = readout_on(target, layout, p);
    shows(Hover {
        band,
        part,
        preview,
        readout_x,
    })
}

/// `hover` with the readout for a pointer at `p` during a held left press that has not become a
/// drag (a background or curve press, `Interaction::hover_at`): its band and preview as they
/// are, the readout as [`at`] gives it there.
#[must_use]
pub fn with_readout(
    eq: &EqState,
    layout: &Layout,
    p: Point,
    hover: Option<Hover>,
) -> Option<Hover> {
    let readout_x = readout_on(hit::hit(eq, layout, p), layout, p);
    shows(Hover {
        readout_x,
        ..hover.unwrap_or_default()
    })
}

/// `hover`, or `None` if it shows nothing (no band, no preview, no readout).
fn shows(hover: Hover) -> Option<Hover> {
    let shown = hover.band.is_some() || hover.preview.is_some() || hover.readout_x.is_some();
    shown.then_some(hover)
}

/// The readout for a pointer at `p` on `target`: none on a dot, on the frequency-scale strip or
/// a control, otherwise [`readout_x`].
// VERIFIED (D17a: 7 trial captures, 5 H1
// shots): no readout with the pointer on a dot, hovered, pressed or after the release; shown on
// the curve 40 px right of the dot and 24 px below it. The dot decides, not the box ("283.9 Hz"
// `slope-menu-open-lowshelf`, "998.3 Hz" `create-dbl-1k-bot`: the box shown, the pointer off
// the dot).
// VERIFIED (both repeats; no button
// held, no scale drag before): "2031 Hz" at (764, 450 / 640 / 648 / 655 / 662 / 670), none at
// (764, 678), (764, 684) and (400, 678); the change lies in y (670, 678], which the strip's top
// row 673 fits. The scale's press rows next to the strip are the strip's (`hit::hit`). INFERRED:
// none on the strip during a held background or curve press moved onto it (S1 measured no button
// held only).
fn readout_on(target: Target, layout: &Layout, p: Point) -> Option<f64> {
    let off = !matches!(
        target,
        Target::Control | Target::MeterReadout | Target::FreqScale | Target::Node(_)
    );
    off.then(|| readout_x(layout, p)).flatten()
}

/// The readout's pointer x for a pointer at `p` that is on the display, not on a dot, the
/// frequency-scale strip or a control: `p.x` on the readout's columns
/// (`draw::readout::frequency`, the one rule), whatever else is under it — the background, a
/// curve, a band's area; `None` off them. [`at`] gives none on a dot, on the strip and its press
/// rows, or over a control ([`Target::Control`]: the bars' items, the bottom strip, the range
/// button, the meter, the plot's last row), and the machine none while a button is held, but for
/// a left press
/// on the background or the curve that has not become a drag (`Interaction::hover_at`).
// VERIFIED: a background press held still keeps it,
// and a curve press 1 px up (held, two shots). INFERRED: hidden
// once the press is a drag or a lasso, during a right or middle press, and for a held press on a
// band's area, the scale, with Alt or a double-click's second press (unmeasured; today's
// rule kept); it follows the pointer while the press is held.
// VERIFIED none on the frequency-scale strip
// (`readout_on`). INFERRED: none over the bars, the range button or the meter (still
// unmeasured there; a hover sweep would settle it).
#[must_use]
pub fn readout_x(layout: &Layout, p: Point) -> Option<f64> {
    readout::frequency(layout, p.x).map(|_| p.x)
}

/// Which part of its band a pointer at `p` on a dot or area `target` is on: the dot; the band's
/// own curve as drawn within [`CURVE_HIT_PX`](super::constants::CURVE_HIT_PX)
/// (`hit::near_own_curve`); otherwise its area. (On the overall curve [`at`] decides: Curve over
/// the band's area, NearCurve outside it.)
// VERIFIED (`slope-menu-open-lowshelf`):
// the pointer on B2's curve at the click point (487, 628), on the overall curve too, keeps the
// warm fill. Own curve off the overall curve counted as curve: INFERRED ("near an unselected
// band's curve"). The overall curve inside a band's area but far from that band's own curve
// counted as curve (`at`): INFERRED, only the own-curve case is captured.
fn part(eq: &EqState, layout: &Layout, p: Point, target: Target) -> BandPart {
    match target {
        Target::Node(_) => BandPart::Dot,
        Target::Area(band) if hit::near_own_curve(&hit::drawn(eq, band), layout, p) => {
            BandPart::Curve
        }
        _ => BandPart::Area,
    }
}

/// The hover while the left button is held at `p` on `target`, the target that press acts on
/// (the machine's: `hit::press_target`, or `hit::as_selected` on a double-click's second press,
/// as on a single one): its band, no preview (spec rule 2).
#[must_use]
pub fn while_pressed(eq: &EqState, layout: &Layout, p: Point, target: Target) -> Option<Hover> {
    match target {
        Target::Node(band) | Target::Area(band) => {
            Some(Hover::on(band, part(eq, layout, p, target)))
        }
        _ => None,
    }
}

/// The preview `hover` shows over `bands` with the plug-in not bypassed ([`look_on`] with
/// `bypassed` false; the display draws through [`look_on`] with its flag). Tests only: no
/// production caller may ignore the flag (review m2).
#[cfg(test)]
#[must_use]
pub fn look(bands: &Bands, layout: &Layout, hover: Option<Hover>) -> Option<Look> {
    look_on(bands, layout, hover, false)
}

/// The preview `hover` shows over `bands` ([`at`] holds none where a click creates nothing),
/// the plug-in `bypassed` or not: the ghost node sits on the summed curve's row as drawn
/// ([`hit::summed_row_at`] under the bands' Depth, the row [`hit::composite_y`] gives the zones),
/// so on the flat 0 dB row while bypassed.
#[must_use]
pub fn look_on(
    bands: &Bands,
    layout: &Layout,
    hover: Option<Hover>,
    bypassed: bool,
) -> Option<Look> {
    // The ghost's row is the summed curve's as drawn, under the bands' Depth.
    let (summed_row_at, scale) = (hit::summed_row_at, bands.gain_scale);
    Some(match hover?.preview? {
        Preview::Background { x, y } => {
            let pointer = Point::new(x, y);
            Look::Curve {
                band: create::on_background(layout, pointer),
                pointer,
                dashed: bands.selected != 0,
            }
        }
        // The shape a press there creates: every creation from the summed curve takes the curve
        // zone's shape at its column (the drag, the double-click, Ctrl+click); bands and bypass
        // do not move the zones.
        Preview::Curve { x } => Look::Ghost {
            centre: Point::new(x, summed_row_at(layout, &bands.slots, (bypassed, scale), x)),
            shape: create::on_curve(layout, x).shape,
        },
    })
}

#[cfg(test)]
mod tests {
    use sauceeq_dsp::band::{BandParams, Shape};

    use super::look_on;
    use crate::backend::{DisplayRange, MockBackend};
    use crate::graph::draw::Bands;
    use crate::graph::draw::preview::{self, Look};
    use crate::graph::geometry::{Point, product_layout};
    use crate::graph::interaction::{Button, InputEvent, Interaction, Modifiers, apply, handle};
    use crate::graph::layout::Layout;
    use crate::model::EqState;

    /// One frequency inside each of the five curve zones (below 15 Hz, 15 – 40 Hz, 40 Hz –
    /// 10 kHz, 10 – 20 kHz, above 20 kHz) and the shape the zone creates.
    const ZONES: [(f64, Shape); 5] = [
        (12.0, Shape::LowCut),
        (25.0, Shape::LowShelf),
        (1000.0, Shape::Bell),
        (14_000.0, Shape::HighShelf),
        (22_000.0, Shape::HighCut),
    ];

    /// The empty display, or (`bypassed`) B1 Bell 1 kHz +6 dB under global Bypass: either way the
    /// summed curve as drawn lies on the 0 dB row.
    fn state(bypassed: bool) -> EqState {
        let mut eq = EqState::default();
        if bypassed {
            let mut bell = BandParams::default_for(Shape::Bell);
            bell.gain_db = 6.0;
            eq.create_band(bell);
            eq.snapshot.output.bypass = true;
        }
        eq
    }

    /// `events` through the interaction machine `m`, each event's actions applied to `eq`.
    fn run(eq: &mut EqState, m: &mut Interaction, layout: &Layout, events: &[InputEvent]) {
        let backend = MockBackend::default();
        for &event in events {
            let actions = handle(m, eq, layout, event);
            apply(&actions, eq, &backend);
        }
    }

    fn look(eq: &EqState, layout: &Layout) -> Option<Look> {
        let bands = Bands::new(&eq.snapshot, &eq.selection);
        look_on(&bands, layout, eq.hover, eq.snapshot.output.bypass)
    }

    fn mv(pos: Point, t_ms: u64) -> InputEvent {
        let mods = Modifiers::default();
        InputEvent::Move { pos, mods, t_ms }
    }

    fn press(pos: Point, mods: Modifiers, clicks: u8, t_ms: u64) -> InputEvent {
        let button = Button::Left;
        InputEvent::Press {
            button,
            pos,
            mods,
            clicks,
            t_ms,
        }
    }

    fn release(pos: Point, mods: Modifiers) -> InputEvent {
        let button = Button::Left;
        InputEvent::Release { button, pos, mods }
    }

    /// The shape of the one band `events` create from `bypassed`'s state, the pointer first
    /// arriving at `p` from off the display.
    fn created(layout: &Layout, bypassed: bool, p: Point, events: &[InputEvent]) -> Shape {
        let (mut eq, mut m) = (state(bypassed), Interaction::default());
        run(&mut eq, &mut m, layout, &[InputEvent::Leave, mv(p, 0)]);
        let before = eq.snapshot.bands.map(|s| s.used);
        run(&mut eq, &mut m, layout, events);
        let new: Vec<_> = (0..before.len())
            .filter(|&i| eq.snapshot.bands[i].used && !before[i])
            .collect();
        assert_eq!(new.len(), 1, "{p:?} {bypassed}: one band from {events:?}");
        eq.snapshot.bands[new[0]].params.shape
    }

    /// The ghost carries the shape a press at its column creates — at one column
    /// inside each of the five curve zones the ghost's shape is the zone's, and it is the shape
    /// of the band a curve drag, a double-click and a Ctrl+click there actually create; the same
    /// under global Bypass.
    #[test]
    fn f3_ghost_shape_is_the_shape_a_press_creates() {
        let layout = product_layout(DisplayRange::Db12);
        let y0 = layout.y_of_db(0.0);
        let none = Modifiers::default();
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::default()
        };
        for bypassed in [false, true] {
            for (hz, want) in ZONES {
                let x = layout.pointer_x_of_freq(hz).round();
                let p = Point::new(x, y0);
                let (mut eq, mut m) = (state(bypassed), Interaction::default());
                run(&mut eq, &mut m, &layout, &[InputEvent::Leave, mv(p, 0)]);
                let Some(Look::Ghost { shape, .. }) = look(&eq, &layout) else {
                    panic!("{hz} Hz {bypassed}: a ghost: {:?}", look(&eq, &layout));
                };
                assert_eq!(shape, want, "{hz} Hz {bypassed}: the ghost's shape");
                let below = Point::new(x, y0 + 30.0);
                let drag = [press(p, none, 1, 10), mv(below, 20), release(below, none)];
                let double = [
                    press(p, none, 1, 10),
                    release(p, none),
                    press(p, none, 2, 100),
                    release(p, none),
                ];
                let ctrl_click = [press(p, ctrl, 1, 10), release(p, ctrl)];
                for (name, events) in [
                    ("drag", &drag[..]),
                    ("double-click", &double[..]),
                    ("Ctrl+click", &ctrl_click[..]),
                ] {
                    let made = created(&layout, bypassed, p, events);
                    assert_eq!(made, shape, "{hz} Hz {bypassed}: the {name}'s band");
                }
            }
        }
    }

    /// After a single-click creation the ghost — and with it its mark — is held back
    /// while the pointer has not moved; a 1 px move onto the new band's curve brings both. The
    /// measured single click of `create-single-click-unselected`: B1 Bell 1 kHz 0 dB, a click at
    /// (487, 628) creates the Low Cut B2, whose curve passes under the pointer.
    #[test]
    fn ghost_mark_held_back_after_a_single_click_creation() {
        let layout = product_layout(DisplayRange::Db12);
        let at = crate::scenes::SINGLE_CLICK_AT;
        let p = Point::new(f64::from(at.x), f64::from(at.y));
        let mut eq = EqState::default();
        let mut bell = BandParams::default_for(Shape::Bell);
        bell.freq_hz = 1000.0;
        eq.create_band(bell);
        let mut m = Interaction::default();
        let none = Modifiers::default();
        let click = [
            InputEvent::Leave,
            mv(p, 0),
            press(p, none, 1, 10),
            release(p, none),
        ];
        run(&mut eq, &mut m, &layout, &click);
        let b2 = eq.snapshot.bands[1];
        assert!(
            b2.used && b2.params.shape == Shape::LowCut,
            "the click created B2"
        );
        let held = look(&eq, &layout);
        assert!(
            !matches!(held, Some(Look::Ghost { .. })),
            "held back: {held:?}"
        );
        assert_eq!(preview::ghost_mark(&layout, held, None), None);
        let moved_to = Point::new(p.x + 1.0, p.y);
        run(&mut eq, &mut m, &layout, &[mv(moved_to, 500)]);
        let moved = look(&eq, &layout);
        assert!(
            matches!(moved, Some(Look::Ghost { .. })),
            "after 1 px: {moved:?}"
        );
        assert!(preview::ghost_mark(&layout, moved, None).is_some());
    }
}
