// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! Draws public ManyUI documents in a desktop window (MUI-053).
//!
//! The permissive desktop backend of ManyUI-rs: the documents
//! `manyui-raster` draws for Linux KMS, in a `winit` window on Wayland or
//! X11, presented with `softbuffer`. The renderer is the same; only the
//! platform changes (design `desktop-backend.md`).
//!
//! The crate also builds for macOS and Windows (MUI-060), which are not
//! qualified (PF-03): the tests have run once on a Mac, all passing but
//! the licence check, which needs `cargo-deny`; none has run on Windows.
//! The eight manual window checks ran once on a Mac (macOS 26.6.2,
//! arm64, Retina, French keyboard, debug build, revision `3fa8d64`):
//!
//! 1. memory: 174 MB at open, 185 MB after the checks, about 1 % CPU; a
//!    peak of 1015 MB within the first 44 s, not exceeded later, cause
//!    unknown, `MALLOC_LARGE` 127 MB (ticket);
//! 2. Retina sharpness: ok;
//! 3. a held arrow, Cmd+Tab, release, return: ok;
//! 4. Cmd+S then Cmd+F: ok;
//! 5. the dead key ^ then e: ok;
//! 6. Cmd+V twice, with text from another application: ok;
//! 7. VoiceOver in the list: ok;
//! 8. Cmd+Q: ok.
//!
//! Not tried: a release build, an input method (Japanese, say), several
//! screens, an Intel Mac. Checks 3 and 4 are being redone on the
//! revision with `main`'s key queue, which changes how keys wait for a
//! frame. There, Primary is Cmd on macOS ([`Platform`]), Option types
//! text, and there is no pen input (PF-10).
//!
//! # Drawn is not presented
//!
//! A [`Surface`] draws through a [`manyui_raster::ControllerGate`]. A frame
//! counts as presented only once `softbuffer` returned `Ok` for the buffer
//! holding it; only then is its token acknowledged and are its pointer
//! targets the ones clicks hit. Keys and clicks act on the frame presented,
//! never on one drawn and not yet shown (MUI-022, MUI-052). On a desktop,
//! `Ok` means the buffer was committed to the compositor.
//!
//! # Keys and pointer
//!
//! Keys map to the keys of the text console and KMS ([`Key`]); input-method
//! composition, synthetic keys and auto-repeated activation keys are
//! ignored (MUI-022). A press on a target focuses it; a release acts on a
//! button or a tree expander, or on a row or tile clicked twice
//! ([`manyui_raster::Clicks`]). A pen outside every drawing area is the
//! pointer (MUI-055): its tip presses and releases, and its motion
//! hovers, exactly as the mouse.
//!
//! # Text entries (MUI-048)
//!
//! `manyui-raster` draws each `Widget::TextEntry` from the document only:
//! the host owns the value, and the window never echoes a key. While an
//! entry has the focus ([`Surface::focused_entry`]), the text a key types
//! from the keyboard layout (any script, dead keys and compose included,
//! with AltGr or Option, [`decode_text`]), an input method's committed
//! text ([`Surface::commit`]), Backspace, Delete, Left, Right, Home, End,
//! Control+V (Cmd+V on macOS: a paste of the clipboard's text) and a
//! press in the box give
//! [`Input::Entry`], a relative edit checked against the document shown.
//! The application applies it to its own value and answers every edit
//! with one new revision of the screen; Enter typed while edits are
//! unanswered waits for the last answer ([`Surface::release_held`]).
//! Elsewhere keys mean what they meant before. An input method is
//! allowed only while an entry has the focus. Assistive technology can
//! set the caret and insert text, never set the value. A masked field
//! (`Widget::SecretEntry`, MUI-047) takes no key: nothing typed is ever
//! drawn, spoken or given for it.
//!
//! # Text areas (MUI-059 stage 1)
//!
//! A `Widget::TextArea` is a text entry of several lines, drawn by
//! `manyui-raster` and edited the same way, through [`Input::Entry`]:
//! [`Surface::focused_entry`] names it and [`Surface::focused_area`] says
//! it is an area. Enter inserts a line break, Tab and Shift+Tab leave it,
//! and Up, Down, Page Up, Page Down, Home and End move the caret by the
//! rows of the frame on screen, as `Caret(To(n))` bound to its revision.
//! Primary+V pastes the clipboard's plain text as one or more inserts,
//! one per presented frame, what is typed meanwhile waiting behind them;
//! Primary+C copies the whole value, and Primary+Enter is the screen's
//! OK on a screen marked `with_ok()` (TA-23), and nothing elsewhere. An
//! input method's candidates go by the caret the renderer drew.
//! Selections, undo and marks come in stage 2: their keys give nothing.
//!
//! # Show, then act (KG-01, KG-08a..d)
//!
//! A new screen opens at the top, whatever has the focus, and starts on
//! the document's initial focus when it names one (MUI-075,
//! [`manyui_core::Document::with_initial_focus`]). Enter and OK act
//! on the list's cursor only once the person has seen it: a first press
//! on a cursor the frame on screen did not draw whole in view only scrolls
//! it into view, and a first press on a cursor a new revision moved by
//! itself (the choice it was on became unavailable) only confirms it;
//! both give [`Input::Redraw`], and the next press, once a frame shows
//! the cursor, acts. The arrows, Tab, the wheel and a click on a choice
//! acknowledge it. A host that keeps the selection itself says why its
//! focus changed ([`Surface::show_focused_by`], [`FocusCause`]), and one
//! that acts on its own keys asks [`Surface::can_act_on_choice`] first.
//!
//! # Trees, tables and tiles
//!
//! `manyui-raster` draws them and its controller keeps their focus
//! (MUI-024 to MUI-031): keys and clicks on them give
//! [`Input::Intent`], an intent already checked against the document
//! shown. Navigation (select, need) flows freely; activation, toggles,
//! sorting and zooming out act only on a focus that a presented frame drew
//! whole and in view. While one has the focus it also takes Left and
//! Right, `s` and `S` on a table, and Backspace on tiles
//! ([`Surface::key`]). Tiles are laid out by the host for
//! [`Surface::tiles_size`]. When the revision answering a `need` holds the
//! row it asked for, the focus goes there, and [`Surface::release_held`],
//! called after every frame presented, gives that row's select once a
//! frame has shown it (MUI-026, MUI-027).
//!
//! # Commands and the row menu (MUI-068)
//!
//! A screen may declare commands on its rows and tiles
//! (`Document::with_item_commands`), standard commands
//! (`Document::with_standard_commands`: Copy, Cut, Paste, Undo, Back,
//! Forward) and shortcuts for its actions (`Document::with_shortcut`).
//! The window decodes every key of the shortcut vocabulary with Control
//! (Cmd on macOS), Alt and Shift ([`decode_command`], [`Platform`]), and
//! [`Surface::key`] gives the checked intent a key is bound to, never the
//! key: [`Input::Command`] for a command, [`Input::Select`] for an
//! action, [`Input::Intent`] for Back and Forward. `manyui-raster` routes
//! a command key with the core's `route_shortcut`, as the text console
//! does, on the platform's keys ([`Platform::key_platform`]): on the frame
//! presented and the focus drawn; a key held down acts once, since no
//! auto-repeat names a command (IA-15), and a second press gives nothing
//! until the host's next revision (MK-12a); held while edits are in
//! flight, and in a text entry only with Control or Alt, or as a function
//! key alone. Ctrl+C is Copy, never Interrupt, on a screen that
//! declares Copy; Ctrl+Q always interrupts.
//!
//! Shift+F10, the Menu key, a right click (Ctrl+click on macOS,
//! [`Surface::secondary_button`]) and assistive technology's
//! `ShowContextMenu` open the menu of a row or tile, which
//! `manyui-raster` draws in the frame and gives to AccessKit as a menu
//! of menu items, each with its shortcut ([`access::Commands`]). The
//! mouse's Back and Forward buttons are Back and Forward
//! ([`Surface::standard_button`]).
//!
//! # Layout regions (MUI-070)
//!
//! A document whose regions the host marks (`Document::with_regions`) is
//! arranged by `manyui-raster` under the desktop's rule: side by side from
//! 960 logical pixels, `Main` keeping 320, one region at a time below,
//! the others named by the region bar. F6 and Shift+F6 move between
//! regions ([`Key::NextRegion`]). The person resizes a sidebar by dragging
//! its splitter, with Left and Right once a click focused it, or through
//! assistive technology, and collapses it with a double click or Enter;
//! each move gives [`Input::Split`] once, checked against the document
//! shown, which the host may keep and give back as a `SplitHint`. A
//! resize keeps the sidebars' widths and sends nothing. Each region is an
//! AccessKit landmark named by its label, each splitter a `Splitter` with
//! its width as value ([`access`]).
//!
//! # Footnote and clipboard
//!
//! [`Surface::set_footnote`] puts a line of the host's under every screen
//! (its keys, say); [`Surface::copy_text`] copies public text to the
//! system clipboard ([`clipboard::SystemClipboard`], feature `clipboard`).
//!
//! # Public screens only
//!
//! A document with a `Slot` is refused ([`ShowError::OnScreenOnly`]) and no
//! `PrivateView` is ever taken: a compositor copies client buffers, so the
//! wiping guarantees of MUI-050 cannot hold in a window. A frame the
//! renderer cannot draw whole is refused ([`DrawError::Refused`]).
//!
//! # Text in both directions (MUI-057)
//!
//! Public text is drawn in both directions and shaped (Latin, Greek,
//! Cyrillic, Arabic, Hebrew), each field as its own bidirectional
//! isolate, and control characters are drawn as visible escapes. A
//! character none of the embedded fonts has a glyph for (CJK, emoji) is
//! drawn as the host chose, with no default: [`Surface::new`] and
//! [`WindowOptions::new`] take a [`MissingGlyphs`]. Most screens choose
//! [`MissingGlyphs::Replace`], one U+FFFD per grapheme cluster; a screen
//! where a replaced character could mislead, such as a destructive
//! confirmation, chooses [`MissingGlyphs::Refuse`] (also
//! [`Surface::set_missing_glyphs`] for one screen): the frame is refused,
//! and the refusal names the script and the offset, never the text.
//!
//! A document whose base direction is right to left is laid out mirrored
//! by `manyui-raster` (UT-20): texts end at the right edge, the buttons
//! stand at the bottom left with OK leftmost, and the scroll bar is on the
//! left; instruments stay physical. The window hard-codes no side: clicks
//! are hit-tested against the frame's targets, the input method's area
//! is the caret the frame drew and assistive technology's bounds are the nodes',
//! all from the same mirrored layout.
//!
//! # Assistive technology
//!
//! Each frame drawn comes with its accessibility tree
//! ([`manyui_raster::AccessTree`]); the surface publishes it only once the
//! frame is presented ([`Surface::accessibility`]) and the window gives it
//! to AccessKit (AT-SPI on Linux, NSAccessibility on macOS, UI
//! Automation on Windows) after every presented frame, focus
//! following the controller's ([`access`]). What assistive technology asks
//! (focus, click, expand, collapse, scroll into view, show a row's menu)
//! goes through the same gate as keys and clicks
//! ([`Surface::access_action`]).
//!
//! # Pen input (MUI-055)
//!
//! On Wayland, the window binds the compositor's tablet protocol
//! (`tablet-v2`) on `winit`'s own connection and reports pen events over
//! the drawing areas of the frame on screen to
//! [`Application::pen`] ([`pen`]): positions in window pixels and in the
//! area's own coordinates, pressure, tilt, distance, buttons and frames.
//! A pen event is input to the host, never an intent: it activates
//! nothing. The host keeps the strokes and shows them in its next
//! document. No pen input on X11, macOS or Windows (MUI-060 PF-10).
//!
//! A host that shows a new document on each pen event turns the stroke
//! cache on ([`WindowOptions::stroke_cache`], or
//! [`Surface::set_stroke_cache`]): the renderer then keeps the pixels of
//! the strokes already drawn, for up to [`MAX_STROKE_CACHE_AREAS`] drawing
//! areas, and paints only the stroke being drawn, each frame still
//! byte-identical to a full repaint.
//!
//! # Not yet
//!
//! No About screen and no page keys of its own. The text an input method
//! composes is not drawn at the caret (only its committed text is an
//! edit), as `manyui-raster` does not draw it yet.
//! No network, no files, no privileges: the application acts on what the
//! surface returns.
//!
//! # Fonts
//!
//! `manyui-raster` embeds Noto Sans, Noto Sans Arabic and Noto Sans Hebrew
//! under the SIL Open Font License 1.1: ship every notice of
//! [`manyui_raster::FONT_NOTICES`] (each family's directory under `fonts/`
//! and its `OFL.txt`) with any binary.

pub mod access;
pub mod clipboard;
pub mod damage;
pub mod keys;
pub mod pen;
mod pointer;
pub mod scale;
mod surface;
pub mod theme;
pub mod wheel;
mod window;

pub use access::{AccessAction, AccessBridge, AccessLabels, Commands, Instruments, Locale};
pub use clipboard::{Clipboard, CopyError, UnsupportedText};
pub use keys::{
    decode, decode_command, decode_text, CaretKey, CommandKey, Key, KeyEvent, KeyFilter, Platform,
};
pub use pen::{PenEvent, PenPosition};
pub use surface::{
    Collection, DrawError, Fit, Input, PlatformError, PresentError, PresentTarget, Presented,
    ShowError, Surface, FOOTNOTE_ID,
};
pub use theme::{contrast, text_on, Scheme, Theme};
pub use window::{run, Application, Control, RunError, WindowOptions};

pub use manyui_raster::{FocusCause, MissingGlyphs, StrokeCacheStats, MAX_STROKE_CACHE_AREAS};

/// The documents and labels.
pub use manyui_core;
/// The renderer, for its colours, targets and errors.
pub use manyui_raster;
