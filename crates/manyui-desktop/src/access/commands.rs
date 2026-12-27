// SPDX-FileCopyrightText: 2026 ManyUI-rs contributors
// SPDX-License-Identifier: MIT

//! What the document drawn declares of commands, for assistive technology
//! (MUI-068 MK-21 to MK-23): which rows and tiles open a menu, and the
//! shortcut of each action.
//!
//! `manyui-raster` gives each item of an open row menu its keyboard
//! shortcut in its accessibility tree ([`manyui_raster::AccessNode::keyboard_shortcut`]).
//! What it does not know is the platform's: the shortcut of an action
//! (MUI-051) as the window receives it (MK-12), and whether a row has a
//! menu, which assistive technology opens with `ShowContextMenu` (MK-23).
//! The surface computes them with each frame it draws, from the document
//! drawn, and publishes them with its tree ([`crate::Surface::commands`]).

use std::collections::{HashMap, HashSet};

use manyui_core::{
    bare_shortcut_refused, has_menus, menu_entries, shortcut_hint, Document, Labels, Widget,
};
use manyui_raster::receivable;

use crate::keys::Platform;

/// The rows with a menu and the actions' shortcuts of one document drawn.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Commands {
    /// The keys of the row and tile nodes (`item:<widget>/<item>`) that
    /// have a menu entry (CM-06).
    menus: HashSet<String>,
    /// The hint of each action's shortcut the window receives, by the key
    /// of the action's node (`choice:<id>`).
    shortcuts: HashMap<String, String>,
}

impl Commands {
    /// What `document` declares, its hints written with `labels` for
    /// `platform`: an action's shortcut only where the window receives it
    /// ([`receivable`]) and the core does not refuse it on this screen
    /// ([`bare_shortcut_refused`]), as a row menu's hints (MK-12, MK-19).
    #[must_use]
    pub fn new(document: &Document, labels: &Labels<'_>, platform: Platform) -> Self {
        let mut menus = HashSet::new();
        if has_menus(document) {
            for entry in document.entries() {
                let Some((widget, items)) = held(entry.widget) else {
                    continue;
                };
                for item in items {
                    if !menu_entries(document, widget, item).is_empty() {
                        menus.insert(format!("item:{widget}/{item}"));
                    }
                }
            }
        }
        let shortcuts = document
            .shortcuts()
            .iter()
            .filter(|(_, shortcut)| receivable(platform.key_platform(), shortcut))
            .filter(|(_, shortcut)| !bare_shortcut_refused(document, shortcut))
            .filter_map(|(choice, shortcut)| {
                let hint = shortcut_hint(shortcut, labels)?;
                Some((format!("choice:{choice}"), hint))
            })
            .collect();
        Self { menus, shortcuts }
    }

    /// Whether the row or tile node `key` has a menu: assistive technology
    /// may open it (`ShowContextMenu`, MK-23).
    #[must_use]
    pub fn has_menu(&self, key: &str) -> bool {
        self.menus.contains(key)
    }

    /// The hint of the shortcut of the action node `key`, if it has one
    /// the window receives (MK-21).
    #[must_use]
    pub fn shortcut(&self, key: &str) -> Option<&str> {
        self.shortcuts.get(key).map(String::as_str)
    }
}

/// The ID of a tree, table or tiles, and the IDs of the items it holds.
fn held(widget: &Widget) -> Option<(&str, Vec<&str>)> {
    let items = match widget {
        Widget::Tree { rows, .. } => rows.iter().map(|row| row.id.as_str()).collect(),
        Widget::Table { rows, .. } => rows.iter().map(|row| row.id.as_str()).collect(),
        Widget::Tiles { tiles, .. } => tiles.iter().map(|tile| tile.id.as_str()).collect(),
        _ => return None,
    };
    Some((widget.id(), items))
}
