//! Top and bottom strips over the display:
//! one `canvas::Program` that `SauceApp::view` stacks above
//! `graph::view`, both filling the window.
//!
//! - [`layout`]: every item's measured ink box, anchor and hit rectangle; pure, tested.
//! - [`draw`]: the chrome shapes (`chrome`), text, SauceEQ's own icons and wordmark.
//!
//! Live controls: a left press and release on the
//! same lit arrow publishes `Message::Undo` / `Message::Redo`, on "‹" / "›" `Message::PreviousPreset` /
//! `Message::NextPreset`, on `Save` `Message::SavePreset`, on "A/B" `Message::SwitchSlot`, on a lit
//! "Copy" `Message::CopySlot`, on
//! the Bypass icon `Message::Output` with
//! [`OutputEvent::ToggleBypass`] ([`on_mouse`]); a left press with Ctrl held on the output-gain
//! text or "100%" is its parameter's reset ([`output::Step::Reset`]); a vertical drag on either
//! text is that parameter's drag ([`output::GainDrag`]): its press is held through the pointer leaving the
//! bar or the window, its moves and wheel turns are captured, and it ends on its release
//! wherever that lands (or on a new left press, its release lost). A left press on "Help" opens
//! the Help menu on the press (`Message::OpenHelp`); a left press on the resize
//! grip opens the window size list on the press (`Message::OpenWindowSize`;
//! `crate::menus::window_size`); a left press on the preset name opens the preset list on the
//! press (`Message::OpenPresets`; `crate::menus::presets`), a right press there does nothing. A click on the analyzer
//! value ([`BarButton::Analyzer`]) or on the output value (see [`on_mouse`]) opens or closes its
//! panel (`Message::HoverPanel`). Every other item stays inert
//! until it is built. A left or right
//! press on an item (or anywhere in the bottom strip band) is captured so it never reaches the
//! display: it never creates a band and never grabs a node drawn under the bar. The release of a
//! captured press is captured too, so the display's button count stays balanced (a left drag on
//! the display survives a right click on a bar item). Every other
//! event passes through. The program keeps the default mouse interaction (`None`), so iced's
//! `Stack` keeps the cursor live for the display beneath.
//!
//! **State.** [`BarState`] carries the instance's undo flags, Copy's lit state and the live A/B
//! slot: Undo, Redo, "Copy" and the preset name take their tones from it ([`layout::Lit`]), "A/B"
//! draws the live slot's letter lit ([`layout::SLOT_LIVE`]). [`Output`] carries the output section: the
//! Bypass icon's tone and the two output texts. [`Bars`]' third field is the loaded preset's name,
//! the preset-name item's text.
//!
//! **Redraws.** One `canvas::Cache`, which iced regenerates when the bounds change size; the
//! program clears it when the [`Bars`] (its [`BarState`], [`Output`], name or [`BarLook`]), the
//! press it shows ([`BarsState::shown`]) or the highlights it draws differ from the ones last drawn.
//!
//! **Pointed at**: each mouse event
//! notes the item under the pointer (`Bars::pointed`) in [`highlight::Clock`]; the frames the bars
//! are given (`RedrawRequested`) are its only clock; every event asks for the frame the clock
//! needs (none at rest). An item that was dim under the resting pointer stays unlit, also once it
//! turns lit, until the pointer moves. Nothing routed changes: [`on_mouse`] and
//! [`Held`] are as before.
//!
//! **Pressed, open, a mode on** (product drawing only): [`BarsState`]
//! follows the item a captured left press began on and shows it pressed while the pointer is on
//! that item's press area ([`press_at`]); [`BarLook`] carries the open panel and freeze.
//! What is routed is [`on_mouse`]'s alone: these fields only add a redraw request where
//! the shown press changes.
//!
//! **Text levels.** The bar's four text tones are theme tokens (`theme::BAR_TEXT`, `BAR_TEXT_DIM`,
//! `BAR_TEXT_DISABLED`, `BAR_TEXT_MODIFIED`), re-exported here with `theme::shift_luma` for the
//! bar's code and tests.

pub mod confirm;
#[cfg(test)]
mod confirm_tests;
pub mod draw;
pub mod highlight;
pub mod hint;
pub mod layout;
pub mod message;
#[cfg(test)]
mod message_product_tests;
pub mod output;

#[cfg(test)]
pub(crate) mod tests;

use std::cell::RefCell;
use std::sync::Arc;
use std::time::Instant;

use iced::widget::canvas::{self, Action, Canvas, Event, Geometry};
use iced::{Element, Length, Point, Rectangle, Renderer, Size, Theme, mouse, window};

use crate::app::Message;
use crate::backend::SlotLetter;
use crate::hoverpanel::{self, Which};
use crate::menus::presets::has_list;
use crate::menus::window_size::{self, Opener};
use crate::regions::Regions;
use crate::theme::Mode;
pub use crate::theme::{BAR_TEXT, BAR_TEXT_DIM, BAR_TEXT_DISABLED, BAR_TEXT_MODIFIED, shift_luma};
use crate::widgets::pairing::Pairing;
use highlight::Wake;
use layout::{ANALYZER_VALUE, BarButton, Content, HELP, Icon, Readout, Tone};
use output::{Dragged, GainDrag, Step};
pub use output::{Output, OutputEvent};

/// The instance state the bars show: the undo flags of
/// [`UndoStack`](crate::model::UndoStack), Copy's lit state and the live A/B slot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BarState {
    /// Undo lit and clickable.
    pub can_undo: bool,
    /// Redo lit and clickable.
    pub can_redo: bool,
    /// "Copy" lit and clickable ([`EqState::copy_lit`](crate::model::EqState::copy_lit)).
    pub copy_lit: bool,
    /// The live A/B slot: its letter is drawn lit.
    pub active_slot: SlotLetter,
    /// The preset name at the modified tone.
    pub differs_from_preset: bool,
    /// The Help menu is open: its item is drawn pressed.
    pub help_open: bool,
}

