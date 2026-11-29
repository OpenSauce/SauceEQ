//! No build but a test one holds
//! a fallback face, so every character the plug-in draws from its own strings must be in the
//! static faces that draw it ([`STATIC_FACES`]). The strings: every string and char literal of
//! the plug-in's own code (`sauceeq-ui/src` and `sauceeq-dsp/src` without their test files and
//! test modules: menus, labels, units, the bar, help, note names, marks used as text, the
//! readouts' format strings) and the readout formats' output over their ranges. Not reached:
//! text the user types or loads (preset names, typed entries) and the host's own text.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use iced::advanced::graphics::text::cosmic_text::skrifa::{FontRef, MetadataProvider};
use sauceeq_dsp::band::{MAX_BANDS, Slope};
use sauceeq_dsp::units::format as f;

use super::fonts::STATIC_FACES;
use crate::bar::draw::WORDMARK_TEXT;
use crate::bar::layout::HELP_TEXT;

/// Every `.rs` file under `dir`.
fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("read source dir") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            rs_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// `code` with each `#[cfg(test)]` inline `mod NAME {` … `}` blanked (lines kept, so line
/// numbers hold), and the `mod NAME;` files a `#[cfg(test)]` declares (comment and attribute
/// lines may stand between the two), as paths relative to the declaring file's module directory.
fn without_test_modules(code: &str) -> (String, Vec<String>) {
    let lines: Vec<&str> = code.lines().collect();
    let (mut kept, mut declared) = (Vec::new(), Vec::new());
    let mut i = 0;
    while i < lines.len() {
        let attr = lines[i].trim();
        if attr == "#[cfg(test)]" || attr.starts_with("#[cfg(all(test, ") {
            let mut j = i + 1;
            while j < lines.len()
                && (lines[j].trim().starts_with("//") || lines[j].trim().starts_with("#["))
            {
                j += 1;
            }
            let decl = lines.get(j).map_or("", |l| l.trim());
            // Past any visibility: `pub `, `pub(crate) `, `pub(super) `, `pub(in …) `.
            let decl = match decl.split_once("mod ") {
                Some((vis, _)) if vis.is_empty() || vis.starts_with("pub") => &decl[vis.len()..],
                _ => "",
            };
            if let Some(name) = decl.strip_prefix("mod ").and_then(|d| d.strip_suffix(';')) {
                declared.push(name.to_owned());
            } else if decl.starts_with("mod ") && decl.ends_with('{') {
                let indent = &lines[j][..lines[j].len() - lines[j].trim_start().len()];
                let end = (j..lines.len()).find(|&k| lines[k] == format!("{indent}}}"));
                let end = end.expect("a test module closes at its own indent");
                kept.extend(std::iter::repeat_n("", end + 1 - i));
                i = end + 1;
                continue;
            }
        }
        kept.push(lines[i]);
        i += 1;
    }
    (kept.join("\n"), declared)
}

