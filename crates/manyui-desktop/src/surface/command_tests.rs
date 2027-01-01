// SPDX-FileCopyrightText: 2026 ManyUI-rs contributors
// SPDX-License-Identifier: MIT

//! Commands on the surface headless (MUI-068): shortcuts, the standard
//! commands' keys and buttons, the row menu's keys and the secondary
//! click give checked intents under the guards of the text console: the
//! frame presented and the focus drawn, a held key acting once and a
//! second press nothing until the next revision, held while edits are in
//! flight, and only some keys in a text entry. The renderer routes them
//! (`manyui-raster`'s `RasterKey::Shortcut`, with the core's
//! `route_shortcut`); what is tested here is what the window adds:
//! which keys it sends, Ctrl+C, the open menu, the platform, and what a
//! refused key gives.

use manyui_core::{
    Align, Choice, Column, CommandName, CommandTarget, ItemAction, ItemCommand, Shortcut,
    ShortcutFocus, ShortcutKey, StandardCommand, StandardDecl, TableRow,
};
use winit::keyboard::{Key as WinitKey, KeyCode, ModifiersState, NamedKey, PhysicalKey};

use super::collection_tests::shown;
use super::commands::binds;
use super::tests::{frame, Memory};
use super::*;
use crate::keys::{decode, decode_command, decode_text, CommandKey};

const NONE: ModifiersState = ModifiersState::empty();
const CTRL: ModifiersState = ModifiersState::CONTROL;
const SHIFT: ModifiersState = ModifiersState::SHIFT;
const ALT: ModifiersState = ModifiersState::ALT;
const CMD: ModifiersState = ModifiersState::SUPER;

const DELETE: Shortcut = Shortcut::new(ShortcutKey::Delete);
const F1: Shortcut = Shortcut::new(ShortcutKey::F(1));
const F2: Shortcut = Shortcut::new(ShortcutKey::F(2));
const F5: Shortcut = Shortcut::new(ShortcutKey::F(5));
const CTRL_R: Shortcut = Shortcut::new(ShortcutKey::Letter('r')).with_primary();
const CTRL_S: Shortcut = Shortcut::new(ShortcutKey::Letter('s')).with_primary();
const CTRL_D: Shortcut = Shortcut::new(ShortcutKey::Letter('d')).with_primary();
const ALT_P: Shortcut = Shortcut::new(ShortcutKey::Letter('p')).with_alt();

/// A place on the keyboard that is no letter, digit or bracket.
const NOWHERE: PhysicalKey = PhysicalKey::Code(KeyCode::Space);

/// `document` shown on `platform` and presented: the renderer routes the
/// keys of the frame presented with its platform's.
fn shown_on(document: Document, platform: Platform) -> (Surface, Memory) {
    let mut surface = Surface::new(Theme::default(), crate::MissingGlyphs::Replace).unwrap();
    surface.set_platform(platform);
    surface.resize(1024, 768, 1.0);
    surface.show(document).unwrap();
    let mut target = Memory::new(2);
    assert_eq!(frame(&mut surface, &mut target), Presented::Frame);
    (surface, target)
}

/// A key pressed with `modifiers`, as the window decodes it on a PC.
fn pressed(key: &WinitKey, modifiers: ModifiersState) -> KeyEvent {
    pressed_on(key, modifiers, Platform::Pc)
}

/// A key pressed with `modifiers`, as the window decodes it on `platform`.
fn pressed_on(key: &WinitKey, modifiers: ModifiersState, platform: Platform) -> KeyEvent {
    let text = match key {
        WinitKey::Character(text) => Some(text.as_str()),
        _ => None,
    };
    KeyEvent {
        key: decode(key, modifiers, platform),
        command: decode_command(key, NOWHERE, modifiers, platform),
        text: decode_text(text, modifiers, platform),
        pressed: true,
        repeat: false,
        synthetic: false,
    }
}

fn named(key: NamedKey, modifiers: ModifiersState) -> KeyEvent {
    pressed(&WinitKey::Named(key), modifiers)
}

fn letter(text: &str, modifiers: ModifiersState) -> KeyEvent {
    pressed(&WinitKey::Character(text.into()), modifiers)
}

fn table(rows: &[String]) -> Widget {
    Widget::Table {
        id: "files".into(),
        columns: vec![Column {
            header: "Name".into(),
            align: Align::Start,
        }],
        sort: None,
        rows: rows
            .iter()
            .map(|row| TableRow {
                id: row.clone(),
                cells: vec![row.clone()],
            })
            .collect(),
        window: None,
        focused: None,
    }
}

fn choice(id: &str) -> Widget {
    Widget::Choice(Choice {
        id: id.into(),
        label: id.to_uppercase(),
        enabled: true,
    })
}

fn group(children: Vec<Widget>) -> Widget {
    Widget::Group {
        id: "root".into(),
        label: String::new(),
        children,
    }
}

/// A command labelled as its ID in capitals, on `shortcut` if given.
fn command(id: &str, shortcut: Option<Shortcut>) -> ItemCommand {
    ItemCommand {
        shortcut,
        ..ItemCommand::new(id, id.to_uppercase())
    }
}

