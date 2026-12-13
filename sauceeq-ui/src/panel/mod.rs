//! The floating band panel: the
//! shaped body under the selection with the FREQ, GAIN and Q knobs.
//!
//! - [`placement`]: where the panel and the knobs sit; pure, tested on the measured table.
//! - [`gesture`]: knob turns as host gestures, with the multi-drag group rules.
//! - [`widget`]: the iced widget (body, ring, labels, markers, knobs, buttons, dimming, events).
//! - [`buttons`], [`icons`], [`constants`]: the buttons: geometry, hit test,
//!   clicks; their icons; their levels.
//! - [`dynamics`]: the section the block widens by while the shown band is dynamic.
//!
//! Shown while the selection is non-empty. `SauceApp::view` stacks it between the display and
//! the bars, always (hidden, it draws and captures nothing), so the tree keeps its shape. Typed
//! entry is `crate::entry`. The shape and slope menus are `crate::menus`; the panel draws
//! the open menu's control pressed / brightened ([`Model::menu`]).

pub mod buttons;
pub mod constants;
pub mod dynamics;
pub mod fade;
pub mod gesture;
pub mod icons;
pub mod placement;
pub mod widget;

#[cfg(test)]
pub(crate) mod band_controls_product_tests;
#[cfg(all(test, feature = "render"))]
pub(crate) mod fade_ink_tests;
#[cfg(test)]
pub(crate) mod tests;

use iced::Color;
use sauceeq_dsp::band::{BandId, BandParams, Shape, Slope};

use crate::app::Message;
use crate::backend::DisplayRange;
use crate::graph::layout::FreqView;
use crate::menus::MenuKind;
use crate::model::EqState;
use crate::theme;

pub use buttons::PanelButton;
pub use gesture::{Gesture, close_if_hidden, handle, shown_band};
pub use widget::Panel;

/// The panel's three knobs, left to right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KnobId {
    /// FREQ: arc from the minimum.
    Freq,
    /// GAIN, in the hump: arc from 0 dB.
    Gain,
    /// Q: arc from Q 1.
    Q,
}

impl KnobId {
    /// Left to right.
    pub const ALL: [KnobId; 3] = [KnobId::Freq, KnobId::Gain, KnobId::Q];

    /// Label text.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Freq => "Freq",
            Self::Gain => "Gain",
            Self::Q => "Q",
        }
    }
}

/// What the panel shows dimmed for the band it shows: knobs, slope text,
/// gear, and the whole bypassed look.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Dims {
    /// GAIN knob, ring and label.
    pub gain: bool,
    /// Q knob, label and "1" marker.
    pub q: bool,
    /// The slope text.
    pub slope: bool,
    /// The Gain-Q gear.
    pub gear: bool,
    /// The band is bypassed: red ⏻ face, dimmed texts, icons, arcs and labels.
    pub bypassed: bool,
}

impl Dims {
    /// The dims for a band with `p`: the single rule.
    // VERIFIED: GAIN dimmed for Low/High Cut, Notch,
    // Band Pass, All Pass (`!has_gain`). Q dimmed at 0 and 6 dB/oct and Brickwall
    // and for Even Tilt, all VERIFIED. Measured: Even Tilt dims the
    // slope text; the gear is lit for Bell only (INFERRED from 8 Bell / 53 other panels).
    // A bypassed band's panel dims.
    #[must_use]
    pub fn of(p: &BandParams) -> Self {
        let slope = p.slope.quantised();
        let q = p.shape == Shape::FlatTilt
            || !p.slope.q_adjustable(p.shape)
            || slope == Slope::DbPerOct(0.0)
            || slope == Slope::Brickwall;
        Self {
            gain: !p.shape.has_gain(),
            q,
            slope: p.shape == Shape::FlatTilt,
            gear: p.shape != Shape::Bell,
            bypassed: !p.enabled,
        }
    }
}

