//! The output gain knob (part P4b): its travel ↔ dB map (review C21) and
//! its parts as drawn on the drawer (the knob's place and the band knobs' parts), pure — no
//! renderer, no clock.
//!
//! **The map.** The knob's normalised travel `n` (0 … 1, what `knob::interaction` turns) is
//! the measured host value `h = 2n − 1` of the reference's output gain: `36·h` dB for `h ≥ −0.6`,
//! below it the amplitude `((1 + h) / 0.4)² · 10^(−21.6 / 20)`, silence at `h = −1`. So 0 dB is
//! the centre (the knob's origin and default dot), `+36 dB` the top, silence the bottom. The host
//! parameter stays linear in dB from −100 (the measured host range is not built), so a value
//! under the host floor (below `n` ≈ 0.0022) is −∞ once written ([`clamp_gain`]).
// INFERRED (our reading): the measurement is of the reference's *host* map; the knob turning along that
// same map is not measured. It is the one map that gives C21's 0 dB at the centre and silence
// to +36 dB.

use iced::{Color, Point, Rectangle, Size};

use crate::backend::params::OUTPUT_GAIN_MAX_DB;
use crate::bar::output::{clamp_gain, output_gain_text};
use crate::hoverpanel::controls::Control;
use crate::knob::widget::{ArcOrigin, DIAL_RADIUS, angle_deg, value_arc};
use crate::theme;

/// The host value where the map's linear part ends (measured).
const KNEE_H: f64 = -0.6;
/// The level at the knee, dB: `36 · −0.6` (measured).
const KNEE_DB: f64 = OUTPUT_GAIN_MAX_DB * KNEE_H;
/// The travel below the knee: amplitude ∝ `((1 + h) / KNEE_SPAN)²` (measured).
const KNEE_SPAN: f64 = 1.0 + KNEE_H;
/// dB per decade of `(1 + h) / KNEE_SPAN`: the square of an amplitude, `20 · 2`.
const DB_PER_DECADE: f64 = 40.0;
/// The knob's travel at 0 dB: its origin and default dot, mid-travel (the measured map's centre).
pub const ZERO_DB_AT: f64 = 0.5;

const _: () = assert!(OUTPUT_GAIN_MAX_DB == 36.0 && KNEE_H == -0.6 && DB_PER_DECADE == 40.0);

/// The level at travel `n` (clamped to 0 … 1), dB; −∞ at 0. Not yet clamped to the host's floor.
#[must_use]
pub fn db_of(n: f64) -> f64 {
    let h = 2.0 * n.clamp(0.0, 1.0) - 1.0;
    if h >= KNEE_H {
        OUTPUT_GAIN_MAX_DB * h
    } else if h <= -1.0 {
        f64::NEG_INFINITY
    } else {
        KNEE_DB + DB_PER_DECADE * ((1.0 + h) / KNEE_SPAN).log10()
    }
}

/// The travel of level `db` (the inverse of [`db_of`]): 0 at −∞, 1 at +36 dB and above.
#[must_use]
pub fn normalised_of(db: f64) -> f64 {
    let h = if db.is_nan() || db == f64::NEG_INFINITY {
        -1.0
    } else if db >= KNEE_DB {
        db / OUTPUT_GAIN_MAX_DB
    } else {
        KNEE_SPAN * 10f64.powf((db - KNEE_DB) / DB_PER_DECADE) - 1.0
    };
    ((h + 1.0) / 2.0).clamp(0.0, 1.0)
}

/// The level travel `n` writes: [`db_of`] in the host's range (−∞ at or below its floor).
#[must_use]
pub fn written_db(n: f64) -> f64 {
    clamp_gain(db_of(n))
}

/// The texts' left edge from the disc's left (`--sz-out-dial-text-x` 58).
pub const TEXT_X: f32 = 58.0;
/// The label's top from the drawer's top-left (the design: (66, 15)).
pub const LABEL_AT: (f32, f32) = (66.0, 15.0);
/// The value's top from the drawer's top-left (the design: (66, 31)).
pub const VALUE_AT: (f32, f32) = (66.0, 31.0);
/// The knob's label.
pub const LABEL_TEXT: &str = "Output gain";

const _: () = assert!(LABEL_AT.0 == 8.0 + TEXT_X && VALUE_AT.0 == LABEL_AT.0);
const _: () = assert!(LABEL_AT.1 == 15.0 && VALUE_AT.1 == 31.0 && TEXT_X == 58.0);

