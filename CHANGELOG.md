# Changelog

All notable changes to SauceEQ are written down here. The form follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.8.0] - 2026-12-13

The look, finished: fades, a clearer bypass, and the last pieces of the design.

### Added

- **Hints and Frequency readout in the `?` menu:** two switches, both on by default and saved with
  the session. Hints turns the help hints off (the values shown while you rest on a knob stay);
  Frequency readout hides the readout at the pointer. Sessions saved with earlier versions open with
  both on.
- **The grey new-band square shows its shape:** pointing at the curve where a click would create a
  band shows a small mark of the shape that click would make, beside the square. It stays clear of a
  band's value box and inside the window at both edges.
- **The slope menu follows the slope:** a slope between two listed slopes places the tab between
  their rows, in proportion. While you drag the slope in the menu, the tab follows the pointer and
  shows the live value (BW at brickwall). A press on the tab or on the nearest row starts the drag.

### Changed

- **Dots and fills fade instead of switching at once:** selecting and deselecting a band, its fill
  under the pointer, and the quiet look a selected dot takes when the pointer has been away for about
  two seconds.
- **The band controls hold, then fade out:** after a click that deselects, the band controls stay for
  about half a second and then fade out; after a double-click that creates a band they fade in. While
  they hold or fade out they take no clicks.
- **Bypass keeps the EQ's shape on the display:** while the plug-in is bypassed the curve and the
  bands stay, dimmed, with the flat line of what you hear drawn on top.

### Fixed

- **The spectrum line is as fine as the screen on HiDPI displays:** at 150 % and 200 % it now has a
  point on every device pixel.

## [0.7.0] - 2026-12-08

Sidechain: a dynamic band can follow another signal.

### Added

- **A sidechain input:** the plug-in offers a sidechain input, stereo on a stereo track and mono on
  a mono one. A host that stored a layout keeps the main width it had.
- **A Sidechain switch per band** (off by default): a dynamic band with it on listens to the
  sidechain instead of its own input, through the same detector region, threshold and times. A
  silent or missing sidechain leaves the band at rest. Presets keep the switch; sessions and presets
  saved with earlier versions open with it off. The host now sees 413 parameters (389 before), one
  more per band.
- **Input | Sidechain in the dynamics section:** a switch chooses what the shown band listens to. A
  press sets every selected band, as one undo step and one change for the host; the switch is
  inactive on a band without gain or a bypassed one. With Sidechain chosen and no sidechain coming
  from the host, the live readout says "No sidechain from the host · the band stays static". The
  switch has a help hint.

### Changed

- **At the ±30 dB limit the shown move is the move you hear:** when a band's gain plus its move
  passes the limit, the readout and the display show the move after the limit (a −25 dB bell with a
  −12 dB range now shows −5 dB, not −12 dB). The sound is the same as before.
- **The spectrum analyzer starts in Grey:** a new instance draws the spectrum in the Grey style
  instead of Two-tone. A style you picked before is kept; the other styles are a click away in the
  analyzer colours list.

### Fixed

- **Auto starts fresh:** Auto switched off and on again starts like a fresh band; it could stay idle
  for up to about 25 s after loud material.
- **A sample-rate change resets every band's detector**, so each measures at the new rate.
- **A broken sidechain sample reads as silence** instead of causing a click.
- The plug-in framework reads a sidechain only when the host passes one.

## [0.6.0] - 2026-12-07

Dynamic EQ: bands that move with the level of the signal.

### Added

- **Dynamic bands:** any band with gain (Bell, the shelves, Tilt Shelf, Even Tilt) can be made
  dynamic with the band controls' Dynamic switch or the band menu's Dynamic row. Its gain then moves
  with the level in its own frequency region: one to one above the threshold, up to its range, with
  a soft knee that widens with the range. A negative range cuts when the signal gets loud, a
  positive one boosts. The move adds to the band's own gain, so a Tilt Shelf's move is a tilt. The
  switch works on the whole selection and is one undo step; a band without gain, or a bypassed one,
  keeps its settings and ignores them.
