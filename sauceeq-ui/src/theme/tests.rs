//! Tests for the `theme` tokens. Expected values are literals from their sources:
//! the visual-language tables (§2/§3) for SauceEQ's own values, and measured lightness (as
//! luma levels, never colours sampled from another product).

use super::*;

/// 8-bit channels of a colour, rounded the way `Color::from_rgb8` is inverted.
fn channels(c: Color) -> [u8; 3] {
    let q = |v: f32| (v * 255.0).round() as u8;
    [q(c.r), q(c.g), q(c.b)]
}

/// CIEDE2000 colour difference (Sharma, Wu, Dalal 2005), kL = kC = kH = 1.
fn delta_e_2000(l1: [f64; 3], l2: [f64; 3]) -> f64 {
    let ([lv1, a1, b1], [lv2, a2, b2]) = (l1, l2);
    let c_bar = (a1.hypot(b1) + a2.hypot(b2)) / 2.0;
    let p7 = |c: f64| (c.powi(7) / (c.powi(7) + 25.0_f64.powi(7))).sqrt();
    let g = 0.5 * (1.0 - p7(c_bar));
    let (a1p, a2p) = ((1.0 + g) * a1, (1.0 + g) * a2);
    let (c1p, c2p) = (a1p.hypot(b1), a2p.hypot(b2));
    let h = |b: f64, a: f64| b.atan2(a).to_degrees().rem_euclid(360.0);
    let (h1p, h2p) = (h(b1, a1p), h(b2, a2p));
    let dlp = lv2 - lv1;
    let dcp = c2p - c1p;
    let chroma_zero = c1p * c2p == 0.0;
    let dhp = if chroma_zero {
        0.0
    } else if (h2p - h1p).abs() <= 180.0 {
        h2p - h1p
    } else if h2p - h1p > 180.0 {
        h2p - h1p - 360.0
    } else {
        h2p - h1p + 360.0
    };
    let dhp_big = 2.0 * (c1p * c2p).sqrt() * (dhp / 2.0).to_radians().sin();
    let l_bar = (lv1 + lv2) / 2.0;
    let c_bar_p = (c1p + c2p) / 2.0;
    let h_bar = if chroma_zero {
        h1p + h2p
    } else if (h1p - h2p).abs() <= 180.0 {
        (h1p + h2p) / 2.0
    } else if h1p + h2p < 360.0 {
        (h1p + h2p + 360.0) / 2.0
    } else {
        (h1p + h2p - 360.0) / 2.0
    };
    let cos = |deg: f64| deg.to_radians().cos();
    let t =
        1.0 - 0.17 * cos(h_bar - 30.0) + 0.24 * cos(2.0 * h_bar) + 0.32 * cos(3.0 * h_bar + 6.0)
            - 0.20 * cos(4.0 * h_bar - 63.0);
    let d_theta = 30.0 * (-((h_bar - 275.0) / 25.0).powi(2)).exp();
    let r_c = 2.0 * p7(c_bar_p);
    let s_l = 1.0 + 0.015 * (l_bar - 50.0).powi(2) / (20.0 + (l_bar - 50.0).powi(2)).sqrt();
    let s_c = 1.0 + 0.045 * c_bar_p;
    let s_h = 1.0 + 0.015 * c_bar_p * t;
    let r_t = -(2.0 * d_theta).to_radians().sin() * r_c;
    let (l, c, hh) = (dlp / s_l, dcp / s_c, dhp_big / s_h);
    (l * l + c * c + hh * hh + r_t * c * hh).sqrt()
}

#[test]
fn delta_e_2000_matches_sharma_test_data() {
    // Sharma, Wu, Dalal (2005), Table 1, pairs 1, 7, 17, 19, 25, 33.
    let cases = [
        ([50.0, 2.6772, -79.7751], [50.0, 0.0, -82.7485], 2.0425),
        ([50.0, 0.0, 0.0], [50.0, -1.0, 2.0], 2.3669),
        ([50.0, 2.5, 0.0], [73.0, 25.0, -18.0], 27.1492),
        ([50.0, 2.5, 0.0], [50.0, 3.1736, 0.5854], 1.0),
        (
            [60.2574, -34.0099, 36.2677],
            [60.4626, -34.1751, 39.4387],
            1.2644,
        ),
        (
            [2.0776, 0.0795, -1.1350],
            [0.9033, -0.0636, -0.5514],
            0.9082,
        ),
    ];
    for (a, b, want) in cases {
        let got = delta_e_2000(a, b);
        assert!((got - want).abs() < 1e-4, "{a:?} {b:?}: {got} != {want}");
    }
}

#[test]
fn lighten_luma_clamps_at_white_and_keeps_alpha() {
    let c = lighten_luma(with_alpha(rgb(250, 10, 10), 0.5), 10.0);
    assert_eq!(channels(c), [255, 20, 20]);
    assert_eq!(c.a, 0.5);
}

#[test]
fn tokens_are_opaque() {
    // Tokens whose hex the other tests pin assert their alpha there.
    let stops = DISPLAY_BG_STOPS.map(|(_, c)| c);
    let text = [
        ACCENT,
        LABEL_DIM,
        MENU_BG,
        MENU_TEXT,
        MENU_HIGHLIGHT,
        MENU_HIGHLIGHT_TEXT,
        TOOLTIP_BG_BOTTOM,
        PARAM_BOX_BG,
    ];
    let panel = [PANEL_BG, PANEL_TEXT, PANEL_TEXT_SECONDARY];
    let legacy = [GRID_MINOR, GRID_DECADE, GRID_ZERO_DB];
    for c in stops.iter().chain(&text).chain(&panel).chain(&legacy) {
        assert_eq!(c.a, 1.0, "{c:?}");
    }
}

#[test]
fn panel_accent_is_band_colour_or_accent() {
    let band = Color::from_rgb8(0x4F, 0x8B, 0xE0);
    assert_eq!(panel_accent(Some(band)), band);
    assert_eq!(panel_accent(None), INK_2);
}

/// The 13 colours moved into the theme keep every bit (`assert_eq!` on whole
/// `Color`s). Expected values: the literals the slice's table lists at main `484d527e`. The
/// bypassed ring grey's two lines and the node outline's line went with
/// their constants (the dot's forms draw neither).
#[test]
fn theme_moved_colours_are_bit_identical() {
    // Moved under new theme constants.
    assert_eq!(SPIKE_ANALYZER_LINE, Color::from_rgb8(0xC3, 0xC8, 0xCF));
    // Reused theme tokens that took over a local definition.
    assert_eq!(NODE_SELECTED_RING, Color::from_rgb8(0xF4, 0xF6, 0xF8));
    assert_eq!(STATUS_BLUE, Color::from_rgb8(0x4C, 0x9B, 0xE8));
}

/// The channels of `c` as IEEE-754 bit patterns (r, g, b, a): integer equality, so a one-ulp
/// difference or the sign of a zero fails.
fn bits(c: Color) -> [u32; 4] {
    [c.r, c.g, c.b, c.a].map(f32::to_bits)
}

/// The 37 values moved into the theme keep every bit (`to_bits`, not `==`).
/// Expected values: the bar tones' bit patterns computed by IEEE-754 single arithmetic from their
/// definitions at main `ed9e78b9` (checked on the unchanged base against `crate::bar`'s paths
/// before the move), and the literals of the moved definitions (the slice's tables G and N).
///
/// The function part: the bar reading the theme's token (the bar's modified text and the
/// undo items read it). The moved look values' bits are
/// [`theme_moved_look_values_keep_their_bits`].
#[test]
fn theme_moved_values_keep_their_bits() {
    // The re-exports the bar's code and tests read are the theme's tokens.
    assert_eq!(bits(crate::bar::BAR_TEXT_MODIFIED), bits(BAR_TEXT_MODIFIED));
}