/// The left and right presses the bars captured and whose releases they still owe, the
/// clickable item the captured left press landed on, the output text's press, Shift and Ctrl.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Held {
    pub(crate) left: bool,
    pub(crate) right: bool,
    pub(crate) pressed: Option<BarButton>,
    pub(crate) drag: Option<GainDrag>,
    pub(crate) shift: bool,
    /// Ctrl (Cmd on macOS): the reset modifier, as the knobs' (`knob::interaction::Modifiers`).
    pub(crate) command: bool,
    /// The preset name's drawn width, px: a press on it is captured where it reaches past its
    /// item's box ([`layout::on_preset_name`]). Set by [`Bars`] before each press.
    pub(crate) name_width: f32,
    /// The captured left press landed on "100%" or the output-gain text without Ctrl: its release
    /// on the output value with no drag started is the output value's click.
    pub(crate) output_press: bool,
    /// The captured left press was a Ctrl press on an output text (its reset): held like a drag
    /// until its left release, so its moves and wheel turns are captured (issue #34).
    pub(crate) reset_press: bool,
    /// When the press being routed happened: set by [`Bars`] before each press (`None`: no time,
    /// so the press pairs with nothing).
    pub(crate) pressed_at: Option<Instant>,
    /// The presses on the two output texts (`widgets::pairing`) and the text the last one
    /// landed on: a double-click on a text whose number has a typed field opens the drawer with that field open.
    pub(crate) text_clicks: Pairing,
    pub(crate) text_last: Option<Dragged>,
}

/// What the bars do with one mouse event ([`on_mouse`]).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Routed {
    /// The bars capture the event.
    pub capture: bool,
    /// The event completes a click on this item: a left press and its release on it.
    pub click: Option<BarButton>,
    /// The output gain's or Depth's drag step or reset this event makes.
    pub output: Option<OutputEvent>,
    /// The event is a captured left press on "Help": the Help menu opens.
    pub help: bool,
    /// The event is a captured left press on the resize grip: the window size list opens.
    pub grip: bool,
    /// The event is a captured left press on the preset name, on a layout with the preset list
    /// (`menus::presets::has_list`): the list opens.
    pub presets: bool,
    /// The event completes a click on the output value: the output panel's toggle.
    pub output_click: bool,
}

impl Held {
    fn slot(&mut self, button: mouse::Button) -> Option<&mut bool> {
        match button {
            mouse::Button::Left => Some(&mut self.left),
            mouse::Button::Right => Some(&mut self.right),
            _ => None,
        }
    }
}

/// Whether the bars of `regions` capture `event` ([`on_mouse`]'s capture; the output values only
/// set the drag's values, never what is captured).
pub fn route(
    held: &mut Held,
    event: &mouse::Event,
    regions: &Regions,
    window: Size,
    at: Option<Point>,
) -> bool {
    on_mouse(held, event, regions, window, at, Output::default()).capture
}

