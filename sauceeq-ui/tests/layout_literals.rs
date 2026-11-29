//! Positions and sizes written inline get names.
//!
//! - [`named_layout_values_are_bit_identical`] pins the 10 values the slice names to the
//!   literals they replace, bit for bit.
//! - [`layout_literals_live_in_constants`] keeps the one rule that holds for the whole crate: no
//!   all-number point, vector, size or rectangle is written outside a `const` / `static` item.
//!   It is a floor, not the whole rule: a place inside an expression, a helper call, a
//!   tuple, a size passed to another call and arithmetic in general are not caught.
//!
//! An integration test (like `boundaries.rs`), so it shares no file with `theme/tests.rs`.

use std::path::{Path, PathBuf};

use sauceeq_ui::graph::draw::nodes;
use sauceeq_ui::widgets::tooltip;
use sauceeq_ui::{panel, scenes};

/// The 10 named values keep the bits of the literals they
/// replace, and so do the two derived forms written at the sites (`2.0 * PANEL_BODY_PAD` for the
/// `+ 1.0` of the panel body's width and of `MIRROR`, `VEIL_TICK_WIDTH / 2.0` for the tick veil's
/// `o.x - 1.0`). Expected values: the literals at the base `c801275c` (the slice's table rows 1-8
/// and "Named beyond the 53"). `f32::to_bits`, so -0.0 and +0.0 differ. `PANEL_BODY_PAD` and its
/// derived form are checked in the crate's test-only tree, where its test-only file is in reach.
#[test]
fn named_layout_values_are_bit_identical() {
    let points = [
        (
            "scenes::BELL1_SELECTED_AT",
            scenes::BELL1_SELECTED_AT,
            [664.0_f32, 225.0],
        ),
        (
            "scenes::HOVER_PREVIEW_1K_PLUS6_AT",
            scenes::HOVER_PREVIEW_1K_PLUS6_AT,
            [663.0, 165.0],
        ),
        (
            "scenes::HOVER_PREVIEW_FAR_LEFT_AT",
            scenes::HOVER_PREVIEW_FAR_LEFT_AT,
            [30.0, 276.0],
        ),
        (
            "scenes::BELL1_HOVER_AT",
            scenes::BELL1_HOVER_AT,
            [664.0, 165.0],
        ),
    ];
    for (name, at, [x, y]) in points {
        assert_eq!(at.x.to_bits(), x.to_bits(), "{name}.x");
        assert_eq!(at.y.to_bits(), y.to_bits(), "{name}.y");
    }
    let offset = tooltip::SHADOW_OFFSET;
    assert_eq!(
        offset.x.to_bits(),
        0.0_f32.to_bits(),
        "tooltip::SHADOW_OFFSET.x is +0.0"
    );
    assert_eq!(
        offset.y.to_bits(),
        1.0_f32.to_bits(),
        "tooltip::SHADOW_OFFSET.y"
    );

    let tick = panel::constants::VEIL_TICK_WIDTH;
    let scalars = [
        ("graph::draw::nodes::STEM_WIDTH", nodes::STEM_WIDTH, 1.0_f32),
        ("panel::constants::VEIL_TICK_WIDTH", tick, 2.0),
        ("panel::constants::VEIL_TICK_WIDTH / 2.0", tick / 2.0, 1.0),
        (
            "panel::constants::VEIL_OUTLINE_PX",
            panel::constants::VEIL_OUTLINE_PX,
            0.0,
        ),
        ("widgets::tooltip::SHADOW_BLUR", tooltip::SHADOW_BLUR, 3.0),
    ];
    for (name, value, literal) in scalars {
        assert_eq!(value.to_bits(), literal.to_bits(), "{name}");
    }
}

/// Every `.rs` file under `dir`, recursively, in sorted order.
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
/// removed (`#[cfg(not(test))]` is product code).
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

/// The directory a file's `mod NAME;` resolves in: `src/` for `lib.rs`, the file's own
/// directory for a `mod.rs`, `<dir>/<stem>/` for any other file.
fn module_dir(file: &Path) -> PathBuf {
    let parent = file.parent().expect("file has a directory");
    match file.file_name().and_then(|n| n.to_str()) {
        Some("lib.rs" | "mod.rs") => parent.to_path_buf(),
        _ => parent.join(file.file_stem().expect("file has a stem")),
    }
}

