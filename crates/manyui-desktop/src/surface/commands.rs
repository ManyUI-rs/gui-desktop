// SPDX-FileCopyrightText: 2026 ManyUI-rs contributors
// SPDX-License-Identifier: MIT

//! The commands a document declares (MUI-068), as the window's keys and
//! buttons give them: shortcuts, standard commands and the row menu.
//!
//! `manyui-raster` routes them, with `manyui-core`'s `route_shortcut`, as
//! `manyui-tui` does, under the same guards: the surface sends a key of
//! the shortcut vocabulary as `RasterKey::Shortcut`, Back's and Forward's
//! own keys (Alt+Left and Alt+Right, Cmd+[ and Cmd+] on macOS) as
//! `RasterKey::Standard`, and the mouse's Back and Forward buttons as
//! `RasterKey::StandardButton`, through the gate, with the renderer's
//! platform ([`Platform::key_platform`]). What stays the window's, as only
//! it knows the keys:
//!
//! - which keys name a command at all ([`binds`]), with the core's rule
//!   (`manyui_core::ShortcutBindings`, through
//!   `manyui_raster::shortcut_bindings` with the renderer's platform,
//!   MK-16a) and the focus of the state keys act on: the screen's keys,
//!   not only the focused widget's, so that a key another widget binds
//!   gives nothing rather than another meaning; never a letter or digit
//!   alone of a standard command the row menu does not list (IA-13); in a
//!   text entry, only an action's key that acts there, every other key
//!   falling to the entry (MK-16, MK-17); nothing on a screen where no
//!   command acts (MK-06). A key the screen shown binds to nothing keeps
//!   the meaning [`crate::keys::decode`] gives it, such as Delete for the
//!   application or a letter for the list;
//! - on a screen that declares Copy, the platform's Copy key is Copy and
//!   never Interrupt (SC-06), and nothing where the screen does not bind
//!   it, in a text entry; Ctrl+Q always interrupts;
//! - nothing while an input method composes (MK-17);
//! - nothing while the row menu is open, whose keys are its own (CM-17):
//!   the key is not sent at all, since the renderer would count it as a
//!   move and refuse the menu's next Enter until a redraw.
//!
//! The renderer gives at most one checked intent, never the key (MK-01):
//! an action's shortcut selects its choice (MUI-051); on the focused tree,
//! table or tiles, an item command's gives its `CommandIntent` on the
//! focused row, a standard command's: Copy and Cut on the focused row,
//! Paste and Undo on the widget, Back and Forward as `ItemAction::Back`
//! and `ItemAction::Forward`. It gives nothing, and the surface
//! [`Input::Ignored`] and a redraw, for what it refuses:
//!
//! - a key the platform does not receive (`manyui_raster::receivable`: on
//!   macOS Cmd+H, Cmd+M, and Option with a letter or digit, MK-12);
//! - a letter or digit alone the core refuses on this screen, beside
//!   literal or untrusted text (IA-13), and a key bound on another widget
//!   than the focused one;
//! - a second outcome on one revision, a menu entry chosen included: once
//!   one is given, further presses give nothing until a new revision, or,
//!   without revisions, another document, is shown (MK-12a). A key held
//!   down acts once in any case: the window drops its auto-repeats, which
//!   never name a command (IA-15);
//! - a command on a focused row or tile no frame drew whole in view: that
//!   row is first scrolled into view, and the next press acts (CM-05).
//!
//! As every key, a command acts only on the frame presented, with no key
//! taken since (IA-15): otherwise the gate refuses it
//! ([`Input::Refused`]). A key the renderer refused counts as such a key,
//! a move: the next action waits for the redraw. While edits are in
//! flight a command is held, the latest only, and given once they are
//! answered ([`Surface::release_held`], MK-03). Select all gives nothing
//! until MUI-069.

use manyui_core::{has_menus, Document, Shortcut, ShortcutFocus, StandardCommand};
use manyui_raster::{receivable, shortcut_bindings, standard_key, KeyPlatform, RasterKey, Target};

use super::{Input, Surface};
use crate::access::Commands;
use crate::keys::{CommandKey, Platform};

