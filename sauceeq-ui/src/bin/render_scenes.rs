//! `render-scenes`: headless scene renderer.
//!
//! ```text
//! cargo run -p sauceeq-ui --features render --bin render-scenes -- <scene-id>…
//! cargo run -p sauceeq-ui --features render --bin render-scenes -- --all
//! cargo run -p sauceeq-ui --features render --bin render-scenes -- --list
//! ```
//!
//! Writes `sauceeq-ui/scenes/<id>/sauceeq.png` (override the root with
//! `--out-dir <dir>`). Every scene is rendered twice in-process and the two
//! buffers compared before anything is written: a mismatch is a determinism
//! failure and exits non-zero. Unknown ids exit non-zero with the known list.
//! `--list` combined with `--all` or ids, and `--all` combined with ids, exit
//! 2 with the usage; repeated ids are rendered once. The default output root
//! is fixed at compile time (`CARGO_MANIFEST_DIR`, see `default_out_dir`).
//!
//! `--backend wgpu` draws through iced's wgpu renderer offscreen (no window;
//! a spike's method) to compare the plugin window's
//! pixels with the harness. It needs `--out-dir`, so a GPU render can never
//! overwrite a committed `sauceeq.png`; the default backend is `tiny-skia`.
//!
//! `--mode dark|light` renders in that colour mode (default
//! `dark`). `--mode light` needs `--out-dir` too: the scene PNGs are dark renders.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use sauceeq_ui::scenes::render::Backend;
use sauceeq_ui::scenes::{self, Scene, render};
use sauceeq_ui::theme;

const USAGE: &str = "usage: render-scenes [--out-dir <dir>] [--backend tiny-skia|wgpu] \
                     [--mode dark|light] (--all | --list | <scene-id>…)";

/// Parsed command line.
#[derive(Debug, PartialEq)]
struct Args {
    out_dir: PathBuf,
    backend: Backend,
    /// The colour mode (`--mode`); `mode` is what to render.
    palette_mode: theme::Mode,
    mode: Mode,
}

#[derive(Debug, PartialEq)]
enum Mode {
    All,
    List,
    Help,
    /// Requested ids, de-duplicated, first occurrence order.
    Ids(Vec<String>),
}

/// Default output root: `<workspace>/sauceeq-ui/scenes`.
///
/// The path is baked in at compile time from `CARGO_MANIFEST_DIR`: a binary
/// copied elsewhere or built in another checkout still writes into the
/// workspace it was compiled from. Pass `--out-dir` to write anywhere else.
fn default_out_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("scenes")
}

fn parse_args(argv: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut out_dir = default_out_dir();
    let mut backend = Backend::TinySkia;
    let mut palette_mode = theme::Mode::Dark;
    let mut all = false;
    let mut list = false;
    let mut ids = Vec::new();
    let mut argv = argv.into_iter();
    while let Some(arg) = argv.next() {
        match arg.as_str() {
            "--all" => all = true,
            "--list" => list = true,
            "--out-dir" => {
                out_dir = argv
                    .next()
                    .map(PathBuf::from)
                    .ok_or_else(|| format!("--out-dir needs a path\n{USAGE}"))?;
            }
            "--backend" => {
                backend = match argv.next().as_deref() {
                    Some("tiny-skia") => Backend::TinySkia,
                    Some("wgpu") => Backend::Wgpu,
                    _ => return Err(format!("--backend needs `tiny-skia` or `wgpu`\n{USAGE}")),
                };
            }
            "--mode" => {
                palette_mode = match argv.next().as_deref() {
                    Some("dark") => theme::Mode::Dark,
                    Some("light") => theme::Mode::Light,
                    _ => return Err(format!("--mode needs `dark` or `light`\n{USAGE}")),
                };
            }
            "-h" | "--help" => {
                return Ok(Args {
                    out_dir,
                    backend,
                    palette_mode,
                    mode: Mode::Help,
                });
            }
            s if s.starts_with('-') => return Err(format!("unknown option `{s}`\n{USAGE}")),
            s => {
                if !ids.iter().any(|known: &String| known == s) {
                    ids.push(s.to_owned());
                }
            }
        }
    }
    let mode = match (all, list, ids.is_empty()) {
        (true, true, _) => return Err(format!("--list cannot be combined with --all\n{USAGE}")),
        (false, true, false) => {
            return Err(format!("--list cannot be combined with ids\n{USAGE}"));
        }
        (false, true, true) => Mode::List,
        (true, false, true) => Mode::All,
        (true, _, false) => return Err(format!("--all cannot be combined with ids\n{USAGE}")),
        // No arguments means every scene.
        (false, _, true) => Mode::All,
        (false, _, false) => Mode::Ids(ids),
    };
    if backend != Backend::TinySkia && mode != Mode::List && out_dir == default_out_dir() {
        return Err(format!(
            "--backend {} needs --out-dir: the scene PNGs are tiny-skia renders\n{USAGE}",
            backend.name()
        ));
    }
    if palette_mode != theme::Mode::Dark && mode != Mode::List && out_dir == default_out_dir() {
        return Err(format!(
            "--mode light needs --out-dir: the scene PNGs are dark renders\n{USAGE}"
        ));
    }
    Ok(Args {
        out_dir,
        backend,
        palette_mode,
        mode,
    })
}

