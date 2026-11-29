# SauceEQ

*The best open source EQ - or your money back.*

**Version 0.1.0-alpha. This is an alpha release:** it works, but some things are missing and some will
change. Expect rough edges. If something goes wrong, please report it, and don't rely on it for work you
can't redo.

SauceEQ is a zero-latency parametric EQ plug-in for Linux, in CLAP and VST3 formats, written in Rust.

## What it does

- **Up to 24 bands.** Shapes: bell, low and high shelf, low and high cut, notch, band-pass, tilt shelf,
  even tilt and all-pass. Cuts run from 6 to 96 dB/oct or brickwall. The other shapes have a choice of
  slopes.
- **No added latency.** The plug-in reports no latency to the host.
- **Spectrum analyzer** showing the signal before and after the EQ.
- **Output section:** output gain, Depth (scales every band's gain), auto gain, phase invert, global
  bypass and a level meter with a peak hold.
- **Light and dark looks**, switched with a button in the bar.
- **A resizable window** with five sizes, scaling from 100 to 300 % for HiDPI screens, and a "System"
  setting that follows your desktop's scale.
- **A/B comparison** with Copy, and **undo / redo** for every edit.
- **Sessions reload as you left them.** Bands, output gain, Depth, auto gain, phase invert and bypass
  are host parameters, so they can all be automated.

## How you use it

- **Create a band** by clicking (or double-clicking) on the display. Where you click decides the
  band's type. Drag a band's dot to set its frequency and gain.
- **Modifier keys while dragging:** Shift for fine adjustment, Ctrl to change Q, Alt to keep the drag on
  one axis. The mouse wheel over a band changes its Q. Ctrl + wheel changes its gain.
- **Selection:** click to select. Ctrl / Shift + click adds to the selection, and dragging on empty space
  draws a lasso. Dragging one band of a selection moves the whole group.
- **Typed values:** double-click a band's value to type it in. Frequencies take forms like `1k` or a note
  name such as `A4`. Gains take forms like `-3`.
- **Right-click menus** on a band (shape, slope, bypass, flip gain, copy / cut / paste, delete) and on the
  background (select all, bypass all bands, flip all gains, cut / copy all bands, paste, delete all
  bands).
- **Keys:** Delete or Backspace deletes the selected bands. Ctrl+Z undoes, Ctrl+Shift+Z redoes, Ctrl+A
  selects all, and Ctrl+C / Ctrl+V copy and paste.
- **Display:** a log frequency axis that you can zoom and pan by dragging its labels (double-click to
  reset). There's a choice of 3, 6, 12 or 30 dB ranges with an auto-expand option, and a readout of the
  value under the pointer.
- **Audible solo:** hold a band's solo button to hear only the part of the signal that band affects.
  Solo is never an undo step.

## Not in this alpha

Planned but not built yet:
- **Presets:** saving a preset, the preset menu, and choosing a default preset. The ‹ › arrows in the bar
  already step through any preset files in `~/.config/sauceeq/presets` (or `$XDG_CONFIG_HOME/sauceeq/presets`),
  starting from "Flat", but the plug-in can't write them yet.
- **Analyzer settings:** the analyzer runs at its default speed, resolution, tilt and range. The panel
  that will change these, and turn the pre / post spectra on or off, has no controls yet.
- **Output panel controls:** Depth, auto gain and phase invert work as host parameters and the bar
  shows their values, but there's no on-screen control for them yet. Output gain can be dragged in the
  bar.
- **Help hints** and an **About** view.
- **The band box's shape picker and fields.** For now, shapes and slopes are changed from the right-click
  menu and the slope list.
- **Fractional slopes** (any value between the fixed steps).
- **Mono in Ardour.** The plug-in has a mono layout, but on a mono track or bus Ardour runs the VST3 as
  stereo with the same signal on both channels, so the meter shows two equal tracks.
- **A measured CPU budget.**

Planned for later versions: dynamic EQ, linear and natural phase, per-band mid / side, grabbing bands
from the spectrum, EQ matching, a sidechain input and collision display, MIDI controller mapping, a preset browser, a
piano strip and LV2.

## Hosts

CLAP and VST3 on Linux. The editor window is an X11 window (on Wayland desktops it runs through XWayland,
like the host's other plug-in windows).

Tried in Ardour 9 on Linux. Other hosts are untried.

Windows and macOS builds are made automatically with each release and are untested: no one has tried
them in a host yet. The macOS builds are unsigned and not notarized; the release notes say how to open
them.

## Build and install

You need stable Rust through [rustup](https://rustup.rs). The `rust-toolchain.toml` in the repository
selects the toolchain, along with rustfmt and clippy. All dependencies come from crates.io, except
`iced_baseview`, which is a patched copy under `vendor/`.

```
# release bundles → target/bundled/SauceEQ.clap and target/bundled/SauceEQ.vst3
cargo xtask bundle sauceeq-plugin --release

# optional: check the CLAP bundle (cargo install clap-validator)
clap-validator validate target/bundled/SauceEQ.clap
```

To build and install in one step:

```
scripts/install-plugin.sh              # build the bundles, then install them
scripts/install-plugin.sh --no-build   # install bundles you already built
scripts/install-plugin.sh --uninstall  # remove both
```

The script copies `SauceEQ.clap` to `~/.clap/` and `SauceEQ.vst3` to `~/.vst3/`. You can set
`CLAP_PATH` / `VST3_PATH` to use other folders. It needs `rsync`. You can also copy the two bundles
by hand to wherever your host looks for plug-ins. After installing, restart your host or ask it to
rescan for plug-ins. The plug-in's id stays the same from one build to the next, so saved sessions
find it again.

For development there's also a standalone build that opens the plug-in window without a host:

```
cargo build --release -p sauceeq-plugin --features standalone
target/release/sauceeq-plugin          # --help lists the audio backend and buffer options
```

Checks before sending a change:

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The workspace has three crates. `sauceeq-dsp` holds the filters, the analytic response and the
analyzer. `sauceeq-ui` holds the editor, written with iced. `sauceeq-plugin` holds the parameters, the
audio processing and the CLAP / VST3 / standalone glue, built on nice-plug.

## Licence

SauceEQ is under the MIT licence; the text is in `LICENSE`.

The bundled fonts (Fredoka, Nunito) are under the SIL Open Font License 1.1. Their licence texts
are in `assets/fonts/` (`OFL-Fredoka.txt`, `OFL-Nunito.txt`).
