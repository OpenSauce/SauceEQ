//! The hover readout through the whole app with real iced events: the frequency under the pointer in the label row while no button is held, gone on
//! the band panel, while a button is held and once the cursor leaves the window. The text is
//! the measured one for pointer x 663, "991.2 Hz"; BELL1 comes from a
//! double-click at (664, 165), selected, so its panel shows (body x 430…, y 554–647, as
//! `moving_onto_the_panel_clears_the_hover`).

use std::ops::RangeInclusive;

use super::{Px, Rig, panel_origin, rgb};
use crate::graph::draw::readout;
use crate::theme;
use iced::mouse;

/// Where the strip is read: rows, then columns.
type Area = (RangeInclusive<u32>, RangeInclusive<u32>);

/// The label strip's rows on `rig`'s layout (`Layout::label_strip`: y 673, 10 rows at 712 px),
/// and its columns read around the pointer column `x`, 63 left to 67 right (600…730 around x 663
/// at the reference: the readout's backing and text lie inside).
fn area(rig: &Rig, x: f32) -> Area {
    let s = rig.layout().label_strip();
    let (top, x) = (s.y as u32, x as u32);
    (top..=top + s.height as u32 - 1, x - 63..=x + 67)
}

/// The readout text the app's state gives the display (`graph::view` → its readout layer).
fn shown(rig: &Rig) -> Option<String> {
    let x = rig.app.state().hover.and_then(|h| h.readout_x)?;
    readout::text(&rig.layout(), x)
}

/// The label strip's pixels in `area`.
fn strip(img: &[u8], (rows, cols): &Area) -> Vec<[i32; 3]> {
    let px = |p: Px| rgb(img, p);
    rows.clone()
        .flat_map(|y| cols.clone().map(move |x| (x, y)))
        .map(px)
        .collect()
}

/// [`strip`] without the columns that may carry the grid's near tint with the pointer at window
/// x `pointer` on `layout` (`super::near_tint_column`).
fn strip_off_tint(
    img: &[u8],
    (rows, cols): &Area,
    layout: &crate::graph::layout::Layout,
    pointer: f32,
) -> Vec<[i32; 3]> {
    let px = |p: Px| rgb(img, p);
    let cols: Vec<u32> = cols
        .clone()
        .filter(|&x| !super::near_tint_column(layout, pointer, x))
        .collect();
    rows.clone()
        .flat_map(|y| cols.iter().map(move |&x| (x, y)))
        .map(px)
        .collect()
}

/// `colour`'s Rec. 601 luma.
fn luma(colour: iced::Color) -> f64 {
    f64::from(theme::luma(colour))
}

/// The brightest Rec. 601 luma in the strip's `area`.
fn peak(img: &[u8], area: &Area) -> f64 {
    let luma =
        |[r, g, b]: [i32; 3]| 0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b);
    strip(img, area).into_iter().map(luma).fold(0.0, f64::max)
}