/// What the bars of `regions` (their items and capture) do with `event`, the pointer at `at`
/// relative to a `window`-sized canvas (inside or outside it; `None` when the shell has no
/// position) and the output section at `values` (the dragged texts' values at a press).
///
/// **Capture:** a left/right press inside that [`layout::captures`] assigns to the bars (or on the
/// preset name's text where it reaches past its item, [`layout::on_preset_name`]), and later
/// the release of exactly that button. A new press of a button resets its slot (a release lost
/// outside the window cannot leak into the next gesture); leaving the window clears both, so a
/// bar press ends there and its release, wherever it lands, clicks nothing and reaches the
/// layers beneath, which never saw the press. An output text's press is the exception: like the
/// display's dot drag it is held through the leave (X11's implicit grab keeps sending
/// its moves and its release), and its moves and wheel turns are captured too (a wheel goes
/// nowhere meanwhile, as during a panel press). The bars never capture a display press or its
/// release.
///
/// **Click:** a captured left press on the light / dark button ([`BarButton::LightDark`]), Undo,
/// Redo, "A/B", "Copy", Bypass, "‹", "›", `Save` or the analyzer value ([`BarButton::Analyzer`];
/// [`layout::button_at`]) whose release lands on the same item. A release elsewhere, or a press that began elsewhere, clicks nothing. Whether the
/// item is lit is the caller's check. The output value's click is its own (below).
///
/// **Help:** a captured left press on "Help" ([`layout::on_help`]) opens the Help menu, on the
/// press; its release clicks nothing.
///
/// **Preset name** (P-1): a captured left press on the preset name ([`layout::on_preset_name`])
/// on a layout with the preset list (`menus::presets::has_list`) opens that list, on the press;
/// its release clicks nothing. A right press there is captured and does nothing.
///
/// **Grip** (trace T9): a left press on the resize grip
/// ([`window_size::on_grip`]: the product's 21 × 22 corner zone, the reference's resize icon) is
/// captured and opens the window size list, on the press, at once; its release clicks nothing,
/// wherever it lands.
///
/// **Output value click**: a
/// captured left press without Ctrl on "100%" or the output-gain text ([`layout::on_output_text`])
/// whose release lands on the output value ([`layout::output_trigger`]) with no drag started
/// (an unstarted [`GainDrag`] on either text). A started drag gives only
/// its [`Step::End`]; a Ctrl press is only the reset; a press whose release was lost
/// clicks nothing (the next press only ends its drag); leaving the window forgets the press.
/// The output value is no [`BarButton`]: one message per event would drop a drag's end.
///
/// **Output:** a captured left press on the output-gain text starts a [`GainDrag`] of the output
/// gain, one on "100%" a [`GainDrag`] of Depth (review C22: one drag, its parameter named in
/// every message, [`Dragged::event`]); its moves give [`Step::Start`] / [`Step::To`], its
/// release (anywhere, with or without a position) [`Step::End`] once started. A new left press
/// while it is still held (its release lost) ends it first. With Ctrl held (Shift or not, the
/// knobs' rule) that press is the text's [`Step::Reset`] instead and starts no drag, so its
/// moves and release step nothing; the reset ends a drag still held itself (the app ends either
/// parameter's open bar gesture first). That press is held as the drag would be until its left
/// release (a new left press or the leave forget it): its moves and wheel turns are captured,
/// so nothing beneath sees them (issue #34).
pub fn on_mouse(
    held: &mut Held,
    event: &mouse::Event,
    regions: &Regions,
    window: Size,
    at: Option<Point>,
    values: Output,
) -> Routed {
    use mouse::Event::{ButtonPressed, ButtonReleased, CursorLeft, CursorMoved, WheelScrolled};
    let inside = at.filter(|p| Rectangle::with_size(window).contains(*p));
    let button_at = |at: Option<Point>| at.and_then(|p| layout::button_at(regions, window, p));
    let left = |button| button == mouse::Button::Left;
    let ended = |drag: Option<GainDrag>| {
        drag.filter(GainDrag::started)
            .map(|d| d.dragged().event(Step::End))
    };
    let mut output = match *event {
        ButtonPressed(button) if left(button) => ended(held.drag.take()),
        _ => None,
    };
    let capture = match *event {
        ButtonPressed(button) => {
            let width = held.name_width;
            let ours = |p| {
                layout::captures(regions, window, p)
                    || layout::on_preset_name(regions, window, p, width)
                    || window_size::on_grip(regions, window, p)
            };
            held.slot(button).is_some_and(|slot| {
                *slot = inside.is_some_and(ours);
                *slot
            })
        }
        ButtonReleased(button) => held.slot(button).is_some_and(std::mem::take),
        CursorLeft => {
            let keep = held.left && held.drag.is_some();
            *held = Held {
                left: keep,
                drag: held.drag,
                shift: held.shift,
                // The modifiers outlive a leave, as the knobs' do: Ctrl held while the pointer
                // left and came back still makes the next press the reset (review of 908b2d3).
                command: held.command,
                name_width: held.name_width,
                ..Held::default()
            };
            false
        }
        CursorMoved { .. } | WheelScrolled { .. } => held.drag.is_some() || held.reset_press,
        _ => false,
    };
    let mut help = false;
    let mut grip = false;
    let mut presets = false;
    let mut output_click = false;
    let click = match *event {
        ButtonPressed(button) if left(button) => {
            held.pressed = if capture { button_at(inside) } else { None };
            held.output_press = !held.command
                && inside.is_some_and(|p| capture && layout::on_output_text(regions, window, p));
            held.reset_press = false;
            // INFERRED: the Help menu opens on the press, as the range
            // drop-down's button does.
            help = capture && inside.is_some_and(|p| layout::on_help(regions, window, p));
            // Pointer traces: the size list is open during
            // the hold on the grip, before any release.
            grip = capture && inside.is_some_and(|p| window_size::on_grip(regions, window, p));
            // P-1: the preset list opens on the press, as `?`'s menu does.
            let name = |p| layout::on_preset_name(regions, window, p, held.name_width);
            presets = capture && has_list(regions) && inside.is_some_and(name);
            // The text pressed, its parameter and value: the output gain or Depth ("100%").
            let on = |p: &Point| {
                let gain = layout::on_output_gain(regions, window, *p);
                let scale = layout::on_gain_scale(regions, window, *p);
                match (gain, scale) {
                    (true, _) => Some((Dragged::Gain, values.gain_db)),
                    (false, true) => Some((Dragged::Depth, values.gain_scale)),
                    (false, false) => None,
                }
            };
            let text = inside
                .filter(|_| capture)
                .and_then(|p| on(&p).map(|(d, v)| (d, p, v)));
            // The second press of a double-click on the same text (the app's one rule,
            // `widgets::pairing`), where the layout gives its number a typed field.
            let paired = match (text, held.pressed_at) {
                (Some((d, p, _)), Some(t)) if !held.command => {
                    let same = held.text_last.replace(d) == Some(d);
                    held.text_clicks.press(mouse::Button::Left, p, t) && same
                }
                _ => {
                    held.text_clicks = Pairing::default();
                    held.text_last = None;
                    false
                }
            };
            let field = text
                .map(|(d, ..)| d)
                .filter(|&d| paired && has_field(regions, d));
            // Ctrl+click resets the output gain (user hands-on 2026-11-13) and Depth
            // (our own rule: Ctrl+click on "100%" resets it to 100 %).
            match (text, field) {
                (Some((dragged, ..)), _) if held.command => {
                    output = Some(dragged.event(Step::Reset));
                    held.reset_press = true;
                }
                // The field opens; the press starts no drag and is no click of the output value
                // (a lost drag's end, if any, goes first: one message per event).
                (_, Some(d)) => {
                    held.output_press = false;
                    output = output.or(Some(OutputEvent::Field(d)));
                }
                _ => held.drag = text.map(|(d, p, v)| GainDrag::press(d, p.y, v)),
            }
            None
        }
        ButtonReleased(button) if left(button) => {
            held.reset_press = false;
            let drag = held.drag.take();
            output = ended(drag);
            output_click = std::mem::take(&mut held.output_press)
                && capture
                && !drag.is_some_and(|d| d.started())
                && inside.is_some_and(|p| layout::output_trigger(regions, window).contains(p));
            let pressed = held.pressed.take();
            pressed.filter(|&b| capture && button_at(inside) == Some(b))
        }
        _ => None,
    };
    if let (CursorMoved { .. }, Some(drag), Some(p)) = (event, held.drag.as_mut(), at) {
        output = drag.moved(p.y, held.shift);
        // A press that drags is no first click of a double-click.
        if drag.started() {
            held.text_clicks = Pairing::default();
        }
    }
    Routed {
        capture,
        click,
        output,
        help,
        grip,
        presets,
        output_click,
    }
}

