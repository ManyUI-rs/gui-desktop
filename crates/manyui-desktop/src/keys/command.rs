// SPDX-FileCopyrightText: 2026 ManyUI-rs contributors
// SPDX-License-Identifier: MIT

//! The keys of a document's commands on the desktop (MUI-068 MK-16, SC-05):
//! which declared shortcut, standard command or menu key a key names, and
//! on which platform. Which shortcuts the window receives (MK-12) is
//! `manyui-raster`'s [`receivable`](manyui_raster::receivable), for the
//! renderer's platform ([`Platform::key_platform`]).
//!
//! A key never reaches the application as a raw key event (MK-01): the
//! surface matches the [`CommandKey`] a key names against the shortcuts
//! and standard commands of the screen shown, and gives only the intent it
//! is bound to ([`crate::Surface::key`]). A key that names nothing the
//! screen binds keeps the meaning [`super::decode`] gives it, or none.
//!
//! The keys, by [`Platform`]:
//!
//! | | Linux, Windows ([`Platform::Pc`]) | macOS ([`Platform::Mac`]) |
//! |---|---|---|
//! | Primary | Ctrl | Cmd |
//! | Never in a shortcut | Super | Ctrl |
//! | Copy, Cut, Paste, Undo (SC-05) | Ctrl+C, Ctrl+X, Ctrl+V, Ctrl+Z | Cmd+C, Cmd+X, Cmd+V, Cmd+Z |
//! | Back, Forward (SC-05) | Alt+Left, Alt+Right | Cmd+[, Cmd+] |
//! | The row menu (CM-03) | Shift+F10, the Menu key | Shift+F10, the Menu key |
//! | Not received (MK-11, MK-12) | | Cmd+H, Cmd+M, Option with a letter or digit |
//!
//! The mouse's Back and Forward buttons are Back and Forward on both, and
//! the secondary click is the right button, and Ctrl+click on macOS
//! (CM-03); the window gives them to the surface. F10 alone opens no menu
//! on the desktop: only `manyui-tui` takes it (CM-03), and the core
//! reserves it (MK-10). A letter is the one its key types without
//! modifiers in the active layout, so that Ctrl+Z is the key marked Z on
//! AZERTY as on QWERTY; where that is a letter of another script, the
//! letter at the same place on the US layout, and on the digit row the
//! digit at that place (MK-09).

use manyui_core::{Shortcut, ShortcutKey, StandardCommand};
use manyui_raster::KeyPlatform;
use winit::keyboard::{Key as WinitKey, KeyCode, ModifiersState, NamedKey, PhysicalKey};

/// The desktop platform whose keys the window decodes (MUI-068 MK-16,
/// SC-05, CM-03); see the table of the module. [`Platform::current`] is
/// the one the crate is built for.
///
/// More platforms may come: match with a wildcard arm.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Platform {
    /// Linux (Wayland, X11) and Windows: Primary is Ctrl, a key with Super
    /// is never a shortcut, Back and Forward are Alt+Left and Alt+Right.
    #[default]
    Pc,
    /// macOS: Primary is Cmd, a key with Ctrl is never a shortcut, Back and
    /// Forward are Cmd+[ and Cmd+]. Ctrl+click is a secondary click. Cmd+H
    /// and Cmd+M stay the system's (hide, minimise), and Option with a
    /// letter or a digit types text (MK-11, MK-12): never received.
    Mac,
}