/// The file list `files` holding `rows` at revision 1, then the actions
/// REFRESH, on F5, and CLOSE: TRASH on Delete, destructive; RENAME on
/// F2; OPEN; SHARE on Ctrl+R, disabled; Copy, Cut, Paste, Undo, Back and
/// Forward. The row `..` takes no host command.
fn files_of(rows: &[String]) -> Document {
    let commands = vec![
        ItemCommand {
            destructive: true,
            ..command("trash", Some(DELETE))
        },
        command("rename", Some(F2)),
        command("open", None),
        ItemCommand {
            enabled: false,
            ..command("share", Some(CTRL_R))
        },
    ];
    let standards = [
        StandardCommand::Copy,
        StandardCommand::Cut,
        StandardCommand::Paste,
        StandardCommand::Undo,
        StandardCommand::Back,
        StandardCommand::Forward,
    ]
    .map(|command| StandardDecl {
        command,
        enabled: true,
        shortcut: None,
    });
    let root = group(vec![table(rows), choice("refresh"), choice("close")]);
    let mut document = Document::new("files".into(), "Files".into(), root)
        .unwrap()
        .with_action("refresh")
        .unwrap()
        .with_action("close")
        .unwrap()
        .with_shortcut("refresh", F5)
        .unwrap()
        .with_item_commands("files", commands)
        .unwrap();
    if rows.iter().any(|row| row == "..") {
        document = document.with_item_command_set("files", "..", &[]).unwrap();
    }
    document
        .with_standard_commands("files", standards.to_vec())
        .unwrap()
        .with_revision(1)
}

fn files() -> Document {
    files_of(&["a".into(), "b".into(), "..".into()])
}

/// The same list without any command, shortcut or action.
fn plain() -> Document {
    let rows = ["a".to_owned(), "b".to_owned()];
    let root = group(vec![table(&rows), choice("close")]);
    Document::new("files".into(), "Files".into(), root)
        .unwrap()
        .with_revision(1)
}

/// Show `document` at `revision` and present it: the host's answer.
fn answer(surface: &mut Surface, target: &mut Memory, document: Document, revision: u64) {
    surface.show(document.with_revision(revision)).unwrap();
    assert_eq!(frame(surface, target), Presented::Frame);
}

/// The command intent `command` on the row `item` of the file list, or on
/// the list itself.
fn on(item: Option<&str>, command: CommandName, revision: u64) -> Input {
    let target = item.map_or(CommandTarget::Widget, |item| {
        CommandTarget::Item(item.into())
    });
    Input::Command(CommandIntent {
        screen_id: "files".into(),
        revision: Some(revision),
        widget: "files".into(),
        target,
        command,
    })
}

fn host(id: &str) -> CommandName {
    CommandName::Host(id.into())
}

fn standard(command: StandardCommand) -> CommandName {
    CommandName::Standard(command)
}

fn intent(action: ItemAction, revision: u64) -> Input {
    Input::Intent(ItemIntent {
        screen_id: "files".into(),
        revision: Some(revision),
        widget: "files".into(),
        action,
    })
}

fn select(screen: &str, choice: &str) -> Input {
    Input::Select(Select {
        screen_id: screen.into(),
        choice_id: choice.into(),
    })
}

/// MUI-068 MK-16, IA-15, MK-12a: an item command's shortcut gives its
/// intent on the focused row; a second press gives nothing until the next
/// revision, and a repeat never acts (IA-15); a disabled command gives
/// nothing, and is a key taken: no action before the next frame (IA-15).
#[test]
fn an_item_commands_shortcut_gives_its_intent_on_the_focused_row() {
    let (mut surface, mut target) = shown_on(files(), Platform::Pc);
    assert_eq!(surface.key(letter("r", CTRL)), Input::Ignored);
    assert!(surface.needs_redraw());
    let f2 = named(NamedKey::F2, NONE);
    assert_eq!(
        surface.key(f2.clone()),
        Input::Refused(GateError::UnseenFocus)
    );
    frame(&mut surface, &mut target);
    assert_eq!(surface.key(f2.clone()), on(Some("a"), host("rename"), 1));
    // A second press gives nothing on this revision, and the gate counts
    // the first as an action taken.
    assert_eq!(surface.key(f2.clone()), Input::Ignored);
    assert_eq!(surface.key(named(NamedKey::F5, NONE)), Input::Ignored);
    assert_eq!(
        surface.key(named(NamedKey::Enter, NONE)),
        Input::Refused(GateError::UnseenFocus)
    );
    // The host's answer lifts it.
    answer(&mut surface, &mut target, files(), 2);
    let delete = named(NamedKey::Delete, NONE);
    assert_eq!(surface.key(delete), on(Some("a"), host("trash"), 2));
    answer(&mut surface, &mut target, files(), 3);
    assert_eq!(surface.key(f2), on(Some("a"), host("rename"), 3));
    // An action's shortcut selects its choice.
    answer(&mut surface, &mut target, files(), 4);
    assert_eq!(
        surface.key(named(NamedKey::F5, NONE)),
        select("files", "refresh")
    );
    // A repeat or a release never acts.
    answer(&mut surface, &mut target, files(), 5);
    let mut repeat = named(NamedKey::F2, NONE);
    repeat.repeat = true;
    assert_eq!(surface.key(repeat), Input::Ignored);
    let mut release = named(NamedKey::F2, NONE);
    release.pressed = false;
    assert_eq!(surface.key(release), Input::Ignored);
}

