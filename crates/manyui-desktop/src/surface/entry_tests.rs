// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! Text entries on the surface headless (MUI-048): what a key types, the
//! edit keys, an input method's text, a paste, a press and assistive
//! technology give edits of the focused entry through the gate; Enter
//! waits for the host's answers; a masked field never takes a key
//! (MUI-047).

use std::cell::Cell;
use std::rc::Rc;

use super::tests::{choice, document, frame, key, Memory};
use super::*;
use manyui_core::CaretMove;
use winit::keyboard::{Key as WinitKey, KeyCode, ModifiersState, PhysicalKey};

use crate::clipboard::{Clipboard, ClipboardFailed};

/// A text entry with its caret at the end.
fn entry(id: &str, value: &str) -> Widget {
    Widget::TextEntry {
        id: id.into(),
        label: format!("Entry {id}"),
        value: value.into(),
        caret: u32::try_from(value.chars().count()).unwrap(),
        max_length: 63,
        enabled: true,
        error: None,
    }
}

/// The screen `form` at `revision`: the entries `host`, holding `value`,
/// and `domain`, then OK.
fn form(revision: u64, value: &str) -> Document {
    document("form", vec![entry("host", value), entry("domain", "lan")])
        .with_revision(revision)
        .with_ok()
}

fn shown(document: Document) -> (Surface, Memory) {
    let mut surface = super::tests::surface(document);
    let mut target = Memory::new(2);
    frame(&mut surface, &mut target);
    (surface, target)
}

/// A key that typed `text`, as the window decodes it.
fn typed(text: &str) -> KeyEvent {
    let none = ModifiersState::empty();
    KeyEvent {
        key: crate::keys::decode(&WinitKey::Character(text.into()), none, Platform::Pc),
        command: None,
        text: crate::keys::decode_text(Some(text), none, Platform::Pc),
        pressed: true,
        repeat: false,
        synthetic: false,
    }
}

/// The edit of `widget` of the form at `revision` the application gets.
fn edit(widget: &str, revision: u64, edit: TextEdit) -> Input {
    Input::Entry(EntryIntent {
        screen_id: "form".into(),
        revision: Some(revision),
        widget: widget.into(),
        edit,
    })
}

fn insert(text: &str) -> TextEdit {
    TextEdit::Insert(text.into())
}

#[test]
fn text_typed_in_any_script_is_an_edit_of_the_focused_entry() {
    let (mut surface, _) = shown(form(1, "ab"));
    // Focus starts in the first entry, without a tree, table or tiles.
    assert_eq!(surface.focused_entry(), Some("host"));
    // A letter, Latin with an accent, Cyrillic, Hebrew, Arabic, a digit,
    // a space and a cluster: one insert each, on the revision shown.
    for text in ["s", "é", "ж", "ש", "ب", "1", " ", "e\u{301}"] {
        assert_eq!(surface.key(typed(text)), edit("host", 1, insert(text)));
    }
    // Held down, a key types again.
    let mut held = typed("x");
    held.repeat = true;
    assert_eq!(surface.key(held), edit("host", 1, insert("x")));
}

#[test]
fn edit_keys_edit_in_an_entry_and_are_the_applications_elsewhere() {
    let (mut surface, mut target) = shown(form(1, "ab"));
    let edits = [
        (Key::Back, TextEdit::Backspace),
        (Key::Delete, TextEdit::Delete),
        (Key::Left, TextEdit::Caret(CaretMove::Left)),
        (Key::Right, TextEdit::Caret(CaretMove::Right)),
        (Key::Home, TextEdit::Caret(CaretMove::Home)),
        (Key::End, TextEdit::Caret(CaretMove::End)),
    ];
    for (pressed, expected) in edits {
        assert_eq!(surface.key(key(pressed)), edit("host", 1, expected));
    }
    // Tab moves to the next entry, then to OK.
    assert_eq!(surface.key(key(Key::NextZone)), Input::Redraw);
    assert_eq!(surface.focused_entry(), Some("domain"));
    frame(&mut surface, &mut target);
    assert_eq!(surface.key(key(Key::NextZone)), Input::Redraw);
    assert_eq!(surface.focused_entry(), None);
    // Outside an entry, the keys and letters are the application's, and
    // what a key types is not used.
    for pressed in [Key::Back, Key::Delete, Key::Left, Key::Right] {
        assert_eq!(surface.key(key(pressed)), Input::Key(pressed));
    }
    assert_eq!(surface.key(typed("r")), Input::Key(Key::Letter('r')));
    assert_eq!(surface.key(typed("é")), Input::Ignored);
    assert_eq!(surface.key(typed(" ")), Input::Ignored);
}

