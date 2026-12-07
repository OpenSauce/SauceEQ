//! Value strings exactly as the readouts show them.
//!
//! UI / host thread only: every function returns an allocated `String`.
//!
//! **Undisplayable input.** Callers normally pass clamped values
//! ([`crate::band::BandParams::clamp`]). Input that cannot be shown
//! meaningfully — NaN, ±inf, or a magnitude above [`DISPLAY_MAX`] — formats
//! as the placeholder [`INVALID_VALUE`] instead of `"NaN Hz"`, `"+inf dB"` or
//! a 300-digit string. Magnitudes below [`DISPLAY_MIN`] format as zero.
//! [`format_note`] returns `None` for the same input (and below
//! [`note::NOTE_HZ_MIN`]), because "no note" is a normal readout state there.
//! The placeholder and both limits are SauceEQ choices; such values are not
//! readouts.

use super::note;
use crate::band::{SLOPE_INDEX_DB, SLOPE_STEP_TOLERANCE, Slope};

/// Placeholder returned by the `format_*` functions for undisplayable input
/// (NaN, ±inf, magnitude above [`DISPLAY_MAX`]). SauceEQ choice.
pub const INVALID_VALUE: &str = "--";

/// Largest magnitude any `format_*` function displays. Far above every
/// parameter range (30 kHz, ±30 dB, 96 dB/oct), so only corrupt values hit
/// it. SauceEQ choice.
pub const DISPLAY_MAX: f64 = 1e9;

/// Magnitudes below this format as zero, so a subnormal does not print
/// hundreds of decimals. SauceEQ choice.
pub const DISPLAY_MIN: f64 = 1e-9;

/// `Some(value)` when it can be displayed (finite, magnitude at most
/// [`DISPLAY_MAX`]); magnitudes below [`DISPLAY_MIN`] become 0.0.
fn displayable(value: f64) -> Option<f64> {
    if !value.is_finite() || value.abs() > DISPLAY_MAX {
        None
    } else if value.abs() < DISPLAY_MIN {
        Some(0.0)
    } else {
        Some(value)
    }
}

/// Formats `value` with `sig` significant digits in plain decimal notation
/// (never fewer than 0 decimals; integers above `10^sig` keep all digits).
/// Undisplayable input gives [`INVALID_VALUE`].
fn significant(value: f64, sig: i32) -> String {
    let Some(value) = displayable(value) else {
        return INVALID_VALUE.to_owned();
    };
    if value == 0.0 {
        return format!("{:.*}", (sig - 1).max(0) as usize, value);
    }
    let exponent = value.abs().log10().floor() as i32;
    let decimals = (sig - 1 - exponent).max(0) as usize;
    let s = format!("{value:.decimals$}");
    // Rounding can carry into the next power of ten (99.9996 → "100.000");
    // drop one decimal so the digit count stays `sig` ("100.00").
    let carried = s
        .parse::<f64>()
        .is_ok_and(|r| r.abs() >= 10f64.powi(exponent + 1));
    if carried && decimals > 0 {
        format!("{value:.*}", decimals - 1)
    } else {
        s
    }
}

/// Integer when the value rounds to a whole number at one decimal, else one
/// decimal ("12", "7.7").
fn integer_or_one_decimal(value: f64) -> String {
    // `+ 0.0` turns -0.0 into 0.0 so "-0" never appears.
    let r = (value * 10.0).round() / 10.0 + 0.0;
    if r.fract() == 0.0 {
        format!("{r:.0}")
    } else {
        format!("{r:.1}")
    }
}

/// Frequency with 5 significant digits and " Hz": `44.555 Hz`, `176.14 Hz`,
/// `1787.0 Hz`, `12345 Hz`, `10.000 Hz`.
// "176.14 Hz", "44.555 Hz",
// "1787.0 Hz", "43.173 Hz"; 5-significant-digit rule INFERRED.
/// Undisplayable input gives [`INVALID_VALUE`].
pub fn format_frequency(hz: f64) -> String {
    if displayable(hz).is_none() {
        return INVALID_VALUE.to_owned();
    }
    format!("{} Hz", significant(hz, 5))
}

