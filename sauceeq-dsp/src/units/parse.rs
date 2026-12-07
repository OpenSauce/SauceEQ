//! Typed-entry parsing for the frequency, gain, Q and slope fields, and the output gain and
//! Depth fields ([`parse_output_gain`], [`parse_depth`]).
//!
//! Every parser trims surrounding whitespace, is case-insensitive for unit
//! suffixes and note letters, and accepts a decimal comma in place of a
//! decimal point ("1,5k" → 1500 Hz, "1,000" → 1 Hz).
//!
//! **Out of range clamps, never rejects; only impossible tokens reject**
//! ("C11", "99999", "0x",
//! "±100000%", "1000" for Q all end at the range limits;
//! "40k", "C12", "inf" at 30 kHz, "nan" at 10 Hz, GAIN "0x" / "-0x" at −30 dB,
//! Q "0" / "-1" at 0.025):
//!
//! - A well-formed *number* outside the parameter range is returned as parsed:
//!   `"50k"` gives 50000 Hz, `"40"` dB gives 40 dB, `"150%"` gives a position
//!   past the knob end. Clamping belongs to the caller (the band model,
//!   [`crate::band::BandParams::clamp`]), so such entries end at the range
//!   limit. Where the value itself is not representable it saturates to the
//!   range end it heads for: a number too large for an f64 (a 400-digit
//!   string, `"1e400"`, `"1" + 306 zeros + "k"`, a 400-digit ratio or percent;
//!   frequency 30000 / 10 Hz, gain ±30 dB, Q 40 / 0.025, slope 96 / 0 dB/oct,
//!   output gain `f64::MAX` / −inf, Depth ±`f64::MAX`), a log-skewed percent
//!   that overflows to +inf or underflows to 0 (`"100000%"` / `"-100000%"` on
//!   frequency or Q), the ratio `"0x"` (−inf dB) on gain, a note whose octave
//!   lies outside [`note::OCTAVE_MIN`]..=[`note::OCTAVE_MAX`] or whose cents
//!   overflow (`"A13"` 30 kHz, `"C-3"` 10 Hz), and in frequency only the words
//!   `inf` (30 kHz) and `nan` (10 Hz). Every parser returns a finite value or
//!   `None`; only the output gain's floor is −inf.
//! - Numbers take an exponent (`"1e3"` = 1000, `"1e1"` dB = 10 dB) in every
//!   field and with every suffix (see `number`).
//! - A token that cannot denote a value is `None`: garbage, `inf`/`nan` outside
//!   frequency and in any other spelling (`"-inf"`, `"infinity"`, `"inf Hz"`),
//!   a malformed exponent (`"1e"`, `"1e3.5"`), a negative ratio, a note in gain
//!   or Q, a ratio in frequency or Q, and a malformed note (`"A-"`, `"A #4"`,
//!   `"H4"`, `"A13 foo"`).
//!
//! The note grammar is `parse_note`'s: a space may stand before the octave
//! (`"A 4"`), and a sign followed by a space drops the number after it
//! (`"A4 + 13"` = A4).
//!
//! Percentages (`"50%"`) are knob *positions* mapped through each parameter's
//! skew ("50%" puts a knob exactly in the middle position; frequency and Q
//! log, gain linear).

use super::{freq, gain, note, q};
use crate::band::{SLOPE_MAX, Slope};
use crate::dynamics::{CORNER_MAX_HZ, CORNER_MIN_HZ, THRESHOLD_MAX_DBFS, THRESHOLD_MIN_DBFS};

/// Normalises a decimal comma to a point (only when the string has exactly
/// one comma and no point), and trims.
// "1,5k" → 1500.0 Hz, "1,000" → 1 Hz → 10.000 Hz.
fn normalise(s: &str) -> String {
    let t = s.trim();
    if !t.contains('.') && t.matches(',').count() == 1 {
        t.replace(',', ".")
    } else {
        t.to_owned()
    }
}

/// Strict decimal number: optional sign, digits with at most one point, at
/// least one digit, then optionally an exponent: `e` or `E`, an optional sign
/// and at least one digit (`"1e3"`, `"1E3"`, `"1e+3"`, `"1.5e3"`, `"2e-1"`).
/// No `inf`/`nan` (which `f64::from_str` would accept; [`parse_frequency`]
/// reads those two words itself). A well-formed number too large for an f64
/// (a 400-digit string, `"1e400"`) is ±inf, never NaN: each parser saturates
/// it to the range end it heads for (see `saturate`).
// FREQ "1e3" → 999.999853 Hz, GAIN "1e1" →
// +10.000000 dB. The other spellings ("1E3", "1e+3", "1.5e3", "2e-1") and,
// since every parser shares this function, the exponent with a suffix and in the other fields
// ("1e3Hz", "1e0k", Q "1e0", "1e1%", a slope, note cents "A4+1e2").
fn number(s: &str) -> Option<f64> {
    let s = s.trim();
    let body = s.strip_prefix(['+', '-']).unwrap_or(s);
    let (mantissa, exponent) = match body.find(['e', 'E']) {
        Some(i) => (&body[..i], Some(&body[i + 1..])),
        None => (body, None),
    };
    let mut digits = 0;
    let mut points = 0;
    for c in mantissa.chars() {
        match c {
            '0'..='9' => digits += 1,
            '.' => points += 1,
            _ => return None,
        }
    }
    if digits == 0 || points > 1 {
        return None;
    }
    if let Some(exponent) = exponent {
        let exp_digits = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
        if exp_digits.is_empty() || !exp_digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
    }
    s.parse().ok()
}

/// A value f64 cannot hold, saturated to the range end it heads for: +inf → `max`, −inf → `min`;
/// NaN is `None`; anything else as is (the caller clamps it).
// Issue #35: "1e400" → the top of the range, "-1e400" → the bottom.
fn saturate(v: f64, min: f64, max: f64) -> Option<f64> {
    if v.is_nan() {
        None
    } else if v == f64::INFINITY {
        Some(max)
    } else if v == f64::NEG_INFINITY {
        Some(min)
    } else {
        Some(v)
    }
}

/// Strips an ASCII suffix case-insensitively, returning the trimmed rest.
fn strip_suffix_ci<'a>(s: &'a str, suffix: &str) -> Option<&'a str> {
    let n = s.len().checked_sub(suffix.len())?;
    if s.is_char_boundary(n) && s[n..].eq_ignore_ascii_case(suffix) {
        Some(s[..n].trim_end())
    } else {
        None
    }
}

/// Strips an ASCII prefix case-insensitively, returning the trimmed rest.
fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() >= prefix.len()
        && s.is_char_boundary(prefix.len())
        && s[..prefix.len()].eq_ignore_ascii_case(prefix)
    {
        Some(s[prefix.len()..].trim_start())
    } else {
        None
    }
}

/// `"50%"` → `0.5` (a knob position, 0..=1 for 0–100 %). The `%` is required;
/// a space before it is allowed. Values outside 0–100 % are returned as parsed; a percent too
/// large for an f64 saturates to ±`f64::MAX`.
// "50%" puts a knob exactly in the middle position.
pub fn parse_percent(s: &str) -> Option<f64> {
    let t = normalise(s);
    let rest = t.strip_suffix('%')?;
    number(rest).and_then(|p| saturate(p / 100.0, -f64::MAX, f64::MAX))
}

