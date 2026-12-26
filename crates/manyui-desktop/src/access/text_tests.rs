// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! The screen's language and each text run's direction in AccessKit
//! (MUI-057, UT-34), headless, and what AccessKit's own consumer, which
//! its AT-SPI adapter reads, makes of them.

use accesskit::{
    Action, ActionData, ActionRequest, Invalid, Node, NodeId, Role as AkRole, TextDirection,
    TextPosition, TextSelection, TreeId,
};
use accesskit_consumer::{NodeRef, Tree};
use manyui_core::{Choice, Direction, Document, Labels, SecretRepeat, Widget};
use manyui_raster::PixelRect;

use super::{AccessAction, AccessBridge, Locale};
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

fn entry(id: &str, label: &str, value: &str) -> Widget {
    Widget::TextEntry {
        id: id.into(),
        label: label.into(),
        value: value.into(),
        caret: u32::try_from(value.chars().count()).unwrap(),
        max_length: 64,
        enabled: true,
        error: None,
    }
}

fn screen(lang: Option<&str>, dir: Option<Direction>, widgets: Vec<Widget>) -> Document {
    let mut children = vec![Widget::Text {
        id: "intro".into(),
        text: "שמות קבצים".into(),
    }];
    children.extend(widgets);
    children.push(Widget::Choice(Choice {
        id: "ok".into(),
        label: "אישור".into(),
        enabled: true,
    }));
    let mut document = Document::new(
        "files".into(),
        "קבצים".into(),
        Widget::Group {
            id: "root".into(),
            label: String::new(),
            children,
        },
    )
    .unwrap();
    if let Some(dir) = dir {
        document = document.with_dir(dir);
    }
    if let Some(lang) = lang {
        document = document.with_lang(lang).unwrap();
    }
    document
}

fn presented(document: Document) -> Surface {
    let mut surface = Surface::new(Theme::default(), crate::MissingGlyphs::Replace).unwrap();
    surface.resize(1024, 768, 1.0);
    surface.show(document).unwrap();
    surface.draw(&Labels::english()).unwrap();
    assert_eq!(surface.present(&mut Screen), Ok(Presented::Frame));
    surface
}

fn update(surface: &Surface) -> (AccessBridge, accesskit::TreeUpdate) {
    let mut bridge = AccessBridge::new("App");
    let update = bridge.update_with_locale(
        surface.accessibility(),
        surface.instruments(),
        surface.locale(),
    );
    (bridge, update)
}

fn node(update: &accesskit::TreeUpdate, id: NodeId) -> &Node {
    update
        .nodes
        .iter()
        .find(|(node, _)| *node == id)
        .map(|(_, node)| node)
        .unwrap_or_else(|| panic!("no node {id:?}"))
}

fn id(bridge: &AccessBridge, key: &str) -> NodeId {
    *bridge
        .ids
        .get(key)
        .unwrap_or_else(|| panic!("no node {key}"))
}

/// The entry `key`'s text run: its last child.
fn run(update: &accesskit::TreeUpdate, bridge: &AccessBridge, key: &str) -> (NodeId, Node) {
    let entry = node(update, id(bridge, key));
    let run = *entry.children().last().expect("a text run");
    (run, node(update, run).clone())
}

#[test]
fn every_node_says_the_screen_language_and_the_window_its_direction() {
    let surface = presented(screen(
        Some("he"),
        Some(Direction::Rtl),
        vec![entry("name", "שם הקובץ", "קובץ.txt")],
    ));
    let locale = surface.locale().unwrap();
    assert_eq!(locale.language(), Some("he"));
    assert_eq!(locale.direction(), Direction::Rtl);
    let (bridge, update) = update(&surface);
    assert!(update.nodes.len() > 4);
    for (_, node) in &update.nodes {
        assert_eq!(node.language(), Some("he"), "{node:?}");
    }
    let window = node(&update, id(&bridge, "window"));
    assert_eq!(window.text_direction(), Some(TextDirection::RightToLeft));
}

#[test]
fn a_screen_without_a_language_sets_none_and_is_left_to_right() {
    let surface = presented(screen(None, None, vec![entry("name", "Name", "a.txt")]));
    let (bridge, update) = update(&surface);
    for (_, node) in &update.nodes {
        assert_eq!(node.language(), None, "{node:?}");
    }
    let window = node(&update, id(&bridge, "window"));
    assert_eq!(window.text_direction(), Some(TextDirection::LeftToRight));
    // Without the locale, as before MUI-057: neither.
    let mut bridge = AccessBridge::new("App");
    let update = bridge.update_with(surface.accessibility(), surface.instruments());
    let window = node(&update, id(&bridge, "window"));
    assert_eq!(window.text_direction(), None);
}

