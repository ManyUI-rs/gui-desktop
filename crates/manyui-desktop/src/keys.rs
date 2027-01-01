// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT
//
// Ported from manyui-slint keys.rs (gui-slint c6f3072), relicensed under
// MIT by its sole author Sébastien Celles on 2026-12-24.

//! The window's keys, decoded to what they mean on a screen (MUI-022).
//!
//! The same keys as the text console and KMS: the arrows, Page Up and
//! Down, Home and End move or scroll; Enter activates; Tab and Shift+Tab
//! move between zones; Escape cancels; Control+C or Control+Q interrupts,
//! on macOS too, where Cmd+Q is the system's Quit. In a public text entry
//! or a text area, Control+C on a PC is Copy instead (see below).
//! On a screen with layout regions (MUI-070), F6 and Shift+F6 move to the
//! next and previous region, never on auto-repeat (LR-22); Control+F6 is
//! left to the platform (LR-24).
//! Backspace, Delete, Left, Right, Control+V (Cmd+V on macOS, MUI-060
//! PF-05) and letters are the application's: the graphical controller
//! does not take them ([`Key::raster`] is `None`).
//!
//! While a text entry has the focus (MUI-048 §4), the text a key types,
//! from the keyboard layout ([`decode_text`], any script, with AltGr or,
//! on macOS, Option: text, never a shortcut, MUI-060 PF-06), is an insert,
//! and Backspace, Delete, Left, Right, Home, End and Control+V are edits
//! of that entry (see [`crate::Surface::key`]). Primary+C copies its whole
//! value (SC-06a (draft)): on a PC, Control+C is Copy there and never
//! Interrupt, whether or not the screen declares Copy, and Control+Q still
//! interrupts; on macOS, Cmd+C copies and Control+C still interrupts. In a
//! document holding a `SecretEntry` anywhere, no field is copied and
//! Control+C stays Interrupt, even in a public entry or a text area
//! (MK-06), as the surface decides; a masked field itself never takes a
//! key. Enter there answers only a
//! screen marked `with_ok()`, as OK does, and otherwise selects nothing
//! (MUI-052); Escape, Tab and the other keys keep their meaning. Outside an
//! entry nothing changes: the
//! text a key types is not used, and its letters stay [`Key::Letter`].
//!
//! While a text area has the focus (MUI-059 stage 1), the text a key
//! types and Enter insert, Backspace, Delete, Left and Right edit, Up,
//! Down, Page Up, Page Down, Home and End (the visual row's ends) go to the
//! renderer, which computes the caret's new place from the frame on
//! screen, Primary+Home and Primary+End go to the start and end of the
//! value, Primary+V pastes and Primary+C copies the whole value (see
//! [`crate::Surface::key`]). Primary+Enter ([`Key::PrimaryEnter`]) never
//! inserts a line break: it is the screen's OK on a screen marked
//! `with_ok()` (TA-23), as Enter is in a text entry. The keys of the
//! selection and the history give nothing yet (TA-60): Shift with a caret
//! key ([`Key::ShiftCaret`]), Primary+A, Primary+X, Primary+Z, Primary+Y.
//!
//! A key the person did not mean for the screen shown never acts: key
//! releases, keys sent while an input method composes, keys the platform
//! synthesises on focus, and auto-repeats of any key that is not a
//! navigation key (Enter held down never activates the next screen) are
//! all dropped ([`KeyFilter`]). In a text entry, Backspace, Delete and the
//! text typed repeat, as in any text field; Control+V does not.
//!
//! A key may also name a command the document declares (MUI-068): a
//! shortcut, a standard command's key or the row menu's key
//! ([`decode_command`], [`CommandKey`]), on the desktop [`Platform`]. The
//! surface gives what the screen shown binds to it, and the key keeps the
//! meaning [`decode`] gives it otherwise (see [`crate::Surface::key`]).
//! Neither a release, a synthetic key, a key during composition nor an
//! auto-repeat ever names a command (MUI-061 IA-15).

mod command;

pub use command::{decode_command, CommandKey, Platform};

use manyui_core::{CaretMove, ShortcutKey, TextEdit};
use manyui_raster::RasterKey;
use winit::keyboard::{Key as WinitKey, ModifiersState, NamedKey};

/// What a key asks for. More variants may come: match with a wildcard arm.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Page Up.
    PageUp,
    /// Page Down.
    PageDown,
    /// Home.
    Home,
    /// End.
    End,
    /// Enter, or the keypad's Enter.
    Activate,
    /// Tab: the next zone.
    NextZone,
    /// Shift+Tab: the previous zone.
    PreviousZone,
    /// Backspace: the application's (zoom out, go up); in a text entry,
    /// delete back.
    Back,
    /// Delete: the application's; in a text entry, delete forward.
    Delete,
    /// Control+V, Cmd+V on macOS (Primary+V, MUI-060 PF-05): the
    /// application's; in a text entry, paste the clipboard's text
    /// (MUI-048 §4).
    Paste,
    /// Escape: leave the screen.
    Cancel,
    /// F6: the next layout region (MUI-070 LR-18); nothing on a screen
    /// without regions.
    NextRegion,
    /// Shift+F6: the previous layout region.
    PreviousRegion,
    /// Control+C or Control+Q, on macOS too: leave the program. In a
    /// public text entry or a text area on a PC, Control+C is read as
    /// Copy by the surface instead (SC-06a (draft)), but in a document
    /// holding a `SecretEntry` (MK-06).
    Interrupt,
    /// An ASCII letter typed without Control, Alt or Super, in the case
    /// typed (`s` and `S` differ, as for sorting a table). The
    /// application's: it never activates, cancels or moves focus.
    Letter(char),
    /// Primary+Enter: Control+Enter, Cmd+Enter on macOS, without Shift or
    /// Alt (MUI-059 TA-23, TA-23a). In a text area or a text entry, the
    /// screen's OK on a screen marked `with_ok()` that holds no masked
    /// field; nothing elsewhere. Never a line break, and never
    /// [`Key::Activate`]: the renderer's [`RasterKey::PrimaryEnter`], once
    /// per press ([`Key::repeats`]).
    PrimaryEnter,
    /// Primary+Home: in a text area or a text entry, the caret to the
    /// start of the value (TA-21); nothing elsewhere.
    PrimaryHome,
    /// Primary+End: in a text area or a text entry, the caret to the end
    /// of the value (TA-21); nothing elsewhere.
    PrimaryEnd,
    /// Shift with an arrow, Page Up, Page Down, Home or End: the key
    /// without Shift everywhere (the surface reads it so), but in a text
    /// area, where it would extend a selection and gives nothing until
    /// selections come (MUI-059 TA-60).
    ShiftCaret(CaretKey),
}