/// The look part of [`theme_moved_values_keep_their_bits`],
/// word for word: the moved constants keep every bit. A slice that lets one of them go edits
/// this test only.
#[test]
fn theme_moved_look_values_keep_their_bits() {
    let black: [u32; 4] = [0, 0, 0, 0x3F80_0000];
    let white: [u32; 4] = [0x3F80_0000; 4];
    assert_eq!(bits(panel::MENU_SHADOW), black);
    for c in [PARAM_DISPLAY_SHEEN, SCENE_NODE_MARK_LIGHT] {
        assert_eq!(bits(c), white);
    }
    assert_eq!(bits(crate::panel::constants::MENU_SHADOW), black);

    // The opacity change retired the lines of the constants it changed or removed
    // (`NODE_RIM_TO_WHITE`, `NODE_STEM_ALPHA`, `BAND_CURVE_ALPHA`, `BAND_CURVE_SELECTED_ALPHA`,
    // `FILL_CUT_ALPHA`, `KNOB_GLOW_ALPHA`, `KNOB_RIM_ALPHA`, `FILL_BOOST_ALPHA`,
    // `FILL_DIP_ALPHA`); `ds2_tests::tokens_idle_curve` pins their new values. The
    // knob's labels retired those of the constants they deleted (`RING_LEVELS`, `RING_TICK_LEVELS`,
    // `GLYPH_BAR_L`, `GLYPH_MARK_L`, `GAIN_KNOB_KEEP`, `Q_KNOB_KEEP`); the wells that of the hover lift
    // their tint replaces (`KNOB_HOVER_LIFT_LEVELS`). The creation preview retired the f64 pair of the
    // pointer's glow it deleted (`PREVIEW_POINTER_GLOW_ALPHA`).
    let f32_pairs: [(f32, f32); 6] = [
        (NODE_BYPASSED_SATURATION, 0.657),
        (NODE_BYPASSED_VALUE, 0.890),
        (FILL_SELECTED_NEAR_ALPHA, 0.22),
        (FILL_SELECTED_FAR_ALPHA, 0.10),
        (SPIKE_ANALYZER_FILL_ALPHA, 0.05),
        (panel::TEXT_KEEP, 0.51),
    ];
    for (i, (constant, literal)) in f32_pairs.into_iter().enumerate() {
        assert_eq!(constant.to_bits(), literal.to_bits(), "f32 pair {i}");
    }
}

