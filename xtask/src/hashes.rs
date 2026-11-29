//! `sauceeq-ui/scenes/HASHES`: golden sha256 of every committed scene render.
//!
//! Format, one entry per line: `<sha256 as 64 lowercase hex>  <scene-id>` (two
//! spaces, as `sha256sum` prints). `#` starts a comment line; blank lines are
//! ignored. Anything else is an error naming the 1-based line number.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context as _, Result, bail};
use sha2::{Digest as _, Sha256};

/// Directory of the committed scene renders (`<scene-id>/sauceeq.png`) and HASHES, relative to
/// the workspace root.
pub const SCENES_DIR: &str = "sauceeq-ui/scenes";
/// Path of the HASHES file relative to the workspace root.
pub const HASHES_PATH: &str = "sauceeq-ui/scenes/HASHES";

/// One parsed entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub sha256: String,
    pub id: String,
}

/// Parses HASHES text. Duplicate ids are an error (which line would win is ambiguous).
pub fn parse(text: &str) -> Result<Vec<Entry>, String> {
    let mut entries: Vec<Entry> = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let n = index + 1;
        let line = raw.trim_end();
        if line.trim_start().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let Some((hash, id)) = line.split_once("  ") else {
            return Err(format!(
                "HASHES line {n}: expected `<sha256>  <scene-id>`, got `{line}`"
            ));
        };
        if hash.len() != 64 || !hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(format!(
                "HASHES line {n}: `{hash}` is not 64 lowercase hex digits"
            ));
        }
        if id.is_empty() || id.chars().any(char::is_whitespace) {
            return Err(format!("HASHES line {n}: bad scene id `{id}`"));
        }
        if entries.iter().any(|e| e.id == id) {
            return Err(format!("HASHES line {n}: duplicate scene id `{id}`"));
        }
        entries.push(Entry {
            sha256: hash.to_owned(),
            id: id.to_owned(),
        });
    }
    Ok(entries)
}

/// Lowercase hex sha256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Lowercase hex sha256 of the file at `path`.
pub fn sha256_file(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(sha256_hex(&bytes))
}

/// Returns `text` with the entries for `new` replaced in place (comments, blank
/// lines and order kept); ids not present yet are appended at the end.
pub fn rewrite(text: &str, new: &BTreeMap<String, String>) -> Result<String, String> {
    parse(text)?;
    let mut done = std::collections::BTreeSet::new();
    let mut out = String::with_capacity(text.len() + 80 * new.len());
    for raw in text.lines() {
        let id = raw
            .split_once("  ")
            .filter(|_| !raw.trim_start().starts_with('#'))
            .map(|(_, id)| id.trim_end());
        match id.and_then(|id| new.get_key_value(id)) {
            Some((id, sha)) => {
                let _ = writeln!(out, "{sha}  {id}");
                done.insert(id.clone());
            }
            None => {
                out.push_str(raw);
                out.push('\n');
            }
        }
    }
    for (id, sha) in new {
        if !done.contains(id) {
            let _ = writeln!(out, "{sha}  {id}");
        }
    }
    Ok(out)
}

/// `cargo xtask hashes --update <scene>…`: hashes each committed
/// `sauceeq-ui/scenes/<id>/sauceeq.png` and rewrites its HASHES line.
pub fn command(root: &Path, args: &[String]) -> Result<()> {
    let Some((flag, ids)) = args.split_first() else {
        bail!("usage: cargo xtask hashes --update <scene-id>…");
    };
    if flag != "--update" || ids.is_empty() {
        bail!("usage: cargo xtask hashes --update <scene-id>…");
    }
    let path = root.join(HASHES_PATH);
    let text = std::fs::read_to_string(&path).with_context(|| format!("reading {HASHES_PATH}"))?;
    let mut new = BTreeMap::new();
    for id in ids {
        let png = root.join(SCENES_DIR).join(id).join("sauceeq.png");
        new.insert(id.clone(), sha256_file(&png)?);
    }
    let updated = rewrite(&text, &new).map_err(anyhow::Error::msg)?;
    std::fs::write(&path, updated).with_context(|| format!("writing {HASHES_PATH}"))?;
    for (id, sha) in &new {
        println!("{sha}  {id}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "688683570a7e705d0d8ea533dba8a0cfc51a294a5aee4fb34646357c5bc4cbea";
    const B: &str = "a0ea0f2a2dd67263b4c06fb4dcf69c3ccd1195258af99aedbc9f71c8452defab";

    #[test]
    fn hashes_file_sits_in_the_scenes_dir() {
        assert_eq!(HASHES_PATH, format!("{SCENES_DIR}/HASHES"));
        assert!(crate::workspace_root().join(HASHES_PATH).is_file());
    }

    #[test]
    fn parses_entries_skipping_comments_and_blank_lines() {
        let text =
            format!("# header\n\n{A}  chrome-states\n   \n  # indented\n{B}  default-empty\n");
        let entries = parse(&text).expect("valid");
        assert_eq!(
            entries,
            vec![
                Entry {
                    sha256: A.into(),
                    id: "chrome-states".into()
                },
                Entry {
                    sha256: B.into(),
                    id: "default-empty".into()
                },
            ]
        );
    }

    #[test]
    fn malformed_lines_report_their_line_number() {
        let cases = [
            (format!("# c\n{A} chrome-states\n"), "line 2"),
            (format!("\n\n{}  x\n", &A[..63]), "line 3"),
            (format!("{}  x\n", A.to_uppercase()), "line 1"),
            (format!("{A}  \n"), "line 1"),
            (format!("{A}  a b\n"), "line 1"),
            (format!("{A}  x\n# c\n{B}  x\n"), "line 3"),
            ("garbage\n".to_owned(), "line 1"),
        ];
        for (text, want) in cases {
            let err = parse(&text).expect_err(&text);
            assert!(err.contains(want), "{text:?}: {err}");
        }
    }

    #[test]
    fn committed_hashes_file_parses() {
        // The run-time checkout, as `workspace_root`.
        let root = crate::workspace_root();
        let text = std::fs::read_to_string(root.join(HASHES_PATH)).expect("HASHES exists");
        let entries = parse(&text).expect("committed HASHES is valid");
        assert!(entries.len() >= 5, "{entries:?}");
    }

    #[test]
    fn sha256_known_answer() {
        // FIPS 180-2 appendix B.1 test vector.
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn rewrite_replaces_in_place_and_appends_new_ids() {
        let text = format!("# keep\n{A}  one\n\n{A}  two\n");
        let new = BTreeMap::from([
            ("two".to_owned(), B.to_owned()),
            ("three".to_owned(), B.to_owned()),
        ]);
        let out = rewrite(&text, &new).expect("ok");
        assert_eq!(out, format!("# keep\n{A}  one\n\n{B}  two\n{B}  three\n"));
        assert!(rewrite("bad\n", &new).is_err());
    }
}
