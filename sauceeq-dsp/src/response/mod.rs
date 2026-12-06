//! Analytic magnitude response of a band and of the composite,
//! evaluated from the same
//! [`Sections`](crate::filter::Sections) the audio path will run. Pure, `f64`,
//! no allocation.

use crate::band::BandParams;
use crate::filter::{self, Design};

/// Band magnitude in dB at `f` Hz, sample rate `fs`. A disabled band is
/// 0 dB. So is a band [`filter::design`] cannot build yet (shapes and
/// slopes outside S5, [`filter::Unsupported`]): the processor
/// passes such a band through unchanged, so drawn = heard. Callers that
/// must know call [`filter::design`] directly.
pub fn magnitude_db(band: &BandParams, design: Design, fs: f64, f: f64) -> f64 {
    if !band.enabled {
        return 0.0;
    }
    filter::design(band, design, fs).map_or(0.0, |s| s.magnitude_db(fs, f))
}

/// Composite magnitude in dB: the bands in cascade, i.e. the sum of their dB
/// (unsupported bands add 0 dB, as in [`magnitude_db`]).
// Curve-set5 = sum of the five bands.
pub fn composite_db(bands: &[BandParams], design: Design, fs: f64, f: f64) -> f64 {
    bands.iter().map(|b| magnitude_db(b, design, fs, f)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::band::{Shape, Slope};

    fn band(shape: Shape, slope: f32, hz: f64, db: f64, q: f64) -> BandParams {
        BandParams {
            shape,
            slope: Slope::DbPerOct(slope),
            freq_hz: hz,
            gain_db: db,
            q,
            enabled: true,
        }
    }

    // Rev2 item 7: SET5 plus one Bell band
    // (15 dB/oct, a gain shape between the 6 dB/oct steps: unsupported; the cuts, Notch and
    // Band Pass design there) gives the same composite as SET5.
    #[test]
    fn unsupported_band_adds_zero_db_to_the_composite() {
        let set5 = [
            band(Shape::LowCut, 24.0, 40.0, 0.0, 1.0),
            band(Shape::Bell, 12.0, 120.0, 3.0, 1.0),
            band(Shape::Bell, 12.0, 800.0, -4.0, 2.5),
            band(Shape::Bell, 12.0, 3000.0, 2.0, 1.0),
            band(Shape::HighShelf, 12.0, 10_000.0, 2.0, 1.0),
        ];
        let notch = band(Shape::Bell, 15.0, 3000.0, 6.0, 1.0);
        assert!(filter::design(&notch, Design::Matched, 48e3).is_err());
        let mut with_notch = set5.to_vec();
        with_notch.push(notch);
        for f in [10.0, 40.0, 800.0, 3000.0, 10_000.0, 21_544.3] {
            let want = composite_db(&set5, Design::Matched, 48e3, f);
            assert!(want.is_finite() && want != 0.0, "{f}: {want}");
            let got = composite_db(&with_notch, Design::Matched, 48e3, f);
            assert_eq!(got, want, "{f}");
            assert_eq!(magnitude_db(&notch, Design::Matched, 48e3, f), 0.0);
        }
    }
}
