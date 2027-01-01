// SPDX-FileCopyrightText: 2026 ManyUI-rs contributors
// SPDX-License-Identifier: MIT

//! Keys typed before the frame of the state keys act on is on screen (the
//! `waiting` module), in a single-line text entry, a list and a list with
//! OK: they wait for that frame and are given in order, one per presented
//! frame; a key that acts waits only behind edits and while it aims at
//! what the frame on screen shows; a modifier alone, a held key's repeats
//! and a press never stand in the way. Through the window's loop, with
//! the events the window sends.

use super::tests::{choice, document, frame, Memory};
use super::*;
use manyui_core::Choice;
use winit::keyboard::{Key as WinitKey, KeyCode, ModifiersState, NamedKey, PhysicalKey};

use crate::keys::{decode, decode_command, decode_text};

const NOWHERE: PhysicalKey = PhysicalKey::Code(KeyCode::Space);
const NONE: ModifiersState = ModifiersState::empty();
const CTRL: ModifiersState = ModifiersState::CONTROL;
const SHIFT: ModifiersState = ModifiersState::SHIFT;

/// A key pressed with `modifiers`, as the window decodes it on a PC.
fn pressed(key: &WinitKey, modifiers: ModifiersState) -> KeyEvent {
    let text = match key {
        WinitKey::Character(text) if modifiers.is_empty() || modifiers == SHIFT => {
            Some(text.as_str())
        }
        _ => None,
    };
    KeyEvent {
        key: decode(key, modifiers, Platform::Pc),
        command: decode_command(key, NOWHERE, modifiers, Platform::Pc),
        text: decode_text(text, modifiers, Platform::Pc),
        pressed: true,
        repeat: false,
        synthetic: false,
    }
}

fn named(key: NamedKey, modifiers: ModifiersState) -> KeyEvent {
    pressed(&WinitKey::Named(key), modifiers)
}

fn letter(text: &str, modifiers: ModifiersState) -> KeyEvent {
    pressed(&WinitKey::Character(text.into()), modifiers)
}

fn typed(text: &str) -> KeyEvent {
    letter(text, NONE)
}

fn plain(key: NamedKey) -> KeyEvent {
    named(key, NONE)
}

/// `event` let go, as the window sends it.
fn released(mut event: KeyEvent) -> KeyEvent {
    event.pressed = false;
    event
}

/// A surface showing `document`, its first frame presented.
fn shown(document: Document) -> (Surface, Memory) {
    let mut surface = super::tests::surface(document);
    let mut target = Memory::new(2);
    assert_eq!(frame(&mut surface, &mut target), Presented::Frame);
    (surface, target)
}

/// `Select` of `choice` on the screen `reply`.
fn chosen(choice: &str) -> Input {
    Input::Select(Select {
        screen_id: "reply".into(),
        choice_id: choice.into(),
    })
}

/// When an [`Editor`]'s choices are enabled.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Enabled {
    Always,
    Never,
    /// While the value is not empty, as a Send button.
    WithText,
}

/// An application with one text entry `body` on the screen `reply`,
/// marked OK, and `choices` under it: each edit applied with
/// `TextEdit::apply` and answered with the next revision at once;
/// anything else kept, and answered with nothing.
struct Editor {
    value: String,
    caret: u32,
    revision: u64,
    /// The entry is enabled.
    entry: bool,
    choices: Vec<&'static str>,
    enabled: Enabled,
    given: Vec<Input>,
}

impl Editor {
    fn new(choices: Vec<&'static str>) -> Self {
        Self {
            value: String::new(),
            caret: 0,
            revision: 1,
            entry: true,
            choices,
            enabled: Enabled::Always,
            given: Vec::new(),
        }
    }

    /// Holding `value`, the caret at its end.
    fn holding(mut self, value: &str) -> Self {
        self.value = value.into();
        self.caret = u32::try_from(value.chars().count()).unwrap();
        self
    }

    fn document(&self) -> Document {
        let body = Widget::TextEntry {
            id: "body".into(),
            label: "Subject".into(),
            value: self.value.clone(),
            caret: self.caret,
            max_length: 1024,
            enabled: self.entry,
            error: None,
        };
        let enabled = match self.enabled {
            Enabled::Always => true,
            Enabled::Never => false,
            Enabled::WithText => !self.value.is_empty(),
        };
        let mut children = vec![body];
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
            Input::Entry(intent) => {
                let applied = intent.edit.apply(&self.value, self.caret, 1024);
                self.value = applied.value;
                self.caret = applied.caret;
                self.show(surface);
            }
            Input::Ignored | Input::Redraw => {}
            other => self.given.push(other),
        }
    }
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
        window_turn(surface, target, app);
    }
    panic!("the window never settled");
}

