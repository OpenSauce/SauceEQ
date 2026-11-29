//! The knob's gesture logic as a pure state machine:
//! no iced types, no clock, no I/O. The widget
//! ([`super::widget`]) translates iced events into [`KnobEvent`]s, calls
//! [`handle`], and turns the returned [`KnobAction`]s into messages.
//!
//! Gestures:
//! - vertical drag, speed-sensitive, Shift = fine;
//! - mouse wheel, Shift = fine;
//! - Ctrl+click (Cmd+click on macOS) resets to the default;
//! - double-click requests typed entry;
//! - hover lights the knob and requests the name/value readout.
//!
//! Every rate comes from [`KnobConstants`]; this file has no numeric literal
//! of its own outside the tests.
//!
//! Host gestures: a drag is one gesture,
//! `BeginEdit` (sent lazily with the first value change, so a click that does
//! not move sends nothing) … `Set` … `EndEdit` (on release). A wheel notch is
//! one gesture: `BeginEdit, Set, EndEdit`. A notch or move that leaves the
//! clamped value unchanged sends nothing.

use super::constants::{KnobConstants, NORMALISED_MAX, NORMALISED_MIN};

/// Keyboard modifiers relevant to a knob, already mapped to their role.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// Fine adjust (Shift on every platform).
    pub shift: bool,
    /// Reset modifier: Ctrl on Windows/Linux, Cmd on macOS.
    pub command: bool,
}

impl Modifiers {
    /// No modifier held.
    pub const NONE: Self = Self {
        shift: false,
        command: false,
    };
    /// Shift only.
    pub const SHIFT: Self = Self {
        shift: true,
        command: false,
    };
    /// Ctrl (Cmd on macOS) only.
    pub const COMMAND: Self = Self {
        shift: false,
        command: true,
    };
}

/// Input to the knob state machine. Positions are logical pixels in any
/// fixed vertical frame (only differences are used).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KnobEvent {
    /// The cursor entered the knob's hit area.
    Enter,
    /// The cursor left the knob's hit area.
    Leave,
    /// Left button pressed over the knob. `clicks` is 1 for a single press,
    /// 2 or more for a double-click (see [`ClickCounter`]).
    Press {
        /// Cursor y.
        y: f32,
        /// Modifiers at the press.
        mods: Modifiers,
        /// Click count of this press.
        clicks: u8,
    },
    /// Cursor moved (anywhere, while a drag may be active).
    Move {
        /// Cursor y.
        y: f32,
        /// Seconds since the previous move or press (drag-speed input).
        dt_s: f64,
        /// Modifiers held now.
        mods: Modifiers,
    },
    /// Left button released.
    Release,
    /// Mouse wheel over the knob, in notches (positive = up = increase).
    Wheel {
        /// Signed notch count (fractional for smooth scrolling).
        notches: f64,
        /// Modifiers held now.
        mods: Modifiers,
    },
}

/// Output of the knob state machine; the owner maps each to its parameter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KnobAction {
    /// Show (`true`) or hide (`false`) the hover glow's name/value readout.
    /// The widget turns this into its overlay request with the name and the
    /// formatted value (shown by the overlay manager).
    Hover(bool),
    /// Start of a host gesture.
    BeginEdit,
    /// New normalised value, 0..=1.
    Set(f64),
    /// End of a host gesture.
    EndEdit,
    /// Ctrl+click: reset to the parameter's default. The owner supplies the
    /// default and brackets the change itself (targets per parameter: an open question).
    ResetToDefault,
    /// Double-click: open typed entry (the field itself is `widgets::text_entry`).
    RequestTextEntry,
}

/// An active drag.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drag {
    /// Cursor y at the previous event of this drag.
    pub last_y: f32,
    /// Signed sum of vertical travel in px since the press (up = positive),
    /// before rates and clamping.
    pub accumulated: f64,
    /// Whether `BeginEdit` has been sent for this drag.
    pub began: bool,
    /// The cursor left the knob during this drag while the readout was up;
    /// the readout is hidden on release.
    pub left: bool,
}

/// State of one knob.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KnobState {
    /// Cursor is over the knob.
    pub hovered: bool,
    /// Drag in progress.
    pub dragging: Option<Drag>,
    /// Current normalised value, 0..=1. The owner keeps it in sync with the
    /// parameter between gestures.
    pub normalised: f64,
}

