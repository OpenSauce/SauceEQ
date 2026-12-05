//! The hit test (ARCHITECTURE §5): the bars' items, dot, then the display's own controls, then
//! the overall curve, then a band's coloured area, then the background; and,
//! for the wheel, a band's own curve. A press (not the hover, not the wheel) in a
//! corner zone of the layout is a control's, right after the bars ([`in_corner`]).

use sauceeq_dsp::band::{BandId, BandParams};

use super::Target;
use super::constants as k;
use crate::backend::BandSlot;
use crate::bar;
use crate::graph::geometry::{self, Point};
use crate::graph::layout::Layout;
use crate::model::EqState;

/// The window `layout` was built for.
fn window(layout: &Layout) -> iced::Size {
    layout.window()
}

/// What a press at `p` lands on: a bar item or the bottom strip band (`bar::layout::captures` on
/// the layout's regions: the bars take that press first, so it is a control here) → dot → frequency scale → the meter's
/// readout box while metering is on → controls → the scale's press rows next to the strip, the
/// plot's last row a control ([`scale_rows`]) → overall curve → band area → background.
// The manual: "Click the EQ band's dot or the colored area
// around it to select it." The overall curve before the area is INFERRED (a decision
// still open to confirm), leaning on a measured case (three bands created: a
// double-click at (891, 277), on the overall curve and 1 px inside the stray Low Cut's fill,
// created B1 at 0 dB, a creation on the curve) and another (the wheel target on B2's curve: the
// creation ghost is drawn at the pointer on the overall curve while B2 is hovered).
#[must_use]
pub fn hit(eq: &EqState, layout: &Layout, p: Point) -> Target {
    let at = iced::Point::new(p.x as f32, p.y as f32);
    if bar::layout::captures(layout.regions(), window(layout), at) {
        return Target::Control;
    }
    if let Some(band) = dot_at(eq, layout, p) {
        return Target::Node(band);
    }
    if geometry::over_freq_scale(layout, p) {
        return Target::FreqScale;
    }
    // The readout's press resets it; with metering off nothing
    // is drawn there and the press does nothing (a control's).
    if eq.snapshot.output.metering && geometry::over_meter_readout(layout, p) {
        return Target::MeterReadout;
    }
    if geometry::over_control(layout, p) {
        return Target::Control;
    }
    if let Some(target) = scale_rows(layout, p) {
        return target;
    }
    if on_composite(eq, layout, p) {
        return Target::CompositeCurve;
    }
    if let Some(band) = area_at(eq, layout, p) {
        return Target::Area(band);
    }
    if near_curve_under_bypass(eq, layout, p) {
        return Target::CompositeCurve;
    }
    Target::Background
}

/// Under global Bypass (`snapshot.output.bypass`), whether `p`, outside every band's area, lies
/// near a band's own curve ([`band_curve_at`]): the shaped response the summed curve follows
/// when not bypassed. [`hit`] gives it the overall curve's target, so a press there is the
/// curve's (a single click makes nothing, a double click creates at the pointer's row) and the
/// hover names that band ([`BandPart::NearCurve`](crate::model::state::BandPart::NearCurve))
/// with no ghost (`hover::at`: the ghost only on the drawn curve, [`on_composite`]).
// Measured (both repeats): B1 Bell 1 kHz +6 dB unselected, Bypass on, at (580, 214),
// 0.9 px above B1's curve and outside its area, a single click makes and selects nothing with
// B1's box shown, a double click creates B2 at the pointer's row (+3.351353 dB), selected: as
// with Bypass off, where the point is on the summed curve. Before, it was the background (a
// click created). INFERRED: a band's own curve rather than the unbypassed summed curve (one band
// traced, the two are one curve there); `CURVE_HIT_PX` as the reach (only 0.9 px traced); a drag
// from there creates as a curve drag; inside an area, the area's (unchanged).
fn near_curve_under_bypass(eq: &EqState, layout: &Layout, p: Point) -> bool {
    eq.snapshot.output.bypass && band_curve_at(eq, layout, p).is_some()
}

