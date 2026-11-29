//! The about view: a small card centred over the plot, drawn as a menu's block, opened by the
//! Help menu's last row (`menus::help::ABOUT`).
//!
//! **What it shows**: four rows on one text column — the wordmark (the
//! bar's own drawing, `bar::draw::wordmark`) and the version ([`VERSION`]), the licence line, the
//! project's link, the fonts line. Its size is [`theme::ABOUT_W`] × [`theme::ABOUT_H`] at today's
//! licence ([`width_for`]), its place [`place`] (centred over the plot at the view's fixed height).
//!
//! **Its layer** ([`AboutLayer`]): above every other in `SauceApp::view`'s stack, always in the
//! tree, drawing and taking nothing while hidden. While it shows:
//! - It closes at once on Escape, the window losing focus, or any press anywhere.
//! - A press **outside** it closes it and goes on as one outside an open light menu does: the
//!   bars, the band controls and the drawers have it; on the display the light menus' shield
//!   ([`crate::menus::help::about_shield`], armed by this layer for each such press) lets it
//!   through on a dot and, for a left press, on the empty display or the overall curve
//!   (`range::DELIVERED`, a new double-click pair: `range::take_closing_press`), and takes it
//!   anywhere else. On the parameter box it only closes (its band stays hovered), as the shield's
//!   `Landing::Box` does; this layer takes that one itself where the box lies above the shields
//!   (`BoxLayer::OverBandControls`). A right press is never marked: it goes on unshielded, as
//!   past the right-click menus' layer (their rule 2). A press on the bar's Help item thus closes
//!   the view and opens the Help menu.
//! - A press **inside** it closes it and is used up, its release too; except a left press and
//!   release on the link's text ([`Laid::link_text`]), which opens [`URL`] through the app's
//!   [`UrlOpener`] and closes the view. The pointer on the link's text draws it pointed at
//!   (`--c-ink`); over the view the layers beneath see no pointer.
//! - Not a host parameter, not undoable, not saved; a new instance opens without it.

use std::cell::Cell;
use std::rc::Rc;

use iced::advanced::Renderer as _;
use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell};
use iced::alignment::Vertical;
use iced::keyboard::{self, key};
use iced::widget::canvas::{Frame, Path, Stroke, Text};
use iced::widget::text::{Alignment, LineHeight};
use iced::{Color, Element, Event as IcedEvent, Length, Pixels, Point, Rectangle, Renderer};
use iced::{Size, Theme, Vector, mouse, window};

use crate::app::Message;
use crate::bar::draw::{TEXT_FACE, TEXT_PX, WORDMARK_FACE, WORDMARK_INSET, WORDMARK_PX, advance};
use crate::bar::layout::TEXT_ROWS;
use crate::chrome::constants::BAR_HEIGHT;
use crate::chrome::geometry::snap_edge;
use crate::graph::draw::scales::drawn_text_top;
use crate::graph::draw::scales::{CAP_HEIGHT_EM, TextStyle, drawn_baseline_below_top};
use crate::menus::range::{Landing, landing};
use crate::model::EqState;
use crate::panel::constants::{VALUE_TEXT_FACE, VALUE_TEXT_PX};
use crate::param_display;
use crate::regions::{BoxLayer, Regions};
use crate::theme;

/// The version the head row shows after the wordmark: the UI crate's, the workspace's
/// `[workspace.package] version`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The licence row: the project's licence.
pub const LICENCE: &str = "MIT License";
/// The link row: the project's page, without its scheme.
pub const LINK: &str = "github.com/OpenSauce/SauceEQ";
/// The fonts row: the bundled fonts and their licence.
pub const FONTS: &str = "Nunito and Fredoka: SIL Open Font License 1.1";
/// What a click on the link opens.
pub const URL: &str = "https://github.com/OpenSauce/SauceEQ";

/// What opens [`URL`] in the system's browser: the app's [`SystemOpener`]; tests inject a
/// recorder, scenes one that does nothing (no test or scene opens a browser).
pub trait UrlOpener: Send + Sync {
    /// Opens `url`.
    fn open(&self, url: &str);
}

