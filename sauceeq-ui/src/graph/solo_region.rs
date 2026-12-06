//! The frequency region a soloed band is heard in: the
//! two edges the display draws while the band's Solo is on (`graph::draw::solo`). Pure math over
//! the band's parameters; no frame, no layout.
//!
//! The region is that of the **listen filter** the audio plays the band through
//! (`sauceeq_dsp::process::solo_listen_band`): where its drawn magnitude (the analog
//! prototype the display draws every curve with, [`BandResponse`]) is within
//! [`HALF_POWER_DB`] of its pass-band level.

use sauceeq_dsp::band::{BandParams, Shape};
use sauceeq_dsp::filter::prototype;
use sauceeq_dsp::process::solo_listen_band;

use super::geometry::BandResponse;

/// How far below its pass-band level a listen filter's edge lies: 10 · log10 2 dB (half power).
// INFERRED (the −3 dB edges of SauceEQ's own listen filter; the boundary
// rule is unmeasured).
pub const HALF_POWER_DB: f64 = 3.010_299_956_639_812;
/// Lowest frequency the edges are searched at, Hz: an edge below it is reported here.
pub const SEARCH_LO_HZ: f64 = 1.0;
/// Highest frequency the edges are searched at, Hz: an edge above it is reported here.
pub const SEARCH_HI_HZ: f64 = 100_000.0;
/// Relative precision of an edge (0.01 %): the bisection stops once its bracket's ratio is below
/// 1 + this, and reports the bracket's geometric middle.
pub const EDGE_TOLERANCE: f64 = 1e-4;
/// A cut listen filter's pass-band level is read this many times its frequency into the pass band
/// (×, for a Low Cut; ÷, for a High Cut): its prototype's level there is its 0 dB plateau.
const PASS_BAND_RATIO: f64 = 1e6;
/// Bisection steps at most: 5 decades to 0.01 % takes 17.
const MAX_STEPS: u32 = 64;

/// The low and high edge of what a soloed band lets through, Hz. `None`: that side is open — the
/// region runs to that end of the spectrum (a Low Cut's listen filter, a High Cut, has no low
/// edge). Either edge may lie outside the display's 10 Hz – 30 kHz.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoloRegion {
    /// Low edge, Hz.
    pub low_hz: Option<f64>,
    /// High edge, Hz.
    pub high_hz: Option<f64>,
}

/// The region `band` is heard in while soloed: the frequencies where its listen filter
/// (`solo_listen_band`) is [`HALF_POWER_DB`] below its pass-band level, by bisection on log
/// frequency between [`SEARCH_LO_HZ`] and [`SEARCH_HI_HZ`] to [`EDGE_TOLERANCE`]. A Bell, Notch,
/// Band Pass, Tilt Shelf, Even Tilt or All Pass (heard through a Band Pass at its frequency and Q)
/// has both edges around its frequency, the Band Pass's level there being its pass band; a Low Cut
/// or Low Shelf (heard through a High Cut) only a high edge; a High Cut or High Shelf (heard
/// through a Low Cut) only a low edge, a cut's pass band being its 0 dB plateau.
///
/// `None` when the listen filter has no sections (a 0 dB/oct cut; a fractional one designs):
/// the processor then plays the EQ's output, not a solo (`EqProcessor::set_solo`), so there is no
/// region to show.
// INFERRED (the −3 dB edges of SauceEQ's own listen filter; the boundary
// rule is unmeasured).
#[must_use]
pub fn solo_region(band: &BandParams) -> Option<SoloRegion> {
    let listen = solo_listen_band(band);
    let sections = prototype::sections(&listen).ok()?;
    if sections.as_slice().is_empty() {
        return None;
    }
    let response = BandResponse::new(&listen);
    let f0 = listen.freq_hz;
    let (pass_hz, low, high) = match listen.shape {
        Shape::HighCut => (f0 / PASS_BAND_RATIO, None, Some(SEARCH_LO_HZ)),
        Shape::LowCut => (f0 * PASS_BAND_RATIO, Some(SEARCH_HI_HZ), None),
        // A Band Pass (every other listen filter): its peak at f0, the edges either side.
        _ => (f0, Some(f0), Some(f0)),
    };
    let threshold = response.db(pass_hz) - HALF_POWER_DB;
    let inside = |f: f64| response.db(f) >= threshold;
    Some(SoloRegion {
        low_hz: low.map(|to| edge(SEARCH_LO_HZ, to, true, &inside)),
        high_hz: high.map(|from| edge(from, SEARCH_HI_HZ, false, &inside)),
    })
}

