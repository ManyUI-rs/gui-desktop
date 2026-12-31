// SPDX-FileCopyrightText: 2026 ManyUI-rs contributors
// SPDX-License-Identifier: MIT

//! The initial focus chosen by the host (MUI-075 IF-27) on the surface
//! headless: the first tree given to AccessKit for a new screen has its
//! focus on the marked zone's node, the focused row within a tree or
//! table, with no live region and no node added; a document without the
//! mark starts where it did. FileManager's return from a question to its
//! places (IF-32).

use accesskit::{NodeId, TreeUpdate};
use manyui_core::{Align, Column, ItemAction, RegionRole, TableRow};

use super::tests::{choice, document, frame, key, Memory};
use super::*;
use crate::access::AccessBridge;

fn group(id: &str, label: &str, children: Vec<Widget>) -> Widget {
    Widget::Group {
        id: id.into(),
        label: label.into(),
        children,
    }
}

fn table(id: &str, rows: &[&str], focused: Option<&str>) -> Widget {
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
        focused: focused.map(Into::into),
    }
}

fn entry(id: &str, label: &str) -> Widget {
    Widget::TextEntry {
        id: id.into(),
        label: label.into(),
        value: "/home/user".into(),
        caret: 10,
        max_length: 1024,
        enabled: true,
        error: None,
    }
}

fn text(id: &str, text: &str) -> Widget {
    Widget::Text {
        id: id.into(),
        text: text.into(),
    }
}

/// An erase confirmation whose first choice is the destructive one, and
/// Back a safe choice after it (IF-20).
fn question() -> Document {
    document(
        "erase-1",
        vec![
            text("text", "Erase every partition of the disk?"),
            choice("erase"),
            choice("back"),
        ],
    )
}

/// A form: two tables, the second with its `focused` row, an entry, then
/// Erase and Back, marked on `mark`.
fn form(mark: Option<&str>) -> Document {
    let doc = document(
        "format",
        vec![
            table("disks", &["sda", "sdb"], None),
            table("parts", &["sda1", "sda2"], Some("sda2")),
            entry("name", "Name"),
            choice("erase"),
            choice("back"),
        ],
    )
    .with_revision(1);
    match mark {
        Some(id) => doc.with_initial_focus(id).unwrap(),
        None => doc,
    }
}

/// The regions' indices in document order.
const PLACES: usize = 1;
const FILES: usize = 2;

/// FileManager's browser, screen instance `screen`: a path bar
/// (`Toolbar`), the places (`Navigation`) with Music their `focused` row,
/// the files (`Main`), a preview (`Aside`) and a status footer.
fn browser(screen: &str) -> Document {
    let root = group(
        "root",
        "",
        vec![
            group("bar", "Location", vec![entry("path", "Path")]),
            group(
                "places",
                "Places",
                vec![table(
                    "place-list",
                    &["home", "music", "usb"],
                    Some("music"),
                )],
            ),
            group(
                "files",
                "Files",
                vec![table(
                    "file-list",
                    &["notes.txt", "photo.png", "report.pdf"],
                    None,
                )],
            ),
            group("preview", "Preview", vec![text("details", "4 KiB")]),
        ],
    );
    let roles = [
        ("bar", RegionRole::Toolbar),
        ("places", RegionRole::Navigation),
        ("files", RegionRole::Main),
        ("preview", RegionRole::Aside),
    ];
    Document::new(screen.into(), "Home".into(), root)
        .unwrap()
        .with_revision(1)
        .with_footer(vec![text("status", "3 files")])
        .unwrap()
        .with_regions(&roles)
        .unwrap()
}

/// A `width` × `height` window at scale 1, nothing shown yet.
fn window(width: u32, height: u32) -> (Surface, Memory) {
    let mut surface = Surface::new(Theme::default(), crate::MissingGlyphs::Replace).unwrap();
    surface.resize(width, height, 1.0);
    (surface, Memory::new(2))
}

/// The key of the focus in the tree of the frame on screen.
fn focus_key(surface: &Surface) -> String {
    let tree = surface.accessibility().unwrap();
    tree.focus().unwrap().key.clone()
}

/// What the window gives AccessKit once a frame is presented: `bridge`'s
/// update for the tree on screen.
fn publish(surface: &Surface, bridge: &mut AccessBridge) -> TreeUpdate {
    bridge.update(surface.accessibility())
}