/// One turn of the window's loop: a frame if the surface asks for one,
/// then one release, given to the application.
fn window_turn(surface: &mut Surface, target: &mut Memory, app: &mut Editor) {
    if !surface.needs_redraw() || frame(surface, target) != Presented::Frame {
        return;
    }
    let mut input = surface.release_held();
    if input == Input::Ignored {
        input = surface.run_queued();
    }
    app.input(surface, input);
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
        let event = typed(&character.to_string());
        for event in [event.clone(), released(event)] {
            let input = surface.key(event);
            assert!(
                !matches!(input, Input::Refused(_)),
                "{character:?}: {input:?}"
            );
            app.input(surface, input);
        }
        if per_turn > 0 && index % per_turn == per_turn - 1 {
            window_turn(surface, target, app);
        }
    }
}

#[test]
fn keys_typed_before_the_frame_of_the_answer_wait_for_it() {
    // The application answers each edit with a new revision at once, and
    // no frame is presented between the keys: no key is lost, as when the
    // window's frames are slow.
    let mut editor = Editor::new(Vec::new());
    let (mut surface, mut target) = shown(editor.document());
    let first = surface.key(typed("a"));
    assert!(matches!(first, Input::Entry(_)), "{first:?}");
    editor.input(&mut surface, first);
    for text in ["f", "t", "e", "r"] {
        // Refused by the gate, it waits rather than being lost.
        assert_eq!(surface.key(typed(text)), Input::Ignored);
    }
    // An input method's text too.
    assert_eq!(surface.commit("!"), Input::Ignored);
    assert!(surface.keys_wait());
    run_window(&mut surface, &mut target, &mut editor);
    assert_eq!(editor.value, "after!");
    assert!(editor.given.is_empty(), "{:?}", editor.given);
    assert!(!surface.keys_wait());
    assert!(!surface.needs_redraw());
    // Two keys to a frame, each between the host's answer to the one
    // before and its frame: the same.
    let mut editor = Editor::new(Vec::new());
    let (mut surface, mut target) = shown(editor.document());
    type_keys(&mut surface, &mut target, &mut editor, "after", 2);
    run_window(&mut surface, &mut target, &mut editor);
    assert_eq!(editor.value, "after");
}

#[test]
fn keys_between_two_frames_reach_the_entry_as_the_mail_client_types_them() {
    // The mail client's headless reproduction, in a single-line entry:
    // each character a press with its text and a release without, the
    // host answering each edit at once; a present after each character,
    // or none until the end. Then presents, each followed by a release.
    // "after" arrives whole both ways; it arrived as "a" and "aftr".
    for presents in [true, false] {
        let mut editor = Editor::new(Vec::new());
        let (mut surface, mut target) = shown(editor.document());
        for character in "after".chars() {
            for pressed in [true, false] {
                let input = surface.key(KeyEvent {
                    key: None,
                    command: None,
                    text: pressed.then(|| character.to_string()),
                    pressed,
                    repeat: false,
                    synthetic: false,
                });
                assert!(!matches!(input, Input::Refused(_)), "{input:?}");
                editor.input(&mut surface, input);
            }
            if presents {
                frame(&mut surface, &mut target);
            }
        }
        for _ in 0..8 {
            frame(&mut surface, &mut target);
            let held = surface.release_held();
            editor.input(&mut surface, held);
        }
        assert_eq!(
            editor.value, "after",
            "a present after each key: {presents}"
        );
        assert!(!surface.keys_wait());
    }
}