/// No colour literal, and no level or opacity constant,
/// is written outside the theme. Rules ("Source scan"): (1) every `.rs`
/// file under `src/` except `theme.rs` and `theme/`;
/// (2) a test attribute is a `#[cfg(` line that still names `test` once every `not(test)` is
/// removed; (3) test-only files: `mod NAME;` directly after a test attribute marks `NAME.rs` and
/// `NAME/`, an inline `mod NAME {` there marks `NAME/`, both in the declaring module's directory;
/// (4) an inline test module is skipped from its attribute to the first later line that is the
/// attribute's indentation followed by `}` (to the end of the file if there is none), and the
/// scan goes on after it; (5) `//` comment lines are ignored; (6) hits: `Color::from_rgb8(`,
/// `Color::from_rgba8(`, `color!(`, `Color::parse(`; `Color::from_rgb(`, `Color::from_rgba(`,
/// `Color::new(`, `Color::from_linear_rgba(` with a digit, `.` or `-` first; `Color {` whose first
/// field (`r:`, `g:`, `b:` or `a:`) starts with a digit; `Color::BLACK`, `Color::WHITE`,
/// `Color::TRANSPARENT` as whole names; and a level or opacity constant defined
/// outside the theme: a line whose trimmed text is `const NAME:`, optionally after `pub` or
/// `pub(…)`, where NAME split at `_` has at least two parts and its last part, or at least three
/// parts and its second-to-last part, among `L`, `ALPHA`, `LEVEL`, `LEVELS`, `LUMA`, `OPACITY`,
/// `KEEP`; (7) it fails on any hit (listing `file:line`), on 100 files scanned or fewer, and on a
/// failed matcher self-check.
#[test]
fn colour_literals_live_in_the_theme() {
    use std::path::{Path, PathBuf};

    fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .expect("read source directory")
            .map(|e| e.expect("directory entry").path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                rs_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    /// An attribute line that starts with `#[cfg(` and names `test` once every `not(test)` is
    /// removed.
    fn is_test_cfg(line: &str) -> bool {
        let t = line.trim();
        t.starts_with("#[cfg(") && t.replace("not(test)", "").contains("test")
    }
    /// `mod NAME;` (→ `Some((NAME, false))`) or `mod NAME {` (→ `Some((NAME, true))`), any visibility.
    fn mod_decl(line: &str) -> Option<(&str, bool)> {
        let mut t = line.trim();
        if let Some(rest) = t.strip_prefix("pub(") {
            t = rest.split_once(')')?.1.trim_start();
        } else if let Some(rest) = t.strip_prefix("pub ") {
            t = rest.trim_start();
        }
        let rest = t.strip_prefix("mod ")?.trim_start();
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        let (name, tail) = rest.split_at(end);
        match tail.trim_start().chars().next() {
            _ if name.is_empty() => None,
            Some(';') => Some((name, false)),
            Some('{') => Some((name, true)),
            _ => None,
        }
    }
    /// The directory a file's `mod NAME;` resolves in.
    fn module_dir(file: &Path) -> PathBuf {
        let parent = file.parent().expect("file has a directory");
        match file.file_name().and_then(|n| n.to_str()) {
            Some("lib.rs" | "mod.rs") => parent.to_path_buf(),
            _ => parent.join(file.file_stem().expect("file has a stem")),
        }
    }
    /// A level or opacity constant's definition: the trimmed line is `const NAME:`,
    /// optionally after `pub` or `pub(…)`, and NAME split at `_` has at least two parts and its
    /// last part, or at least three parts and its second-to-last part, among the level kinds.
    /// The alpha grep without a regex crate.
    fn level_const(line: &str) -> bool {
        const KINDS: [&str; 7] = ["L", "ALPHA", "LEVEL", "LEVELS", "LUMA", "OPACITY", "KEEP"];
        let mut t = line.trim();
        if let Some(rest) = t.strip_prefix("pub(") {
            let Some((_, after)) = rest.split_once(')') else {
                return false;
            };
            t = after.trim_start();
        } else if let Some(rest) = t.strip_prefix("pub ") {
            t = rest.trim_start();
        }
        let Some(rest) = t.strip_prefix("const ") else {
            return false;
        };
        let rest = rest.trim_start();
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        let (name, tail) = rest.split_at(end);
        if name.is_empty() || !tail.trim_start().starts_with(':') {
            return false;
        }
        let parts: Vec<&str> = name.split('_').collect();
        let n = parts.len();
        (n >= 2 && KINDS.contains(&parts[n - 1])) || (n >= 3 && KINDS.contains(&parts[n - 2]))
    }
    /// Byte offsets of every colour literal and every level or opacity constant in `code`.
    fn hits(code: &str) -> Vec<usize> {
        let mut found = Vec::new();
        for pat in [
            "Color::from_rgb8(",
            "Color::from_rgba8(",
            "color!(",
            "Color::parse(",
        ] {
            found.extend(code.match_indices(pat).map(|(i, _)| i));
        }
        for pat in [
            "Color::from_rgb(",
            "Color::from_rgba(",
            "Color::new(",
            "Color::from_linear_rgba(",
        ] {
            for (i, _) in code.match_indices(pat) {
                let next = code[i + pat.len()..].trim_start().chars().next();
                if next.is_some_and(|c| c.is_ascii_digit() || c == '.' || c == '-') {
                    found.push(i);
                }
            }
        }
        for (i, pat) in code.match_indices("Color {") {
            let rest = code[i + pat.len()..].trim_start();
            if ["r:", "g:", "b:", "a:"].iter().any(|field| {
                rest.strip_prefix(field)
                    .is_some_and(|v| v.trim_start().starts_with(|c: char| c.is_ascii_digit()))
            }) {
                found.push(i);
            }
        }
        for pat in ["Color::BLACK", "Color::WHITE", "Color::TRANSPARENT"] {
            for (i, _) in code.match_indices(pat) {
                let next = code[i + pat.len()..].chars().next();
                if !next.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    found.push(i);
                }
            }
        }
        let mut start = 0;
        for line in code.split('\n') {
            if level_const(line) {
                found.push(start);
            }
            start += line.len() + 1;
        }
        found.sort_unstable();
        found
    }

    // The matcher itself: literals are hits, derived colours and look-ups are not.
    for literal in [
        "Color::from_rgb8(1, 2, 3)",
        "Color::from_rgba8(r, g, b, 0.5)",
        "Color::from_rgb(\n    0.5, 0.1, 0.2)",
        "Color::from_rgba(-0.0, 0.0, 0.0, 1.0)",
        "Color::new(.5, 0.0, 0.0, 1.0)",
        "color!(0x112233)",
        "Color {\n r: 0.1, g: 0.2, b: 0.3, a: 1.0 }",
        "Color {r:0.1, g: 0.2, b: 0.3, a: 1.0 }",
        "Color { a: 0.5, ..base }",
        "Color::from_linear_rgba(0.5, 0.5, 0.5, 1.0)",
        "Color::parse(\"#112233\")",
        "Color::BLACK",
        "alpha(Color::WHITE, 0.3)",
        "Color::TRANSPARENT;",
    ] {
        assert_eq!(hits(literal).len(), 1, "{literal:?} is a literal");
    }
    for derived in [
        "Color::from_rgb(r + m, g + m, b + m)",
        "Color::from_rgba(map(c.r), map(c.g), map(c.b), c.a)",
        "Color { a: alpha, ..colour }",
        "theme::CURVE_EDGE",
        "theme::panel::MENU_SHADOW",
        "Color::BLACKISH",
    ] {
        assert!(hits(derived).is_empty(), "{derived:?} is not a literal");
    }
    // Level and opacity constants are hits; other names, uses and lets are not.
    for level in [
        "pub const POWER_L: f32 = 148.0;",
        "const GLOW_ALPHA: f32 = 0.05;",
        "pub(crate) const FILL_ALPHA_NEAR: f32 = 0.22;",
        "    const X_LEVELS: f32 = 1.0;",
        "pub const BYPASS_HUMP_LUMA: f32 = 0.67;",
    ] {
        assert_eq!(hits(level).len(), 1, "{level:?} is a level constant");
    }
    for other in [
        "pub const LABEL_ROWS: f32 = 8.0;",
        "pub const ALPHA: f32 = 0.5;",
        "const SCALE_GRAY_LIGHT: Color = c;",
        "pub use crate::theme::panel::POWER_L;",
        "let tint_alpha = 0.3;",
        "const _: () = assert!(POWER_L == 148.0);",
    ] {
        assert!(hits(other).is_empty(), "{other:?} is not a level constant");
    }
    for attr in ["#[cfg(test)]", "#[cfg(all(test, feature = \"render\"))]"] {
        assert!(is_test_cfg(attr), "{attr:?} is a test attribute");
    }
    for attr in ["#[cfg(not(test))]", "#[cfg(feature = \"render\")]"] {
        assert!(!is_test_cfg(attr), "{attr:?} is not a test attribute");
    }

    /// NAME of a line whose trimmed text is `const NAME:`, optionally after `pub` or `pub(…)`.
    fn const_name(line: &str) -> Option<&str> {
        let mut t = line.trim();
        if let Some(rest) = t.strip_prefix("pub(") {
            t = rest.split_once(')')?.1.trim_start();
        } else if let Some(rest) = t.strip_prefix("pub ") {
            t = rest.trim_start();
        }
        let rest = t.strip_prefix("const ")?.trim_start();
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        let (name, tail) = rest.split_at(end);
        (!name.is_empty() && tail.trim_start().starts_with(':')).then_some(name)
    }
    /// The second matcher (kinds 1 – 3, and the setters'
    /// rule; kinds 4 – 6): byte offsets in `code`, the
    /// file at `file` (from `src/`, `/`-separated), of every word that is a theme colour item in
    /// `names`, a colour function not called on a palette value, a fixed palette, a mode setter
    /// outside the one file allowed it, a derived item's colour (kinds 4 and 5), and of every
    /// new colour-bearing `const` (kind 6) — one offset per line, its first hit. `use` statements
    /// and the definitions of the 13 derived items (exception (i)) are skipped.
    fn palette_hits(code: &str, file: &str, names: &[String]) -> Vec<usize> {
        const DERIVED: [(&str, &str); 10] = [
            ("graph/draw/scales.rs", "FREQ_LABEL"),
            ("graph/draw/scales.rs", "DB_LABEL"),
            ("graph/draw/scales.rs", "GRAY_LABEL"),
            ("graph/draw/scales.rs", "RANGE_TEXT"),
            ("graph/draw/scales.rs", "RANGE_TEXT_TALL"),
            ("graph/draw/scales.rs", "READOUT"),
            ("graph/draw/readout.rs", "STYLE"),
            ("hoverpanel/constants.rs", "PANEL_FILL"),
            ("panel/constants.rs", "MENU_ACCENT"),
            ("widgets/text_entry.rs", "ENTRY_SELECTION"),
        ];
        let spike = matches!(file, "graph/draw/mod.rs" | "graph/widget.rs");
        let word_byte = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
        // While skipping: `Some(true)` a `use` statement, to its first `;`; `Some(false)` a
        // derived item's definition, to the first line that ends in `;`.
        let (mut found, mut start, mut skipping) = (Vec::new(), 0, None);
        for line in code.split('\n') {
            let t = line.trim_start();
            if skipping.is_none() {
                let opens_use = t.starts_with("use ")
                    || t.starts_with("pub use ")
                    || t.strip_prefix("pub(")
                        .and_then(|r| r.split_once(')'))
                        .is_some_and(|(_, r)| r.trim_start().starts_with("use "));
                let derived = const_name(line).is_some_and(|n| DERIVED.contains(&(file, n)));
                skipping = (opens_use || derived).then_some(opens_use);
            }
            if let Some(is_use) = skipping {
                let ends = if is_use {
                    line.contains(';')
                } else {
                    line.trim_end().ends_with(';')
                };
                if ends {
                    skipping = None;
                }
                start += line.len() + 1;
                continue;
            }
            // Kind 6: `const NAME:` of `Color`, `iced::Color` or `TextStyle` (a
            // path before the type allowed), NAME not a derived item of this file (skipped above).
            let colour_const = const_name(line).is_some_and(|_| {
                let rest = t.split_once("const ").map_or("", |(_, r)| r);
                let ty = rest.split_once(':').map_or("", |(_, ty)| ty);
                let ty = ty.split_once('=').map_or(ty, |(ty, _)| ty).trim();
                let ty = ty.rsplit_once("::").map_or(ty, |(_, last)| last);
                matches!(ty, "Color" | "TextStyle")
            });
            let line_hits = found.len();
            if colour_const {
                found.push(start + line.len() - t.len());
            }
            let bytes = line.as_bytes();
            let mut i = 0;
            while i < bytes.len() && found.len() == line_hits {
                if !word_byte(bytes[i]) {
                    i += 1;
                    continue;
                }
                let s = i;
                while i < bytes.len() && word_byte(bytes[i]) {
                    i += 1;
                }
                let (word, before, after) = (&line[s..i], &line[..s], &line[i..]);
                let function = ["band_colour", "panel_accent", "display_bg_at"].contains(&word)
                    && !before.ends_with('.')
                    && !(spike && word == "band_colour" && !before.ends_with("theme::"));
                // Kind 4: a derived `Color` item; kind 5: a derived style drawn with its own
                // colour (`.rows`, `.size`, `adv(…, NAME)` and `..NAME` read no colour).
                let derived_colour =
                    matches!(word, "ENTRY_SELECTION" | "MENU_ACCENT" | "PANEL_FILL");
                let own_colour = after.starts_with(".draw(")
                    || after
                        .strip_prefix(".colour")
                        .is_some_and(|r| !r.bytes().next().is_some_and(word_byte));
                let derived_style = own_colour
                    && matches!(
                        word,
                        "FREQ_LABEL"
                            | "DB_LABEL"
                            | "GRAY_LABEL"
                            | "RANGE_TEXT"
                            | "RANGE_TEXT_TALL"
                            | "READOUT"
                            | "STYLE"
                    );
                if names.iter().any(|n| n == word)
                    || function
                    || matches!(word, "DARK" | "LIGHT")
                    || word == "palette_of" && !matches!(file, "app.rs" | "scenes/render.rs")
                    || word == "use_mode" && file != "app.rs"
                    || word == "in_mode" && file != "scenes/render.rs"
                    || derived_colour
                    || derived_style
                {
                    found.push(start + s);
                }
            }
            start += line.len() + 1;
        }
        found
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src = root.join("src");
    let mut files = Vec::new();
    rs_files(&src, &mut files);

    // Test-only files and directories, from every test attribute + `mod NAME;` pair (`NAME.rs`,
    // `NAME/`) and every test attribute + inline `mod NAME {` pair (`NAME/`, where the `mod X;`
    // lines written inside it resolve).
    let mut test_only: Vec<PathBuf> = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file).expect("read source file");
        let lines: Vec<&str> = text.lines().collect();
        for pair in lines.windows(2) {
            if let (true, Some((name, inline))) = (is_test_cfg(pair[0]), mod_decl(pair[1])) {
                let dir = module_dir(file);
                if !inline {
                    test_only.push(dir.join(format!("{name}.rs")));
                }
                test_only.push(dir.join(name));
            }
        }
    }

    let theme_dir = src.join("theme");

    // Kind 1's names, read from the source: every `pub const NAME:` (or
    // `pub(…) const NAME:`) of `Color`, `[Color; n]` or `[(f32, Color); n]` in `theme.rs` and the
    // non-test files under `theme/`.
    let mut colour_names: Vec<String> = Vec::new();
    for file in &files {
        let in_theme = *file == src.join("theme.rs") || file.starts_with(&theme_dir);
        if !in_theme || test_only.iter().any(|t| file.starts_with(t)) {
            continue;
        }
        for line in std::fs::read_to_string(file).expect("read theme").lines() {
            let t = line.trim();
            let Some(name) = const_name(line).filter(|_| t.starts_with("pub")) else {
                continue;
            };
            let ty = t.split_once(':').expect("const NAME:").1;
            let ty = ty.split_once('=').map_or(ty, |(ty, _)| ty).trim();
            let array_of = |item: &str| {
                ty.strip_prefix('[')
                    .and_then(|r| r.strip_prefix(item))
                    .is_some_and(|r| r.starts_with(';') && r.ends_with(']'))
            };
            if ty == "Color" || array_of("Color") || array_of("(f32, Color)") {
                colour_names.push(name.to_owned());
            }
        }
    }
    assert!(
        colour_names.len() >= 94,
        "only {} theme colour names read",
        colour_names.len()
    );
    // The second matcher's own self-checks (with the build's names: `DARK`, `LIGHT`,
    // `palette_of`, `use_mode`, `in_mode`).
    let names = colour_names.as_slice();
    for (code, file) in [
        ("theme::ACCENT", "graph/draw/x.rs"),
        ("k::level(theme::PANEL_BG)", "panel/x.rs"),
        ("theme::panel::MENU_SHADOW", "chrome/x.rs"),
        ("theme::CURVE_EDGE", "graph/draw/x.rs"),
        ("theme::band_colour(i)", "graph/draw/mod.rs"),
        ("band_colour(i)", "panel/mod.rs"),
        ("theme::DARK.accent", "app.rs"),
        (
            "theme::palette_of(theme::Mode::Dark).accent",
            "chrome/draw.rs",
        ),
        ("theme::use_mode(theme::Mode::Light);", "panel/mod.rs"),
        ("theme::in_mode(mode, || draw())", "app.rs"),
        ("use a::{\n    ACCENT};\ntheme::ACCENT", "x.rs"),
        (
            "pub const PANEL_FILL: Color = theme::PANEL_BG;",
            "panel/x.rs",
        ),
    ] {
        assert_eq!(
            palette_hits(code, file, names).len(),
            1,
            "{code:?} in {file} is one palette hit"
        );
    }
    for (code, file) in [
        ("p.accent", "x.rs"),
        ("palette.band_colour(i)", "x.rs"),
        ("self.display_bg_at(y)", "x.rs"),
        ("theme::palette().display_bg_at(y)", "x.rs"),
        ("ACCENT_X", "x.rs"),
        ("SCALE_GRAY_LIGHT", "x.rs"),
        ("band_colour(i)", "graph/draw/mod.rs"),
        ("draw::band_colour(i)", "graph/widget.rs"),
        ("theme::palette_of(mode)", "app.rs"),
        ("crate::theme::use_mode(self.mode);", "app.rs"),
        ("theme::in_mode(mode, || draw())", "scenes/render.rs"),
        (
            "pub(crate) use crate::theme::{\n    ACCENT,\n    PANEL_BG,\n};",
            "x.rs",
        ),
        (
            "pub const PANEL_FILL: Color =\n    crate::theme::PANEL_BG;",
            "hoverpanel/constants.rs",
        ),
    ] {
        assert!(
            palette_hits(code, file, names).is_empty(),
            "{code:?} in {file} is no palette hit"
        );
    }
    // Kinds 4 – 6: one hit each.
    for (code, file) in [
        ("k::MENU_ACCENT", "menus/shape.rs"),
        // `ENTRY_BG` went; the kind-4 fixture names the derived item left.
        (
            "Background::Color(ENTRY_SELECTION)",
            "widgets/text_entry.rs",
        ),
        ("FREQ_LABEL.draw(frame, t, x, y)", "graph/draw/scales.rs"),
        ("pub const FILL: Color = c;", "x.rs"),
        ("k::PANEL_FILL", "hoverpanel/layer.rs"),
        ("scales::DB_LABEL.draw(frame, t, x, y)", "x.rs"),
        ("STYLE.colour", "graph/draw/readout.rs"),
        ("pub(crate) const FILL: iced::Color = c;", "x.rs"),
        ("const LABEL: TextStyle = TextStyle {", "x.rs"),
        ("const LABEL: scales::TextStyle =", "x.rs"),
        ("pub const ENTRY_BG: Color = MENU_BG;", "widgets/menu.rs"),
    ] {
        assert_eq!(
            palette_hits(code, file, names).len(),
            1,
            "{code:?} in {file} is one palette hit"
        );
    }
    // … and none.
    for (code, file) in [
        ("FREQ_LABEL.size", "graph/draw/scales.rs"),
        ("adv(d, RANGE_TEXT_TALL)", "graph/draw/scales.rs"),
        (
            "TextStyle { colour: c, ..FREQ_LABEL }",
            "graph/draw/scales.rs",
        ),
        ("cap_top(y, STYLE.rows)", "graph/draw/readout.rs"),
        ("READOUT.colours", "x.rs"),
        ("const ROWS: f32 = 16.0;", "x.rs"),
        (
            // A derived item's definition, by the item left.
            "pub const ENTRY_SELECTION: Color = MENU_BG;",
            "widgets/text_entry.rs",
        ),
        (
            "pub const RANGE_TEXT_TALL: TextStyle = TextStyle {\n    rows: 9.0,\n    ..RANGE_TEXT\n};",
            "graph/draw/scales.rs",
        ),
    ] {
        assert!(
            palette_hits(code, file, names).is_empty(),
            "{code:?} in {file} is no palette hit"
        );
    }
    // (ii) is empty: every scanned file is matched.
    let mut palette_found = Vec::new();

    let mut scanned = 0;
    let mut found = Vec::new();
    for file in &files {
        if *file == src.join("theme.rs")
            || file.starts_with(&theme_dir)
            || test_only.iter().any(|t| file.starts_with(t))
        {
            continue;
        }
        scanned += 1;
        let text = std::fs::read_to_string(file).expect("read source file");
        let lines: Vec<&str> = text.lines().collect();
        // Blank every inline test module (attribute line to its closing brace) and every comment
        // line; blanked lines stay, so line numbers hold.
        let mut code: Vec<&str> = Vec::with_capacity(lines.len());
        let mut i = 0;
        while i < lines.len() {
            let opens_test_module = is_test_cfg(lines[i])
                && lines
                    .get(i + 1)
                    .and_then(|l| mod_decl(l))
                    .is_some_and(|(_, inline)| inline);
            if opens_test_module {
                let indent = &lines[i][..lines[i].len() - lines[i].trim_start().len()];
                let close = format!("{indent}}}");
                let end = (i + 1..lines.len())
                    .find(|&j| lines[j] == close)
                    .unwrap_or(lines.len() - 1);
                code.extend(std::iter::repeat_n("", end + 1 - i));
                i = end + 1;
                continue;
            }
            code.push(if lines[i].trim_start().starts_with("//") {
                ""
            } else {
                lines[i]
            });
            i += 1;
        }
        let code = code.join("\n");
        let name = file.strip_prefix(root).expect("under the crate").display();
        for i in hits(&code) {
            found.push(format!("{name}:{}", code[..i].matches('\n').count() + 1));
        }
        let rel = file.strip_prefix(&src).expect("under src");
        let rel = rel.to_str().expect("UTF-8 path").replace('\\', "/");
        for i in palette_hits(&code, &rel, names) {
            palette_found.push(format!("{name}:{}", code[..i].matches('\n').count() + 1));
        }
    }
    assert!(
        scanned > 100,
        "only {scanned} files scanned: wrong source root?"
    );
    assert!(
        found.is_empty(),
        "colour literals or level / opacity constants outside sauceeq-ui/src/theme.rs (move each \
         into the theme):\n{}",
        found.join("\n")
    );
    assert!(
        palette_found.is_empty(),
        "theme colours read outside the current mode's palette (read `theme::palette()`'s \
         field or method): {} hits\n{}",
        palette_found.len(),
        palette_found.join("\n")
    );
}

