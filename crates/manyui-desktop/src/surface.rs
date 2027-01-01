// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! The document shown in a window, without the window: drawing,
//! presentation, keys and the pointer. Everything here runs headless; the
//! window ([`crate::window`]) only forwards events and buffers.
//!
//! # Drawn is not presented
//!
//! [`Surface::draw`] draws the document into the renderer's canvas and
//! keeps the frame's token and pointer targets. [`Surface::present`]
//! copies the canvas into the platform's next buffer and presents it; only
//! when the platform returned `Ok` for that buffer is the token passed to
//! [`ControllerGate::presented`] and are the targets the ones clicks are
//! tested against. Keys and clicks therefore act only on the frame
//! presented (MUI-022, MUI-052, MUI-053). On a desktop, `Ok` means the
//! buffer was committed to the compositor: the closest point a client can
//! observe. A key typed between a document shown and its frame presented
//! is not lost: it waits for that frame and acts on it
//! ([`Surface::release_held`]); a click there does nothing.
//!
//! # Text entries (MUI-048)
//!
//! The host owns each entry's value: the surface never keeps or draws one
//! of its own, and what the person types reaches the application as
//! [`Input::Entry`], a relative edit checked against the document shown,
//! which the application applies to its value before showing the next
//! revision of the screen. Which entry has the focus is the controller's,
//! read from the state keys act on (see `entry_state`), so that text
//! typed right after Tab goes to the entry Tab reached, as in the text
//! console, even before the frame showing it is presented.
//!
//! # Text areas (MUI-059 stage 1)
//!
//! A text area is edited as a text entry, through [`Input::Entry`], with
//! its own keys ([`Surface::key`]): Enter inserts a line break, the
//! vertical keys and the visual row's ends are the renderer's, computed
//! from the frame on screen, Primary+V pastes through `paste_keys`, whose
//! inserts after the first go out one per presented frame
//! ([`Surface::release_held`]), what is typed meanwhile waiting behind
//! them, Primary+C copies the whole value of the frame on screen, and
//! Primary+Enter is the renderer's `RasterKey::PrimaryEnter`, the
//! screen's OK on a screen marked `with_ok()` (TA-23).
//!
//! # Commands (MUI-068)
//!
//! A screen may declare commands on the rows and tiles of a tree, table
//! or tiles, standard commands such as Copy and Back, and shortcuts for
//! its actions. [`Surface::key`] gives the keys they bind to the renderer,
//! which routes them with the core, as the text console does, and gives
//! the checked intent, never the key; Shift+F10, the Menu key and a
//! secondary click ([`Surface::secondary_button`]) open the row menu,
//! which the renderer draws and whose chosen entry is [`Input::Command`].
//! See the `commands` module for the rules a command key follows.
//!
//! # Layout regions (MUI-070)
//!
//! A document with regions is arranged by the renderer under the
//! desktop's rule ([`SideBySide::Expanded`]): side by side from 960
//! logical pixels, `Main` keeping 320, one region at a time below that.
//! F6 and Shift+F6 ([`Key::NextRegion`], [`Key::PreviousRegion`]) move
//! between regions. A press on a splitter focuses it and starts a drag:
//! each pointer move ([`Surface::pointer_moved`]) moves it as renderer
//! state, and the release gives [`Input::Split`] once, if it moved,
//! checked against the document shown (LR-26, LR-27); a double click
//! collapses its region (LR-31). Focused, Left and Right move it by
//! 16 logical pixels and Enter collapses its region; assistive technology
//! sets its width or steps it ([`AccessAction::SetValue`],
//! [`AccessAction::Increment`], [`AccessAction::Decrement`], LR-30). A
//! resize keeps each sidebar's width in logical pixels and gives `Main`
//! the rest, and sends nothing (LR-29): the split is the controller's,
//! which a new canvas keeps.

use std::collections::VecDeque;

use manyui_core::{
    has_menus, is_public_text, CommandIntent, Document, EntryIntent, ItemIntent, Labels, Select,
    SplitIntent, TextEdit, Widget,
};
use manyui_raster::{
    paste_keys, AccessTree, Clicks, ControllerGate, FocusCause, FontError, Fonts, FrameToken,
    GateError, GraphicalRenderer, HostActivation, MissingGlyphs, PixelRect, RasterKey,
    RasterOutcome, RasterPage, Role, Scale, SideBySide, SplitMove, StrokeCacheStats, Target,
    Targets, MAX_STROKE_CACHE_AREAS,
};

use crate::access::{AccessAction, Commands, Instruments, Locale};
use crate::clipboard::{Clipboard, CopyError, UnsupportedText};
use crate::damage::{copy_rects, DamageHistory};
use crate::keys::{primary_c, CommandKey, EntryKey, Key, KeyEvent, KeyFilter, Platform};
use crate::scale::physical_mm;
use crate::theme::Theme;
use crate::wheel::Wheel;

mod commands;

/// Lines of body text assumed before any frame is presented.
const DEFAULT_LINE: u32 = 24;

/// How far beyond the window a drag's column is taken, in physical pixels:
/// the splitter stops at its bounds long before.
const DRAG_LIMIT: f64 = 1_000_000.0;

/// The ID of the footnote's text in the footer of a document shown.
pub const FOOTNOTE_ID: &str = "manyui.desktop.footnote";

/// The kind of tree, table or tiles that has the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Collection {
    /// A tree: Left and Right collapse, expand or walk it.
    Tree,
    /// A table: `s` and `S` sort it.
    Table,
    /// Tiles: Left and Right move the selection, Backspace zooms out.
    Tiles,
}

/// Why a document is not shown. Never contains document text.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShowError {
    /// The document has a slot for on-screen-only content: a compositor
    /// copies client buffers, so private content is never drawn in a
    /// window (MUI-050, MUI-053). The surface keeps what it had.
    OnScreenOnly,
    /// The host's focused choice is not an enabled choice of the document;
    /// nothing is drawn until a document is accepted.
    UnknownChoice,
    /// The gate is closed for good; a new surface is needed.
    Exhausted,
}

/// Why no frame was drawn. Never contains document text.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawError {
    /// No document was shown yet.
    NoDocument,
    /// The window has no size yet, or a size the renderer refuses
    /// ([`manyui_raster::DrawError::CanvasSize`]).
    NoCanvas,
    /// The renderer refused the frame: the window shows its background
    /// until a frame is drawn. The host may show another document, or
    /// draw the screen with another renderer.
    Refused(manyui_raster::DrawError),
}

/// Why a present did not commit a frame.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresentError {
    /// The window has no canvas yet.
    NoCanvas,
    /// The platform failed to give or present a buffer: what is on screen
    /// is unknown, keys close until a frame is presented.
    Platform,
    /// The buffer was presented, but the gate refused its token: keys are
    /// closed until a current frame is presented.
    Gate(GateError),
}

/// What a present did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presented {
    /// A new frame is on screen: keys and clicks now act on it.
    Frame,
    /// The canvas was presented again: no new frame.
    Again,
    /// The window's background, after a refused frame or before any.
    Background,
}

/// How the frame on screen used the window's height.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// The whole body is shown.
    Whole,
    /// The body scrolls under a footer that stays in place.
    Scroll,
}

/// The platform failed to give or present a buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlatformError;

/// Where frames are presented: a window's buffers, or memory in tests.
pub trait PresentTarget {
    /// Get the next `width` × `height` buffer, let `fill` write it, and
    /// present it. `fill` gets the buffer's age (0: contents unknown; `n`:
    /// it holds the frame presented `n` presents ago) and its XRGB8888
    /// pixels, row-major, and returns the rectangles it wrote, to present
    /// as damage.
    ///
    /// # Errors
    ///
    /// When the platform gives no buffer or fails to present it.
    fn present(
        &mut self,
        width: u32,
        height: u32,
        fill: &mut dyn FnMut(u8, &mut [u32]) -> Vec<PixelRect>,
    ) -> Result<(), PlatformError>;
}

/// What a key, click or wheel event gave. Nothing executes anything: the
/// application acts on a selection, a confirmation or its own keys.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    /// Nothing: a key that means nothing, a repeat or composition, a click
    /// on nothing.
    Ignored,
    /// Focus or scroll moved: the surface draws again.
    Redraw,
    /// A choice was selected on the frame presented.
    Select(Select),
    /// An intent on a tree, table or tiles, already checked against the
    /// document shown (MUI-027): select and need are navigation; activate,
    /// toggle, sort and back come only from a frame presented with the
    /// focus whole and in view. The application checks it again against
    /// its own document and decides.
    Intent(ItemIntent),
    /// OK on a screen without choices (MUI-052): the application's Enter.
    Confirm,
    /// An edit of a text entry (MUI-048), already checked against the
    /// document shown: text typed, committed by an input method or
    /// pasted, Backspace, Delete, a caret move, or a press in the entry's
    /// box. The application checks it again against its own document
    /// (`Document::check_entry_intent`), applies it to its own value
    /// (`TextEdit::apply`) and answers every edit, accepted, clipped or
    /// refused, with exactly one new revision of the screen
    /// ([`Surface::show`]): edits typed meanwhile compose on that answer,
    /// and Enter waits for it ([`Surface::release_held`]). Never a
    /// masked field's (`Widget::SecretEntry` takes no key, MUI-047).
    /// For a text area (MUI-059), applied with `TextEdit::apply_area`; a
    /// long paste comes as several, in order.
    Entry(EntryIntent),
    /// A command on a row or tile, or on a tree, table or tiles (MUI-068),
    /// already checked against the document shown: an entry chosen in the
    /// row menu, an item command's shortcut, or a standard command's key
    /// (Copy, Cut, Paste, Undo). The application checks it again against
    /// its own document (`Document::check_command_intent`) and decides;
    /// it is never an operation done.
    Command(CommandIntent),
    /// The person moved or collapsed a splitter between layout regions
    /// (MUI-070 LR-27), already checked against the document shown
    /// (`Document::check_split_intent`): once when a drag ends, and at
    /// once for a key or assistive technology's move. A preference, never
    /// a decision: the application may keep it and give it back as a
    /// `SplitHint` in later documents (LR-28). Never held, and never
    /// refused for an older revision of the same screen.
    Split(SplitIntent),
    /// Escape, or the Back button: leave the screen.
    Cancel,
    /// Control+C or Control+Q; never Control+C on a screen that declares
    /// Copy, where it is Copy (MUI-068 SC-06), nor in a text entry or
    /// area on a PC, where it copies the value (SC-06a (draft)), but in
    /// a document holding a `SecretEntry` (MK-06).
    Interrupt,
    /// A key the controller does not take: Left, Right, Backspace, Delete,
    /// Control+V or a letter outside a text entry, and outside a tree,
    /// table or tiles that uses it, unless the screen binds it to a
    /// command, and never while the row menu is open (see
    /// [`Surface::key`]). The application's.
    Key(Key),
    /// Refused by the gate: no frame matching the state is on screen yet,
    /// or the focus moved since the frame presented. Nothing changed. A
    /// key or an input method's text refused because no frame is on screen
    /// yet is not given so: it waits for that frame, and
    /// [`Surface::release_held`] gives it then; a press or an action of
    /// assistive technology is.
    Refused(GateError),
}