- **The dynamics section:** while the shown band is dynamic, the band controls widen to hold Range
  (−30 to +30 dB, starting at −6 dB), Threshold (−80 to 0 dBFS, starting at −30 dBFS), Attack and
  Release (0 to 100 %, starting at 50 %), an Auto toggle and the detector's Band / Free choice. Each
  value works like the band knobs: drag, wheel, Shift for fine steps; a double-click on its number
  types a value, a double-click elsewhere on it or Ctrl+click (Cmd+click on macOS) resets it; one
  undo step each. With several bands selected a change moves them all; Range scales the others as
  the gain knob does. Tab steps through the open fields. For 400 ms after the block changes width, a
  press on it is ignored, so a quick second click cannot land on a control that moved under the
  pointer.
- **Auto threshold** (on for a fresh dynamic band) sets the threshold from the signal's own level;
  Threshold is dimmed while it is on.
- **Attack and release** set how fast a band moves toward its target and back. Pointing at either
  shows the time the band takes to reach 90 % of a move at its shape, frequency and Q.
- **A Free detector** listens to a region you choose instead of the band's own: its Low and High
  corners (10 Hz to 20 kHz, starting at 100 Hz and 10 kHz) are set in the dynamics section or by
  dragging the tabs at the region's corners on the display (a double-click on a tab resets its
  corner).
- **A live readout:** the dynamics section shows the band's level, the threshold in use and its
  move, with a move bar and a level bar, refreshed every 100 ms.
- **Dynamic bands move on the display:** while audio plays, a dynamic band's curve and fill, and the
  summed curve, follow its move over a thin outline of where the band sits at rest. The shown band
  draws its range as a tinted span with a handle at its far end: drag the handle to set the range of
  the band (or the selection), double-click or Ctrl+click it to reset. A bead rides on the band's
  column with the move.
- **Host parameters:** each band has nine dynamics parameters (Dynamic, Auto Threshold, Range,
  Threshold, Attack, Release, Detector Free, Detector Low, Detector High) that can be automated and
  undone. Presets, A/B and copy / paste carry them. Sessions saved with earlier versions open with
  every band static.
- Help hints cover every dynamics control. A value tooltip widens to fit a long title.

### Performance

- Dynamic bands add no latency, and one band's move never changes another band's. 24 moving dynamic
  bands fit the real-time budget (about 86 µs per 64-sample block in the all-boosting test case).
- Filter changes from a band's move are ramped, never stepped, so a moving band does not click; a
  fast attack on a low or steep band is slowed to what its filter can follow, so it never
  overshoots.

## [0.5.1] - 2026-12-07

Hands, part 2: lost mouse releases, overlapping presses, typed-entry odd cases, a value tooltip on
the output controls and the solo sweep.

### Added

- **Sweep a band while holding its solo:** with the solo button in the box at a band's dot held,
  dragging sideways moves that band's frequency, so its range can be swept by ear; with Ctrl (Cmd
  on macOS) a vertical drag changes its Q. Only the soloed band moves and the selection is
  untouched. The sweep is one undo step and one change for the host.
- **A value tooltip on the output gain and Depth:** with the output panel open, resting the pointer
  on the output gain knob or the Depth slider shows its name and value after a moment; it goes as
  soon as the pointer leaves, a release lands elsewhere, or a menu or typed field opens.

### Fixed

- **A lost mouse release no longer leaves a drag stuck:** when the button is let go outside the
  window, or the release never arrives, the next event that shows the button up ends the drag where
  the pointer last was, with the host change closed and one undo step. A press on a band's delete
  button that is released elsewhere no longer deletes the band. A held solo now lasts until its
  release, even outside the window.
- **A second input during a held press stays with that press:** a second mouse button, a shortcut
  or the wheel during a drag no longer starts a second action. Select All does nothing while a press
  is held; Copy during a held press copies the values from before it. A Ctrl+wheel notch during a
  Q drag scales Q and adds no gain. A band's box held by its value drag stays shown outside the
  window and fades after the release.
- **Typed entry's odd cases:** any entry that reads as a number or a note is accepted and clamped
  to the range, however long. While a field is open the wheel no longer changes its value behind
  it; a right press applies the typed value and then acts where it lands; a third quick press after
  a field closes is not taken for a double-click.
- **A control shown while Shift or Ctrl is already held** starts in fine or reset mode, as if the
  key had been pressed over it.

## [0.5.0] - 2026-12-07

