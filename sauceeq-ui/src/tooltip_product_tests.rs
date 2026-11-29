//! The surfaces design slice's part b tests (revision 3, "Part b —
//! the value tooltip"): look only. The tooltip sheet (the block, its two lines, its texts,
//! its states, its group α, its faces), the place function (the Depth well included),
//! a press on the block
//! reaching what lies under it, the output knob's and Depth's texts as given, and b's
//! own `tooltip_roles` / `tooltip_radii`.
//!
//! Expected values are the clauses' numbers, typed here. The band controls' knobs and slope
//! button come from the layout's geometry (`panel::widget::{centre, origin}`, `KnobId::centre`,
//! `buttons::SLOPE_HIT`; on the reference layout, as a test that reads no pixels must);
//! the output knob and the Depth well have no geometry yet (part g builds the drawer), so their
//! boxes are the clauses'
//! own (the disc 50 × 50 at (8, 8) of the output drawer; the well 121 × 26 at
//! (8, 82); the drawer at W − 233, y 25).

use iced::font::Family;
use iced::{Color, Font, Point, Rectangle, Size};

use crate::overlay::{OverlayId, OverlayStack};
use crate::theme::ds2_tests::ink;
use crate::theme::{self, Mode};
use crate::widgets::tooltip::{
    self, HEIGHT, OFFSET, Part, RADIUS, SIZE, TITLE_FONT, Target, Tooltip, VALUE_FONT, WIDTH, place,
};

pub(crate) const REF: Size = Size::new(1187.0, 712.0);
pub(crate) const SMALL: Size = Size::new(920.0, 384.0);
const TOL: f32 = 1e-4;

pub(crate) fn close(a: f32, b: f32, what: &str) {
    assert!((a - b).abs() < TOL, "{what}: {a} vs {b}");
}

fn rect_is(r: Rectangle, x: f32, y: f32, what: &str) {
    close(r.x, x, &format!("{what}: left"));
    close(r.y, y, &format!("{what}: top"));
    close(r.width, 92.0, &format!("{what}: width"));
    close(r.height, 34.0, &format!("{what}: height"));
}

fn rgb(hex: u32) -> Color {
    Color::from_rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn same_colour(a: Color, b: Color, what: &str) {
    assert_eq!(a.into_rgba8(), b.into_rgba8(), "{what}");
}

/// The block's fill, the title's and the value's colours of `tip` drawn in `mode`.
fn colours(tip: &Tooltip, mode: Mode) -> (Color, Color, Option<Color>) {
    theme::in_mode(mode, || {
        let parts = tip.parts(Point::ORIGIN, theme::palette());
        let block = match &parts[0] {
            Some(Part::Block { color, .. }) => *color,
            other => panic!("block first: {other:?}"),
        };
        let text = |p: &Option<Part<'_>>| match p {
            Some(Part::Text { color, .. }) => Some(*color),
            _ => None,
        };
        (block, text(&parts[1]).expect("title"), text(&parts[2]))
    })
}

/// The output drawer's left edge (W − 233) and its top (y 25).
fn drawer(window: Size) -> Point {
    Point::new(window.width - 233.0, 25.0)
}

/// The output knob's disc (50 × 50 at (8, 8) of the drawer).
fn output_disc(window: Size) -> Rectangle {
    let d = drawer(window);
    Rectangle::new(Point::new(d.x + 8.0, d.y + 8.0), Size::new(50.0, 50.0))
}

/// The Depth slider's well (121 × 26 at (8, 82) of the drawer).
fn depth_well(window: Size) -> Rectangle {
    let d = drawer(window);
    Rectangle::new(Point::new(d.x + 8.0, d.y + 82.0), Size::new(121.0, 26.0))
}

/// A run's advance at `font` / `size`, with SauceEQ's faces loaded.
fn advance(text: &str, font: Font, size: f32) -> f32 {
    ink(text, font, size).advance
}

// ---- The block ----------------------------------------------------------------------