/// A document in a window: the renderer, the gate and the frame on screen.
pub struct Surface {
    fonts: Fonts,
    theme: Theme,
    product: Option<String>,
    /// Physical width and height, and the scale factor.
    window: Option<(u32, u32, f64)>,
    renderer: Option<GraphicalRenderer>,
    gate: Option<ControllerGate>,
    /// The frame drawn on the canvas and not yet presented, with its
    /// pointer targets, accessibility tree, instruments, locale and
    /// commands.
    pending: Option<(
        FrameToken,
        Targets,
        AccessTree,
        Instruments,
        Locale,
        Commands,
    )>,
    /// The targets of the frame on screen.
    shown: Option<Targets>,
    /// The accessibility tree of the frame on screen.
    access: Option<AccessTree>,
    /// The instruments of the document the frame on screen was drawn
    /// from, published with its tree.
    instruments: Option<Instruments>,
    /// The language and base direction of the document the frame on
    /// screen was drawn from, published with its tree.
    locale: Option<Locale>,
    /// An action of assistive technology waiting for the frame that shows
    /// its node focused: the node's key and the action.
    queued: Option<(String, AccessAction)>,
    /// The canvas holds a frame that must not be shown: present the
    /// background instead.
    blank: bool,
    history: DamageHistory,
    clicks: Clicks,
    keys: KeyFilter,
    wheel: Wheel,
    pointer: Option<(u32, u32)>,
    redraw: bool,
    /// The host's line under every screen shown, if any.
    footnote: Option<String>,
    clipboard: Option<Box<dyn Clipboard>>,
    missing_glyphs: MissingGlyphs,
    /// The drawing areas whose strokes each renderer keeps the pixels of
    /// (MUI-055): 0, the default, for none.
    stroke_cache: usize,
    /// The widget ID of the focused text entry of the state keys act on.
    entry: Option<String>,
    /// [`RasterKey::ReleaseHeld`] would now give something
    /// ([`Self::release_held`]): a key held while edits were in flight,
    /// or the select of the row a `need` asked for (MUI-026, MUI-027).
    releases: bool,
    /// The row menu is open in the state keys act on (MUI-068 CM-17).
    menu: bool,
    /// A splitter has the focus in the state keys act on (MUI-070 LR-30):
    /// Left and Right move it.
    splitter: bool,
    /// The primary button went down on a splitter and is held: pointer
    /// moves drag it (MUI-070 LR-26). Holds the column the last move took
    /// it to, once one did.
    drag: Option<Option<i32>>,
    /// The platform whose keys are decoded, routed and hinted.
    platform: Platform,
    /// What the document drawn on screen declares of commands, published
    /// with its accessibility tree.
    commands: Option<Commands>,
    /// The focused text entry of the state keys act on is a text area
    /// (MUI-059).
    area: bool,
    /// The inserts of a paste into a text area not given yet (TA-13).
    pasting: Option<Paste>,
    /// What was typed while a paste was under way, in order, given after
    /// its inserts ([`Surface::release_held`]).
    waiting: VecDeque<Waiting>,
    /// Where the focus was when the first of `waiting` was typed, then
    /// where each one given left it: the host moving it elsewhere drops
    /// the rest.
    waiting_focus: Option<FocusMark>,
    /// Where the focus was when the first of `waiting` was typed: a key
    /// that may act, waiting behind one that moved it, is dropped.
    typed_focus: Option<FocusMark>,
    /// Where the focus is in the frame on screen: a key that may act,
    /// refused before a frame, waits only while the focus is where that
    /// frame shows it.
    shown_focus: Option<FocusMark>,
}

/// Where the focus is in the state keys act on: the screen, then the
/// focused text entry or area, else the focused choice and row. A
/// revision that keeps them keeps the mark, whatever else it changes.
#[derive(Debug, PartialEq, Eq)]
struct FocusMark {
    screen: Option<String>,
    entry: Option<String>,
    choice: Option<String>,
    item: Option<(String, String)>,
}

/// At most this many keys, input method commits and inserts of assistive
/// technology wait behind a paste: more than anyone types while one
/// arrives, a frame per 64 KiB. Past it, what is typed does nothing.
const MAX_WAITING: usize = 1024;

/// Something typed while a paste was under way (MUI-059 TA-13), given in
/// its turn once the paste's inserts are.
#[derive(Clone, Debug)]
enum Waiting {
    Key(KeyEvent),
    Commit(String),
    Access(String, AccessAction),
}

/// The rest of a paste into a text area (MUI-059 TA-13): the inserts
/// `paste_keys` cut it into that are not given yet, for that area of that
/// screen only.
#[derive(Debug)]
struct Paste {
    screen: String,
    widget: String,
    rest: VecDeque<RasterKey>,
}

impl std::fmt::Debug for Surface {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // No document text.
        f.debug_struct("Surface")
            .field("theme", &self.theme)
            .field("window", &self.window)
            .field("presented", &self.shown.is_some())
            .field("clipboard", &self.clipboard.is_some())
            .finish_non_exhaustive()
    }
}

impl Surface {
    /// A surface with `theme`, without a size or a document yet, drawing a
    /// character none of the embedded fonts can draw as `missing_glyphs`
    /// says: the host's explicit choice, never a default (MUI-057, UT-14,
    /// UT-14a). [`MissingGlyphs::Replace`] suits most screens: one U+FFFD
    /// per grapheme cluster. [`MissingGlyphs::Refuse`] suits a screen where
    /// a replaced character could mislead, such as a destructive
    /// confirmation, where two different names must never look alike: the
    /// frame is refused. [`Self::set_missing_glyphs`] changes it later.
    ///
    /// # Errors
    ///
    /// When the embedded font cannot be read.
    pub fn new(theme: Theme, missing_glyphs: MissingGlyphs) -> Result<Self, FontError> {
        Ok(Self {
            fonts: Fonts::noto_sans()?,
            theme,
            product: None,
            window: None,
            renderer: None,
            gate: None,
            pending: None,
            shown: None,
            access: None,
            instruments: None,
            locale: None,
            queued: None,
            blank: true,
            history: DamageHistory::new(),
            clicks: Clicks::new(),
            keys: KeyFilter::new(),
            wheel: Wheel::new(),
            pointer: None,
            redraw: true,
            footnote: None,
            clipboard: None,
            missing_glyphs,
            stroke_cache: 0,
            entry: None,
            releases: false,
            menu: false,
            splitter: false,
            drag: None,
            platform: Platform::current(),
            commands: None,
            area: false,
            pasting: None,
            waiting: VecDeque::new(),
            waiting_focus: None,
            typed_focus: None,
            shown_focus: None,
        })
    }

    /// The theme drawn with.
    #[must_use]
    pub fn theme(&self) -> Theme {
        self.theme
    }

    /// Draw with `theme` from the next frame: light or dark and the accent,
    /// as the host reads them from the desktop.
    pub fn set_theme(&mut self, theme: Theme) {
        if theme != self.theme {
            self.theme = theme;
            self.rebuild();
        }
    }

    /// Show `product` in the header (public text), or nothing.
    pub fn set_product(&mut self, product: Option<String>) {
        if product != self.product {
            self.product = product;
            self.rebuild();
        }
    }

    /// The window's physical size and scale factor. The canvas is the
    /// physical size: one canvas pixel per device pixel. A new size makes
    /// a new canvas; keys and clicks close until a frame is presented.
    pub fn resize(&mut self, width: u32, height: u32, scale_factor: f64) {
        if self.window != Some((width, height, scale_factor)) {
            self.window = Some((width, height, scale_factor));
            self.rebuild();
        }
    }

    /// The window's scale factor: physical pixels per logical pixel.
    #[must_use]
    pub fn scale_factor(&self) -> Option<f64> {
        self.window.map(|(_, _, factor)| factor)
    }

    /// The canvas size, once the window has one the renderer accepts.
    #[must_use]
    pub fn size(&self) -> Option<(u32, u32)> {
        self.renderer.as_ref().map(GraphicalRenderer::size)
    }

    /// The text scale the renderer chose for this window.
    #[must_use]
    pub fn scale(&self) -> Option<Scale> {
        self.renderer.as_ref().map(GraphicalRenderer::scale)
    }

    /// The area a tiles widget is drawn in, in canvas pixels, once the
    /// window has a size: lay tiles out for it, and again when it changes,
    /// so that a square looks square (MUI-037).
    #[must_use]
    pub fn tiles_size(&self) -> Option<(u32, u32)> {
        self.renderer.as_ref().map(GraphicalRenderer::tiles_size)
    }

    /// Show `text`, public, under the footer of every screen shown from now
    /// on, such as the keys of the application; `None` for none. It is a
    /// text of the document's footer ([`FOOTNOTE_ID`]), which stays in
    /// place while the body scrolls; it changes nothing of the intents,
    /// which keep the application's screen and revision. A document whose
    /// IDs clash with it is shown without it.
    ///
    /// # Errors
    ///
    /// [`UnsupportedText`] for a control character (a line break included)
    /// or a bidirectional formatting character; the footnote is unchanged.
    pub fn set_footnote(&mut self, text: Option<&str>) -> Result<(), UnsupportedText> {
        if text.is_some_and(|text| !is_public_text(text)) {
            return Err(UnsupportedText);
        }
        self.footnote = text.filter(|text| !text.is_empty()).map(str::to_owned);
        Ok(())
    }

    /// The clipboard [`Self::copy_text`] writes to, and Control+V in a
    /// text entry reads from: [`run`](crate::run) sets the system's
    /// (feature `clipboard`); `None` for none.
    pub fn set_clipboard(&mut self, clipboard: Option<Box<dyn Clipboard>>) {
        self.clipboard = clipboard;
    }