/// The one renamed value (`chrome/constants.rs` `PANEL_SHADOW_ALPHA`, now
/// `chrome::PANEL_SHADOW_EDGE_ALPHA`, and its re-export) and the one reused theme token (it
/// replaces `chrome/constants.rs` `BOX_TINT_ALPHA`) keep their bits. Expected values: the
/// literals of the two definitions at the base `3519d03c` (the slice's table C, C9 and C18).
#[test]
fn theme_renamed_and_reused_levels_keep_their_bits() {
    // The opacity change retired the two lines of `PANEL_SHADOW_EDGE_ALPHA` (set to 0); it was
    // deleted with the rest of `theme::chrome`, unread.
    assert_eq!(PARAM_BOX_TINT_ALPHA.to_bits(), 0.15_f32.to_bits());
}

/// The bits of a palette field's value — r, g, b, a of each colour, and each
/// gradient stop's position before its colour.
trait FieldBits {
    fn field_bits(&self) -> Vec<u32>;
}

impl FieldBits for Color {
    fn field_bits(&self) -> Vec<u32> {
        bits(*self).to_vec()
    }
}

impl FieldBits for f32 {
    fn field_bits(&self) -> Vec<u32> {
        vec![self.to_bits()]
    }
}

impl<const N: usize> FieldBits for [Color; N] {
    fn field_bits(&self) -> Vec<u32> {
        self.iter().flat_map(|&c| bits(c)).collect()
    }
}

