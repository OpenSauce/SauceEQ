//! Bar item positions and hit rectangles: pure functions
//! of a layout's bar regions ([`BarRegions`], `crate::regions::Regions::bar`) and the window
//! size, no drawing.
//!
//! **Positions.** Every [`Item`] holds its measured ink box
//! (1187 × 712 @ 100 %) as inclusive pixel columns
//! and rows, and the window edge it is anchored to (fixed UI units). The anchors follow the
//! chrome shapes the items sit on: the top bar and the bottom-strip items left of the instance tab
//! are left-anchored (the logo tab, the left shoulder), the items right of the tab and the resize
//! corner are right-anchored (the right shoulder and the corner tab), the tab's dot moves with the
//! tab axis its anchor carries ([`Anchor::BottomTab`]); bottom-strip rows are anchored to the
//! window bottom. How they sit at other sizes is UNVERIFIED, so the
//! anchors are INFERRED from the shapes'.
//!
//! **Text rows.** The bar text has 8-row capitals: "Help" H rows 15–22 and the lower strip's texts rows
//! 695–702 (ascenders one row higher, descenders to row 24 / 704).
//! Text is set at the cap-height rule of `graph::draw::scales` ([`TEXT_ROWS`]).

use std::borrow::Cow;

use iced::{Point, Rectangle, Size};

use super::{BarState, Output};
use crate::chrome::constants::REFERENCE_WINDOW;
use crate::chrome::geometry::{FLATTEN_TOLERANCE, Outline, span_at};
use crate::graph::draw::scales::CAP_HEIGHT_EM;
use crate::regions::Regions;

/// Bar text cap height, rows: `--fs-bar` 12 px, so
/// `text_size(TEXT_ROWS)` is 12 px; its cap top stays [`TOP_CAP_TOP`] / the bottom strip's.
pub const TEXT_ROWS: f32 = 12.0 * CAP_HEIGHT_EM;
/// Top-bar text cap top row.
pub const TOP_CAP_TOP: f32 = 15.0;
/// Bottom-strip text cap top row, rows above the window bottom (695 at 712).
// [default-empty] the lower strip's texts and "100%": caps rows 695–702.
pub const BOTTOM_CAP_TOP_UP: f32 = 712.0 - 695.0;
/// Padding of every hit rectangle around its item's ink box, px.
pub const HIT_PAD: f32 = 3.0;
/// The logo's hit region is its item's tab outline ([`Item::outline`], its edge centreline) grown
/// by this much: the tab as drawn, its 1 px edge line included. Not [`HIT_PAD`]: the tab is
/// a measured shape, and 3 px would take visible display under its bowed bottom edge
/// (centreline y 37.5 at the axis), e.g. (300, 39).
pub const LOGO_HIT_GROW: f32 = 0.5;

/// Drawn content of an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Content {
    /// SauceEQ's wordmark and flame-drop glyph, centred in the logo tab.
    Logo,
    /// A text string, its ink centred in the item's columns.
    Text(&'static str),
    /// The loaded preset's name ([`super::Bars`]' text), centred in the
    /// item's columns as a [`Content::Text`], cut with [`ELLIPSIS`] to [`preset_name_room`]
    /// ([`fit_name`]; the product: centred on its block, cut at n).
    PresetName,
    /// "A/B": the live slot's letter in [`SLOT_LIVE`], the other's in [`SLOT_OTHER`].
    AB,
    /// One of SauceEQ's own line icons, filling the item's box.
    Icon(Icon),
    /// A live output text ([`super::Output`]), its ink centred in the item's columns.
    Readout(Readout),
}

/// The bottom strip's live output texts (the boxes are the default texts' ink).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readout {
    /// "100%": [`output::gain_scale_text`](super::output::gain_scale_text).
    GainScale,
    /// "0.0 dB": [`output::output_gain_text`](super::output::output_gain_text); a vertical drag
    /// on it sets the output gain.
    OutputGain,
}

/// SauceEQ's own icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// Undo arrow ↶.
    Undo,
    /// Redo arrow ↷.
    Redo,
    /// Previous-preset arrow "‹".
    Previous,
    /// Next-preset arrow "›".
    Next,
    /// Menu chevron ⌄ of the reference layout's lower strip.
    Chevron,
    /// The instance tab's coloured dot.
    Dot,
    /// Character mode.
    Character,
    /// Global bypass (power).
    Bypass,
    /// Resize corner.
    Resize,
    /// The light / dark button's mark: the moon while light, the sun while dark.
    /// The product's only: the reference has no such item.
    LightDark,
}

/// Brightness role of an item (`bar::BAR_TEXT*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Normal bar text and icons.
    Normal,
    /// The dim analyzer label ([`ANALYZER_LABEL`]).
    Dim,
    /// The preset name once the state is no longer the preset's.
    Modified,
    /// Disabled controls: undo/redo and Copy on a fresh instance.
    Disabled,
    /// A switch that is on: the Bypass icon while global bypass is on.
    Active,
}

/// What decides an item's [`Tone`]: a fixed role, one of the instance's undo flags
/// ([`BarState`]) or the output section ([`Output`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lit {
    /// [`Tone::Active`] while global bypass is on, else normal.
    Bypass,
    /// Always this tone.
    Always(Tone),
    /// Normal while there is something to undo, else disabled.
    Undo,
    /// Normal while there is something to redo, else disabled.
    Redo,
    /// Normal while Copy would change something ([`BarState::copy_lit`]), else disabled.
    Copy,
    /// Normal while the state is the preset's, else [`Tone::Modified`].
    Preset,
}

impl Lit {
    /// The tone under `state` and `output`.
    #[must_use]
    pub const fn tone(self, state: &BarState, output: &Output) -> Tone {
        const fn on(lit: bool) -> Tone {
            if lit { Tone::Normal } else { Tone::Disabled }
        }
        match self {
            Lit::Always(tone) => tone,
            Lit::Bypass if output.bypass => Tone::Active,
            Lit::Bypass => Tone::Normal,
            Lit::Undo => on(state.can_undo),
            Lit::Redo => on(state.can_redo),
            Lit::Copy => on(state.copy_lit),
            Lit::Preset if state.differs_from_preset => Tone::Modified,
            Lit::Preset => Tone::Normal,
        }
    }
}

