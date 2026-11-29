//! The output meter's model (the over state, the hold
//! and the readout): two bars that follow the plug-in's output level, a hold mark above each with
//! its over state, the peak readout that holds the highest level until it is reset, and the
//! readout's warning state.
//! Pure: fed the backend's peaks ([`Meter::feed`]) and advanced by the app's own clock
//! ([`Meter::advance`]); closed-form ballistics, so a stalled tick advances by its whole gap.
//!
//! What the display draws of it is the `Copy` key [`MeterDraw`], whole pixel rows and flags, so
//! the band canvas redraws the meter only when a row or a flag changes.
//!
//! The behaviour values are measured (the bars' fall, the hold, the over state and the
//! readout).

use crate::graph::geometry;
use crate::graph::layout::Layout;

#[cfg(test)]
mod mono_product_tests;

/// How fast a bar falls, dB per second.
// clips §5: bars fall ≈ 40 dB/s (≈ 255 px/s), ±25 %.
pub const BAR_FALL_DB_PER_S: f32 = 40.0;
const _: () = assert!(BAR_FALL_DB_PER_S > 39.9 && BAR_FALL_DB_PER_S < 40.1);

/// How long a hold mark stays at the peak after the bar last reached it, seconds.
// clips §5: the hold mark stays 2.00 – 2.12 s, then falls; ±25 %.
pub const HOLD_S: f32 = 2.0;
const _: () = assert!(HOLD_S > 1.99 && HOLD_S < 2.01);

/// How fast a hold mark falls after [`HOLD_S`], dB per second.
// clips §5: ≈ 15 dB/s (93 – 98 px/s), ±25 %.
pub const HOLD_FALL_DB_PER_S: f32 = 15.0;
const _: () = assert!(HOLD_FALL_DB_PER_S > 14.9 && HOLD_FALL_DB_PER_S < 15.1);

/// An over: a sample peak above this (linear full scale, 0 dBFS).
// 5b clips §3 l.131-147: the hold mark turns red in the first frame the output
// exceeds 0 dBFS. The readout's warning is on while the held value is > 0.
pub const OVER_ABOVE: f32 = 1.0;
const _: () = assert!(OVER_ABOVE == 1.0);

/// How long a track's over state lasts after its last over, seconds: the hold mark is drawn in
/// its over state until then, and ends by itself, without a click.
// VERIFIED, 5b clips §3 l.143-145, §11 l.309-322: 2314 ms after the tone's end
// in both p9 (5786 → 8100 ms) and p12 (5803 → 8117 ms), independent of the over's size.
pub const OVER_HOLD_S: f32 = 2.314;
const _: () = assert!(OVER_HOLD_S > 2.3139 && OVER_HOLD_S < 2.3141);

/// The readout's guard against float error, tenths of a dB: a level this close below a tenth
/// reads as that tenth, so a −6 dBFS sine, whose `f32` amplitude sits a hair either side of
/// 10^(−6/20), reads "-6.0" and never "-5.9".
const READOUT_GUARD_TENTHS: f64 = 1e-3;

/// One bar: its level, its hold mark, the hold's age and the time since its last over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Channel {
    /// The bar's level, dBFS; −∞ = not shown. Not clamped at 0 dB (clips l.205).
    pub bar_db: f32,
    /// The hold mark's level, dBFS, never below the bar; −∞ = not shown.
    pub hold_db: f32,
    /// Seconds since the bar last reached the hold mark.
    hold_age_s: f32,
    /// Seconds since the last peak above [`OVER_ABOVE`]; ∞ = none since the meter started or
    /// was silenced.
    over_age_s: f32,
}

impl Channel {
    /// The over state: from the take of a peak above [`OVER_ABOVE`] until
    /// [`OVER_HOLD_S`] after the last one. The hold mark is drawn in it; no click ends it.
    #[must_use]
    pub fn over(&self) -> bool {
        self.over_age_s < OVER_HOLD_S
    }
}

