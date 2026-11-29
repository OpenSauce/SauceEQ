//! `cargo xtask verify [--quick]`: every check in one command, a ≤ 15-line table.
//!
//! Steps run in order and never stop early; each one's full output goes to
//! `target/xtask-verify/<step>.log`, whose path is printed only when it fails.
//! Exit code 0 when every step passed, 1 otherwise.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use anyhow::{Context as _, Result, bail};

use crate::hashes::{self, Entry};

/// Longest detail text printed on a table line (keeps the table readable).
const MAX_DETAIL: usize = 180;
/// Failing tests / differing scenes named on one line.
const MAX_NAMED: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Pass,
    Fail,
    Skip,
}

struct Outcome {
    status: Status,
    detail: String,
}

impl Outcome {
    fn pass(detail: impl Into<String>) -> Self {
        Self {
            status: Status::Pass,
            detail: detail.into(),
        }
    }
    fn fail(detail: impl Into<String>) -> Self {
        Self {
            status: Status::Fail,
            detail: detail.into(),
        }
    }
}

/// Runs `cargo <args>` in `root` with stdout + stderr written to `log`.
/// Returns (success, log text).
fn run_cargo(root: &Path, args: &[&str], log: &Path) -> Result<(bool, String)> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let file = std::fs::File::create(log).with_context(|| format!("creating {}", log.display()))?;
    let status = Command::new(&cargo)
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(file.try_clone()?)
        .stderr(file)
        .status()
        .with_context(|| format!("running {cargo} {}", args.join(" ")))?;
    let text = std::fs::read_to_string(log).unwrap_or_default();
    Ok((status.success(), text))
}

/// Files named by `cargo fmt --check` ("Diff in <file>:<line>:" / "… at line N:").
fn fmt_files(log: &str, root: &Path) -> Vec<String> {
    let prefix = format!("{}/", root.display());
    let mut files = BTreeSet::new();
    for line in log.lines() {
        if let Some(rest) = line.strip_prefix("Diff in ") {
            let end = rest.find(".rs").map_or(rest.len(), |i| i + 3);
            let file = &rest[..end];
            files.insert(file.strip_prefix(&prefix).unwrap_or(file).to_owned());
        }
    }
    files.into_iter().collect()
}

/// Compiler/clippy error diagnostics, minus cargo's summary lines.
fn diagnostics(log: &str) -> Vec<&str> {
    log.lines()
        .filter(|l| l.starts_with("error:") || l.starts_with("error["))
        .filter(|l| {
            !(l.starts_with("error: could not compile")
                || l.starts_with("error: aborting due to")
                || l.starts_with("error: process didn't exit")
                || l.starts_with("error: test failed")
                || l.starts_with("error: build failed")
                || l.starts_with("error: 1 target failed")
                || l.contains(" targets failed"))
        })
        .collect()
}

fn clippy_outcome(ok: bool, log: &str) -> Outcome {
    if ok {
        return Outcome::pass("no warnings");
    }
    let diags = diagnostics(log);
    match diags.first() {
        Some(first) => Outcome::fail(format!("{} error(s); first: {first}", diags.len())),
        None => Outcome::fail("cargo clippy failed (no diagnostic parsed)"),
    }
}

/// `outcome` with the features it ran with in front of its detail.
fn with_features(outcome: Outcome, features: &str) -> Outcome {
    Outcome {
        detail: format!("[{features}] {}", outcome.detail),
        ..outcome
    }
}

/// Counts summed over every `test result:` line of a `cargo test` log.
#[derive(Debug, Default, PartialEq, Eq)]
struct TestCounts {
    passed: u64,
    failed: u64,
    ignored: u64,
    binaries: u64,
    failing: Vec<String>,
}

fn parse_test_log(log: &str) -> TestCounts {
    let mut c = TestCounts::default();
    for line in log.lines() {
        if let Some(rest) = line.strip_prefix("test result: ") {
            c.binaries += 1;
            for part in rest.split([';', '.']) {
                let mut words = part.split_whitespace();
                if let (Some(n), Some(what)) = (words.next(), words.next())
                    && let Ok(n) = n.parse::<u64>()
                {
                    match what {
                        "passed" => c.passed += n,
                        "failed" => c.failed += n,
                        "ignored" => c.ignored += n,
                        _ => {}
                    }
                }
            }
        } else if let Some(name) = line
            .strip_prefix("test ")
            .and_then(|l| l.strip_suffix(" ... FAILED"))
        {
            c.failing.push(name.to_owned());
        }
    }
    c
}