#[test]
fn a_text_entry_is_an_editable_text_input_with_its_text_run() {
    let value = "דוח.pdf";
    let surface = presented(screen(
        Some("he"),
        Some(Direction::Rtl),
        vec![entry("name", "שם הקובץ", value)],
    ));
    let (bridge, update) = update(&surface);
    let entry = node(&update, id(&bridge, "widget:name"));
    assert_eq!(entry.role(), AkRole::TextInput);
    // MUI-048 §5: editable, by its caret and inserts, never its value.
    assert!(!entry.is_read_only());
    assert!(entry.supports_action(Action::SetTextSelection));
    assert!(entry.supports_action(Action::ReplaceSelectedText));
    assert!(!entry.supports_action(Action::SetValue));
    assert_eq!(entry.invalid(), None);
    assert_eq!(entry.label(), Some("שם הקובץ"));
    assert_eq!(entry.value(), Some(value));
    assert!(entry.supports_action(Action::Focus));
    let (run_id, run) = run(&update, &bridge, "widget:name");
    assert_eq!(run.role(), AkRole::TextRun);
    assert_eq!(run.value(), Some(value));
    assert_eq!(run.text_direction(), Some(TextDirection::RightToLeft));
    assert_eq!(run.language(), Some("he"));
    let lengths: usize = run
        .character_lengths()
        .iter()
        .map(|n| usize::from(*n))
        .sum();
    assert_eq!(lengths, value.len());
    assert_eq!(run.character_lengths().len(), value.chars().count());
    assert_eq!(run.bounds(), entry.bounds());
    // The caret, at the end of the value, as a collapsed selection.
    let selection = entry.text_selection().unwrap();
    assert_eq!(selection.anchor, selection.focus);
    assert_eq!(selection.focus.node, run_id);
    assert_eq!(selection.focus.character_index, value.chars().count());
    // A run is no target: assistive technology acts on the entry.
    assert!(!run.supports_action(Action::Focus));
    let request = ActionRequest {
        action: Action::Focus,
        target_tree: TreeId::ROOT,
        target_node: run_id,
        data: None,
    };
    assert_eq!(bridge.request(&request), None);
}

#[test]
fn each_run_takes_its_direction_by_the_first_strong_rule() {
    // UT-05: the first strong character of the field, else the screen's
    // base direction.
    let cases = [
        (Direction::Rtl, "שלום.txt", TextDirection::RightToLeft),
        (Direction::Rtl, "report.pdf", TextDirection::LeftToRight),
        (Direction::Rtl, "2024-12-25", TextDirection::RightToLeft),
        (Direction::Ltr, "2024-12-25", TextDirection::LeftToRight),
        (Direction::Ltr, "مرحبا", TextDirection::RightToLeft),
        // A mixed file name: its first strong letter is Latin.
        (Direction::Ltr, "pdf.2024-חוד", TextDirection::LeftToRight),
        (Direction::Rtl, "", TextDirection::RightToLeft),
    ];
    for (base, value, expected) in cases {
        let surface = presented(screen(None, Some(base), vec![entry("e", "Entry", value)]));
        let (bridge, update) = update(&surface);
        let (_, run) = run(&update, &bridge, "widget:e");
        assert_eq!(
            run.text_direction(),
            Some(expected),
            "{value:?} in {base:?}"
        );
    }
}

#[test]
fn characters_are_grapheme_clusters_and_the_caret_counts_them() {
    let cases: [(&str, u32, &[u8], usize); 4] = [
        // Beh with kasra, seen with sukun, meem: three characters.
        ("بِسْم", 5, &[4, 4, 2], 3),
        ("بِسْم", 2, &[4, 4, 2], 1),
        // An e with a combining acute, then x.
        ("e\u{301}x", 2, &[3, 1], 1),
        ("", 0, &[], 0),
    ];
    for (value, caret, lengths, index) in cases {
        let mut widget = entry("e", "Entry", value);
        if let Widget::TextEntry { caret: at, .. } = &mut widget {
            *at = caret;
        }
        let surface = presented(screen(Some("ar"), Some(Direction::Rtl), vec![widget]));
        let (bridge, update) = update(&surface);
        let (run_id, run) = run(&update, &bridge, "widget:e");
        assert_eq!(run.character_lengths(), lengths, "{value:?}");
        let entry = node(&update, id(&bridge, "widget:e"));
        let selection = entry.text_selection().unwrap();
        assert_eq!(selection.focus.node, run_id);
        assert_eq!(selection.focus.character_index, index, "{value:?} {caret}");
    }
}

