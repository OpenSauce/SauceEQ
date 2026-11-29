//! Architecture boundary: `sauceeq-dsp` has no GUI
//! or plugin-framework dependency.
//!
//! Checked on the *resolved* dependency graph, not on the manifest text:
//! `cargo tree -e normal` is run for this package from its own directory and
//! lists every package reachable over normal (non-dev, non-build) dependency
//! edges, transitively. That catches `[dependencies.x]` tables, renamed
//! packages (`package = "..."`), target-specific tables and
//! workspace-inherited entries alike, because it reads cargo's own resolve
//! graph rather than the TOML.

use std::collections::BTreeSet;
use std::process::Command;

/// Plugin-framework and windowing-shell packages this crate must never resolve
/// Names as `cargo tree` prints them: the nice-plug
/// family uses hyphens, `nih_plug` (the superseded framework) an underscore.
fn is_plugin_framework_or_shell(name: &str) -> bool {
    matches!(
        name,
        "nih_plug"
            | "nice-plug"
            | "nice-plug-core"
            | "nice-plug-iced"
            | "nice-plug-derive"
            | "baseview"
            | "iced_baseview"
    )
}

/// Names of every package reachable from this crate over normal dependency edges.
fn resolved_normal_dependency_names() -> BTreeSet<String> {
    let output = Command::new(env!("CARGO"))
        .args([
            "tree",
            "--edges",
            "normal",
            "--prefix",
            "none",
            "--format",
            "{p}",
            "--package",
            env!("CARGO_PKG_NAME"),
        ])
        // The run's manifest directory (set by `cargo test`), so a test binary another checkout
        // compiled into a shared target directory still inspects this checkout.
        .current_dir(
            std::env::var_os("CARGO_MANIFEST_DIR")
                .unwrap_or_else(|| env!("CARGO_MANIFEST_DIR").into()),
        )
        .output()
        .expect("run cargo tree");
    assert!(
        output.status.success(),
        "cargo tree failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("utf-8 cargo tree output");
    // Each line is `<name> v<version> [(<source>)] [(*)]`; the root package is the first line.
    stdout
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| *name != env!("CARGO_PKG_NAME"))
        .map(str::to_owned)
        .collect()
}

#[test]
fn dsp_resolves_no_gui_or_plugin_framework_crate() {
    let names = resolved_normal_dependency_names();
    let offenders: Vec<&String> = names
        .iter()
        .filter(|n| n.starts_with("iced") || is_plugin_framework_or_shell(n))
        .collect();
    assert!(
        offenders.is_empty(),
        "sauceeq-dsp must not (transitively) depend on {offenders:?}"
    );
}

#[test]
fn dsp_walker_sees_realfft() {
    // Positive control: proves the walker sees the crate's real dependencies.
    let names = resolved_normal_dependency_names();
    assert!(names.contains("realfft"), "resolved: {names:?}");
}
