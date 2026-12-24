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

use manyui_core::{Document, Labels, Select, Widget};
use manyui_raster::{
    Clicks, ControllerGate, FontError, Fonts, FrameToken, GateError, GraphicalRenderer, PixelRect,
    RasterKey, RasterOutcome, Scale, Target, Targets,
};

use crate::damage::{copy_rects, DamageHistory};
use crate::keys::{Key, KeyEvent, KeyFilter};
use crate::scale::physical_mm;
use crate::theme::Theme;
use crate::wheel::Wheel;

/// Lines of body text assumed before any frame is presented.
const DEFAULT_LINE: u32 = 24;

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
    /// OK on a screen without choices (MUI-052): the application's Enter.
    Confirm,
    /// Escape, or the Back button: leave the screen.
    Cancel,
    /// Control+C or Control+Q.
    Interrupt,
    /// A key the controller does not take: Left, Right, Backspace or a
    /// letter. The application's.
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
    /// The frame drawn on the canvas and not yet presented.
    pending: Option<(FrameToken, Targets)>,
    /// The targets of the frame on screen.
    shown: Option<Targets>,
    /// The canvas holds a frame that must not be shown: present the
    /// background instead.
    blank: bool,
    history: DamageHistory,
    clicks: Clicks,
    keys: KeyFilter,
    wheel: Wheel,
    pointer: Option<(u32, u32)>,
    redraw: bool,
}

impl std::fmt::Debug for Surface {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // No document text.
        f.debug_struct("Surface")
            .field("theme", &self.theme)
            .field("window", &self.window)
            .field("presented", &self.shown.is_some())
            .finish_non_exhaustive()
    }
}

impl Surface {
    /// A surface with `theme`, without a size or a document yet.
    ///
    /// # Errors
    ///
    /// When the embedded font cannot be read.
    pub fn new(theme: Theme) -> Result<Self, FontError> {
        Ok(Self {
            fonts: Fonts::noto_sans()?,
            theme,
            product: None,
            window: None,
            renderer: None,
            gate: None,
            pending: None,
            shown: None,
            blank: true,
            history: DamageHistory::new(),
            clicks: Clicks::new(),
            keys: KeyFilter::new(),
            wheel: Wheel::new(),
            pointer: None,
            redraw: true,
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
        self.new_screen(&document);
        let result = match &mut self.gate {
            Some(gate) => gate.replace_document_focused(document, focus),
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

    /// The window lost or gained focus, or what is on screen is otherwise
    /// unknown: keys and clicks close until a frame is presented.
    pub fn invalidate(&mut self) {
        if let Some(gate) = &mut self.gate {
            gate.invalidate();
        }
        self.pending = None;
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
                self.pending = Some((token, renderer.targets().clone()));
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
            self.invalidate();
            return Err(PresentError::Platform);
        }
        if self.blank {
            self.shown = None;
            return Ok(Presented::Background);
        }
        let Some((token, targets)) = self.pending.take() else {
            return Ok(Presented::Again);
        };
        // The frame is on screen: clicks are tested against what it drew.
        self.shown = Some(targets);
        let Some(gate) = &mut self.gate else {
            return Ok(Presented::Again);
        };
        match gate.presented(token) {
            Ok(()) => Ok(Presented::Frame),
            Err(error) => {
                self.redraw = true;
                Err(PresentError::Gate(error))
            }
        }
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

    /// A key event of the window. Releases, synthetic keys, keys during
    /// composition and repeats of keys that are not navigation keys are
    /// ignored (MUI-022).
    pub fn key(&mut self, event: KeyEvent) -> Input {
        let Some(key) = self.keys.accept(event) else {
            return Input::Ignored;
        };
        self.clicks.reset();
        match key.raster() {
            Some(raster) => self.handle(raster),
            None => Input::Key(key),
        }
    }

    /// The input method's state: `true` while it composes. Keys are
    /// ignored meanwhile.
    pub fn set_composing(&mut self, composing: bool) {
        self.keys.set_composing(composing);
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
        match gate.handle(key) {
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
                _ => {
                    self.redraw = true;
                    Input::Redraw
                }
            },
            Err(error) => Input::Refused(error),
        }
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
        }
    }

    fn after_show(&mut self) {
        self.pending = None;
        self.redraw = true;
    }

    /// A new canvas for the window's size, theme and product: nothing of
    /// the old one is on screen any more as far as keys are concerned.
    fn rebuild(&mut self) {
        self.renderer = self.window.and_then(|(width, height, scale_factor)| {
            GraphicalRenderer::new(
                self.fonts,
                self.theme.style(self.product.clone()),
                width,
                height,
                physical_mm(width, height, scale_factor),
            )
            .ok()
        });
        self.history.reset();
        self.shown = None;
        let size = self.size();
        self.pointer = self
            .pointer
            .filter(|(x, y)| size.is_some_and(|(width, height)| *x < width && *y < height));
        self.blank = true;
        self.invalidate();
    }
}

fn from_gate(error: GateError) -> ShowError {
    match error {
        GateError::UnknownChoice => ShowError::UnknownChoice,
        _ => ShowError::Exhausted,
    }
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
mod tests;
