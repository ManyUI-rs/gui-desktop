// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! The AccessKit mapping headless: the updates given for presented frames.

use accesskit::{Action, ActionRequest, Node, NodeId, Role as AkRole, SortDirection, TreeId};
use manyui_core::{
    Align, Choice, Column, Document, FieldValue, Labels, SecretRepeat, Shading, Sort,
    SortDirection as Direction, TableRow, Tile, Tone, TreeRow, Widget,
};
use manyui_raster::PixelRect;

use super::{AccessAction, AccessBridge, AccessLabels};
use crate::{PlatformError, PresentTarget, Presented, Surface, Theme};

/// A screen that accepts every buffer.
struct Screen;

impl PresentTarget for Screen {
    fn present(
        &mut self,
        width: u32,
        height: u32,
        fill: &mut dyn FnMut(u8, &mut [u32]) -> Vec<PixelRect>,
    ) -> Result<(), PlatformError> {
        let mut buffer = vec![0; (width * height) as usize];
        fill(0, &mut buffer);
        Ok(())
    }
}

fn presented(document: Document) -> Surface {
    let mut surface = Surface::new(Theme::default()).unwrap();
    surface.resize(1024, 768, 1.0);
    surface.show(document).unwrap();
    surface.draw(&Labels::english()).unwrap();
    assert_eq!(surface.present(&mut Screen), Ok(Presented::Frame));
    surface
}

fn group(id: &str, label: &str, children: Vec<Widget>) -> Widget {
    Widget::Group {
        id: id.into(),
        label: label.into(),
        children,
    }
}

fn column(header: &str) -> Column {
    Column {
        header: header.into(),
        align: Align::Start,
    }
}

fn form() -> Document {
    Document::new(
        "form".into(),
        "Install".into(),
        group(
            "root",
            "",
            vec![
                Widget::Text {
                    id: "intro".into(),
                    text: "Choose a disk.".into(),
                },
                Widget::Field {
                    id: "size".into(),
                    label: "Size".into(),
                    value: FieldValue::Known("1 TB".into()),
                },
                Widget::Progress {
                    id: "copy".into(),
                    label: "Copying".into(),
                    done: 3,
                    total: Some(10),
                    unit: Some("GB".into()),
                },
                Widget::SecretEntry {
                    id: "pass".into(),
                    label: "Passphrase".into(),
                    repeat: Some(SecretRepeat::Second),
                    length: 7,
                    cursor: true,
                },
                Widget::Choice(Choice {
                    id: "a".into(),
                    label: "Choice a".into(),
                    enabled: true,
                }),
                Widget::Choice(Choice {
                    id: "off".into(),
                    label: "Choice off".into(),
                    enabled: false,
                }),
            ],
        ),
    )
    .unwrap()
    .with_back()
}

fn tree_row(id: &str, depth: usize, expandable: bool, expanded: bool) -> TreeRow {
    TreeRow {
        id: id.into(),
        depth,
        expandable,
        expanded,
        cells: vec![id.rsplit('/').next().unwrap().to_owned(), "4 kB".into()],
    }
}

fn tree_widget() -> Widget {
    Widget::Tree {
        id: "tree".into(),
        columns: vec![column("Name"), column("Size")],
        rows: vec![
            tree_row("/home", 0, true, true),
            tree_row("/home/docs", 1, true, false),
            tree_row("/home/notes.txt", 1, false, false),
        ],
        window: None,
        ancestors: Vec::new(),
        focused: None,
    }
}

fn tree() -> Document {
    Document::new(
        "tree".into(),
        "Tree".into(),
        group("root", "", vec![tree_widget()]),
    )
    .unwrap()
    .with_revision(1)
}

fn table() -> Document {
    Document::new(
        "files".into(),
        "Files".into(),
        group(
            "root",
            "",
            vec![Widget::Table {
                id: "table".into(),
                columns: vec![column("Name"), column("Size")],
                sort: Some(Sort {
                    column: 1,
                    direction: Direction::Descending,
                }),
                rows: (0..3)
                    .map(|n| TableRow {
                        id: format!("r{n}"),
                        cells: vec![format!("file-{n}.txt"), format!("{n} kB")],
                    })
                    .collect(),
                window: None,
                focused: None,
            }],
        ),
    )
    .unwrap()
    .with_revision(1)
}

