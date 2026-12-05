//! The design tokens' tests: the colour roles and the contrast table. Every
//! expected value is typed from the token tables (colour roles, band colours, contrast; dark /
//! light), never read from the constant under test; the palettes are compared bit for bit.

use super::*;

/// `0xRRGGBB` as an opaque colour.
const fn hex(v: u32) -> Color {
    Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// The channels of `c` as IEEE-754 bit patterns (r, g, b, a).
fn bits(c: Color) -> [u32; 4] {
    [c.r, c.g, c.b, c.a].map(f32::to_bits)
}

/// WCAG 2 relative luminance of an sRGB colour.
fn relative_luminance(c: Color) -> f64 {
    let lin = |v: f32| {
        let v = f64::from(v);
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

/// WCAG 2 contrast ratio between two opaque colours (also the bar tones' test, the tokens'
/// "Function that must not change").
pub(crate) fn contrast(a: Color, b: Color) -> f64 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Every A1 row with a palette field: (field, the dark palette's value, the light palette's
/// value, A1's dark value, A1's light value).
fn a1_fields() -> Vec<(&'static str, Color, Color, u32, u32)> {
    macro_rules! rows {
        ($($field:ident: $dark:literal / $light:literal,)*) => {
            vec![$((stringify!($field), DARK.$field, LIGHT.$field, $dark, $light),)*]
        };
    }
    rows! {
        display_bg_top: 0x0B0B0B / 0xFFFFFF,
        display_bg_mid: 0x0B0B0B / 0xFFFFFF,
        display_bg_bottom: 0x0B0B0B / 0xFFFFFF,
        bar_bg: 0x131313 / 0xF4F1F7,
        bar_chip: 0x1F1F1F / 0xE8E3EE,
        bar_item_open_fill: 0x353535 / 0xD2CADD,
        accent: 0xFF5CAA / 0xE0107A,
        bypass_on: 0xFF5CAA / 0xE0107A,
        ink: 0xF2F2F2 / 0x1D1524,
        ink_2: 0xB1B1B1 / 0x5D5469,
        dot_ink_dim: 0xF2F2F2 / 0x584F64,
        label_dim: 0xB1B1B1 / 0x5D5469,
        ink_3: 0x727272 / 0x7F768A,
        scale_gray: 0x969696 / 0x655A77,
        grid_minor: 0x141414 / 0xF0EDF3,
        grid_decade: 0x1E1E1E / 0xE3DEE9,
        grid_zero_db: 0x353535 / 0xCCC4D6,
        grid_near: 0x2E2E2E / 0xD3CCDC,
        sum_curve: 0xF2F2F2 / 0x1D1524,
        sum_fill: 0xF2F2F2 / 0x1D1524,
        curve_edge: 0x0B0B0B / 0xFFFFFF,
        panel_bg: 0x151515 / 0xDFD9E7,
        param_box_bg: 0x151515 / 0xDFD9E7,
        param_display_body: 0x151515 / 0xDFD9E7,
        param_display_outline: 0x151515 / 0xDFD9E7,
        param_display_inner_border: 0x151515 / 0xDFD9E7,
        panel_text: 0xF2F2F2 / 0x1D1524,
        param_box_value: 0xF2F2F2 / 0x1D1524,
        param_display_value: 0xF2F2F2 / 0x1D1524,
        hover_readout_text: 0xF2F2F2 / 0x1D1524,
        panel_text_secondary: 0xB1B1B1 / 0x5D5469,
        param_display_ctrl: 0xB1B1B1 / 0x5D5469,
        param_display_solo: 0xB1B1B1 / 0x5D5469,
        param_display_delete: 0xB1B1B1 / 0x5D5469,
        param_display_updown: 0xB1B1B1 / 0x5D5469,
        param_display_icon: 0xB1B1B1 / 0x5D5469,
        param_display_menu: 0xB1B1B1 / 0x5D5469,
        param_display_power_on: 0xB1B1B1 / 0x5D5469,
        param_display_power_bypassed_placeholder: 0x727272 / 0x7F768A,
        param_display_solo_on: 0xF2F2F2 / 0x1D1524,
        knob_body_top: 0x0B0B0B / 0xFFFFFF,
        meter_bar: 0xE0107A / 0xE0107A,
        meter_hold: 0xF2F2F2 / 0x1D1524,
        meter_clip: 0xFF5C64 / 0xC42B3A,
        meter_track: 0x1B1B1B / 0xECE7F1,
        analyzer_fill: 0x131313 / 0xF3F0F7,
        analyzer_post_line: 0x949494 / 0x6F6482,
        analyzer_pre_line: 0x686868 / 0x8B819C,
        menu_bg: 0x252525 / 0xDFD9E7,
        menu_text: 0xF2F2F2 / 0x1D1524,
        menu_text_disabled: 0x727272 / 0x7F768A,
        menu_highlight: 0xFF5CAA / 0xE0107A,
        menu_highlight_text: 0x0B0B0B / 0xFFFFFF,
        menu_border: 0x3E3E3E / 0xBDB3CA,
        tooltip_bg_bottom: 0xF2F2F2 / 0x1D1524,
        tooltip_text: 0x0B0B0B / 0xFFFFFF,
        tooltip_title: 0x5B5B5B / 0xCFC6DA,
        bar_text: 0xF2F2F2 / 0x1D1524,
        bar_text_dim: 0xB1B1B1 / 0x5D5469,
        bar_text_disabled: 0x727272 / 0x7F768A,
        bar_text_modified: 0xB1B1B1 / 0x5D5469,
        band_multi_pop: 0x6D6D6D / 0xC9C1D4,
    }
}

/// The colour roles: every role with a palette field is its dark value in the dark palette and
/// its light value in the light one, bit for bit; the nine background stops keep their
/// fractions; the two "α 0" roles are transparent in both; a greyed menu row is opaque; the role
/// constants defined for later slices (no field until drawn) hold their dark values.
#[test]
fn tokens_colour_roles() {
    let rows = a1_fields();
    // 62: `bar_edge_highlight` went (unread), `dot_ink_dim` (`--c-dot-ink-dim`) came, one more
    // went with the grid's near line.
    assert_eq!(rows.len(), 62);
    for (field, dark, light, want_dark, want_light) in rows {
        assert_eq!(bits(dark), bits(hex(want_dark)), "DARK.{field}");
        assert_eq!(bits(light), bits(hex(want_light)), "LIGHT.{field}");
    }
    let rows = [5.0, 100.0, 200.0, 250.0, 300.0, 400.0, 500.0, 600.0, 680.0];
    for (p, plot) in [(&DARK, 0x0B0B0B), (&LIGHT, 0xFF_FFFF)] {
        for (&(y, c), row) in p.display_bg_stops.iter().zip(rows) {
            assert_eq!(y.to_bits(), (row / 712.0_f32).to_bits(), "stop at {row}");
            assert_eq!(bits(c), bits(hex(plot)), "stop at {row}");
        }
        for (name, c) in [
            ("knob_outline", p.knob_outline),
            ("param_display_cell_shade", p.param_display_cell_shade),
        ] {
            assert_eq!(c.a, 0.0, "{name}: α 0");
        }
    }
    assert_eq!(MENU_GREYED_ALPHA.to_bits(), 1.0_f32.to_bits());
    for (name, c, want) in [
        ("BRAND", BRAND, 0xFF5CAA),
        ("PARAM_BOX_HINT", PARAM_BOX_HINT, 0xB1B1B1),
        ("BRAND_ON", BRAND_ON, 0x0B0B0B),
        ("BAR_CHIP_ON", BAR_CHIP_ON, 0xF2F2F2),
        ("BAR_CHIP_ON_TEXT", BAR_CHIP_ON_TEXT, 0x0B0B0B),
        ("WELL", WELL, 0x0B0B0B),
    ] {
        assert_eq!(bits(c), bits(hex(want)), "{name}");
    }
    // `--c-lasso` is `--c-brand` in both modes.
    let lasso = crate::graph::draw::lasso::colour;
    assert_eq!(bits(lasso(&DARK)), bits(hex(0xFF5CAA)), "--c-lasso dark");
    assert_eq!(bits(lasso(&LIGHT)), bits(hex(0xE0107A)), "--c-lasso light");
}

/// The band colours: the eight line tones per mode and the eight pop tones (both modes); bands 9 – 24
/// repeat 1 – 8 in order, no tiers (`band_colour`, `band_pop` for i in 0 … 23); the
/// multi-selection's pop, and its line `INK_2` (the panel accent of a multi-selection); text on
/// a pop block and on a dot.
#[test]
fn tokens_band_colours() {
    let lines_dark = [
        0x5B8CFF, 0xFF8A3D, 0x2FD27A, 0xB07CFF, 0xFFD23F, 0x2BD5E6, 0xFF5C64, 0xB6EE3C,
    ];
    let lines_light = [
        0x2F5BD8, 0xB84A00, 0x127A40, 0x7A3CE0, 0x8A6300, 0x00748A, 0xC42B3A, 0x4C7800,
    ];
    let pops = lines_dark;
    for (p, lines, multi, ink_2) in [
        (&DARK, lines_dark, 0x6D6D6D, 0xB1B1B1),
        (&LIGHT, lines_light, 0xC9C1D4, 0x5D5469),
    ] {
        for i in 0..24 {
            let want = (hex(lines[i % 8]), hex(pops[i % 8]));
            assert_eq!(bits(p.band_colour(i)), bits(want.0), "band {} line", i + 1);
            assert_eq!(bits(p.band_pop(i)), bits(want.1), "band {} pop", i + 1);
        }
        assert_eq!(bits(p.band_multi_pop), bits(hex(multi)), "multi pop");
        assert_eq!(bits(p.panel_accent(None)), bits(hex(ink_2)), "multi line");
    }
    assert_eq!(bits(band_colour(9)), bits(hex(lines_dark[1])), "free fn");
    assert_eq!(bits(BAND_POP_TEXT), bits(hex(0x0B0B0B)), "text on a pop");
    assert_eq!(bits(DOT_TEXT), bits(hex(0x0B0B0B)), "text on a dot");
}

/// A multi-selection's block as drawn: `panel_bg` with the multi pop at
/// the palette's `panel_tint` over it, each channel rounded to 8 bits as the contrast table takes it.
fn multi_block(p: &Palette) -> Color {
    tinted(p.panel_bg, p.band_multi_pop, p.panel_tint)
}

/// `ground` with `pop` at α `tint` over it, each channel rounded to 8 bits as A3 takes it.
fn tinted(ground: Color, pop: Color, tint: f32) -> Color {
    let mix = |b: f32, c: f32| ((b + (c - b) * tint) * 255.0).round() / 255.0;
    Color::from_rgb(
        mix(ground.r, pop.r),
        mix(ground.g, pop.g),
        mix(ground.b, pop.b),
    )
}

/// The contrast table (the pairs drawn so far): each WCAG 2 contrast recomputed from the palettes is at
/// least its floor, and is the table's value (± 0.005; for the band tones, the least and greatest).
/// The table also holds the pre trace on the plot and on the post area (two opaque
/// pairs) and the stem over each of those grounds (the least of the eight, each line tone at
/// `node_stem_alpha` composited unrounded — not through `over`, which rounds; floor 3).
#[test]
#[allow(clippy::approx_constant)] // A3's ratio 6.28 (analyzer scale on the post fill), not τ.
fn tokens_contrast() {
    // (what, foreground, background, A3 dark, A3 light, floor).
    type Pair = (
        &'static str,
        fn(&Palette) -> Color,
        fn(&Palette) -> Color,
        f64,
        f64,
        f64,
    );
    let pairs: [Pair; 26] = [
        (
            "ink / plot",
            |p| p.ink,
            |p| p.display_bg_mid,
            17.58,
            17.72,
            4.5,
        ),
        ("ink / bar", |p| p.ink, |p| p.bar_bg, 16.60, 15.84, 4.5),
        ("ink / chip", |p| p.ink, |p| p.bar_chip, 14.72, 14.05, 4.5),
        ("ink / block", |p| p.ink, |p| p.panel_bg, 16.31, 12.84, 4.5),
        ("ink / menu", |p| p.ink, |p| p.menu_bg, 13.69, 12.84, 4.5),
        (
            "ink-2 / plot",
            |p| p.ink_2,
            |p| p.display_bg_mid,
            9.18,
            7.15,
            4.5,
        ),
        ("ink-2 / bar", |p| p.ink_2, |p| p.bar_bg, 8.66, 6.39, 4.5),
        ("ink-2 / chip", |p| p.ink_2, |p| p.bar_chip, 7.69, 5.67, 4.5),
        (
            "ink-2 / block",
            |p| p.ink_2,
            |p| p.panel_bg,
            8.52,
            5.18,
            4.5,
        ),
        ("ink-2 / menu", |p| p.ink_2, |p| p.menu_bg, 7.15, 5.18, 4.5),
        // Knob labels and panel markers on a multi-selection's block (values note
        // 14.55 → 14.38, 7.60 → 7.51 with the multi pop `#6D6D6D`.
        (
            "ink / multi block",
            |p| p.ink,
            multi_block,
            14.38,
            12.84,
            4.5,
        ),
        (
            "ink-2 / multi block",
            |p| p.ink_2,
            multi_block,
            7.51,
            5.18,
            4.5,
        ),
        ("ink-3 / bar", |p| p.ink_3, |p| p.bar_bg, 3.86, 3.86, 3.0),
        ("ink-3 / chip", |p| p.ink_3, |p| p.bar_chip, 3.43, 3.43, 3.0),
        (
            "ink-3 / menu",
            |p| p.menu_text_disabled,
            |p| p.menu_bg,
            3.19,
            3.13,
            3.0,
        ),
        (
            "scale / plot",
            |p| p.scale_gray,
            |p| p.display_bg_mid,
            6.65,
            6.40,
            4.5,
        ),
        (
            "scale / post",
            |p| p.scale_gray,
            |p| p.analyzer_fill,
            6.28,
            5.67,
            4.5,
        ),
        (
            "hover text",
            |p| p.menu_highlight_text,
            |p| p.menu_highlight,
            6.90,
            4.64,
            4.5,
        ),
        (
            "tip value",
            |p| p.tooltip_text,
            |p| p.tooltip_bg_bottom,
            17.58,
            17.72,
            4.5,
        ),
        (
            "tip title",
            |p| p.tooltip_title,
            |p| p.tooltip_bg_bottom,
            6.07,
            10.75,
            4.5,
        ),
        (
            "hold / lit",
            |p| p.meter_hold,
            |p| p.meter_bar,
            4.15,
            3.82,
            3.0,
        ),
        (
            "hold / track",
            |p| p.meter_hold,
            |p| p.meter_track,
            15.39,
            14.57,
            3.0,
        ),
        ("bar / bar", |p| p.bar_text, |p| p.bar_bg, 16.60, 15.84, 4.5),
        (
            "dim / bar",
            |p| p.bar_text_disabled,
            |p| p.bar_bg,
            3.86,
            3.86,
            3.0,
        ),
        // The pre trace, an opaque line.
        (
            "pre trace / plot",
            |p| p.analyzer_pre_line,
            |p| p.display_bg_mid,
            3.53,
            3.67,
            3.0,
        ),
        (
            "pre trace / post",
            |p| p.analyzer_pre_line,
            |p| p.analyzer_fill,
            3.33,
            3.26,
            3.0,
        ),
    ];
    for (what, fg, bg, dark, light, floor) in pairs {
        for (mode, p, want) in [("dark", &DARK, dark), ("light", &LIGHT, light)] {
            let got = contrast(fg(p), bg(p));
            assert!(got >= floor, "{what} {mode}: {got:.3} < {floor}");
            assert!(
                (got - want).abs() <= 0.005,
                "{what} {mode}: {got:.3}, A3 {want}"
            );
        }
    }
    // Band line tones on the plot (3.0) and on the menu block (the current shape icon and the
    // slope dot, 3.0): A3's least and greatest of the eight.
    let range = |p: &Palette, bg: Color| {
        let r: Vec<f64> = (0..8).map(|i| contrast(p.band_colour(i), bg)).collect();
        (
            r.iter().copied().fold(f64::INFINITY, f64::min),
            r.iter().copied().fold(0.0, f64::max),
        )
    };
    for (mode, p, plot, menu) in [
        ("dark", &DARK, (6.22, 14.33), (4.85, 11.16)),
        ("light", &LIGHT, (5.23, 5.92), (3.79, 4.29)),
    ] {
        for (what, got, want) in [
            ("lines / plot", range(p, p.display_bg_mid), plot),
            ("lines / menu", range(p, p.menu_bg), menu),
        ] {
            assert!(got.0 >= 3.0, "{what} {mode}: {got:?}");
            let near = (got.0 - want.0).abs() <= 0.005 && (got.1 - want.1).abs() <= 0.005;
            assert!(near, "{what} {mode}: {got:?}, A3 {want:?}");
        }
    }
    // The stem over the plot and over the post area (floor 3): the table's
    // least of the eight, each line tone at `node_stem_alpha` over the ground per channel,
    // unrounded ("every ratio here is unrounded, on the composited colours").
    let stem_least = |p: &Palette, ground: Color| {
        let a = p.node_stem_alpha;
        let mix = |g: f32, c: f32| g + (c - g) * a;
        (0..8)
            .map(|i| {
                let c = p.band_colour(i);
                let stem =
                    Color::from_rgb(mix(ground.r, c.r), mix(ground.g, c.g), mix(ground.b, c.b));
                contrast(stem, ground)
            })
            .fold(f64::INFINITY, f64::min)
    };
    for (mode, p, plot, post) in [("dark", &DARK, 3.08, 3.03), ("light", &LIGHT, 3.24, 3.00)] {
        for (what, got, want) in [
            ("stem / plot", stem_least(p, p.display_bg_mid), plot),
            ("stem / post", stem_least(p, p.analyzer_fill), post),
        ] {
            assert!(got >= 3.0, "{what} {mode}: {got:.4} < 3.0");
            assert!(
                (got - want).abs() <= 0.005,
                "{what} {mode}: {got:.4}, A3 {want}"
            );
        }
    }
    // The lasso ("lasso edge / plot" and "lasso edge / lasso
    // fill", floor 3): `--c-lasso` on the plot, and on its interior (`--op-lasso-fill` over the
    // plot, unrounded); the second pair is written to one decimal (± 0.05).
    let lasso = crate::graph::draw::lasso::colour;
    let lasso_fill = |p: &Palette| {
        let (c, g, a) = (lasso(p), p.display_bg_mid, p.lasso_fill_op);
        let mix = |g: f32, c: f32| g + (c - g) * a;
        Color::from_rgb(mix(g.r, c.r), mix(g.g, c.g), mix(g.b, c.b))
    };
    for (mode, p, plot, fill) in [("dark", &DARK, 6.90, 5.9), ("light", &LIGHT, 4.64, 3.9)] {
        let on_plot = contrast(lasso(p), p.display_bg_mid);
        let on_fill = contrast(lasso(p), lasso_fill(p));
        assert!(on_plot >= 3.0 && on_fill >= 3.0, "lasso {mode}");
        assert!(
            (on_plot - plot).abs() <= 0.005,
            "lasso edge / plot {mode}: {on_plot:.3}"
        );
        assert!(
            (on_fill - fill).abs() <= 0.05,
            "lasso edge / fill {mode}: {on_fill:.3}"
        );
    }
    // The grid rows (floor none): the grid lines and the near tint on the
    // plot, and the near tint over a minor line; each to the row's two decimals (± 0.005), the
    // last pair to its one (± 0.05).
    let grid = |p: &Palette| {
        let plot = p.display_bg_mid;
        [
            ("grid minor / plot", contrast(p.grid_minor, plot)),
            ("grid major / plot", contrast(p.grid_decade, plot)),
            ("grid near / plot", contrast(p.grid_near, plot)),
            ("grid near / minor", contrast(p.grid_near, p.grid_minor)),
        ]
    };
    let rows = [
        ("dark", &DARK, [1.07, 1.18, 1.45, 1.4]),
        ("light", &LIGHT, [1.16, 1.32, 1.56, 1.3]),
    ];
    for (mode, p, want) in rows {
        for (i, ((pair, got), want)) in grid(p).into_iter().zip(want).enumerate() {
            let tolerance = if i == 3 { 0.05 } else { 0.005 };
            assert!(
                (got - want).abs() <= tolerance,
                "{pair} {mode}: {got:.3}, the row {want}"
            );
        }
    }
    // A3's per-band rows on the tinted grounds (slice l. 202 – 204): the box value on the
    // box tinted with each band's pop, the knob labels on the block tinted with it, and the panel
    // markers on that block. A3's least and greatest of the eight, floor 4.5; light has no tint
    // (12.84, 12.84, 5.18).
    let tinted_range = |fg: Color, ground: Color, tint: f32, p: &Palette| {
        let r: Vec<f64> = (0..8)
            .map(|i| contrast(fg, tinted(ground, p.band_pop(i), tint)))
            .collect();
        (
            r.iter().copied().fold(f64::INFINITY, f64::min),
            r.iter().copied().fold(0.0, f64::max),
        )
    };
    for (mode, p, ink, ink_2) in [
        ("dark", &DARK, (11.76, 13.66), (6.14, 7.13)),
        ("light", &LIGHT, (12.84, 12.84), (5.18, 5.18)),
    ] {
        let rows = [
            (
                "box value / tinted box",
                tinted_range(
                    p.param_display_value,
                    p.param_display_body,
                    p.param_display_tint,
                    p,
                ),
                ink,
            ),
            (
                "knob labels / tinted block",
                tinted_range(p.panel_text, p.panel_bg, p.panel_tint, p),
                ink,
            ),
            (
                "panel markers / tinted block",
                tinted_range(p.panel_text_secondary, p.panel_bg, p.panel_tint, p),
                ink_2,
            ),
        ];
        for (what, got, want) in rows {
            assert!(got.0 >= 4.5, "{what} {mode}: {got:?} < 4.5");
            let near = (got.0 - want.0).abs() <= 0.005 && (got.1 - want.1).abs() <= 0.005;
            assert!(near, "{what} {mode}: {got:?}, A3 {want:?}");
        }
    }
    // The dot rows over the analyzer's areas.
    dot_rows_over_the_areas();
}

/// The contrast table's dot rows over the analyzer's areas (the dot table's method,
/// `row`): row `r`'s worst figure over the dot hue n
/// and another band's fill hue k ≠ n on ground `g`, the dot on its knock-out
/// (`over(plot, ko, ground)`), every alpha composited and rounded to 8 bits ([`tinted`]). Rows 33
/// and 51 (the whole plug-in bypassed) are graded on the plot alone and ignore `g`.
fn dot_row(p: &Palette, r: u32, g: Color) -> f64 {
    let (plot, ink, dim) = (p.display_bg_mid, p.ink, DIM);
    let ko = |g: Color| tinted(g, plot, p.dot_ko_alpha);
    let lasso = crate::graph::draw::lasso::colour(p);
    let las = |g: Color| tinted(g, lasso, p.lasso_fill_op);
    let (sel, hs) = (
        p.fill_selected,
        1.0 - (1.0 - p.fill_hover) * (1.0 - p.fill_selected),
    );
    let fill = |a: f32, f: &dyn Fn(usize, Color) -> f64| {
        let pairs = (0..8).flat_map(|n| (0..8).filter(move |&k| k != n).map(move |k| (n, k)));
        pairs
            .map(|(n, k)| f(n, tinted(g, p.band_pop(k), a)))
            .fold(f64::INFINITY, f64::min)
    };
    // The dimmed number on the dimmed body over the knock-out, worst over every hue and ground.
    let dimmed = |grounds: &[Color]| {
        let body = |n: usize, g: Color| tinted(ko(g), p.band_colour(n), dim);
        (0..8)
            .flat_map(|n| grounds.iter().map(move |&g| (n, g)))
            .map(|(n, g)| contrast(p.dot_ink_dim, body(n, g)))
            .fold(f64::INFINITY, f64::min)
    };
    let pops = |ground: Color, a: f32| (0..8).map(move |k| tinted(ground, p.band_pop(k), a));
    match r {
        29 => fill(sel, &|n, g| contrast(p.band_colour(n), ko(g))),
        30 | 49 => fill(if r == 30 { sel } else { hs }, &|n, g| {
            contrast(
                p.band_colour(n),
                tinted(ko(g), p.band_pop(n), p.dot_bypassed_alpha),
            )
        }),
        31 => fill(sel, &|n, g| {
            contrast(
                p.band_colour(n),
                tinted(ko(g), p.band_pop(n), PLATE_IDLE_ALPHA),
            )
        }),
        32 => {
            let mut grounds = vec![g, tinted(g, ink, p.fill_sum * dim)];
            grounds.extend(pops(g, sel).chain(pops(g, sel * dim)));
            dimmed(&grounds)
        }
        50 => dimmed(&pops(g, hs).collect::<Vec<_>>()),
        33 => {
            let mut grounds: Vec<Color> = pops(plot, sel * dim).collect();
            grounds.extend([las(plot), tinted(plot, ink, p.fill_sum * dim)]);
            dimmed(&grounds)
        }
        51 => dimmed(&pops(plot, hs * dim).collect::<Vec<_>>()),
        34 | 53 => fill(if r == 34 { sel } else { hs }, &|n, g| {
            contrast(p.band_colour(n), las(ko(g)))
        }),
        48 => fill(hs, &|n, g| contrast(p.band_colour(n), ko(g))),
        _ => unreachable!("a dot row"),
    }
}

/// The contrast table's rows 29 – 34, 48 – 51, 53 with the dot knock-out (the dot
/// table's figures): each row's worst over Grey's area, Two-tone's three fills and the
/// plot ([`dot_row`]) is the figure (± 0.005 dark, ± 0.01 light) and at least 3 in both modes
/// (light `dot_ko_alpha` 0.285, row 50 the least at 3.004).
/// Named under, no floor asserted: row 15 — a dot's outline on the summed curve masked by the
/// knock-out (`#7A7A7A` dark, `#5D5862` light) 1.36 – 3.12 dark, 1.17 – 1.32 light over the
/// eight hues (the one-side rule; the outline's other side, on the knock-out over the plot,
/// ≥ 6.22 dark, ≥ 5.23 light); row 54 Two-tone dark 2.557 (band 7, the added fill; also
/// `tokens_style_pairs`). Part of [`tokens_contrast`].
fn dot_rows_over_the_areas() {
    let grounds = |p: &Palette| {
        [
            p.analyzer_fill,
            p.analyzer_twotone_post_fill,
            p.analyzer_twotone_add_fill,
            p.analyzer_twotone_cut_fill,
            p.display_bg_mid,
        ]
    };
    // (row, dark, light).
    let rows: [(u32, f64, f64); 11] = [
        (29, 4.21, 3.76),
        (30, 3.37, 3.49),
        (31, 3.10, 3.32),
        (32, 4.37, 3.23),
        (33, 5.52, 3.80),
        (34, 3.50, 3.28),
        (48, 3.67, 3.45),
        (49, 3.02, 3.24),
        (50, 4.03, 3.004),
        (51, 5.37, 3.74),
        (53, 3.11, 3.02),
    ];
    for (row, dark, light) in rows {
        for (mode, p, want) in [("dark", &DARK, dark), ("light", &LIGHT, light)] {
            let got = grounds(p)
                .into_iter()
                .map(|g| dot_row(p, row, g))
                .fold(f64::INFINITY, f64::min);
            // Light to ± 0.01: the figures' script rounds half to even (`round`), this the
            // module's `tinted` half away from zero.
            let tolerance = if mode == "dark" { 0.005 } else { 0.01 };
            assert!(
                (got - want).abs() <= tolerance,
                "row {row} {mode}: {got:.3}, the figure {want}"
            );
            assert!(got >= 3.0, "row {row} {mode}: {got:.4} < 3");
        }
    }
    // Row 15: (mode, palette, the masked curve, least – most over the hues, the other side).
    let row_15: [(&str, &Palette, u32, f64, f64, f64); 2] = [
        ("dark", &DARK, 0x7A7A7A, 1.36, 3.12, 6.22),
        ("light", &LIGHT, 0x5D5862, 1.17, 1.32, 5.23),
    ];
    for (mode, p, curve, low, high, side) in row_15 {
        let masked = tinted(p.ink, p.display_bg_mid, p.dot_ko_alpha);
        let what = format!("row 15 {mode}: the masked curve");
        assert_eq!(bits(masked), bits(hex(curve)), "{what}");
        let on = |g: Color| (0..8).map(move |n| contrast(p.band_colour(n), g));
        let least = on(masked).fold(f64::INFINITY, f64::min);
        let most = on(masked).fold(0.0, f64::max);
        assert!(
            (least - low).abs() <= 0.005 && (most - high).abs() <= 0.005,
            "row 15 {mode}: {least:.3} – {most:.3}"
        );
        let other = tinted(p.display_bg_mid, p.display_bg_mid, p.dot_ko_alpha);
        let other = on(other).fold(f64::INFINITY, f64::min);
        assert!(
            (other - side).abs() <= 0.005,
            "row 15 {mode}, the other side: {other:.3}"
        );
    }
    let p = &DARK;
    let g = p.analyzer_twotone_add_fill;
    let stem = (0..8)
        .map(|n| contrast(tinted(g, p.band_colour(n), p.node_stem_alpha), g))
        .fold(f64::INFINITY, f64::min);
    assert!(
        (stem - 2.557).abs() <= 0.005,
        "row 54 Two-tone dark: {stem:.4}"
    );
}

/// The token map's style rows: Two-tone's five tokens and Grey's three → their palette fields,
/// both modes, bit for bit (the analyzer styles' "Tokens"), and the dark palette's constants (the
/// `pin_table!` rows) hold the dark column; Prism's and Heat's 21 colours each, stop by stop, and
/// their frequencies and levels ([`tokens_gradient_style_constants`]).
#[test]
fn tokens_style_constants() {
    type Field = fn(&Palette) -> Color;
    let rows: [(&str, Field, Color, u32, u32); 8] = [
        (
            "--c-anlz-pre-line",
            |p| p.analyzer_pre_line,
            ANALYZER_PRE_LINE,
            0x686868,
            0x8B819C,
        ),
        (
            "--c-anlz-post-line",
            |p| p.analyzer_post_line,
            ANALYZER_POST_LINE,
            0x949494,
            0x6F6482,
        ),
        (
            "--c-anlz-post-fill",
            |p| p.analyzer_fill,
            ANALYZER_FILL,
            0x131313,
            0xF3F0F7,
        ),
        (
            "--c-anlz-twotone-pre-line",
            |p| p.analyzer_twotone_pre_line,
            ANALYZER_TWOTONE_PRE_LINE,
            0x9E6E3C,
            0xA18061,
        ),
        (
            "--c-anlz-twotone-post-line",
            |p| p.analyzer_twotone_post_line,
            ANALYZER_TWOTONE_POST_LINE,
            0x648DB0,
            0x546F88,
        ),
        (
            "--c-anlz-twotone-post-fill",
            |p| p.analyzer_twotone_post_fill,
            ANALYZER_TWOTONE_POST_FILL,
            0x0A1823,
            0xF6FBFF,
        ),
        (
            "--c-anlz-twotone-add-fill",
            |p| p.analyzer_twotone_add_fill,
            ANALYZER_TWOTONE_ADD_FILL,
            0x002A48,
            0xE9F5FF,
        ),
        (
            "--c-anlz-twotone-cut-fill",
            |p| p.analyzer_twotone_cut_fill,
            ANALYZER_TWOTONE_CUT_FILL,
            0x361D00,
            0xFFF1E5,
        ),
    ];
    for (token, field, constant, dark, light) in rows {
        assert_eq!(bits(field(&DARK)), bits(hex(dark)), "{token} dark");
        assert_eq!(bits(field(&LIGHT)), bits(hex(light)), "{token} light");
        assert_eq!(bits(constant), bits(hex(dark)), "{token}'s constant");
    }
    tokens_gradient_style_constants();
}

/// Prism's and Heat's rows of the token map (part of [`tokens_style_constants`]): each role's
/// seven stops (`-1` … `-7`, low → high frequency, 0 dB → −90 dB) → its palette field, both modes,
/// the dark palette's constant holding the dark column; `--f-anlz-prism-*` and `--db-anlz-heat-*`
/// → their constants.
fn tokens_gradient_style_constants() {
    type Field = fn(&Palette) -> [Color; 7];
    // (token, field, constant, dark column, light column).
    type Row = (&'static str, Field, [Color; 7], [u32; 7], [u32; 7]);
    let rows: [Row; 6] = [
        (
            "--c-anlz-prism-fill",
            |p| p.analyzer_prism_fill,
            ANALYZER_PRISM_FILL,
            [
                0x451E1E, 0x412308, 0x322A00, 0x0C3119, 0x003033, 0x112B46, 0x302445,
            ],
            [
                0xFFF0F0, 0xFFF0E6, 0xFAF4D6, 0xDFFBE5, 0xD5FBFD, 0xEBF4FF, 0xF6F2FF,
            ],
        ),
        (
            "--c-anlz-prism-line",
            |p| p.analyzer_prism_line,
            ANALYZER_PRISM_LINE,
            [
                0xA77471, 0xA1795C, 0x8B8153, 0x618A6B, 0x4C8B8F, 0x6483A7, 0x897AA5,
            ],
            [
                0x8C6968, 0x876D59, 0x797254, 0x5D7863, 0x51797B, 0x5F748C, 0x776D8A,
            ],
        ),
        (
            "--c-anlz-prism-pre",
            |p| p.analyzer_prism_pre,
            ANALYZER_PRISM_PRE,
            [
                0x876F6E, 0x827163, 0x787561, 0x67796B, 0x5F797A, 0x687686, 0x787285,
            ],
            [
                0x9D8583, 0x998779, 0x8F8B76, 0x7C8F80, 0x759091, 0x7E8C9D, 0x8E889C,
            ],
        ),
        (
            "--c-anlz-heat-fill",
            |p| p.analyzer_heat_fill,
            ANALYZER_HEAT_FILL,
            [
                0x362800, 0x401E00, 0x45110D, 0x391023, 0x27122A, 0x171327, 0x0B111E,
            ],
            [
                0xFFF2D2, 0xFFF1E8, 0xFFF2F0, 0xFFF5F9, 0xFEF7FF, 0xFBFAFF, 0xFBFCFF,
            ],
        ),
        (
            "--c-anlz-heat-line",
            |p| p.analyzer_heat_line,
            ANALYZER_HEAT_LINE,
            [
                0xA18C57, 0xAF815E, 0xB2786F, 0xAA7287, 0x96729C, 0x7B73A4, 0x6273A1,
            ],
            [
                0x7E6D46, 0x8D694F, 0x946660, 0x926777, 0x876B8C, 0x787198, 0x67769B,
            ],
        ),
        (
            "--c-anlz-heat-pre",
            |p| p.analyzer_heat_pre,
            ANALYZER_HEAT_PRE,
            [
                0x7C7565, 0x7E7065, 0x7F6B68, 0x79676E, 0x706572, 0x666474, 0x606675,
            ],
            [
                0x908979, 0x97887D, 0x9B8683, 0x99868C, 0x938795, 0x8C899A, 0x848B9B,
            ],
        ),
    ];
    for (token, field, constant, dark, light) in rows {
        for k in 0..7 {
            let n = k + 1;
            assert_eq!(
                bits(field(&DARK)[k]),
                bits(hex(dark[k])),
                "{token}-{n} dark"
            );
            assert_eq!(
                bits(field(&LIGHT)[k]),
                bits(hex(light[k])),
                "{token}-{n} light"
            );
            assert_eq!(
                bits(constant[k]),
                bits(hex(dark[k])),
                "{token}-{n}'s constant"
            );
        }
    }
    assert_eq!(
        ANALYZER_PRISM_HZ,
        [20.0, 60.0, 180.0, 550.0, 1700.0, 5000.0, 15000.0],
        "--f-anlz-prism-1 … -7"
    );
    assert_eq!(
        ANALYZER_HEAT_DB,
        [0.0, -12.0, -24.0, -36.0, -50.0, -66.0, -90.0],
        "--db-anlz-heat-1 … -7"
    );
}

/// The colours a style lays down in `p`: its areas, its pre line, its post
/// line — Grey's one area, Two-tone's three (post, added, cut).
fn style_colours(p: &Palette, two_tone: bool) -> (Vec<Color>, Color, Color) {
    if two_tone {
        let areas = vec![
            p.analyzer_twotone_post_fill,
            p.analyzer_twotone_add_fill,
            p.analyzer_twotone_cut_fill,
        ];
        (
            areas,
            p.analyzer_twotone_pre_line,
            p.analyzer_twotone_post_line,
        )
    } else {
        (
            vec![p.analyzer_fill],
            p.analyzer_pre_line,
            p.analyzer_post_line,
        )
    }
}

/// Each figure of the analyzer styles' "Pairs" table and the contrast table's rows 29, 35, 54, for one style
/// in one palette, by the table's own method: WCAG 2 on colours
/// composited source-over and rounded to 8 bits ([`tinted`]); "an area (worst)" the least over
/// every area the style lays down.
fn style_pairs(p: &Palette, two_tone: bool, dark: bool) -> Vec<(&'static str, f64)> {
    let (areas, pre, post) = style_colours(p, two_tone);
    let plot = p.display_bg_mid;
    let least =
        |f: &dyn Fn(Color) -> f64| areas.iter().map(|&g| f(g)).fold(f64::INFINITY, f64::min);
    let hues = |f: &dyn Fn(Color, Color) -> f64| {
        least(&|g| {
            (0..8)
                .map(|i| f(p.band_colour(i), g))
                .fold(f64::INFINITY, f64::min)
        })
    };
    let lasso = crate::graph::draw::lasso::colour(p);
    let strongest =
        |a: &Color, b: &Color| relative_luminance(*a).total_cmp(&relative_luminance(*b));
    // The strongest area: the brightest in dark, the darkest in light.
    let extreme = if dark {
        areas.iter().max_by(|a, b| strongest(a, b))
    } else {
        areas.iter().min_by(|a, b| strongest(a, b))
    };
    let stem = p.node_stem_alpha;
    vec![
        ("post line / plot", contrast(post, plot)),
        ("post line / an area", least(&|g| contrast(post, g))),
        ("pre line / plot", contrast(pre, plot)),
        ("pre line / an area", least(&|g| contrast(pre, g))),
        (
            "the strongest area / plot",
            contrast(*extreme.expect("an area"), plot),
        ),
        ("the weakest area / plot", least(&|g| contrast(g, plot))),
        ("ink / an area", least(&|g| contrast(p.ink, g))),
        (
            "a selected band curve / an area",
            hues(&|c, g| contrast(c, g)),
        ),
        (
            "an idle band curve / an area",
            hues(&|c, g| contrast(tinted(g, c, p.band_curve_alpha), g)),
        ),
        (
            "the stem / an area (row 54)",
            hues(&|c, g| contrast(tinted(g, c, stem), g)),
        ),
        ("lasso edge / an area", least(&|g| contrast(lasso, g))),
        (
            "a floating block's tone / an area",
            least(&|g| contrast(p.hoverpanel_fill, g)),
        ),
        (
            "a floating block's edge / an area",
            least(&|g| contrast(p.menu_border, g)),
        ),
        (
            "row 29: a dot inside another band's selected fill",
            least(&|g| {
                let mut worst = f64::INFINITY;
                for n in 0..8 {
                    for k in (0..8).filter(|&k| k != n) {
                        let fill = tinted(g, p.band_pop(k), p.fill_selected);
                        // The dot on its knock-out over the fill.
                        let ground = tinted(fill, p.display_bg_mid, p.dot_ko_alpha);
                        worst = worst.min(contrast(p.band_colour(n), ground));
                    }
                }
                worst
            }),
        ),
        (
            "row 35: the pre line under the lasso's interior on an area",
            least(&|g| {
                let a = p.lasso_fill_op;
                contrast(tinted(pre, lasso, a), tinted(g, lasso, a))
            }),
        ),
    ]
}

/// The contrast table over the analyzer's styles (the analyzer styles' "Pairs", T1, T13,
/// T14): Grey's and Two-tone's columns only, each figure recomputed from the palettes
/// by the table's method ([`style_pairs`]) is the table's (± 0.01) and at least its floor —
/// except the figures under their floor, each named and asserted equal within 0.01: the stem
/// over Two-tone dark 2.56 (row 54; the added fill, band 7 — on the cut fill 2.71, band 1, on
/// the post fill 2.99, band 7); row 35 2.97 D (Grey). Row 29 — the dot on its knock-out over the
/// fill (light at 0.285) — 3.76 L / 4.58 D (Grey), 3.77 L / 4.21 D (Two-tone),
/// and row 35 3.02 L (Grey), 3.01 L / 3.01 D (Two-tone) are at their floor (light figures
/// as measured, with the light pre lines `#8B819C` / `#A18061`). Two-tone's dark fills are
/// (`#002A48`, `#361D00`).
#[test]
fn tokens_style_pairs() {
    // (pair, floor, Grey L, Grey D, Two-tone L, Two-tone D); `None` where the table writes none.
    type Row = (&'static str, Option<f64>, [Option<f64>; 4]);
    let s = |v: f64| Some(v);
    let rows: [Row; 15] = [
        (
            "post line / plot",
            s(3.0),
            [s(5.50), s(6.49), s(5.24), s(5.60)],
        ),
        (
            "post line / an area",
            s(3.0),
            [s(4.87), s(6.13), s(4.73), s(4.20)],
        ),
        (
            "pre line / plot",
            s(3.0),
            [s(3.67), s(3.53), s(3.64), s(4.45)],
        ),
        (
            "pre line / an area",
            s(3.0),
            [s(3.26), s(3.33), s(3.28), s(3.33)],
        ),
        (
            "the strongest area / plot",
            None,
            [s(1.13), s(1.06), s(1.11), s(1.34)],
        ),
        (
            "the weakest area / plot",
            None,
            [s(1.13), s(1.06), s(1.04), s(1.09)],
        ),
        (
            "ink / an area",
            s(3.0),
            [s(15.71), s(16.60), s(16.00), s(13.17)],
        ),
        (
            "a selected band curve / an area",
            s(3.0),
            [s(4.63), s(5.87), s(4.72), s(4.66)],
        ),
        (
            "an idle band curve / an area",
            s(3.0),
            [s(3.28), s(4.18), s(3.31), s(3.46)],
        ),
        (
            "the stem / an area (row 54)",
            s(3.0),
            [s(3.00), s(3.03), s(3.04), s(2.56)],
        ),
        (
            "lasso edge / an area",
            s(3.0),
            [s(4.11), s(6.51), s(4.19), s(5.17)],
        ),
        (
            "a floating block's tone / an area",
            None,
            [s(1.22), s(1.21), s(1.25), s(1.03)],
        ),
        (
            "a floating block's edge / an area",
            s(1.2),
            [s(1.78), s(1.74), s(1.81), s(1.38)],
        ),
        (
            "row 29: a dot inside another band's selected fill",
            s(3.0),
            [s(3.76), s(4.58), s(3.77), s(4.21)],
        ),
        (
            "row 35: the pre line under the lasso's interior on an area",
            s(3.0),
            // Grey L unrounded (`light_ko.py` 3.0153, half to even; this module 3.007).
            [s(3.0153), s(2.97), s(3.01), s(3.01)],
        ),
    ];
    let columns = [
        ("Grey L", &LIGHT, false, false),
        ("Grey D", &DARK, false, true),
        ("Two-tone L", &LIGHT, true, false),
        ("Two-tone D", &DARK, true, true),
    ];
    for (i, (column, p, two_tone, dark)) in columns.into_iter().enumerate() {
        let got = style_pairs(p, two_tone, dark);
        assert_eq!(got.len(), rows.len());
        for ((what, figure), (pair, floor, want)) in got.into_iter().zip(&rows) {
            assert_eq!(what, *pair);
            match (want[i], floor) {
                (Some(want), _) => assert!(
                    (figure - want).abs() <= 0.01,
                    "{pair}, {column}: {figure:.3}, the table {want}"
                ),
                (None, Some(floor)) => {
                    assert!(figure >= *floor, "{pair}, {column}: {figure:.3} < {floor}");
                }
                (None, None) => {}
            }
        }
    }
    // Row 54's three Two-tone dark figures, one per fill (the table's parentheses).
    let p = &DARK;
    let stem_on = |g: Color| {
        (0..8)
            .map(|i| contrast(tinted(g, p.band_colour(i), p.node_stem_alpha), g))
            .fold(f64::INFINITY, f64::min)
    };
    for (fill, g, want) in [
        ("added", p.analyzer_twotone_add_fill, 2.56),
        ("cut", p.analyzer_twotone_cut_fill, 2.71),
        ("post", p.analyzer_twotone_post_fill, 2.99),
    ] {
        let got = stem_on(g);
        assert!(
            (got - want).abs() <= 0.01,
            "row 54, the {fill} fill: {got:.3}"
        );
    }
}

/// The colour roles, the grounds as drawn: `default-empty` rendered in each mode — a plot
/// pixel away from every line (between the 300 and 400 Hz lines, between +3 and +6 dB) is
/// `--c-plot`; on that row the 200 Hz line is `--c-grid-minor` and the 1 kHz line
/// `--c-grid-major`; in that column the +3 dB line is minor and the +6 dB line major, exactly.
/// The 0 dB line lies under the flat summed curve in `default-empty` (no pixel of it is bare), so
/// its colour is checked as `h_line_colour` gives it to the strip, in each mode.
#[cfg(feature = "render")]
#[test]
fn tokens_grounds_drawn() {
    use crate::graph::draw::grid::{h_line_colour, line_pixel};
    use crate::scenes::render::{Backend, render_in};
    let scene = at_reference(crate::scenes::default_empty());
    let layout = crate::graph::geometry::product_layout(scene.state.snapshot.display_range);
    let column = |hz: f64| {
        let line = layout.vertical_lines().find(|l| l.freq_hz == hz);
        line_pixel(line.expect("a vertical line").x) as u32
    };
    let row = |db: f64| {
        let line = layout.db_lines().find(|l| l.db == db);
        line_pixel(line.expect("a dB line").y) as u32
    };
    let (x, y) = (
        (column(300.0) + column(400.0)) / 2,
        (row(3.0) + row(6.0)) / 2,
    );
    let zero = layout.db_lines().find(|l| l.db == 0.0).expect("0 dB");
    for (mode, plot, minor, major, zero_db) in [
        (Mode::Dark, 0x0B0B0B, 0x141414, 0x1E1E1E, 0x353535),
        (Mode::Light, 0xFF_FFFF, 0xF0EDF3, 0xE3DEE9, 0xCCC4D6),
    ] {
        let img = render_in(&scene, Backend::TinySkia, mode).expect("render");
        let px = |(x, y): (u32, u32)| {
            let i = ((y * img.width + x) * 4) as usize;
            [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]]
        };
        let rgb = |v: u32| [(v >> 16) as u8, (v >> 8) as u8, v as u8];
        for (what, at, want) in [
            ("plot", (x, y), plot),
            ("200 Hz line", (column(200.0), y), minor),
            ("1 kHz line", (column(1000.0), y), major),
            ("+3 dB line", (x, row(3.0)), minor),
            ("+6 dB line", (x, row(6.0)), major),
        ] {
            assert_eq!(px(at), rgb(want), "{mode:?}: {what} at {at:?}");
        }
        let drawn = in_mode(mode, || h_line_colour(&layout, &zero, f64::from(x)));
        assert_eq!(bits(drawn), bits(hex(zero_db)), "{mode:?}: the 0 dB line");
    }
}

// ---- Strokes, opacities and fills, radii -----------------------------------------------------

/// `scene` in the 1187 × 712 window `product_layout` lays out, where these points were read (the
/// scenes render at the product's default window).
#[cfg(feature = "render")]
fn at_reference(scene: crate::scenes::Scene) -> crate::scenes::Scene {
    crate::scenes::Scene {
        size: crate::scenes::REFERENCE_SIZE,
        ..scene
    }
}

/// The pixel at `(x, y)` of a render.
#[cfg(feature = "render")]
fn pixel(img: &crate::scenes::render::Rendered, (x, y): (u32, u32)) -> [u8; 3] {
    let i = ((y * img.width + x) * 4) as usize;
    [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]]
}

/// `colour` at α `a` over `ground`, 8-bit, each channel rounded.
#[cfg(feature = "render")]
fn over(colour: Color, a: f32, ground: Color) -> [u8; 3] {
    let mix = |c: f32, g: f32| ((g + (c - g) * a) * 255.0).round() as u8;
    [
        mix(colour.r, ground.r),
        mix(colour.g, ground.g),
        mix(colour.b, ground.b),
    ]
}

/// Each channel of `got` within 1 of `want`.
#[cfg(feature = "render")]
fn within_1(got: [u8; 3], want: [u8; 3]) -> bool {
    got.iter().zip(want).all(|(&g, w)| g.abs_diff(w) <= 1)
}

/// The strokes: the token values — sum 3, band 1.5, selected band 2, stem 2, grid 1,
/// 0 dB line 2 rows, pre trace 1, post trace 1.5; `ICON_STROKE` stays 1.5 (`--sw-glyph` not
/// built, "Not built here").
#[test]
fn tokens_strokes() {
    use crate::graph::draw::{curves, grid, nodes};
    assert_eq!(curves::COMPOSITE_PX, 3.0, "--sw-sum");
    assert_eq!(curves::BAND_PX, 1.5, "--sw-band");
    assert_eq!(curves::BAND_SELECTED_PX, 2.0, "--sw-band-selected");
    assert_eq!(nodes::STEM_PX, 2.0, "--sw-stem");
    assert_eq!(GRID_PX, 1.0, "--sw-grid");
    assert_eq!(grid::ZERO_DB_ROWS, 2, "--sw-grid-zero");
    assert_eq!(ANALYZER_PRE_LINE_PX, 1.0, "--sw-anlz-pre");
    assert_eq!(ANALYZER_POST_LINE_PX, 1.5, "--sw-anlz-post");
    assert_eq!(crate::bar::draw::ICON_STROKE, 1.5, "today's glyphs");
    assert_eq!(LASSO_EDGE_PX, 1.5, "--sw-lasso");
}

/// The strokes as drawn: in `default-empty` at scale 1 the summed curve, flat at 0 dB,
/// covers the 0 dB row and the rows either side of it fully (3 px centred on the row's centre;
/// rows 275 – 277 in today's placement) in `--c-ink`, and the next row each side is the plot, in a
/// column clear of the vertical lines (350: between 100 and 200 Hz). The rows are read from the
/// scene's layout (the 0 dB row through `y_of_db`), not from today's placement (the plot may
/// move).
#[cfg(feature = "render")]
#[test]
fn tokens_strokes_drawn() {
    use crate::graph::draw::grid::line_pixel;
    use crate::scenes::render::{Backend, render_in};
    let scene = at_reference(crate::scenes::default_empty());
    let layout = crate::graph::geometry::product_layout(scene.state.snapshot.display_range);
    let zero = line_pixel(layout.y_of_db(0.0)) as u32;
    let img = render_in(&scene, Backend::TinySkia, Mode::Dark).expect("render");
    let (ink, plot) = (hex(0xF2F2F2), hex(0x0B0B0B));
    let rgb = |c: Color| over(c, 1.0, c);
    for y in zero - 1..=zero + 1 {
        assert_eq!(pixel(&img, (350, y)), rgb(ink), "row {y}");
    }
    for y in [zero - 2, zero + 2] {
        assert_eq!(pixel(&img, (350, y)), rgb(plot), "row {y}");
    }
}

/// The strokes as drawn, the selected band and the stem (dark). A flat selected band off 0 dB
/// (`panel-bell-1k`'s band as a High Shelf at 10 Hz, flat across the 3 – 4 kHz column, at the gain
/// whose row `z` (its pixel index, `y_of_db`) lies half-way between the 0 dB line and the first gain line above
/// it; a Bell 3 kHz −12 dB unselected beside it to take the summed curve off that row) in a
/// column between the 3 and 4 kHz lines: at scale 1 it covers row `z` fully in its colour (α 1.0)
/// and rows `z − 1` and `z + 1` at 0.5 ± 0.1 of the way from the ground to row `z`'s colour — the
/// ground of `z − 1` the plot (row `z − 2`, as `z − 3` reads), of `z + 1` the band's fill over
/// the plot (row `z + 2`, as `z + 3` reads); at scale 2 it covers rows `2z − 1` – `2z + 2` fully
/// and rows `2z − 2` and `2z + 3` not. Every row the stroke covers is read: no grid line lies on
/// rows `z − 3` … `z + 3` (checked through the layout's gain lines), so neither L3b nor the grid's
/// L7 (the 0 dB line over the band curves) touches them (the 0 dB band of
/// an earlier placement met L7 there). The rows come from the scene's layout (`y_of_db`). In
/// `hp-48db-80hz` the cut's stem is two full columns — its node's and the one left of it — at
/// the palette's stem α over each column's ground (`default-empty` there: the plot, and the
/// 80 Hz grid line in the node's column), ± 1; the columns beside them show their ground.
#[cfg(feature = "render")]
#[test]
fn tokens_selected_band_and_stem_drawn() {
    use crate::graph::draw::grid::line_pixel;
    use crate::graph::draw::nodes;
    use crate::scenes::render::{Backend, render_in};
    use sauceeq_dsp::band::Shape;
    let mut scene = at_reference(crate::scenes::panel_bell_1k());
    let range = scene.state.snapshot.display_range;
    let layout = crate::graph::geometry::product_layout(range);
    // Half-way between the 0 dB line and the first gain line above it, on a whole pixel index (the curve then runs through the row centre).
    let step = layout
        .db_lines()
        .map(|l| l.db)
        .filter(|&db| db > 0.0)
        .fold(f64::INFINITY, f64::min);
    let z = layout.y_of_db(step / 2.0).round() as u32;
    let gain = layout.db_of_y(f64::from(z));
    for l in layout.db_lines() {
        let row = line_pixel(l.y) as u32;
        assert!(
            row + 3 < z || row > z + 3,
            "the {} dB line (row {row}) clear of rows {} … {}",
            l.db,
            z - 3,
            z + 3
        );
    }
    let bands = &mut scene.state.snapshot.bands;
    bands[0].params.shape = Shape::HighShelf;
    bands[0].params.freq_hz = 10.0;
    bands[0].params.gain_db = gain;
    bands[1] = bands[0];
    bands[1].params.shape = Shape::Bell;
    bands[1].params.freq_hz = 3000.0;
    bands[1].params.gain_db = -12.0;
    let column = |hz: f64| {
        let line = layout.vertical_lines().find(|l| l.freq_hz == hz);
        line_pixel(line.expect("a vertical line").x) as u32
    };
    let x = (column(3000.0) + column(4000.0)) / 2;
    let colour = DARK.band_colour(0);
    let full = over(colour, 1.0, colour);
    let img = render_in(&scene, Backend::TinySkia, Mode::Dark).expect("render");
    assert_eq!(pixel(&img, (x, z)), full, "row {z} at x {x}");
    assert_eq!(pixel(&img, (x, z - 2)), pixel(&img, (x, z - 3)), "the plot");
    assert_eq!(pixel(&img, (x, z + 2)), pixel(&img, (x, z + 3)), "the fill");
    assert_ne!(pixel(&img, (x, z - 2)), pixel(&img, (x, z + 2)), "the fill");
    let rows = [
        (z - 1, pixel(&img, (x, z - 2))),
        (z + 1, pixel(&img, (x, z + 2))),
    ];
    for (y, ground) in rows {
        let got = pixel(&img, (x, y));
        let c = (0..3)
            .max_by_key(|&i| full[i].abs_diff(ground[i]))
            .expect("three channels");
        let way = (f32::from(got[c]) - f32::from(ground[c]))
            / (f32::from(full[c]) - f32::from(ground[c]));
        assert!(
            (way - 0.5).abs() <= 0.1,
            "row {y}: {got:?} is {way:.2} of the way from {ground:?} to {full:?}"
        );
    }
    scene.scale = 2.0;
    let img = render_in(&scene, Backend::TinySkia, Mode::Dark).expect("render at scale 2");
    let (x2, z2) = (2 * x, 2 * z);
    for y in z2 - 1..=z2 + 2 {
        assert_eq!(pixel(&img, (x2, y)), full, "scale 2: row {y}");
    }
    for y in [z2 - 2, z2 + 3] {
        assert_ne!(pixel(&img, (x2, y)), full, "scale 2: row {y}");
    }

    let scene = crate::scenes::hp_48db_80hz_in(crate::scenes::REFERENCE_SIZE);
    let band = scene.state.snapshot.bands[0].params;
    let layout = crate::graph::geometry::product_layout(scene.state.snapshot.display_range);
    let r = nodes::stem_rect(&band, &layout).expect("a cut's stem");
    let img = render_in(&scene, Backend::TinySkia, Mode::Dark).expect("render");
    // Halfway down the stem: clear of the node's rings above and the curves where it ends. Each
    // column's ground is `default-empty`'s pixel there (the same range; plot and grid only — the
    // node's column is the 80 Hz line's).
    let (col, y) = (r.x as u32, (r.y + r.height / 2.0) as u32);
    assert!(r.height >= 32.0, "{r:?}");
    // The scene's pointer is on the node, so the grid's near tint
    // lies on the 80 Hz line under the stem: the ground is `default-empty` with the same pointer
    // (the plot, the grid and the tint).
    let mut empty = at_reference(crate::scenes::default_empty());
    empty.state.cursor = scene.state.cursor;
    let empty = render_in(&empty, Backend::TinySkia, Mode::Dark).expect("render");
    let ground = |c: u32| pixel(&empty, (c, y));
    for c in [col - 2, col + 1] {
        assert_eq!(
            pixel(&img, (c, y)),
            ground(c),
            "beside the stem: column {c}"
        );
    }
    for c in [col - 1, col] {
        let want = over(DARK.band_colour(0), DARK.node_stem_alpha, hex_of(ground(c)));
        let got = pixel(&img, (c, y));
        assert!(
            within_1(got, want),
            "stem column {c} row {y}: {got:?}, want {want:?} over {:?}",
            ground(c)
        );
    }
}

/// An 8-bit pixel as a colour.
#[cfg(feature = "render")]
fn hex_of([r, g, b]: [u8; 3]) -> Color {
    Color::from_rgb8(r, g, b)
}

/// The opacities and fills, and L1:
/// each mode's palette holds the per-mode tokens (band curve at rest 0.80 / 0.80 — light 0.75 →
/// 0.80 by L1 —, stem 0.63 / 0.75, selected fill 0.28 / 0.34, hovered 0.15 / 0.18, selected and bypassed
/// 0.09 / 0.10, the summed curve's area 0.10 / 0.07, panel tint 0.14 / 0, box tint 0.14 / 0);
/// the rest hold the value that removes a look, both modes. Light, all eight hues: the idle
/// curve over Grey's area clears 3.27 and over each of Two-tone's three fills 3.30 (the analyzer styles'
/// "Pairs": 3.28 and 3.31), each the line tone at `band_curve_alpha` over the area,
/// rounded to 8 bits, against the area. Re-states an older test of the opacities and fills,
/// word for word but its two analyzer asserts (their constants are
/// deleted: part f's "no fade").
#[test]
fn tokens_idle_curve() {
    for (p, want) in [
        (&DARK, [0.80, 0.63, 0.28, 0.15, 0.09, 0.10, 0.14, 0.14]),
        (&LIGHT, [0.80, 0.75, 0.34, 0.18, 0.10, 0.07, 0.0, 0.0]),
    ] {
        let got = [
            p.band_curve_alpha,
            p.node_stem_alpha,
            p.fill_selected,
            p.fill_hover,
            p.fill_bypassed,
            p.fill_sum,
            p.panel_tint,
            p.param_display_tint,
        ];
        assert_eq!(got.map(f32::to_bits), want.map(f32::to_bits));
    }
    // `--op-lasso-fill` 0.14 dark, 0.10 light.
    assert_eq!(DARK.lasso_fill_op.to_bits(), 0.14_f32.to_bits());
    assert_eq!(LIGHT.lasso_fill_op.to_bits(), 0.10_f32.to_bits());
    assert_eq!(BAND_CURVE_SELECTED_ALPHA, 1.0);
    assert_eq!(
        (KNOB_GLOW_ALPHA, KNOB_RIM_ALPHA),
        (0.0, 0.0),
        "no knob glow or rim"
    );
    assert_eq!(panel::SLOPE_DOT_GLOW_ALPHA, 0.0, "no slope dot glow");
    assert_eq!(PARAM_DISPLAY_OPACITY, 1.0, "the opaque box");
    assert_eq!(PARAM_DISPLAY_SHEEN_ALPHA, 0.0, "no sheen");
    assert_eq!(PARAM_DISPLAY_CELL_EDGE.a, 0.0, "no ✕-cell line");
    assert_eq!(TOOLTIP_SHADOW.a, 0.0, "no tooltip shadow");
    assert_eq!(PANEL_SHADOW_ALPHA, 0.0);
    assert_eq!(crate::chrome::constants::PANEL_BORDER_ACCENT, 0.0);
    // L1 (light): the idle curve over Grey's area and over Two-tone's three fills.
    let p = &LIGHT;
    let idle_least = |ground: Color| {
        (0..8)
            .map(|i| contrast(tinted(ground, p.band_colour(i), p.band_curve_alpha), ground))
            .fold(f64::INFINITY, f64::min)
    };
    let grey = idle_least(p.analyzer_fill);
    assert!(grey >= 3.27, "idle curve / Grey's area, light: {grey:.3}");
    for (what, area) in [
        ("cut fill", p.analyzer_twotone_cut_fill),
        ("post fill", p.analyzer_twotone_post_fill),
        ("added fill", p.analyzer_twotone_add_fill),
    ] {
        let got = idle_least(area);
        assert!(
            got >= 3.30,
            "idle curve / Two-tone's {what}, light: {got:.3}"
        );
    }
}

/// The opacities as drawn (dark), each ± 1 per channel: in `panel-bell-1k` the
/// selected Bell's fill at (640, 250) is 0.28 · pop(B1) over the plot, (33, 47, 79), and the
/// block at (500, 640), away from buttons, knobs and text, 0.14 · pop(B1) over `#151515`,
/// (31, 38, 54); in `paramdisplay-below` the box at (575, 420) and (600, 425), away from text
/// and glyphs, 0.14 · pop(B3) over `#151515`, (25, 47, 35); in `bypassed-set5` without the
/// bypass the all-bands fill at (366, 256) — 20 px over 0 dB, under B2's lift — 0.10 · ink over
/// the plot, (34, 34, 34). Light: the box and the block are `#DFD9E7` (tints 0).
#[cfg(feature = "render")]
#[test]
fn tokens_opacities_and_fills_drawn() {
    use crate::scenes::render::{Backend, render_in};
    let (plot, block, ink) = (hex(0x0B0B0B), hex(0x151515), hex(0xF2F2F2));
    let (b1, b3) = (hex(0x5B8CFF), hex(0x2FD27A));
    let mut unbypassed = at_reference(crate::scenes::bypassed_set5());
    unbypassed.state.snapshot.output.bypass = false;
    let checks = [
        (
            at_reference(crate::scenes::panel_bell_1k()),
            (640, 250),
            over(b1, 0.28, plot),
        ),
        (
            at_reference(crate::scenes::panel_bell_1k()),
            (500, 640),
            over(b1, 0.14, block),
        ),
        (
            crate::scenes::paramdisplay_below_in(crate::scenes::REFERENCE_SIZE),
            (575, 420),
            over(b3, 0.14, block),
        ),
        (
            crate::scenes::paramdisplay_below_in(crate::scenes::REFERENCE_SIZE),
            (600, 425),
            over(b3, 0.14, block),
        ),
        (unbypassed, (366, 256), over(ink, 0.10, plot)),
    ];
    for (scene, at, want) in checks {
        let img = render_in(&scene, Backend::TinySkia, Mode::Dark).expect("render");
        let got = pixel(&img, at);
        assert!(
            within_1(got, want),
            "{} at {at:?}: {got:?}, want {want:?}",
            scene.id
        );
    }
    let drawer = [0xDF, 0xD9, 0xE7];
    for (scene, at) in [
        (at_reference(crate::scenes::panel_bell_1k()), (500, 640)),
        (
            crate::scenes::paramdisplay_below_in(crate::scenes::REFERENCE_SIZE),
            (575, 420),
        ),
    ] {
        let img = render_in(&scene, Backend::TinySkia, Mode::Light).expect("render");
        assert_eq!(pixel(&img, at), drawer, "light {} at {at:?}", scene.id);
    }
}

/// The radii: range button and bar item open fill 7 (`--r-chip`), value box 12
/// (`--r-box`), its cells 5 (`--r-box-btn`), value tooltip 9 (`--r-tip`).
#[test]
fn tokens_radii() {
    assert_eq!(crate::graph::draw::scales::RANGE_BUTTON_RADIUS, 7.0);
    assert_eq!(BAR_ITEM_OPEN_RADIUS, 7.0);
    assert_eq!(crate::param_display::constants::CORNER_RADIUS, 12.0);
    assert_eq!(crate::param_display::constants::CELL_CORNER_RADIUS, 5.0);
    assert_eq!(crate::widgets::tooltip::RADIUS, 9.0);
    assert_eq!(LASSO_RADIUS, 4.0, "--r-lasso");
}

/// One text's ink, read from its outlines (the ink check): the run's advance
/// width and its ink's left and right edges, px from the pen's start.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Ink {
    /// The run's advance width (cosmic-text's `line_w`, what the canvas centres and aligns).
    pub advance: f32,
    /// The least `pen + outline x-min` over the glyphs.
    pub left: f64,
    /// The greatest `pen + outline x-max` over the glyphs.
    pub right: f64,
}

/// An outline's horizontal extent in font units: the curve's own, each quadratic (and cubic)
/// segment solved for its extremes — never the glyph's bounding-box record, which counts
/// off-curve points.
#[derive(Default)]
struct Extent {
    at: f64,
    span: Option<(f64, f64)>,
}

impl Extent {
    fn point(&mut self, x: f64) {
        self.span = Some(self.span.map_or((x, x), |(lo, hi)| (lo.min(x), hi.max(x))));
    }
}

impl iced::advanced::graphics::text::cosmic_text::skrifa::outline::OutlinePen for Extent {
    fn move_to(&mut self, x: f32, _y: f32) {
        self.at = f64::from(x);
        self.point(self.at);
    }

    fn line_to(&mut self, x: f32, _y: f32) {
        self.at = f64::from(x);
        self.point(self.at);
    }

    fn quad_to(&mut self, cx: f32, _cy: f32, x: f32, _y: f32) {
        let (p0, p1, p2) = (self.at, f64::from(cx), f64::from(x));
        // B'(t) = 0 at t = (p0 − p1) / (p0 − 2 p1 + p2).
        let d = p0 - 2.0 * p1 + p2;
        if d != 0.0 {
            let t = (p0 - p1) / d;
            if t > 0.0 && t < 1.0 {
                let u = 1.0 - t;
                self.point(u * u * p0 + 2.0 * u * t * p1 + t * t * p2);
            }
        }
        self.at = p2;
        self.point(p2);
    }

    fn curve_to(&mut self, c0: f32, _c0y: f32, c1: f32, _c1y: f32, x: f32, _y: f32) {
        let (p0, p1, p2, p3) = (self.at, f64::from(c0), f64::from(c1), f64::from(x));
        // B'(t) / 3 = a t² + b t + c.
        let (a, b, c) = (
            -p0 + 3.0 * p1 - 3.0 * p2 + p3,
            2.0 * (p0 - 2.0 * p1 + p2),
            p1 - p0,
        );
        let mut roots = [f64::NAN; 2];
        if a.abs() < 1e-12 {
            if b.abs() >= 1e-12 {
                roots[0] = -c / b;
            }
        } else {
            let disc = b * b - 4.0 * a * c;
            if disc >= 0.0 {
                let r = disc.sqrt();
                roots = [(-b + r) / (2.0 * a), (-b - r) / (2.0 * a)];
            }
        }
        for t in roots.into_iter().filter(|t| *t > 0.0 && *t < 1.0) {
            let u = 1.0 - t;
            let x = u * u * u * p0 + 3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t * p3;
            self.point(x);
        }
        self.at = p3;
        self.point(p3);
    }

    fn close(&mut self) {}
}

/// `text`'s [`Ink`] in `font` at `size`, laid out as the canvas lays it (iced's font system and
/// `to_shaping(Shaping::default(), …)`: Basic for these texts, glyphs on their advances), each
/// glyph's outline unhinted at its laid-out pen position (cosmic-text's `LayoutGlyph::x`, before
/// `physical()`'s quarter-pixel binning).
pub(crate) fn ink(text: &str, font: iced::Font, size: f32) -> Ink {
    use std::sync::PoisonError;

    use iced::advanced::graphics::text::cosmic_text::skrifa::instance::{LocationRef, Size};
    use iced::advanced::graphics::text::cosmic_text::skrifa::outline::DrawSettings;
    use iced::advanced::graphics::text::cosmic_text::skrifa::{FontRef, GlyphId, MetadataProvider};
    use iced::advanced::graphics::text::cosmic_text::{Buffer, Metrics};
    use iced::advanced::graphics::text::{font_system, to_attributes, to_shaping};
    use iced::widget::text::Shaping;

    load_fonts();
    // Collect under the write guard, assert after it drops (a panic while it is held would poison
    // the font system for every later text test).
    let (advance, glyphs) = {
        let mut system = font_system()
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let raw = system.raw();
        let mut buffer = Buffer::new(raw, Metrics::new(size, size));
        buffer.set_size(raw, None, None);
        let shaping = to_shaping(Shaping::default(), text);
        buffer.set_text(raw, text, &to_attributes(font), shaping, None);
        buffer.shape_until_scroll(raw, false);
        let mut advance = 0.0_f32;
        let mut glyphs: Vec<Option<Option<(f64, f64)>>> = Vec::new();
        for run in buffer.layout_runs() {
            advance = advance.max(run.line_w);
            for g in run.glyphs {
                let edges = raw.db().with_face_data(g.font_id, |data, index| {
                    let face = FontRef::from_index(data, index).ok()?;
                    let upem = face
                        .metrics(Size::unscaled(), LocationRef::default())
                        .units_per_em;
                    let outline = face
                        .outline_glyphs()
                        .get(GlyphId::new(u32::from(g.glyph_id)))?;
                    let mut pen = Extent::default();
                    let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
                    outline.draw(settings, &mut pen).ok()?;
                    let scale = f64::from(g.font_size) / f64::from(upem);
                    let x = f64::from(g.x + g.x_offset);
                    Some(pen.span.map(|(lo, hi)| (x + lo * scale, x + hi * scale)))
                });
                glyphs.push(edges.flatten());
            }
        }
        (advance, glyphs)
    };
    assert!(!glyphs.is_empty(), "{text:?}: no glyphs");
    let spans: Vec<(f64, f64)> = glyphs
        .into_iter()
        .filter_map(|g| g.unwrap_or_else(|| panic!("{text:?}: a glyph without an outline")))
        .collect();
    let left = spans.iter().map(|s| s.0).fold(f64::INFINITY, f64::min);
    let right = spans.iter().map(|s| s.1).fold(f64::NEG_INFINITY, f64::max);
    Ink {
        advance,
        left,
        right,
    }
}

/// The type sizes (B3a). Expected values typed from the token table: each role's
/// px size at its site (rows constants `<px> × 0.705`, so `text_size` returns the px exactly), the
/// face each site draws in, the 8 px floor met by the four smallest texts, and the
/// shape menu's rows provisional at 11.5 px (B3b). The old shape button's name (11.5 px,
/// provisional) is gone with that button; the shape and slope wells' text
/// and the knobs' value lines are `--fs-value`'s one constant.
#[test]
fn tokens_type_sizes() {
    use crate::bar::draw::{TEXT_FACE, TEXT_PX, WORDMARK_FACE, WORDMARK_ROWS};
    use crate::bar::layout::TEXT_ROWS;
    use crate::graph::draw::readout::STYLE as HOVER;
    use crate::graph::draw::scales::{
        CAP_HEIGHT_EM, DB_LABEL, FREQ_LABEL, GRAY_LABEL, RANGE_ASCENDER_PX, RANGE_TEXT, READOUT,
        text_size,
    };
    use crate::knob::widget::{LABEL_PX, MARKER_PX};
    use crate::menus::{shape, slope};
    use crate::panel::constants::{VALUE_TEXT_FACE, VALUE_TEXT_PX};
    use crate::panel::widget::{LABEL_ROWS, MARKER_ROWS};
    use crate::param_display::constants::CAP_ROWS;
    use crate::widgets::{drag_value, menu, tooltip};

    // The cap height: Nunito's 705 of 1000 units.
    assert_eq!(CAP_HEIGHT_EM, 0.705_f32, "cap height Nunito × 0.705");
    let (title, value, third) = (
        tooltip::line_type(0),
        tooltip::line_type(1),
        tooltip::line_type(2),
    );
    // (role, px at the site, the slice's px, the face the site draws in, the slice's face).
    let sizes = [
        (
            "wordmark",
            text_size(WORDMARK_ROWS),
            16.0,
            WORDMARK_FACE,
            FONT_MARK,
        ),
        ("bar text", text_size(TEXT_ROWS), 12.0, TEXT_FACE, FONT),
        ("bar text, measured", TEXT_PX, 12.0, TEXT_FACE, FONT),
        (
            "wells' text and value lines",
            VALUE_TEXT_PX,
            12.5,
            VALUE_TEXT_FACE,
            FONT_VALUE,
        ),
        (
            "knob labels, panel",
            text_size(LABEL_ROWS),
            10.5,
            FONT_SEMIBOLD,
            FONT_SEMIBOLD,
        ),
        (
            "knob labels, knob",
            LABEL_PX,
            10.5,
            FONT_SEMIBOLD,
            FONT_SEMIBOLD,
        ),
        (
            "knob markers, panel",
            text_size(MARKER_ROWS),
            10.5,
            FONT,
            FONT,
        ),
        ("knob markers, knob", MARKER_PX, 10.5, FONT, FONT),
        (
            "box values",
            PARAM_DISPLAY_TEXT_PX,
            11.5,
            PARAM_DISPLAY_FONT,
            FONT_VALUE,
        ),
        (
            "box fields' cap rows",
            text_size(CAP_ROWS),
            11.5,
            PARAM_DISPLAY_FONT,
            FONT_VALUE,
        ),
        (
            "frequency labels",
            FREQ_LABEL.size,
            11.5,
            FREQ_LABEL.font,
            FONT,
        ),
        (
            "frequency labels' rows",
            text_size(FREQ_LABEL.rows),
            11.5,
            FREQ_LABEL.font,
            FONT,
        ),
        ("gain labels", DB_LABEL.size, 11.5, DB_LABEL.font, FONT),
        (
            "gain labels' rows",
            text_size(DB_LABEL.rows),
            11.5,
            DB_LABEL.font,
            FONT,
        ),
        ("hover readout", HOVER.size, 11.5, HOVER.font, FONT_VALUE),
        (
            "analyzer scale",
            GRAY_LABEL.size,
            11.5,
            GRAY_LABEL.font,
            FONT_ANALYZER_SCALE,
        ),
        (
            "analyzer scale's rows",
            text_size(GRAY_LABEL.rows),
            11.5,
            GRAY_LABEL.font,
            FONT_ANALYZER_SCALE,
        ),
        (
            "meter readout",
            READOUT.size,
            11.5,
            READOUT.font,
            FONT_VALUE,
        ),
        (
            "meter readout's rows",
            text_size(READOUT.rows),
            11.5,
            READOUT.font,
            FONT_VALUE,
        ),
        (
            "range value",
            RANGE_TEXT.size,
            11.5,
            RANGE_TEXT.font,
            FONT_VALUE,
        ),
        (
            "range value's rows",
            text_size(RANGE_TEXT.rows),
            11.5,
            RANGE_TEXT.font,
            FONT_VALUE,
        ),
        (
            "range value's unit",
            RANGE_ASCENDER_PX,
            11.5,
            RANGE_TEXT.font,
            FONT_VALUE,
        ),
        ("tooltip title", title.1, 10.0, title.0, FONT_SEMIBOLD),
        ("tooltip value", value.1, 13.0, value.0, FONT_VALUE),
        ("tooltip third line", third.1, 13.0, third.0, FONT_VALUE),
        ("light menus", menu::TEXT_SIZE, 13.0, menu::TEXT_FONT, FONT),
        (
            "light menus' rows",
            text_size(menu::CAP_HEIGHT),
            13.0,
            menu::TEXT_FONT,
            FONT,
        ),
        (
            "shape menu's rows",
            text_size(shape::NAME_ROWS),
            11.5,
            FONT,
            FONT,
        ),
        (
            "slope menu's rows",
            text_size(slope::DIGIT_ROWS),
            13.0,
            FONT,
            FONT,
        ),
        (
            "typed-entry field",
            drag_value::VALUE_TEXT_SIZE,
            11.0,
            FONT,
            FONT,
        ),
    ];
    for (role, got, want, face, want_face) in sizes {
        assert_eq!(got, want, "{role}: px");
        assert_eq!(face, want_face, "{role}: face");
    }
    // The product's box fields: 11.5 × 0.705 rows (B3, the value fields' press rows).
    assert_eq!(CAP_ROWS, 8.1075, "the fields' cap rows");
    // The panel's band number and "Stereo" keep their 8 cap rows: 8 / 0.705 px (B3a p3, p4).
    assert!(
        (text_size(8.0) - 11.3475).abs() < 0.0005,
        "{}",
        text_size(8.0)
    );
    // The 8 px floor: size × 705 / 1000 for the four texts it names, 8.11 each.
    for (role, size) in [
        ("frequency and gain labels", FREQ_LABEL.size),
        ("analyzer scale", GRAY_LABEL.size),
        ("range value", RANGE_TEXT.size),
        ("meter readout", READOUT.size),
    ] {
        let cap = size * 705.0 / 1000.0;
        assert!(cap >= 8.0, "{role}: cap {cap}");
        assert!((cap - 8.11).abs() < 0.005, "{role}: cap {cap}");
    }
    // The provisional text sits below its token (B3b): the shape menu's rows under `--fs-menu` 13.
    assert!(text_size(shape::NAME_ROWS) < menu::TEXT_SIZE);
}

/// One row of B4: the text, its site's face and size, its plain width and, off a menu, its kerned
/// width.
type Width<'a> = (&'a str, (iced::Font, f32), f64, Option<f64>);

/// The type sizes, drawn widths: every B4 text measured as its site measures and draws
/// it (`bar::draw::advance` in the site's face at the site's size) within 0.5 px of the slice's
/// plain width; the light menus' own measure (`label_width`, kerned) and the other kerned rows
/// within 0.5 px of the kern column; the range value through `range_text`.
#[test]
fn tokens_drawn_widths() {
    use crate::bar::draw::{TEXT_FACE, TEXT_PX, WORDMARK_FACE, WORDMARK_ROWS, advance};
    use crate::graph::draw::scales::{
        FREQ_LABEL, GRAY_LABEL, RANGE_TEXT, READOUT, range_text, text_size,
    };
    use crate::graph::geometry::product_layout;
    use crate::graph::layout::DisplayRange;
    use crate::menus::shape;
    use crate::panel::constants::{VALUE_TEXT_FACE, VALUE_TEXT_PX};
    use crate::widgets::menu::{TEXT_FONT, TEXT_SIZE, label_width, label_width_in};

    load_fonts();
    let range = |r: DisplayRange| range_text(&product_layout(r));
    let (twelve, thirty) = (range(DisplayRange::Db12), range(DisplayRange::Db30));
    assert_eq!((twelve.as_str(), thirty.as_str()), ("12 dB", "30 dB"));
    let bar = (TEXT_FACE, TEXT_PX);
    let value = (PARAM_DISPLAY_FONT, PARAM_DISPLAY_TEXT_PX);
    let chip = (RANGE_TEXT.font, RANGE_TEXT.size);
    let readout = (READOUT.font, READOUT.size);
    let fs_value = (VALUE_TEXT_FACE, VALUE_TEXT_PX);
    let shape_row = (FONT, text_size(shape::NAME_ROWS));
    let menu = (TEXT_FONT, TEXT_SIZE);
    let mark = (WORDMARK_FACE, text_size(WORDMARK_ROWS));
    // (text, its site's face and size, plain px, kern px where the slice gives one off a menu).
    let rows: [Width<'_>; 24] = [
        ("Flat", bar, 22.06, None),
        ("1000.0 Hz", value, 55.37, Some(55.37)),
        ("3000.0 Hz", value, 55.37, Some(55.37)),
        ("800.00 Hz", value, 55.37, Some(55.37)),
        ("10.000 Hz", value, 55.37, Some(55.37)),
        ("28000 Hz", value, 52.31, None),
        (&twelve, chip, 32.14, Some(32.14)),
        (&thirty, chip, 32.14, Some(32.14)),
        ("-6.2", readout, 21.95, None),
        ("-INF", readout, 23.87, None),
        ("20k", (FREQ_LABEL.font, FREQ_LABEL.size), 20.09, None),
        ("-90", (GRAY_LABEL.font, GRAY_LABEL.size), 18.79, None),
        ("800.00 Hz", fs_value, 60.19, None),
        ("12 dB/oct", fs_value, 57.83, None),
        ("Even Tilt", shape_row, 47.73, None),
        ("High Shelf", shape_row, 57.28, None),
        ("Analyzer", bar, 50.05, None),
        ("?", bar, 5.57, None),
        ("Auto-expand range", menu, 119.18, None),
        ("Flip gain", menu, 52.59, None),
        ("Bypass all bands", menu, 103.40, None),
        ("High Shelf", menu, 64.75, None),
        ("96 dB/oct", menu, 59.07, None),
        ("SauceEQ", mark, 65.81, None),
    ];
    // The light menus' measure, kerned (Advanced shaping), at `--fs-menu`. "96 dB/oct": the
    // slice's kern column writes 58.32 (uharfbuzz 0.57.0); the product's shaper (cosmic-text 0.15,
    // the measure the menus are laid out with) applies no kerning to it and measures 59.10 — the
    // plain advance — which sizes the Slope submenu 103, not B5's 102 (the slice's known item 16;
    // reported as a question). Its drawn width is the plain row above (59.07).
    let menus = [
        ("Auto-expand range", 119.41),
        ("Flip gain", 53.10),
        ("Bypass all bands", 103.40),
        ("High Shelf", 64.61),
        ("96 dB/oct", 59.10),
    ];
    let mut wrong = Vec::new();
    for (text, (font, size), plain, kern) in rows {
        let drawn = f64::from(advance(text, font, size));
        println!("{text:?} at {size} px: drawn {drawn:.3}, plain {plain}");
        if (drawn - plain).abs() > 0.5 {
            wrong.push(format!(
                "{text:?} at {size} px: drawn {drawn:.3}, plain {plain}"
            ));
        }
        if let Some(kern) = kern {
            let kerned = f64::from(label_width_in(text, font, size));
            if (kerned - kern).abs() > 0.5 {
                wrong.push(format!(
                    "{text:?} at {size} px: kerned {kerned:.3}, kern {kern}"
                ));
            }
        }
    }
    for (text, kern) in menus {
        let got = f64::from(label_width(text));
        println!("{text:?}: the menus' measure {got:.3}, kern {kern}");
        if (got - kern).abs() > 0.5 {
            wrong.push(format!("{text:?}: label_width {got:.3}, kern {kern}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The token map: every token whose element is built on main names its constant, and the
/// constant holds the token's value in each mode. Constants are referenced by name (a missing one
/// fails to compile). Values are typed from the token tables: colours (L / D), type, radii,
/// strokes, opacities (L / D) and sizes; a size has one value in both modes. A palette field is
/// the constant of a mode; a bare dark constant beside it holds the dark column.
///
/// Omitted, with the element that adds the row when it is built:
/// `--mt-warn`, `--mt-warn-text` (the meter's warning); `--out-dial-arc`,
/// `--out-dial-hover`, `--sz-out-*`, `--sz-out-dial-text-x` (the output drawer);
/// `--sz-drawer-label-y`, `--sz-vc-*`, `--sz-slider-*`, `--sz-anlz-*` (inside
/// the drawers); the other `--sz-hint-*` (the help hint's own wrap and column; its block's
/// radii, insets and badge are the failure message's rows);
/// `--sz-about-*` (the about box); `--sz-pick-*`, `--sz-pick-off` (the
/// creation-shape picker's slice); the `--c-anlz-twotone-*`, `--c-anlz-prism-*`,
/// `--c-anlz-heat-*`, `--f-anlz-prism-*` and `--db-anlz-heat-*` rows are
/// `tokens_style_constants`'. The `--bc-*` roles other than `--bc-bg` and `--bc-ink-dim` hold no
/// constant of their own (each resolves to a row below).
#[test]
fn every_token_has_its_constant() {
    use crate::bar::layout::{BLOCK_ROWS, Content, ITEMS, Icon, LIGHT_DARK_MARK};
    use crate::graph::draw::{curves, lasso, nodes, scales};
    use crate::graph::layout::constants as layout;
    use crate::panel::constants as panel;
    use crate::regions::{PanelPlace, Regions};
    use crate::widgets::{text_entry as entry, tooltip};
    const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
        Color::from_rgba8(r, g, b, a)
    }
    // Every row is checked; the ones that differ are listed together at the end.
    let mut differ: Vec<String> = Vec::new();
    let mut check = |same: bool, row: String| {
        if !same {
            differ.push(row);
        }
    };
    type Field = fn(&Palette) -> Color;
    macro_rules! colours {
        ($($token:literal $field:expr, $konst:expr => $l:expr, $d:expr;)*) => {
            [$(($token, $field as Field, $konst as Option<Color>, $l, $d),)*]
        };
    }
    // (token, the palette field, the dark constant, L, D) — colours and band colours.
    let colours = colours! {
        "--c-plot" |p| p.display_bg_mid, Some(DISPLAY_BG_MID) => hex(0xFFFFFF), hex(0x0B0B0B);
        "--c-dot-knockout" |p| p.display_bg_mid, None => hex(0xFFFFFF), hex(0x0B0B0B);
        "--band-n-on" |p| p.display_bg_mid, Some(DOT_TEXT) => hex(0xFFFFFF), hex(0x0B0B0B);
        "--c-bar" |p| p.bar_bg, Some(BAR_BG) => hex(0xF4F1F7), hex(0x131313);
        "--c-drawer" |p| p.hoverpanel_fill, Some(DRAWER) => hex(0xDFD9E7), hex(0x252525);
        "--c-chip" |p| p.bar_chip, Some(BAR_CHIP) => hex(0xE8E3EE), hex(0x1F1F1F);
        "--c-chip-hover" |p| p.chip_hover, Some(CHIP_HOVER) => hex(0xDDD6E6), hex(0x2A2A2A);
        "--mn-open" |p| p.chip_hover, Some(MENU_OPEN) => hex(0xDDD6E6), hex(0x2A2A2A);
        "--c-chip-press" |p| p.bar_item_open_fill, Some(BAR_ITEM_OPEN_FILL)
            => hex(0xD2CADD), hex(0x353535);
        "--c-chip-on" |p| p.bar_chip_on, Some(BAR_CHIP_ON) => hex(0x1D1524), hex(0xF2F2F2);
        "--c-chip-on-text" |p| p.bar_chip_on_text, Some(BAR_CHIP_ON_TEXT)
            => hex(0xFFFFFF), hex(0x0B0B0B);
        // `--bc-bg` = `--c-drawer` L, `--c-surface` D; the token map maps `--c-surface` → `PANEL_BG`
        // (dark) — its light `#FFFFFF` is drawn by no built element's field.
        "--bc-bg" |p| p.panel_bg, Some(PANEL_BG) => hex(0xDFD9E7), hex(0x151515);
        "--c-well" |p| p.well, Some(WELL) => hex(0xFFFFFF), hex(0x0B0B0B);
        "--c-ink" |p| p.ink, Some(INK) => hex(0x1D1524), hex(0xF2F2F2);
        // The token map names `NODE_SELECTED_RING`; the built dot draws its ring in `ink`
        // `graph::draw::nodes`), the old constant is the spike view's.
        "--c-ring" |p| p.ink, Some(INK) => hex(0x1D1524), hex(0xF2F2F2);
        "--c-ink-2" |p| p.ink_2, Some(INK_2) => hex(0x5D5469), hex(0xB1B1B1);
        "--c-ink-3" |p| p.ink_3, Some(INK_3) => hex(0x7F768A), hex(0x727272);
        "--bc-ink-dim" |p| p.panel_ink_dim, Some(PANEL_INK_DIM) => hex(0x7F768A), hex(0x797979);
        "--c-dot-ink-dim" |p| p.dot_ink_dim, Some(DOT_INK_DIM) => hex(0x584F64), hex(0xF2F2F2);
        "--c-anlz-label" |p| p.scale_gray, Some(SCALE_GRAY) => hex(0x655A77), hex(0x969696);
        "--c-brand" |p| p.brand, Some(BRAND) => hex(0xE0107A), hex(0xFF5CAA);
        "--c-lasso" lasso::colour, None => hex(0xE0107A), hex(0xFF5CAA);
        "--mn-hover" |p| p.menu_highlight, Some(MENU_HIGHLIGHT) => hex(0xE0107A), hex(0xFF5CAA);
        "--c-brand-hover" |p| p.brand_hover, Some(BRAND_HOVER) => hex(0xC5116E), hex(0xD84F91);
        "--c-brand-press" |p| p.brand_press, Some(BRAND_PRESS) => hex(0xAD1164), hex(0xB7447B);
        "--c-brand-on" |p| p.brand_on, Some(BRAND_ON) => hex(0xFFFFFF), hex(0x0B0B0B);
        "--mn-hover-text" |p| p.menu_highlight_text, Some(MENU_HIGHLIGHT_TEXT)
            => hex(0xFFFFFF), hex(0x0B0B0B);
        "--c-caret" |p| p.entry_caret, Some(ENTRY_CARET) => hex(0xE0107A), hex(0xFF5CAA);
        "--c-text-select" |p| p.entry_selection, Some(entry::ENTRY_SELECTION)
            => rgba(224, 16, 122, 0.22), rgba(255, 92, 170, 0.34);
        "--c-grid-minor" |p| p.grid_minor, Some(GRID_MINOR) => hex(0xF0EDF3), hex(0x141414);
        "--c-grid-major" |p| p.grid_decade, Some(GRID_DECADE) => hex(0xE3DEE9), hex(0x1E1E1E);
        "--c-grid-near" |p| p.grid_near, Some(GRID_NEAR) => hex(0xD3CCDC), hex(0x2E2E2E);
        "--c-grid-zero" |p| p.grid_zero_db, Some(GRID_ZERO_DB) => hex(0xCCC4D6), hex(0x353535);
        "--c-dial-track" |p| p.knob_track, Some(KNOB_TRACK) => hex(0xE3DEE9), hex(0x272727);
        "--c-anlz-pre-line" |p| p.analyzer_pre_line, Some(ANALYZER_PRE_LINE)
            => hex(0x8B819C), hex(0x686868);
        "--c-anlz-post-fill" |p| p.analyzer_fill, Some(ANALYZER_FILL)
            => hex(0xF3F0F7), hex(0x131313);
        "--c-anlz-post-line" |p| p.analyzer_post_line, Some(ANALYZER_POST_LINE)
            => hex(0x6F6482), hex(0x949494);
        "--c-tip" |p| p.tooltip_bg_bottom, Some(TOOLTIP_BG_BOTTOM) => hex(0x1D1524), hex(0xF2F2F2);
        "--c-tip-text" |p| p.tooltip_text, Some(TOOLTIP_TEXT) => hex(0xFFFFFF), hex(0x0B0B0B);
        "--c-tip-text-2" |p| p.tooltip_title, Some(TOOLTIP_TITLE) => hex(0xCFC6DA), hex(0x5B5B5B);
        "--c-meter-track" |p| p.meter_track, Some(METER_TRACK) => hex(0xECE7F1), hex(0x1B1B1B);
        "--c-meter-lit" |p| p.meter_bar, Some(METER_BAR) => hex(0xE0107A), hex(0xE0107A);
        "--c-meter-hold" |p| p.meter_hold, Some(METER_HOLD) => hex(0x1D1524), hex(0xF2F2F2);
        "--c-meter-over" |p| p.meter_clip, Some(METER_CLIP) => hex(0xC42B3A), hex(0xFF5C64);
        // The failure message's roles that borrow a value (`= --c-meter-over`, `= --c-plot`).
        "--c-fail" Palette::fail, Some(FAIL) => hex(0xC42B3A), hex(0xFF5C64);
        "--c-fail-on" Palette::fail_on, Some(FAIL_ON) => hex(0xFFFFFF), hex(0x0B0B0B);
        "--c-on-neutral-overlay / --c-on-pop-overlay" |p| p.panel_step_fill, Some(PANEL_STEP_FILL)
            => rgba(29, 21, 36, 0.07), rgba(11, 11, 11, 0.16);
        "--mn-block" |p| p.menu_bg, Some(MENU_BG) => hex(0xDFD9E7), hex(0x252525);
        "--mn-edge" |p| p.menu_border, Some(MENU_BORDER) => hex(0xBDB3CA), hex(0x3E3E3E);
        "--band-pop-text" |p| p.band_pop_text, Some(BAND_POP_TEXT) => hex(0x1D1524), hex(0x0B0B0B);
        "--band-multi-pop" |p| p.band_multi_pop, Some(BAND_MULTI_POP)
            => hex(0xC9C1D4), hex(0x6D6D6D);
    };
    for (token, field, konst, light, dark) in colours {
        check(bits(field(&LIGHT)) == bits(light), format!("{token} light"));
        check(bits(field(&DARK)) == bits(dark), format!("{token} dark"));
        if let Some(konst) = konst {
            check(bits(konst) == bits(dark), format!("{token}'s constant"));
        }
    }
    // `--band-n-line` → `BAND_HUES[n − 1]`, `--band-n-pop` → `BAND_POPS[n − 1]`.
    let lines_light = [
        0x2F5BD8, 0xB84A00, 0x127A40, 0x7A3CE0, 0x8A6300, 0x00748A, 0xC42B3A, 0x4C7800,
    ];
    let pops = [
        0x5B8CFF, 0xFF8A3D, 0x2FD27A, 0xB07CFF, 0xFFD23F, 0x2BD5E6, 0xFF5C64, 0xB6EE3C,
    ];
    for n in 0..8 {
        let token = format!("--band-{}", n + 1);
        check(
            bits(LIGHT.band_hues[n]) == bits(hex(lines_light[n])),
            format!("{token}-line L"),
        );
        check(
            bits(DARK.band_hues[n]) == bits(hex(pops[n])),
            format!("{token}-line D"),
        );
        check(
            bits(BAND_HUES[n]) == bits(hex(pops[n])),
            format!("{token}-line's constant"),
        );
        for p in [&LIGHT, &DARK] {
            check(
                bits(p.band_pops[n]) == bits(hex(pops[n])),
                format!("{token}-pop"),
            );
        }
        check(
            bits(BAND_POPS[n]) == bits(hex(pops[n])),
            format!("{token}-pop's constant"),
        );
    }

    // (token, the palette field or `None` for one value in both modes, the dark constant, L, D)
    // — the opacities.
    type Op = Option<fn(&Palette) -> f32>;
    macro_rules! opacities {
        ($($token:literal $field:expr, $konst:expr => $l:literal, $d:literal;)*) => {
            [$(($token, $field, $konst, $l, $d),)*]
        };
    }
    let opacities: [(&str, Op, f32, f32, f32); 16] = opacities! {
        "--op-fill-selected" Some(|p| p.fill_selected), FILL_SELECTED => 0.34, 0.28;
        "--op-fill-hover" Some(|p| p.fill_hover), FILL_HOVER => 0.18, 0.15;
        "--op-fill-bypassed" Some(|p| p.fill_bypassed), FILL_BYPASSED => 0.10, 0.09;
        "--op-fill-sum" Some(|p| p.fill_sum), FILL_SUM => 0.07, 0.10;
        "--op-plate" Some(|p| p.plate_alpha), PLATE_ALPHA => 0.54, 0.40;
        "--op-plate-idle" None, PLATE_IDLE_ALPHA => 0.22, 0.22;
        "--op-curve-idle" Some(|p| p.band_curve_alpha), BAND_CURVE_ALPHA => 0.80, 0.80;
        "--op-stem" Some(|p| p.node_stem_alpha), NODE_STEM_ALPHA => 0.75, 0.63;
        "--op-dim" None, DIM => 0.38, 0.38;
        "--op-dim-text" Some(|p| p.dim_text_alpha), DIM_TEXT_ALPHA => 0.74, 0.60;
        "--op-well-hover" Some(|p| p.well_hover), WELL_HOVER => 0.22, 0.18;
        "--op-well-press" Some(|p| p.well_press), WELL_PRESS => 0.40, 0.32;
        "--op-dot-bypassed" Some(|p| p.dot_bypassed_alpha), DOT_BYPASSED_ALPHA => 0.14, 0.16;
        "--op-dot-ko" Some(|p| p.dot_ko_alpha), DOT_KO_ALPHA => 0.285, 0.52;
        "--op-lasso-fill" Some(|p| p.lasso_fill_op), LASSO_FILL_OP => 0.10, 0.14;
        "--op-solo-veil" Some(|p| p.solo_veil), SOLO_VEIL => 0.72, 0.70;
    };
    for (token, field, konst, light, dark) in opacities {
        if let Some(field) = field {
            check(
                field(&LIGHT).to_bits() == light.to_bits(),
                format!("{token} light"),
            );
            check(
                field(&DARK).to_bits() == dark.to_bits(),
                format!("{token} dark"),
            );
        }
        check(
            konst.to_bits() == dark.to_bits(),
            format!("{token}'s constant"),
        );
    }

    // (token, the constant as built, the token's value) — type, radii, strokes, sizes; one value in
    // both modes. A rectangle's row reads its width and height at 1187 × 712 (rev4 §2.1).
    let ld = ITEMS
        .iter()
        .find(|i| i.content == Content::Icon(Icon::LightDark));
    let ld = ld.expect("the light / dark row").block;
    let grip = Regions::PRODUCT.corners[0];
    let PanelPlace::Drawers {
        analyzer, output, ..
    } = Regions::PRODUCT.panels
    else {
        panic!("the product's drawers");
    };
    let tracks = Regions::PRODUCT.sides.track_x;
    let rows = |r: f32| f64::from(r) / f64::from(scales::CAP_HEIGHT_EM);
    let radius = |r: f32| r * KNOB_DISC_DIAMETER / 2.0;
    macro_rules! sizes {
        ($($token:literal $got:expr => $want:literal;)*) => {
            [$(($token, wide($got), $want),)*]
        };
    }
    fn wide(v: impl Into<f64>) -> f64 {
        v.into()
    }
    let sizes: &[(&str, f64, f64)] = &sizes! {
        // Type (px; a `_ROWS` constant is the size's cap height).
        "--fs-bar" rows(crate::bar::layout::TEXT_ROWS) => 12.0;
        "--fs-value" panel::VALUE_TEXT_PX => 12.5;
        "--fs-label" rows(crate::panel::widget::LABEL_ROWS) => 10.5;
        "--fs-label (knob)" crate::knob::widget::LABEL_PX => 10.5;
        "--fs-box" PARAM_DISPLAY_TEXT_PX => 11.5;
        "--fs-hint" HINT_TEXT_PX => 10.0;
        "--fs-scale (freq)" rows(scales::FREQ_LABEL_ROWS) => 11.5;
        "--fs-scale (dB)" rows(scales::DB_LABEL_ROWS) => 11.5;
        "--fs-anlz-scale" rows(scales::GRAY_LABEL_ROWS) => 11.5;
        "--fs-readout" scales::READOUT_TEXT_PX => 11.5;
        "--fs-chip" scales::RANGE_TEXT_PX => 11.5;
        "--fs-dot" DOT_NUMBER_PX => 10.0;
        "--fs-dot-selected" DOT_NUMBER_SELECTED_PX => 12.0;
        "--fs-number" panel::NUMBER_TEXT_PX => 28.0;
        "--fs-tip-title" tooltip::TITLE_SIZE => 10.0;
        "--fs-tip-value" tooltip::VALUE_SIZE => 13.0;
        "--fs-menu" crate::widgets::menu::TEXT_SIZE => 13.0;
        "--fs-help" crate::bar::draw::HELP_GLYPH => 14.0;
        // Radii.
        "--r-panel" crate::chrome::constants::BLOCK_RADIUS => 18.0;
        "--r-id" panel::NUMBER_BLOCK_RADIUS => 12.0;
        "--r-btn" panel::WELL_RADIUS => 8.0;
        "--r-step" panel::STEP_RADIUS => 6.0;
        "--r-chip" crate::bar::draw::BLOCK_RADIUS => 7.0;
        "--r-chip (open)" BAR_ITEM_OPEN_RADIUS => 7.0;
        "--r-chip (range)" scales::RANGE_BUTTON_RADIUS => 7.0;
        "--r-box" crate::param_display::constants::CORNER_RADIUS => 12.0;
        "--r-box (drawer)" crate::hoverpanel::constants::PANEL_RADIUS => 12.0;
        "--r-box-btn" crate::param_display::constants::CELL_CORNER_RADIUS => 5.0;
        "--r-box-btn (field)" entry::BOX_FIELD_R => 5.0;
        "--r-dot" DOT_RADIUS => 6.0;
        "--r-dot-selected" DOT_SELECTED_RADIUS => 6.0;
        "--r-plate" PLATE_RADIUS => 10.0;
        "--r-meter" scales::METER_BAR_RADIUS => 4.0;
        "--r-groove" scales::METER_GROOVE_RADIUS => 6.0;
        "--r-label" scales::LABEL_BLOCK_RADIUS => 4.0;
        "--r-meter-mark" scales::METER_CLIP_RADIUS => 1.5;
        "--r-field" entry::FIELD_R => 7.0;
        "--r-tip" tooltip::RADIUS => 9.0;
        "--r-lasso" LASSO_RADIUS => 4.0;
        "--r-cmark" CMARK_RADIUS => 4.0;
        "--r-caret" entry::CARET_R => 1.0;
        "--r-select" entry::SELECT_R => 2.0;
        "--r-hint" HINT_RADIUS => 12.0;
        "--r-hint-badge" HINT_BADGE_RADIUS => 5.0;
        // Strokes.
        "--sw-sum" curves::COMPOSITE_PX => 3.0;
        "--sw-band" curves::BAND_PX => 1.5;
        "--sw-band-selected" curves::BAND_SELECTED_PX => 2.0;
        "--sw-stem" nodes::STEM_PX => 2.0;
        "--sw-grid" GRID_PX => 1.0;
        "--sw-anlz-pre" ANALYZER_PRE_LINE_PX => 1.0;
        "--sw-anlz-post" ANALYZER_POST_LINE_PX => 1.5;
        "--sw-sun-ray" crate::glyphs::SUN_RAY => 1.4;
        "--sw-caret" entry::CARET_W => 2.0;
        "--sw-lasso" LASSO_EDGE_PX => 1.5;
        "--sw-ring" DOT_RING_WIDTH => 1.5;
        "--sw-ring-held" DOT_RING_HELD_WIDTH => 1.0;
        "--sw-dial-ring" radius(KNOB_ARC_WIDTH_R) => 6.0;
        "--sw-mn-edge" MENU_EDGE_W => 1.5;
        "--sw-solo-edge" SOLO_EDGE_PX => 2.0;
        "--dash-preview (on)" PREVIEW_DASH[0] => 6.0;
        "--dash-preview (off)" PREVIEW_DASH[1] => 5.0;
        // Sizes.
        "--sz-bar-h" crate::chrome::constants::BAR_HEIGHT => 25.0;
        // The hint's block as the failure message builds it.
        "--sz-hint-pad-y" HINT_PAD_Y => 5.0;
        "--sz-hint-pad-x" HINT_PAD_X => 10.0;
        "--sz-hint-in" HINT_TEXT_IN => 31.0;
        "--sz-hint-badge" HINT_BADGE => 16.0;
        "--sz-hint-badge-x" HINT_BADGE_X => 8.0;
        "--sz-hint-badge-y" HINT_BADGE_Y => 4.5;
        "--sz-msg-mark-w" MSG_MARK.0 => 8.0;
        "--sz-msg-mark-h" MSG_MARK.1 => 2.0;
        "--sz-msg-off" MSG_OFF => 4.0;
        // The delete confirm's (the preset-edit design, "New tokens").
        "--sz-ask-name-w" ASK_NAME_W => 150.0;
        "--sz-ask-btn-pad" ASK_BTN_PAD => 8.0;
        "--sz-ask-gap-text" ASK_GAP_TEXT => 10.0;
        "--sz-ask-gap" ASK_GAP => 4.0;
        "--sz-item-y" BLOCK_ROWS.0 => 3.0;
        "--sz-item-h" BLOCK_ROWS.1 - BLOCK_ROWS.0 + 1.0 => 19.0;
        "--sz-ld-x" ld.x => 96.0;
        "--sz-ld-w" ld.width => 24.0;
        "--sz-corner-mark" LIGHT_DARK_MARK => 12.0;
        "--sz-range-w" layout::RANGE_BUTTON_SIZE.0 => 45.0;
        "--sz-range-h" layout::RANGE_BUTTON_SIZE.1 => 20.0;
        "--sz-grip-w" grip.width => 21.0;
        "--sz-grip-h" grip.height => 22.0;
        "--sz-drawer-anlz-w" analyzer.0 => 236.0;
        "--sz-drawer-anlz-h" analyzer.1 => 166.0;
        "--sz-drawer-out-w" output.0 => 137.0;
        "--sz-drawer-out-h" output.1 => 181.0;
        "--sz-dot" DOT_SIZE => 16.0;
        "--sz-dot-ko" DOT_KO_REACH => 1.5;
        "--sz-dot-selected" DOT_SELECTED_SIZE => 15.0;
        "--sz-cmark-w" CMARK_SIZE.0 => 28.0;
        "--sz-cmark-h" CMARK_SIZE.1 => 18.0;
        "--sz-plate" PLATE_SIZE => 20.0;
        "--sz-panel-w" crate::chrome::constants::BLOCK_SIZE.0 => 441.0;
        "--sz-panel-h" crate::chrome::constants::BLOCK_SIZE.1 => 126.0;
        "--sz-panel-pad" panel::NUMBER_BLOCK[0] => 8.0;
        "--sz-id-w" panel::NUMBER_BLOCK[2] => 46.0;
        "--sz-id-h" panel::NUMBER_BLOCK[3] => 110.0;
        "--sz-id-num-top" panel::NUMBER_TEXT_TOP => 16.0;
        "--sz-step-w" panel::STEP_SIZE.0 => 18.0;
        "--sz-step-h" panel::STEP_SIZE.1 => 22.0;
        "--sz-step-x" panel::STEP_X => 3.0;
        "--sz-step-gap" panel::STEP_GAP => 4.0;
        "--sz-step-y" panel::STEP_Y => 82.0;
        "--sz-multi-mark-w" panel::MULTI_MARK.0 => 30.0;
        "--sz-multi-mark-h" panel::MULTI_MARK.1 => 26.0;
        "--sz-multi-mark-y" panel::MULTI_MARK_Y => 17.0;
        "--sz-btn" panel::WELL_SIZE => 26.0;
        "--sz-panel-x-shape" panel::WELL_SHAPE[0] => 92.0;
        "--sz-shape-w" panel::WELL_SHAPE[2] => 125.0;
        "--sz-slope-w" panel::WELL_SLOPE[2] => 80.0;
        "--sz-btn-pad" panel::SHAPE_MARK_DX => 8.0;
        "--sz-btn-gap" panel::SHAPE_NAME_DX - panel::SHAPE_MARK_DX - panel::SHAPE_MARK.0 => 6.0;
        "--sz-btn-pad-r" panel::SHAPE_CHEVRON_PAD_R => 4.0;
        "--sz-shape-mark-w" panel::SHAPE_MARK.0 => 20.0;
        "--sz-shape-mark-h" panel::SHAPE_MARK.1 => 12.0;
        "--sz-cell-w" crate::panel::placement::KNOB_DX => 124.0;
        "--sz-dial" KNOB_DISC_DIAMETER => 50.0;
        "--sz-dial-ring-r" radius(KNOB_ARC_RADIUS_R) => 19.0;
        "--sz-dial-marker" KNOB_DEFAULT_DOT_PX => 1.8;
        "--sz-dial-marker-at" radius(KNOB_DEFAULT_DOT_AT_R) => 23.6;
        "--sz-dial-head" KNOB_HEAD_PX => 4.5;
        "--ang-dial-start" crate::knob::constants::SWEEP_START_DEG => -140.0;
        "--ang-dial-sweep" crate::knob::constants::SWEEP_END_DEG + 140.0 => 280.0;
        "--sz-meter-hold" layout::METER_HOLD_ROWS => 3.0;
        "--sz-meter-w" layout::METER_GROOVE_WIDTH => 21.0;
        "--sz-meter-pad" layout::METER_GROOVE_PAD => 2.0;
        "--sz-meter-track" layout::METER_TRACK_WIDTH => 8.0;
        "--sz-meter-gap" tracks[1] - tracks[0] - layout::METER_TRACK_WIDTH => 1.0;
        "--sz-meter-readout-w" layout::METER_READOUT_BLOCK_W => 30.0;
        "--sz-meter-readout-h" layout::METER_READOUT_BLOCK_H => 15.0;
        "--sz-tip-w" tooltip::WIDTH => 92.0;
        "--sz-tip-h" tooltip::HEIGHT => 34.0;
        "--sz-tip-pad" tooltip::TITLE_TOP => 5.0;
        "--sz-tip-gap" tooltip::LINE_GAP => 3.0;
        "--sz-tip-off" tooltip::OFFSET => 8.0;
        "--sz-field-pad" entry::FIELD_PAD => 6.0;
        "--sz-caret-h" entry::CARET_H => 14.0;
        "--sz-caret-gap" entry::CARET_GAP => 1.5;
        "--sz-box-field-h" entry::BOX_FIELD_H => 17.0;
        "--sz-box-field-pad" entry::BOX_FIELD_PAD => 4.0;
        "--sz-box-caret-h" entry::BOX_CARET_H => 12.0;
        "--sz-name-field-pad" entry::NAME_FIELD_PAD => 8.0;
    };
    for &(token, got, want) in sizes {
        check(
            (got - want).abs() < 1e-4,
            format!("{token}: {got} vs {want}"),
        );
    }
    assert!(differ.is_empty(), "rows that differ: {differ:#?}");
}
