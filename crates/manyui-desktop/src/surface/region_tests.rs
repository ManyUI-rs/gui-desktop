// SPDX-FileCopyrightText: 2026 ManyUI-rs contributors
// SPDX-License-Identifier: MIT

//! Layout regions on the surface headless (MUI-070 step 4): F6 between
//! regions, a splitter's drag, click, double click, keys and assistive
//! technology's moves, each giving one checked split intent, the resize
//! rule, and the AccessKit landmarks and splitter.

use accesskit::{
    Action, ActionData, ActionRequest, Node, NodeId, Orientation, Role as AkRole, TreeId,
    TreeUpdate,
};
use manyui_core::{Align, Column, RegionRole, TableRow};

use super::tests::{frame, key, Memory};
use super::*;
use crate::access::AccessBridge;

/// The regions' indices in document order.
const PLACES: usize = 1;

/// The node of the places' splitter.
const KEY: &str = "splitter:places";

fn group(id: &str, label: &str, children: Vec<Widget>) -> Widget {
    Widget::Group {
        id: id.into(),
        label: label.into(),
        children,
    }
}

fn table(id: &str, rows: &[&str]) -> Widget {
    Widget::Table {
        id: id.into(),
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
    }
}

fn text(id: &str, text: &str) -> Widget {
    Widget::Text {
        id: id.into(),
        text: text.into(),
    }
}

/// FileManager's browser: a path bar (`Toolbar`), places (`Navigation`),
/// files (`Main`), a preview (`Aside`) holding text only, and a status
/// footer.
fn browser() -> Document {
    let path = Widget::TextEntry {
        id: "path".into(),
        label: "Path".into(),
        value: "/home/user".into(),
        caret: 10,
        max_length: 1024,
        enabled: true,
        error: None,
    };
    let places = table("place-list", &["home", "music", "usb"]);
    let files = table("file-list", &["notes.txt", "photo.png", "report.pdf"]);
    let root = group(
        "root",
        "",
        vec![
            group("bar", "Location", vec![path]),
            group("places", "Places", vec![places]),
            group("files", "Files", vec![files]),
            group("preview", "Preview", vec![text("details", "4 KiB")]),
        ],
    );
    let roles = [
        ("bar", RegionRole::Toolbar),
        ("places", RegionRole::Navigation),
        ("files", RegionRole::Main),
        ("preview", RegionRole::Aside),
    ];
    Document::new("browser".into(), "Home".into(), root)
        .unwrap()
        .with_footer(vec![text("status", "3 files")])
        .unwrap()
        .with_regions(&roles)
        .unwrap()
}

/// A `width` × `height` window at scale 1 showing the browser, its first
/// frame presented.
fn shown(width: u32, height: u32) -> (Surface, Memory) {
    let mut surface = Surface::new(Theme::default(), crate::MissingGlyphs::Replace).unwrap();
    surface.resize(width, height, 1.0);
    surface.show(browser()).unwrap();
    let mut target = Memory::new(2);
    frame(&mut surface, &mut target);
    (surface, target)
}

fn centre(surface: &Surface, target: Target) -> (f64, f64) {
    let rect = surface.shown_targets().unwrap().rect(target).unwrap();
    (
        f64::from(rect.x + rect.width / 2),
        f64::from(rect.y + rect.height / 2),
    )
}

/// The split intent of the places, as the surface gives it.
fn split(pixels: u16, collapsed: bool) -> Input {
    Input::Split(SplitIntent {
        screen_id: "browser".into(),
        revision: None,
        region: "places".into(),
        pixels,
        collapsed,
    })
}

fn focus_key(surface: &Surface) -> Option<String> {
    let tree = surface.accessibility()?;
    tree.focus().map(|node| node.key.clone())
}

/// The places' splitter in the tree on screen: its width, least and
/// greatest width.
fn splitter(surface: &Surface) -> (u16, u16, u16) {
    let tree = surface.accessibility().unwrap();
    let node = tree.get(KEY).unwrap();
    let range = node.value_range.unwrap();
    (range.value, range.min, range.max)
}

#[test]
fn the_desktop_stands_regions_side_by_side_from_960_logical_pixels() {
    let drawn = |width, height| {
        let (surface, _) = shown(width, height);
        let targets = surface.shown_targets().unwrap();
        targets.rect(Target::Splitter(PLACES)).is_some()
    };
    assert!(drawn(1024, 768));
    // One region at a time below, in MUI-044's medium class.
    assert!(!drawn(900, 700));
}

