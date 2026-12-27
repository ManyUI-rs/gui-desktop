// SPDX-FileCopyrightText: 2026 ManyUI-rs contributors
// SPDX-License-Identifier: MIT

//! The command keys of the desktop (MUI-068 MK-09, MK-11, MK-12, MK-16,
//! SC-05, CM-03), per platform.

use manyui_raster::receivable;

use super::*;

const NONE: ModifiersState = ModifiersState::empty();
const CTRL: ModifiersState = ModifiersState::CONTROL;
const SHIFT: ModifiersState = ModifiersState::SHIFT;
const ALT: ModifiersState = ModifiersState::ALT;
const SUPER: ModifiersState = ModifiersState::SUPER;

const DELETE: Shortcut = Shortcut::new(ShortcutKey::Delete);
const INSERT: Shortcut = Shortcut::new(ShortcutKey::Insert);
const MENU: Option<CommandKey> = Some(CommandKey::Menu);
const BACK: Option<CommandKey> = Some(CommandKey::Standard(StandardCommand::Back));
const FORWARD: Option<CommandKey> = Some(CommandKey::Standard(StandardCommand::Forward));

/// A place on the keyboard that is no letter, digit or bracket.
const NOWHERE: PhysicalKey = PhysicalKey::Code(KeyCode::Space);

fn text(text: &str) -> WinitKey {
    WinitKey::Character(text.into())
}

fn named(key: NamedKey) -> WinitKey {
    WinitKey::Named(key)
}

fn pc(key: &WinitKey, modifiers: ModifiersState) -> Option<CommandKey> {
    decode_command(key, NOWHERE, modifiers, Platform::Pc)
}

fn mac(key: &WinitKey, modifiers: ModifiersState) -> Option<CommandKey> {
    decode_command(key, NOWHERE, modifiers, Platform::Mac)
}

/// `typed` at the US layout's `place`, with Ctrl on a PC.
fn ctrl_at(typed: &str, place: KeyCode) -> Option<CommandKey> {
    decode_command(&text(typed), PhysicalKey::Code(place), CTRL, Platform::Pc)
}

fn named_as(shortcut: Shortcut) -> Option<CommandKey> {
    Some(CommandKey::Shortcut(shortcut))
}

fn letter(letter: char) -> Shortcut {
    Shortcut::new(ShortcutKey::Letter(letter))
}

fn digit(digit: u8) -> Shortcut {
    Shortcut::new(ShortcutKey::Digit(digit))
}

fn f(number: u8) -> Shortcut {
    Shortcut::new(ShortcutKey::F(number))
}

#[test]
fn primary_is_ctrl_on_a_pc_and_cmd_on_a_mac() {
    let ctrl_r = named_as(letter('r').with_primary());
    assert_eq!(pc(&text("r"), CTRL), ctrl_r);
    assert_eq!(mac(&text("r"), SUPER), ctrl_r);
    // The other platform's Primary is never part of a shortcut.
    assert_eq!(pc(&text("r"), SUPER), None);
    assert_eq!(mac(&text("r"), CTRL), None);
    assert_eq!(pc(&text("r"), CTRL | SUPER), None);
    assert_eq!(Platform::default(), Platform::Pc);
    let current = if cfg!(target_os = "macos") {
        Platform::Mac
    } else {
        Platform::Pc
    };
    assert_eq!(Platform::current(), current);
}

#[test]
fn every_modifier_and_key_of_the_vocabulary_is_decoded() {
    assert_eq!(pc(&named(NamedKey::F1), NONE), named_as(f(1)));
    assert_eq!(pc(&named(NamedKey::F2), NONE), named_as(f(2)));
    assert_eq!(pc(&named(NamedKey::F12), NONE), named_as(f(12)));
    assert_eq!(pc(&named(NamedKey::F13), NONE), None);
    let shift_delete = named_as(DELETE.with_shift());
    assert_eq!(pc(&named(NamedKey::Delete), SHIFT), shift_delete);
    let ctrl_insert = named_as(INSERT.with_primary());
    assert_eq!(pc(&named(NamedKey::Insert), CTRL), ctrl_insert);
    let new_folder = named_as(letter('n').with_primary().with_shift());
    assert_eq!(pc(&text("N"), CTRL | SHIFT), new_folder);
    assert_eq!(pc(&text("1"), CTRL), named_as(digit(1).with_primary()));
    // A letter alone is named too: the surface gives it only where the
    // screen binds it (IA-13).
    assert_eq!(pc(&text("r"), NONE), named_as(letter('r')));
    assert_eq!(pc(&text("r"), ALT), named_as(letter('r').with_alt()));
    // Outside the vocabulary: nothing.
    for key in [
        named(NamedKey::Enter),
        named(NamedKey::Tab),
        named(NamedKey::Escape),
        named(NamedKey::Space),
        named(NamedKey::ArrowUp),
        named(NamedKey::Backspace),
        text(" "),
        text(","),
        text("."),
        WinitKey::Dead(Some('^')),
    ] {
        assert_eq!(pc(&key, CTRL), None, "{key:?}");
    }
}