/// The ID `update` gives the node `key` of the tree on screen: the bridge
/// gives the tree's nodes first, in its order.
fn id(surface: &Surface, update: &TreeUpdate, key: &str) -> NodeId {
    let tree = surface.accessibility().unwrap();
    let index = tree
        .nodes()
        .iter()
        .position(|node| node.key == key)
        .unwrap_or_else(|| panic!("no node {key}"));
    update.nodes[index].0
}

/// IF-27: AccessKit's focus is on `key`, and nothing is said but that
/// focus: no live region anywhere in the update.
fn assert_focus_on(surface: &Surface, update: &TreeUpdate, key: &str) {
    assert_eq!(focus_key(surface), key);
    assert_eq!(update.focus, id(surface, update, key), "{key}");
    assert!(
        update.nodes.iter().all(|(_, node)| node.live().is_none()),
        "a live region on a new screen"
    );
}

/// The roles and names of `update`'s nodes, in order: what the person can
/// read, whatever has the focus.
fn content(update: &TreeUpdate) -> Vec<(accesskit::Role, Option<String>)> {
    update
        .nodes
        .iter()
        .map(|(_, node)| (node.role(), node.label().map(str::to_owned)))
        .collect()
}

/// A marked table starts on its `focused` row, AccessKit's focus on that
/// row's node; Enter acts on the row, never on a choice; the list has no
/// cursor (IF-14).
#[test]
fn a_marked_table_gives_accesskit_its_focused_row() {
    let (mut surface, mut target) = window(1024, 768);
    surface.show_focused(form(Some("parts")), None).unwrap();
    assert_eq!(frame(&mut surface, &mut target), Presented::Frame);
    let mut bridge = AccessBridge::new("Format");
    let update = publish(&surface, &mut bridge);
    assert_focus_on(&surface, &update, "item:parts/sda2");
    assert_eq!(surface.focused_item(), Some(("parts", "sda2")));
    assert_eq!(surface.focused_choice(), None);
    // The same tree as without the mark, the focus aside: nothing added.
    let (mut plain, mut plain_target) = window(1024, 768);
    plain.show(form(None)).unwrap();
    frame(&mut plain, &mut plain_target);
    let plain_update = AccessBridge::new("Format").update(plain.accessibility());
    assert_eq!(content(&update), content(&plain_update));
    match surface.key(key(Key::Activate)) {
        Input::Intent(intent) => {
            assert_eq!(intent.widget, "parts");
            assert_eq!(intent.action, ItemAction::Activate("sda2".into()));
        }
        other => panic!("{other:?}"),
    }
}

/// A marked entry has AccessKit's focus, takes the next edit, and Enter
/// in it never selects Erase, the first choice (IF-14, IF-20).
#[test]
fn a_marked_entry_gives_accesskit_its_text_input() {
    let (mut surface, mut target) = window(1024, 768);
    surface.show(form(Some("name"))).unwrap();
    frame(&mut surface, &mut target);
    let mut bridge = AccessBridge::new("Format");
    let update = publish(&surface, &mut bridge);
    assert_focus_on(&surface, &update, "widget:name");
    let (_, node) = update
        .nodes
        .iter()
        .find(|(id, _)| *id == update.focus)
        .unwrap();
    assert_eq!(node.role(), accesskit::Role::TextInput);
    assert_eq!(surface.focused_entry(), Some("name"));
    assert_eq!(surface.focused_choice(), None);
    let enter = surface.key(key(Key::Activate));
    assert!(!matches!(enter, Input::Select(_)), "{enter:?}");
    assert_eq!(surface.focused_choice(), None);
}

/// Installer's case: a question whose first choice is Erase, marked on
/// Back. Every way the surface starts that screen without a host's
/// choice gives AccessKit Back, never Erase, and Enter selects Back; the
/// host's own choice still wins (IF-13, IF-14).
#[test]
fn a_marked_choice_gives_accesskit_back_never_erase() {
    let marked = || question().with_initial_focus("back").unwrap();
    let select_back = Input::Select(Select {
        screen_id: "erase-1".into(),
        choice_id: "back".into(),
    });
    let starts: [&dyn Fn(&mut Surface); 4] = [
        &|surface| surface.show(marked()).unwrap(),
        &|surface| surface.show_focused(marked(), None).unwrap(),
        &|surface| {
            surface.show(form(None)).unwrap();
            surface.show(marked()).unwrap();
        },
        &|surface| {
            surface.show(form(None)).unwrap();
            surface.show_focused(marked(), None).unwrap();
        },
    ];
    for (start, show) in starts.iter().enumerate() {
        let (mut surface, mut target) = window(800, 600);
        show(&mut surface);
        assert_eq!(surface.focused_choice(), Some("back"), "start {start}");
        frame(&mut surface, &mut target);
        let mut bridge = AccessBridge::new("Erase");
        let update = publish(&surface, &mut bridge);
        assert_focus_on(&surface, &update, "choice:back");
        assert_ne!(update.focus, id(&surface, &update, "choice:erase"));
        assert_eq!(
            surface.key(key(Key::Activate)),
            select_back,
            "start {start}"
        );
    }
    let (mut surface, mut target) = window(800, 600);
    surface.show_focused(marked(), Some("erase")).unwrap();
    frame(&mut surface, &mut target);
    let update = publish(&surface, &mut AccessBridge::new("Erase"));
    assert_focus_on(&surface, &update, "choice:erase");
}