#[test]
fn f6_moves_between_regions_and_a_text_entry_keeps_it() {
    let (mut surface, mut target) = shown(1280, 800);
    assert_eq!(surface.focused_collection(), Some(Collection::Table));
    // Files, then the path bar: the preview and the footer have no zone.
    assert_eq!(surface.key(key(Key::NextRegion)), Input::Redraw);
    assert_eq!(surface.focused_entry(), Some("path"));
    frame(&mut surface, &mut target);
    // F6 is not an edit in a text entry.
    assert_eq!(surface.key(key(Key::NextRegion)), Input::Redraw);
    assert_eq!(surface.focused_entry(), None);
    frame(&mut surface, &mut target);
    let focus = focus_key(&surface).unwrap();
    assert!(focus.contains("place-list"), "{focus}");
    assert_eq!(surface.key(key(Key::PreviousRegion)), Input::Redraw);
    assert_eq!(surface.focused_entry(), Some("path"));
    // Never on auto-repeat (LR-22).
    let mut held = key(Key::NextRegion);
    held.repeat = true;
    assert_eq!(surface.key(held), Input::Ignored);
    assert_eq!(surface.focused_entry(), Some("path"));
}

#[test]
fn a_drag_gives_one_split_when_the_button_goes_up() {
    let (mut surface, mut target) = shown(1280, 800);
    let (x, y) = centre(&surface, Target::Splitter(PLACES));
    assert_eq!(surface.pointer_moved(x, y), Input::Ignored);
    assert_eq!(surface.pointed(), Some(Target::Splitter(PLACES)));
    assert_eq!(surface.button(true, 0), Input::Redraw);
    frame(&mut surface, &mut target);
    assert_eq!(focus_key(&surface).as_deref(), Some("splitter:places"));
    // While it is dragged, nothing reaches the application (LR-26).
    assert_eq!(surface.pointer_moved(x + 40.0, y), Input::Redraw);
    frame(&mut surface, &mut target);
    assert_eq!(splitter(&surface).0, 260);
    assert_eq!(surface.button(false, 100), split(260, false));
    // Once: the next move is hover only.
    assert_eq!(surface.pointer_moved(x + 80.0, y), Input::Ignored);
    frame(&mut surface, &mut target);
    assert_eq!(splitter(&surface).0, 260);
}

#[test]
fn a_click_on_a_splitter_gives_nothing_and_a_double_click_collapses() {
    let (mut surface, mut target) = shown(1280, 800);
    let (x, y) = centre(&surface, Target::Splitter(PLACES));
    surface.pointer_moved(x, y);
    assert_eq!(surface.button(true, 0), Input::Redraw);
    assert_eq!(surface.button(false, 10), Input::Ignored);
    frame(&mut surface, &mut target);
    assert_eq!(splitter(&surface).0, 220);
    assert_eq!(surface.button(true, 100), Input::Redraw);
    assert_eq!(surface.button(false, 110), split(220, true));
    frame(&mut surface, &mut target);
    // Collapsed into the region bar, the focus back outside it (LR-31).
    let targets = surface.shown_targets().unwrap();
    assert!(targets.rect(Target::Splitter(PLACES)).is_none());
    assert!(targets.rect(Target::Region(PLACES)).is_some());
    assert_eq!(surface.focused_collection(), Some(Collection::Table));
}

#[test]
fn left_and_right_move_a_focused_splitter() {
    let (mut surface, mut target) = shown(1280, 800);
    let focus = surface.access_action(KEY, AccessAction::Focus);
    assert_eq!(focus, Input::Redraw);
    frame(&mut surface, &mut target);
    assert_eq!(surface.key(key(Key::Right)), split(236, false));
    frame(&mut surface, &mut target);
    assert_eq!(surface.key(key(Key::Left)), split(220, false));
    frame(&mut surface, &mut target);
    // Tab leaves it: Left and Right are the table's again.
    assert_eq!(surface.key(key(Key::NextZone)), Input::Redraw);
    frame(&mut surface, &mut target);
    assert_eq!(surface.focused_collection(), Some(Collection::Table));
}

