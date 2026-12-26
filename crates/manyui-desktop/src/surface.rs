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
//! observe.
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
//! # A change of keyboard focus
//!
//! When the keyboard focus changes, what is on screen is unknown, and keys
//! close until a frame is presented ([`Surface::focus_changed`]). A
//! compositor also enters the window again when a keyboard or its keymap
//! changes (sway does for each virtual keyboard), so the first keys after
//! it would be lost. Edits of the focused text entry typed then are held
//! instead, and given after the next frame, while it shows the same screen,
//! revision and entry ([`Surface::release_held`]); any other key, click or
//! document drops them, and nothing is held while a masked field is on
//! screen.

use std::collections::VecDeque;

use manyui_core::{Document, EntryIntent, ItemIntent, Labels, Select, TextEdit, Widget};
use manyui_raster::{
    AccessTree, Clicks, ControllerGate, FontError, Fonts, FrameToken, GateError, GraphicalRenderer,
    MissingGlyphs, PixelRect, RasterKey, RasterOutcome, RasterPage, Scale, Target, Targets,
};

use crate::access::{AccessAction, Instruments, Locale};
use crate::clipboard::{is_public_text, Clipboard, CopyError, UnsupportedText};
use crate::damage::{copy_rects, DamageHistory};
use crate::keys::{EntryKey, Key, KeyEvent, KeyFilter};
use crate::scale::physical_mm;
use crate::theme::Theme;
use crate::wheel::Wheel;

/// Lines of body text assumed before any frame is presented.
const DEFAULT_LINE: u32 = 24;

/// The ID of the footnote's text in the footer of a document shown.
pub const FOOTNOTE_ID: &str = "manyui.desktop.footnote";

/// The most edits held after a change of keyboard focus, until the next
/// frame ([`Surface::focus_changed`]). The next one is refused, as every
/// key is while keys are closed, and so is every edit after it until that
/// frame: what is applied is always the start of what was typed.
pub const MAX_HELD_EDITS: usize = 64;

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
    /// and Enter waits for it ([`Surface::release_held`]), as an edit typed
    /// right after a change of keyboard focus waits for the next frame
    /// ([`Surface::focus_changed`]). Never a masked field's
    /// (`Widget::SecretEntry` takes no key, MUI-047).
    Entry(EntryIntent),
    /// Escape, or the Back button: leave the screen.
    Cancel,
    /// Control+C or Control+Q.
    Interrupt,
    /// A key the controller does not take: Left, Right, Backspace, Delete,
    /// Control+V or a letter outside a text entry, and outside a tree,
    /// table or tiles that uses it (see [`Surface::key`]). The
    /// application's.
    Key(Key),
    /// Refused by the gate: no frame matching the state is on screen yet,
    /// or the focus moved since the frame presented. Nothing changed.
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
    /// pointer targets, accessibility tree, instruments and locale.
    pending: Option<(FrameToken, Targets, AccessTree, Instruments, Locale)>,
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
    /// The widget ID of the focused text entry of the state keys act on.
    entry: Option<String>,
    /// A key held while edits were in flight would now be given
    /// ([`Self::release_held`]).
    releases: bool,
    /// Edits typed while keys were closed only by a change of keyboard
    /// focus, waiting for the next frame ([`Self::focus_changed`]).
    held: Option<HeldEdits>,
}

impl std::fmt::Debug for Surface {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // No document text.
        f.debug_struct("Surface")
            .field("theme", &self.theme)
            .field("window", &self.window)
            .field("presented", &self.shown.is_some())
            .field("clipboard", &self.clipboard.is_some())
            .field("held_edits", &self.held_edits())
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
            entry: None,
            releases: false,
            held: None,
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

    /// The canvas, XRGB8888, row-major: the last frame drawn. For headless
    /// tests and goldens.
    #[must_use]
    pub fn pixels(&self) -> Option<&[u32]> {
        self.renderer.as_ref().map(GraphicalRenderer::pixels)
    }