/// MUI-068 SC-03, SC-05, SC-09: the desktop's keys of the standard
/// commands, and the mouse's Back and Forward buttons.
#[test]
fn the_platforms_keys_and_buttons_give_the_standard_commands() {
    let (mut surface, mut target) = shown_on(files(), Platform::Pc);
    let copy = standard(StandardCommand::Copy);
    assert_eq!(surface.key(letter("c", CTRL)), on(Some("a"), copy, 1));
    answer(&mut surface, &mut target, files(), 2);
    let cut = standard(StandardCommand::Cut);
    assert_eq!(surface.key(letter("x", CTRL)), on(Some("a"), cut, 2));
    answer(&mut surface, &mut target, files(), 3);
    let paste = standard(StandardCommand::Paste);
    assert_eq!(surface.key(letter("v", CTRL)), on(None, paste, 3));
    answer(&mut surface, &mut target, files(), 4);
    let undo = standard(StandardCommand::Undo);
    assert_eq!(surface.key(letter("z", CTRL)), on(None, undo, 4));
    answer(&mut surface, &mut target, files(), 5);
    let back = surface.key(named(NamedKey::ArrowLeft, ALT));
    assert_eq!(back, intent(ItemAction::Back, 5));
    answer(&mut surface, &mut target, files(), 6);
    let forward = surface.standard_button(StandardCommand::Forward);
    assert_eq!(forward, intent(ItemAction::Forward, 6));
    // One outcome on this revision, the buttons as the keys.
    assert_eq!(
        surface.standard_button(StandardCommand::Back),
        Input::Ignored
    );
    // Select all names no button.
    answer(&mut surface, &mut target, files(), 7);
    assert_eq!(
        surface.standard_button(StandardCommand::SelectAll),
        Input::Ignored
    );
    // While an input method composes, the buttons do nothing.
    surface.set_composing(true);
    assert_eq!(
        surface.standard_button(StandardCommand::Back),
        Input::Ignored
    );
}

/// MUI-068 SC-05, SC-09: with the focus off the list, Back's key gives
/// nothing, and the mouse's Back button acts on the one widget that
/// declares Back.
#[test]
fn the_mouses_back_button_acts_on_the_one_widget_declaring_back() {
    let (mut surface, mut target) = shown_on(files(), Platform::Pc);
    assert_eq!(surface.key(named(NamedKey::Tab, NONE)), Input::Redraw);
    assert_eq!(surface.focused_item(), None);
    frame(&mut surface, &mut target);
    let key = surface.key(named(NamedKey::ArrowLeft, ALT));
    assert_eq!(key, Input::Ignored);
    frame(&mut surface, &mut target);
    let button = surface.standard_button(StandardCommand::Back);
    assert_eq!(button, intent(ItemAction::Back, 1));
}

/// MUI-068 CM-17: while the row menu is open, a key the screen binds and
/// the mouse's buttons are not given to the renderer at all, so that the
/// menu's Enter still acts right after them, with no redraw between.
#[test]
fn a_bound_key_while_the_menu_is_open_leaves_its_enter_alone() {
    let (mut surface, mut target) = shown_on(files(), Platform::Pc);
    assert_eq!(surface.key(named(NamedKey::F10, SHIFT)), Input::Redraw);
    frame(&mut surface, &mut target);
    assert_eq!(surface.key(named(NamedKey::Delete, NONE)), Input::Ignored);
    assert_eq!(surface.key(named(NamedKey::F2, NONE)), Input::Ignored);
    assert_eq!(
        surface.standard_button(StandardCommand::Back),
        Input::Ignored
    );
    let copy = standard(StandardCommand::Copy);
    assert_eq!(
        surface.key(named(NamedKey::Enter, NONE)),
        on(Some("a"), copy, 1)
    );
}

/// MUI-068 SC-06, SC-08: on a screen that declares Copy, Ctrl+C is Copy
/// where Copy applies and nothing elsewhere, never Interrupt; Ctrl+Q
/// interrupts on every screen, and Ctrl+C where Copy is not declared.
#[test]
fn ctrl_c_is_copy_on_a_screen_declaring_copy_and_ctrl_q_still_interrupts() {
    let (mut surface, mut target) = shown_on(files(), Platform::Pc);
    assert_eq!(surface.key(letter("q", CTRL)), Input::Interrupt);
    // The focus on the actions: Ctrl+C gives nothing at all.
    assert_eq!(surface.key(named(NamedKey::Tab, NONE)), Input::Redraw);
    assert_eq!(surface.focused_item(), None);
    frame(&mut surface, &mut target);
    assert_eq!(surface.key(letter("c", CTRL)), Input::Ignored);
    let mut held = letter("c", CTRL);
    held.repeat = true;
    assert_eq!(surface.key(held), Input::Ignored);
    assert_eq!(surface.key(letter("q", CTRL)), Input::Interrupt);
    // Without Copy, Ctrl+C interrupts.
    let (mut surface, _) = shown(plain());
    assert_eq!(surface.key(letter("c", CTRL)), Input::Interrupt);
    assert_eq!(surface.key(letter("q", CTRL)), Input::Interrupt);
}

