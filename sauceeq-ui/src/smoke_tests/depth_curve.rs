//! Depth (the band-gain factor) in the plot, through the whole app (issue #13, part 4d; the
//! orchestrator's call 5): away from 100 % every curve is drawn as heard — the
//! band under `BandParams::with_gain_scale`, as the processor gets it — while the band's dot and
//! its gain stay on the band's own gain. Expected levels are the spec's literals (B1 +12 dB at
//! 50 % → +6.0 dB; a High Shelf +8 dB at 50 % → plateau +4.0 dB, dot +4.0 dB); rows and columns
//! come from the rig's own layout.

use sauceeq_dsp::band::{BandId, BandParams, Shape, Slope};

use super::{Px, Rig, node_pixels, rgb};
use crate::app::Message;
use crate::backend::{BandSlot, DisplayRange, EqSnapshot, OutputParam, ParamId, ParamValue};
use crate::graph::geometry;
use crate::model::state::Preview;

/// The gain a 30 px drag up writes into B1 (+12 dB) at range 30: 12 + 30 / 7.4, the product
/// rig's 7.4 px per dB there (`Layout::y_of_db(0) − y_of_db(1)` at range 30, read off the
/// layout on 2026-12-05) — measured, not derived from the layout in the test.
const DRAGGED_DB: f64 = 16.054_054_054;

/// A used band of `shape` at `freq_hz`, `gain_db`, Q 1, 12 dB/oct, enabled, not soloed.
fn band(shape: Shape, freq_hz: f64, gain_db: f64) -> BandSlot {
    BandSlot {
        used: true,
        params: BandParams {
            shape,
            slope: Slope::DbPerOct(12.0),
            freq_hz,
            gain_db,
            q: 1.0,
            enabled: true,
        },
        solo: false,
    }
}

/// The product rig at range 30 dB, Depth `scale`, with `slot` as B1 (or no band), nothing
/// selected, the pointer away.
fn rig(slot: Option<BandSlot>, scale: f64) -> Rig {
    let mut snapshot = EqSnapshot {
        display_range: DisplayRange::Db30,
        ..EqSnapshot::default()
    };
    snapshot.output.gain_scale = scale;
    if let Some(slot) = slot {
        snapshot.bands[0] = slot;
    }
    Rig::product_with(snapshot)
}

/// The rig's frame and B1's drawn dot centre (`None` without a band).
fn shot(slot: Option<BandSlot>, scale: f64) -> (Vec<u8>, Option<Px>) {
    let mut rig = rig(slot, scale);
    let dot = slot.map(|s| rig.centre(&s.params));
    (rig.frame(), dot)
}

/// Every pixel of the plot (the rig's layout) outside the ±14 px boxes around `dots`.
fn plot_pixels(rig: &Rig, dots: &[Px]) -> Vec<Px> {
    let plot = rig.layout().plot();
    let (x0, y0) = (plot.x as u32, plot.y as u32);
    let (x1, y1) = (x0 + plot.width as u32, y0 + plot.height as u32);
    let near = |(x, y): Px, (cx, cy): Px| x.abs_diff(cx) <= 14 && y.abs_diff(cy) <= 14;
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&p| !dots.iter().any(|&d| near(p, d)))
        .collect()
}

/// The plot pixels (outside the boxes around `dots`) where frames `a` and `b` differ.
fn plot_differences(a: &[u8], b: &[u8], dots: &[Px]) -> Vec<Px> {
    let rig = rig(None, 1.0);
    let pixels = plot_pixels(&rig, dots);
    pixels
        .into_iter()
        .filter(|&p| rgb(a, p) != rgb(b, p))
        .collect()
}

/// Rec. 601 luma change of pixel `p` between frames `a` and `b`.
fn luma_change(a: &[u8], b: &[u8], p: Px) -> f64 {
    let l =
        |c: [i32; 3]| 0.299 * f64::from(c[0]) + 0.587 * f64::from(c[1]) + 0.114 * f64::from(c[2]);
    (l(rgb(a, p)) - l(rgb(b, p))).abs()
}

/// The top of what `with` draws over `empty` in column `x`: from the plot's top down, the first
/// row whose luma changed by more than 20 levels (rows in `skip` passed over), then the row of the
/// largest change within the 4 rows from it — the uppermost stroke's centre.
fn top_row(rig: &Rig, (with, empty): (&[u8], &[u8]), x: u32, skip: &[u32]) -> u32 {
    let plot = rig.layout().plot();
    let (top, bottom) = (plot.y as u32, (plot.y + plot.height) as u32);
    let change = |y: u32| luma_change(with, empty, (x, y));
    let first = (top..bottom)
        .filter(|y| !skip.contains(y))
        .find(|&y| change(y) > 20.0)
        .unwrap_or_else(|| panic!("nothing drawn in column {x}"));
    (first..first + 4)
        .max_by(|&a, &b| change(a).total_cmp(&change(b)).then(b.cmp(&a)))
        .expect("four rows")
}