/// A key that moves a caret or a focus: an arrow, Page Up, Page Down, Home
/// or End ([`Key::ShiftCaret`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CaretKey {
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Page Up.
    PageUp,
    /// Page Down.
    PageDown,
    /// Home.
    Home,
    /// End.
    End,
}

impl CaretKey {
    /// The key without Shift.
    #[must_use]
    pub fn key(self) -> Key {
        match self {
            CaretKey::Up => Key::Up,
            CaretKey::Down => Key::Down,
            CaretKey::Left => Key::Left,
            CaretKey::Right => Key::Right,
            CaretKey::PageUp => Key::PageUp,
            CaretKey::PageDown => Key::PageDown,
            CaretKey::Home => Key::Home,
            CaretKey::End => Key::End,
        }
    }
}

impl Key {
    /// The graphical controller's key, or `None` for a key left to the
    /// application (Left, Right, Backspace, Delete, Control+V, letters) or
    /// to the surface's text entries (Primary+Home, Primary+End). Shift
    /// with a caret key is the key without Shift.
    #[must_use]
    pub fn raster(self) -> Option<RasterKey> {
        Some(match self {
            Key::ShiftCaret(caret) => return caret.key().raster(),
            Key::Up => RasterKey::Previous,
            Key::Down => RasterKey::Next,
            Key::PageUp => RasterKey::PageUp,
            Key::PageDown => RasterKey::PageDown,
            Key::Home => RasterKey::Top,
            Key::End => RasterKey::Bottom,
            Key::Activate => RasterKey::Activate,
            Key::PrimaryEnter => RasterKey::PrimaryEnter,
            Key::NextZone => RasterKey::NextZone,
            Key::PreviousZone => RasterKey::PreviousZone,
            Key::Cancel => RasterKey::Cancel,
            Key::Interrupt => RasterKey::Interrupt,
            Key::NextRegion => RasterKey::NextRegion,
            Key::PreviousRegion => RasterKey::PreviousRegion,
            Key::Left
            | Key::Right
            | Key::Back
            | Key::Delete
            | Key::Paste
            | Key::Letter(_)
            | Key::PrimaryHome
            | Key::PrimaryEnd => {
                return None;
            }
        })
    }

    /// Whether an auto-repeat of this key may act: navigation keys only,
    /// and never F6, a move between regions (MUI-070 LR-22), nor
    /// Primary+Enter.
    #[must_use]
    pub fn repeats(self) -> bool {
        matches!(
            self,
            Key::ShiftCaret(_)
                | Key::PrimaryHome
                | Key::PrimaryEnd
                | Key::Up
                | Key::Down
                | Key::Left
                | Key::Right
                | Key::PageUp
                | Key::PageDown
                | Key::Home
                | Key::End
                | Key::NextZone
                | Key::PreviousZone
        )
    }
}