#[test]
fn one_block_92_by_34_radius_9_in_c_tip() {
    // The same size for every knob, value and band count: the entry, the parts and the widget's
    // size never read the text.
    assert_eq!((WIDTH, HEIGHT, RADIUS), (92.0, 34.0, 9.0));
    for tip in [
        Tooltip::new("Band 1 \u{00B7} Freq", "10.000 Hz"),
        Tooltip::new("Band 24 \u{00B7} Slope", "21.7 dB/oct"),
        Tooltip::new("Output gain", "-165.68 dB"),
        Tooltip::title_only("Band 3 \u{00B7} Gain"),
    ] {
        let at = Point::new(300.5, 120.0);
        match &tip.parts(at, theme::palette())[0] {
            Some(Part::Block { bounds, radius, .. }) => {
                assert_eq!(
                    *bounds,
                    Rectangle::new(at, Size::new(92.0, 34.0)),
                    "{tip:?}"
                );
                assert_eq!(*radius, 9.0, "{tip:?}");
            }
            other => panic!("{tip:?}: {other:?}"),
        }
    }
    let control = Rectangle::new(Point::new(500.0, 300.0), Size::new(40.0, 20.0));
    for seed in [Size::ZERO, Size::new(100.0, 40.0)] {
        assert_eq!(
            tooltip::entry(OverlayId(1), control, seed).size,
            Size::new(92.0, 34.0)
        );
    }
    // `--c-tip`: light #1D1524, dark #F2F2F2 (the ink of the mode turned into a block).
    let tip = Tooltip::new("Band 1 \u{00B7} Gain", "+6.00 dB");
    same_colour(colours(&tip, Mode::Light).0, rgb(0x1D_15_24), "light block");
    same_colour(colours(&tip, Mode::Dark).0, rgb(0xF2_F2_F2), "dark block");
}

// ---- The two lines ------------------------------------------------------------------

#[test]
fn title_10_750_from_y_5_value_13_850_from_y_18_centred_on_x_46() {
    let at = Point::new(174.0, 258.0);
    let tip = Tooltip::new("Band 1 \u{00B7} Slope", "18 dB/oct");
    let parts = tip.parts(at, theme::palette());
    let want = [
        // (content, centre x, line box top, size, line box height, face)
        ("Band 1 \u{00B7} Slope", 46.0, 5.0, 10.0, 10.0, TITLE_FONT),
        ("18 dB/oct", 46.0, 18.0, 13.0, 13.0, VALUE_FONT),
    ];
    for (part, (text, x, y, px, line, face)) in parts[1..].iter().zip(want) {
        match part {
            Some(Part::Text {
                content,
                at: p,
                font,
                size,
                line_height,
                ..
            }) => {
                assert_eq!(*content, text);
                close(p.x, at.x + x, &format!("{text}: centre column"));
                close(p.y, at.y + y, &format!("{text}: line box top"));
                assert_eq!((*size, *line_height), (px, line), "{text}");
                assert_eq!(*font, face, "{text}");
            }
            other => panic!("{text}: {other:?}"),
        }
    }
    // The title in `--c-tip-text-2`, the value in `--c-tip-text`, both modes.
    for mode in [Mode::Light, Mode::Dark] {
        let (_, title, value) = colours(&tip, mode);
        let p = theme::in_mode(mode, theme::palette);
        same_colour(title, p.tooltip_title, "title");
        same_colour(value.expect("value"), p.tooltip_text, "value");
    }
    // Baselines from the faces at those line boxes: title 13.29, value 28.78.
    for (face, px, top, want) in [
        (TITLE_FONT, 10.0, 5.0, 13.29),
        (VALUE_FONT, 13.0, 18.0, 28.78),
    ] {
        let base = top + baseline(face, px);
        assert!((base - want).abs() <= 0.01, "baseline {base} vs {want}");
    }
    // Nunito's default tabular figures: a value changing under a drag does not shift sideways.
    let widths: Vec<f32> = ["1000.0 Hz", "1111.1 Hz", "8888.8 Hz", "4703.9 Hz"]
        .iter()
        .map(|t| advance(t, VALUE_FONT, 13.0))
        .collect();
    assert!(
        widths.iter().all(|w| (w - widths[0]).abs() < 1e-3),
        "tabular figures: {widths:?}"
    );
}