/// MUI-061 IA-14, MUI-068 MK-17, MK-03: in a text entry, a function key
/// alone and Primary act, Delete is the entry's; a shortcut pressed while
/// an edit is unanswered waits for the answer.
#[test]
fn in_a_text_entry_only_primary_alt_and_function_keys_act() {
    let entry = Widget::TextEntry {
        id: "name".into(),
        label: "Name".into(),
        value: "ab".into(),
        caret: 0,
        max_length: 63,
        enabled: true,
        error: None,
    };
    let form = |revision| {
        let root = group(vec![entry.clone(), choice("help"), choice("save")]);
        Document::new("form".into(), "Form".into(), root)
            .unwrap()
            .with_action("help")
            .unwrap()
            .with_action("save")
            .unwrap()
            .with_shortcut("help", F1)
            .unwrap()
            .with_shortcut("save", CTRL_S)
            .unwrap()
            .with_revision(revision)
    };
    let (mut surface, mut target) = shown_on(form(1), Platform::Pc);
    assert_eq!(surface.focused_entry(), Some("name"));
    assert_eq!(
        surface.key(named(NamedKey::F1, NONE)),
        select("form", "help")
    );
    surface.show(form(2)).unwrap();
    frame(&mut surface, &mut target);
    // Delete edits the entry, and the edit is in flight.
    let edit = Input::Entry(EntryIntent {
        screen_id: "form".into(),
        revision: Some(2),
        widget: "name".into(),
        edit: TextEdit::Delete,
    });
    assert_eq!(surface.key(named(NamedKey::Delete, NONE)), edit);
    // A letter alone types.
    assert!(matches!(surface.key(letter("s", NONE)), Input::Entry(_)));
    // Ctrl+S waits for the answers to both edits.
    assert_eq!(surface.key(letter("s", CTRL)), Input::Ignored);
    surface.show(form(3)).unwrap();
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), Input::Ignored);
    surface.show(form(4)).unwrap();
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), select("form", "save"));
    assert_eq!(surface.release_held(), Input::Ignored);
}

/// MUI-068 CM-03, CM-10, CM-17: Shift+F10 and the Menu key open the
/// focused row's menu; while it is open, a key it does not take does
/// nothing; its entry is a command once the frame showing it is
/// presented, and no shortcut acts until a new revision.
#[test]
fn the_menu_keys_open_the_menu_whose_entry_is_a_command_once_presented() {
    let (mut surface, mut target) = shown_on(files(), Platform::Pc);
    // F10 alone is the text console's, not the desktop's.
    assert_eq!(surface.key(named(NamedKey::F10, NONE)), Input::Ignored);
    assert_eq!(surface.key(named(NamedKey::F10, SHIFT)), Input::Redraw);
    assert_eq!(surface.key(letter("x", NONE)), Input::Ignored);
    assert_eq!(surface.key(named(NamedKey::Delete, NONE)), Input::Ignored);
    frame(&mut surface, &mut target);
    let menu = surface.accessibility().unwrap().get("menu").unwrap();
    assert_eq!(menu.role, manyui_raster::Role::Menu);
    let copy = standard(StandardCommand::Copy);
    assert_eq!(
        surface.key(named(NamedKey::Enter, NONE)),
        on(Some("a"), copy, 1)
    );
    assert_eq!(surface.key(named(NamedKey::F2, NONE)), Input::Ignored);
    // The Menu key opens it too; Escape closes it.
    answer(&mut surface, &mut target, files(), 2);
    let menu_key = named(NamedKey::ContextMenu, NONE);
    assert_eq!(surface.key(menu_key), Input::Redraw);
    frame(&mut surface, &mut target);
    assert!(surface.accessibility().unwrap().get("menu").is_some());
    assert_eq!(surface.key(named(NamedKey::Escape, NONE)), Input::Redraw);
    frame(&mut surface, &mut target);
    assert!(surface.accessibility().unwrap().get("menu").is_none());
}

/// MUI-068 CM-03, CM-20: a secondary click on a row focuses it and opens
/// its menu; without commands it does nothing at all.
#[test]
fn a_secondary_click_on_a_row_opens_its_menu_and_nothing_without_commands() {
    let row_b = Target::Item {
        collection: 0,
        index: 1,
    };
    let (mut surface, mut target) = shown(files());
    let rect = surface.shown_targets().unwrap().rect(row_b).unwrap();
    let (x, y) = (rect.x + rect.width / 2, rect.y + rect.height / 2);
    surface.pointer_moved(f64::from(x), f64::from(y));
    // It points at the row, as a press does, and opens its menu.
    let pointed = intent(ItemAction::Select("b".into()), 1);
    assert_eq!(surface.secondary_button(), pointed);
    assert_eq!(surface.focused_item(), Some(("files", "b")));
    frame(&mut surface, &mut target);
    assert!(surface.accessibility().unwrap().get("menu").is_some());
    let copy = standard(StandardCommand::Copy);
    assert_eq!(
        surface.key(named(NamedKey::Enter, NONE)),
        on(Some("b"), copy, 1)
    );
    // Nothing under the pointer: nothing at all.
    surface.pointer_left();
    assert_eq!(surface.secondary_button(), Input::Ignored);

    let (mut surface, _) = shown(plain());
    surface.pointer_moved(f64::from(x), f64::from(y));
    assert_eq!(surface.secondary_button(), Input::Ignored);
    assert_eq!(surface.focused_item(), Some(("files", "a")));
}

