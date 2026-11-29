//! Note ↔ frequency math. A4 = 440 Hz, middle C = C4 = MIDI note 60.

/// Frequency of A4 in Hz.
// "A4 = 440 Hz"; typing "A4" gives 440 Hz.
pub const A4_HZ: f64 = 440.0;

/// MIDI note number of A4.
// Middle C is C4 = MIDI 60, so A4 = 69.
pub const A4_MIDI: i32 = 69;

/// The twelve pitch classes, spelled with sharps as the readouts show them
/// ("C#3+13", "D#5 +13", "G4 +00").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum NoteName {
    C,
    CSharp,
    D,
    DSharp,
    E,
    F,
    FSharp,
    G,
    GSharp,
    A,
    ASharp,
    B,
}

impl NoteName {
    /// All pitch classes from C upward.
    pub const ALL: [NoteName; 12] = [
        NoteName::C,
        NoteName::CSharp,
        NoteName::D,
        NoteName::DSharp,
        NoteName::E,
        NoteName::F,
        NoteName::FSharp,
        NoteName::G,
        NoteName::GSharp,
        NoteName::A,
        NoteName::ASharp,
        NoteName::B,
    ];

    /// Semitones above C (0..=11).
    pub const fn semitone(self) -> i32 {
        self as i32
    }

    /// Pitch class for a semitone offset above C; any integer, wrapped mod 12.
    pub const fn from_semitone(semitone: i32) -> NoteName {
        NoteName::ALL[semitone.rem_euclid(12) as usize]
    }

    /// Display spelling, sharps only ("C", "C#", …).
    pub const fn as_str(self) -> &'static str {
        match self {
            NoteName::C => "C",
            NoteName::CSharp => "C#",
            NoteName::D => "D",
            NoteName::DSharp => "D#",
            NoteName::E => "E",
            NoteName::F => "F",
            NoteName::FSharp => "F#",
            NoteName::G => "G",
            NoteName::GSharp => "G#",
            NoteName::A => "A",
            NoteName::ASharp => "A#",
            NoteName::B => "B",
        }
    }
}

/// Lowest octave accepted by typed note entry. Octave −1 holds the band
/// range's bottom (10 Hz lies between D#-1 = 9.72 Hz and E-1 = 10.30 Hz);
/// one octave below it still parses and clamps to 10 Hz. Lower octaves are
/// rejected before any arithmetic.
// "C-1" (8.18 Hz) → 10.000 Hz.
// "B-2" is accepted (host value 7.716926 Hz), so
// octave −2 is accepted.
// UNVERIFIED: whether octave −3 ("C-3") should be rejected; typing "C-3" into
// FREQ would settle it.
pub const OCTAVE_MIN: i32 = -2;

/// Highest octave accepted by typed note entry. Octave 10 holds the band
/// range's top (30 kHz lies between A#10 = 29.83 kHz and B10 = 31.61 kHz);
/// octaves 11 and 12 still parse, are returned as is ("C12" = 66976 Hz) and
/// clamp to 30 kHz in the band model. Higher octaves are rejected before any
/// arithmetic.
// "C11" (33.5 kHz) → 30000 Hz.
// "C12" is accepted (host value 66976.187 Hz).
// INFERRED: the other octave-12 notes ("A12", "B12") follow from "C12".
// UNVERIFIED: whether octave 13 ("C13") should be rejected; typing "C13" into
// FREQ would settle it.
pub const OCTAVE_MAX: i32 = 12;

/// MIDI note number (C4 = 60) of a pitch class in an octave.
///
/// Saturates at `i32::MIN`/`i32::MAX` instead of overflowing, so absurd
/// octaves never panic (the resulting frequency is then 0 or infinite).
pub const fn midi_number(name: NoteName, octave: i32) -> i32 {
    octave
        .saturating_add(1)
        .saturating_mul(12)
        .saturating_add(name.semitone())
}

