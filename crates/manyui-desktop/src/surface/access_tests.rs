// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! Assistive technology on the surface headless: the tree given is the
//! presented frame's, and its actions go through the gate as keys and
//! clicks do.

use super::collection_tests::{action, shown, tree, treemap};
use super::tests::{choice, choices, document, frame, key, select, surface, Memory};
use super::*;
use manyui_core::ItemAction;

fn focus_key(surface: &Surface) -> Option<&str> {
    surface
        .accessibility()
        .and_then(AccessTree::focus)
        .map(|node| node.key.as_str())
}

#[test]
fn the_tree_given_is_the_presented_frames_never_one_only_drawn() {
    let mut surface = surface(choices());
    let mut target = Memory::new(2);
    surface.draw(&Labels::english()).unwrap();
    // Drawn, not presented: nothing to read yet.
    assert!(surface.accessibility().is_none());
    surface.present(&mut target).unwrap();
    let tree = surface.accessibility().unwrap();
    assert_eq!(tree.screen(), "s");
    assert!(tree.get("choice:a").is_some());
    assert_eq!(focus_key(&surface), Some("choice:a"));
    // Another screen drawn and not presented: the old tree stays.
    surface.show(document("t", vec![choice("x")])).unwrap();
    surface.draw(&Labels::english()).unwrap();
    assert_eq!(surface.accessibility().unwrap().screen(), "s");
    // An action on a node only drawn finds nothing.
    assert_eq!(
        surface.access_action("choice:x", AccessAction::Click),
        Input::Ignored
    );
    surface.present(&mut target).unwrap();
    assert_eq!(surface.accessibility().unwrap().screen(), "t");
    assert!(surface.accessibility().unwrap().get("choice:a").is_none());
}

#[test]
fn the_background_and_a_failed_present_give_no_tree() {
    let mut surface = surface(choices());
    let mut target = Memory::new(2);
    frame(&mut surface, &mut target);
    assert!(surface.accessibility().is_some());
    // Too small: refused, the background shown, nothing to read.
    surface.resize(60, 40, 1.0);
    assert!(surface.draw(&Labels::english()).is_err());
    assert_eq!(surface.present(&mut target), Ok(Presented::Background));
    assert!(surface.accessibility().is_none());
    surface.resize(800, 600, 1.0);
    frame(&mut surface, &mut target);
    assert!(surface.accessibility().is_some());
    surface.draw(&Labels::english()).unwrap();
    target.fail = true;
    assert_eq!(surface.present(&mut target), Err(PresentError::Platform));
    assert!(surface.accessibility().is_none());
}

#[test]
fn focus_follows_the_controller_once_presented() {
    let mut surface = surface(choices());
    let mut target = Memory::new(2);
    frame(&mut surface, &mut target);
    assert_eq!(
        surface.access_action("choice:c", AccessAction::Focus),
        Input::Redraw
    );
    assert_eq!(surface.focused_choice(), Some("c"));
    // The tree given still shows the frame on screen.
    assert_eq!(focus_key(&surface), Some("choice:a"));
    frame(&mut surface, &mut target);
    assert_eq!(focus_key(&surface), Some("choice:c"));
    // Keys move it too.
    surface.key(key(Key::Up));
    frame(&mut surface, &mut target);
    assert_eq!(focus_key(&surface), Some("choice:b"));
}

#[test]
fn a_click_presses_a_focused_choice_and_waits_for_the_frame_otherwise() {
    let mut surface = surface(choices());
    let mut target = Memory::new(2);
    frame(&mut surface, &mut target);
    assert_eq!(
        surface.access_action("choice:a", AccessAction::Click),
        select("a")
    );
    // Not focused: focused first; pressed once a frame shows it focused.
    assert_eq!(
        surface.access_action("choice:b", AccessAction::Click),
        Input::Redraw
    );
    assert_eq!(surface.run_queued(), Input::Ignored, "not presented yet");
    assert_eq!(
        surface.access_action("choice:b", AccessAction::Click),
        Input::Redraw
    );
    frame(&mut surface, &mut target);
    assert_eq!(surface.run_queued(), select("b"));
    assert_eq!(surface.run_queued(), Input::Ignored, "once only");
}

#[test]
fn a_key_a_click_or_another_screen_drops_a_waiting_action() {
    let mut surface = surface(choices());
    let mut target = Memory::new(2);
    frame(&mut surface, &mut target);
    surface.access_action("choice:c", AccessAction::Click);
    surface.key(key(Key::Up));
    frame(&mut surface, &mut target);
    assert_eq!(surface.run_queued(), Input::Ignored);
    surface.access_action("choice:c", AccessAction::Click);
    surface.show(document("t", vec![choice("c")])).unwrap();
    frame(&mut surface, &mut target);
    assert_eq!(surface.run_queued(), Input::Ignored);
    surface.access_action("choice:c", AccessAction::Click);
    surface.invalidate();
    frame(&mut surface, &mut target);
    assert_eq!(surface.run_queued(), Input::Ignored);
}

