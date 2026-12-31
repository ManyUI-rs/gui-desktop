// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! Trees, tables and tiles on the surface headless: keys and clicks give
//! checked intents, activation acts only on a focus presented in view,
//! and the host's footnote, clipboard and tile area.

use super::tests::{frame, key, Memory};
use super::*;
use manyui_core::{
    Align, Choice, Column, ItemAction, Shading, Sort, SortDirection, TableRow, Tile, Tone, TreeRow,
    Window,
};

use crate::clipboard::{Clipboard, ClipboardFailed, CopyError};

fn column(header: &str) -> Column {
    Column {
        header: header.into(),
        align: Align::Start,
    }
}

fn group(children: Vec<Widget>) -> Widget {
    Widget::Group {
        id: "root".into(),
        label: String::new(),
        children,
    }
}

fn tree_row(id: &str, depth: usize, expandable: bool, expanded: bool) -> TreeRow {
    TreeRow {
        id: id.into(),
        depth,
        expandable,
        expanded,
        cells: vec![
            id.rsplit('/').next().unwrap_or(id).to_owned(),
            "4 kB".into(),
        ],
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

pub(super) fn tree() -> Document {
    Document::new("tree".into(), "Tree".into(), group(vec![tree_widget()]))
        .unwrap()
        .with_revision(1)
}

fn table() -> Document {
    Document::new(
        "files".into(),
        "Files".into(),
        group(vec![
            Widget::Table {
                id: "table".into(),
                columns: vec![column("Name"), column("Size")],
                sort: Some(Sort {
                    column: 1,
                    direction: SortDirection::Descending,
                }),
                rows: (0..3)
                    .map(|n| TableRow {
                        id: format!("r{n}"),
                        cells: vec![format!("file-{n}.txt"), format!("{n} kB")],
                    })
                    .collect(),
                window: None,
                focused: None,
            },
            Widget::Choice(Choice {
                id: "done".into(),
                label: "Done".into(),
                enabled: true,
            }),
        ]),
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
        label: Some(id.rsplit('/').next().unwrap_or(id).to_owned()),
        detail: Some("12 MB".into()),
    }
}

/// Tiles of `/home` above the equivalent tree.
pub(super) fn treemap() -> Document {
    Document::new(
        "map".into(),
        "Disk usage".into(),
        group(vec![
            Widget::Tiles {
                id: "tiles".into(),
                equivalent: "tree".into(),
                tiles: vec![
                    tile("/home", true, (0, 0, 10_000, 10_000)),
                    tile("/home/docs", false, (0, 1_000, 5_000, 9_000)),
                    tile("/home/notes.txt", false, (5_000, 1_000, 5_000, 9_000)),
                ],
                selected: Some("/home".into()),
                shading: Shading::Flat,
                fallback: "Map of the files".into(),
            },
            tree_widget(),
        ]),
    )
    .unwrap()
    .with_revision(1)
}

pub(super) fn shown(document: Document) -> (Surface, Memory) {
    let mut surface = Surface::new(Theme::default(), crate::MissingGlyphs::Replace).unwrap();
    surface.resize(1024, 768, 1.0);
    surface.show(document).unwrap();
    let mut target = Memory::new(2);
    assert_eq!(frame(&mut surface, &mut target), Presented::Frame);
    (surface, target)
}

pub(super) fn action(input: &Input) -> Option<&ItemAction> {
    match input {
        Input::Intent(intent) => Some(&intent.action),
        _ => None,
    }
}

#[test]
fn focus_starts_in_the_first_collection_and_names_its_kind() {
    let (surface, _) = shown(treemap());
    assert_eq!(surface.focused_collection(), Some(Collection::Tiles));
    let (surface, _) = shown(tree());
    assert_eq!(surface.focused_collection(), Some(Collection::Tree));
    assert_eq!(surface.focused_item(), Some(("tree", "/home")));
    let (surface, _) = shown(table());
    assert_eq!(surface.focused_collection(), Some(Collection::Table));
}

#[test]
fn arrows_in_a_tree_give_checked_intents_and_enter_waits_for_the_frame() {
    let (mut surface, mut target) = shown(tree());
    let input = surface.key(key(Key::Down));
    assert_eq!(
        action(&input),
        Some(&ItemAction::Select("/home/docs".into()))
    );
    if let Input::Intent(intent) = &input {
        assert!(surface
            .document()
            .unwrap()
            .check_item_intent(intent)
            .is_ok());
    }
    // Moved and not presented: Enter activates nothing.
    assert_eq!(surface.key(key(Key::Activate)), Input::Redraw);
    frame(&mut surface, &mut target);
    assert_eq!(
        action(&surface.key(key(Key::Activate))),
        Some(&ItemAction::Activate("/home/docs".into()))
    );
}

#[test]
fn left_and_right_walk_a_tree_and_are_the_applications_elsewhere() {
    let (mut surface, mut target) = shown(tree());
    surface.key(key(Key::Down));
    frame(&mut surface, &mut target);
    assert_eq!(
        action(&surface.key(key(Key::Right))),
        Some(&ItemAction::Toggle("/home/docs".into()))
    );
    // On a screen of choices only, Left and Right are the application's.
    let mut plain = Surface::new(Theme::default(), crate::MissingGlyphs::Replace).unwrap();
    plain.resize(800, 600, 1.0);
    plain
        .show(
            Document::new(
                "s".into(),
                "T".into(),
                group(vec![Widget::Choice(Choice {
                    id: "a".into(),
                    label: "A".into(),
                    enabled: true,
                })]),
            )
            .unwrap(),
        )
        .unwrap();
    frame(&mut plain, &mut Memory::new(2));
    assert_eq!(plain.focused_collection(), None);
    assert_eq!(plain.key(key(Key::Left)), Input::Key(Key::Left));
    assert_eq!(plain.key(key(Key::Right)), Input::Key(Key::Right));
}

#[test]
fn backspace_zooms_out_of_tiles_only() {
    let (mut surface, mut target) = shown(treemap());
    // The first tile is selected; Backspace leaves the level.
    assert_eq!(
        action(&surface.key(key(Key::Back))),
        Some(&ItemAction::Back)
    );
    frame(&mut surface, &mut target);
    // In the tree, Backspace is the application's.
    surface.key(key(Key::NextZone));
    frame(&mut surface, &mut target);
    assert_eq!(surface.focused_collection(), Some(Collection::Tree));
    assert_eq!(surface.key(key(Key::Back)), Input::Key(Key::Back));
}

#[test]
fn s_sorts_a_table_and_is_a_letter_elsewhere() {
    let (mut surface, mut target) = shown(table());
    assert!(matches!(
        action(&surface.key(key(Key::Letter('s')))),
        Some(ItemAction::Sort { .. })
    ));
    frame(&mut surface, &mut target);
    assert!(matches!(
        action(&surface.key(key(Key::Letter('S')))),
        Some(ItemAction::Sort { .. })
    ));
    assert_eq!(
        surface.key(key(Key::Letter('y'))),
        Input::Key(Key::Letter('y'))
    );
    let (mut surface, _) = shown(tree());
    assert_eq!(
        surface.key(key(Key::Letter('s'))),
        Input::Key(Key::Letter('s'))
    );
}

#[test]
fn tab_reaches_the_choices_after_the_table() {
    let (mut surface, mut target) = shown(table());
    surface.key(key(Key::NextZone));
    frame(&mut surface, &mut target);
    assert_eq!(surface.focused_collection(), None);
    assert_eq!(surface.focused_choice(), Some("done"));
    assert_eq!(
        surface.key(key(Key::Activate)),
        Input::Select(Select {
            screen_id: "files".into(),
            choice_id: "done".into(),
        })
    );
}

fn centre(surface: &Surface, widget: &str, item: &str) -> (f64, f64) {
    let targets = surface.shown_targets().unwrap();
    let (target, rect) = targets
        .iter()
        .find(|(target, _)| {
            matches!(target, Target::Item { .. }) && targets.item(*target) == Some((widget, item))
        })
        .unwrap();
    assert!(matches!(target, Target::Item { .. }));
    (
        f64::from(rect.x + rect.width / 2),
        f64::from(rect.y + rect.height / 2),
    )
}

#[test]
fn a_click_selects_a_tile_and_a_double_click_opens_it_once_presented() {
    let (mut surface, mut target) = shown(treemap());
    let at = centre(&surface, "tiles", "/home/notes.txt");
    surface.pointer_moved(at.0, at.1);
    assert_eq!(surface.pointed_item(), Some(("tiles", "/home/notes.txt")));
    assert_eq!(
        action(&surface.button(true, 1_000)),
        Some(&ItemAction::Select("/home/notes.txt".into()))
    );
    assert_eq!(surface.button(false, 1_030), Input::Ignored);
    // The second click comes before the frame selecting it is presented:
    // nothing is opened.
    surface.button(true, 1_100);
    assert!(action(&surface.button(false, 1_130)).is_none());
    frame(&mut surface, &mut target);
    surface.button(true, 2_000);
    frame(&mut surface, &mut target);
    assert_eq!(surface.button(false, 2_030), Input::Ignored);
    surface.button(true, 2_100);
    frame(&mut surface, &mut target);
    assert_eq!(
        action(&surface.button(false, 2_130)),
        Some(&ItemAction::Activate("/home/notes.txt".into()))
    );
}

#[test]
fn a_click_on_a_tree_row_moves_the_focus_to_the_tree() {
    let (mut surface, _) = shown(treemap());
    let at = centre(&surface, "tree", "/home/notes.txt");
    surface.pointer_moved(at.0, at.1);
    let press = surface.button(true, 1_000);
    assert_eq!(
        action(&press),
        Some(&ItemAction::Select("/home/notes.txt".into()))
    );
    assert_eq!(surface.focused_collection(), Some(Collection::Tree));
    assert_eq!(surface.focused_item(), Some(("tree", "/home/notes.txt")));
}

#[test]
fn the_tile_area_follows_the_window() {
    let mut surface = Surface::new(Theme::default(), crate::MissingGlyphs::Replace).unwrap();
    assert_eq!(surface.tiles_size(), None);
    surface.resize(1024, 768, 1.0);
    let (width, height) = surface.tiles_size().unwrap();
    assert!(width > 0 && height > 0);
    surface.resize(1024, 1200, 1.0);
    let (_, taller) = surface.tiles_size().unwrap();
    assert!(taller > height);
}

#[test]
fn the_footnote_stays_under_every_screen_shown_after_it() {
    let mut surface = Surface::new(Theme::default(), crate::MissingGlyphs::Replace).unwrap();
    surface.resize(1024, 768, 1.0);
    assert_eq!(
        surface.set_footnote(Some("Tab: zone\u{7}")),
        Err(UnsupportedText)
    );
    assert_eq!(
        surface.set_footnote(Some("\u{202e}Esc: quit")),
        Err(UnsupportedText)
    );
    surface.set_footnote(Some("Tab: zone  Esc: quit")).unwrap();
    surface.show(tree()).unwrap();
    let footer = surface.document().unwrap().footer().to_vec();
    assert!(matches!(
        footer.last(),
        Some(Widget::Text { text, .. }) if text == "Tab: zone  Esc: quit"
    ));
    let mut target = Memory::new(2);
    assert_eq!(frame(&mut surface, &mut target), Presented::Frame);
    // Intents stay those of the application's document.
    let input = surface.key(key(Key::Down));
    if let Input::Intent(intent) = &input {
        assert!(tree().check_item_intent(intent).is_ok());
    } else {
        panic!("{input:?}");
    }
    surface.set_footnote(None).unwrap();
    surface.show(tree().with_revision(2)).unwrap();
    assert!(surface.document().unwrap().footer().is_empty());
}

#[test]
fn missing_glyphs_are_the_hosts_choice_from_the_start_and_on_request() {
    let names = Document::new(
        "names".into(),
        "Names".into(),
        group(vec![Widget::Tree {
            id: "tree".into(),
            columns: vec![column("Name")],
            rows: vec![TreeRow {
                id: "n1".into(),
                depth: 0,
                expandable: false,
                expanded: false,
                cells: vec!["写真.jpg".into()],
            }],
            window: None,
            ancestors: Vec::new(),
            focused: None,
        }]),
    )
    .unwrap();
    // MUI-057 (UT-14): one U+FFFD per grapheme cluster, as chosen.
    let mut surface = Surface::new(Theme::default(), MissingGlyphs::Replace).unwrap();
    assert_eq!(surface.missing_glyphs(), MissingGlyphs::Replace);
    surface.resize(800, 600, 1.0);
    surface.show(names.clone()).unwrap();
    surface.draw(&Labels::english()).unwrap();
    assert_eq!(surface.present(&mut Memory::new(2)), Ok(Presented::Frame));
    // A host that must not show a look-alike refuses instead (UT-14a):
    // the error names the script and the offset in the field, never the
    // text.
    surface.set_missing_glyphs(MissingGlyphs::Refuse);
    assert!(surface.needs_redraw());
    assert_eq!(
        surface.draw(&Labels::english()),
        Err(DrawError::Refused(manyui_raster::DrawError::MissingGlyph {
            script: "Han",
            offset: 0
        }))
    );
    // Kept for every new canvas.
    surface.resize(1024, 768, 1.0);
    assert_eq!(surface.missing_glyphs(), MissingGlyphs::Refuse);
    assert!(surface.draw(&Labels::english()).is_err());
    surface.set_missing_glyphs(MissingGlyphs::Replace);
    surface.draw(&Labels::english()).unwrap();
    assert_eq!(surface.present(&mut Memory::new(2)), Ok(Presented::Frame));
    // Refused from the first frame when the host builds it so.
    let mut refusing = Surface::new(Theme::default(), MissingGlyphs::Refuse).unwrap();
    assert_eq!(refusing.missing_glyphs(), MissingGlyphs::Refuse);
    refusing.resize(800, 600, 1.0);
    refusing.show(names).unwrap();
    assert!(refusing.draw(&Labels::english()).is_err());
}

/// `count` rows of a table of `total`, from `offset`, in revision
/// `revision`, with the host's focused row, if any, then a choice.
fn files(count: u64, offset: u64, total: u64, revision: u64, focused: Option<&str>) -> Document {
    let rows = (offset..offset + count)
        .map(|n| TableRow {
            id: format!("r{n}"),
            cells: vec![format!("file-{n}.txt"), format!("{n} kB")],
        })
        .collect();
    Document::new(
        "files".into(),
        "Files".into(),
        group(vec![
            Widget::Table {
                id: "t".into(),
                columns: vec![column("Name"), column("Size")],
                sort: None,
                rows,
                window: Some(Window { offset, total }),
                focused: focused.map(Into::into),
            },
            Widget::Choice(Choice {
                id: "done".into(),
                label: "Done".into(),
                enabled: true,
            }),
        ]),
    )
    .unwrap()
    .with_revision(revision)
}

/// MUI-026, MUI-027: one wheel notch is several lines (`WHEEL_LINES`).
/// When one of them reaches the end of the rows held and gives a `need`,
/// that `need` is what the notch returns, whichever line of the notch it
/// was: a later line of the same notch ("asked already") must not
/// overwrite it with a redraw, or the raster, waiting for its answer,
/// never asks again and the wheel stays at the edge of the window.
/// FileManager's case: notch after notch, with each `need` answered by
/// the window it asked for, the wheel walks past several windows.
#[test]
fn wheel_notches_walk_past_several_windows() {
    let total = 2000;
    let (mut surface, mut target) = shown(files(64, 0, total, 1, None));
    let mut revision = 1;
    let mut answered = 0;
    for _ in 0..600 {
        if answered == 4 {
            return;
        }
        let input = surface.wheel_steps(-1.0);
        if let Input::Intent(intent) = &input {
            let ItemAction::Need { first, count } = intent.action else {
                panic!("not a need: {input:?}");
            };
            assert!(surface
                .document()
                .unwrap()
                .check_item_intent(intent)
                .is_ok());
            revision += 1;
            let count = u64::from(count).min(total - first);
            surface
                .show(files(count, first, total, revision, None))
                .unwrap();
            answered += 1;
        } else {
            assert!(matches!(input, Input::Redraw | Input::Ignored), "{input:?}");
        }
        frame(&mut surface, &mut target);
        let _ = surface.release_held();
    }
    panic!("the wheel stopped after {answered} answers");
}

/// MUI-026, MUI-027: when the revision answering a person's `need` holds
/// the row it asked for, `release_held`, called after every frame
/// presented with no key held, gives that row's select once a frame of
/// that revision is presented; once, and never when the host's focus is
/// that row. With nothing to give, it leaves the gate open to an action.
#[test]
fn a_need_answered_selects_the_row_it_asked_for_after_the_frame() {
    let (mut surface, mut target) = shown(files(256, 0, 2000, 1, None));
    assert_eq!(surface.focused_item(), Some(("t", "r0")));
    assert!(matches!(
        action(&surface.key(key(Key::End))),
        Some(ItemAction::Need { .. })
    ));
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), Input::Ignored);
    // Nothing to give: the gate is left as it was, an action still acts.
    assert!(surface.can_act());
    // A revision that does not hold it yet: nothing said.
    surface.show(files(256, 0, 2000, 2, None)).unwrap();
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), Input::Ignored);
    assert!(surface.can_act());
    // The answer: not before a frame of it is presented.
    surface.show(files(256, 1744, 2000, 3, None)).unwrap();
    assert_eq!(surface.release_held(), Input::Ignored);
    frame(&mut surface, &mut target);
    assert_eq!(surface.focused_item(), Some(("t", "r1999")));
    let Input::Intent(intent) = surface.release_held() else {
        panic!("no select of the row reached");
    };
    assert_eq!(intent.action, ItemAction::Select("r1999".into()));
    assert_eq!((intent.widget.as_str(), intent.revision), ("t", Some(3)));
    assert!(surface
        .document()
        .unwrap()
        .check_item_intent(&intent)
        .is_ok());
    // Once.
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), Input::Ignored);
    // The host focused that row in its answer: it knows, nothing is said.
    let (mut surface, mut target) = shown(files(256, 0, 2000, 1, None));
    surface.key(key(Key::End));
    frame(&mut surface, &mut target);
    surface
        .show(files(256, 1744, 2000, 2, Some("r1999")))
        .unwrap();
    frame(&mut surface, &mut target);
    assert_eq!(surface.focused_item(), Some(("t", "r1999")));
    assert_eq!(surface.release_held(), Input::Ignored);
}