/// The items a click acts on; the output-gain text takes a
/// drag instead ([`on_output_gain`]); every other item is inert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarButton {
    /// Undo arrow: [`Message::Undo`](crate::app::Message::Undo).
    Undo,
    /// Redo arrow: [`Message::Redo`](crate::app::Message::Redo).
    Redo,
    /// "A/B": [`Message::SwitchSlot`](crate::app::Message::SwitchSlot).
    Slot,
    /// "Copy": [`Message::CopySlot`](crate::app::Message::CopySlot).
    Copy,
    /// Global bypass: [`OutputEvent::ToggleBypass`](super::OutputEvent::ToggleBypass).
    Bypass,
    /// "‹": [`Message::PreviousPreset`](crate::app::Message::PreviousPreset).
    Previous,
    /// "›": [`Message::NextPreset`](crate::app::Message::NextPreset).
    Next,
    /// The analyzer value ("Pre+Post"): a click (on the release, as Undo's) opens or closes the
    /// analyzer panel (`hoverpanel::Event::Click`).
    Analyzer,
    /// The light / dark button: [`Message::FlipMode`](crate::app::Message::FlipMode), the window's
    /// colour mode to the other one.
    LightDark,
    /// `Save`: [`Message::SavePreset`](crate::app::Message::SavePreset), on the release over it
    /// as the preset arrows.
    Save,
}

impl BarButton {
    /// Whether the button is lit under `state`; a dim one ignores clicks. "A/B", Bypass, the
    /// preset arrows and `Save` (never dim) always act.
    // INFERRED: a click on a dim Copy does nothing, as on every dim bar button — a
    // dim Copy was not clicked in any trace.
    #[must_use]
    pub const fn enabled(self, state: &BarState) -> bool {
        match self {
            BarButton::Undo => state.can_undo,
            BarButton::Redo => state.can_redo,
            BarButton::Copy => state.copy_lit,
            BarButton::Slot
            | BarButton::Bypass
            | BarButton::Previous
            | BarButton::Next
            | BarButton::Analyzer
            | BarButton::LightDark
            | BarButton::Save => true,
        }
    }
}

/// Window edge an item keeps its distance to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Anchor {
    /// Top-left corner (top bar).
    TopLeft,
    /// Top-right corner: moves by W − 1187 (the product strip's right group).
    TopRight,
    /// Bottom-left corner.
    BottomLeft,
    /// Bottom edge, moving with the instance-tab axis: `axis_from_centre` px from the window's
    /// centre, rounded to whole px at each width.
    BottomTab {
        /// The tab axis's offset from the window's centre column, px.
        axis_from_centre: f32,
    },
    /// Bottom-right corner.
    BottomRight,
    /// The product strip's preset group: placed by the group's left edge g
    /// and the name's width n of [`preset_group`], by which part of the group the item is.
    PresetGroup(GroupPart),
}

/// Where an item sits in the preset group ([`Anchor::PresetGroup`]): an item left of the name
/// moves by g − 372; the name's block is g + 22 … g + 22 + n, its box centred in it (an odd pixel
/// left); an item right of the name moves by g − 372 + n − 180 ("Anchors").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupPart {
    /// Left of the name (‹).
    Left,
    /// The preset name.
    Name,
    /// Right of the name (›, A/B, Copy).
    Right,
}

/// How an item takes a press (the reference: [`Press::LogoTab`] for the logo, else
/// [`Press::Box`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// Its box padded by [`HIT_PAD`] ([`Item::hit_rect`]).
    Box,
    /// Its box padded by [`HIT_PAD`] joined with its block ([`Item::hit_rect`]; the product's
    /// items): the whole drawn block takes the press. The output button's
    /// two readouts share one block and split it where their padded boxes meet ([`Item::hit_rect`]).
    Block,
    /// Its [`Item::outline`] grown by [`LOGO_HIT_GROW`] ([`in_logo_tab`]); none without one.
    LogoTab,
    /// None of its own (the product's mark: inside the bar's capture, taken, nothing).
    None,
}

/// One bar item: content, tone, anchor and its ink box at the reference window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Item {
    /// What is drawn.
    pub content: Content,
    /// Brightness role.
    pub tone: Lit,
    /// Anchor edge.
    pub anchor: Anchor,
    /// Inclusive ink columns at 1187 px (the product: its press box's).
    pub x: (f32, f32),
    /// Inclusive ink rows at 712 px (the product: its press box's).
    pub y: (f32, f32),
    /// The drawn rectangle at 1187 × 712 (the block; the reference: the ink box): what
    /// drawing reads ([`Item::block_rect`]), and a [`Press::Block`] item's press area with its
    /// padded box ([`Item::hit_rect`]).
    pub block: Rectangle,
    /// How it takes a press ([`Item::hit`]).
    pub press: Press,
    /// The closed outline a [`Press::LogoTab`] item takes presses inside, at a window size (the
    /// reference's logo tab); `None` for every other item.
    pub outline: Option<ItemOutline>,
}

/// A closed press outline at a window size ([`Item::outline`]). Two are equal when they are the
/// same builder.
#[derive(Debug, Clone, Copy)]
pub struct ItemOutline(pub fn(Size) -> Outline);

impl PartialEq for ItemOutline {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::fn_addr_eq(self.0, other.0)
    }
}

/// The bars' press geometry in a layout (`crate::regions::Regions::bar`):
/// the item table and the presses the bars take besides those on an item.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarRegions {
    /// Every bar item, left to right, top bar first: what is drawn where, and the press box
    /// around it ([`Item::hit`]).
    pub items: &'static [Item],
    /// The presses the bars capture besides those on an item ([`captures`]).
    pub capture: Capture,
    /// The cap top row of the text of every item anchored to the window's top (the reference's
    /// [`TOP_CAP_TOP`]; the product's 8.0, provisional).
    pub text_cap_top: f32,
}

/// What the bars capture besides a press on one of their items ([`captures`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Capture {
    /// Every press on the window's bottom `rows` rows: the bottom strip's band ([`bar_top`]).
    BottomStrip {
        /// The band's rows, counted up from the window's bottom edge.
        rows: f32,
    },
    /// Every press on the window's top `rows` rows: the product's one strip
    /// (rows 0 … 24 with 25), its items' rims and the gaps between them included.
    TopStrip {
        /// The strip's rows, counted down from the window's top edge.
        rows: f32,
    },
}