fn tile(id: &str, frame: bool, (x, y, w, h): (u16, u16, u16, u16)) -> Tile {
    Tile {
        id: id.into(),
        x,
        y,
        w,
        h,
        tone: if frame {
            Tone::Neutral
        } else {
            Tone::Category(1)
        },
        depth: usize::from(!frame),
        frame,
        label: Some(id.rsplit('/').next().unwrap().to_owned()),
        detail: Some("12 MB, 40 %".into()),
    }
}

fn treemap() -> Document {
    Document::new(
        "map".into(),
        "Disk usage".into(),
        group(
            "root",
            "",
            vec![
                Widget::Tiles {
                    id: "tiles".into(),
                    equivalent: "tree".into(),
                    tiles: vec![
                        tile("/home", true, (0, 0, 10_000, 10_000)),
                        tile("/home/docs", false, (0, 1_000, 5_000, 9_000)),
                    ],
                    selected: Some("/home/docs".into()),
                    shading: Shading::Flat,
                    fallback: "Map of the files".into(),
                },
                tree_widget(),
            ],
        ),
    )
    .unwrap()
    .with_revision(1)
}

/// The update's node for `key` of the surface's tree.
fn node<'a>(
    update: &'a accesskit::TreeUpdate,
    bridge: &AccessBridge,
    key: &str,
) -> (NodeId, &'a Node) {
    let id = *bridge
        .ids
        .get(key)
        .unwrap_or_else(|| panic!("no node {key}"));
    let node = update
        .nodes
        .iter()
        .find(|(node, _)| *node == id)
        .map(|(_, node)| node)
        .unwrap();
    (id, node)
}

fn request(id: NodeId, action: Action) -> ActionRequest {
    ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: id,
        data: None,
    }
}

#[test]
fn before_any_frame_the_window_alone_is_given_with_the_title() {
    let mut bridge = AccessBridge::new("DiskMap");
    let update = bridge.update(None);
    assert_eq!(update.nodes.len(), 1);
    let (id, window) = &update.nodes[0];
    assert_eq!(window.role(), AkRole::Window);
    assert_eq!(window.label(), Some("DiskMap"));
    assert!(window.children().is_empty());
    assert_eq!(update.focus, *id);
    assert_eq!(update.tree.as_ref().map(|tree| tree.root), Some(*id));
    assert_eq!(update.tree_id, TreeId::ROOT);
}

#[test]
fn a_form_maps_roles_names_values_states_and_bounds() {
    let surface = presented(form());
    let tree = surface.accessibility().unwrap();
    let mut bridge = AccessBridge::new("App");
    let update = bridge.update(Some(tree));
    assert_eq!(update.nodes.len(), tree.nodes().len());
    let (root, window) = node(&update, &bridge, "window");
    assert_eq!(update.tree.as_ref().unwrap().root, root);
    assert_eq!(
        (window.role(), window.label()),
        (AkRole::Window, Some("Install"))
    );
    let roles: Vec<AkRole> = window
        .children()
        .iter()
        .map(|id| update.nodes.iter().find(|(n, _)| n == id).unwrap().1.role())
        .collect();
    assert_eq!(
        roles,
        [
            AkRole::Heading,
            AkRole::Label,
            AkRole::Label,
            AkRole::ProgressIndicator,
            AkRole::PasswordInput,
            AkRole::ListItem,
            AkRole::ListItem,
            AkRole::Button,
        ]
    );
    // A text's name is its value for AccessKit.
    let (_, intro) = node(&update, &bridge, "widget:intro");
    assert_eq!(intro.value(), Some("Choose a disk."));
    let (_, size) = node(&update, &bridge, "widget:size");
    assert_eq!(size.value(), Some("Size: 1 TB"));
    let (_, copy) = node(&update, &bridge, "widget:copy");
    assert_eq!(copy.label(), Some("Copying"));
    assert_eq!(copy.value(), Some("3/10 GB"));
    assert_eq!(copy.numeric_value(), Some(3.0));
    assert_eq!(copy.max_numeric_value(), Some(10.0));
    // A masked field: masked and a count, never content.
    let (_, pass) = node(&update, &bridge, "widget:pass");
    assert_eq!(pass.label(), Some("Passphrase, confirmation"));
    assert_eq!(pass.value(), Some("masked field, 7 characters"));
    // The first enabled choice: focused, selected, in a set of two.
    let (a_id, a) = node(&update, &bridge, "choice:a");
    assert_eq!(update.focus, a_id);
    assert_eq!(a.label(), Some("Choice a"));
    assert_eq!(a.is_selected(), Some(true));
    // Zero-based for AccessKit; the set's size on its container.
    assert_eq!(a.position_in_set(), Some(0));
    assert_eq!(a.size_of_set(), None);
    assert_eq!(window.size_of_set(), Some(2));
    assert!(a.supports_action(Action::Focus));
    assert!(a.supports_action(Action::Click));
    let (_, off) = node(&update, &bridge, "choice:off");
    assert!(off.is_disabled());
    assert!(!off.supports_action(Action::Click));
    // Bounds in window pixels, inside the window.
    let bounds = a.bounds().unwrap();
    let window_bounds = window.bounds().unwrap();
    assert!(bounds.x0 >= window_bounds.x0 && bounds.x1 <= window_bounds.x1);
    assert!(bounds.y0 >= window_bounds.y0 && bounds.y1 <= window_bounds.y1);
    assert!(bounds.x1 > bounds.x0 && bounds.y1 > bounds.y0);
}