/// The frequency in `[lo, hi]` Hz where `inside` changes, by bisection on log frequency to
/// [`EDGE_TOLERANCE`]. A `rising` edge has the region above it, a falling one below it. With no
/// change between the bounds the edge lies past one of them, and that bound is returned: the one
/// the region covers if it runs away from it (`lo` for a rising edge inside at `lo`), else the
/// other.
fn edge(lo: f64, hi: f64, rising: bool, inside: &impl Fn(f64) -> bool) -> f64 {
    let at_lo = inside(lo);
    if inside(hi) == at_lo {
        return if at_lo == rising { lo } else { hi };
    }
    let (mut a, mut b) = (lo.ln(), hi.ln());
    let width = EDGE_TOLERANCE.ln_1p();
    for _ in 0..MAX_STEPS {
        if b - a < width {
            break;
        }
        let m = 0.5 * (a + b);
        if inside(m.exp()) == at_lo {
            a = m;
        } else {
            b = m;
        }
    }
    (0.5 * (a + b)).exp()
}

#[cfg(test)]
mod tests {
    use sauceeq_dsp::band::Slope;

    use super::*;

    fn band(shape: Shape, slope: Slope, freq_hz: f64, gain_db: f64, q: f64) -> BandParams {
        BandParams {
            shape,
            slope,
            freq_hz,
            gain_db,
            q,
            enabled: true,
        }
    }

    const fn s(db: f32) -> Slope {
        Slope::DbPerOct(db)
    }

    /// `got` within 0.01 % of `want`.
    fn near(got: Option<f64>, want: f64, what: &str) {
        let got = got.unwrap_or_else(|| panic!("{what}: no edge"));
        assert!((got / want - 1.0).abs() <= 1e-4, "{what}: {got} vs {want}");
    }

    /// The listen filter's drawn dB at `f`.
    fn listen_db(b: &BandParams, f: f64) -> f64 {
        BandResponse::new(&solo_listen_band(b)).db(f)
    }

    #[test]
    fn half_power_is_10_log10_2() {
        assert!((HALF_POWER_DB - 10.0 * 2f64.log10()).abs() < 1e-15);
        assert!(
            (HALF_POWER_DB - 3.0103).abs() < 1e-4,
            "the spec's −3.0103 dB"
        );
    }

    /// The region rule (INFERRED): Bell 1 kHz +6 dB Q 1 is heard through a 12 dB/oct Band
    /// Pass at 1 kHz whose prototype is `bw·s / (s² + bw·s + 1)`, bw = √2 / Q
    /// (`prototype::band_q`). Its half-power edges solve x² ∓ bw·x − 1 = 0: x = (√(bw² + 4) ± bw)
    /// / 2 = (√6 ± √2) / 2 = 1.931852 / 0.517638, i.e. 517.638 Hz and 1931.852 Hz, worked by hand.
    /// Both within 0.01 %; their geometric mean within 0.1 % of 1 kHz; the listen filter's drawn
    /// magnitude at each is −3.0103 dB ± 0.01 relative to its level at 1 kHz.
    #[test]
    fn bell_1k_q1_region_is_the_listen_band_pass_half_power_band() {
        let bell = band(Shape::Bell, s(12.0), 1000.0, 6.0, 1.0);
        let r = solo_region(&bell).expect("heard");
        near(r.low_hz, 517.638, "low");
        near(r.high_hz, 1931.852, "high");
        let (lo, hi) = (r.low_hz.unwrap_or(0.0), r.high_hz.unwrap_or(0.0));
        assert!(lo < 1000.0 && 1000.0 < hi);
        assert!(((lo * hi).sqrt() / 1000.0 - 1.0).abs() <= 1e-3);
        let peak = listen_db(&bell, 1000.0);
        for f in [lo, hi] {
            let rel = listen_db(&bell, f) - peak;
            assert!((rel + 3.0103).abs() <= 0.01, "{f} Hz: {rel} dB");
        }
    }

