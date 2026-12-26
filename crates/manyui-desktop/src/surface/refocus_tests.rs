// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! A change of keyboard focus closes keys until a frame is presented
//! (MUI-022). A compositor also enters the window again for a new keyboard
//! or keymap (sway does for each virtual keyboard), so the edits of the
//! focused text entry typed meanwhile are held and given after that frame,
//! on the same screen, revision and entry only; any other key is refused
//! and drops them, and nothing is held while a masked field is on screen
//! (MUI-047).

use super::entry_tests::{edit, entry, form, insert, masked, shown, typed, Holding};
use super::tests::{choice, document, frame, key, Memory};
use super::*;
use manyui_core::CaretMove;

/// A key that means nothing on a screen, such as Shift alone.
fn modifier() -> KeyEvent {
    KeyEvent {
        key: None,
        text: None,
        pressed: true,
        repeat: false,
        synthetic: false,
    }
}

/// The form on screen, then a change of focus and a letter typed: one
/// edit held.
fn holding() -> (Surface, Memory) {
    let (mut surface, target) = shown(form(1, "ab"));
    surface.focus_changed();
    assert_eq!(surface.key(typed("c")), Input::Ignored);
    assert_eq!(surface.held_edits(), 1);
    (surface, target)
}

#[test]
fn a_focus_change_asks_for_a_redraw() {
    let (mut surface, mut target) = shown(form(1, "ab"));
    assert!(!surface.needs_redraw());
    assert!(surface.can_act());
    surface.focus_changed();
    // Closed, and a frame is asked for: keys never wait for something
    // else to draw.
    assert!(surface.needs_redraw());
    assert!(!surface.can_act());
    assert_eq!(frame(&mut surface, &mut target), Presented::Frame);
    assert!(surface.can_act());
    // Nothing was typed: nothing is held, and keys act at once.
    assert_eq!(surface.release_held(), Input::Ignored);
    assert_eq!(surface.key(typed("c")), edit("host", 1, insert("c")));
}

#[test]
fn text_typed_after_a_focus_change_is_applied_after_the_frame() {
    let (mut surface, mut target) = shown(form(1, "ab"));
    surface.set_clipboard(Some(Box::new(Holding::new("xy"))));
    surface.focus_changed();
    // A letter, an input method's text, a paste and End: held, not
    // refused.
    assert_eq!(surface.key(typed("c")), Input::Ignored);
    assert_eq!(surface.commit("日本"), Input::Ignored);
    assert_eq!(surface.key(key(Key::Paste)), Input::Ignored);
    assert_eq!(surface.key(key(Key::End)), Input::Ignored);
    // A release, a synthetic key and Shift alone change nothing.
    let mut released = typed("x");
    released.pressed = false;
    let mut synthetic = typed("y");
    synthetic.synthetic = true;
    for event in [released, synthetic, modifier()] {
        assert_eq!(surface.key(event), Input::Ignored);
    }
    assert_eq!(surface.held_edits(), 4);
    // Counted, never shown.
    let said = format!("{surface:?}");
    assert!(said.contains("held_edits: 4"), "{said}");
    assert!(!said.contains('日'), "{said}");
    // Nothing before the frame.
    assert_eq!(surface.release_held(), Input::Ignored);
    assert_eq!(frame(&mut surface, &mut target), Presented::Frame);
    // One per frame, in key order, each on the revision then on screen.
    assert_eq!(surface.release_held(), edit("host", 1, insert("c")));
    // The next waits for the host's answer to this one.
    assert_eq!(surface.release_held(), Input::Ignored);
    assert_eq!(surface.held_edits(), 3);
    surface.show(form(2, "abc")).unwrap();
    assert_eq!(surface.release_held(), Input::Ignored, "not presented");
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), edit("host", 2, insert("日本")));
    surface.show(form(3, "abc日本")).unwrap();
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), edit("host", 3, insert("xy")));
    surface.show(form(4, "abc日本xy")).unwrap();
    frame(&mut surface, &mut target);
    let end = TextEdit::Caret(CaretMove::End);
    assert_eq!(surface.release_held(), edit("host", 4, end));
    assert_eq!(surface.held_edits(), 0);
    surface.show(form(5, "abc日本xy")).unwrap();
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), Input::Ignored);
}