    /// Show `document`, a public screen: drawn at the next
    /// [`Self::draw`]. A new screen starts with the first enabled choice
    /// focused; a new revision of the same screen keeps the focus by ID.
    ///
    /// # Errors
    ///
    /// [`ShowError::OnScreenOnly`] for a document with a slot; nothing
    /// changes.
    pub fn show(&mut self, document: Document) -> Result<(), ShowError> {
        if has_slot(&document) {
            return Err(ShowError::OnScreenOnly);
        }
        self.hold_answer(&document);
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
    /// that enabled choice, `None` no choice.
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
        if has_slot(&document) {
            return Err(ShowError::OnScreenOnly);
        }
        self.hold_answer(&document);
        let document = self.with_footnote(document);
        self.new_screen(&document);
        let result = match &mut self.gate {
            Some(gate) => gate.replace_document_focused(document, focus),
            None => ControllerGate::new_focused(document, focus).map(|gate| {
                self.gate = Some(gate);
            }),
        };
        self.after_show();
        if result.is_err() {
            self.held = None;
        }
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
    /// no key moved the focus since.
    #[must_use]
    pub fn can_act(&self) -> bool {
        self.gate.as_ref().is_some_and(ControllerGate::can_act)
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

    /// What is on screen is unknown: keys and clicks close until a frame is
    /// presented, and the edits held after a change of keyboard focus are
    /// dropped. A change of keyboard focus is [`Self::focus_changed`].
    pub fn invalidate(&mut self) {
        if let Some(gate) = &mut self.gate {
            gate.invalidate();
        }
        self.pending = None;
        self.queued = None;
        self.held = None;
        self.clicks.reset();
        self.keys.reset();
        self.wheel.reset();
        self.redraw = true;
    }

    /// The window's keyboard focus changed: it was lost or gained, or the
    /// compositor entered the window again, as it does when a keyboard or
    /// its keymap changes. What is on screen is unknown, so keys and clicks
    /// close until a frame is presented, as with [`Self::invalidate`], and
    /// a redraw is asked for ([`Self::needs_redraw`]).
    ///
    /// When the frame of the document shown was on screen and a text entry
    /// has the focus, nothing on screen changed but the focus: the edits
    /// typed until the next frame ([`Self::key`] and [`Self::commit`]:
    /// text, Backspace, Delete, Left, Right, Home, End and Control+V) are
    /// held instead of refused, at most [`MAX_HELD_EDITS`], and
    /// [`Self::release_held`] gives them one per presented frame, in key
    /// order, while that frame shows the same screen, revision and focused
    /// entry, then the host's answer to each. Any other key (Enter, Escape,
    /// Tab, Up, Down, Control+C or Q) is refused as before and drops them,
    /// as do a click, the wheel, an action of assistive technology, another
    /// document or revision, and another loss: nothing acts on a screen not
    /// seen, nor between edits held. Nothing is held while keys are closed
    /// for another reason (a revision not presented yet), nor while a
    /// masked field is on screen (MUI-047).
    pub fn focus_changed(&mut self) {
        let shown = self
            .gate
            .as_ref()
            .is_some_and(ControllerGate::is_on_screen);
        let held = match self.held.take() {
            // Left, then entered again: the same hold.
            Some(held) => Some(held),
            None if shown => self.hold(),
            None => None,
        };
        self.invalidate();
        self.held = held;
    }

    /// How many edits are held after a change of keyboard focus
    /// ([`Self::focus_changed`]): a count, never their text.
    #[must_use]
    pub fn held_edits(&self) -> usize {
        self.held.as_ref().map_or(0, |held| held.edits.len())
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
                self.pending = Some((
                    token,
                    targets,
                    renderer.accessibility().clone(),
                    instruments,
                    Locale::of(gate.document()),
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
            self.invalidate();
            return Err(PresentError::Platform);
        }
        if self.blank {
            self.shown = None;
            self.access = None;
            self.instruments = None;
            self.locale = None;
            self.queued = None;
            self.held = None;
            return Ok(Presented::Background);
        }
        let Some((token, targets, access, instruments, locale)) = self.pending.take() else {
            return Ok(Presented::Again);
        };
        // The frame is on screen: clicks are tested against what it drew,
        // assistive technology reads what it drew.
        self.shown = Some(targets);
        self.access = Some(access);
        self.instruments = Some(instruments);
        self.locale = Some(locale);
        let Some(gate) = &mut self.gate else {
            return Ok(Presented::Again);
        };
        match gate.presented(token) {
            Ok(()) => {
                // The gate's controller is now the one this frame drew.
                self.refresh_entry();
                // Keys are open again: an edit typed now is not held, and a
                // hold with nothing in it ends.
                self.held = self
                    .held
                    .take()
                    .filter(|held| !held.edits.is_empty())
                    .map(|mut held| {
                        held.open = false;
                        held
                    });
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
    /// click. Its value is never set whole: the host owns it. Anything
    /// else, a node without a target, or one not in the tree on screen, is
    /// [`Input::Ignored`].
    pub fn access_action(&mut self, key: &str, action: AccessAction) -> Input {
        self.queued = None;
        self.clicks.reset();
        // Nothing held after a change of keyboard focus acts after it.
        self.held = None;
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
        self.access_action(&key, action)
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
    /// ignored (MUI-022).
    ///
    /// While a text entry has the focus ([`Self::focused_entry`], MUI-048
    /// §4), the text the key typed ([`KeyEvent::text`], any script) is
    /// inserted, Backspace and Delete delete, Left, Right, Home and End
    /// move the caret by grapheme cluster, and Control+V pastes the
    /// clipboard's text: each gives [`Input::Entry`], and repeats while
    /// held. A letter there is never [`Input::Key`]. Enter is the screen's
    /// Enter, Escape is Back, Tab and Shift+Tab move the focus, and
    /// Control+C and Control+Q interrupt, as elsewhere.
    ///
    /// While a tree, table or tiles has the focus, it also takes the keys
    /// it uses, as in the text console: Left and Right in a tree, a table
    /// or tiles; `s` and `S` in a table (sort, and reverse); Backspace on
    /// tiles (zoom out). Elsewhere these keys are [`Input::Key`].
    ///
    /// Right after a change of keyboard focus, an edit is held until the
    /// next frame and gives [`Input::Ignored`]; any other key drops the
    /// edits held ([`Self::focus_changed`]).
    pub fn key(&mut self, event: KeyEvent) -> Input {
        let edit = if self.entry.is_some() {
            self.keys.accept_edit(&event)
        } else {
            None
        };
        if let Some(edit) = edit {
            self.queued = None;
            self.clicks.reset();
            return match edit {
                EntryKey::Edit(edit) => self.edit(edit),
                EntryKey::Paste => match self.pasted() {
                    Some(text) => self.edit(TextEdit::Insert(text)),
                    None => Input::Ignored,
                },
                EntryKey::Nothing => Input::Ignored,
            };
        }
        let Some(key) = self.keys.accept(&event) else {
            return Input::Ignored;
        };
        self.queued = None;
        self.clicks.reset();
        // Escape, Interrupt or any key that is no edit: nothing held after
        // a change of keyboard focus acts after it, nor around it.
        self.held = None;
        match key.raster().or_else(|| self.collection_key(key)) {
            Some(raster) => self.handle(raster),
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
    /// committed text is never the application's. Right after a change of
    /// keyboard focus it is held, as a key's text is ([`Self::key`]).
    pub fn commit(&mut self, text: &str) -> Input {
        self.keys.set_composing(false);
        if self.entry.is_none() || text.is_empty() {
            return Input::Ignored;
        }
        self.queued = None;
        self.clicks.reset();
        self.edit(TextEdit::Insert(text.to_owned()))
    }

    /// An edit of the focused text entry: held while keys are closed by a
    /// change of keyboard focus ([`Self::focus_changed`]), else through the
    /// gate. Typed once a frame is presented, before the edits held are
    /// released, it drops them: the person has gone on.
    fn edit(&mut self, edit: TextEdit) -> Input {
        let entry = self.entry.as_deref();
        let hold = self
            .held
            .as_mut()
            .filter(|held| held.open && entry == Some(held.entry.as_str()));
        if let Some(held) = hold {
            if held.full || held.edits.len() >= MAX_HELD_EDITS {
                // Refused, as without the hold, and so is every edit after
                // it: none is applied after a gap.
                held.full = true;
                return Input::Refused(GateError::NotOnScreen);
            }
            held.edits.push_back(edit);
            return Input::Ignored;
        }
        self.held = None;
        self.handle(RasterKey::Edit(edit))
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

    /// The box of the focused text entry in the frame on screen, in
    /// physical pixels of the window: where the window puts an input
    /// method's candidates (`Window::set_ime_cursor_area`). `None` without
    /// a focused entry, or when the frame on screen draws no box for it
    /// (scrolled out of view, or drawn as text in a narrow column).
    #[must_use]
    pub fn focused_entry_rect(&self) -> Option<PixelRect> {
        let id = self.entry.as_deref()?;
        let node = self.access.as_ref()?.get(&format!("widget:{id}"))?;
        self.shown.as_ref()?.rect(node.target?)
    }

    /// The key held while edits were in flight (MUI-048 §4: Enter, or a
    /// press or Backspace that would act), once the host has answered
    /// every edit with a new revision: it acts now, on the value the
    /// person sees. Call after each present that gave
    /// [`Presented::Frame`], before the next key, as [`Self::run_queued`];
    /// [`run`](crate::run) does. [`Input::Ignored`] when no key is held,
    /// or while an edit is still unanswered. A key typed before it is
    /// released drops it.
    ///
    /// The edits held after a change of keyboard focus
    /// ([`Self::focus_changed`]) come first, one per call, in key order,
    /// each as the [`Input::Entry`] the key would have given on the frame
    /// on screen: the first once a frame is presented, each next one once
    /// the host's answer to the one before is presented. They are dropped,
    /// never given to another entry, when that frame shows another screen,
    /// revision or focused entry, or a masked field. An edit given drops a
    /// key held while edits were in flight, as an edit typed would.
    pub fn release_held(&mut self) -> Input {
        if let Some(input) = self.release_edit() {
            return input;
        }
        if !self.releases {
            return Input::Ignored;
        }
        self.handle(RasterKey::ReleaseHeld)
    }

    /// The next edit held after a change of keyboard focus, through the
    /// gate, if the frame on screen shows what it was typed in; `None` when
    /// none is held, or when they are dropped.
    fn release_edit(&mut self) -> Option<Input> {
        let mut held = self.held.take()?;
        let gate = self.gate.as_ref()?;
        if held.open || held.answering || !gate.is_on_screen() {
            // No frame since the focus changed, or the host's answer to the
            // edit given last is not shown and presented yet: wait for it.
            self.held = Some(held);
            return Some(Input::Ignored);
        }
        let document = gate.document();
        let same = document.screen_id() == held.screen_id
            && document.revision() == held.revision
            && self.entry.as_deref() == Some(held.entry.as_str())
            && !has_masked(document);
        if !same {
            return None;
        }
        let edit = held.edits.pop_front()?;
        let input = self.handle(RasterKey::Edit(edit));
        let goes_on = matches!(input, Input::Entry(_) | Input::Redraw);
        if goes_on && !held.edits.is_empty() {
            // An edit the document refused gives no answer to wait for.
            held.answering = matches!(input, Input::Entry(_));
            self.held = Some(held);
        }
        Some(input)
    }

    /// The text Control+V inserts in the focused text entry: the
    /// clipboard's, as one insert (MUI-048 §4), whose line breaks the
    /// controller turns into spaces and whose other controls it removes;
    /// longer than `MAX_INSERT_BYTES` then, it is refused, never cut. Only
    /// into a text entry, whose value is public (MUI-018): a document
    /// holding one is never a private view (MUI-048 §3,
    /// `EntryInPrivateView`), and this surface shows none (a slot is
    /// refused, MUI-050). The clipboard is read on this key only. `None`
    /// without a clipboard or text in it.
    fn pasted(&mut self) -> Option<String> {
        let text = self.clipboard.as_mut()?.text().ok()?;
        (!text.is_empty()).then_some(text)
    }

    /// The pointer moved to (`x`, `y`), in physical pixels of the window.
    pub fn pointer_moved(&mut self, x: f64, y: f64) {
        self.pointer = self.size().and_then(|(width, height)| {
            let inside = x >= 0.0 && y >= 0.0 && x < f64::from(width) && y < f64::from(height);
            inside.then_some((x as u32, y as u32))
        });
    }

    /// The pointer left the window.
    pub fn pointer_left(&mut self) {
        self.pointer = None;
    }

    /// The primary button went down (`pressed`) or up, at `now_ms` on a
    /// monotonic clock. A press focuses the target under the pointer; a
    /// release on the same target acts on a button, or on a row clicked
    /// twice (MUI-052). Hit-tested against the frame on screen only.
    pub fn button(&mut self, pressed: bool, now_ms: u64) -> Input {
        let target = self.pointed();
        self.queued = None;
        // Nothing held after a change of keyboard focus acts after it.
        self.held = None;
        let key = if pressed {
            self.clicks.press(target, now_ms)
        } else {
            self.clicks.release(target, now_ms)
        };
        key.map_or(Input::Ignored, |key| self.handle(key))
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

    fn scroll(&mut self, keys: Vec<RasterKey>) -> Input {
        if !keys.is_empty() {
            // Nothing held after a change of keyboard focus acts after it.
            self.held = None;
        }
        let mut result = Input::Ignored;
        for key in keys {
            match self.handle(key) {
                Input::Refused(error) => return Input::Refused(error),
                other => result = other,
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

    /// Read again what the state keys act on says of text entries
    /// ([`entry_state`]): after every change of the gate's controller (a
    /// key taken, a document shown, a frame presented).
    fn refresh_entry(&mut self) {
        let state = self
            .gate
            .as_mut()
            .filter(|gate| gate.document().has_entry())
            .and_then(entry_state)
            .unwrap_or_default();
        self.entry = state.focused;
        self.releases = state.releases;
    }

    /// Before `document` replaces the one shown, while edits are held after
    /// a change of keyboard focus: the host's answer to the edit released
    /// last keeps the others, on the same screen without a masked field;
    /// any other document or revision, not seen, drops them (MUI-022).
    fn hold_answer(&mut self, document: &Document) {
        self.held = self
            .held
            .take()
            .filter(|held| held.answering && held.screen_id == document.screen_id())
            .filter(|_| !has_masked(document))
            .map(|mut held| {
                held.answering = false;
                held.revision = document.revision();
                held
            });
    }

    /// A hold for the edits typed in the focused text entry of the
    /// document shown after a change of keyboard focus, if an entry has
    /// the focus and no masked field is on screen.
    fn hold(&self) -> Option<HeldEdits> {
        let entry = self.entry.clone()?;
        let document = self.document()?;
        if has_masked(document) {
            return None;
        }
        Some(HeldEdits {
            screen_id: document.screen_id().to_owned(),
            revision: document.revision(),
            entry,
            edits: VecDeque::new(),
            open: true,
            full: false,
            answering: false,
        })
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

    /// A new canvas for the window's size, theme and product: nothing of
    /// the old one is on screen any more as far as keys are concerned.
    fn rebuild(&mut self) {
        self.renderer = self.window.and_then(|(width, height, scale_factor)| {
            GraphicalRenderer::new(
                self.fonts,
                self.theme.style(self.product.clone()),
                self.missing_glyphs,
                width,
                height,
                physical_mm(width, height, scale_factor),
            )
            .ok()
        });
        self.history.reset();
        self.shown = None;
        self.access = None;
        self.instruments = None;
        self.locale = None;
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
    /// A key held while edits were in flight would now be given.
    releases: bool,
}

/// Edits typed in a text entry while keys were closed only by a change of
/// keyboard focus ([`Surface::focus_changed`]), in key order. No `Debug`:
/// its edits hold the text typed. Never made while a masked field is on
/// screen (MUI-047).
struct HeldEdits {
    /// The screen on screen when the focus changed.
    screen_id: String,
    /// Its revision then, and then that of the host's answer to the edit
    /// released last.
    revision: Option<u64>,
    /// The widget ID of the focused text entry they were typed in.
    entry: String,
    /// At most [`MAX_HELD_EDITS`].
    edits: VecDeque<TextEdit>,
    /// No frame was presented since the focus changed: an edit typed is
    /// held.
    open: bool,
    /// An edit went beyond [`MAX_HELD_EDITS`]: it and every edit after it
    /// until the frame are refused.
    full: bool,
    /// An edit was released and the host's answer is not shown yet.
    answering: bool,
}

/// The focused text entry of the state keys act on, and whether a held
/// key would now be released, read on a copy of the gate's controller.
///
/// The gate never lends its controller, but each draw gets a copy
/// (`ControllerGate::draw`): a draw whose closure returns an error leaves
/// no pending frame, advances nothing and changes nothing (manyui-gate
/// `d615274`), so the copy can be read. It follows the document, as the
/// next key would make the gate's controller do, and gives a held key only
/// once every edit is answered (`RasterController::release`); then the
/// same release through the gate gives that key. The renderer's own
/// switch for text input is `RasterController::focused_entry`.
fn entry_state(gate: &mut ControllerGate) -> Option<EntryState> {
    let mut state = None;
    let _ = gate.draw(|draft| -> Result<(RasterPage, ()), ()> {
        let document = draft.document();
        let controller = draft.controller();
        let held = controller.held_key().is_some();
        let _ = controller.release(document);
        state = Some(EntryState {
            focused: controller.focused_entry().map(str::to_owned),
            releases: held && controller.held_key().is_none(),
        });
        Err(())
    });
    state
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
    has_widget(document, |widget| matches!(widget, Widget::Slot { .. }))
}

/// Whether the body or the footer has a masked field (`SecretEntry`,
/// MUI-047), at any depth: a key typed while one is on screen may be part
/// of a secret.
fn has_masked(document: &Document) -> bool {
    has_widget(document, |widget| matches!(widget, Widget::SecretEntry { .. }))
}

/// Whether the body or the footer has a widget `wanted` takes, at any
/// depth.
fn has_widget(document: &Document, wanted: impl Fn(&Widget) -> bool) -> bool {
    let mut pending: Vec<&Widget> = vec![document.root()];
    pending.extend(document.footer());
    while let Some(widget) = pending.pop() {
        if wanted(widget) {
            return true;
        }
        if let Widget::Group { children, .. } = widget {
            pending.extend(children);
        }
    }
    false
}

#[cfg(test)]
mod access_tests;
#[cfg(test)]
mod collection_tests;
#[cfg(test)]
mod entry_tests;
#[cfg(test)]
mod refocus_tests;
#[cfg(test)]
mod tests;