/// `text` with every inline test module blanked: from a test attribute line followed by an
/// inline `mod NAME {` line to the first later line that is exactly the attribute line's
/// indentation followed by `}` (to the end of the file if there is none); the scan goes on
/// after it. Blanked lines stay, so line numbers hold.
fn without_test_modules(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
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
        code.push(lines[i]);
        i += 1;
    }
    code.join("\n")
}

/// Whether byte `c` can be part of an identifier.
fn ident_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// `code` with every `//` comment (to the end of its line) and the contents of every string
/// literal (plain, byte and raw) blanked to spaces. Newlines stay, so byte offsets and line
/// numbers hold. A character literal is stepped over whole, so `'"'` opens no string.
fn blank_comments_and_strings(code: &str) -> String {
    let b = code.as_bytes();
    let mut out = b.to_vec();
    let blank = |out: &mut Vec<u8>, from: usize, to: usize| {
        for byte in &mut out[from..to] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    };
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                let end = b[i..]
                    .iter()
                    .position(|&c| c == b'\n')
                    .map_or(b.len(), |n| i + n);
                blank(&mut out, i, end);
                i = end;
            }
            b'"' => {
                let mut j = i + 1;
                while j < b.len() && b[j] != b'"' {
                    j += if b[j] == b'\\' { 2 } else { 1 };
                }
                let end = j.min(b.len());
                blank(&mut out, i + 1, end);
                i = end + 1;
            }
            b'r' => {
                // A raw string: the identifier ending here is exactly `r` or `br`, then `#…#"`.
                let start = (0..i)
                    .rev()
                    .find(|&s| !ident_byte(b[s]))
                    .map_or(0, |s| s + 1);
                let mut j = i + 1;
                while b.get(j) == Some(&b'#') {
                    j += 1;
                }
                let raw = matches!(&b[start..=i], b"r" | b"br") && b.get(j) == Some(&b'"');
                if !raw {
                    i += 1;
                    continue;
                }
                let hashes = j - i - 1;
                let mut close = b"\"".to_vec();
                close.extend(std::iter::repeat_n(b'#', hashes));
                let end = b[j + 1..]
                    .windows(close.len())
                    .position(|w| w == close.as_slice())
                    .map_or(b.len(), |n| j + 1 + n);
                blank(&mut out, j + 1, end);
                i = (end + close.len()).min(b.len());
            }
            b'\'' => {
                // A character literal (`'x'`, `'\n'`, `'\''`, `'\u{…}'`), else a lifetime or label.
                if b.get(i + 1) == Some(&b'\\') {
                    let from = (i + 3).min(b.len());
                    let end = b[from..]
                        .iter()
                        .position(|&c| c == b'\'')
                        .map_or(b.len(), |n| from + n);
                    blank(&mut out, i + 1, end);
                    i = end + 1;
                } else {
                    let width = code[i + 1..].chars().next().map_or(0, char::len_utf8);
                    if width > 0 && b.get(i + 1 + width) == Some(&b'\'') {
                        blank(&mut out, i + 1, i + 1 + width);
                        i += 2 + width;
                    } else {
                        i += 1;
                    }
                }
            }
            _ => i += 1,
        }
    }
    String::from_utf8(out).expect("blanking keeps UTF-8: it replaces whole runs at ASCII bounds")
}

/// The byte ranges of every named region in `code`: from `const NAME:` or `static NAME:`
/// (NAME starts with an uppercase letter or `_`; `const fn` is not one) to the `;` that ends it
/// at bracket depth 0.
fn named_regions(code: &str) -> Vec<(usize, usize)> {
    let b = code.as_bytes();
    let mut regions = Vec::new();
    for keyword in ["const", "static"] {
        for (at, _) in code.match_indices(keyword) {
            if at > 0 && ident_byte(b[at - 1]) {
                continue;
            }
            let after = &code[at + keyword.len()..];
            let name = after.trim_start();
            if name.len() == after.len() {
                continue; // `constant`, `const_`: no space after the keyword.
            }
            let end = name
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(name.len());
            let (ident, tail) = name.split_at(end);
            let starts_named = ident
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_uppercase() || c == '_');
            if !starts_named || !tail.trim_start().starts_with(':') {
                continue;
            }
            let mut depth = 0i32;
            let mut stop = b.len();
            for (j, &c) in b.iter().enumerate().skip(at) {
                match c {
                    b'(' | b'[' | b'{' => depth += 1,
                    b')' | b']' | b'}' => depth -= 1,
                    b';' if depth == 0 => {
                        stop = j + 1;
                        break;
                    }
                    _ => {}
                }
                if depth < 0 {
                    stop = j;
                    break;
                }
            }
            regions.push((at, stop));
        }
    }
    regions
}

