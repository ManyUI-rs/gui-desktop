// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! Public text the application puts in the system clipboard, such as a
//! path or an ID ([`crate::Surface::copy_text`]).
//!
//! Only public text (MUI-018), on the person's request: never a secret or
//! on-screen-only content, which would stay in the clipboard. Text with a
//! control character or a bidirectional formatting character is refused
//! ([`is_public_text`], `manyui-core`'s, every front end's rule): what
//! lands in the clipboard is what the person read. The window's clipboard is
//! [`SystemClipboard`] (feature `clipboard`, on by default): Wayland's
//! data-control protocol where the compositor offers it, else X11; the
//! general pasteboard on macOS; the Windows clipboard.
//!
//! Control+V (Cmd+V on macOS) in a focused text entry reads the clipboard's text
//! ([`Clipboard::text`]) and pastes it as one insert (MUI-048 §4); it is
//! read on that key only, and only for a text entry, whose value is
//! public: never for a masked field, which takes no key (MUI-047), nor a
//! private view, which a window never shows. In a focused text area
//! (MUI-059), it is pasted as the inserts of `manyui_raster::paste_keys`,
//! and Control+C (Cmd+C) copies the area's whole value, its line breaks
//! included (LF, CR LF on Windows), which [`Clipboard::set_text`] is then
//! given.

pub use manyui_core::is_public_text;

/// The platform did not take the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipboardFailed;

/// Where copied text goes: the system clipboard, or memory in tests.
pub trait Clipboard {
    /// Replace the clipboard's contents with `text`, already checked
    /// public: one line, or a text area's lines (MUI-059).
    ///
    /// # Errors
    ///
    /// When the platform did not take it.
    fn set_text(&mut self, text: &str) -> Result<(), ClipboardFailed>;

    /// The clipboard's text, for a paste into the focused text entry
    /// (MUI-048 §4), as the platform gives it: the controller turns its
    /// line breaks into spaces and removes its other controls. By default
    /// none: a clipboard that only copies.
    ///
    /// # Errors
    ///
    /// When the clipboard holds no text or the platform gives none.
    fn text(&mut self) -> Result<String, ClipboardFailed> {
        Err(ClipboardFailed)
    }
}

/// Why nothing was copied. Never contains the text.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyError {
    /// The text holds a control character (a line break included) or a
    /// bidirectional formatting character.
    Text,
    /// No clipboard: the surface has none, or the platform offers none.
    Unavailable,
    /// The platform refused the text.
    Failed,
}

/// Text holds a control or bidirectional formatting character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnsupportedText;

/// The desktop's clipboard, opened on first use and kept open: on X11 and
/// Wayland the copying program serves the text for as long as it runs.
#[cfg(feature = "clipboard")]
#[derive(Default)]
pub struct SystemClipboard {
    open: Option<arboard::Clipboard>,
}

#[cfg(feature = "clipboard")]
impl SystemClipboard {
    /// A clipboard not opened yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

#[cfg(feature = "clipboard")]
impl std::fmt::Debug for SystemClipboard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SystemClipboard")
            .field("open", &self.open.is_some())
            .finish()
    }
}

#[cfg(feature = "clipboard")]
impl Clipboard for SystemClipboard {
    fn set_text(&mut self, text: &str) -> Result<(), ClipboardFailed> {
        let mut clipboard = match self.open.take() {
            Some(clipboard) => clipboard,
            None => arboard::Clipboard::new().map_err(|_| ClipboardFailed)?,
        };
        // On failure it is opened again next time: the connection may be
        // gone.
        clipboard.set_text(text).map_err(|_| ClipboardFailed)?;
        self.open = Some(clipboard);
        Ok(())
    }

    fn text(&mut self) -> Result<String, ClipboardFailed> {
        let mut clipboard = match self.open.take() {
            Some(clipboard) => clipboard,
            None => arboard::Clipboard::new().map_err(|_| ClipboardFailed)?,
        };
        // Kept open whatever the result: an empty clipboard is no lost
        // connection, and on X11 dropping it would drop what this program
        // copied.
        let text = clipboard.get_text().map_err(|_| ClipboardFailed);
        self.open = Some(clipboard);
        text
    }
}