#[test]
fn text_typed_across_a_leave_and_an_enter_is_held_in_key_order() {
    // As sway does for each new virtual keyboard: the window is left, then
    // entered again, before the first key.
    let (mut surface, mut target) = shown(form(1, "ab"));
    surface.focus_changed();
    surface.focus_changed();
    assert_eq!(surface.key(typed("c")), Input::Ignored);
    // Another keymap before the frame: the same hold.
    surface.focus_changed();
    assert_eq!(surface.key(key(Key::Back)), Input::Ignored);
    assert_eq!(surface.held_edits(), 2);
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), edit("host", 1, insert("c")));
    surface.show(form(2, "abc")).unwrap();
    frame(&mut surface, &mut target);
    let back = TextEdit::Backspace;
    assert_eq!(surface.release_held(), edit("host", 2, back));
}

#[test]
fn an_action_key_after_a_focus_change_is_refused_and_drops_the_edits_held() {
    let refused = Input::Refused(GateError::NotOnScreen);
    for pressed in [
        Key::Activate,
        Key::NextZone,
        Key::PreviousZone,
        Key::Up,
        Key::Down,
        Key::PageDown,
    ] {
        let (mut surface, mut target) = holding();
        assert_eq!(surface.key(key(pressed)), refused, "{pressed:?}");
        // Dropped, never applied around it, and what is typed after it is
        // refused, as before.
        assert_eq!(surface.held_edits(), 0);
        assert_eq!(surface.key(typed("d")), refused);
        frame(&mut surface, &mut target);
        // Nothing acts after the frame: neither the key nor the text.
        assert_eq!(surface.release_held(), Input::Ignored);
        assert_eq!(surface.run_queued(), Input::Ignored);
        assert_eq!(surface.focused_entry(), Some("host"));
    }
}

#[test]
fn escape_and_interrupt_drop_the_edits_held() {
    let exits = [
        (Key::Cancel, Input::Cancel),
        (Key::Interrupt, Input::Interrupt),
    ];
    for (pressed, expected) in exits {
        let (mut surface, mut target) = holding();
        assert_eq!(surface.key(key(pressed)), expected);
        assert_eq!(surface.held_edits(), 0);
        frame(&mut surface, &mut target);
        assert_eq!(surface.release_held(), Input::Ignored);
    }
}

#[test]
fn a_click_the_wheel_or_assistive_technology_drops_the_edits_held() {
    let (mut surface, _) = holding();
    let _ = surface.button(true, 0);
    assert_eq!(surface.held_edits(), 0);
    let (mut surface, _) = holding();
    let _ = surface.wheel_steps(1.0);
    assert_eq!(surface.held_edits(), 0);
    let (mut surface, _) = holding();
    let _ = surface.access_action("widget:host", AccessAction::SetCaret(0));
    assert_eq!(surface.held_edits(), 0);
}

#[test]
fn a_key_typed_before_the_edits_held_are_released_drops_them() {
    let (mut surface, mut target) = holding();
    assert_eq!(surface.key(typed("d")), Input::Ignored);
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), edit("host", 1, insert("c")));
    // The person types on before the host's answer: "d" is never applied
    // after "e".
    assert_eq!(surface.key(typed("e")), edit("host", 1, insert("e")));
    assert_eq!(surface.held_edits(), 0);
    surface.show(form(2, "abce")).unwrap();
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), Input::Ignored);
}