/// Whether `dragged`'s number has a typed field in the output drawer of `regions`
/// (`entry::output::place`): a double-click on the bar's number then opens it there.
fn has_field(regions: &Regions, dragged: Dragged) -> bool {
    use crate::entry::output::{OutputField, place};
    let field = match dragged {
        Dragged::Gain => OutputField::Gain,
        Dragged::Depth => OutputField::Depth,
    };
    place(regions, field).is_some()
}

/// The message a click on `button` publishes.
pub(crate) fn message(button: BarButton) -> Message {
    match button {
        BarButton::Undo => Message::Undo,
        BarButton::Redo => Message::Redo,
        BarButton::Slot => Message::SwitchSlot,
        BarButton::Copy => Message::CopySlot,
        BarButton::Bypass => Message::Output(OutputEvent::ToggleBypass),
        BarButton::Previous => Message::PreviousPreset,
        BarButton::Next => Message::NextPreset,
        BarButton::Analyzer => panel_click(Which::Analyzer),
        BarButton::LightDark => Message::FlipMode,
        BarButton::Save => Message::SavePreset,
    }
}

/// A click on a panel's value (it opens or closes the panel), now.
fn panel_click(which: Which) -> Message {
    let at = Instant::now();
    Message::HoverPanel(hoverpanel::Event::Click { which, at })
}

/// The analyzer's two sources, as the spectrum drawing reads them (the snapshot's Pre / Post
/// switches): the analyzer value names the ones on. The default is both on, the analyzer's own
/// default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sources {
    /// The pre-EQ spectrum is on.
    pub pre: bool,
    /// The post-EQ spectrum is on.
    pub post: bool,
}

impl Default for Sources {
    fn default() -> Self {
        Sources {
            pre: true,
            post: true,
        }
    }
}

impl Sources {
    /// The sources `settings` has on.
    #[must_use]
    pub fn of(settings: &crate::backend::AnalyzerSettings) -> Self {
        Sources {
            pre: settings.pre,
            post: settings.post,
        }
    }

    /// The analyzer value's text: the sources on joined by `+` ([`layout::ANALYZER_PRE_POST`],
    /// [`layout::ANALYZER_PRE`], [`layout::ANALYZER_POST`]), [`layout::ANALYZER_OFF`] with none.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match (self.pre, self.post) {
            (true, true) => layout::ANALYZER_PRE_POST,
            (true, false) => layout::ANALYZER_PRE,
            (false, true) => layout::ANALYZER_POST,
            (false, false) => layout::ANALYZER_OFF,
        }
    }
}

/// What the bars show open and on besides [`BarState`], read by the
/// product's drawing only: the panel open from its opening click to its closing click (the hover
/// panels' `sticky`; one at a time) and the analyzer's freeze (its tag: part c2);
/// and whether a layer above covers the bars; the grip's
/// size list open and the hover readout's plate where it reaches the grip.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BarLook {
    /// The panel whose button is drawn open.
    pub panel: Option<Which>,
    /// The analyzer's freeze is on.
    pub freeze: bool,
    /// The analyzer's sources on: the analyzer value's text ([`Sources::text`]).
    pub sources: Sources,
    /// A layer is open that consumes a press outside it — a band panel's shape or slope menu
    /// (`menus::view`, its dark routing) or the typed-entry field: no item lights under it
    /// ([`highlight::LIGHT_UNDER_COVER`]). The layers whose outside press goes on (the hover
    /// panels, the right-click layer's menus: Help, the size list) leave it unset.
    pub covered: bool,
    /// The grip's own size list is open (`Target::WindowSize`, never the `?` path's size list,
    /// ): the grip drawn open.
    pub grip_open: bool,
    /// The preset save field is open: `Save` drawn open, whichever action opened it.
    pub save_open: bool,
    /// The preset list is open: the preset name drawn open (P-11).
    pub presets_open: bool,
    /// The hover readout's plate (canvas px) while it reaches the grip's rectangle: the grip
    /// leaves it out, so the plate lies over the grip.
    pub plate: Option<Rectangle>,
}

/// The window the bars are drawn in: its colour mode (the grip's ink over the bypassed plot)
/// and its device scale (the blocks drawn by their exact coverage lay their partial
/// columns per device pixel). Part of [`Bars`], so a change redraws the bars' cache.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Surface {
    /// The window's colour mode (`SauceApp`'s).
    pub mode: Mode,
    /// Device pixels per logical pixel the window is rasterised at (`SauceApp`'s: the plug-in
    /// window's system scale times its zoom, a scene's `scale` in the render harness).
    pub scale: f32,
}

impl Default for Surface {
    /// Dark, at scale 1.
    fn default() -> Self {
        Self {
            mode: Mode::Dark,
            scale: 1.0,
        }
    }
}

/// The bars' canvas program, showing a [`BarState`], an [`Output`], the loaded preset's name and
/// a [`BarLook`] on the app's [`Regions`] (where each item sits and what the bars capture), in a
/// window of [`Surface`].
#[derive(Debug, Clone, PartialEq)]
pub struct Bars(
    pub BarState,
    pub Output,
    pub Arc<str>,
    pub &'static Regions,
    pub BarLook,
    pub Surface,
);

/// The output button's key in [`BarsState`]'s press fields: its two readouts are one button
/// (one block, one press area, [`layout::output_trigger`]).
pub const OUTPUT_BUTTON: Content = Content::Readout(Readout::OutputGain);

/// The grip's key in [`BarsState`]'s highlight clock:
/// its area is [`window_size::on_grip`] (the product's corner zone), not its mark's box.
pub const GRIP: Content = Content::Icon(Icon::Resize);