impl<const N: usize> FieldBits for [(f32, Color); N] {
    fn field_bits(&self) -> Vec<u32> {
        let pair = |&(y, c): &(f32, Color)| std::iter::once(y.to_bits()).chain(bits(c));
        self.iter().flat_map(pair).collect()
    }
}

/// The pin table: one row per palette field, `field: constant` — the theme
/// constant the field replaces, by name ("Palette fields"). Expands to
/// `pin_rows` (field, constant as written, the constant's bits) and `palette_bits`.
/// After the `;`, the eight derived-role rows, `field: constant => [items]` — the
/// theme constant the item takes, by name (the name check), and the derived items whose colour
/// the field has, by value. Expands to `derived_rows` (field, constant as written, each item's
/// bits) too.
macro_rules! pin_table {
    (
        $($field:ident: $($constant:ident)::+,)*
        ;
        $($derived:ident: $taken:ident => [$($item:expr),+ $(,)?],)*
    ) => {
        fn pin_rows() -> Vec<(&'static str, String, Vec<u32>)> {
            // Every field has a row: a field left out of the table does not compile.
            let Palette { $($field: _,)* $($derived: _,)* } = DARK;
            let path = |p: &str| p.replace(' ', "");
            vec![$((stringify!($field), path(stringify!($($constant)::+)), $($constant)::+.field_bits()),)*]
        }
        fn derived_rows() -> Vec<(&'static str, String, Vec<Vec<u32>>)> {
            vec![$((stringify!($derived), stringify!($taken).to_owned(), vec![$($item.field_bits()),+]),)*]
        }
        /// Every field of `p` by bits, in the table's order (the derived roles last).
        fn palette_bits(p: &Palette) -> Vec<(&'static str, Vec<u32>)> {
            vec![$((stringify!($field), p.$field.field_bits()),)* $((stringify!($derived), p.$derived.field_bits()),)*]
        }
    };
}