    /// A higher Q, a narrower region: Q 4 inside Q 1 inside Q 0.5, each pair the hand-worked
    /// half-power edges of its listen Band Pass (bw = √2 / Q): Q 4 0.838728 / 1.192282, Q 0.5
    /// 0.317837 / 3.146264 × 1 kHz.
    #[test]
    fn higher_q_narrower_region() {
        let at = |q| solo_region(&band(Shape::Bell, s(12.0), 1000.0, 6.0, q)).expect("heard");
        let (q4, q1, q05) = (at(4.0), at(1.0), at(0.5));
        near(q4.low_hz, 838.728, "Q 4 low");
        near(q4.high_hz, 1192.282, "Q 4 high");
        near(q05.low_hz, 317.837, "Q 0.5 low");
        near(q05.high_hz, 3146.264, "Q 0.5 high");
        let span = |r: SoloRegion| (r.low_hz.unwrap_or(0.0), r.high_hz.unwrap_or(0.0));
        let ((a, b), (c, d), (e, f)) = (span(q4), span(q1), span(q05));
        assert!(
            e < c && c < a && b < d && d < f,
            "{q05:?} ⊃ {q1:?} ⊃ {q4:?}"
        );
    }

    /// A Low Cut 100 Hz 24 dB/oct Q 1 is heard through a High Cut there: a 4th-order Butterworth,
    /// half power at its frequency. Region (None, 100 Hz); the listen High Cut is
    /// −3.01 dB there. A High Cut 5 kHz 12 dB/oct Q 1 the mirror: (5 kHz, None).
    #[test]
    fn cuts_have_one_edge_where_their_listen_cut_is_half_power() {
        let lc = band(Shape::LowCut, s(24.0), 100.0, 0.0, 1.0);
        let r = solo_region(&lc).expect("heard");
        assert_eq!(
            r.low_hz, None,
            "a Low Cut's listen High Cut has no low edge"
        );
        near(r.high_hz, 100.0, "Low Cut high");
        let at = listen_db(&lc, r.high_hz.unwrap_or(0.0));
        assert!((at + 3.0103).abs() <= 0.01, "{at} dB");
        assert!(listen_db(&lc, 1e-3).abs() < 1e-9, "pass band at 0 dB");

        let hc = band(Shape::HighCut, s(12.0), 5000.0, 0.0, 1.0);
        let r = solo_region(&hc).expect("heard");
        near(r.low_hz, 5000.0, "High Cut low");
        assert_eq!(r.high_hz, None);
        let at = listen_db(&hc, r.low_hz.unwrap_or(0.0));
        assert!((at + 3.0103).abs() <= 0.01, "{at} dB");
    }

    /// Shelves are heard through the 12 dB/oct Butterworth cut that passes their side
    /// (`solo.rs`: Q 1): a Low Shelf 200 Hz → (None, 200 Hz), a High Shelf 8 kHz → (8 kHz, None),
    /// whatever their gain, Q and slope.
    #[test]
    fn shelves_have_the_edge_at_their_frequency() {
        let ls = solo_region(&band(Shape::LowShelf, s(24.0), 200.0, 9.0, 3.0)).expect("heard");
        assert_eq!(ls.low_hz, None);
        near(ls.high_hz, 200.0, "Low Shelf high");
        let hs = solo_region(&band(Shape::HighShelf, s(6.0), 8000.0, 3.0, 0.4)).expect("heard");
        near(hs.low_hz, 8000.0, "High Shelf low");
        assert_eq!(hs.high_hz, None);
    }