impl Default for Channel {
    fn default() -> Self {
        Self {
            bar_db: f32::NEG_INFINITY,
            hold_db: f32::NEG_INFINITY,
            hold_age_s: 0.0,
            over_age_s: f32::INFINITY,
        }
    }
}

/// The meter's state: both bars, the readout and the floor they were last judged against.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meter {
    channels: [Channel; 2],
    /// The highest level since the last reset, dBFS; `None` = "-INF".
    readout_db: Option<f32>,
    /// The meter's floor ([`floor_db`]) as of the last feed / advance.
    floor_db: f32,
}

impl Default for Meter {
    fn default() -> Self {
        Self {
            channels: [Channel::default(); 2],
            readout_db: None,
            floor_db: f32::NEG_INFINITY,
        }
    }
}

/// 20·log10(`peak`), −∞ for 0 (and for anything not finite and positive).
#[must_use]
pub fn db_of(peak: f32) -> f32 {
    if peak.is_finite() && peak > 0.0 {
        (20.0 * f64::from(peak).log10()) as f32
    } else {
        f32::NEG_INFINITY
    }
}

/// The meter's floor in `layout`, dBFS: the gray-scale level of the tracks' bottom row
/// ([`geometry::meter_floor_db`]). The one source of the floor: the app recomputes it at every
/// feed and advance (the window height and the analyzer range move it), and [`Meter::active`]
/// and [`MeterDraw::of`] read the value it last gave.
#[must_use]
pub fn floor_db(layout: &Layout) -> f32 {
    geometry::meter_floor_db(layout) as f32
}

impl Meter {
    /// Both bars.
    #[must_use]
    pub fn channels(&self) -> &[Channel; 2] {
        &self.channels
    }

    /// The readout's level, `None` = "-INF".
    #[must_use]
    pub fn readout_db(&self) -> Option<f32> {
        self.readout_db
    }

    /// The readout's warning state: on while the held value is above 0 dBFS, so it
    /// stays until the click ([`Self::reset`]) and comes back at once if the next take is an over.
    #[must_use]
    pub fn warning(&self) -> bool {
        self.readout_db.is_some_and(|db| db > 0.0)
    }

    /// The floor of the last feed / advance.
    #[must_use]
    pub fn floor_db(&self) -> f32 {
        self.floor_db
    }

    /// One take's linear sample peaks (L, R) against `floor_db`: a bar rises at once to a level
    /// above it, a hold mark to a level at or above it (its age restarts), the readout to the
    /// highest level since the reset; a peak above [`OVER_ABOVE`] starts the channel's over state
    /// again.
    // INFERRED (review condition 6): a level at or below the floor sets nothing (no bar, hold or
    // readout; the app starts no frame loop for it), so a decaying filter tail cannot read
    // "-300". A readout for a level under the meter is unmeasured.
    pub fn feed(&mut self, peaks: [f32; 2], floor_db: f32) {
        self.feed_with_readout_floor(peaks, floor_db, floor_db);
    }

    /// [`Self::feed`] with the readout judged against a floor of its own: the
    /// bars, hold marks and over states exactly as `feed` against `floor_db`; the readout to the
    /// highest level above `readout_floor_db` since the reset. The app passes a readout floor at
    /// or below `floor_db` (`Regions::readout_floor_db`), so the peak number keeps the reference
    /// tracks' floor where the product's tracks are shorter.
    pub fn feed_with_readout_floor(
        &mut self,
        peaks: [f32; 2],
        floor_db: f32,
        readout_floor_db: f32,
    ) {
        self.floor_db = floor_db;
        for (ch, p) in self.channels.iter_mut().zip(peaks) {
            if p.is_finite() && p > OVER_ABOVE {
                ch.over_age_s = 0.0;
            }
            let db = db_of(p);
            if db > readout_floor_db {
                self.readout_db = Some(self.readout_db.map_or(db, |r| r.max(db)));
            }
            if db <= floor_db {
                continue;
            }
            ch.bar_db = ch.bar_db.max(db);
            if db >= ch.hold_db {
                ch.hold_db = db;
                ch.hold_age_s = 0.0;
            }
        }
    }