#[test]
fn text_typed_right_after_tab_goes_to_the_entry_tab_reached() {
    let doc = document("form", vec![entry("host", "ab")])
        .with_revision(1)
        .with_ok();
    let (mut surface, _) = shown(doc);
    // To OK, and back to the entry, with no frame presented in between:
    // keys follow the state they act on, as in the text console.
    surface.key(key(Key::NextZone));
    assert_eq!(surface.key(typed("x")), Input::Key(Key::Letter('x')));
    surface.key(key(Key::PreviousZone));
    assert_eq!(surface.focused_entry(), Some("host"));
    assert_eq!(surface.key(typed("y")), edit("host", 1, insert("y")));
}

/// FileManager's case (MUI-052): a screen with a text entry and choices,
/// Erase first, not marked `with_ok()`. Enter in the field selects
/// nothing, on the first press and on the next once a frame is shown,
/// where it used to select the list's cursor, Erase.
#[test]
fn enter_in_a_field_selects_nothing_on_a_screen_not_marked_ok() {
    let doc = document(
        "rename",
        vec![entry("name", "a.txt"), choice("erase"), choice("back")],
    )
    .with_revision(1);
    let (mut surface, mut target) = shown(doc);
    assert_eq!(surface.focused_entry(), Some("name"));
    for _ in 0..2 {
        let enter = surface.key(key(Key::Activate));
        assert!(!matches!(enter, Input::Select(_)), "{enter:?}");
        assert_eq!(surface.focused_entry(), Some("name"));
        frame(&mut surface, &mut target);
    }
}

#[test]
fn enter_typed_while_edits_are_unanswered_waits_for_the_last_answer() {
    let (mut surface, mut target) = shown(form(1, "ab"));
    assert_eq!(surface.key(typed("c")), edit("host", 1, insert("c")));
    assert_eq!(surface.key(typed("d")), edit("host", 1, insert("d")));
    // Held, not refused, and not confirmed on a value not seen.
    assert_eq!(surface.key(key(Key::Activate)), Input::Redraw);
    assert_eq!(surface.release_held(), Input::Ignored);
    // The host answers each edit with one revision.
    surface.show(form(2, "abc")).unwrap();
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), Input::Ignored, "one unanswered");
    surface.show(form(3, "abcd")).unwrap();
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), Input::Confirm);
    assert_eq!(surface.release_held(), Input::Ignored, "once only");
    // Escape is never held.
    surface.key(typed("e"));
    assert_eq!(surface.key(key(Key::Cancel)), Input::Cancel);
}

#[test]
fn an_input_method_commits_one_insert_and_its_composition_none() {
    let (mut surface, _) = shown(form(1, "ab"));
    surface.set_composing(true);
    assert_eq!(surface.key(typed("n")), Input::Ignored);
    assert_eq!(surface.key(key(Key::Back)), Input::Ignored);
    assert_eq!(surface.commit("日本"), edit("host", 1, insert("日本")));
    // Committed: keys are taken again.
    assert_eq!(surface.key(typed("a")), edit("host", 1, insert("a")));
    assert_eq!(surface.commit(""), Input::Ignored);
    // Without a focused entry, committed text is nobody's.
    let (mut plain, _) = shown(document("s", vec![choice("a")]));
    assert_eq!(plain.focused_entry(), None);
    assert_eq!(plain.commit("日本"), Input::Ignored);
}

/// A clipboard holding `text`, counting its reads.
#[derive(Clone)]
struct Holding {
    text: String,
    reads: Rc<Cell<u32>>,
}