#[test]
fn a_letter_is_the_layouts_and_else_the_us_layouts_at_its_place() {
    // AZERTY: the key marked Z types z, wherever it stands (MK-09).
    let ctrl_z = named_as(letter('z').with_primary());
    assert_eq!(ctrl_at("z", KeyCode::KeyW), ctrl_z);
    // Cyrillic: the letter at the same place on the US layout.
    assert_eq!(ctrl_at("я", KeyCode::KeyZ), ctrl_z);
    // AZERTY's digit row types & é " ' without Shift: its digits.
    let ctrl_1 = named_as(digit(1).with_primary());
    assert_eq!(ctrl_at("&", KeyCode::Digit1), ctrl_1);
    let ctrl_2 = named_as(digit(2).with_primary());
    assert_eq!(ctrl_at("é", KeyCode::Digit2), ctrl_2);
    // Punctuation is never a letter: AZERTY's comma stands where US has M.
    assert_eq!(ctrl_at(",", KeyCode::KeyM), None);
}

#[test]
fn the_menu_keys_are_shift_f10_and_the_menu_key_never_f10_alone() {
    for platform in [Platform::Pc, Platform::Mac] {
        let on =
            |key: NamedKey, modifiers| decode_command(&named(key), NOWHERE, modifiers, platform);
        assert_eq!(on(NamedKey::F10, SHIFT), MENU);
        assert_eq!(on(NamedKey::ContextMenu, NONE), MENU);
        assert_eq!(on(NamedKey::ContextMenu, SHIFT), MENU);
        assert_eq!(on(NamedKey::ContextMenu, ALT), None);
        // F10 alone is a key the core reserves (MK-10): no menu here.
        assert_eq!(on(NamedKey::F10, NONE), named_as(f(10)));
    }
    let ctrl_shift_f10 = named_as(f(10).with_primary().with_shift());
    assert_eq!(pc(&named(NamedKey::F10), CTRL | SHIFT), ctrl_shift_f10);
}

#[test]
fn back_and_forward_are_alt_arrows_on_a_pc_and_cmd_brackets_on_a_mac() {
    assert_eq!(pc(&named(NamedKey::ArrowLeft), ALT), BACK);
    assert_eq!(pc(&named(NamedKey::ArrowRight), ALT), FORWARD);
    assert_eq!(pc(&named(NamedKey::ArrowLeft), ALT | SHIFT), None);
    assert_eq!(pc(&named(NamedKey::ArrowLeft), NONE), None);
    assert_eq!(pc(&text("["), CTRL), None);
    assert_eq!(mac(&text("["), SUPER), BACK);
    assert_eq!(mac(&text("]"), SUPER), FORWARD);
    assert_eq!(mac(&named(NamedKey::ArrowLeft), ALT), None);
    // A layout without brackets on that key: their place on the US layout.
    let place = PhysicalKey::Code(KeyCode::BracketRight);
    let forward = decode_command(&text("$"), place, SUPER, Platform::Mac);
    assert_eq!(forward, FORWARD);
}

#[test]
fn option_with_a_letter_types_text_on_a_mac() {
    // MK-11: Option+R types "®" on macOS; it is never a shortcut there.
    assert_eq!(mac(&text("r"), ALT), None);
    assert_eq!(mac(&text("1"), ALT), None);
    // With a function key it types nothing, and is one.
    assert_eq!(mac(&named(NamedKey::F2), ALT), named_as(f(2).with_alt()));
}

/// The renderer's platform of each desktop platform, whose keys it routes
/// and hints (MUI-068 SC-05).
#[test]
fn each_platform_routes_with_its_renderers_keys() {
    assert_eq!(Platform::Pc.key_platform(), KeyPlatform::Desktop);
    assert_eq!(Platform::Mac.key_platform(), KeyPlatform::MacOs);
}

#[test]
fn every_key_of_the_vocabulary_is_received_on_a_pc() {
    let keys = [
        letter('r').with_primary(),
        letter('h').with_primary(),
        letter('m').with_primary(),
        letter('i').with_primary(),
        letter('j').with_primary(),
        letter('s').with_primary(),
        letter('n').with_primary().with_shift(),
        letter('r').with_alt(),
        letter('r'),
        digit(1).with_primary(),
        f(2),
        f(7).with_shift(),
        DELETE.with_shift(),
        INSERT.with_primary(),
    ];
    for key in keys {
        assert!(receivable(Platform::Pc.key_platform(), &key), "{key:?}");
    }
    assert!(!receivable(Platform::Pc.key_platform(), &letter('R')));
    assert!(!receivable(Platform::Pc.key_platform(), &f(13)));
}

#[test]
fn cmd_h_cmd_m_and_option_letters_are_not_received_on_a_mac() {
    for key in [
        letter('h').with_primary(),
        letter('m').with_primary(),
        letter('r').with_alt(),
        digit(3).with_alt(),
    ] {
        assert!(!receivable(Platform::Mac.key_platform(), &key), "{key:?}");
        assert!(receivable(Platform::Pc.key_platform(), &key), "{key:?}");
    }
    for key in [
        letter('r').with_primary(),
        letter('h').with_primary().with_shift(),
        letter('i').with_primary(),
        f(2).with_alt(),
        DELETE.with_primary(),
    ] {
        assert!(receivable(Platform::Mac.key_platform(), &key), "{key:?}");
    }
}