/// Decode a pressed key with the modifiers held, on `platform`; `None`
/// for keys that mean nothing on a screen (function keys but F6, dead
/// keys, digits, punctuation, space, any key with Alt (Option), any key
/// with Control but C and Q, Control+F6 included). Paste is Primary+V
/// (MUI-060 PF-05): Control+V on a PC, where Super never means anything,
/// and Cmd+V on macOS, where Control+V and Cmd with any other key mean
/// nothing. Primary+Enter, Primary+Home and Primary+End, without Shift or
/// Alt, are [`Key::PrimaryEnter`], [`Key::PrimaryHome`] and
/// [`Key::PrimaryEnd`] (MUI-059 TA-21, TA-23); Shift with an arrow, Page Up,
/// Page Down, Home or End is [`Key::ShiftCaret`]. What a key types in a
/// text entry is [`decode_text`]'s.
#[must_use]
pub fn decode(key: &WinitKey, modifiers: ModifiersState, platform: Platform) -> Option<Key> {
    let (control, command) = (modifiers.control_key(), modifiers.super_key());
    // Super on a PC, Control with Cmd on macOS: no key of a screen.
    let foreign = match platform {
        Platform::Pc => command,
        Platform::Mac => control && command,
    };
    if modifiers.alt_key() || foreign {
        return None;
    }
    if control || command {
        if let WinitKey::Named(named) = key {
            if !platform.primary(modifiers) || modifiers.shift_key() {
                return None;
            }
            return match named {
                NamedKey::Enter => Some(Key::PrimaryEnter),
                NamedKey::Home => Some(Key::PrimaryHome),
                NamedKey::End => Some(Key::PrimaryEnd),
                _ => None,
            };
        }
        let WinitKey::Character(text) = key else {
            return None;
        };
        return match text.as_str() {
            "c" | "C" | "q" | "Q" if control => Some(Key::Interrupt),
            "v" | "V" if platform.primary(modifiers) => Some(Key::Paste),
            _ => None,
        };
    }
    let shift = modifiers.shift_key();
    match key {
        WinitKey::Named(named) => Some(match named {
            NamedKey::ArrowUp if shift => Key::ShiftCaret(CaretKey::Up),
            NamedKey::ArrowDown if shift => Key::ShiftCaret(CaretKey::Down),
            NamedKey::ArrowLeft if shift => Key::ShiftCaret(CaretKey::Left),
            NamedKey::ArrowRight if shift => Key::ShiftCaret(CaretKey::Right),
            NamedKey::PageUp if shift => Key::ShiftCaret(CaretKey::PageUp),
            NamedKey::PageDown if shift => Key::ShiftCaret(CaretKey::PageDown),
            NamedKey::Home if shift => Key::ShiftCaret(CaretKey::Home),
            NamedKey::End if shift => Key::ShiftCaret(CaretKey::End),
            NamedKey::ArrowUp => Key::Up,
            NamedKey::ArrowDown => Key::Down,
            NamedKey::ArrowLeft => Key::Left,
            NamedKey::ArrowRight => Key::Right,
            NamedKey::PageUp => Key::PageUp,
            NamedKey::PageDown => Key::PageDown,
            NamedKey::Home => Key::Home,
            NamedKey::End => Key::End,
            NamedKey::Enter => Key::Activate,
            NamedKey::Tab if shift => Key::PreviousZone,
            NamedKey::Tab => Key::NextZone,
            NamedKey::Backspace => Key::Back,
            NamedKey::Delete => Key::Delete,
            NamedKey::Escape => Key::Cancel,
            NamedKey::F6 if shift => Key::PreviousRegion,
            NamedKey::F6 => Key::NextRegion,
            _ => return None,
        }),
        WinitKey::Character(text) => {
            let mut chars = text.chars();
            match (chars.next(), chars.next()) {
                (Some(letter), None) if letter.is_ascii_alphabetic() => Some(Key::Letter(letter)),
                _ => None,
            }
        }
        WinitKey::Unidentified(_) | WinitKey::Dead(_) => None,
    }
}

/// The text a pressed key types on `platform`, from the keyboard layout
/// (`winit`'s `KeyEvent::text`, which xkb gives on Wayland and X11, and
/// AppKit on macOS): any script, dead keys and compose already committed.
/// `None` with a modifier of shortcuts held, since a shortcut types
/// nothing: Control, Alt or Super on a PC (AltGr is none of them);
/// Control or Cmd on macOS, where Option types text and is never a
/// shortcut (MUI-060 PF-06: Option+E, Option+2 type what the layout
/// gives). `None` also for text holding a control character: Enter, Tab,
/// Backspace, Delete and Escape type controls, and are keys
/// ([`decode`]). Only a focused text entry takes it (MUI-048 §4).
#[must_use]
pub fn decode_text(
    text: Option<&str>,
    modifiers: ModifiersState,
    platform: Platform,
) -> Option<String> {
    let alt = match platform {
        Platform::Pc => modifiers.alt_key(),
        Platform::Mac => false,
    };
    if modifiers.control_key() || modifiers.super_key() || alt {
        return None;
    }
    text.filter(|text| is_typed(text)).map(str::to_owned)
}

/// Whether `text` is what a key types into a field: not empty, and no
/// control character, a line break included.
fn is_typed(text: &str) -> bool {
    !text.is_empty() && !text.chars().any(char::is_control)
}

/// One key event of the window, as the platform reports it.
///
/// Its `Debug` form says whether the key typed text, never the text: a
/// key typed while a masked field is on screen may be part of a secret
/// (MUI-047, MUI-018).
#[derive(Clone, PartialEq, Eq)]
pub struct KeyEvent {
    /// The decoded key ([`decode`]); `None` for a key that means nothing.
    pub key: Option<Key>,
    /// The command key it names ([`decode_command`], MUI-068), which the
    /// surface matches against the screen's shortcuts and standard
    /// commands; `None` for none.
    pub command: Option<CommandKey>,
    /// The text it typed ([`decode_text`]), which only a focused text
    /// entry takes; `None` for none.
    pub text: Option<String>,
    /// Pressed (`true`) or released.
    pub pressed: bool,
    /// An auto-repeat of a key held down.
    pub repeat: bool,
    /// Sent by the platform, not typed: keys held when the window gained
    /// focus.
    pub synthetic: bool,
}

impl std::fmt::Debug for KeyEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeyEvent")
            .field("key", &self.key)
            .field("command", &self.command.is_some())
            .field("typed", &self.text.is_some())
            .field("pressed", &self.pressed)
            .field("repeat", &self.repeat)
            .field("synthetic", &self.synthetic)
            .finish()
    }
}

impl KeyEvent {
    /// This event with Shift and a caret key read as the caret key alone
    /// ([`Key::ShiftCaret`]): what it means outside a text area.
    #[must_use]
    pub(crate) fn unshifted(mut self) -> Self {
        if let Some(Key::ShiftCaret(caret)) = self.key {
            self.key = Some(caret.key());
        }
        self
    }
}

/// What a key does in the focused text entry (MUI-048 §4) or text area
/// (MUI-059).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum EntryKey {
    /// An edit of the entry.
    Edit(TextEdit),
    /// Paste the clipboard's text: as one insert into a text entry, as the
    /// inserts of `paste_keys` into a text area.
    Paste,
    /// Copy the whole value of the text area as plain text (TA-31).
    Copy,
    /// Nothing, and never the application's: a letter whose text an input
    /// method takes, or a repeated Control+V.
    Nothing,
}