/// MUI-068 CM-05: a shortcut on a focused row scrolled out of view shows
/// it first, and acts on the next press.
#[test]
fn a_shortcut_on_a_row_out_of_view_shows_it_first() {
    let rows: Vec<String> = (0..60).map(|n| format!("r{n}")).collect();
    let (mut surface, mut target) = shown_on(files_of(&rows), Platform::Pc);
    surface.wheel_steps(-14.0);
    frame(&mut surface, &mut target);
    let f2 = named(NamedKey::F2, NONE);
    assert_eq!(surface.key(f2.clone()), Input::Ignored);
    assert!(surface.needs_redraw());
    frame(&mut surface, &mut target);
    assert_eq!(surface.key(f2), on(Some("r0"), host("rename"), 1));
}

/// MUI-022, IA-15, CM-05: nothing acts before a frame is presented, nor
/// on a focus moved since: an action's shortcut is refused, and a
/// command on the row now focused first shows it, then acts once a frame
/// drew it focused.
#[test]
fn a_shortcut_acts_only_on_the_frame_presented() {
    let mut surface = super::tests::surface(files());
    surface.set_platform(Platform::Pc);
    let f2 = named(NamedKey::F2, NONE);
    assert_eq!(
        surface.key(f2.clone()),
        Input::Refused(GateError::NotOnScreen)
    );
    let mut target = Memory::new(2);
    frame(&mut surface, &mut target);
    assert!(matches!(
        surface.key(named(NamedKey::ArrowDown, NONE)),
        Input::Intent(_)
    ));
    let f5 = named(NamedKey::F5, NONE);
    assert_eq!(surface.key(f5), Input::Refused(GateError::UnseenFocus));
    assert_eq!(surface.key(f2.clone()), Input::Ignored);
    frame(&mut surface, &mut target);
    assert_eq!(surface.key(f2), on(Some("b"), host("rename"), 1));
}

/// MUI-068 MK-16: on a screen that binds nothing, keys keep their meaning.
#[test]
fn keys_keep_their_meaning_where_the_screen_binds_nothing() {
    let (mut surface, _) = shown_on(plain(), Platform::Pc);
    let delete = surface.key(named(NamedKey::Delete, NONE));
    assert_eq!(delete, Input::Key(Key::Delete));
    assert_eq!(surface.key(named(NamedKey::F2, NONE)), Input::Ignored);
    assert_eq!(surface.key(named(NamedKey::F10, SHIFT)), Input::Ignored);
    let r = surface.key(letter("r", NONE));
    assert_eq!(r, Input::Key(Key::Letter('r')));
    let paste = surface.key(letter("v", CTRL));
    assert_eq!(paste, Input::Key(Key::Paste));
}

/// MUI-068 MK-11, MK-12: on macOS, Cmd is Primary, and Cmd+H, which the
/// system keeps, is never routed.
#[test]
fn on_a_mac_cmd_is_primary_and_cmd_h_is_never_routed() {
    let ctrl = |letter: char| Shortcut::new(ShortcutKey::Letter(letter)).with_primary();
    let root = group(vec![choice("hide"), choice("open")]);
    let document = Document::new("apps".into(), "Apps".into(), root)
        .unwrap()
        .with_action("hide")
        .unwrap()
        .with_action("open")
        .unwrap()
        .with_shortcut("hide", ctrl('h'))
        .unwrap()
        .with_shortcut("open", ctrl('o'))
        .unwrap();
    let (mut surface, mut target) = shown_on(document, Platform::Mac);
    assert!(!surface.receivable(&ctrl('h')));
    assert!(surface.receivable(&ctrl('o')));
    let cmd = |text: &str| pressed_on(&WinitKey::Character(text.into()), CMD, Platform::Mac);
    assert_eq!(surface.key(cmd("h")), Input::Ignored);
    // The renderer refused it: a key taken, the next action waits for the
    // frame after it (IA-15).
    frame(&mut surface, &mut target);
    // Ctrl is no Primary on a Mac.
    let ctrl_o = pressed_on(&WinitKey::Character("o".into()), CTRL, Platform::Mac);
    assert_eq!(surface.key(ctrl_o), Input::Ignored);
    assert_eq!(surface.key(cmd("o")), select("apps", "open"));
}

/// MUI-068 MK-23: assistive technology's `ShowContextMenu` on a row
/// points at it, then opens its menu once a frame shows it focused.
#[test]
fn show_context_menu_opens_the_menu_of_a_row_with_commands() {
    let (mut surface, mut target) = shown(files());
    let input = surface.access_action("item:files/b", AccessAction::ShowContextMenu);
    assert_eq!(input, intent(ItemAction::Select("b".into()), 1));
    frame(&mut surface, &mut target);
    assert_eq!(surface.run_queued(), Input::Redraw);
    frame(&mut surface, &mut target);
    let menu = surface.accessibility().unwrap().get("menu");
    assert!(menu.is_some());
    assert_eq!(surface.focused_item(), Some(("files", "b")));

    let (mut surface, _) = shown(plain());
    let input = surface.access_action("item:files/b", AccessAction::ShowContextMenu);
    assert_eq!(input, Input::Ignored);
}