/// What the plot rows next to the frequency-label strip are, from the layout at every size: the
/// [`SCALE_ROWS_ABOVE_STRIP`](k::SCALE_ROWS_ABOVE_STRIP) rows above its top and the rows under its
/// bottom but the plot's last are the scale ([`Target::FreqScale`]: its drag, its double-click,
/// nothing else); the plot's last [`INERT_ROWS_AT_PLOT_BOTTOM`](k::INERT_ROWS_AT_PLOT_BOTTOM)
/// rows a control (a press there does nothing); `None` elsewhere. [`hit`] asks it after a dot,
/// the meter and the controls, so those keep their place on these rows.
// VERIFIED at x 664:
// a press dragged up on rows 672, 673, 684 and 685 zooms as on the strip, on 671 (the plot) and
// 686 it does not; on 685 a click and a full-view double-click do nothing, a zoomed view's
// double-click returns the full view, a right press opens nothing. INFERRED: row 683 (untraced);
// the full width (traced at x 664); row 686 a control rather than the background (row 671's
// background press creates a Notch, 686's nothing) and its other gestures; the hover on row 672
// (none, the strip's: the readout's change point is only bracketed to (670, 678]); the readout of a
// press held onto these rows (none); with a selection and with modifiers the scale's rules; the
// wheel on these rows (nothing, as on the strip: against a wheel on the strip that zooms; not
// built here). Under the level meter these rows are the scale's as anywhere: the meter takes no
// press.
fn scale_rows(layout: &Layout, p: Point) -> Option<Target> {
    let (strip, plot) = (layout.label_strip(), layout.plot());
    if !geometry::covers(plot, p) {
        return None;
    }
    let (top, bottom) = (f64::from(strip.y), f64::from(strip.y + strip.height));
    let end = layout.plot_bottom();
    let inert = end - k::INERT_ROWS_AT_PLOT_BOTTOM;
    if (top - k::SCALE_ROWS_ABOVE_STRIP..top).contains(&p.y) || (bottom..inert).contains(&p.y) {
        Some(Target::FreqScale)
    } else if (inert..end).contains(&p.y) {
        Some(Target::Control)
    } else {
        None
    }
}

/// What a press at `p` that [`hit`] put on `target` acts on once `band` is the only selected
/// band: a selected dot wins over every other target after the bars and the corners ([`dot_at`],
/// [`in_corner`]), so `band`'s dot within [`DOT_HIT_RADIUS`](k::DOT_HIT_RADIUS) takes the press;
/// otherwise `target`.
#[must_use]
pub fn as_selected(
    eq: &EqState,
    layout: &Layout,
    p: Point,
    band: BandId,
    target: Target,
) -> Target {
    let at = iced::Point::new(p.x as f32, p.y as f32);
    let dot = geometry::node_pos(&eq.snapshot.band(band).params, layout);
    if dot.distance(p) <= k::DOT_HIT_RADIUS
        && !bar::layout::captures(layout.regions(), window(layout), at)
        && !in_corner(layout, p)
    {
        Target::Node(band)
    } else {
        target
    }
}

/// What press number `clicks` at `p` acts on: a control's in a corner zone ([`in_corner`]),
/// else [`hit`], except that a band area catches single presses only. The second press of a
/// double-click there acts as on the background (creates; "double-click … still
/// creates").
// INFERRED from the three-created-bands case: a double-click
// at (340, 277), 1 px below 0 dB inside the stray Low Cut 846 Hz's attenuated area, created B3.
// Single clicks there stay an open question.
// Measured (Bypass off, both repeats): on the 0 dB row at a boosted band's x ((664, 276),
// (580, 276), B1 Bell 1 kHz +6 dB) a single click creates B2 at 0 dB unselected, a Ctrl-click
// creates it selected, a drag 60 px up makes and selects nothing: the background's press. So the
// 0 dB line itself is outside every band's area ([`area_distance`], `k::ZERO_LINE_PX`), for the
// press as for the hover (measured: no box, no hover fill, the thin
// creation preview). INFERRED: the line's exact row (the reference's
// 0 dB row is a whole pixel, 276).
#[must_use]
pub fn press_target(eq: &EqState, layout: &Layout, p: Point, clicks: u8) -> Target {
    if in_corner(layout, p) {
        return Target::Control;
    }
    match hit(eq, layout, p) {
        Target::Area(_) if clicks >= 2 => Target::Background,
        target => target,
    }
}