    /// `dt` seconds pass (never clamped: closed form): each bar falls [`BAR_FALL_DB_PER_S`]; each
    /// hold mark falls [`HOLD_FALL_DB_PER_S`] over the part of the interval past [`HOLD_S`] of
    /// its age — and past the end of its track's over state, while it shows one — and never below
    /// its bar; a bar or hold at or below `floor_db` is no longer shown;
    /// each over state ages by `dt` and ends [`OVER_HOLD_S`] after its last over. The readout and
    /// its warning never change here (a transport stop leaves them).
    pub fn advance(&mut self, dt: f32, floor_db: f32) {
        self.floor_db = floor_db;
        let dt = dt.max(0.0);
        for ch in &mut self.channels {
            ch.bar_db -= BAR_FALL_DB_PER_S * dt;
            // The part of this interval after the hold's own stay and after its over state has
            // ended: a mark that shows an over stays at its row until then (5b clips §11).
            let wait = (HOLD_S - ch.hold_age_s).max(OVER_HOLD_S - ch.over_age_s);
            let falling = (dt - wait.max(0.0)).max(0.0);
            ch.hold_db = (ch.hold_db - HOLD_FALL_DB_PER_S * falling).max(ch.bar_db);
            ch.hold_age_s += dt;
            ch.over_age_s += dt;
            if ch.bar_db <= floor_db {
                ch.bar_db = f32::NEG_INFINITY;
            }
            if ch.hold_db <= floor_db {
                ch.hold_db = f32::NEG_INFINITY;
                ch.hold_age_s = 0.0;
            }
        }
    }

    /// The press on the readout: the readout back to "-INF", so its warning ends
    /// in the same frame. The bars, hold marks and their over states go on: nothing at the tracks
    /// waits for the click.
    pub fn reset(&mut self) {
        self.readout_db = None;
    }

    /// Metering switched off (INFERRED, approach §5): the bars and hold marks drop, and with the
    /// hold marks their over states; the readout and its warning are kept (not drawn while off).
    pub fn silence(&mut self) {
        for ch in &mut self.channels {
            (ch.bar_db, ch.hold_db, ch.hold_age_s) = (f32::NEG_INFINITY, f32::NEG_INFINITY, 0.0);
            ch.over_age_s = f32::INFINITY;
        }
    }

    /// Whether anything moves: a bar or a hold mark above the floor, or an over state still to end
    /// by itself. The app runs its frame loop for the meter only while this holds (and metering
    /// is on).
    #[must_use]
    pub fn active(&self) -> bool {
        let floor = self.floor_db;
        self.channels
            .iter()
            .any(|ch| ch.bar_db > floor || ch.hold_db > floor || ch.over())
    }
}

/// The readout as drawn, a `Copy` value: its text — the sign and |level| truncated toward zero
/// to tenths of a dB — and its warning state ([`Readout::of`]). The band canvas's labels layer
/// compares it whole (`graph::conditions`' `meter_text`), so the warning clears that layer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Readout {
    negative: bool,
    tenths: u32,
    warning: bool,
}

impl Readout {
    /// The readout of `db` (finite): sign from the level, |level| truncated toward zero to tenths
    /// (with [`READOUT_GUARD_TENTHS`] for float error); the warning state while `db` is above
    /// 0 dBFS ([`Meter::warning`]'s rule on the held value).
    #[must_use]
    pub fn of(db: f32) -> Self {
        let tenths = (f64::from(db).abs() * 10.0 + READOUT_GUARD_TENTHS).floor();
        Self {
            negative: db < 0.0,
            tenths: tenths.min(f64::from(u32::MAX)) as u32,
            warning: db > 0.0,
        }
    }

    /// The warning state: the held value is above 0 dBFS.
    #[must_use]
    pub fn warning(self) -> bool {
        self.warning
    }

    /// The same text with the warning state `warning` (tests: one text in both states).
    #[cfg(test)]
    pub(crate) fn warned(self, warning: bool) -> Self {
        Self { warning, ..self }
    }
}

