//! The monitor's usable size, asked from the X server (scalings too
//! large for the screen are greyed). The editor hands it to the backend as its monitor query.
//!
//! Two halves:
//! - a **pure core** ([`work_area`], [`choose_monitor`], [`usable_size`]) that holds every rule
//!   and is tested without a display;
//! - a **thin X11 layer** ([`usable_area`]) that only issues read-only requests through x11rb's
//!   pure-Rust connection and hands the answers to the core. On other targets it returns `None`.
//!
//! All sizes are physical pixels in root-window coordinates. Arithmetic is `i64` / `u64` with
//! saturating edges, so negative origins and 16-bit sizes cannot overflow and no input panics.

/// A rectangle in root-window coordinates, physical px. `x`/`y` are `i64` so that every source
/// (RandR's `i16`, `_NET_WORKAREA`'s `u32`) fits without loss.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub const fn new(x: i64, y: i64, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    const fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// One past the right edge; saturates instead of overflowing.
    const fn right(self) -> i64 {
        self.x.saturating_add(self.width as i64)
    }

    /// One past the bottom edge; saturates instead of overflowing.
    const fn bottom(self) -> i64 {
        self.y.saturating_add(self.height as i64)
    }

    /// The overlap of two rectangles; `None` when it is empty (touching edges included).
    pub fn intersect(self, other: Rect) -> Option<Rect> {
        let (left, right) = (self.x.max(other.x), self.right().min(other.right()));
        let (top, bottom) = (self.y.max(other.y), self.bottom().min(other.bottom()));
        if right <= left || bottom <= top {
            return None;
        }
        // `right - left` ≤ the narrower width (both edges lie inside `self` and `other`, and a
        // saturated edge only shortens it), so the difference is exact and fits `u32`.
        let width = u32::try_from(right - left).ok()?;
        let height = u32::try_from(bottom - top).ok()?;
        Some(Rect::new(left, top, width, height))
    }

    /// Half-open containment: the left and top edges are inside, the right and bottom are not.
    const fn contains(self, x: i64, y: i64) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// Area in px²; `u32::MAX²` fits `u64`.
    const fn area(self) -> u64 {
        self.width as u64 * self.height as u64
    }
}

/// Where the editor is: the parent window's rectangle in root coordinates, or the pointer's
/// position when there is no parent (a CLAP host opens the window before it hands one over).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Window(Rect),
    Pointer { x: i64, y: i64 },
}

/// `_NET_WORKAREA` (or `_NET_CURRENT_DESKTOP`) is set but cannot be read as one rectangle for
/// the current desktop. The X layer turns it into `None` (nothing greyed), like any X error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Malformed;

/// The current desktop's work area from `_NET_WORKAREA`'s CARDINAL values (four per desktop:
/// x, y, width, height; one rectangle spanning all monitors, minus panels) and
/// `_NET_CURRENT_DESKTOP` (`None` when that property is not set).
///
/// - the current desktop's four values → `Ok(Some(rect))`;
/// - no current desktop and exactly one rectangle → that one; several → `Ok(None)` (not known
///   which; the caller falls back to the monitor's own rectangle);
/// - no values, a count that is not a multiple of four, or a current desktop past the list →
///   `Err(Malformed)`.
///
/// "Property not set" is the caller's `None` work area and never reaches this function.
pub fn work_area(values: &[u32], current_desktop: Option<u32>) -> Result<Option<Rect>, Malformed> {
    let (rects, rest) = values.as_chunks::<4>();
    if rects.is_empty() || !rest.is_empty() {
        return Err(Malformed);
    }
    let rect = |desktop: usize| {
        rects
            .get(desktop)
            .map(|&[x, y, width, height]| Rect::new(x.into(), y.into(), width, height))
            .ok_or(Malformed)
    };
    match current_desktop {
        Some(desktop) => rect(usize::try_from(desktop).map_err(|_| Malformed)?).map(Some),
        None if rects.len() == 1 => rect(0).map(Some),
        None => Ok(None),
    }
}