/// Hover readout: 4 significant digits and " Hz": `29.14 Hz`, `279.6 Hz`,
/// `1234 Hz`. At 10 kHz and above all integer digits are kept (`12345 Hz`;
/// UNVERIFIED).
// "29.14 Hz", "45.67 Hz",
// "279.6 Hz"; 4-digit rule INFERRED; above 1 kHz UNVERIFIED.
/// Undisplayable input gives [`INVALID_VALUE`].
pub fn format_frequency_short(hz: f64) -> String {
    if displayable(hz).is_none() {
        return INVALID_VALUE.to_owned();
    }
    format!("{} Hz", significant(hz, 4))
}

/// Gain: sign, 2 decimals, " dB": `+2.48 dB`, `-0.50 dB`, `0.00 dB`.
/// A value that rounds to zero prints unsigned. Undisplayable input gives
/// [`INVALID_VALUE`].
// "+2.48 dB", "+4.40 dB", "+24.99 dB";
// zero sign UNVERIFIED — provisional unsigned "0.00 dB"
pub fn format_gain(db: f64) -> String {
    let Some(db) = displayable(db) else {
        return INVALID_VALUE.to_owned();
    };
    let s = format!("{db:.2}");
    if s.parse::<f64>().is_ok_and(|r| r == 0.0) {
        "0.00 dB".to_owned()
    } else if db > 0.0 {
        format!("+{s} dB")
    } else {
        format!("{s} dB")
    }
}

/// Q: `Q: ` + 3 decimals: `Q: 1.000`, `Q: 0.945`. Undisplayable input gives
/// [`INVALID_VALUE`].
// "Q: 1.000", "Q: 0.945", "Q: 1.739"; Q ≥ 10
// formatting UNVERIFIED — provisional "Q: 10.000"
pub fn format_q(q: f64) -> String {
    let Some(q) = displayable(q) else {
        return INVALID_VALUE.to_owned();
    };
    format!("Q: {q:.3}")
}

/// Slope + " dB/oct", or `Brickwall`. On a list step (within [`SLOPE_STEP_TOLERANCE`]) the
/// whole number (`12 dB/oct`); anywhere else one decimal, ".0" kept (`15.0 dB/oct`,
/// `12.0 dB/oct` for 12.04, `7.8 dB/oct` for 7.7499995): the decimal tells the slope is not
/// the step. The decimal is [`Slope::quantised`]'s, the quantiser [`Slope::q_adjustable`] and
/// [`Slope::next_fixed`] use, so what is shown and the behaviour always agree. Undisplayable
/// dB/oct gives [`INVALID_VALUE`].
// "12 dB/oct", "7.7 dB/oct",
// "Brickwall"; slopes 0–96.
pub fn format_slope(slope: Slope) -> String {
    let Slope::DbPerOct(raw) = slope else {
        return "Brickwall".to_owned();
    };
    let Some(raw) = displayable(f64::from(raw)) else {
        return INVALID_VALUE.to_owned();
    };
    if let Some(step) = SLOPE_INDEX_DB
        .iter()
        .find(|&&step| (raw - step).abs() < SLOPE_STEP_TOLERANCE)
    {
        return format!("{step:.0} dB/oct");
    }
    match slope.quantised().db_per_oct() {
        Some(q) => format!("{q:.1} dB/oct"),
        None => INVALID_VALUE.to_owned(),
    }
}

/// Knob position (0..=1) as a percentage: `50%`, `12.5%`.
// Percent entry exists; display format UNVERIFIED —
// provisional integer-or-one-decimal with no space
/// Undisplayable input gives [`INVALID_VALUE`].
pub fn format_percent(normalized: f64) -> String {
    match displayable(normalized * 100.0) {
        Some(p) => format!("{}%", integer_or_one_decimal(p)),
        None => INVALID_VALUE.to_owned(),
    }
}

