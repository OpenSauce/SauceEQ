//! The help hint's texts: one table keyed by the words' id (`W-…`), each text beside its id.
//!
//! The texts are SauceEQ's own words, as approved for 0.5. The box values name typing
//! (#28: a double-click on a box value types it), the band knobs and the output knob their
//! double-click reset (#26).

/// A control's hint, named by its words' id. The light / dark button has two: the text
/// names the mode a click switches to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hint {
    W110,
    W111,
    W112,
    W113,
    W114,
    W115,
    W116,
    W117,
    W118,
    W119,
    W120,
    /// The light / dark button in light mode.
    W121ToDark,
    /// The light / dark button in dark mode.
    W121ToLight,
    W122,
    W123,
    W124,
    W125,
    W126,
    W127,
    W128,
    W129,
    W130,
    W131,
    W132,
    W133,
    W134,
    W135,
    W136,
    W137,
    W138,
    W139,
    W157,
    W158,
    W159,
    W160,
    W161,
    W162,
    W163,
    W164,
    W165,
    W166,
    W167,
    W168,
    W169,
    W170,
    W172,
    W174,
    W176,
    W178,
    W180,
    W182,
    W184,
    W185,
    W186,
    W193,
    /// The low corner while low >= high (in place of its usual words).
    W189Low,
    /// The high corner while low >= high (in place of its usual words).
    W189High,
}

/// Which of the hint's two forms a text takes: the words' table decides, by its text (one line
/// up to the seam, else wrapped at the column).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// One line.
    One,
    /// Wrapped at the text column.
    Wrap,
}

use Form::{One, Wrap};