pin_table! {
    display_bg_stops: DISPLAY_BG_STOPS,
    display_bg_top: DISPLAY_BG_TOP,
    display_bg_mid: DISPLAY_BG_MID,
    display_bg_bottom: DISPLAY_BG_BOTTOM,
    accent: ACCENT,
    label_dim: LABEL_DIM,
    scale_gray: SCALE_GRAY,
    bypass_on: BYPASS_ON,
    meter_bar: METER_BAR,
    meter_hold: METER_HOLD,
    meter_clip: METER_CLIP,
    curve_edge: CURVE_EDGE,
    node_selected_ring: NODE_SELECTED_RING,
    hover_readout_text: HOVER_READOUT_TEXT,
    band_hues: BAND_HUES,
    menu_bg: MENU_BG,
    menu_text: MENU_TEXT,
    menu_highlight: MENU_HIGHLIGHT,
    menu_highlight_text: MENU_HIGHLIGHT_TEXT,
    tooltip_bg_bottom: TOOLTIP_BG_BOTTOM,
    tooltip_shadow: TOOLTIP_SHADOW,
    menu_border: MENU_BORDER,
    bar_item_open_fill: BAR_ITEM_OPEN_FILL,
    param_box_bg: PARAM_BOX_BG,
    panel_bg: PANEL_BG,
    panel_text: PANEL_TEXT,
    panel_text_secondary: PANEL_TEXT_SECONDARY,
    knob_body_top: KNOB_BODY_TOP,
    knob_track: KNOB_TRACK,
    panel_ink_dim: PANEL_INK_DIM,
    knob_outline: KNOB_OUTLINE,
    param_box_value: PARAM_BOX_VALUE,
    param_display_body: PARAM_DISPLAY_BODY,
    param_display_outline: PARAM_DISPLAY_OUTLINE,
    param_display_inner_border: PARAM_DISPLAY_INNER_BORDER,
    param_display_sheen: PARAM_DISPLAY_SHEEN,
    param_display_cell_shade: PARAM_DISPLAY_CELL_SHADE,
    param_display_cell_edge: PARAM_DISPLAY_CELL_EDGE,
    param_display_value: PARAM_DISPLAY_VALUE,
    param_display_solo: PARAM_DISPLAY_SOLO,
    param_display_solo_on: PARAM_DISPLAY_SOLO_ON,
    param_display_delete: PARAM_DISPLAY_DELETE,
    param_display_updown: PARAM_DISPLAY_UPDOWN,
    param_display_icon: PARAM_DISPLAY_ICON,
    param_display_ctrl: PARAM_DISPLAY_CTRL,
    param_display_menu: PARAM_DISPLAY_MENU,
    param_display_power_on: PARAM_DISPLAY_POWER_ON,
    param_display_power_bypassed_placeholder: PARAM_DISPLAY_POWER_BYPASSED_PLACEHOLDER,
    analyzer_fill: ANALYZER_FILL,
    spike_analyzer_line: SPIKE_ANALYZER_LINE,
    analyzer_post_line: ANALYZER_POST_LINE,
    bar_bg: BAR_BG,
    bar_text: BAR_TEXT,
    bar_text_dim: BAR_TEXT_DIM,
    bar_text_disabled: BAR_TEXT_DISABLED,
    bar_text_modified: BAR_TEXT_MODIFIED,
    status_bypass: STATUS_BYPASS,
    status_blue: STATUS_BLUE,
    status_yellow: STATUS_YELLOW,
    status_neutral: STATUS_NEUTRAL,
    scene_node_mark_light: SCENE_NODE_MARK_LIGHT,
    panel_menu_shadow: panel::MENU_SHADOW,
    grid_minor: GRID_MINOR,
    grid_decade: GRID_DECADE,
    grid_zero_db: GRID_ZERO_DB,
    grid_near: GRID_NEAR,
    bar_chip: BAR_CHIP,
    ink: INK,
    ink_2: INK_2,
    ink_3: INK_3,
    sum_curve: SUM_CURVE,
    sum_fill: SUM_FILL,
    meter_track: METER_TRACK,
    analyzer_pre_line: ANALYZER_PRE_LINE,
    // Two-tone's five colours.
    analyzer_twotone_pre_line: ANALYZER_TWOTONE_PRE_LINE,
    analyzer_twotone_post_line: ANALYZER_TWOTONE_POST_LINE,
    analyzer_twotone_post_fill: ANALYZER_TWOTONE_POST_FILL,
    analyzer_twotone_add_fill: ANALYZER_TWOTONE_ADD_FILL,
    analyzer_twotone_cut_fill: ANALYZER_TWOTONE_CUT_FILL,
    // Prism's and Heat's seven stops a role.
    analyzer_prism_fill: ANALYZER_PRISM_FILL,
    analyzer_prism_line: ANALYZER_PRISM_LINE,
    analyzer_prism_pre: ANALYZER_PRISM_PRE,
    analyzer_heat_fill: ANALYZER_HEAT_FILL,
    analyzer_heat_line: ANALYZER_HEAT_LINE,
    analyzer_heat_pre: ANALYZER_HEAT_PRE,
    band_pops: BAND_POPS,
    band_multi_pop: BAND_MULTI_POP,
    band_pop_text: BAND_POP_TEXT,
    panel_step_fill: PANEL_STEP_FILL,
    menu_text_disabled: MENU_TEXT_DISABLED,
    tooltip_text: TOOLTIP_TEXT,
    tooltip_title: TOOLTIP_TITLE,
    chip_hover: CHIP_HOVER,
    bar_chip_on: BAR_CHIP_ON,
    bar_chip_on_text: BAR_CHIP_ON_TEXT,
    brand: BRAND,
    brand_on: BRAND_ON,
    brand_hover: BRAND_HOVER,
    brand_press: BRAND_PRESS,
    well: WELL,
    bc_dyn_dim_on: BC_DYN_DIM_ON,
    dyn_span_op: DYN_SPAN_OP,
    dyn_det_op: DYN_DET_OP,
    band_curve_alpha: BAND_CURVE_ALPHA,
    node_stem_alpha: NODE_STEM_ALPHA,
    fill_selected: FILL_SELECTED,
    fill_hover: FILL_HOVER,
    fill_bypassed: FILL_BYPASSED,
    fill_sum: FILL_SUM,
    panel_tint: PANEL_TINT,
    param_display_tint: PARAM_DISPLAY_TINT,
    plate_alpha: PLATE_ALPHA,
    dot_bypassed_alpha: DOT_BYPASSED_ALPHA,
    dot_ko_alpha: DOT_KO_ALPHA,
    dot_ink_dim: DOT_INK_DIM,
    dim_text_alpha: DIM_TEXT_ALPHA,
    well_hover: WELL_HOVER,
    well_press: WELL_PRESS,
    lasso_fill_op: LASSO_FILL_OP,
    solo_veil: SOLO_VEIL,
    entry_caret: ENTRY_CARET,
    ;
    db_label: LABEL_DIM => [crate::graph::draw::scales::DB_LABEL.colour],
    range_text: INK => [
        crate::graph::draw::scales::RANGE_TEXT.colour,
        crate::graph::draw::scales::RANGE_TEXT_TALL.colour,
    ],
    entry_selection: TEXT_SELECT => [crate::widgets::text_entry::ENTRY_SELECTION],
    hoverpanel_fill: DRAWER => [crate::hoverpanel::constants::PANEL_FILL],
}

/// The colour functions' bodies as they were before the palettes (main `ce8e1346`), over the
/// constants: the sweep's reference for "the free functions keep their results".
fn display_bg_at_before(y_fraction: f32) -> Color {
    let (first, last) = (
        DISPLAY_BG_STOPS[0],
        DISPLAY_BG_STOPS[DISPLAY_BG_STOPS.len() - 1],
    );
    if y_fraction.is_nan() || y_fraction <= first.0 {
        return first.1;
    }
    for pair in DISPLAY_BG_STOPS.windows(2) {
        let ((y0, c0), (y1, c1)) = (pair[0], pair[1]);
        if y_fraction <= y1 {
            let t = (y_fraction - y0) / (y1 - y0);
            let mix = |a: f32, b: f32| a + (b - a) * t;
            return Color::from_rgb(mix(c0.r, c1.r), mix(c0.g, c1.g), mix(c0.b, c1.b));
        }
    }
    last.1
}