impl KnobState {
    /// Idle, not hovered, at `normalised` (clamped to 0..=1).
    #[must_use]
    pub fn new(normalised: f64) -> Self {
        Self {
            hovered: false,
            dragging: None,
            normalised: clamp(normalised, NORMALISED_MIN),
        }
    }
}

/// Clamps to 0..=1; NaN gives `fallback`.
fn clamp(v: f64, fallback: f64) -> f64 {
    if v.is_nan() {
        fallback
    } else {
        v.clamp(NORMALISED_MIN, NORMALISED_MAX)
    }
}

/// Rate multiplier for the modifiers held.
fn fine(mods: Modifiers, consts: &KnobConstants) -> f64 {
    if mods.shift { consts.fine_ratio } else { 1.0 }
}

/// Advances the state machine by one event.
#[must_use]
pub fn handle(
    state: KnobState,
    event: KnobEvent,
    consts: &KnobConstants,
) -> (KnobState, Vec<KnobAction>) {
    let mut s = state;
    let mut out = Vec::new();
    match event {
        KnobEvent::Enter => {
            if !s.hovered {
                s.hovered = true;
                if s.dragging.is_none() {
                    out.push(KnobAction::Hover(true));
                }
            }
        }
        KnobEvent::Leave => {
            if s.hovered {
                s.hovered = false;
                // The readout stays up while a drag is grabbed; it is hidden
                // on release instead.
                match s.dragging.as_mut() {
                    Some(drag) => drag.left = true,
                    None => out.push(KnobAction::Hover(false)),
                }
            }
        }
        KnobEvent::Press { y, mods, clicks } => {
            if s.dragging.is_some() {
                // A second button press during a drag is ignored.
            } else if mods.command {
                out.push(KnobAction::ResetToDefault);
            } else if clicks >= 2 {
                out.push(KnobAction::RequestTextEntry);
            } else {
                s.dragging = Some(Drag {
                    last_y: y,
                    accumulated: 0.0,
                    began: false,
                    left: false,
                });
            }
        }
        KnobEvent::Move { y, dt_s, mods } => {
            if let Some(mut drag) = s.dragging {
                let dy = f64::from(drag.last_y - y);
                drag.last_y = y;
                drag.accumulated += dy;
                let speed = if dt_s > 0.0 { dy.abs() / dt_s } else { 0.0 };
                let delta = dy / consts.drag_px_full_range
                    * (consts.speed_gain)(speed)
                    * fine(mods, consts);
                let next = clamp(s.normalised + delta, s.normalised);
                if next != s.normalised {
                    if !drag.began {
                        drag.began = true;
                        out.push(KnobAction::BeginEdit);
                    }
                    s.normalised = next;
                    out.push(KnobAction::Set(next));
                }
                s.dragging = Some(drag);
            }
        }
        KnobEvent::Release => {
            if let Some(drag) = s.dragging.take() {
                if drag.began {
                    out.push(KnobAction::EndEdit);
                }
                if drag.left && !s.hovered {
                    out.push(KnobAction::Hover(false));
                }
            }
        }
        KnobEvent::Wheel { notches, mods } => {
            // Ignored during a drag: the drag owns the gesture.
            if s.dragging.is_none() {
                let delta = notches * consts.wheel_notch * fine(mods, consts);
                let next = clamp(s.normalised + delta, s.normalised);
                if next != s.normalised {
                    s.normalised = next;
                    out.extend([
                        KnobAction::BeginEdit,
                        KnobAction::Set(next),
                        KnobAction::EndEdit,
                    ]);
                }
            }
        }
    }
    (s, out)
}

/// Counts consecutive presses into single / double clicks from press times,
/// using [`KnobConstants::double_click_ms`]. Pure: the caller supplies the
/// time.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ClickCounter {
    /// Time of the previous press in ms and the click count it produced.
    last: Option<(f64, u8)>,
}

