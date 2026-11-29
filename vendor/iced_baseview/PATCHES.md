# Vendored iced_baseview — provenance and local patches

SauceEQ builds against this copy instead of the crates.io package (`[patch.crates-io]` in the
root `Cargo.toml`, `exclude = ["vendor"]` keeps it out of the workspace gates).
Kept in this repository only; not upstreamed.

## Upstream

- Crate: `iced_baseview` **0.6.0** (crates.io, `license = "MIT OR Apache-2.0"`, both licence
  texts kept).
- Upstream VCS commit (from the published `.cargo_vcs_info.json`):
  `833bec6896c05acb65c3ffe18875d30285ae2ae8`, `https://codeberg.org/RustAudio/iced_baseview`.
- Copied from: `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/iced_baseview-0.6.0/`
  (crates.io checksum `dabaf341974217bc4c244fa3110125e9fa5c7ef60fd0a406ee57299eb28d0ab8`).

## Files not copied

Everything else is byte-identical to the published crate before the patches below
(`diff -r` against the registry path above lists only these, plus the patched files).

- `.cargo_vcs_info.json`, `Cargo.toml.orig`: packaging metadata (the upstream commit is
  recorded above).
- `.cargo-ok`: cargo's registry-extraction marker, not part of the package.
- `Cargo.lock`: ignored for a dependency; SauceEQ's root `Cargo.lock` resolves this crate.
- `.github/`, `.gitignore`: upstream CI and repository settings.

`examples/` is kept because the published `Cargo.toml` declares each example as an explicit
target; `screenshot.png` is kept because `README.md` embeds it.

## Patches against 0.6.0

### 1. Repaint on platform damage (BUG 2: window black until the first click)

Files: `src/shell/mod.rs` (`RuntimeEvent::Damage` variant; its arm in `run_instance`),
`src/shell/window.rs` (`impl WindowHandler for IcedWindowHandler`: `fn damage`).

- Change: `IcedWindowHandler::damage` queues `RuntimeEvent::Damage` on the runtime channel
  (skipped once the close signal was processed; a failed send is ignored because it only fails
  after the instance has finished). `run_instance` handles `Damage` by setting
  `window.redraw_requested = true`; it draws nothing itself. `damage` does not poll the runtime.
- Why: baseview 0.4.2 reports platform damage (first map, show after hide, resize, expose)
  through `WindowHandler::damage` and then calls `draw()` (`baseview-0.4.2/src/handler.rs`;
  X11 `platform/x11/present.rs` `handle_expose_event` → `handler.damage`, later
  `handle_requests` → `handler.poll()` + `handler.draw()`). 0.6.0 left `damage` at the no-op
  default, and `run_instance` skips a `Draw` unless `redraw_requested`, an event or a message is
  pending; `redraw_requested` starts true only for the first frame, which can be presented before
  the window is mapped. Nothing repainted the exposed window until input produced a message.
- Ordering: `damage` and the following `draw()` → `poll_runtime()` / `update_runtime(true)`
  use the same unbounded channel (`runtime_event_tx`), so `Damage` is received before that
  `Draw`. If anything polls the instance in between (an event, the poll timer), the flag simply
  stays set until a frame is drawn (it is cleared only after `interface.draw`).
- Not changed: `draw()` still does not force a redraw. Without X Present, baseview's fallback
  frame timer calls `draw()` every 15 ms (`present.rs` `setup_fallback_frame_timer`); forcing
  there would repaint an idle window at ~66 fps. The poll timer, `always_redraw`,
  `unconditional-rendering` and every feature behave as in 0.6.0.
- Drop when: upstream iced_baseview handles `damage`.

### 2. A new zoom is drawn at once (before: the scale changed only on a window resize)

Files: `src/shell/window/state.rs` (`fn apply_zoom`, `State::rescaled`, `State::take_rescaled`,
`State::synchronize`, the `tests` module), `src/shell/mod.rs` (`fn push_rescale_events`, called
after both `rebuild_user_interface` calls in `run_instance`).

- Change: when `synchronize` sees the program's `scale_factor` (the zoom) change, `apply_zoom`
  does, in this order: stores the zoom; queues `ResizeWindow` with the **old** logical size
  (`drain_window_commands` multiplies it by the new zoom, so the request is "same UI size × new
  zoom", as before); rebuilds the viewport at the **current physical** size with
  `system scale × new zoom`; bumps `surface_version`; writes the shared `WindowSize` (physical
  unchanged, scale = total, logical = physical ÷ total). It records the new logical size, and
  `run_instance`, after the rebuild, pushes `window::Event::Resized(logical)` and sets
  `redraw_requested`. `Rescaled` is not sent (the system scale did not change; nothing in
  SauceEQ matches it). An unchanged zoom does nothing, as in 0.6.0.
- Why: 0.6.0 stored the new zoom and queued the resize, but rebuilt the viewport only when a
  `Resized` came back (`State::resized`). Pointer positions already used the new zoom. A host
  that keeps the frame never sends one: Ardour embeds the window in a `GtkSocket`, which turns
  baseview's `ConfigureWindow` into a `ConfigureRequest` and answers with a synthetic
  `ConfigureNotify` at the old size, which baseview drops as "no change". The plug-in then drew
  the old scale with the pointer at the new one, until the user resized the window (the user's
  hands-on, 2026-11-17: "the scaling only changes if I change the window size"). Now the next frame draws the new zoom in the frame
  the window has; if the resize is honoured, its `Resized` rebuilds the viewport at the new size
  as before.
- Ordering: the shared `WindowSize` is written inside `synchronize`, before the synthetic
  `Resized` can reach the program. SauceEQ's `PluginApp` derives the system scale as shared
  scale ÷ zoom; written later, it would read `(system × old zoom) ÷ new zoom` and rescale again.
- Known lag: the synthetic `Resized` is delivered with the next frame's events, so the program
  learns the new logical size one frame after the viewport changed; that first frame lays out
  the program's previous size at the new zoom (the frame clips or pads it).
- Test: `state::tests` (4 tests: the queued `ResizeWindow` carries the old logical size; the
  physical size is unchanged and the scale is `system × new zoom`, logical = physical ÷ that;
  `surface_version` +1; the shared `WindowSize` is written; an unchanged zoom changes nothing).
  The crate has a dev-dependency (`tracing-subscriber`), so cargo refuses
  `cargo test -p iced_baseview --lib` from the workspace ("cannot be tested because it requires
  dev-dependencies and is not a member of the workspace"). Run it standalone with the workspace
  lock as seed and the shared scratch target, then remove the lock:
  `cp Cargo.lock vendor/iced_baseview/Cargo.lock && CARGO_TARGET_DIR=.worktrees/scratch/target
  scripts/build-gate.sh cargo test --manifest-path vendor/iced_baseview/Cargo.toml --lib;
  rm vendor/iced_baseview/Cargo.lock`.
- Drop when: upstream iced_baseview rebuilds the viewport on a zoom change without waiting for a
  `Resized`.
