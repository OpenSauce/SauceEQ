//! The editor's close through iced (issue #18): a real dot drag held on the product rig, then
//! the app dropped as the window's close drops it — the mock sees the drag's ends.

use sauceeq_dsp::band::{BandParams, Shape};

use super::Rig;
use crate::backend::{BandParam, BandSlot, Call, EqSnapshot, ParamId};

// Band 1 a Bell at 1 kHz, +6 dB: its dot pressed where it is drawn and dragged 40 px right and
// 30 px up with the button held, then the app dropped. Its Freq and Gain each get one End, after
// their last Set, and the call list is bracketed.
#[test]
fn dropping_the_app_ends_a_held_dot_drag() {
    let mut s = EqSnapshot::default();
    s.bands[0] = BandSlot {
        used: true,
        params: BandParams {
            freq_hz: 1000.0,
            gain_db: 6.0,
            q: 1.0,
            ..BandParams::default_for(Shape::Bell)
        },
        solo: false,
    };
    let mut rig = Rig::product_with(s);
    let (x, y) = rig.centre(&rig.only());
    let (x, y) = (x as f32, y as f32);
    rig.move_to(x, y);
    rig.press();
    for (dx, dy) in [(10.0, -8.0), (25.0, -18.0), (40.0, -30.0)] {
        rig.move_to(x + dx, y + dy);
    }
    let b = rig.app.state().used_bands()[0];
    let (freq, gain) = (
        ParamId::Band(b, BandParam::Freq),
        ParamId::Band(b, BandParam::Gain),
    );
    let held = rig.mock.calls();
    for p in [freq, gain] {
        assert!(held.contains(&Call::Begin(p)), "{p:?} begun: {held:?}");
        assert!(!held.contains(&Call::End(p)), "{p:?} still held");
    }
    let Rig { app, mock, .. } = rig;
    drop(app);
    let calls = mock.calls();
    for p in [freq, gain] {
        let ends = calls.iter().filter(|c| **c == Call::End(p)).count();
        assert_eq!(ends, 1, "{p:?}: one End: {calls:?}");
        let last_set = calls
            .iter()
            .rposition(|c| matches!(c, Call::Set(q, _) if *q == p));
        let end = calls.iter().position(|c| *c == Call::End(p));
        assert!(
            last_set.is_some() && end > last_set,
            "{p:?}: End after its last Set"
        );
    }
    assert_eq!(calls.len(), held.len() + 2, "the two Ends alone: {calls:?}");
    mock.assert_bracketed();
}