/// MUI-068 MK-16, MK-16a, IA-13: a letter alone that the host gives Back,
/// Forward or Undo never acts, since the row menu does not list them
/// (IA-13, condition 4), so the screen does not bind it: the letter keeps
/// its meaning, the application's, rather than being swallowed. Paste's,
/// which the row menu lists, is bound and acts.
#[test]
fn a_bare_letter_of_back_forward_or_undo_keeps_its_meaning() {
    let keyed = |command, letter| StandardDecl {
        command,
        enabled: true,
        shortcut: Some(Shortcut::new(ShortcutKey::Letter(letter))),
    };
    let standards = vec![
        keyed(StandardCommand::Back, 'h'),
        keyed(StandardCommand::Forward, 'l'),
        keyed(StandardCommand::Undo, 'u'),
        keyed(StandardCommand::Paste, 'p'),
    ];
    let rows = ["a".to_owned(), "b".to_owned()];
    let root = group(vec![table(&rows), choice("close")]);
    let document = Document::new("files".into(), "Files".into(), root)
        .unwrap()
        .with_standard_commands("files", standards)
        .unwrap()
        .with_revision(1);
    let (mut surface, _) = shown_on(document, Platform::Pc);
    for typed in ['h', 'l', 'u'] {
        let key = surface.key(letter(&typed.to_string(), NONE));
        assert_eq!(key, Input::Key(Key::Letter(typed)));
        assert!(!surface.needs_redraw(), "{typed}");
    }
    let paste = standard(StandardCommand::Paste);
    assert_eq!(surface.key(letter("p", NONE)), on(None, paste, 1));
}

/// MUI-068 MK-16, MK-17, SC-06: in a text entry, an item command's key
/// with Control or Alt and the platform's Copy key are the entry's: the
/// screen does not bind them there, so they never reach the renderer,
/// and the next action acts with no redraw between. Ctrl+C is still no
/// Interrupt on a screen that declares Copy. Off the entry the same keys
/// are bound.
#[test]
fn in_a_text_entry_an_item_commands_key_falls_to_the_entry() {
    let entry = Widget::TextEntry {
        id: "name".into(),
        label: "Name".into(),
        value: "ab".into(),
        caret: 0,
        max_length: 63,
        enabled: true,
        error: None,
    };
    let rows = ["a".to_owned(), "b".to_owned()];
    let form = |revision| {
        let commands = vec![command("tag", Some(CTRL_D)), command("pin", Some(ALT_P))];
        let copy = StandardDecl {
            command: StandardCommand::Copy,
            enabled: true,
            shortcut: None,
        };
        let root = group(vec![table(&rows), entry.clone(), choice("help")]);
        Document::new("files".into(), "Files".into(), root)
            .unwrap()
            .with_action("help")
            .unwrap()
            .with_shortcut("help", F1)
            .unwrap()
            .with_item_commands("files", commands)
            .unwrap()
            .with_standard_commands("files", vec![copy])
            .unwrap()
            .with_revision(revision)
    };
    let (mut surface, mut target) = shown_on(form(1), Platform::Pc);
    assert_eq!(surface.key(named(NamedKey::Tab, NONE)), Input::Redraw);
    assert_eq!(surface.focused_entry(), Some("name"));
    frame(&mut surface, &mut target);
    for key in [letter("d", CTRL), letter("p", ALT), letter("c", CTRL)] {
        assert_eq!(surface.key(key), Input::Ignored);
        assert!(!surface.needs_redraw());
    }
    // None reached the gate: the action's key acts at once.
    assert_eq!(
        surface.key(named(NamedKey::F1, NONE)),
        select("files", "help")
    );
    // On the table, the same keys are its commands'.
    answer(&mut surface, &mut target, form(2), 2);
    let back = named(NamedKey::Tab, SHIFT);
    assert_eq!(surface.key(back), Input::Redraw);
    assert_eq!(surface.focused_item(), Some(("files", "a")));
    frame(&mut surface, &mut target);
    let tag = on(Some("a"), host("tag"), 2);
    assert_eq!(surface.key(letter("d", CTRL)), tag);
}