#[test]
fn tree_rows_give_level_position_expansion_and_toggle_actions() {
    let surface = presented(tree());
    let mut bridge = AccessBridge::new("App");
    let update = bridge.update(surface.accessibility());
    let (_, tree) = node(&update, &bridge, "widget:tree");
    assert_eq!(tree.role(), AkRole::Tree);
    assert_eq!(tree.row_count(), Some(3));
    assert_eq!(tree.size_of_set(), Some(3));
    assert_eq!(tree.column_count(), Some(2));
    let (home_id, home) = node(&update, &bridge, "item:tree//home");
    assert_eq!(update.focus, home_id);
    assert_eq!(home.role(), AkRole::TreeItem);
    assert_eq!(home.label(), Some("home, Size: 4 kB"));
    // Zero-based for AccessKit: the first row of the top level.
    assert_eq!(home.level(), Some(0));
    assert_eq!(home.position_in_set(), Some(0));
    assert_eq!(home.is_expanded(), Some(true));
    assert_eq!(home.is_selected(), Some(true));
    assert!(home.supports_action(Action::Collapse));
    assert!(!home.supports_action(Action::Expand));
    let (docs_id, docs) = node(&update, &bridge, "item:tree//home/docs");
    assert_eq!(docs.level(), Some(1));
    assert_eq!(docs.position_in_set(), Some(1));
    assert_eq!(docs.is_expanded(), Some(false));
    assert_eq!(docs.is_selected(), Some(false));
    assert!(docs.supports_action(Action::Expand));
    let (_, notes) = node(&update, &bridge, "item:tree//home/notes.txt");
    assert_eq!(notes.is_expanded(), None);
    assert!(!notes.supports_action(Action::Expand));
    // Requests come back as the node's key and the surface's action.
    assert_eq!(
        bridge.request(&request(docs_id, Action::Expand)),
        Some(("item:tree//home/docs", AccessAction::Expand))
    );
    assert_eq!(
        bridge.request(&request(docs_id, Action::ScrollIntoView)),
        Some(("item:tree//home/docs", AccessAction::ScrollIntoView))
    );
    assert_eq!(
        bridge.request(&request(docs_id, Action::ShowContextMenu)),
        None
    );
}

#[test]
fn table_headers_carry_the_sort_and_cells_their_column() {
    let surface = presented(table());
    let mut bridge = AccessBridge::new("App");
    let update = bridge.update(surface.accessibility());
    let (_, table) = node(&update, &bridge, "widget:table");
    assert_eq!(table.role(), AkRole::Table);
    assert_eq!(
        (table.row_count(), table.column_count()),
        (Some(3), Some(2))
    );
    let (_, size) = node(&update, &bridge, "header:table/1");
    assert_eq!(size.role(), AkRole::ColumnHeader);
    assert_eq!(size.label(), Some("Size"));
    assert_eq!(size.sort_direction(), Some(SortDirection::Descending));
    assert_eq!(size.column_index(), Some(1));
    let (_, row) = node(&update, &bridge, "item:table/r1");
    assert_eq!(row.role(), AkRole::Row);
    assert_eq!(row.label(), Some("file-1.txt, Size: 1 kB"));
    let (_, cell) = node(&update, &bridge, "cell:table/r1/1");
    assert_eq!((cell.role(), cell.label()), (AkRole::Cell, Some("1 kB")));
    assert_eq!(cell.column_index(), Some(1));
}