    /// Every other shape is heard through the Band Pass: the same region as the Bell at the same
    /// frequency and Q, whatever its own gain and slope.
    #[test]
    fn band_pass_heard_shapes_share_the_bell_region() {
        let want = solo_region(&band(Shape::Bell, s(12.0), 2500.0, 0.0, 2.0));
        for shape in [
            Shape::Notch,
            Shape::BandPass,
            Shape::TiltShelf,
            Shape::FlatTilt,
            Shape::AllPass,
        ] {
            let got = solo_region(&band(shape, s(24.0), 2500.0, -6.0, 2.0));
            assert_eq!(got, want, "{shape:?}");
        }
    }

    /// As the processor (`EqProcessor::solo_listen`): a 0 dB/oct cut's listen filter has no
    /// sections, so it is no solo and has no region. A fractional slope designs and is heard, so
    /// it has one: a Low Cut 30.5 dB/oct at 1 kHz listens through High Cut 30.5, half power at
    /// f0 (the in-between cut keeps −3.01 dB there at Q 1), no low edge.
    #[test]
    fn unheard_listen_filters_have_no_region() {
        for shape in [Shape::LowCut, Shape::HighCut] {
            let b = band(shape, s(0.0), 1000.0, 0.0, 1.0);
            assert_eq!(solo_region(&b), None, "{shape:?}");
        }
        let frac = solo_region(&band(Shape::LowCut, s(30.5), 1000.0, 0.0, 1.0))
            .expect("a fractional cut is heard, so it has a region");
        near(frac.high_hz, 1000.0, "Low Cut 30.5 high");
        assert_eq!(frac.low_hz, None);
        // A Brickwall cut listens through the opposite brickwall: its half-power edge lies
        // 0.022854 octave past f0 (the table's response, f0 the passband edge), 304.790 Hz.
        let brick = band(Shape::LowCut, Slope::Brickwall, 300.0, 0.0, 1.0);
        let r = solo_region(&brick).expect("Brickwall listens through the opposite brickwall");
        near(r.high_hz, 304.790_198, "Brickwall high");
        assert_eq!(r.low_hz, None);
    }

    /// Every shape at every fixed slope, at the frequency and Q limits, returns without panicking:
    /// edges finite and within the search bounds, low below high, open exactly on the side the
    /// shape's listen filter has none. An edge beyond a bound is reported at it: a Low Cut at 10 Hz
    /// Q 0.025 12 dB/oct is heard through a High Cut of stage Q 0.025 / √2, half power near
    /// 0.18 Hz, so its high edge is reported at 1 Hz.
    #[test]
    fn every_shape_at_the_limits() {
        let mut cases = 0;
        for shape in Shape::ALL {
            for &slope in shape.fixed_slopes() {
                for freq_hz in [10.0, 30_000.0] {
                    for q in [0.025, 40.0] {
                        for gain_db in [-30.0, 0.0, 30.0] {
                            let b = band(shape, slope, freq_hz, gain_db, q);
                            let Some(r) = solo_region(&b) else {
                                assert!(
                                    matches!(shape, Shape::LowCut | Shape::HighCut),
                                    "{b:?}: only a cut can be unheard"
                                );
                                assert_eq!(slope, s(0.0), "{b:?}");
                                continue;
                            };
                            let open = match shape {
                                Shape::LowCut | Shape::LowShelf => (true, false),
                                Shape::HighCut | Shape::HighShelf => (false, true),
                                _ => (false, false),
                            };
                            assert_eq!((r.low_hz.is_none(), r.high_hz.is_none()), open, "{b:?}");
                            for f in r.low_hz.into_iter().chain(r.high_hz) {
                                let ok = (SEARCH_LO_HZ..=SEARCH_HI_HZ).contains(&f);
                                assert!(ok, "{b:?}: edge {f}");
                            }
                            if let (Some(lo), Some(hi)) = (r.low_hz, r.high_hz) {
                                assert!(lo < hi, "{b:?}: {lo} {hi}");
                            }
                            cases += 1;
                        }
                    }
                }
            }
        }
        assert!(cases > 400, "{cases} cases");
        let lc = band(Shape::LowCut, s(12.0), 10.0, 0.0, 0.025);
        assert_eq!(solo_region(&lc).and_then(|r| r.high_hz), Some(SEARCH_LO_HZ));
    }
}