/// The Depth in the value tooltip: the scale × 100 with 4 significant digits, trailing zeros
/// kept, and `%` with no space: `200.0%`, `133.3%`, `100.0%`, `50.50%`, `0.000%`. Not the bar's
/// and drawer's whole-percent form. Undisplayable input gives [`INVALID_VALUE`].
pub fn format_depth_tooltip(scale: f64) -> String {
    match displayable(scale * 100.0) {
        Some(p) => format!("{}%", significant(p, 4)),
        None => INVALID_VALUE.to_owned(),
    }
}

/// Note readout `"G4 +00"`: sharp spelling, octave, space, cents always
/// signed and two digits (`"C#3 +13"`, `"A4 -07"`).
///
/// `None` for input that has no note: non-finite, below
/// [`note::NOTE_HZ_MIN`] (1 Hz; covers 0, negative and subnormal values) or
/// above [`DISPLAY_MAX`].
// Tooltip "392.00 Hz" / "G4 +00".
pub fn format_note(hz: f64) -> Option<String> {
    if !(hz.is_finite() && (note::NOTE_HZ_MIN..=DISPLAY_MAX).contains(&hz)) {
        return None;
    }
    let (name, octave, cents) = note::hz_to_note(hz);
    Some(format!("{}{} {:+03}", name.as_str(), octave, cents))
}

/// Frequency-scale label: `20`, `50`, `100`, `600`, `1k`, `2k`, `10k`, `20k`.
/// Non-integer values get one decimal (`1.5k`; INFERRED, no such label seen).
// Grid labels "20 50 100 200 500 1k 2k 5k 10k 20k";
// zoomed "600 700 800 900 1k".
/// Undisplayable input gives [`INVALID_VALUE`].
pub fn format_scale_label(hz: f64) -> String {
    let Some(hz) = displayable(hz) else {
        return INVALID_VALUE.to_owned();
    };
    // Round to the displayed precision first so 999.96 becomes "1k", not "1000".
    let hz = (hz * 10.0).round() / 10.0;
    if hz >= 1000.0 {
        format!("{}k", integer_or_one_decimal(hz / 1000.0))
    } else {
        integer_or_one_decimal(hz)
    }
}

/// Dynamic range: the gain's format (`-6.00 dB`, `+12.00 dB`, `0.00 dB`; the sign tells cut
/// from boost). Undisplayable input gives [`INVALID_VALUE`].
// SauceEQ choice; provisional until the dynamics design names the readout.
pub fn format_range(db: f64) -> String {
    format_gain(db)
}

/// Dynamic threshold in dBFS, one decimal: `-30.0 dBFS`, `-80.0 dBFS`, `0.0 dBFS` (a value that
/// rounds to zero prints unsigned). Undisplayable input gives [`INVALID_VALUE`].
// SauceEQ choice; provisional until the dynamics design names the readout.
pub fn format_threshold(dbfs: f64) -> String {
    let Some(dbfs) = displayable(dbfs) else {
        return INVALID_VALUE.to_owned();
    };
    // `+ 0.0` turns -0.0 into 0.0 so "-0.0" never appears.
    let r = (dbfs * 10.0).round() / 10.0 + 0.0;
    format!("{r:.1} dBFS")
}

/// A Free detector corner: the frequency's format (`100.00 Hz`, `10000 Hz`). Undisplayable
/// input gives [`INVALID_VALUE`].
pub fn format_corner(hz: f64) -> String {
    format_frequency(hz)
}

/// Attack or release setting, given in percent (0 … 100): `50%`, `12.5%`. Undisplayable input
/// gives [`INVALID_VALUE`].
// SauceEQ choice; the design may later show times instead (the setting stays a percent).
pub fn format_time_percent(pct: f64) -> String {
    match displayable(pct) {
        Some(p) => format!("{}%", integer_or_one_decimal(p)),
        None => INVALID_VALUE.to_owned(),
    }
}

/// Depth, given as a factor (1.0 = 100 %): `100%`, `50%`, `200%`, `12.5%`.
/// Undisplayable input gives [`INVALID_VALUE`].
pub fn format_depth(scale: f64) -> String {
    format_percent(scale)
}

#[cfg(test)]
mod tests {
    use super::super::note::{NoteName, note_to_hz};
    use super::super::parse;
    use super::*;