/// Note name with optional cents: letter `A`–`G` (either case, no `H`),
/// optional `#` or `b` directly after it, optional whitespace, octave (may be
/// negative, e.g. `E-1`), then optional cents.
///
/// - Cents are a `+` or `-` **directly** followed by a number, with or without
///   a space before the sign (`C#3+13`, `D#5 +13`, `A4 -7`, `A4+100`).
/// - A `+` or `-` followed by whitespace and then an unsigned number is ignored
///   together with that number, and the note is kept (`"A4 + 13"`, `"A4+ 13"`
///   = A4 = 440 Hz).
/// - Any other tail is `None`: a sign with nothing after it (`"C4+"`,
///   `"A4 +"`), a signed number after the spaced sign (`"A4 + -13"`), a bare
///   number (`"A4 13"`), text (`"A4 foo"`, `"C#3x"`). So is a space between the
///   letter and the accidental (`"A #4"`).
///
/// A well-formed note whose octave lies outside
/// [`note::OCTAVE_MIN`]..=[`note::OCTAVE_MAX`] (or does not fit an i32) saturates
/// to the band range end it heads for without any arithmetic (`"A13"`,
/// `"A99999999999999999999"` → 30000 Hz; `"C-3"`, `"C-2147483648"` → 10 Hz),
/// and so do cents too large for the arithmetic (`"A4+" + 400 nines` →
/// 30000 Hz). Inside, a note beyond the band range is returned as is and
/// clamped by the caller (`"C11"` = 33488 Hz, `"C12"` = 66976 Hz → 30000 Hz).
// "A4" = 440 Hz, "C#3+13"; flats, sharps,
// enharmonics ("B#3" = C4, "Cb4" = B3), either case, octaves −1 and 11 clamped, cents glued
// ("C#3+13") and after a space ("D#5 +13").
// "A 4" → 440.0 Hz, "A4 + 13" → 439.999988 Hz,
// "A4+ 13" → 440.0 Hz, "A4+100" → 466.163646 Hz, "E#4" → 349.228298 Hz, "C-1" → 8.175799 Hz,
// "B-2" → 7.716926 Hz, "H4" rejected, "Db4" → 277.182562 Hz.
// The space before the octave after an accidental ("C# 3", "Bb 3") follows
// "A 4"; the "-" forms "A4 - 13", "A4- 13" → 440 Hz follow the "+" forms.
// Rejected: "A #4", "C4+", "A4 +", "A4 + -13", "A4 13", "A4 foo";
// the tail is deliberately not lenient beyond the forms above.
fn parse_note(s: &str) -> Option<f64> {
    let mut chars = s.char_indices().peekable();
    let (_, letter) = chars.next()?;
    let mut semitone = match letter.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    match chars.peek() {
        Some((_, '#')) => {
            semitone += 1;
            chars.next();
        }
        Some((_, 'b')) => {
            semitone -= 1;
            chars.next();
        }
        _ => {}
    }
    let start = chars.peek().map(|&(i, _)| i)?;
    // Whitespace may stand before the octave ("A 4").
    let rest = s[start..].trim_start();
    // Octave: optional '-' then digits.
    let digits_from = usize::from(rest.starts_with('-'));
    let octave_len = digits_from
        + rest[digits_from..]
            .bytes()
            .take_while(u8::is_ascii_digit)
            .count();
    if octave_len == digits_from {
        return None;
    }
    // An octave outside the range ("A13", "C-3", "A999999999", "C-2147483648") saturates to
    // the band range end it heads for, before any arithmetic, so nothing can overflow. The
    // octave is a sign and ASCII digits, so a failed i32 parse is an overflow on its sign's side.
    let octave = match rest[..octave_len].parse::<i32>() {
        Ok(o) if o < note::OCTAVE_MIN => Err(freq::FREQ_MIN),
        Ok(o) if o > note::OCTAVE_MAX => Err(freq::FREQ_MAX),
        Ok(o) => Ok(o),
        Err(_) if digits_from == 1 => Err(freq::FREQ_MIN),
        Err(_) => Err(freq::FREQ_MAX),
    };
    let tail = rest[octave_len..].trim_start();
    let cents = match tail.strip_prefix(['+', '-']) {
        None if tail.is_empty() => 0.0,
        None => return None,
        // A sign followed by whitespace: the number after it is dropped, the note kept
        // ("A4 + 13", "A4+ 13"). The dropped part must still be an unsigned number.
        Some(after) if after.starts_with(char::is_whitespace) => {
            let dropped = after.trim_start();
            if dropped.starts_with(['+', '-']) {
                return None;
            }
            number(dropped)?;
            0.0
        }
        // The sign directly followed by the number: cents ("A4+100", "D#5 +13").
        Some(_) => number(tail)?,
    };
    // The tail is checked first: "A13 foo" stays `None`.
    let octave = match octave {
        Ok(octave) => octave,
        Err(end) => return Some(end),
    };
    let midi = note::midi_number(note::NoteName::C, octave) + semitone;
    // Cents past what f64 holds give +inf Hz or 0 Hz: the range ends.
    saturate_skew(
        note::midi_to_hz(midi as f64 + cents / 100.0),
        freq::FREQ_MIN,
        freq::FREQ_MAX,
    )
}

/// A log-skewed percent's value that f64 cannot hold, saturated to the range end it heads for:
/// +inf → `max`, an underflow to 0 → `min`; anything else as computed. A finite position never
/// gives NaN through the skews; NaN would still be `None`.
// "100000%" → 30000 Hz / Q 40, "-100000%" → 10.000 Hz /
// Q 0.025.
fn saturate_skew(v: f64, min: f64, max: f64) -> Option<f64> {
    if v.is_nan() {
        None
    } else if v == f64::INFINITY {
        Some(max)
    } else if v <= 0.0 {
        Some(min)
    } else {
        Some(v)
    }
}

/// Frequency in Hz from typed text.
///
/// Accepts `100`, `2k`, `2.5k`, `2K`, `1e3`, optional `Hz` / `kHz` suffix with
/// or without a space (`100Hz`, `2 kHz`), note names (`A4`, `a4`, `C#3+13`,
/// `D#5 +13`, `Bb3`, `A 4`, `A4 + 13`; see `parse_note`), percentages
/// (`50%` → 547.72 Hz via the log skew) and the words `inf` (→ 30 kHz) and
/// `nan` (→ 10 Hz). A leading letter other than those two words makes the
/// text a note: `"E3"` is E3 = 164.81 Hz, not a number. Not clamped; a
/// number, note or percent past what f64 holds saturates to 10 Hz / 30 kHz.
pub fn parse_frequency(s: &str) -> Option<f64> {
    let t = normalise(s);
    if t.ends_with('%') {
        return parse_percent(&t).and_then(|p| {
            saturate_skew(freq::normalized_to_hz(p), freq::FREQ_MIN, freq::FREQ_MAX)
        });
    }
    // FREQ "inf" → 29999.981 Hz, the 30 kHz end;
    // "nan" → 10.000000 Hz, in either case ("Inf", "NaN"). "-inf", "+inf", "-nan",
    // "infinity", "inf Hz" stay
    // rejected.
    if t.eq_ignore_ascii_case("inf") {
        return Some(freq::FREQ_MAX);
    }
    if t.eq_ignore_ascii_case("nan") {
        return Some(freq::FREQ_MIN);
    }
    if t.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return parse_note(&t);
    }
    // "1.5kHz" (capital H), "Hz" alone and "khz".
    let t = strip_suffix_ci(&t, "hz").unwrap_or(&t);
    // "1k" gives 1000 Hz.
    let hz = match strip_suffix_ci(t, "k") {
        Some(rest) => number(rest)? * 1000.0,
        None => number(t)?,
    };
    saturate(hz, freq::FREQ_MIN, freq::FREQ_MAX)
}

/// Gain in dB from typed text.
///
/// Accepts `-3`, `+2.5`, `3dB`, `3 dB`, amplitude ratios `2x` →
/// 20·log10(2) = 6.0206 dB, and percentages (`50%` → 0 dB, linear). The
/// ratio `0x` (−inf dB) saturates to the lower gain end, −30 dB; a negative
/// ratio is `None`. Not clamped; a number, ratio or percent past what f64 holds
/// saturates to ±30 dB.
// "2x" gives +6 dB; percent is linear in gain.
pub fn parse_gain(s: &str) -> Option<f64> {
    let t = normalise(s);
    if t.ends_with('%') {
        return parse_percent(&t)
            .and_then(|p| saturate(gain::normalized_to_db(p), gain::GAIN_MIN, gain::GAIN_MAX));
    }
    // "2x" → "+6.02 dB" (not rounded to 6.0), "0x" →
    // −30.00 dB. A negative ratio is not in the table.
    if let Some(rest) = strip_suffix_ci(&t, "x") {
        let ratio = number(rest)?;
        // 20·log10(0) = −inf: saturate to the lower gain end (−0 included).
        return if ratio == 0.0 {
            Some(gain::GAIN_MIN)
        } else if ratio > 0.0 {
            saturate(20.0 * ratio.log10(), gain::GAIN_MIN, gain::GAIN_MAX)
        } else {
            None
        };
    }
    // "3dB", the spaced and lower-case forms.
    let t = strip_suffix_ci(&t, "db").unwrap_or(&t);
    saturate(number(t)?, gain::GAIN_MIN, gain::GAIN_MAX)
}