/// The readout's text: "-INF" for none; else the sign and one decimal ("-6.0", "+4.0"), and no
/// decimal from |level| ≥ 10 ("-12").
// "-INF" in silence and "-6.0" for a −6 dBFS sine (clips §4). INFERRED (spec part
// 2, from the stills): truncation toward zero (−7.288 → "-7.2") and no decimal from |v| ≥ 10.
// UNVERIFIED: above 0 dBFS this is the plain sample peak; the measured readout was "+4.0" for a
// +5.9 dBFS sine and −7.6 for pink noise with a −6.707 dBFS sample peak, so its law is not known
// (an open measurement).
#[must_use]
pub fn readout_text(readout: Option<Readout>) -> String {
    let Some(Readout {
        negative, tenths, ..
    }) = readout
    else {
        return "-INF".to_owned();
    };
    let sign = if negative { '-' } else { '+' };
    if tenths >= 100 {
        format!("{sign}{}", tenths / 10)
    } else {
        format!("{sign}{}.{}", tenths / 10, tenths % 10)
    }
}

/// What the band canvas draws of the meter, its cache key (`graph::Layers`): whole pixel rows
/// and flags only, so a steady tone redraws nothing and a falling bar redraws once per row.
/// `Default` is the idle meter: "-INF", empty tracks (the look before this task).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MeterDraw {
    /// Metering is off: no bar, mark or readout is drawn.
    pub off: bool,
    /// The readout, `None` = "-INF"; its warning state rides in it ([`Self::warning`]).
    pub readout: Option<Readout>,
    /// Each bar's top row (pixel index), `None` = not drawn.
    pub bars: [Option<i32>; 2],
    /// Each hold mark's row (pixel index), `None` = not drawn.
    pub holds: [Option<i32>; 2],
    /// Each hold mark drawn in its over state (only with its hold mark drawn).
    pub overs: [bool; 2],
    /// A mono instance: one track ([`Layout::meter_mono_track`]) draws
    /// slot 0's bar, hold and over; slot 1 is `None` / `false`. `false` (stereo) by default.
    pub mono: bool,
}

impl MeterDraw {
    /// Whether the readout is in its warning state (never for "-INF").
    #[must_use]
    pub fn warning(&self) -> bool {
        self.readout.is_some_and(Readout::warning)
    }

    /// The key of `meter` in `layout` with metering `on`. A bar or hold is drawn when above the
    /// floor of the meter's last feed / advance (the one floor, [`Meter::floor_db`]); a drawn
    /// hold mark is in its over state while its channel is ([`Channel::over`]). On a canvas too
    /// low for the tracks ([`geometry::meter_drawable`]) no bar or hold mark is drawn; the
    /// readout is.
    #[must_use]
    pub fn of(meter: &Meter, on: bool, layout: &Layout) -> Self {
        if !on {
            return Self {
                off: true,
                ..Self::default()
            };
        }
        let drawable = geometry::meter_drawable(layout);
        let floor = meter.floor_db;
        let row =
            |db: f32| (drawable && db > floor).then(|| geometry::meter_row(layout, f64::from(db)));
        let holds = meter.channels.map(|ch| row(ch.hold_db));
        let overs = [0, 1].map(|i| holds[i].is_some() && meter.channels[i].over());
        Self {
            off: false,
            readout: meter.readout_db.map(Readout::of),
            bars: meter.channels.map(|ch| row(ch.bar_db)),
            holds,
            overs,
            mono: false,
        }
    }