    // Frequency, 5 significant digits.
    #[test]
    fn format_frequency_rules() {
        let cases: &[(f64, &str)] = &[
            (44.555, "44.555 Hz"),  // vid@0:35
            (176.14, "176.14 Hz"),  // manual image eqdisplay@2x
            (1787.0, "1787.0 Hz"),  // vid@0:50
            (827.87, "827.87 Hz"),  // manual image
            (43.173, "43.173 Hz"),  // vid@1:20
            (392.0, "392.00 Hz"),   // piano tooltip
            (12_345.0, "12345 Hz"), // spec design
            (10.0, "10.000 Hz"),    // spec design (FREQ_MIN)
            (30_000.0, "30000 Hz"), // FREQ_MAX
            (99.9996, "100.00 Hz"), // carry keeps 5 digits
            (999.996, "1000.0 Hz"), // carry keeps 5 digits
            (1000.0, "1000.0 Hz"),
        ];
        for &(hz, want) in cases {
            assert_eq!(format_frequency(hz), want, "{hz}");
        }
    }

    // Hover readout, 4 significant digits.
    #[test]
    fn format_frequency_short_rules() {
        let cases: &[(f64, &str)] = &[
            (29.14, "29.14 Hz"), // vid@0:20
            (45.67, "45.67 Hz"), // vid@0:35
            (279.6, "279.6 Hz"), // manual image spectrumgrab@2x
            (1234.0, "1234 Hz"), // spec design
            (29.137, "29.14 Hz"),
        ];
        for &(hz, want) in cases {
            assert_eq!(format_frequency_short(hz), want, "{hz}");
        }
    }

    // Gain.
    // The Depth tooltip's form, the design's literals.
    #[test]
    fn format_depth_tooltip_rules() {
        let cases: &[(f64, &str)] = &[
            (2.0, "200.0%"),
            (1.3333, "133.3%"),
            (1.0, "100.0%"),
            (0.505, "50.50%"),
            (0.0, "0.000%"),
        ];
        for &(scale, want) in cases {
            assert_eq!(format_depth_tooltip(scale), want, "{scale}");
        }
        assert_eq!(format_depth_tooltip(f64::NAN), INVALID_VALUE);
    }

    #[test]
    fn format_gain_rules() {
        let cases: &[(f64, &str)] = &[
            (2.48, "+2.48 dB"),   // manual image
            (4.40, "+4.40 dB"),   // vid@0:35
            (3.29, "+3.29 dB"),   // vid@0:50
            (24.99, "+24.99 dB"), // manual image
            (-0.5, "-0.50 dB"),   // spec design
            (0.0, "0.00 dB"),     // provisional unsigned zero
            (-0.001, "0.00 dB"),  // rounds to zero → unsigned
            (0.004, "0.00 dB"),
            (-30.0, "-30.00 dB"),
            (12.25, "+12.25 dB"),
        ];
        for &(db, want) in cases {
            assert_eq!(format_gain(db), want, "{db}");
        }
    }

    // Q.
    #[test]
    fn format_q_rules() {
        let cases: &[(f64, &str)] = &[
            (1.0, "Q: 1.000"),   // manual image
            (0.945, "Q: 0.945"), // vid@0:35
            (0.590, "Q: 0.590"), // vid@0:50
            (1.739, "Q: 1.739"), // manual image
        ];
        for &(q, want) in cases {
            assert_eq!(format_q(q), want, "{q}");
        }
    }