    /// Copy `text` to the clipboard, as the person asked (a path, an ID).
    /// Public text only (MUI-018): never a secret or on-screen-only
    /// content, which would stay in the clipboard. Only on the person's
    /// request, never on a timer.
    ///
    /// # Errors
    ///
    /// [`CopyError::Text`] for a control or bidirectional formatting
    /// character, [`CopyError::Unavailable`] without a clipboard,
    /// [`CopyError::Failed`] when the platform refused it. Nothing is
    /// copied then.
    pub fn copy_text(&mut self, text: &str) -> Result<(), CopyError> {
        if !is_public_text(text) {
            return Err(CopyError::Text);
        }
        let clipboard = self.clipboard.as_mut().ok_or(CopyError::Unavailable)?;
        clipboard.set_text(text).map_err(|_| CopyError::Failed)
    }

    /// What the renderer does with a character none of its embedded fonts
    /// can draw (CJK, emoji, ...): draw one U+FFFD for the whole grapheme
    /// cluster ([`MissingGlyphs::Replace`]), or refuse the whole frame
    /// ([`MissingGlyphs::Refuse`]), for a host that must not show two
    /// different names alike, such as on a destructive confirmation. The
    /// refusal names the cluster's script and its offset in the field,
    /// never the text. Right-to-left text is drawn and control characters
    /// are drawn as visible escapes either way. Kept for every canvas; the
    /// next frame uses it. [`Self::new`] sets the first choice.
    pub fn set_missing_glyphs(&mut self, missing: MissingGlyphs) {
        if missing != self.missing_glyphs {
            self.missing_glyphs = missing;
            if let Some(renderer) = &mut self.renderer {
                renderer.set_missing_glyphs(missing);
            }
            self.redraw = true;
        }
    }

    /// What the renderer does with a character the font cannot draw.
    #[must_use]
    pub fn missing_glyphs(&self) -> MissingGlyphs {
        self.missing_glyphs
    }

    /// Keep, for up to `areas` drawing areas ([`MAX_STROKE_CACHE_AREAS`]
    /// at most, a larger number is that), the pixels of the strokes already
    /// drawn (MUI-055), so that a frame whose earlier strokes are unchanged
    /// paints only the last one, the stroke being drawn, instead of every
    /// stroke again. 0, the default, keeps none. For an application that
    /// shows a new document on each pen event ([`crate::Application::pen`]),
    /// its strokes growing; [`crate::WindowOptions::stroke_cache`] sets it
    /// for the window from the start.
    ///
    /// Off or on, every frame is byte-identical to a full repaint: the
    /// renderer uses an area's kept pixels only when the area and every
    /// earlier stroke are those it painted them with, and compares strokes
    /// by a keyed fingerprint, never keeping them. Each area kept takes 4
    /// bytes per visible pixel, all together at most as much as the
    /// canvas. Nothing private is ever kept: this surface draws no private
    /// view. Kept for every canvas: a new size, scale, theme or product
    /// makes a new renderer, with the same setting and nothing kept yet.
    pub fn set_stroke_cache(&mut self, areas: usize) {
        let areas = areas.min(MAX_STROKE_CACHE_AREAS);
        if areas != self.stroke_cache {
            self.stroke_cache = areas;
            if let Some(renderer) = &mut self.renderer {
                renderer.set_stroke_cache(areas);
            }
        }
    }

    /// The drawing areas whose strokes are kept ([`Self::set_stroke_cache`]).
    #[must_use]
    pub fn stroke_cache(&self) -> usize {
        self.stroke_cache
    }

    /// How often the frames of the current canvas started drawing areas
    /// from their kept pixels, and how often they painted them whole
    /// ([`Self::set_stroke_cache`]): a diagnostic for an application
    /// checking its wiring. Counted from zero for each new canvas; `None`
    /// before the window has one.
    #[must_use]
    pub fn stroke_cache_stats(&self) -> Option<StrokeCacheStats> {
        self.renderer
            .as_ref()
            .map(GraphicalRenderer::stroke_cache_stats)
    }

    /// The canvas, XRGB8888, row-major: the last frame drawn. For headless
    /// tests and goldens.
    #[must_use]
    pub fn pixels(&self) -> Option<&[u32]> {
        self.renderer.as_ref().map(GraphicalRenderer::pixels)
    }

    /// Show `document`, a public screen: drawn at the next
    /// [`Self::draw`]. A new screen starts on the document's initial focus
    /// when it names one ([`Document::with_initial_focus`], MUI-075), else
    /// with the first enabled choice focused, and opens at the top, its
    /// focus scrolled into view only once a key moves it or acts on it
    /// (KG-01). The tree of its first frame has its focus on that zone's
    /// node, the focused row within a tree or table, which the window
    /// gives AccessKit as its focus, with no live region (IF-27); nothing
    /// acts on arrival (IF-19). The mark applies to a new screen only: a
    /// new revision of the same
    /// screen keeps the focus by ID. When a revision makes the focused
    /// choice unavailable or removes it, the focus goes to the first
    /// enabled choice, which the person never chose: the first Enter or OK
    /// only shows it, and the next one acts (KG-08d).
    ///
    /// # Errors
    ///
    /// [`ShowError::OnScreenOnly`] for a document with a slot; nothing
    /// changes.
    pub fn show(&mut self, document: Document) -> Result<(), ShowError> {
        if has_slot(&document) {
            return Err(ShowError::OnScreenOnly);
        }
        let document = self.with_footnote(document);
        self.new_screen(&document);
        match &mut self.gate {
            Some(gate) => gate.replace_document(document),
            None => self.gate = Some(ControllerGate::new(document).map_err(from_gate)?),
        }
        self.after_show();
        Ok(())
    }

    /// [`Self::show`] with the host's focused choice: `Some(id)` focuses
    /// that enabled choice, even on a document with an initial focus
    /// (IF-13). `None` focuses no choice on a document without the mark;
    /// on another screen marked with an initial focus, it is no choice
    /// from the host, and the screen starts on the mark (IF-14). On a new
    /// revision of the screen already shown, `None` still clears the
    /// focused choice, whether the document is marked or not: the mark
    /// applies to a new screen only (IF-12), so a revision of a question
    /// marked on Back, given `None`, leaves no choice focused, AccessKit's
    /// focus on the window, Enter acting on nothing and Down going to the
    /// first choice. A host that keeps the person's choice across
    /// revisions calls [`Self::show`], or gives its focused choice, never
    /// `None` every time.
    ///
    /// On the screen already shown, a focus on another choice than the one
    /// before is taken as one the person did not move to
    /// ([`FocusCause::Revision`], the safe default): the first Enter or OK
    /// only shows it, and the next one, once a frame shows it, acts
    /// (KG-08d). A host that moved its focus for the person's key says so
    /// with [`Self::show_focused_by`].
    ///
    /// # Errors
    ///
    /// [`ShowError::OnScreenOnly`] as [`Self::show`];
    /// [`ShowError::UnknownChoice`] when `focus` is not an enabled choice:
    /// nothing is drawn until a document is accepted.
    pub fn show_focused(
        &mut self,
        document: Document,
        focus: Option<&str>,
    ) -> Result<(), ShowError> {
        self.show_focused_by(document, focus, FocusCause::Revision)
    }

    /// [`Self::show_focused`], with why the host's focus changed on the
    /// screen already shown: [`FocusCause::Person`] when the host moved its
    /// selection because of the person's key in this turn (an
    /// [`Input::Key`] it handles itself, say), which Enter and OK then act
    /// on once a frame shows it; [`FocusCause::Revision`] for anything
    /// else, such as a new revision that made the selected choice
    /// unavailable, which Enter or OK first only shows (KG-08d). On another
    /// screen nothing moved, and the cause changes nothing. `None` is as
    /// in [`Self::show_focused`]: on a revision of the screen shown, it
    /// clears the focused choice, marked or not.
    ///
    /// # Errors
    ///
    /// As [`Self::show_focused`].
    pub fn show_focused_by(
        &mut self,
        document: Document,
        focus: Option<&str>,
        cause: FocusCause,
    ) -> Result<(), ShowError> {
        if has_slot(&document) {
            return Err(ShowError::OnScreenOnly);
        }
        let document = self.with_footnote(document);
        self.new_screen(&document);
        let result = match &mut self.gate {
            Some(gate) => gate.replace_document_focused_by(document, focus, cause),
            None => ControllerGate::new_focused(document, focus).map(|gate| {
                self.gate = Some(gate);
            }),
        };
        self.after_show();
        result.map_err(from_gate)
    }

    /// The document shown, as the gate holds it.
    #[must_use]
    pub fn document(&self) -> Option<&Document> {
        self.gate.as_ref().map(ControllerGate::document)
    }

    /// The focused row or selected tile, while a tree, table or tiles has
    /// the focus: its widget and item IDs.
    #[must_use]
    pub fn focused_item(&self) -> Option<(&str, &str)> {
        self.gate.as_ref().and_then(ControllerGate::focused_item)
    }

    /// The kind of tree, table or tiles that has the focus, if one has.
    #[must_use]
    pub fn focused_collection(&self) -> Option<Collection> {
        let (widget, _) = self.focused_item()?;
        collection_kind(self.document()?, widget)
    }

    /// The focused choice of the state keys act on.
    #[must_use]
    pub fn focused_choice(&self) -> Option<&str> {
        self.gate.as_ref().and_then(ControllerGate::focused_choice)
    }

    /// Whether an action would be accepted now: a frame is presented and
    /// no key moved the focus since. Enter or OK on the list's cursor may
    /// still only show it first ([`Self::can_act_on_choice`]).
    #[must_use]
    pub fn can_act(&self) -> bool {
        self.gate.as_ref().is_some_and(ControllerGate::can_act)
    }

    /// [`Self::can_act`], and the frame on screen drew the list's cursor
    /// whole in view, where no revision moved it by itself since the
    /// person last looked at it (KG-08a, KG-08d). Enter and OK through
    /// [`Self::key`] and [`Self::button`] already follow this rule; an
    /// application that acts on the focused choice itself, on a key of its
    /// own ([`Input::Key`]), asks this first, and while it is false acts on
    /// nothing and calls [`Self::reveal_focused_choice`] instead (KG-08c).
    #[must_use]
    pub fn can_act_on_choice(&self) -> bool {
        self.gate
            .as_ref()
            .is_some_and(|gate| gate.can_act_on_choice())
    }

    /// Show the list's cursor without acting on it (KG-08c): the next frame
    /// scrolls it whole into view and acknowledges a cursor a revision
    /// moved, as a first Enter would. Returns whether anything changed:
    /// `false` when no frame is on screen, a key was taken since, or the
    /// cursor is already seen. Once the frame showing it is presented,
    /// [`Self::can_act_on_choice`] is true and the application's next key
    /// may act.
    pub fn reveal_focused_choice(&mut self) -> bool {
        let revealed = self
            .gate
            .as_mut()
            .is_some_and(|gate| gate.reveal_focused_choice());
        if revealed {
            self.queued = None;
            self.clicks.reset();
            self.redraw = true;
            self.refresh_entry();
        }
        revealed
    }

