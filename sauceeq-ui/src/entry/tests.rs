//! `entry`: the field lists and the opening texts.

use sauceeq_dsp::band::{BandParams, Shape, Slope};

use super::*;
use crate::widgets::entry_logic::{Direction, EntrySession, step};

use FieldId::{Frequency, Gain, Q, Slope as SlopeField};

/// A Low Cut at 998.31 Hz, Q 1, 12 dB/oct: the band the field order was traced on.
fn sm10_low_cut() -> BandParams {
    BandParams {
        freq_hz: 998.31,
        ..BandParams::default_for(Shape::LowCut)
    }
}

/// A Bell: Frequency → Gain → Q; a Low Cut: Frequency → Q →
/// Slope.
#[test]
fn bell_and_low_cut_field_lists() {
    assert_eq!(
        fields(&BandParams::default_for(Shape::Bell), false),
        [Frequency, Gain, Q]
    );
    assert_eq!(fields(&sm10_low_cut(), false), [Frequency, Q, SlopeField]);
}

/// The field order on the Low Cut: from the
/// opened frequency, Tab → Q → Slope → Frequency (wraps); Shift+Tab from the frequency → Slope.
#[test]
fn low_cut_tab_wraps_and_shift_tab_goes_back_to_the_slope() {
    let list = fields(&sm10_low_cut(), false);
    let mut f = Frequency;
    let mut seen = vec![f];
    for _ in 0..3 {
        f = step(&list, f, Direction::Forward).expect("non-empty");
        seen.push(f);
    }
    assert_eq!(seen, [Frequency, Q, SlopeField, Frequency]);
    assert_eq!(
        step(&list, Frequency, Direction::Backward),
        Some(SlopeField)
    );
}

/// The other shapes follow their box rows; INFERRED for all but the
/// Bell and the Low Cut.
#[test]
fn every_shape_takes_the_fields_of_its_box_rows() {
    let with_gain = [Frequency, Gain, Q];
    let with_slope = [Frequency, Q, SlopeField];
    let cases = [
        (Shape::Bell, with_gain),
        (Shape::LowShelf, with_gain),
        (Shape::HighShelf, with_gain),
        (Shape::TiltShelf, with_gain),
        (Shape::FlatTilt, with_gain),
        (Shape::LowCut, with_slope),
        (Shape::HighCut, with_slope),
        (Shape::Notch, with_slope),
        (Shape::BandPass, with_slope),
        (Shape::AllPass, with_slope),
    ];
    assert_eq!(cases.len(), Shape::ALL.len(), "every shape listed");
    for (shape, want) in cases {
        assert_eq!(
            fields(&BandParams::default_for(shape), false),
            want,
            "{shape:?}"
        );
    }
}

/// INFERRED: where the panel's Q is locked (a lone 6 dB/oct Low Cut, Even Tilt), Q is
/// left out of the list; Tab then goes Frequency → Slope → Frequency.
#[test]
fn a_locked_q_leaves_the_list() {
    let q6 = BandParams {
        slope: Slope::DbPerOct(6.0),
        ..sm10_low_cut()
    };
    let list = fields(&q6, true);
    assert_eq!(list, [Frequency, SlopeField]);
    assert_eq!(step(&list, SlopeField, Direction::Forward), Some(Frequency));
    assert_eq!(
        fields(&BandParams::default_for(Shape::FlatTilt), true),
        [Frequency, Gain]
    );
}

/// The texts each field opens with, selected whole, as the box shows them (measured):
/// "1000.0 Hz", "0.00 dB", and on a Low Cut "998.31 Hz", "Q: 1.000", "12 dB/oct".
#[test]
fn opening_texts_are_the_box_strings() {
    let bell = BandParams::default_for(Shape::Bell);
    assert_eq!(opening_text(Frequency, &bell), "1000.0 Hz");
    assert_eq!(opening_text(Gain, &bell), "0.00 dB");
    assert_eq!(opening_text(Q, &bell), "Q: 1.000");
    let cut = sm10_low_cut();
    assert_eq!(opening_text(Frequency, &cut), "998.31 Hz");
    assert_eq!(opening_text(Q, &cut), "Q: 1.000");
    assert_eq!(opening_text(SlopeField, &cut), "12 dB/oct");
    let brickwall = BandParams {
        slope: Slope::Brickwall,
        ..cut
    };
    assert_eq!(opening_text(SlopeField, &brickwall), "Brickwall");
    // The session opens on that text; committing it untouched applies nothing.
    let mut s = EntrySession::open(SlopeField, opening_text(SlopeField, &cut));
    let ev = crate::widgets::entry_logic::EntryEvent::Commit(SlopeField, "12 dB/oct".into());
    let fields = fields(&cut, false);
    assert_eq!(
        s.handle_band(&ev, &fields),
        crate::widgets::entry_logic::SessionOutcome::Close {
            field: SlopeField,
            apply: None
        }
    );
}

#[test]
fn values_and_knobs_of_each_field() {
    let p = BandParams {
        freq_hz: 2000.0,
        gain_db: 6.0,
        q: 3.0,
        ..BandParams::default_for(Shape::Bell)
    };
    assert_eq!(value(Frequency, &p), FieldValue::Number(2000.0));
    assert_eq!(value(Gain, &p), FieldValue::Number(6.0));
    assert_eq!(value(Q, &p), FieldValue::Number(3.0));
    assert_eq!(
        value(SlopeField, &p),
        FieldValue::Slope(Slope::DbPerOct(12.0))
    );
    assert_eq!(knob(Frequency), Some(KnobId::Freq));
    assert_eq!(knob(Gain), Some(KnobId::Gain));
    assert_eq!(knob(Q), Some(KnobId::Q));
    assert_eq!(knob(SlopeField), None);
}

#[test]
fn field_of_inverts_knob() {
    for k in KnobId::ALL {
        assert_eq!(knob(field_of(k)), Some(k));
    }
}