/// SC-06a (draft), SC-08: on a PC, Control+C in a focused public text
/// entry copies its whole value and gives no Interrupt and no intent, on
/// a screen that declares Copy as on one that does not; Control+Q there
/// still interrupts, and so does Control+C outside a field on the screen
/// without Copy.
#[test]
fn control_c_in_a_public_entry_copies_with_and_without_copy_declared() {
    #[derive(Clone, Default)]
    struct Board(std::rc::Rc<std::cell::RefCell<Vec<String>>>);
    impl crate::clipboard::Clipboard for Board {
        fn set_text(&mut self, text: &str) -> Result<(), crate::clipboard::ClipboardFailed> {
            self.0.borrow_mut().push(text.into());
            Ok(())
        }
        fn text(&mut self) -> Result<String, crate::clipboard::ClipboardFailed> {
            Ok(String::new())
        }
    }
    let entry = Widget::TextEntry {
        id: "name".into(),
        label: "Name".into(),
        value: "notes.txt".into(),
        caret: 0,
        max_length: 63,
        enabled: true,
        error: None,
    };
    let rows = ["a".to_owned(), "b".to_owned()];
    for declared in [true, false] {
        let root = group(vec![table(&rows), entry.clone(), choice("help")]);
        let mut doc = Document::new("files".into(), "Files".into(), root)
            .unwrap()
            .with_revision(1);
        if declared {
            let copy = StandardDecl {
                command: StandardCommand::Copy,
                enabled: true,
                shortcut: None,
            };
            doc = doc.with_standard_commands("files", vec![copy]).unwrap();
        }
        let (mut surface, mut target) = shown_on(doc, Platform::Pc);
        let board = Board::default();
        surface.set_clipboard(Some(Box::new(board.clone())));
        assert_eq!(surface.key(named(NamedKey::Tab, NONE)), Input::Redraw);
        assert_eq!(surface.focused_entry(), Some("name"));
        frame(&mut surface, &mut target);
        assert_eq!(surface.key(letter("c", CTRL)), Input::Ignored, "{declared}");
        assert_eq!(board.0.borrow().as_slice(), ["notes.txt"], "{declared}");
        assert_eq!(surface.key(letter("q", CTRL)), Input::Interrupt);
        // Off the entry: Copy where declared, Interrupt where not.
        let back = named(NamedKey::Tab, SHIFT);
        assert_eq!(surface.key(back), Input::Redraw);
        assert_eq!(surface.focused_item(), Some(("files", "a")));
        frame(&mut surface, &mut target);
        let off = surface.key(letter("c", CTRL));
        if declared {
            assert_eq!(off, on(Some("a"), standard(StandardCommand::Copy), 1));
        } else {
            assert_eq!(off, Input::Interrupt);
        }
        assert_eq!(board.0.borrow().len(), 1, "the entry's copy only");
    }
}

/// MUI-068 MK-06, MK-16a: a screen holding a slot binds nothing, whatever
/// it declares, on either platform, so every key keeps its meaning; the
/// same declarations without the slot bind their keys. The desktop never
/// shows such a screen (MUI-018); the rule is the core's on every
/// renderer.
#[test]
fn a_slot_screen_binds_nothing() {
    let declared = |extra: Vec<Widget>| {
        let rows = ["a".to_owned()];
        let mut children = vec![table(&rows), choice("refresh")];
        children.extend(extra);
        let declare = |command| StandardDecl {
            command,
            enabled: true,
            shortcut: None,
        };
        let standards = vec![
            declare(StandardCommand::Copy),
            declare(StandardCommand::Back),
        ];
        Document::new("files".into(), "Files".into(), group(children))
            .unwrap()
            .with_action("refresh")
            .unwrap()
            .with_shortcut("refresh", F5)
            .unwrap()
            .with_item_commands("files", vec![command("rename", Some(F2))])
            .unwrap()
            .with_standard_commands("files", standards)
            .unwrap()
    };
    let public = declared(Vec::new());
    let private = declared(vec![Widget::Slot { id: "key".into() }]);
    let on_a = ShortcutFocus::Collection {
        widget: "files",
        item: Some("a"),
    };
    for platform in [Platform::Pc, Platform::Mac] {
        let copy = Shortcut::new(ShortcutKey::Letter('c')).with_primary();
        let keys = [
            CommandKey::Shortcut(F5),
            CommandKey::Shortcut(F2),
            CommandKey::Shortcut(copy),
            CommandKey::Standard(StandardCommand::Back),
        ];
        let platform = platform.key_platform();
        for focus in [ShortcutFocus::Elsewhere, on_a] {
            for key in keys {
                assert!(binds(&public, focus, key, platform), "{focus:?} {key:?}");
                assert!(!binds(&private, focus, key, platform), "{focus:?} {key:?}");
            }
        }
    }
}