    /// How the frame on screen used the height, once one is presented.
    #[must_use]
    pub fn fit(&self) -> Option<Fit> {
        let gate = self.gate.as_ref()?;
        if !gate.is_on_screen() {
            return None;
        }
        gate.page().map(|page| {
            if page.max_offset == 0 {
                Fit::Whole
            } else {
                Fit::Scroll
            }
        })
    }

    /// Whether something changed since the last draw: draw and present.
    #[must_use]
    pub fn needs_redraw(&self) -> bool {
        self.redraw
    }

    /// Ask for a draw at the next opportunity.
    pub fn request_redraw(&mut self) {
        self.redraw = true;
    }

    /// The window lost or gained focus, or what is on screen is otherwise
    /// unknown: keys and clicks close until a frame is presented.
    pub fn invalidate(&mut self) {
        if let Some(gate) = &mut self.gate {
            gate.invalidate();
        }
        self.pending = None;
        self.queued = None;
        self.shown_focus = None;
        self.clicks.reset();
        self.keys.reset();
        self.wheel.reset();
        self.redraw = true;
    }

    /// Draw the document into the canvas with `labels`. The frame is
    /// pending until [`Self::present`].
    ///
    /// # Errors
    ///
    /// See [`DrawError`]. On a refusal the window shows its background at
    /// the next present, never part of a frame or an older screen.
    pub fn draw(&mut self, labels: &Labels<'_>) -> Result<(), DrawError> {
        self.redraw = false;
        let Some(gate) = &mut self.gate else {
            self.blank = true;
            return Err(DrawError::NoDocument);
        };
        let Some(renderer) = &mut self.renderer else {
            return Err(DrawError::NoCanvas);
        };
        match renderer.draw(gate, labels) {
            Ok(token) => {
                let targets = renderer.targets().clone();
                let instruments = Instruments::new(gate.document(), targets.instrument_fallbacks());
                let commands = Commands::new(gate.document(), labels, self.platform);
                self.pending = Some((
                    token,
                    targets,
                    renderer.accessibility().clone(),
                    instruments,
                    Locale::of(gate.document()),
                    commands,
                ));
                self.blank = false;
                Ok(())
            }
            Err(error) => {
                self.pending = None;
                self.blank = true;
                Err(DrawError::Refused(error))
            }
        }
    }

    /// Present the canvas on `target`: the frame drawn last, or the
    /// background after a refusal. Only once the target returned `Ok` is a
    /// pending frame acknowledged to the gate and are its pointer targets
    /// the ones clicks are tested against.
    ///
    /// # Errors
    ///
    /// See [`PresentError`].
    pub fn present(&mut self, target: &mut impl PresentTarget) -> Result<Presented, PresentError> {
        let Some(renderer) = &mut self.renderer else {
            return Err(PresentError::NoCanvas);
        };
        let (width, height) = renderer.size();
        let whole = PixelRect {
            x: 0,
            y: 0,
            width,
            height,
        };
        let mut changes = Vec::new();
        renderer.damage_into(0, &mut changes);
        let result = if self.blank {
            // The background, whole; the buffers no longer hold the canvas.
            self.history.reset();
            renderer.repaint_all();
            let background = renderer.scheme().background.value();
            target.present(width, height, &mut |_, buffer| {
                buffer.fill(background);
                vec![whole]
            })
        } else {
            self.history.push(changes);
            let history = &self.history;
            let pixels = renderer.pixels();
            target.present(width, height, &mut |age, buffer| {
                let rects = history.for_age(age, whole);
                copy_rects(pixels, buffer, width, &rects);
                rects
            })
        };
        if result.is_err() {
            // What is on screen is unknown.
            self.history.reset();
            renderer.repaint_all();
            self.shown = None;
            self.access = None;
            self.instruments = None;
            self.locale = None;
            self.commands = None;
            self.invalidate();
            return Err(PresentError::Platform);
        }
        if self.blank {
            self.shown = None;
            self.access = None;
            self.instruments = None;
            self.locale = None;
            self.commands = None;
            self.queued = None;
            self.shown_focus = None;
            return Ok(Presented::Background);
        }
        let Some((token, targets, access, instruments, locale, commands)) = self.pending.take()
        else {
            return Ok(Presented::Again);
        };
        // The frame is on screen: clicks are tested against what it drew,
        // assistive technology reads what it drew.
        self.shown = Some(targets);
        self.access = Some(access);
        self.instruments = Some(instruments);
        self.locale = Some(locale);
        self.commands = Some(commands);
        let Some(gate) = &mut self.gate else {
            return Ok(Presented::Again);
        };
        match gate.presented(token) {
            Ok(()) => {
                // The gate's controller is now the one this frame drew.
                self.refresh_entry();
                self.shown_focus = Some(self.focus_mark());
                Ok(Presented::Frame)
            }
            Err(error) => {
                self.redraw = true;
                Err(PresentError::Gate(error))
            }
        }
    }

    /// The accessibility tree of the frame on screen, once one is
    /// presented: what assistive technology is given
    /// ([`crate::access::AccessBridge`]). `None` while the background is
    /// shown.
    #[must_use]
    pub fn accessibility(&self) -> Option<&AccessTree> {
        self.access.as_ref()
    }

    /// The instruments (MUI-056) of the document the frame on screen was
    /// drawn from, and which of them were drawn as their text equivalent,
    /// published with [`Self::accessibility`] and dropped with it: what
    /// [`crate::access::AccessBridge::update_with`] says of them.
    #[must_use]
    pub fn instruments(&self) -> Option<&Instruments> {
        self.instruments.as_ref()
    }

    /// The language and base direction (MUI-057) of the document the frame
    /// on screen was drawn from, published with [`Self::accessibility`]
    /// and dropped with it: what
    /// [`crate::access::AccessBridge::update_with_locale`] sets on the
    /// nodes.
    #[must_use]
    pub fn locale(&self) -> Option<&Locale> {
        self.locale.as_ref()
    }

    /// An action of assistive technology on the node `key` of the tree on
    /// screen ([`Self::accessibility`]), as the keys and clicks the person
    /// could give, through the same gate (MUI-022, MUI-052): nothing acts
    /// on a frame not presented.
    ///
    /// Focus and scroll into view point at the node, as a pointer press
    /// does. Click presses the node when the frame on screen shows it
    /// focused, as Enter does; otherwise it points at it first and presses
    /// once a presented frame shows it focused ([`Self::run_queued`]).
    /// Expand and collapse go through the row's expander the same way, and
    /// only when the row is not already in that state.
    ///
    /// On a text entry (MUI-048 §5), setting the caret is a press at that
    /// place ([`Input::Entry`] with `Caret(To(n))`, bound to the revision
    /// shown), and an insert is typing that text: at once when the entry
    /// has the focus, else once a presented frame shows it focused, as a
    /// click. Its value is never set whole: the host owns it.
    ///
    /// On a splitter between layout regions (MUI-070 LR-30), setting the
    /// value gives its region that width in logical pixels, clamped to its
    /// bounds, and increment and decrement widen and narrow it by one
    /// step: each gives [`Input::Split`] at once, without moving the
    /// focus. Anything else, a node without a target, or one not in the
    /// tree on screen, is [`Input::Ignored`].
    ///
    /// While a paste into a text area is under way (MUI-059 TA-13), an
    /// insert waits behind its inserts, as typed text does, and every
    /// other action does nothing: it names a place in the frame on screen,
    /// which the rest of the paste moves, and would send the rest
    /// elsewhere.
    pub fn access_action(&mut self, key: &str, action: AccessAction) -> Input {
        if self.keys_wait() {
            return match action {
                AccessAction::Insert(_) => self.wait(Waiting::Access(key.to_owned(), action)),
                _ => Input::Ignored,
            };
        }
        self.access_action_now(key, action)
    }

    /// [`Self::access_action`], now.
    fn access_action_now(&mut self, key: &str, action: AccessAction) -> Input {
        self.queued = None;
        self.clicks.reset();
        let Some(node) = self.access.as_ref().and_then(|tree| tree.get(key)) else {
            return Input::Ignored;
        };
        let Some(target) = node.target else {
            return Input::Ignored;
        };
        let focused = node.focused;
        let press = match &action {
            AccessAction::Focus | AccessAction::ScrollIntoView => {
                return if node.actions.focus {
                    self.handle(RasterKey::Point(target))
                } else {
                    Input::Ignored
                };
            }
            AccessAction::Click if node.actions.click && !node.disabled => target,
            AccessAction::Expand | AccessAction::Collapse => {
                let wanted = action == AccessAction::Expand;
                match (node.actions.toggle, node.expanded, target) {
                    (true, Some(expanded), Target::Item { collection, index })
                        if expanded != wanted =>
                    {
                        Target::Expander { collection, index }
                    }
                    _ => return Input::Ignored,
                }
            }
            AccessAction::Click => return Input::Ignored,
            AccessAction::ShowContextMenu => {
                // The Menu key on that row (MUI-068 MK-23, CM-03).
                let menu = self.commands.as_ref().is_some_and(|c| c.has_menu(key));
                let row = matches!(target, Target::Item { .. });
                if !menu || !row || !node.actions.focus {
                    return Input::Ignored;
                }
                if focused {
                    return self.handle(RasterKey::Menu);
                }
                let input = self.handle(RasterKey::Point(target));
                if !matches!(input, Input::Refused(_) | Input::Ignored) {
                    let show = AccessAction::ShowContextMenu;
                    self.queued = Some((key.to_owned(), show));
                }
                return input;
            }
            AccessAction::SetValue(pixels) => {
                // A splitter's width (MUI-070 LR-30): its intent at once.
                return match target {
                    Target::Splitter(region) if node.actions.adjust => {
                        let pixels = *pixels;
                        self.handle(RasterKey::Split(SplitMove::Set { region, pixels }))
                    }
                    _ => Input::Ignored,
                };
            }
            AccessAction::Increment | AccessAction::Decrement => {
                let larger = action == AccessAction::Increment;
                return match target {
                    Target::Splitter(region) if node.actions.adjust => {
                        self.handle(RasterKey::Split(SplitMove::Step { region, larger }))
                    }
                    _ => Input::Ignored,
                };
            }
            AccessAction::SetCaret(caret) => {
                return match target {
                    Target::Entry { entry, .. } if node.actions.focus => {
                        let caret = *caret;
                        self.handle(RasterKey::Point(Target::Entry { entry, caret }))
                    }
                    _ => Input::Ignored,
                };
            }
            AccessAction::Insert(text) => {
                let editable = matches!(target, Target::Entry { .. }) && node.actions.focus;
                if !editable || text.is_empty() {
                    return Input::Ignored;
                }
                // Into the entry keys act on only: never another one.
                let widget = key.strip_prefix("widget:");
                if widget.is_some() && widget == self.entry.as_deref() {
                    let insert = TextEdit::Insert(text.clone());
                    return self.handle(RasterKey::Edit(insert));
                }
                let input = self.handle(RasterKey::Point(target));
                if !matches!(input, Input::Refused(_) | Input::Ignored) {
                    let insert = AccessAction::Insert(text.clone());
                    self.queued = Some((key.to_owned(), insert));
                }
                return input;
            }
        };
        if focused {
            return self.handle(RasterKey::Press(press));
        }
        let input = self.handle(RasterKey::Point(target));
        if !matches!(input, Input::Refused(_) | Input::Ignored) {
            self.queued = Some((key.to_owned(), action));
        }
        input
    }