/// The baseline below the top of a line box `px` high laid at `px` in `face`.
fn baseline(face: Font, px: f32) -> f32 {
    use iced::advanced::graphics::text::cosmic_text::{Buffer, Metrics};
    use iced::advanced::graphics::text::{font_system, to_attributes, to_shaping};
    use iced::widget::text::Shaping;
    use std::sync::PoisonError;

    theme::load_fonts();
    let mut system = font_system()
        .write()
        .unwrap_or_else(PoisonError::into_inner);
    let raw = system.raw();
    let mut buffer = Buffer::new(raw, Metrics::new(px, px));
    buffer.set_size(raw, None, None);
    let text = "Band 1";
    buffer.set_text(
        raw,
        text,
        &to_attributes(face),
        to_shaping(Shaping::Advanced, text),
        None,
    );
    buffer.shape_until_scroll(raw, false);
    buffer.layout_runs().next().map_or(f32::NAN, |r| r.line_y)
}

// ---- The texts ----------------------------------------------------------------------

#[test]
fn texts_fit() {
    // (text, face, size, measured width from the clause's table, tolerance).
    // The table's whole numbers (75, 70; the 58) are the sheet's browser widths in whole
    // px (`sheets/hints/measured.json`), not the shipped type: the shipped faces measure
    // 74.06, 71.40 and 56.38 (reported to the lead in b's report). What binds is that
    // they fit and that the widest leaves at least 17 px; the shipped widths are
    // pinned so a change of face or size fails here.
    let whole = [
        ("Band 24 \u{00B7} Slope", TITLE_FONT, 10.0, 75.0, 74.06),
        ("21.7 dB/oct", VALUE_FONT, 13.0, 70.0, 71.40),
        ("Output gain", TITLE_FONT, 10.0, 58.0, 56.38),
    ];
    for (text, face, px, sheet, shipped) in whole {
        let w = advance(text, face, px);
        println!("{text}: {w:.3} (sheet {sheet}, whole px)");
        assert!((w - shipped).abs() <= 0.01, "{text}: {w} vs {shipped}");
        assert!(92.0 - w >= 17.0, "{text}: leaves {} px", 92.0 - w);
    }
    let exact = [
        ("-165.68 dB", VALUE_FONT, 13.0, 68.95),
        ("Depth", TITLE_FONT, 10.0, 29.02),
        ("100.0%", VALUE_FONT, 13.0, 47.12),
    ];
    for (text, face, px, want) in exact {
        let w = advance(text, face, px);
        println!("{text}: {w:.3} (clause {want})");
        assert!((w - want).abs() <= 0.01, "{text}: {w} vs {want}");
    }
    // Every sample value of the clause fits the 92 px block.
    let values = [
        "1000.0 Hz",
        "12345 Hz",
        "10.000 Hz",
        "+6.00 dB",
        "0.00 dB",
        "-30.00 dB",
        "Q: 1.000",
        "Q: 0.025",
        "Q: 40.000",
        "12 dB/oct",
        "Brickwall",
        "21.7 dB/oct",
        "+36.00 dB",
        "-9.72 dB",
        "-21.60 dB",
        "-165.68 dB",
        "-INF dB",
        "200.0%",
        "133.3%",
        "100.0%",
        "50.50%",
        "0.000%",
    ];
    for v in values {
        let w = advance(v, VALUE_FONT, 13.0);
        assert!(w <= 92.0, "{v}: {w}");
    }
    for t in [
        "Band 24 \u{00B7} Slope",
        "Band 24 \u{00B7} Freq",
        "Output gain",
        "Depth",
    ] {
        let w = advance(t, TITLE_FONT, 10.0);
        assert!(w <= 92.0, "{t}: {w}");
    }
}

// ---- The states ---------------------------------------------------------------------