fn test_outcome(ok: bool, log: &str) -> Outcome {
    let c = parse_test_log(log);
    let counts = format!(
        "{} passed, {} failed, {} ignored ({} binaries)",
        c.passed, c.failed, c.ignored, c.binaries
    );
    if ok && c.failed == 0 && c.binaries > 0 {
        return Outcome::pass(counts);
    }
    if !c.failing.is_empty() {
        let mut named = c
            .failing
            .iter()
            .take(MAX_NAMED)
            .cloned()
            .collect::<Vec<_>>();
        if c.failing.len() > MAX_NAMED {
            named.push(format!("+{} more", c.failing.len() - MAX_NAMED));
        }
        return Outcome::fail(format!("{counts}; failing: {}", named.join(", ")));
    }
    match diagnostics(log).first() {
        Some(first) => Outcome::fail(format!("build failed: {first}")),
        None => Outcome::fail(format!("cargo test failed; {counts}")),
    }
}

fn short(sha: &str) -> &str {
    &sha[..sha.len().min(8)]
}

/// Every reason the scene renders disagree with HASHES, scene id first.
///
/// `listed` is `scenes::all()` (via `render-scenes --list`); `rendered` and
/// `committed` map scene id to the sha256 of the fresh render and of the
/// committed `sauceeq-ui/scenes/<id>/sauceeq.png` (`None` = file missing).
fn scene_problems(
    entries: &[Entry],
    listed: &[String],
    rendered: &BTreeMap<String, Option<String>>,
    committed: &BTreeMap<String, Option<String>>,
) -> Vec<String> {
    let mut problems = Vec::new();
    for id in listed {
        if !entries.iter().any(|e| &e.id == id) {
            problems.push(format!("{id} has no HASHES line"));
        }
    }
    for e in entries {
        if !listed.contains(&e.id) {
            problems.push(format!("{} in HASHES but not in scenes::all()", e.id));
            continue;
        }
        for (what, map) in [("rendered", rendered), ("committed", committed)] {
            match map.get(&e.id).cloned().flatten() {
                None => problems.push(format!("{} {what} png missing", e.id)),
                Some(actual) if actual != e.sha256 => problems.push(format!(
                    "{} {what} expected {} actual {}",
                    e.id,
                    short(&e.sha256),
                    short(&actual)
                )),
                Some(_) => {}
            }
        }
    }
    problems
}

/// The feature the render steps (clippy, test, scenes) build `sauceeq-ui` with.
const RENDER: &str = "render";