/// Q from typed text: `1`, `0.707`, optional `Q` / `Q:` prefix (so the
/// displayed `Q: 1.000` round-trips), percentages via the log skew over
/// 0.025 … 40 (`50%` → 1.000). Not clamped; a number or percent past what f64
/// holds saturates to 0.025 / 40.
// Percent works for every value; the range is 0.025 … 40 and
// the 50 % midpoint 1.000, log-shaped between them.
pub fn parse_q(s: &str) -> Option<f64> {
    let t = normalise(s);
    let t = strip_prefix_ci(&t, "q:")
        .or_else(|| strip_prefix_ci(&t, "q"))
        .unwrap_or(&t);
    if t.ends_with('%') {
        return parse_percent(t).and_then(|p| {
            saturate_skew(
                q::normalized_to_q(p),
                q::Q_MIN_PROVISIONAL,
                q::Q_MAX_PROVISIONAL,
            )
        });
    }
    saturate(number(t)?, q::Q_MIN_PROVISIONAL, q::Q_MAX_PROVISIONAL)
}

/// Slope from typed text: `12`, `7.7`, `96 dB/oct`, `12dB/octave`, `12 dB`,
/// `Brickwall` (any case). Not clamped (and Brickwall is returned even though
/// only cuts allow it; [`crate::band::Shape::clamp_slope`] decides). A number
/// past what f32 holds saturates: above → [`SLOPE_MAX`], below → 0 dB/oct (the
/// caller raises that to the shape's minimum).
///
/// Percentages are **not** accepted: the slope's percent mapping (linear?
/// from which minimum?) is unknown.
// Strings "12 dB/oct", "7.7 dB/oct", "Brickwall"; slope values 0–96.
pub fn parse_slope(s: &str) -> Option<Slope> {
    let t = normalise(s);
    if t.eq_ignore_ascii_case("brickwall") {
        return Some(Slope::Brickwall);
    }
    let t = strip_suffix_ci(&t, "db/octave")
        .or_else(|| strip_suffix_ci(&t, "db/oct"))
        .or_else(|| strip_suffix_ci(&t, "db"))
        .unwrap_or(&t);
    // An f64 above f32::MAX (or an f64 overflow) casts to ±inf: the range ends.
    let v = number(t)? as f32;
    Some(Slope::DbPerOct(if v == f32::INFINITY {
        SLOPE_MAX
    } else if v == f32::NEG_INFINITY {
        0.0
    } else {
        v
    }))
}

/// The minus signs a typed value may start with: ASCII `-` and the minus sign `−` (U+2212), as
/// the output gain field accepts "−∞" and "−3".
const MINUS_SIGNS: [char; 2] = ['-', '\u{2212}'];

/// A leading minus sign (either of [`MINUS_SIGNS`]) taken off `t`: whether there was one, and
/// the rest. A second sign after it is `None` (`"--3"`, `"−+3"`).
fn minus(t: &str) -> Option<(bool, &str)> {
    match t.strip_prefix(MINUS_SIGNS) {
        Some(rest) if rest.trim_start().starts_with(['+', '-', '\u{2212}']) => None,
        Some(rest) => Some((true, rest.trim_start())),
        None => Some((false, t)),
    }
}

/// The output gain in dB from typed text (its typed field): `-3`, `+1.5`, `-3 dB`,
/// `-3dB`, a leading minus sign `−` (U+2212) as `-`, and the floor written `-inf`, `−inf`, `-∞`
/// or `−∞` (any case, with or without `dB`) → `f64::NEG_INFINITY`. `inf` or `∞` without a minus
/// is `None` (no gain is +∞), and so is every other word. Not clamped: the caller clamps to the
/// output gain's range (above the top → the top, at or below the floor → −∞). A number past
/// what f64 holds saturates: up → `f64::MAX`, down → −inf (the floor).
// Our own rule: "-inf" / "−∞" / "-∞" are the range's floor.
pub fn parse_output_gain(s: &str) -> Option<f64> {
    let t = normalise(s);
    let t = strip_suffix_ci(&t, "db").unwrap_or(&t);
    let (negative, body) = minus(t)?;
    if body.eq_ignore_ascii_case("inf") || body == "\u{221E}" {
        return negative.then_some(f64::NEG_INFINITY);
    }
    let v = number(body)?;
    saturate(if negative { -v } else { v }, f64::NEG_INFINITY, f64::MAX)
}

/// The Depth (the band-gain factor, 1.0 = 100 %) from typed text (its typed field): a
/// percent, with or without the `%` — `"50"` and `"50%"` are both 0.5 — and a leading `−`
/// (U+2212) as `-`. Not clamped: the caller clamps to Depth's range. A number past what f64
/// holds saturates to ±`f64::MAX`.
// Our own rule: a bare number is percent.
pub fn parse_depth(s: &str) -> Option<f64> {
    let t = normalise(s);
    let t = t.strip_suffix('%').map_or(t.as_str(), str::trim_end);
    let (negative, body) = minus(t)?;
    let v = number(body)?;
    saturate(if negative { -v } else { v } / 100.0, -f64::MAX, f64::MAX)
}

/// Dynamic range in dB: the gain's grammar ([`parse_gain`]: `-6`, `+12 dB`, `2x`, `50%` → 0 dB
/// over the same linear −30 … +30 dB). Not clamped
/// ([`crate::band::Dynamics::clamp`]).
pub fn parse_range(s: &str) -> Option<f64> {
    parse_gain(s)
}

/// Dynamic threshold in dBFS from typed text: `-30`, `-30 dB`, `-30dBFS` (any case), `1e1`,
/// and percentages linear over −80 … 0 dBFS (`50%` → −40). Not clamped.
pub fn parse_threshold(s: &str) -> Option<f64> {
    let t = normalise(s);
    if t.ends_with('%') {
        return parse_percent(&t)
            .map(|p| THRESHOLD_MIN_DBFS + (THRESHOLD_MAX_DBFS - THRESHOLD_MIN_DBFS) * p)
            .filter(|v| v.is_finite());
    }
    let t = strip_suffix_ci(&t, "dbfs")
        .or_else(|| strip_suffix_ci(&t, "db"))
        .unwrap_or(&t);
    number(t)
}

/// A Free detector corner in Hz: the frequency's grammar ([`parse_frequency`]: `100`, `2k`,
/// `A4`, `inf`, …) except that percentages map over the corner range, log 10 Hz … 20 kHz
/// (`50%` → √(10 · 20000) ≈ 447.2 Hz; a percent past what f64 holds saturates to the ends).
/// Not clamped.
pub fn parse_corner(s: &str) -> Option<f64> {
    let t = normalise(s);
    if t.ends_with('%') {
        return parse_percent(&t).and_then(|p| {
            saturate_skew(
                CORNER_MIN_HZ * (CORNER_MAX_HZ / CORNER_MIN_HZ).powf(p),
                CORNER_MIN_HZ,
                CORNER_MAX_HZ,
            )
        });
    }
    parse_frequency(&t)
}

/// Attack or release setting in percent: `50`, `50%`, `50 %`, `12,5` (a bare number is a
/// percent). Not clamped.
pub fn parse_time_percent(s: &str) -> Option<f64> {
    bare_or_percent(s)
}

