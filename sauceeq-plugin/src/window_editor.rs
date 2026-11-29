//! SauceEQ's own `Editor` wrapper: the resizable window for CLAP and VST3.
//!
//! nice-plug-iced's editor keeps one `IcedEditorState` per instance, made at init, reports its
//! size without the zoom and enforces a minimum through baseview. [`WindowEditor`] sits in
//! front of it instead:
//!
//! - **The size is the model's** ([`WindowModel`], over `sauceeq_ui::window::WindowState`):
//!   [`Editor::size`] is the model's physical size, rounded to whole px (half away from zero:
//!   1187 × 1.5 = 1780.5 → 1781).
//! - **Resizable, no aspect lock, no baseview minimum** ([`RESIZE_HINT`]:
//!   baseview fixes a minimum at creation and would clamp later plug-in resizes with it). The
//!   minimum is held by [`EditorHandle::adjust_size`] (CLAP `gui_adjust_size`, VST3
//!   `checkSizeConstraint`: `MIN_UI_SIZE` × the live effective scale, at most the ceiling) and by
//!   the model, which clamps every size that enters. A host that never asks (Ardour's VST3 X11
//!   path skips `checkSizeConstraint`) can still hand the window a smaller
//!   frame: the layout stays at the minimum, drawn from the top-left ([`AtLeast`]), and the
//!   frame clips its right and bottom edges.
//! - **The ceiling**: every host size is clamped to 8192 physical px per
//!   side before it reaches the window.
//! - **A fresh inner editor per open** ([`Opener`]): its state and settings carry the model's
//!   size and zoom, so a reopened window comes back at the model's size, at today's system scale.
//! - **Every `EditorHandle` method is forwarded**; `set_parent` also records
//!   the parent window, which the monitor query (`crate::screen::usable_area`) needs later.
//! - **The system scale** is the one baseview draws at. baseview's rule
//!   (`bv/platform/x11/sizing.rs:136-170`): the desktop's Xft.dpi ÷ 96 when it is set, read once
//!   when the window is made; otherwise the host's suggestion (`spawn`'s fallback, then each
//!   `set_fallback_scale_factor`); otherwise 1.0. Each `spawn` reads the desktop's scale the same
//!   way ([`Opener::desktop_scale`]), so a host scale is taken only where baseview takes it, in
//!   either order (a CLAP `set_scale` after `gui_create`). The window
//!   then reports the scale it was made at and every later one (`crate::editor`), which wins.
//!   The host-thread `baseview::Window::size().scale_factor` is not used: baseview stores it once
//!   at creation (`sizing.rs:248-257`), so it goes stale when a later suggestion is taken. Before
//!   any window exists (VST3 `getSize` before `attached`) the last known scale is used, 1.0 at
//!   first: a known gap.
//!
//! - **The restore**: before an open, and in `size`
//!   while no window is open (VST3 asks before `attached`), the saved session's window keys
//!   ([`Opener::session`]) are compared with the model; a session the model does not hold yet (a
//!   new instance, a session loaded since) is restored — per field, the session, else the
//!   new-instance default for the desktop's scale ([`Opener::defaults`]), else 1312 × 668 — at
//!   the desktop's scale read first, so a saved size is clamped at the scale it opens at.
//!
//! - **A choice asks the host**. Ardour
//!   embeds the window in a GtkSocket, which redirects the window's own resize and answers it at
//!   the old size, so baseview never asks the host (`bv/x11/sizing.rs:51-77`). A user's step or
//!   size choice ([`WindowModel::ask_host`]) therefore asks the host itself: the window thread
//!   stores the chosen physical size in a latest-only slot and wakes the host's main thread
//!   through the host's own caller; the next [`EditorHandle::host_main_thread_callback`] sends
//!   it as `request_resize(Size::Physical(..))` after the inner handle has drained baseview's own
//!   messages. The host callbacks ride in this editor's own window type ([`HostedWindow`]),
//!   which the wrappers keep on the thread that spawned it; baseview gets forwarding adapters. A
//!   refusal, or the callbacks busy (only reachable re-entrantly), drops the ask: no retry (
//!   `PluginBackend`'s choice wait records what the window kept). While an ask is in flight, a
//!   baseview request for another size is not forwarded (the echo guard, [`HostLink`]).
//!
//! - **Ardour's floor**. Ardour's VST3 X11 window keeps `_req_*` as the frame's minimum: it is
//!   the socket's requisition, which GTK hands the window manager whenever the socket's size is
//!   asked again. `_req_*` is set from `getSize` when the window is realized
//!   (`vst3_x11_plugin_ui.cc:63-93`) and in `resize_callback`, Ardour's answer to every
//!   `resizeView`: before Ardour 9.10 (:124-145) only when `canResize` is false (then the socket is
//!   asked again; when true the toplevel is resized), from 9.10 on (:124-146) always, first. The
//!   socket is also asked again whenever the embedded window resizes itself (its
//!   `ConfigureRequest`, `gtksocket-x11.c:468-488`), which baseview does at every host
//!   `set_size`, and `resizeView` calls `onSize` right after the callback
//!   (`vst3_plugin.cc:3469-3474`). So a window opened large could never be made smaller, and from
//!   9.10 on every size the plug-in asks for becomes the minimum. In Ardour and its sister builds
//!   (VST3 only, the process's executable, [`Opener::floor_host`]):
//!   - **The floor ask** is `request_resize(F)`, F = `MIN_UI_SIZE` × min(1.0, the system scale
//!     the window is made at) in whole px, rounded up as [`WindowModel::adjusted`] rounds; nothing
//!     when the window is at F. While F flies [`Editor::resize_hint`] answers not resizable, so
//!     `resize_callback` only sets `_req_*` to F and the frame does not move; the `set_size(F)`
//!     Ardour makes next (exactly F, through this open's handle) is swallowed — not forwarded,
//!     the echo guard and the model untouched — and ends the flight, as does the handle's drop (a
//!     task still queued is skipped for a closed editor). Any other `set_size` goes the normal
//!     way. Each `spawn` posts one right after the window is made.
//!   - **A floor ask follows every choice.** The choice's own `resizeView(C)` must meet
//!     `canResize` true or the frame does not move, so F is not posted with it: it is posted at
//!     the host's first `set_size` at the choice in flight ([`HostLink::host_sized`]: the `onSize`
//!     inside `resizeView(C)`), once per choice sent, after the inner window and the model took C
//!     (C = F: nothing). nice-plug runs a task posted during a pass in the same pass
//!     (`view.rs:843-851`), so F follows C before GTK's idle hands the minimum on. None while a
//!     floor ask still flies: that is the open's, which the host never ran (below), and the
//!     not-resizable answer stays until the close. A refused post ends the flight.
//!   - **baseview's own requests are never forwarded** (and are not an error, which makes
//!     baseview resize back). In Ardour the socket resizes the embedded window in its allocate
//!     handler before `onSize`; when that `ConfigureNotify` reaches baseview first, baseview takes
//!     it for its own change (`bv/x11/sizing.rs:31-80`) and asks the host for the size the host
//!     just gave. The echo carries nothing the host lacks — the host gives every size but a
//!     choice, and a choice asks the host itself — and from 9.10 on each forwarded echo would
//!     raise the minimum to the frame. The echo guard stays for the other hosts.
//!
//!   **No timeout**: one firing before Ardour ran the task would end the
//!   flight early — the window manager holds Ardour's resize at the minimum already set, so the
//!   frame and `_req_*` stay, but the `set_size(F)` that follows is no longer swallowed: the
//!   model takes the minimum while the frame keeps its size, and the session keys and the
//!   default are written with it. A host that never runs the task keeps today's floor and a
//!   not-resizable answer until the window closes. **The floor is never raised**: after a step
//!   up a host drag may go below `MIN_UI_SIZE` × the scale, and the layout stays at its minimum, clipped
//!   ([`AtLeast`]). A host scale change during the flight cannot happen: Ardour sends a content
//!   scale only through Presonus `IPlugInViewScaling`, which nice-plug does not implement, and
//!   baseview reads Xft.dpi once. Re-entry: nice-plug calls `canResize` inside the editor lock
//!   `spawn` runs in, so nothing in `spawn` may make the host call back; the post only queues a
//!   task on Ardour's `IRunLoop`. nice-plug runs a task on the spot only when that queue (4096)
//!   is full, and then skips it as the editor is not open yet: the flight stays until the close
//!   (accepted). After a choice the post is made from `set_size` with no lock held. Were the
//!   queue full at the choice, nice-plug would run the choice on the spot, inside the send that
//!   holds the callbacks: the floor ask is then not posted and the minimum stays at the choice
//!   until the next choice or open (accepted).
//!
//! Threads: the host's GUI thread calls `size`, `adjust_size`, `set_size` and `spawn` (which post
//! the floor ask), `host_main_thread_callback` (the only place the host's `request_resize` is
//! called for a choice's ask) and the rest; the window thread reports opens and resizes, stores
//! an ask and wakes the host's main thread (`call_main_thread` posts and never waits). The
//! model's lock is never held while calling into the inner editor or its window, nor across a
//! host call: the host's `set_size` and `spawn` wait on the window thread, which takes the same
//! lock to report the resize or the open. `resize_hint` (the host's `canResize`) takes the
//! model's lock and nothing else; the floor flight is set and cleared under it, and the lock is
//! released before the floor ask is posted. No audio-thread code is here.

use std::cell::{Cell, RefCell};
use std::error::Error;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::{self, NativeSize};
use nice_plug::editor::{
    Editor, EditorHandle, HostCallbacks, HostMainThreadCaller, HostMethods, Modifiers,
    ParentWindowHandle, ResizeHint, SpawnedEditor, VirtualKeyCode,
};
use nice_plug::plugin::TrackInfo;
use nice_plug::prelude::PluginApi;
use nice_plug_iced::iced::advanced::layout::{self, Layout};
use nice_plug_iced::iced::advanced::widget::{Operation, Tree, Widget};
use nice_plug_iced::iced::advanced::{Clipboard, Shell, mouse, overlay, renderer};
use nice_plug_iced::iced::core::{Element, Event, Length, Rectangle, Size, Vector};
use sauceeq_ui::window::{
    CEILING_PX, MIN_UI_SIZE, PhysicalSize, Saved, Scaling, SystemScale, UiSize, WindowState,
    resolve,
};

use crate::backend::CHOICE_WAIT;

/// The host may resize the window on both axes, with no aspect lock and no minimum handed to
/// baseview ("drag the window edges to any size you like").
/// The minimum and aspect are SauceEQ's: should either change, only this hint and
/// `MIN_UI_SIZE` change.
pub const RESIZE_HINT: ResizeHint = ResizeHint::resizable();

/// The model the wrapper, the window and (later) the size list share for one plug-in instance.
#[derive(Debug)]
pub struct WindowModel {
    inner: Mutex<Model>,
}

#[derive(Debug)]
struct Model {
    state: WindowState,
    /// The UI size last asked for, before the ceiling clamped it: a system scale that clamped it
    /// provisionally does not lose it (the part A review: "`rescaled` clamps destructively").
    wanted: UiSize,
    /// The scale the host suggested to the open window (`spawn`'s fallback, then
    /// `set_fallback_scale_factor`).
    host_scale: Option<f64>,
    /// The desktop's scale for the open window (Xft.dpi ÷ 96), read when it was spawned: baseview
    /// then ignores the host's suggestion, so the model does too (`bv/sizing.rs:117-120`). `None`:
    /// the desktop sets none, the host's suggestion governs.
    desktop: Option<f64>,
    /// The host's parent window (X11 id), from `spawn` or `set_parent`.
    parent: Option<u32>,
    /// The saved session the state was restored from, until a resize or a choice
    /// changes it: the same session is not restored twice.
    restored: Option<Saved>,
    /// Windows open now (spawned, their handle not yet dropped): no restore while one is.
    open_windows: usize,
    /// The last open window's route to the host (review C6: made in `spawn` from its
    /// `HostMethods`, gone when its handle drops); `None`: a choice asks nothing.
    host: Option<Arc<HostAsk>>,
    /// The floor ask in flight (module docs "Ardour's floor"): its size in whole px and the open
    /// it belongs to (that open's route, compared by pointer). `None`: none flies.
    floor: Option<(NativeSize<u32>, Arc<HostAsk>)>,
}

impl WindowModel {
    /// A model at `size` (UI units) at the monitor's default, system scale 1.0 until a window
    /// reports its own.
    #[must_use]
    pub fn new(size: UiSize) -> Self {
        Self::from_saved(Saved {
            width: Some(size.width),
            height: Some(size.height),
            scaling: None,
        })
    }

    /// A model at the saved size and scaling, system scale 1.0 until a window reports its own.
    #[must_use]
    pub fn from_saved(saved: Saved) -> Self {
        let state = resolve(saved, Saved::default(), SystemScale::new(1.0));
        Self {
            inner: Mutex::new(Model {
                state,
                wanted: state.size(),
                host_scale: None,
                desktop: None,
                parent: None,
                restored: None,
                open_windows: 0,
                host: None,
                floor: None,
            }),
        }
    }

    /// Whether `session` (the saved session's window keys now) is one the model does not hold
    /// yet: neither the one it was last restored from nor its own state's (the keys the backend
    /// writes). A new instance's empty session is restored once, from the defaults.
    #[must_use]
    pub fn needs_restore(&self, session: &Saved) -> bool {
        let m = self.lock();
        let values = m.state.session_values();
        let current =
            Saved::from_session(|k| values.iter().find(|(key, _)| *key == k).map(|v| v.1));
        m.restored.as_ref() != Some(session) && *session != current
    }

    /// Restores the window (precedence per field: `session` > `defaults` > 1312 × 668
    /// at the monitor's default) at the scale baseview will draw it at: `scale` when the caller
    /// knows it (the desktop's Xft.dpi ÷ 96 read before sizing, so a saved size is clamped at the
    /// scale it opens at, else the host's suggestion for this open), else the host's last
    /// suggestion, else 1.0. `defaults` (the settings file's entry for that scale) is called only
    /// when the session lacks a key, outside the lock.
    pub fn restore(
        &self,
        session: Saved,
        scale: Option<f64>,
        defaults: impl FnOnce(SystemScale) -> Saved,
    ) {
        let system = {
            let m = self.lock();
            SystemScale::new(scale.or(m.host_scale).unwrap_or(1.0))
        };
        let complete =
            session.width.is_some() && session.height.is_some() && session.scaling.is_some();
        let file = if complete {
            Saved::default()
        } else {
            defaults(system)
        };
        let mut m = self.lock();
        m.state = resolve(session, file, system);
        m.wanted = UiSize {
            width: session.width.or(file.width).unwrap_or(m.state.size().width),
            height: session
                .height
                .or(file.height)
                .unwrap_or(m.state.size().height),
        };
        m.restored = Some(session);
    }

    /// The user chose `scaling` (`ParamBackend::choose_step`): the same UI size at it; `None`
    /// (nothing changes) past the ceiling.
    pub fn choose_scaling(&self, scaling: Scaling) -> Option<WindowState> {
        let mut m = self.lock();
        let state = m.state.with_scaling(scaling)?;
        m.state = state;
        m.restored = None;
        Some(state)
    }

    /// The user chose `size` UI units (`ParamBackend::choose_size`), clamped.
    pub fn choose_size(&self, size: UiSize) -> WindowState {
        let mut m = self.lock();
        m.set_size(size);
        m.restored = None;
        m.state
    }

    /// The window kept `size` physical px after a choice (the host did not follow it): the UI
    /// size becomes it ÷ the effective scale, at the chosen scaling.
    pub fn window_kept(&self, size: PhysicalSize) -> WindowState {
        let mut m = self.lock();
        let s = m.state.effective_scale();
        m.set_size(UiSize {
            width: size.width / s,
            height: size.height / s,
        });
        m.state
    }

    /// A user's choice took `state` (`PluginBackend`'s `choose_step` / `choose_size` only, review
    /// C12): the open window's host is asked for its physical size, whole px as [`Editor::size`]
    /// reports it, captured now (C4). Runs on the window thread: the ask goes into a latest-only
    /// slot and the host's main thread is woken; the host is asked from there
    /// ([`EditorHandle::host_main_thread_callback`]). Neither the model's lock nor the slot's is
    /// held while the host's caller runs. No window open with a host route: nothing (C6).
    pub fn ask_host(&self, state: &WindowState) {
        let host = {
            let m = self.lock();
            m.host.clone()
        };
        let Some(host) = host else {
            return;
        };
        let ask = Ask {
            size: whole_px(state.physical_size()),
            scale: state.system().get(),
        };
        *unpoisoned(&host.slot) = Some(ask);
        host.wake();
    }

