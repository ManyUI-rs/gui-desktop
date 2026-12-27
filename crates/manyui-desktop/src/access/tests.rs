// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! The AccessKit mapping headless: the updates given for presented frames.

use accesskit::{Action, ActionRequest, Node, NodeId, Role as AkRole, SortDirection, TreeId};
use manyui_core::{
    Align, Choice, Column, Document, FieldValue, InstrumentKind, Labels, NonFinite, Range,
    RangeRole, SecretRepeat, Shading, Sort, SortDirection as Direction, TableRow, Tile, Tone,
    TraitValue, TreeRow, Widget,
};
use manyui_raster::{PixelRect, Role};

use super::{AccessAction, AccessBridge, AccessLabels};
use crate::{PlatformError, PresentTarget, Presented, Surface, Theme};

/// A screen that accepts every buffer.
pub(super) struct Screen;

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

pub(super) fn presented(document: Document) -> Surface {
    let mut surface = Surface::new(Theme::default(), crate::MissingGlyphs::Replace).unwrap();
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
pub(super) fn node<'a>(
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

pub(super) fn request(id: NodeId, action: Action) -> ActionRequest {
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

fn instrument(
    id: &str,
    kind: InstrumentKind,
    (name, text, display): (&str, &str, Option<&str>),
    ranges: Vec<Range>,
    traits: Vec<(&str, TraitValue)>,
) -> Widget {
    Widget::Instrument {
        id: id.into(),
        kind,
        name: name.into(),
        text: text.into(),
        display: display.map(str::to_owned),
        ranges,
        traits: traits
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .collect(),
    }
}

fn plant(widget: Widget) -> Document {
    Document::new("plant".into(), "Plant".into(), widget).unwrap()
}

fn text(text: &str) -> TraitValue {
    TraitValue::Text(text.into())
}

fn pressure() -> Widget {
    instrument(
        "p",
        InstrumentKind::Gauge,
        ("Pression d’entrée", "4,2 bar, normale", Some("4,2 bar")),
        vec![
            Range {
                from: 0.0,
                to: 6.0,
                role: RangeRole::Normal,
            },
            Range {
                from: 8.0,
                to: 10.0,
                role: RangeRole::Alarm,
            },
        ],
        vec![
            ("value", TraitValue::Number(4.2)),
            ("max", TraitValue::Number(10.0)),
            ("step", TraitValue::Number(0.1)),
            ("unit", text("bar")),
        ],
    )
}

/// The instrument node `key` of the surface's frame, mapped with its
/// instruments and `labels`.
fn mapped(surface: &Surface, labels: AccessLabels, key: &str) -> Node {
    let mut bridge = AccessBridge::new("App");
    bridge.set_labels(labels);
    let update = bridge.update_with(surface.accessibility(), surface.instruments());
    node(&update, &bridge, key).1.clone()
}

/// An instrument gives no number: Orca speaks a Value interface's number
/// as Python writes it ("4.2" on a French screen) before the name's value
/// text, and its flat review says the role and that number instead of the
/// name (Orca 50.3, nix/tests/orca-instruments.nix).
fn assert_no_number(node: &Node) {
    assert_eq!(node.numeric_value(), None);
    assert_eq!(node.min_numeric_value(), None);
    assert_eq!(node.max_numeric_value(), None);
}

#[test]
fn a_gauge_is_a_meter_named_with_its_value_and_range() {
    let surface = presented(plant(pressure()));
    let gauge = mapped(&surface, AccessLabels::french(), "widget:p");
    assert_eq!(gauge.role(), AkRole::Meter);
    // What the drawing shows is in the name, which every Orca mode says
    // (flat review says nothing else): the name, the value text as drawn,
    // in the screen's language, and the range it is drawn in, by its role.
    assert_eq!(
        gauge.label(),
        Some("Pression d’entrée, 4,2 bar, dans la plage normale")
    );
    assert_eq!(gauge.value(), Some("4,2 bar"));
    assert_no_number(&gauge);
    // The description is the host's text.
    assert_eq!(gauge.description(), Some("4,2 bar, normale"));
    assert!(!gauge.supports_action(Action::Focus));
    assert!(!gauge.supports_action(Action::Click));
    assert!(gauge.bounds().is_some());
    let gauge = mapped(&surface, AccessLabels::english(), "widget:p");
    assert_eq!(
        gauge.label(),
        Some("Pression d’entrée, 4,2 bar, in the normal range")
    );
}

#[test]
fn without_the_instruments_an_instrument_is_a_group_saying_its_value() {
    let surface = presented(plant(pressure()));
    let mut bridge = AccessBridge::new("App");
    let update = bridge.update(surface.accessibility());
    let (_, gauge) = node(&update, &bridge, "widget:p");
    assert_eq!(gauge.role(), AkRole::Group);
    assert_eq!(gauge.label(), Some("Pression d’entrée"));
    assert_eq!(gauge.numeric_value(), None);
    assert_eq!(gauge.description(), Some("4,2 bar, normale"));
}

#[test]
fn a_value_written_by_the_renderer_is_said_before_the_text() {
    let surface = presented(plant(instrument(
        "t",
        InstrumentKind::Thermometer,
        ("Oil", "Warm", None),
        vec![Range {
            from: 60.0,
            to: 120.0,
            role: RangeRole::Warning,
        }],
        vec![("value", TraitValue::Number(75.0))],
    )));
    let oil = mapped(&surface, AccessLabels::english(), "widget:t");
    assert_eq!(oil.role(), AkRole::Meter);
    assert_eq!(oil.value(), Some("75 \u{B0}C"));
    assert_eq!(oil.label(), Some("Oil, 75 \u{B0}C, in the warning range"));
    assert_no_number(&oil);
    assert_eq!(oil.description(), Some("Warm"));
}

#[test]
fn a_value_that_is_not_a_number_gives_no_numbers_only_the_display() {
    let surface = presented(plant(instrument(
        "f",
        InstrumentKind::Tank,
        ("Level", "Sensor fault, level unknown", Some("Sensor fault")),
        vec![Range {
            from: 0.0,
            to: 100.0,
            role: RangeRole::Normal,
        }],
        vec![("value", TraitValue::NonFinite(NonFinite::Nan))],
    )));
    let level = mapped(&surface, AccessLabels::english(), "widget:f");
    assert_eq!(level.role(), AkRole::Meter);
    assert_no_number(&level);
    assert_eq!(level.value(), Some("Sensor fault"));
    // No range is said for a value that is not drawn on the scale.
    assert_eq!(level.label(), Some("Level, Sensor fault"));
    assert_eq!(level.description(), Some("Sensor fault, level unknown"));
}

#[test]
fn a_kpi_tile_is_named_with_its_difference_from_the_target() {
    let surface = presented(plant(instrument(
        "k",
        InstrumentKind::Kpitile,
        ("Energy", "Above target", None),
        Vec::new(),
        vec![
            ("value", TraitValue::Number(120.0)),
            ("target", TraitValue::Number(100.0)),
            ("unit", text("kWh")),
        ],
    )));
    let energy = mapped(&surface, AccessLabels::english(), "widget:k");
    assert_eq!(energy.role(), AkRole::Meter);
    // No bounds were ever said: no number at all now.
    assert_no_number(&energy);
    assert_eq!(
        energy.label(),
        Some("Energy, 120 kWh, from target: +20 kWh")
    );
    assert_eq!(energy.description(), Some("Above target"));
}

#[test]
fn an_led_is_an_image_named_with_on_or_off_never_a_colour() {
    for (on, en, fr) in [(true, "on", "allumé"), (false, "off", "éteint")] {
        let surface = presented(plant(instrument(
            "l",
            InstrumentKind::Led,
            ("Pump", "Pump state from the PLC", None),
            Vec::new(),
            vec![("value", TraitValue::Bool(on))],
        )));
        let lamp = mapped(&surface, AccessLabels::english(), "widget:l");
        assert_eq!(lamp.role(), AkRole::Image);
        // Orca's flat review says an image's name only.
        assert_eq!(lamp.label(), Some(format!("Pump, {en}").as_str()));
        assert_no_number(&lamp);
        assert_eq!(lamp.description(), Some("Pump state from the PLC"));
        let lamp = mapped(&surface, AccessLabels::french(), "widget:l");
        assert_eq!(lamp.label(), Some(format!("Pump, {fr}").as_str()));
    }
}

#[test]
fn a_stack_light_says_each_tier_by_its_label_and_state() {
    let surface = presented(plant(instrument(
        "s",
        InstrumentKind::Stacklight,
        ("Line 2", "Running, warning pending", None),
        Vec::new(),
        vec![
            (
                "labels",
                TraitValue::Array(vec![text("Fault"), text("Warning"), text("Running")]),
            ),
            (
                "value",
                TraitValue::Array(vec![text("off"), text("blink"), text("on")]),
            ),
        ],
    )));
    assert_eq!(
        surface.instruments().unwrap().is_fallback("widget:s"),
        Some(false)
    );
    let light = mapped(&surface, AccessLabels::english(), "widget:s");
    assert_eq!(light.role(), AkRole::Image);
    let name = light.label().unwrap();
    assert_eq!(name, "Line 2, Fault: off, Warning: blinking, Running: on");
    assert_eq!(light.description(), Some("Running, warning pending"));
    // Never the lamps' colours.
    for colour in ["red", "amber", "green", "blue"] {
        assert!(!name.contains(colour), "{colour}");
    }
    let light = mapped(&surface, AccessLabels::french(), "widget:s");
    assert_eq!(
        light.label(),
        Some("Line 2, Fault\u{a0}: éteint, Warning\u{a0}: clignotant, Running\u{a0}: allumé")
    );
}

#[test]
fn a_bar_graph_says_each_bar_as_drawn() {
    let surface = presented(plant(instrument(
        "b",
        InstrumentKind::Bargraph,
        ("Flows", "Both pumps delivering", None),
        Vec::new(),
        vec![
            (
                "bars",
                TraitValue::Array(vec![text("Pump A"), text("Pump B")]),
            ),
            (
                "value",
                TraitValue::Array(vec![TraitValue::Number(3.0), TraitValue::Number(4.5)]),
            ),
            ("unit", text("m3/h")),
        ],
    )));
    let flows = mapped(&surface, AccessLabels::english(), "widget:b");
    assert_eq!(flows.role(), AkRole::Image);
    assert_no_number(&flows);
    assert_eq!(
        flows.label(),
        Some("Flows, Pump A: 3 m3/h, Pump B: 4.5 m3/h")
    );
    assert_eq!(flows.description(), Some("Both pumps delivering"));
}

#[test]
fn an_instrument_drawn_as_its_text_says_only_that_text() {
    // A tier without a label: the renderer draws the text equivalent in a
    // box, and the bridge says no more than that box.
    let surface = presented(plant(instrument(
        "s",
        InstrumentKind::Stacklight,
        ("Line 2", "Fault lamp lit", None),
        Vec::new(),
        vec![
            (
                "labels",
                TraitValue::Array(vec![text("Fault"), text(" "), text("Running")]),
            ),
            ("value", TraitValue::Array(vec![text("on")])),
        ],
    )));
    let fallbacks = surface.shown_targets().unwrap().instrument_fallbacks();
    assert_eq!(fallbacks, [("s".to_owned(), InstrumentKind::Stacklight)]);
    assert_eq!(
        surface.instruments().unwrap().is_fallback("widget:s"),
        Some(true)
    );
    let light = mapped(&surface, AccessLabels::english(), "widget:s");
    assert_eq!(light.role(), AkRole::Group);
    // Named with the box's text, and no description: Orca says a panel's
    // description twice (as its text and as its description) and its flat
    // review says the name only.
    assert_eq!(light.label(), Some("Line 2, Fault lamp lit"));
    assert_eq!(light.value(), None);
    assert_eq!(light.description(), None);
}

#[test]
fn the_role_of_an_instrument_alone_is_a_group() {
    assert_eq!(super::role(Role::Instrument), AkRole::Group);
}
