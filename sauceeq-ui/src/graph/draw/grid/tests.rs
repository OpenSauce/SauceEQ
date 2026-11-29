//! Expected values are measured contrasts and rows (an empty display at range 12 unless
//! noted), never
//! derived from the constant under test. Contrast = luma of the line pixel minus luma of the
//! background of the same row.4 require ±1 L.

use super::*;

#[test]
fn background_and_strips_fit_the_gradient_stop_limit() {
    let rows: Vec<f64> = theme::DISPLAY_BG_STOPS
        .iter()
        .map(|&(f, _)| f64::from(f) * 712.0)
        .collect();
    for knots in [rows, v_knots(712.0), h_knots(1187.0)] {
        let runs: Vec<&[f64]> = chunks(&knots).collect();
        assert!(
            runs.iter().all(|r| (2..=MAX_STOPS).contains(&r.len())),
            "{runs:?}"
        );
        assert_eq!(runs[0][0], knots[0]);
        assert_eq!(
            *runs.last().unwrap().last().unwrap(),
            *knots.last().unwrap()
        );
        for pair in runs.windows(2) {
            assert_eq!(
                pair[0].last(),
                pair[1].first(),
                "runs share their end knots"
            );
        }
    }
    // The fade leaves rows 20–686 and columns 0–1160 visible (measured: 0 at y ≈ 20 and
    // y 688, at x ≈ 0 and x 1160).
    let v = v_knots(712.0);
    assert_eq!((v[0], v[v.len() - 1]), (20.0, 686.0));
    let h = h_knots(1187.0);
    assert_eq!((h[0], h[h.len() - 1]), (0.0, 1160.0));
}

/// The scale rule's placement leaves scales 1 and 2 as they were: a line keeps its own logical pixel
/// and width.
#[test]
fn device_strip_is_the_identity_at_whole_scales() {
    for p in [0.0, 16.0, 300.0, 1186.0] {
        for s in [1.0, 2.0] {
            assert_eq!(device_strip(p, 1.0, s), (p, 1.0), "{p} at {s}");
            assert_eq!(device_strip(p, 2.0, s), (p, 2.0), "{p} at {s}");
        }
    }
    // A scale that is not one (a `Default`-built display's 0) draws as 1.
    assert_eq!(
        (usable(0.0), usable(f32::NAN), usable(1.25)),
        (1.0, 1.0, 1.25)
    );
}