#[test]
fn one_look_in_every_state_the_gainless_gain_shows_its_title_alone() {
    let p = theme::palette();
    // Replaced: the same block at the new control's place, only translated.
    let tip = Tooltip::new("Band 2 \u{00B7} Q", "Q: 2.500");
    let (a, b) = (Point::new(100.0, 200.0), Point::new(640.5, 33.0));
    let shift = b - a;
    for (pa, pb) in tip.parts(a, p).iter().zip(tip.parts(b, p).iter()) {
        match (pa, pb) {
            (Some(Part::Block { bounds: ra, .. }), Some(Part::Block { bounds: rb, .. })) => {
                assert_eq!(ra.position() + shift, rb.position());
                assert_eq!(ra.size(), rb.size());
            }
            (Some(Part::Text { at: ta, .. }), Some(Part::Text { at: tb, .. })) => {
                assert_eq!(*ta + shift, *tb);
            }
            other => panic!("{other:?}"),
        }
    }
    // The gainless Gain: the title alone at its place, the block unchanged, no value text.
    let alone = Tooltip::title_only("Band 3 \u{00B7} Gain");
    let parts = alone.parts(a, p);
    assert!(matches!(parts[0], Some(Part::Block { bounds, .. }) if bounds.size() == SIZE));
    match &parts[1] {
        Some(Part::Text { content, at, .. }) => {
            assert_eq!(*content, "Band 3 \u{00B7} Gain");
            assert_eq!(*at, Point::new(a.x + 46.0, a.y + 5.0));
        }
        other => panic!("{other:?}"),
    }
    assert!(parts[2].is_none(), "no value text");
    // An empty value line draws as the title alone too.
    assert!(Tooltip::new("Band 3 \u{00B7} Gain", "").parts(a, p)[2].is_none());
    // Hidden: nothing drawn.
    assert!(
        tip.clone()
            .with_alpha(0.0)
            .parts(a, p)
            .iter()
            .all(Option::is_none)
    );
}

// ---- The group's α ------------------------------------------------------------------

#[test]
fn the_block_and_its_texts_at_one_given_alpha() {
    let tip = Tooltip::new("Band 1 \u{00B7} Freq", "1000.0 Hz");
    assert_eq!(tip.alpha, 1.0, "shown: opaque");
    for mode in [Mode::Light, Mode::Dark] {
        let (block, title, value) = colours(&tip, mode);
        for alpha in [0.25_f32, 0.5, 0.8] {
            let (b, t, v) = colours(&tip.clone().with_alpha(alpha), mode);
            for (whole, part, what) in [
                (block, b, "block"),
                (title, t, "title"),
                (value.expect("value"), v.expect("value"), "value"),
            ] {
                // One multiplier on every part: the colour kept, its α times the group's.
                assert_eq!(
                    (part.r, part.g, part.b),
                    (whole.r, whole.g, whole.b),
                    "{what}"
                );
                close(part.a, whole.a * alpha, what);
            }
        }
    }
    // The places do not move with α.
    let p = theme::palette();
    let at = Point::new(10.0, 20.0);
    let strip = |parts: [Option<Part<'_>>; 3]| -> Vec<Option<Point>> {
        parts
            .iter()
            .map(|q| match q {
                Some(Part::Block { bounds, .. }) => Some(bounds.position()),
                Some(Part::Text { at, .. }) => Some(*at),
                None => None,
            })
            .collect()
    };
    assert_eq!(
        strip(tip.parts(at, p)),
        strip(tip.clone().with_alpha(0.5).parts(at, p))
    );
    // The caller's α is kept to 0 … 1.
    assert_eq!(tip.clone().with_alpha(1.7).alpha, 1.0);
    assert_eq!(tip.clone().with_alpha(-0.2).alpha, 0.0);
}

// ---- The faces ----------------------------------------------------------------------

#[test]
fn the_tooltip_draws_in_the_bundled_nunito() {
    for (face, want) in [(TITLE_FONT, "Nunito 750"), (VALUE_FONT, "Nunito 850")] {
        assert_eq!(face.family, Family::Name(want));
    }
    assert_eq!(TITLE_FONT, theme::FONT_SEMIBOLD);
    assert_eq!(VALUE_FONT, theme::FONT_VALUE);
    // The faces resolve to the bundled files: the measured widths of the tooltip's texts are Nunito's.
    let w = advance("Depth", TITLE_FONT, 10.0);
    assert!((w - 29.02).abs() <= 0.01, "Depth in Nunito 750: {w}");
}