#[test]
fn assistive_technology_sets_and_steps_a_splitter_without_the_focus() {
    let (mut surface, mut target) = shown(1280, 800);
    let before = focus_key(&surface);
    // Main keeps 320 of 1280: 220 + (764 - 320) at most.
    assert_eq!(splitter(&surface), (220, 120, 664));
    let set = surface.access_action(KEY, AccessAction::SetValue(900));
    assert_eq!(set, split(664, false));
    frame(&mut surface, &mut target);
    assert_eq!(splitter(&surface).0, 664);
    let down = surface.access_action(KEY, AccessAction::Decrement);
    assert_eq!(down, split(648, false));
    frame(&mut surface, &mut target);
    let up = surface.access_action(KEY, AccessAction::Increment);
    assert_eq!(up, split(664, false));
    frame(&mut surface, &mut target);
    assert_eq!(focus_key(&surface), before);
    // Nowhere else.
    let set = AccessAction::SetValue(300);
    assert_eq!(surface.access_action("widget:files", set), Input::Ignored);
}

#[test]
fn a_resize_keeps_the_sidebars_width_and_sends_nothing() {
    let (mut surface, mut target) = shown(1280, 800);
    let set = surface.access_action(KEY, AccessAction::SetValue(300));
    assert_eq!(set, split(300, false));
    frame(&mut surface, &mut target);
    let (_, _, most) = splitter(&surface);
    surface.resize(1600, 900, 1.0);
    frame(&mut surface, &mut target);
    // The places keep 300, and `Main` takes the 320 more (LR-29).
    let (width, _, wider) = splitter(&surface);
    assert_eq!(width, 300);
    assert_eq!(wider, most + 320);
}

/// The update's node of `role`, and its ID.
fn by_role(update: &TreeUpdate, role: AkRole) -> (NodeId, &Node) {
    let (id, node) = update
        .nodes
        .iter()
        .find(|(_, node)| node.role() == role)
        .unwrap_or_else(|| panic!("no {role:?}"));
    (*id, node)
}

#[test]
fn regions_are_landmarks_and_the_splitter_has_a_value() {
    let (surface, _) = shown(1280, 800);
    let mut bridge = AccessBridge::new("Files");
    let update = bridge.update(surface.accessibility());
    for (role, label) in [
        (AkRole::Toolbar, "Location"),
        (AkRole::Navigation, "Places"),
        (AkRole::Main, "Files"),
        (AkRole::Complementary, "Preview"),
    ] {
        let (_, node) = by_role(&update, role);
        assert_eq!(node.label(), Some(label));
        // Never a role description: AT-SPI would make it Extended (LR-34a).
        assert_eq!(node.role_description(), None);
    }
    // The footer is a group named Status, not a landmark.
    let status = |node: &Node| node.role() == AkRole::Group && node.label() == Some("Status");
    assert!(update.nodes.iter().any(|(_, node)| status(node)));
    let (id, node) = by_role(&update, AkRole::Splitter);
    assert_eq!(node.label(), Some("Places"));
    assert_eq!(node.orientation(), Some(Orientation::Vertical));
    assert_eq!(node.numeric_value(), Some(220.0));
    assert_eq!(node.min_numeric_value(), Some(120.0));
    assert_eq!(node.max_numeric_value(), Some(664.0));
    assert_eq!(node.numeric_value_step(), Some(16.0));
    for action in [Action::SetValue, Action::Increment, Action::Decrement] {
        assert!(node.supports_action(action), "{action:?}");
    }
    assert!(!node.supports_action(Action::Click));
    let request = |action, data| ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: id,
        data,
    };
    let set = request(Action::SetValue, Some(ActionData::NumericValue(300.4)));
    let asked = bridge.request(&set);
    assert_eq!(asked, Some((KEY, AccessAction::SetValue(300))));
    let nan = request(Action::SetValue, Some(ActionData::NumericValue(f64::NAN)));
    assert_eq!(bridge.request(&nan), None);
    let up = bridge.request(&request(Action::Increment, None));
    assert_eq!(up, Some((KEY, AccessAction::Increment)));
    // Not on a landmark.
    let (main, _) = by_role(&update, AkRole::Main);
    let other = ActionRequest {
        target_node: main,
        ..request(Action::Decrement, None)
    };
    assert_eq!(bridge.request(&other), None);
}