/// The row (pixel index) of `db` on the rig's display.
fn row_of(rig: &Rig, db: f64) -> u32 {
    rig.layout().y_of_db(db).round() as u32
}

/// The column (pixel index) of `hz` on the rig's display.
fn column_of(rig: &Rig, hz: f64) -> u32 {
    rig.layout().x_of_freq(hz).round() as u32
}

/// The ±14 rows around `dot`'s centre row.
fn dot_rows(dot: Px) -> Vec<u32> {
    (dot.1 - 14..=dot.1 + 14).collect()
}

/// B1 Bell 1 kHz +12 dB Q 1 at range 30 and Depth 50 %: its curve's top at 1 kHz is on the row of
/// +6.0 dB (± 1 px), its dot's centre on the row of +12.0 dB with the dot drawn there, its gain
/// still 12.0 and nothing sent to the host. Outside the two dots' boxes the plot is, pixel for
/// pixel, that of a Bell +6 dB at 100 %: the band's curve, the sum curve and the sum's fill all
/// scaled (nothing selected and the pointer away, so no band fill is drawn; the selected band's
/// fill is `row_depth_selected_b1_at_half_draws_a_selected_plus_6_bell`'s).
#[test]
fn row_depth_b1_bell_plus_12_at_half_draws_plus_6_and_keeps_its_dot() {
    let b1 = band(Shape::Bell, 1000.0, 12.0);
    let mut rig = rig(Some(b1), 0.5);
    let frame = rig.frame();
    let (empty, _) = shot(None, 0.5);

    let dot = rig.centre(&b1.params);
    assert_eq!(
        dot.1,
        row_of(&rig, 12.0),
        "the dot on the band's own +12 dB"
    );
    assert!(node_pixels(&frame, dot) > 20, "the dot drawn at {dot:?}");
    let x = column_of(&rig, 1000.0);
    let top = top_row(&rig, (&frame, &empty), x, &dot_rows(dot));
    let six = row_of(&rig, 6.0);
    assert!(
        top.abs_diff(six) <= 1,
        "curve top row {top}, +6.0 dB row {six}"
    );

    assert_eq!(rig.only().gain_db, 12.0, "the band's gain reads 12.0");
    assert_eq!(rig.mock.snapshot().bands[0].params.gain_db, 12.0);
    assert!(
        rig.mock.calls().is_empty(),
        "nothing sent: {:?}",
        rig.mock.calls()
    );

    let (plain_six, six_dot) = shot(Some(band(Shape::Bell, 1000.0, 6.0)), 1.0);
    let six_dot = six_dot.expect("a dot");
    let diff = plot_differences(&frame, &plain_six, &[dot, six_dot]);
    assert!(
        diff.is_empty(),
        "{} pixels differ, first {:?}",
        diff.len(),
        diff.first()
    );
}

/// Depth 0 %: the curve lies on the 0 dB line — the plot outside the dots' boxes is that of the
/// Bell at 0 dB at 100 % — and the dot stays on the row of +12.0 dB.
#[test]
fn row_depth_zero_draws_the_0_db_line_and_the_dot_stays() {
    let b1 = band(Shape::Bell, 1000.0, 12.0);
    let (frame, dot) = shot(Some(b1), 0.0);
    let dot = dot.expect("a dot");
    let rig = rig(Some(b1), 0.0);
    assert_eq!(dot.1, row_of(&rig, 12.0), "the dot on +12 dB");
    assert!(node_pixels(&frame, dot) > 20, "the dot drawn at {dot:?}");
    let (flat, flat_dot) = shot(Some(band(Shape::Bell, 1000.0, 0.0)), 1.0);
    let diff = plot_differences(&frame, &flat, &[dot, flat_dot.expect("a dot")]);
    assert!(
        diff.is_empty(),
        "{} pixels differ, first {:?}",
        diff.len(),
        diff.first()
    );
}

