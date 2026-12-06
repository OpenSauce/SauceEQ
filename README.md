# SauceEQ

*The best open source EQ - or your money back.*

![SauceEQ with three bands over the spectrum analyzer and a band's controls open](assets/screenshot.png)

SauceEQ is a zero-latency parametric EQ plug-in in CLAP and VST3 formats, written in Rust. It's free
and open source.

**[Download the latest release](https://github.com/OpenSauce/SauceEQ/releases/latest)** · Have any
issues? [Let me know](https://github.com/OpenSauce/SauceEQ/issues).

## Install

Paste one line into a terminal, then restart your host or ask it to rescan for plug-ins.

**Linux** (x86_64), CLAP:

```
mkdir -p ~/.clap && curl -fsSL https://github.com/OpenSauce/SauceEQ/releases/download/v0.4.0/SauceEQ-v0.4.0-linux-x86_64.tar.gz | tar -xz --strip-components=1 -C ~/.clap --wildcards '*/SauceEQ.clap'
```

**Linux** (x86_64), VST3:

```
mkdir -p ~/.vst3 && curl -fsSL https://github.com/OpenSauce/SauceEQ/releases/download/v0.4.0/SauceEQ-v0.4.0-linux-x86_64.tar.gz | tar -xz --strip-components=1 -C ~/.vst3 --wildcards '*/SauceEQ.vst3'
```

**macOS** (Intel and Apple silicon), CLAP and VST3:

```
curl -fsSL -o /tmp/SauceEQ.zip https://github.com/OpenSauce/SauceEQ/releases/download/v0.4.0/SauceEQ-v0.4.0-macos-universal.zip && ditto -x -k /tmp/SauceEQ.zip /tmp/SauceEQ && mkdir -p ~/Library/Audio/Plug-Ins/CLAP ~/Library/Audio/Plug-Ins/VST3 && cp -R /tmp/SauceEQ/SauceEQ-v0.4.0-macos-universal/SauceEQ.clap ~/Library/Audio/Plug-Ins/CLAP/ && cp -R /tmp/SauceEQ/SauceEQ-v0.4.0-macos-universal/SauceEQ.vst3 ~/Library/Audio/Plug-Ins/VST3/
```

**Windows** (x86_64), CLAP and VST3, in PowerShell:

```
$z="$env:TEMP\SauceEQ.zip"; $d="$env:TEMP\SauceEQ"; $p="$env:LOCALAPPDATA\Programs\Common"; iwr https://github.com/OpenSauce/SauceEQ/releases/download/v0.4.0/SauceEQ-v0.4.0-windows-x86_64.zip -OutFile $z; Expand-Archive $z $d -Force; New-Item -ItemType Directory -Force "$p\CLAP","$p\VST3" | Out-Null; Copy-Item "$d\SauceEQ-v0.4.0-windows-x86_64\SauceEQ.clap" "$p\CLAP" -Recurse -Force; Copy-Item "$d\SauceEQ-v0.4.0-windows-x86_64\SauceEQ.vst3" "$p\VST3" -Recurse -Force
```

SauceEQ is developed on Linux, in Ardour. A few people use it on Windows. The macOS build is made
automatically and nobody has tried it in a host yet; it's unsigned and not notarized. The macOS and
Windows install lines above are untried too. If you run them, tell me how it went.

Or download by hand:

| System | File |
| --- | --- |
| Linux, x86_64 | [SauceEQ-v0.4.0-linux-x86_64.tar.gz](https://github.com/OpenSauce/SauceEQ/releases/download/v0.4.0/SauceEQ-v0.4.0-linux-x86_64.tar.gz) |
| macOS, universal | [SauceEQ-v0.4.0-macos-universal.zip](https://github.com/OpenSauce/SauceEQ/releases/download/v0.4.0/SauceEQ-v0.4.0-macos-universal.zip) |
| Windows, x86_64 | [SauceEQ-v0.4.0-windows-x86_64.zip](https://github.com/OpenSauce/SauceEQ/releases/download/v0.4.0/SauceEQ-v0.4.0-windows-x86_64.zip) |

Each archive holds `SauceEQ.clap` and `SauceEQ.vst3`. Copy them to your plug-in folders: `~/.clap` and
`~/.vst3` on Linux, `~/Library/Audio/Plug-Ins/CLAP` and `~/Library/Audio/Plug-Ins/VST3` on macOS,
`C:\Program Files\Common Files\CLAP` and `C:\Program Files\Common Files\VST3` on Windows.

## What it does

![A band's controls with the shape menu open](sauceeq-ui/scenes/shape-menu-open/sauceeq.png)

- **Up to 24 bands.** Shapes: bell, low and high shelf, low and high cut, notch, band-pass, tilt shelf,
  even tilt and all-pass. A band's slope can be any value up to 96 dB/oct, not just the list's steps,
  and low and high cuts can also be brickwall. Slopes glide while audio plays, without clicks.
- **No added latency.** The plug-in reports no latency to the host.
- **Spectrum analyzer** showing the signal before and after the EQ. Its panel in the bar sets the
  range, resolution, speed and tilt, turns either spectrum off and freezes the display. Four colour
  styles.
- **Output section:** output gain, Depth (scales every band's gain), auto gain and phase invert in a
  panel in the bar, global bypass and a level meter with a peak hold.
- **Presets:** a list on the preset name with Save, Save as, Rename and Delete, and a default preset
  for new instances.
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
  one axis. The mouse wheel over a band changes its Q. Ctrl + wheel changes its gain. Shift + wheel on a
  band's dot or its slope value moves the slope in fine steps.
- **Proportional Q:** with its switch in the band controls on, moving a bell's gain away from 0 dB
  narrows it and moving it back widens it.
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

## Not built yet

Planned next:
- **Help hints** and value tooltips on the controls.
- **Typing in the box at a band's dot**, and arrow keys to nudge the selected bands.
- **Typing the output gain and Depth.** They can be dragged and reset.
- **A measured CPU budget.**

Planned for later: dynamic EQ, linear and natural phase, per-band mid / side, grabbing bands from the
spectrum, EQ matching, a sidechain input and collision display, MIDI controller mapping, a preset
browser, a piano strip and LV2.

## Hosts

CLAP and VST3. Tried in Ardour 9 on Linux; other hosts are untried. On Linux the editor window is an X11
window (on Wayland desktops it runs through XWayland, like the host's other plug-in windows).

## Build from source

You need stable Rust through [rustup](https://rustup.rs). The `rust-toolchain.toml` in the repository
selects the toolchain, along with rustfmt and clippy. All dependencies come from crates.io, except
`nice-plug` and `iced_baseview`, which come from patched branches of their OpenSauce forks, pinned by
commit in `Cargo.toml`.

Clone, build and install on Linux in one line:

```
git clone https://github.com/OpenSauce/SauceEQ && cd SauceEQ && cargo xtask bundle sauceeq-plugin --release && mkdir -p ~/.clap ~/.vst3 && cp -r target/bundled/SauceEQ.clap ~/.clap/ && cp -r target/bundled/SauceEQ.vst3 ~/.vst3/
```

The bundles land in `target/bundled/`. The plug-in's id stays the same from one build to the next, so
saved sessions find it again.

```
# optional: check the CLAP bundle (cargo install clap-validator)
clap-validator validate target/bundled/SauceEQ.clap
```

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