/// The end of the number literal starting at `b[i]` (a digit):
/// `[0-9][0-9_]*(\.[0-9_]*)?([eE][+-]?[0-9]+)?`, then an optional `f32` / `f64` / `_f32` /
/// `_f64`.
fn number_end(b: &[u8], mut i: usize) -> usize {
    let digits = |b: &[u8], mut i: usize| {
        while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'_') {
            i += 1;
        }
        i
    };
    i = digits(b, i + 1);
    if b.get(i) == Some(&b'.') {
        i = digits(b, i + 1);
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(b.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        if b.get(j).is_some_and(u8::is_ascii_digit) {
            while b.get(j).is_some_and(u8::is_ascii_digit) {
                j += 1;
            }
            i = j;
        }
    }
    for suffix in [&b"_f32"[..], b"_f64", b"f32", b"f64"] {
        if b[i..].starts_with(suffix) {
            return i + suffix.len();
        }
    }
    i
}

/// Whether `text` is not empty and holds only number literals, whitespace and `+ - * / ( ) ,`;
/// with `fields`, also the field names `x:`, `y:`, `width:`, `height:`.
fn all_numbers(text: &str, fields: bool) -> bool {
    let b = text.as_bytes();
    if text.trim().is_empty() {
        return false;
    }
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() || b"+-*/(),".contains(&c) {
            i += 1;
        } else if c.is_ascii_digit() {
            i = number_end(b, i);
        } else if fields && c.is_ascii_alphabetic() {
            let end = (i..b.len()).find(|&j| !ident_byte(b[j])).unwrap_or(b.len());
            let rest = text[end..].trim_start();
            if !matches!(&text[i..end], "x" | "y" | "width" | "height") || !rest.starts_with(':') {
                return false;
            }
            i = b.len() - rest.len() + 1;
        } else {
            return false;
        }
    }
    true
}

/// The value of an all-number argument (`+ - * /`, unary signs, parentheses), or `None`.
fn eval(text: &str) -> Option<f64> {
    fn expr(b: &[u8], i: &mut usize) -> Option<f64> {
        let mut v = term(b, i)?;
        loop {
            skip(b, i);
            match b.get(*i) {
                Some(b'+') => {
                    *i += 1;
                    v += term(b, i)?;
                }
                Some(b'-') => {
                    *i += 1;
                    v -= term(b, i)?;
                }
                _ => return Some(v),
            }
        }
    }
    fn term(b: &[u8], i: &mut usize) -> Option<f64> {
        let mut v = unary(b, i)?;
        loop {
            skip(b, i);
            match b.get(*i) {
                Some(b'*') => {
                    *i += 1;
                    v *= unary(b, i)?;
                }
                Some(b'/') => {
                    *i += 1;
                    v /= unary(b, i)?;
                }
                _ => return Some(v),
            }
        }
    }
    fn unary(b: &[u8], i: &mut usize) -> Option<f64> {
        skip(b, i);
        match b.get(*i)? {
            b'-' => {
                *i += 1;
                Some(-unary(b, i)?)
            }
            b'+' => {
                *i += 1;
                unary(b, i)
            }
            b'(' => {
                *i += 1;
                let v = expr(b, i)?;
                skip(b, i);
                if b.get(*i) != Some(&b')') {
                    return None;
                }
                *i += 1;
                Some(v)
            }
            c if c.is_ascii_digit() => {
                let end = number_end(b, *i);
                let digits: String = std::str::from_utf8(&b[*i..end])
                    .ok()?
                    .trim_end_matches("f32")
                    .trim_end_matches("f64")
                    .chars()
                    .filter(|&c| c != '_')
                    .collect();
                *i = end;
                digits.parse().ok()
            }
            _ => None,
        }
    }
    fn skip(b: &[u8], i: &mut usize) {
        while b.get(*i).is_some_and(u8::is_ascii_whitespace) {
            *i += 1;
        }
    }
    let b = text.as_bytes();
    let mut i = 0;
    let v = expr(b, &mut i)?;
    skip(b, &mut i);
    (i == b.len()).then_some(v)
}