    /// This key for an instance with `channels` output channels: with
    /// one, the mono key — slot 0 on the one track, slot 1 emptied (the plug-in fills both slots
    /// from the one channel, so the readout is that channel's peak either way); any other count
    /// leaves the key as it is (stereo). Metering off stays off.
    #[must_use]
    pub fn with_channels(self, channels: usize) -> Self {
        if channels != 1 || self.off {
            return self;
        }
        Self {
            bars: [self.bars[0], None],
            holds: [self.holds[0], None],
            overs: [self.overs[0], false],
            mono: true,
            ..self
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The floor these tests judge against: below every level they feed.
    pub(crate) const FLOOR: f32 = -99.0;
    /// 10^(−6/20): a −6 dBFS sine's sample peak.
    pub(crate) const MINUS_6_DB: f32 = 0.501_187_2;

    pub(crate) fn amp(db: f32) -> f32 {
        10f32.powf(db / 20.0)
    }

    fn close(a: f32, b: f32, what: &str) {
        assert!((a - b).abs() < 1e-3, "{what}: {a} vs {b}");
    }

    /// One meter fed `peaks` once.
    pub(crate) fn fed(peaks: [f32; 2]) -> Meter {
        let mut m = Meter::default();
        m.feed(peaks, FLOOR);
        m
    }

    /// The bar rises at once and falls 40 dB/s (clips §5): −6 → −16 after 0.25 s, → −26
    /// after another 0.25 s; a new block above it lifts it at once, one below it does not.
    #[test]
    fn meter_bar_falls_40_db_per_second() {
        let mut m = fed([MINUS_6_DB, 0.0]);
        close(m.channels()[0].bar_db, -6.0, "at once");
        m.advance(0.25, FLOOR);
        close(m.channels()[0].bar_db, -16.0, "0.25 s");
        m.advance(0.25, FLOOR);
        close(m.channels()[0].bar_db, -26.0, "0.5 s");
        m.feed([amp(-40.0), 0.0], FLOOR);
        close(m.channels()[0].bar_db, -26.0, "a lower block");
        m.feed([amp(-3.0), 0.0], FLOOR);
        close(m.channels()[0].bar_db, -3.0, "a higher block");
        assert_eq!(m.channels()[1].bar_db, f32::NEG_INFINITY, "R silent");
    }

    /// The hold mark stays at the peak 2.0 s after the bar last reached it (clips §5:
    /// 2.00 – 2.12 s), then falls 15 dB/s; one 3 s step and many small ones agree (closed form).
    #[test]
    fn meter_hold_stays_2_s_then_falls_15_db_per_second() {
        let mut m = fed([amp(-10.0), 0.0]);
        m.advance(1.9, FLOOR);
        close(m.channels()[0].hold_db, -10.0, "1.9 s: still at the peak");
        m.advance(0.1, FLOOR);
        close(m.channels()[0].hold_db, -10.0, "2.0 s: still at the peak");
        m.advance(1.0, FLOOR);
        close(m.channels()[0].hold_db, -25.0, "3.0 s: 1 s of 15 dB/s");
        let mut steps = fed([amp(-10.0), 0.0]);
        for _ in 0..300 {
            steps.advance(0.01, FLOOR);
        }
        close(steps.channels()[0].hold_db, -25.0, "300 ticks of 10 ms");
        let mut once = fed([amp(-10.0), 0.0]);
        once.advance(3.0, FLOOR);
        close(once.channels()[0].hold_db, -25.0, "one 3 s step");
    }

    /// Reaching the hold level again restarts its 2 s; the hold never sits below the bar.
    #[test]
    fn meter_hold_restarts_when_reached_and_stays_above_the_bar() {
        let mut m = fed([amp(-10.0), 0.0]);
        m.advance(1.5, FLOOR);
        m.feed([amp(-10.0), 0.0], FLOOR);
        m.advance(1.5, FLOOR);
        close(
            m.channels()[0].hold_db,
            -10.0,
            "reached at 1.5 s: held to 3.5 s",
        );
        m.advance(1.0, FLOOR);
        close(m.channels()[0].hold_db, -17.5, "0.5 s of fall");
        let ch = m.channels()[0];
        assert!(ch.hold_db >= ch.bar_db);
        // A steady tone: every take reaches the hold, which stays on the bar.
        let mut tone = Meter::default();
        for _ in 0..500 {
            tone.advance(0.016, FLOOR);
            tone.feed([MINUS_6_DB, MINUS_6_DB], FLOOR);
        }
        for ch in tone.channels() {
            close(ch.bar_db, -6.0, "tone bar");
            close(ch.hold_db, -6.0, "tone hold");
        }
    }

    /// The readout is the maximum over both channels since the reset, never falls, and
    /// reads "-INF" until a signal arrived; a −6 dBFS sine reads "-6.0".
    #[test]
    fn readout_holds_the_highest_level() {
        let mut m = Meter::default();
        assert_eq!(readout_text(m.readout_db().map(Readout::of)), "-INF");
        m.feed([0.0, 0.0], FLOOR);
        assert_eq!(m.readout_db(), None, "zeros: still -INF");
        m.feed([MINUS_6_DB, amp(-20.0)], FLOOR);
        assert_eq!(readout_text(m.readout_db().map(Readout::of)), "-6.0");
        m.feed([amp(-30.0), amp(-12.0)], FLOOR);
        m.advance(4.7, FLOOR);
        assert_eq!(readout_text(m.readout_db().map(Readout::of)), "-6.0");
        m.feed([amp(-1.0), 0.0], FLOOR);
        assert_eq!(readout_text(m.readout_db().map(Readout::of)), "-1.0");
    }

    /// A transport stop (no blocks for 5 s) leaves the readout and its warning; the
    /// bars, holds and the over state (2314 ms) fall away and the meter stops moving.
    #[test]
    fn transport_stop_keeps_the_readout() {
        let mut m = fed([amp(3.0), MINUS_6_DB]);
        m.advance(5.0, FLOOR);
        assert_eq!(readout_text(m.readout_db().map(Readout::of)), "+3.0");
        assert!(m.warning(), "the warning kept through the stop");
        assert_eq!(m.channels().map(|c| c.over()), [false, false]);
        m.advance(5.0, FLOOR);
        assert!(!m.active(), "nothing above the floor after 10 s");
        assert_eq!(readout_text(m.readout_db().map(Readout::of)), "+3.0");
        assert!(m.warning());
    }

    /// VERIFIED: no latched clip mark — the over state starts in the take of the
    /// first peak above 1.0 (not at 1.0) and ends by itself 2314 ms after the track's last over,
    /// each track on its own: still on 2313 ms after, off 2315 ms after, with no click. The meter
    /// keeps its clock running until the state has ended.
    #[test]
    fn over_state_ends_2314_ms_after_the_over() {
        let m = fed([1.0, 1.000_001]);
        assert_eq!(
            m.channels().map(|c| c.over()),
            [false, true],
            "above 1.0 only, in the take of the over"
        );
        let mut m = fed([amp(5.9), amp(5.9)]);
        assert_eq!(
            m.channels().map(|c| c.over()),
            [true, true],
            "the first take"
        );
        // L's over goes on for 1 s more; R's ended with the first take.
        m.advance(1.0, FLOOR);
        m.feed([amp(5.9), amp(-1.0)], FLOOR);
        m.advance(1.313, FLOOR);
        assert_eq!(
            m.channels().map(|c| c.over()),
            [true, true],
            "R 2313 ms after"
        );
        m.advance(0.002, FLOOR);
        assert_eq!(
            m.channels().map(|c| c.over()),
            [true, false],
            "R 2315 ms after"
        );
        m.advance(0.998, FLOOR);
        assert_eq!(
            m.channels().map(|c| c.over()),
            [true, false],
            "L 2313 ms after"
        );
        m.advance(0.002, FLOOR);
        assert_eq!(
            m.channels().map(|c| c.over()),
            [false, false],
            "L 2315 ms after"
        );
        // No click was needed and no later level brings it back.
        m.feed([amp(-20.0), amp(-20.0)], FLOOR);
        m.advance(10.0, FLOOR);
        assert_eq!(m.channels().map(|c| c.over()), [false, false]);
        // The clock runs while an over state is on, even with nothing above the floor.
        let mut quiet = fed([amp(1.0), 0.0]);
        quiet.advance(0.0, 30.0);
        assert!(quiet.active(), "the over still to end");
        quiet.advance(2.315, 30.0);
        assert!(!quiet.active());
    }

    /// A hold mark that shows an over stays at its
    /// row until the over state ends, 2314 ms after the over, and falls from there — the other
    /// track's mark, with no over, falls from 2.0 s as ever.
    #[test]
    fn the_hold_mark_stays_while_it_shows_an_over() {
        let mut m = fed([amp(3.0), amp(-10.0)]);
        m.advance(2.313, FLOOR);
        close(
            m.channels()[0].hold_db,
            3.0,
            "L 2313 ms: still at the over's row",
        );
        close(
            m.channels()[1].hold_db,
            -10.0 - 15.0 * 0.313,
            "R: no over, falling since 2.0 s",
        );
        m.advance(0.002, FLOOR);
        close(
            m.channels()[0].hold_db,
            3.0 - 15.0 * 0.001,
            "L 2315 ms: 1 ms of fall",
        );
        m.advance(1.0, FLOOR);
        close(m.channels()[0].hold_db, 3.0 - 15.0 * 1.001, "L 3315 ms");
        let mut once = fed([amp(3.0), amp(-10.0)]);
        once.advance(3.315, FLOOR);
        close(
            once.channels()[0].hold_db,
            3.0 - 15.0 * 1.001,
            "one 3.315 s step",
        );
    }

    /// The reset in silence reads "-INF" until a block carries signal; under signal the
    /// next take sets the current peak at once (the app feeds in the same update).
    #[test]
    fn readout_reset_in_silence_and_under_signal() {
        let mut m = fed([amp(2.0), MINUS_6_DB]);
        m.reset();
        m.feed([0.0, 0.0], FLOOR);
        assert_eq!(readout_text(m.readout_db().map(Readout::of)), "-INF");
        m.reset();
        m.feed([amp(-12.5), MINUS_6_DB], FLOOR);
        assert_eq!(readout_text(m.readout_db().map(Readout::of)), "-6.0");
        // The bars went on through the reset.
        close(m.channels()[0].bar_db, 2.0, "the reset leaves the bars");
    }

    /// Format (measured + INFERRED rules): sign and one decimal, truncated toward zero; no decimal
    /// from |v| ≥ 10; above 0 dBFS the plain level (UNVERIFIED).
    #[test]
    fn meter_readout_format() {
        let cases = [
            (-6.0, "-6.0"),
            (4.0, "+4.0"),
            (-7.288, "-7.2"),
            (-12.7, "-12"),
            (-10.0, "-10"),
            (-9.95, "-9.9"),
            (0.5, "+0.5"),
            (0.0, "+0.0"),
            (-0.05, "-0.0"),
            (5.9, "+5.9"),
            (-98.6, "-98"),
            (12.3, "+12"),
        ];
        for (db, want) in cases {
            assert_eq!(readout_text(Some(Readout::of(db))), want, "{db}");
        }
        assert_eq!(readout_text(None), "-INF");
        // The −6 dBFS sine through the dB maths, both neighbours of its f32 amplitude.
        let up = f32::from_bits(MINUS_6_DB.to_bits() + 1);
        let down = f32::from_bits(MINUS_6_DB.to_bits() - 1);
        for p in [MINUS_6_DB, up, down] {
            assert_eq!(readout_text(Some(Readout::of(db_of(p)))), "-6.0", "{p}");
        }
    }

    /// Review condition 6 (INFERRED): a peak at or below the floor sets no bar, hold or readout
    /// and the meter stays idle; the floor is the one of the last feed / advance.
    #[test]
    fn floor_gates_bar_hold_and_readout() {
        let mut m = Meter::default();
        m.feed([amp(-100.0), 1e-15], -99.0);
        assert_eq!(m.readout_db(), None, "a tail under the floor is not -300");
        assert!(!m.active());
        m.feed([amp(-98.0), 0.0], -99.0);
        assert!(m.active());
        // A smaller floor in the next advance (a wider analyzer range) keeps it; a higher one
        // (a narrower range) drops it at once.
        m.advance(0.0, -130.0);
        assert!(m.active());
        m.advance(0.0, -66.0);
        assert!(!m.active());
        assert_eq!(m.channels()[0].bar_db, f32::NEG_INFINITY);
    }

    /// The readout keeps a floor of its own below the bars'. The slice's numbers
    /// at 1187 × 712, Range 90: the product's bars' floor after part a1 (−95.44) and the
    /// reference tracks' floor (−99.06). A −97 dBFS peak lights no bar or hold and reads "-97";
    /// one under the readout's floor reads "-INF"; a clip lights as in `feed`.
    #[test]
    fn meter_readout_floor_below_the_bars_floor() {
        let (bars, readout) = (-95.44, -99.06);
        let mut m = Meter::default();
        m.feed_with_readout_floor([amp(-99.07), amp(-99.07)], bars, readout);
        assert_eq!(m.readout_db(), None, "under the readout's floor");
        m.feed_with_readout_floor([amp(-97.0), 0.0], bars, readout);
        assert_eq!(readout_text(m.readout_db().map(Readout::of)), "-97");
        assert_eq!(m.channels()[0].bar_db, f32::NEG_INFINITY, "no bar");
        assert_eq!(m.channels()[0].hold_db, f32::NEG_INFINITY, "no hold");
        assert!(!m.active());
        assert_eq!(m.floor_db(), bars, "the bars' floor is the one kept");
        m.feed_with_readout_floor([amp(1.0), amp(-90.0)], bars, readout);
        assert_eq!(readout_text(m.readout_db().map(Readout::of)), "+1.0");
        assert_eq!(m.channels().map(|c| c.over()), [true, false]);
        close(m.channels()[1].bar_db, -90.0, "R above both floors");
    }

    /// Metering off: the bars and holds drop, and with them their over states; the readout and
    /// its warning stay for when it is on.
    #[test]
    fn silence_keeps_readout_and_warning() {
        let mut m = fed([amp(1.0), 0.0]);
        m.silence();
        assert!(!m.active());
        assert!(!m.channels()[0].over());
        assert!(m.warning());
        assert_eq!(readout_text(m.readout_db().map(Readout::of)), "+1.0");
    }

    /// The band canvas's caches (`graph::Layers::sync`): a meter row or flag change clears the
    /// meter layer only (reported in `Cleared::meter`: each row, hold and
    /// clip change on its own); the readout text clears the labels layer only; the metering flag
    /// both (the rows go); an unchanged key clears nothing.
    #[test]
    fn readout_and_metering_flag_clear_the_labels_layer() {
        use crate::graph::{Cleared, Display, Layers};
        let layers = Layers::default();
        let mut d = Display::default();
        let _ = layers.sync(&d);
        let meter = Cleared {
            meter: true,
            ..Cleared::default()
        };
        d.meter.bars = [Some(120), None];
        d.meter.overs = [false, true];
        assert_eq!(layers.sync(&d), meter, "rows and overs: the meter layer");
        assert_eq!(layers.sync(&d), Cleared::default(), "unchanged");
        d.meter.bars = [Some(121), None];
        assert_eq!(layers.sync(&d), meter, "a bar one row down");
        d.meter.holds = [None, Some(300)];
        assert_eq!(layers.sync(&d), meter, "a hold mark");
        d.meter.overs = [false, false];
        assert_eq!(layers.sync(&d), meter, "an over state off");
        d.meter.readout = Some(Readout::of(-6.0));
        let labels = layers.sync(&d);
        assert!(labels.labels && !labels.meter, "readout text: {labels:?}");
        d.meter.readout = Some(Readout::of(-6.04));
        assert_eq!(layers.sync(&d), Cleared::default(), "the same text");
        // The warning flag alone (the same text) clears the labels layer (its
        // block is drawn there), not the meter layer.
        d.meter.readout = Some(Readout::of(-6.0).warned(true));
        let warned = layers.sync(&d);
        assert!(warned.labels && !warned.meter, "warning on: {warned:?}");
        d.meter.readout = Some(Readout::of(-6.0));
        let warned = layers.sync(&d);
        assert!(warned.labels && !warned.meter, "warning off: {warned:?}");
        d.meter.off = true;
        let off = layers.sync(&d);
        assert!(off.labels && off.meter, "metering off: {off:?}");
    }
}