/// The corners' rule ("the corners take every
/// press"): whether `p` lies in one of the layout's corner zones (`Regions::corners`:
/// the product's grip W − 21 … W − 1 × H − 22 … H − 1 — the bottom-left one is gone,
/// so x 0 … 15 there are the strip's and the plot's as at x 16; the reference has none). A press
/// there is [`Target::Control`]: nothing created, selected, zoomed or
/// panned. It is asked right after the bars' capture and before the
/// dot — by [`press_target`] before [`hit`] (whose first step, the bars' capture, gives a control
/// too), by [`as_selected`] beside the capture, and by the right press (`super::right_press`,
/// every press). [`hit`] itself does not ask it: the hover and the wheel there
/// stay the display's, as built.
pub(crate) fn in_corner(layout: &Layout, p: Point) -> bool {
    let at = iced::Point::new(p.x as f32, p.y as f32);
    let corners = layout.regions().corners;
    corners
        .iter()
        .any(|corner| corner.holds(window(layout), at))
}

/// Whether `p` is within [`COMPOSITE_HIT_PX`](k::COMPOSITE_HIT_PX) (vertically, `<=`) of the
/// overall curve at its drawn column ([`composite_y`]).
// Measured both sides: see `COMPOSITE_HIT_PX`.
#[must_use]
pub fn on_composite(eq: &EqState, layout: &Layout, p: Point) -> bool {
    (p.y - composite_y(eq, layout, p.x)).abs() <= k::COMPOSITE_HIT_PX
}

/// Whether `p` is in the clear band: within [`PREVIEW_CLEAR_PX`](k::PREVIEW_CLEAR_PX)
/// (vertically, `<=`) of the overall curve at its drawn column ([`composite_y`]). On the
/// background there the hover shows no creation preview (`hover::at`) and a single click without
/// Ctrl creates nothing (the release of a background click, `mod.rs`).
// Measured below the curve (flat, sloped, a click): see `PREVIEW_CLEAR_PX`. INFERRED: the drawn column as the frame.
#[must_use]
pub fn in_clear(eq: &EqState, layout: &Layout, p: Point) -> bool {
    (p.y - composite_y(eq, layout, p.x)).abs() <= k::PREVIEW_CLEAR_PX
}

/// The overall curve's row at column `x`, the curve [`on_composite`] and [`in_clear`] (and so
/// [`hit`], [`press_target`] and the hover) measure from: the summed curve as drawn
/// ([`summed_row_at`] over the snapshot's bands under Depth, as [`drawn`]; flat on 0 dB while the
/// plug-in is bypassed, the snapshot's `output.bypass`, the flag the display draws with).
#[must_use]
pub fn composite_y(eq: &EqState, layout: &Layout, x: f64) -> f64 {
    let output = &eq.snapshot.output;
    summed_row_at(
        layout,
        &eq.snapshot.bands,
        (output.bypass, output.gain_scale),
        x,
    )
}

/// `band`'s parameters as its curve is drawn and hit-tested: under Depth (the snapshot's
/// `output.gain_scale`, [`geometry::heard`]), as the display draws it (`draw::Bands::drawn`).
/// Its dot stays on its own gain ([`dot_at`]).
#[must_use]
pub fn drawn(eq: &EqState, band: BandId) -> BandParams {
    geometry::heard(
        &eq.snapshot.band(band).params,
        eq.snapshot.output.gain_scale,
    )
}