/// Depth 200 %: +12 dB is drawn as +24 dB (as a Bell +24 dB at 100 %); a +20 dB or −20 dB band is
/// drawn at ±30.0 dB, where the processor clamps the scaled gain (`BandParams::clamp` in
/// `set_band`, ±30 dB), not at ±40 dB — the drawing clamps as the audio does.
#[test]
fn row_depth_double_draws_plus_24_and_clamps_at_30_db_as_the_audio() {
    for (gain, heard) in [(12.0, 24.0), (20.0, 30.0), (-20.0, -30.0)] {
        let (frame, dot) = shot(Some(band(Shape::Bell, 1000.0, gain)), 2.0);
        let (want, want_dot) = shot(Some(band(Shape::Bell, 1000.0, heard)), 1.0);
        let dots = [dot.expect("a dot"), want_dot.expect("a dot")];
        let diff = plot_differences(&frame, &want, &dots);
        assert!(
            diff.is_empty(),
            "{gain} dB at 200 %: {} pixels differ from {heard} dB",
            diff.len()
        );
    }
}

/// A Low Cut and a Notch have no gain: their frames at Depth 50 % and 100 % are the same, bit for
/// bit, over the whole plot (the dot included). Each stores −12 dB (a cut made below the range
/// stores the pointer's level in its gain field, `create.rs`), so a Depth-scaled gain in their drawing would show.
#[test]
fn row_depth_low_cut_and_notch_frames_do_not_change() {
    for shape in [Shape::LowCut, Shape::Notch] {
        let slot = band(shape, 1000.0, -12.0);
        let (half, _) = shot(Some(slot), 0.5);
        let (full, _) = shot(Some(slot), 1.0);
        let diff = plot_differences(&half, &full, &[]);
        assert!(diff.is_empty(), "{shape:?}: {} pixels differ", diff.len());
    }
}

/// A High Shelf 500 Hz +8 dB at Depth 50 %: its plateau (at 8 kHz, four octaves up) is drawn on
/// the row of +4.0 dB (± 1 px), and its dot on the row of +4.0 dB — the shelf's node at half
/// the band's own +8 dB, not half the heard +4 dB.
#[test]
fn row_depth_high_shelf_plus_8_at_half_plateau_and_dot_at_plus_4() {
    let shelf = band(Shape::HighShelf, 500.0, 8.0);
    let mut rig = rig(Some(shelf), 0.5);
    let frame = rig.frame();
    let (empty, _) = shot(None, 0.5);
    let four = row_of(&rig, 4.0);
    assert_eq!(rig.centre(&shelf.params).1, four, "the dot at +4.0 dB");
    let x = column_of(&rig, 8000.0);
    let top = top_row(&rig, (&frame, &empty), x, &[]);
    assert!(
        top.abs_diff(four) <= 1,
        "plateau row {top}, +4.0 dB row {four}"
    );
}

/// The hover at Depth 50 % follows the drawn curves: 40 px right of B1's dot, on the scaled curve
/// (B1's and the sum's) the hover names B1 and shows the sum curve's ghost; on the row where the
/// unscaled curve would be, it names no band and shows the background's preview.
#[test]
fn row_depth_hover_hits_the_drawn_curve_not_the_unscaled_one() {
    let b1 = band(Shape::Bell, 1000.0, 12.0);
    let mut rig = rig(Some(b1), 0.5);
    let layout = rig.layout();
    let x = layout.x_of_freq(1000.0) + 40.0;
    let f = layout.freq_of_x(x);
    let row = |p: &BandParams| layout.y_of_db(geometry::band_db(p, f));
    let drawn = BandParams {
        gain_db: 6.0,
        ..b1.params
    };
    let (on, off) = (row(&drawn), row(&b1.params));
    assert!(off < on - 20.0, "the two curves apart: {off:.1} vs {on:.1}");
    let id = BandId::new(0).expect("B1");

    rig.move_to(x as f32, on as f32);
    let hover = rig.app.state().hover;
    assert_eq!(
        hover.and_then(|h| h.band),
        Some(id),
        "on the drawn curve: {hover:?}"
    );
    let ghost = hover.and_then(|h| h.preview);
    assert!(
        matches!(ghost, Some(Preview::Curve { .. })),
        "on the drawn sum curve: the ghost, {ghost:?}"
    );
    rig.move_to(x as f32, off as f32);
    let hover = rig.app.state().hover;
    assert_eq!(
        hover.and_then(|h| h.band),
        None,
        "on the unscaled curve's row: {hover:?}"
    );
    let preview = hover.and_then(|h| h.preview);
    assert!(
        matches!(preview, Some(Preview::Background { .. })),
        "off every drawn curve: the background's preview, {preview:?}"
    );
}