/// The string and char literals of Rust `code`, unescaped, with their 1-based lines; comments
/// and lifetimes are not literals.
fn literals(code: &str) -> Vec<(String, usize)> {
    let c: Vec<char> = code.chars().collect();
    let (mut i, mut line, mut out) = (0, 1, Vec::new());
    let at = |k: usize| c.get(k).copied().unwrap_or('\0');
    while i < c.len() {
        let (ch, next) = (c[i], at(i + 1));
        if ch == '/' && next == '/' {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
        } else if ch == '/' && next == '*' {
            let (mut depth, mut k) = (1, i + 2);
            while depth > 0 && k < c.len() {
                match (c[k], at(k + 1)) {
                    ('/', '*') => (depth, k) = (depth + 1, k + 2),
                    ('*', '/') => (depth, k) = (depth - 1, k + 2),
                    (x, _) => (line, k) = (line + usize::from(x == '\n'), k + 1),
                }
            }
            i = k;
        } else if ch.is_alphanumeric() || ch == '_' {
            let start = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            let ident: String = c[start..i].iter().collect();
            if matches!(ident.as_str(), "r" | "br") && matches!(at(i), '"' | '#') {
                let hashes = (i..c.len()).take_while(|&k| c[k] == '#').count();
                let (open, close) = (i + hashes + 1, format!("\"{}", "#".repeat(hashes)));
                let body: String = c[open..].iter().collect();
                let len = body.find(&close).expect("raw string closes");
                let text: String = body[..len].to_owned();
                out.push((text.clone(), line));
                line += text.matches('\n').count();
                i = open + text.chars().count() + close.len();
            }
        } else if ch == '"' || (ch == '\'' && (next == '\\' || at(i + 2) == '\'')) {
            let (start_line, mut text, mut k) = (line, String::new(), i + 1);
            while c[k] != ch {
                if c[k] == '\\' {
                    let (e, len) = match at(k + 1) {
                        'n' => (Some('\n'), 2),
                        't' => (Some('\t'), 2),
                        'r' => (Some('\r'), 2),
                        '0' => (Some('\0'), 2),
                        'x' => (
                            u8::from_str_radix(&c[k + 2..k + 4].iter().collect::<String>(), 16)
                                .ok()
                                .map(char::from),
                            4,
                        ),
                        'u' => {
                            let close = (k..c.len()).find(|&j| c[j] == '}').expect("\\u{…}");
                            let hex: String = c[k + 3..close].iter().collect();
                            (
                                u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32),
                                close + 1 - k,
                            )
                        }
                        '\n' => {
                            let ws = (k + 1..c.len())
                                .take_while(|&j| c[j].is_whitespace())
                                .count();
                            line += 1;
                            (None, 1 + ws)
                        }
                        other => (Some(other), 2),
                    };
                    text.extend(e);
                    k += len;
                } else {
                    line += usize::from(c[k] == '\n');
                    text.push(c[k]);
                    k += 1;
                }
            }
            out.push((text, start_line));
            i = k + 1;
        } else {
            line += usize::from(ch == '\n');
            i += 1;
        }
    }
    out
}

/// Every character of the plug-in's own literals under `root`'s `src/`, with where it first
/// stands: test files (a path part naming `test`), `#[cfg(test)]` modules and the test-only tree left out.
fn source_characters(root: &Path, crate_name: &str, out: &mut BTreeMap<char, String>) {
    let src = root.join("src");
    let mut files = Vec::new();
    rs_files(&src, &mut files);
    files.sort();
    let mut test_only: Vec<PathBuf> = Vec::new();
    let mut texts = Vec::new();
    for file in &files {
        let (code, declared) = without_test_modules(&std::fs::read_to_string(file).expect("read"));
        let stem = file.file_stem().expect("stem");
        let dir = file.parent().expect("parent");
        let dir = if matches!(stem.to_str(), Some("lib" | "mod")) {
            dir.to_owned()
        } else {
            dir.join(stem)
        };
        for name in declared {
            test_only.extend([dir.join(format!("{name}.rs")), dir.join(name)]);
        }
        texts.push((file, code));
    }
    for (file, code) in texts {
        let rel = file.strip_prefix(&src).expect("under src");
        let rel_text = rel.to_string_lossy().replace('\\', "/");
        if rel_text.contains("test") || test_only.iter().any(|t| file.starts_with(t)) {
            continue;
        }
        for (text, line) in literals(&code) {
            for ch in text.chars().filter(|ch| !ch.is_control()) {
                out.entry(ch)
                    .or_insert_with(|| format!("{crate_name}/src/{rel_text}:{line}"));
            }
        }
    }
}

/// The readout formats' output over their ranges, each character with the call that first gave it.
fn format_characters(out: &mut BTreeMap<char, String>) {
    let mut add = |text: String, call: String| {
        for ch in text.chars() {
            out.entry(ch).or_insert_with(|| call.clone());
        }
    };
    for k in 0..=400 {
        let hz = 1.0 * 10f64.powf(f64::from(k) / 80.0);
        add(f::format_frequency(hz), format!("format_frequency({hz})"));
        add(
            f::format_frequency_short(hz),
            format!("format_frequency_short({hz})"),
        );
        add(
            f::format_scale_label(hz),
            format!("format_scale_label({hz})"),
        );
        add(
            f::format_note(hz).unwrap_or_default(),
            format!("format_note({hz})"),
        );
        let x = f64::from(k) / 400.0;
        add(
            f::format_gain(60.0 * x - 30.0),
            format!("format_gain({})", 60.0 * x - 30.0),
        );
        add(
            f::format_q(0.025 * 1600f64.powf(x)),
            format!("format_q({x})"),
        );
        add(f::format_percent(x), format!("format_percent({x})"));
    }
    for s in (1..=16)
        .map(|k| Slope::DbPerOct(6.0 * k as f32))
        .chain([Slope::Brickwall])
    {
        add(f::format_slope(s), format!("format_slope({s:?})"));
    }
    add(f::format_gain(f64::NAN), "format_gain(NaN)".to_owned());
}