    /// Whether a window is open now.
    fn is_open(&self) -> bool {
        self.lock().open_windows > 0
    }

    fn lock(&self) -> MutexGuard<'_, Model> {
        // A panic while the lock was held leaves plain data behind: keep using it.
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The model as it is now.
    #[must_use]
    pub fn state(&self) -> WindowState {
        self.lock().state
    }

    /// The host's parent window, if one was given (X11 only).
    #[must_use]
    pub fn parent(&self) -> Option<u32> {
        self.lock().parent
    }

    /// The window reports its system scale when it opens: `raw` is what baseview uses.
    pub fn window_opened(&self, raw: f64) -> WindowState {
        let mut m = self.lock();
        m.rescale(SystemScale::new(raw));
        m.state
    }

    /// The window was resized to `size` UI units at system scale `raw` (its `Resized`).
    pub fn window_resized(&self, raw: f64, size: UiSize) -> WindowState {
        let mut m = self.lock();
        m.rescale(SystemScale::new(raw));
        m.set_size(size);
        m.state
    }

    /// The host suggests a scale to the open window (`set_fallback_scale_factor`): the model
    /// takes the scale baseview draws at after it, the desktop's where one is set.
    fn host_suggested(&self, raw: f64) {
        let mut m = self.lock();
        m.host_scale = Some(raw);
        let scale = m.baseview_scale();
        m.rescale(scale);
    }

    /// The host resized the window's frame to `size` physical px (`set_size`): the model takes it
    /// ÷ the effective scale, clamped. Returns the size the window is given: the host's, at most
    /// the ceiling per side.
    fn host_resized(&self, size: NativeSize<u32>) -> NativeSize<u32> {
        let size = NativeSize::new(ceiling(size.width), ceiling(size.height));
        let mut m = self.lock();
        let s = m.state.effective_scale();
        m.set_size(UiSize {
            width: f64::from(size.width) / s,
            height: f64::from(size.height) / s,
        });
        size
    }

    /// The model's physical size in whole px.
    #[must_use]
    pub fn native_size(&self) -> NativeSize<u32> {
        whole_px(self.lock().state.physical_size())
    }

    /// The closest size the window takes to `size` (physical px): at least `MIN_UI_SIZE` × the
    /// effective scale, rounded up to whole px, and at most the ceiling, per side.
    #[must_use]
    pub fn adjusted(&self, size: NativeSize<u32>) -> NativeSize<u32> {
        let s = self.lock().state.effective_scale();
        let side = |requested: u32, min: f64| {
            let min = at_least_px(min * s).min(CEILING_PX);
            f64::from(requested).clamp(min, CEILING_PX) as u32
        };
        NativeSize::new(
            side(size.width, MIN_UI_SIZE.width),
            side(size.height, MIN_UI_SIZE.height),
        )
    }

    /// Starts `open`'s floor flight (module docs "Ardour's floor") and returns the floor to ask
    /// for: `MIN_UI_SIZE` × the lowest effective scale the window can reach — min(1.0, its
    /// system scale), as no step is below 100 % — rounded up to whole px as
    /// [`WindowModel::adjusted`] rounds. `None`, and no flight, when the window opens at it.
    fn start_floor(&self, open: &Arc<HostAsk>) -> Option<Ask> {
        self.lock().start_floor(open)
    }

    /// Starts `open`'s floor flight after a choice the host has just sized the window to, as
    /// [`WindowModel::start_floor`] does; `None`, and nothing changed, while a floor ask still
    /// flies (the open's, which the host never ran: module docs "No timeout").
    fn follow_floor(&self, open: &Arc<HostAsk>) -> Option<Ask> {
        let mut m = self.lock();
        if m.floor.is_some() {
            return None;
        }
        m.start_floor(open)
    }

    /// Ends `open`'s floor flight, if it is the one flying (a refused post, the window closed).
    fn end_floor(&self, open: &Arc<HostAsk>) {
        let mut m = self.lock();
        if m.floor
            .as_ref()
            .is_some_and(|(_, mine)| Arc::ptr_eq(mine, open))
        {
            m.floor = None;
        }
    }

    /// The host sized `open`'s window to `size`: whether that is the echo of its floor ask
    /// (exactly the floor, while it flies), which ends the flight.
    fn floor_echo(&self, open: &Arc<HostAsk>, size: NativeSize<u32>) -> bool {
        let mut m = self.lock();
        let echo = m
            .floor
            .as_ref()
            .is_some_and(|(floor, mine)| *floor == size && Arc::ptr_eq(mine, open));
        if echo {
            m.floor = None;
        }
        echo
    }

    /// Whether a floor ask flies now.
    fn floor_flying(&self) -> bool {
        self.lock().floor.is_some()
    }

    /// The size (UI units) and zoom the model has now (the template editor's, before any window).
    fn size_and_zoom(&self) -> (UiSize, f64) {
        let m = self.lock();
        (m.state.size(), m.state.zoom())
    }

    /// A window is about to be made with the desktop's scale `desktop` (read now) and the host's
    /// suggestion `host_scale` (`spawn`'s fallback): the model takes the scale baseview will make
    /// it at. Returns the size (UI units) and zoom it opens with.
    fn opening(&self, desktop: Option<f64>, host_scale: Option<f64>) -> (UiSize, f64) {
        let mut m = self.lock();
        m.desktop = desktop;
        m.host_scale = host_scale;
        let scale = m.baseview_scale();
        m.rescale(scale);
        (m.state.size(), m.state.zoom())
    }

    // `XlibWindow` holds a `c_ulong`, which is a `u32` on Windows: the conversion is needed only elsewhere.
    #[cfg_attr(windows, allow(clippy::useless_conversion))]
    fn record_parent(&self, parent: &ParentWindowHandle) {
        let id = match *parent {
            ParentWindowHandle::XcbWindow(id) => Some(id.get()),
            ParentWindowHandle::XlibWindow(id) => u32::try_from(id).ok(),
            _ => None,
        };
        if id.is_some() {
            self.lock().parent = id;
        }
    }
}

impl Model {
    /// [`WindowModel::start_floor`] under the model's lock.
    fn start_floor(&mut self, open: &Arc<HostAsk>) -> Option<Ask> {
        let system = self.state.system().get();
        let side = |min: f64| at_least_px(min * system.min(1.0)).min(CEILING_PX) as u32;
        let floor = NativeSize::new(side(MIN_UI_SIZE.width), side(MIN_UI_SIZE.height));
        if whole_px(self.state.physical_size()) == floor {
            return None;
        }
        self.floor = Some((floor, Arc::clone(open)));
        Some(Ask {
            size: floor,
            scale: system,
        })
    }

    /// The scale baseview makes and keeps the open window at (`bv/sizing.rs:136-170`): the
    /// desktop's, else the host's suggestion, else 1.0.
    fn baseview_scale(&self) -> SystemScale {
        SystemScale::new(self.desktop.or(self.host_scale).unwrap_or(1.0))
    }

    /// Clamps the wanted size again at `system`, keeping the scaling (part A review: `resolve`,
    /// not `rescaled`). Float noise (total ÷ zoom, the B1 review's item 8) is not a new scale.
    fn rescale(&mut self, system: SystemScale) {
        if same_scale(system.get(), self.state.system().get()) {
            return;
        }
        let wanted = Saved {
            width: Some(self.wanted.width),
            height: Some(self.wanted.height),
            scaling: Some(self.state.scaling()),
        };
        self.state = resolve(wanted, Saved::default(), system);
    }

    fn set_size(&mut self, size: UiSize) {
        let before = self.state;
        self.state = self.state.resized(size);
        if self.state != before {
            self.restored = None;
        }
        let keep = |v: f64, old: f64| if v.is_finite() && v > 0.0 { v } else { old };
        self.wanted = UiSize {
            width: keep(size.width, self.wanted.width),
            height: keep(size.height, self.wanted.height),
        };
    }
}

/// Two scales (or zooms) are the same within float noise: a relative 1e-9, far below the
/// smallest real step between scales (1/96 of Xft.dpi).
#[must_use]
pub fn same_scale(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs())
}

/// The desktop's scale for a new window on this display: Xft.dpi ÷ 96, read the way baseview reads
/// it when it makes a window (x11rb's resource database from the default places,
/// `bv/platform/x11/x11_connection.rs:79-85`, `sizing.rs:141-143`). `None` when the display cannot
/// be reached or sets no Xft.dpi: baseview then takes the host's suggestion. One connection, one
/// property read and the resource files, on the host's GUI thread at `spawn` only.
#[cfg(target_os = "linux")]
#[must_use]
pub fn xft_scale() -> Option<f64> {
    let (conn, _) = x11rb::connect(None).ok()?;
    let db = x11rb::resource_manager::new_from_default(&conn).ok()?;
    let dpi = db.get_value::<u32>("Xft.dpi", "").ok().flatten()?;
    Some(f64::from(dpi) / 96.0)
}

/// Other targets: no desktop scale is read (the host's suggestion governs).
#[cfg(not(target_os = "linux"))]
#[must_use]
pub fn xft_scale() -> Option<f64> {
    None
}

/// A host side in px, at most the ceiling and at least 1.
fn ceiling(px: u32) -> u32 {
    px.clamp(1, CEILING_PX as u32)
}

/// Whole px, half away from zero (the pinned rounding: 1780.5 → 1781). The model keeps the size
/// at most the ceiling, so the cast is in range.
fn whole_px(size: PhysicalSize) -> NativeSize<u32> {
    NativeSize::new(size.width.round() as u32, size.height.round() as u32)
}

/// The smallest whole px at or above `px`, ignoring float noise below 1e-6 (920 × 1.1 is
/// 1012.0000000000001, which is 1012).
fn at_least_px(px: f64) -> f64 {
    let nearest = px.round();
    if (px - nearest).abs() < 1e-6 {
        nearest
    } else {
        px.ceil()
    }
}

fn unpoisoned<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // The guarded data are plain values, consistent after any panic.
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// One ask to the host: the physical size in whole px and the system scale it goes with.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ask {
    size: NativeSize<u32>,
    scale: f64,
}

/// The window-thread half of one open window's route to the host (module docs "A choice asks
/// the host"; review C4, C7): the host's main-thread caller, shared by baseview's forwarding
/// adapter ([`ForwardCaller`]) and the model, and the latest ask not yet sent. The caller runs
/// and the slot is written on the window thread only; the slot is taken on the host's GUI
/// thread.
struct HostAsk {
    caller: Mutex<Box<dyn HostMainThreadCaller>>,
    slot: Mutex<Option<Ask>>,
}

impl std::fmt::Debug for HostAsk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostAsk")
            .field("slot", &*unpoisoned(&self.slot))
            .finish_non_exhaustive()
    }
}

impl HostAsk {
    /// Wakes the host's main thread (it posts and never waits on that thread). Only the
    /// caller's own lock is held while it runs.
    fn wake(&self) {
        unpoisoned(&self.caller).call_main_thread();
    }

    /// The ask not yet sent, taken (latest only).
    fn take(&self) -> Option<Ask> {
        unpoisoned(&self.slot).take()
    }
}

/// The main-thread caller baseview gets: the host's, shared with the model's asks.
struct ForwardCaller(Arc<HostAsk>);

impl HostMainThreadCaller for ForwardCaller {
    fn call_main_thread(&mut self) {
        self.0.wake();
    }
}

/// The host-thread half of one open window's route to the host (review C7, C8): the host's
/// callbacks, shared by baseview's forwarding adapter ([`ForwardCallbacks`]) and the window
/// ([`HostedWindow`]), and the ask in flight. It lives and dies with the window, on the thread
/// that spawned it (both wrappers keep the window in `fragile::Fragile`).
///
/// **The echo guard (C8).** While an ask is in flight, a baseview-originated request for another
/// size is not forwarded. The echo it stops (the review's §1 correction): Ardour answers
/// `resizeView` by resizing its toplevel (asynchronous) and then calling `onSize` → `set_size`
/// at the ask; baseview resizes its own X window, the GtkSocket redirects that and may answer
/// with a synthetic `ConfigureNotify` at the old allocation, which baseview takes as its own
/// change and asks the host to resize back. That echo comes *after* the host's `set_size` at the
/// ask, so that `set_size` re-arms the guard instead of ending it: in flight from the send until
/// [`CHOICE_WAIT`] after the later of the send and the host's last `set_size` at the ask.
struct HostLink {
    callbacks: RefCell<Box<dyn HostCallbacks>>,
    /// The ask in flight (whole px) and when the guard was last armed.
    in_flight: Cell<Option<(NativeSize<u32>, Instant)>>,
    /// The host keeps a VST3 view's sizes as the frame's minimum (module docs "Ardour's floor"):
    /// baseview's own requests are never forwarded, and a floor ask follows every choice.
    floor_host: bool,
    /// The choice sent last still owes its floor ask (a floor host only): posted at the host's
    /// first `set_size` at it, once.
    floor_due: Cell<bool>,
}

impl HostLink {
    fn new(callbacks: Box<dyn HostCallbacks>, floor_host: bool) -> Self {
        Self {
            callbacks: RefCell::new(callbacks),
            in_flight: Cell::new(None),
            floor_host,
            floor_due: Cell::new(false),
        }
    }

    /// Sends `ask` to the host at `now` (the host's GUI thread, from
    /// `host_main_thread_callback`). The callbacks busy (only reachable re-entrantly) or a
    /// refusal drop it: no retry, nothing kept for a later callback (C5).
    fn send(&self, ask: Ask, now: Instant) {
        let Ok(mut callbacks) = self.callbacks.try_borrow_mut() else {
            return;
        };
        // Armed before the call: a host that answers inside it (CLAP `set_size`) finds it.
        self.in_flight.set(Some((ask.size, now)));
        // A floor host answers in a later task (nice-plug posts the resize), never inside.
        self.floor_due.set(self.floor_host);
        let physical = dpi::Size::Physical(dpi::PhysicalSize::new(ask.size.width, ask.size.height));
        if callbacks.request_resize(physical, ask.scale).is_err() {
            self.in_flight.set(None);
            self.floor_due.set(false);
        }
    }

    /// Posts the floor ask `floor` (module docs "Ardour's floor"). Not a choice: the echo guard
    /// is not armed, as the host moves nothing. Whether the host took the post.
    fn post_floor(&self, floor: Ask) -> bool {
        let physical =
            dpi::Size::Physical(dpi::PhysicalSize::new(floor.size.width, floor.size.height));
        self.callbacks
            .try_borrow_mut()
            .is_ok_and(|mut callbacks| callbacks.request_resize(physical, floor.scale).is_ok())
    }

    /// The host sized the window to `size` at `now`: at the ask in flight, the guard is re-armed
    /// (the echo follows this `set_size`). Whether the floor ask follows now: the first
    /// `set_size` at the choice in a floor host (module docs "Ardour's floor").
    fn host_sized(&self, size: NativeSize<u32>, now: Instant) -> bool {
        if let Some((ask, _)) = self.in_flight.get()
            && ask == size
        {
            self.in_flight.set(Some((ask, now)));
            return self.floor_due.replace(false);
        }
        false
    }

    /// Whether a baseview request for `size` at `now` goes to the host: always, except a size
    /// other than the ask while it is in flight.
    fn admits(&self, size: NativeSize<u32>, now: Instant) -> bool {
        match self.in_flight.get() {
            Some((ask, armed)) if now.saturating_duration_since(armed) < CHOICE_WAIT => size == ask,
            Some(_) => {
                self.in_flight.set(None);
                true
            }
            None => true,
        }
    }
}

/// The host callbacks baseview gets: the host's, behind the echo guard; never in a floor host
/// (module docs "Ardour's floor": there every `resizeView` becomes the frame's minimum, and
/// baseview's request only echoes a size the host gave).
struct ForwardCallbacks(Rc<HostLink>);