/// The index of the bracket matching the opening one at `b[open]`.
fn matching(b: &[u8], open: usize) -> Option<usize> {
    let (up, down) = match b[open] {
        b'(' => (b'(', b')'),
        b'{' => (b'{', b'}'),
        _ => return None,
    };
    let mut depth = 0usize;
    for (j, &c) in b.iter().enumerate().skip(open) {
        if c == up {
            depth += 1;
        } else if c == down {
            depth -= 1;
            if depth == 0 {
                return Some(j);
            }
        }
    }
    None
}

/// Whether an all-number `Point::new` / `Vector::new` argument list is the origin or a unit
/// direction: (0, 0), (1, 0), (−1, 0), (0, 1) or (0, −1).
fn origin_or_unit(args: &str) -> bool {
    let mut parts: Vec<&str> = Vec::new();
    let mut depth = 0i32;
    let mut from = 0;
    for (j, c) in args.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&args[from..j]);
                from = j + 1;
            }
            _ => {}
        }
    }
    parts.push(&args[from..]);
    if parts.last().is_some_and(|p| p.trim().is_empty()) {
        parts.pop(); // A trailing comma (rustfmt's multi-line form).
    }
    let [x, y] = parts.as_slice() else {
        return false;
    };
    let (Some(x), Some(y)) = (eval(x), eval(y)) else {
        return false;
    };
    [(0.0, 0.0), (1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)].contains(&(x, y))
}

/// The hits in `code` (comments, strings and test modules already blanked) as byte offsets of
/// their constructions, and the number of exempt origin / unit constructions.
fn hits(code: &str) -> (Vec<usize>, usize) {
    let b = code.as_bytes();
    let regions = named_regions(code);
    let named = |at: usize| regions.iter().any(|&(from, to)| (from..to).contains(&at));
    let mut found = Vec::new();
    let mut exempt = 0;
    for pat in ["Point::new(", "Vector::new(", "Size::new("] {
        for (at, _) in code.match_indices(pat) {
            let open = at + pat.len() - 1;
            let Some(close) = matching(b, open) else {
                continue;
            };
            let args = &code[open + 1..close];
            if named(at) || !all_numbers(args, false) {
                continue;
            }
            if pat != "Size::new(" && origin_or_unit(args) {
                exempt += 1;
            } else {
                found.push(at);
            }
        }
    }
    for (at, pat) in code.match_indices("Rectangle {") {
        let open = at + pat.len() - 1;
        let Some(close) = matching(b, open) else {
            continue;
        };
        if !named(at) && all_numbers(&code[open + 1..close], true) {
            found.push(at);
        }
    }
    found.sort_unstable();
    (found, exempt)
}

/// `hits` of a snippet as it is scanned: comments and strings blanked first.
fn snippet_hits(snippet: &str) -> usize {
    hits(&blank_comments_and_strings(&without_test_modules(snippet)))
        .0
        .len()
}