/// Each character of `wanted` that a face of `family` lacks: "U+XXXX 'c' (where) not in face".
fn missing(wanted: &BTreeMap<char, String>, family: &str) -> Vec<String> {
    let faces = STATIC_FACES
        .iter()
        .filter(|(name, ..)| name.starts_with(family));
    let mut out = Vec::new();
    for (name, bytes, _) in faces {
        let map = FontRef::new(bytes).expect("a static face").charmap();
        for (ch, from) in wanted {
            if map.map(*ch).is_none() {
                out.push(format!(
                    "U+{:04X} {ch:?} ({from}) not in {name}",
                    u32::from(*ch)
                ));
            }
        }
    }
    out
}

/// Every character the plug-in draws in Nunito is in each of the four Nunito faces (any text may
/// take any weight's role); the wordmark, the help "?" and the band numbers (Fredoka) are in both
/// Fredoka faces.
#[test]
fn every_drawn_character_is_in_its_static_faces() {
    let ui = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut nunito = BTreeMap::new();
    source_characters(ui, "sauceeq-ui", &mut nunito);
    source_characters(&ui.join("../sauceeq-dsp"), "sauceeq-dsp", &mut nunito);
    // The scan reached the bar's ellipsis (an escape) and the size words' "×" (a format string).
    assert!(
        nunito.contains_key(&'\u{2026}') && nunito.contains_key(&'×'),
        "{nunito:?}"
    );
    format_characters(&mut nunito);
    let mut fredoka = BTreeMap::new();
    let marks = [WORDMARK_TEXT.0, WORDMARK_TEXT.1, HELP_TEXT].map(str::to_owned);
    for text in marks
        .into_iter()
        .chain((1..=MAX_BANDS).map(|n| n.to_string()))
    {
        for ch in text.chars() {
            fredoka.entry(ch).or_insert_with(|| format!("{text:?}"));
        }
    }
    let mut gaps = missing(&nunito, "Nunito");
    gaps.extend(missing(&fredoka, "Fredoka"));
    assert!(
        gaps.is_empty(),
        "{} characters without a glyph:\n{}",
        gaps.len(),
        gaps.join("\n")
    );
}

/// The check's own parts: the scan reads literals, not comments or lifetimes, unescapes, skips a
/// test module; and a character the faces lack is reported (U+23FB, the power symbol, is in no
/// static face).
#[test]
fn the_glyph_check_reads_literals_and_reports_a_gap() {
    let code = "fn a<'l>(x: &'l str) { // \"no\"\n    f(\"A\\u{2026}\", 'b', '\\'', r#\"r\"#);\n}\n\
                #[cfg(all(test, feature = \"render\"))]\npub(super) mod tests {\n    const T: &str = \"t\";\n}\n/* \"c\" */ const Z: &str = \"z\";";
    let (kept, _) = without_test_modules(code);
    let got: Vec<(String, usize)> = literals(&kept);
    let want = [("A\u{2026}", 2), ("b", 2), ("'", 2), ("r", 2), ("z", 8)];
    assert_eq!(got, want.map(|(t, l)| (t.to_owned(), l)));
    let (_, declared) = without_test_modules(
        "#[cfg(test)]\n// note\n#[path = \"x.rs\"]\nmod x;\n#[cfg(test)]\npub(crate) mod y;\n",
    );
    assert_eq!(declared, ["x", "y"]);
    let planted = BTreeMap::from([
        ('\u{23FB}', "planted".to_owned()),
        ('A', "planted".to_owned()),
    ]);
    assert_eq!(
        missing(&planted, "Nunito").len(),
        4,
        "one gap per Nunito face"
    );
    assert_eq!(
        missing(&planted, "Fredoka").len(),
        2,
        "one gap per Fredoka face"
    );
}
