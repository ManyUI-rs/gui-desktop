// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT
//
// Ported from manyui-slint keys.rs (gui-slint c6f3072), relicensed under
// MIT by its sole author Sébastien Celles on 2026-12-24.

//! The window's keys, decoded to what they mean on a screen (MUI-022).
//!
//! The same keys as the text console and KMS: the arrows, Page Up and
//! Down, Home and End move or scroll; Enter activates; Tab and Shift+Tab
//! move between zones; Escape cancels; Control+C or Control+Q interrupts.
//! Backspace, Left, Right and letters are the application's: the
//! graphical controller does not take them ([`Key::raster`] is `None`).
//!
//! A key the person did not mean for the screen shown never acts: key
//! releases, keys sent while an input method composes, keys the platform
//! synthesises on focus, and auto-repeats of any key that is not a
//! navigation key (Enter held down never activates the next screen) are
//! all dropped ([`KeyFilter`]).

use manyui_raster::RasterKey;
use winit::keyboard::{Key as WinitKey, ModifiersState, NamedKey};

/// What a key asks for.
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
    /// Backspace: the application's (zoom out, go up).
    Back,
    /// Escape: leave the screen.
    Cancel,
    /// Control+C or Control+Q: leave the program.
    Interrupt,
    /// An ASCII letter typed without Control, Alt or Super, in the case
    /// typed (`s` and `S` differ, as for sorting a table). The
    /// application's: it never activates, cancels or moves focus.
    Letter(char),
}

impl Key {
    /// The graphical controller's key, or `None` for a key left to the
    /// application (Left, Right, Backspace, letters).
    #[must_use]
    pub fn raster(self) -> Option<RasterKey> {
        Some(match self {
            Key::Up => RasterKey::Previous,
            Key::Down => RasterKey::Next,
            Key::PageUp => RasterKey::PageUp,
            Key::PageDown => RasterKey::PageDown,
            Key::Home => RasterKey::Top,
            Key::End => RasterKey::Bottom,
            Key::Activate => RasterKey::Activate,
            Key::NextZone => RasterKey::NextZone,
            Key::PreviousZone => RasterKey::PreviousZone,
            Key::Cancel => RasterKey::Cancel,
            Key::Interrupt => RasterKey::Interrupt,
            Key::Left | Key::Right | Key::Back | Key::Letter(_) => return None,
        })
    }

    /// Whether an auto-repeat of this key may act: navigation keys only.
    #[must_use]
    pub fn repeats(self) -> bool {
        matches!(
            self,
            Key::Up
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

/// Decode a pressed key with the modifiers held; `None` for keys that mean
/// nothing on a screen (function keys, dead keys, digits, punctuation,
/// space, any key with Alt or Super, any key with Control but C and Q).
#[must_use]
pub fn decode(key: &WinitKey, modifiers: ModifiersState) -> Option<Key> {
    if modifiers.super_key() || modifiers.alt_key() {
        return None;
    }
    if modifiers.control_key() {
        return match key {
            WinitKey::Character(text) if matches!(text.as_str(), "c" | "C" | "q" | "Q") => {
                Some(Key::Interrupt)
            }
            _ => None,
        };
    }
    match key {
        WinitKey::Named(named) => Some(match named {
            NamedKey::ArrowUp => Key::Up,
            NamedKey::ArrowDown => Key::Down,
            NamedKey::ArrowLeft => Key::Left,
            NamedKey::ArrowRight => Key::Right,
            NamedKey::PageUp => Key::PageUp,
            NamedKey::PageDown => Key::PageDown,
            NamedKey::Home => Key::Home,
            NamedKey::End => Key::End,
            NamedKey::Enter => Key::Activate,
            NamedKey::Tab if modifiers.shift_key() => Key::PreviousZone,
            NamedKey::Tab => Key::NextZone,
            NamedKey::Backspace => Key::Back,
            NamedKey::Escape => Key::Cancel,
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

/// One key event of the window, as the platform reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    /// The decoded key ([`decode`]); `None` for a key that means nothing.
    pub key: Option<Key>,
    /// Pressed (`true`) or released.
    pub pressed: bool,
    /// An auto-repeat of a key held down.
    pub repeat: bool,
    /// Sent by the platform, not typed: keys held when the window gained
    /// focus.
    pub synthetic: bool,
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
    pub fn accept(&self, event: KeyEvent) -> Option<Key> {
        if !event.pressed || event.synthetic || self.composing {
            return None;
        }
        let key = event.key?;
        (!event.repeat || key.repeats()).then_some(key)
    }

    /// Forget any composition, after the window lost focus.
    pub fn reset(&mut self) {
        self.composing = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(
            decode(&named(NamedKey::Enter), ModifiersState::CONTROL),
            None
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
        for key in [Key::Left, Key::Right, Key::Back, Key::Letter('t')] {
            assert_eq!(key.raster(), None);
        }
    }

    fn event(key: Key, repeat: bool) -> KeyEvent {
        KeyEvent {
            key: Some(key),
            pressed: true,
            repeat,
            synthetic: false,
        }
    }

    #[test]
    fn a_held_enter_never_activates_again_but_arrows_repeat() {
        let filter = KeyFilter::new();
        assert_eq!(
            filter.accept(event(Key::Activate, false)),
            Some(Key::Activate)
        );
        for key in [
            Key::Activate,
            Key::Cancel,
            Key::Interrupt,
            Key::Back,
            Key::Letter('r'),
        ] {
            assert_eq!(filter.accept(event(key, true)), None, "{key:?}");
        }
        for key in [Key::Down, Key::PageDown, Key::NextZone, Key::Right] {
            assert_eq!(filter.accept(event(key, true)), Some(key));
        }
    }

    #[test]
    fn releases_synthetic_keys_and_composition_are_dropped() {
        let mut filter = KeyFilter::new();
        let mut released = event(Key::Activate, false);
        released.pressed = false;
        assert_eq!(filter.accept(released), None);
        let mut synthetic = event(Key::Activate, false);
        synthetic.synthetic = true;
        assert_eq!(filter.accept(synthetic), None);
        filter.set_composing(true);
        assert!(filter.composing());
        assert_eq!(filter.accept(event(Key::Activate, false)), None);
        assert_eq!(filter.accept(event(Key::Down, false)), None);
        filter.reset();
        assert_eq!(filter.accept(event(Key::Down, false)), Some(Key::Down));
        let unmapped = KeyEvent {
            key: None,
            pressed: true,
            repeat: false,
            synthetic: false,
        };
        assert_eq!(filter.accept(unmapped), None);
    }
}