Hands: arrow keys, double-click to reset or type, help hints, touchpads and non-US keyboards.

### Added

- **Arrow keys nudge the selected bands:** Left / Right move their frequency by a semitone (Shift:
  10 cents), Up / Down their gain by 1 dB (Shift: 0.1 dB); bands whose shape has no gain stay put.
  A held key repeats; a whole hold is one undo step and one change for the host, and separate taps
  are separate steps.
- **Double-click resets:** a double-click on a band knob, the output gain or Depth sets it back to
  its default (0 dB for the output gain, 100 % for Depth) as one undo step, and starts no drag.
  Ctrl+click (Cmd+click on macOS) still resets. To type a band knob's value, double-click the
  number under the knob.
- **Type at a band's dot:** a double-click on a band's dot opens its frequency field in the box at
  the dot, with the value selected (`1k`, `A4`). A double-click on a value in that box (frequency,
  gain, Q, slope) opens that value's field, and the box stays while it is open. Enter, Escape and a
  click elsewhere apply; Tab applies and moves to the band's next field, Shift+Tab to the previous
  one, wrapping (on a cut: frequency, Q and slope). With several bands selected, a typed value
  applies as it does from the band controls.
- **Type the output gain and Depth:** a double-click on the output gain's or Depth's number opens a
  typed field there, and the panel stays open. The gain takes decibels (`-3`, `+1.5 dB`) and
  `-inf`, which mutes the output; Depth takes a percentage (`50` or `50%`). Values outside the
  range clamp to it. Tab moves between the two fields.
- **Help hints:** rest the pointer on a control for 1.5 s and a short hint says what it does and
  its most useful gestures. It goes as soon as the pointer moves off or presses. Hints cover the
  bar, the band controls, the values in the box at the dot, the display range button, the output
  and analyzer panels and the resize grip; a dimmed control shows none.
- **Touchpads and smooth-scroll wheels** step like a mouse wheel: small scrolls add up until they
  make a step, everywhere the wheel changes a value, and the Q wheel's speed-up follows how fast
  you scroll, not how many events arrive.
- **Ctrl shortcuts follow the printed letter on non-US layouts** (Linux, X11): Ctrl+Z, Ctrl+Y,
  Ctrl+A, Ctrl+C and Ctrl+V use the letter printed on the key in the active layout (German, French
  and others). Layouts without that letter, such as Russian, keep the US key positions.

### Fixed

- A drag no longer sticks at fine-adjust speed after switching to another window and back: a
  Shift, Ctrl or Alt released in another window no longer stays held in SauceEQ.
- Closing the editor during a drag (a band's dot, a knob, a value in the box at the dot, the
  output gain, Depth, the slope menu's row) or while an arrow key is held ends the change for the
  host, so a host recording automation no longer keeps the parameter marked as touched. The
  unfinished drag is one undo step.

## [0.4.0] - 2026-12-06

Filters: slopes between the steps that glide while audio plays, Brickwall back, and Proportional
Q.

### Added

- **In-between slopes:** a band's slope can be any value from 0 (6 on shelves and the all-pass,
  12 on bells and notches) to 96 dB/oct, not just the steps of the list. Type it, set it from the
  host, automate it; it is saved with the session. A slope off a step reads with one decimal
  (`15.0 dB/oct`, `7.8 dB/oct`). In the host's Slope parameter the list steps keep their places;
  between 96 dB/oct and the top the first half is a flat 96 and the last half step switches to
  Brickwall on low and high cuts (other shapes stay at 96).
- **Fine slope adjustment:** Shift + wheel on a band's dot, on the hover box's slope value or on
  the slope in the band controls moves the slope by a twentieth of a list step per notch; the
  plain wheel still steps through the list. On low and high cuts one notch moves between
  96 dB/oct and Brickwall. With the slope menu open, the wheel nudges the slope the same way and
  the menu stays open; dragging the menu's current row up or down sets any slope, and Escape
  during the drag puts it back.
- **Slopes glide while audio plays:** a slope moved by automation, a drag or the wheel changes
  without clicks, and the filter keeps its state as it goes. A large jump toward a gentler slope,
  and any large jump on a bell, crossfades; a pick toward a steeper slope sweeps in about 140 ms.
  While a slope is dragged, the heard slope follows at a limited speed, faster on higher bands,
  so a quick drag never opens a boost. A full fast drag on a low band settles a moment after the
  drag: up to about 3 s at 30 Hz, 1 s at 100 Hz. Until it has caught up, a pick, a typed value or
  automation on that band follows at the same limited speed.