/// Frequency in Hz of a (possibly fractional) MIDI note number.
pub fn midi_to_hz(midi: f64) -> f64 {
    A4_HZ * ((midi - A4_MIDI as f64) / 12.0).exp2()
}

/// Fractional MIDI note number of a frequency. `hz` must be positive.
///
/// Computed as `log2(hz) − log2(440)` rather than `log2(hz / 440)`, so a
/// subnormal `hz` (5e-324) gives a finite, very negative note instead of the
/// quotient underflowing to 0 and the result becoming −inf.
pub fn hz_to_midi(hz: f64) -> f64 {
    A4_MIDI as f64 + 12.0 * (hz.log2() - A4_HZ.log2())
}

/// Lowest frequency that has a note readout: below 1 Hz
/// [`format_note`](super::format::format_note) returns `None` and
/// [`hz_to_note`] treats the input as invalid. SauceEQ choice (the band range
/// starts at 10 Hz); keeps octave numbers small and finite.
pub const NOTE_HZ_MIN: f64 = 1.0;

/// Frequency of `name` in `octave` detuned by `cents` (100 cents = 1 semitone).
pub fn note_to_hz(name: NoteName, octave: i32, cents: f64) -> f64 {
    midi_to_hz(midi_number(name, octave) as f64 + cents / 100.0)
}