/// A number in percent, `%` optional.
fn bare_or_percent(s: &str) -> Option<f64> {
    let t = normalise(s);
    let t = t.strip_suffix('%').unwrap_or(&t);
    number(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::band::BandParams;
    use crate::units::format;

    fn close(a: Option<f64>, b: f64, tol: f64) -> bool {
        a.is_some_and(|a| (a - b).abs() <= tol)
    }

    /// A parsed value through the band model's clamp, as the band would hold it.
    fn clamped(set: impl Fn(f64) -> BandParams, v: f64) -> BandParams {
        set(v).clamp()
    }

    fn with_freq(v: f64) -> BandParams {
        BandParams {
            freq_hz: v,
            ..BandParams::default()
        }
    }

    fn with_gain(v: f64) -> BandParams {
        BandParams {
            gain_db: v,
            ..BandParams::default()
        }
    }

    fn with_q(v: f64) -> BandParams {
        BandParams {
            q: v,
            ..BandParams::default()
        }
    }

    // The grammar table: each row typed into a field and read off the box after Enter
    // (rows without shifted characters included: "12.3", "99999", "1,000", "1,5k", "2x", "0x",
    // "-0.5"). Each case: (typed, the box's text after the commit, its value, half a unit of the
    // last digit shown). The parsed value goes through the band model's clamp first.
    #[test]
    fn grammar_table_frequency() {
        let cases: &[(&str, &str, f64, f64)] = &[
            ("1.5kHz", "1500.0 Hz", 1500.0, 0.05),
            ("Bb3", "233.08 Hz", 233.08, 0.005),
            ("B#3", "261.63 Hz", 261.63, 0.005),
            ("Cb4", "246.94 Hz", 246.94, 0.005),
            ("A4", "440.00 Hz", 440.0, 0.005),
            ("a4", "440.00 Hz", 440.0, 0.005),
            ("C#3+13", "139.64 Hz", 139.64, 0.005),
            ("D#5 +13", "626.94 Hz", 626.94, 0.005),
            ("C-1", "10.000 Hz", 10.0, 0.0),
            ("C11", "30000 Hz", 30_000.0, 0.0),
            ("50%", "547.72 Hz", 547.72, 0.005),
            ("100000%", "30000 Hz", 30_000.0, 0.0),
            ("-100000%", "10.000 Hz", 10.0, 0.0),
            ("12.3", "12.300 Hz", 12.3, 0.0005),
            ("99999", "30000 Hz", 30_000.0, 0.0),
            ("1,000", "10.000 Hz", 10.0, 0.0),
            ("1,5k", "1500.0 Hz", 1500.0, 0.05),
            // Plain numbers at each display precision.
            ("123", "123.00 Hz", 123.0, 0.005),
            ("1234", "1234.0 Hz", 1234.0, 0.05),
            ("12345", "12345 Hz", 12_345.0, 0.5),
            // Host values,
            // and the box's text after Return where one is known.
            ("A4 + 13", "440.00 Hz", 440.0, 0.005), // host 439.999988, box "440.00 Hz"
            ("A4+ 13", "440.00 Hz", 440.0, 0.005),  // host 440.0, field closed
            ("A 4", "440.00 Hz", 440.0, 0.005),     // host 440.0, field closed
            ("E#4", "349.23 Hz", 349.23, 0.005),    // host 349.228298, box "349.23 Hz"
            ("A4+100", "466.16 Hz", 466.16, 0.005), // host 466.163646, field closed
            // ASCII "b" is the flat.
            ("Db4", "277.18 Hz", 277.18, 0.005), // host 277.182562
            // Near the right edge and after "nan" / "1e3" no box text is
            // known: the texts are SauceEQ's format of
            // the clamped value. "C12"'s host value is 66976.187 Hz unclamped; the band
            // model's clamp to 30 kHz stays.
            ("C12", "30000 Hz", 30_000.0, 0.0), // host 66976.187
            ("inf", "30000 Hz", 30_000.0, 0.0), // host 29999.981
            ("nan", "10.000 Hz", 10.0, 0.0),    // host 10.000000
            ("1e3", "1000.0 Hz", 1000.0, 0.05), // host 999.999853
            ("40k", "30000 Hz", 30_000.0, 0.0), // host 29999.981
        ];
        let mut wrong = Vec::new();
        for &(typed, shown, value, tol) in cases {
            match parse_frequency(typed).map(|v| clamped(with_freq, v).freq_hz) {
                Some(hz) if (hz - value).abs() <= tol && format::format_frequency(hz) == shown => {}
                got => wrong.push(format!("{typed:?} → {got:?}, want {shown}")),
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
        // Only impossible tokens reject: a ratio (the field stays open;
        // "0x" in frequency: field open, "0x" selected) and a letter that is no note
        // ("H4": field open, "H4" selected).
        for typed in ["2x", "H4", "0x"] {
            assert_eq!(parse_frequency(typed), None, "{typed:?}");
        }
    }

    // The table's GAIN rows ("2x", "0x",
    // "-0.5", "0", "-3"), as above.
    #[test]
    fn grammar_table_gain() {
        let cases: &[(&str, &str, f64, f64)] = &[
            ("+12.25", "+12.25 dB", 12.25, 0.005),
            ("+3", "+3.00 dB", 3.0, 0.005),
            ("3dB", "+3.00 dB", 3.0, 0.005),
            ("-0.5", "-0.50 dB", -0.5, 0.005),
            ("50%", "0.00 dB", 0.0, 0.005),
            ("100000%", "+30.00 dB", 30.0, 0.0),
            ("-100000%", "-30.00 dB", -30.0, 0.0),
            ("2x", "+6.02 dB", 6.02, 0.005),
            ("0x", "-30.00 dB", -30.0, 0.0),
            ("0", "0.00 dB", 0.0, 0.0),
            ("-3", "-3.00 dB", -3.0, 0.0),
            // Host +10.000000 / −30.000000 dB, boxes
            // "+10.00 dB" and "-30.00 dB".
            ("1e1", "+10.00 dB", 10.0, 0.005),
            ("-0x", "-30.00 dB", -30.0, 0.0),
        ];
        let mut wrong = Vec::new();
        for &(typed, shown, value, tol) in cases {
            match parse_gain(typed).map(|v| clamped(with_gain, v).gain_db) {
                Some(db) if (db - value).abs() <= tol && format::format_gain(db) == shown => {}
                got => wrong.push(format!("{typed:?} → {got:?}, want {shown}")),
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
        // A note is frequency-only (rejected, field open).
        assert_eq!(parse_gain("A4"), None);
    }

    // The table's Q rows. The box's texts
    // below 10 are known ("Q: 1.000", "Q: 0.025", "Q: 0.707"); at 10 and 40 the last glyph is
    // hidden, so those rows compare the value only.
    #[test]
    fn grammar_table_q() {
        let cases: &[(&str, Option<&str>, f64, f64)] = &[
            ("50%", Some("Q: 1.000"), 1.0, 0.0005),
            ("100000%", None, 40.0, 0.0),
            ("1000", None, 40.0, 0.0),
            ("-100000%", Some("Q: 0.025"), 0.025, 0.0),
            ("0.001", Some("Q: 0.025"), 0.025, 0.0),
            ("0.707", Some("Q: 0.707"), 0.707, 0.0005),
            ("10", None, 10.0, 0.0),
            // Host Q 0.025000, box "Q: 0.025".
            ("0", Some("Q: 0.025"), 0.025, 0.0),
            ("-1", Some("Q: 0.025"), 0.025, 0.0),
        ];
        let mut wrong = Vec::new();
        for &(typed, shown, value, tol) in cases {
            match parse_q(typed).map(|v| clamped(with_q, v).q) {
                Some(q)
                    if (q - value).abs() <= tol
                        && shown.is_none_or(|s| format::format_q(q) == s) => {}
                got => wrong.push(format!("{typed:?} → {got:?}, want {value}")),
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
        // A ratio is gain-only (rejected, field open).
        assert_eq!(parse_q("2x"), None);
    }

    // Frequency entry. Each row: (input, Hz, tolerance), source.
    #[test]
    fn parse_frequency_rules() {
        let c_sharp_3 = note::note_to_hz(note::NoteName::CSharp, 3, 13.0);
        let d_sharp_5 = note::note_to_hz(note::NoteName::DSharp, 5, 13.0);
        let c_sharp_2 = note::note_to_hz(note::NoteName::CSharp, 2, 13.0);
        let cases: &[(&str, f64, f64)] = &[
            // "100", "2k", "1k" → 1000 Hz.
            ("100", 100.0, 0.0),
            ("2k", 2000.0, 0.0),
            ("1k", 1000.0, 0.0),
            // "1.5k", "2.5k", "2K".
            ("1.5k", 1500.0, 0.0),
            ("2.5k", 2500.0, 0.0),
            ("2K", 2000.0, 0.0),
            // Hz and kHz suffixes, with/without space.
            ("100Hz", 100.0, 0.0),
            ("100 Hz", 100.0, 0.0),
            ("2kHz", 2000.0, 0.0),
            ("2 kHz", 2000.0, 0.0),
            ("1.5 khz", 1500.0, 0.0),
            ("  250  ", 250.0, 0.0),
            // "A4" gives 440 Hz; lower case too.
            ("A4", 440.0, 1e-9),
            ("a4", 440.0, 1e-9),
            // "C#3+13" (no space), "C#2+13".
            ("C#3+13", c_sharp_3, 1e-9),
            // Same, pinned to an absolute value independent of note_to_hz:
            // 440·2^((49.13−69)/12) = 139.6359 Hz (MIDI C#3 = 49).
            ("C#3+13", 139.6359, 1e-4),
            // "D#5 +13" absolute: 440·2^((75.13−69)/12).
            ("D#5 +13", 626.9441, 1e-4),
            ("C#2+13", c_sharp_2, 1e-9),
            // "D#5 +13" (space before cents).
            ("D#5 +13", d_sharp_5, 1e-9),
            // Negative cents.
            ("A4-7", note::note_to_hz(note::NoteName::A, 4, -7.0), 1e-9),
            ("A4 -7", note::note_to_hz(note::NoteName::A, 4, -7.0), 1e-9),
            // Flats ("Bb3" 233.08 Hz): Bb3 = A#3; lower case "bb3" too.
            (
                "Bb3",
                note::note_to_hz(note::NoteName::ASharp, 3, 0.0),
                1e-9,
            ),
            (
                "bb3",
                note::note_to_hz(note::NoteName::ASharp, 3, 0.0),
                1e-9,
            ),
            // Negative octave (below C0).
            ("E-1", note::note_to_hz(note::NoteName::E, -1, 0.0), 1e-9),
            // C8 4186.01 Hz.
            ("C8", 4186.01, 0.005),
            // "50%" = geometric midpoint √(10·30000).
            ("50%", 547.7226, 1e-3),
            ("0%", 10.0, 1e-9),
            ("100 %", 30_000.0, 1e-6),
            // Decimal comma ("1,5k" → 1500.0 Hz).
            ("2,5k", 2500.0, 0.0),
            // Out of range: returned as parsed.
            ("50k", 50_000.0, 0.0),
            ("5", 5.0, 0.0),
        ];
        for &(input, hz, tol) in cases {
            let got = parse_frequency(input);
            assert!(close(got, hz, tol), "{input:?} → {got:?}, want {hz}");
        }
    }

    // "inf", "nan" and "1e3" left this list: frequency accepts them (see
    // parse_frequency_host_values).
    #[test]
    fn parse_frequency_rejects_garbage() {
        for input in [
            "", "   ", "k", "Hz", "abc", "H4", "A", "A#", "C#3x", "1.2.3", "C4+", "2kk", "--3",
        ] {
            assert_eq!(parse_frequency(input), None, "{input:?}");
        }
    }

    // Host values,
    // on the unclamped parser output.
    // Tolerance:
    // relative 1e-6, because the host frequency is a float32 of log2 Hz (
    // 1000 Hz reads 999.999853).
    #[test]
    fn parse_frequency_host_values() {
        let cases: &[(&str, f64, &str)] = &[
            ("C12", 66_976.187, "range end"),
            ("A4 + 13", 439.999_988, "note"),
            ("A4+ 13", 440.0, "note"),
            ("A 4", 440.0, "note"),
            ("E#4", 349.228_298, "note"),
            ("A4+100", 466.163_646, "note"),
            ("Db4", 277.182_562, "flat"),
            ("C-1", 8.175_799, "note"),
            ("B-2", 7.716_926, "note"),
            ("1e3", 999.999_853, "range end"),
        ];
        let mut wrong = Vec::new();
        for &(typed, host, trace) in cases {
            match parse_frequency(typed) {
                Some(hz) if ((hz - host) / host).abs() <= 1e-6 => {}
                got => wrong.push(format!("{typed:?} ({trace}) → {got:?}, host {host}")),
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
        // GAIN "1e1" → +10.000000 dB; FREQ "inf" → the 30 kHz end (29999.981 is
        // float32 log2 of 30000), "nan" → 10.000000 Hz.
        assert_eq!(parse_gain("1e1"), Some(10.0));
        assert_eq!(parse_frequency("inf"), Some(30_000.0));
        assert_eq!(parse_frequency("nan"), Some(10.0));
        // Rejected (field open, text selected): "H4", "0x".
        assert_eq!(parse_frequency("H4"), None);
        assert_eq!(parse_frequency("0x"), None);
    }

    // The spaced forms beside the ones above ("A 4", "A4 + 13", "A4+ 13");
    // these follow from the same rules.
    #[test]
    fn spaced_octave_and_spaced_sign_inferred() {
        let cases: &[(&str, f64)] = &[
            // INFERRED from "A 4": whitespace between the letter-with-accidental and the octave.
            // C#3 = MIDI 49: 440·2^(−20/12); Bb3 = A#3 = MIDI 58: 440·2^(−11/12).
            ("C# 3", 138.591_315),
            ("Bb 3", 233.081_881),
            // INFERRED from "A4 + 13" / "A4+ 13": a "-" followed by whitespace drops the number.
            ("A4 - 13", 440.0),
            ("A4- 13", 440.0),
            // The glued cents after a spaced octave (both rules together, INFERRED):
            // 440·2^(0.13/12).
            ("A 4+13", 443.316_438),
        ];
        for &(typed, hz) in cases {
            let got = parse_frequency(typed);
            assert!(close(got, hz, 1e-5), "{typed:?} → {got:?}, want {hz}");
        }
    }

    // The exponent form ("1e3" in FREQ, "1e1" in GAIN, above); the other spellings and
    // fields follow from the shared `number()`.
    #[test]
    fn exponent_form() {
        // A leading letter is still a note: "E3" is E3 = MIDI 52 = 440·2^(−17/12) Hz.
        assert!(close(parse_frequency("E3"), 164.8138, 1e-3));
        for (typed, hz) in [
            ("1E3", 1000.0),
            ("1e+3", 1000.0),
            ("1.5e3", 1500.0),
            ("2e-1", 0.2),
            ("1e3Hz", 1000.0),
            ("1e3 Hz", 1000.0),
            ("1e0k", 1000.0),
        ] {
            assert_eq!(parse_frequency(typed), Some(hz), "{typed:?}");
        }
        assert_eq!(parse_gain("1e1dB"), Some(10.0));
        assert_eq!(parse_q("1e0"), Some(1.0));
        assert_eq!(parse_percent("1e1%"), Some(0.1));
        assert_eq!(parse_slope("1.2e1"), Some(Slope::DbPerOct(12.0)));
        // Note cents read through the same `number()`: "A4+1e2" = A4 + 100 cents = 466.163762 Hz
        // (440·2^(1/12)); the dropped number after a spaced sign may carry one too.
        assert!(close(parse_frequency("A4+1e2"), 466.163_762, 1e-5));
        assert_eq!(parse_frequency("A4 + 1e2"), Some(440.0));
        // The exponent needs at least one digit, an optional sign, at most one "e", no point.
        for typed in [
            "1e", "e3", "1e3.5", "1ee3", "1e+", "1e-", ".e3", "1e3e3", "1e 3",
        ] {
            assert_eq!(number(typed), None, "{typed:?}");
        }
        // A well-formed overflow is ±inf here (never NaN, never `None`); each parser
        // saturates it (`overflow_saturates_to_the_range_ends`).
        assert_eq!(number("1e400"), Some(f64::INFINITY));
        assert_eq!(number("-1e400"), Some(f64::NEG_INFINITY));
    }

    // The forms this grammar keeps rejecting.
    #[test]
    fn grammar_unmeasured_forms_stay_rejected() {
        for typed in [
            // UNVERIFIED: a space between the letter and the accidental.
            "A #4", // a space between letter and accidental
            "C4+", "A4 +",
            // UNVERIFIED: a signed number after the spaced sign — only "+ 13" was
            // measured.
            "A4 + -13", // a sign with nothing after it; any other tail after the octave.
            "A4 13", "A4 foo", // signed and long forms of inf / nan.
            "-inf", "+inf", "-nan", "infinity", "inf Hz", // malformed exponents.
            "1e", "1e3.5",
        ] {
            assert_eq!(parse_frequency(typed), None, "frequency {typed:?}");
        }
        // The tail rule holds past the octave range too.
        assert_eq!(parse_frequency("A13 foo"), None);
        // Issue #35 moved two out of this list: octave 13 and above saturates to the top
        // ("C12" is returned as is), and an exponent that overflows f64 saturates too.
        assert_eq!(parse_frequency("C13"), Some(30_000.0));
        assert_eq!(parse_frequency("1e400"), Some(30_000.0));
        // "e3" is no number (no mantissa digit). In FREQ the leading letter makes it the note E3
        // (see exponent_form); in GAIN it is rejected.
        assert_eq!(number("e3"), None);
        assert_eq!(parse_gain("e3"), None);
        // "inf" / "nan" outside FREQ reject.
        for typed in ["inf", "nan", "Inf", "NaN"] {
            assert_eq!(parse_gain(typed), None, "gain {typed:?}");
            assert_eq!(parse_q(typed), None, "q {typed:?}");
            assert_eq!(parse_slope(typed), None, "slope {typed:?}");
            assert_eq!(parse_percent(typed), None, "percent {typed:?}");
        }
    }

    // Gain entry.
    #[test]
    fn parse_gain_rules() {
        let cases: &[(&str, f64, f64)] = &[
            // "-3", "+2.5", "3dB".
            ("-3", -3.0, 0.0),
            ("+2.5", 2.5, 0.0),
            ("3dB", 3.0, 0.0),
            ("3 dB", 3.0, 0.0),
            ("-0.5 db", -0.5, 0.0),
            // The displayed string round-trips.
            ("+2.48 dB", 2.48, 1e-12),
            // "2x" → +6 dB, kept as 20·log10(2): the box shows "+6.02 dB".
            ("2x", 6.020_599_913_279_624, 1e-12),
            ("2 X", 6.020_599_913_279_624, 1e-12),
            ("0.5x", -6.020_599_913_279_624, 1e-12),
            // "50%" = middle position → 0 dB (linear).
            ("50%", 0.0, 1e-12),
            ("75%", 15.0, 1e-12),
            // Out of range returned as parsed.
            ("40", 40.0, 0.0),
            // Decimal comma.
            ("-1,5", -1.5, 0.0),
        ];
        for &(input, db, tol) in cases {
            let got = parse_gain(input);
            assert!(close(got, db, tol), "{input:?} → {got:?}, want {db}");
        }
        // "0x" is no longer here: it gives −30.00 dB (grammar_table_gain).
        for input in ["", "x", "-2x", "dB", "A4", "3 dB dB"] {
            assert_eq!(parse_gain(input), None, "{input:?}");
        }
    }

    #[test]
    fn parse_q_cases() {
        let cases: &[(&str, f64)] = &[
            // Plain numbers.
            ("1", 1.0),
            ("0.707", 0.707),
            // The displayed "Q: 1.000" round-trips.
            ("Q: 1.000", 1.0),
            // INFERRED: "Q" prefix without colon, any case.
            ("q 4", 4.0),
            // "Q: 0.945", no space after the colon.
            ("Q:0.945", 0.945),
            // Q 10.
            ("10", 10.0),
        ];
        for &(input, v) in cases {
            assert!(close(parse_q(input), v, 1e-12), "{input:?}");
        }
        // Percent maps through the provisional skew: 50 % = geometric mid.
        assert!(close(
            parse_q("50%"),
            (q::Q_MIN_PROVISIONAL * q::Q_MAX_PROVISIONAL).sqrt(),
            1e-9
        ));
        assert_eq!(parse_q("Q:"), None);
        assert_eq!(parse_q("abc"), None);
    }

    // Slope strings and values.
    #[test]
    fn parse_slope_cases() {
        let cases: &[(&str, Slope)] = &[
            // Bare numbers "12", "7.7".
            ("12", Slope::DbPerOct(12.0)),
            ("7.7", Slope::DbPerOct(7.7)),
            // Displayed strings "12 dB/oct", "7.7 dB/oct".
            ("12 dB/oct", Slope::DbPerOct(12.0)),
            ("7.7 dB/oct", Slope::DbPerOct(7.7)),
            // "96 dB/oct".
            ("96 dB/oct", Slope::DbPerOct(96.0)),
            // INFERRED: "dB/octave" and bare "dB" suffixes.
            ("24dB/octave", Slope::DbPerOct(24.0)),
            ("18 dB", Slope::DbPerOct(18.0)),
            // Decimal comma; "3.5 dB/oct".
            ("3,5", Slope::DbPerOct(3.5)),
            // In-between slopes, as typed and as shown (approach §5).
            ("7,75", Slope::DbPerOct(7.75)),
            ("7.75", Slope::DbPerOct(7.75)),
            ("7.8 dB/oct", Slope::DbPerOct(7.8)),
            ("15.0 dB/oct", Slope::DbPerOct(15.0)),
            // "Brickwall", case-insensitive.
            ("Brickwall", Slope::Brickwall),
            ("brickwall", Slope::Brickwall),
            ("  BRICKWALL ", Slope::Brickwall),
        ];
        for &(input, slope) in cases {
            assert_eq!(parse_slope(input), Some(slope), "{input:?}");
        }
        for input in ["", "brick", "dB/oct", "50%"] {
            assert_eq!(parse_slope(input), None, "{input:?}");
        }
    }

    // Hostile input. Every parser returns None (and never panics) for malformed
    // notes, NaN/inf spellings, empty input and non-ASCII text. "A12", "NaN", "nan",
    // "inf" and "1e3" left the all-reject list (frequency accepts them), and so did the
    // absurd octaves and the f64 overflows (issue #35: they saturate); what each now
    // gives per parser is asserted after it.
    #[test]
    fn hostile_input_is_rejected_without_panic() {
        let long_digits = "9".repeat(400);
        let long_k = format!("{long_digits}k");
        let long_x = format!("{long_digits}x");
        let long_pct = format!("{long_digits}%");
        let long_cents = format!("A4+{long_digits}");
        let k_overflow = format!("1{}k", "0".repeat(306)); // 1e306 · 1000 = inf
        let hostile: Vec<&str> = vec![
            "A-",
            "-nan",
            "-inf",
            "+inf",
            "infinity",
            "Infinity Hz",
            "",
            " ",
            "\t\n",
            "∞",
            "Ａ4",
            "A♯4",
            "A4♯",
            "é",
            "😀",
            "4\u{0}",
            "1٫5",
            "%",
            "x",
            "k",
        ];
        for input in hostile {
            assert_eq!(parse_frequency(input), None, "frequency {input:?}");
            assert_eq!(parse_gain(input), None, "gain {input:?}");
            assert_eq!(parse_q(input), None, "q {input:?}");
            assert_eq!(parse_slope(input), None, "slope {input:?}");
            assert_eq!(parse_percent(input), None, "percent {input:?}");
        }
        // Moved out of the list: each parser's answer now (frequency as above; the
        // others unchanged). "A12" = MIDI 165 = 440·2^(96/12) = 112640 Hz (as "C12").
        for (input, hz) in [
            ("A12", 112_640.0),
            ("NaN", 10.0),
            ("nan", 10.0),
            ("inf", 30_000.0),
        ] {
            assert_eq!(parse_frequency(input), Some(hz), "frequency {input:?}");
            assert_eq!(parse_gain(input), None, "gain {input:?}");
            assert_eq!(parse_q(input), None, "q {input:?}");
            assert_eq!(parse_slope(input), None, "slope {input:?}");
            assert_eq!(parse_percent(input), None, "percent {input:?}");
        }
        // Issue #35 moved the absurd octaves and the f64 overflows out of the list: each
        // saturates to the range end it heads for, per parser (gain, Q, slope, percent below;
        // `None` where the form is not that field's).
        let none = None::<f64>;
        for (input, hz, gain, q, slope, pct) in [
            ("A999999999", 30_000.0, none, none, None, none),
            ("A2147483647", 30_000.0, none, none, None, none),
            ("B2147483647", 30_000.0, none, none, None, none),
            ("A99999999999999999999", 30_000.0, none, none, None, none),
            ("A13", 30_000.0, none, none, None, none),
            ("C-2147483648", 10.0, none, none, None, none),
            ("C-3", 10.0, none, none, None, none),
            ("B-3", 10.0, none, none, None, none),
            (
                long_digits.as_str(),
                30_000.0,
                Some(30.0),
                Some(40.0),
                Some(Slope::DbPerOct(96.0)),
                none,
            ),
            (long_k.as_str(), 30_000.0, none, none, None, none),
            (long_x.as_str(), f64::NAN, Some(30.0), none, None, none),
            (
                long_pct.as_str(),
                30_000.0,
                Some(30.0),
                Some(40.0),
                None,
                Some(f64::MAX),
            ),
            (long_cents.as_str(), 30_000.0, none, none, None, none),
            (k_overflow.as_str(), 30_000.0, none, none, None, none),
            (
                "1e400",
                30_000.0,
                Some(30.0),
                Some(40.0),
                Some(Slope::DbPerOct(96.0)),
                none,
            ),
        ] {
            // NaN marks "no frequency": a ratio is not a frequency form.
            let hz = (!hz.is_nan()).then_some(hz);
            assert_eq!(parse_frequency(input), hz, "frequency {input:?}");
            assert_eq!(parse_gain(input), gain, "gain {input:?}");
            assert_eq!(parse_q(input), q, "q {input:?}");
            assert_eq!(parse_slope(input), slope, "slope {input:?}");
            assert_eq!(parse_percent(input), pct, "percent {input:?}");
        }
        // "1e3" is a number in every field (INFERRED outside FREQ); returned as parsed, clamped
        // later. Without a "%" it is no percent.
        assert_eq!(parse_frequency("1e3"), Some(1000.0));
        assert_eq!(parse_gain("1e3"), Some(1000.0));
        assert_eq!(parse_q("1e3"), Some(1000.0));
        assert_eq!(parse_slope("1e3"), Some(Slope::DbPerOct(1000.0)));
        assert_eq!(parse_percent("1e3"), None);
        // Octave range edges (note::OCTAVE_MIN..=OCTAVE_MAX = -2..=12): octaves −1 and 11 are
        // accepted ("C-1", "C11", clamped by the caller), so is 12 ("C12", host
        // 66976.187 Hz); so is −2 ("B-2", host 7.716926 Hz).
        // MIDI C-2 = −12: 440·2^((−12−69)/12) = 4.0879 Hz; B11 = 155: 440·2^(86/12) = 63217 Hz;
        // B12 = 167: 440·2^(98/12) = 126434 Hz.
        assert!(close(parse_frequency("C-2"), 4.0879, 1e-4));
        assert!(close(parse_frequency("B11"), 63_217.06, 0.01));
        assert!(close(parse_frequency("C12"), 66_976.145, 0.001));
        assert!(close(parse_frequency("B12"), 126_434.125, 0.001));
        assert!(parse_frequency("C-1").is_some() && parse_frequency("C11").is_some());
        // One octave past each edge saturates (issue #35; was `None`).
        assert_eq!(parse_frequency("B-3"), Some(10.0));
        assert_eq!(parse_frequency("C13"), Some(30_000.0));
        // Notes stay frequency-only in range too.
        for input in ["C11", "C-2"] {
            assert_eq!(parse_gain(input), None, "gain {input:?}");
            assert_eq!(parse_q(input), None, "q {input:?}");
        }
    }

    // Percent paths and the slope f32 cast never yield a non-finite
    // or degenerate value. A log-skewed percent past f64 saturates to the range end instead of
    // being rejected (±100000 % → 30000 / 10.000 Hz, Q 40 / 0.025).
    #[test]
    fn percent_overflow_saturates_to_the_range_ends() {
        // Log skews: 10·3000^1000 = inf → 30000 Hz, 10·3000^-1000 = 0 → 10 Hz.
        assert_eq!(parse_frequency("100000%"), Some(30_000.0));
        assert_eq!(parse_frequency("-100000%"), Some(10.0));
        assert_eq!(parse_q("100000%"), Some(40.0));
        assert_eq!(parse_q("-100000%"), Some(0.025));
        // The f64 edge of the skew: 8800 % is still finite (≈ 9.7e306 Hz, returned as parsed and
        // clamped by the caller), 8900 % overflows and saturates: both end at 30000 Hz.
        assert!(parse_frequency("8800%").is_some_and(|hz| hz.is_finite() && hz > 1e306));
        assert_eq!(parse_frequency("8900%"), Some(30_000.0));
        // f64 1e300 is finite but casts to f32 ±inf: the slope's range ends (issue #35; was
        // `None`). 96 = SLOPE_MAX; 0 is raised to the shape's minimum by `clamp_slope`.
        let huge = format!("1{}", "0".repeat(300));
        assert_eq!(parse_slope(&huge), Some(Slope::DbPerOct(96.0)));
        assert_eq!(parse_slope(&format!("-{huge}")), Some(Slope::DbPerOct(0.0)));
        // Gain is linear: huge percentages stay finite and are returned as
        // parsed (numbers clamp). The finite filter is defensive: the largest
        // finite percent (~1.8e308 %) maps to ~1e308 dB, still finite.
        assert_eq!(parse_gain("100000%"), Some(59_970.0));
        let pct_overflow = format!("1{}%", "0".repeat(308));
        assert!(parse_gain(&pct_overflow).is_some_and(f64::is_finite));
        // Large but representable percentages still parse (numbers clamp).
        assert!(close(
            parse_frequency("150%"),
            10.0 * 3000f64.powf(1.5),
            1e-6
        ));
        assert!(parse_frequency("-50%").is_some_and(|hz| hz > 0.0 && hz < 10.0));
        assert!(parse_q("200%").is_some_and(f64::is_finite));
        // Every parser's output is finite, the f64 overflows of issue #35 included; the output
        // gain may only be −inf (its floor).
        let nines = "9".repeat(400);
        let overflows = [
            nines.clone(),
            format!("-{nines}"),
            format!("{nines}k"),
            format!("{nines}x"),
            format!("{nines}%"),
            format!("-{nines}%"),
            format!("A4+{nines}"),
            format!("A4-{nines}"),
            format!("1{}k", "0".repeat(306)),
            "1e400".to_owned(),
            "-1e400".to_owned(),
            "-1e300".to_owned(),
            "A99999999999999999999".to_owned(),
            "C-2147483648".to_owned(),
        ];
        let inputs = [
            "100000%",
            "-100000%",
            "1e300",
            huge.as_str(),
            pct_overflow.as_str(),
        ]
        .into_iter()
        .chain(overflows.iter().map(String::as_str));
        for input in inputs {
            for v in [
                parse_frequency(input),
                parse_gain(input),
                parse_q(input),
                parse_percent(input),
                parse_depth(input),
            ]
            .into_iter()
            .flatten()
            {
                assert!(v.is_finite(), "{input:?} → {v}");
            }
            if let Some(Slope::DbPerOct(v)) = parse_slope(input) {
                assert!(v.is_finite(), "{input:?} → {v}");
            }
            if let Some(v) = parse_output_gain(input) {
                assert!(v.is_finite() || v == f64::NEG_INFINITY, "{input:?} → {v}");
            }
        }
    }

    // Issue #35: a well-formed number or note that f64 (or the octave range) cannot hold
    // saturates to the range end it heads for, per parser, before the caller's clamp:
    // frequency 30000 / 10 Hz, gain ±30 dB, Q 40 / 0.025, slope 96 / 0 dB/oct, output gain
    // f64::MAX / −inf, Depth ≥ 200 % (f64::MAX) / −f64::MAX.
    #[test]
    fn overflow_saturates_to_the_range_ends() {
        let nines = "9".repeat(400);
        let neg = format!("-{nines}");
        let k = format!("1{}k", "0".repeat(306));
        // Plain digits, the exponent, the k suffix.
        for (input, hz) in [
            (nines.as_str(), 30_000.0),
            (neg.as_str(), 10.0),
            ("1e400", 30_000.0),
            ("-1e400", 10.0),
            (k.as_str(), 30_000.0),
            (format!("{nines}k").as_str(), 30_000.0),
            (format!("{nines} kHz").as_str(), 30_000.0),
        ] {
            assert_eq!(parse_frequency(input), Some(hz), "frequency {input:?}");
        }
        assert_eq!(parse_gain(&nines), Some(30.0));
        assert_eq!(parse_gain(&neg), Some(-30.0));
        assert_eq!(parse_gain("1e400 dB"), Some(30.0));
        assert_eq!(parse_q(&nines), Some(40.0));
        assert_eq!(parse_q(&neg), Some(0.025));
        assert_eq!(parse_q("Q: 1e400"), Some(40.0));
        // Ratios: 20·log10(inf) = +inf dB → +30; no ratio in frequency or Q.
        let ratio = format!("{nines}x");
        assert_eq!(parse_gain(&ratio), Some(30.0));
        assert_eq!(parse_frequency(&ratio), None);
        assert_eq!(parse_q(&ratio), None);
        // Percents: frequency and Q through the log skew, gain linear.
        let pct = format!("{nines}%");
        let neg_pct = format!("-{nines}%");
        assert_eq!(parse_frequency(&pct), Some(30_000.0));
        assert_eq!(parse_frequency(&neg_pct), Some(10.0));
        assert_eq!(parse_gain(&pct), Some(30.0));
        assert_eq!(parse_gain(&neg_pct), Some(-30.0));
        assert_eq!(parse_q(&pct), Some(40.0));
        assert_eq!(parse_q(&neg_pct), Some(0.025));
        assert_eq!(parse_percent(&pct), Some(f64::MAX));
        assert_eq!(parse_percent(&neg_pct), Some(-f64::MAX));
        // Slopes: above f32 (and above f64) → 96, below → 0.
        assert_eq!(parse_slope("1e300"), Some(Slope::DbPerOct(96.0)));
        assert_eq!(parse_slope("-1e300"), Some(Slope::DbPerOct(0.0)));
        assert_eq!(parse_slope(&nines), Some(Slope::DbPerOct(96.0)));
        assert_eq!(parse_slope("1e400 dB/oct"), Some(Slope::DbPerOct(96.0)));
        // The output gain: up → f64::MAX (the caller clamps to the top), down → the floor.
        assert_eq!(parse_output_gain(&nines), Some(f64::MAX));
        assert_eq!(parse_output_gain(&neg), Some(f64::NEG_INFINITY));
        assert_eq!(
            parse_output_gain(&format!("\u{2212}{nines} dB")),
            Some(f64::NEG_INFINITY)
        );
        // Depth: up → finite and at least 200 %, down → finite.
        assert!(parse_depth(&nines).is_some_and(|d| d.is_finite() && d >= 2.0));
        assert_eq!(parse_depth(&nines), Some(f64::MAX));
        assert_eq!(parse_depth(&format!("{nines}%")), Some(f64::MAX));
        assert_eq!(parse_depth(&neg), Some(-f64::MAX));
        // Notes: huge cents, and octaves outside −2…12 or past an i32.
        for (input, hz) in [
            ("A4+99999999999999999999999999", 30_000.0),
            (format!("A4+{nines}").as_str(), 30_000.0),
            (format!("A4-{nines}").as_str(), 10.0),
            ("A13", 30_000.0),
            ("C13", 30_000.0),
            ("A999999999", 30_000.0),
            ("B2147483647", 30_000.0),
            ("A99999999999999999999", 30_000.0),
            ("A13+50", 30_000.0),
            ("a 13", 30_000.0),
            ("C-3", 10.0),
            ("B-3", 10.0),
            ("C-2147483648", 10.0),
            ("C-99999999999999999999", 10.0),
        ] {
            assert_eq!(parse_frequency(input), Some(hz), "frequency {input:?}");
            // Notes stay frequency-only.
            assert_eq!(parse_gain(input), None, "gain {input:?}");
            assert_eq!(parse_q(input), None, "q {input:?}");
            assert_eq!(parse_slope(input), None, "slope {input:?}");
        }
        // The tail rules and malformed notes are unchanged.
        for input in ["A13 foo", "C-3x", "A13 +", "A-", "A #4", "H4", "A4 +"] {
            assert_eq!(parse_frequency(input), None, "frequency {input:?}");
        }
        // Words stay words.
        assert_eq!(parse_frequency("inf"), Some(30_000.0));
        assert_eq!(parse_frequency("nan"), Some(10.0));
        for input in ["-inf", "+inf", "infinity", "\u{221E}"] {
            assert_eq!(parse_frequency(input), None, "frequency {input:?}");
            assert_eq!(parse_gain(input), None, "gain {input:?}");
        }
    }

    // The decimal-comma rule reads "1,000" as 1.0, not one thousand
    // (10.000 Hz, i.e. 1 Hz clamped). Two commas
    // and a comma with a point are not in the table; rejecting them is SauceEQ's.
    #[test]
    fn decimal_comma_reads_thousands_separator_as_decimal() {
        assert_eq!(parse_frequency("1,000"), Some(1.0));
        assert_eq!(parse_frequency("1,5k"), Some(1500.0));
        // Two commas, or a comma with a point, are not normalised: rejected.
        assert_eq!(parse_frequency("1,000,000"), None);
        assert_eq!(parse_frequency("1,000.5"), None);
    }

    #[test]
    fn parse_percent_cases() {
        assert_eq!(parse_percent("50%"), Some(0.5));
        assert_eq!(parse_percent(" 25 % "), Some(0.25));
        assert_eq!(parse_percent("150%"), Some(1.5));
        assert_eq!(parse_percent("50"), None);
        assert_eq!(parse_percent("%"), None);
    }

    // #43: the output gain field's spellings, the floor among them.
    #[test]
    fn output_gain_spellings() {
        let ok = [
            ("-3", -3.0),
            ("-3 dB", -3.0),
            ("-3dB", -3.0),
            ("+1.5", 1.5),
            ("1.5 db", 1.5),
            ("0", 0.0),
            ("\u{2212}3", -3.0),
            ("  -12,5 dB ", -12.5),
            ("50", 50.0),
        ];
        for (text, want) in ok {
            assert_eq!(parse_output_gain(text), Some(want), "{text:?}");
        }
        let floor = [
            "-inf",
            "-INF",
            "-INF dB",
            "\u{2212}inf",
            "-\u{221E}",
            "\u{2212}\u{221E}",
            "- inf",
        ];
        for text in floor {
            let got = parse_output_gain(text);
            assert_eq!(got, Some(f64::NEG_INFINITY), "{text:?}");
        }
        let refused = [
            "inf", "+inf", "\u{221E}", "abc", "", "--3", "-+3", "3%", "nan", "-nan", "2x",
        ];
        for text in refused {
            assert_eq!(parse_output_gain(text), None, "{text:?}");
        }
    }

    // #43: Depth takes a bare number as percent, and "50%".
    #[test]
    fn depth_spellings() {
        let ok = [
            ("50", 0.5),
            ("50%", 0.5),
            ("50 %", 0.5),
            ("100", 1.0),
            ("0", 0.0),
            ("150.5", 1.505),
            ("-20", -0.2),
            ("\u{2212}20%", -0.2),
            ("300", 3.0),
        ];
        for (text, want) in ok {
            let got = parse_depth(text).unwrap_or(f64::NAN);
            assert!((got - want).abs() < 1e-12, "{text:?}: {got}");
        }
        for text in ["", "%", "abc", "50x", "-inf", "50 dB", "\u{2212}-5", "50%%"] {
            assert_eq!(parse_depth(text), None, "{text:?}");
        }
    }
}