impl Holding {
    fn new(text: &str) -> Self {
        Self {
            text: text.into(),
            reads: Rc::new(Cell::new(0)),
        }
    }
}

impl Clipboard for Holding {
    fn set_text(&mut self, _: &str) -> Result<(), ClipboardFailed> {
        Ok(())
    }

    fn text(&mut self) -> Result<String, ClipboardFailed> {
        self.reads.set(self.reads.get() + 1);
        Ok(self.text.clone())
    }
}

#[test]
fn control_v_pastes_the_clipboard_into_the_focused_entry_only() {
    let (mut surface, mut target) = shown(form(1, "ab"));
    let clipboard = Holding::new("node\r\n7");
    surface.set_clipboard(Some(Box::new(clipboard.clone())));
    // One insert; its line break becomes a space (MUI-048 §4).
    assert_eq!(
        surface.key(key(Key::Paste)),
        edit("host", 1, insert("node 7"))
    );
    assert_eq!(clipboard.reads.get(), 1);
    let mut held = key(Key::Paste);
    held.repeat = true;
    assert_eq!(surface.key(held), Input::Ignored);
    // Outside an entry the clipboard is not read: the key is the
    // application's.
    surface.key(key(Key::NextZone));
    frame(&mut surface, &mut target);
    surface.key(key(Key::NextZone));
    assert_eq!(surface.focused_entry(), None);
    assert_eq!(surface.key(key(Key::Paste)), Input::Key(Key::Paste));
    assert_eq!(clipboard.reads.get(), 1);
    // Without a clipboard, or with one that only copies, nothing.
    let (mut copying, _) = shown(form(1, "ab"));
    assert_eq!(copying.key(key(Key::Paste)), Input::Ignored);
    copying.set_clipboard(Some(Box::new(Copying)));
    assert_eq!(copying.key(key(Key::Paste)), Input::Ignored);
}

/// A key that typed `text` with `modifiers` on macOS, `unmodified` without
/// them, as the window decodes it there.
fn typed_on_mac(text: &str, unmodified: &str, modifiers: ModifiersState) -> KeyEvent {
    let key = WinitKey::Character(text.into());
    let without = WinitKey::Character(unmodified.into());
    let nowhere = PhysicalKey::Code(KeyCode::Space);
    KeyEvent {
        key: crate::keys::decode(&key, modifiers, Platform::Mac),
        command: crate::keys::decode_command(&without, nowhere, modifiers, Platform::Mac),
        text: crate::keys::decode_text(Some(text), modifiers, Platform::Mac),
        pressed: true,
        repeat: false,
        synthetic: false,
    }
}

#[test]
fn on_macos_option_types_into_the_entry_and_cmd_v_pastes() {
    let (mut surface, mut target) = shown(form(1, "ab"));
    surface.set_platform(Platform::Mac);
    frame(&mut surface, &mut target);
    let clipboard = Holding::new("node");
    surface.set_clipboard(Some(Box::new(clipboard.clone())));
    let option = ModifiersState::ALT;
    // Option types what the layout gives, never a shortcut (MUI-060
    // PF-06).
    for (text, unmodified) in [("å", "a"), ("™", "2"), ("Å", "a")] {
        let input = surface.key(typed_on_mac(text, unmodified, option));
        assert_eq!(input, edit("host", 1, insert(text)), "{text:?}");
    }
    // Cmd+V pastes (PF-05); Control+V is nothing there.
    let cmd_v = typed_on_mac("v", "v", ModifiersState::SUPER);
    assert_eq!(surface.key(cmd_v), edit("host", 1, insert("node")));
    assert_eq!(clipboard.reads.get(), 1);
    let control_v = typed_on_mac("v", "v", ModifiersState::CONTROL);
    assert_eq!(surface.key(control_v), Input::Ignored);
    assert_eq!(clipboard.reads.get(), 1);
}

/// A clipboard that only copies: it gives no text.
struct Copying;

impl Clipboard for Copying {
    fn set_text(&mut self, _: &str) -> Result<(), ClipboardFailed> {
        Ok(())
    }
}