    // Slope.
    #[test]
    fn format_slope_rules() {
        let cases: &[(Slope, &str)] = &[
            (Slope::DbPerOct(12.0), "12 dB/oct"), // manual image
            (Slope::DbPerOct(7.7), "7.7 dB/oct"), // vid@1:20
            (Slope::DbPerOct(18.0), "18 dB/oct"), // vid@1:35 tooltip
            (Slope::DbPerOct(96.0), "96 dB/oct"), // vid@1:35 menu
            (Slope::DbPerOct(0.0), "0 dB/oct"),   // vid@1:35 menu
            (Slope::DbPerOct(3.5), "3.5 dB/oct"), // manual "3.5 dB/oct"
            (Slope::Brickwall, "Brickwall"),      // vid@1:35 menu
            // Off a step: one decimal, ".0" kept (approach §5).
            (Slope::DbPerOct(15.0), "15.0 dB/oct"),
            (Slope::DbPerOct(42.0), "42.0 dB/oct"),
            (Slope::DbPerOct(60.0), "60.0 dB/oct"),
            (Slope::DbPerOct(12.04), "12.0 dB/oct"),
            (Slope::DbPerOct(11.96), "12.0 dB/oct"),
            (Slope::DbPerOct(7.75), "7.8 dB/oct"),
            (Slope::DbPerOct(7.749_999_5), "7.8 dB/oct"),
            (Slope::DbPerOct(-0.01), "0.0 dB/oct"),
            // The shared quantiser (Slope::quantised): 6.04 is "6.0", 6.05 "6.1".
            (Slope::DbPerOct(5.96), "6.0 dB/oct"),
            (Slope::DbPerOct(6.04), "6.0 dB/oct"),
            (Slope::DbPerOct(6.05), "6.1 dB/oct"),
            // f32 index noise within the step tolerance still reads as the step; 1e-3 off
            // does not.
            (Slope::DbPerOct(18.000_002), "18 dB/oct"),
            (Slope::DbPerOct(47.999), "48.0 dB/oct"),
        ];
        for &(slope, want) in cases {
            assert_eq!(format_slope(slope), want, "{slope:?}");
        }
    }

