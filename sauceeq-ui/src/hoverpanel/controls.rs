//! The drawers' controls as data: which controls there are, where each one's press area lies
//! ([`super::constants`]), when each acts, and the [`Input`] the layer
//! publishes for them (`Message::Drawer`; the layer's routing rules are in [`super::layer`]).
//!
//! **When each control acts** ([`Acts`]; the review's C6, one rule per control, pinned by
//! `smoke_tests/panel_routing.rs` `every_control_has_its_rule`):
//! - Pre, Post, Phase invert, Auto Gain, Meter: on a **click** — a left press and its release on
//!   the same control (`Input::Release`'s `on`), as the band panel's buttons and the bar's items.
//! - Freeze: on its **press** (H-PANELS 8: on while down; the release decides latched or
//!   momentary).
//! - The output knob and Depth: on **press and drag** (their moves until the release).
//! - The output gain's and Depth's numbers: on the **press**; the second press of a double-click
//!   opens the number's typed field (`entry::output`). Each takes presses only where the layout
//!   places its field.
//! - The four setting values: their list opens on the **press**, as the display range's
//!   drop-down does (`menus::range`). INFERRED: H-PANELS does not say.
//!
//! **A window leave** (C1): a held press on the knob or on Depth goes on through it (its moves,
//! positions outside the window included, and its release still go to the drawer — as a band
//! knob's turn and the bar's gain drag, X11's implicit grab); a held press on any other control
//! is cancelled by it (`Input::Cancel`, as ⏻'s `PanelCancel`).
//!
//! Only the product's drawers have controls: on the reference layout (test equipment, removed
//! at the release scrub) a drawer holds none, and a press on it is captured and inert.

use std::time::Instant;

use iced::{Point, Rectangle, Size, keyboard, mouse};

use super::Which;
use super::constants as k;
use super::layer::panel_rect;
use crate::regions::{PanelPlace, Regions};

/// One of the four analyzer setting rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Setting {
    Range,
    Resolution,
    Speed,
    Tilt,
}

/// A control in a drawer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Control {
    /// The analyzer's pre-EQ source toggle.
    Pre,
    /// The analyzer's post-EQ source toggle.
    Post,
    /// The analyzer's Freeze.
    Freeze,
    /// A setting row's value (it opens that setting's list).
    Setting(Setting),
    /// The output gain knob.
    OutputKnob,
    /// The Depth slider (the band-gain factor).
    Depth,
    /// The phase invert toggle.
    PhaseInvert,
    /// The Auto Gain toggle.
    AutoGain,
    /// The metering toggle.
    Meter,
    /// The output gain's number (the knob's value line): a double-click opens its typed field
    ///. Its press area is the field's place on the layout (`Regions::output_fields`).
    GainValue,
    /// Depth's number: a double-click opens its typed field; its press area as
    /// [`Control::GainValue`]'s.
    DepthValue,
}

/// When a control acts (module text).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acts {
    /// On a left press and its release on the same control.
    OnClick,
    /// On the left press.
    OnPress,
    /// On the left press and each move until the release.
    OnDrag,
}

/// What the layer publishes for a drawer's control (`Message::Drawer`). Positions are the
/// layer's, which fills the window. Only a left press on a control publishes (C5): a right,
/// middle or other press on a drawer is captured and does nothing, so no input names a button.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    /// A left press on `control`, at `at`, the pointer at `pos`, with the modifiers held. `lost`:
    /// a control whose press was still held, its release lost — the app cancels that press
    /// before this one acts (C2).
    Press {
        control: Control,
        lost: Option<Control>,
        at: Instant,
        pos: Point,
        mods: keyboard::Modifiers,
    },
    /// The pointer moved while `control`'s press is held, wherever it is (outside the window
    /// too).
    Move {
        control: Control,
        pos: Point,
        mods: keyboard::Modifiers,
    },
    /// `control`'s press ended at `at`, wherever it is and also after its drawer closed; `on` is
    /// the control under the release (a click when it is `control`), `pos` the pointer (`None`
    /// out of the window).
    Release {
        control: Control,
        on: Option<Control>,
        at: Instant,
        pos: Option<Point>,
    },
    /// `control`'s held press ended without its release: the pointer left the window (a
    /// control that does not keep its press through a leave, module text), or a new left press
    /// came while it was held (C2). Its change is taken back, or its gesture ended.
    Cancel { control: Control },
    /// A wheel turn on `control` (the knob or Depth), with the modifiers held.
    Wheel {
        control: Control,
        delta: mouse::ScrollDelta,
        mods: keyboard::Modifiers,
    },
}

impl Input {
    /// The control the input is for (a press's own control, not the lost one).
    #[must_use]
    pub fn control(&self) -> Control {
        match *self {
            Self::Press { control, .. }
            | Self::Move { control, .. }
            | Self::Release { control, .. }
            | Self::Cancel { control }
            | Self::Wheel { control, .. } => control,
        }
    }
}