impl HostCallbacks for ForwardCallbacks {
    fn request_resize(
        &mut self,
        new_size: dpi::Size,
        scale_factor: f64,
    ) -> Result<(), Box<dyn Error>> {
        if self.0.floor_host {
            // Not forwarded, and not an error (as below).
            return Ok(());
        }
        if !self.0.admits(
            NativeSize::from_size(new_size, scale_factor),
            Instant::now(),
        ) {
            // Not forwarded, and not an error: an error makes baseview resize back.
            return Ok(());
        }
        match self.0.callbacks.try_borrow_mut() {
            Ok(mut callbacks) => callbacks.request_resize(new_size, scale_factor),
            // Busy: only inside our own ask, a host calling back re-entrantly; dropped.
            Err(_) => Ok(()),
        }
    }

    fn destroyed(&mut self) {
        if let Ok(mut callbacks) = self.0.callbacks.try_borrow_mut() {
            callbacks.destroyed();
        }
    }
}

/// The window of one open: the inner editor's window and, when the host gave
/// `HostMethods`, the host-thread half of its route to the host. Dropped with the window.
pub struct HostedWindow<W> {
    inner: W,
    host: Option<Rc<HostLink>>,
}

/// One open of the inner editor: what [`Opener::open`] builds it with.
pub struct Open {
    /// The window's size in UI units.
    pub size: UiSize,
    /// The zoom on top of the system scale (1 at the monitor's default).
    pub zoom: f64,
    /// The model the window reports its opens and resizes to.
    pub model: Arc<WindowModel>,
}

/// Builds a fresh inner editor for each open (the inner editor's state and settings carry the
/// size and zoom; nice-plug-iced has no setter for a state's size).
pub trait Opener: Send + Sync + 'static {
    type Editor: Editor;

    /// `None`: the editor cannot be built.
    fn open(&self, open: Open) -> Option<Self::Editor>;

    /// The scale the desktop fixes for a window made now, which baseview takes over any host
    /// suggestion (X11: Xft.dpi ÷ 96, [`xft_scale`]); `None`: the desktop sets none.
    fn desktop_scale(&self) -> Option<f64>;

    /// The saved session's window keys now (the `ui` map's `window_w`, `window_h`,
    /// `window_scaling`); `None`, the default: there is no session, the model is never restored.
    fn session(&self) -> Option<Saved> {
        None
    }

    /// The new-instance defaults for a window opening at `system` (the settings file's entry for
    /// it); read only when the session lacks a key. The default: none.
    fn defaults(&self, _system: SystemScale) -> Saved {
        Saved::default()
    }

    /// Whether this process is a host that keeps the size a VST3 view reports when it is
    /// realized as the frame's minimum (Ardour and its sister builds, module docs "Ardour's
    /// floor"). The default: no.
    fn floor_host(&self) -> bool {
        false
    }
}

/// The plug-in's editor (module docs).
pub struct WindowEditor<O: Opener> {
    opener: O,
    model: Arc<WindowModel>,
    /// The last inner editor built: `track_info_updated` and `assume_standalone_in_process` go
    /// to it (a template until the first open).
    current: Mutex<O::Editor>,
}

impl<O: Opener> WindowEditor<O> {
    /// `None` when the inner editor cannot be built.
    pub fn new(opener: O, model: Arc<WindowModel>) -> Option<Self> {
        let (size, zoom) = model.size_and_zoom();
        let template = opener.open(Open {
            size,
            zoom,
            model: Arc::clone(&model),
        })?;
        Some(Self {
            opener,
            model,
            current: Mutex::new(template),
        })
    }

    fn current(&self) -> MutexGuard<'_, O::Editor> {
        self.current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The restore call: when the saved session is not the one the model holds (a
    /// new instance, a session loaded since), the model is restored from it and the defaults, at
    /// the scale the window will be drawn at — `scale` when the caller knows it (`spawn`: the
    /// desktop's, else the host's suggestion), else the desktop's read here, only when a restore
    /// is due (one X connection).
    fn restore(&self, scale: Option<Option<f64>>) {
        let Some(session) = self.opener.session() else {
            return;
        };
        if !self.model.needs_restore(&session) {
            return;
        }
        let scale = scale.unwrap_or_else(|| {
            self.opener
                .desktop_scale()
                .map(|raw| SystemScale::new(raw).get())
        });
        self.model
            .restore(session, scale, |system| self.opener.defaults(system));
    }
}

impl<O: Opener> Editor for WindowEditor<O> {
    type Handle = WindowHandle<<O::Editor as Editor>::Handle>;

    fn spawn(
        &self,
        parent: Option<ParentWindowHandle>,
        wait_for_parent: bool,
        fallback_scale_factor: Option<f64>,
        gui_context: GuiContext,
        host: Option<HostMethods>,
    ) -> Result<SpawnedEditor<Self::Handle>, Box<dyn Error>> {
        // baseview gets the model's sanitised scale, never the raw one (part A review).
        let fallback = fallback_scale_factor.map(|raw| SystemScale::new(raw).get());
        let desktop = self
            .opener
            .desktop_scale()
            .map(|raw| SystemScale::new(raw).get());
        // A session saved or loaded since the last open is sized at the scale baseview will use:
        // the desktop's, else this open's host suggestion (`bv/sizing.rs:157-167`).
        self.restore(Some(desktop.or(fallback)));
        let (size, zoom) = self.model.opening(desktop, fallback);
        if let Some(parent) = &parent {
            self.model.record_parent(parent);
        }
        let model = Arc::clone(&self.model);
        let inner = self
            .opener
            .open(Open { size, zoom, model })
            .ok_or("the editor could not be built")?;
        // The host's route for this open (review C6, C7): baseview gets forwarding adapters; the
        // window keeps the callbacks, the model and the handle the caller and the slot.
        let floor_host = gui_context.plugin_api() == PluginApi::Vst3 && self.opener.floor_host();
        let (forward, ask, link) = match host {
            Some(HostMethods {
                callbacks,
                main_thread_caller,
            }) => {
                let ask = Arc::new(HostAsk {
                    caller: Mutex::new(main_thread_caller),
                    slot: Mutex::new(None),
                });
                let link = Rc::new(HostLink::new(callbacks, floor_host));
                let forward = HostMethods {
                    callbacks: Box::new(ForwardCallbacks(Rc::clone(&link))),
                    main_thread_caller: Box::new(ForwardCaller(Arc::clone(&ask))),
                };
                (Some(forward), Some(ask), Some(link))
            }
            None => (None, None, None),
        };
        // No lock held: the window's build runs on its thread before `spawn` returns and
        // reports to the model.
        let spawned = inner.spawn(parent, wait_for_parent, fallback, gui_context, forward)?;
        *self.current() = inner;
        // Counted until the handle drops (`WindowHandle`'s `Drop`), the route with it.
        {
            let mut m = self.model.lock();
            m.open_windows += 1;
            m.host.clone_from(&ask);
        }
        // Ardour's floor (module docs): the flight is set under the model's lock, which is
        // released before the ask is posted (it only queues a task; nothing here may make the
        // host call back, review C3).
        if floor_host
            && let (Some(ask), Some(link)) = (&ask, &link)
            && let Some(floor) = self.model.start_floor(ask)
            && !link.post_floor(floor)
        {
            self.model.end_floor(ask);
        }
        Ok(SpawnedEditor {
            handle: WindowHandle {
                inner: spawned.handle,
                model: Arc::clone(&self.model),
                host: ask,
            },
            window: HostedWindow {
                inner: spawned.window,
                host: link,
            },
        })
    }

    /// VST3 asks before the window exists (`getSize` before `attached`): a session saved or
    /// loaded since is restored first, so the host frames the size the window opens at. Never
    /// while a window is open — the open window's size is the model's.
    fn size(&self) -> NativeSize<u32> {
        if !self.model.is_open() {
            self.restore(None);
        }
        self.model.native_size()
    }

    /// [`RESIZE_HINT`], except not resizable while a floor ask flies (module docs "Ardour's
    /// floor"). Takes only the model's lock: nice-plug asks inside its editor lock, the one
    /// `spawn` runs in.
    fn resize_hint(&self) -> ResizeHint {
        if self.model.floor_flying() {
            ResizeHint::NON_RESIZABLE
        } else {
            RESIZE_HINT
        }
    }

    fn track_info_updated(&self, info: TrackInfo) {
        self.current().track_info_updated(info);
    }

    unsafe fn assume_standalone_in_process(&self) {
        // SAFETY: forwarded under the caller's invariants, which are the inner editor's.
        unsafe { self.current().assume_standalone_in_process() }
    }
}

/// The handle of one open window: the inner handle, the model, and the window-thread half of the
/// host route (module docs).
pub struct WindowHandle<H> {
    inner: H,
    model: Arc<WindowModel>,
    host: Option<Arc<HostAsk>>,
}

impl<H> Drop for WindowHandle<H> {
    /// The window closed (the wrapper drops the handle with it): restores may run again, and a
    /// choice asks this window's host nothing more.
    fn drop(&mut self) {
        let mut m = self.model.lock();
        m.open_windows = m.open_windows.saturating_sub(1);
        if let (Some(mine), Some(now)) = (&self.host, &m.host)
            && Arc::ptr_eq(mine, now)
        {
            m.host = None;
        }
        // This open's floor flight only (a task still queued is skipped for a closed editor).
        if let (Some(mine), Some((_, flying))) = (&self.host, &m.floor)
            && Arc::ptr_eq(mine, flying)
        {
            m.floor = None;
        }
    }
}

impl<H: EditorHandle> EditorHandle for WindowHandle<H> {
    type Window = HostedWindow<H::Window>;
    type Error = H::Error;

    fn run_until_closed(window: Self::Window) -> Result<(), Self::Error> {
        H::run_until_closed(window.inner)
    }

    fn set_parent(
        &self,
        parent: ParentWindowHandle,
        window: &Self::Window,
    ) -> Result<(), Self::Error> {
        self.model.record_parent(&parent);
        self.inner.set_parent(parent, &window.inner)
    }

    fn show(&self, window: &Self::Window) -> Result<(), Self::Error> {
        self.inner.show(&window.inner)
    }

    fn hide(&self, window: &Self::Window) -> Result<(), Self::Error> {
        self.inner.hide(&window.inner)
    }

    fn set_size(
        &self,
        new_size: NativeSize<u32>,
        window: &Self::Window,
    ) -> Result<(), Self::Error> {
        // The floor ask's echo (module docs "Ardour's floor"): the socket stays where it is, so
        // neither the window, the echo guard nor the model takes it.
        if let Some(ask) = &self.host
            && self.model.floor_echo(ask, new_size)
        {
            return Ok(());
        }
        let follow = window
            .host
            .as_ref()
            .is_some_and(|link| link.host_sized(new_size, Instant::now()));
        let size = self.model.host_resized(new_size);
        let result = self.inner.set_size(size, &window.inner);
        // The floor ask after a choice (module docs "Ardour's floor"): this is the `onSize` inside
        // the choice's `resizeView`, which met `canResize` true, and the model holds the choice
        // now. No lock is held: the post only queues a task.
        if follow
            && let (Some(ask), Some(link)) = (&self.host, &window.host)
            && let Some(floor) = self.model.follow_floor(ask)
            && !link.post_floor(floor)
        {
            self.model.end_floor(ask);
        }
        result
    }

    /// The host's GUI thread: the inner handle first (baseview drains its own messages through
    /// the guarded forwarding adapter), then the ask a choice left, sent once. The
    /// slot's lock is released before the host is asked; no lock is held across either call.
    fn host_main_thread_callback(&self, window: &Self::Window) {
        self.inner.host_main_thread_callback(&window.inner);
        let (Some(ask), Some(link)) = (&self.host, &window.host) else {
            return;
        };
        if let Some(pending) = ask.take() {
            link.send(pending, Instant::now());
        }
    }

    fn adjust_size(
        &self,
        new_size: NativeSize<u32>,
        _window: &Self::Window,
    ) -> Option<NativeSize<u32>> {
        Some(self.model.adjusted(new_size))
    }

    fn set_fallback_scale_factor(
        &self,
        scale_factor: f64,
        window: &Self::Window,
    ) -> Result<(), Self::Error> {
        let scale = SystemScale::new(scale_factor).get();
        // Forwarded first (it waits on the window thread; no lock held), then the model takes the
        // scale baseview kept: the desktop's where one is set, else this one.
        let forwarded = self.inner.set_fallback_scale_factor(scale, &window.inner);
        self.model.host_suggested(scale);
        forwarded
    }

    fn on_virtual_key_from_host(
        &self,
        key_code: VirtualKeyCode,
        is_down: bool,
        modifiers: Modifiers,
    ) -> bool {
        self.inner
            .on_virtual_key_from_host(key_code, is_down, modifiers)
    }

    fn state_changed(&self) {
        self.inner.state_changed();
    }

    fn param_value_changed(&self, id: &str, normalized_value: f32) {
        self.inner.param_value_changed(id, normalized_value);
    }

    fn param_modulation_changed(&self, id: &str, modulation_offset: f32) {
        self.inner.param_modulation_changed(id, modulation_offset);
    }
}

/// Lays its content out at least `MIN_UI_SIZE` large, from the top-left, whatever the window's
/// size: below the minimum the frame clips the right and bottom edges (the note's §2) instead of
/// the layout shrinking under it. At or above the minimum it is transparent.
pub struct AtLeast<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
}

impl<'a, Message, Theme, Renderer> AtLeast<'a, Message, Theme, Renderer> {
    pub fn new(content: impl Into<Element<'a, Message, Theme, Renderer>>) -> Self {
        Self {
            content: content.into(),
        }
    }
}