/// MUI-026, MUI-027: the person leaves the table before the answer to
/// their `need` is presented and comes back. While the focus is away,
/// nothing is given and the gate stays open; back in the table, on the
/// row reached, the host gets that row's select once, late but needed:
/// without it, it would still believe the focus on the first row. Enter
/// then activates that row.
#[test]
fn a_need_answered_while_away_selects_the_row_on_coming_back() {
    let (mut surface, mut target) = shown(files(256, 0, 2000, 1, None));
    assert!(matches!(
        action(&surface.key(key(Key::End))),
        Some(ItemAction::Need { .. })
    ));
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), Input::Ignored);
    // Away before the answer is presented.
    assert_eq!(surface.key(key(Key::NextZone)), Input::Redraw);
    assert_eq!(surface.focused_item(), None);
    surface.show(files(256, 1744, 2000, 2, None)).unwrap();
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), Input::Ignored);
    assert!(surface.can_act());
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), Input::Ignored);
    assert!(surface.can_act());
    // Back, on the row reached: the key itself selects nothing, the frame
    // showing the row gives its select.
    assert_eq!(surface.key(key(Key::PreviousZone)), Input::Redraw);
    assert_eq!(surface.focused_item(), Some(("t", "r1999")));
    frame(&mut surface, &mut target);
    let Input::Intent(intent) = surface.release_held() else {
        panic!("no select of the row reached");
    };
    assert_eq!(intent.action, ItemAction::Select("r1999".into()));
    assert_eq!((intent.widget.as_str(), intent.revision), ("t", Some(2)));
    assert!(surface
        .document()
        .unwrap()
        .check_item_intent(&intent)
        .is_ok());
    // Once.
    assert_eq!(surface.release_held(), Input::Ignored);
    // One more frame: nothing more, and Enter acts on that row.
    frame(&mut surface, &mut target);
    assert!(surface.can_act());
    assert_eq!(surface.release_held(), Input::Ignored);
    assert_eq!(
        action(&surface.key(key(Key::Activate))),
        Some(&ItemAction::Activate("r1999".into()))
    );
}