#[test]
fn a_masked_field_has_no_text_run() {
    let surface = presented(screen(
        Some("he"),
        Some(Direction::Rtl),
        vec![Widget::SecretEntry {
            id: "pass".into(),
            label: "סיסמה".into(),
            repeat: Some(SecretRepeat::First),
            length: 4,
            cursor: true,
        }],
    ));
    let (bridge, update) = update(&surface);
    let pass = node(&update, id(&bridge, "widget:pass"));
    assert_eq!(pass.role(), AkRole::PasswordInput);
    assert!(pass.children().is_empty());
    assert_eq!(pass.text_selection(), None);
    assert!(update
        .nodes
        .iter()
        .all(|(_, node)| node.role() != AkRole::TextRun));
}

#[test]
fn a_run_keeps_its_id_across_frames() {
    let surface = presented(screen(None, None, vec![entry("e", "Entry", "abc")]));
    let mut bridge = AccessBridge::new("App");
    let first = bridge.update_with_locale(
        surface.accessibility(),
        surface.instruments(),
        surface.locale(),
    );
    let (one, _) = run(&first, &bridge, "widget:e");
    let second = bridge.update_with_locale(
        surface.accessibility(),
        surface.instruments(),
        surface.locale(),
    );
    let (two, _) = run(&second, &bridge, "widget:e");
    assert_eq!(one, two);
    let ids: std::collections::HashSet<NodeId> = second.nodes.iter().map(|(id, _)| *id).collect();
    assert_eq!(ids.len(), second.nodes.len());
}

/// The node of `tree` whose AccessKit ID is `id`.
fn find<'a>(node: NodeRef<'a>, id: NodeId) -> Option<NodeRef<'a>> {
    if node.locate().0 == id {
        return Some(node);
    }
    node.children().find_map(|child| find(child, id))
}

#[test]
fn the_language_reaches_the_text_interface_of_entries_only() {
    // accesskit_atspi_common 0.21 gives a node the AT-SPI Text interface
    // when AccessKit's consumer says it supports text ranges, and exports
    // the language only there, as the text attribute "language"; it
    // exports no direction.
    let value = "مرحبا بالعالم";
    let surface = presented(screen(
        Some("ar"),
        Some(Direction::Rtl),
        vec![entry("greeting", "تحية", value)],
    ));
    let (bridge, update) = update(&surface);
    let tree = Tree::new(update, true);
    let state = tree.state();
    let entry = find(state.root(), id(&bridge, "widget:greeting")).unwrap();
    assert!(entry.supports_text_ranges());
    assert_eq!(entry.language(), Some("ar"));
    assert_eq!(entry.document_range().text(), value);
    let run = entry
        .children()
        .find(|child| child.role() == AkRole::TextRun)
        .unwrap();
    assert_eq!(run.text_direction(), Some(TextDirection::RightToLeft));
    // A text drawn as a label has no run: no Text interface, so AT-SPI
    // gets no language for it (it inherits it in AccessKit only).
    let intro = find(state.root(), id(&bridge, "widget:intro")).unwrap();
    assert!(!intro.supports_text_ranges());
    assert_eq!(intro.language(), Some("ar"));
}

#[test]
fn the_locale_is_that_of_the_document_presented() {
    let mut surface = presented(screen(Some("he"), Some(Direction::Rtl), Vec::new()));
    assert_eq!(surface.locale().and_then(Locale::language), Some("he"));
    // A new document: the old locale stays until its frame is presented.
    surface
        .show(screen(Some("ar-EG"), Some(Direction::Rtl), Vec::new()).with_revision(2))
        .unwrap();
    surface.draw(&Labels::english()).unwrap();
    assert_eq!(surface.locale().and_then(Locale::language), Some("he"));
    assert_eq!(surface.present(&mut Screen), Ok(Presented::Frame));
    assert_eq!(surface.locale().and_then(Locale::language), Some("ar-EG"));
    // A refused frame: the background, and no locale.
    surface.resize(60, 40, 1.0);
    assert!(surface.draw(&Labels::english()).is_err());
    assert_eq!(surface.present(&mut Screen), Ok(Presented::Background));
    assert_eq!(surface.locale(), None);
}

