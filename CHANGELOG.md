# Changelog

All notable changes to SauceEQ are written down here. The form follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0-alpha] - 2026-11-29

The first public build: an early alpha, for trying out and for bug reports.

### Added

- **Bands:** up to 24 bands. Click the empty display to add one — its shape follows where you
  click — then drag it in frequency and gain, with modifier keys for fine adjustment and more.
  Select several with a lasso or Ctrl / Shift and move them together; bypass, solo (hear one band
  alone) or delete any band.
- **Shapes:** bell, low and high shelf, low and high cut with a choice of slopes, notch, band-pass,
  tilt shelf, even tilt and all-pass.
- **Editing:** each band's frequency, gain, Q and slope from the band controls or the box at its
  dot; knobs with fine adjustment; typed values with units and note names (`1k`, `-3`, `A4`); the
  mouse wheel.
- **Keys and menus:** Delete and the other everyday shortcuts; right-click menus on a band and on
  the empty display; undo and redo.
- **Display:** logarithmic frequency axis, a choice of dB ranges that widens itself when a band
  needs more room, and a readout of frequency and gain under the pointer.
- **Spectrum analyzer:** before and after the EQ.
- **Output:** output gain, depth, auto gain and a level meter.
- **Sound:** zero-latency processing.
- **A/B:** two settings to switch between and compare.
- **Window:** resizable, with interface scaling for high-resolution screens; a light and a dark
  mode.
- **Formats:** CLAP and VST3, stereo and mono. Sessions reload exactly and every parameter can be
  automated.

### Known gaps

- Presets: no preset list and no Save yet.
- No help hints on the controls yet.
- No About window yet.
- The analyzer runs at its default speed, resolution, tilt and range; these can't be changed yet.
- Not all of the output panel's controls work yet.
- In Ardour, a mono track or bus runs the VST3 as stereo with the same signal on both channels, so
  the meter shows two equal tracks.
- The Windows and macOS builds are untested — they are built and tested automatically, but no one
  has tried them in a host yet.
- The macOS builds are unsigned and not notarized; the release notes say how to open them.