/// An inclusive pixel box (first and last column, first and last row) as a rectangle.
pub(crate) const fn inclusive((x0, x1): (f32, f32), (y0, y1): (f32, f32)) -> Rectangle {
    Rectangle {
        x: x0,
        y: y0,
        width: x1 - x0 + 1.0,
        height: y1 - y0 + 1.0,
    }
}

/// A product row (table B1): its block and its press box, inclusive, at
/// 1187 × 712.
const fn product_item(
    content: Content,
    tone: Lit,
    anchor: Anchor,
    block: ((f32, f32), (f32, f32)),
    (x, y): ((f32, f32), (f32, f32)),
    press: Press,
) -> Item {
    Item {
        content,
        tone,
        anchor,
        x,
        y,
        block: inclusive(block.0, block.1),
        press,
        outline: None,
    }
}

use Anchor::{BottomRight as BR, TopLeft as TL, TopRight as TR};
/// The preset group's parts as anchors (table B1).
const PGL: Anchor = Anchor::PresetGroup(GroupPart::Left);
const PGN: Anchor = Anchor::PresetGroup(GroupPart::Name);
const PGR: Anchor = Anchor::PresetGroup(GroupPart::Right);
use Content::{AB, Icon as I, Logo, PresetName, Readout as R, Text as T};
use Icon::{Bypass, LightDark, Next, Previous, Redo, Resize, Undo};
use Lit::{Bypass as BY, Copy as CP, Preset as PR, Redo as RE, Undo as UN};
use Readout::{GainScale, OutputGain};
/// The normal level, always.
const ON: Lit = Lit::Always(Tone::Normal);

/// The plug-in's bar items (`Regions::PRODUCT.bar.items`):
/// one strip along the window's top, left to right, then the grip's mark; the light / dark button
/// after the logo, its press box its [`LIGHT_DARK_MARK`] box at (102, 6.5), whose
/// padded box (99 … 117 × 3.5 … 21.5) lies inside its block. Each block is the design's
/// (rows 3 … 21; the mark 3 … 22); each press box has the size of the reference item with the same
/// content (table B2), centred on its block (an odd pixel left / up) — the analyzer value's on its
/// source box 887 … 940, the two readouts aligned to their texts (`100%` ending at 993, the gain
/// from 999). An item takes presses on its whole block with its padded box
/// ([`Press::Block`]; the two readouts split theirs at [`OUTPUT_SPLIT`]); the
/// mark takes none and the grip its padded box. The seven reference
/// items B1 has no row for (two lower-strip texts, a chevron, the instance dot,
/// [`ANALYZER_LABEL`], the character icon, the logo tab) are not on the product. [`SAVE`] (the
/// reference has no such item) lies right of ›, its block 42 × 19 at g + 50 + n of
/// [`preset_group`] — 602 … 643 at 1187, 696 … 737 at 1312, 335 … 376 at 920 — its press box
/// [`SAVE_TEXT`]'s ink box as drawn (610 … 635 × 8 … 16 at 1187), centred on the block.
#[rustfmt::skip] // One row per item, aligned like table B1; rustfmt would split each row.
pub const ITEMS: [Item; 16] = [
    //           content         tone anchor      block                             press box                         press
    product_item(Logo,           ON,  TL,     ((8.0, 88.0), (3.0, 22.0)),       ((8.0, 88.0), (3.0, 22.0)),       Press::None),
    product_item(I(LightDark),   ON,  TL,     ((96.0, 119.0), (3.0, 21.0)),     ((102.0, 113.0), (6.5, 17.5)),    Press::Block),
    product_item(I(Undo),        UN,  TL,     ((128.0, 151.0), (3.0, 21.0)),    ((134.0, 145.0), (9.0, 15.0)),    Press::Block),
    product_item(I(Redo),        RE,  TL,     ((156.0, 179.0), (3.0, 21.0)),    ((162.0, 173.0), (9.0, 15.0)),    Press::Block),
    product_item(I(Previous),    ON,  PGL,    ((372.0, 393.0), (3.0, 21.0)),    ((380.0, 385.0), (8.0, 15.0)),    Press::Block),
    product_item(PresetName,     PR,  PGN,    ((394.0, 573.0), (3.0, 21.0)),    ((448.0, 518.0), (7.0, 17.0)),    Press::Block),
    product_item(I(Next),        ON,  PGR,    ((574.0, 595.0), (3.0, 21.0)),    ((582.0, 586.0), (8.0, 15.0)),    Press::Block),
    product_item(SAVE,           ON,  PGR,    ((602.0, 643.0), (3.0, 21.0)),    ((610.0, 635.0), (8.0, 16.0)),    Press::Block),
    product_item(AB,             ON,  PGR,    ((658.0, 703.0), (3.0, 21.0)),    ((673.0, 688.0), (7.0, 17.0)),    Press::Block),
    product_item(T("Copy"),      CP,  PGR,    ((708.0, 749.0), (3.0, 21.0)),    ((717.0, 740.0), (7.0, 17.0)),    Press::Block),
    product_item(ANALYZER_VALUE, ON,  TR,     ((860.0, 947.0), (3.0, 21.0)),    ((891.0, 934.0), (7.0, 17.0)),    Press::Block),
    product_item(R(GainScale),   ON,  TR,     ((954.0, 1099.0), (3.0, 21.0)),   ((966.0, 992.0), (8.0, 16.0)),    Press::Block),
    product_item(R(OutputGain),  ON,  TR,     ((954.0, 1099.0), (3.0, 21.0)),   ((999.0, 1028.0), (8.0, 16.0)),   Press::Block),
    product_item(I(Bypass),      BY,  TR,     ((1106.0, 1149.0), (3.0, 21.0)),  ((1124.0, 1131.0), (8.0, 16.0)),  Press::Block),
    product_item(HELP,           ON,  TR,     ((1157.0, 1182.0), (3.0, 21.0)),  ((1160.0, 1179.0), (7.0, 17.0)),  Press::Block),
    product_item(I(Resize),      ON,  BR,     ((1170.0, 1180.0), (695.0, 705.0)), ((1170.0, 1180.0), (695.0, 705.0)), Press::Box),
];