impl Platform {
    /// The platform this crate is built for: [`Self::Mac`] on macOS,
    /// [`Self::Pc`] elsewhere.
    #[must_use]
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else {
            Self::Pc
        }
    }

    /// The renderer's platform for these keys (MUI-068 SC-05, MK-12):
    /// [`KeyPlatform::Desktop`] on a PC, [`KeyPlatform::MacOs`] on a Mac.
    /// It routes the shortcuts the window decodes, writes the row menu's
    /// hints, and says which shortcuts arrive
    /// ([`manyui_raster::receivable`]): on a Mac never Cmd+H, Cmd+M, nor
    /// Option with a letter or a digit.
    #[must_use]
    pub fn key_platform(self) -> KeyPlatform {
        match self {
            Self::Pc => KeyPlatform::Desktop,
            Self::Mac => KeyPlatform::MacOs,
        }
    }

    /// Whether `modifiers` hold Primary: Ctrl, or Cmd on macOS.
    #[must_use]
    pub fn primary(self, modifiers: ModifiersState) -> bool {
        match self {
            Self::Pc => modifiers.control_key(),
            Self::Mac => modifiers.super_key(),
        }
    }

    /// Whether `modifiers` hold the modifier no shortcut has: Super, or
    /// Ctrl on macOS.
    fn foreign(self, modifiers: ModifiersState) -> bool {
        match self {
            Self::Pc => modifiers.super_key(),
            Self::Mac => modifiers.control_key(),
        }
    }
}

/// What a key names among the commands a document may declare (MUI-068).
/// The surface gives what the screen shown binds to it, checked, and
/// nothing otherwise: never the key itself (MK-01).
///
/// More kinds may come: match with a wildcard arm.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CommandKey {
    /// A key of the shortcut vocabulary with its modifiers (MK-07): an
    /// action's, an item command's, a standard command's host key, or the
    /// platform's key of Copy, Cut, Paste, Select all or Undo (SC-05).
    Shortcut(Shortcut),
    /// The platform's key of a standard command outside that vocabulary
    /// (SC-05): Alt+Left or Alt+Right, Cmd+[ or Cmd+] on macOS, for
    /// [`StandardCommand::Back`] and [`StandardCommand::Forward`].
    Standard(StandardCommand),
    /// Shift+F10 or the Menu key: the menu of the focused row (CM-03).
    Menu,
}

/// The command key a pressed key names on `platform`, before the surface
/// matches it against the screen shown. `key` is the key without
/// modifiers (`winit`'s `KeyEventExtModifierSupplement::key_without_modifiers`),
/// `physical` its place on the keyboard, for a layout whose letters are not
/// Latin (MK-09). `None` for a key with Super (Ctrl on macOS), for Option
/// with a letter or a digit on macOS, which types text (MK-11), and for
/// every key outside the vocabulary (MK-07): Space, punctuation, the
/// arrows but Back's and Forward's, Enter, Tab, Escape.
#[must_use]
pub fn decode_command(
    key: &WinitKey,
    physical: PhysicalKey,
    modifiers: ModifiersState,
    platform: Platform,
) -> Option<CommandKey> {
    if platform.foreign(modifiers) {
        return None;
    }
    let primary = platform.primary(modifiers);
    let shift = modifiers.shift_key();
    let alt = modifiers.alt_key();
    let alone = !primary && !alt;
    match key {
        WinitKey::Named(NamedKey::ContextMenu) if alone => return Some(CommandKey::Menu),
        WinitKey::Named(NamedKey::F10) if alone && shift => return Some(CommandKey::Menu),
        WinitKey::Named(named @ (NamedKey::ArrowLeft | NamedKey::ArrowRight))
            if platform == Platform::Pc && alt && !primary && !shift =>
        {
            let command = if *named == NamedKey::ArrowLeft {
                StandardCommand::Back
            } else {
                StandardCommand::Forward
            };
            return Some(CommandKey::Standard(command));
        }
        _ => {}
    }
    if platform == Platform::Mac && primary && !alt && !shift {
        match bracket(key, physical) {
            Some('[') => return Some(CommandKey::Standard(StandardCommand::Back)),
            Some(']') => return Some(CommandKey::Standard(StandardCommand::Forward)),
            _ => {}
        }
    }
    let key = shortcut_key(key, physical)?;
    let text = matches!(key, ShortcutKey::Letter(_) | ShortcutKey::Digit(_));
    if platform == Platform::Mac && alt && !primary && text {
        return None;
    }
    Some(CommandKey::Shortcut(Shortcut {
        primary,
        shift,
        alt,
        key,
    }))
}