#[derive(Clone, Default)]
struct Shared(std::rc::Rc<std::cell::RefCell<Vec<String>>>);

impl Clipboard for Shared {
    fn set_text(&mut self, text: &str) -> Result<(), ClipboardFailed> {
        self.0.borrow_mut().push(text.to_owned());
        Ok(())
    }
}

struct Broken;

impl Clipboard for Broken {
    fn set_text(&mut self, _: &str) -> Result<(), ClipboardFailed> {
        Err(ClipboardFailed)
    }
}

#[test]
fn copy_text_takes_public_text_only() {
    let mut surface = Surface::new(Theme::default(), crate::MissingGlyphs::Replace).unwrap();
    assert_eq!(surface.copy_text("/home"), Err(CopyError::Unavailable));
    let copied = Shared::default();
    surface.set_clipboard(Some(Box::new(copied.clone())));
    surface.copy_text("/home/docs").unwrap();
    for refused in ["/home/a\nb", "/home/\u{7}", "/home/\u{2067}x"] {
        assert_eq!(surface.copy_text(refused), Err(CopyError::Text));
    }
    assert_eq!(*copied.0.borrow(), ["/home/docs"]);
    surface.set_clipboard(Some(Box::new(Broken)));
    assert_eq!(surface.copy_text("/home"), Err(CopyError::Failed));
}