// ---- The place -----------------------------------------------------------------------

#[test]
fn the_places_at_the_reference_window() {
    // A band-controls knob: the block's top at the disc's top − 42 (window y 569 at the
    // reference: the band controls' block at y 555, the disc's top at its y 56), centred on the
    // disc's column (disc left + 25).
    let knob = Rectangle::new(Point::new(400.0, 611.0), Size::new(50.0, 50.0));
    rect_is(
        place(Target::Control(knob), REF),
        425.0 - 46.0,
        569.0,
        "band knob",
    );
    // The slope value: centred on the slope button, its top at the button's top − 42 (window
    // y 522: the button's top at block y 9).
    let slope = Rectangle::new(Point::new(523.0, 564.0), Size::new(80.0, 24.0));
    rect_is(place(Target::Control(slope), REF), 517.0, 522.0, "slope");
    // The output knob: above has no room (disc top at window y 33), so below, top 8 px under
    // the disc (window y 91), centred on it.
    let out = output_disc(REF);
    assert_eq!(
        out,
        Rectangle::new(Point::new(962.0, 33.0), Size::new(50.0, 50.0))
    );
    rect_is(
        place(Target::Control(out), REF),
        987.0 - 46.0,
        91.0,
        "output knob",
    );
    // The Depth slider's well: the rule's first sentence, above, centred.
    let depth = depth_well(REF);
    rect_is(
        place(Target::Control(depth), REF),
        1022.5 - 46.0,
        107.0 - 42.0,
        "Depth",
    );
    // The flip threshold: below only when the block's top would come within 4 px of the top.
    let at = |top: f32| Rectangle::new(Point::new(300.0, top), Size::new(50.0, 50.0));
    close(
        place(Target::Control(at(46.0)), REF).y,
        4.0,
        "top at 4: above",
    );
    close(
        place(Target::Control(at(45.0)), REF).y,
        45.0 + 50.0 + 8.0,
        "top at 3: below",
    );
}

#[test]
fn beside_the_open_slope_menu() {
    // The band controls' block at window (bx, by); the menu above its button at block x
    // 219 … 339: the right side, left = menu right + 8 (block x 347 … 439), top = row top − 6.
    let (bx, by) = (300.0, 555.0);
    let menu = Rectangle::new(Point::new(bx + 219.0, by - 200.0), Size::new(120.0, 180.0));
    let row = Rectangle::new(Point::new(menu.x, by - 116.0), Size::new(120.0, 21.0));
    let r = place(
        Target::MenuRow {
            row,
            menu,
            box_left: false,
        },
        REF,
    );
    rect_is(r, bx + 347.0, by - 122.0, "right of the menu");
    close(r.x + r.width, bx + 439.0, "ends at block x 439");
    // The 11-row menu beside its button (block x 320 … 440, the right side to block x 540):
    // with the block's left past W − 544 the right side would pass W − 4, so the left side,
    // block x 209 … 301 (right edge = menu left − 19).
    for (bx, side_left) in [(REF.width - 544.0, false), (REF.width - 543.0, true)] {
        let menu = Rectangle::new(Point::new(bx + 320.0, 17.0), Size::new(120.0, 243.0));
        let row = Rectangle::new(Point::new(menu.x, 200.0), Size::new(120.0, 21.0));
        let r = place(
            Target::MenuRow {
                row,
                menu,
                box_left: false,
            },
            REF,
        );
        let x = if side_left { bx + 209.0 } else { bx + 448.0 };
        rect_is(r, x, 194.0, &format!("11-row menu, block at {bx}"));
        if side_left {
            close(r.x + r.width, menu.x - 19.0, "left: menu left − 19");
        }
    }
    // Beside the hover box on the box's left: the menu's far side from the box, the left.
    let r = place(
        Target::MenuRow {
            row,
            menu,
            box_left: true,
        },
        REF,
    );
    rect_is(r, menu.x - 19.0 - 92.0, row.y - 6.0, "box on the right");
    // The tab dragged to an in-between slope: level with the tab, top = its centre − 10.5 − 6.
    let r = place(Target::menu_tab(400.0, menu, false), REF);
    close(r.y, 400.0 - 10.5 - 6.0, "level with the tab");
    close(r.x, menu.x + menu.width + 8.0, "right of the menu");
}