/// Primary+C in a text entry or area, without Shift or Alt: Copy, the
/// whole value; an auto-repeat of it does nothing (a held key copies
/// once). Control+C on a PC, Cmd+C on macOS, whose Control+C is not
/// Primary and still interrupts (MUI-059 TA-31, SC-06a (draft)). The
/// surface does not read it so in a document holding a `SecretEntry`
/// (MK-06).
pub(crate) fn primary_c(event: &KeyEvent) -> Option<EntryKey> {
    let Some(CommandKey::Shortcut(shortcut)) = event.command else {
        return None;
    };
    let copy = shortcut.primary
        && !shortcut.alt
        && !shortcut.shift
        && shortcut.key == ShortcutKey::Letter('c');
    if !copy {
        None
    } else if event.repeat {
        Some(EntryKey::Nothing)
    } else {
        Some(EntryKey::Copy)
    }
}

/// Drops the keys the person did not mean for the screen shown (MUI-022).
#[derive(Clone, Debug, Default)]
pub struct KeyFilter {
    composing: bool,
}

impl KeyFilter {
    /// A filter with no composition under way.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The input method's state: `true` while it composes (a non-empty
    /// preedit), `false` once it commits, clears or is disabled.
    pub fn set_composing(&mut self, composing: bool) {
        self.composing = composing;
    }

    /// Whether an input method composes.
    #[must_use]
    pub fn composing(&self) -> bool {
        self.composing
    }

    /// The key to act on, if any: never a release, a synthetic key, a key
    /// during composition, or the auto-repeat of a key that is not a
    /// navigation key.
    #[must_use]
    pub fn accept(&self, event: &KeyEvent) -> Option<Key> {
        if !event.pressed || event.synthetic || self.composing {
            return None;
        }
        let key = event.key?;
        (!event.repeat || key.repeats()).then_some(key)
    }

    /// The command key to act on, if any (MUI-068): never a release, a
    /// synthetic key, a key during composition or an auto-repeat (MUI-061
    /// IA-15), so that a held key gives one command at most.
    #[must_use]
    pub fn accept_command(&self, event: &KeyEvent) -> Option<CommandKey> {
        if !event.pressed || event.synthetic || event.repeat || self.composing {
            return None;
        }
        event.command
    }

    /// What `event` does while a text entry has the focus (MUI-048 §4),
    /// or `None` for a key that keeps its meaning there ([`Self::accept`]:
    /// Enter, Escape, Tab, Up, Down, Page Up and Down, Control+Q).
    /// The text a key typed is one insert; Backspace and Delete delete;
    /// Left, Right, Home and End move the caret; Control+V pastes, and
    /// Primary+C copies the whole value (Control+C on a PC, never
    /// Interrupt there; Cmd+C on macOS, where Control+C still interrupts:
    /// SC-06a (draft)). Never a release, a
    /// synthetic key or a key during composition, whose text the input
    /// method commits; text, Backspace, Delete and the caret keys repeat,
    /// Control+V and Primary+C do not.
    pub(crate) fn accept_edit(&self, event: &KeyEvent) -> Option<EntryKey> {
        if !event.pressed || event.synthetic || self.composing {
            return None;
        }
        // Checked again: a host may build its events itself.
        if let Some(text) = event.text.as_deref().filter(|text| is_typed(text)) {
            return Some(EntryKey::Edit(TextEdit::Insert(text.to_owned())));
        }
        if let Some(copy) = primary_c(event) {
            return Some(copy);
        }
        let edit = match event.key? {
            Key::Back => TextEdit::Backspace,
            Key::Delete => TextEdit::Delete,
            Key::Left => TextEdit::Caret(CaretMove::Left),
            Key::Right => TextEdit::Caret(CaretMove::Right),
            Key::Home | Key::PrimaryHome => TextEdit::Caret(CaretMove::Home),
            Key::End | Key::PrimaryEnd => TextEdit::Caret(CaretMove::End),
            Key::Paste if !event.repeat => return Some(EntryKey::Paste),
            // A letter in an entry is text, never a shortcut of the
            // application's, even when an input method takes its text.
            Key::Paste | Key::Letter(_) => return Some(EntryKey::Nothing),
            _ => return None,
        };
        Some(EntryKey::Edit(edit))
    }

    /// What `event` does while a text area has the focus (MUI-059 stage
    /// 1), or `None` for a key that keeps its meaning there and goes to the
    /// renderer ([`Self::accept`]): Enter (a line break), Up, Down, Page Up,
    /// Page Down, Home and End (computed from the frame on screen), Tab,
    /// Escape, Primary+Enter and the interrupt keys. The text a key typed
    /// is one insert; Backspace, Delete, Left and Right edit; Primary+Home
    /// and Primary+End move the caret to the start and end of the value;
    /// Primary+V pastes and Primary+C copies, once per press. Shift with a
    /// caret key, Primary+A, Primary+X, Primary+Z and Primary+Y, with or
    /// without Shift, give nothing (TA-60). Never a release, a synthetic
    /// key or a key during composition.
    pub(crate) fn accept_area_edit(&self, event: &KeyEvent) -> Option<EntryKey> {
        if !event.pressed || event.synthetic || self.composing {
            return None;
        }
        if let Some(text) = event.text.as_deref().filter(|text| is_typed(text)) {
            return Some(EntryKey::Edit(TextEdit::Insert(text.to_owned())));
        }
        if let Some(copy) = primary_c(event) {
            return Some(copy);
        }
        if let Some(CommandKey::Shortcut(shortcut)) = event.command {
            let deferred = matches!(shortcut.key, ShortcutKey::Letter('a' | 'x' | 'y' | 'z'));
            if shortcut.primary && !shortcut.alt && deferred {
                return Some(EntryKey::Nothing);
            }
        }
        let edit = match event.key? {
            Key::Back => TextEdit::Backspace,
            Key::Delete => TextEdit::Delete,
            Key::Left => TextEdit::Caret(CaretMove::Left),
            Key::Right => TextEdit::Caret(CaretMove::Right),
            Key::PrimaryHome => TextEdit::Caret(CaretMove::Home),
            Key::PrimaryEnd => TextEdit::Caret(CaretMove::End),
            Key::Paste if !event.repeat => return Some(EntryKey::Paste),
            Key::Paste | Key::Letter(_) | Key::ShiftCaret(_) => return Some(EntryKey::Nothing),
            _ => return None,
        };
        Some(EntryKey::Edit(edit))
    }