/// The output knob as drawn (the band knobs' parts at the output knob's place), window coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Dial {
    /// The disc's square (its press area, `Control::OutputKnob`).
    pub rect: Rectangle,
    /// The disc's centre.
    pub centre: Point,
    /// The disc's fill (`--bc-well`).
    pub disc: Color,
    /// The pointed-at or pressed tint over the disc (`--out-dial-hover` at `--op-well-hover` /
    /// `--op-well-press`), if any.
    pub tint: Option<Color>,
    /// The value arc, as (low, high) degrees clockwise from 12 o'clock, from 0 dB to the value;
    /// `None` at 0 dB.
    pub arc: Option<(f64, f64)>,
    /// The arc's colour (`--out-dial-arc` = `--c-brand`).
    pub arc_colour: Color,
    /// The default dot's centre (0 dB, mid-travel).
    pub dot: Point,
    /// The head's centre (the value's angle on the arc's radius).
    pub head: Point,
    /// The label's top-left and the value's top-left.
    pub label_at: Point,
    pub value_at: Point,
    /// The value's text (the bar's form, `-INF dB` at the floor).
    pub value: String,
}

/// The point `radius` from `c` at `deg` clockwise from 12 o'clock.
fn polar(c: Point, deg: f64, radius: f32) -> Point {
    let (sin, cos) = (deg as f32).to_radians().sin_cos();
    Point::new(c.x + radius * sin, c.y - radius * cos)
}

/// The knob of the drawer whose top-left is `origin` at `gain_db`, tinted by `tint`
/// (`output::tint`'s pointed-at / pressed colour for the knob).
#[must_use]
pub fn dial(origin: Point, gain_db: f64, tint: Option<Color>) -> Dial {
    let palette = theme::palette();
    let a = Control::OutputKnob.area();
    let rect = Rectangle::new(
        Point::new(origin.x + a.x, origin.y + a.y),
        Size::new(a.width, a.height),
    );
    let centre = rect.center();
    let n = normalised_of(gain_db);
    let arc_r = DIAL_RADIUS * theme::KNOB_ARC_RADIUS_R;
    let zero = angle_deg(ZERO_DB_AT);
    Dial {
        rect,
        centre,
        disc: palette.knob_body_top,
        tint,
        arc: value_arc(ArcOrigin::Default(ZERO_DB_AT), n),
        arc_colour: palette.brand,
        dot: polar(centre, zero, DIAL_RADIUS * theme::KNOB_DEFAULT_DOT_AT_R),
        head: polar(centre, angle_deg(n), arc_r),
        label_at: Point::new(origin.x + LABEL_AT.0, origin.y + LABEL_AT.1),
        value_at: Point::new(origin.x + VALUE_AT.0, origin.y + VALUE_AT.1),
        value: output_gain_text(gain_db),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f64 = 1e-9;

    // C21: the map's measured points (the reference's host map) both ways, and a round trip across the travel.
    #[test]
    fn the_value_map_round_trips() {
        let points = [
            (0.0, f64::NEG_INFINITY),
            (0.1, -21.6 - 12.041_199_826_559_248),
            (0.2, -21.6),
            (0.25, -18.0),
            (0.5, 0.0),
            (0.75, 18.0),
            (1.0, 36.0),
        ];
        for (n, db) in points {
            let got = db_of(n);
            assert!(got == db || (got - db).abs() < EPS, "db_of({n}) = {got}");
            assert!((normalised_of(db) - n).abs() < EPS, "normalised_of({db})");
        }
        for i in 1..=1000 {
            let n = f64::from(i) / 1000.0;
            let back = normalised_of(db_of(n));
            assert!((back - n).abs() < 1e-9, "{n} → {back}");
        }
        assert_eq!(normalised_of(48.0), 1.0, "above the top");
        assert_eq!(normalised_of(f64::NAN), 0.0);
        assert_eq!(db_of(-0.5), f64::NEG_INFINITY);
        assert_eq!(db_of(2.0), 36.0);
    }

    // The host's floor (−100 dB, linear host range): a travel under it writes −∞.
    #[test]
    fn under_the_host_floor_the_knob_writes_silence() {
        let floor = normalised_of(-100.0);
        assert!((floor - 0.002_192_7).abs() < 1e-6, "{floor}");
        assert_eq!(written_db(floor * 0.9), f64::NEG_INFINITY);
        assert!((written_db(0.1) - -33.641_199_826_559_25).abs() < EPS);
    }
}