#[test]
fn the_stack_places_an_entry_as_place_does() {
    // `entry()` keeps its signature; the stack's placement of it is `place`'s control rule.
    let controls = [
        output_disc(REF),
        depth_well(REF),
        Rectangle::new(Point::new(0.0, 300.0), Size::new(40.0, 20.0)),
        Rectangle::new(Point::new(1170.0, 600.0), Size::new(50.0, 50.0)),
        Rectangle::new(Point::new(500.0, 5.0), Size::new(50.0, 50.0)),
    ];
    for window in [REF, SMALL] {
        for (i, control) in controls.iter().enumerate() {
            let mut s = OverlayStack::new(window);
            let id = OverlayId(i as u32 + 1);
            s.open(tooltip::entry(id, *control, Size::ZERO));
            let got = s.placement(id).expect("open").rect;
            assert_eq!(got, place(Target::Control(*control), window), "{control:?}");
        }
    }
    assert_eq!(OFFSET, 8.0);
}

// ---- Kept inside ---------------------------------------------------------------------

#[test]
fn the_block_keeps_4_px_from_every_edge() {
    for window in [REF, SMALL] {
        let (w, h) = (window.width, window.height);
        let cases = [
            // A knob at the left edge, one at the right edge, one at the top, one at the bottom.
            Target::Control(Rectangle::new(
                Point::new(0.0, 300.0),
                Size::new(50.0, 50.0),
            )),
            Target::Control(Rectangle::new(
                Point::new(w - 20.0, 300.0),
                Size::new(50.0, 50.0),
            )),
            Target::Control(Rectangle::new(
                Point::new(400.0, 0.0),
                Size::new(50.0, 50.0),
            )),
            Target::Control(Rectangle::new(
                Point::new(400.0, h - 50.0),
                Size::new(50.0, 50.0),
            )),
            // A menu row at the bottom and one at the top.
            Target::MenuRow {
                row: Rectangle::new(Point::new(200.0, h - 10.0), Size::new(120.0, 21.0)),
                menu: Rectangle::new(Point::new(200.0, h - 200.0), Size::new(120.0, 196.0)),
                box_left: false,
            },
            Target::MenuRow {
                row: Rectangle::new(Point::new(30.0, 4.0), Size::new(120.0, 21.0)),
                menu: Rectangle::new(Point::new(30.0, 4.0), Size::new(120.0, 196.0)),
                box_left: true,
            },
        ];
        for t in cases {
            let r = place(t, window);
            assert!(
                r.x >= 4.0 && r.x + r.width <= w - 4.0,
                "{t:?} in {window:?}: {r:?}"
            );
            assert!(
                r.y >= 4.0 && r.y + r.height <= h - 4.0,
                "{t:?} in {window:?}: {r:?}"
            );
        }
        // Moved along the overflowing axis only: the left-edge knob keeps its row.
        let r = place(cases[0], window);
        assert_eq!((r.x, r.y + r.height), (4.0, 292.0));
        let r = place(cases[1], window);
        assert_eq!(r.x, w - 96.0);
    }
}

// ---- The places at 920 × 384 ---------------------------------------------------------

#[test]
fn the_places_at_920_by_384() {
    // A band-controls knob at H 384: the block 157 above the bottom (555 at 712), y 227; the
    // disc's top at its y 56 → the tooltip's top 227 + 14.
    let knob = Rectangle::new(
        Point::new(400.0, 384.0 - 157.0 + 56.0),
        Size::new(50.0, 50.0),
    );
    rect_is(
        place(Target::Control(knob), SMALL),
        379.0,
        241.0,
        "band knob",
    );
    // The output drawer at W 920: 687 … 824; the knob's tooltip below its disc.
    let out = output_disc(SMALL);
    assert_eq!(out.x, 695.0);
    rect_is(
        place(Target::Control(out), SMALL),
        674.0,
        91.0,
        "output knob",
    );
    rect_is(
        place(Target::Control(depth_well(SMALL)), SMALL),
        755.5 - 46.0,
        65.0,
        "Depth",
    );
    // The 11-row slope menu beside its button at H 384 (window y 17 … 260): the current row's
    // tooltip beside it, inside the window.
    let menu = Rectangle::new(Point::new(620.0, 17.0), Size::new(120.0, 243.0));
    let row = Rectangle::new(Point::new(620.0, 239.0), Size::new(120.0, 21.0));
    let r = place(
        Target::MenuRow {
            row,
            menu,
            box_left: false,
        },
        SMALL,
    );
    rect_is(r, 748.0, 233.0, "slope menu row");
}