/// The summed curve's row at column `x` over `slots`, every band under Depth `scale`
/// ([`geometry::heard`]): the sum of the used bands' dB (`geometry::composite_db_at`'s sum, in
/// its order), or the 0 dB row while `bypassed` — the row the summed curve is drawn on then
/// (`draw::top_at`, `curves::draw_composite_flat`). The one row of both the zones
/// ([`composite_y`]) and the ghost node's centre (`hover::look_on`).
// Measured (both repeats 0 px): under global Bypass the ghost node sits on the flat 0 dB row at the
// pointer's column ((664, 276), (580, 276)), none on the shaped response ((664, 220),
// (580, 214): the band's hover). INFERRED: a press on the flat line under Bypass is the summed
// curve's press (only the hover was traced; a press there is unmeasured).
pub(crate) fn summed_row_at(
    layout: &Layout,
    slots: &[BandSlot],
    (bypassed, scale): (bool, f64),
    x: f64,
) -> f64 {
    if bypassed {
        return layout.y_of_db(0.0);
    }
    let f = layout.freq_of_x(x);
    let used = slots.iter().filter(|s| s.used);
    let db = |s: &BandSlot| geometry::band_db(&geometry::heard(&s.params, scale), f);
    layout.y_of_db(used.map(db).sum())
}

/// Whether a used band of `slots` has its dot under `p`: [`dot_at`]'s reach without its choice
/// between dots, for a layer that has the drawn bands and not the state (the range button's
/// pointed look, `graph::plot_layers::Edges`: a dot over the closed button takes its press).
#[must_use]
pub fn any_dot_at(slots: &[BandSlot], layout: &Layout, p: Point) -> bool {
    let reach =
        |s: &&BandSlot| geometry::node_pos(&s.params, layout).distance(p) <= k::DOT_HIT_RADIUS;
    slots.iter().filter(|s| s.used).any(|s| reach(&s))
}

/// The dot under `p`. A selected dot wins (VERIFIED); otherwise the nearest centre
/// (INFERRED); equal distances go to the lower band number.
#[must_use]
pub fn dot_at(eq: &EqState, layout: &Layout, p: Point) -> Option<BandId> {
    let mut best: Option<(bool, f64, BandId)> = None;
    for band in eq.used_bands() {
        let dist = geometry::node_pos(&eq.snapshot.band(band).params, layout).distance(p);
        let selected = eq.selection.contains(band);
        let better = best.is_none_or(|(s, d, _)| (selected && !s) || (selected == s && dist < d));
        if dist <= k::DOT_HIT_RADIUS && better {
            best = Some((selected, dist, band));
        }
    }
    best.map(|(_, _, band)| band)
}

/// A band's selectable area is only where its own curve is at least this far from 0 dB.
// INFERRED (orchestrator decision): the area is between the band's own
// curve and 0 dB where |band dB| ≥ 0.5, for every shape, so a cut's passband (≈ 0 dB) is not its
// area and a click there creates. The drawn fill is unchanged (`draw::fills`).
pub const AREA_MIN_DB: f64 = 0.5;
const _: () = assert!(AREA_MIN_DB > 0.0 && AREA_MIN_DB < 1.0);

/// Whether the display point `p` (pixel-index coordinates) lies in the selectable area of a band
/// with `params`: between its own curve (`geometry::band_db`, as drawn) and 0 dB, in a column
/// where the curve is at least [`AREA_MIN_DB`] from 0 dB, and not on the 0 dB line itself (within
/// [`ZERO_LINE_PX`](k::ZERO_LINE_PX), `<`); if so, `p`'s vertical distance to the curve in px.
// The 0 dB line is the background's for the hover and the press
// (measured): see `ZERO_LINE_PX`.
#[must_use]
pub fn area_distance(params: &BandParams, layout: &Layout, p: Point) -> Option<f64> {
    let db = geometry::band_db(params, layout.freq_of_x(p.x));
    let zero = layout.y_of_db(0.0);
    if db.abs() < AREA_MIN_DB || (p.y - zero).abs() < k::ZERO_LINE_PX {
        return None;
    }
    let curve = layout.y_of_db(db);
    let (top, bottom) = (curve.min(zero), curve.max(zero));
    (top..=bottom).contains(&p.y).then(|| (p.y - curve).abs())
}