/// `Save`'s block: 42 wide, its left edge 50 px right of the group's left edge g plus the
/// name's width n ([`preset_group`]): 6 px right of ›'s slot (g + 22 + n … g + 44 + n), so its
/// row's anchor is [`GroupPart::Right`] (602 at 1187, where g 372 and n 180).
pub const SAVE_FROM_GROUP: f32 = 50.0;
/// `Save`'s block width, px (the design's 42 × 19).
pub const SAVE_WIDTH: f32 = 42.0;
const _: () = {
    let save = &ITEMS[7];
    assert!(matches!(save.content, Content::Text(t) if same_text(t, SAVE_TEXT)));
    assert!(save.block.width == SAVE_WIDTH && SAVE_WIDTH == 42.0 && SAVE_FROM_GROUP == 50.0);
    assert!(save.block.x == GROUP_AT_REFERENCE + SAVE_FROM_GROUP + NAME_AT_REFERENCE.1);
    // Its press box centred on the block (an odd pixel left).
    let w = save.x.1 + 1.0 - save.x.0;
    assert!(save.x.0 - save.block.x == (SAVE_WIDTH - w - (SAVE_WIDTH - w) % 2.0) / 2.0);
};

/// The rows every product item's block lies on, inclusive (`--sz-item-y` 3, `--sz-item-h` 19):
/// three rows of the bar's ground above (0 … 2) and
/// below (22 … 24) each block. The mark (its `EQ` block on rows 3 … 22) and the grip
/// (its corner) are not items' blocks.
pub const BLOCK_ROWS: (f32, f32) = (3.0, 21.0);
const _: () = {
    let mut i = 0;
    while i < ITEMS.len() {
        let it = &ITEMS[i];
        let blockless = matches!(it.content, Content::Logo | Content::Icon(Icon::Resize));
        assert!(
            blockless
                || (it.block.y == BLOCK_ROWS.0
                    && it.block.y + it.block.height == BLOCK_ROWS.1 + 1.0),
            "every product item's block on BLOCK_ROWS"
        );
        i += 1;
    }
};

/// The column the output button's block splits at between its two readouts' presses, at 1187
/// ([`Item::hit_rect`]): the depth's padded box ends and the output
/// gain's begins here — the boundary the build kept (963 … 995 | 996 … 1031).
pub const OUTPUT_SPLIT: f32 = 996.0;
const _: () = {
    let (scale, gain) = (&ITEMS[11], &ITEMS[12]);
    assert!(
        matches!(scale.content, Content::Readout(Readout::GainScale))
            && matches!(gain.content, Content::Readout(Readout::OutputGain))
    );
    // One block, and the two padded boxes abut at the split inside it.
    assert!(scale.block.x == gain.block.x && scale.block.width == gain.block.width);
    assert!(scale.x.1 + 1.0 + HIT_PAD == OUTPUT_SPLIT && gain.x.0 - HIT_PAD == OUTPUT_SPLIT);
    assert!(OUTPUT_SPLIT > scale.block.x && OUTPUT_SPLIT < scale.block.x + scale.block.width);
};

/// The product's bar glyph box, px (`--sz-glyph` 16): undo's and redo's
/// chevrons and the preset arrows' wedges, each box 16 × 16.
pub const GLYPH_BOX: f32 = 16.0;
/// The light / dark button's mark box, px (`--sz-corner-mark` 12):
/// the moon or the sun, 12 × 12, centred on the button's block — at
/// (102, 6.5) on 96 … 119 × 3 … 21.
pub const LIGHT_DARK_MARK: f32 = 12.0;
const _: () = {
    assert!(LIGHT_DARK_MARK == 12.0, "--sz-corner-mark 12");
    // The button's row: block 96, 3, 24, 19 and its press box the mark's box, centred on it.
    let it = &ITEMS[1];
    assert!(matches!(it.content, Content::Icon(Icon::LightDark)));
    assert!(it.block.x == 96.0 && it.block.width == 24.0 && it.block.y == BLOCK_ROWS.0);
    assert!(it.x.1 + 1.0 - it.x.0 == LIGHT_DARK_MARK && it.y.1 + 1.0 - it.y.0 == LIGHT_DARK_MARK);
    assert!(it.x.0 == it.block.x + (it.block.width - LIGHT_DARK_MARK) / 2.0);
    assert!(it.y.0 == it.block.y + (it.block.height - LIGHT_DARK_MARK) / 2.0);
};
/// The live A / B segment (`AB_SEGMENT` 20 × 15), px.
pub const AB_SEGMENT: Size = Size::new(20.0, 15.0);
/// A segment's inset in the A / B block, px (`--sz-seg-inset` 2): A's at x + 2,
/// B's at x + 2 + 20 + 2 = x + 24, both on the block's rows + 2 (5 … 20).
pub const SEGMENT_INSET: f32 = 2.0;
/// The slot copy's gap between a letter and the arrow, px (`--sz-copy-gap` 1).
pub const COPY_GAP: f32 = 1.0;
/// The slot copy's arrow box, px (`COPY_ARROW` 10 × 8).
pub const COPY_ARROW_BOX: Size = Size::new(10.0, 8.0);
const _: () = assert!(
    GLYPH_BOX == 16.0
        && AB_SEGMENT.width == 20.0
        && AB_SEGMENT.height == 15.0
        && SEGMENT_INSET == 2.0
        && COPY_GAP == 1.0
        && COPY_ARROW_BOX.width == 10.0
        && COPY_ARROW_BOX.height == 8.0,
    "glyph 16, segment 20 × 15 inset 2, copy gap 1, arrow 10 × 8"
);
const _: () = {
    // The A / B block holds its two segments and three insets exactly (46 = 2 + 20 + 2 + 20 + 2).
    let ab = &ITEMS[8];
    assert!(matches!(ab.content, Content::AB));
    assert!(ab.block.width == 3.0 * SEGMENT_INSET + 2.0 * AB_SEGMENT.width);
    assert!(ab.block.height == 2.0 * SEGMENT_INSET + AB_SEGMENT.height);
};

/// The A / B item's two segment places in `block` (its drawn rectangle): A's and B's.
#[must_use]
pub fn ab_segments(block: Rectangle) -> [Rectangle; 2] {
    let at = |dx: f32| {
        Rectangle::new(
            Point::new(block.x + dx, block.y + SEGMENT_INSET),
            AB_SEGMENT,
        )
    };
    [
        at(SEGMENT_INSET),
        at(2.0 * SEGMENT_INSET + AB_SEGMENT.width),
    ]
}