/// Whether `a` and `b` name the same press area (the two readouts are the output button).
#[must_use]
pub fn same_press(a: Content, b: Content) -> bool {
    a == b || matches!((a, b), (Content::Readout(_), Content::Readout(_)))
}

/// The item whose press area holds `p` in `window`: the one
/// area that item's press acts on — the output button's trigger ([`layout::output_trigger`]: its
/// click and the gain drag inside it; [`OUTPUT_BUTTON`]), the preset name's
/// box with its drawn text's columns ([`layout::on_preset_name`], `name_width` px), every other
/// item's [`layout::Item::hit`].
#[must_use]
pub fn press_at(regions: &Regions, window: Size, p: Point, name_width: f32) -> Option<Content> {
    if layout::output_trigger(regions, window).contains(p) {
        return Some(OUTPUT_BUTTON);
    }
    if layout::on_preset_name(regions, window, p, name_width) {
        return Some(Content::PresetName);
    }
    let item = regions.bar.items.iter().find(|i| i.hit(window, p))?;
    Some(item.content)
}

/// What the bars' cache was drawn with: the bars, the shown press, the palette and the highlights.
type Drawn = (
    Bars,
    Option<Content>,
    &'static crate::theme::Palette,
    highlight::Highlights,
);

/// [`Bars`]' widget state: the drawing cache, what it was drawn with, the captured buttons and
/// the output-gain press, and the press the bar shows.
#[derive(Debug, Default)]
pub struct BarsState {
    cache: canvas::Cache,
    /// What the cache was drawn with: the bars, the shown press and the palette it was filled in
    /// (`Surface::mode` is the app's mode, the palette the one the draw reads).
    drawn: RefCell<Option<Drawn>>,
    held: Held,
    /// The preset name last measured, the room n it was cut to then
    /// ([`layout::preset_name_room`]) and its drawn width ([`draw::preset_name_width`]): measured
    /// again for another name or another n (n follows W between 920 and 1014).
    name_width: Option<(Arc<str>, f32, f32)>,
    /// The item a captured left press began on ([`press_at`]), until its release; through a
    /// leave only while the output drag is held.
    press: Option<Content>,
    /// The last pointer position `Bars::update` saw (`None` with no position).
    cursor: Option<Point>,
    /// What the bar draws pressed ([`Bars::shown`]).
    shown: Option<Content>,
    /// The pointed-at highlights' clock.
    clock: highlight::Clock,
    /// A left press the bars saw is held: `Some` of the item it began on (`press` at the press;
    /// `None` inside for a press on no item or one the bars did not capture), from the press to
    /// that button's release wherever it lands, kept through a leave (review condition A-4).
    left_press: Option<Option<Content>>,
    /// What the bars drew open at the last update ([`Open`]; review C2).
    open: Open,
    /// A press on the grip opened its size list and the pointer has stayed on the grip since
    /// (review condition 14, the note's L4): the grip stays pointed at under the list, which
    /// levitates the cursor everywhere, until the pointer leaves the grip — into the list or
    /// anywhere else — or the list has closed ([`GripKept`]).
    grip_kept: GripKept,
    /// A captured left press began in the grip's corner zone ([`window_size::on_grip`]) on the
    /// product's strip, until its release or a leave: its press area for the pressed look,
    /// read by [`Bars::shown`] only.
    grip_down: bool,
    /// The item the pointer rests on that was dim when the bars last read it:
    /// it gets no highlight until the pointer moves, also once it turns lit under the resting
    /// pointer (an edit by a key or a typed value makes Undo available).
    waits: Option<Content>,
}

/// The grip's keep under its size list. Every state ends when the
/// landed pointer leaves the grip — into the list or anywhere else — and a left press rewrites it.
/// The opening press's own pass and its release are passed on unlevitated (context rule 6), before
/// or after a frame has shown the list, so neither ends the keep (D review blocker).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum GripKept {
    /// No keep; only the grip's own left press sets one.
    #[default]
    No,
    /// The grip's press, its list not yet seen: becomes `Levitated` on the first levitated read.
    Pressed,
    /// The list seen open over the resting pointer: ends on an unlevitated frame or move (the
    /// list closed — Escape, a row, focus), never on a passed-on release.
    Levitated,
}

impl GripKept {
    /// The keep after a read with the landed pointer `on_grip` or not, the cursor `levitated` or
    /// not, the read a button's `release` or not.
    fn next(self, on_grip: bool, levitated: bool, release: bool) -> Self {
        match self {
            _ if !on_grip => GripKept::No,
            GripKept::No => GripKept::No,
            _ if levitated => GripKept::Levitated,
            _ if release => self,
            GripKept::Pressed => GripKept::Pressed,
            GripKept::Levitated => GripKept::No,
        }
    }
}

/// The items drawn open: `?` with its menu, the analyzer value or the output button
/// with its panel. Their highlight is kept while open and freed on the close unless pointed at.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Open {
    help: bool,
    panel: Option<Which>,
}

impl Open {
    fn of(bars: &Bars) -> Self {
        let (help, panel) = (bars.0.help_open, bars.4.panel);
        Open { help, panel }
    }

    /// Whether `key` (a highlight key: the readouts are [`OUTPUT_BUTTON`]) is drawn open.
    fn has(self, key: Content) -> bool {
        let panel = match key {
            k if k == ANALYZER_VALUE => Some(Which::Analyzer),
            k if k == OUTPUT_BUTTON => Some(Which::Output),
            _ => None,
        };
        (key == HELP && self.help) || (panel.is_some() && panel == self.panel)
    }
}

impl BarsState {
    /// The item the bar draws pressed, if any.
    #[must_use]
    pub fn shown(&self) -> Option<Content> {
        self.shown
    }