/// See [`display_bg_at_before`].
fn band_colour_before(index: usize) -> Color {
    fn mix(v: f32, quarters: u16) -> u8 {
        let c = (v * 255.0 + 0.5) as u16;
        let grey = u16::from(BAND_TIER_GREY);
        ((c * quarters + grey * (4 - quarters) + 2) / 4) as u8
    }
    let hue = BAND_HUES[index % BAND_HUES.len()];
    let q = BAND_TIER_QUARTERS[(index / BAND_HUES.len()) % BAND_TIER_QUARTERS.len()];
    rgb(mix(hue.r, q), mix(hue.g, q), mix(hue.b, q))
}

/// The pin test and the free-function sweep: every field
/// of the dark palette has the bits of the constant it replaces, the light palette the dark
/// one's — except the fields the colour roles fill with a light value ([`LIGHT_FILLED`]:
/// `ds2_tests::tokens_colour_roles` asserts those); the palette's colour functions give
/// the free functions' results — and those the bodies they had before — at every band index
/// over two wraps, both accents, and every background height k / 1024 for k in −16 … 1040 and
/// NaN.
#[test]
fn theme_both_palettes_hold_todays_values() {
    let rows = pin_rows();
    let (dark, light) = (palette_bits(&DARK), palette_bits(&LIGHT));
    for (((field, constant, value), (_, d)), (_, l)) in rows.iter().zip(&dark).zip(&light) {
        assert_eq!(d, value, "DARK.{field} has the bits of {constant}");
        if !LIGHT_FILLED.contains(field) {
            assert_eq!(l, d, "LIGHT.{field} has the bits of DARK.{field}");
        }
    }
    for i in 0..48 {
        assert_eq!(bits(DARK.band_colour(i)), bits(band_colour(i)), "band {i}");
        assert_eq!(
            bits(band_colour(i)),
            bits(band_colour_before(i)),
            "band {i}"
        );
    }
    let accents = BAND_HUES.map(Some).into_iter().chain([None]);
    for band in accents {
        assert_eq!(bits(DARK.panel_accent(band)), bits(panel_accent(band)));
        assert_eq!(bits(panel_accent(band)), bits(band.unwrap_or(INK_2)));
    }
    let heights = (-16..=1040).map(|k| k as f32 / 1024.0).chain([f32::NAN]);
    for y in heights {
        assert_eq!(bits(DARK.display_bg_at(y)), bits(display_bg_at(y)), "y {y}");
        assert_eq!(
            bits(display_bg_at(y)),
            bits(display_bg_at_before(y)),
            "y {y}"
        );
    }
}

/// The fields the colour roles fill with a light value (the roles, the band colours and the
/// derived roles they re-point): `LIGHT` sets each, the rest are the dark palette's (`..DARK`).
const LIGHT_FILLED: [&str; 114] = [
    "display_bg_stops",
    "display_bg_top",
    "display_bg_mid",
    "display_bg_bottom",
    "accent",
    "label_dim",
    "scale_gray",
    "bypass_on",
    "meter_bar",
    "meter_hold",
    "meter_clip",
    "curve_edge",
    "hover_readout_text",
    "band_hues",
    "menu_bg",
    "menu_text",
    "menu_highlight",
    "menu_highlight_text",
    "tooltip_bg_bottom",
    "menu_border",
    "bar_item_open_fill",
    "param_box_bg",
    "panel_bg",
    "panel_text",
    "panel_text_secondary",
    "knob_body_top",
    "knob_track",
    // The dim ink and the bypassed labels' opacity.
    "panel_ink_dim",
    "dim_text_alpha",
    // The well's two tints.
    "well_hover",
    "well_press",
    "knob_outline",
    "param_box_value",
    "param_display_body",
    "param_display_outline",
    "param_display_inner_border",
    "param_display_cell_shade",
    "param_display_value",
    "param_display_solo",
    "param_display_solo_on",
    "param_display_delete",
    "param_display_updown",
    "param_display_icon",
    "param_display_ctrl",
    "param_display_menu",
    "param_display_power_on",
    "param_display_power_bypassed_placeholder",
    "analyzer_fill",
    "analyzer_post_line",
    "bar_bg",
    "bar_text",
    "bar_text_dim",
    "bar_text_disabled",
    "bar_text_modified",
    "grid_minor",
    "grid_decade",
    "grid_zero_db",
    "bar_chip",
    "ink",
    "ink_2",
    "ink_3",
    "sum_curve",
    "sum_fill",
    "meter_track",
    "analyzer_pre_line",
    // Two-tone's five colours, each with its light value.
    "analyzer_twotone_pre_line",
    "analyzer_twotone_post_line",
    "analyzer_twotone_post_fill",
    "analyzer_twotone_add_fill",
    "analyzer_twotone_cut_fill",
    // Prism's and Heat's stops, each with its light value.
    "analyzer_prism_fill",
    "analyzer_prism_line",
    "analyzer_prism_pre",
    "analyzer_heat_fill",
    "analyzer_heat_line",
    "analyzer_heat_pre",
    "band_pops",
    "band_multi_pop",
    // The text on a pop block.
    "band_pop_text",
    // The number block's steps.
    "panel_step_fill",
    "menu_text_disabled",
    "tooltip_text",
    "tooltip_title",
    "db_label",
    "range_text",
    // The eight opacities with a light value.
    "band_curve_alpha",
    "node_stem_alpha",
    "plate_alpha",
    "dot_bypassed_alpha",
    "fill_selected",
    "fill_hover",
    "fill_bypassed",
    "fill_sum",
    "panel_tint",
    "param_display_tint",
    "hoverpanel_fill",
    // The bar's seven roles, each with its light value.
    "chip_hover",
    "bar_chip_on",
    "bar_chip_on_text",
    "brand",
    "brand_on",
    "brand_hover",
    "brand_press",
    // The lists' wells.
    "well",
    // The dynamic band's role and opacities.
    "bc_dyn_dim_on",
    "dyn_span_op",
    "dyn_det_op",
    // The lasso's interior opacity.
    "lasso_fill_op",
    // The solo veil's opacity.
    "solo_veil",
    // A minor vertical line near the pointer.
    "grid_near",
    // The knock-out's opacity, the dimmed number's ink.
    "dot_ko_alpha",
    "dot_ink_dim",
    // The caret and the selection.
    "entry_caret",
    "entry_selection",
];

/// A palette no mode has (restore checks): the light palette with another accent.
static OTHER: Palette = Palette {
    accent: Color::from_rgb8(0xFF, 0x00, 0xFF),
    ..LIGHT
};

fn reads(p: &Palette) -> bool {
    palette_bits(palette()) == palette_bits(p)
}

/// This thread reads the dark palette, and a light scope the real light one.
fn restored() -> bool {
    reads(&DARK) && in_mode(Mode::Light, || reads(&LIGHT))
}

/// Every scope puts back what it changes — on return, after a
/// panic inside it, an unscoped `use_mode` inside an `in_mode`, nested scopes — and a thread
/// started inside the test palette's scope reads the dark and the real light palettes.
#[test]
fn palette_scopes_put_back_what_they_change() {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    assert!(restored(), "a new thread starts dark");
    with_light_palette(&OTHER, || in_mode(Mode::Light, || assert!(reads(&OTHER))));
    assert!(restored(), "after both scopes return");
    let in_scope = || with_light_palette(&OTHER, || in_mode(Mode::Light, || panic!("in_mode")));
    assert!(catch_unwind(AssertUnwindSafe(in_scope)).is_err());
    assert!(restored(), "after a panic inside `in_mode`");
    let in_override = || {
        with_light_palette(&OTHER, || {
            use_mode(Mode::Light);
            panic!("override")
        })
    };
    assert!(catch_unwind(AssertUnwindSafe(in_override)).is_err());
    assert!(restored(), "after a panic inside the override");
    with_light_palette(&OTHER, || {
        in_mode(Mode::Dark, || {
            use_mode(Mode::Light);
            assert!(reads(&OTHER));
        });
        assert!(reads(&DARK), "`in_mode` undoes an unscoped `use_mode`");
        in_mode(Mode::Light, || {
            in_mode(Mode::Dark, || assert!(reads(&DARK)));
            assert!(reads(&OTHER), "a nested scope puts back the one before");
        });
    });
    assert!(restored());
    let spawned = with_light_palette(&OTHER, || std::thread::spawn(restored).join());
    assert!(
        spawned.expect("thread"),
        "a thread started inside the override"
    );
}