#[test]
fn an_enter_typed_before_the_frame_acts_on_it_in_an_entry_on_a_screen_marked_ok() {
    let send = chosen("send");
    // Enter after the frame of the answer to "x": what it gives.
    let mut editor = Editor::new(vec!["send", "drop"]);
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
    let (mut surface, mut target) = shown(editor.document());
    let input = surface.key(typed("x"));
    editor.input(&mut surface, input);
    assert_eq!(surface.key(plain(NamedKey::Enter)), Input::Ignored);
    run_window(&mut surface, &mut target, &mut editor);
    assert_eq!(editor.given, after_the_frame);
    assert_eq!(editor.value, "x");
    // Behind a Tab that waits too, the focus moves before the person saw
    // it: the Enter is dropped, never acting on a choice not shown.
    let mut editor = Editor::new(vec!["send", "drop"]);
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

#[test]
fn an_enter_before_the_frame_enabling_its_choice_is_dropped() {
    // MUI-052: the entry has the focus and its only choice is disabled; a
    // revision enables it, and Enter is typed before its frame. The frame
    // on screen shows no choice Enter could select: nothing is selected.
    let mut editor = Editor::new(vec!["erase"]);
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
    // Typed once a frame shows it enabled, Enter first puts the list's
    // cursor on it, as on any screen without one (KG-08d), then selects it.
    for given in [&[][..], &[chosen("erase")]] {
        let input = surface.key(plain(NamedKey::Enter));
        editor.input(&mut surface, input);
        run_window(&mut surface, &mut target, &mut editor);
        assert_eq!(editor.given, given);
    }
}

#[test]
fn an_enter_before_the_frame_of_the_edit_that_enables_send_is_dropped() {
    // "x" then Enter, typed before the frame of the answer to "x". Send
    // already enabled, it waits and sends on that frame; enabled by "x"
    // itself, it is dropped, the frame then shows Send, and the next press
    // sends.
    for (before, enabled) in [("hello", true), ("", false)] {
        let mut editor = Editor::new(vec!["send"]).holding(before);
        editor.enabled = Enabled::WithText;
        let (mut surface, mut target) = shown(editor.document());
        let input = surface.key(typed("x"));
        editor.input(&mut surface, input);
        let waits = surface.key(plain(NamedKey::Enter));
        run_window(&mut surface, &mut target, &mut editor);
        assert_eq!(editor.value, before.to_owned() + "x");
        if enabled {
            assert_eq!(waits, Input::Ignored);
            assert_eq!(editor.given, [chosen("send")]);
        } else {
            assert_eq!(waits, Input::Refused(GateError::NotOnScreen));
            assert!(editor.given.is_empty(), "{:?}", editor.given);
            // No cursor yet: the first press puts it on Send, the next
            // one sends (KG-08d).
            for given in [&[][..], &[chosen("send")]] {
                let input = surface.key(plain(NamedKey::Enter));
                editor.input(&mut surface, input);
                run_window(&mut surface, &mut target, &mut editor);
                assert_eq!(editor.given, given);
            }
        }
    }
}

#[test]
fn what_waits_is_dropped_when_the_host_takes_the_entry_away() {
    // Typed for the entry, behind the answer to "a": a revision that
    // disables the entry meanwhile drops it all, the Enter with it. The
    // interrupt keys never wait, and a press does nothing meanwhile.
    let mut editor = Editor::new(vec!["erase", "keep"]);
    let (mut surface, mut target) = shown(editor.document());
    let input = surface.key(typed("a"));
    editor.input(&mut surface, input);
    for text in ["b", "c"] {
        assert_eq!(surface.key(typed(text)), Input::Ignored);
    }
    assert_eq!(surface.key(plain(NamedKey::Enter)), Input::Ignored);
    assert!(surface.keys_wait());
    assert_eq!(surface.key(letter("q", CTRL)), Input::Interrupt);
    surface.pointer_moved(10.0, 10.0);
    assert_eq!(surface.button(true, 0), Input::Ignored);
    assert_eq!(surface.button(false, 10), Input::Ignored);
    editor.entry = false;
    editor.show(&mut surface);
    run_window(&mut surface, &mut target, &mut editor);
    assert!(editor.given.is_empty(), "{:?}", editor.given);
    assert_eq!(editor.value, "a", "nothing after the answer to \"a\"");
    assert!(!surface.keys_wait());
    assert!(!surface.needs_redraw());
    // What is typed now acts at once.
    assert_ne!(surface.key(plain(NamedKey::ArrowDown)), Input::Ignored);
}

#[test]
fn an_insert_of_assistive_technology_before_the_frame_waits_for_it() {
    // Into the focused entry, given before the frame of the answer to the
    // key before: it waits, as typed text does, in its turn; any other
    // action meanwhile does nothing.
    let mut editor = Editor::new(vec!["send"]);
    let (mut surface, mut target) = shown(editor.document());
    let input = surface.key(typed("a"));
    editor.input(&mut surface, input);
    let insert = AccessAction::Insert("b".into());
    assert_eq!(surface.access_action("widget:body", insert), Input::Ignored);
    assert_eq!(surface.key(typed("c")), Input::Ignored);
    let click = AccessAction::Click;
    assert_eq!(surface.access_action("choice:send", click), Input::Ignored);
    run_window(&mut surface, &mut target, &mut editor);
    assert_eq!(editor.value, "abc");
    assert!(editor.given.is_empty(), "{:?}", editor.given);
    assert!(!surface.keys_wait());
}

/// A list of `count` choices, revised after every key the host is given:
/// each move of the person's is answered with a new revision.
fn long_list(count: usize, revision: u64) -> Document {
    let choices = (0..count)
        .map(|index| choice(&format!("c{index}")))
        .collect();
    document("s", choices).with_revision(revision)
}

#[test]
fn a_held_key_never_runs_ahead_of_the_frames() {
    // Two auto-repeats to a frame, each step answered with a revision at
    // once: a held Down in a list or Backspace in an entry gives one step
    // per frame, and once released, at most one more.
    const FRAMES: u64 = 30;
    // Backspace in the entry: each step is an edit, answered.
    let mut editor = Editor::new(Vec::new()).holding(&"x".repeat(200));
    let (mut surface, mut target) = shown(editor.document());
    let start = editor.revision;
    let mut event = plain(NamedKey::Backspace);
    let input = surface.key(event.clone());
    editor.input(&mut surface, input);
    event.repeat = true;
    for _ in 0..FRAMES {
        for _ in 0..2 {
            let input = surface.key(event.clone());
            assert!(!matches!(input, Input::Refused(_)), "{input:?}");
            editor.input(&mut surface, input);
        }
        window_turn(&mut surface, &mut target, &mut editor);
    }
    let held_for = editor.revision - start;
    assert!(held_for > FRAMES / 2, "Backspace: {held_for} steps");
    assert!(held_for <= FRAMES + 2, "Backspace: {held_for} steps");
    assert_eq!(surface.key(released(event)), Input::Ignored);
    let at_key_up = editor.revision;
    run_window(&mut surface, &mut target, &mut editor);
    let after = editor.revision - at_key_up;
    assert!(after <= 1, "Backspace: {after} steps after the key went up");
    assert!(!surface.keys_wait());
    // Down in a list whose host answers every move with a revision.
    let mut revision = 1;
    let (mut surface, mut target) = shown(long_list(100, revision));
    let index =
        |surface: &Surface| -> usize { surface.focused_choice().unwrap()[1..].parse().unwrap() };
    let mut answer = |surface: &mut Surface, input: Input| {
        if input == Input::Redraw {
            revision += 1;
            surface.show(long_list(100, revision)).unwrap();
        }
    };
    let mut event = plain(NamedKey::ArrowDown);
    let input = surface.key(event.clone());
    answer(&mut surface, input);
    event.repeat = true;
    for _ in 0..FRAMES {
        for _ in 0..2 {
            let input = surface.key(event.clone());
            assert!(!matches!(input, Input::Refused(_)), "{input:?}");
            answer(&mut surface, input);
        }
        if frame(&mut surface, &mut target) == Presented::Frame {
            let input = surface.release_held();
            answer(&mut surface, input);
        }
    }
    let held_for = index(&surface) as u64;
    assert!(held_for > FRAMES / 2, "Down: {held_for} steps");
    assert!(held_for <= FRAMES + 2, "Down: {held_for} steps");
    assert_eq!(surface.key(released(event)), Input::Ignored);
    let at_key_up = index(&surface);
    for _ in 0..10 {
        if !surface.needs_redraw() || frame(&mut surface, &mut target) != Presented::Frame {
            break;
        }
        let input = surface.release_held();
        answer(&mut surface, input);
    }
    let after = index(&surface) - at_key_up;
    assert!(after <= 1, "Down: {after} steps after the key went up");
    assert!(!surface.keys_wait());
}

#[test]
fn modifiers_alone_never_stand_before_a_key_that_acts() {
    // The events the window sends, modifiers down and up included, typed
    // after "x" and "y", before the frame of the answer to "x", so behind
    // "y", which waits; Send enabled: Control, Shift or AltGr alone means
    // nothing, and never stops the Enter after it from waiting.
    let control = named(NamedKey::Control, CTRL);
    let shift = named(NamedKey::Shift, SHIFT);
    let altgr = named(NamedKey::AltGraph, NONE);
    let enter = plain(NamedKey::Enter);
    let capital = vec![
        shift.clone(),
        letter("X", SHIFT),
        released(named(NamedKey::Shift, NONE)),
    ];
    let euro = vec![altgr.clone(), letter("\u{20ac}", NONE), released(altgr)];
    let cases: Vec<(Vec<KeyEvent>, &str)> = vec![
        (vec![enter.clone()], "xy"),
        (
            vec![control.clone(), released(control.clone()), enter.clone()],
            "xy",
        ),
        (
            [capital.clone(), vec![control.clone(), enter.clone()]].concat(),
            "xyX",
        ),
        ([capital, vec![enter.clone()]].concat(), "xyX"),
        ([euro, vec![enter.clone()]].concat(), "xy\u{20ac}"),
    ];
    for (events, typed_in) in cases {
        let mut editor = Editor::new(vec!["send"]);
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
        assert_eq!(editor.value, typed_in);
        assert_eq!(editor.given, [chosen("send")], "{typed_in}");
        assert!(!surface.keys_wait());
    }
    // A held Enter's auto-repeat does not wait either: one select.
    let mut editor = Editor::new(vec!["send"]);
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
    let body = Widget::TextEntry {
        id: "body".into(),
        label: "Subject".into(),
        value: String::new(),
        caret: 0,
        max_length: 1024,
        enabled: true,
        error: None,
    };
    let mut children = vec![body];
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