/// Review P4d C1: a dot drag at Depth 50 % writes the band's own gain — B1 Bell 1 kHz +12 dB,
/// its dot pressed and dragged 30 px up, released: the gain sent at the end is the own gain plus
/// the pointer's 30 px in dB at range 30, the dot's centre on the release row, the curve's top
/// on the row of half that gain (± 1 px).
#[test]
fn row_depth_dot_drag_at_half_writes_the_own_gain() {
    use crate::backend::{BandParam, Call};
    use crate::graph::draw::nodes;
    let b1 = band(Shape::Bell, 1000.0, 12.0);
    let mut rig = rig(Some(b1), 0.5);
    let layout = rig.layout();
    let c = nodes::centre(&b1.params, &layout);
    rig.move_to(c.x, c.y);
    rig.press();
    rig.move_to(c.x, c.y - 15.0);
    rig.move_to(c.x, c.y - 30.0);
    rig.release();
    let want = DRAGGED_DB;
    let gain = ParamId::Band(BandId::new(0).expect("B1"), BandParam::Gain);
    let calls = rig.mock.calls();
    let end = calls
        .iter()
        .rposition(|c| *c == Call::End(gain))
        .unwrap_or_else(|| panic!("the gain's gesture ended: {calls:?}"));
    let sent = calls[..end].iter().rev().find_map(|c| match *c {
        Call::Set(p, ParamValue::Float(v)) if p == gain => Some(v),
        _ => None,
    });
    let sent = sent.expect("a gain sent");
    assert!((sent - want).abs() < 1e-6, "sent {sent}, want {want}");
    assert!((rig.only().gain_db - want).abs() < 1e-6, "{:?}", rig.only());
    rig.mock.assert_bracketed();

    let dot = nodes::centre(&rig.only(), &layout);
    assert!(
        (dot.y - (c.y - 30.0)).abs() < 1e-3,
        "the dot's centre row {}, the release row {}",
        dot.y,
        c.y - 30.0
    );
    super::leave_window(&mut rig);
    let frame = rig.frame();
    let (empty, _) = shot(None, 0.5);
    // The rows from the plot's top through the dot's box are passed over: the dot, and what the
    // selection draws above it in this column, lie above the curve's top.
    let dot_px = rig.centre(&rig.only());
    let above_dot: Vec<u32> = (layout.plot().y as u32..=dot_px.1 + 14).collect();
    let top = top_row(&rig, (&frame, &empty), column_of(&rig, 1000.0), &above_dot);
    let half = row_of(&rig, want / 2.0);
    assert!(
        top.abs_diff(half) <= 1,
        "curve top row {top}, row of {:.3} dB {half}",
        want / 2.0
    );
}

/// Review P4d C2, the selected band's fill: B1 Bell 1 kHz +12 dB selected at Depth 50 % draws
/// the plot, outside the dots' boxes and above the band panel's top border row (the panel shows
/// the band's own gain, 12.0 against 6.0), pixel for pixel as a selected Bell +6 dB at 100 % —
/// its curve, its selected fill and the sum all scaled.
#[test]
fn row_depth_selected_b1_at_half_draws_a_selected_plus_6_bell() {
    let id = BandId::new(0).expect("B1");
    let selected = |slot: BandSlot, scale: f64| {
        let mut rig = rig(Some(slot), scale);
        rig.app.state_mut().select_only(id);
        let dot = rig.centre(&slot.params);
        let model = crate::panel::Model::of(rig.app.state()).expect("a panel");
        let size = crate::scenes::REFERENCE_SIZE;
        let origin = crate::panel::widget::origin(&model, size, rig.app.regions());
        (rig.frame(), dot, origin.expect("the panel fits").y as u32)
    };
    let (half, dot, panel_top) = selected(band(Shape::Bell, 1000.0, 12.0), 0.5);
    let (six, six_dot, six_top) = selected(band(Shape::Bell, 1000.0, 6.0), 1.0);
    assert_eq!(panel_top, six_top, "the panel on the same rows");
    let above = |d: Vec<Px>| -> Vec<Px> { d.into_iter().filter(|p| p.1 < panel_top).collect() };
    let (unselected, _) = shot(Some(band(Shape::Bell, 1000.0, 12.0)), 0.5);
    assert!(
        !above(plot_differences(&half, &unselected, &[dot])).is_empty(),
        "the selection draws something in the plot above the panel"
    );
    let diff = above(plot_differences(&half, &six, &[dot, six_dot]));
    assert!(
        diff.is_empty(),
        "{} pixels differ, first {:?}",
        diff.len(),
        diff.first()
    );
}