/// The product's opener: the platform's own (`xdg-open`, `open`, `cmd /C start ""`) started
/// with `std::process::Command`, its exit reaped on a thread of its own; a failure to start it
/// goes to stderr. Under `cfg(test)` it does nothing.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemOpener;

impl UrlOpener for SystemOpener {
    fn open(&self, url: &str) {
        #[cfg(not(test))]
        spawn_system_opener(url);
        #[cfg(test)]
        let _ = url;
    }
}

/// An opener that opens nothing (the scenes').
#[derive(Debug, Default, Clone, Copy)]
pub struct NoOpener;

impl UrlOpener for NoOpener {
    fn open(&self, _url: &str) {}
}

/// Starts the platform's opener on `url`, its standard streams closed, and reaps it.
#[cfg(not(test))]
fn spawn_system_opener(url: &str) {
    use std::process::{Command, Stdio};
    #[cfg(target_os = "windows")]
    let mut command = {
        use std::os::windows::process::CommandExt as _;
        // `CREATE_NO_WINDOW`: `cmd` runs without flashing a console window.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut c = Command::new("cmd");
        c.args(["/C", "start", ""])
            .arg(url)
            .creation_flags(CREATE_NO_WINDOW);
        c
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut c = Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut command = {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match command.spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(e) => eprintln!("SauceEQ: could not open {url}: {e}"),
    }
}

/// What the about layer publishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Escape, focus loss or a press anywhere but a click on the link: the view closes.
    Close,
    /// A left press and release on the link's text: [`URL`] opens and the view closes.
    OpenLink,
}

/// The view while it shows: its width and the link's advance, measured once at the opening.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shown {
    /// The view's width ([`width_for`]).
    pub width: f32,
    /// The link's text's advance in the rows' face and size.
    pub link_advance: f32,
}

impl Shown {
    /// The view's measures: the fonts and licence lines' and the link's advances in the rows'
    /// face and size (`--fs-bar` / `--fw-bar`, `bar::draw::advance`).
    #[must_use]
    pub fn measure() -> Self {
        let line = |text| advance(text, TEXT_FACE, TEXT_PX);
        Self {
            width: width_for(line(FONTS), line(LICENCE)),
            link_advance: line(LINK),
        }
    }
}

/// The view's width for a fonts line `fonts` and a licence line `licence` wide (the link
/// does not widen it): the column the wider of the two + 6, rounded
/// up to whole px, never under 270; the view the column + 2 × 8, at most 292.
#[must_use]
pub fn width_for(fonts: f32, licence: f32) -> f32 {
    let column = (fonts.max(licence) + theme::ABOUT_LINE_ROOM)
        .ceil()
        .max(theme::ABOUT_COLUMN_MIN);
    (column + 2.0 * theme::ABOUT_PAD).min(theme::ABOUT_W_MAX)
}

/// The view's rectangle in a `window` window at `width`: centred over the
/// plot, floored to whole px — x ⌊(W − w) / 2⌋, y 25 + ⌊(H − 25 − 106) / 2⌋.
#[must_use]
pub fn place(window: Size, width: f32) -> Rectangle {
    let x = ((window.width - width) / 2.0).floor();
    let y = BAR_HEIGHT + ((window.height - BAR_HEIGHT - theme::ABOUT_H) / 2.0).floor();
    Rectangle::new(Point::new(x, y), Size::new(width, theme::ABOUT_H))
}

/// The view's parts in window px: the block, the head row and the three text rows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Laid {
    /// The block.
    pub view: Rectangle,
    /// The head row, y + 8 … + 28 on the column.
    pub head: Rectangle,
    /// The licence row, y + 35 … + 56.
    pub licence: Rectangle,
    /// The link row, y + 56 … + 77.
    pub link: Rectangle,
    /// The fonts row, y + 77 … + 98.
    pub fonts: Rectangle,
    /// Where the link acts and draws pointed at: its row under its text's advance.
    pub link_text: Rectangle,
}