/// The monitor the anchor is on. Monitors of zero width or height are skipped.
///
/// - a window: the monitor with the largest overlap (a tie: the first listed); no overlap with
///   any → `None`;
/// - a pointer: the first monitor that contains the point (edges half-open); none → `None`.
pub fn choose_monitor(monitors: &[Rect], anchor: Anchor) -> Option<Rect> {
    // An empty rectangle already overlaps and contains nothing; the filter states the rule.
    let mut candidates = monitors.iter().copied().filter(|m| !m.is_empty());
    match anchor {
        Anchor::Window(window) => {
            let mut best: Option<(Rect, u64)> = None;
            for monitor in candidates {
                let Some(overlap) = monitor.intersect(window) else {
                    continue;
                };
                let area = overlap.area();
                // Strictly larger only: an equal overlap keeps the earlier monitor.
                if best.is_none_or(|(_, best_area)| area > best_area) {
                    best = Some((monitor, area));
                }
            }
            best.map(|(monitor, _)| monitor)
        }
        Anchor::Pointer { x, y } => candidates.find(|m| m.contains(x, y)),
    }
}

/// The usable area `(width, height)` in physical px of the monitor the anchor is on
/// ([`choose_monitor`]): that monitor ∩ the work area; no work area, or an empty intersection →
/// the monitor's own rectangle. No monitor → `None`. Never larger than the chosen monitor.
pub fn usable_size(
    monitors: &[Rect],
    work_area: Option<Rect>,
    anchor: Anchor,
) -> Option<(u32, u32)> {
    let monitor = choose_monitor(monitors, anchor)?;
    let usable = work_area
        .and_then(|area| monitor.intersect(area))
        .unwrap_or(monitor);
    Some((usable.width, usable.height))
}

/// The usable size `(width, height)` in physical px of the monitor the editor is on: the
/// monitor under the parent window (`Some(id)`: the host's X11 parent) or, without a parent,
/// under the pointer, minus the desktop's panels (`_NET_WORKAREA`). `None` when anything fails
/// — no `DISPLAY`, a refused connection, no RandR 1.5, a bad window id, a malformed property —
/// and the caller then greys nothing.
///
/// **Caller's contract**: call it lazily on the editor's
/// window thread when the menu that needs it opens — never on the host's GUI thread (it blocks
/// for a connection and about seven round trips) and never on the audio thread (it allocates
/// and does socket I/O). Do not call it from a detached thread: one could outlive the unloaded
/// library. Each call opens its own connection and drops it before returning; nothing is cached,
/// so the parent's position is the one at call time.
///
/// Not on Linux: always `None`.
#[cfg(not(target_os = "linux"))]
pub fn usable_area(_parent: Option<u32>) -> Option<(u32, u32)> {
    None
}

/// The usable size `(width, height)` in physical px of the monitor the editor is on: the
/// monitor under the parent window (`Some(id)`: the host's X11 parent) or, without a parent,
/// under the pointer, minus the desktop's panels (`_NET_WORKAREA`). `None` when anything fails
/// — no `DISPLAY`, a refused connection, no RandR 1.5, a bad window id, a malformed property —
/// and the caller then greys nothing.
///
/// **Caller's contract**: call it lazily on the editor's
/// window thread when the menu that needs it opens — never on the host's GUI thread (it blocks
/// for a connection and about seven round trips) and never on the audio thread (it allocates
/// and does socket I/O). Do not call it from a detached thread: one could outlive the unloaded
/// library. Each call opens its own connection and drops it before returning; nothing is cached,
/// so the parent's position is the one at call time.
///
/// Read-only: the private module `x11` lists the requests it issues.
#[cfg(target_os = "linux")]
pub fn usable_area(parent: Option<u32>) -> Option<(u32, u32)> {
    let seen = x11::observe(parent)?;
    usable_size(&seen.monitors, seen.work_area, seen.anchor)
}