/// The analyzer button's insides, px (`--sz-anlz-pad`, `-slot`,
/// `-gap`, `-text`): 8 inset, the 14 × 13 mark slot, 5, the source text's
/// 53 box, 8 to the right edge — 88.
pub const ANLZ_PAD: f32 = 8.0;
/// The analyzer's mark slot (`--sz-anlz-slot` 14 × 13), px.
pub const ANLZ_SLOT: Size = Size::new(14.0, 13.0);
/// The gap between the analyzer's slot and its text box (`--sz-anlz-gap` 5), px.
pub const ANLZ_GAP: f32 = 5.0;
/// The analyzer's source text box (`--sz-anlz-text` 53), px.
pub const ANLZ_TEXT: f32 = 53.0;
/// The output button's insides, px (`--sz-out-pad` 6, `-scale` 33, `-sep` 6,
/// `-gain` 51, `-slots-in` 3, `--sz-out-pad-r` 4): `100%` right-aligned in the first box, the
/// gain left-aligned in the second, then three slots.
pub const OUT_INSIDES: [f32; 6] = [6.0, 33.0, 6.0, 51.0, 3.0, 4.0];
/// A mode slot of the output button (`--sz-slot` 13 × 13) and the gap between two
/// (`--sz-slot-gap` 2), px.
pub const SLOT: (f32, f32) = (13.0, 2.0);
/// Every mark slot's top below its block's top, px: rows 6 … 19 on the block's 3 … 22.
pub const SLOT_DOWN: f32 = 3.0;
/// A tag's 9 × 9 mark box (`--sz-tag-mark` 9: metering, Auto Gain, freeze) and the phase mark's
/// 10 × 8, px.
pub const TAG_MARKS: (Size, Size) = (Size::new(9.0, 9.0), Size::new(10.0, 8.0));
/// The grip's 16 × 16 mark box from the window's bottom-right corner, px: at (W − 19, H − 20)
/// (open 5).
pub const GRIP_MARK_FROM: (f32, f32) = (19.0, 20.0);
const _: () = {
    let [pad, scale, sep, gain, slots_in, pad_r] = OUT_INSIDES;
    let output = pad + scale + sep + gain + slots_in + 3.0 * SLOT.0 + 2.0 * SLOT.1 + pad_r;
    assert!(
        output == 146.0
            && matches!(ITEMS[11].content, Content::Readout(Readout::GainScale))
            && ITEMS[11].block.width == 146.0,
        "output block: 146"
    );
    let analyzer = ANLZ_PAD + ANLZ_SLOT.width + ANLZ_GAP + ANLZ_TEXT + ANLZ_PAD;
    assert!(
        analyzer == 88.0
            && matches!(ITEMS[10].content, Content::Text(t) if same_text(t, "Pre+Post"))
            && ITEMS[10].block.width == 88.0,
        "analyzer block: 88"
    );
    assert!(ANLZ_SLOT.height == SLOT.0 && SLOT_DOWN == (19.0 - SLOT.0) / 2.0);
    assert!(TAG_MARKS.0.width == 9.0 && TAG_MARKS.1.width == 10.0 && TAG_MARKS.1.height == 8.0);
    assert!(GRIP_MARK_FROM.0 == 19.0 && GRIP_MARK_FROM.1 == 20.0);
};