/// MUI-052, CM-17: keys typed while the frame of the menu's state is not
/// presented (a new theme) wait for it, but the menu's Enter behind them
/// is dropped: it would choose an entry no frame showed focused, or an
/// entry of a menu no frame showed open.
#[test]
fn the_menus_enter_behind_keys_waiting_for_a_frame_is_dropped() {
    let dark = Theme {
        dark: true,
        accent: None,
    };
    let down = named(NamedKey::ArrowDown, NONE);
    let enter = named(NamedKey::Enter, NONE);
    // Cut on the row, Paste on the list (SC-03).
    let entries = [
        (1, Some("a"), StandardCommand::Cut),
        (2, None, StandardCommand::Paste),
    ];
    for (downs, row, then) in entries {
        let (mut surface, mut target) = shown_on(files(), Platform::Pc);
        assert_eq!(surface.key(named(NamedKey::F10, SHIFT)), Input::Redraw);
        frame(&mut surface, &mut target);
        surface.set_theme(dark);
        for _ in 0..downs {
            assert_eq!(surface.key(down.clone()), Input::Ignored);
        }
        assert_eq!(surface.key(enter.clone()), Input::Ignored);
        assert_eq!(super::tests::settle(&mut surface, &mut target), []);
        assert!(!surface.keys_wait());
        // The Downs moved in the menu; shown, its Enter chooses.
        let chosen = on(row, standard(then), 1);
        assert_eq!(surface.key(enter.clone()), chosen, "{downs} Down");
    }
    // The menu closed: the Menu key opens it on that frame, and the Enter
    // after it gives nothing.
    let (mut surface, mut target) = shown_on(files(), Platform::Pc);
    surface.set_theme(dark);
    let menu_key = named(NamedKey::ContextMenu, NONE);
    assert_eq!(surface.key(menu_key), Input::Ignored);
    assert_eq!(surface.key(enter.clone()), Input::Ignored);
    assert_eq!(super::tests::settle(&mut surface, &mut target), []);
    assert!(surface.accessibility().unwrap().get("menu").is_some());
    let copy = on(Some("a"), standard(StandardCommand::Copy), 1);
    assert_eq!(surface.key(enter), copy);
}

/// The row menu open on screen, then a revision of the file list that
/// declares no command on its rows, the same otherwise: the menu closes
/// and the row `a` keeps the focus.
fn menu_closed_by_a_revision(surface: &mut Surface) {
    let rows = ["a".to_owned(), "b".to_owned(), "..".to_owned()];
    let root = group(vec![table(&rows), choice("refresh"), choice("close")]);
    let document = Document::new("files".into(), "Files".into(), root)
        .unwrap()
        .with_action("refresh")
        .unwrap()
        .with_action("close")
        .unwrap()
        .with_shortcut("refresh", F5)
        .unwrap()
        .with_revision(2);
    surface.show(document).unwrap();
    assert_eq!(surface.focused_item(), Some(("files", "a")));
}

/// MUI-068 CM-13, MUI-052: a key typed for the row menu on screen, before
/// the frame of a revision that closed it, does nothing: Escape never
/// leaves the screen, Down never moves the rows. Whether it waits first
/// depends on when the state keys act on follows the revision; it is
/// never given.
#[test]
fn a_key_before_the_frame_of_a_revision_closing_the_menu_does_nothing() {
    for key in [NamedKey::Escape, NamedKey::ArrowDown] {
        let (mut surface, mut target) = shown_on(files(), Platform::Pc);
        assert_eq!(surface.key(named(NamedKey::F10, SHIFT)), Input::Redraw);
        frame(&mut surface, &mut target);
        assert!(surface.accessibility().unwrap().get("menu").is_some());
        menu_closed_by_a_revision(&mut surface);
        let input = surface.key(named(key, NONE));
        assert!(
            !matches!(input, Input::Cancel | Input::Intent(_)),
            "{key:?}"
        );
        assert_eq!(super::tests::settle(&mut surface, &mut target), []);
        assert!(!surface.keys_wait());
        assert_eq!(surface.focused_item(), Some(("files", "a")), "{key:?}");
    }
}

/// MUI-068 CM-13: a key for the open row menu that waits for a frame (a
/// new theme) is dropped when a revision closes the menu meanwhile.
#[test]
fn a_key_waiting_for_the_menu_is_dropped_when_a_revision_closes_it() {
    let dark = Theme {
        dark: true,
        accent: None,
    };
    for key in [NamedKey::Escape, NamedKey::ArrowDown] {
        let (mut surface, mut target) = shown_on(files(), Platform::Pc);
        assert_eq!(surface.key(named(NamedKey::F10, SHIFT)), Input::Redraw);
        frame(&mut surface, &mut target);
        surface.set_theme(dark);
        assert_eq!(surface.key(named(key, NONE)), Input::Ignored);
        assert!(surface.keys_wait(), "{key:?}");
        menu_closed_by_a_revision(&mut surface);
        assert_eq!(super::tests::settle(&mut surface, &mut target), []);
        assert!(!surface.keys_wait());
        assert_eq!(surface.focused_item(), Some(("files", "a")), "{key:?}");
    }
}

/// MUI-052: the person's own Escape closes the menu; a Down typed after
/// it, before the frame of the host's next revision, waits for that frame
/// and moves the rows.
#[test]
fn a_down_after_the_persons_escape_closing_the_menu_waits_and_moves() {
    let (mut surface, mut target) = shown_on(files(), Platform::Pc);
    assert_eq!(surface.key(named(NamedKey::F10, SHIFT)), Input::Redraw);
    frame(&mut surface, &mut target);
    assert_eq!(surface.key(named(NamedKey::Escape, NONE)), Input::Redraw);
    surface.show(files().with_revision(2)).unwrap();
    assert_eq!(
        surface.key(named(NamedKey::ArrowDown, NONE)),
        Input::Ignored
    );
    assert!(surface.keys_wait());
    let moved = intent(ItemAction::Select("b".into()), 2);
    assert_eq!(super::tests::settle(&mut surface, &mut target), [moved]);
    assert!(surface.accessibility().unwrap().get("menu").is_none());
    assert_eq!(surface.focused_item(), Some(("files", "b")));
}
