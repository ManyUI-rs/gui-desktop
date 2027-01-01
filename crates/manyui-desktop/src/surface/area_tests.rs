// SPDX-FileCopyrightText: 2026 ManyUI-rs contributors
// SPDX-License-Identifier: MIT

//! Text areas on the surface headless (MUI-059 stage 1): typing and Enter
//! insert, Ctrl+Enter never does, Primary+Enter is OK only on a screen
//! marked OK, Tab leaves, a paste is normalised and cut, a copy gives the
//! value, an input method commits, and assistive technology reads a
//! `MultilineTextInput` with its lines and caret. Each key on a PC and on
//! a Mac where the platform changes it.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use super::tests::{choice, document, frame, Memory};
use super::*;
use manyui_core::{CaretMove, Choice, MAX_AREA_INSERT_BYTES, MAX_INSERT_BYTES};
use winit::keyboard::{Key as WinitKey, KeyCode, ModifiersState, NamedKey, PhysicalKey};

use accesskit_consumer::{NodeRef, TreeChangeHandler as ChangeHandler};

use crate::access::AccessBridge;
use crate::clipboard::{Clipboard, ClipboardFailed};
use crate::keys::{decode, decode_command, decode_text};

const NOWHERE: PhysicalKey = PhysicalKey::Code(KeyCode::Space);

/// A text area named `id` holding `value`, its caret at the end.
fn area(id: &str, value: &str) -> Widget {
    let caret = u32::try_from(value.chars().count()).unwrap();
    Widget::TextArea {
        id: id.into(),
        label: "Message".into(),
        value: Arc::from(value),
        caret,
        anchor: caret,
        max_length: 262_144,
        max_lines: 65_536,
        enabled: true,
        error: None,
        marks: Vec::new(),
    }
}

fn entry(id: &str, value: &str) -> Widget {
    Widget::TextEntry {
        id: id.into(),
        label: "Subject".into(),
        value: value.into(),
        caret: u32::try_from(value.chars().count()).unwrap(),
        max_length: 1024,
        enabled: true,
        error: None,
    }
}

/// The screen `reply` at `revision`: one text area holding `value`, marked
/// OK when `ok`, without choices.
fn reply(revision: u64, value: &str, ok: bool) -> Document {
    let doc = document("reply", vec![area("body", value)]).with_revision(revision);
    if ok {
        doc.with_ok()
    } else {
        doc
    }
}

/// A surface showing `document` on `platform`, its first frame presented.
fn shown_on(document: Document, platform: Platform) -> (Surface, Memory) {
    let mut surface = Surface::new(Theme::default(), crate::MissingGlyphs::Replace).unwrap();
    surface.resize(1024, 768, 1.0);
    surface.set_platform(platform);
    surface.show(document).unwrap();
    let mut target = Memory::new(2);
    assert_eq!(frame(&mut surface, &mut target), Presented::Frame);
    (surface, target)
}

fn shown(document: Document) -> (Surface, Memory) {
    shown_on(document, Platform::Pc)
}