impl Surface {
    /// The platform whose keys the window decodes ([`Platform::current`]
    /// by default): which shortcuts the surface receives
    /// ([`Self::receivable`]), how the renderer routes them and which hints
    /// it draws and assistive technology is given ([`Self::commands`]).
    #[must_use]
    pub fn platform(&self) -> Platform {
        self.platform
    }

    /// Decode, route and hint keys as `platform` does, from the next frame
    /// presented, which the renderer draws with its keys: for a host that
    /// builds its [`crate::KeyEvent`]s itself, or a test.
    pub fn set_platform(&mut self, platform: Platform) {
        if platform != self.platform {
            self.platform = platform;
            if let Some(renderer) = &mut self.renderer {
                renderer.set_key_platform(platform.key_platform());
            }
            self.redraw = true;
        }
    }

    /// Whether the window receives `shortcut` on this surface's platform
    /// (MUI-068 MK-12, IA-16), as `manyui_raster::receivable` says: one it
    /// does not receive is never routed, and a host showing its own hints
    /// leaves its hint out.
    #[must_use]
    pub fn receivable(&self, shortcut: &Shortcut) -> bool {
        receivable(self.platform.key_platform(), shortcut)
    }

    /// What the document drawn on screen declares of commands, for
    /// assistive technology (MK-21 to MK-23): published with
    /// [`Self::accessibility`] and dropped with it, as
    /// [`crate::access::AccessBridge::update_with_commands`] takes it.
    #[must_use]
    pub fn commands(&self) -> Option<&Commands> {
        self.commands.as_ref()
    }

    /// A secondary press (MUI-068 CM-03): the right button, or Ctrl with
    /// the primary button on macOS. On a row or tile of the frame on
    /// screen, on a screen with a row menu, it focuses that item and opens
    /// its menu; with the menu open, it closes it. Anywhere else, and on a
    /// screen without row menus, it does nothing at all (CM-20), nor while
    /// a paste into a text area is under way or keys wait, as
    /// [`Self::button`].
    pub fn secondary_button(&mut self) -> Input {
        if !self.document().is_some_and(has_menus) || self.keys_wait() {
            return Input::Ignored;
        }
        let target = self.pointed();
        if !self.menu && !matches!(target, Some(Target::Item { .. })) {
            return Input::Ignored;
        }
        self.queued = None;
        let key = self.clicks.secondary(target);
        key.map_or(Input::Ignored, |key| self.handle(key))
    }

    /// The mouse's Back or Forward button (MUI-068 SC-05, SC-09a): Back's
    /// or Forward's intent (`ItemAction::Back`, `ItemAction::Forward`) on
    /// the focused tree, table or tiles that declares it, else on the one
    /// widget of the body that does, whatever has the focus, a text entry
    /// included (SC-09), as the core routes it
    /// (`manyui_core::route_standard`, in the renderer). Under the guards
    /// of a shortcut (see [`Self::key`]), and never while an input method
    /// composes or the row menu is open. Any other command, and a command
    /// no tree, table or tiles of the body declares, or on a screen where
    /// no command acts, is [`Input::Ignored`].
    pub fn standard_button(&mut self, command: StandardCommand) -> Input {
        // A button no widget of the body declares never reaches the gate:
        // the renderer would give nothing, but the gate would count it as
        // a key taken, so that the next action waits for a redraw, and
        // while edits are in flight the renderer would hold it in place of
        // a held Enter or shortcut (MK-03). Whether one declares it is the
        // core's, as for Alt+Left and Alt+Right, whatever has the focus.
        let Some(document) = self.document() else {
            return Input::Ignored;
        };
        let bindings = shortcut_bindings(document, self.platform.key_platform());
        let declared = bindings.binds_standard(ShortcutFocus::Elsewhere, command);
        if !declared || self.menu || self.keys.composing() {
            return Input::Ignored;
        }
        self.queued = None;
        self.clicks.reset();
        self.route(RasterKey::StandardButton(command))
    }