/// Whether `a` and `b` are the same text, in a `const` (`str`'s `==` is not callable there): the
/// index checks above guard a row by its content.
const fn same_text(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// The analyzer button's mark slot and source text box in its `block`: 868 … 882 ×
/// 6 … 19 and 887 … 940 at 1187.
#[must_use]
pub fn analyzer_insides(block: Rectangle) -> (Rectangle, Rectangle) {
    let slot = Rectangle::new(
        Point::new(block.x + ANLZ_PAD, block.y + SLOT_DOWN),
        ANLZ_SLOT,
    );
    let text_x = slot.x + ANLZ_SLOT.width + ANLZ_GAP;
    let text = Rectangle::new(
        Point::new(text_x, block.y),
        Size::new(ANLZ_TEXT, block.height),
    );
    (slot, text)
}

/// The output button's insides in its `block`: the depth's right edge, the output
/// gain's left edge and the three slots in their order — phase invert, Auto Gain, metering: 993,
/// 999 and 1053 / 1068 / 1083 × 6 … 19 at 1187.
#[must_use]
pub fn output_insides(block: Rectangle) -> (f32, f32, [Rectangle; 3]) {
    let [pad, scale, sep, gain, slots_in, _] = OUT_INSIDES;
    let scale_right = block.x + pad + scale;
    let gain_left = scale_right + sep;
    let first = gain_left + gain + slots_in;
    let slot = |i: f32| {
        Rectangle::new(
            Point::new(first + i * (SLOT.0 + SLOT.1), block.y + SLOT_DOWN),
            Size::new(SLOT.0, SLOT.0),
        )
    };
    (scale_right, gain_left, [slot(0.0), slot(1.0), slot(2.0)])
}

/// The grip's 16 × 16 mark box in `window`: at (W − 19, H − 20), (1168, 692) at
/// 1187 × 712.
#[must_use]
pub fn grip_mark(window: Size) -> Rectangle {
    let (w, h) = (window.width.round(), window.height.round());
    let at = Point::new(w - GRIP_MARK_FROM.0, h - GRIP_MARK_FROM.1);
    Rectangle::new(at, Size::new(GLYPH_BOX, GLYPH_BOX))
}

/// The columns the preset name of `regions` is cut to and drawn inside in `window`, `(left,
/// right)` edges: on the product's strip its block, g + 22 … g + 22 + n;
/// on the reference [`preset_name_span`] (the interim room, kept there).
#[must_use]
pub fn preset_name_room(regions: &Regions, window: Size) -> (f32, f32) {
    match (regions.bar.capture, find(regions, Content::PresetName)) {
        (Capture::TopStrip { .. }, Some(item)) => {
            let b = item.block_rect(window);
            (b.x, b.x + b.width)
        }
        _ => preset_name_span(regions, window),
    }
}

/// The preset group at `window`: the name's width n = min(180, max(85, W − 835)) and the
/// group's left edge g = floor(W / 2 − 189.5 + (180 − n) / 2), clamped to 200 ≤ g ≤ W − 437 −
/// (198 + n) (the group ends at or before the room's left edge W − 437). (180, 372) at 1187,
/// (85, 200) at 920.
#[must_use]
pub fn preset_group(window: Size) -> (f32, f32) {
    let w = window.width.round();
    let n = (w - 835.0).clamp(85.0, 180.0);
    let g = (w / 2.0 - 189.5 + (180.0 - n) / 2.0).floor();
    (n, g.min(w - 437.0 - (198.0 + n)).max(200.0))
}

/// The preset name's place at 1187 × 712 (table B1): its block's left column and width, and its
/// box's left column and width, which [`preset_group`] re-centres at every width.
const NAME_AT_REFERENCE: (f32, f32, f32, f32) = (394.0, 180.0, 448.0, 71.0);
/// The preset group's left edge g at 1187 × 712.
const GROUP_AT_REFERENCE: f32 = 372.0;
/// The name's block starts this far right of g (‹'s 22-wide slot).
const NAME_FROM_GROUP: f32 = 22.0;

impl Item {
    /// Shift of this item's box from the reference window to `window`.
    fn offset(&self, window: Size) -> (f32, f32) {
        let (rw, rh) = REFERENCE_WINDOW;
        let (w, h) = (window.width.round(), window.height.round());
        match self.anchor {
            Anchor::TopLeft => (0.0, 0.0),
            Anchor::TopRight => (w - rw, 0.0),
            Anchor::BottomLeft => (0.0, h - rh),
            Anchor::BottomTab { axis_from_centre } => {
                let tab = |w: f32| (w / 2.0 + axis_from_centre).round();
                (tab(w) - tab(rw), h - rh)
            }
            Anchor::BottomRight => (w - rw, h - rh),
            Anchor::PresetGroup(part) => {
                let (n, g) = preset_group(window);
                let (_, block_w, box_x, box_w) = NAME_AT_REFERENCE;
                let dx = match part {
                    GroupPart::Left => g - GROUP_AT_REFERENCE,
                    GroupPart::Name => g + NAME_FROM_GROUP + ((n - box_w) / 2.0).floor() - box_x,
                    GroupPart::Right => g - GROUP_AT_REFERENCE + n - block_w,
                };
                (dx, 0.0)
            }
        }
    }

    /// The item's drawn rectangle in `window` ([`Item::block`] where its anchor puts it; the
    /// preset name's is g + 22 … g + 22 + n of [`preset_group`]).
    #[must_use]
    pub fn block_rect(&self, window: Size) -> Rectangle {
        if self.anchor == Anchor::PresetGroup(GroupPart::Name) {
            let (n, g) = preset_group(window);
            let b = self.block;
            return Rectangle::new(Point::new(g + NAME_FROM_GROUP, b.y), Size::new(n, b.height));
        }
        let (dx, dy) = self.offset(window);
        Rectangle::new(
            Point::new(self.block.x + dx, self.block.y + dy),
            self.block.size(),
        )
    }

    /// The item's ink box in `window`: whole pixels, `x` from the left column's left edge to the
    /// right column's right edge.
    #[must_use]
    pub fn rect(&self, window: Size) -> Rectangle {
        let (dx, dy) = self.offset(window);
        Rectangle::new(
            Point::new(self.x.0 + dx, self.y.0 + dy),
            Size::new(self.x.1 - self.x.0 + 1.0, self.y.1 - self.y.0 + 1.0),
        )
    }

    /// Cap top row of this item's text in `window`, on the bars of `bar`: an item anchored to the
    /// window's top at the bars' [`BarRegions::text_cap_top`], one anchored to its bottom
    /// [`BOTTOM_CAP_TOP_UP`] above the bottom edge.
    #[must_use]
    pub fn cap_top(&self, bar: &BarRegions, window: Size) -> f32 {
        match self.anchor {
            Anchor::TopLeft | Anchor::TopRight | Anchor::PresetGroup(_) => bar.text_cap_top,
            Anchor::BottomLeft | Anchor::BottomTab { .. } | Anchor::BottomRight => {
                window.height.round() - BOTTOM_CAP_TOP_UP
            }
        }
    }

    /// The press-capturing rectangle: the ink box padded by [`HIT_PAD`] (the logo uses the tab
    /// outline instead, [`in_logo_tab`]); a [`Press::Block`] item's joined with its press block
    /// ([`Item::press_block`]: the whole drawn block takes the press).
    #[must_use]
    pub fn hit_rect(&self, window: Size) -> Rectangle {
        let padded = self.rect(window).expand(HIT_PAD);
        match self.press {
            Press::Block => padded.union(&self.press_block(window, padded)),
            Press::Box | Press::LogoTab | Press::None => padded,
        }
    }

    /// The part of this item's block ([`Item::block_rect`]) its press takes, `padded` its padded
    /// box: the whole block, but for the output button's two readouts, which share one block
    ///  and split it where their padded boxes meet (963 … 995 | 996 … 1031 at 1187: the
    /// depth's block ends at its padded box's right edge, the output gain's starts at its
    /// padded box's left edge — 954 … 995 | 996 … 1099; [`OUTPUT_SPLIT`]).
    fn press_block(&self, window: Size, padded: Rectangle) -> Rectangle {
        let block = self.block_rect(window);
        let (left, right) = (block.x, block.x + block.width);
        let (left, right) = match self.content {
            Content::Readout(Readout::GainScale) => (left, right.min(padded.x + padded.width)),
            Content::Readout(Readout::OutputGain) => (left.max(padded.x), right),
            _ => (left, right),
        };
        Rectangle::new(
            Point::new(left, block.y),
            Size::new(right - left, block.height),
        )
    }

    /// Whether a press at `p` hits this item, by its [`Press`].
    #[must_use]
    pub fn hit(&self, window: Size, p: Point) -> bool {
        match self.press {
            Press::Box | Press::Block => self.hit_rect(window).contains(p),
            Press::LogoTab => self.outline.is_some_and(|o| on_outline(o, window, p)),
            Press::None => false,
        }
    }
}

/// The first item of `regions` showing `content`.
fn find(regions: &Regions, content: Content) -> Option<&'static Item> {
    regions.bar.items.iter().find(|i| i.content == content)
}

/// The first item of `regions` whose press holds `p` in `window` ([`Item::hit`]).
fn item_at(regions: &Regions, window: Size, p: Point) -> Option<&'static Item> {
    regions.bar.items.iter().find(|i| i.hit(window, p))
}

