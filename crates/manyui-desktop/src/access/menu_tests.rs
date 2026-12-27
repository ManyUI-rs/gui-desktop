// SPDX-FileCopyrightText: 2026 ManyUI-rs contributors
// SPDX-License-Identifier: MIT

//! The row menu and the shortcuts for AccessKit (MUI-068 CM-18, MK-21 to
//! MK-23): a menu of menu items with their states and shortcuts, the
//! focus in it, a click choosing an item through the gate, a polite
//! status when a revision closes it, and `ShowContextMenu` on the rows
//! that have one.

use accesskit::{Action, Live, Role as AkRole};
use manyui_core::{
    Align, Choice, Column, CommandIntent, CommandName, CommandTarget, Document, ItemCommand,
    Labels, Shortcut, ShortcutKey, StandardCommand, StandardDecl, TableRow, Widget,
};

use super::tests::{node, presented, request, Screen};
use super::{AccessAction, AccessBridge, Commands};
use crate::keys::{CommandKey, KeyEvent, Platform};
use crate::{Input, Presented, Surface};

const F2: Shortcut = Shortcut::new(ShortcutKey::F(2));
const F5: Shortcut = Shortcut::new(ShortcutKey::F(5));
const CTRL_R: Shortcut = Shortcut::new(ShortcutKey::Letter('r')).with_primary();

/// The file list `files` holding `rows`, then the action REFRESH on F5:
/// RENAME on F2, SHARE on Ctrl+R, disabled, and Copy, at `revision`.
fn files(rows: &[&str], revision: u64) -> Document {
    let table = Widget::Table {
        id: "files".into(),
        columns: vec![Column {
            header: "Name".into(),
            align: Align::Start,
        }],
        sort: None,
        rows: rows
            .iter()
            .map(|row| TableRow {
                id: (*row).into(),
                cells: vec![(*row).into()],
            })
            .collect(),
        window: None,
        focused: None,
    };
    let refresh = Widget::Choice(Choice {
        id: "refresh".into(),
        label: "Refresh".into(),
        enabled: true,
    });
    let root = Widget::Group {
        id: "root".into(),
        label: String::new(),
        children: vec![table, refresh],
    };
    let rename = ItemCommand {
        shortcut: Some(F2),
        ..ItemCommand::new("rename", "Rename")
    };
    let share = ItemCommand {
        enabled: false,
        shortcut: Some(CTRL_R),
        ..ItemCommand::new("share", "Share")
    };
    let copy = StandardDecl {
        command: StandardCommand::Copy,
        enabled: true,
        shortcut: None,
    };
    Document::new("files".into(), "Files".into(), root)
        .unwrap()
        .with_action("refresh")
        .unwrap()
        .with_shortcut("refresh", F5)
        .unwrap()
        .with_item_commands("files", vec![rename, share])
        .unwrap()
        .with_standard_commands("files", vec![copy])
        .unwrap()
        .with_revision(revision)
}

/// Shift+F10, as the window gives it.
fn menu_key() -> KeyEvent {
    KeyEvent {
        key: None,
        command: Some(CommandKey::Menu),
        text: None,
        pressed: true,
        repeat: false,
        synthetic: false,
    }
}

fn present(surface: &mut Surface) {
    surface.draw(&Labels::english()).unwrap();
    assert_eq!(surface.present(&mut Screen), Ok(Presented::Frame));
}

fn update(bridge: &mut AccessBridge, surface: &Surface) -> accesskit::TreeUpdate {
    bridge.update_with_commands(
        surface.accessibility(),
        surface.instruments(),
        surface.locale(),
        surface.commands(),
    )
}