    /// What `command`, a key accepted as a command key, gives when the
    /// screen shown binds it; `None` when it does not, and the key keeps
    /// the meaning [`crate::keys::decode`] gives it.
    pub(super) fn command_key(&mut self, command: CommandKey) -> Option<Input> {
        let document = self.document()?;
        let key = match command {
            CommandKey::Menu => {
                // Only on a row or tile of a screen with a row menu (CM-03,
                // CM-20); while the menu is open, its own keys act (CM-17).
                if !has_menus(document) || self.focused_item().is_none() {
                    return None;
                }
                if self.menu {
                    return Some(Input::Ignored);
                }
                self.queued = None;
                self.clicks.reset();
                return Some(self.handle(RasterKey::Menu));
            }
            _ if !self.screen_binds(command) => return None,
            // Every key is the open menu's (CM-17).
            _ if self.menu => return Some(Input::Ignored),
            CommandKey::Shortcut(shortcut) => RasterKey::Shortcut(shortcut),
            CommandKey::Standard(command) => RasterKey::Standard(command),
        };
        self.queued = None;
        self.clicks.reset();
        Some(self.route(key))
    }

    /// Whether the screen shown binds `command` with the focus of the
    /// state keys act on, on this surface's platform ([`binds`]).
    pub(super) fn screen_binds(&self, command: CommandKey) -> bool {
        let platform = self.platform.key_platform();
        self.document()
            .is_some_and(|document| binds(document, self.shortcut_focus(), command, platform))
    }

    /// Where the focus is in the state keys act on, as the core reads it
    /// for the bindings: the focused text entry, else the focused row or
    /// tile, else elsewhere. Only whether a text entry has the focus
    /// changes what the screen binds; the renderer routes a key with its
    /// own focus.
    fn shortcut_focus(&self) -> ShortcutFocus<'_> {
        if self.entry.is_some() {
            return ShortcutFocus::Entry;
        }
        match self.focused_item() {
            Some((widget, item)) => ShortcutFocus::Collection {
                widget,
                item: Some(item),
            },
            None => ShortcutFocus::Elsewhere,
        }
    }

    /// Whether `command` is the platform's Copy key on a screen that
    /// declares Copy, where Ctrl+C is Copy and never Interrupt (SC-06).
    pub(super) fn copies(&self, command: CommandKey) -> bool {
        let copy = standard_key(self.platform.key_platform(), StandardCommand::Copy);
        let declared = self
            .document()
            .is_some_and(|document| declares(document, StandardCommand::Copy));
        declared && copy.is_some_and(|copy| command == CommandKey::Shortcut(copy))
    }

    /// `key`, a command, through the gate; see the module's documentation.
    /// What the renderer refuses is a navigation, which may scroll the
    /// focused row into view (CM-05): it is drawn again, and gives
    /// [`Input::Ignored`].
    fn route(&mut self, key: RasterKey) -> Input {
        match self.handle(key) {
            Input::Redraw => Input::Ignored,
            input => input,
        }
    }
}

/// Whether `document` binds `command` with the focus at `focus`, on
/// `platform` (MUI-068 MK-16, MK-16a): the core's rule
/// (`manyui_core::ShortcutBindings`) with the renderer's keys of the
/// standard commands (`manyui_raster::shortcut_bindings`). A key of the
/// shortcut vocabulary: an action's, an item command's, the host's key or
/// `platform`'s of a standard command declared, of the whole screen; in a
/// text entry, only an action's key that acts there. Back's and Forward's
/// own keys: once a tree, table or tiles of the body declares the
/// command, whichever widget has the focus, never in a text entry. None
/// on a screen where no command acts, and never the menu key, which the
/// surface checks itself.
pub(super) fn binds(
    document: &Document,
    focus: ShortcutFocus<'_>,
    command: CommandKey,
    platform: KeyPlatform,
) -> bool {
    let bindings = shortcut_bindings(document, platform);
    match command {
        CommandKey::Shortcut(shortcut) => bindings.binds(focus, &shortcut),
        CommandKey::Standard(command) => bindings.binds_standard(focus, command),
        _ => false,
    }
}

/// Whether a widget of `document` declares the standard command
/// `command`: for Copy, where Ctrl+C is never Interrupt (SC-06), on the
/// screen whatever has the focus.
fn declares(document: &Document, command: StandardCommand) -> bool {
    document
        .standard_command_marks()
        .iter()
        .flat_map(|(_, declarations)| declarations)
        .any(|declared| declared.command == command)
}