#[test]
fn a_press_in_the_box_moves_the_caret_as_an_edit() {
    let (mut surface, _) = shown(form(1, "ab"));
    let (_, rect) = surface
        .shown_targets()
        .unwrap()
        .iter()
        .find(|(target, _)| matches!(target, Target::Entry { entry: 0, .. }))
        .unwrap();
    // The box's first column: the caret before the first character.
    surface.pointer_moved(f64::from(rect.x), f64::from(rect.y + rect.height / 2));
    let caret = TextEdit::Caret(CaretMove::To(0));
    assert_eq!(surface.button(true, 0), edit("host", 1, caret));
}

fn masked(id: &str, length: u32) -> Widget {
    Widget::SecretEntry {
        id: id.into(),
        label: "Passphrase".into(),
        repeat: None,
        length,
        cursor: false,
    }
}

#[test]
fn a_masked_field_never_echoes_a_key_typed() {
    // MUI-047: a masked field takes no key and gives no intent; the
    // product keeps the secret. Nothing typed is drawn, given to
    // assistive technology or made an edit.
    let children = vec![masked("pass", 3), choice("ok")];
    let doc = document("secret", children).with_revision(1);
    let (mut surface, mut target) = shown(doc);
    assert_eq!(surface.focused_entry(), None);
    let pixels = surface.pixels().unwrap().to_vec();
    let said = |surface: &Surface| {
        let tree = surface.accessibility().unwrap();
        tree.get("widget:pass").unwrap().value.clone().unwrap()
    };
    let before = said(&surface);
    assert!(before.contains('3'), "{before}");
    for text in ["ж", "é", "ש", "1", " ", "%"] {
        assert_eq!(surface.key(typed(text)), Input::Ignored, "{text:?}");
    }
    assert!(!matches!(surface.key(typed("k")), Input::Entry(_)));
    assert_eq!(surface.commit("жж"), Input::Ignored);
    let clipboard = Holding::new("жж");
    surface.set_clipboard(Some(Box::new(clipboard.clone())));
    assert_eq!(surface.key(key(Key::Paste)), Input::Key(Key::Paste));
    assert_eq!(clipboard.reads.get(), 0, "not read");
    // Drawn again: the same pixels, the same count.
    surface.request_redraw();
    frame(&mut surface, &mut target);
    assert_eq!(surface.pixels().unwrap(), pixels.as_slice());
    assert_eq!(said(&surface), before);
    for node in surface.accessibility().unwrap().nodes() {
        let value = node.value.as_deref().unwrap_or_default();
        assert!(!value.contains('ж'), "{}", node.key);
        assert!(!node.name.contains('ж'), "{}", node.key);
    }
}

#[test]
fn beside_a_masked_field_text_goes_to_the_text_entry_only() {
    let children = vec![masked("pass", 0), entry("host", "")];
    let doc = document("form", children).with_revision(1).with_ok();
    let (mut surface, _) = shown(doc);
    assert_eq!(surface.focused_entry(), Some("host"));
    assert_eq!(surface.key(typed("x")), edit("host", 1, insert("x")));
    // Tab never stops on the masked field: it is no zone.
    surface.key(key(Key::NextZone));
    assert_eq!(surface.focused_entry(), None);
    surface.key(key(Key::PreviousZone));
    assert_eq!(surface.focused_entry(), Some("host"));
}

#[test]
fn assistive_technology_sets_the_caret_and_inserts_through_the_gate() {
    let (mut surface, mut target) = shown(form(1, "ab"));
    let caret = TextEdit::Caret(CaretMove::To(1));
    assert_eq!(
        surface.access_action("widget:host", AccessAction::SetCaret(1)),
        edit("host", 1, caret)
    );
    frame(&mut surface, &mut target);
    assert_eq!(
        surface.access_action("widget:host", AccessAction::Insert("z".into())),
        edit("host", 1, insert("z"))
    );
    // Another entry: focused first, the text inserted once a presented
    // frame shows it focused, never into the entry that had the focus.
    assert_eq!(
        surface.access_action("widget:domain", AccessAction::Insert("w".into())),
        Input::Redraw
    );
    assert_eq!(surface.focused_entry(), Some("domain"));
    frame(&mut surface, &mut target);
    assert_eq!(surface.run_queued(), edit("domain", 1, insert("w")));
    // Nothing on a node that is no entry, nor an empty insert.
    for (key, action) in [
        ("window", AccessAction::Insert("v".into())),
        ("widget:domain", AccessAction::Insert(String::new())),
        ("manyui.ok", AccessAction::SetCaret(0)),
    ] {
        assert_eq!(surface.access_action(key, action), Input::Ignored);
    }
}