- **Brickwall** is back at the top of the low and high cuts' slopes, with its own filter.
- **Proportional Q:** the switch in the band controls works. When it is on, moving a bell's gain
  away from 0 dB (a boost or a cut) narrows it, and moving it back toward 0 dB widens it; changing
  its Q moves its gain too. This works on the dot drag, the wheel and the gain and Q knobs, for
  one band or a selected group, and each gesture is one undo step. A typed value or a reset sets
  exactly that value. The switch belongs to the plug-in instance: it is not an undo step or a
  host parameter.
- The hover box's shape button opens a shape picker.

### Changed

- **Breaking for CLAP hosts that store raw parameter values:** Slope automation written with
  0.1 – 0.3 must be redrawn. The host's Slope parameter is now continuous, so its raw range
  changed. Saved sessions and VST3 automation keep their slopes; a VST3 lane drawn as a ramp
  between two steps now sweeps through the slopes in between instead of stepping.
- A low or high cut that a session asked to be Brickwall, and that played as a 96 dB/oct cut since
  0.2.0, now plays the brickwall filter.
- The Q control is unavailable on a low or high cut below 6 dB/oct, where it has no effect.

### Fixed

- A slope one step of float precision off its shown value no longer marks a preset as changed,
  shows the A and B slots as different, or reads as a new host value.
- Slope wheel notches in the band controls undo as one step while they come in quick
  succession, as on the dot and the hover box.

## [0.3.0] - 2026-12-05

Analyzer and output: the two panels in the bar work.

### Added

- **Analyzer panel:** turn the Pre and Post spectra on and off, freeze the display (a click
  toggles it; held down, it freezes only while held), and choose Range, Resolution, Speed and
  Tilt from lists. Each change is one undo step and is saved with the session.
- **Output panel:** the output gain knob, Depth (scales every band's gain at once), Auto gain,
  Phase invert and the meter's switch. A click on the bar's output value opens it; dragging that
  value still changes the output gain.
- **Analyzer colours:** the `?` menu offers Two-tone, Grey, Prism and Heat for the spectrum. The
  choice holds for every instance on the machine; it is not stored in a session or a preset.
- **Presets:** Rename and Delete in the preset list. Delete asks before it removes the file. A
  name that cannot be used, or a file that cannot be renamed or deleted, is explained in a short
  message.

### Changed

- The output gain reads as a whole number from 10 dB (`-12 dB`), with one decimal below that.

### Fixed

- macOS: characters typed with Option are entered in text fields.

### Known gaps

- No help hints or value tooltips on the controls yet.
- The output gain can be dragged and reset, but not typed in.

## [0.2.0] - 2026-11-29

No dead ends: every control that shows does something.

### Added

- **Presets:** a list on the preset name with the built-in Flat and your saved presets; Save,
  Save as and Set as default. A new instance starts from your default preset, tagged Default in
  the list. A name that cannot be used, or a file that will not save or load, is explained in a
  short message.
- **About:** the `?` menu's About SauceEQ shows the version, the licence and a link to the
  project.

### Changed

- Brickwall is no longer offered until its own filter is built. A low or high cut that a 0.1.0
  session saved at Brickwall reloads as a 96 dB/oct cut and reads 96 dB/oct.

### Fixed

- The bar's analyzer label names what the analyzer shows; it always read Pre+Post.
- With a flat EQ the analyzer no longer shows a false fill at the low end.
- On a mono track in Ardour the VST3 runs as mono: one channel in, one out, one meter track.
- Saving a preset no longer makes the display stutter.

### Known gaps

- No help hints on the controls yet.
- The analyzer runs at its default speed, resolution, tilt and range; these can't be changed yet.
- Not all of the output panel's controls work yet.

## [0.1.0] - 2026-11-29

The first public build.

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
- The macOS build is untested — it is built and tested automatically, but no one has tried it in a
  host yet.
- The macOS builds are unsigned and not notarized; the release notes say how to open them.