/// Nearest note to `hz` and the remaining offset in cents, rounded to the
/// nearest integer (range −50..=50).
///
/// **Non-finite input and input below [`NOTE_HZ_MIN`] (including 0, negative
/// and subnormal values) is treated as [`FREQ_MIN`](super::freq::FREQ_MIN)**
/// so this never panics, saturates or returns a meaningless octave.
/// The result for such input is a valid-looking note (D#-1 +49) that means
/// nothing; callers that can see bad input must check it first (as
/// [`format_note`](super::format::format_note) does, returning `None`).
///
/// Around the point halfway between two keys the readout flips sign: a
/// frequency just below the tie reads "+50" from the lower key (427.47 Hz →
/// "G#4 +50"), the exact tie and anything above it read "−50" from the upper
/// key (452.893 Hz → "A#4 -50"; rounding is half away from zero). Notes outside
/// the piano's A0–C8 are reported the same way (10 Hz → D#-1 +49, 30 kHz →
/// A#10 +10). Both are UNVERIFIED.
// "392.00 Hz" → "G4 +00".
// UNVERIFIED — tie rounding and readout outside A0–C8.
pub fn hz_to_note(hz: f64) -> (NoteName, i32, i32) {
    let hz = if hz.is_finite() && hz >= NOTE_HZ_MIN {
        hz
    } else {
        super::freq::FREQ_MIN
    };
    let midi = hz_to_midi(hz);
    let nearest = midi.round();
    let cents = ((midi - nearest) * 100.0).round() as i32;
    let nearest = nearest as i32;
    let name = NoteName::from_semitone(nearest);
    let octave = nearest.div_euclid(12) - 1;
    (name, octave, cents)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Octaves −1, 11, −2 and 12 are accepted
    // ("B-2", "C12"); the octaves beyond are not known.
    // Pinned so that moving either end is a deliberate act (and `parse.rs`'s edge test with it).
    const _: () = assert!(OCTAVE_MIN == -2 && OCTAVE_MAX == 12);

    // Table: (note, octave, expected Hz, tolerance), source per case.
    #[test]
    fn note_frequencies() {
        let cases: &[(NoteName, i32, f64, f64)] = &[
            // A4 = 440 Hz.
            (NoteName::A, 4, 440.0, 1e-9),
            // A0 = 27.5 Hz.
            (NoteName::A, 0, 27.5, 1e-9),
            // C8 = 4186.01 Hz.
            (NoteName::C, 8, 4186.01, 0.005),
            // Tooltip "392.00 Hz" "G4 +00".
            (NoteName::G, 4, 392.00, 0.005),
            // Equal temperament middle C (C4 is middle C).
            (NoteName::C, 4, 261.6256, 1e-4),
        ];
        for &(name, octave, hz, tol) in cases {
            let got = note_to_hz(name, octave, 0.0);
            assert!((got - hz).abs() < tol, "{name:?}{octave}: {got} vs {hz}");
        }
    }

    // Middle C is C4 = MIDI note 60.
    #[test]
    fn middle_c_is_c4_midi_60() {
        assert_eq!(midi_number(NoteName::C, 4), 60);
        assert_eq!(midi_number(NoteName::A, 4), 69);
        assert_eq!(hz_to_note(261.6256), (NoteName::C, 4, 0));
    }

    #[test]
    fn hz_to_note_cases() {
        let cases: &[(f64, (NoteName, i32, i32))] = &[
            // "392.00 Hz" → "G4 +00".
            (392.0, (NoteName::G, 4, 0)),
            // A4 = 440 Hz.
            (440.0, (NoteName::A, 4, 0)),
            // A0 = 27.5 Hz, C8 = 4186.01 Hz.
            (27.5, (NoteName::A, 0, 0)),
            (4186.01, (NoteName::C, 8, 0)),
            // "C#3+13" round trip.
            (
                note_to_hz(NoteName::CSharp, 3, 13.0),
                (NoteName::CSharp, 3, 13),
            ),
            // Negative cents, two-digit display "A4 -07" (spec design).
            (note_to_hz(NoteName::A, 4, -7.0), (NoteName::A, 4, -7)),
            // Below C0 the octave goes negative: 10 Hz = D#-1 +49.
            (10.0, (NoteName::DSharp, -1, 49)),
        ];
        for &(hz, expected) in cases {
            assert_eq!(hz_to_note(hz), expected, "{hz} Hz");
        }
    }

    // Review rev 2: absurd octaves saturate instead of overflowing.
    #[test]
    fn extreme_octaves_do_not_panic() {
        assert_eq!(midi_number(NoteName::B, i32::MAX), i32::MAX);
        assert_eq!(midi_number(NoteName::C, i32::MIN), i32::MIN);
        assert_eq!(note_to_hz(NoteName::C, i32::MAX, 0.0), f64::INFINITY);
        assert_eq!(note_to_hz(NoteName::C, i32::MIN, 0.0), 0.0);
        // The documented octave range covers 10 Hz – 30 kHz.
        assert!(note_to_hz(NoteName::C, OCTAVE_MIN, 0.0) < 10.0);
        assert!(note_to_hz(NoteName::B, OCTAVE_MAX, 0.0) > 30_000.0);
        // Both ends hold an accepted note, at its host value (relative 1e-6:
        // float32 log2 Hz): "C12" → 66976.187 Hz;
        // "B-2" → 7.716926 Hz.
        let c_top = note_to_hz(NoteName::C, OCTAVE_MAX, 0.0);
        assert!(((c_top - 66_976.187) / 66_976.187).abs() <= 1e-6, "{c_top}");
        let b_bottom = note_to_hz(NoteName::B, OCTAVE_MIN, 0.0);
        assert!(
            ((b_bottom - 7.716_926) / 7.716_926).abs() <= 1e-6,
            "{b_bottom}"
        );
    }

    #[test]
    fn hz_to_note_never_panics_on_bad_input() {
        assert_eq!(hz_to_note(f64::NAN), hz_to_note(10.0));
        assert_eq!(hz_to_note(-5.0), hz_to_note(10.0));
        assert_eq!(hz_to_note(f64::INFINITY), hz_to_note(10.0));
        // Review rev 3: subnormal input used to underflow to (E, -178956972, 0).
        assert_eq!(hz_to_note(5e-324), hz_to_note(10.0));
        assert_eq!(hz_to_note(0.5), hz_to_note(10.0));
        assert_eq!(hz_to_note(f64::MAX).1, 1020); // 69 + 12·log2(f64::MAX / 440) ≈ 12251.6
        // hz_to_midi itself stays finite for subnormal input.
        assert!(hz_to_midi(5e-324).is_finite());
        assert!(hz_to_midi(f64::MAX).is_finite());
    }
}