/// The size the content is laid out at for a window of `size` UI units: at least the minimum.
#[must_use]
pub fn layout_size(size: Size) -> Size {
    Size::new(
        size.width.max(MIN_UI_SIZE.width as f32),
        size.height.max(MIN_UI_SIZE.height as f32),
    )
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for AtLeast<'_, Message, Theme, Renderer>
where
    Renderer: renderer::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = layout_size(limits.max());
        let child = self.content.as_widget_mut().layout(
            &mut tree.children[0],
            renderer,
            &layout::Limits::new(Size::ZERO, size),
        );
        layout::Node::with_children(size, vec![child])
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if let Some(child) = layout.children().next() {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                child,
                cursor,
                viewport,
            );
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(child) = layout.children().next() {
            self.content
                .as_widget_mut()
                .operate(&mut tree.children[0], child, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Some(child) = layout.children().next() {
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                child,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        layout
            .children()
            .next()
            .map_or(mouse::Interaction::None, |child| {
                self.content.as_widget().mouse_interaction(
                    &tree.children[0],
                    child,
                    cursor,
                    viewport,
                    renderer,
                )
            })
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let child = layout.children().next()?;
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            child,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: 'a, Theme: 'a, Renderer> From<AtLeast<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Renderer: renderer::Renderer + 'a,
{
    fn from(widget: AtLeast<'a, Message, Theme, Renderer>) -> Self {
        Element::new(widget)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::num::NonZeroU32;

    use nice_plug::editor::SizeConstraints;
    use nice_plug::params::internals::ParamPtr;
    use nice_plug::prelude::{GuiContextInner, PluginApi, PluginState};
    use nice_plug_iced::iced::core::Point;
    use sauceeq_ui::backend::ParamBackend as _;

    use super::*;

    /// What the fakes saw, shared by every fake editor, handle and window of one test.
    #[derive(Default)]
    struct Seen {
        calls: Mutex<Vec<&'static str>>,
        set_size: Mutex<Option<NativeSize<u32>>>,
        fallback: Mutex<Vec<Option<f64>>>,
        /// The process the fakes run in is one of Ardour's builds ([`Opener::floor_host`]).
        ardour: std::sync::atomic::AtomicBool,
    }

    impl Seen {
        fn push(&self, call: &'static str) {
            self.calls.lock().expect("calls").push(call);
        }
        fn count(&self, call: &str) -> usize {
            let calls = self.calls.lock().expect("calls");
            calls.iter().filter(|c| **c == call).count()
        }
    }

    struct FakeOpener {
        seen: Arc<Seen>,
        opens: Mutex<Vec<(UiSize, f64)>>,
        /// The desktop's Xft.dpi ÷ 96 the next spawn reads (`None`: no Xft.dpi).
        desktop: Mutex<Option<f64>>,
        /// The saved session's window keys (`None`: no session).
        session: Mutex<Option<Saved>>,
        /// The new-instance defaults per system percent, and how often they were read.
        defaults: Mutex<BTreeMap<u16, Saved>>,
        defaults_read: Mutex<Vec<u16>>,
        /// How often the desktop's scale was read.
        desktop_read: Mutex<usize>,
    }

    impl Opener for Arc<FakeOpener> {
        type Editor = FakeEditor;
        fn open(&self, open: Open) -> Option<FakeEditor> {
            self.opens
                .lock()
                .expect("opens")
                .push((open.size, open.zoom));
            Some(FakeEditor {
                seen: Arc::clone(&self.seen),
            })
        }
        fn desktop_scale(&self) -> Option<f64> {
            *self.desktop_read.lock().expect("desktop read") += 1;
            *self.desktop.lock().expect("desktop")
        }
        fn session(&self) -> Option<Saved> {
            *self.session.lock().expect("session")
        }
        fn floor_host(&self) -> bool {
            self.seen.ardour.load(std::sync::atomic::Ordering::Relaxed)
        }
        fn defaults(&self, system: SystemScale) -> Saved {
            self.defaults_read
                .lock()
                .expect("defaults read")
                .push(system.percent());
            let defaults = self.defaults.lock().expect("defaults");
            defaults.get(&system.percent()).copied().unwrap_or_default()
        }
    }

    struct FakeEditor {
        seen: Arc<Seen>,
    }

    /// The fake window keeps the host methods it was spawned with, as baseview does (its own
    /// requests and wakes go through them: [`baseview_asks`], [`baseview_wakes`]).
    struct FakeWindow {
        seen: Arc<Seen>,
        host: RefCell<Option<HostMethods>>,
    }

    struct FakeHandle {
        seen: Arc<Seen>,
    }

    impl Editor for FakeEditor {
        type Handle = FakeHandle;
        fn spawn(
            &self,
            _parent: Option<ParentWindowHandle>,
            _wait_for_parent: bool,
            fallback_scale_factor: Option<f64>,
            _gui_context: GuiContext,
            host: Option<HostMethods>,
        ) -> Result<SpawnedEditor<FakeHandle>, Box<dyn Error>> {
            self.seen.push("spawn");
            self.seen
                .fallback
                .lock()
                .expect("fallback")
                .push(fallback_scale_factor);
            let seen = || Arc::clone(&self.seen);
            Ok(SpawnedEditor {
                handle: FakeHandle { seen: seen() },
                window: FakeWindow {
                    seen: seen(),
                    host: RefCell::new(host),
                },
            })
        }
        fn size(&self) -> NativeSize<u32> {
            NativeSize::new(1, 1)
        }
        fn track_info_updated(&self, _info: TrackInfo) {
            self.seen.push("track_info_updated");
        }
        unsafe fn assume_standalone_in_process(&self) {
            self.seen.push("assume_standalone_in_process");
        }
    }

    impl EditorHandle for FakeHandle {
        type Window = FakeWindow;
        type Error = std::fmt::Error;
        fn run_until_closed(window: FakeWindow) -> Result<(), std::fmt::Error> {
            window.seen.push("run_until_closed");
            Ok(())
        }
        fn set_parent(&self, _: ParentWindowHandle, _: &FakeWindow) -> Result<(), Self::Error> {
            self.seen.push("set_parent");
            Ok(())
        }
        fn show(&self, _: &FakeWindow) -> Result<(), Self::Error> {
            self.seen.push("show");
            Ok(())
        }
        fn hide(&self, _: &FakeWindow) -> Result<(), Self::Error> {
            self.seen.push("hide");
            Ok(())
        }
        fn set_size(&self, size: NativeSize<u32>, _: &FakeWindow) -> Result<(), Self::Error> {
            self.seen.push("set_size");
            *self.seen.set_size.lock().expect("size") = Some(size);
            Ok(())
        }
        fn host_main_thread_callback(&self, _: &FakeWindow) {
            self.seen.push("host_main_thread_callback");
        }
        fn adjust_size(&self, _: NativeSize<u32>, _: &FakeWindow) -> Option<NativeSize<u32>> {
            self.seen.push("adjust_size");
            None
        }
        fn set_fallback_scale_factor(&self, scale: f64, _: &FakeWindow) -> Result<(), Self::Error> {
            self.seen.push("set_fallback_scale_factor");
            self.seen
                .fallback
                .lock()
                .expect("fallback")
                .push(Some(scale));
            Ok(())
        }
        fn on_virtual_key_from_host(&self, _: VirtualKeyCode, _: bool, _: Modifiers) -> bool {
            self.seen.push("on_virtual_key_from_host");
            true
        }
        fn state_changed(&self) {
            self.seen.push("state_changed");
        }
        fn param_value_changed(&self, _: &str, _: f32) {
            self.seen.push("param_value_changed");
        }
        fn param_modulation_changed(&self, _: &str, _: f32) {
            self.seen.push("param_modulation_changed");
        }
    }

    /// A host GUI context that does nothing (no parameter is touched here).
    struct NoHost;

    impl GuiContextInner for NoHost {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Standalone
        }
        unsafe fn raw_begin_set_parameter(&self, _: ParamPtr) {}
        unsafe fn raw_set_parameter_normalized(&self, _: ParamPtr, _: f32) {}
        unsafe fn raw_end_set_parameter(&self, _: ParamPtr) {}
        fn get_state(&self) -> PluginState {
            PluginState {
                version: String::new(),
                params: BTreeMap::new(),
                fields: BTreeMap::new(),
            }
        }
        fn set_state(&self, _: PluginState) {}
        fn request_restart(&self) {}
    }

    const REFERENCE: UiSize = UiSize {
        width: 1187.0,
        height: 712.0,
    };

    fn fresh() -> (WindowEditor<Arc<FakeOpener>>, Arc<FakeOpener>) {
        let opener = Arc::new(FakeOpener {
            seen: Arc::default(),
            opens: Mutex::default(),
            desktop: Mutex::default(),
            session: Mutex::default(),
            defaults: Mutex::default(),
            defaults_read: Mutex::default(),
            desktop_read: Mutex::default(),
        });
        let model = Arc::new(WindowModel::new(REFERENCE));
        let editor = WindowEditor::new(Arc::clone(&opener), model).expect("built");
        (editor, opener)
    }

    fn spawn(
        editor: &WindowEditor<Arc<FakeOpener>>,
        parent: Option<ParentWindowHandle>,
        fallback: Option<f64>,
    ) -> SpawnedEditor<WindowHandle<FakeHandle>> {
        let gui = GuiContext::new(Arc::new(NoHost));
        editor
            .spawn(parent, false, fallback, gui, None)
            .expect("spawned")
    }

    fn px(width: u32, height: u32) -> NativeSize<u32> {
        NativeSize::new(width, height)
    }

    /// "Drag the window edges to any size you like": the host
    /// may resize on both axes, with no aspect lock and no minimum or maximum handed to the
    /// framework.
    #[test]
    fn hint_resizable_no_aspect() {
        let (editor, _) = fresh();
        let hint = editor.resize_hint();
        assert!(hint.can_resize);
        assert!(hint.can_resize_horizontally && hint.can_resize_vertically);
        assert!(!hint.preserve_aspect_ratio);
        assert_eq!(
            hint.size_constraints,
            SizeConstraints::Logical {
                min_size: None,
                max_size: None
            },
            "baseview gets no minimum: the wrapper holds it"
        );
    }

    /// The approach note §4 row B1: 1187 × 712 at 150 % reports 1781 × 1068 (1780.5 rounds half
    /// away from zero); 100 % reports the reference itself.
    #[test]
    fn size_is_the_model_at_the_effective_scale_rounded_half_up() {
        let (editor, _) = fresh();
        assert_eq!(editor.size(), px(1187, 712));
        editor.model.window_opened(1.5);
        assert_eq!(editor.size(), px(1781, 1068));
        assert_eq!(
            whole_px(PhysicalSize {
                width: 1780.49,
                height: 1068.5
            }),
            px(1780, 1069)
        );
    }

    /// `adjust_size` = MIN 920 × 384 × the live effective scale, at most 8192 per side (review
    /// condition 1); a size inside the range is kept.
    #[test]
    fn adjust_size_holds_the_minimum_at_the_live_scale_and_the_ceiling() {
        let (editor, _) = fresh();
        let spawned = spawn(&editor, None, None);
        let adjust = |w, h| spawned.handle.adjust_size(px(w, h), &spawned.window);
        assert_eq!(adjust(400, 200), Some(px(920, 384)));
        assert_eq!(adjust(1500, 700), Some(px(1500, 700)));
        assert_eq!(adjust(9000, 9000), Some(px(8192, 8192)));
        editor.model.window_opened(1.5);
        assert_eq!(adjust(400, 200), Some(px(1380, 576)));
        assert_eq!(adjust(9000, 200), Some(px(8192, 576)));
        // A fractional scale rounds the minimum up, so the UI size stays at least the minimum:
        // 920 × 1.1 = 1012 (float noise ignored), 384 × 1.1 = 422.4 → 423.
        editor.model.window_opened(1.1);
        assert_eq!(adjust(1, 1), Some(px(1012, 423)));
    }

    /// Review condition 4: every `EditorHandle` method reaches the inner handle once; the parent
    /// is recorded from `spawn` and from `set_parent`; a host size past the ceiling reaches the
    /// window clamped (condition 1); the editor-level calls reach the last inner editor.
    #[test]
    fn every_handle_method_is_forwarded() {
        let (editor, opener) = fresh();
        let seen = Arc::clone(&opener.seen);
        let xlib = ParentWindowHandle::XlibWindow(5);
        let spawned = spawn(&editor, Some(xlib), None);
        assert_eq!(editor.model.parent(), Some(5));
        let (h, w) = (&spawned.handle, &spawned.window);
        let xcb = ParentWindowHandle::XcbWindow(NonZeroU32::new(77).expect("id"));
        h.set_parent(xcb, w).expect("parent");
        assert_eq!(editor.model.parent(), Some(77));
        h.show(w).expect("show");
        h.hide(w).expect("hide");
        h.set_size(px(9000, 1000), w).expect("size");
        assert_eq!(*seen.set_size.lock().expect("size"), Some(px(8192, 1000)));
        h.host_main_thread_callback(w);
        h.set_fallback_scale_factor(2.0, w).expect("scale");
        assert!(h.on_virtual_key_from_host(VirtualKeyCode::Backspace, true, Modifiers::empty()));
        h.state_changed();
        h.param_value_changed("gain", 0.5);
        h.param_modulation_changed("gain", 0.1);
        // The wrapper answers `adjust_size` itself (the inner hint knows no minimum), at scale 2.
        assert_eq!(h.adjust_size(px(1, 1), w), Some(px(1840, 768)));
        editor.track_info_updated(TrackInfo::default());
        // SAFETY: the fake does nothing with the call.
        unsafe { editor.assume_standalone_in_process() };
        let SpawnedEditor { window, .. } = spawned;
        WindowHandle::<FakeHandle>::run_until_closed(window).expect("closed");
        for call in [
            "spawn",
            "set_parent",
            "show",
            "hide",
            "set_size",
            "host_main_thread_callback",
            "set_fallback_scale_factor",
            "on_virtual_key_from_host",
            "state_changed",
            "param_value_changed",
            "param_modulation_changed",
            "track_info_updated",
            "assume_standalone_in_process",
            "run_until_closed",
        ] {
            assert_eq!(seen.count(call), 1, "{call}");
        }
        assert_eq!(seen.count("adjust_size"), 0);
    }

    /// Each open builds a fresh inner editor at the model's size and zoom; a host-resized size is
    /// the next open's; the host's scale reaches the framework sanitised (part A review).
    #[test]
    fn each_open_is_fresh_at_the_model_size() {
        let (editor, opener) = fresh();
        let spawned = spawn(&editor, None, None);
        spawned
            .handle
            .set_size(px(1400, 800), &spawned.window)
            .expect("size");
        drop(spawned);
        drop(spawn(&editor, None, Some(2.0)));
        let opens = opener.opens.lock().expect("opens").clone();
        // The template, then two opens.
        assert_eq!(opens.len(), 3);
        assert_eq!(opens[1], (REFERENCE, 1.0));
        let resized = UiSize {
            width: 1400.0,
            height: 800.0,
        };
        assert_eq!(opens[2], (resized, 1.0));
        assert_eq!(editor.size(), px(2800, 1600), "at the host's scale 2");
        // An absurd host scale reaches the framework clamped to the model's range (16).
        drop(spawn(&editor, None, Some(40.0)));
        let fallbacks = opener.seen.fallback.lock().expect("fallback").clone();
        assert_eq!(fallbacks, vec![None, Some(2.0), Some(16.0)]);
    }

    /// A desktop with Xft.dpi at `dpi` (`None`: unset) for the next spawn.
    fn desktop(opener: &FakeOpener, dpi: Option<u32>) {
        *opener.desktop.lock().expect("desktop") = dpi.map(|d| f64::from(d) / 96.0);
    }

    /// Review condition 3 and the B1 review's condition 1: baseview keeps the desktop's Xft.dpi
    /// over any host suggestion (`bv/sizing.rs:117-120`, `:157-167`), and so does the model; with
    /// no Xft.dpi it takes the host's latest. Case 2 is re-stated: window 2.0 = host 2.0,
    /// then host 1.5. It was pinned as "the host's scale" (1.5, 1781 × 1068), which is wrong on a
    /// desktop at Xft.dpi 192: baseview stays at 2.0, so the model must (2.0, 2374 × 1424). The
    /// old value now holds only with no Xft.dpi (case 3).
    #[test]
    fn the_host_scale_counts_only_where_baseview_takes_it() {
        // 1. Xft.dpi 120 (1.25), host 1.0 then 2.0: 1.25 throughout.
        let (editor, opener) = fresh();
        desktop(&opener, Some(120));
        let spawned = spawn(&editor, None, Some(1.0));
        editor.model.window_opened(1.25);
        spawned
            .handle
            .set_fallback_scale_factor(2.0, &spawned.window)
            .expect("scale");
        assert_eq!(editor.model.state().system().get(), 1.25, "Xft.dpi governs");
        drop(spawned);

        // 2. Xft.dpi 192 (2.0) = host 2.0, then host 1.5: baseview stays at 2.0.
        let (editor, opener) = fresh();
        desktop(&opener, Some(192));
        let spawned = spawn(&editor, None, Some(2.0));
        editor.model.window_opened(2.0);
        spawned
            .handle
            .set_fallback_scale_factor(1.5, &spawned.window)
            .expect("scale");
        assert_eq!(editor.model.state().system().get(), 2.0, "Xft.dpi governs");
        assert_eq!(editor.size(), px(2374, 1424));
        drop(spawned);

        // 3. No Xft.dpi, host 2.0 then 1.5: baseview takes the host's latest.
        let (editor, _) = fresh();
        let spawned = spawn(&editor, None, Some(2.0));
        editor.model.window_opened(2.0);
        spawned
            .handle
            .set_fallback_scale_factor(1.5, &spawned.window)
            .expect("scale");
        assert_eq!(editor.model.state().system().get(), 1.5, "the host's scale");
        assert_eq!(editor.size(), px(1781, 1068));
    }

    /// The B1 review's condition 1, CLAP order (`gui_create` spawns, then `set_scale`): on a
    /// desktop at Xft.dpi 96 with no earlier host scale, a host `set_scale(1.5)` after the window
    /// opened keeps 1.0: `get_size` reports 1187 × 712, the size baseview draws, not 1781 × 1068.
    /// With no Xft.dpi baseview takes 1.5 and so does the model.
    #[test]
    fn a_host_scale_after_the_window_opened_counts_only_without_xft() {
        let (editor, opener) = fresh();
        desktop(&opener, Some(96));
        let spawned = spawn(&editor, None, None);
        editor.model.window_opened(1.0);
        spawned
            .handle
            .set_fallback_scale_factor(1.5, &spawned.window)
            .expect("scale");
        assert_eq!(editor.model.state().system().get(), 1.0);
        assert_eq!(editor.size(), px(1187, 712));
        drop(spawned);

        let (editor, _) = fresh();
        let spawned = spawn(&editor, None, None);
        editor.model.window_opened(1.0);
        spawned
            .handle
            .set_fallback_scale_factor(1.5, &spawned.window)
            .expect("scale");
        assert_eq!(editor.model.state().system().get(), 1.5);
        assert_eq!(editor.size(), px(1781, 1068));
    }

    /// The same, the other order: the host's scale arrives before the window (it reaches `spawn`
    /// as the fallback; nice-plug's CLAP wrapper keeps the last `set_scale` for the next open).
    /// At Xft.dpi 96 the open is already sized at 1.0, before the window reports; with no Xft.dpi
    /// at 1.5. A later open with no host scale and no Xft.dpi is back at 1.0, as baseview is.
    #[test]
    fn a_host_scale_before_the_window_opens_counts_only_without_xft() {
        let (editor, opener) = fresh();
        desktop(&opener, Some(96));
        let spawned = spawn(&editor, None, Some(1.5));
        assert_eq!(editor.model.state().system().get(), 1.0);
        assert_eq!(editor.size(), px(1187, 712));
        editor.model.window_opened(1.0);
        assert_eq!(editor.size(), px(1187, 712));
        drop(spawned);

        let (editor, opener) = fresh();
        let spawned = spawn(&editor, None, Some(1.5));
        assert_eq!(editor.model.state().system().get(), 1.5);
        assert_eq!(editor.size(), px(1781, 1068));
        assert_eq!(opener.opens.lock().expect("opens")[1].1, 1.0, "zoom 1");
        drop(spawned);
        drop(spawn(&editor, None, None));
        assert_eq!(editor.model.state().system().get(), 1.0);
    }

    /// The B1 review's item 6: the reported size rounds as baseview sizes the window from the UI
    /// size (`dpi` 0.1.2 `Pixel::from_f64` rounds): 1187 × 712 at 1.25 = 1483.75 × 890 → 1484 × 890
    /// both ways, so the host's frame and the window agree.
    #[test]
    fn the_reported_size_rounds_as_baseview_does() {
        let (editor, _) = fresh();
        editor.model.window_opened(1.25);
        assert_eq!(editor.size(), px(1484, 890));
        let window = nice_plug_iced::iced::baseview::dpi::LogicalSize::new(1187.0_f64, 712.0)
            .to_physical::<u16>(1.25);
        assert_eq!((window.width, window.height), (1484, 890));
    }

    /// The B1 review's item 8: a scale that differs only by float noise (total ÷ zoom) is not a
    /// new scale; a real one (1/96 of Xft.dpi) is.
    #[test]
    fn float_noise_is_not_a_new_scale() {
        assert!(same_scale(1.25, 1.25 * (1.0 + 1e-12)));
        assert!(!same_scale(1.0, 97.0 / 96.0));
        let model = WindowModel::new(REFERENCE);
        model.window_opened(1.25);
        let noisy = 1.25 * 1.1 / 1.1 + 1e-13;
        assert_eq!(model.window_opened(noisy).system().get(), 1.25);
    }

    /// The part A review: a scale that clamped the size under the ceiling does not lose it when
    /// the scale drops again.
    #[test]
    fn a_provisional_scale_does_not_shrink_the_size_for_good() {
        let model = WindowModel::new(UiSize {
            width: 6000.0,
            height: 700.0,
        });
        assert_eq!(model.window_opened(2.0).size().width, 4096.0);
        assert_eq!(
            model.window_resized(1.0, model.state().size()).size().width,
            4096.0
        );
        let model = WindowModel::new(UiSize {
            width: 6000.0,
            height: 700.0,
        });
        model.window_opened(2.0);
        assert_eq!(model.window_opened(1.0).size().width, 6000.0);
    }

    /// A host frame below the minimum (Ardour's VST3 path skips `checkSizeConstraint`): the model
    /// holds 920 × 384, the window is given the host's frame.
    #[test]
    fn a_frame_below_the_minimum_keeps_the_minimum_ui_size() {
        let (editor, opener) = fresh();
        let spawned = spawn(&editor, None, None);
        spawned
            .handle
            .set_size(px(400, 200), &spawned.window)
            .expect("size");
        let size = editor.model.state().size();
        assert_eq!((size.width, size.height), (920.0, 384.0));
        assert_eq!(
            *opener.seen.set_size.lock().expect("size"),
            Some(px(400, 200))
        );
        assert_eq!(editor.size(), px(920, 384));
    }

    /// A child that takes all it is given and records it.
    struct Probe;

    impl Widget<(), (), ()> for Probe {
        fn size(&self) -> Size<Length> {
            Size::new(Length::Fill, Length::Fill)
        }
        fn layout(&mut self, _: &mut Tree, _: &(), limits: &layout::Limits) -> layout::Node {
            layout::Node::new(limits.max())
        }
        fn draw(
            &self,
            _: &Tree,
            _: &mut (),
            _: &(),
            _: &renderer::Style,
            _: Layout<'_>,
            _: mouse::Cursor,
            _: &Rectangle,
        ) {
        }
    }

    /// The note's §2: below the minimum the content is laid out at 920 × 384 from the top-left;
    /// at or above it the wrapper changes nothing.
    #[test]
    fn at_least_lays_out_at_the_minimum_below_it() {
        let laid = |w: f32, h: f32| {
            let mut widget = AtLeast::new(Element::new(Probe));
            let mut tree = Tree::new(&widget as &dyn Widget<(), (), ()>);
            let limits = layout::Limits::new(Size::ZERO, Size::new(w, h));
            let node = Widget::<(), (), ()>::layout(&mut widget, &mut tree, &(), &limits);
            let child = node.children()[0].bounds();
            (node.size(), child)
        };
        let (size, child) = laid(400.0, 200.0);
        assert_eq!(size, Size::new(920.0, 384.0));
        assert_eq!(
            child,
            Rectangle::new(Point::ORIGIN, Size::new(920.0, 384.0))
        );
        let (size, child) = laid(1400.0, 300.0);
        assert_eq!(size, Size::new(1400.0, 384.0));
        assert_eq!(child.size(), size);
        let (size, child) = laid(1187.0, 712.0);
        assert_eq!(size, Size::new(1187.0, 712.0));
        assert_eq!(child.size(), size);
    }

    fn saved(width: f64, height: f64, scaling: Scaling) -> Saved {
        Saved {
            width: Some(width),
            height: Some(height),
            scaling: Some(scaling),
        }
    }

    fn step(percent: u16) -> Scaling {
        Scaling::Step(sauceeq_ui::window::Step::from_percent(percent).expect("on the list"))
    }

    /// The restore call: VST3 asks `getSize` before the window exists, so a saved
    /// session is restored there, at the desktop's scale read then: the host frames the size the
    /// window opens at (1600 × 900 at 150 % = 2400 × 1350). A complete session never reads the
    /// defaults; the same session is not restored twice (one desktop read).
    #[test]
    fn size_restores_a_saved_session_before_the_window_opens() {
        let (editor, opener) = fresh();
        desktop(&opener, Some(96));
        *opener.session.lock().expect("session") = Some(saved(1600.0, 900.0, step(150)));
        assert_eq!(editor.size(), px(2400, 1350));
        assert_eq!(editor.size(), px(2400, 1350));
        assert_eq!(*opener.desktop_read.lock().expect("read"), 1);
        assert!(opener.defaults_read.lock().expect("read").is_empty());
        let spawned = spawn(&editor, None, None);
        let opens = opener.opens.lock().expect("opens").clone();
        assert_eq!(
            opens.last(),
            Some(&(
                UiSize {
                    width: 1600.0,
                    height: 900.0
                },
                1.5
            ))
        );
        drop(spawned);
    }

    /// A new instance (no window keys) opens at the default for the
    /// desktop's scale — read before sizing (Xft.dpi 192: the entry for 200 %), read once.
    #[test]
    fn a_new_instance_opens_at_the_default_for_the_desktop_scale() {
        let (editor, opener) = fresh();
        desktop(&opener, Some(192));
        *opener.session.lock().expect("session") = Some(Saved::default());
        opener.defaults.lock().expect("defaults").extend([
            (100, saved(1400.0, 800.0, step(150))),
            (200, saved(1000.0, 600.0, Scaling::MonitorDefault)),
        ]);
        let spawned = spawn(&editor, None, None);
        let opens = opener.opens.lock().expect("opens").clone();
        assert_eq!(
            opens.last(),
            Some(&(
                UiSize {
                    width: 1000.0,
                    height: 600.0
                },
                1.0
            ))
        );
        assert_eq!(*opener.defaults_read.lock().expect("read"), [200]);
        drop(spawned);
        // Reopened: the same (empty) session is not restored again.
        drop(spawn(&editor, None, None));
        assert_eq!(*opener.defaults_read.lock().expect("read"), [200]);
        assert_eq!(editor.size(), px(2000, 1200));
    }

    /// Without Xft.dpi baseview draws at the host's suggestion, so a new instance takes the
    /// default for that scale (host 2.0 at `spawn`: the entry for 200 %).
    #[test]
    fn without_xft_a_new_instance_takes_the_default_for_the_hosts_scale() {
        let (editor, opener) = fresh();
        desktop(&opener, None);
        *opener.session.lock().expect("session") = Some(Saved::default());
        opener.defaults.lock().expect("defaults").extend([
            (100, saved(1400.0, 800.0, step(150))),
            (200, saved(1000.0, 600.0, Scaling::MonitorDefault)),
        ]);
        drop(spawn(&editor, None, Some(2.0)));
        assert_eq!(*opener.defaults_read.lock().expect("read"), [200]);
        assert_eq!(editor.size(), px(2000, 1200));
    }

    /// No restore while a window is open: the open window's size is the model's. A session loaded
    /// meanwhile is restored at the next `size` after the close.
    #[test]
    fn no_restore_while_a_window_is_open() {
        let (editor, opener) = fresh();
        desktop(&opener, Some(96));
        *opener.session.lock().expect("session") =
            Some(saved(1300.0, 700.0, Scaling::MonitorDefault));
        let spawned = spawn(&editor, None, None);
        assert_eq!(editor.size(), px(1300, 700));
        *opener.session.lock().expect("session") =
            Some(saved(1500.0, 800.0, Scaling::MonitorDefault));
        assert_eq!(editor.size(), px(1300, 700), "open: the window's size");
        drop(spawned);
        assert_eq!(editor.size(), px(1500, 800), "closed: the loaded session");
    }

    /// The host the plug-in is embedded in, as a fake: every `request_resize` it is asked, in
    /// physical px, and how often the window thread woke its main thread.
    struct AskedHost(Arc<Mutex<Vec<NativeSize<u32>>>>);

    impl nice_plug::editor::HostCallbacks for AskedHost {
        fn request_resize(
            &mut self,
            new_size: nice_plug::editor::dpi::Size,
            scale_factor: f64,
        ) -> Result<(), Box<dyn Error>> {
            let asked = NativeSize::from_size(new_size, scale_factor);
            self.0.lock().expect("asked").push(asked);
            Ok(())
        }
        fn destroyed(&mut self) {}
    }

    struct Poke(Arc<std::sync::atomic::AtomicUsize>);

    impl nice_plug::editor::HostMainThreadCaller for Poke {
        fn call_main_thread(&mut self) {
            self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// A choice applies at once in Ardour, not only on the next
    /// resize. Ardour embeds the window in a
    /// GtkSocket, which redirects the window's own resize and answers it at the old size, so
    /// baseview never asks the host (`bv/x11/sizing.rs:51-77`). A step choice must reach the
    /// host's `request_resize` itself, on the host's main thread: the window thread wakes it, and
    /// the next main-thread callback asks for the model's physical size — 1187 × 712 at 150 %,
    /// 1780.5 × 1068, whole px half away from zero: 1781 × 1068 (the module docs' rounding).
    #[test]
    fn a_step_choice_asks_the_host_for_its_size() {
        use crate::backend::PluginBackend;
        use crate::params::SauceEqParams;
        use sauceeq_ui::backend::ParamBackend;

        let opener = Arc::new(FakeOpener {
            seen: Arc::default(),
            opens: Mutex::default(),
            desktop: Mutex::default(),
            session: Mutex::default(),
            defaults: Mutex::default(),
            defaults_read: Mutex::default(),
            desktop_read: Mutex::default(),
        });
        let model = Arc::new(WindowModel::new(REFERENCE));
        let editor = WindowEditor::new(Arc::clone(&opener), Arc::clone(&model)).expect("built");
        let asked = Arc::new(Mutex::new(Vec::new()));
        let pokes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let host = HostMethods {
            callbacks: Box::new(AskedHost(Arc::clone(&asked))),
            main_thread_caller: Box::new(Poke(Arc::clone(&pokes))),
        };
        let gui = || GuiContext::new(Arc::new(NoHost));
        let spawned = editor
            .spawn(None, false, None, gui(), Some(host))
            .expect("spawned");
        // The window reports the scale it was made at (`editor::window_opened`): 1.0.
        model.window_opened(1.0);
        let backend = PluginBackend::new(Arc::new(SauceEqParams::default()), gui())
            .with_window_model(Arc::clone(&model), None);

        assert!(backend.choose_step(step(150)), "150 % is under the ceiling");
        assert!(
            pokes.load(std::sync::atomic::Ordering::Relaxed) >= 1,
            "the choice wakes the host's main thread"
        );
        spawned.handle.host_main_thread_callback(&spawned.window);
        assert_eq!(
            *asked.lock().expect("asked"),
            [px(1781, 1068)],
            "the host is asked for the step's physical size, once"
        );
    }

    /// A host that refuses every request (CLAP `request_resize` → false): each one is counted.
    struct RefusingHost(Arc<Mutex<Vec<NativeSize<u32>>>>);

    impl HostCallbacks for RefusingHost {
        fn request_resize(
            &mut self,
            new_size: dpi::Size,
            scale_factor: f64,
        ) -> Result<(), Box<dyn Error>> {
            let asked = NativeSize::from_size(new_size, scale_factor);
            self.0.lock().expect("asked").push(asked);
            Err("refused".into())
        }
        fn destroyed(&mut self) {}
    }

    /// One open window with host methods, at system scale 1.0, and a backend on its model.
    struct Hosted {
        editor: WindowEditor<Arc<FakeOpener>>,
        model: Arc<WindowModel>,
        backend: crate::backend::PluginBackend,
        spawned: Option<SpawnedEditor<WindowHandle<FakeHandle>>>,
        asked: Arc<Mutex<Vec<NativeSize<u32>>>>,
        pokes: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl Hosted {
        fn new(refuses: bool) -> Self {
            let (editor, _) = fresh();
            let model = Arc::clone(&editor.model);
            let asked = Arc::new(Mutex::new(Vec::new()));
            let pokes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let callbacks: Box<dyn HostCallbacks> = if refuses {
                Box::new(RefusingHost(Arc::clone(&asked)))
            } else {
                Box::new(AskedHost(Arc::clone(&asked)))
            };
            let host = HostMethods {
                callbacks,
                main_thread_caller: Box::new(Poke(Arc::clone(&pokes))),
            };
            let gui = || GuiContext::new(Arc::new(NoHost));
            let spawned = editor
                .spawn(None, false, None, gui(), Some(host))
                .expect("spawned");
            model.window_opened(1.0);
            let backend = crate::backend::PluginBackend::new(
                Arc::new(crate::params::SauceEqParams::default()),
                gui(),
            )
            .with_window_model(Arc::clone(&model), None);
            Self {
                editor,
                model,
                backend,
                spawned: Some(spawned),
                asked,
                pokes,
            }
        }

        fn handle(&self) -> &WindowHandle<FakeHandle> {
            &self.spawned.as_ref().expect("open").handle
        }

        fn window(&self) -> &HostedWindow<FakeWindow> {
            &self.spawned.as_ref().expect("open").window
        }

        fn link(&self) -> &HostLink {
            self.window().host.as_deref().expect("a host route")
        }

        /// The host's main thread runs the callback a wake asked for.
        fn callback(&self) {
            self.handle().host_main_thread_callback(self.window());
        }

        fn asked(&self) -> Vec<NativeSize<u32>> {
            self.asked.lock().expect("asked").clone()
        }

        fn pokes(&self) -> usize {
            self.pokes.load(std::sync::atomic::Ordering::Relaxed)
        }

        /// baseview's own request (its `HostCallback::Resized`, drained on the host's thread),
        /// through the adapter it was given.
        fn baseview_asks(&self, size: NativeSize<u32>) -> Result<(), Box<dyn Error>> {
            let mut host = self.window().inner.host.borrow_mut();
            let host = host.as_mut().expect("baseview's host methods");
            let physical = dpi::Size::Physical(dpi::PhysicalSize::new(size.width, size.height));
            host.callbacks.request_resize(physical, 1.0)
        }

        /// baseview's own wake, through the caller it was given.
        fn baseview_wakes(&self) {
            let mut host = self.window().inner.host.borrow_mut();
            let host = host.as_mut().expect("baseview's host methods");
            host.main_thread_caller.call_main_thread();
        }
    }

    /// C10: a second main-thread callback asks nothing more (the ask is sent once).
    #[test]
    fn a_second_callback_asks_nothing_more() {
        let h = Hosted::new(false);
        assert!(h.backend.choose_step(step(150)));
        h.callback();
        h.callback();
        assert_eq!(h.asked(), [px(1781, 1068)]);
        assert_eq!(h.pokes(), 1, "one wake per choice");
    }

    /// C10, C4 (latest only): two choices before the host's callback give one ask, for the last
    /// — 200 %: 1187 × 712 × 2 = 2374 × 1424.
    #[test]
    fn two_choices_before_a_callback_ask_once_for_the_last() {
        let h = Hosted::new(false);
        assert!(h.backend.choose_step(step(150)));
        assert!(h.backend.choose_step(step(200)));
        assert_eq!(h.pokes(), 2);
        h.callback();
        h.callback();
        assert_eq!(h.asked(), [px(2374, 1424)]);
    }

    /// A size row asks its native size, whole px half away from zero, at the step
    /// in force — 125 %: 1187 × 712 → 1483.75 × 890 → 1484 × 890; then 1001 × 701 UI →
    /// 1251.25 × 876.25 → 1251 × 876.
    #[test]
    fn a_size_choice_asks_its_native_size() {
        let h = Hosted::new(false);
        assert!(h.backend.choose_step(step(125)));
        h.callback();
        let st = h.backend.choose_size(UiSize {
            width: 1001.0,
            height: 701.0,
        });
        assert_eq!(st.size().width, 1001.0);
        h.callback();
        assert_eq!(h.asked(), [px(1484, 890), px(1251, 876)]);
        assert_eq!(h.pokes(), 2);
    }

    /// C10, C5: a refused ask is dropped — no second ask on later callbacks, no new wake — and
    /// is no longer in flight, so baseview's own requests reach the host again.
    #[test]
    fn a_refused_ask_is_not_retried() {
        let h = Hosted::new(true);
        assert!(h.backend.choose_step(step(150)));
        h.callback();
        h.callback();
        h.callback();
        assert_eq!(h.asked(), [px(1781, 1068)], "asked once, refused");
        assert_eq!(h.pokes(), 1, "no re-wake");
        assert_eq!(h.link().in_flight.get(), None);
        assert!(h.baseview_asks(px(1187, 712)).is_err(), "forwarded");
        assert_eq!(h.asked().len(), 2);
    }

    /// C5: the host's callbacks busy when the ask is sent (only reachable re-entrantly) drop it;
    /// it is not kept for a later callback.
    #[test]
    fn an_ask_meeting_busy_callbacks_is_dropped() {
        let h = Hosted::new(false);
        assert!(h.backend.choose_step(step(150)));
        {
            let _busy = h.link().callbacks.borrow_mut();
            h.callback();
        }
        h.callback();
        assert!(h.asked().is_empty());
        assert_eq!(h.link().in_flight.get(), None, "never sent: not in flight");
    }

    /// C10, C6: once the window's handle and window drop, a choice wakes nothing and asks
    /// nothing; a reopen without host methods asks nothing either.
    #[test]
    fn nothing_is_asked_after_the_window_closes() {
        let mut h = Hosted::new(false);
        drop(h.spawned.take());
        assert!(h.backend.choose_step(step(150)));
        assert_eq!(h.pokes(), 0);
        assert!(h.asked().is_empty());
        assert!(h.model.lock().host.is_none());
        let reopened = spawn(&h.editor, None, None);
        assert!(h.backend.choose_step(step(200)));
        reopened.handle.host_main_thread_callback(&reopened.window);
        assert!(reopened.window.host.is_none());
        assert_eq!(h.pokes(), 0);
        assert!(h.asked().is_empty());
    }

    /// C6: with no host methods (every host-less open), a choice behaves as before: nothing is
    /// stored, the callback only reaches the inner handle.
    #[test]
    fn without_host_methods_a_choice_asks_nothing() {
        let (editor, opener) = fresh();
        let spawned = spawn(&editor, None, None);
        let backend = crate::backend::PluginBackend::new(
            Arc::new(crate::params::SauceEqParams::default()),
            GuiContext::new(Arc::new(NoHost)),
        )
        .with_window_model(Arc::clone(&editor.model), None);
        assert!(backend.choose_step(step(150)));
        assert!(editor.model.lock().host.is_none());
        spawned.handle.host_main_thread_callback(&spawned.window);
        assert_eq!(opener.seen.count("host_main_thread_callback"), 1);
        assert!(
            spawned.window.inner.host.borrow().is_none(),
            "baseview: none"
        );
    }

    /// C12: only a user's choice asks. A host resize, a size check, a host scale, the window's
    /// own opens and resizes, and a backend update wake nothing and ask nothing.
    #[test]
    fn only_a_choice_asks_the_host() {
        let h = Hosted::new(false);
        let (handle, window) = (h.handle(), h.window());
        handle.set_size(px(1300, 800), window).expect("size");
        let _ = handle.adjust_size(px(1, 1), window);
        handle
            .set_fallback_scale_factor(1.25, window)
            .expect("scale");
        h.model.window_opened(1.0);
        h.model.window_resized(1.0, REFERENCE);
        h.backend.window_changed();
        h.callback();
        assert_eq!(h.pokes(), 0);
        assert!(h.asked().is_empty());
    }

    /// baseview's own route is unchanged with no ask in flight: its requests reach the host and
    /// its wakes reach the host's caller.
    #[test]
    fn baseview_requests_and_wakes_pass_through_with_no_ask_in_flight() {
        let h = Hosted::new(false);
        h.baseview_asks(px(1300, 800)).expect("forwarded");
        h.baseview_wakes();
        assert_eq!(h.asked(), [px(1300, 800)]);
        assert_eq!(h.pokes(), 1);
    }

    /// C8, the echo guard: with an ask in flight, baseview's request for another size (the
    /// GtkSocket echo at the old size) is not forwarded, and is not an error (an error makes
    /// baseview resize back); a request at the ask is forwarded.
    #[test]
    fn echo_guard_drops_another_size_while_an_ask_is_in_flight() {
        let h = Hosted::new(false);
        assert!(h.backend.choose_step(step(150)));
        h.callback();
        h.baseview_asks(px(1187, 712)).expect("dropped, Ok");
        assert_eq!(h.asked(), [px(1781, 1068)], "the echo is not forwarded");
        h.baseview_asks(px(1781, 1068)).expect("forwarded");
        assert_eq!(h.asked(), [px(1781, 1068), px(1781, 1068)]);
    }

    /// C8: any size is forwarded once the ask has been in flight for [`CHOICE_WAIT`].
    #[test]
    fn echo_guard_expires_after_the_choice_wait() {
        let h = Hosted::new(false);
        assert!(h.backend.choose_step(step(150)));
        h.callback();
        let armed = Instant::now()
            .checked_sub(CHOICE_WAIT)
            .expect("the clock is past the wait");
        h.link().in_flight.set(Some((px(1781, 1068), armed)));
        h.baseview_asks(px(1187, 712)).expect("forwarded");
        assert_eq!(h.asked(), [px(1781, 1068), px(1187, 712)]);
        assert_eq!(h.link().in_flight.get(), None);
    }

    /// C8 (the report's reading): the host's `set_size` at the ask re-arms the guard, because
    /// the echo follows that `set_size`; a `set_size` at another size does not.
    #[test]
    fn echo_guard_is_re_armed_by_the_hosts_size_at_the_ask() {
        let h = Hosted::new(false);
        assert!(h.backend.choose_step(step(150)));
        h.callback();
        let expired = Instant::now()
            .checked_sub(CHOICE_WAIT)
            .expect("the clock is past the wait");
        h.link().in_flight.set(Some((px(1781, 1068), expired)));
        h.handle()
            .set_size(px(1781, 1068), h.window())
            .expect("size");
        h.baseview_asks(px(1187, 712)).expect("dropped, Ok");
        assert_eq!(
            h.asked(),
            [px(1781, 1068)],
            "the echo after onSize: dropped"
        );
        h.link().in_flight.set(Some((px(1781, 1068), expired)));
        h.handle()
            .set_size(px(1700, 1000), h.window())
            .expect("size");
        h.baseview_asks(px(1187, 712)).expect("forwarded");
        assert_eq!(h.asked(), [px(1781, 1068), px(1187, 712)]);
    }

    /// C8's window is [`CHOICE_WAIT`] exactly: a request 1 ns inside it is held back, one at it
    /// passes. The wait is 250 ms.
    #[test]
    fn echo_guard_window_is_the_choice_wait() {
        let link = HostLink::new(Box::new(AskedHost(Arc::default())), false);
        let t0 = Instant::now();
        link.in_flight.set(Some((px(1781, 1068), t0)));
        let inside =
            t0 + std::time::Duration::from_millis(250) - std::time::Duration::from_nanos(1);
        assert!(!link.admits(px(1187, 712), inside));
        assert!(link.admits(px(1781, 1068), inside));
        assert!(link.admits(px(1187, 712), t0 + std::time::Duration::from_millis(250)));
        assert_eq!(link.in_flight.get(), None, "expired: cleared");
    }

    // --- Ardour's floor --------------------------------------------------------------------

    /// A GUI context for the plug-in API `0` (nothing else is used here).
    struct ApiHost(PluginApi);

    impl GuiContextInner for ApiHost {
        fn plugin_api(&self) -> PluginApi {
            self.0
        }
        unsafe fn raw_begin_set_parameter(&self, _: ParamPtr) {}
        unsafe fn raw_set_parameter_normalized(&self, _: ParamPtr, _: f32) {}
        unsafe fn raw_end_set_parameter(&self, _: ParamPtr) {}
        fn get_state(&self) -> PluginState {
            NoHost.get_state()
        }
        fn set_state(&self, _: PluginState) {}
        fn request_restart(&self) {}
    }

    /// One task on nice-plug's `IRunLoop` queue (`view.rs:297-300, 399`; FIFO).
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Task {
        /// `Task::RequestResize` → `WrapperView::request_resize` → `resizeView`.
        Resize(NativeSize<u32>),
        /// `Task::CallMainThread` → `host_main_thread_callback`.
        CallMainThread,
    }

    /// The run loop the fake host's callbacks post to, and every size asked of it.
    #[derive(Default)]
    struct RunLoop {
        tasks: std::collections::VecDeque<Task>,
        asked: Vec<NativeSize<u32>>,
        /// Posting fails (`ResizeError::FailedToPostTask`, `view.rs:511-514`).
        refuse: bool,
    }

    /// nice-plug's VST3 host callbacks: `request_resize` posts a task and returns
    /// (`view.rs:500-522`).
    struct PostingCallbacks(Arc<Mutex<RunLoop>>);

    impl HostCallbacks for PostingCallbacks {
        fn request_resize(
            &mut self,
            new_size: dpi::Size,
            scale_factor: f64,
        ) -> Result<(), Box<dyn Error>> {
            let size = NativeSize::from_size(new_size, scale_factor);
            let mut run_loop = self.0.lock().expect("run loop");
            run_loop.asked.push(size);
            if run_loop.refuse {
                return Err("failed to post the task".into());
            }
            run_loop.tasks.push_back(Task::Resize(size));
            Ok(())
        }
        fn destroyed(&mut self) {}
    }

    /// nice-plug's VST3 main-thread caller: posts `Task::CallMainThread` (`view.rs:538-552`).
    struct PostingCaller(Arc<Mutex<RunLoop>>);

    impl HostMainThreadCaller for PostingCaller {
        fn call_main_thread(&mut self) {
            let mut run_loop = self.0.lock().expect("run loop");
            run_loop.tasks.push_back(Task::CallMainThread);
        }
    }

    /// Which `resize_callback` the fake runs (`gtk2_ardour/vst3_x11_plugin_ui.cc`).
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Requisition {
        /// Before Ardour 9.10 (x11ui:124-145): `_req_ = n` only when `canResize` is false.
        OnRefusal,
        /// Ardour 9.10 (x11ui:124-146): `_req_ = n` first, always.
        Always,
    }

    /// Every test of the fake runs against both.
    const BOTH: [Requisition; 2] = [Requisition::OnRefusal, Requisition::Always];

    /// When baseview's echo of a host drag step arrives: its `ConfigureNotify` before or after
    /// the host's `set_size` for that step.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Echo {
        Before,
        After,
    }

    /// Ardour 9's VST3 X11 plug-in window as a fake (`gtk2_ardour/vst3_x11_plugin_ui.cc`,
    /// `x11ui`), with nice-plug's wrapper and the GTK / window-manager steps it relies on. Socket
    /// sizes only: Ardour's 38 px strip above the socket is constant and left out.
    /// - `canResize` is [`WindowEditor::resize_hint`], `getSize` is [`Editor::size`].
    /// - `resizeView(n)` = `resize_callback(n)`, then `onSize(n)` (`vst3_plugin.cc:3470-3474`).
    /// - `resize_callback` ([`Requisition`]): `canResize` → the toplevel is resized, which the
    ///   window manager clamps against the hint **as last applied**; else `queue_resize`. `_req_
    ///   = n` when `canResize` is false (before 9.10), or always (9.10).
    /// - `view_size_allocate` (x11ui:96-121): `onSize(allocation)` when `getSize` differs and
    ///   `canResize` is true.
    /// - A host `set_size` that reaches the inner window resizes the embedded X window; the
    ///   socket answers its `ConfigureRequest` with `queue_resize` (`gtksocket-x11.c:468-488`).
    /// - The hint (`WM_NORMAL_HINTS` minimum = the requisition = `_req_`,
    ///   `gtkwindow.c:6585-6590`) is applied only at GTK's resize idle, which runs after the
    ///   task pump; the idle keeps the size (grown to the requisition if below it) and re-emits
    ///   the socket's allocation (`gtkwindow.c:6217-6220, 6402`, `gtkwidget.c:4120-4152`).
    struct Ardour<'a> {
        editor: &'a WindowEditor<Arc<FakeOpener>>,
        requisition: Requisition,
        run_loop: Arc<Mutex<RunLoop>>,
        spawned: Option<SpawnedEditor<WindowHandle<FakeHandle>>>,
        /// Every `resize_callback`: its size and what `canResize` answered.
        resizes: Vec<(NativeSize<u32>, bool)>,
        /// `_req_width × _req_height`.
        req: NativeSize<u32>,
        /// The window manager's minimum, as GTK's idle last applied it.
        hint: NativeSize<u32>,
        /// The socket's allocation.
        frame: NativeSize<u32>,
        /// `queue_resize` called since the last idle.
        resize_queued: bool,
        /// A toplevel resize the window manager granted, delivered at the next idle.
        configure: Option<NativeSize<u32>>,
        /// The model's physical size after every step of the sequence (review C4 iv).
        log: Vec<NativeSize<u32>>,
    }

    fn at_least(a: NativeSize<u32>, b: NativeSize<u32>) -> NativeSize<u32> {
        px(a.width.max(b.width), a.height.max(b.height))
    }

    impl<'a> Ardour<'a> {
        /// A new `PluginUIWindow` for the plug-in API `api`: the ctor's `getSize`
        /// (`set_default_size`, `plugin_ui.cc:187-197`), Ardour's own saved frame when a session
        /// has one (`window_proxy.cc:377-378`), then [`Ardour::realize`].
        fn open(
            editor: &'a WindowEditor<Arc<FakeOpener>>,
            requisition: Requisition,
            api: PluginApi,
            saved_frame: Option<NativeSize<u32>>,
        ) -> Self {
            Self::open_on(editor, requisition, api, saved_frame, Arc::default())
        }

        /// [`Ardour::open`] with the run loop `run_loop`.
        fn open_on(
            editor: &'a WindowEditor<Arc<FakeOpener>>,
            requisition: Requisition,
            api: PluginApi,
            saved_frame: Option<NativeSize<u32>>,
            run_loop: Arc<Mutex<RunLoop>>,
        ) -> Self {
            let default = editor.size();
            let mut host = Self {
                editor,
                requisition,
                run_loop,
                spawned: None,
                resizes: Vec::new(),
                req: default,
                hint: default,
                frame: saved_frame.unwrap_or(default),
                resize_queued: false,
                configure: None,
                log: Vec::new(),
            };
            host.log();
            host.realize(api);
            host
        }

        /// Realize → `attached` (our `spawn`) → `getSize` → `_req_` (x11ui:63-86), then
        /// `gtk_window_show`: the hint from the requisition and one synchronous allocation of at
        /// least it (`gtkwindow.c:4526, 4546`). Also a new `attached` after a destroyed GUI.
        fn realize(&mut self, api: PluginApi) {
            let methods = HostMethods {
                callbacks: Box::new(PostingCallbacks(Arc::clone(&self.run_loop))),
                main_thread_caller: Box::new(PostingCaller(Arc::clone(&self.run_loop))),
            };
            let gui = GuiContext::new(Arc::new(ApiHost(api)));
            let spawned = self
                .editor
                .spawn(None, false, None, gui, Some(methods))
                .expect("spawned");
            self.spawned = Some(spawned);
            self.log();
            self.req = self.editor.size();
            self.hint = self.req;
            self.frame = at_least(self.frame, self.req);
            self.allocate();
        }

        fn can_resize(&self) -> bool {
            self.editor.resize_hint().can_resize
        }

        fn log(&mut self) {
            self.log.push(self.editor.model.native_size());
        }

        /// `onSize(n)`: when it reaches the inner window, the socket's size is asked again at the
        /// next idle (the embedded window's `ConfigureRequest`, `gtksocket-x11.c:468-488`).
        fn on_size(&mut self, n: NativeSize<u32>) {
            let s = self.spawned.as_ref().expect("open");
            let before = self.editor.opener.seen.count("set_size");
            s.handle.set_size(n, &s.window).expect("onSize");
            if self.editor.opener.seen.count("set_size") > before {
                self.resize_queued = true;
            }
        }

        /// `view_size_allocate` (x11ui:96-121).
        fn allocate(&mut self) {
            if self.spawned.is_some() && self.editor.size() != self.frame && self.can_resize() {
                self.on_size(self.frame);
            }
            self.log();
        }

        /// baseview's own request for `n` (its `ConfigureNotify` taken as its own change,
        /// `bv/x11/sizing.rs:31-80`), through the callbacks this open's `spawn` handed it.
        fn echo(&self, n: NativeSize<u32>) {
            let s = self.spawned.as_ref().expect("open");
            let mut host = s.window.inner.host.borrow_mut();
            let host = host.as_mut().expect("baseview's host methods");
            let physical = dpi::Size::Physical(dpi::PhysicalSize::new(n.width, n.height));
            host.callbacks
                .request_resize(physical, 1.0)
                .expect("never an error");
        }

        /// A host drag step to `n` with baseview's echo of the size the step gives, `echo`.
        fn drag_echoed(&mut self, n: NativeSize<u32>, echo: Echo) {
            let given = at_least(n, self.hint);
            if echo == Echo::Before {
                self.echo(given);
            }
            self.drag(n);
            if echo == Echo::After {
                self.echo(given);
            }
        }

        /// One `onFDIsSet` pass: every task, those posted during the pass too
        /// (`view.rs:843-851`). A closed editor skips a resize (`inner.rs:735-747`). Bounded: a
        /// loop fails the test.
        fn pump(&mut self) {
            for _ in 0..64 {
                let task = self.run_loop.lock().expect("run loop").tasks.pop_front();
                let Some(task) = task else {
                    return;
                };
                match task {
                    Task::Resize(n) if self.spawned.is_some() => {
                        self.resize_callback(n);
                        self.on_size(n);
                    }
                    Task::Resize(_) => {}
                    Task::CallMainThread => {
                        if let Some(s) = &self.spawned {
                            s.handle.host_main_thread_callback(&s.window);
                        }
                    }
                }
                self.log();
            }
            panic!("the run loop never empties: a resize loop");
        }

        /// `resize_callback` (x11ui:124-145 before 9.10, 124-146 in it).
        fn resize_callback(&mut self, n: NativeSize<u32>) {
            let can_resize = self.can_resize();
            self.resizes.push((n, can_resize));
            if self.requisition == Requisition::Always {
                self.req = n;
            }
            if can_resize {
                self.configure = Some(at_least(n, self.hint));
            } else {
                self.req = n;
                self.resize_queued = true;
            }
        }

        /// The next main-loop pass after the pump: the window manager's ConfigureNotify for a
        /// granted toplevel resize, then GTK's resize idle (the hint from the requisition, the
        /// size kept or grown to it, the socket's allocation re-emitted).
        fn idle(&mut self) {
            if let Some(size) = self.configure.take() {
                self.frame = size;
                self.allocate();
            }
            if self.resize_queued {
                self.resize_queued = false;
                self.hint = self.req;
                self.frame = at_least(self.frame, self.req);
                self.allocate();
            }
        }

        /// The task pump and the idle after it.
        fn settle(&mut self) {
            self.pump();
            self.idle();
        }

        /// The user drags the frame to `n`: the window manager holds it at the hint.
        fn drag(&mut self, n: NativeSize<u32>) {
            self.frame = at_least(n, self.hint);
            self.allocate();
        }

        /// The GUI is destroyed (PluginGUIDestroy, or the plug-in window freed).
        fn destroy(&mut self) {
            self.spawned = None;
        }

        fn asked(&self) -> Vec<NativeSize<u32>> {
            self.run_loop.lock().expect("run loop").asked.clone()
        }

        fn queued(&self) -> usize {
            self.run_loop.lock().expect("run loop").tasks.len()
        }
    }

    /// The minimum at 100 %: `MIN_UI_SIZE` (920 × 384) in px.
    const FLOOR_1X: NativeSize<u32> = NativeSize {
        width: 920,
        height: 384,
    };

    /// An editor in an Ardour process with the desktop at Xft.dpi `dpi` and the session's window
    /// keys `session`.
    fn in_ardour(dpi: u32, session: Saved) -> (WindowEditor<Arc<FakeOpener>>, Arc<FakeOpener>) {
        let (editor, opener) = fresh();
        opener
            .seen
            .ardour
            .store(true, std::sync::atomic::Ordering::Relaxed);
        desktop(&opener, Some(dpi));
        *opener.session.lock().expect("session") = Some(session);
        (editor, opener)
    }

    /// A backend on `editor`'s model, as the open window's.
    fn backend_on(editor: &WindowEditor<Arc<FakeOpener>>) -> crate::backend::PluginBackend {
        crate::backend::PluginBackend::new(
            Arc::new(crate::params::SauceEqParams::default()),
            GuiContext::new(Arc::new(ApiHost(PluginApi::Vst3))),
        )
        .with_window_model(Arc::clone(&editor.model), None)
    }

    /// The backend writes the session's window keys from the model's state
    /// (`backend.rs:858-886`).
    fn keys_written(editor: &WindowEditor<Arc<FakeOpener>>, opener: &FakeOpener) {
        let values = editor.model.state().session_values();
        *opener.session.lock().expect("session") = Some(Saved::from_session(|k| {
            values.iter().find(|(key, _)| *key == k).map(|v| v.1)
        }));
    }

    /// The user's case (hands-on on 921582d5): a session saved at 2256 × 1093 opens there, and
    /// after the first main-loop pass Ardour's stored minimum (`_req_`, the hint) is the
    /// plug-in's, 920 × 384, with the frame unmoved. The floor's echo reaches neither the inner
    /// window nor the model: no state of the sequence is 920 × 384 (review C4 iv), so the
    /// session keys, written from the state, never are.
    #[test]
    fn ardour_saved_2256x1093_opens_there_with_the_floor_at_the_minimum() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, opener) = in_ardour(96, saved(2256.0, 1093.0, Scaling::MonitorDefault));
            let mut ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            assert_eq!(ardour.req, px(2256, 1093), "realize stores the saved size");
            assert_eq!(ardour.asked(), [FLOOR_1X], "one floor ask, posted");
            assert!(
                !ardour.can_resize(),
                "canResize answers false while it flies"
            );
            ardour.settle();
            assert_eq!(ardour.req, FLOOR_1X, "Ardour's stored minimum is lowered");
            assert_eq!(ardour.hint, FLOOR_1X, "and applied at the idle");
            assert_eq!(ardour.frame, px(2256, 1093), "the frame does not move");
            assert_eq!(editor.size(), px(2256, 1093));
            assert!(ardour.can_resize(), "the flight ended at the echo");
            assert_eq!(opener.seen.count("set_size"), 0, "no inner set_size");
            assert!(
                ardour.log.iter().all(|s| *s == px(2256, 1093)),
                "every model state of the sequence: {:?}",
                ardour.log
            );
            assert_eq!(ardour.asked(), [FLOOR_1X], "nothing else asked");
        }
    }

    /// After that open a host drag down to 1312 × 668 is taken (the window manager's minimum is
    /// 920 × 384). Fails with the floor ask removed: the frame stays at 2256 × 1093.
    #[test]
    fn ardour_drag_to_1312x668_is_taken() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, _opener) = in_ardour(96, saved(2256.0, 1093.0, Scaling::MonitorDefault));
            let mut ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            ardour.settle();
            ardour.drag(px(1312, 668));
            assert_eq!(ardour.frame, px(1312, 668));
            assert_eq!(editor.size(), px(1312, 668));
            ardour.drag(px(800, 300));
            assert_eq!(ardour.frame, FLOOR_1X, "down to the minimum, no further");
            assert_eq!(editor.size(), FLOOR_1X);
            ardour.drag(px(2256, 1093));
            assert_eq!(editor.size(), px(2256, 1093), "and up again");
        }
    }

    /// A reopen (a new `PluginUIWindow`: a session load or a destroyed GUI) comes back at the
    /// last size, 1312 × 668, and lowers the floor again.
    #[test]
    fn ardour_reopen_comes_at_1312x668() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, opener) = in_ardour(96, saved(2256.0, 1093.0, Scaling::MonitorDefault));
            let mut ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            ardour.settle();
            ardour.drag(px(1312, 668));
            keys_written(&editor, &opener);
            ardour.destroy();
            drop(ardour);
            let mut ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            assert_eq!(ardour.frame, px(1312, 668));
            ardour.settle();
            assert_eq!(ardour.req, FLOOR_1X);
            assert_eq!(ardour.hint, FLOOR_1X);
            assert_eq!(ardour.frame, px(1312, 668));
            assert_eq!(editor.size(), px(1312, 668));
        }
    }

    /// A size row below the opening size is followed: 1187 × 712 from 2256 × 1093.
    #[test]
    fn ardour_size_row_below_the_opening_size_is_followed() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, _opener) = in_ardour(96, saved(2256.0, 1093.0, Scaling::MonitorDefault));
            let mut ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            ardour.settle();
            let state = backend_on(&editor).choose_size(REFERENCE);
            assert_eq!(state.size(), REFERENCE);
            ardour.settle();
            assert_eq!(ardour.frame, px(1187, 712));
            assert_eq!(editor.size(), px(1187, 712));
            assert_eq!(
                ardour.asked(),
                [FLOOR_1X, px(1187, 712), FLOOR_1X],
                "the floor ask follows the choice"
            );
        }
    }

    /// Review C4 vi (C1 a): a step 150 → 100 % below the opening size is followed, the floor ask
    /// after it and not with it — 1600 × 900 at 150 % opens at 2400 × 1350; at 100 % it is
    /// 1600 × 900.
    #[test]
    fn ardour_step_150_to_100_below_the_opening_size_is_followed() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, _opener) = in_ardour(96, saved(1600.0, 900.0, step(150)));
            let mut ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            assert_eq!(ardour.frame, px(2400, 1350));
            ardour.settle();
            assert!(backend_on(&editor).choose_step(step(100)));
            ardour.settle();
            assert_eq!(ardour.frame, px(1600, 900));
            assert_eq!(editor.size(), px(1600, 900));
            assert_eq!(
                ardour.asked(),
                [FLOOR_1X, px(1600, 900), FLOOR_1X],
                "the floor ask follows the choice"
            );
            assert_eq!(
                ardour.resizes,
                [(FLOOR_1X, false), (px(1600, 900), true), (FLOOR_1X, false)],
                "the choice meets canResize true"
            );
            assert_eq!(ardour.hint, FLOOR_1X);
        }
    }

    /// A host that never runs the floor ask: the saved size is kept (model and keys
    /// 2256 × 1093), `canResize` stays false until the window closes, then answers true again.
    #[test]
    fn ardour_ignoring_the_floor_ask_keeps_the_saved_size() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, _opener) = in_ardour(96, saved(2256.0, 1093.0, Scaling::MonitorDefault));
            let mut ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            ardour.run_loop.lock().expect("run loop").tasks.clear();
            ardour.idle();
            assert_eq!(editor.size(), px(2256, 1093));
            assert_eq!(
                editor.model.state().session_values()[..2],
                [("window_w", 2256.0), ("window_h", 1093.0)]
            );
            assert!(!ardour.can_resize());
            ardour.destroy();
            assert!(ardour.can_resize(), "the close ends the flight");
        }
    }

    /// Review C2: only `set_size` at the floor ends the flight, once, and touches nothing; a
    /// size other than the floor during the flight goes the normal way and the flight goes on;
    /// after it, the floor size goes the normal way too.
    #[test]
    fn floor_echo_is_swallowed_once() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, opener) = in_ardour(96, saved(2256.0, 1093.0, Scaling::MonitorDefault));
            let ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            let s = ardour.spawned.as_ref().expect("open");
            s.handle.set_size(px(2000, 1000), &s.window).expect("size");
            assert_eq!(
                opener.seen.count("set_size"),
                1,
                "another size: the normal way"
            );
            assert_eq!(editor.size(), px(2000, 1000));
            assert!(!ardour.can_resize(), "the flight goes on");
            s.handle.set_size(FLOOR_1X, &s.window).expect("swallowed");
            assert_eq!(opener.seen.count("set_size"), 1, "the echo: not forwarded");
            assert_eq!(editor.size(), px(2000, 1000), "the model untouched");
            assert!(ardour.can_resize(), "the flight ended");
            s.handle.set_size(FLOOR_1X, &s.window).expect("size");
            assert_eq!(opener.seen.count("set_size"), 2, "once only");
            assert_eq!(editor.size(), FLOOR_1X);
        }
    }

    /// The floor ask is not a choice: it arms neither the echo guard nor the choice wait.
    /// baseview's own requests are dropped while it flies (so no other `resizeView` meets
    /// `canResize` false) and after it (never forwarded in a floor host).
    #[test]
    fn floor_ask_skips_the_echo_guard_and_choice_wait() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, _opener) = in_ardour(96, saved(2256.0, 1093.0, Scaling::MonitorDefault));
            let mut ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            let baseview_asks = |ardour: &Ardour<'_>, size: NativeSize<u32>| {
                let s = ardour.spawned.as_ref().expect("open");
                let link = s.window.host.as_deref().expect("a host route");
                assert_eq!(link.in_flight.get(), None, "the echo guard is not armed");
                let mut host = s.window.inner.host.borrow_mut();
                let host = host.as_mut().expect("baseview's host methods");
                let physical = dpi::Size::Physical(dpi::PhysicalSize::new(size.width, size.height));
                host.callbacks.request_resize(physical, 1.0)
            };
            baseview_asks(&ardour, px(1500, 900)).expect("dropped, Ok");
            assert_eq!(ardour.asked(), [FLOOR_1X], "dropped while the floor flies");
            ardour.settle();
            baseview_asks(&ardour, px(1500, 900)).expect("dropped, Ok");
            assert_eq!(ardour.asked(), [FLOOR_1X], "dropped after it too");
        }
    }

    /// Other hosts and CLAP are unchanged: no floor ask, `canResize` true from the open.
    #[test]
    fn other_hosts_and_clap_are_unchanged() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, opener) = in_ardour(96, saved(2256.0, 1093.0, Scaling::MonitorDefault));
            let mut clap = Ardour::open(&editor, kind, PluginApi::Clap, None);
            assert!(
                clap.asked().is_empty(),
                "CLAP in Ardour's process: nothing asked"
            );
            assert!(clap.can_resize());
            clap.destroy();
            drop(clap);
            opener
                .seen
                .ardour
                .store(false, std::sync::atomic::Ordering::Relaxed);
            let mut other = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            assert!(other.asked().is_empty(), "another VST3 host: nothing asked");
            assert!(other.can_resize());
            other.settle();
            assert_eq!(other.req, px(2256, 1093), "its floor stays where it was");
            assert_eq!(editor.resize_hint(), RESIZE_HINT);
        }
    }

    /// Review C2: a refused post (`FailedToPostTask`) ends the flight at once: `canResize` true,
    /// Ardour's floor where it was.
    #[test]
    fn ardour_refused_floor_post_ends_the_flight_at_once() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, _opener) = in_ardour(96, saved(2256.0, 1093.0, Scaling::MonitorDefault));
            let run_loop = Arc::new(Mutex::new(RunLoop {
                refuse: true,
                ..RunLoop::default()
            }));
            let mut ardour = Ardour::open_on(&editor, kind, PluginApi::Vst3, None, run_loop);
            assert_eq!(ardour.asked(), [FLOOR_1X], "asked once");
            assert!(ardour.can_resize(), "the refusal ended the flight");
            ardour.settle();
            assert_eq!(ardour.req, px(2256, 1093), "today's floor");
            assert_eq!(editor.size(), px(2256, 1093));
        }
    }

    /// Review C2: a window's close ends only its own open's flight (`Arc::ptr_eq`): a second
    /// open's floor still flies and is lowered after the first window is gone.
    #[test]
    fn ardour_a_close_leaves_another_opens_flight() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, opener) = in_ardour(96, saved(2256.0, 1093.0, Scaling::MonitorDefault));
            let mut first = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            let mut second = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            first.destroy();
            first.settle();
            assert!(!second.can_resize(), "the second open's flight goes on");
            second.settle();
            assert_eq!(second.req, FLOOR_1X);
            assert!(second.can_resize());
            assert_eq!(editor.size(), px(2256, 1093));
            assert_eq!(opener.seen.count("set_size"), 0);
        }
    }

    /// Opening at the minimum already (S = F): nothing is sent.
    #[test]
    fn ardour_opening_at_the_minimum_asks_nothing() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, _opener) = in_ardour(96, saved(920.0, 384.0, Scaling::MonitorDefault));
            let ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            assert!(ardour.asked().is_empty());
            assert!(ardour.can_resize());
        }
    }

    /// Review C4 i: Ardour's own saved frame (2600 × 1200, larger than the saved 2256 × 1093)
    /// gives a first allocation other than S while the floor flies: skipped (`canResize`
    /// false), then taken at the idle that re-emits the allocation after the pump.
    #[test]
    fn ardour_first_allocation_during_the_flight_is_taken_after_the_pump() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, _opener) = in_ardour(96, saved(2256.0, 1093.0, Scaling::MonitorDefault));
            let mut ardour = Ardour::open(&editor, kind, PluginApi::Vst3, Some(px(2600, 1200)));
            assert_eq!(ardour.frame, px(2600, 1200));
            assert_eq!(
                editor.size(),
                px(2256, 1093),
                "skipped while the floor flies"
            );
            ardour.pump();
            assert_eq!(editor.size(), px(2256, 1093), "the echo is swallowed");
            ardour.idle();
            assert_eq!(
                editor.size(),
                px(2600, 1200),
                "healed by the re-emitted allocation"
            );
            assert_eq!(ardour.hint, FLOOR_1X);
        }
    }

    /// Review C4 ii: a second `spawn` after a destroyed GUI (PluginGUIDestroy) lowers the floor
    /// again; hiding and showing (PluginGUIHide, Ardour's default) posts nothing.
    #[test]
    fn ardour_each_spawn_lowers_the_floor_and_hide_show_posts_nothing() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, _opener) = in_ardour(96, saved(2256.0, 1093.0, Scaling::MonitorDefault));
            let mut ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            ardour.settle();
            {
                let s = ardour.spawned.as_ref().expect("open");
                s.handle.hide(&s.window).expect("hide");
                s.handle.show(&s.window).expect("show");
            }
            assert_eq!(ardour.queued(), 0, "hide and show post nothing");
            assert_eq!(ardour.asked(), [FLOOR_1X]);
            ardour.destroy();
            ardour.realize(PluginApi::Vst3);
            assert_eq!(
                ardour.req,
                px(2256, 1093),
                "a new attached reads the size again"
            );
            assert_eq!(
                ardour.asked(),
                [FLOOR_1X, FLOOR_1X],
                "and the floor is asked again"
            );
            ardour.settle();
            assert_eq!(ardour.req, FLOOR_1X);
            assert_eq!(editor.size(), px(2256, 1093));
        }
    }

    /// Review C4 iii: the window closes with the floor ask still queued: the task is skipped
    /// (a closed editor), the model is untouched, the flight is gone.
    #[test]
    fn ardour_close_with_the_floor_queued_skips_it() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, opener) = in_ardour(96, saved(2256.0, 1093.0, Scaling::MonitorDefault));
            let mut ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            ardour.destroy();
            assert!(ardour.can_resize(), "the drop cleared the flight");
            ardour.settle();
            assert_eq!(
                ardour.req,
                px(2256, 1093),
                "the skipped task changed nothing"
            );
            assert_eq!(editor.size(), px(2256, 1093));
            assert_eq!(opener.seen.count("set_size"), 0);
        }
    }

    /// Review C4 vii: the floor is never raised. After a step up (1312 × 668 at 100 % → 150 %,
    /// 1968 × 1002) a drag to 1000 × 500 is above the window manager's 920 × 384 and below
    /// `MIN_UI_SIZE` × 1.5 (1380 × 576): the model holds 1380 × 576, nothing more is asked after
    /// the step and its floor ask, no loop.
    #[test]
    fn ardour_after_a_step_up_a_drag_below_the_minimum_holds_the_minimum() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, _opener) = in_ardour(96, saved(1312.0, 668.0, Scaling::MonitorDefault));
            let mut ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            ardour.settle();
            assert!(backend_on(&editor).choose_step(step(150)));
            ardour.settle();
            assert_eq!(ardour.frame, px(1968, 1002));
            assert_eq!(ardour.hint, FLOOR_1X, "the floor is not raised");
            ardour.drag(px(1000, 500));
            assert_eq!(ardour.frame, px(1000, 500));
            assert_eq!(editor.model.native_size(), px(1380, 576));
            ardour.settle();
            ardour.settle();
            assert_eq!(
                ardour.asked(),
                [FLOOR_1X, px(1968, 1002), FLOOR_1X],
                "nothing more asked"
            );
            assert_eq!(ardour.queued(), 0);
            assert_eq!(ardour.frame, px(1000, 500));
        }
    }

    /// C1 a: the floor is the minimum at the lowest scale the window can reach. On a desktop at
    /// 150 % that is 100 % (`Step(100)`): 920 × 384, not 1380 × 576. At 75 % (Xft.dpi 72) it is
    /// the system scale: 690 × 288.
    ///
    /// Not on macOS: there the wrapper's native size is in points, so the sizes this fake host
    /// records at a system scale other than 1 are the px divided by it (613 × 256 for the first).
    /// Ardour's floor is an X11 matter.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn ardour_floor_is_the_minimum_at_the_lowest_scale() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, _opener) = in_ardour(144, saved(1312.0, 668.0, Scaling::MonitorDefault));
            let ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            assert_eq!(ardour.frame, px(1968, 1002));
            assert_eq!(ardour.asked(), [FLOOR_1X]);
            drop(ardour);
            let (editor, _opener) = in_ardour(72, saved(1312.0, 668.0, Scaling::MonitorDefault));
            let ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            assert_eq!(ardour.frame, px(984, 501));
            assert_eq!(ardour.asked(), [px(690, 288)]);
        }
    }

    // --- Ardour 9.10 keeps every `resizeView` size as the minimum ----------------------------

    fn ui(width: f64, height: f64) -> UiSize {
        UiSize { width, height }
    }

    /// The user's case on Ardour 9.10 (hands-on on 80f4966d): opened large, then dragged bigger
    /// with baseview echoing every step, before or after the step's `set_size`. After the idle
    /// the window manager's minimum is still the floor, so a drag down to 1312 × 668 and to the
    /// floor is taken. Fails against `Always` with the echo forwarded.
    #[test]
    fn ardour_echoed_drag_bigger_keeps_the_floor() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, _opener) = in_ardour(96, saved(2256.0, 1093.0, Scaling::MonitorDefault));
            let mut ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            ardour.settle();
            let steps = [
                (px(2300, 1100), Echo::Before),
                (px(2350, 1130), Echo::After),
                (px(2400, 1160), Echo::Before),
                (px(2500, 1200), Echo::After),
            ];
            for (n, echo) in steps {
                ardour.drag_echoed(n, echo);
                ardour.settle();
                assert_eq!(ardour.frame, n, "the drag step is taken");
                assert_eq!(ardour.hint, FLOOR_1X, "the hint is F");
            }
            assert_eq!(editor.size(), px(2500, 1200));
            ardour.drag(px(1312, 668));
            assert_eq!(ardour.frame, px(1312, 668));
            assert_eq!(editor.size(), px(1312, 668));
            ardour.drag(FLOOR_1X);
            assert_eq!(ardour.frame, FLOOR_1X);
            assert_eq!(editor.size(), FLOOR_1X);
        }
    }

    /// In a floor host baseview's own requests are never forwarded, with or without an ask in
    /// flight: nothing is asked or queued, and the echo is not an error (an error makes
    /// baseview resize back).
    #[test]
    fn ardour_baseview_echo_is_never_forwarded() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, _opener) = in_ardour(96, saved(2256.0, 1093.0, Scaling::MonitorDefault));
            let mut ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            ardour.settle();
            ardour.drag_echoed(px(2300, 1100), Echo::Before);
            ardour.drag_echoed(px(2400, 1160), Echo::After);
            assert_eq!(ardour.queued(), 0, "nothing queued");
            backend_on(&editor).choose_size(REFERENCE);
            ardour.pump();
            ardour.echo(px(1187, 712));
            ardour.echo(px(1400, 800));
            assert_eq!(ardour.queued(), 0, "nothing queued with a choice in flight");
            assert_eq!(ardour.asked(), [FLOOR_1X, px(1187, 712), FLOOR_1X]);
        }
    }

    /// A size row below (1187 × 712 from 2256 × 1093) and then above (1600 × 900 from
    /// 1000 × 500) the current size: the frame is the row's, the hint the floor after the idle,
    /// and a drag below the row is taken.
    #[test]
    fn ardour_size_row_below_and_above_keeps_the_floor() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, _opener) = in_ardour(96, saved(2256.0, 1093.0, Scaling::MonitorDefault));
            let mut ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            ardour.settle();
            let backend = backend_on(&editor);
            backend.choose_size(REFERENCE);
            ardour.settle();
            assert_eq!(ardour.frame, px(1187, 712), "below: the frame is C");
            assert_eq!(ardour.hint, FLOOR_1X, "below: the hint is F");
            ardour.drag(px(1000, 500));
            assert_eq!(ardour.frame, px(1000, 500), "a drag below C is taken");
            assert_eq!(editor.size(), px(1000, 500));
            backend.choose_size(ui(1600.0, 900.0));
            ardour.settle();
            assert_eq!(ardour.frame, px(1600, 900), "above: the frame is C");
            assert_eq!(ardour.hint, FLOOR_1X, "above: the hint is F");
            ardour.drag(px(1100, 600));
            assert_eq!(ardour.frame, px(1100, 600), "a drag below C is taken");
            assert_eq!(editor.size(), px(1100, 600));
            assert_eq!(
                ardour.asked(),
                [FLOOR_1X, px(1187, 712), FLOOR_1X, px(1600, 900), FLOOR_1X]
            );
        }
    }

    /// The choice's own `resizeView` meets `canResize` true, so the frame follows it; the floor
    /// ask after it meets false. Fails with the floor flight started at the choice's post.
    #[test]
    fn ardour_choice_meets_can_resize_true() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, _opener) = in_ardour(96, saved(2256.0, 1093.0, Scaling::MonitorDefault));
            let mut ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            ardour.settle();
            let backend = backend_on(&editor);
            backend.choose_size(REFERENCE);
            ardour.settle();
            assert_eq!(ardour.frame, px(1187, 712), "the frame follows the choice");
            backend.choose_size(ui(1600.0, 900.0));
            ardour.settle();
            assert_eq!(ardour.frame, px(1600, 900), "the frame follows the choice");
            assert_eq!(
                ardour.resizes,
                [
                    (FLOOR_1X, false),
                    (px(1187, 712), true),
                    (FLOOR_1X, false),
                    (px(1600, 900), true),
                    (FLOOR_1X, false)
                ]
            );
            assert!(ardour.can_resize(), "every flight ended");
        }
    }

    /// A grip drag: five size choices in a row down from 2256 × 1093 (the latest-only slot
    /// takes the 1st and 4th over), with task passes between. The frame is at the last, the
    /// hint the floor, the run loop empty.
    #[test]
    fn ardour_grip_stream_keeps_the_floor() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, _opener) = in_ardour(96, saved(2256.0, 1093.0, Scaling::MonitorDefault));
            let mut ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            ardour.settle();
            let backend = backend_on(&editor);
            backend.choose_size(ui(2000.0, 1000.0));
            backend.choose_size(ui(1800.0, 900.0));
            ardour.pump();
            backend.choose_size(ui(1600.0, 800.0));
            ardour.pump();
            backend.choose_size(ui(1400.0, 700.0));
            backend.choose_size(ui(1200.0, 600.0));
            ardour.settle();
            assert_eq!(ardour.frame, px(1200, 600), "the frame at the last");
            assert_eq!(editor.size(), px(1200, 600));
            assert_eq!(ardour.hint, FLOOR_1X, "the hint is F");
            assert_eq!(ardour.queued(), 0, "the run loop empties");
            assert_eq!(
                ardour.asked(),
                [
                    FLOOR_1X,
                    px(1800, 900),
                    FLOOR_1X,
                    px(1600, 800),
                    FLOOR_1X,
                    px(1200, 600),
                    FLOOR_1X
                ]
            );
            ardour.drag(FLOOR_1X);
            assert_eq!(ardour.frame, FLOOR_1X, "a drag to the floor is taken");
        }
    }

    /// A step 100 → 150 → 100 % (1312 × 668 → 1968 × 1002 → 1312 × 668): the frame follows
    /// both, the hint is the floor after each.
    #[test]
    fn ardour_step_100_150_100_keeps_the_floor() {
        for kind in BOTH {
            eprintln!("against {kind:?}");
            let (editor, _opener) = in_ardour(96, saved(1312.0, 668.0, Scaling::MonitorDefault));
            let mut ardour = Ardour::open(&editor, kind, PluginApi::Vst3, None);
            ardour.settle();
            let backend = backend_on(&editor);
            assert!(backend.choose_step(step(150)));
            ardour.settle();
            assert_eq!(ardour.frame, px(1968, 1002), "150 %: the frame follows");
            assert_eq!(ardour.hint, FLOOR_1X, "150 %: the hint is F");
            assert!(backend.choose_step(step(100)));
            ardour.settle();
            assert_eq!(ardour.frame, px(1312, 668), "100 %: the frame follows");
            assert_eq!(ardour.hint, FLOOR_1X, "100 %: the hint is F");
            assert_eq!(editor.size(), px(1312, 668));
            ardour.drag(FLOOR_1X);
            assert_eq!(ardour.frame, FLOOR_1X, "a drag to the floor is taken");
        }
    }

    /// Another VST3 host and CLAP in Ardour's process: baseview's echo is forwarded exactly as
    /// before (with no ask in flight, and at the ask in flight; another size while it flies is
    /// dropped), and no floor ask follows a choice.
    #[test]
    fn other_hosts_and_clap_forward_the_echo_and_ask_no_floor_after_a_choice() {
        for kind in BOTH {
            for (api, ardour_process) in [(PluginApi::Vst3, false), (PluginApi::Clap, true)] {
                eprintln!("against {kind:?}, {api:?}");
                let (editor, opener) =
                    in_ardour(96, saved(2256.0, 1093.0, Scaling::MonitorDefault));
                opener
                    .seen
                    .ardour
                    .store(ardour_process, std::sync::atomic::Ordering::Relaxed);
                let mut host = Ardour::open(&editor, kind, api, None);
                host.settle();
                host.echo(px(2300, 1100));
                assert_eq!(
                    host.asked(),
                    [px(2300, 1100)],
                    "no ask in flight: forwarded"
                );
                host.settle();
                backend_on(&editor).choose_size(REFERENCE);
                host.pump();
                assert_eq!(host.resizes.last(), Some(&(px(1187, 712), true)));
                host.echo(px(1400, 800));
                host.echo(px(1187, 712));
                assert_eq!(
                    host.asked(),
                    [px(2300, 1100), px(1187, 712), px(1187, 712)],
                    "another size dropped, the ask forwarded; no floor ask"
                );
                host.settle();
                assert!(host.can_resize());
            }
        }
    }
}