// ---- No presses ----------------------------------------------------------------------

#[test]
fn a_press_on_the_tooltip_reaches_what_lies_under_it() {
    use iced::mouse::{self, Button};
    use iced::widget::{Space, button};
    use iced::{Element, Event, Length, Settings};
    use iced_test::simulator::Simulator;

    use crate::overlay::OverlayHost;

    #[derive(Debug, Clone, PartialEq)]
    enum Msg {
        Under,
        Overlay,
    }

    let control = Rectangle::new(Point::new(500.0, 300.0), Size::new(40.0, 20.0));
    let mut s = OverlayStack::new(REF);
    s.open(tooltip::entry(OverlayId(9), control, Size::ZERO));
    let tip = place(Target::Control(control), REF);
    let under: Element<'static, Msg> =
        button(Space::new().width(Length::Fill).height(Length::Fill))
            .on_press(Msg::Under)
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
    let host: Element<'static, Msg> = OverlayHost::new(under, &s, |_| {
        Tooltip::new("Band 1 \u{00B7} Slope", "18 dB/oct").view()
    })
    .on_event(|_| Msg::Overlay)
    .into();
    let mut ui = Simulator::with_size(Settings::default(), REF, host);
    let on_tip = tip.center();
    ui.point_at(on_tip);
    let _ = ui.simulate([
        Event::Mouse(mouse::Event::CursorMoved { position: on_tip }),
        Event::Mouse(mouse::Event::ButtonPressed(Button::Left)),
        Event::Mouse(mouse::Event::ButtonReleased(Button::Left)),
    ]);
    let got: Vec<Msg> = ui.into_messages().filter(|m| *m == Msg::Under).collect();
    assert_eq!(
        got,
        vec![Msg::Under],
        "the press reached the control under the block"
    );
}

// ---- The texts as given --------------------------------------------------------------

#[test]
fn output_and_depth_tooltip_texts() {
    let p = theme::palette();
    let shown = |title: &str, value: &str| {
        let tip = Tooltip::new(title, value);
        let parts = tip.parts(Point::ORIGIN, p);
        let text = |q: &Option<Part<'_>>| match q {
            Some(Part::Text { content, .. }) => (*content).to_owned(),
            other => panic!("{other:?}"),
        };
        (text(&parts[1]), text(&parts[2]))
    };
    // `Output gain`, two decimals at every value, `-INF dB` at the floor.
    for v in [
        "+36.00 dB",
        "-9.72 dB",
        "-10.08 dB",
        "-21.60 dB",
        "-165.68 dB",
        "-INF dB",
        "0.00 dB",
    ] {
        assert_eq!(shown("Output gain", v), ("Output gain".into(), v.into()));
    }
    // `Depth`, four significant digits, trailing zeros kept, `%` with no space.
    for v in ["200.0%", "133.3%", "100.0%", "50.50%", "0.000%"] {
        assert_eq!(shown("Depth", v), ("Depth".into(), v.into()));
    }
    // `Band 3 · Gain` (U+00B7) over `-6.50 dB`, `12 dB/oct`.
    assert_eq!(
        shown("Band 3 \u{00B7} Gain", "-6.50 dB"),
        ("Band 3 \u{00B7} Gain".into(), "-6.50 dB".into())
    );
    assert_eq!(shown("Band 3 \u{00B7} Slope", "12 dB/oct").1, "12 dB/oct");
}

// ---- B's own roles and radii -----------------------------------------------