/// What the panel shows; `None` with nothing selected.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Model {
    /// Geometric mean of the selected bands' frequencies: its x on the log axis is the mean of
    /// their node x.
    pub mean_hz: f64,
    /// The drawn display range (the `graph::layout` the x comes from; `EqState::drawn_range`).
    pub range: DisplayRange,
    /// The frequency view the display shows (`EqState::view`): the panel is centred on the
    /// selection's column as drawn in it.
    pub view: FreqView,
    /// The band the knobs show ([`shown_band`]) and its values.
    pub band: BandId,
    /// See [`Model::band`].
    pub shown: BandParams,
    /// More than one used band is selected: the nav reads "#".
    pub multi: bool,
    /// Arc, hump border and tint colour.
    pub accent: Color,
    /// Dimmed knobs.
    pub dims: Dims,
    /// GAIN takes no input ([`gesture::gain_locked`]).
    pub gain_locked: bool,
    /// Q takes no input ([`gesture::q_locked`]).
    pub q_locked: bool,
    /// The open menu: its control draws pressed (shape button) or brightened (slope
    /// text).
    pub menu: Option<MenuKind>,
    /// Proportional Q is on ([`EqState::gain_q`]): the link well draws engaged.
    pub gain_q: bool,
    /// The shown band's dynamics settings: the Dynamic switch and, while it is on, the
    /// section ([`dynamics`]).
    pub dynamics: crate::backend::params::BandDynamics,
    /// The shown band's switch before a press that holds the block
    /// ([`crate::model::state::BlockHold`]), while the switch is still the other way: the block
    /// is 441 wide, placed as at that width ([`dynamics::place_width`]).
    pub held_was_on: Option<bool>,
}

impl Model {
    /// The model of `eq`: shown iff a used band is selected.
    #[must_use]
    pub fn of(eq: &EqState) -> Option<Self> {
        Self::kept(eq, &fade::Kept::of(eq)?)
    }

    /// The model of `kept` (a shown band and its band set) read from `eq` now: the selection's
    /// ([`Model::of`]) or a leaving block's (`fade`); `None` once a band of it is gone.
    #[must_use]
    pub fn kept(eq: &EqState, kept: &fade::Kept) -> Option<Self> {
        if !kept.exists(eq) {
            return None;
        }
        let band = kept.band();
        let logs: Vec<f64> = kept
            .bands()
            .map(|b| eq.snapshot.band(b).params.freq_hz.log10())
            .collect();
        let shown = eq.snapshot.band(band).params;
        // The knobs' locks: the shown band's when it is the only band (`gesture::gain_locked`).
        let lone = (logs.len() == 1).then_some(shown);
        // VERIFIED: the band colour for one band, the overall-curve
        // colour for several.
        let single = (logs.len() == 1).then(|| theme::palette().band_colour(band.index()));
        Some(Self {
            mean_hz: 10f64.powf(logs.iter().sum::<f64>() / logs.len() as f64),
            range: eq.drawn_range(),
            view: eq.view,
            band,
            shown,
            multi: logs.len() > 1,
            accent: theme::palette().panel_accent(single),
            dims: Dims::of(&shown),
            gain_locked: lone.is_some_and(|p| !p.shape.has_gain()),
            q_locked: lone.is_some_and(|p| Dims::of(&p).q),
            menu: None,
            gain_q: eq.gain_q,
            dynamics: eq.snapshot.dynamics[band.index()],
            held_was_on: (eq.block_hold)
                .filter(|h| h.band == band && eq.snapshot.dynamics[band.index()].on != h.was_on)
                .map(|h| h.was_on),
        })
    }

    /// Whether `knob` takes no input.
    #[must_use]
    pub fn locked(&self, knob: KnobId) -> bool {
        match knob {
            KnobId::Freq => false,
            KnobId::Gain => self.gain_locked,
            KnobId::Q => self.q_locked,
        }
    }
}

/// The panel layer for `eq` on `regions` with `menu` open, filling the window.
#[must_use]
pub fn view(
    eq: &EqState,
    regions: &'static crate::regions::Regions,
    menu: Option<MenuKind>,
) -> iced::Element<'static, Message> {
    Panel::new(Model::of(eq).map(|m| Model { menu, ..m }), regions).into()
}