/// IF-02: a document without the mark starts where it did: its first
/// zone, the first enabled choice of a question, and the host's `None`
/// still focuses no choice.
#[test]
fn without_the_mark_the_first_tree_is_unchanged() {
    let (mut surface, mut target) = window(800, 600);
    surface.show(question()).unwrap();
    frame(&mut surface, &mut target);
    let update = publish(&surface, &mut AccessBridge::new("Erase"));
    assert_focus_on(&surface, &update, "choice:erase");
    assert_eq!(
        surface.key(key(Key::Activate)),
        Input::Select(Select {
            screen_id: "erase-1".into(),
            choice_id: "erase".into(),
        })
    );

    let (mut surface, _) = window(800, 600);
    surface.show_focused(question(), None).unwrap();
    assert_eq!(surface.focused_choice(), None);

    let (mut surface, mut target) = window(1024, 768);
    surface.show_focused(form(None), None).unwrap();
    frame(&mut surface, &mut target);
    let update = publish(&surface, &mut AccessBridge::new("Format"));
    assert_focus_on(&surface, &update, "item:disks/sda");
    assert_eq!(surface.focused_choice(), None);
}

/// IF-32, FileManager's case: the browser, a question, then the browser
/// again marked on its places, through one bridge as the window has. One
/// at a time at 800 × 600, the places are drawn, `Main` is named in the
/// region bar, and AccessKit's focus is on the places' `focused` row; F6
/// then reaches `Main`'s first row.
#[test]
fn back_from_a_question_accesskit_is_on_the_places_one_at_a_time() {
    let (mut surface, mut target) = window(800, 600);
    let mut bridge = AccessBridge::new("Files");
    surface.show(browser("browser-1")).unwrap();
    frame(&mut surface, &mut target);
    publish(&surface, &mut bridge);
    assert_eq!(surface.focused_item(), Some(("file-list", "notes.txt")));
    surface
        .show_focused(question().with_initial_focus("back").unwrap(), None)
        .unwrap();
    frame(&mut surface, &mut target);
    let update = publish(&surface, &mut bridge);
    assert_focus_on(&surface, &update, "choice:back");

    let doc = browser("browser-2")
        .with_initial_focus("place-list")
        .unwrap();
    surface.show_focused(doc, None).unwrap();
    frame(&mut surface, &mut target);
    let update = publish(&surface, &mut bridge);
    assert_focus_on(&surface, &update, "item:place-list/music");
    let targets = surface.shown_targets().unwrap();
    assert!(targets.rect(Target::Region(PLACES)).is_none());
    assert!(targets.rect(Target::Region(FILES)).is_some());

    assert_eq!(surface.key(key(Key::NextRegion)), Input::Redraw);
    assert_eq!(surface.focused_item(), Some(("file-list", "notes.txt")));
    frame(&mut surface, &mut target);
    let update = publish(&surface, &mut bridge);
    assert_focus_on(&surface, &update, "item:file-list/notes.txt");
}

/// IF-32: side by side at 1280 × 800, the places are the active region
/// and their `focused` row has AccessKit's focus.
#[test]
fn back_from_a_question_accesskit_is_on_the_places_side_by_side() {
    let (mut surface, mut target) = window(1280, 800);
    let doc = browser("browser-2")
        .with_initial_focus("place-list")
        .unwrap();
    surface.show_focused(doc, None).unwrap();
    frame(&mut surface, &mut target);
    let update = publish(&surface, &mut AccessBridge::new("Files"));
    assert_focus_on(&surface, &update, "item:place-list/music");
    let targets = surface.shown_targets().unwrap();
    assert!(targets.rect(Target::Splitter(PLACES)).is_some());
    assert_eq!(surface.key(key(Key::NextRegion)), Input::Redraw);
    assert_eq!(surface.focused_item(), Some(("file-list", "notes.txt")));
}