/// Every hint, its form and its text, in the words' order.
#[rustfmt::skip] // One row per id.
pub const TABLE: [(Hint, Form, &str); 57] = [
    // The top bar.
    (Hint::W110, One, "Undoes the last change (Ctrl+Z)."),
    (Hint::W111, Wrap, "Redoes the last undone change (Ctrl+Y or Ctrl+Shift+Z)."),
    (Hint::W112, Wrap, "A/B. Two slots, each with its own settings; click to switch."),
    (Hint::W113, Wrap, "Puts the live slot\u{2019}s settings into the other slot."),
    (Hint::W114, Wrap, "Preset. Click to load one; dims after a change in the window."),
    (Hint::W115, Wrap, "Saves over the loaded preset; with Flat loaded, asks for a name."),
    (Hint::W116, Wrap, "Help. Opens settings, window size and About SauceEQ."),
    (Hint::W117, One, "Analyzer. Click for its settings."),
    (Hint::W118, One, "Output. Click for its settings."),
    (Hint::W119, Wrap, "Bypasses all processing; the sound passes untouched."),
    (Hint::W120, One, "Changes the window size and scaling."),
    (Hint::W121ToDark, One, "Switches to dark mode."),
    (Hint::W121ToLight, One, "Switches to light mode."),
    // The display.
    (Hint::W122, Wrap, "Display range. Expands on a drag out (Auto-expand range, ? menu)."),
    // The band controls.
    (Hint::W123, Wrap, "Bypasses the selected bands; Alt+click on a dot bypasses one."),
    (Hint::W124, Wrap, "Shape. Click for the list (Ctrl+Alt+click on a dot steps it)."),
    (Hint::W125, Wrap, "Slope. Click for the list; drag its tab for in-between values."),
    (Hint::W126, Wrap, "Frequency. Drag to set; double-click resets, or its number to type."),
    (Hint::W127, Wrap, "Gain. Drag to set; double-click resets, or its number to type."),
    (Hint::W128, Wrap, "Q. Drag to set; double-click resets, or its number to type."),
    (Hint::W129, Wrap, "Proportional Q. A dot drag away from 0 dB narrows a Bell band."),
    (Hint::W130, One, "Previous band, by frequency."),
    (Hint::W131, One, "Next band, by frequency."),
    (Hint::W132, One, "Deletes the selected bands (Delete)."),
    // The hover box's values.
    (Hint::W133, Wrap, "Frequency. Drag or wheel; double-click to type."),
    (Hint::W134, Wrap, "Gain. Drag or wheel; double-click to type."),
    (Hint::W135, Wrap, "Q. Drag or wheel; double-click to type."),
    // The output drawer.
    (Hint::W136, Wrap, "Output gain. Drag to set; double-click resets to 0 dB."),
    (Hint::W137, Wrap, "Depth. Scales Bell, Low / High Shelf, Even Tilt gains; cuts stay."),
    // The preset arrows.
    (Hint::W138, One, "Loads the list\u{2019}s previous preset."),
    (Hint::W139, One, "Loads the list\u{2019}s next preset."),
    // The analyzer drawer.
    (Hint::W157, Wrap, "Pre. The spectrum before processing; click to show or hide it."),
    (Hint::W158, Wrap, "Post. The spectrum after processing; click to show or hide it."),
    (Hint::W159, Wrap, "Freeze. Click to stop the spectrum falling; it keeps its peaks."),
    (Hint::W160, Wrap, "Range. How far below 0 dB the spectrum shows; click for the list."),
    (Hint::W161, Wrap, "Resolution. Higher is finer but slower to rise; click for the list."),
    (Hint::W162, Wrap, "Speed. How fast the spectrum falls back; click for the list."),
    (Hint::W163, Wrap, "Tilt. Tilts the shown spectrum about 1 kHz; click for the list."),
    // The output drawer's toggles.
    (Hint::W164, Wrap, "Auto gain. Offsets the average boost or cut of the bands."),
    (Hint::W165, Wrap, "Phase invert. Inverts the phase of the output."),
    (Hint::W166, Wrap, "Meter. Click to show or hide the level meter."),
    // The hover box's slope value and its shape button.
    (Hint::W167, Wrap, "Slope. Click for the list; wheel to step, double-click to type."),
    (Hint::W168, Wrap, "Shape. Click for every shape (Ctrl+Alt+click on its dot steps it)."),
    // The peak readout and the frequency scale.
    (Hint::W169, Wrap, "Peak level. The highest level so far; click to reset it."),
    (Hint::W170, Wrap, "Frequency scale. Drag to zoom and pan; double-click shows all."),
    // The band controls' dynamics section.
    (Hint::W172, Wrap, "Dynamic. The gain follows the level above a threshold."),
    (Hint::W174, Wrap, "Range. How far the gain may move: below 0 cuts, above boosts."),
    (Hint::W176, Wrap, "Auto. The threshold follows the signal by itself."),
    (Hint::W178, Wrap, "Threshold. The level above which the gain moves."),
    (Hint::W180, Wrap, "Attack. How fast the gain moves once over the threshold."),
    (Hint::W182, Wrap, "Release. How fast the gain comes back."),
    (Hint::W184, Wrap, "Detector. What the band listens to: its own area or a free range."),
    (Hint::W185, Wrap, "Low corner. Where the free range starts."),
    (Hint::W186, Wrap, "High corner. Where the free range ends."),
    (Hint::W193, Wrap, "Source. What the detector listens to: input or sidechain."),
    (Hint::W189Low, Wrap, "Low corner. At or above high, the detector hears a narrow band."),
    (Hint::W189High, Wrap, "High corner. At or below low, the detector hears a narrow band."),
];

/// The text of `hint` ([`TABLE`]).
#[must_use]
pub fn text(hint: Hint) -> &'static str {
    row(hint).map_or("", |&(_, _, t)| t)
}

/// The form of `hint` ([`TABLE`]).
#[must_use]
pub fn form(hint: Hint) -> Form {
    row(hint).map_or(Form::Wrap, |&(_, f, _)| f)
}

fn row(hint: Hint) -> Option<&'static (Hint, Form, &'static str)> {
    TABLE.iter().find(|(h, _, _)| *h == hint)
}