/// The parts of the view at `view` whose link is `link_advance` wide.
#[must_use]
pub fn laid(view: Rectangle, link_advance: f32) -> Laid {
    let pad = theme::ABOUT_PAD;
    let column = view.width - 2.0 * pad;
    let row = |top: f32, height: f32| {
        Rectangle::new(
            Point::new(view.x + pad, view.y + top),
            Size::new(column, height),
        )
    };
    let head = row(pad, theme::ABOUT_HEAD);
    let first = pad + theme::ABOUT_HEAD + theme::ABOUT_GAP;
    let licence = row(first, theme::ABOUT_ROW);
    let link = row(first + theme::ABOUT_ROW, theme::ABOUT_ROW);
    let fonts = row(first + 2.0 * theme::ABOUT_ROW, theme::ABOUT_ROW);
    let link_text = Rectangle {
        width: link_advance,
        ..link
    };
    Laid {
        view,
        head,
        licence,
        link,
        fonts,
        link_text,
    }
}

/// Whether `r` holds `p`, its right and bottom edges excluded.
fn holds(r: Rectangle, p: Point) -> bool {
    p.x >= r.x && p.x < r.x + r.width && p.y >= r.y && p.y < r.y + r.height
}

/// The about layer for `shown` (hidden: `None`) over `eq` on `regions`, the parameter box
/// `shown_box`, at the frame's `scale`; `passed` is set for each press to whether it closed the
/// view and goes on under the light menus' shield (`menus::help::about_shield`).
pub struct AboutLayer<'a> {
    shown: Option<Shown>,
    eq: &'a EqState,
    regions: &'static Regions,
    shown_box: Option<param_display::Model>,
    passed: Rc<Cell<bool>>,
    scale: f32,
}

/// The layer's state: the buttons whose release it owes, whether a left press on the link is
/// held, whether the pointer is on the link (to redraw when that changes).
#[derive(Debug, Default)]
struct State {
    owed: u8,
    link_held: bool,
    pointed: bool,
}

/// `b`'s bit in [`State::owed`].
const fn bit(b: mouse::Button) -> u8 {
    match b {
        mouse::Button::Left => 1,
        mouse::Button::Right => 2,
        mouse::Button::Middle => 4,
        mouse::Button::Back => 8,
        mouse::Button::Forward => 16,
        mouse::Button::Other(_) => 32,
    }
}

/// The layer filling the window and its [`Passed`](crate::menus::range::Passed)-style cell for
/// the shield (see [`AboutLayer`]).
#[must_use]
pub fn view<'a>(
    shown: Option<Shown>,
    eq: &'a EqState,
    regions: &'static Regions,
    shown_box: Option<param_display::Model>,
    scale: f32,
) -> (Element<'a, Message>, Rc<Cell<bool>>) {
    let passed = Rc::new(Cell::new(false));
    let layer = AboutLayer {
        shown,
        eq,
        regions,
        shown_box,
        passed: Rc::clone(&passed),
        scale,
    };
    (Element::new(layer), passed)
}

impl AboutLayer<'_> {
    /// A press of `b` at `at` (window px; `None` off the window) while the view shows laid as
    /// `laid` in a `window` window.
    fn press(
        &self,
        state: &mut State,
        shell: &mut Shell<'_, Message>,
        (b, at): (mouse::Button, Option<Point>),
        (laid, window): (&Laid, Size),
    ) {
        let close = Message::About(Event::Close);
        if let Some(p) = at.filter(|&p| holds(laid.view, p)) {
            // Inside: used up, its release too; a left press on the link waits for its release.
            state.owed |= bit(b);
            shell.capture_event();
            if b == mouse::Button::Left && holds(laid.link_text, p) {
                state.link_held = true;
            } else {
                shell.publish(close);
            }
            return;
        }
        shell.publish(close);
        if b == mouse::Button::Right {
            return;
        }
        // On a box above the shields: it only closes, the box's band hovered (the shield's
        // `Landing::Box`, which a box over the band controls keeps itself for the menus).
        let over_shields = self.regions.hover_box.layer == BoxLayer::OverBandControls;
        let on_box = at.filter(|_| over_shields).and_then(|p| {
            match landing(self.eq, self.shown_box.as_ref(), window, self.regions, p) {
                Landing::Box(band) => Some(band),
                Landing::Dot | Landing::Display => None,
            }
        });
        if let Some(band) = on_box {
            state.owed |= bit(b);
            shell.capture_event();
            shell.publish(Message::ParamDisplay(param_display::Event::Over(band)));
            return;
        }
        self.passed.set(true);
    }
}