#[test]
fn tiles_are_a_list_holding_the_selected_tile() {
    let surface = presented(treemap());
    let mut bridge = AccessBridge::new("App");
    let update = bridge.update(surface.accessibility());
    let (_, tiles) = node(&update, &bridge, "widget:tiles");
    assert_eq!(
        (tiles.role(), tiles.label()),
        (AkRole::List, Some("Map of the files"))
    );
    assert_eq!(tiles.children().len(), 1);
    assert_eq!(tiles.size_of_set(), Some(2));
    let (tile_id, tile) = node(&update, &bridge, "item:tiles//home/docs");
    assert_eq!(tiles.children(), [tile_id]);
    assert_eq!(update.focus, tile_id);
    assert_eq!(tile.role(), AkRole::ListItem);
    assert_eq!(tile.label(), Some("docs, 12 MB, 40 %"));
    assert_eq!(tile.is_selected(), Some(true));
    // The detail is in the name: not said twice as a description.
    assert_eq!(tile.description(), None);
    assert!(tile.supports_action(Action::Click));
}

#[test]
fn ids_stay_for_the_same_key_and_requests_for_gone_nodes_find_nothing() {
    let mut bridge = AccessBridge::new("App");
    let form = presented(form());
    let first = bridge.update(form.accessibility());
    let (a, _) = node(&first, &bridge, "choice:a");
    let (window, _) = node(&first, &bridge, "window");
    let again = bridge.update(form.accessibility());
    assert_eq!(first, again);
    // Another screen: the window keeps its ID, the choice is gone.
    let tree = presented(tree());
    let other = bridge.update(tree.accessibility());
    assert_eq!(node(&other, &bridge, "window").0, window);
    assert_eq!(bridge.request(&request(a, Action::Click)), None);
    assert!(other.nodes.iter().all(|(id, _)| *id != a));
    // The background: the window alone, under the same ID.
    let blank = bridge.update(None);
    assert_eq!(blank.nodes.len(), 1);
    assert_eq!(blank.nodes[0].0, window);
    assert_eq!(blank.nodes[0].1.label(), Some("App"));
}

#[test]
fn tree_rows_say_their_state_and_level_in_the_description_too() {
    let surface = presented(tree());
    let mut bridge = AccessBridge::new("App");
    let update = bridge.update(surface.accessibility());
    // The AT-SPI adapter drops expanded and level: the description says
    // them, the name stays the cells.
    let (_, home) = node(&update, &bridge, "item:tree//home");
    assert_eq!(home.description(), Some("expanded, level 1"));
    assert_eq!(home.label(), Some("home, Size: 4 kB"));
    let (_, docs) = node(&update, &bridge, "item:tree//home/docs");
    assert_eq!(docs.description(), Some("collapsed, level 2"));
    assert_eq!(docs.is_expanded(), Some(false));
    // Not expandable: the level only.
    let (_, notes) = node(&update, &bridge, "item:tree//home/notes.txt");
    assert_eq!(notes.description(), Some("level 2"));
    // In the host's language.
    bridge.set_labels(AccessLabels::french());
    let update = bridge.update(surface.accessibility());
    let (_, home) = node(&update, &bridge, "item:tree//home");
    assert_eq!(home.description(), Some("déplié, niveau 1"));
    let (_, docs) = node(&update, &bridge, "item:tree//home/docs");
    assert_eq!(docs.description(), Some("replié, niveau 2"));
    // Other roles get none of it.
    let (_, tree) = node(&update, &bridge, "widget:tree");
    assert_eq!(tree.description(), None);
}

#[test]
fn a_drawing_area_is_a_canvas_with_its_text_equivalent() {
    let surface = presented(
        Document::new(
            "pen".into(),
            "Pen".into(),
            Widget::Drawing {
                id: "pad".into(),
                name: "Test area".into(),
                text: "No stroke".into(),
                strokes: Vec::new(),
            },
        )
        .unwrap(),
    );
    let mut bridge = AccessBridge::new("App");
    let update = bridge.update(surface.accessibility());
    let (_, pad) = node(&update, &bridge, "widget:pad");
    assert_eq!(pad.role(), AkRole::Canvas);
    assert_eq!(pad.label(), Some("Test area"));
    assert_eq!(pad.description(), Some("No stroke"));
}