#[test]
fn back_and_ok_are_buttons_pressed_through_the_gate() {
    let mut surface = surface(choices().with_ok().with_back());
    let mut target = Memory::new(2);
    frame(&mut surface, &mut target);
    assert_eq!(
        surface.access_action("manyui.back", AccessAction::Click),
        Input::Redraw
    );
    frame(&mut surface, &mut target);
    assert_eq!(surface.run_queued(), Input::Cancel);
}

#[test]
fn tree_rows_activate_expand_and_collapse_as_keys_and_clicks_do() {
    let (mut surface, mut target) = shown(tree());
    // The focused row: Enter's activation.
    assert_eq!(
        action(&surface.access_action("item:tree//home", AccessAction::Click)),
        Some(&ItemAction::Activate("/home".into()))
    );
    // One action per frame presented, as with keys.
    assert!(matches!(
        surface.access_action("item:tree//home", AccessAction::Collapse),
        Input::Refused(_)
    ));
    frame(&mut surface, &mut target);
    // Expanded already: nothing. Collapse: through the expander.
    assert_eq!(
        surface.access_action("item:tree//home", AccessAction::Expand),
        Input::Ignored
    );
    assert_eq!(
        action(&surface.access_action("item:tree//home", AccessAction::Collapse)),
        Some(&ItemAction::Toggle("/home".into()))
    );
    // Another row: focused first, then toggled once presented focused.
    assert_eq!(
        action(&surface.access_action("item:tree//home/docs", AccessAction::Expand)),
        Some(&ItemAction::Select("/home/docs".into()))
    );
    frame(&mut surface, &mut target);
    assert_eq!(
        action(&surface.run_queued()),
        Some(&ItemAction::Toggle("/home/docs".into()))
    );
    // A row without children has nothing to expand.
    assert_eq!(
        surface.access_action("item:tree//home/notes.txt", AccessAction::Expand),
        Input::Ignored
    );
}

#[test]
fn the_selected_tile_activates_when_clicked() {
    let (mut surface, _) = shown(treemap());
    let tile = focus_key(&surface).unwrap().to_owned();
    assert_eq!(tile, "item:tiles//home");
    assert!(matches!(
        action(&surface.access_action(&tile, AccessAction::Click)),
        Some(ItemAction::Activate(_))
    ));
}

#[test]
fn nodes_without_an_action_and_unknown_keys_change_nothing() {
    let mut surface = surface(choices());
    let mut target = Memory::new(2);
    frame(&mut surface, &mut target);
    for key in ["window", "title", "nothing"] {
        for act in [
            AccessAction::Focus,
            AccessAction::Click,
            AccessAction::Expand,
        ] {
            assert_eq!(surface.access_action(key, act), Input::Ignored);
        }
    }
    assert_eq!(surface.focused_choice(), Some("a"));
}

fn lamp(id: &str) -> Widget {
    Widget::Instrument {
        id: id.into(),
        kind: manyui_core::InstrumentKind::Led,
        name: "Pump".into(),
        text: "Running".into(),
        display: None,
        ranges: Vec::new(),
        traits: vec![("value".into(), manyui_core::TraitValue::Bool(true))],
    }
}

#[test]
fn instruments_are_published_with_the_presented_frames_tree_only() {
    let mut surface = surface(document("s", vec![lamp("a"), choice("x")]));
    let mut target = Memory::new(2);
    surface.draw(&Labels::english()).unwrap();
    // Drawn, not presented: nothing yet.
    assert!(surface.instruments().is_none());
    surface.present(&mut target).unwrap();
    let instruments = surface.instruments().unwrap();
    assert_eq!(instruments.len(), 1);
    assert_eq!(instruments.is_fallback("widget:a"), Some(false));
    assert_eq!(instruments.is_fallback("choice:x"), None);
    // Another screen drawn and not presented: the old instruments stay,
    // as the old tree does.
    surface
        .show(document("t", vec![lamp("b"), choice("x")]))
        .unwrap();
    surface.draw(&Labels::english()).unwrap();
    assert_eq!(
        surface.instruments().unwrap().is_fallback("widget:a"),
        Some(false)
    );
    assert_eq!(surface.instruments().unwrap().is_fallback("widget:b"), None);
    surface.present(&mut target).unwrap();
    assert_eq!(
        surface.instruments().unwrap().is_fallback("widget:b"),
        Some(false)
    );
    assert_eq!(surface.instruments().unwrap().is_fallback("widget:a"), None);
    // The background: dropped with the tree.
    surface.resize(60, 40, 1.0);
    assert!(surface.draw(&Labels::english()).is_err());
    assert_eq!(surface.present(&mut target), Ok(Presented::Background));
    assert!(surface.instruments().is_none());
    assert!(surface.accessibility().is_none());
}