/// No all-number point, vector,
/// size or rectangle outside a constant. Rules ("Source scan"): (1) every `.rs`
/// file under `src/`, `theme.rs` and `theme/` included; (2) test-only files: `mod NAME;` directly
/// after a test attribute (a `#[cfg(` line that still names `test` once every `not(test)` is
/// removed) marks `NAME.rs` and `NAME/`, an inline test `mod NAME {` marks `NAME/`, both in the
/// declaring module's directory; (3) an inline test module is skipped from its attribute to the
/// first later line that is the attribute's indentation followed by `}` (to the end of the file
/// if there is none), and the scan goes on after it; (4) `//` comments and the contents of string
/// literals are blanked; (5) named regions, `const NAME:` / `static NAME:` (NAME uppercase or `_`
/// first) to the `;` ending it at bracket depth 0, are not scanned; (6) a hit is a `Point::new(`,
/// `Vector::new(` or `Size::new(` whose arguments (to the matching `)`, across lines) are not
/// empty and hold only number literals, whitespace and `+ - * / ( ) ,`, or a `Rectangle {` whose
/// fields hold only these and `x:`, `y:`, `width:`, `height:`; (7) a point or vector at (0, 0),
/// (1, 0), (−1, 0), (0, 1) or (0, −1) is exempt (the origin and the unit directions); (8) it fails
/// on any hit (listing `file:line`), on fewer than 100 files scanned, and on a failed matcher
/// self-check.
#[test]
fn layout_literals_live_in_constants() {
    // The matcher itself (rule 8's self-checks, then the blanking and region rules).
    for (snippet, expected) in [
        ("let p = Point::new(3.0, 4.0);", 1),
        ("let p = Point::new(x, 4.0);", 0),
        ("const P: Point = Point::new(3.0, 4.0);", 0),
        ("let up = Vector::new(0.0, -1.0);", 0),
        ("let s = Size::new(\n    3.0,\n    4.0,\n);", 1),
        ("let s = Size::new(\n    3.0,\n    w,\n);", 0),
        (
            "let r = Rectangle { x: 1.0, y: 2.0, width: 3.0, height: 4.0 };",
            1,
        ),
        (
            "let r = Rectangle {\n    x: 1.0,\n    y: 2.0,\n    width: w,\n    height: 4.0,\n};",
            0,
        ),
        ("let r = Rectangle { x: 1.0, ..base };", 0),
        ("let v = Vector::new(1_f32, -(2.0 / 4.0e1));", 1),
        ("let v = Vector::new(-1.0, 0.0);", 0),
        ("let v = Point::new(0.0, 0.0);", 0),
        ("let s = Size::new(0.0, 0.0);", 1),
        ("let v = Vector::new(1.0, 1.0);", 1),
        ("let p = iced::Point::new(2.0 * 3.0, 4.0);", 1),
        ("let p = Point::new(2.0 * h, 4.0);", 0),
        ("let p = Point::new(o.x - 1.0, top);", 0),
        ("// let p = Point::new(3.0, 4.0);", 0),
        ("let s = \"Point::new(3.0, 4.0)\";", 0),
        ("let s = r#\"Point::new(3.0, 4.0)\"#;", 0),
        (
            "let q = '\"'; let p = Point::new(3.0, 4.0); let s = \"\";",
            1,
        ),
        ("fn f<'a>(x: &'a str) { let p = Point::new(3.0, 4.0); }", 1),
        (
            "pub static AT: [Point; 2] = [Point::new(1.0, 2.0), Point::new(3.0, 4.0)];",
            0,
        ),
        ("const fn at() -> Point {\n    Point::new(3.0, 4.0)\n}", 1),
        (
            "const _: () = assert!(Size::new(1.0, 2.0).width == 1.0);",
            0,
        ),
        (
            "const P: Point = Point::new(1.0, 2.0);\nlet q = Point::new(3.0, 4.0);",
            1,
        ),
        (
            "#[cfg(test)]\nmod tests {\n    fn f() { Point::new(3.0, 4.0); }\n}",
            0,
        ),
        (
            "#[cfg(test)]\nmod tests {\n}\nfn f() { Point::new(3.0, 4.0); }",
            1,
        ),
        (
            "#[cfg(not(test))]\nmod live {\n    fn f() { Point::new(3.0, 4.0); }\n}",
            1,
        ),
    ] {
        assert_eq!(snippet_hits(snippet), expected, "matcher on {snippet:?}");
    }
    for attr in ["#[cfg(test)]", "#[cfg(all(test, feature = \"render\"))]"] {
        assert!(is_test_cfg(attr), "{attr:?} is a test attribute");
    }
    for attr in ["#[cfg(not(test))]", "#[cfg(feature = \"render\")]"] {
        assert!(!is_test_cfg(attr), "{attr:?} is not a test attribute");
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src = root.join("src");
    let mut files = Vec::new();
    rs_files(&src, &mut files);

    // Test-only files and directories, from every test attribute + `mod NAME;` pair (`NAME.rs`,
    // `NAME/`, so `NAME/mod.rs` too) and every test attribute + inline `mod NAME {` pair (`NAME/`,
    // where the `mod X;` lines written inside it resolve).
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

    let mut scanned = 0;
    let mut exempt = 0;
    let mut found = Vec::new();
    for file in &files {
        if test_only.iter().any(|t| file.starts_with(t)) {
            continue;
        }
        scanned += 1;
        let text = std::fs::read_to_string(file).expect("read source file");
        let code = blank_comments_and_strings(&without_test_modules(&text));
        let name = file.strip_prefix(root).expect("under the crate").display();
        let (at, origin_or_unit) = hits(&code);
        exempt += origin_or_unit;
        for i in at {
            found.push(format!("{name}:{}", code[..i].matches('\n').count() + 1));
        }
    }
    eprintln!(
        "layout_literals: {scanned} files scanned, {exempt} origin / unit constructions exempt"
    );
    assert!(
        scanned >= 100,
        "only {scanned} files scanned: wrong source root?"
    );
    assert!(
        found.is_empty(),
        "all-number points, vectors, sizes or rectangles outside a constant (name each in its \
         module's constants):\n{}",
        found.join("\n")
    );
}