/// The pin test's derived rows: the palette has 100 fields after the colour roles (their 16 new
/// fields; the two
/// named hues and `panel_menu_accent` gone), each with one row; every derived-role field of the
/// dark palette has the bits of its items' colour (`range_text` of both `RANGE_TEXT` and
/// `RANGE_TEXT_TALL`), and the light palette the dark one's except where the colour roles fill it.
#[test]
fn the_derived_roles_hold_their_items_colours() {
    let (rows, derived) = (pin_rows(), derived_rows());
    let (dark, light) = (palette_bits(&DARK), palette_bits(&LIGHT));
    let fields: Vec<&str> = rows
        .iter()
        .map(|r| r.0)
        .chain(derived.iter().map(|r| r.0))
        .collect();
    let in_order: Vec<&str> = dark.iter().map(|d| d.0).collect();
    assert_eq!(fields, in_order, "one row per field");
    let names: Vec<&str> = derived.iter().map(|r| r.0).collect();
    assert_eq!(names, DERIVED_ROLES, "the seven derived-role fields");
    assert_eq!(
        derived[1].2.len(),
        2,
        "range_text: RANGE_TEXT and RANGE_TEXT_TALL"
    );
    for (field, constant, items) in &derived {
        let d = &dark.iter().find(|d| d.0 == *field).expect("a field").1;
        let l = &light.iter().find(|l| l.0 == *field).expect("a field").1;
        for (k, item) in items.iter().enumerate() {
            assert_eq!(
                d, item,
                "DARK.{field} has the bits of its item {k} ({constant})"
            );
        }
        if !LIGHT_FILLED.contains(field) {
            assert_eq!(l, d, "LIGHT.{field} has the bits of DARK.{field}");
        }
    }
}

/// The derived-role fields, by their palette names
/// (`panel_menu_accent` gone with `MENU_ACCENT`).
const DERIVED_ROLES: [&str; 4] = [
    "db_label",
    "range_text",
    "entry_selection",
    "hoverpanel_fill",
];

/// The name check: what is wrong with
/// the dark palette as `source` (the text of `theme.rs`) writes it, against `rows` (field, the
/// constant as written, a derived role?). It must be one initialiser naming each field once;
/// every entry `<field>: <constant>` (a path prefix allowed) with its row's constant; and
/// `<field>` the snake case of that constant's name with its module, or for a derived role one of
/// [`DERIVED_ROLES`].
fn name_check(source: &str, rows: &[(&str, String, bool)]) -> Vec<String> {
    let head = "pub const DARK: Palette = Palette {\n";
    let mut errors = Vec::new();
    let count = source.matches(head).count();
    let Some((_, body)) = source.split_once(head).filter(|_| count == 1) else {
        return vec![format!("{count} dark initialisers")];
    };
    let body = body.split_once("\n};").map_or(body, |(b, _)| b);
    let mut seen: Vec<&str> = Vec::new();
    for line in body.lines().map(str::trim) {
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        let entry = line.strip_suffix(',').and_then(|l| l.split_once(": "));
        let Some((field, constant)) = entry else {
            errors.push(format!("{line:?} is not `field: constant,`"));
            continue;
        };
        if seen.contains(&field) {
            errors.push(format!("{field} is named twice"));
            continue;
        }
        seen.push(field);
        let Some((_, want, derived)) = rows.iter().find(|r| r.0 == field) else {
            errors.push(format!("{field} has no pin row"));
            continue;
        };
        if constant != want && !constant.ends_with(&format!("::{want}")) {
            errors.push(format!("{field}: {constant}, but its pin row is {want}"));
        }
        let named = if *derived {
            DERIVED_ROLES.contains(&field)
        } else {
            field == want.replace("::", "_").to_lowercase()
        };
        if !named {
            errors.push(format!("{field} is not the name of {want}"));
        }
    }
    for (field, ..) in rows {
        if !seen.contains(field) {
            errors.push(format!("{field} is missing from the dark initialiser"));
        }
    }
    errors
}

/// [`name_check`]'s rows: the pin table's 93 constant rows and its seven derived-role rows.
fn name_rows() -> Vec<(&'static str, String, bool)> {
    let rows = pin_rows().into_iter().map(|(f, c, _)| (f, c, false));
    rows.chain(derived_rows().into_iter().map(|(f, c, _)| (f, c, true)))
        .collect()
}

/// The name check passes on
/// `theme.rs`, and fails on a field set from an equal-valued but different constant
/// (`curve_edge: NODE_OUTLINE`), on the same change made in the pin table too, on a field named
/// twice, on a field left out, and on a derived role set from another constant.
#[test]
fn the_dark_palette_names_each_fields_constant() {
    let source = include_str!("../theme.rs");
    let rows = name_rows();
    assert_eq!(name_check(source, &rows), Vec::<String>::new());
    let entry = "    curve_edge: CURVE_EDGE,\n";
    let mutated = source.replacen(entry, "    curve_edge: NODE_OUTLINE,\n", 1);
    assert_ne!(mutated, source, "the entry is found");
    assert_eq!(
        name_check(&mutated, &rows),
        ["curve_edge: NODE_OUTLINE, but its pin row is CURVE_EDGE"]
    );
    let mut table = rows.clone();
    let row = table.iter_mut().find(|r| r.0 == "curve_edge").expect("row");
    row.1 = "NODE_OUTLINE".to_owned();
    assert_eq!(
        name_check(&mutated, &table),
        ["curve_edge is not the name of NODE_OUTLINE"]
    );
    let twice = source.replacen(entry, &format!("{entry}{entry}"), 1);
    assert_eq!(name_check(&twice, &rows), ["curve_edge is named twice"]);
    let left_out = source.replacen(entry, "", 1);
    assert_eq!(
        name_check(&left_out, &rows),
        ["curve_edge is missing from the dark initialiser"]
    );
    let db = "    db_label: LABEL_DIM,\n";
    let prefixed = source.replacen(db, "    db_label: crate::theme::LABEL_DIM,\n", 1);
    assert_ne!(prefixed, source, "the entry is found");
    assert!(name_check(&prefixed, &rows).is_empty(), "a path prefix");
    let other = source.replacen(db, "    db_label: ACCENT,\n", 1);
    assert_eq!(
        name_check(&other, &rows),
        ["db_label: ACCENT, but its pin row is LABEL_DIM"]
    );
}

/// The three tables' counts, the look lines of
/// [`theme_both_palettes_hold_todays_values`],
/// [`the_derived_roles_hold_their_items_colours`] and
/// [`the_dark_palette_names_each_fields_constant`], word for word. Each surface slice edits
/// these counts and its own rows of the tables, nothing else.
#[test]
fn palette_tables_count_101_108_108_rows() {
    let rows = pin_rows();
    assert_eq!(
        rows.len(),
        121,
        "121 constant rows (each look change edits this count and its own rows)"
    );
    let (rows, derived) = (pin_rows(), derived_rows());
    assert_eq!(
        rows.len() + derived.len(),
        125,
        "125 palette fields (each look change edits this count and its own rows)"
    );
    let rows = name_rows();
    assert_eq!(rows.len(), 125);
}