/// MUI-068 CM-18, MK-21, MK-22, CM-10: an open menu is a menu of menu
/// items, disabled where they cannot be chosen, each with its shortcut,
/// also in its description; the focus is in it; a click on an item
/// chooses it once a frame shows it focused.
#[test]
fn an_open_menu_is_a_menu_of_items_with_their_shortcuts() {
    let mut surface = presented(files(&["a", "b"], 1));
    surface.set_platform(Platform::Pc);
    assert_eq!(surface.key(menu_key()), Input::Redraw);
    present(&mut surface);
    let mut bridge = AccessBridge::new("Files");
    let update = update(&mut bridge, &surface);
    assert_eq!(node(&update, &bridge, "menu").1.role(), AkRole::Menu);
    let (copy_id, copy) = node(&update, &bridge, "menuitem:files/manyui.copy");
    assert_eq!(copy.role(), AkRole::MenuItem);
    assert_eq!(copy.keyboard_shortcut(), Some("Ctrl+C"));
    assert_eq!(copy.description(), Some("Ctrl+C"));
    assert_eq!(update.focus, copy_id);
    let (rename_id, rename) = node(&update, &bridge, "menuitem:files/rename");
    assert_eq!(rename.role(), AkRole::MenuItem);
    assert_eq!(rename.keyboard_shortcut(), Some("F2"));
    assert_eq!(rename.description(), Some("F2"));
    assert!(!rename.is_disabled());
    let share = node(&update, &bridge, "menuitem:files/share").1;
    assert!(share.is_disabled());
    // The rows under the menu take no action (CM-17).
    let row = node(&update, &bridge, "item:files/a").1;
    assert!(!row.supports_action(Action::ShowContextMenu));

    // A click on RENAME focuses it, then chooses it on the next frame.
    let (key, action) = bridge.request(&request(rename_id, Action::Click)).unwrap();
    assert_eq!(action, AccessAction::Click);
    let key = key.to_owned();
    assert_eq!(surface.access_action(&key, action), Input::Redraw);
    present(&mut surface);
    let chosen = Input::Command(CommandIntent {
        screen_id: "files".into(),
        revision: Some(1),
        widget: "files".into(),
        target: CommandTarget::Item("a".into()),
        command: CommandName::Host("rename".into()),
    });
    assert_eq!(surface.run_queued(), chosen);
}

/// MUI-068 CM-13: why a revision closed the menu is a polite status.
#[test]
fn a_menu_closed_by_a_revision_is_said_by_a_polite_status() {
    let mut surface = presented(files(&["a", "b"], 1));
    assert_eq!(surface.key(menu_key()), Input::Redraw);
    present(&mut surface);
    // The menu's row is gone.
    surface.show(files(&["b"], 2)).unwrap();
    present(&mut surface);
    let mut bridge = AccessBridge::new("Files");
    let update = update(&mut bridge, &surface);
    let status = node(&update, &bridge, "menu.closed").1;
    assert_eq!(status.role(), AkRole::Status);
    assert_eq!(status.live(), Some(Live::Polite));
    assert_eq!(status.value(), Some(Labels::english().menu_closed));
}

/// MUI-068 MK-21, MK-23: an action's node says its shortcut, and a row
/// with a menu takes `ShowContextMenu`; a row without one does not, and
/// a shortcut the window does not receive is not said (MK-12).
#[test]
fn rows_with_a_menu_take_show_context_menu_and_actions_say_their_shortcut() {
    let surface = presented(files(&["a", "b"], 1));
    let mut bridge = AccessBridge::new("Files");
    let update = update(&mut bridge, &surface);
    let (row_id, row) = node(&update, &bridge, "item:files/a");
    assert!(row.supports_action(Action::ShowContextMenu));
    assert_eq!(
        bridge.request(&request(row_id, Action::ShowContextMenu)),
        Some(("item:files/a", AccessAction::ShowContextMenu))
    );
    let (refresh_id, refresh) = node(&update, &bridge, "choice:refresh");
    assert_eq!(refresh.keyboard_shortcut(), Some("F5"));
    assert_eq!(refresh.description(), Some("F5"));
    assert_eq!(
        bridge.request(&request(refresh_id, Action::ShowContextMenu)),
        None
    );
    // Without the commands, nothing of them.
    let bare = bridge.update_with_locale(surface.accessibility(), None, None);
    let row = node(&bare, &bridge, "item:files/a").1;
    assert!(!row.supports_action(Action::ShowContextMenu));
    assert_eq!(
        bridge.request(&request(row_id, Action::ShowContextMenu)),
        None
    );
    let refresh = node(&bare, &bridge, "choice:refresh").1;
    assert_eq!(refresh.keyboard_shortcut(), None);

    // What the window receives on each platform (MK-12).
    let ctrl_h = Shortcut::new(ShortcutKey::Letter('h')).with_primary();
    let root = Widget::Group {
        id: "root".into(),
        label: String::new(),
        children: vec![Widget::Choice(Choice {
            id: "hide".into(),
            label: "Hide".into(),
            enabled: true,
        })],
    };
    let document = Document::new("apps".into(), "Apps".into(), root)
        .unwrap()
        .with_action("hide")
        .unwrap()
        .with_shortcut("hide", ctrl_h)
        .unwrap();
    let labels = Labels::english();
    let pc = Commands::new(&document, &labels, Platform::Pc);
    assert_eq!(pc.shortcut("choice:hide"), Some("Ctrl+H"));
    assert!(!pc.has_menu("choice:hide"));
    let mac = Commands::new(&document, &labels, Platform::Mac);
    assert_eq!(mac.shortcut("choice:hide"), None);
}