    /// The pointed-at highlights' clock.
    #[must_use]
    pub fn clock(&self) -> &highlight::Clock {
        &self.clock
    }
}

/// The action for an event the bars route: its capture, a redraw for a change of the shown press
/// (`redraw`) and the frame the highlights' clock needs (review condition A-2: it only adds
/// `NextFrame` or `At`, never removes one).
fn ask(capture: bool, redraw: bool, wake: Wake) -> Option<Action<Message>> {
    let request = match (redraw, wake) {
        (true, _) | (_, Wake::NextFrame) => Some(Action::request_redraw()),
        (false, Wake::At(at)) => Some(Action::request_redraw_at(at)),
        (false, Wake::Idle) => None,
    };
    match (request, capture) {
        (Some(action), true) => Some(action.and_capture()),
        (Some(action), false) => Some(action),
        (None, true) => Some(Action::capture()),
        (None, false) => None,
    }
}

impl Bars {
    /// The press `state` shows: its press while the pointer lies in that item's press
    /// area ([`press_at`]; the output button also while its drag is held, wherever the pointer
    /// goes) and the item is lit (a dim item is drawn dim); the grip ([`GRIP`]) while
    /// its press is held and the pointer lies in its corner zone. The preset name takes b2's rule
    /// as every item; its list's open shade is [`BarLook::presets_open`].
    fn shown(&self, state: &BarsState, window: Size) -> Option<Content> {
        if state.grip_down {
            let on = |p| window_size::on_grip(self.3, window, p);
            return state.cursor.is_some_and(on).then_some(GRIP);
        }
        let press = state.press?;
        let never = matches!(press, Content::Icon(Icon::Resize));
        let item = self
            .3
            .bar
            .items
            .iter()
            .find(|i| same_press(i.content, press));
        let lit = item.is_some_and(|i| i.tone.tone(&self.0, &self.1) != Tone::Disabled);
        let at = |p| press_at(self.3, window, p, state.held.name_width);
        let on = state.cursor.is_some_and(|p| at(p) == Some(press));
        let dragging = press == OUTPUT_BUTTON && state.held.drag.is_some();
        (!never && lit && (on || dragging)).then_some(press)
    }

    /// Follows the press and the pointer from `event`, as [`on_mouse`] has just read it
    /// (`captured`: its capture), and returns whether the shown press changed.
    fn follow(
        &self,
        state: &mut BarsState,
        event: &mouse::Event,
        captured: bool,
        window: Size,
        at: Option<Point>,
    ) -> bool {
        use mouse::Event::{ButtonPressed, ButtonReleased, CursorLeft};
        let left = mouse::Button::Left;
        state.cursor = at;
        match *event {
            ButtonPressed(b) if b == left => {
                let inside = at.filter(|p| Rectangle::with_size(window).contains(*p));
                let width = state.held.name_width;
                state.press = inside
                    .filter(|_| captured)
                    .and_then(|p| press_at(self.3, window, p, width));
                let product = matches!(self.3.bar.capture, layout::Capture::TopStrip { .. });
                state.grip_down = product
                    && inside
                        .filter(|_| captured)
                        .is_some_and(|p| window_size::on_grip(self.3, window, p));
            }
            ButtonReleased(b) if b == left => (state.press, state.grip_down) = (None, false),
            CursorLeft if state.held.drag.is_none() => {
                (state.press, state.grip_down) = (None, false)
            }
            _ => {}
        }
        let shown = self.shown(state, window);
        let changed = shown != state.shown;
        state.shown = shown;
        changed
    }

    /// The item the bars light with the pointer at `at` (§3.6 F6 as built): the
    /// grip ([`GRIP`]) in its corner zone ([`window_size::on_grip`], review condition 13), else
    /// the product strip's item whose press area holds it ([`press_at`], the readouts one key,
    /// [`OUTPUT_BUTTON`]), never the mark; none with no position (a leave, a cursor levitated by
    /// a layer above), under a layer that consumes the press outside it ([`BarLook::covered`]),
    /// or while a left press is held other than on its own item (a drag keeps its
    /// target).
    fn pointed(&self, state: &BarsState, window: Size, at: Option<Point>) -> Option<Content> {
        let covered = self.4.covered && !highlight::LIGHT_UNDER_COVER;
        let key = self.key_at(state, window, at.filter(|_| !covered)?)?;
        let own = state
            .left_press
            .is_none_or(|own| own.is_some_and(|o| same_press(o, key)));
        (own || highlight::LIGHT_UNDER_FOREIGN_PRESS).then_some(key)
    }

    /// The highlight key at `p` on the product's strip ([`Bars::pointed`]'s areas), whatever
    /// covers it or is pressed.
    fn key_at(&self, state: &BarsState, window: Size, p: Point) -> Option<Content> {
        let product = matches!(self.3.bar.capture, layout::Capture::TopStrip { .. });
        if !product || !Rectangle::with_size(window).contains(p) {
            return None;
        }
        if window_size::on_grip(self.3, window, p) {
            return Some(GRIP);
        }
        let width = state.name_width.as_ref().map_or(0.0, |(_, _, w)| *w);
        match press_at(self.3, window, p, width)? {
            Content::Logo | Content::Icon(Icon::Resize) => None,
            Content::Readout(_) => Some(OUTPUT_BUTTON),
            key => Some(key),
        }
    }

    /// Whether the item of highlight key `key` is drawn dim.
    fn dim(&self, key: Content) -> bool {
        let items = self.3.bar.items.iter();
        let mut item = items.filter(|i| same_press(i.content, key));
        item.next()
            .is_some_and(|i| i.tone.tone(&self.0, &self.1) == Tone::Disabled)
    }

