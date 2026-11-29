//! `cargo xtask bundle sauceeq-plugin --release` (alias in `.cargo/config.toml`).
//! Bundle names come from `bundler.toml` at the workspace root; output goes to
//! `target/bundled/`.
//!
//! Why this is not just `nice_plug_xtask::main()`: that entry point locates the
//! workspace with a heuristic. nice-plug-xtask 0.1.1 `chdir_workspace_root`:
//! "considers all ancestor directories of either `CARGO_MANIFEST_DIR` or the
//! current directory, and finds the leftmost one containing a `Cargo.toml`
//! file" — `project_dir.ancestors().filter(|dir| dir.join("Cargo.toml").exists()).last()`,
//! i.e. the top-most. Implementers work in git worktrees under
//! `.claude/worktrees/<id>/`, whose ancestors include the main checkout, so the
//! heuristic builds and bundles the *main checkout* instead of the worktree.
//! The `bundle` command below therefore pins the workspace to the one this
//! binary was compiled in (`CARGO_MANIFEST_DIR` of this crate, resolved at
//! compile time) and then reuses nice_plug_xtask's public `build` and `bundle`
//! steps unchanged. Every other command is delegated as is.
//!
//! `cargo xtask verify [--quick]` runs every check and prints a pass/fail table
//! (`verify.rs`); `cargo xtask hashes --update <scene>…` rewrites golden render
//! hashes in `sauceeq-ui/scenes/HASHES` (`hashes.rs`).

mod hashes;
mod verify;

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};

const USAGE: &str = "Usage:
  cargo xtask verify [--quick]
  cargo xtask hashes --update <scene-id>...
  cargo xtask bundle <package> [--release]
  cargo xtask bundle -p <package1> -p <package2> ... [--release]

  All other 'cargo build' options are supported, including '--target' and '--profile'.";

/// The workspace this run belongs to: the parent of `xtask/`. `cargo run` (the `cargo xtask`
/// alias) sets `CARGO_MANIFEST_DIR` for the process it starts, so the workspace is the one the
/// command was given in — also when the binary was compiled in another checkout that shares the
/// target directory (cargo does not rebuild for a changed manifest path; a binary pinned at
/// compile time then verified, or wrote hashes into, the other tree). Started without cargo, or
/// with the variable naming another package, it falls back to the checkout it was compiled in.
fn workspace_root() -> PathBuf {
    let run = std::env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from);
    xtask_parent(run.as_deref(), Path::new(env!("CARGO_MANIFEST_DIR")))
}

/// The parent of `run` when it is an `xtask` package directory, else of `built`.
fn xtask_parent(run: Option<&Path>, built: &Path) -> PathBuf {
    run.filter(|dir| dir.file_name().is_some_and(|name| name == "xtask"))
        .unwrap_or(built)
        .parent()
        .expect("xtask/ lives directly under the workspace root")
        .to_path_buf()
}

/// Mirrors nice_plug_xtask's private `split_bundle_args`: either one bare
/// package name or any number of `-p <name>` pairs, followed by cargo args.
fn split_bundle_args(args: &[String]) -> Result<(Vec<String>, Vec<String>)> {
    let mut packages = Vec::new();
    let mut rest = args;
    if rest.first().map(String::as_str) == Some("-p") {
        while rest.first().map(String::as_str) == Some("-p") {
            let package = rest
                .get(1)
                .with_context(|| format!("Missing package name after -p\n\n{USAGE}"))?;
            packages.push(package.clone());
            rest = &rest[2..];
        }
    } else {
        let (package, tail) = rest
            .split_first()
            .with_context(|| format!("Missing package name\n\n{USAGE}"))?;
        packages.push(package.clone());
        rest = tail;
    }
    Ok((packages, rest.to_vec()))
}

/// The workspace's target directory (honours `CARGO_TARGET_DIR` / config).
fn target_dir(root: &Path) -> Result<PathBuf> {
    let metadata = cargo_metadata::MetadataCommand::new()
        .manifest_path(root.join("Cargo.toml"))
        .no_deps()
        .exec()
        .context("Could not parse `cargo metadata`")?;
    Ok(metadata.target_directory.into_std_path_buf())
}

fn bundle(args: &[String]) -> Result<()> {
    let root = workspace_root();
    std::env::set_current_dir(&root).context("Could not change to the workspace root")?;
    let target_dir = &target_dir(&root)?;

    let (packages, other_args) = split_bundle_args(args)?;
    nice_plug_xtask::build(&packages, &other_args)?;
    for package in &packages {
        nice_plug_xtask::bundle(target_dir, package, &other_args, false)?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("bundle") => bundle(&args[1..]),
        Some("verify") => {
            let root = workspace_root();
            if !verify::command(&root, &target_dir(&root)?, &args[1..])? {
                std::process::exit(1);
            }
            Ok(())
        }
        Some("hashes") => hashes::command(&workspace_root(), &args[1..]),
        Some(_) => nice_plug_xtask::main_with_args("cargo xtask", args),
        None => bail!("Missing command name\n\n{USAGE}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A binary compiled in checkout A and run by cargo in checkout B works on B; a variable
    // naming another package, or none, leaves the checkout it was compiled in.
    #[test]
    fn the_workspace_is_the_one_cargo_runs_xtask_in() {
        let built = Path::new("/a/xtask");
        assert_eq!(
            xtask_parent(Some(Path::new("/b/xtask")), built),
            Path::new("/b")
        );
        assert_eq!(
            xtask_parent(Some(Path::new("/b/sauceeq-dsp")), built),
            Path::new("/a")
        );
        assert_eq!(xtask_parent(None, built), Path::new("/a"));
    }
}