#[test]
fn tooltip_roles() {
    // `--c-tip` the block, `--c-tip-text-2` the title, `--c-tip-text` the value, both palettes
    // (the values: block light #1D1524 / dark #F2F2F2, title #CFC6DA / #5B5B5B, value
    // #FFFFFF / #0B0B0B).
    let tip = Tooltip::new("Band 1 \u{00B7} Q", "Q: 1.000");
    for (mode, block, title, value) in [
        (Mode::Light, 0x1D_15_24, 0xCF_C6_DA, 0xFF_FF_FF),
        (Mode::Dark, 0xF2_F2_F2, 0x5B_5B_5B, 0x0B_0B_0B),
    ] {
        let (b, t, v) = colours(&tip, mode);
        same_colour(b, rgb(block), &format!("{mode:?} block"));
        same_colour(t, rgb(title), &format!("{mode:?} title"));
        same_colour(v.expect("value"), rgb(value), &format!("{mode:?} value"));
        let p = theme::in_mode(mode, theme::palette);
        same_colour(b, p.tooltip_bg_bottom, "block reads --c-tip");
        same_colour(t, p.tooltip_title, "title reads --c-tip-text-2");
        same_colour(
            v.expect("value"),
            p.tooltip_text,
            "value reads --c-tip-text",
        );
        // No shadow (α 0).
        assert_eq!(p.tooltip_shadow.a, 0.0);
    }
}

#[test]
fn tooltip_radii() {
    // `--r-tip` 9: the block's corners.
    assert_eq!(RADIUS, 9.0);
    let tip = Tooltip::new("Band 1 \u{00B7} Freq", "1000.0 Hz");
    for mode in [Mode::Light, Mode::Dark] {
        theme::in_mode(mode, || {
            let parts = tip.parts(Point::new(10.0, 10.0), theme::palette());
            assert!(matches!(parts[0], Some(Part::Block { radius, .. }) if radius == 9.0));
        });
    }
}

// ---- The rendered block (overlay-states) ------------------------------------------------------

/// The scene's tooltip on its 40 × 20 trigger at (200, 300): above it, x 174 … 266, y 258 … 292.
#[cfg(feature = "render")]
#[test]
fn the_rendered_block_in_overlay_states() {
    use crate::scenes::overlay_states::{TRIGGER, overlay_states};
    use crate::scenes::render::render;

    let r = place(Target::Control(TRIGGER), REF);
    rect_is(r, 174.0, 258.0, "the scene's tooltip");
    let img = render(&overlay_states()).expect("render");
    let px = |x: f32, y: f32| {
        let i = (y as usize * img.width as usize + x as usize) * 4;
        [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]]
    };
    let block = {
        let c = theme::in_mode(Mode::Dark, || theme::palette().tooltip_bg_bottom).into_rgba8();
        [c[0], c[1], c[2]]
    };
    let ground = {
        let c = theme::in_mode(Mode::Dark, || theme::palette().display_bg_mid).into_rgba8();
        [c[0], c[1], c[2]]
    };
    // Inside, clear of both texts: the block's colour; its first and last columns and rows the
    // same (no edge); one px outside: the ground (no shadow).
    for (x, y) in [
        (r.x + 3.0, r.y + 17.0),
        (r.x, r.y + 17.0),
        (r.x + r.width - 1.0, r.y + 17.0),
        (r.x + 46.0, r.y + 1.0),
        (r.x + 46.0, r.y + r.height - 1.0),
    ] {
        assert_eq!(px(x, y), block, "block at ({x}, {y})");
    }
    for (x, y) in [
        (r.x - 1.0, r.y + 17.0),
        (r.x + r.width, r.y + 17.0),
        (r.x + 46.0, r.y - 1.0),
        (r.x + 46.0, r.y + r.height),
    ] {
        assert_eq!(px(x, y), ground, "ground at ({x}, {y})");
    }
    // Radius 9: the corner pixel lies outside the arc (ground), one 9 px in lies inside.
    assert_eq!(px(r.x, r.y), ground, "rounded corner");
    assert_eq!(px(r.x + 9.0, r.y + 9.0), block, "inside the corner's arc");
}
