//! Scene `knob-states`: the knob widget's idle, hovered and
//! below-default states, laid out the way the manual's band controls image
//! places Freq, Gain and Q (the labels are [`KnobId::label`]'s).
//!
//! - Freq at 1 kHz, idle, arc from the minimum;
//! - Gain at +6 dB in band 1's colours, hovered (the scene cursor sits on its
//!   centre: the disc takes band 1's pop at `--op-well-hover`),
//!   arc from the 0 dB default with its default dot;
//! - Q at 0.5, idle, arc counter-clockwise from the Q 1 default with its
//!   default dot.
//!
//! Sizes at the reference window: base diameter
//! [`REFERENCE_BASE_DIAMETER`], Gain 1.16×; Freq and Q centres 178/110 base
//! diameters either side of Gain, 6/110 lower (the image's centres (299,223),
//! (477,217), (655,223) at Freq = 110 px).
//!
//! The element is [`widgets_demo`]; the scene hosts it as its demo element
//! instead of `SauceApp::view` (the knob is not in the app until the band
//! panel).

use iced::widget::{Space, container, row};
use iced::{Element, Length, Padding, Point, Size};
use sauceeq_dsp::units::{format, freq, gain, q};

use super::{Scene, SceneState};
use crate::knob::widget::REFERENCE_BASE_DIAMETER;
use crate::knob::{ArcOrigin, Knob, KnobGeometry, KnobOutput, KnobSize};
use crate::panel::KnobId;
use crate::theme;

/// Scene id (directory under `sauceeq-ui/scenes/`).
pub const ID: &str = "knob-states";

/// Logical window: the measured band panel's width (462 px at 1200 × 720)
/// and enough height for the GAIN knob with marker and label.
pub const SIZE: Size = Size::new(462.0, 150.0);

/// FREQ/Q centre distance from the GAIN centre, in base diameters (178 / 110).
const SIDE_OFFSET_D: f32 = 178.0 / 110.0;
/// FREQ/Q centres sit this many base diameters below GAIN's (6 / 110).
const SIDE_DROP_D: f32 = 6.0 / 110.0;

/// Knob centres (FREQ, GAIN, Q) in window coordinates, each on a pixel corner (whole numbers),
/// where the knob's 6 px arcs are crisp.
#[must_use]
pub fn centres() -> [Point; 3] {
    let d = REFERENCE_BASE_DIAMETER;
    let gain = Point::new(SIZE.width / 2.0, SIZE.height / 2.0 - 4.0);
    let side_y = (gain.y + SIDE_DROP_D * d).round();
    let side_dx = (SIDE_OFFSET_D * d).round();
    [
        Point::new(gain.x - side_dx, side_y),
        gain,
        Point::new(gain.x + side_dx, side_y),
    ]
}

/// The scene definition. The cursor is on the GAIN knob's centre.
#[must_use]
pub fn knob_states() -> Scene {
    Scene {
        id: ID,
        size: SIZE,
        scale: 1.0,
        state: SceneState {
            cursor: Some(centres()[1]),
            ..SceneState::default()
        },
        demo: Some(super::Demo::KnobStates),
        regions: &crate::regions::Regions::PRODUCT,
    }
}

/// Wraps `knob` so its centre lands at `centre_y`, given its geometry.
fn placed<'a>(
    knob: Knob<'a, KnobOutput>,
    geometry: &KnobGeometry,
    centre_y: f32,
) -> Element<'a, KnobOutput> {
    container(knob)
        .padding(Padding::default().top(centre_y - geometry.centre.y))
        .into()
}

/// The three knobs of the scene on the panel background. Outputs are
/// reported as [`KnobOutput`]; a static scene ignores them.
#[must_use]
pub fn widgets_demo() -> Element<'static, KnobOutput> {
    let base = REFERENCE_BASE_DIAMETER;
    let [c_freq, c_gain, c_q] = centres();
    let g_side = KnobGeometry::new(KnobSize::Normal, base);
    let g_gain = KnobGeometry::new(KnobSize::Gain, base);

    let freq_knob = Knob::new(KnobId::Freq.label(), freq::hz_to_normalized(1_000.0), |o| o)
        .size(KnobSize::Normal, base)
        .arc_origin(ArcOrigin::Min)
        .format(|v| format::format_frequency(freq::normalized_to_hz(v)));
    let gain_knob = Knob::new(KnobId::Gain.label(), gain::db_to_normalized(6.0), |o| o)
        .size(KnobSize::Gain, base)
        .arc_origin(ArcOrigin::Default(gain::db_to_normalized(0.0)))
        .accent(theme::palette().band_colour(0))
        .format(|v| format::format_gain(gain::normalized_to_db(v)));
    let q_knob = Knob::new(KnobId::Q.label(), q::q_to_normalized(0.5), |o| o)
        .size(KnobSize::Normal, base)
        .arc_origin(ArcOrigin::Default(q::q_to_normalized(q::Q_DEFAULT)))
        .format(|v| format::format_q(q::normalized_to_q(v)));

    let left = c_freq.x - g_side.centre.x;
    let gap_side_gain = (c_gain.x - g_gain.centre.x) - (c_freq.x + g_side.centre.x);
    let gap_gain_side = (c_q.x - g_side.centre.x) - (c_gain.x + g_gain.centre.x);

    let knobs = row![
        Space::new().width(Length::Fixed(left)),
        placed(freq_knob, &g_side, c_freq.y),
        Space::new().width(Length::Fixed(gap_side_gain)),
        placed(gain_knob, &g_gain, c_gain.y),
        Space::new().width(Length::Fixed(gap_gain_side)),
        placed(q_knob, &g_side, c_q.y),
    ];

    container(knobs)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(theme::palette().panel_bg.into()),
            ..container::Style::default()
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freq_and_q_symmetric_about_gain() {
        let [f, g, q] = centres();
        assert!(((g.x - f.x) - (q.x - g.x)).abs() < 1e-4);
        assert_eq!(f.y, q.y);
        assert!(f.y > g.y);
    }

    #[test]
    fn knobs_fit_the_window() {
        let base = REFERENCE_BASE_DIAMETER;
        let [f, g, q] = centres();
        for (c, size) in [
            (f, KnobSize::Normal),
            (g, KnobSize::Gain),
            (q, KnobSize::Normal),
        ] {
            let geo = KnobGeometry::new(size, base);
            let top = c.y - geo.centre.y;
            let left = c.x - geo.centre.x;
            assert!(top >= 0.0, "{size:?} top {top}");
            assert!(left >= 0.0, "{size:?} left {left}");
            assert!(top + geo.size.height <= SIZE.height, "{size:?} bottom");
            assert!(left + geo.size.width <= SIZE.width, "{size:?} right");
        }
    }

    #[test]
    fn registered_with_demo() {
        let s = super::super::by_id(ID).expect("registered");
        assert_eq!(s.demo, Some(super::super::Demo::KnobStates));
        assert_eq!(s, knob_states());
    }

    #[test]
    fn knob_scene_cursor_is_on_gain() {
        let scene = knob_states();
        let geo = KnobGeometry::new(KnobSize::Gain, REFERENCE_BASE_DIAMETER);
        let cursor = scene.state.cursor.expect("cursor");
        let g = centres()[1];
        assert!(cursor.distance(g) < geo.radius);
    }
}