/// Whether `p` is within [`CURVE_HIT_PX`](k::CURVE_HIT_PX) of the own curve of a band with
/// `params`, as drawn (`geometry::band_db`): the pointer is on that band's curve
/// (`hover`'s [`BandPart::Curve`](crate::model::state::BandPart::Curve)).
#[must_use]
pub fn near_own_curve(params: &BandParams, layout: &Layout, p: Point) -> bool {
    let curve = layout.y_of_db(geometry::band_db(params, layout.freq_of_x(p.x)));
    (p.y - curve).abs() <= k::CURVE_HIT_PX
}

/// The band whose selectable area holds `p` ([`area_distance`], selected or not). Of several,
/// the one whose own curve is nearest `p` vertically (INFERRED, spec rule 4); equal distances
/// go to the lower band number.
#[must_use]
pub fn area_at(eq: &EqState, layout: &Layout, p: Point) -> Option<BandId> {
    let mut best: Option<(f64, BandId)> = None;
    for band in eq.used_bands() {
        if let Some(dist) = area_distance(&drawn(eq, band), layout, p)
            && best.is_none_or(|(d, _)| dist < d)
        {
            best = Some((dist, band));
        }
    }
    best.map(|(_, band)| band)
}

/// The band whose own curve passes within [`CURVE_HIT_PX`](k::CURVE_HIT_PX) of `p` (nearest;
/// ties to the lower number), its curve as drawn (`geometry::band_db`, no mirror above fs/2).
/// A curve column on the 0 dB line (within the tolerance) is not that band's: it cannot be
/// told from the flat curves of the other bands (INFERRED).
// Wheel on B2's curve 30 px right of / 10 px below its dot VERIFIED.
#[must_use]
pub fn band_curve_at(eq: &EqState, layout: &Layout, p: Point) -> Option<BandId> {
    let (f, zero) = (layout.freq_of_x(p.x), layout.y_of_db(0.0));
    let mut best: Option<(f64, BandId)> = None;
    for band in eq.used_bands() {
        let y = layout.y_of_db(geometry::band_db(&drawn(eq, band), f));
        let dist = (p.y - y).abs();
        let off_zero = (y - zero).abs() > k::CURVE_HIT_PX;
        if dist <= k::CURVE_HIT_PX && off_zero && best.is_none_or(|(d, _)| dist < d) {
            best = Some((dist, band));
        }
    }
    best.map(|(_, band)| band)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::DisplayRange;
    use crate::graph::layout::FreqView;
    use crate::regions::Regions;

    /// The display's target never lies under the preset name. On the product the name is cut to
    /// its block (n: 180 at 1187, 85 at 920) and the top strip captures every press above its
    /// rows, so every pixel of the press columns `on_preset_name` takes for a long name is a control, at
    /// the largest and the smallest width.
    #[test]
    fn the_display_never_targets_under_a_long_preset_name() {
        let long = "Mastering chain for the long evening session";
        let eq = EqState::default();
        let regions = &Regions::PRODUCT;
        for (w, h) in [(1187.0, 712.0), (920.0, 384.0)] {
            let window = iced::Size::new(w, h);
            let layout = Layout::new(window, regions, DisplayRange::Db12, FreqView::full());
            let width = bar::draw::preset_name_width(long, regions, window);
            let (left, right) = bar::layout::preset_name_room(regions, window);
            assert!(width <= right - left, "cut to the room at {w}: {width}");
            let mut checked = 0;
            for y in 0..24 {
                for x in (left.floor() as i32 - 6)..(right.ceil() as i32 + 6) {
                    let at = iced::Point::new(x as f32 + 0.5, y as f32 + 0.5);
                    if bar::layout::on_preset_name(regions, window, at, width) {
                        let p = Point::new(f64::from(at.x), f64::from(at.y));
                        assert_eq!(hit(&eq, &layout, p), Target::Control, "({x}, {y}) at {w}");
                        checked += 1;
                    }
                }
            }
            assert!(checked > 1000, "the name's columns at {w}: {checked}");
        }
    }
}
