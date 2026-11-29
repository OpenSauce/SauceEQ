//! The filter a soloed band is heard through: the part of the frequency
//! spectrum that band affects, its range set by the band's frequency and Q;
//! for Low Cut and High Cut the frequencies being cut away instead of those
//! that pass. The filter itself, past the cuts, is INFERRED.
use crate::band::{BandParams, SLOPE_MAX, Shape, Slope};

/// Slope of every listen filter that does not take the band's own slope.
// INFERRED: no outside reference for the listen slope.
const LISTEN_SLOPE: Slope = Slope::DbPerOct(12.0);

/// Q of the shelves' listen cuts: Butterworth at 12 dB/oct in this code base
/// (the band's Q scales the stage Q, `filter/prototype.rs:216-223`).
// INFERRED: no outside reference for a shelf's listen filter.
const SHELF_LISTEN_Q: f64 = 1.0;

/// The band `band` is heard through while it is soloed: always enabled,
/// gain 0 dB, brought into range by [`BandParams::clamp`]. Pure.
pub fn solo_listen_band(band: &BandParams) -> BandParams {
    let cut_slope = match band.slope {
        // INFERRED: a Brickwall cut listens through 96 dB/oct
        // (Brickwall itself has no design yet, `filter::Unsupported`).
        Slope::Brickwall => Slope::DbPerOct(SLOPE_MAX),
        s => s,
    };
    let (shape, slope, q) = match band.shape {
        // Manual: "the frequencies that are being cut away".
        Shape::LowCut => (Shape::HighCut, cut_slope, band.q),
        Shape::HighCut => (Shape::LowCut, cut_slope, band.q),
        // INFERRED: a shelf is heard through the cut that passes
        // the side it works on.
        Shape::LowShelf => (Shape::HighCut, LISTEN_SLOPE, SHELF_LISTEN_Q),
        Shape::HighShelf => (Shape::LowCut, LISTEN_SLOPE, SHELF_LISTEN_Q),
        // Manual: "the frequency range depends on the frequency and Q".
        // INFERRED: the filter is a 12 dB/oct Band Pass.
        Shape::Bell
        | Shape::Notch
        | Shape::BandPass
        | Shape::TiltShelf
        | Shape::FlatTilt
        | Shape::AllPass => (Shape::BandPass, LISTEN_SLOPE, band.q),
    };
    BandParams {
        shape,
        slope,
        freq_hz: band.freq_hz,
        gain_db: 0.0,
        q,
        enabled: true,
    }
    .clamp()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::band::Shape::*;

    fn b(shape: Shape, slope: Slope, hz: f64, db: f64, q: f64, enabled: bool) -> BandParams {
        BandParams {
            shape,
            slope,
            freq_hz: hz,
            gain_db: db,
            q,
            enabled,
        }
    }

    const fn s(db: f32) -> Slope {
        Slope::DbPerOct(db)
    }

    // One case per row of the table plus
    // Brickwall → 96 dB/oct. Inputs are disabled and carry gain to show both
    // are dropped; expected values are written out, not derived.
    #[test]
    fn listen_band_per_shape() {
        let cases = [
            (
                b(LowCut, s(24.0), 100.0, 5.0, 2.0, false),
                b(HighCut, s(24.0), 100.0, 0.0, 2.0, true),
            ),
            (
                b(HighCut, s(18.0), 8000.0, -3.0, 0.5, false),
                b(LowCut, s(18.0), 8000.0, 0.0, 0.5, true),
            ),
            (
                b(LowCut, Slope::Brickwall, 300.0, 0.0, 1.0, true),
                b(HighCut, s(96.0), 300.0, 0.0, 1.0, true),
            ),
            (
                b(HighCut, Slope::Brickwall, 5000.0, 0.0, 3.0, true),
                b(LowCut, s(96.0), 5000.0, 0.0, 3.0, true),
            ),
            (
                b(Bell, s(24.0), 1000.0, 12.0, 4.0, false),
                b(BandPass, s(12.0), 1000.0, 0.0, 4.0, true),
            ),
            (
                b(Notch, s(24.0), 3000.0, 0.0, 10.0, true),
                b(BandPass, s(12.0), 3000.0, 0.0, 10.0, true),
            ),
            (
                b(BandPass, s(0.0), 700.0, 0.0, 0.3, true),
                b(BandPass, s(12.0), 700.0, 0.0, 0.3, true),
            ),
            (
                b(TiltShelf, s(6.0), 1500.0, -6.0, 0.7, true),
                b(BandPass, s(12.0), 1500.0, 0.0, 0.7, true),
            ),
            (
                b(FlatTilt, s(6.0), 200.0, 6.0, 1.0, true),
                b(BandPass, s(12.0), 200.0, 0.0, 1.0, true),
            ),
            (
                b(AllPass, s(48.0), 2500.0, 0.0, 2.0, true),
                b(BandPass, s(12.0), 2500.0, 0.0, 2.0, true),
            ),
            (
                b(LowShelf, s(24.0), 200.0, 9.0, 3.0, false),
                b(HighCut, s(12.0), 200.0, 0.0, 1.0, true),
            ),
            (
                b(HighShelf, s(6.0), 10_000.0, -4.0, 0.4, true),
                b(LowCut, s(12.0), 10_000.0, 0.0, 1.0, true),
            ),
        ];
        for (band, want) in cases {
            assert_eq!(solo_listen_band(&band), want, "{band:?}");
        }
    }

    // A 0 dB/oct or fractional cut keeps its slope (the processor then
    // decides it cannot be soloed); out-of-range fields are clamped.
    #[test]
    fn listen_band_keeps_cut_slope_and_clamps() {
        let lc0 = b(LowCut, s(0.0), 100.0, 0.0, 1.0, true);
        assert_eq!(solo_listen_band(&lc0).slope, s(0.0));
        let hc = b(HighCut, s(30.5), 100.0, 0.0, 1.0, true);
        assert_eq!(solo_listen_band(&hc).slope, s(30.5));
        let wild = b(Bell, s(12.0), 1e9, 99.0, f64::NAN, true);
        assert_eq!(
            solo_listen_band(&wild),
            b(BandPass, s(12.0), 30_000.0, 0.0, 1.0, true)
        );
    }
}