impl Widget<Message, Theme, Renderer> for AboutLayer<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &IcedEvent,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let window = bounds.size();
        let at = cursor.position_in(bounds);
        let laid = self
            .shown
            .map(|s| laid(place(window, s.width), s.link_advance));
        // A new press of a button ends any release still owed for it (one lost to a focus change
        // or a host dialog), as the light menus' shield does: the layer takes only the release
        // of a press it took. A new left press also ends a held link press.
        if let IcedEvent::Mouse(mouse::Event::ButtonPressed(b)) = event {
            self.passed.set(false);
            state.owed &= !bit(*b);
            if *b == mouse::Button::Left {
                state.link_held = false;
            }
        }
        // Focus loss ends every owed release, shown or hidden (the release may never come).
        if let IcedEvent::Window(window::Event::Unfocused) = event {
            state.owed = 0;
        }
        // The release of a press taken inside, also after the view closed on it.
        if let IcedEvent::Mouse(mouse::Event::ButtonReleased(b)) = event
            && state.owed & bit(*b) != 0
        {
            state.owed &= !bit(*b);
            shell.capture_event();
            if *b == mouse::Button::Left && std::mem::take(&mut state.link_held) {
                let on_link = laid.zip(at).is_some_and(|(l, p)| holds(l.link_text, p));
                let event = if on_link {
                    Event::OpenLink
                } else {
                    Event::Close
                };
                shell.publish(Message::About(event));
            }
            return;
        }
        let Some(laid) = laid else {
            state.link_held = false;
            state.pointed = false;
            return;
        };
        match event {
            IcedEvent::Mouse(mouse::Event::ButtonPressed(b)) => {
                self.press(state, shell, (*b, at), (&laid, window));
            }
            IcedEvent::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                let pointed = at.is_some_and(|p| holds(laid.link_text, p));
                if pointed != state.pointed {
                    state.pointed = pointed;
                    shell.request_redraw();
                }
            }
            IcedEvent::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(key::Named::Escape),
                ..
            }) => {
                shell.capture_event();
                shell.publish(Message::About(Event::Close));
            }
            IcedEvent::Window(window::Event::Unfocused) => {
                state.link_held = false;
                shell.publish(Message::About(Event::Close));
            }
            _ => {}
        }
    }

    /// Over the view the pointer is its (the layers beneath see none); elsewhere theirs.
    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let bounds = layout.bounds();
        let over = self.shown.zip(cursor.position_in(bounds));
        match over {
            Some((s, p)) if holds(place(bounds.size(), s.width), p) => mouse::Interaction::Idle,
            _ => mouse::Interaction::None,
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let Some(shown) = self.shown else { return };
        let bounds = layout.bounds();
        let window = bounds.size();
        let laid = laid(place(window, shown.width), shown.link_advance);
        let pointed = cursor
            .position_in(bounds)
            .is_some_and(|p| holds(laid.link_text, p));
        let mut frame = Frame::new(renderer, window);
        draw_view(&mut frame, &laid, pointed, self.scale);
        let geometry = frame.into_geometry();
        renderer.with_translation(Vector::new(bounds.x, bounds.y), |renderer| {
            renderer.draw_geometry(geometry);
        });
    }
}