fn scenes_step(root: &Path, log: &Path) -> Result<Outcome> {
    let text = std::fs::read_to_string(root.join(hashes::HASHES_PATH))
        .with_context(|| format!("reading {}", hashes::HASHES_PATH))?;
    let entries = match hashes::parse(&text) {
        Ok(e) => e,
        Err(msg) => return Ok(Outcome::fail(msg)),
    };

    let render = [
        "run",
        "-p",
        "sauceeq-ui",
        "--features",
        RENDER,
        "--bin",
        "render-scenes",
        "--",
    ];
    let list_log = log.with_extension("list.log");
    let list = [&render[..], &["--list"]].concat();
    let (ok, list_text) = run_cargo(root, &list, &list_log)?;
    if !ok {
        return Ok(Outcome::fail("render-scenes --list failed"));
    }
    // `--list` prints `<id>  <w>x<h> @ <scale>`; cargo's own lines start with spaces or are
    // capitalised status words, scene ids are lowercase kebab-case.
    let listed: Vec<String> = list_text
        .lines()
        .filter(|l| l.contains(" @ ") && l.starts_with(|c: char| c.is_ascii_lowercase()))
        .filter_map(|l| l.split_whitespace().next().map(str::to_owned))
        .collect();
    if listed.is_empty() {
        bail!("render-scenes --list printed no scenes");
    }

    let tmp = std::env::temp_dir().join(format!("sauceeq-xtask-verify-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).with_context(|| format!("creating {}", tmp.display()))?;
    let tmp_str = tmp.to_string_lossy().into_owned();
    let ids: Vec<&str> = entries
        .iter()
        .filter(|e| listed.contains(&e.id))
        .map(|e| e.id.as_str())
        .collect();
    let mut args: Vec<&str> = render.to_vec();
    args.extend(["--out-dir", &tmp_str]);
    args.extend(&ids);
    let (render_ok, _) = if ids.is_empty() {
        (true, String::new())
    } else {
        run_cargo(root, &args, log)?
    };

    let sha_of = |path: PathBuf| hashes::sha256_file(&path).ok();
    let mut rendered = BTreeMap::new();
    let mut committed = BTreeMap::new();
    for id in &ids {
        let file = Path::new(id).join("sauceeq.png");
        rendered.insert((*id).to_owned(), sha_of(tmp.join(&file)));
        committed.insert(
            (*id).to_owned(),
            sha_of(root.join(hashes::SCENES_DIR).join(&file)),
        );
    }
    let _ = std::fs::remove_dir_all(&tmp);

    let mut problems = scene_problems(&entries, &listed, &rendered, &committed);
    if !render_ok {
        problems.insert(0, "render-scenes failed".to_owned());
    }
    if problems.is_empty() {
        return Ok(Outcome::pass(format!(
            "{} scenes: rendered + committed png match HASHES",
            ids.len()
        )));
    }
    let n = problems.len();
    problems.truncate(MAX_NAMED);
    if n > MAX_NAMED {
        problems.push(format!("+{} more", n - MAX_NAMED));
    }
    Ok(Outcome::fail(problems.join("; ")))
}

fn truncate(s: &str) -> String {
    if s.chars().count() <= MAX_DETAIL {
        s.to_owned()
    } else {
        let cut: String = s.chars().take(MAX_DETAIL - 1).collect();
        format!("{cut}…")
    }
}

/// Runs every step; returns `true` when all passed.
pub fn command(root: &Path, target_dir: &Path, args: &[String]) -> Result<bool> {
    let quick = match args {
        [] => false,
        [q] if q == "--quick" => true,
        _ => bail!("usage: cargo xtask verify [--quick]"),
    };
    let log_dir = target_dir.join("xtask-verify");
    std::fs::create_dir_all(&log_dir).with_context(|| format!("creating {}", log_dir.display()))?;
    let skip = |why: &str| Outcome {
        status: Status::Skip,
        detail: why.to_owned(),
    };
    // Warnings are errors in every clippy run.
    let clippy_args = |head: &[&'static str]| -> Vec<&'static str> {
        [head, &["--all-targets", "--", "-D", "warnings"]].concat()
    };

    type Step<'a> = (&'a str, Box<dyn Fn(&Path) -> Result<Outcome> + 'a>);
    let steps: Vec<Step> = vec![
        (
            "fmt",
            Box::new(|log| {
                let (ok, text) = run_cargo(root, &["fmt", "--all", "--", "--check"], log)?;
                let files = fmt_files(&text, root);
                Ok(match (ok, files.is_empty()) {
                    (true, _) => Outcome::pass("formatted"),
                    (false, true) => Outcome::fail("cargo fmt --check failed"),
                    (false, false) => {
                        Outcome::fail(format!("{} file(s): {}", files.len(), files.join(", ")))
                    }
                })
            }),
        ),
        (
            "clippy",
            Box::new(|log| {
                let (ok, text) = run_cargo(root, &clippy_args(&["clippy", "--workspace"]), log)?;
                Ok(clippy_outcome(ok, &text))
            }),
        ),
        (
            "clippy-render",
            Box::new(|log| {
                let args = clippy_args(&["clippy", "-p", "sauceeq-ui", "--features", RENDER]);
                let (ok, text) = run_cargo(root, &args, log)?;
                Ok(with_features(clippy_outcome(ok, &text), RENDER))
            }),
        ),
        (
            "test",
            Box::new(|log| {
                // --no-fail-fast only collects every binary's result; strictness is unchanged.
                let (ok, text) = run_cargo(root, &["test", "--workspace", "--no-fail-fast"], log)?;
                Ok(test_outcome(ok, &text))
            }),
        ),
        (
            "test-render",
            Box::new(|log| {
                if quick {
                    return Ok(skip("skipped (--quick)"));
                }
                let args = [
                    "test",
                    "-p",
                    "sauceeq-ui",
                    "--features",
                    RENDER,
                    "--no-fail-fast",
                ];
                let (ok, text) = run_cargo(root, &args, log)?;
                Ok(with_features(test_outcome(ok, &text), RENDER))
            }),
        ),
        ("scenes", Box::new(|log| scenes_step(root, log))),
    ];

    let mut failures = 0;
    for (name, run) in &steps {
        let log = log_dir.join(format!("{name}.log"));
        let t0 = Instant::now();
        let outcome = run(&log).unwrap_or_else(|e| Outcome::fail(format!("xtask error: {e:#}")));
        let secs = t0.elapsed().as_secs();
        let tag = match outcome.status {
            Status::Pass => "PASS",
            Status::Fail => "FAIL",
            Status::Skip => "SKIP",
        };
        println!(
            "{tag:<4}  {name:<13}  {} ({secs}s)",
            truncate(&outcome.detail)
        );
        if outcome.status == Status::Fail {
            failures += 1;
            let shown = log.strip_prefix(root).unwrap_or(&log);
            println!("      log: {}", shown.display());
        }
    }
    if failures == 0 {
        println!("VERIFY PASS");
    } else {
        println!("VERIFY FAIL ({failures})");
    }
    Ok(failures == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "688683570a7e705d0d8ea533dba8a0cfc51a294a5aee4fb34646357c5bc4cbea";
    const WRONG: &str = "0000000000000000000000000000000000000000000000000000000000000000";

    fn entry(sha: &str, id: &str) -> Entry {
        Entry {
            sha256: sha.into(),
            id: id.into(),
        }
    }

    fn map(pairs: &[(&str, Option<&str>)]) -> BTreeMap<String, Option<String>> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.map(str::to_owned)))
            .collect()
    }

    #[test]
    fn matching_scenes_have_no_problems() {
        let entries = [entry(GOOD, "chrome-states")];
        let listed = ["chrome-states".to_owned()];
        let m = map(&[("chrome-states", Some(GOOD))]);
        assert!(scene_problems(&entries, &listed, &m, &m).is_empty());
    }

    #[test]
    fn wrong_hash_fails_naming_the_scene_with_short_hashes() {
        let entries = [entry(WRONG, "chrome-states")];
        let listed = ["chrome-states".to_owned()];
        let m = map(&[("chrome-states", Some(GOOD))]);
        let p = scene_problems(&entries, &listed, &m, &m);
        assert_eq!(
            p,
            vec![
                "chrome-states rendered expected 00000000 actual 68868357",
                "chrome-states committed expected 00000000 actual 68868357",
            ]
        );
    }

    #[test]
    fn flipped_committed_byte_fails_only_the_committed_check() {
        let mut bytes = std::fs::read(
            // The run-time checkout; a committed scene.
            crate::workspace_root()
                .join(hashes::SCENES_DIR)
                .join("entry-states/sauceeq.png"),
        )
        .expect("committed png");
        let good = hashes::sha256_hex(&bytes);
        bytes[100] ^= 1;
        let flipped = hashes::sha256_hex(&bytes);
        let entries = [entry(&good, "entry-states")];
        let listed = ["entry-states".to_owned()];
        let rendered = map(&[("entry-states", Some(&good))]);
        let committed = map(&[("entry-states", Some(&flipped))]);
        let p = scene_problems(&entries, &listed, &rendered, &committed);
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(p[0].starts_with("entry-states committed expected"), "{p:?}");
    }

    #[test]
    fn unregistered_missing_and_stale_scenes_are_reported() {
        let entries = [entry(GOOD, "a"), entry(GOOD, "gone")];
        let listed = ["a".to_owned(), "new".to_owned()];
        let rendered = map(&[("a", None)]);
        let committed = map(&[("a", Some(GOOD))]);
        let p = scene_problems(&entries, &listed, &rendered, &committed);
        assert_eq!(
            p,
            vec![
                "new has no HASHES line",
                "a rendered png missing",
                "gone in HASHES but not in scenes::all()",
            ]
        );
    }

    #[test]
    fn test_log_counts_sum_over_binaries_and_name_failures() {
        let log = "\
running 3 tests
test a::ok ... ok
test a::bad ... FAILED
test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 10 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 1.50s
";
        let c = parse_test_log(log);
        assert_eq!((c.passed, c.failed, c.ignored, c.binaries), (12, 1, 2, 2));
        assert_eq!(c.failing, vec!["a::bad"]);
        let o = test_outcome(false, log);
        assert_eq!(o.status, Status::Fail);
        assert!(o.detail.ends_with("failing: a::bad"), "{}", o.detail);
    }

    #[test]
    fn build_failure_and_fmt_files_are_named() {
        let o = test_outcome(
            false,
            "error[E0425]: cannot find value `x`\nerror: could not compile `y`\n",
        );
        assert_eq!(
            o.detail,
            "build failed: error[E0425]: cannot find value `x`"
        );
        let root = Path::new("/w");
        let log = "Diff in /w/xtask/src/main.rs:12:\nDiff in /w/xtask/src/main.rs:40:\nDiff in /w/a.rs at line 3:\n";
        assert_eq!(fmt_files(log, root), vec!["a.rs", "xtask/src/main.rs"]);
    }
}