    /// Forget any composition, after the window lost focus.
    pub fn reset(&mut self) {
        self.composing = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [`super::decode`] on a PC (Linux, Windows), whatever the platform
    /// the tests run on.
    fn decode(key: &WinitKey, modifiers: ModifiersState) -> Option<Key> {
        super::decode(key, modifiers, Platform::Pc)
    }

    /// [`super::decode_text`] on a PC.
    fn decode_text(text: Option<&str>, modifiers: ModifiersState) -> Option<String> {
        super::decode_text(text, modifiers, Platform::Pc)
    }

    fn named(key: NamedKey) -> WinitKey {
        WinitKey::Named(key)
    }

    fn text(text: &str) -> WinitKey {
        WinitKey::Character(text.into())
    }

    const NONE: ModifiersState = ModifiersState::empty();

    #[test]
    fn keys_map_as_in_the_terminal() {
        let table = [
            (NamedKey::ArrowUp, Key::Up),
            (NamedKey::ArrowDown, Key::Down),
            (NamedKey::ArrowLeft, Key::Left),
            (NamedKey::ArrowRight, Key::Right),
            (NamedKey::PageUp, Key::PageUp),
            (NamedKey::PageDown, Key::PageDown),
            (NamedKey::Home, Key::Home),
            (NamedKey::End, Key::End),
            (NamedKey::Enter, Key::Activate),
            (NamedKey::Tab, Key::NextZone),
            (NamedKey::Backspace, Key::Back),
            (NamedKey::Delete, Key::Delete),
            (NamedKey::Escape, Key::Cancel),
        ];
        for (winit, key) in table {
            assert_eq!(decode(&named(winit), NONE), Some(key), "{winit:?}");
        }
        assert_eq!(
            decode(&named(NamedKey::Tab), ModifiersState::SHIFT),
            Some(Key::PreviousZone)
        );
        assert_eq!(decode(&text("s"), NONE), Some(Key::Letter('s')));
        assert_eq!(
            decode(&text("S"), ModifiersState::SHIFT),
            Some(Key::Letter('S'))
        );
    }

    #[test]
    fn control_c_and_q_interrupt_and_nothing_else_with_control() {
        for letter in ["c", "C", "q", "Q"] {
            assert_eq!(
                decode(&text(letter), ModifiersState::CONTROL),
                Some(Key::Interrupt)
            );
        }
        assert_eq!(decode(&text("s"), ModifiersState::CONTROL), None);
        for letter in ["v", "V"] {
            let paste = decode(&text(letter), ModifiersState::CONTROL);
            assert_eq!(paste, Some(Key::Paste));
        }
        assert_eq!(decode(&text("v"), NONE), Some(Key::Letter('v')));
        // Control+Enter is Primary+Enter, never Enter (MUI-059 TA-23).
        assert_eq!(
            decode(&named(NamedKey::Enter), ModifiersState::CONTROL),
            Some(Key::PrimaryEnter)
        );
        assert_eq!(decode(&text("c"), ModifiersState::ALT), None);
        assert_eq!(decode(&named(NamedKey::Enter), ModifiersState::ALT), None);
        assert_eq!(decode(&named(NamedKey::Enter), ModifiersState::SUPER), None);
    }

    #[test]
    fn printable_keys_never_activate_cancel_or_move() {
        for typed in [" ", "\r", "\n", "1", "é", "ab", "", "\u{1b}"] {
            assert_eq!(decode(&text(typed), NONE), None, "{typed:?}");
        }
        assert_eq!(decode(&named(NamedKey::Space), NONE), None);
        assert_eq!(decode(&named(NamedKey::F1), NONE), None);
        assert_eq!(decode(&WinitKey::Dead(Some('^')), NONE), None);
        assert_eq!(decode(&text("x"), NONE).and_then(Key::raster), None);
    }

    #[test]
    fn keys_go_to_the_controller_as_on_kms() {
        assert_eq!(Key::Up.raster(), Some(RasterKey::Previous));
        assert_eq!(Key::Down.raster(), Some(RasterKey::Next));
        assert_eq!(Key::Home.raster(), Some(RasterKey::Top));
        assert_eq!(Key::End.raster(), Some(RasterKey::Bottom));
        assert_eq!(Key::Activate.raster(), Some(RasterKey::Activate));
        assert_eq!(Key::PreviousZone.raster(), Some(RasterKey::PreviousZone));
        assert_eq!(Key::Cancel.raster(), Some(RasterKey::Cancel));
        assert_eq!(Key::Interrupt.raster(), Some(RasterKey::Interrupt));
        for key in [
            Key::Left,
            Key::Right,
            Key::Back,
            Key::Delete,
            Key::Paste,
            Key::Letter('t'),
        ] {
            assert_eq!(key.raster(), None);
        }
    }

    #[test]
    fn f6_moves_between_regions_once_per_press() {
        let f6 = named(NamedKey::F6);
        assert_eq!(decode(&f6, NONE), Some(Key::NextRegion));
        let previous = decode(&f6, ModifiersState::SHIFT);
        assert_eq!(previous, Some(Key::PreviousRegion));
        // Control+F6 is the platform's (MUI-070 LR-24); Alt+F6 too.
        assert_eq!(decode(&f6, ModifiersState::CONTROL), None);
        assert_eq!(decode(&f6, ModifiersState::ALT), None);
        assert_eq!(decode(&named(NamedKey::F7), NONE), None);
        assert_eq!(Key::NextRegion.raster(), Some(RasterKey::NextRegion));
        let back = Key::PreviousRegion.raster();
        assert_eq!(back, Some(RasterKey::PreviousRegion));
        // Never on auto-repeat (LR-22).
        let filter = KeyFilter::new();
        for key in [Key::NextRegion, Key::PreviousRegion] {
            assert_eq!(filter.accept(&event(key, false)), Some(key));
            assert_eq!(filter.accept(&event(key, true)), None);
        }
    }

    fn event(key: Key, repeat: bool) -> KeyEvent {
        KeyEvent {
            key: Some(key),
            command: None,
            text: None,
            pressed: true,
            repeat,
            synthetic: false,
        }
    }

    #[test]
    fn a_held_enter_never_activates_again_but_arrows_repeat() {
        let filter = KeyFilter::new();
        assert_eq!(
            filter.accept(&event(Key::Activate, false)),
            Some(Key::Activate)
        );
        for key in [
            Key::Activate,
            Key::Cancel,
            Key::Interrupt,
            Key::Back,
            Key::Letter('r'),
        ] {
            assert_eq!(filter.accept(&event(key, true)), None, "{key:?}");
        }
        for key in [Key::Down, Key::PageDown, Key::NextZone, Key::Right] {
            assert_eq!(filter.accept(&event(key, true)), Some(key));
        }
    }

    #[test]
    fn releases_synthetic_keys_and_composition_are_dropped() {
        let mut filter = KeyFilter::new();
        let mut released = event(Key::Activate, false);
        released.pressed = false;
        assert_eq!(filter.accept(&released), None);
        let mut synthetic = event(Key::Activate, false);
        synthetic.synthetic = true;
        assert_eq!(filter.accept(&synthetic), None);
        filter.set_composing(true);
        assert!(filter.composing());
        assert_eq!(filter.accept(&event(Key::Activate, false)), None);
        assert_eq!(filter.accept(&event(Key::Down, false)), None);
        filter.reset();
        assert_eq!(filter.accept(&event(Key::Down, false)), Some(Key::Down));
        let unmapped = KeyEvent {
            key: None,
            command: None,
            text: None,
            pressed: true,
            repeat: false,
            synthetic: false,
        };
        assert_eq!(filter.accept(&unmapped), None);
    }

    #[test]
    fn a_key_types_text_in_any_script_without_a_shortcut_modifier() {
        // Latin with an accent, Greek, Cyrillic, Arabic, Hebrew, a digit, a
        // space and a cluster that a dead key composed.
        for written in ["s", "é", "λ", "ж", "ب", "ש", "1", " ", "e\u{301}"] {
            assert_eq!(
                decode_text(Some(written), NONE),
                Some(written.to_owned()),
                "{written:?}"
            );
            assert_eq!(
                decode_text(Some(written), ModifiersState::SHIFT),
                Some(written.to_owned())
            );
        }
        // A shortcut types nothing.
        for modifiers in [
            ModifiersState::CONTROL,
            ModifiersState::ALT,
            ModifiersState::SUPER,
        ] {
            assert_eq!(decode_text(Some("a"), modifiers), None, "{modifiers:?}");
        }
        // Enter, Tab, Backspace, Delete and Escape type controls: keys only.
        for written in ["\r", "\n", "\t", "\u{8}", "\u{7f}", "\u{1b}", ""] {
            assert_eq!(decode_text(Some(written), NONE), None, "{written:?}");
        }
        assert_eq!(decode_text(None, NONE), None);
    }

    #[test]
    fn on_macos_option_types_text_and_cmd_or_control_types_nothing() {
        const OPTION: ModifiersState = ModifiersState::ALT;
        let mac = |text, modifiers| super::decode_text(Some(text), modifiers, Platform::Mac);
        // Option, with or without Shift, types what the layout gives
        // (MUI-060 PF-06): never a shortcut, and no key of the screen.
        for written in ["å", "™", "@", "{", "Å"] {
            assert_eq!(
                mac(written, OPTION),
                Some(written.to_owned()),
                "{written:?}"
            );
            let shifted = OPTION | ModifiersState::SHIFT;
            assert_eq!(mac(written, shifted), Some(written.to_owned()));
            let key = super::decode(&text(written), OPTION, Platform::Mac);
            assert_eq!(key, None, "{written:?}");
        }
        assert_eq!(mac("a", ModifiersState::empty()), Some("a".to_owned()));
        // Cmd and Control are shortcuts' and type nothing.
        for modifiers in [ModifiersState::SUPER, ModifiersState::CONTROL] {
            assert_eq!(mac("a", modifiers), None, "{modifiers:?}");
            assert_eq!(mac("å", modifiers | OPTION), None, "{modifiers:?}");
        }
        // On a PC, Alt is a shortcut's (AltGr is not Alt).
        assert_eq!(decode_text(Some("å"), OPTION), None);
    }

    #[test]
    fn on_macos_cmd_v_pastes_and_control_c_and_q_interrupt() {
        let mac = |key: &str, modifiers| super::decode(&text(key), modifiers, Platform::Mac);
        const CMD: ModifiersState = ModifiersState::SUPER;
        const CTRL: ModifiersState = ModifiersState::CONTROL;
        // Paste is Primary+V (MUI-060 PF-05).
        for letter in ["v", "V"] {
            assert_eq!(mac(letter, CMD), Some(Key::Paste));
            assert_eq!(mac(letter, CMD | ModifiersState::SHIFT), Some(Key::Paste));
            assert_eq!(mac(letter, CTRL), None);
        }
        // The console's Interrupt keys stay Control's; Cmd+Q is the
        // system's Quit, Cmd+C the platform's Copy (MUI-068 SC-05).
        for letter in ["c", "C", "q", "Q"] {
            assert_eq!(mac(letter, CTRL), Some(Key::Interrupt));
            assert_eq!(mac(letter, CMD), None);
        }
        assert_eq!(mac("s", CMD), None);
        assert_eq!(mac("v", CMD | CTRL), None);
        assert_eq!(mac("v", CMD | ModifiersState::ALT), None);
        // Cmd+Enter is Primary+Enter there; Control+Enter nothing.
        let enter = super::decode(&named(NamedKey::Enter), CMD, Platform::Mac);
        assert_eq!(enter, Some(Key::PrimaryEnter));
        let enter = super::decode(&named(NamedKey::Enter), CTRL, Platform::Mac);
        assert_eq!(enter, None);
        // Without a modifier, keys mean what they mean on a PC.
        let none = ModifiersState::empty();
        assert_eq!(mac("v", none), Some(Key::Letter('v')));
        let down = super::decode(&named(NamedKey::ArrowDown), none, Platform::Mac);
        assert_eq!(down, Some(Key::Down));
        // On a PC, Cmd is Super, which never means anything.
        assert_eq!(decode(&text("v"), CMD), None);
    }

    #[test]
    fn primary_with_enter_home_or_end_and_shift_with_a_caret_key_are_keys_of_their_own() {
        for platform in [Platform::Pc, Platform::Mac] {
            let primary = match platform {
                Platform::Mac => ModifiersState::SUPER,
                _ => ModifiersState::CONTROL,
            };
            let at = |key: NamedKey, modifiers| super::decode(&named(key), modifiers, platform);
            assert_eq!(at(NamedKey::Enter, primary), Some(Key::PrimaryEnter));
            assert_eq!(at(NamedKey::Home, primary), Some(Key::PrimaryHome));
            assert_eq!(at(NamedKey::End, primary), Some(Key::PrimaryEnd));
            // With Shift or Alt, nothing: no selection yet, no shortcut.
            for extra in [ModifiersState::SHIFT, ModifiersState::ALT] {
                assert_eq!(at(NamedKey::Enter, primary | extra), None);
                assert_eq!(at(NamedKey::Home, primary | extra), None);
            }
            assert_eq!(at(NamedKey::ArrowUp, primary), None);
            let table = [
                (NamedKey::ArrowUp, CaretKey::Up),
                (NamedKey::ArrowDown, CaretKey::Down),
                (NamedKey::ArrowLeft, CaretKey::Left),
                (NamedKey::ArrowRight, CaretKey::Right),
                (NamedKey::PageUp, CaretKey::PageUp),
                (NamedKey::PageDown, CaretKey::PageDown),
                (NamedKey::Home, CaretKey::Home),
                (NamedKey::End, CaretKey::End),
            ];
            for (winit, caret) in table {
                let shifted = at(winit, ModifiersState::SHIFT);
                assert_eq!(shifted, Some(Key::ShiftCaret(caret)), "{winit:?}");
                // Read as the key alone everywhere but in a text area.
                let alone = at(winit, ModifiersState::empty());
                assert_eq!(alone, Some(caret.key()));
                assert_eq!(Key::ShiftCaret(caret).raster(), caret.key().raster());
                assert!(Key::ShiftCaret(caret).repeats());
            }
        }
        // A PC's Super, a Mac's Control: nothing.
        let super_enter = decode(&named(NamedKey::Enter), ModifiersState::SUPER);
        assert_eq!(super_enter, None);
        assert_eq!(Key::PrimaryEnter.raster(), Some(RasterKey::PrimaryEnter));
        for key in [Key::PrimaryHome, Key::PrimaryEnd] {
            assert_eq!(key.raster(), None, "{key:?}");
        }
        // Primary+Enter held down never acts again.
        assert!(!Key::PrimaryEnter.repeats());
        assert!(Key::PrimaryHome.repeats());
    }

    #[test]
    fn in_a_text_area_the_vertical_keys_go_to_the_renderer_and_the_deferred_keys_do_nothing() {
        let filter = KeyFilter::new();
        for key in [
            Key::Up,
            Key::Down,
            Key::PageUp,
            Key::PageDown,
            Key::Home,
            Key::End,
            Key::Activate,
            Key::PrimaryEnter,
            Key::NextZone,
            Key::Cancel,
            Key::Interrupt,
        ] {
            assert_eq!(filter.accept_area_edit(&event(key, false)), None, "{key:?}");
        }
        let edits = [
            (Key::Back, TextEdit::Backspace),
            (Key::Delete, TextEdit::Delete),
            (Key::Left, TextEdit::Caret(CaretMove::Left)),
            (Key::Right, TextEdit::Caret(CaretMove::Right)),
            (Key::PrimaryHome, TextEdit::Caret(CaretMove::Home)),
            (Key::PrimaryEnd, TextEdit::Caret(CaretMove::End)),
        ];
        for (key, edit) in edits {
            let accepted = filter.accept_area_edit(&event(key, false));
            assert_eq!(accepted, Some(EntryKey::Edit(edit)), "{key:?}");
        }
        let shifted = event(Key::ShiftCaret(CaretKey::Left), false);
        assert_eq!(filter.accept_area_edit(&shifted), Some(EntryKey::Nothing));
        assert_eq!(
            filter.accept_area_edit(&event(Key::Paste, false)),
            Some(EntryKey::Paste)
        );
        let mut copy = event(Key::Interrupt, false);
        copy.command = Some(CommandKey::Shortcut(manyui_core::Shortcut {
            primary: true,
            shift: false,
            alt: false,
            key: ShortcutKey::Letter('c'),
        }));
        assert_eq!(filter.accept_area_edit(&copy), Some(EntryKey::Copy));
        copy.repeat = true;
        assert_eq!(filter.accept_area_edit(&copy), Some(EntryKey::Nothing));
        // Outside a text area, Shift with a caret key is the key alone.
        let unshifted = event(Key::ShiftCaret(CaretKey::Home), false).unshifted();
        assert_eq!(unshifted.key, Some(Key::Home));
    }

    fn typed(text: &str) -> KeyEvent {
        KeyEvent {
            key: decode(&WinitKey::Character(text.into()), NONE),
            command: None,
            text: decode_text(Some(text), NONE),
            pressed: true,
            repeat: false,
            synthetic: false,
        }
    }

    fn insert(text: &str) -> Option<EntryKey> {
        Some(EntryKey::Edit(TextEdit::Insert(text.into())))
    }

    #[test]
    fn in_a_text_entry_text_is_an_insert_and_edit_keys_edit() {
        let filter = KeyFilter::new();
        for text in ["a", "S", "é", "ж", "ש", "1", " "] {
            assert_eq!(filter.accept_edit(&typed(text)), insert(text));
        }
        let edits = [
            (Key::Back, TextEdit::Backspace),
            (Key::Delete, TextEdit::Delete),
            (Key::Left, TextEdit::Caret(CaretMove::Left)),
            (Key::Right, TextEdit::Caret(CaretMove::Right)),
            (Key::Home, TextEdit::Caret(CaretMove::Home)),
            (Key::End, TextEdit::Caret(CaretMove::End)),
        ];
        for (key, edit) in edits {
            assert_eq!(
                filter.accept_edit(&event(key, false)),
                Some(EntryKey::Edit(edit.clone()))
            );
            // Held down, they repeat, as in any text field.
            assert_eq!(
                filter.accept_edit(&event(key, true)),
                Some(EntryKey::Edit(edit))
            );
        }
        let mut held = typed("x");
        held.repeat = true;
        assert_eq!(filter.accept_edit(&held), insert("x"));
        assert_eq!(
            filter.accept_edit(&event(Key::Paste, false)),
            Some(EntryKey::Paste)
        );
        assert_eq!(
            filter.accept_edit(&event(Key::Paste, true)),
            Some(EntryKey::Nothing)
        );
        // A letter whose text went to an input method is nothing, never
        // the application's.
        assert_eq!(
            filter.accept_edit(&event(Key::Letter('r'), false)),
            Some(EntryKey::Nothing)
        );
    }

    #[test]
    fn in_a_text_entry_enter_escape_tab_and_interrupt_keep_their_meaning() {
        let filter = KeyFilter::new();
        for key in [
            Key::Activate,
            Key::Cancel,
            Key::NextZone,
            Key::PreviousZone,
            Key::Up,
            Key::Down,
            Key::PageUp,
            Key::PageDown,
            Key::Interrupt,
        ] {
            assert_eq!(filter.accept_edit(&event(key, false)), None, "{key:?}");
            assert_eq!(filter.accept(&event(key, false)), Some(key));
        }
        // Enter types a control: never an insert, whatever a host passes.
        let mut enter = event(Key::Activate, false);
        enter.text = Some("\r".into());
        assert_eq!(filter.accept_edit(&enter), None);
    }

    #[test]
    fn no_edit_from_a_release_a_synthetic_key_or_composition() {
        let mut filter = KeyFilter::new();
        let mut released = typed("a");
        released.pressed = false;
        assert_eq!(filter.accept_edit(&released), None);
        let mut synthetic = typed("a");
        synthetic.synthetic = true;
        assert_eq!(filter.accept_edit(&synthetic), None);
        // The input method commits what it composes (Ime::Commit).
        filter.set_composing(true);
        assert_eq!(filter.accept_edit(&typed("a")), None);
        assert_eq!(filter.accept_edit(&event(Key::Back, false)), None);
        filter.set_composing(false);
        assert_eq!(filter.accept_edit(&typed("a")), insert("a"));
    }

    #[test]
    fn a_command_key_is_never_a_release_a_repeat_or_composed() {
        let mut filter = KeyFilter::new();
        let mut menu = event(Key::Delete, false);
        menu.key = None;
        menu.command = Some(CommandKey::Menu);
        assert_eq!(filter.accept_command(&menu), Some(CommandKey::Menu));
        let mut released = menu.clone();
        released.pressed = false;
        let mut repeated = menu.clone();
        repeated.repeat = true;
        let mut synthetic = menu.clone();
        synthetic.synthetic = true;
        for dropped in [released, repeated, synthetic] {
            assert_eq!(filter.accept_command(&dropped), None, "{dropped:?}");
        }
        filter.set_composing(true);
        assert_eq!(filter.accept_command(&menu), None);
        filter.reset();
        assert_eq!(filter.accept_command(&menu), Some(CommandKey::Menu));
    }

    #[test]
    fn the_debug_form_never_holds_the_text_typed() {
        // A key typed while a masked field is shown (MUI-047).
        let text = format!("{:?}", typed("é"));
        assert!(!text.contains('é'), "{text}");
        assert!(text.contains("typed: true"), "{text}");
    }
}