/// The view laid as `laid`, its link pointed at or not, at the frame's `scale`: the menus'
/// block and edge, the wordmark and the version, the three rows.
pub fn draw_view(frame: &mut Frame, laid: &Laid, pointed: bool, scale: f32) {
    let p = theme::palette();
    let view = laid.view;
    let radius = crate::widgets::list::BLOCK_RADIUS;
    let block = Path::rounded_rectangle(view.position(), view.size(), radius.into());
    frame.fill(&block, p.menu_bg);
    let (w, half) = (theme::MENU_EDGE_W, theme::MENU_EDGE_W / 2.0);
    let edge = Path::rounded_rectangle(
        Point::new(view.x + half, view.y + half),
        Size::new(view.width - w, view.height - w),
        (radius - half).into(),
    );
    frame.stroke(
        &edge,
        Stroke::default().with_color(p.menu_border).with_width(w),
    );
    let head = laid.head;
    crate::bar::draw::wordmark(frame, head.position(), scale);
    frame.fill_text(version_text(head));
    let x = laid.licence.x;
    frame.fill_text(row_text(LICENCE, x, laid.licence, p.ink).0);
    let link_ink = if pointed { p.ink } else { p.ink_2 };
    let (link, baseline) = row_text(LINK, x, laid.link, link_ink);
    frame.fill_text(link);
    let underline = Point::new(x, snap_edge(baseline + theme::ABOUT_UNDERLINE_DROP));
    let size = Size::new(laid.link_text.width, theme::ABOUT_UNDERLINE_W);
    frame.fill_rectangle(underline, size, link_ink);
    frame.fill_text(row_text(FONTS, x, laid.fonts, p.ink_2).0);
}

/// The wordmark's drawn baseline in the head row `head`: its line box (`--fs-mark` 16, line
/// height 1) from the `EQ` block's top inset (`bar::draw::wordmark`), the renderer's baseline in it.
#[must_use]
pub fn wordmark_baseline(head: Rectangle) -> f32 {
    let style = TextStyle {
        rows: WORDMARK_PX,
        size: WORDMARK_PX,
        font: WORDMARK_FACE,
        colour: theme::palette().ink,
        align_x: Alignment::Left,
    };
    head.y + WORDMARK_INSET.1 + drawn_baseline_below_top(style, crate::bar::draw::WORDMARK_TEXT.0)
}

/// The version's text: Nunito 850 `--fs-value` 12.5 in `--c-ink`, [`theme::ABOUT_MARK_GAP`]
/// after the `EQ` block, on the wordmark's baseline ([`wordmark_baseline`]).
#[must_use]
pub fn version_text(head: Rectangle) -> Text {
    let rows = VALUE_TEXT_PX * CAP_HEIGHT_EM;
    let ink = theme::palette().ink;
    let style = TextStyle {
        rows,
        size: VALUE_TEXT_PX,
        font: VALUE_TEXT_FACE,
        colour: ink,
        align_x: Alignment::Left,
    };
    let block = crate::bar::draw::WORDMARK_BLOCK.rect;
    let x = head.x + block.x + block.width + theme::ABOUT_MARK_GAP;
    let top = drawn_text_top(style, VERSION, wordmark_baseline(head) - rows);
    Text {
        content: VERSION.to_owned(),
        position: Point::new(x, top + rows / 2.0),
        color: ink,
        size: Pixels(VALUE_TEXT_PX),
        line_height: LineHeight::Absolute(Pixels(rows)),
        font: VALUE_TEXT_FACE,
        align_x: Alignment::Left,
        align_y: Vertical::Center,
        ..Text::default()
    }
}

/// A row's `text` from column x `x` in `colour`: `--fs-bar` / `--fw-bar`, its cap centred on
/// `row`'s middle, on the pixel boundary nearest that baseline (`drawn_text_top`, as the failure
/// message sets its line); and that baseline.
#[must_use]
pub fn row_text(text: &str, x: f32, row: Rectangle, colour: Color) -> (Text, f32) {
    let style = TextStyle {
        rows: TEXT_ROWS,
        size: TEXT_PX,
        font: TEXT_FACE,
        colour,
        align_x: Alignment::Left,
    };
    let cap_top = row.center_y() - TEXT_ROWS / 2.0;
    let top = drawn_text_top(style, text, cap_top);
    let text = Text {
        content: text.to_owned(),
        position: Point::new(x, top + TEXT_ROWS / 2.0),
        color: colour,
        size: Pixels(TEXT_PX),
        line_height: LineHeight::Absolute(Pixels(TEXT_ROWS)),
        font: TEXT_FACE,
        align_x: Alignment::Left,
        align_y: Vertical::Center,
        ..Text::default()
    };
    (text, snap_edge(cap_top + TEXT_ROWS))
}

#[cfg(test)]
mod tests;