/// The thin X11 layer: no rule lives here, only the calls. Requests, all read-only:
/// `QueryExtension` (x11rb, once, for RandR), RandR `GetMonitors` on the root, `GetGeometry` +
/// `TranslateCoordinates` (the parent, at call time) or `QueryPointer` on the root (no parent),
/// `InternAtom` with `only_if_exists` (it never creates an atom) + `GetProperty` without delete
/// for `_NET_WORKAREA` and `_NET_CURRENT_DESKTOP`. It never creates, maps, configures or destroys
/// a window, changes a property, selects events, grabs or warps anything. The connection is
/// x11rb's pure-Rust `RustConnection` (never Xlib or x11-dl), dropped when `observe` returns.
#[cfg(target_os = "linux")]
mod x11 {
    use x11rb::connection::Connection as _;
    use x11rb::protocol::randr::ConnectionExt as _;
    use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt as _, Window};
    use x11rb::rust_connection::RustConnection;

    use super::{Anchor, Rect};

    /// `GetProperty`'s length in 32-bit units: room for 1024 desktops' work areas.
    const MAX_PROPERTY_LONGS: u32 = 4 * 1024;

    /// What the server answered, before the core's rules.
    #[derive(Debug)]
    pub(super) struct Seen {
        pub(super) monitors: Vec<Rect>,
        pub(super) work_area: Option<Rect>,
        pub(super) anchor: Anchor,
    }

    pub(super) fn observe(parent: Option<u32>) -> Option<Seen> {
        let (conn, screen) = x11rb::connect(None).ok()?;
        let default_root = conn.setup().roots.get(screen)?.root;
        let (root, anchor) = match parent {
            Some(window) => {
                let geometry = conn.get_geometry(window).ok()?.reply().ok()?;
                let origin = conn
                    .translate_coordinates(window, geometry.root, 0, 0)
                    .ok()?
                    .reply()
                    .ok()?;
                let rect = Rect::new(
                    origin.dst_x.into(),
                    origin.dst_y.into(),
                    geometry.width.into(),
                    geometry.height.into(),
                );
                (geometry.root, Anchor::Window(rect))
            }
            None => {
                let pointer = conn.query_pointer(default_root).ok()?.reply().ok()?;
                let point = Anchor::Pointer {
                    x: pointer.root_x.into(),
                    y: pointer.root_y.into(),
                };
                (pointer.root, point)
            }
        };
        let monitors = conn
            .randr_get_monitors(root, true)
            .ok()?
            .reply()
            .ok()?
            .monitors
            .iter()
            .map(|m| Rect::new(m.x.into(), m.y.into(), m.width.into(), m.height.into()))
            .collect();
        let work_area = current_work_area(&conn, root)?;
        Some(Seen {
            monitors,
            work_area,
            anchor,
        })
    }

    /// `Some(None)`: no work area published (no EWMH window manager). `None`: an X error or a
    /// malformed property.
    fn current_work_area(conn: &RustConnection, root: Window) -> Option<Option<Rect>> {
        let Some(workarea) = atom(conn, b"_NET_WORKAREA")? else {
            return Some(None);
        };
        let Some(values) = cardinals(conn, root, workarea)? else {
            return Some(None);
        };
        let current = match atom(conn, b"_NET_CURRENT_DESKTOP")? {
            Some(property) => match cardinals(conn, root, property)? {
                Some(desktop) => Some(*desktop.first()?),
                None => None,
            },
            None => None,
        };
        super::work_area(&values, current).ok()
    }

    /// `InternAtom` with `only_if_exists`: `Some(None)` when the server has no such atom.
    fn atom(conn: &RustConnection, name: &[u8]) -> Option<Option<Atom>> {
        let reply = conn.intern_atom(true, name).ok()?.reply().ok()?;
        Some((reply.atom != x11rb::NONE).then_some(reply.atom))
    }

    /// `GetProperty` (no delete) of a CARDINAL / 32 property on the root: `Some(None)` when it is
    /// not set; `None` on an error or another type or format.
    fn cardinals(conn: &RustConnection, root: Window, property: Atom) -> Option<Option<Vec<u32>>> {
        let reply = conn
            .get_property(
                false,
                root,
                property,
                AtomEnum::CARDINAL,
                0,
                MAX_PROPERTY_LONGS,
            )
            .ok()?
            .reply()
            .ok()?;
        if reply.type_ == x11rb::NONE {
            return Some(None);
        }
        if reply.type_ != u32::from(AtomEnum::CARDINAL) {
            return None;
        }
        Some(Some(reply.value32()?.collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one live probe and the only test that opens an
    /// X connection: read-only requests only (see `x11`), no window, the pointer is only read.
    /// Run once by hand: `cargo test -p sauceeq-plugin screen -- --ignored --nocapture`.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "opens a read-only X connection; run by hand"]
    fn live_probe_read_only() {
        let seen = x11::observe(None);
        println!("seen (monitors, work area, pointer): {seen:#?}");
        if let Some(seen) = &seen {
            println!(
                "chosen monitor: {:?}",
                choose_monitor(&seen.monitors, seen.anchor)
            );
        }
        println!("usable_area(None) = {:?}", usable_area(None));
    }

    // Monitor layouts.
    const FULL_HD: Rect = Rect::new(0, 0, 1920, 1080);
    /// 2560 × 1440 left of 1920 × 1080, top edges aligned.
    const LEFT_QHD: Rect = Rect::new(0, 0, 2560, 1440);
    const RIGHT_HD: Rect = Rect::new(2560, 0, 1920, 1080);
    /// The window at the reference size (1187 × 712 UI units at 100 %).
    const W: u32 = 1187;
    const H: u32 = 712;

    fn window(x: i64, y: i64) -> Anchor {
        Anchor::Window(Rect::new(x, y, W, H))
    }

    // ---- one monitor with a 40 px panel ----

    #[test]
    fn one_monitor_bottom_panel() {
        let wa = Some(Rect::new(0, 0, 1920, 1040));
        assert_eq!(
            usable_size(&[FULL_HD], wa, window(100, 100)),
            Some((1920, 1040))
        );
        assert_eq!(
            usable_size(&[FULL_HD], wa, Anchor::Pointer { x: 500, y: 500 }),
            Some((1920, 1040))
        );
    }

    #[test]
    fn one_monitor_top_panel_and_no_work_area() {
        let top = Some(Rect::new(0, 40, 1920, 1040));
        assert_eq!(
            usable_size(&[FULL_HD], top, window(0, 40)),
            Some((1920, 1040))
        );
        // No work area known (no EWMH window manager): the monitor's own rectangle.
        assert_eq!(
            usable_size(&[FULL_HD], None, window(0, 40)),
            Some((1920, 1080))
        );
    }

    // ---- two monitors side by side ----

    /// One desktop over both monitors with a 40 px bottom panel on the taller one: the
    /// bounding box 4480 × 1440 minus a 40 px bottom strut.
    const TWO_WA: Option<Rect> = Some(Rect::new(0, 0, 4480, 1400));
    const TWO: [Rect; 2] = [LEFT_QHD, RIGHT_HD];

    #[test]
    fn two_monitors_parent_on_each() {
        assert_eq!(
            usable_size(&TWO, TWO_WA, window(200, 300)),
            Some((2560, 1400))
        );
        assert_eq!(
            usable_size(&TWO, TWO_WA, window(3000, 200)),
            Some((1920, 1080))
        );
        assert_eq!(choose_monitor(&TWO, window(200, 300)), Some(LEFT_QHD));
        assert_eq!(choose_monitor(&TWO, window(3000, 200)), Some(RIGHT_HD));
    }

    #[test]
    fn two_monitors_straddling_larger_overlap_wins() {
        // 700 px on the left monitor, 487 px on the right.
        assert_eq!(
            usable_size(&TWO, TWO_WA, window(1860, 100)),
            Some((2560, 1400))
        );
        // 400 px on the left, 787 px on the right.
        assert_eq!(
            usable_size(&TWO, TWO_WA, window(2160, 100)),
            Some((1920, 1080))
        );
        // Straddling the bottom of the right monitor: 1920 × 1080 overlaps 1187 × 80 of a
        // window at y = 1000, the left monitor nothing (x ≥ 2560).
        assert_eq!(choose_monitor(&TWO, window(2600, 1000)), Some(RIGHT_HD));
    }

    #[test]
    fn two_monitors_tie_takes_first_listed() {
        // 1000 px wide window, 500 px on each, both overlaps 500 × 712.
        let tie = Anchor::Window(Rect::new(2060, 0, 1000, H));
        assert_eq!(choose_monitor(&TWO, tie), Some(LEFT_QHD));
        assert_eq!(choose_monitor(&[RIGHT_HD, LEFT_QHD], tie), Some(RIGHT_HD));
    }

    #[test]
    fn two_monitors_parent_outside_both() {
        // Right of everything.
        assert_eq!(usable_size(&TWO, TWO_WA, window(5000, 0)), None);
        // Inside the bounding box but below the shorter right monitor.
        assert_eq!(usable_size(&TWO, TWO_WA, window(2600, 1100)), None);
        // Touching an edge is not an overlap: the window ends exactly where the monitor starts.
        assert_eq!(
            choose_monitor(&[RIGHT_HD], window(2560 - i64::from(W), 0)),
            None
        );
    }

    #[test]
    fn two_monitors_pointer_on_each() {
        let p = |x, y| Anchor::Pointer { x, y };
        assert_eq!(usable_size(&TWO, TWO_WA, p(100, 100)), Some((2560, 1400)));
        assert_eq!(usable_size(&TWO, TWO_WA, p(3000, 500)), Some((1920, 1080)));
        // Edges are half-open: x = 2560 is the right monitor's first column.
        assert_eq!(choose_monitor(&TWO, p(2559, 0)), Some(LEFT_QHD));
        assert_eq!(choose_monitor(&TWO, p(2560, 0)), Some(RIGHT_HD));
        assert_eq!(choose_monitor(&TWO, p(4479, 1079)), Some(RIGHT_HD));
        // Not contained: past the right edge, below the right monitor, negative.
        assert_eq!(choose_monitor(&TWO, p(4480, 0)), None);
        assert_eq!(choose_monitor(&TWO, p(3000, 1080)), None);
        assert_eq!(choose_monitor(&TWO, p(-1, 0)), None);
    }

    // ---- negative origins ----

    #[test]
    fn monitor_at_negative_origin() {
        let left = Rect::new(-1920, -200, 1920, 1080);
        let monitors = [left, LEFT_QHD];
        assert_eq!(
            usable_size(&monitors, None, window(-1500, 0)),
            Some((1920, 1080))
        );
        assert_eq!(
            usable_size(&monitors, None, Anchor::Pointer { x: -1, y: -200 }),
            Some((1920, 1080))
        );
        assert_eq!(
            usable_size(&monitors, None, Anchor::Pointer { x: 0, y: 0 }),
            Some((2560, 1440))
        );
        // A work area that covers only part of the negative monitor clips it.
        let wa = Some(Rect::new(-1920, 0, 4480, 1440));
        assert_eq!(
            usable_size(&monitors, wa, window(-1500, 0)),
            Some((1920, 880))
        );
    }

    #[test]
    fn parent_partly_off_screen() {
        // Dragged half off the left edge of the root: still on the monitor.
        assert_eq!(
            usable_size(&[FULL_HD], None, window(-600, -100)),
            Some((1920, 1080))
        );
        // Entirely off it.
        assert_eq!(usable_size(&[FULL_HD], None, window(-1187, 0)), None);
    }

    // ---- zero sizes, empty lists ----

    #[test]
    fn no_monitor() {
        assert_eq!(usable_size(&[], TWO_WA, window(0, 0)), None);
        assert_eq!(usable_size(&[], None, Anchor::Pointer { x: 0, y: 0 }), None);
    }

    #[test]
    fn zero_size_monitors_skipped() {
        let flat = Rect::new(0, 0, 1920, 0);
        let thin = Rect::new(0, 0, 0, 1080);
        assert_eq!(usable_size(&[flat, thin], None, window(0, 0)), None);
        assert_eq!(
            usable_size(&[flat, thin], None, Anchor::Pointer { x: 0, y: 0 }),
            None
        );
        // A zero-size monitor listed first does not shadow the real one.
        assert_eq!(
            choose_monitor(&[thin, FULL_HD], Anchor::Pointer { x: 0, y: 0 }),
            Some(FULL_HD)
        );
        assert_eq!(
            choose_monitor(&[flat, FULL_HD], window(0, 0)),
            Some(FULL_HD)
        );
        // A parent of zero size overlaps nothing.
        let empty = Anchor::Window(Rect::new(10, 10, 0, 0));
        assert_eq!(choose_monitor(&[FULL_HD], empty), None);
    }

    // ---- work area that does not touch the chosen monitor ----

    #[test]
    fn work_area_off_the_chosen_monitor() {
        // Only the left monitor's area is listed; the window is on the right one.
        let left_only = Some(Rect::new(0, 0, 2560, 1400));
        assert_eq!(
            usable_size(&TWO, left_only, window(3000, 0)),
            Some((1920, 1080))
        );
        // Far away, and of zero size: the monitor's own rectangle.
        let far = Some(Rect::new(10_000, 10_000, 100, 100));
        assert_eq!(usable_size(&TWO, far, window(3000, 0)), Some((1920, 1080)));
        let zero = Some(Rect::new(2600, 10, 0, 0));
        assert_eq!(usable_size(&TWO, zero, window(3000, 0)), Some((1920, 1080)));
        // Touching only along an edge is empty too.
        let edge = Some(Rect::new(0, 1080, 4480, 360));
        assert_eq!(
            usable_size(&[RIGHT_HD], edge, window(3000, 0)),
            Some((1920, 1080))
        );
    }

    // ---- _NET_WORKAREA parsing ----

    #[test]
    fn work_area_current_desktop() {
        let one = [0, 0, 1920, 1040];
        assert_eq!(
            work_area(&one, Some(0)),
            Ok(Some(Rect::new(0, 0, 1920, 1040)))
        );
        let two = [0, 0, 1920, 1040, 0, 32, 1920, 1048];
        assert_eq!(
            work_area(&two, Some(1)),
            Ok(Some(Rect::new(0, 32, 1920, 1048)))
        );
        assert_eq!(
            work_area(&two, Some(0)),
            Ok(Some(Rect::new(0, 0, 1920, 1040)))
        );
        // Unsigned coordinates beyond i32 stay as they are.
        assert_eq!(
            work_area(&[u32::MAX, 7, 10, 20], Some(0)),
            Ok(Some(Rect::new(4_294_967_295, 7, 10, 20)))
        );
    }

    #[test]
    fn work_area_without_current_desktop() {
        // One rectangle: unambiguous.
        assert_eq!(
            work_area(&[0, 0, 1920, 1040], None),
            Ok(Some(Rect::new(0, 0, 1920, 1040)))
        );
        // Several and no current desktop: not known which, so no work area.
        assert_eq!(
            work_area(&[0, 0, 1920, 1040, 0, 0, 1920, 1000], None),
            Ok(None)
        );
    }

    #[test]
    fn work_area_malformed() {
        assert_eq!(work_area(&[], Some(0)), Err(Malformed));
        assert_eq!(work_area(&[], None), Err(Malformed));
        assert_eq!(work_area(&[0, 0, 1920], Some(0)), Err(Malformed));
        assert_eq!(work_area(&[0, 0, 1920, 1040, 5], Some(0)), Err(Malformed));
        // The current desktop has no rectangle.
        assert_eq!(work_area(&[0, 0, 1920, 1040], Some(1)), Err(Malformed));
        assert_eq!(
            work_area(&[0, 0, 1920, 1040], Some(u32::MAX)),
            Err(Malformed)
        );
    }

    // ---- seeded sweep: no panic, never larger than the chosen monitor ----

    /// splitmix64: deterministic, no dependency.
    struct Rng(u64);
    impl Rng {
        fn next_u64(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }
        /// Mostly screen-like numbers, sometimes the extremes.
        fn coord(&mut self) -> i64 {
            match self.next_u64() % 8 {
                0 => i64::MIN,
                1 => i64::MAX,
                2 => self.next_u64() as i64,
                3 => i64::from(i16::MIN) + (self.next_u64() % 3) as i64,
                4 => i64::from(i16::MAX) - (self.next_u64() % 3) as i64,
                _ => (self.next_u64() % 8000) as i64 - 4000,
            }
        }
        fn size(&mut self) -> u32 {
            match self.next_u64() % 8 {
                0 => 0,
                1 => u32::MAX,
                2 => u32::from(u16::MAX),
                3 => self.next_u64() as u32,
                _ => (self.next_u64() % 4000) as u32,
            }
        }
        fn rect(&mut self) -> Rect {
            Rect::new(self.coord(), self.coord(), self.size(), self.size())
        }
    }

    #[test]
    fn seeded_sweep_never_panics_never_exceeds_monitor() {
        let mut rng = Rng(0x5A0C_E0E0_2026_1115);
        let mut answered = 0_u32;
        for _ in 0..20_000 {
            let monitors: Vec<Rect> = (0..rng.next_u64() % 5).map(|_| rng.rect()).collect();
            let wa = (!rng.next_u64().is_multiple_of(3)).then(|| rng.rect());
            let anchor = if rng.next_u64().is_multiple_of(2) {
                Anchor::Window(rng.rect())
            } else {
                Anchor::Pointer {
                    x: rng.coord(),
                    y: rng.coord(),
                }
            };
            let chosen = choose_monitor(&monitors, anchor);
            let result = usable_size(&monitors, wa, anchor);
            assert_eq!(
                chosen.is_some(),
                result.is_some(),
                "{monitors:?} {wa:?} {anchor:?}"
            );
            if let (Some(m), Some((w, h))) = (chosen, result) {
                assert!(monitors.contains(&m));
                assert!((1..=m.width).contains(&w), "{m:?} -> {w}");
                assert!((1..=m.height).contains(&h), "{m:?} -> {h}");
                answered += 1;
            }
        }
        // The sweep exercises the answering path, not only `None` (the seed is fixed: 783 of
        // the 20 000 cases answer).
        assert!(answered > 500, "only {answered} answers");
    }
}