    // Note readout.
    #[test]
    fn format_note_cases() {
        let cases: &[(f64, &str)] = &[
            (392.0, "G4 +00"), // manual image tooltip
            // The "G4 +00" pattern with "C#3+13".
            (note_to_hz(NoteName::CSharp, 3, 13.0), "C#3 +13"),
            // Spec design: negative cents two digits "A4 -07".
            (note_to_hz(NoteName::A, 4, -7.0), "A4 -07"),
            // man:pianodisplay "D#5 +13".
            (note_to_hz(NoteName::DSharp, 5, 13.0), "D#5 +13"),
            // A4 = 440 Hz, middle C = C4.
            (440.0, "A4 +00"),
            (261.6256, "C4 +00"),
        ];
        for &(hz, want) in cases {
            assert_eq!(format_note(hz).as_deref(), Some(want), "{hz}");
        }
        // Review rev 2: no note for non-finite or non-positive input.
        for hz in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -440.0] {
            assert_eq!(format_note(hz), None, "{hz}");
        }
        // Review rev 3: subnormal / sub-1 Hz / absurd input has no note
        // (5e-324 used to give "E-178956972 +00").
        for hz in [5e-324, 0.999, 1e300, f64::MAX] {
            assert_eq!(format_note(hz), None, "{hz}");
        }
        assert_eq!(format_note(1.0).as_deref(), Some("C-4 -38")); // the floor itself: MIDI -36.38
    }

    // Review rev 3: undisplayable input never prints "NaN", "inf" or a
    // 300-character string; it gives the documented placeholder.
    #[test]
    fn undisplayable_input_gives_placeholder() {
        for v in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            1e300,
            -1e300,
            1.1e9,
        ] {
            assert_eq!(format_frequency(v), INVALID_VALUE, "{v}");
            assert_eq!(format_frequency_short(v), INVALID_VALUE, "{v}");
            assert_eq!(format_gain(v), INVALID_VALUE, "{v}");
            assert_eq!(format_q(v), INVALID_VALUE, "{v}");
            assert_eq!(format_percent(v), INVALID_VALUE, "{v}");
            assert_eq!(format_scale_label(v), INVALID_VALUE, "{v}");
            let s = Slope::DbPerOct(v as f32);
            assert_eq!(format_slope(s), INVALID_VALUE, "{v}");
        }
        // Subnormal input formats as zero, not hundreds of decimals.
        assert_eq!(format_frequency(5e-324), "0.0000 Hz");
        assert_eq!(format_frequency_short(5e-324), "0.000 Hz");
        assert_eq!(format_gain(5e-324), "0.00 dB");
        assert_eq!(format_q(5e-324), "Q: 0.000");
        assert_eq!(format_scale_label(5e-324), "0");
        // The limit itself still displays.
        assert_eq!(format_frequency(DISPLAY_MAX), "1000000000 Hz");
        for f in [
            format_frequency(1e300),
            format_gain(5e-324),
            format_frequency(5e-324),
        ] {
            assert!(f.len() < 20, "{f}");
        }
    }

    // Grid labels (20 50 100 200 500 1k 2k 5k
    // 10k 20k) and zoomed (600 … 900, 1k).
    #[test]
    fn format_scale_label_cases() {
        let cases: &[(f64, &str)] = &[
            (20.0, "20"),      // LV grid labels
            (50.0, "50"),      // LV grid labels
            (100.0, "100"),    // LV grid labels
            (200.0, "200"),    // LV grid labels
            (500.0, "500"),    // LV grid labels
            (600.0, "600"),    // manual image zoomed
            (900.0, "900"),    // manual image zoomed
            (1000.0, "1k"),    // manual image grid labels
            (2000.0, "2k"),    // LV grid labels
            (5000.0, "5k"),    // LV grid labels
            (10_000.0, "10k"), // LV grid labels
            (20_000.0, "20k"), // LV grid labels
            (1500.0, "1.5k"),  // INFERRED (no fractional label observed)
            (999.96, "1k"),    // review rev 2: round before the k threshold
            (999.94, "999.9"), // INFERRED one-decimal rule below 1 kHz
        ];
        for &(hz, want) in cases {
            assert_eq!(format_scale_label(hz), want, "{hz}");
        }
    }

    // Percent display format is UNVERIFIED; all cases INFERRED from the
    // entry form "50%" (no space).
    #[test]
    fn format_percent_cases() {
        assert_eq!(format_percent(0.5), "50%");
        assert_eq!(format_percent(0.125), "12.5%");
        assert_eq!(format_percent(0.0), "0%");
        assert_eq!(parse::parse_percent(&format_percent(0.25)), Some(0.25));
    }

    // Round trip format(parse(s)) == s for every documented display string.
    #[test]
    fn round_trip_documented_strings() {
        for s in [
            "44.555 Hz",
            "176.14 Hz",
            "1787.0 Hz",
            "827.87 Hz",
            "43.173 Hz",
            "392.00 Hz",
            "12345 Hz",
            "10.000 Hz",
        ] {
            let v = parse::parse_frequency(s).unwrap();
            assert_eq!(format_frequency(v), s);
        }
        for s in ["29.14 Hz", "279.6 Hz", "45.67 Hz", "1234 Hz"] {
            let v = parse::parse_frequency(s).unwrap();
            assert_eq!(format_frequency_short(v), s);
        }
        for s in ["+2.48 dB", "+4.40 dB", "+24.99 dB", "-0.50 dB", "0.00 dB"] {
            let v = parse::parse_gain(s).unwrap();
            assert_eq!(format_gain(v), s);
        }
        for s in ["Q: 1.000", "Q: 0.945", "Q: 0.590", "Q: 1.739"] {
            let v = parse::parse_q(s).unwrap();
            assert_eq!(format_q(v), s);
        }
        for s in [
            "12 dB/oct",
            "7.7 dB/oct",
            "18 dB/oct",
            "3.5 dB/oct",
            "15.0 dB/oct",
            "7.8 dB/oct",
            "Brickwall",
        ] {
            let v = parse::parse_slope(s).unwrap();
            assert_eq!(format_slope(v), s);
        }
        // Notes: typed "C#3+13" / "D#5 +13" read back in display form.
        let cases = [
            ("C#3+13", "C#3 +13"),
            ("D#5 +13", "D#5 +13"),
            ("A4", "A4 +00"),
            ("G4", "G4 +00"),
        ];
        for (typed, shown) in cases {
            let v = parse::parse_frequency(typed).unwrap();
            assert_eq!(format_note(v).as_deref(), Some(shown));
        }
        // Typed "A4" shows 440.00 Hz.
        assert_eq!(
            format_frequency(parse::parse_frequency("A4").unwrap()),
            "440.00 Hz"
        );
    }
}