impl Control {
    /// The analyzer drawer's controls.
    pub const ANALYZER: [Control; 7] = [
        Control::Pre,
        Control::Post,
        Control::Freeze,
        Control::Setting(Setting::Range),
        Control::Setting(Setting::Resolution),
        Control::Setting(Setting::Speed),
        Control::Setting(Setting::Tilt),
    ];

    /// The output drawer's controls.
    pub const OUTPUT: [Control; 5] = [
        Control::OutputKnob,
        Control::Depth,
        Control::PhaseInvert,
        Control::AutoGain,
        Control::Meter,
    ];

    /// The output drawer's numbers: each takes a press where the layout places its typed field
    /// (none where it gives none). Not wells: [`Control::OUTPUT`] lists the wells.
    pub const OUTPUT_VALUES: [Control; 2] = [Control::GainValue, Control::DepthValue];

    /// The drawer the control is in.
    #[must_use]
    pub fn drawer(self) -> Which {
        match self {
            Self::Pre | Self::Post | Self::Freeze | Self::Setting(_) => Which::Analyzer,
            _ => Which::Output,
        }
    }

    /// When it acts (module text).
    #[must_use]
    pub fn acts(self) -> Acts {
        match self {
            Self::Freeze | Self::Setting(_) | Self::GainValue | Self::DepthValue => Acts::OnPress,
            Self::OutputKnob | Self::Depth => Acts::OnDrag,
            Self::Pre | Self::Post | Self::PhaseInvert | Self::AutoGain | Self::Meter => {
                Acts::OnClick
            }
        }
    }

    /// Whether its held press goes on through a window leave (C1; module text).
    #[must_use]
    pub fn keeps_through_leave(self) -> bool {
        self.acts() == Acts::OnDrag
    }

    /// Whether a wheel turn on it publishes (`Input::Wheel`): the knob and Depth, as the band
    /// knobs take the wheel (INFERRED). A wheel turn anywhere else on a drawer is inert.
    #[must_use]
    pub fn takes_wheel(self) -> bool {
        self.acts() == Acts::OnDrag
    }

    /// Its press area inside its drawer, origin the drawer's top-left. A number
    /// ([`Control::OUTPUT_VALUES`]) has none of its own: its area is the layout's
    /// ([`Control::rect`]), an empty rectangle here.
    #[must_use]
    pub fn area(self) -> Rectangle {
        let (x, y, w, h) = match self {
            Self::Pre => k::PRE_AREA,
            Self::Post => k::POST_AREA,
            Self::Freeze => k::FREEZE_AREA,
            Self::Setting(s) => {
                let (x, w, h) = k::SETTING_VALUE;
                (x, k::SETTING_ROWS[s as usize], w, h)
            }
            Self::OutputKnob => k::KNOB_AREA,
            Self::Depth => k::DEPTH_AREA,
            Self::PhaseInvert => k::PHASE_INVERT_AREA,
            Self::AutoGain => k::AUTO_GAIN_AREA,
            Self::Meter => k::METER_AREA,
            Self::GainValue | Self::DepthValue => (0.0, 0.0, 0.0, 0.0),
        };
        Rectangle::new(Point::new(x, y), Size::new(w, h))
    }

    /// Its press area in `window` on `regions`: its drawer's rect ([`panel_rect`]) moved by
    /// [`Control::area`], a number's by its field's place (`Regions::output_fields`). `None` on
    /// a layout without drawers (module text), and for a number the layout gives no field.
    #[must_use]
    pub fn rect(self, regions: &Regions, window: Size) -> Option<Rectangle> {
        if !matches!(regions.panels, PanelPlace::Drawers { .. }) {
            return None;
        }
        let drawer = panel_rect(self.drawer(), regions, window);
        let area = match self {
            Self::GainValue => regions.output_fields.drawer_gain?,
            Self::DepthValue => regions.output_fields.drawer_depth?,
            _ => self.area(),
        };
        Some(Rectangle::new(
            Point::new(drawer.x + area.x, drawer.y + area.y),
            area.size(),
        ))
    }
}

/// The control of drawer `which` whose press area holds `p` (window coordinates), if any.
#[must_use]
pub fn control_at(which: Which, regions: &Regions, window: Size, p: Point) -> Option<Control> {
    let controls: &[Control] = match which {
        Which::Analyzer => &Control::ANALYZER,
        Which::Output => &Control::OUTPUT,
    };
    let values: &[Control] = match which {
        Which::Analyzer => &[],
        Which::Output => &Control::OUTPUT_VALUES,
    };
    (controls.iter().chain(values))
        .copied()
        .find(|c| c.rect(regions, window).is_some_and(|r| r.contains(p)))
}