    /// The action of assistive technology waiting for a frame that shows
    /// its node focused ([`Self::access_action`]): call after each present
    /// that gave [`Presented::Frame`]. It acts if the frame on screen shows
    /// that node focused, and is dropped otherwise. A key, a click or
    /// another screen drops it too.
    pub fn run_queued(&mut self) -> Input {
        let Some((key, action)) = self.queued.take() else {
            return Input::Ignored;
        };
        let focused = self
            .access
            .as_ref()
            .and_then(|tree| tree.get(&key))
            .is_some_and(|node| node.focused);
        if !focused {
            return Input::Ignored;
        }
        self.access_action_now(&key, action)
    }

    /// The pointer targets of the frame on screen.
    #[must_use]
    pub fn shown_targets(&self) -> Option<&Targets> {
        self.shown.as_ref()
    }

    /// The target of the frame on screen under the pointer.
    #[must_use]
    pub fn pointed(&self) -> Option<Target> {
        let (x, y) = self.pointer?;
        self.shown.as_ref()?.hit(x, y)
    }

    /// The row or tile under the pointer, as the frame on screen drew it:
    /// its widget and item IDs.
    #[must_use]
    pub fn pointed_item(&self) -> Option<(&str, &str)> {
        let target = self.pointed()?;
        self.shown.as_ref()?.item(target)
    }

    /// A key event of the window. Releases, synthetic keys, keys during
    /// composition and repeats of keys that are not navigation keys are
    /// ignored (MUI-022). A key the gate refuses because the frame of the
    /// state keys act on is not on screen yet (the application's answer
    /// to the key before, not presented) gives [`Input::Ignored`] and
    /// waits: [`Self::release_held`] gives it after that frame, and every
    /// key typed meanwhile after it, in order. The interrupt keys never
    /// wait, and a press does nothing while keys wait.
    ///
    /// While a text entry has the focus ([`Self::focused_entry`], MUI-048
    /// §4), the text the key typed ([`KeyEvent::text`], any script) is
    /// inserted, Backspace and Delete delete, Left, Right, Home and End
    /// move the caret by grapheme cluster, and Control+V pastes the
    /// clipboard's text: each gives [`Input::Entry`], and repeats while
    /// held. A letter there is never [`Input::Key`]. Enter answers only a
    /// screen marked `with_ok()`, as OK does, and otherwise selects nothing
    /// (MUI-052); Escape is Back, Tab and Shift+Tab move the focus, and
    /// Control+Q interrupts, as elsewhere. Primary+C (Control+C on a PC,
    /// Cmd+C on macOS) copies the whole value as plain text, once per
    /// press, whether or not the screen declares Copy, and gives no
    /// intent: never Interrupt there (SC-06a (draft)); on macOS Control+C
    /// still interrupts. In a document holding a `SecretEntry` anywhere,
    /// Primary+C copies no field and Control+C stays Interrupt, even in a
    /// public entry or a text area (MK-06). A masked field takes no key,
    /// and Control+C there is Interrupt as on any screen. Primary+Home and
    /// Primary+End move the caret to the start and end of the value, as
    /// Home and End do there. Primary+Enter (Control+Enter, Cmd+Enter on
    /// macOS) does what Enter does on a screen marked `with_ok()` that
    /// holds no masked field, and nothing elsewhere (TA-23a, MK-06).
    ///
    /// While a text area has the focus (MUI-059 stage 1, [`Self::focused_area`]),
    /// the text typed is inserted and Enter inserts a line break (LF);
    /// Backspace, Delete, Left and Right edit as in an entry; Up, Down, Page
    /// Up, Page Down, Home and End (the ends of the visual row) are the
    /// renderer's, which sends the caret's new place computed from the
    /// frame on screen, held behind edits in flight (TA-21); Primary+Home
    /// and Primary+End go to the start and end of the value. Primary+V
    /// pastes the clipboard's plain text through `paste_keys` (TA-11,
    /// TA-13, TA-30): line breaks made LF, each TAB one space, other
    /// controls removed, cut at grapheme clusters into inserts of at most
    /// `MAX_AREA_INSERT_BYTES`, the first given at once and each other
    /// after a presented frame ([`Self::release_held`]): the raster counts
    /// one revision seen per edit, and the gate takes no key between a
    /// revision shown and its frame presented. What is typed meanwhile,
    /// keys, a held Primary+V's auto-repeat and an input method's text
    /// alike, waits behind the rest and is given after it, in order,
    /// unless the host moves the focus or the screen meanwhile, which
    /// drops it all ([`Self::release_held`]); the interrupt keys never
    /// wait, and a press does nothing ([`Self::button`]). Primary+C copies the whole value of the frame
    /// on screen as plain text (TA-31: there is no selection yet), never
    /// Interrupt there, even on a PC; Control+Q stays Interrupt.
    /// Primary+Enter is the renderer's `RasterKey::PrimaryEnter`, the
    /// screen's OK on a screen marked `with_ok()` that holds no masked
    /// field (TA-23, MK-06), and nothing elsewhere: never a line break. Tab and Shift+Tab leave the area, Escape is Back. Shift
    /// with a caret key, Primary+A, Primary+X, Primary+Z and Primary+Y give
    /// nothing until selections and undo come (TA-60).
    ///
    /// While a tree, table or tiles has the focus, it also takes the keys
    /// it uses, as in the text console: Left and Right in a tree, a table
    /// or tiles; `s` and `S` in a table (sort, and reverse); Backspace on
    /// tiles (zoom out). Elsewhere these keys are [`Input::Key`].
    ///
    /// A key that names a command the screen binds (MUI-068 MK-16,
    /// [`KeyEvent::command`]) gives that command's checked intent, or
    /// nothing, and never [`Input::Key`]: an action's shortcut selects its
    /// choice ([`Input::Select`]); an item command's, or Copy's, Cut's,
    /// Paste's or Undo's key, gives [`Input::Command`]; Back's and
    /// Forward's give [`Input::Intent`]. Shift+F10 and the Menu key open
    /// the focused row's menu; while it is open, a key it does not take
    /// does nothing (CM-17). Control+Q, and outside a text entry or area
    /// Control+C on a screen that does not declare Copy, stay
    /// [`Input::Interrupt`], checked first; on
    /// a screen that declares Copy, Control+C is Copy, and nothing where
    /// Copy does not apply (SC-06). The renderer routes a command key
    /// with the core's `route_shortcut`, under the text console's rules
    /// (see the `commands` module): only on the frame presented and the
    /// focus drawn; a key held down acts once, since no auto-repeat names
    /// a command (IA-15), and a second press gives nothing until the next
    /// revision (MK-12a); held while edits are in flight. Which keys the
    /// screen binds is the core's rule (`ShortcutBindings`, MK-16a): the
    /// screen's, not only the focused widget's, and in a text entry only
    /// an action's key with Primary, Alt or a function key alone (MK-17),
    /// every other key, an item command's with Control or Alt included,
    /// falling to the entry. A command key the renderer refuses gives
    /// [`Input::Ignored`] and a redraw.
    pub fn key(&mut self, event: KeyEvent) -> Input {
        // What the filter takes, typed while a paste is under way or while
        // keys wait, waits behind them (TA-13); the interrupt keys never
        // wait.
        let taken = event.pressed && !event.synthetic && !self.keys.composing();
        let copies = self.area && self.keys.accept_area_edit(&event).is_some();
        let interrupt = event.key == Some(Key::Interrupt) && (!copies || self.masked_copy(&event));
        if taken && !interrupt && self.keys_wait() {
            return self.wait(Waiting::Key(event));
        }
        let input = self.key_now(event.clone());
        if taken && input == Input::Refused(GateError::NotOnScreen) {
            // A key that may act, pressed while the focus is not where the
            // frame on screen shows it (a Down not presented yet, say), is
            // for a focus the person has not seen: refused, as the gate
            // refuses an action on a focus moved since the frame (MUI-052).
            let unseen = self.shown_focus.as_ref() != Some(&self.focus_mark());
            if unseen && self.may_act(&event) {
                return input;
            }
            // Typed before the frame of the state keys act on is on screen
            // (the host's answer to the key before, say): it waits for that
            // frame, instead of being lost. The gate changed nothing.
            return self.wait(Waiting::Key(event));
        }
        input
    }

    /// Whether `event` is Primary+C in a document holding a `SecretEntry`
    /// anywhere: no copy of a field then, not even of a public one, and
    /// Control+C keeps its meaning, Interrupt (MK-06, SC-06a (draft)), as
    /// Primary+Enter gives nothing there.
    fn masked_copy(&self, event: &KeyEvent) -> bool {
        primary_c(event).is_some() && self.document().is_some_and(Document::has_secret_entry)
    }