/// The hover readout through the app: the pointer column of 991.2 Hz on the −1.3 dB row ((663, 300) at
/// the reference) → "991.2 Hz" drawn in the strip, brighter than the scale labels ("1k" sits
/// under it); onto the band panel (panel-local (36, 66), (480, 620) at the reference) → none, the
/// strip as with the pointer outside; back, press on the empty display and hold → kept, drawn the
/// same; release → still shown; on BELL1's dot ((664, 165) at the
/// reference) → none; `CursorLeft` → none.
#[test]
fn the_readout_through_the_app() {
    let mut rig = Rig::product();
    let dot = rig.spot(1000.0, 6.0);
    rig.move_to(dot.0, dot.1);
    rig.double_click();
    assert_eq!(rig.app.state().selection.len(), 1, "BELL1 selected: panel");
    rig.send(mouse::Event::CursorLeft);
    assert_eq!(shown(&rig), None, "outside");
    let at = rig.spot(991.2, -1.3);
    let o = panel_origin(&rig);
    let on_panel = (o.x + 36.0, o.y + 66.0);
    let area = area(&rig, at.0);
    let outside = rig.frame();
    let labels = peak(&outside, &area);

    rig.move_to(at.0, at.1);
    assert_eq!(shown(&rig).as_deref(), Some("991.2 Hz"));
    let over = rig.frame();
    let strip = |img: &[u8]| strip(img, &area);
    assert_ne!(strip(&over), strip(&outside), "drawn in the strip");
    // F-b2-4: the readout's peak on its own box (`readout::place` at the
    // pointer's x) is brighter than the labels' peak with the pointer outside. By how much, and
    // the labels' own ink, is today's look
    // (`scale_labels_and_readout_at_todays_inks_through_the_app`).
    let x = rig.app.state().hover.and_then(|h| h.readout_x);
    let (_, _, backing) = readout::place(&rig.layout(), x.expect("hovered")).expect("shown");
    let (cols, rows) = super::cells_of(backing);
    let own = peak(&over, &(rows, cols));
    println!("F-b2-4: the readout's box {backing:?}: peak {own:.1}, the labels' {labels:.1}");
    assert!(own > labels, "brighter: {own} over {labels}");

    rig.move_to(on_panel.0, on_panel.1);
    assert_eq!(shown(&rig), None, "over the panel");
    assert_eq!(strip(&rig.frame()), strip(&outside), "gone over the panel");

    rig.move_to(at.0, at.1);
    assert_eq!(shown(&rig).as_deref(), Some("991.2 Hz"), "back");
    rig.press();
    assert_eq!(shown(&rig).as_deref(), Some("991.2 Hz"), "pressed");
    assert_eq!(strip(&rig.frame()), strip(&over), "kept while held");
    rig.release();
    assert_eq!(shown(&rig).as_deref(), Some("991.2 Hz"), "released");
    assert_eq!(strip(&rig.frame()), strip(&over), "drawn again");

    rig.move_to(dot.0, dot.1);
    assert_eq!(shown(&rig), None, "on the dot");
    // The grid's lines cross the strip, so the near tint's columns are left
    // out (`near_tint_column`); every other pixel as before.
    let layout = rig.layout();
    let untinted = |img: &[u8]| strip_off_tint(img, &area, &layout, dot.0);
    assert_eq!(
        untinted(&rig.frame()),
        untinted(&outside),
        "none on the dot"
    );

    rig.send(mouse::Event::CursorLeft);
    assert_eq!(shown(&rig), None, "left the window");
    assert_eq!(strip(&rig.frame()), strip(&outside), "gone");
}

/// L-b2-4: the look part of `the_readout_through_the_app` (same setup to the hover):
/// the scale labels' peak is at most `LABEL_DIM`'s luma + 1, and the strip's peak with the readout
/// is brighter than the labels' by half the step from that ink to `HOVER_READOUT_TEXT`'s.
#[test]
fn scale_labels_and_readout_at_todays_inks_through_the_app() {
    let mut rig = Rig::product();
    let dot = rig.spot(1000.0, 6.0);
    rig.move_to(dot.0, dot.1);
    rig.double_click();
    assert_eq!(rig.app.state().selection.len(), 1, "BELL1 selected: panel");
    rig.send(mouse::Event::CursorLeft);
    assert_eq!(shown(&rig), None, "outside");
    let at = rig.spot(991.2, -1.3);
    let area = area(&rig, at.0);
    let outside = rig.frame();
    // The labels are drawn in ink-2: their peak is at most its luma + 1.
    let labels = peak(&outside, &area);
    let (dim, readout) = (luma(theme::LABEL_DIM), luma(theme::HOVER_READOUT_TEXT));
    assert!(labels <= dim + 1.0, "the scale labels' peak luma {labels}");

    rig.move_to(at.0, at.1);
    assert_eq!(shown(&rig).as_deref(), Some("991.2 Hz"));
    let over = rig.frame();
    // Brighter than the labels by half the step from ink-2 to the readout's ink (dark: + 32.5).
    let brighter = labels + (readout - dim) / 2.0;
    let peak_over = peak(&over, &area);
    assert!(peak_over > brighter, "brighter: {peak_over}");
}