/// Whether `p` lies on the logo tab of `regions` in `window`: the press of their logo item, its
/// tab outline ([`Item::outline`]) grown by [`LOGO_HIT_GROW`].
#[must_use]
pub fn in_logo_tab(regions: &Regions, window: Size, p: Point) -> bool {
    find(regions, Content::Logo).is_some_and(|i| i.hit(window, p))
}

/// Whether `p` lies inside `outline` in `window` grown by [`LOGO_HIT_GROW`] (every scanline
/// crosses the tab once, so its span decides).
fn on_outline(outline: ItemOutline, window: Size, p: Point) -> bool {
    let region = (outline.0)(window).offset(LOGO_HIT_GROW);
    span_at(&region.points(FLATTEN_TOLERANCE), p.y).is_some_and(|(lo, hi)| (lo..=hi).contains(&p.x))
}

/// The "Copy" item: a click on it while lit is Copy. The product draws it as the slot copy
/// (`A→B` / `B→A`), its key kept.
pub const COPY: Content = Content::Text("Copy");

/// The live A/B slot's letter in "A/B": the normal tone (SauceEQ's own look).
pub const SLOT_LIVE: Tone = Tone::Normal;
/// The other slot's letter in "A/B": the disabled tone (SauceEQ's own look).
pub const SLOT_OTHER: Tone = Tone::Disabled;

/// The clickable item of `regions` whose hit rectangle holds `p` in `window` ([`Item::hit`]), if
/// any.
#[must_use]
pub fn button_at(regions: &Regions, window: Size, p: Point) -> Option<BarButton> {
    let item = item_at(regions, window, p)?;
    match item.content {
        Content::Icon(Icon::Undo) => Some(BarButton::Undo),
        Content::Icon(Icon::Redo) => Some(BarButton::Redo),
        Content::AB => Some(BarButton::Slot),
        c if c == COPY => Some(BarButton::Copy),
        Content::Icon(Icon::Bypass) => Some(BarButton::Bypass),
        Content::Icon(Icon::Previous) => Some(BarButton::Previous),
        Content::Icon(Icon::Next) => Some(BarButton::Next),
        c if c == ANALYZER_VALUE => Some(BarButton::Analyzer),
        Content::Icon(Icon::LightDark) => Some(BarButton::LightDark),
        c if c == SAVE => Some(BarButton::Save),
        _ => None,
    }
}

/// The analyzer value: its hit rectangle is the analyzer panel's trigger (the
/// measured hover lit on "Pre+Post", not on the [`ANALYZER_LABEL`]). The item's key; the text
/// drawn follows the sources on ([`super::Sources::text`]).
pub const ANALYZER_VALUE: Content = Content::Text(ANALYZER_PRE_POST);

/// The analyzer value's texts (the design spec's wording table): both sources on …
pub const ANALYZER_PRE_POST: &str = "Pre+Post";
/// … the pre-EQ spectrum only …
pub const ANALYZER_PRE: &str = "Pre";
/// … the post-EQ spectrum only …
pub const ANALYZER_POST: &str = "Post";
/// … and none.
pub const ANALYZER_OFF: &str = "Off";

/// The hit rectangle of the first item of `regions` with `content` in `window` (empty if there is
/// none).
fn hit_rect_of(regions: &Regions, window: Size, content: Content) -> Rectangle {
    find(regions, content).map_or(Rectangle::default(), |i| i.hit_rect(window))
}

/// The hit rectangle of `readout` ("100%" or the output-gain text) of `regions` in `window`
/// (empty where the layout has none): where a double-click opens its number's drawer field
/// (`bar::on_mouse`).
#[must_use]
pub fn readout_rect(regions: &Regions, window: Size, readout: Readout) -> Rectangle {
    hit_rect_of(regions, window, Content::Readout(readout))
}

/// The analyzer panel's trigger of `regions` in `window`: the analyzer value's hit rectangle.
#[must_use]
pub fn analyzer_trigger(regions: &Regions, window: Size) -> Rectangle {
    hit_rect_of(regions, window, ANALYZER_VALUE)
}

/// The output panel's trigger of `regions` in `window`: one rectangle spanning the hit rectangles of "100%"
/// and the output-gain text ("100%  0.0 dB" is one value), the 5 px between them
/// included, so crossing that gap neither leaves the value nor restarts the wait.
/// The product's two press areas split its one block (954 … 995 | 996 … 1099,
/// [`OUTPUT_SPLIT`]), so its trigger is the block, 954 … 1099 × 3 … 21 (146
/// px wide at every window); the reference's is its span, 73 px. No minimum width: widening
/// the span to the reference's 73 px widened nothing at any window size on either layout.
#[must_use]
pub fn output_trigger(regions: &Regions, window: Size) -> Rectangle {
    let scale = hit_rect_of(regions, window, Content::Readout(Readout::GainScale));
    scale.union(&hit_rect_of(
        regions,
        window,
        Content::Readout(Readout::OutputGain),
    ))
}

/// Whether `p` lies on "100%" or the output-gain text of `regions` in `window` ([`Item::hit`]):
/// where a press may become the output value's click.
#[must_use]
pub fn on_output_text(regions: &Regions, window: Size, p: Point) -> bool {
    item_at(regions, window, p).is_some_and(|i| matches!(i.content, Content::Readout(_)))
}

/// What ends a preset name cut to fit its item ([`fit_name`]): SauceEQ's own glyph.
pub const ELLIPSIS: &str = "\u{2026}";

/// `name` as the preset-name item shows it in `width` px, `measure` giving a text's width (the
/// bars pass their own text measurement, `draw::advance`): whole when it fits, else the longest
/// start of it, trailing spaces dropped, followed by [`ELLIPSIS`] that fits; [`ELLIPSIS`] alone
/// when nothing more does. The longest start is found by bisection
/// over the characters, so a long name costs a handful of measurements.
#[must_use]
pub fn fit_name<'a>(name: &'a str, width: f32, measure: impl Fn(&str) -> f32) -> Cow<'a, str> {
    if measure(name) <= width {
        return Cow::Borrowed(name);
    }
    let cut = |chars: usize| {
        let end = name
            .char_indices()
            .nth(chars)
            .map_or(name.len(), |(i, _)| i);
        format!("{}{ELLIPSIS}", name[..end].trim_end())
    };
    // The most characters kept with the ellipsis fitting: 0 always counts (the ellipsis alone).
    let (mut fits, mut over) = (0, name.chars().count());
    while over - fits > 1 {
        let mid = usize::midpoint(fits, over);
        if measure(&cut(mid)) <= width {
            fits = mid;
        } else {
            over = mid;
        }
    }
    Cow::Owned(cut(fits))
}