    /// Points the clock at [`Bars::pointed`] for `cursor` (review C2): an item drawn open keeps
    /// its entry; one that closed since the last update with the pointer elsewhere is freed at
    /// once. The grip pressed open stays pointed at while the cursor, levitated or not, stays on
    /// it ([`BarsState::grip_kept`]). An item that was dim under the resting pointer stays
    /// unlit until the pointer `moved` ([`BarsState::waits`]).
    fn repoint(
        &self,
        state: &mut BarsState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
        moved: bool,
        released: bool,
    ) {
        let window = bounds.size();
        let at = cursor.position_from(bounds.position());
        let landed = cursor.land().position_from(bounds.position());
        let on_grip = landed.is_some_and(|p| window_size::on_grip(self.3, window, p));
        state.grip_kept = state.grip_kept.next(on_grip, at.is_none(), released);
        let under = landed.and_then(|p| self.key_at(state, window, p));
        state.waits = match under.filter(|&k| self.dim(k)) {
            Some(dim) => {
                // A dim item draws no highlight, so it has none to hold: turned lit
                // again under the resting pointer, it shows nothing either.
                state.clock.free(dim);
                Some(dim)
            }
            None if moved => None,
            None => state.waits.filter(|&w| Some(w) == under),
        };
        let pointed = match self.pointed(state, window, at) {
            None if state.grip_kept != GripKept::No => Some(GRIP),
            Some(key) if state.waits == Some(key) => None,
            pointed => pointed,
        };
        let (was, open) = (state.open, Open::of(self));
        state.open = open;
        for key in [HELP, ANALYZER_VALUE, OUTPUT_BUTTON] {
            if was.has(key) && !open.has(key) && pointed != Some(key) {
                state.clock.free(key);
            }
        }
        state.clock.point_keeping(pointed, |k| open.has(k));
    }
}

impl canvas::Program<Message> for Bars {
    type State = BarsState;

    /// Captures what [`on_mouse`] assigns to the bars; a click on a lit Undo / Redo / "Copy", on
    /// "A/B", on Bypass, on "‹" / "›" or on the analyzer value also publishes its message (a click
    /// on a dim one does nothing; the analyzer value's is `Message::HoverPanel` with
    /// `Event::Click` of `Which::Analyzer`), a click on the output value (`Routed::output_click`)
    /// `Message::HoverPanel` with `Event::Click` of `Which::Output`, a left press on "Help"
    /// `Message::OpenHelp` and a left press on the resize grip `Message::OpenWindowSize`; each
    /// step of the output gain's or Depth's drag and their resets also publishes its message. Shift and Ctrl are
    /// read from the modifier events (never captured).
    fn update(
        &self,
        state: &mut BarsState,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let event = match event {
            Event::Mouse(event) => event,
            // A `ModifiersChanged` names the held modifiers, a focus change clears them.
            e if let Some(m) = crate::keys::held_after(e) => {
                (state.held.shift, state.held.command) = (m.shift(), m.command());
                return ask(false, false, state.clock.wake());
            }
            // The highlights' only clock: a frame re-reads the pointer it is drawn
            // with — a layer that took every move has closed, or covers the bars and levitates it
            // (review C2) — then advances the clock.
            Event::Window(window::Event::RedrawRequested(now)) => {
                self.repoint(state, bounds, cursor, false, false);
                state.clock.frame(*now);
                return ask(false, false, state.clock.wake());
            }
            _ => return ask(false, false, state.clock.wake()),
        };
        let at = cursor.position_from(bounds.position());
        let size = bounds.size();
        // Measured once per name and room n, on the first mouse event after a change (the
        // pointer's item needs it); a press takes the width as before.
        let name = &self.2;
        let (left, right) = layout::preset_name_room(self.3, size);
        let room = right - left;
        let kept = |m: &Arc<str>, n: f32| Arc::ptr_eq(m, name) && n == room;
        let width = match &state.name_width {
            Some((measured, n, w)) if *n == room && (kept(measured, *n) || measured == name) => *w,
            _ => draw::preset_name_width(name, self.3, size),
        };
        if !state
            .name_width
            .as_ref()
            .is_some_and(|(m, n, _)| kept(m, *n))
        {
            state.name_width = Some((Arc::clone(name), room, width));
        }
        if matches!(event, mouse::Event::ButtonPressed(_)) {
            state.held.name_width = width;
            state.held.pressed_at = Some(Instant::now());
        }
        let routed = on_mouse(&mut state.held, event, self.3, size, at, self.1);
        // The plugin redraws only on a published message or a redraw request (the shell), so a
        // change of the shown press asks for one; what is routed stays `on_mouse`'s.
        let redraw = self.follow(state, event, routed.capture, size, at);
        match *event {
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                state.left_press = Some(state.press);
                let product = matches!(self.3.bar.capture, layout::Capture::TopStrip { .. });
                state.grip_kept = match routed.grip && product {
                    true => GripKept::Pressed,
                    false => GripKept::No,
                };
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) => state.left_press = None,
            _ => {}
        }
        let moved = matches!(event, mouse::Event::CursorMoved { .. });
        let released = matches!(event, mouse::Event::ButtonReleased(_));
        self.repoint(state, bounds, cursor, moved, released);
        let click = routed.click.filter(|b| b.enabled(&self.0)).map(message);
        // One message per event: the end of an output drag whose release was lost comes before
        // the Help menu (that press opens nothing), so no host gesture is left open.
        let help = routed.help.then_some(Message::OpenHelp);
        let grip = routed.grip.then_some(Message::OpenWindowSize(Opener::Grip));
        let presets = routed.presets.then_some(Message::OpenPresets);
        let output = routed.output.map(Message::Output);
        // Only on a release with no drag ended, so it never displaces a `DragEnd`.
        let panel = routed.output_click.then(|| panel_click(Which::Output));
        // A published message brings its own redraw (the shell's), whose frame carries the
        // highlights' next request (a canvas `Action` cannot publish and request together).
        let Some(message) = click.or(output).or(help).or(grip).or(presets).or(panel) else {
            return ask(routed.capture, redraw, state.clock.wake());
        };
        let action = Action::publish(message);
        Some(if routed.capture {
            action.and_capture()
        } else {
            action
        })
    }

    fn draw(
        &self,
        state: &BarsState,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let size = bounds.size();
        let shown = state.shown;
        // What the highlights draw, after the skip rules (review condition A-7).
        let lit = draw::highlights(self, shown, &state.clock);
        {
            let palette = crate::theme::palette();
            let mut drawn = state.drawn.borrow_mut();
            let same = drawn
                .as_ref()
                .is_some_and(|(b, s, p, h)| b == self && *s == shown && *p == palette && *h == lit);
            if !same {
                // An `Arc` clone: no allocation.
                *drawn = Some((self.clone(), shown, palette, lit));
                state.cache.clear();
            }
        }
        // The readout's plate over the grip: the grip is drawn in this
        // frame without the plate's part of its rectangle (`draw::grip`); the cache is cleared
        // whenever the plate moves (`BarLook::plate` is part of `self`).
        vec![state.cache.draw(renderer, size, |frame| {
            draw::bars(frame, size, self, shown, &lit);
        })]
    }
}