    /// [`Self::key`], now.
    fn key_now(&mut self, event: KeyEvent) -> Input {
        let masked_copy = self.masked_copy(&event);
        if self.area && !masked_copy {
            if let Some(edit) = self.keys.accept_area_edit(&event) {
                self.queued = None;
                self.clicks.reset();
                return match edit {
                    EntryKey::Edit(edit) => self.handle(RasterKey::Edit(edit)),
                    EntryKey::Paste => self.paste_area(),
                    EntryKey::Copy => self.copy_field(),
                    EntryKey::Nothing => Input::Ignored,
                };
            }
        }
        // Outside a text area, Shift with a caret key is the key alone.
        let event = event.unshifted();
        let edit = if self.entry.is_some() && !self.area && !masked_copy {
            self.keys.accept_edit(&event)
        } else {
            None
        };
        if let Some(edit) = edit {
            self.queued = None;
            self.clicks.reset();
            return match edit {
                EntryKey::Edit(edit) => self.handle(RasterKey::Edit(edit)),
                EntryKey::Paste => self.paste(),
                EntryKey::Copy => self.copy_field(),
                EntryKey::Nothing => Input::Ignored,
            };
        }
        // Control+Q, and Control+C but where it is Copy, are Interrupt,
        // checked first (MK-16, SC-06).
        let interrupt = event.key == Some(Key::Interrupt);
        if let Some(command) = self.keys.accept_command(&event) {
            if !interrupt || self.copies(command) {
                if let Some(input) = self.command_key(command) {
                    return input;
                }
                // Control+C where it is Copy but the screen binds it to
                // nothing, as in a text entry, whose own copy it is
                // (SC-09), is still never Interrupt (SC-06).
                if interrupt {
                    return Input::Ignored;
                }
            }
        }
        let Some(key) = self.keys.accept(&event) else {
            return Input::Ignored;
        };
        self.queued = None;
        self.clicks.reset();
        match key {
            Key::PrimaryEnter => return self.primary_enter(),
            // A field's keys only (TA-21), and nothing elsewhere.
            Key::PrimaryHome | Key::PrimaryEnd => return Input::Ignored,
            _ => {}
        }
        let raster = key.raster().or_else(|| self.collection_key(key));
        match raster.or_else(|| self.splitter_key(key)) {
            Some(raster) => self.handle(raster),
            // Every key is the open menu's (CM-17).
            None if self.menu => Input::Ignored,
            None => Input::Key(key),
        }
    }

    /// The controller's key for a key the focused tree, table or tiles
    /// uses, beyond those of every screen.
    fn collection_key(&self, key: Key) -> Option<RasterKey> {
        let collection = self.focused_collection()?;
        match (key, collection) {
            (Key::Left, _) => Some(RasterKey::Left),
            (Key::Right, _) => Some(RasterKey::Right),
            (Key::Back, Collection::Tiles) => Some(RasterKey::ZoomOut),
            (Key::Letter('s'), Collection::Table) => Some(RasterKey::SortNext),
            (Key::Letter('S'), Collection::Table) => Some(RasterKey::SortReverse),
            _ => None,
        }
    }

    /// The controller's key for Left and Right while a splitter has the
    /// focus (MUI-070 LR-30): they move it.
    fn splitter_key(&self, key: Key) -> Option<RasterKey> {
        match key {
            Key::Left if self.splitter => Some(RasterKey::Left),
            Key::Right if self.splitter => Some(RasterKey::Right),
            _ => None,
        }
    }

    /// The input method's state: `true` while it composes. Keys are
    /// ignored meanwhile.
    pub fn set_composing(&mut self, composing: bool) {
        self.keys.set_composing(composing);
    }

    /// Text an input method committed (`winit`'s `Ime::Commit`, MUI-048
    /// §4): one insert into the focused text entry, through the gate, as
    /// [`Input::Entry`]. What it composed before is never an edit: only
    /// committed text is. [`Input::Ignored`] without a focused entry: the
    /// window allows an input method only while one has the focus, and
    /// committed text is never the application's. While a paste into a
    /// text area is under way, it waits behind the paste's inserts, as a
    /// key does (TA-13).
    pub fn commit(&mut self, text: &str) -> Input {
        self.keys.set_composing(false);
        if self.entry.is_none() || text.is_empty() {
            return Input::Ignored;
        }
        if self.keys_wait() {
            return self.wait(Waiting::Commit(text.to_owned()));
        }
        match self.commit_now(text) {
            // Before the frame of the state keys act on: it waits, as a key.
            Input::Refused(GateError::NotOnScreen) => self.wait(Waiting::Commit(text.to_owned())),
            input => input,
        }
    }

    /// [`Self::commit`], now.
    fn commit_now(&mut self, text: &str) -> Input {
        if self.entry.is_none() || text.is_empty() {
            return Input::Ignored;
        }
        self.queued = None;
        self.clicks.reset();
        self.handle(RasterKey::Edit(TextEdit::Insert(text.to_owned())))
    }

    /// The widget ID of the focused text entry (MUI-048), in the state
    /// keys act on, or `None`. While it names one, [`Self::key`] turns the
    /// text typed and the edit keys into edits of it, [`Self::commit`]
    /// takes an input method's text, and the window allows an input
    /// method (`Window::set_ime_allowed`); otherwise keys mean what they
    /// mean on any screen.
    #[must_use]
    pub fn focused_entry(&self) -> Option<&str> {
        self.entry.as_deref()
    }

    /// Whether the focused text entry ([`Self::focused_entry`]) is a text
    /// area (MUI-059): Enter inserts a line break there, and Primary+Enter
    /// is the screen's OK on a screen marked `with_ok()`.
    #[must_use]
    pub fn focused_area(&self) -> bool {
        self.area
    }

    /// The caret of the focused text entry or text area in the frame on
    /// screen, in physical pixels of the window: where the window puts an
    /// input method's candidates (`Window::set_ime_cursor_area`, MUI-048
    /// §5, MUI-059 TA-53). It is the bar the renderer drew
    /// (`RasterPage::caret`), clipped to the field's box and its
    /// scrolling area, so it agrees with the screen on a row that mixes
    /// directions. `None` without a focused entry, and when the frame on
    /// screen draws no caret for it: scrolled out of view, or an entry
    /// drawn as text in a narrow column.
    #[must_use]
    pub fn focused_entry_rect(&self) -> Option<PixelRect> {
        self.entry.as_ref()?;
        self.gate.as_ref()?.page()?.caret
    }

    /// The key held while edits were in flight (MUI-048 §4: Enter, or a
    /// press or Backspace that would act), once the host has answered
    /// every edit with a new revision: it acts now, on the value the
    /// person sees. Call after EVERY present that gave
    /// [`Presented::Frame`], before the next key, as [`Self::run_queued`],
    /// whether a key is held or not; [`run`](crate::run) does.
    /// [`Input::Ignored`] when nothing is to be given, or while an edit is
    /// still unanswered. A key typed before it is released drops it. A
    /// shortcut, a standard command's key or the mouse's Back or Forward
    /// button held meanwhile (MUI-068 MK-03) is held and given the same
    /// way, by the renderer, under the guards of a shortcut (see
    /// [`Self::key`]); only the latest is kept.
    ///
    /// Without a held key, it gives the select of the row a person's
    /// `need` asked for (Page Down, End or Down past the rows a tree or
    /// table holds), as [`Input::Intent`] with `ItemAction::Select`, once
    /// the revision answering it holds that row and a frame of it has
    /// shown the row focused (MUI-026, MUI-027): nothing else tells the
    /// application where the focus went. Once only.
    ///
    /// `manyui-raster` asks a host to send `RasterKey::ReleaseHeld` after
    /// every presented revision. Through the gate, a key that gives
    /// nothing still marks the state moved, and Enter would wait for one
    /// more frame; so the surface sends it whenever it would give
    /// something, as read on a copy of the gate's controller after every
    /// change, and otherwise gives [`Input::Ignored`] and leaves the gate
    /// as it was.
    ///
    /// In a text area (MUI-059), it otherwise gives the next insert of a
    /// paste cut into several (TA-13), one per call, while that area keeps
    /// the focus on that screen. Then, one at a time, what waits
    /// ([`Self::key`], [`Self::commit`]): what was typed while the paste
    /// was under way, and any key or input method's text typed before the
    /// frame of the state keys act on was on screen (the host's answer to
    /// the key before it not presented yet), which the gate refuses
    /// (`GateError::NotOnScreen`) and would otherwise lose. In the order
    /// typed, each on the frame the one before it led to, through the gate
    /// and the renderer's rules as if pressed then: a held Enter, the
    /// KG-08a and KG-08d reveal first, an edit's count in flight. A key
    /// that may act (Enter outside a text area, Primary+Enter, a command's
    /// key) waiting behind one that moved the focus is dropped, as the gate
    /// refuses an action on a focus moved since the frame: it was pressed
    /// for a focus the person had not seen.
    ///
    /// When the host moves the focus or the screen meanwhile (a revision
    /// that disables or removes the area, say), the rest of the paste and
    /// everything waiting are dropped: typed for where the focus was, they
    /// would go to whatever has it now. The focus the waiting keys move
    /// themselves (Tab) is theirs. While anything is left, the surface asks
    /// for a redraw ([`Self::needs_redraw`]), so that a next frame comes,
    /// and with it the next call, even when the host answers with nothing.
    pub fn release_held(&mut self) -> Input {
        let input = self.release_next();
        if self.keys_wait() {
            self.redraw = true;
        }
        input
    }

    fn release_next(&mut self) -> Input {
        if self.releases {
            return self.handle(RasterKey::ReleaseHeld);
        }
        if let Some(input) = self.next_paste() {
            return input;
        }
        self.next_waiting()
    }

    /// Where the focus is in the state keys act on ([`FocusMark`]).
    fn focus_mark(&self) -> FocusMark {
        let screen = self.document().map(|d| d.screen_id().to_owned());
        let entry = self.entry.clone();
        let (choice, item) = if entry.is_some() {
            (None, None)
        } else {
            let choice = self.focused_choice().map(str::to_owned);
            let item = self
                .focused_item()
                .map(|(widget, item)| (widget.to_owned(), item.to_owned()));
            (choice, item)
        };
        FocusMark {
            screen,
            entry,
            choice,
            item,
        }
    }

    /// Drop the rest of a paste and everything waiting behind it.
    fn drop_waiting(&mut self) {
        self.pasting = None;
        self.waiting.clear();
        self.waiting_focus = None;
        self.typed_focus = None;
    }

    /// Whether keys wait: the inserts of a paste into a text area are still
    /// to be given, or keys, input method commits or inserts of assistive
    /// technology typed during a paste or before a frame was on screen
    /// still wait. What is typed now waits behind them.
    fn keys_wait(&self) -> bool {
        self.pasting.is_some() || !self.waiting.is_empty()
    }

    /// `waiting` behind the paste under way; nothing past
    /// [`MAX_WAITING`].
    fn wait(&mut self, waiting: Waiting) -> Input {
        if self.waiting.is_empty() {
            self.waiting_focus = Some(self.focus_mark());
            self.typed_focus = Some(self.focus_mark());
        }
        if self.waiting.len() < MAX_WAITING {
            self.waiting.push_back(waiting);
        }
        // A next frame, and with it the next release.
        self.redraw = true;
        Input::Ignored
    }