impl ClickCounter {
    /// Registers a press at `t_ms` (any monotonic origin) and returns its
    /// click count: 1, or the previous count + 1 when within the interval.
    pub fn press(&mut self, t_ms: f64, consts: &KnobConstants) -> u8 {
        let clicks = match self.last {
            Some((prev, n)) if t_ms - prev <= consts.double_click_ms && t_ms >= prev => {
                n.saturating_add(1)
            }
            _ => 1,
        };
        self.last = Some((t_ms, clicks));
        clicks
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::knob::constants::{
        DRAG_PX_FULL_RANGE_PLACEHOLDER, FINE_RATIO_PLACEHOLDER, WHEEL_NOTCH_PLACEHOLDER,
    };

    const EPS: f64 = 1e-12;

    fn consts() -> KnobConstants {
        KnobConstants::default()
    }

    /// Feeds `events` from `state`, returning the final state and all actions.
    fn run(state: KnobState, events: &[KnobEvent]) -> (KnobState, Vec<KnobAction>) {
        let c = consts();
        let mut s = state;
        let mut all = Vec::new();
        for &e in events {
            let (next, actions) = handle(s, e, &c);
            s = next;
            all.extend(actions);
        }
        (s, all)
    }

    fn press(y: f32) -> KnobEvent {
        KnobEvent::Press {
            y,
            mods: Modifiers::NONE,
            clicks: 1,
        }
    }

    /// A slow move (10 px/s, well inside "slow" for any speed curve).
    fn slow_move(y: f32, mods: Modifiers) -> KnobEvent {
        KnobEvent::Move { y, dt_s: 0.1, mods }
    }

    fn sets(actions: &[KnobAction]) -> Vec<f64> {
        actions
            .iter()
            .filter_map(|a| match a {
                KnobAction::Set(v) => Some(*v),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn hover_enter_leave_toggles_readout() {
        let (s, a) = run(KnobState::new(0.5), &[KnobEvent::Enter]);
        assert!(s.hovered);
        assert_eq!(a, vec![KnobAction::Hover(true)]);
        let (s, a) = run(s, &[KnobEvent::Leave]);
        assert!(!s.hovered);
        assert_eq!(a, vec![KnobAction::Hover(false)]);
        // Repeated Enter does not re-announce.
        let (_, a) = run(s, &[KnobEvent::Enter, KnobEvent::Enter]);
        assert_eq!(a, vec![KnobAction::Hover(true)]);
    }

    #[test]
    fn readout_stays_during_drag_and_hides_on_release_outside() {
        let (s, a) = run(
            KnobState::new(0.5),
            &[
                KnobEvent::Enter,
                press(100.0),
                KnobEvent::Leave,
                slow_move(99.0, Modifiers::NONE),
            ],
        );
        assert!(!a.contains(&KnobAction::Hover(false)), "{a:?}");
        let (_, a) = run(s, &[KnobEvent::Release]);
        assert_eq!(a, vec![KnobAction::EndEdit, KnobAction::Hover(false)]);
    }

    #[test]
    fn slow_drag_sets_bracketed_by_begin_end() {
        // 20 px up in 1 px steps at slow speed: each step = 1 / DRAG_PX_FULL_RANGE.
        let mut events = vec![KnobEvent::Enter, press(100.0)];
        for i in 1..=20 {
            events.push(slow_move(100.0 - i as f32, Modifiers::NONE));
        }
        events.push(KnobEvent::Release);
        let (s, a) = run(KnobState::new(0.5), &events);
        let per_px = 1.0 / DRAG_PX_FULL_RANGE_PLACEHOLDER;
        assert_eq!(a[0], KnobAction::Hover(true));
        assert_eq!(a[1], KnobAction::BeginEdit);
        assert_eq!(*a.last().expect("actions"), KnobAction::EndEdit);
        let v = sets(&a);
        assert_eq!(v.len(), 20);
        for (i, val) in v.iter().enumerate() {
            let expected = 0.5 + (i + 1) as f64 * per_px;
            assert!(
                (val - expected).abs() < EPS,
                "step {i}: {val} vs {expected}"
            );
        }
        assert_eq!(a.len(), 2 + 20 + 1, "{a:?}");
        assert!((s.normalised - (0.5 + 20.0 * per_px)).abs() < EPS);
        assert!(s.dragging.is_none());
    }

    #[test]
    fn drag_down_decreases_and_tracks_accumulated() {
        let (s, a) = run(
            KnobState::new(0.5),
            &[press(100.0), slow_move(110.0, Modifiers::NONE)],
        );
        let expected = 0.5 - 10.0 / DRAG_PX_FULL_RANGE_PLACEHOLDER;
        assert_eq!(a, vec![KnobAction::BeginEdit, KnobAction::Set(expected)]);
        assert_eq!(s.dragging.expect("dragging").accumulated, -10.0);
    }

    #[test]
    fn speed_goes_through_speed_gain() {
        // A curve that doubles the rate above 100 px/s proves the move's
        // speed (|dy| / dt) reaches the speed function.
        fn fast_double(px_per_s: f64) -> f64 {
            if px_per_s > 100.0 { 2.0 } else { 1.0 }
        }
        let c = KnobConstants {
            speed_gain: fast_double,
            ..consts()
        };
        let s = KnobState::new(0.5);
        let (s, _) = handle(s, press(100.0), &c);
        // 10 px in 1 s = 10 px/s: slow.
        let (s, slow) = handle(
            s,
            KnobEvent::Move {
                y: 90.0,
                dt_s: 1.0,
                mods: Modifiers::NONE,
            },
            &c,
        );
        // 10 px in 0.01 s = 1000 px/s: fast.
        let (_, fast) = handle(
            s,
            KnobEvent::Move {
                y: 80.0,
                dt_s: 0.01,
                mods: Modifiers::NONE,
            },
            &c,
        );
        let step = 10.0 / DRAG_PX_FULL_RANGE_PLACEHOLDER;
        assert_eq!(sets(&slow), vec![0.5 + step]);
        assert!((sets(&fast)[0] - (0.5 + 3.0 * step)).abs() < EPS);
    }

    #[test]
    fn shift_drag_fine_ratio() {
        let (plain, _) = run(
            KnobState::new(0.5),
            &[press(100.0), slow_move(80.0, Modifiers::NONE)],
        );
        let (fine, a) = run(
            KnobState::new(0.5),
            &[press(100.0), slow_move(80.0, Modifiers::SHIFT)],
        );
        let coarse = plain.normalised - 0.5;
        let delta = fine.normalised - 0.5;
        assert!((delta - coarse * FINE_RATIO_PLACEHOLDER).abs() < EPS);
        assert_eq!(a[0], KnobAction::BeginEdit);
    }

    #[test]
    fn shift_can_change_mid_drag() {
        let (s, _) = run(
            KnobState::new(0.5),
            &[
                press(100.0),
                slow_move(90.0, Modifiers::NONE),
                slow_move(80.0, Modifiers::SHIFT),
            ],
        );
        let step = 10.0 / DRAG_PX_FULL_RANGE_PLACEHOLDER;
        assert!((s.normalised - (0.5 + step + step * FINE_RATIO_PLACEHOLDER)).abs() < EPS);
    }

    #[test]
    fn wheel_one_notch_each_way() {
        let up = KnobEvent::Wheel {
            notches: 1.0,
            mods: Modifiers::NONE,
        };
        let down = KnobEvent::Wheel {
            notches: -1.0,
            mods: Modifiers::NONE,
        };
        let (s, a) = run(KnobState::new(0.5), &[up]);
        let v = 0.5 + WHEEL_NOTCH_PLACEHOLDER;
        assert_eq!(
            a,
            vec![
                KnobAction::BeginEdit,
                KnobAction::Set(v),
                KnobAction::EndEdit
            ]
        );
        let (s, a) = run(s, &[down]);
        assert_eq!(sets(&a).len(), 1);
        assert!((s.normalised - 0.5).abs() < EPS);
    }

    #[test]
    fn shift_wheel_fine_ratio() {
        let (s, a) = run(
            KnobState::new(0.5),
            &[KnobEvent::Wheel {
                notches: 1.0,
                mods: Modifiers::SHIFT,
            }],
        );
        assert_eq!(a.first(), Some(&KnobAction::BeginEdit));
        assert_eq!(a.last(), Some(&KnobAction::EndEdit));
        let expected = 0.5 + WHEEL_NOTCH_PLACEHOLDER * FINE_RATIO_PLACEHOLDER;
        assert!((s.normalised - expected).abs() < EPS);
        let (s, _) = run(
            s,
            &[KnobEvent::Wheel {
                notches: -1.0,
                mods: Modifiers::SHIFT,
            }],
        );
        assert!((s.normalised - 0.5).abs() < EPS);
    }

    #[test]
    fn ctrl_click_resets_and_starts_no_drag() {
        let (s, a) = run(
            KnobState::new(0.3),
            &[
                KnobEvent::Press {
                    y: 100.0,
                    mods: Modifiers::COMMAND,
                    clicks: 1,
                },
                slow_move(50.0, Modifiers::COMMAND),
                KnobEvent::Release,
            ],
        );
        assert_eq!(a, vec![KnobAction::ResetToDefault]);
        assert!(s.dragging.is_none());
        assert_eq!(s.normalised, 0.3, "the owner applies the default");
    }

    #[test]
    fn double_click_requests_text_entry() {
        let mut clicks = ClickCounter::default();
        let c = consts();
        let first = clicks.press(1000.0, &c);
        let second = clicks.press(1000.0 + c.double_click_ms - 1.0, &c);
        assert_eq!((first, second), (1, 2));
        let (s, a) = run(
            KnobState::new(0.5),
            &[
                KnobEvent::Press {
                    y: 100.0,
                    mods: Modifiers::NONE,
                    clicks: first,
                },
                KnobEvent::Release,
                KnobEvent::Press {
                    y: 100.0,
                    mods: Modifiers::NONE,
                    clicks: second,
                },
                slow_move(80.0, Modifiers::NONE),
                KnobEvent::Release,
            ],
        );
        assert_eq!(a, vec![KnobAction::RequestTextEntry]);
        assert_eq!(s.normalised, 0.5);
    }

    #[test]
    fn click_counter_resets_after_the_interval() {
        let mut clicks = ClickCounter::default();
        let c = consts();
        assert_eq!(clicks.press(0.0, &c), 1);
        assert_eq!(clicks.press(c.double_click_ms + 1.0, &c), 1);
        assert_eq!(clicks.press(c.double_click_ms + 2.0, &c), 2);
        assert_eq!(clicks.press(c.double_click_ms + 3.0, &c), 3);
        // A clock going backwards never forms a double-click.
        assert_eq!(clicks.press(0.0, &c), 1);
    }

    #[test]
    fn clamps_at_zero_and_one() {
        let (top, a) = run(
            KnobState::new(0.99),
            &[press(500.0), slow_move(0.0, Modifiers::NONE)],
        );
        assert_eq!(top.normalised, 1.0);
        assert_eq!(sets(&a), vec![1.0]);
        // Further up at the top: no Set.
        let (top, a) = run(top, &[slow_move(-100.0, Modifiers::NONE)]);
        assert!(a.is_empty(), "{a:?}");
        // Reversal moves away from the end immediately (no overshoot memory).
        let (top, a) = run(top, &[slow_move(-99.0, Modifiers::NONE)]);
        assert_eq!(sets(&a).len(), 1);
        assert!(top.normalised < 1.0);

        let (bottom, a) = run(
            KnobState::new(0.01),
            &[press(0.0), slow_move(500.0, Modifiers::NONE)],
        );
        assert_eq!(bottom.normalised, 0.0);
        assert_eq!(sets(&a), vec![0.0]);
        // Wheel at the ends: nothing, not even an empty gesture.
        let (_, a) = run(
            KnobState::new(1.0),
            &[KnobEvent::Wheel {
                notches: 3.0,
                mods: Modifiers::NONE,
            }],
        );
        assert!(a.is_empty());
        let (_, a) = run(
            KnobState::new(0.0),
            &[KnobEvent::Wheel {
                notches: -3.0,
                mods: Modifiers::NONE,
            }],
        );
        assert!(a.is_empty());
        assert_eq!(KnobState::new(7.0).normalised, 1.0);
        assert_eq!(KnobState::new(f64::NAN).normalised, 0.0);
    }

    #[test]
    fn press_release_without_movement_emits_no_set() {
        let (s, a) = run(
            KnobState::new(0.5),
            &[KnobEvent::Enter, press(100.0), KnobEvent::Release],
        );
        assert_eq!(a, vec![KnobAction::Hover(true)]);
        assert_eq!(s.normalised, 0.5);
        // A move of 0 px is not movement either.
        let (_, a) = run(
            KnobState::new(0.5),
            &[
                press(100.0),
                slow_move(100.0, Modifiers::NONE),
                KnobEvent::Release,
            ],
        );
        assert!(a.is_empty(), "{a:?}");
    }

    #[test]
    fn wheel_during_drag_is_ignored() {
        let (s, a) = run(
            KnobState::new(0.5),
            &[
                press(100.0),
                KnobEvent::Wheel {
                    notches: 1.0,
                    mods: Modifiers::NONE,
                },
            ],
        );
        assert!(a.is_empty());
        assert_eq!(s.normalised, 0.5);
    }
}