/// The key of the shortcut vocabulary `key` is (MK-07, MK-09): F1 to F12,
/// Delete, Insert, an ASCII letter in lower case or a digit; a letter of
/// another script is the US layout's at its place, and a key of the digit
/// row its digit.
fn shortcut_key(key: &WinitKey, physical: PhysicalKey) -> Option<ShortcutKey> {
    match key {
        WinitKey::Named(named) => named_key(*named),
        WinitKey::Character(text) => {
            let mut chars = text.chars();
            let (Some(typed), None) = (chars.next(), chars.next()) else {
                return None;
            };
            if typed.is_ascii_alphabetic() {
                Some(ShortcutKey::Letter(typed.to_ascii_lowercase()))
            } else if let Some(digit) = typed.to_digit(10) {
                Some(ShortcutKey::Digit(digit as u8))
            } else if let Some(digit) = digit_row(physical) {
                Some(ShortcutKey::Digit(digit))
            } else if typed.is_alphabetic() {
                us_letter(physical).map(ShortcutKey::Letter)
            } else {
                None
            }
        }
        WinitKey::Dead(_) | WinitKey::Unidentified(_) => None,
    }
}

fn named_key(named: NamedKey) -> Option<ShortcutKey> {
    const F_KEYS: [NamedKey; 12] = [
        NamedKey::F1,
        NamedKey::F2,
        NamedKey::F3,
        NamedKey::F4,
        NamedKey::F5,
        NamedKey::F6,
        NamedKey::F7,
        NamedKey::F8,
        NamedKey::F9,
        NamedKey::F10,
        NamedKey::F11,
        NamedKey::F12,
    ];
    match named {
        NamedKey::Delete => Some(ShortcutKey::Delete),
        NamedKey::Insert => Some(ShortcutKey::Insert),
        _ => F_KEYS
            .iter()
            .position(|key| *key == named)
            .map(|index| ShortcutKey::F(index as u8 + 1)),
    }
}

/// The digit of a key of the digit row, whatever it types (MK-09).
fn digit_row(physical: PhysicalKey) -> Option<u8> {
    const DIGITS: [KeyCode; 10] = [
        KeyCode::Digit0,
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
        KeyCode::Digit9,
    ];
    let PhysicalKey::Code(code) = physical else {
        return None;
    };
    DIGITS
        .iter()
        .position(|digit| *digit == code)
        .map(|digit| digit as u8)
}

/// The letter of the US layout at the place of `physical` (MK-09).
fn us_letter(physical: PhysicalKey) -> Option<char> {
    const LETTERS: [KeyCode; 26] = [
        KeyCode::KeyA,
        KeyCode::KeyB,
        KeyCode::KeyC,
        KeyCode::KeyD,
        KeyCode::KeyE,
        KeyCode::KeyF,
        KeyCode::KeyG,
        KeyCode::KeyH,
        KeyCode::KeyI,
        KeyCode::KeyJ,
        KeyCode::KeyK,
        KeyCode::KeyL,
        KeyCode::KeyM,
        KeyCode::KeyN,
        KeyCode::KeyO,
        KeyCode::KeyP,
        KeyCode::KeyQ,
        KeyCode::KeyR,
        KeyCode::KeyS,
        KeyCode::KeyT,
        KeyCode::KeyU,
        KeyCode::KeyV,
        KeyCode::KeyW,
        KeyCode::KeyX,
        KeyCode::KeyY,
        KeyCode::KeyZ,
    ];
    let PhysicalKey::Code(code) = physical else {
        return None;
    };
    LETTERS
        .iter()
        .position(|letter| *letter == code)
        .map(|index| char::from(b'a' + index as u8))
}

/// `[` or `]`, typed or at the US layout's place of either, for Back and
/// Forward on macOS.
fn bracket(key: &WinitKey, physical: PhysicalKey) -> Option<char> {
    match key {
        WinitKey::Character(text) if text.as_str() == "[" || text.as_str() == "]" => {
            text.chars().next()
        }
        _ => match physical {
            PhysicalKey::Code(KeyCode::BracketLeft) => Some('['),
            PhysicalKey::Code(KeyCode::BracketRight) => Some(']'),
            _ => None,
        },
    }
}

#[cfg(test)]
mod tests;