    /// Whether `event`, given now, may act rather than edit or move: Enter
    /// outside a text area, Primary+Enter, or a key the screen binds to a
    /// command there; never a field's edit (text, Backspace, a caret key,
    /// Primary+V, Primary+C), nor a letter the screen does not bind.
    fn may_act(&self, event: &KeyEvent) -> bool {
        let edit = if self.area {
            self.keys.accept_area_edit(event).is_some()
        } else {
            self.entry.is_some() && self.keys.accept_edit(&event.clone().unshifted()).is_some()
        };
        if edit {
            return false;
        }
        let key = self.keys.accept(event);
        matches!(key, Some(Key::PrimaryEnter))
            || (key == Some(Key::Activate) && !self.area)
            || self
                .keys
                .accept_command(event)
                .is_some_and(|command| command != CommandKey::Menu && self.screen_binds(command))
    }

    /// The next insert of a paste into a text area, while that area of
    /// that screen has the focus; `None` when no insert is to be given.
    /// When the focus or the screen changed, the rest is dropped with
    /// everything waiting behind it; when an insert was not taken, the
    /// rest is dropped, since given after it, it would not follow the text
    /// before it.
    fn next_paste(&mut self) -> Option<Input> {
        let mut paste = self.pasting.take()?;
        let screen = self.document().map(Document::screen_id);
        let focused = self.area
            && self.entry.as_deref() == Some(paste.widget.as_str())
            && screen == Some(paste.screen.as_str());
        if !focused {
            self.drop_waiting();
            return None;
        }
        let key = paste.rest.pop_front()?;
        let input = self.handle(key);
        if matches!(input, Input::Entry(_)) && !paste.rest.is_empty() {
            self.pasting = Some(paste);
        }
        Some(input)
    }

    /// What waits behind a paste, in order, until one gives something:
    /// after one that gives nothing there (Primary+V held down, say), the
    /// next is given in the same call. A composition begun since does not
    /// hold back a key typed before it.
    fn next_waiting(&mut self) -> Input {
        if self.waiting.is_empty() {
            return Input::Ignored;
        }
        if self.waiting_focus.as_ref() != Some(&self.focus_mark()) {
            // The host moved the focus or the screen: typed for where it
            // was, the rest would go elsewhere.
            self.drop_waiting();
            return Input::Ignored;
        }
        while let Some(waiting) = self.waiting.pop_front() {
            let again = waiting.clone();
            let input = match waiting {
                Waiting::Key(event) => {
                    let composing = self.keys.composing();
                    self.keys.set_composing(false);
                    // A key that may act, typed while the focus was where an
                    // earlier waiting key then moved it, was pressed for a
                    // focus the person had not seen: dropped, as the gate
                    // refuses an action on a focus moved since the frame
                    // (MUI-052, show, then act).
                    let unseen = self.typed_focus.as_ref() != Some(&self.focus_mark());
                    let input = if unseen && self.may_act(&event) {
                        Input::Ignored
                    } else {
                        self.key_now(event)
                    };
                    self.keys.set_composing(composing);
                    input
                }
                Waiting::Commit(text) => self.commit_now(&text),
                Waiting::Access(key, action) => self.access_action_now(&key, action),
            };
            if input == Input::Refused(GateError::NotOnScreen) {
                // Given before a frame is on screen: it waits for it.
                self.waiting.push_front(again);
                return Input::Ignored;
            }
            // Where this one left the focus is the queue's own.
            self.waiting_focus = Some(self.focus_mark());
            if input != Input::Ignored {
                return input;
            }
        }
        self.waiting_focus = None;
        Input::Ignored
    }

    /// Primary+V in the focused text area (MUI-059 TA-30): the clipboard's
    /// plain text through `paste_keys` (TA-11, TA-13), the first insert at
    /// once and the others from [`Self::release_held`], one per presented
    /// frame. Read on this key only; a value is public (TA-03).
    fn paste_area(&mut self) -> Input {
        let Some(clipboard) = self.clipboard.as_mut() else {
            return Input::Ignored;
        };
        let text = match clipboard.text() {
            Ok(text) if !text.is_empty() => text,
            _ => return Input::Ignored,
        };
        let mut keys: VecDeque<RasterKey> = paste_keys(&text).into();
        let Some(first) = keys.pop_front() else {
            return Input::Ignored;
        };
        let input = self.handle(first);
        let screen = self
            .document()
            .map(|document| document.screen_id().to_owned());
        if let (Input::Entry(intent), Some(screen)) = (&input, screen) {
            if !keys.is_empty() {
                self.pasting = Some(Paste {
                    screen,
                    widget: intent.widget.clone(),
                    rest: keys,
                });
            }
        }
        input
    }

    /// Primary+C in the focused text entry or text area (SC-06a (draft),
    /// MUI-059 TA-31), in a document holding no `SecretEntry`
    /// ([`Self::key`], MK-06): its whole value as the
    /// frame on screen shows it, as plain text, an area's LF line breaks
    /// CR LF on Windows, whose clipboard text ends each line so. Nothing
    /// when a line holds another control or a bidirectional formatting
    /// character ([`is_public_text`], as [`Self::copy_text`]), when the
    /// value is empty, or without a clipboard. Never the application's,
    /// never Interrupt. A masked field is never a focused entry, so never
    /// copied.
    fn copy_field(&mut self) -> Input {
        let Some(id) = self.entry.as_deref() else {
            return Input::Ignored;
        };
        let value = self
            .access
            .as_ref()
            .and_then(|tree| tree.get(&format!("widget:{id}")))
            .filter(|node| matches!(node.role, Role::TextInput | Role::MultilineTextInput))
            .and_then(|node| node.value.clone());
        let Some(value) = value.filter(|value| !value.is_empty()) else {
            return Input::Ignored;
        };
        if !value.split('\n').all(is_public_text) {
            return Input::Ignored;
        }
        let text = if cfg!(target_os = "windows") {
            value.replace('\n', "\r\n")
        } else {
            value
        };
        if let Some(clipboard) = self.clipboard.as_mut() {
            // A refusal of the platform's copies nothing.
            let _ = clipboard.set_text(&text);
        }
        Input::Ignored
    }

    /// Primary+Enter (TA-23, TA-23a): the renderer's
    /// [`RasterKey::PrimaryEnter`], the act of Enter in a text entry, in a
    /// text entry or area, never a line break; held while edits are in
    /// flight, released by [`Self::release_held`], dropped by an edit or
    /// a focus move. On a screen not marked `with_ok()`, one holding a
    /// masked field (MK-06), with the row menu open, or outside a field,
    /// the renderer gives nothing: the surface does not send it then, since
    /// a key through the gate marks the state moved even when it gives
    /// nothing, and Enter would then wait one more frame. The filter gives
    /// it once per press, never on auto-repeat nor while an input method
    /// composes (TA-53).
    fn primary_enter(&mut self) -> Input {
        let answers = self
            .document()
            .is_some_and(|document| document.has_ok() && !document.has_secret_entry());
        if !answers || self.menu || self.entry.is_none() {
            return Input::Ignored;
        }
        self.handle(RasterKey::PrimaryEnter)
    }

    /// Control+V in the focused text entry: the clipboard's text as one
    /// insert (MUI-048 §4), whose line breaks the controller turns into
    /// spaces and whose other controls it removes; longer than
    /// `MAX_INSERT_BYTES` then, it is refused, never cut. Only into a
    /// text entry, whose value is public (MUI-018): a document holding one
    /// is never a private view (MUI-048 §3, `EntryInPrivateView`), and
    /// this surface shows none (a slot is refused, MUI-050). The
    /// clipboard is read on this key only.
    fn paste(&mut self) -> Input {
        let Some(clipboard) = self.clipboard.as_mut() else {
            return Input::Ignored;
        };
        let text = match clipboard.text() {
            Ok(text) if !text.is_empty() => text,
            _ => return Input::Ignored,
        };
        self.handle(RasterKey::Edit(TextEdit::Insert(text)))
    }

    /// The pointer moved to (`x`, `y`), in physical pixels of the window.
    /// Hover only, [`Input::Ignored`], unless the primary button is held
    /// since a press on a splitter (MUI-070 LR-26): then the splitter
    /// follows the pointer, as renderer state that reaches nothing of the
    /// application's, and the surface draws again ([`Input::Redraw`]).
    pub fn pointer_moved(&mut self, x: f64, y: f64) -> Input {
        self.pointer = self.size().and_then(|(width, height)| {
            let inside = x >= 0.0 && y >= 0.0 && x < f64::from(width) && y < f64::from(height);
            inside.then_some((x as u32, y as u32))
        });
        if self.drag.is_none() || !x.is_finite() {
            return Input::Ignored;
        }
        // Beyond the window's edge too: the splitter stops at its bounds.
        // Rounded and clamped first: the cast neither wraps nor overflows.
        #[allow(clippy::cast_possible_truncation)]
        let x = x.round().clamp(-DRAG_LIMIT, DRAG_LIMIT) as i32;
        match self.handle(RasterKey::Split(SplitMove::Drag(x))) {
            Input::Refused(_) => Input::Ignored,
            input => {
                self.drag = Some(Some(x));
                input
            }
        }
    }

    /// The pointer left the window.
    pub fn pointer_left(&mut self) {
        self.pointer = None;
    }

    /// The primary button went down (`pressed`) or up, at `now_ms` on a
    /// monotonic clock. A press focuses the target under the pointer; a
    /// release on the same target acts on a button, or on a row clicked
    /// twice (MUI-052). Hit-tested against the frame on screen only.
    ///
    /// A press on a splitter between layout regions focuses it and starts
    /// a drag ([`Self::pointer_moved`]); the release after a drag ends it
    /// and gives its [`Input::Split`], never a click; after no drag, two
    /// clicks collapse the splitter's region (MUI-070 LR-27, LR-31).
    ///
    /// While a paste into a text area is under way (MUI-059 TA-13), a press
    /// does nothing and the click under way is forgotten: a press names a
    /// place in the frame on screen, which the rest of the paste moves, and
    /// would send the rest elsewhere. Pressed again once the paste is in,
    /// it acts. A release then only ends a splitter's drag.
    pub fn button(&mut self, pressed: bool, now_ms: u64) -> Input {
        if self.keys_wait() {
            self.clicks.reset();
            if pressed || self.drag.is_none() {
                return Input::Ignored;
            }
        }
        let target = self.pointed();
        self.queued = None;
        if !pressed {
            if let Some(last) = self.drag.take() {
                // The end of a drag: at the pointer's column, or where the
                // last move left it when released outside the window.
                let at = self.pointer.and_then(|(x, _)| i32::try_from(x).ok());
                let x = at.or(last).unwrap_or_default();
                let drop = self.handle(RasterKey::Split(SplitMove::Drop(x)));
                if last.is_some() {
                    self.clicks.reset();
                    return drop;
                }
            }
        }
        let key = if pressed {
            self.drag = None;
            self.clicks.press(target, now_ms)
        } else {
            self.clicks.release(target, now_ms)
        };
        let input = key.map_or(Input::Ignored, |key| self.handle(key));
        let splitter = matches!(target, Some(Target::Splitter(_)));
        if pressed && splitter && !matches!(input, Input::Refused(_) | Input::Ignored) {
            self.drag = Some(None);
        }
        input
    }