/// What the host of the form does with `input`: it keeps it, and answers
/// an edit with the next revision at once.
fn answer_form(surface: &mut Surface, revision: &mut u64, given: &mut Vec<Input>, input: Input) {
    if matches!(input, Input::Ignored | Input::Redraw) {
        return;
    }
    if matches!(input, Input::Entry(_)) {
        *revision += 1;
        surface.show(form(*revision, "ab")).unwrap();
    }
    given.push(input);
}

/// The window's loop (`window.rs`, `redraw`) with the host of the form:
/// a frame whenever the surface asks for one, then one release per
/// presented frame, else the queued action of assistive technology.
fn run_form(
    surface: &mut Surface,
    target: &mut Memory,
    revision: &mut u64,
    given: &mut Vec<Input>,
) {
    for _ in 0..100 {
        if !surface.needs_redraw() || frame(surface, target) != Presented::Frame {
            return;
        }
        let mut input = surface.release_held();
        if input == Input::Ignored {
            input = surface.run_queued();
        }
        answer_form(surface, revision, given, input);
    }
    panic!("the window never settled");
}

/// The widgets and edits of the entry intents in `given`.
fn edits_of(given: &[Input]) -> Vec<(&str, &TextEdit)> {
    given
        .iter()
        .map(|input| match input {
            Input::Entry(intent) => (intent.widget.as_str(), &intent.edit),
            other => panic!("not an edit: {other:?}"),
        })
        .collect()
}

/// MUI-048 §5, MUI-052: an insert of assistive technology into another
/// entry moves the focus there and waits for a frame showing it focused;
/// a key typed meanwhile waits behind it, never dropping it. So "AT" then
/// "y" reach `domain` in that order, with a key waiting before the insert
/// too.
#[test]
fn an_insert_into_another_entry_is_never_lost_to_a_key_typed_after_it() {
    for key_first in [false, true] {
        let (mut surface, mut target) = shown(form(1, "ab"));
        let mut revision = 1;
        let mut given = Vec::new();
        if key_first {
            // The host's answer not presented yet: "x" waits for it, and
            // the insert behind it.
            revision += 1;
            surface.show(form(revision, "ab")).unwrap();
            assert_eq!(surface.key(typed("x")), Input::Ignored);
        }
        let insert_at = AccessAction::Insert("AT".into());
        let input = surface.access_action("widget:domain", insert_at);
        answer_form(&mut surface, &mut revision, &mut given, input);
        let input = surface.key(typed("y"));
        assert_eq!(input, Input::Ignored, "y waits, first key {key_first}");
        run_form(&mut surface, &mut target, &mut revision, &mut given);
        let mut wanted = vec![("domain", insert("AT")), ("domain", insert("y"))];
        if key_first {
            wanted.insert(0, ("host", insert("x")));
        }
        let wanted: Vec<_> = wanted
            .iter()
            .map(|(widget, edit)| (*widget, edit))
            .collect();
        assert_eq!(edits_of(&given), wanted, "first key {key_first}");
        assert!(!surface.keys_wait());
    }
}

#[test]
fn a_masked_field_takes_no_action_of_assistive_technology() {
    let children = vec![masked("pass", 2), entry("host", "a")];
    let doc = document("secret", children).with_revision(1);
    let (mut surface, _) = shown(doc);
    for action in [
        AccessAction::Insert("kq".into()),
        AccessAction::SetCaret(0),
        AccessAction::Focus,
        AccessAction::Click,
    ] {
        let input = surface.access_action("widget:pass", action);
        assert_eq!(input, Input::Ignored);
    }
}