fn known_ids() -> String {
    scenes::all()
        .iter()
        .map(|s| s.id)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Renders one scene twice, checks the renders agree, writes the PNG, prints timing.
fn run_scene(
    scene: &Scene,
    out_dir: &Path,
    backend: Backend,
    palette_mode: theme::Mode,
) -> Result<(), String> {
    let render = |scene| render::render_in(scene, backend, palette_mode);
    let t0 = Instant::now();
    let first = render(scene).map_err(|e| format!("{}: {e}", scene.id))?;
    let t1 = Instant::now();
    let second = render(scene).map_err(|e| format!("{}: {e}", scene.id))?;
    let t2 = Instant::now();

    if first != second {
        let differing = first
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(second.rgba.as_chunks::<4>().0)
            .filter(|(a, b)| a != b)
            .count();
        return Err(format!(
            "{}: two in-process renders differ in {differing} pixel(s); refusing to write",
            scene.id
        ));
    }

    let png = render::encode_png(&first).map_err(|e| format!("{}: {e}", scene.id))?;
    let path = out_dir.join(scene.id).join("sauceeq.png");
    render::write_png(&path, &png).map_err(|e| format!("{}: {e}", scene.id))?;

    println!(
        "{id}  {w}x{h} @ {scale}  {gpu}render #1 {ms1:.1} ms, #2 {ms2:.1} ms (identical)  -> {path}",
        id = scene.id,
        gpu = if backend == Backend::Wgpu {
            "wgpu "
        } else {
            ""
        },
        w = first.width,
        h = first.height,
        scale = scene.scale,
        ms1 = (t1 - t0).as_secs_f64() * 1e3,
        ms2 = (t2 - t1).as_secs_f64() * 1e3,
        path = path.display(),
    );
    Ok(())
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("{msg}");
            return ExitCode::from(2);
        }
    };

    let selected: Vec<Scene> = match args.mode {
        Mode::Help => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Mode::List => {
            for s in scenes::all() {
                println!("{}  {}x{} @ {}", s.id, s.size.width, s.size.height, s.scale);
            }
            return ExitCode::SUCCESS;
        }
        Mode::All => scenes::all(),
        Mode::Ids(ids) => {
            let mut selected = Vec::with_capacity(ids.len());
            for id in &ids {
                match scenes::by_id(id) {
                    Some(s) => selected.push(s),
                    None => {
                        eprintln!(
                            "render-scenes: unknown scene id `{id}`; known: {}",
                            known_ids()
                        );
                        return ExitCode::from(1);
                    }
                }
            }
            selected
        }
    };

    let mut failed = false;
    for scene in &selected {
        if let Err(msg) = run_scene(scene, &args.out_dir, args.backend, args.palette_mode) {
            eprintln!("render-scenes: {msg}");
            failed = true;
        }
    }
    if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Args, String> {
        parse_args(args.iter().map(|s| (*s).to_owned()))
    }

    fn mode(args: &[&str]) -> Mode {
        parse(args).expect("valid args").mode
    }

    #[test]
    fn no_arguments_means_all() {
        assert_eq!(mode(&[]), Mode::All);
        assert_eq!(mode(&["--all"]), Mode::All);
        assert_eq!(parse(&[]).expect("ok").out_dir, default_out_dir());
    }

    #[test]
    fn ids_are_deduplicated_in_first_occurrence_order() {
        assert_eq!(
            mode(&["b", "a", "b", "a", "c"]),
            Mode::Ids(vec!["b".into(), "a".into(), "c".into()])
        );
    }

    #[test]
    fn list_alone_is_accepted() {
        assert_eq!(mode(&["--list"]), Mode::List);
    }

    #[test]
    fn list_with_ids_or_all_is_rejected_with_usage() {
        for args in [
            &["--list", "default-empty"][..],
            &["default-empty", "--list"],
            &["--list", "--all"],
            &["--all", "--list"],
        ] {
            let err = parse(args).expect_err("must be rejected");
            assert!(err.contains("--list cannot be combined"), "{args:?}: {err}");
            assert!(err.ends_with(USAGE), "{args:?}: {err}");
        }
    }

    #[test]
    fn all_with_ids_is_rejected() {
        let err = parse(&["--all", "default-empty"]).expect_err("rejected");
        assert!(err.contains("--all cannot be combined with ids"), "{err}");
    }

    #[test]
    fn out_dir_help_and_unknown_option() {
        let a = parse(&["--out-dir", "/tmp/x", "default-empty"]).expect("ok");
        assert_eq!(a.out_dir, PathBuf::from("/tmp/x"));
        assert_eq!(a.mode, Mode::Ids(vec!["default-empty".into()]));
        assert!(parse(&["--out-dir"]).is_err());
        assert_eq!(mode(&["--help"]), Mode::Help);
        assert_eq!(mode(&["-h", "--list", "x"]), Mode::Help);
        let err = parse(&["--bogus"]).expect_err("rejected");
        assert!(err.contains("unknown option `--bogus`"), "{err}");
    }

    #[test]
    fn backend_defaults_to_tiny_skia_and_wgpu_needs_an_out_dir() {
        assert_eq!(parse(&[]).expect("ok").backend, Backend::TinySkia);
        let a = parse(&["--backend", "wgpu", "--out-dir", "/x", "--all"]).expect("ok");
        assert_eq!((a.backend, a.mode), (Backend::Wgpu, Mode::All));
        assert_eq!(
            parse(&["--backend", "tiny-skia"]).expect("ok").backend,
            Backend::TinySkia
        );
        let err = parse(&["--backend", "wgpu", "default-empty"]).expect_err("no out dir");
        assert!(err.contains("needs --out-dir"), "{err}");
        assert_eq!(mode(&["--backend", "wgpu", "--list"]), Mode::List);
        for bad in [&["--backend"][..], &["--backend", "gl"]] {
            let err = parse(bad).expect_err("rejected");
            assert!(err.contains("--backend needs"), "{bad:?}: {err}");
        }
    }

    #[test]
    fn palette_mode_defaults_to_dark_and_light_needs_an_out_dir() {
        assert_eq!(parse(&[]).expect("ok").palette_mode, theme::Mode::Dark);
        let a = parse(&["--mode", "light", "--out-dir", "/x", "--all"]).expect("ok");
        assert_eq!((a.palette_mode, a.mode), (theme::Mode::Light, Mode::All));
        let dark = parse(&["--mode", "dark", "default-empty"]).expect("ok");
        assert_eq!(dark.palette_mode, theme::Mode::Dark);
        for refused in [&["--mode", "light", "--all"][..], &["--mode", "light", "x"]] {
            let err = parse(refused).expect_err("no out dir");
            assert!(err.contains("needs --out-dir"), "{refused:?}: {err}");
        }
        assert_eq!(mode(&["--mode", "light", "--list"]), Mode::List);
        for bad in [&["--mode"][..], &["--mode", "dim"]] {
            let err = parse(bad).expect_err("rejected");
            assert!(err.contains("--mode needs"), "{bad:?}: {err}");
        }
    }

    #[test]
    fn default_out_dir_is_the_workspace_scene_root() {
        let d = default_out_dir();
        assert!(d.starts_with(env!("CARGO_MANIFEST_DIR")));
        assert!(d.ends_with("sauceeq-ui/scenes"));
    }
}