    /// Wheel steps, positive away from the user.
    pub fn wheel_steps(&mut self, steps: f64) -> Input {
        let keys = self.wheel.steps(steps);
        self.scroll(keys)
    }

    /// Touchpad scrolling in physical pixels, positive away from the user.
    pub fn wheel_pixels(&mut self, pixels: f64) -> Input {
        let line = self
            .gate
            .as_ref()
            .and_then(ControllerGate::page)
            .map_or(DEFAULT_LINE, |page| page.line);
        let keys = self.wheel.pixels(pixels, line);
        self.scroll(keys)
    }

    /// The keys of one wheel event, in order, until one gives the host
    /// something to act on (a `need`, a select, a refusal): that input is
    /// returned and the rest of the batch is dropped, since a later key
    /// would overwrite it with a redraw and the raster, having asked
    /// already, would not ask again. Otherwise a redraw if any key moved
    /// the view.
    fn scroll(&mut self, keys: Vec<RasterKey>) -> Input {
        let mut result = Input::Ignored;
        for key in keys {
            match self.handle(key) {
                Input::Ignored => {}
                Input::Redraw => result = Input::Redraw,
                other => return other,
            }
        }
        result
    }

    /// One key through the gate: it acts only on the frame presented.
    fn handle(&mut self, key: RasterKey) -> Input {
        let Some(gate) = &mut self.gate else {
            return match key {
                RasterKey::Cancel => Input::Cancel,
                RasterKey::Interrupt => Input::Interrupt,
                _ => Input::Ignored,
            };
        };
        let input = match gate.handle(key) {
            Ok(outcome) => match outcome {
                RasterOutcome::Cancel => Input::Cancel,
                RasterOutcome::Interrupt => Input::Interrupt,
                RasterOutcome::Continue => {
                    self.redraw = true;
                    Input::Redraw
                }
                RasterOutcome::Select(select) => {
                    self.redraw = true;
                    Input::Select(select)
                }
                RasterOutcome::Confirm => {
                    self.redraw = true;
                    Input::Confirm
                }
                RasterOutcome::Intent(intent) => {
                    self.redraw = true;
                    Input::Intent(intent)
                }
                RasterOutcome::Entry(intent) => {
                    self.redraw = true;
                    Input::Entry(intent)
                }
                RasterOutcome::Command(intent) => {
                    self.redraw = true;
                    Input::Command(intent)
                }
                RasterOutcome::Split(intent) => {
                    self.redraw = true;
                    Input::Split(intent)
                }
                _ => {
                    self.redraw = true;
                    Input::Redraw
                }
            },
            Err(error) => return Input::Refused(error),
        };
        self.refresh_entry();
        input
    }

    /// Read again what the state keys act on says of text entries and of
    /// the row menu ([`entry_state`]): after every change of the gate's
    /// controller (a key taken, a document shown, a frame presented).
    fn refresh_entry(&mut self) {
        let state = self
            .gate
            .as_mut()
            .filter(|gate| probed(gate.document()))
            .and_then(entry_state)
            .unwrap_or_default();
        self.entry = state.focused;
        self.releases = state.releases;
        self.menu = state.menu;
        self.splitter = state.splitter;
        self.area = state.area;
    }

    /// Before a document replaces the one shown: another screen forgets
    /// clicks and scrolling under way.
    fn new_screen(&mut self, document: &Document) {
        let same = self
            .gate
            .as_ref()
            .is_some_and(|gate| gate.document().screen_id() == document.screen_id());
        if !same {
            self.clicks.reset();
            self.wheel.reset();
            self.queued = None;
            self.drag = None;
            self.drop_waiting();
        }
    }

    /// `document` with the footnote under its footer, when there is one
    /// and its ID is free.
    fn with_footnote(&self, document: Document) -> Document {
        let Some(text) = &self.footnote else {
            return document;
        };
        let mut footer = document.footer().to_vec();
        footer.push(Widget::Text {
            id: FOOTNOTE_ID.into(),
            text: text.clone(),
        });
        document.clone().with_footer(footer).unwrap_or(document)
    }

    fn after_show(&mut self) {
        self.pending = None;
        self.redraw = true;
        self.refresh_entry();
    }

    /// A new canvas for the window's size, theme and product, with the
    /// stroke cache's setting and nothing kept: nothing of the old one is
    /// on screen any more as far as keys are concerned.
    fn rebuild(&mut self) {
        let stroke_cache = self.stroke_cache;
        let keys = self.platform.key_platform();
        self.renderer = self.window.and_then(|(width, height, scale_factor)| {
            let mut renderer = GraphicalRenderer::new(
                self.fonts,
                self.theme.style(self.product.clone()),
                self.missing_glyphs,
                width,
                height,
                physical_mm(width, height, scale_factor),
            )
            .ok()?;
            renderer.set_stroke_cache(stroke_cache);
            // Shortcuts are routed, and the row menu's hints written, with
            // the platform's keys: Ctrl+C (Cmd+C) for Copy on a screen that
            // declares it (MUI-068 SC-05, SC-06).
            renderer.set_key_platform(keys);
            // Layout regions side by side from MUI-044's expanded class,
            // 960 logical pixels, `Main` keeping 320 (MUI-070 §4).
            renderer.set_side_by_side(SideBySide::Expanded);
            Some(renderer)
        });
        self.history.reset();
        self.shown = None;
        self.access = None;
        self.instruments = None;
        self.locale = None;
        self.commands = None;
        // A new canvas: no drag goes on from the old one. The splits are
        // the controller's, kept (MUI-070 LR-29).
        self.drag = None;
        let size = self.size();
        self.pointer = self
            .pointer
            .filter(|(x, y)| size.is_some_and(|(width, height)| *x < width && *y < height));
        self.blank = true;
        self.invalidate();
    }
}

/// What the state keys act on says of the text entries (MUI-048).
#[derive(Debug, Default)]
struct EntryState {
    /// The widget ID of the focused text entry.
    focused: Option<String>,
    /// [`RasterKey::ReleaseHeld`] would now give something: a key held
    /// while edits were in flight, or the select of the row a `need` asked
    /// for (MUI-026, MUI-027).
    releases: bool,
    /// The row menu is open (MUI-068 CM-17).
    menu: bool,
    /// A splitter between layout regions has the focus (MUI-070 LR-30).
    splitter: bool,
    /// The focused text entry is a text area (MUI-059).
    area: bool,
}

/// The focused text entry of the state keys act on, whether
/// [`RasterKey::ReleaseHeld`] would now give something (a held key, or
/// the select of a row a `need` reached) and whether the row menu is
/// open, read on a copy of the gate's controller.
///
/// The gate never lends its controller, but each draw gets a copy
/// (`ControllerGate::draw`): a draw whose closure returns an error leaves
/// no pending frame, advances nothing and changes nothing (manyui-gate
/// `d615274`, unchanged at `410082d`), so the copy can be read. It
/// follows the document, as the next key would make the gate's controller
/// do, and gives a held key only once every edit is answered
/// (`RasterController::release`), else the select of the row a `need`
/// asked for once a presented frame of the revision answering it shows
/// that row (MUI-026, MUI-027); then the same release through the gate
/// gives that key or that select. The renderer's own switch for text
/// input is `RasterController::focused_entry`.
fn entry_state(gate: &mut ControllerGate) -> Option<EntryState> {
    let mut state = None;
    let _ = gate.draw(|draft| -> Result<(RasterPage, ()), ()> {
        let document = draft.document();
        let controller = draft.controller();
        let held = controller.held_key().is_some();
        // Open before a held key is released: the next key is the menu's.
        let menu = controller.menu_target().is_some();
        let splitter = matches!(controller.focus(), Some(Target::Splitter(_)));
        let given = controller.release(document);
        let released = held && controller.held_key().is_none();
        let reached = matches!(given, Ok(outcome) if outcome != RasterOutcome::Continue);
        let focused = controller.focused_entry().map(str::to_owned);
        let area = controller.focused_area().is_some();
        state = Some(EntryState {
            focused,
            releases: released || reached,
            menu,
            splitter,
            area,
        });
        Err(())
    });
    state
}

/// Whether the state keys act on is read for `document` after each change
/// ([`Surface::refresh_entry`]): it has a text entry or area, a row menu, layout
/// regions, whose splitters take Left and Right, or a tree or table, whose
/// `need` may be reached by a later revision (MUI-026, MUI-027).
fn probed(document: &Document) -> bool {
    document.has_entry()
        || document.has_text_area()
        || has_menus(document)
        || !document.regions().is_empty()
        || document
            .entries()
            .iter()
            .any(|entry| matches!(entry.widget, Widget::Tree { .. } | Widget::Table { .. }))
}

fn from_gate(error: GateError) -> ShowError {
    match error {
        GateError::UnknownChoice => ShowError::UnknownChoice,
        _ => ShowError::Exhausted,
    }
}

/// The kind of the tree, table or tiles `widget` of `document`.
fn collection_kind(document: &Document, widget: &str) -> Option<Collection> {
    document
        .entries()
        .into_iter()
        .find_map(|entry| match entry.widget {
            Widget::Tree { id, .. } if id == widget => Some(Collection::Tree),
            Widget::Table { id, .. } if id == widget => Some(Collection::Table),
            Widget::Tiles { id, .. } if id == widget => Some(Collection::Tiles),
            _ => None,
        })
}

/// Whether the body or the footer has a slot, at any depth.
fn has_slot(document: &Document) -> bool {
    let mut pending: Vec<&Widget> = vec![document.root()];
    pending.extend(document.footer());
    while let Some(widget) = pending.pop() {
        match widget {
            Widget::Slot { .. } => return true,
            Widget::Group { children, .. } => pending.extend(children),
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod access_tests;
#[cfg(test)]
mod area_tests;
#[cfg(test)]
mod collection_tests;
#[cfg(test)]
mod command_tests;
#[cfg(test)]
mod entry_tests;
#[cfg(test)]
mod initial_focus_tests;
#[cfg(test)]
mod region_tests;
#[cfg(test)]
mod stroke_tests;
#[cfg(test)]
mod tests;