/// IF-06: a marked empty table takes the focus with no row, and Enter
/// acts on nothing. `manyui-raster`'s tree has the table's `widget:parts`
/// node, but does not give it the focus when the table has the focus and
/// no row, so AccessKit's focus is the window's, as on an empty table
/// reached by Tab; never a choice's, never Erase's. Raster's fix, putting
/// the focus on `widget:parts`, changes the first assertion only.
#[test]
fn a_marked_empty_table_gives_accesskit_no_choice() {
    let doc = document(
        "empty",
        vec![choice("erase"), table("parts", &[], None), choice("back")],
    )
    .with_revision(1)
    .with_initial_focus("parts")
    .unwrap();
    let (mut surface, mut target) = window(800, 600);
    surface.show_focused(doc, None).unwrap();
    frame(&mut surface, &mut target);
    let update = publish(&surface, &mut AccessBridge::new("Empty"));
    assert_focus_on(&surface, &update, "window");
    assert!(surface
        .accessibility()
        .unwrap()
        .get("widget:parts")
        .is_some());
    assert_eq!(surface.focused_item(), None);
    assert_eq!(surface.focused_choice(), None);
    let enter = surface.key(key(Key::Activate));
    assert!(matches!(enter, Input::Ignored | Input::Redraw), "{enter:?}");
    assert_eq!(surface.focused_choice(), None);
}

/// IF-12, Installer's probe: the mark applies to a new screen only. On a
/// revision of the screen shown, `None` still clears the focused choice,
/// marked or not: no choice focused, AccessKit's focus on the window,
/// Enter acting on nothing, Down going to Erase as the person's move.
/// `show` keeps the person's choice.
#[test]
fn on_a_revision_none_clears_the_choice_even_marked() {
    let marked = |revision| {
        question()
            .with_revision(revision)
            .with_initial_focus("back")
            .unwrap()
    };
    let (mut surface, mut target) = window(800, 600);
    surface.show(marked(1)).unwrap();
    frame(&mut surface, &mut target);
    assert_eq!(surface.focused_choice(), Some("back"));
    surface.show_focused(marked(2), None).unwrap();
    assert_eq!(surface.focused_choice(), None);
    frame(&mut surface, &mut target);
    let update = publish(&surface, &mut AccessBridge::new("Erase"));
    assert_focus_on(&surface, &update, "window");
    let enter = surface.key(key(Key::Activate));
    assert!(!matches!(enter, Input::Select(_)), "{enter:?}");
    assert_eq!(surface.focused_choice(), None);
    assert_eq!(surface.key(key(Key::Down)), Input::Redraw);
    assert_eq!(surface.focused_choice(), Some("erase"));

    // `show` keeps the choice across a revision.
    let (mut surface, mut target) = window(800, 600);
    surface.show(marked(1)).unwrap();
    frame(&mut surface, &mut target);
    surface.show(marked(2)).unwrap();
    frame(&mut surface, &mut target);
    assert_eq!(surface.focused_choice(), Some("back"));
    let update = publish(&surface, &mut AccessBridge::new("Erase"));
    assert_focus_on(&surface, &update, "choice:back");
}

/// The common case: a form marked OK, the mark on its entry, through
/// `show_focused` with `None`. AccessKit's focus is on the entry, the
/// list's cursor stays on Next, its first enabled choice, and Enter in the
/// field answers with Next, the screen's first choice, as OK would
/// (MUI-052, `text-entry.md` "Enter in a field").
#[test]
fn a_form_marked_ok_marked_on_its_entry_keeps_next_as_the_cursor() {
    let doc = document(
        "form",
        vec![entry("name", "Name"), choice("next"), choice("back")],
    )
    .with_revision(1)
    .with_ok()
    .with_initial_focus("name")
    .unwrap();
    let (mut surface, mut target) = window(800, 600);
    surface.show_focused(doc, None).unwrap();
    frame(&mut surface, &mut target);
    let update = publish(&surface, &mut AccessBridge::new("Form"));
    assert_focus_on(&surface, &update, "widget:name");
    assert_eq!(surface.focused_entry(), Some("name"));
    assert_eq!(surface.focused_choice(), Some("next"));

    // Enter in the field: the screen is marked OK and its first choice,
    // Next, is enabled and not an action, so Enter answers with it.
    assert_eq!(
        surface.key(key(Key::Activate)),
        Input::Select(Select {
            screen_id: "form".into(),
            choice_id: "next".into(),
        })
    );
}