/// A key pressed with `modifiers` on `platform`, as the window decodes it.
fn pressed(key: &WinitKey, modifiers: ModifiersState, platform: Platform) -> KeyEvent {
    let text = match key {
        WinitKey::Character(text) if modifiers.is_empty() || modifiers == ModifiersState::SHIFT => {
            Some(text.as_str())
        }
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

fn named(key: NamedKey, modifiers: ModifiersState, platform: Platform) -> KeyEvent {
    pressed(&WinitKey::Named(key), modifiers, platform)
}

fn letter(text: &str, modifiers: ModifiersState, platform: Platform) -> KeyEvent {
    pressed(&WinitKey::Character(text.into()), modifiers, platform)
}

fn typed(text: &str) -> KeyEvent {
    letter(text, ModifiersState::empty(), Platform::Pc)
}

fn plain(key: NamedKey) -> KeyEvent {
    named(key, ModifiersState::empty(), Platform::Pc)
}

/// Primary on `platform`: Control on a PC, Cmd on a Mac.
fn primary(platform: Platform) -> ModifiersState {
    match platform {
        Platform::Mac => ModifiersState::SUPER,
        _ => ModifiersState::CONTROL,
    }
}

const PLATFORMS: [Platform; 2] = [Platform::Pc, Platform::Mac];

fn edit(screen: &str, widget: &str, revision: u64, edit: TextEdit) -> Input {
    Input::Entry(EntryIntent {
        screen_id: screen.into(),
        revision: Some(revision),
        widget: widget.into(),
        edit,
    })
}

fn insert(text: &str) -> TextEdit {
    TextEdit::Insert(text.into())
}

#[test]
fn typing_and_enter_insert_into_the_area_and_tab_leaves_it() {
    let doc = document("reply", vec![area("body", "ab"), choice("send")]).with_revision(1);
    let (mut surface, mut target) = shown(doc);
    assert_eq!(surface.focused_entry(), Some("body"));
    assert!(surface.focused_area());
    for text in ["s", "é", "ж", "ש"] {
        assert_eq!(
            surface.key(typed(text)),
            edit("reply", "body", 1, insert(text))
        );
    }
    // Enter, and Shift+Enter, insert a line break (TA-22).
    assert_eq!(
        surface.key(plain(NamedKey::Enter)),
        edit("reply", "body", 1, insert("\n"))
    );
    let shift_enter = named(NamedKey::Enter, ModifiersState::SHIFT, Platform::Pc);
    assert_eq!(
        surface.key(shift_enter),
        edit("reply", "body", 1, insert("\n"))
    );
    // Backspace, Delete, Left and Right edit as in an entry; Primary+Home
    // and Primary+End go to the value's ends (TA-21).
    let edits = [
        (plain(NamedKey::Backspace), TextEdit::Backspace),
        (plain(NamedKey::Delete), TextEdit::Delete),
        (plain(NamedKey::ArrowLeft), TextEdit::Caret(CaretMove::Left)),
        (
            plain(NamedKey::ArrowRight),
            TextEdit::Caret(CaretMove::Right),
        ),
        (
            named(NamedKey::Home, ModifiersState::CONTROL, Platform::Pc),
            TextEdit::Caret(CaretMove::Home),
        ),
        (
            named(NamedKey::End, ModifiersState::CONTROL, Platform::Pc),
            TextEdit::Caret(CaretMove::End),
        ),
    ];
    for (event, expected) in edits {
        assert_eq!(surface.key(event), edit("reply", "body", 1, expected));
    }
    // Tab leaves the area (TA-22): the keyboard is never trapped.
    assert_eq!(surface.key(plain(NamedKey::Tab)), Input::Redraw);
    assert_eq!(surface.focused_entry(), None);
    assert!(!surface.focused_area());
    frame(&mut surface, &mut target);
    let back = named(NamedKey::Tab, ModifiersState::SHIFT, Platform::Pc);
    assert_eq!(surface.key(back), Input::Redraw);
    assert!(surface.focused_area());
}

#[test]
fn the_vertical_keys_and_the_rows_ends_are_computed_from_the_frame() {
    let (mut surface, mut target) = shown(reply(1, "first\nsecond", true));
    // Home: the start of the caret's row, as the frame drew it (TA-21).
    let home = TextEdit::Caret(CaretMove::To(6));
    assert_eq!(
        surface.key(plain(NamedKey::Home)),
        edit("reply", "body", 1, home)
    );
    surface.show(reply(2, "first\nsecond", true)).unwrap();
    frame(&mut surface, &mut target);
    // Up: to the first row, computed by the renderer.
    let up = surface.key(plain(NamedKey::ArrowUp));
    assert!(
        matches!(
            &up,
            Input::Entry(EntryIntent {
                edit: TextEdit::Caret(CaretMove::To(n)),
                revision: Some(2),
                ..
            }) if *n <= 5
        ),
        "{up:?}"
    );
}

#[test]
fn control_enter_never_inserts_nor_activates_in_an_area() {
    for platform in PLATFORMS {
        let (mut surface, _) = shown_on(reply(1, "ab", false), platform);
        // Primary+Enter, and Control+Enter on a Mac, on a screen not
        // marked OK: nothing at all.
        for modifiers in [ModifiersState::CONTROL, primary(platform)] {
            let input = surface.key(named(NamedKey::Enter, modifiers, platform));
            assert_eq!(input, Input::Ignored, "{platform:?} {modifiers:?}");
        }
        assert!(surface.focused_area());
    }
    // On a Mac, Control+Enter is nothing even on a screen marked OK: Cmd
    // is Primary there.
    let (mut surface, _) = shown_on(reply(1, "ab", true), Platform::Mac);
    let control = named(NamedKey::Enter, ModifiersState::CONTROL, Platform::Mac);
    assert_eq!(surface.key(control), Input::Ignored);
}

#[test]
fn primary_enter_is_ok_on_a_screen_marked_ok_only() {
    for platform in PLATFORMS {
        let enter = || named(NamedKey::Enter, primary(platform), platform);
        // Without choices: the screen's confirmation (MUI-052).
        let (mut surface, _) = shown_on(reply(1, "ab", true), platform);
        assert_eq!(surface.key(enter()), Input::Confirm, "{platform:?}");
        // Held down, once only.
        let mut held = enter();
        held.repeat = true;
        assert_eq!(surface.key(held), Input::Ignored);
        // Not marked OK: nothing.
        let (mut surface, _) = shown_on(reply(1, "ab", false), platform);
        assert_eq!(surface.key(enter()), Input::Ignored, "{platform:?}");
        // With a masked field: nothing (MK-06).
        let secret = Widget::SecretEntry {
            id: "pass".into(),
            label: "Passphrase".into(),
            repeat: None,
            length: 0,
            cursor: false,
        };
        let doc = document("reply", vec![area("body", "ab"), secret])
            .with_revision(1)
            .with_ok();
        let (mut surface, _) = shown_on(doc, platform);
        assert!(surface.focused_area());
        assert_eq!(surface.key(enter()), Input::Ignored, "{platform:?}");
    }
}

#[test]
fn primary_enter_in_an_area_answers_as_enter_in_an_entry() {
    // The same screen with a text entry and with a text area, marked OK,
    // with choices: Enter in the entry and Primary+Enter in the area give
    // the same, press after press (TA-23, MUI-052).
    let screen = |field: Widget| {
        document("reply", vec![field, choice("send"), choice("drop")])
            .with_revision(1)
            .with_ok()
    };
    let (mut in_entry, mut entry_target) = shown(screen(entry("subject", "ab")));
    let (mut in_area, mut area_target) = shown(screen(area("body", "ab")));
    let enter = || named(NamedKey::Enter, ModifiersState::CONTROL, Platform::Pc);
    let mut given = Vec::new();
    for _ in 0..2 {
        let entry = in_entry.key(plain(NamedKey::Enter));
        let area = in_area.key(enter());
        assert_eq!(area, entry);
        given.push(area);
        frame(&mut in_entry, &mut entry_target);
        frame(&mut in_area, &mut area_target);
    }
    let send = Input::Select(Select {
        screen_id: "reply".into(),
        choice_id: "send".into(),
    });
    assert!(given.contains(&send), "{given:?}");
    // Before a frame is presented, refused as Enter in an entry is.
    let mut in_entry = super::tests::surface(screen(entry("subject", "ab")));
    let mut in_area = super::tests::surface(screen(area("body", "ab")));
    let refused = in_entry.key(plain(NamedKey::Enter));
    assert!(matches!(refused, Input::Refused(_)), "{refused:?}");
    assert_eq!(in_area.key(enter()), refused);
}

#[test]
fn primary_enter_shows_a_cursor_out_of_view_before_taking_it() {
    // Notes push the choices out of view: the first is not drawn whole in
    // view, so Enter in an entry, and Primary+Enter in an area, show it
    // first (KG-08a) and take it on the next press.
    let screen = |field: Widget| {
        let mut children = vec![field];
        for index in 0..30 {
            children.push(Widget::Text {
                id: format!("note{index}"),
                text: "A note above the choices.".into(),
            });
        }
        children.extend([choice("send"), choice("drop")]);
        document("reply", children).with_revision(1).with_ok()
    };
    let (mut in_entry, mut entry_target) = shown(screen(entry("subject", "ab")));
    let (mut in_area, mut area_target) = shown(screen(area("body", "ab")));
    let enter = || named(NamedKey::Enter, ModifiersState::CONTROL, Platform::Pc);
    assert_eq!(in_entry.key(plain(NamedKey::Enter)), Input::Redraw);
    assert_eq!(in_area.key(enter()), Input::Redraw);
    assert!(in_area.focused_area());
    frame(&mut in_entry, &mut entry_target);
    frame(&mut in_area, &mut area_target);
    let send = Input::Select(Select {
        screen_id: "reply".into(),
        choice_id: "send".into(),
    });
    assert_eq!(in_entry.key(plain(NamedKey::Enter)), send);
    assert_eq!(in_area.key(enter()), send);
}

#[test]
fn primary_enter_waits_for_the_answers_to_edits_in_flight() {
    // In a text area and in a text entry alike: the renderer holds it.
    type Screen = fn(u64, &str) -> Document;
    let screens: [(&str, Screen); 2] = [
        ("body", |revision, value| reply(revision, value, true)),
        ("subject", |revision, value| {
            document("reply", vec![entry("subject", value)])
                .with_revision(revision)
                .with_ok()
        }),
    ];
    for (widget, screen) in screens {
        let (mut surface, mut target) = shown(screen(1, "ab"));
        assert_eq!(
            surface.key(typed("c")),
            edit("reply", widget, 1, insert("c"))
        );
        let enter = named(NamedKey::Enter, ModifiersState::CONTROL, Platform::Pc);
        // Held, not given on a value the person has not seen.
        let held = surface.key(enter.clone());
        assert!(!matches!(held, Input::Confirm), "{widget}: {held:?}");
        assert_eq!(surface.release_held(), Input::Ignored, "{widget}");
        surface.show(screen(2, "abc")).unwrap();
        frame(&mut surface, &mut target);
        assert_eq!(surface.release_held(), Input::Confirm, "{widget}");
        assert_eq!(surface.release_held(), Input::Ignored, "once only");
        // An edit typed after it drops it.
        surface.key(typed("d"));
        surface.key(enter);
        surface.key(typed("e"));
        surface.show(screen(3, "abcd")).unwrap();
        frame(&mut surface, &mut target);
        surface.show(screen(4, "abcde")).unwrap();
        frame(&mut surface, &mut target);
        assert_eq!(surface.release_held(), Input::Ignored, "{widget}");
    }
}

#[test]
fn primary_enter_in_a_text_entry_is_enter_on_a_screen_marked_ok() {
    for platform in PLATFORMS {
        let enter = || named(NamedKey::Enter, primary(platform), platform);
        let doc = document("reply", vec![entry("subject", "hi")])
            .with_revision(1)
            .with_ok();
        let (mut surface, _) = shown_on(doc, platform);
        assert_eq!(surface.focused_entry(), Some("subject"));
        assert_eq!(surface.key(enter()), Input::Confirm, "{platform:?}");
        let doc = document("reply", vec![entry("subject", "hi")]).with_revision(1);
        let (mut surface, _) = shown_on(doc, platform);
        assert_eq!(surface.key(enter()), Input::Ignored, "{platform:?}");
    }
    // Outside a field, nothing, never the application's key.
    let (mut surface, _) = shown(document("s", vec![choice("a")]).with_ok());
    let enter = named(NamedKey::Enter, ModifiersState::CONTROL, Platform::Pc);
    assert_eq!(surface.key(enter), Input::Ignored);
    let home = named(NamedKey::Home, ModifiersState::CONTROL, Platform::Pc);
    assert_eq!(surface.key(home), Input::Ignored);
}

/// A clipboard in memory: what it holds, and what was copied to it.
#[derive(Clone, Default)]
struct Board {
    holds: Rc<RefCell<String>>,
    copied: Rc<RefCell<Vec<String>>>,
}

impl Board {
    fn holding(text: &str) -> Self {
        let board = Self::default();
        board.holds.replace(text.into());
        board
    }
}

impl Clipboard for Board {
    fn set_text(&mut self, text: &str) -> Result<(), ClipboardFailed> {
        self.copied.borrow_mut().push(text.into());
        Ok(())
    }

    fn text(&mut self) -> Result<String, ClipboardFailed> {
        Ok(self.holds.borrow().clone())
    }
}

#[test]
fn a_paste_is_normalised_on_every_platform() {
    for platform in PLATFORMS {
        let (mut surface, _) = shown_on(reply(1, "", true), platform);
        surface.set_clipboard(Some(Box::new(Board::holding("name\tsize\r\nnext\rlast"))));
        let paste = letter("v", primary(platform), platform);
        // CR LF and CR become LF, a TAB one space (TA-11).
        assert_eq!(
            surface.key(paste),
            edit("reply", "body", 1, insert("name size\nnext\nlast")),
            "{platform:?}"
        );
        assert_eq!(surface.release_held(), Input::Ignored, "one insert");
    }
}

#[test]
fn a_long_paste_arrives_whole_in_an_area_and_is_refused_in_an_entry() {
    // Three inserts' worth, in two-byte characters and lines.
    let line = "é".repeat(999) + "\n";
    let text = line.repeat(MAX_AREA_INSERT_BYTES * 3 / line.len());
    assert!(text.len() > 2 * MAX_AREA_INSERT_BYTES);
    let (mut surface, mut target) = shown(reply(1, "", true));
    surface.set_clipboard(Some(Box::new(Board::holding(&text))));
    let mut pasted = String::new();
    let mut parts = 0;
    let mut input = surface.key(letter("v", ModifiersState::CONTROL, Platform::Pc));
    while let Input::Entry(EntryIntent {
        edit: TextEdit::Insert(part),
        widget,
        ..
    }) = input
    {
        assert_eq!(widget, "body");
        assert!(part.len() <= MAX_AREA_INSERT_BYTES);
        pasted.push_str(&part);
        parts += 1;
        // The host answers, a frame is presented, the next one follows.
        surface.show(reply(1 + parts, "", true)).unwrap();
        frame(&mut surface, &mut target);
        input = surface.release_held();
    }
    assert_eq!(input, Input::Ignored);
    assert!(parts >= 3, "{parts}");
    assert_eq!(pasted, text, "in full, in order");

    // The same paste into a text entry: one insert, refused whole, never
    // cut (MUI-048).
    assert!(text.len() > MAX_INSERT_BYTES);
    let doc = document("form", vec![entry("subject", "")])
        .with_revision(1)
        .with_ok();
    let (mut surface, _) = shown(doc);
    surface.set_clipboard(Some(Box::new(Board::holding(&text))));
    let input = surface.key(letter("v", ModifiersState::CONTROL, Platform::Pc));
    assert!(!matches!(input, Input::Entry(_)), "{input:?}");
    assert_eq!(surface.release_held(), Input::Ignored);
}

/// A host answering each edit of the area `body` on the screen `reply` as
/// an application does: applied to its value with `apply_area`, then the
/// next revision shown and a frame of it presented.
struct Host {
    value: Arc<str>,
    caret: u32,
    revision: u64,
    target: Memory,
}

impl Host {
    fn showing(value: &str, platform: Platform) -> (Surface, Self) {
        let (surface, target) = shown_on(reply(1, value, true), platform);
        let host = Self {
            value: Arc::from(value),
            caret: u32::try_from(value.chars().count()).unwrap(),
            revision: 1,
            target,
        };
        (surface, host)
    }

    fn answer(&mut self, surface: &mut Surface, input: Input) {
        let Input::Entry(intent) = input else {
            panic!("not an edit: {input:?}");
        };
        assert_eq!(intent.widget, "body");
        let applied = intent
            .edit
            .apply_area(&self.value, self.caret, self.caret, 262_144, 65_536);
        self.value = applied.value;
        self.caret = applied.caret;
        self.revision += 1;
        let mut body = area("body", "");
        if let Widget::TextArea {
            value,
            caret,
            anchor,
            ..
        } = &mut body
        {
            *value = Arc::clone(&self.value);
            *caret = self.caret;
            *anchor = self.caret;
        }
        let doc = document("reply", vec![body])
            .with_revision(self.revision)
            .with_ok();
        surface.show(doc).unwrap();
        assert_eq!(frame(surface, &mut self.target), Presented::Frame);
    }

    /// Everything [`Surface::release_held`] gives after each frame,
    /// answered, until it gives nothing; how many.
    fn drain(&mut self, surface: &mut Surface) -> usize {
        let mut given = 0;
        loop {
            match surface.release_held() {
                Input::Ignored => return given,
                input => self.answer(surface, input),
            }
            given += 1;
        }
    }
}

/// Text that `paste_keys` cuts into three inserts or more.
fn long_text() -> String {
    let line = "é".repeat(999) + "\n";
    let text = line.repeat(MAX_AREA_INSERT_BYTES * 3 / line.len());
    assert!(text.len() > 2 * MAX_AREA_INSERT_BYTES);
    text
}

/// A long paste into the area holding `value`, with `between` done after
/// its first insert is answered: the host's value once all is given.
fn long_paste_with(
    value: &str,
    platform: Platform,
    between: impl FnOnce(&mut Surface, Platform),
) -> (Surface, Host) {
    let (mut surface, mut host) = Host::showing(value, platform);
    surface.set_clipboard(Some(Box::new(Board::holding(&long_text()))));
    let first = surface.key(letter("v", primary(platform), platform));
    host.answer(&mut surface, first);
    between(&mut surface, platform);
    let given = host.drain(&mut surface);
    assert!(given >= 2, "{given}");
    (surface, host)
}

#[test]
fn what_is_typed_during_a_long_paste_is_given_after_it_in_order() {
    for platform in PLATFORMS {
        let (mut surface, host) = long_paste_with("", platform, |surface, platform| {
            for text in ["x", "y"] {
                assert_eq!(
                    surface.key(letter(text, ModifiersState::empty(), platform)),
                    Input::Ignored
                );
            }
            assert_eq!(
                surface.key(named(NamedKey::Enter, ModifiersState::empty(), platform)),
                Input::Ignored
            );
            assert_eq!(
                surface.key(letter("z", ModifiersState::empty(), platform)),
                Input::Ignored
            );
            // A release waits for nothing and gives nothing.
            let mut up = letter("z", ModifiersState::empty(), platform);
            up.pressed = false;
            assert_eq!(surface.key(up), Input::Ignored);
        });
        let expected = long_text() + "xy\nz";
        assert_eq!(&*host.value, expected, "{platform:?}");
        assert_eq!(host.caret, u32::try_from(expected.chars().count()).unwrap());
        // Once it is in, a key acts at once again.
        let input = surface.key(letter("w", ModifiersState::empty(), platform));
        assert!(matches!(input, Input::Entry(_)), "{input:?}");
    }
    // A second paste typed meanwhile follows the first whole; Control+Q
    // never waits.
    let (_, host) = long_paste_with("", Platform::Pc, |surface, platform| {
        assert_eq!(
            surface.key(letter("v", primary(platform), platform)),
            Input::Ignored
        );
        assert_eq!(surface.key(typed("!")), Input::Ignored);
        let quit = letter("q", ModifiersState::CONTROL, platform);
        assert_eq!(surface.key(quit), Input::Interrupt);
    });
    assert_eq!(&*host.value, long_text() + &long_text() + "!");
}

#[test]
fn a_held_primary_v_neither_drops_nor_garbles_the_rest_of_a_paste() {
    for platform in PLATFORMS {
        let (mut surface, host) = long_paste_with("", platform, |surface, platform| {
            // Its auto-repeat: pressed, with the Paste command, repeated.
            let mut held = letter("v", primary(platform), platform);
            held.repeat = true;
            assert!(held.command.is_some());
            for _ in 0..5 {
                assert_eq!(surface.key(held.clone()), Input::Ignored);
            }
        });
        assert_eq!(&*host.value, long_text(), "{platform:?}");
        // Held down after the paste, it still pastes nothing.
        let mut held = letter("v", primary(platform), platform);
        held.repeat = true;
        assert_eq!(surface.key(held), Input::Ignored);
        assert_eq!(surface.release_held(), Input::Ignored);
    }
}

#[test]
fn a_press_during_a_long_paste_sends_the_rest_nowhere_else() {
    let (mut surface, host) = long_paste_with("Hello ", Platform::Pc, |surface, _| {
        // A press at the start of the area's first row, which would put
        // the caret there.
        let node = surface.accessibility().unwrap().get("widget:body").unwrap();
        let rect = surface
            .shown_targets()
            .unwrap()
            .rect(node.target.unwrap())
            .unwrap();
        surface.pointer_moved(f64::from(rect.x + 2), f64::from(rect.y + rect.height / 4));
        assert_eq!(surface.button(true, 0), Input::Ignored);
        assert_eq!(surface.button(false, 10), Input::Ignored);
    });
    assert_eq!(&*host.value, "Hello ".to_owned() + &long_text());
    assert_eq!(
        host.caret,
        u32::try_from(host.value.chars().count()).unwrap(),
        "at the end of the paste"
    );
    // Once it is in, a press acts again.
    let input = surface.button(true, 1000);
    assert!(
        matches!(
            &input,
            Input::Entry(EntryIntent {
                edit: TextEdit::Caret(CaretMove::To(_)),
                ..
            })
        ),
        "{input:?}"
    );
}

#[test]
fn an_input_methods_text_during_a_long_paste_is_given_after_it() {
    let (_, host) = long_paste_with("", Platform::Pc, |surface, _| {
        surface.set_composing(true);
        assert_eq!(surface.commit("日本"), Input::Ignored);
        // Keys typed while it composes are its own, as ever.
        surface.set_composing(true);
        assert_eq!(surface.key(typed("n")), Input::Ignored);
        assert_eq!(surface.commit("語"), Input::Ignored);
        // Assistive technology's insert waits as typed text; its caret,
        // a place, does nothing.
        let insert = AccessAction::Insert("!".into());
        assert_eq!(surface.access_action("widget:body", insert), Input::Ignored);
        let caret = AccessAction::SetCaret(0);
        assert_eq!(surface.access_action("widget:body", caret), Input::Ignored);
    });
    assert_eq!(&*host.value, long_text() + "日本語!");
}

/// The window's loop (`window.rs`, `redraw`): a frame whenever the
/// surface asks for one, then one release per presented frame, else the
/// queued action of assistive technology; what either gives goes to the
/// application. Until the surface asks for no frame.
fn run_window(surface: &mut Surface, target: &mut Memory, app: &mut Editor) {
    for _ in 0..1000 {
        if !surface.needs_redraw() {
            return;
        }
        if frame(surface, target) != Presented::Frame {
            return;
        }
        let mut input = surface.release_held();
        if input == Input::Ignored {
            input = surface.run_queued();
        }
        if input != Input::Ignored {
            app.input(surface, input);
        }
    }
    panic!("the window never settled");
}

/// An application with one text area `body` on the screen `reply`, and
/// `choices` under it: each edit applied with `apply_area` and answered
/// with the next revision; anything else kept, and answered with nothing.
struct Editor {
    value: Arc<str>,
    caret: u32,
    revision: u64,
    /// The area: enabled, disabled, or removed.
    area: Option<bool>,
    /// A single-line text entry `body` instead of the area.
    single: bool,
    choices: Vec<&'static str>,
    /// When its choices are enabled.
    enabled: Enabled,
    given: Vec<Input>,
}

/// When an [`Editor`]'s choices are enabled.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Enabled {
    Always,
    Never,
    /// While the value is not empty, as a Send button.
    WithText,
}

impl Editor {
    fn new(choices: Vec<&'static str>) -> Self {
        Self {
            value: Arc::from(""),
            caret: 0,
            revision: 1,
            area: Some(true),
            single: false,
            choices,
            enabled: Enabled::Always,
            given: Vec::new(),
        }
    }

    /// Holding `value`, the caret at its end.
    fn holding(mut self, value: &str) -> Self {
        self.value = Arc::from(value);
        self.caret = u32::try_from(value.chars().count()).unwrap();
        self
    }

    fn document(&self) -> Document {
        let mut children = Vec::new();
        if self.single {
            let mut body = entry("body", &self.value);
            if let Widget::TextEntry { caret, .. } = &mut body {
                *caret = self.caret;
            }
            children.push(body);
        } else if let Some(enabled) = self.area {
            let mut body = area("body", "");
            if let Widget::TextArea {
                value,
                caret,
                anchor,
                enabled: on,
                ..
            } = &mut body
            {
                *value = Arc::clone(&self.value);
                *caret = self.caret;
                *anchor = self.caret;
                *on = enabled;
            }
            children.push(body);
        }
        let enabled = match self.enabled {
            Enabled::Always => true,
            Enabled::Never => false,
            Enabled::WithText => !self.value.is_empty(),
        };
        children.extend(self.choices.iter().map(|id| {
            let mut widget = choice(id);
            if let Widget::Choice(choice) = &mut widget {
                choice.enabled = enabled;
            }
            widget
        }));
        document("reply", children)
            .with_revision(self.revision)
            .with_ok()
    }

    fn show(&mut self, surface: &mut Surface) {
        self.revision += 1;
        surface.show(self.document()).unwrap();
    }

    fn input(&mut self, surface: &mut Surface, input: Input) {
        match input {
            Input::Entry(intent) if self.single => {
                let applied = intent.edit.apply(&self.value, self.caret, 1024);
                self.value = Arc::from(applied.value);
                self.caret = applied.caret;
                self.show(surface);
            }
            Input::Entry(intent) => {
                let applied =
                    intent
                        .edit
                        .apply_area(&self.value, self.caret, self.caret, 262_144, 65_536);
                self.value = applied.value;
                self.caret = applied.caret;
                self.show(surface);
            }
            Input::Redraw => {}
            other => self.given.push(other),
        }
    }
}

/// `editor`'s screen on a PC, presented, with a long text on the
/// clipboard, pasted: its first insert answered, the rest to come.
fn pasting(editor: &mut Editor) -> (Surface, Memory) {
    let (mut surface, target) = shown(editor.document());
    surface.set_clipboard(Some(Box::new(Board::holding(&long_text()))));
    let first = surface.key(letter("v", ModifiersState::CONTROL, Platform::Pc));
    assert!(matches!(first, Input::Entry(_)), "{first:?}");
    editor.input(&mut surface, first);
    assert!(surface.keys_wait());
    (surface, target)
}

#[test]
fn what_waits_behind_a_paste_is_dropped_when_the_host_takes_the_area_away() {
    // Disabled, then removed, by a revision while the paste arrives.
    for area in [Some(false), None] {
        let mut editor = Editor::new(vec!["erase", "keep"]);
        let (mut surface, mut target) = pasting(&mut editor);
        let first = editor.value.clone();
        assert_eq!(surface.key(typed("x")), Input::Ignored);
        for _ in 0..3 {
            assert_eq!(surface.key(plain(NamedKey::Enter)), Input::Ignored);
        }
        editor.area = area;
        editor.show(&mut surface);
        run_window(&mut surface, &mut target, &mut editor);
        // Typed for the area, nothing reaches the choices or the
        // application: no letter, no select.
        assert!(editor.given.is_empty(), "{area:?}: {:?}", editor.given);
        assert_eq!(editor.value, first, "the rest of the paste dropped");
        assert!(!surface.keys_wait());
        assert!(!surface.needs_redraw());
        // What is typed now acts at once.
        assert_ne!(surface.key(plain(NamedKey::ArrowDown)), Input::Ignored);
    }
}

#[test]
fn what_waits_behind_a_paste_is_given_even_when_the_host_answers_cancel_with_nothing() {
    let mut editor = Editor::new(Vec::new());
    let (mut surface, mut target) = pasting(&mut editor);
    for event in [plain(NamedKey::Escape), typed("a"), typed("b")] {
        assert_eq!(surface.key(event), Input::Ignored);
    }
    // The host keeps the screen on Cancel: no revision, no frame of its.
    run_window(&mut surface, &mut target, &mut editor);
    assert_eq!(editor.given, [Input::Cancel]);
    assert_eq!(&*editor.value, long_text() + "ab");
    assert!(!surface.keys_wait());
    assert!(!surface.needs_redraw());
    // The keyboard and the pointer act at once again.
    assert!(matches!(surface.key(typed("c")), Input::Entry(_)));
    let node = surface.accessibility().unwrap().get("widget:body").unwrap();
    let rect = surface
        .shown_targets()
        .unwrap()
        .rect(node.target.unwrap())
        .unwrap();
    surface.pointer_moved(f64::from(rect.x + 2), f64::from(rect.y + 2));
    assert_ne!(surface.button(true, 0), Input::Ignored);
}

#[test]
fn what_waits_behind_a_paste_is_given_even_when_the_host_ignores_a_key() {
    let mut editor = Editor::new(vec!["send"]);
    let (mut surface, mut target) = pasting(&mut editor);
    for event in [plain(NamedKey::Tab), typed("z"), typed("a"), typed("b")] {
        assert_eq!(surface.key(event), Input::Ignored);
    }
    // Tab, the queue's own key, moves the focus off the area: the letters
    // after it are the application's, which ignores them.
    run_window(&mut surface, &mut target, &mut editor);
    let keys = [Key::Letter('z'), Key::Letter('a'), Key::Letter('b')].map(Input::Key);
    assert_eq!(editor.given, keys);
    assert_eq!(&*editor.value, long_text());
    assert!(!surface.keys_wait());
    assert!(!surface.needs_redraw());
    assert_eq!(surface.key(typed("q")), Input::Key(Key::Letter('q')));
}

/// One turn of the window's loop (`window.rs`): a frame if the surface
/// asks for one, then one release, given to the application.
fn window_turn(surface: &mut Surface, target: &mut Memory, app: &mut Editor) {
    if !surface.needs_redraw() || frame(surface, target) != Presented::Frame {
        return;
    }
    let mut input = surface.release_held();
    if input == Input::Ignored {
        input = surface.run_queued();
    }
    if input != Input::Ignored {
        app.input(surface, input);
    }
}

/// `text` typed into `surface`, a press and a release per character, as
/// the window gives them, what each gives to `app`; a window turn after
/// every `per_turn` characters, none with 0.
fn type_keys(
    surface: &mut Surface,
    target: &mut Memory,
    app: &mut Editor,
    text: &str,
    per_turn: usize,
) {
    for (index, character) in text.chars().enumerate() {
        let mut event = typed(&character.to_string());
        for pressed in [true, false] {
            event.pressed = pressed;
            let input = surface.key(event.clone());
            assert!(
                !matches!(input, Input::Refused(_)),
                "{character:?}: {input:?}"
            );
            if input != Input::Ignored {
                app.input(surface, input);
            }
        }
        if per_turn > 0 && index % per_turn == per_turn - 1 {
            window_turn(surface, target, app);
        }
    }
}

#[test]
fn keys_typed_before_the_frame_of_the_answer_wait_for_it() {
    // The application answers each edit with a new revision at once, and
    // no frame is presented between the keys: in a text area and in a
    // single-line entry, no key is lost (as the window does when a frame
    // is slow).
    for single in [false, true] {
        let mut editor = Editor::new(Vec::new());
        editor.single = single;
        let (mut surface, mut target) = shown(editor.document());
        let first = surface.key(typed("a"));
        assert!(matches!(first, Input::Entry(_)), "{first:?}");
        editor.input(&mut surface, first);
        for text in ["f", "t", "e", "r"] {
            // Refused by the gate, it waits rather than being lost.
            assert_eq!(surface.key(typed(text)), Input::Ignored, "{single}");
        }
        // An input method's text too.
        assert_eq!(surface.commit("!"), Input::Ignored);
        assert!(surface.keys_wait());
        run_window(&mut surface, &mut target, &mut editor);
        assert_eq!(&*editor.value, "after!", "single line: {single}");
        assert!(editor.given.is_empty(), "{:?}", editor.given);
        assert!(!surface.keys_wait());
        assert!(!surface.needs_redraw());
        // With a frame between the keys, the same.
        let mut editor = Editor::new(Vec::new());
        editor.single = single;
        let (mut surface, mut target) = shown(editor.document());
        type_keys(&mut surface, &mut target, &mut editor, "after", 1);
        run_window(&mut surface, &mut target, &mut editor);
        assert_eq!(&*editor.value, "after", "single line: {single}");
    }
}

#[test]
fn keys_typed_during_a_paste_into_a_large_area_with_slow_frames_all_arrive() {
    // About 90 KB in the area, 90 KB more pasted; keys come several to a
    // frame, during the paste and after it.
    let line = "x".repeat(99) + "\n";
    let before = line.repeat(900);
    let pasted = "y".repeat(99) + "\n";
    let pasted = pasted.repeat(900);
    let mut editor = Editor::new(Vec::new()).holding(&before);
    let (mut surface, mut target) = shown(editor.document());
    surface.set_clipboard(Some(Box::new(Board::holding(&pasted))));
    let first = surface.key(letter("v", ModifiersState::CONTROL, Platform::Pc));
    editor.input(&mut surface, first);
    let during = "END typed during the paste";
    type_keys(&mut surface, &mut target, &mut editor, during, 3);
    run_window(&mut surface, &mut target, &mut editor);
    assert!(!surface.keys_wait());
    // Once it is in, keys still come faster than frames: two to a frame,
    // each between the host's answer to the one before and its frame.
    type_keys(&mut surface, &mut target, &mut editor, " after", 2);
    run_window(&mut surface, &mut target, &mut editor);
    assert_eq!(
        editor.value.len(),
        before.len() + pasted.len() + during.len() + 6
    );
    assert!(editor.value.starts_with(&before));
    assert_eq!(&editor.value[before.len()..][..pasted.len()], pasted);
    assert!(editor.value.ends_with("END typed during the paste after"));
    assert!(editor.given.is_empty(), "{:?}", editor.given);
    assert!(!surface.keys_wait());
}

#[test]
fn an_enter_typed_before_the_frame_acts_on_it_in_an_entry_on_a_screen_marked_ok() {
    let send = Input::Select(Select {
        screen_id: "reply".into(),
        choice_id: "send".into(),
    });
    // Enter after the frame of the answer to "x": what it gives.
    let mut editor = Editor::new(vec!["send", "drop"]);
    editor.single = true;
    let (mut surface, mut target) = shown(editor.document());
    let input = surface.key(typed("x"));
    editor.input(&mut surface, input);
    window_turn(&mut surface, &mut target, &mut editor);
    let input = surface.key(plain(NamedKey::Enter));
    editor.input(&mut surface, input);
    run_window(&mut surface, &mut target, &mut editor);
    let after_the_frame = editor.given.clone();
    assert_eq!(after_the_frame, std::slice::from_ref(&send));
    // Enter before it: it waits, and gives the same on that frame.
    let mut editor = Editor::new(vec!["send", "drop"]);
    editor.single = true;
    let (mut surface, mut target) = shown(editor.document());
    let input = surface.key(typed("x"));
    editor.input(&mut surface, input);
    assert_eq!(surface.key(plain(NamedKey::Enter)), Input::Ignored);
    run_window(&mut surface, &mut target, &mut editor);
    assert_eq!(editor.given, after_the_frame);
    assert_eq!(&*editor.value, "x");
    // Behind a Tab that waits too, the focus moves before the person saw
    // it: the Enter is dropped, never acting on a choice not shown.
    let mut editor = Editor::new(vec!["send", "drop"]);
    editor.single = true;
    let (mut surface, mut target) = shown(editor.document());
    let input = surface.key(typed("x"));
    editor.input(&mut surface, input);
    assert_eq!(surface.key(plain(NamedKey::Tab)), Input::Ignored);
    assert_eq!(surface.key(plain(NamedKey::Enter)), Input::Ignored);
    run_window(&mut surface, &mut target, &mut editor);
    assert!(editor.given.is_empty(), "{:?}", editor.given);
    assert_eq!(surface.focused_entry(), None, "the Tab moved the focus");
    assert!(!surface.keys_wait());
    // Pressed once the frame shows where the focus went, it acts.
    let input = surface.key(plain(NamedKey::Enter));
    assert!(
        !matches!(input, Input::Ignored | Input::Refused(_)),
        "{input:?}"
    );
}

/// `Select` of `choice` on the screen `reply`.
fn chosen(choice: &str) -> Input {
    Input::Select(Select {
        screen_id: "reply".into(),
        choice_id: choice.into(),
    })
}

#[test]
fn an_enter_before_the_frame_enabling_its_choice_is_dropped() {
    // MUI-052: the entry has the focus and its only choice is disabled; a
    // revision enables it, and Enter is typed before its frame. The frame
    // on screen shows no choice Enter could select: nothing is selected.
    let mut editor = Editor::new(vec!["erase"]);
    editor.single = true;
    editor.enabled = Enabled::Never;
    let (mut surface, mut target) = shown(editor.document());
    editor.enabled = Enabled::Always;
    editor.show(&mut surface);
    assert_eq!(
        surface.key(plain(NamedKey::Enter)),
        Input::Refused(GateError::NotOnScreen)
    );
    run_window(&mut surface, &mut target, &mut editor);
    assert!(editor.given.is_empty(), "{:?}", editor.given);
    assert!(!surface.keys_wait());
    // Typed once a frame shows it enabled, Enter selects it: as the Enter
    // typed before would have.
    let input = surface.key(plain(NamedKey::Enter));
    editor.input(&mut surface, input);
    run_window(&mut surface, &mut target, &mut editor);
    assert_eq!(editor.given, [chosen("erase")]);
}

#[test]
fn primary_enter_before_the_frame_of_the_edit_that_enables_send_is_dropped() {
    // In an area on a screen marked OK: "x" then Primary+Enter, typed
    // before the frame of the answer to "x". Send already enabled, it
    // waits and sends on that frame; enabled by "x" itself, it is dropped,
    // the frame then shows Send, and the next press sends.
    for (before, enabled) in [("hello", true), ("", false)] {
        let mut editor = Editor::new(vec!["send"]).holding(before);
        editor.enabled = Enabled::WithText;
        let (mut surface, mut target) = shown(editor.document());
        let input = surface.key(typed("x"));
        editor.input(&mut surface, input);
        let send = named(NamedKey::Enter, ModifiersState::CONTROL, Platform::Pc);
        let waits = surface.key(send.clone());
        run_window(&mut surface, &mut target, &mut editor);
        assert_eq!(&*editor.value, before.to_owned() + "x");
        if enabled {
            assert_eq!(waits, Input::Ignored);
            assert_eq!(editor.given, [chosen("send")]);
        } else {
            assert_eq!(waits, Input::Refused(GateError::NotOnScreen));
            assert!(editor.given.is_empty(), "{:?}", editor.given);
            let input = surface.key(send);
            editor.input(&mut surface, input);
            run_window(&mut surface, &mut target, &mut editor);
            assert_eq!(editor.given, [chosen("send")]);
        }
    }
}

#[test]
fn a_held_key_never_runs_ahead_of_the_frames() {
    // Two auto-repeats to a frame, each step answered with a revision at
    // once: a held Down or Backspace gives one step per frame, and once
    // released, at most one more.
    const FRAMES: u64 = 30;
    let lines: String = (0..100).map(|line| format!("line {line}\n")).collect();
    for held in [NamedKey::ArrowDown, NamedKey::Backspace] {
        let mut editor = Editor::new(Vec::new()).holding(&lines);
        if held == NamedKey::ArrowDown {
            editor.caret = 0;
        }
        let (mut surface, mut target) = shown(editor.document());
        let start = editor.revision;
        let mut event = plain(held);
        let input = surface.key(event.clone());
        editor.input(&mut surface, input);
        event.repeat = true;
        for _ in 0..FRAMES {
            for _ in 0..2 {
                let input = surface.key(event.clone());
                assert!(!matches!(input, Input::Refused(_)), "{input:?}");
                if input != Input::Ignored {
                    editor.input(&mut surface, input);
                }
            }
            window_turn(&mut surface, &mut target, &mut editor);
        }
        let held_for = editor.revision - start;
        assert!(held_for > FRAMES / 2, "{held:?}: {held_for} steps");
        assert!(held_for <= FRAMES + 2, "{held:?}: {held_for} steps");
        event.pressed = false;
        event.repeat = false;
        assert_eq!(surface.key(event), Input::Ignored);
        let released = editor.revision;
        run_window(&mut surface, &mut target, &mut editor);
        let after = editor.revision - released;
        assert!(after <= 1, "{held:?}: {after} steps after the key went up");
        assert!(!surface.keys_wait());
        assert!(editor.given.is_empty(), "{:?}", editor.given);
    }
}

/// `event` let go, as the window sends it, with `modifiers` still held.
fn released(mut event: KeyEvent) -> KeyEvent {
    event.pressed = false;
    event
}

#[test]
fn modifiers_alone_never_stand_before_a_key_that_acts() {
    // The events the window sends, modifiers down and up included, typed
    // after "x" and "y", before the frame of the answer to "x", so behind
    // "y", which waits; Send enabled: Control, Shift or AltGr alone means
    // nothing, and never stops the Primary+Enter or the Enter after it
    // from waiting.
    const CTRL: ModifiersState = ModifiersState::CONTROL;
    const SHIFT: ModifiersState = ModifiersState::SHIFT;
    const NONE: ModifiersState = ModifiersState::empty();
    let pc = Platform::Pc;
    let control = named(NamedKey::Control, CTRL, pc);
    let shift = named(NamedKey::Shift, SHIFT, pc);
    let altgr = named(NamedKey::AltGraph, NONE, pc);
    let send = named(NamedKey::Enter, CTRL, pc);
    let enter = plain(NamedKey::Enter);
    let capital = vec![
        shift.clone(),
        letter("X", SHIFT, pc),
        released(named(NamedKey::Shift, NONE, pc)),
    ];
    let euro = vec![altgr.clone(), letter("\u{20ac}", NONE, pc), released(altgr)];
    let cases: Vec<(bool, Vec<KeyEvent>, &str)> = vec![
        // In the area, Primary+Enter is the screen's OK.
        (false, vec![send.clone()], "xy"),
        (false, vec![control.clone(), send.clone()], "xy"),
        (
            false,
            [capital.clone(), vec![control.clone(), send.clone()]].concat(),
            "xyX",
        ),
        // In a text entry, Enter is.
        (true, [capital, vec![enter.clone()]].concat(), "xyX"),
        (true, [euro, vec![enter.clone()]].concat(), "xy\u{20ac}"),
    ];
    for (single, events, typed_in) in cases {
        let mut editor = Editor::new(vec!["send"]);
        editor.single = single;
        let (mut surface, mut target) = shown(editor.document());
        let input = surface.key(typed("x"));
        editor.input(&mut surface, input);
        assert_eq!(surface.key(typed("y")), Input::Ignored);
        for event in events {
            for event in [event.clone(), released(event)] {
                assert_eq!(surface.key(event), Input::Ignored, "{typed_in}");
            }
        }
        assert!(surface.keys_wait(), "{typed_in}");
        run_window(&mut surface, &mut target, &mut editor);
        assert_eq!(&*editor.value, typed_in);
        assert_eq!(editor.given, [chosen("send")], "{typed_in}");
        assert!(!surface.keys_wait());
    }
    // A held Enter's auto-repeat does not wait either: one select.
    let mut editor = Editor::new(vec!["send"]);
    editor.single = true;
    let (mut surface, mut target) = shown(editor.document());
    let input = surface.key(typed("x"));
    editor.input(&mut surface, input);
    assert_eq!(surface.key(enter.clone()), Input::Ignored);
    let mut held = enter;
    held.repeat = true;
    for _ in 0..3 {
        assert_eq!(surface.key(held.clone()), Input::Ignored);
    }
    run_window(&mut surface, &mut target, &mut editor);
    assert_eq!(editor.given, [chosen("send")]);
}

/// The screen `reply`: the entry `body`, then `choices`, marked OK.
fn entry_with(choices: Vec<Widget>, revision: u64) -> Document {
    let mut children = vec![entry("body", "")];
    children.extend(choices);
    document("reply", children)
        .with_revision(revision)
        .with_ok()
}

/// Whether the frame on screen marks `choice` as the answer (KG-07).
fn marked(surface: &Surface, choice: &str) -> bool {
    let key = format!("choice:{choice}");
    let node = surface.accessibility().unwrap().get(&key).unwrap();
    node.selected == Some(true)
}

#[test]
fn an_enter_before_the_frame_that_makes_the_cursor_the_answer_is_dropped() {
    // MUI-052, KG-07: Enter in the entry of a screen marked OK, typed
    // between a revision and its frame. The cursor keeps its ID, label and
    // state, but the frame on screen marks no answer, and Enter there
    // takes nothing: it is dropped, and acts once a frame shows the dot.
    let option = |id: &str, label: &str, enabled| {
        Widget::Choice(Choice {
            id: id.into(),
            label: label.into(),
            enabled,
        })
    };
    let erase = || option("b", "Erase", true);
    // The cursor on "b", not the first choice: no answer, until the
    // revision removes "a".
    let before = entry_with(vec![option("a", "Keep", false), erase()], 1);
    let after = entry_with(vec![erase()], 2);
    // "b", an action, is no answer, until the revision makes it a choice.
    let action = entry_with(vec![erase()], 1).with_action("b").unwrap();
    let choice = entry_with(vec![erase()], 2);
    for (before, after) in [(before, after), (action, choice)] {
        let (mut surface, mut target) = shown(before);
        assert_eq!(surface.focused_entry(), Some("body"));
        assert!(!marked(&surface, "b"));
        surface.show(after).unwrap();
        assert_eq!(surface.key(plain(NamedKey::Enter)), Input::Ignored);
        assert_eq!(super::tests::settle(&mut surface, &mut target), []);
        assert!(marked(&surface, "b"));
        assert!(!surface.keys_wait());
        assert_eq!(surface.key(plain(NamedKey::Enter)), chosen("b"));
    }
}

#[test]
fn an_insert_of_assistive_technology_before_the_frame_waits_for_it() {
    // Into the focused area or entry, given before the frame of the answer
    // to the key before: it waits, as typed text does, in its turn.
    for single in [false, true] {
        let mut editor = Editor::new(vec!["send"]);
        editor.single = single;
        let (mut surface, mut target) = shown(editor.document());
        let input = surface.key(typed("a"));
        editor.input(&mut surface, input);
        let insert = AccessAction::Insert("b".into());
        assert_eq!(surface.access_action("widget:body", insert), Input::Ignored);
        assert_eq!(surface.key(typed("c")), Input::Ignored);
        run_window(&mut surface, &mut target, &mut editor);
        assert_eq!(&*editor.value, "abc", "single line: {single}");
        assert!(editor.given.is_empty(), "{:?}", editor.given);
        assert!(!surface.keys_wait());
    }
}

#[test]
fn primary_c_copies_the_whole_value_and_never_interrupts_in_an_area() {
    for platform in PLATFORMS {
        let (mut surface, _) = shown_on(reply(1, "Dear all,\nsee below.", true), platform);
        let board = Board::default();
        surface.set_clipboard(Some(Box::new(board.clone())));
        let copy = letter("c", primary(platform), platform);
        assert_eq!(surface.key(copy.clone()), Input::Ignored, "{platform:?}");
        let expected = if cfg!(target_os = "windows") {
            "Dear all,\r\nsee below."
        } else {
            "Dear all,\nsee below."
        };
        assert_eq!(board.copied.borrow().as_slice(), [expected]);
        // Held down, once only.
        let mut held = copy;
        held.repeat = true;
        assert_eq!(surface.key(held), Input::Ignored);
        assert_eq!(board.copied.borrow().len(), 1);
        // Primary+X, Primary+A, Primary+Z and Primary+Y give nothing yet
        // (TA-60), nor does Shift with a caret key.
        for key in ["x", "a", "z", "y"] {
            let event = letter(key, primary(platform), platform);
            assert_eq!(surface.key(event), Input::Ignored, "{key}");
        }
        let redo = letter("z", primary(platform) | ModifiersState::SHIFT, platform);
        assert_eq!(surface.key(redo), Input::Ignored);
        for caret in [NamedKey::ArrowLeft, NamedKey::ArrowUp, NamedKey::End] {
            let event = named(caret, ModifiersState::SHIFT, platform);
            assert_eq!(surface.key(event), Input::Ignored, "{caret:?}");
        }
        assert_eq!(board.copied.borrow().len(), 1);
        // Control+Q still interrupts.
        let quit = letter("q", ModifiersState::CONTROL, platform);
        assert_eq!(surface.key(quit), Input::Interrupt);
    }
    // An empty value copies nothing.
    let (mut surface, _) = shown(reply(1, "", true));
    let board = Board::default();
    surface.set_clipboard(Some(Box::new(board.clone())));
    surface.key(letter("c", ModifiersState::CONTROL, Platform::Pc));
    assert!(board.copied.borrow().is_empty());
}

/// SC-06a (draft), SC-08: on a PC, Control+C in a public text entry
/// copies its whole value, as in a text area, and is never Interrupt;
/// Control+Q still interrupts. On a Mac, Cmd+C copies and Control+C
/// interrupts. In a document holding a `SecretEntry` anywhere, no field
/// is copied and Control+C stays Interrupt (MK-06); in a masked field,
/// and outside a field, Control+C is Interrupt as before. With Copy
/// declared: `command_tests`.
#[test]
fn control_c_copies_a_public_entry_on_a_pc_and_cmd_c_on_a_mac() {
    let control = ModifiersState::CONTROL;
    for platform in PLATFORMS {
        let copy = || letter("c", primary(platform), platform);
        let quit = || letter("q", control, platform);
        // In a text entry: the whole value, once per press.
        let doc = document("form", vec![entry("subject", "Re: plans"), choice("send")])
            .with_revision(1)
            .with_ok();
        let (mut surface, mut target) = shown_on(doc, platform);
        assert_eq!(surface.focused_entry(), Some("subject"));
        let board = Board::default();
        surface.set_clipboard(Some(Box::new(board.clone())));
        assert_eq!(surface.key(copy()), Input::Ignored, "{platform:?}");
        assert_eq!(board.copied.borrow().as_slice(), ["Re: plans"]);
        let mut held = copy();
        held.repeat = true;
        assert_eq!(surface.key(held), Input::Ignored);
        assert_eq!(board.copied.borrow().len(), 1, "once per press");
        assert_eq!(surface.key(quit()), Input::Interrupt, "{platform:?}");
        // On a Mac, Control+C is not Primary: it still interrupts.
        if platform == Platform::Mac {
            assert_eq!(
                surface.key(letter("c", control, platform)),
                Input::Interrupt
            );
            assert_eq!(board.copied.borrow().len(), 1);
        }
        // Outside a field, Control+C is unchanged: Interrupt, no copy.
        assert_eq!(surface.key(plain(NamedKey::Tab)), Input::Redraw);
        assert_eq!(surface.focused_entry(), None);
        frame(&mut surface, &mut target);
        let outside = letter("c", control, platform);
        assert_eq!(surface.key(outside), Input::Interrupt, "{platform:?}");
        assert_eq!(board.copied.borrow().len(), 1);
        // In a text area alike.
        let (mut surface, _) = shown_on(reply(1, "Dear all,", true), platform);
        let board = Board::default();
        surface.set_clipboard(Some(Box::new(board.clone())));
        assert_eq!(surface.key(copy()), Input::Ignored);
        assert_eq!(board.copied.borrow().as_slice(), ["Dear all,"]);
        assert_eq!(surface.key(quit()), Input::Interrupt);
        // A SecretEntry anywhere in the document: Control+C stays
        // Interrupt in the public entry and in the area, and nothing is
        // copied; on a Mac, Cmd+C copies nothing (MK-06).
        let secret = || Widget::SecretEntry {
            id: "pass".into(),
            label: "Passphrase".into(),
            repeat: None,
            length: 4,
            cursor: true,
        };
        for field in [entry("user", "ada"), area("body", "Dear all,")] {
            let doc = document("sign-in", vec![field, secret(), choice("go")])
                .with_revision(1)
                .with_ok();
            let (mut surface, _) = shown_on(doc, platform);
            assert!(surface.focused_entry().is_some());
            let board = Board::default();
            surface.set_clipboard(Some(Box::new(board.clone())));
            let control_c = letter("c", control, platform);
            assert_eq!(surface.key(control_c), Input::Interrupt, "{platform:?}");
            let primary_c = match platform {
                Platform::Mac => Input::Ignored,
                _ => Input::Interrupt,
            };
            assert_eq!(surface.key(copy()), primary_c, "{platform:?}");
            assert_eq!(surface.key(quit()), Input::Interrupt);
            assert!(board.copied.borrow().is_empty(), "{platform:?}");
            // Typing there is still the field's.
            assert!(matches!(surface.key(typed("x")), Input::Entry(_)));
        }
        // In a masked field, which takes no key: Interrupt, no copy.
        let doc = document("unlock", vec![secret()]).with_revision(1);
        let (mut surface, _) = shown_on(doc, platform);
        assert_eq!(surface.focused_entry(), None);
        let board = Board::default();
        surface.set_clipboard(Some(Box::new(board.clone())));
        let masked = letter("c", control, platform);
        assert_eq!(surface.key(masked), Input::Interrupt, "{platform:?}");
        if platform == Platform::Mac {
            // Cmd+C there is no key of this screen, which declares no Copy.
            assert_eq!(surface.key(copy()), Input::Ignored);
        }
        assert!(board.copied.borrow().is_empty());
    }
    // The keys themselves are decoded as before: Control+C is Interrupt
    // on both, Cmd+C no key on a Mac (its command is Copy's).
    for platform in PLATFORMS {
        let event = letter("c", control, platform);
        assert_eq!(event.key, Some(Key::Interrupt), "{platform:?}");
    }
    assert_eq!(letter("c", ModifiersState::SUPER, Platform::Mac).key, None);
}

#[test]
fn outside_an_area_shift_with_a_caret_key_is_the_key_alone() {
    let doc = document("form", vec![entry("subject", "ab")]).with_revision(1);
    let (mut surface, _) = shown(doc);
    let left = named(NamedKey::ArrowLeft, ModifiersState::SHIFT, Platform::Pc);
    assert_eq!(
        surface.key(left),
        edit("form", "subject", 1, TextEdit::Caret(CaretMove::Left))
    );
    let (mut surface, _) = shown(document("s", vec![choice("a"), choice("b")]));
    let down = named(NamedKey::ArrowDown, ModifiersState::SHIFT, Platform::Pc);
    assert_eq!(surface.key(down), Input::Redraw);
}

#[test]
fn an_input_method_commits_into_the_area_at_its_caret() {
    let (mut surface, _) = shown(reply(1, "ab", true));
    surface.set_composing(true);
    // While it composes, neither keys nor Enter act (TA-22, TA-53).
    assert_eq!(surface.key(typed("n")), Input::Ignored);
    assert_eq!(surface.key(plain(NamedKey::Enter)), Input::Ignored);
    let enter = named(NamedKey::Enter, ModifiersState::CONTROL, Platform::Pc);
    assert_eq!(surface.key(enter), Input::Ignored);
    assert_eq!(
        surface.commit("日本"),
        edit("reply", "body", 1, insert("日本"))
    );
    assert_eq!(
        surface.key(typed("a")),
        edit("reply", "body", 1, insert("a"))
    );
}

#[test]
fn the_input_methods_place_is_the_caret_the_renderer_drew() {
    let drawn = |surface: &Surface| surface.gate.as_ref()?.page()?.caret;
    let boxed = |surface: &Surface, id: &str| {
        let node = surface.accessibility()?.get(&format!("widget:{id}"))?;
        surface.shown_targets()?.rect(node.target?)
    };
    // In a text area: the bar on the caret's row, inside the box.
    let (surface, _) = shown(reply(1, "first line\nsecond", true));
    let caret = surface.focused_entry_rect().unwrap();
    assert_eq!(Some(caret), drawn(&surface));
    let rect = boxed(&surface, "body").unwrap();
    assert!(caret.x > rect.x + 20 && caret.x < rect.x + rect.width / 2);
    assert!(caret.y > rect.y && caret.y + caret.height <= rect.y + rect.height);
    assert!(caret.height > 0 && caret.width < caret.height, "{caret:?}");
    let first = shown(reply(1, "", true)).0.focused_entry_rect().unwrap();
    assert!(first.y < caret.y, "{first:?} {caret:?}");
    // In a text entry: the bar too, not the box.
    let doc = document("form", vec![entry("subject", "hello"), choice("send")]);
    let (mut surface, _) = shown(doc);
    let caret = surface.focused_entry_rect().unwrap();
    assert_eq!(Some(caret), drawn(&surface));
    let rect = boxed(&surface, "subject").unwrap();
    assert_ne!(caret, rect);
    assert!(caret.x > rect.x && caret.x + caret.width <= rect.x + rect.width);
    // Without a focused field, none.
    surface.key(plain(NamedKey::Tab));
    assert_eq!(surface.focused_entry(), None);
    assert_eq!(surface.focused_entry_rect(), None);
    // A focused area out of view draws no caret: none.
    let mut children: Vec<Widget> = (0..40)
        .map(|index| Widget::Text {
            id: format!("note{index}"),
            text: "A note above the message.".into(),
        })
        .collect();
    children.push(area("body", "ab"));
    let (surface, _) = shown(document("reply", children).with_revision(1));
    assert!(surface.focused_area());
    assert_eq!(surface.focused_entry_rect(), None);
}

#[test]
fn assistive_technology_reads_a_multiline_text_input() {
    use accesskit::Role as AkRole;
    use accesskit_consumer::Tree;

    let (mut surface, mut target) = shown(reply(1, "Dear all,\nsee below.", true));
    let mut bridge = AccessBridge::new("Mail");
    let first = bridge.update(surface.accessibility());
    let areas = find(&first, AkRole::MultilineTextInput);
    assert_eq!(areas.len(), 1);
    let (area_id, node) = areas[0];
    assert_eq!(node.label(), Some("Message"));
    assert_eq!(node.value(), Some("Dear all,\nsee below."));
    let runs = find(&first, AkRole::TextRun);
    let values: Vec<_> = runs.iter().filter_map(|(_, run)| run.value()).collect();
    assert_eq!(values, ["Dear all,\n", "see below."]);
    // The caret, at the end, collapsed in the second line's run.
    let selection = node.text_selection().unwrap();
    assert_eq!(selection.anchor, selection.focus);
    assert_eq!(selection.focus.node, runs[1].0);
    assert_eq!(selection.focus.character_index, 10);
    // What a screen reader reads, through AccessKit's consumer.
    let mut tree = Tree::new(first, true);
    let text = |tree: &Tree| {
        let state = tree.state();
        let area = located(state.root(), area_id).unwrap();
        assert!(area.supports_text_ranges());
        area.document_range().text()
    };
    assert_eq!(text(&tree), "Dear all,\nsee below.");
    // An edit of the second line sends that line's run only; the first
    // is kept as it was.
    surface
        .show(reply(2, "Dear all,\nsee below!", true))
        .unwrap();
    frame(&mut surface, &mut target);
    let second = bridge.update(surface.accessibility());
    let runs = find(&second, AkRole::TextRun);
    let values: Vec<_> = runs.iter().filter_map(|(_, run)| run.value()).collect();
    assert_eq!(values, ["see below!"]);
    tree.update_and_process_changes(second, &mut NoChanges);
    assert_eq!(text(&tree), "Dear all,\nsee below!");
    // Asked for the first tree again, every run is given.
    bridge.forget_sent();
    let whole = bridge.update(surface.accessibility());
    assert_eq!(find(&whole, AkRole::TextRun).len(), 2);
    // A caret set by assistive technology in the second line's run.
    let request = accesskit::ActionRequest {
        action: accesskit::Action::SetTextSelection,
        target_tree: accesskit::TreeId::ROOT,
        target_node: area_id,
        data: Some(accesskit::ActionData::SetTextSelection(
            accesskit::TextSelection {
                anchor: accesskit::TextPosition {
                    node: find(&whole, AkRole::TextRun)[1].0,
                    character_index: 3,
                },
                focus: accesskit::TextPosition {
                    node: find(&whole, AkRole::TextRun)[1].0,
                    character_index: 3,
                },
            },
        )),
    };
    assert_eq!(
        bridge.request(&request),
        Some(("widget:body", AccessAction::SetCaret(13)))
    );
}

/// The nodes of `update` with `role`, in order.
fn find(
    update: &accesskit::TreeUpdate,
    role: accesskit::Role,
) -> Vec<(accesskit::NodeId, &accesskit::Node)> {
    update
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == role)
        .map(|(id, node)| (*id, node))
        .collect()
}

/// The node of `tree` whose AccessKit ID is `id`.
fn located(node: NodeRef<'_>, id: accesskit::NodeId) -> Option<NodeRef<'_>> {
    if node.locate().0 == id {
        return Some(node);
    }
    node.children().find_map(|child| located(child, id))
}

struct NoChanges;

impl ChangeHandler for NoChanges {
    fn node_added(&mut self, _: &NodeRef) {}
    fn node_updated(&mut self, _: &NodeRef, _: &NodeRef) {}
    fn focus_moved(&mut self, _: Option<&NodeRef>, _: Option<&NodeRef>) {}
    fn node_removed(&mut self, _: &NodeRef) {}
}