/// Review P4d C2, the creation preview: no band, the pointer over empty plot at 1 kHz on the row
/// of +12 dB at Depth 50 % shows the background's Bell preview drawn at +6 dB — in every column
/// from 300 Hz to 3 kHz away from the pointer, the preview's top row is the one the same pointer
/// shows at 100 % on the row of +6 dB, and not the one it shows there on the row of +12 dB.
#[test]
fn row_depth_creation_preview_at_half_draws_half_the_gain() {
    let pointer = |scale: f64, db: f64| {
        let mut rig = rig(None, scale);
        let layout = rig.layout();
        let (x, y) = (layout.x_of_freq(1000.0), layout.y_of_db(db));
        rig.move_to(x as f32, y as f32);
        let preview = rig.app.state().hover.and_then(|h| h.preview);
        assert!(
            matches!(preview, Some(Preview::Background { .. })),
            "the background's preview at {scale}, {db} dB: {preview:?}"
        );
        rig.frame()
    };
    let rig = rig(None, 1.0);
    let (empty, _) = shot(None, 1.0);
    let (half, six, twelve) = (pointer(0.5, 12.0), pointer(1.0, 6.0), pointer(1.0, 12.0));
    let at = column_of(&rig, 1000.0);
    let columns: Vec<u32> = [300.0, 400.0, 500.0, 600.0, 1700.0, 2000.0, 2500.0, 3000.0]
        .iter()
        .map(|&hz| column_of(&rig, hz))
        .collect();
    assert!(columns.iter().all(|x| x.abs_diff(at) > 60), "{columns:?}");
    for x in columns {
        let got = top_row(&rig, (&half, &empty), x, &[]);
        let want = top_row(&rig, (&six, &empty), x, &[]);
        let unscaled = top_row(&rig, (&twelve, &empty), x, &[]);
        assert_eq!(got, want, "column {x}: as +6 dB at 100 %");
        assert_ne!(got, unscaled, "column {x}: not as +12 dB");
    }
}

/// The curves follow Depth live: the host moves Depth to 50 % (automation) and, once the app reads
/// the snapshot, the next frame is the one a fresh window at 50 % draws; back to 100 %, the first
/// frame again.
#[test]
fn row_depth_host_change_redraws_the_curves() {
    let b1 = band(Shape::Bell, 1000.0, 12.0);
    let mut rig = rig(Some(b1), 1.0);
    let before = rig.frame();
    let (half, _) = shot(Some(b1), 0.5);
    let id = ParamId::Output(OutputParam::GainScale);
    assert!(rig.mock.host_set(id, ParamValue::Float(0.5)));
    rig.app.update(Message::HostChanged);
    let after = rig.frame();
    assert!(
        !plot_differences(&after, &before, &[]).is_empty(),
        "the curves moved"
    );
    let diff = plot_differences(&after, &half, &[]);
    assert!(
        diff.is_empty(),
        "as a fresh 50 % frame: {} pixels differ",
        diff.len()
    );
    assert!(rig.mock.host_set(id, ParamValue::Float(1.0)));
    rig.app.update(Message::HostChanged);
    let back = rig.frame();
    assert!(
        plot_differences(&back, &before, &[]).is_empty(),
        "100 % again"
    );
}

/// A tilt's stem at Depth 50 % runs from its dot on the band's own +12 dB to its curve as drawn:
/// its top end is the +12 dB band's (under the node), its bottom end the +6 dB band's (on the
/// scaled curve at the band's frequency), for a Tilt Shelf and an Even Tilt at 1 kHz. Both tilts
/// cross 0 dB at their frequency, so that end is the 0 dB row at every Depth (measured here: a
/// stem's end never moves with Depth; cuts and the Notch have no gain to scale).
#[test]
fn row_depth_a_tilt_stem_ends_on_the_drawn_curve() {
    use crate::graph::draw::nodes;
    let rig = rig(None, 1.0);
    let layout = rig.layout();
    for shape in [Shape::TiltShelf, Shape::FlatTilt] {
        let (own, heard) = (
            band(shape, 1000.0, 12.0).params,
            band(shape, 1000.0, 6.0).params,
        );
        let at = nodes::stem_rect_at(&own, &layout, 0.5).expect("a stem");
        let (top, end) = (at.y, at.y + at.height);
        let own_rect = nodes::stem_rect(&own, &layout).expect("a stem");
        let heard_rect = nodes::stem_rect(&heard, &layout).expect("a stem");
        assert_eq!(top, own_rect.y, "{shape:?}: the top under the +12 dB node");
        assert_eq!(
            end,
            heard_rect.y + heard_rect.height,
            "{shape:?}: the end on the drawn curve"
        );
        let zero = row_of(&rig, 0.0) as f32;
        assert_eq!(end, zero, "{shape:?}: the 0 dB row");
        assert_eq!(
            own_rect.y + own_rect.height,
            zero,
            "{shape:?}: at 100 % too"
        );
    }
}
