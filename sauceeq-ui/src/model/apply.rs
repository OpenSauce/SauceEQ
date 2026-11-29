//! Replaying changes through the backend: used by undo/redo and paste
//! so the host sees one bracketed gesture over the changed parameters and nothing for unchanged
//! ones.

use crate::backend::{EqSnapshot, ParamBackend, ParamId, ParamValue};

/// Moves the host from `from` to `to`: computes the differing parameters
/// ([`EqSnapshot::diff`], fixed [`ParamId::all`] order) and sends them with
/// [`apply_changes_through`]. Emits nothing when the snapshots are equal.
pub fn apply_snapshot_through(backend: &dyn ParamBackend, from: &EqSnapshot, to: &EqSnapshot) {
    let changes: Vec<(ParamId, ParamValue)> =
        from.diff(to).into_iter().map(|p| (p, to.get(p))).collect();
    apply_changes_through(backend, &changes);
}

/// Sends `changes` as one gesture: `begin_edit` for every parameter, then `set` for each, then
/// `end_edit` for each. Emits
/// nothing for an empty list.
pub fn apply_changes_through(backend: &dyn ParamBackend, changes: &[(ParamId, ParamValue)]) {
    for &(p, _) in changes {
        backend.begin_edit(p);
    }
    for &(p, v) in changes {
        backend.set(p, v);
    }
    for &(p, _) in changes {
        backend.end_edit(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{AnalyzerParam, BandParam, Call, MockBackend, OutputParam};
    use sauceeq_dsp::band::{BandId, Shape, Slope};

    fn b(i: u8) -> BandId {
        BandId::new(i).expect("id")
    }

    #[test]
    fn emits_exactly_the_changed_params_each_bracketed() {
        let from = EqSnapshot::default();
        let mut to = from.clone();
        to.band_mut(b(4)).used = true;
        to.band_mut(b(4)).params.enabled = true;
        to.band_mut(b(4)).params.shape = Shape::LowCut;
        to.band_mut(b(4)).params.slope = Slope::DbPerOct(24.0);
        to.output.gain_db = f64::NEG_INFINITY;
        to.analyzer.freeze = true;

        let m = MockBackend::new(from.clone());
        apply_snapshot_through(&m, &from, &to);

        let expected_ids = [
            ParamId::Band(b(4), BandParam::Used),
            ParamId::Band(b(4), BandParam::Enabled),
            ParamId::Band(b(4), BandParam::Shape),
            ParamId::Band(b(4), BandParam::Slope),
            ParamId::Output(OutputParam::Gain),
            ParamId::Analyzer(AnalyzerParam::Freeze),
        ];
        let calls = m.calls();
        let sets: Vec<ParamId> = calls
            .iter()
            .filter_map(|c| match c {
                Call::Set(p, _) => Some(*p),
                _ => None,
            })
            .collect();
        assert_eq!(sets, expected_ids);
        assert_eq!(calls.len(), 3 * expected_ids.len());
        // ARCHITECTURE §6: begin all → set all → end all, as one gesture.
        let n = expected_ids.len();
        let begins: Vec<Call> = expected_ids.iter().map(|&p| Call::Begin(p)).collect();
        let ends: Vec<Call> = expected_ids.iter().map(|&p| Call::End(p)).collect();
        assert_eq!(&calls[..n], begins.as_slice(), "all Begins first");
        assert!(
            calls[n..2 * n].iter().all(|c| matches!(c, Call::Set(..))),
            "then all Sets"
        );
        assert_eq!(&calls[2 * n..], ends.as_slice(), "then all Ends");
        assert!(calls.contains(&Call::Set(
            ParamId::Band(b(4), BandParam::Shape),
            ParamValue::Shape(Shape::LowCut)
        )));
        assert!(calls.contains(&Call::Set(
            ParamId::Output(OutputParam::Gain),
            ParamValue::Float(f64::NEG_INFINITY)
        )));
        m.assert_bracketed();
        assert_eq!(m.read_all(), to, "the mock ends at the target snapshot");
    }

    #[test]
    fn equal_snapshots_emit_nothing() {
        let s = EqSnapshot::default();
        let m = MockBackend::new(s.clone());
        apply_snapshot_through(&m, &s, &s.clone());
        assert!(m.calls().is_empty());
    }

    // Undo / Redo send exactly the listed parameters, begin all → set all → end all.
    #[test]
    fn apply_changes_through_brackets_exactly_the_list() {
        let m = MockBackend::default();
        let g = ParamId::Band(b(0), BandParam::Gain);
        let out = ParamId::Output(OutputParam::Gain);
        let (minus3, six) = (ParamValue::Float(-3.0), ParamValue::Float(6.0));
        apply_changes_through(&m, &[(g, six), (out, minus3)]);
        let expected = [
            Call::Begin(g),
            Call::Begin(out),
            Call::Set(g, six),
            Call::Set(out, minus3),
            Call::End(g),
            Call::End(out),
        ];
        assert_eq!(m.calls(), expected);
        m.clear_calls();
        apply_changes_through(&m, &[]);
        assert!(m.calls().is_empty());
    }
}