/// The bars showing `state`, `output`, the loaded preset's name `preset` and `look` on `regions`
/// in a window of `surface`, filling their container (stacked above the display by `SauceApp::view`).
#[must_use]
pub fn view(
    state: BarState,
    output: Output,
    preset: Arc<str>,
    regions: &'static Regions,
    look: BarLook,
    surface: Surface,
) -> Element<'static, Message> {
    Canvas::new(Bars(state, output, preset, regions, look, surface))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

#[cfg(test)]
mod name_width_tests {
    use super::*;

    /// The name's measured width is keyed on the name and the room n, so after a
    /// resize between W 920 and 1014 (n 85 … 179) the next mouse event measures the same name
    /// again: the long name's width follows n both ways.
    #[test]
    fn q_f6_the_name_width_follows_the_room_after_a_resize() {
        crate::theme::load_fonts();
        let long = "Mastering chain for the long evening session";
        let b = Bars(
            BarState::default(),
            Output::default(),
            Arc::from(long),
            &Regions::PRODUCT,
            BarLook::default(),
            Surface::default(),
        );
        let mut state = BarsState::default();
        let mut widths = Vec::new();
        for w in [1014.0, 920.0, 1014.0] {
            let win = Size::new(w, 600.0);
            let at = Point::new(10.0, 300.0);
            let e = canvas::Event::Mouse(mouse::Event::CursorMoved { position: at });
            let bounds = Rectangle::with_size(win);
            let cursor = mouse::Cursor::Available(at);
            let _ = canvas::Program::<Message>::update(&b, &mut state, &e, bounds, cursor);
            let want = draw::preset_name_width(long, &Regions::PRODUCT, win);
            let got = state.name_width.as_ref().map(|(_, _, width)| *width);
            assert_eq!(got, Some(want), "at {w}");
            widths.push(want);
        }
        assert!(widths[1] < widths[0], "cut at 85 against 179: {widths:?}");
    }
}

#[cfg(test)]
mod reset_press_tests {
    use iced::mouse::Button::{Left, Right};
    use iced::mouse::Event::{
        ButtonPressed, ButtonReleased, CursorLeft, CursorMoved, WheelScrolled,
    };

    use super::*;

    const WINDOW: Size = Size::new(1187.0, 712.0);
    const WHEEL: mouse::Event = WheelScrolled {
        delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
    };

    fn send(held: &mut Held, event: mouse::Event, at: Point) -> Routed {
        let values = Output {
            gain_db: 3.0,
            ..Output::default()
        };
        on_mouse(held, &event, &Regions::PRODUCT, WINDOW, Some(at), values)
    }

    /// Issue #34 case 5: a Ctrl press on the output-gain text is its reset, then held as a drag
    /// would be: its moves and wheel turns are captured, over the display too, and step nothing,
    /// until its left release; after it (and after a leave, or a plain press elsewhere) the
    /// display's moves are its own again.
    #[test]
    fn row_34_5_a_held_ctrl_press_on_the_output_gain_captures_its_moves() {
        let gain = (Regions::PRODUCT.bar.items.iter())
            .find(|i| i.content == layout::Content::Readout(layout::Readout::OutputGain))
            .expect("the output-gain text")
            .hit_rect(WINDOW)
            .center();
        let display = Point::new(600.0, 300.0);
        let moved = CursorMoved { position: display };
        let mut held = Held {
            command: true,
            ..Held::default()
        };
        let r = send(&mut held, ButtonPressed(Left), gain);
        assert_eq!((r.capture, r.output), (true, Some(OutputEvent::Reset)));
        for e in [moved, WHEEL] {
            let r = send(&mut held, e, display);
            assert_eq!((r.capture, r.output), (true, None), "held: {e:?}");
        }
        let r = send(&mut held, ButtonReleased(Left), display);
        assert_eq!((r.capture, r.output), (true, None), "its release");
        for e in [moved, WHEEL] {
            assert!(!send(&mut held, e, display).capture, "released: {e:?}");
        }
        // Forgotten at a leave, and at a new left press (a Right one does not end it).
        send(&mut held, ButtonPressed(Left), gain);
        send(&mut held, CursorLeft, display);
        assert!(!send(&mut held, moved, display).capture, "after the leave");
        send(&mut held, ButtonPressed(Left), gain);
        send(&mut held, ButtonPressed(Right), gain);
        send(&mut held, ButtonReleased(Right), gain);
        assert!(
            send(&mut held, moved, display).capture,
            "a Right press: still held"
        );
        held.command = false;
        send(&mut held, ButtonPressed(Left), display);
        assert!(!send(&mut held, moved, display).capture, "a new left press");
    }
}