/// A request of `action` on the node `target`, with `data`.
fn asked(action: Action, target: NodeId, data: Option<ActionData>) -> ActionRequest {
    ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: target,
        data,
    }
}

/// A text selection from character `anchor` to `focus` of `run`.
fn selection(run: NodeId, anchor: usize, focus: usize) -> Option<ActionData> {
    let at = |character_index| TextPosition {
        node: run,
        character_index,
    };
    Some(ActionData::SetTextSelection(TextSelection {
        anchor: at(anchor),
        focus: at(focus),
    }))
}

#[test]
fn assistive_technology_sets_the_caret_and_inserts_but_never_the_value() {
    // An e with a combining acute, then x: two characters, three scalars.
    let surface = presented(screen(None, None, vec![entry("e", "Entry", "e\u{301}x")]));
    let (bridge, update) = update(&surface);
    let entry = id(&bridge, "widget:e");
    let (run, _) = run(&update, &bridge, "widget:e");
    let collapsed = |index| selection(run, index, index);
    // A collapsed selection is the caret, in scalar values.
    for (index, scalars) in [(0, 0), (1, 2), (2, 3), (9, 3)] {
        let request = asked(Action::SetTextSelection, entry, collapsed(index));
        assert_eq!(
            bridge.request(&request),
            Some(("widget:e", AccessAction::SetCaret(scalars)))
        );
    }
    // An entry has no selection, and the selection is in its run.
    let range = asked(Action::SetTextSelection, entry, selection(run, 0, 2));
    assert_eq!(bridge.request(&range), None);
    let elsewhere = asked(Action::SetTextSelection, entry, selection(entry, 1, 1));
    assert_eq!(bridge.request(&elsewhere), None);
    let text = Some(ActionData::Value("ab".into()));
    let insert = asked(Action::ReplaceSelectedText, entry, text.clone());
    assert_eq!(
        bridge.request(&insert),
        Some(("widget:e", AccessAction::Insert("ab".into())))
    );
    // The host owns the value: never set whole, nor on the text run.
    let set = asked(Action::SetValue, entry, text.clone());
    assert_eq!(bridge.request(&set), None);
    let on_run = asked(Action::ReplaceSelectedText, run, text);
    assert_eq!(bridge.request(&on_run), None);
}

#[test]
fn a_disabled_entry_is_read_only_and_an_error_makes_an_entry_invalid() {
    let mut disabled = entry("off", "Domain", "lan");
    if let Widget::TextEntry { enabled, .. } = &mut disabled {
        *enabled = false;
    }
    let mut wrong = entry("host", "Host", "a b");
    if let Widget::TextEntry { error, .. } = &mut wrong {
        *error = Some("No spaces".into());
    }
    let surface = presented(screen(None, None, vec![disabled, wrong]));
    let (bridge, update) = update(&surface);
    let off = node(&update, id(&bridge, "widget:off"));
    assert!(off.is_read_only());
    assert!(!off.supports_action(Action::ReplaceSelectedText));
    let request = asked(
        Action::ReplaceSelectedText,
        id(&bridge, "widget:off"),
        Some(ActionData::Value("x".into())),
    );
    assert_eq!(bridge.request(&request), None);
    let host = node(&update, id(&bridge, "widget:host"));
    assert_eq!(host.invalid(), Some(Invalid::True));
    assert_eq!(host.description(), Some("No spaces"));
}

#[test]
fn a_masked_field_takes_no_edit_of_assistive_technology() {
    let secret = Widget::SecretEntry {
        id: "pass".into(),
        label: "Passphrase".into(),
        repeat: None,
        length: 4,
        cursor: false,
    };
    let surface = presented(screen(None, None, vec![secret]));
    let (bridge, update) = update(&surface);
    let pass = id(&bridge, "widget:pass");
    let node = node(&update, pass);
    // Only the count: never a character (MUI-047).
    assert_eq!(node.value(), Some("masked field, 4 characters"));
    for action in [Action::ReplaceSelectedText, Action::SetTextSelection] {
        assert!(!node.supports_action(action));
    }
    let data = Some(ActionData::Value("x".into()));
    let insert = asked(Action::ReplaceSelectedText, pass, data);
    assert_eq!(bridge.request(&insert), None);
    let caret = asked(Action::SetTextSelection, pass, selection(pass, 0, 0));
    assert_eq!(bridge.request(&caret), None);
}