/// Space the preset name keeps to the ink of "‹" and "›", px: their hit rectangles' padding, so
/// a press on the name's text never lands on an arrow (SauceEQ's own layout).
pub const PRESET_NAME_ARROW_GAP: f32 = HIT_PAD;

/// The columns the preset name of `regions` may take in `window`, `(left, right)` edges: centred
/// on the preset-name item's centre, as wide as the room between "‹" and "›" ([`PRESET_NAME_ARROW_GAP`]
/// from each) allows on both sides. Wider than the item's own box (71 px): a user's name has the
/// room between the arrows; the built-in name, `BUILT_IN`, fits inside
/// the item's own box and no longer needs it.
#[must_use]
pub fn preset_name_span(regions: &Regions, window: Size) -> (f32, f32) {
    let rect = |content: Content| {
        let item = find(regions, content);
        item.map_or(Rectangle::default(), |i| i.rect(window))
    };
    let name = rect(Content::PresetName);
    let previous = rect(Content::Icon(Icon::Previous));
    let next = rect(Content::Icon(Icon::Next));
    let centre = name.center_x();
    let left = previous.x + previous.width + PRESET_NAME_ARROW_GAP;
    let right = next.x - PRESET_NAME_ARROW_GAP;
    let half = (centre - left).min(right - centre);
    (centre - half, centre + half)
}

/// Whether `p` lies on the output-gain text's hit rectangle of `regions` in `window`
/// ([`Item::hit`]).
#[must_use]
pub fn on_output_gain(regions: &Regions, window: Size, p: Point) -> bool {
    item_at(regions, window, p).is_some_and(|i| i.content == Content::Readout(Readout::OutputGain))
}

/// Whether `p` lies on "100%" of `regions` in `window` ([`Item::hit`]): where a press drags
/// Depth.
#[must_use]
pub fn on_gain_scale(regions: &Regions, window: Size, p: Point) -> bool {
    item_at(regions, window, p).is_some_and(|i| i.content == Content::Readout(Readout::GainScale))
}

/// The help item's text.
pub const HELP_TEXT: &str = "?";

/// The `Save` button's text.
pub const SAVE_TEXT: &str = "Save";

/// The `Save` button: a click on it saves the live state over the loaded preset
/// ([`Message::SavePreset`](crate::app::Message::SavePreset)).
pub const SAVE: Content = Content::Text(SAVE_TEXT);

/// The help item: a left press on it opens the help menu (`crate::menus::help`).
pub const HELP: Content = Content::Text(HELP_TEXT);

/// The analyzer label's text.
pub const ANALYZER_LABEL_TEXT: &str = "Analyzer";

/// The dim analyzer label left of [`ANALYZER_VALUE`]: the analyzer panel's left edge
/// (`crate::hoverpanel::layer`).
pub const ANALYZER_LABEL: Content = Content::Text(ANALYZER_LABEL_TEXT);

/// The help item's hit rectangle of `regions` in `window` ([`Item::hit_rect`]): where a press
/// opens the help menu, and what the menu hangs from.
#[must_use]
pub fn help_rect(regions: &Regions, window: Size) -> Rectangle {
    hit_rect_of(regions, window, HELP)
}

/// Whether `p` lies on the help item's hit rectangle of `regions` in `window` ([`Item::hit`]).
#[must_use]
pub fn on_help(regions: &Regions, window: Size, p: Point) -> bool {
    item_at(regions, window, p).is_some_and(|i| i.content == HELP)
}

/// Top row of the bottom strip band of `regions` in `window` (`Capture::BottomStrip`: the
/// highlight row, 687 at 712 with 25 rows). A layout with no bottom band (`Capture::TopStrip`)
/// has it at the window's bottom edge: nothing below the plot is the bars'.
#[must_use]
pub fn bar_top(regions: &Regions, window: Size) -> f32 {
    match regions.bar.capture {
        Capture::BottomStrip { rows } => window.height.round() - rows,
        Capture::TopStrip { .. } => window.height.round(),
    }
}

/// Whether `p` lies in the band the bars of `regions` capture in `window`: the bottom strip's
/// (`Capture::BottomStrip`, from [`bar_top`] down) or the top strip's (`Capture::TopStrip`, rows
/// 0 … `rows` − 1).
fn in_band(regions: &Regions, window: Size, p: Point) -> bool {
    match regions.bar.capture {
        Capture::BottomStrip { .. } => p.y >= bar_top(regions, window),
        Capture::TopStrip { rows } => p.y < rows,
    }
}

/// Whether a press at `p` in `window` belongs to the bars of `regions`: in their band
/// ([`in_band`]: the bottom strip's, or the product's top strip with its items' rims and gaps) or on
/// an item ([`Item::hit`]: the product's grip mark, inert). Such a press is captured and never
/// reaches the display.
#[must_use]
pub fn captures(regions: &Regions, window: Size, p: Point) -> bool {
    in_band(regions, window, p) || regions.bar.items.iter().any(|i| i.hit(window, p))
}

/// Whether `p` lies on the preset name of `regions` in `window`, drawn `width` px wide:
/// its item's hit rectangle, or the drawn text's own columns (centred
/// on the item, inside the room it is drawn in, [`preset_name_room`] — the reference's
/// [`preset_name_span`], the product's block — so never on an arrow's hit rectangle) on the same
/// rows. The built-in name (77.2 px) reaches 0.1 px past each side of the reference item's hit
/// rectangle (77 px); on the product the name's hit rectangle is its whole block,
/// which holds the text.
#[must_use]
pub fn on_preset_name(regions: &Regions, window: Size, p: Point, width: f32) -> bool {
    let Some(item) = find(regions, Content::PresetName) else {
        return false;
    };
    let hit = item.hit_rect(window);
    let (left, right) = preset_name_room(regions, window);
    let centre = item.rect(window).center_x();
    let half = width / 2.0;
    let (x0, x1) = ((centre - half).max(left), (centre + half).min(right));
    let drawn = Rectangle::new(Point::new(x0, hit.y), Size::new(x1 - x0, hit.height));
    hit.contains(p) || (x1 > x0 && drawn.contains(p))
}