#[test]
fn a_new_document_before_the_frame_drops_the_edits_held() {
    let (mut surface, mut target) = holding();
    // A revision the person has not seen: what was typed is not applied
    // to it.
    surface.show(form(2, "ab")).unwrap();
    assert_eq!(surface.held_edits(), 0);
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), Input::Ignored);
    // Another screen with an entry of the same ID: nothing typed on the
    // first reaches it.
    surface.focus_changed();
    assert_eq!(surface.key(typed("d")), Input::Ignored);
    let other = document("other", vec![entry("host", "")]).with_revision(1);
    surface.show(other).unwrap();
    assert_eq!(surface.held_edits(), 0);
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), Input::Ignored);
}

#[test]
fn nothing_is_held_while_keys_are_closed_for_a_revision_not_presented() {
    // Keys already closed for a revision not on screen yet: MUI-022 as
    // before, nothing is held across it.
    let (mut surface, mut target) = shown(form(1, "ab"));
    surface.show(form(2, "abc")).unwrap();
    surface.focus_changed();
    let refused = Input::Refused(GateError::NotOnScreen);
    assert_eq!(surface.key(typed("d")), refused);
    assert_eq!(surface.held_edits(), 0);
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), Input::Ignored);
}

#[test]
fn nothing_is_held_while_a_masked_field_is_on_screen() {
    let refused = Input::Refused(GateError::NotOnScreen);
    // Beside a text entry: a key typed may be part of a secret, so it is
    // refused, as before, and never kept.
    let children = vec![masked("pass", 0), entry("host", "")];
    let doc = document("form", children).with_revision(1).with_ok();
    let (mut surface, mut target) = shown(doc);
    assert_eq!(surface.focused_entry(), Some("host"));
    surface.set_clipboard(Some(Box::new(Holding::new("жж"))));
    surface.focus_changed();
    assert_eq!(surface.key(typed("k")), refused);
    assert_eq!(surface.commit("жж"), refused);
    assert_eq!(surface.key(key(Key::Paste)), refused);
    assert_eq!(surface.held_edits(), 0);
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), Input::Ignored);
    // Alone: no entry has the focus, no key is an edit, none is held.
    let children = vec![masked("pass", 3), choice("ok")];
    let (mut alone, mut target) = shown(document("secret", children).with_revision(1));
    alone.focus_changed();
    for text in ["ж", "1", "k"] {
        assert!(!matches!(alone.key(typed(text)), Input::Entry(_)), "{text:?}");
    }
    assert_eq!(alone.held_edits(), 0);
    frame(&mut alone, &mut target);
    assert_eq!(alone.release_held(), Input::Ignored);
    // A masked field in the host's answer drops what is still held.
    let (mut surface, mut target) = holding();
    assert_eq!(surface.key(typed("d")), Input::Ignored);
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), edit("host", 1, insert("c")));
    let children = vec![masked("pass", 0), entry("host", "abc")];
    let answer = document("form", children).with_revision(2).with_ok();
    surface.show(answer).unwrap();
    assert_eq!(surface.held_edits(), 0);
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), Input::Ignored);
}

#[test]
fn at_most_max_held_edits_are_held_and_none_after_a_gap() {
    let (mut surface, mut target) = shown(form(1, ""));
    surface.focus_changed();
    for _ in 0..MAX_HELD_EDITS {
        assert_eq!(surface.key(typed("a")), Input::Ignored);
    }
    let refused = Input::Refused(GateError::NotOnScreen);
    assert_eq!(surface.key(typed("b")), refused);
    // Every edit after it is refused too: none is applied after the gap.
    assert_eq!(surface.key(key(Key::Back)), refused);
    assert_eq!(surface.commit("c"), refused);
    assert_eq!(surface.held_edits(), MAX_HELD_EDITS);
    // Given one per frame, each answered by the host.
    let mut revision = 1;
    for _ in 0..MAX_HELD_EDITS {
        frame(&mut surface, &mut target);
        assert_eq!(surface.release_held(), edit("host", revision, insert("a")));
        revision += 1;
        surface.show(form(revision, "")).unwrap();
    }
    assert_eq!(surface.held_edits(), 0);
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), Input::Ignored);
}
