// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! The surface headless: a memory swap chain stands in for the window.

use super::*;
use manyui_core::Choice;
use manyui_raster::Scheme as Colours;

/// A swap chain of `buffers.len()` buffers in memory, with ages as a
/// compositor reports them.
pub(super) struct Memory {
    buffers: Vec<(Vec<u32>, Option<u64>)>,
    size: (u32, u32),
    next: usize,
    frame: u64,
    pub(super) fail: bool,
    /// What the compositor shows: the last buffer presented.
    screen: Vec<u32>,
    /// Damage of each present.
    damage: Vec<Vec<PixelRect>>,
}

impl Memory {
    pub(super) fn new(buffers: usize) -> Self {
        Self {
            buffers: vec![(Vec::new(), None); buffers],
            size: (0, 0),
            next: 0,
            frame: 0,
            fail: false,
            screen: Vec::new(),
            damage: Vec::new(),
        }
    }
}

impl PresentTarget for Memory {
    fn present(
        &mut self,
        width: u32,
        height: u32,
        fill: &mut dyn FnMut(u8, &mut [u32]) -> Vec<PixelRect>,
    ) -> Result<(), PlatformError> {
        if self.fail {
            return Err(PlatformError);
        }
        if self.size != (width, height) {
            self.size = (width, height);
            for buffer in &mut self.buffers {
                // New buffers: contents unknown, filled with garbage.
                *buffer = (vec![0xdead_beef; (width * height) as usize], None);
            }
        }
        let frame = self.frame;
        let (pixels, presented) = &mut self.buffers[self.next];
        let age = presented.map_or(0, |at| (frame - at).min(255) as u8);
        let rects = fill(age, pixels);
        *presented = Some(frame);
        self.screen = pixels.clone();
        self.damage.push(rects);
        self.frame += 1;
        self.next = (self.next + 1) % self.buffers.len();
        Ok(())
    }
}

pub(super) fn choice(id: &str) -> Widget {
    Widget::Choice(Choice {
        id: id.into(),
        label: format!("Choice {id}"),
        enabled: true,
    })
}

pub(super) fn document(screen: &str, children: Vec<Widget>) -> Document {
    Document::new(
        screen.into(),
        "Title".into(),
        Widget::Group {
            id: "root".into(),
            label: String::new(),
            children,
        },
    )
    .unwrap()
}

pub(super) fn choices() -> Document {
    document("s", vec![choice("a"), choice("b"), choice("c")])
}

pub(super) fn surface(doc: Document) -> Surface {
    let mut surface = Surface::new(Theme::default(), crate::MissingGlyphs::Replace).unwrap();
    surface.resize(800, 600, 1.0);
    surface.show(doc).unwrap();
    surface
}

pub(super) fn frame(surface: &mut Surface, target: &mut Memory) -> Presented {
    surface.draw(&Labels::english()).unwrap();
    surface.present(target).unwrap()
}

pub(super) fn key(key: Key) -> KeyEvent {
    KeyEvent {
        key: Some(key),
        command: None,
        text: None,
        pressed: true,
        repeat: false,
        synthetic: false,
    }
}

pub(super) fn select(choice: &str) -> Input {
    Input::Select(Select {
        screen_id: "s".into(),
        choice_id: choice.into(),
    })
}

#[test]
fn keys_act_only_once_the_frame_is_presented() {
    let mut surface = surface(choices());
    let mut target = Memory::new(2);
    assert!(surface.needs_redraw());
    surface.draw(&Labels::english()).unwrap();
    assert!(!surface.needs_redraw());
    // Drawn, not presented: nothing acts, and the key waits for the frame.
    assert_eq!(surface.key(key(Key::Down)), Input::Ignored);
    assert_eq!(surface.focused_choice(), Some("a"));
    assert_eq!(surface.present(&mut target), Ok(Presented::Frame));
    assert!(surface.can_act());
    // Presented: the key that waited acts on that frame.
    assert_eq!(surface.release_held(), Input::Redraw);
    assert!(surface.needs_redraw());
    // The focus moved and is not drawn yet: Enter is refused.
    assert_eq!(
        surface.key(key(Key::Activate)),
        Input::Refused(GateError::UnseenFocus)
    );
    // Drawn with the new focus, not presented: still refused.
    surface.draw(&Labels::english()).unwrap();
    assert_eq!(
        surface.key(key(Key::Activate)),
        Input::Refused(GateError::UnseenFocus)
    );
    surface.present(&mut target).unwrap();
    assert_eq!(surface.key(key(Key::Activate)), select("b"));
    assert_eq!(surface.focused_choice(), Some("b"));
}

#[test]
fn a_failed_present_acknowledges_nothing() {
    let mut surface = surface(choices());
    let mut target = Memory::new(2);
    frame(&mut surface, &mut target);
    assert_eq!(surface.key(key(Key::Down)), Input::Redraw);
    surface.draw(&Labels::english()).unwrap();
    target.fail = true;
    assert_eq!(surface.present(&mut target), Err(PresentError::Platform));
    assert!(surface.needs_redraw());
    assert!(surface.shown_targets().is_none());
    assert_eq!(
        surface.key(key(Key::Activate)),
        Input::Refused(GateError::NotOnScreen)
    );
    target.fail = false;
    assert_eq!(surface.present(&mut target), Ok(Presented::Again));
    assert!(!surface.can_act());
    assert_eq!(frame(&mut surface, &mut target), Presented::Frame);
    assert_eq!(surface.key(key(Key::Activate)), select("b"));
}

#[test]
fn exits_pass_before_any_frame_and_application_keys_are_returned() {
    let mut surface = surface(choices());
    assert_eq!(surface.key(key(Key::Cancel)), Input::Cancel);
    assert_eq!(surface.key(key(Key::Interrupt)), Input::Interrupt);
    assert_eq!(
        surface.key(key(Key::Letter('t'))),
        Input::Key(Key::Letter('t'))
    );
    assert_eq!(surface.key(key(Key::Back)), Input::Key(Key::Back));
    let mut empty = Surface::new(Theme::default(), crate::MissingGlyphs::Replace).unwrap();
    assert_eq!(empty.key(key(Key::Cancel)), Input::Cancel);
    assert_eq!(empty.key(key(Key::Down)), Input::Ignored);
    assert_eq!(empty.draw(&Labels::english()), Err(DrawError::NoDocument));
}

#[test]
fn a_held_enter_and_composition_never_act() {
    let mut surface = surface(choices());
    let mut target = Memory::new(2);
    frame(&mut surface, &mut target);
    let mut held = key(Key::Activate);
    held.repeat = true;
    assert_eq!(surface.key(held), Input::Ignored);
    surface.set_composing(true);
    assert_eq!(surface.key(key(Key::Activate)), Input::Ignored);
    surface.set_composing(false);
    assert_eq!(surface.key(key(Key::Activate)), select("a"));
}

#[test]
fn a_slot_is_refused_and_the_screen_kept() {
    let mut surface = surface(choices());
    let private = document("p", vec![Widget::Slot { id: "key".into() }]);
    assert_eq!(surface.show(private.clone()), Err(ShowError::OnScreenOnly));
    assert_eq!(
        surface.show_focused(private, None),
        Err(ShowError::OnScreenOnly)
    );
    assert_eq!(surface.document().map(Document::screen_id), Some("s"));
}

#[test]
fn a_host_focus_must_be_an_enabled_choice() {
    let mut surface = Surface::new(Theme::default(), crate::MissingGlyphs::Replace).unwrap();
    surface.resize(800, 600, 1.0);
    assert_eq!(
        surface.show_focused(choices(), Some("z")),
        Err(ShowError::UnknownChoice)
    );
    surface.show_focused(choices(), Some("c")).unwrap();
    assert_eq!(surface.focused_choice(), Some("c"));
    assert_eq!(
        surface.show_focused(choices(), Some("z")),
        Err(ShowError::UnknownChoice)
    );
    assert!(matches!(
        surface.draw(&Labels::english()),
        Err(DrawError::Refused(manyui_raster::DrawError::FocusRefused))
    ));
}

#[test]
fn every_presented_buffer_holds_the_canvas() {
    for buffers in [1, 2, 3, 4] {
        let mut surface = surface(choices());
        let mut target = Memory::new(buffers);
        for step in 0..12 {
            frame(&mut surface, &mut target);
            assert_eq!(
                Some(target.screen.as_slice()),
                surface.pixels(),
                "{buffers} buffers, frame {step}"
            );
            let next = if step % 4 < 2 { Key::Down } else { Key::Up };
            surface.key(key(next));
            if step == 6 {
                surface.set_theme(Theme {
                    dark: true,
                    accent: None,
                });
            }
        }
    }
}

#[test]
fn only_what_changed_is_copied_into_a_buffer_up_to_date() {
    let mut surface = surface(choices());
    let mut target = Memory::new(1);
    frame(&mut surface, &mut target);
    let whole = PixelRect {
        x: 0,
        y: 0,
        width: 800,
        height: 600,
    };
    assert_eq!(target.damage.last(), Some(&vec![whole]));
    surface.key(key(Key::Down));
    frame(&mut surface, &mut target);
    let damage = target.damage.last().unwrap();
    assert!(!damage.is_empty());
    let area: u32 = damage.iter().map(|r| r.width * r.height).sum();
    assert!(area < 800 * 600 / 2, "{damage:?}");
    // Nothing changed: nothing copied, the frame still acknowledged.
    assert_eq!(frame(&mut surface, &mut target), Presented::Frame);
    assert_eq!(target.damage.last(), Some(&vec![]));
}

/// The centre of `target` in the frame on screen.
fn centre(surface: &Surface, target: Target) -> (f64, f64) {
    let rect = surface.shown_targets().unwrap().rect(target).unwrap();
    (
        f64::from(rect.x + rect.width / 2),
        f64::from(rect.y + rect.height / 2),
    )
}

#[test]
fn clicks_hit_the_frame_on_screen_and_a_double_click_selects() {
    let mut surface = surface(choices());
    let mut target = Memory::new(2);
    // Nothing on screen: nothing to click.
    surface.pointer_moved(10.0, 10.0);
    assert_eq!(surface.button(true, 0), Input::Ignored);
    surface.button(false, 10);
    frame(&mut surface, &mut target);
    let (x, y) = centre(&surface, Target::Row(2));
    surface.pointer_moved(x, y);
    assert_eq!(surface.pointed(), Some(Target::Row(2)));
    assert_eq!(surface.button(true, 1000), Input::Redraw);
    assert_eq!(surface.focused_choice(), Some("c"));
    frame(&mut surface, &mut target);
    assert_eq!(surface.button(false, 1050), Input::Ignored);
    assert_eq!(surface.button(true, 1200), Input::Redraw);
    frame(&mut surface, &mut target);
    assert_eq!(surface.button(false, 1250), select("c"));
}

#[test]
fn a_click_on_a_focus_not_yet_presented_is_refused() {
    let mut surface = surface(choices());
    let mut target = Memory::new(2);
    frame(&mut surface, &mut target);
    let (x, y) = centre(&surface, Target::Row(1));
    surface.pointer_moved(x, y);
    surface.button(true, 0);
    surface.button(false, 10);
    surface.button(true, 100);
    assert_eq!(
        surface.button(false, 110),
        Input::Refused(GateError::UnseenFocus)
    );
}

#[test]
fn buttons_act_on_one_click_and_back_cancels() {
    let doc = choices().with_ok().with_back();
    let mut surface = surface(doc);
    let mut target = Memory::new(2);
    frame(&mut surface, &mut target);
    let (x, y) = centre(&surface, Target::Back);
    surface.pointer_moved(x, y);
    assert_eq!(surface.button(true, 0), Input::Redraw);
    assert_eq!(surface.button(false, 10), Input::Cancel);
    let (x, y) = centre(&surface, Target::Ok);
    surface.pointer_moved(x, y);
    assert_eq!(surface.button(true, 100), Input::Redraw);
    frame(&mut surface, &mut target);
    assert_eq!(surface.button(false, 110), select("a"));
    // Outside the window: nothing.
    surface.pointer_moved(-1.0, 5.0);
    assert_eq!(surface.pointed(), None);
    surface.pointer_moved(5.0, 600.0);
    assert_eq!(surface.pointed(), None);
}

#[test]
fn clicks_use_the_presented_targets_not_the_drawn_ones() {
    let mut surface = surface(choices());
    let mut target = Memory::new(2);
    frame(&mut surface, &mut target);
    let shown = surface.shown_targets().cloned();
    surface.show(document("s", vec![choice("x")])).unwrap();
    surface.draw(&Labels::english()).unwrap();
    assert_eq!(surface.shown_targets().cloned(), shown);
    let (x, y) = centre(&surface, Target::Row(2));
    surface.pointer_moved(x, y);
    assert_eq!(
        surface.button(true, 0),
        Input::Refused(GateError::NotOnScreen)
    );
    surface.present(&mut target).unwrap();
    assert_eq!(surface.pointed(), None);
}

#[test]
fn a_new_size_or_theme_closes_keys_until_a_frame_is_presented() {
    let mut surface = surface(choices());
    let mut target = Memory::new(2);
    frame(&mut surface, &mut target);
    surface.resize(640, 480, 1.0);
    assert!(surface.needs_redraw());
    assert!(surface.shown_targets().is_none());
    // Nothing acts; the key waits for the new canvas's frame.
    assert_eq!(surface.key(key(Key::Down)), Input::Ignored);
    frame(&mut surface, &mut target);
    assert_eq!(target.size, (640, 480));
    assert_eq!(surface.release_held(), Input::Redraw);
    frame(&mut surface, &mut target);
    surface.set_theme(Theme {
        dark: true,
        accent: None,
    });
    assert_eq!(surface.key(key(Key::Down)), Input::Ignored);
    frame(&mut surface, &mut target);
    assert_eq!(surface.release_held(), Input::Redraw);
    // The same size and theme change nothing.
    frame(&mut surface, &mut target);
    surface.resize(640, 480, 1.0);
    surface.set_theme(Theme {
        dark: true,
        accent: None,
    });
    assert!(surface.can_act());
}

#[test]
fn a_refused_frame_shows_the_background_never_an_older_screen() {
    let mut surface = Surface::new(
        Theme {
            dark: true,
            accent: None,
        },
        crate::MissingGlyphs::Replace,
    )
    .unwrap();
    let mut target = Memory::new(2);
    assert_eq!(surface.present(&mut target), Err(PresentError::NoCanvas));
    assert_eq!(surface.draw(&Labels::english()), Err(DrawError::NoDocument));
    surface.resize(800, 600, 1.0);
    assert_eq!(surface.present(&mut target), Ok(Presented::Background));
    let background = Colours::dark().background.value();
    assert!(target.screen.iter().all(|pixel| *pixel == background));
    surface.show(choices()).unwrap();
    frame(&mut surface, &mut target);
    assert!(target.screen.iter().any(|pixel| *pixel != background));
    // Too small for the page: refused, and the background shown.
    surface.resize(60, 40, 1.0);
    assert!(matches!(
        surface.draw(&Labels::english()),
        Err(DrawError::Refused(manyui_raster::DrawError::TooSmall))
    ));
    assert_eq!(surface.present(&mut target), Ok(Presented::Background));
    assert!(target.screen.iter().all(|pixel| *pixel == background));
    assert_eq!(surface.fit(), None);
    // Back to a usable size: the screen again, whole.
    surface.resize(800, 600, 1.0);
    frame(&mut surface, &mut target);
    assert_eq!(Some(target.screen.as_slice()), surface.pixels());
}

#[test]
fn a_canvas_the_renderer_refuses_draws_nothing() {
    let mut surface = surface(choices());
    surface.resize(0, 600, 1.0);
    assert_eq!(surface.size(), None);
    assert_eq!(surface.draw(&Labels::english()), Err(DrawError::NoCanvas));
    surface.resize(20_000, 600, 1.0);
    assert_eq!(surface.draw(&Labels::english()), Err(DrawError::NoCanvas));
}

#[test]
fn the_fit_says_whether_the_body_scrolls() {
    let mut surface = surface(choices());
    let mut target = Memory::new(2);
    assert_eq!(surface.fit(), None);
    frame(&mut surface, &mut target);
    assert_eq!(surface.fit(), Some(Fit::Whole));
    let long = document("s", (0..60).map(|i| choice(&format!("c{i}"))).collect());
    surface.show(long).unwrap();
    assert_eq!(surface.fit(), None);
    frame(&mut surface, &mut target);
    assert_eq!(surface.fit(), Some(Fit::Scroll));
    // The wheel scrolls through the gate.
    assert_eq!(surface.wheel_steps(-1.0), Input::Redraw);
    assert_eq!(
        surface.wheel_pixels(-200.0),
        Input::Redraw,
        "the focus moved, scrolling still allowed"
    );
    assert_eq!(surface.wheel_pixels(1.0), Input::Ignored);
}

#[test]
fn the_scale_factor_chooses_the_text_scale() {
    let mut surface = surface(choices());
    assert_eq!(surface.scale().map(Scale::factor), Some(1.0));
    surface.resize(1600, 1200, 2.0);
    assert_eq!(surface.scale().map(Scale::factor), Some(2.0));
    assert_eq!(surface.size(), Some((1600, 1200)));
}

#[test]
fn the_debug_form_holds_no_document_text() {
    let surface = surface(choices());
    let text = format!("{surface:?}");
    assert!(!text.contains("Choice"), "{text}");
    assert!(!text.contains("Title"), "{text}");
}

#[test]
fn a_host_focus_a_revision_moved_is_shown_before_enter_acts() {
    // KG-08d: on the screen shown, the host's focus on another choice is
    // one the person never chose, unless the host says otherwise.
    let mut surface = surface(choices());
    let mut target = Memory::new(2);
    frame(&mut surface, &mut target);
    assert!(surface.can_act_on_choice());
    surface.show_focused(choices(), Some("b")).unwrap();
    assert!(!surface.can_act_on_choice(), "not presented");
    frame(&mut surface, &mut target);
    assert!(surface.can_act());
    assert!(!surface.can_act_on_choice());
    // The first Enter only confirms where the focus went.
    assert_eq!(surface.key(key(Key::Activate)), Input::Redraw);
    assert_eq!(
        surface.key(key(Key::Activate)),
        Input::Refused(GateError::UnseenFocus)
    );
    frame(&mut surface, &mut target);
    assert!(surface.can_act_on_choice());
    assert_eq!(surface.key(key(Key::Activate)), select("b"));
}

#[test]
fn a_host_focus_the_person_moved_acts_once_presented() {
    let mut surface = surface(choices());
    let mut target = Memory::new(2);
    frame(&mut surface, &mut target);
    surface
        .show_focused_by(choices(), Some("c"), FocusCause::Person)
        .unwrap();
    assert_eq!(surface.focused_choice(), Some("c"));
    frame(&mut surface, &mut target);
    assert!(surface.can_act_on_choice());
    assert_eq!(surface.key(key(Key::Activate)), select("c"));
    // A revision keeping the same choice moves nothing.
    surface.show_focused(choices(), Some("c")).unwrap();
    frame(&mut surface, &mut target);
    assert!(surface.can_act_on_choice());
}

/// The screen `s` with 60 choices: taller than an 800 × 600 window.
fn long() -> Document {
    document("s", (0..60).map(|i| choice(&format!("c{i}"))).collect())
}

#[test]
fn a_new_screen_opens_at_the_top_and_enter_shows_a_cursor_below_the_fold() {
    // KG-01, KG-08a: the host's focus below the fold is not scrolled to
    // until a key acts on it, and Enter first shows it.
    let mut surface = Surface::new(Theme::default(), crate::MissingGlyphs::Replace).unwrap();
    surface.resize(800, 600, 1.0);
    surface.show_focused(long(), Some("c59")).unwrap();
    let mut target = Memory::new(2);
    frame(&mut surface, &mut target);
    assert_eq!(surface.fit(), Some(Fit::Scroll));
    let shown = surface.accessibility().unwrap();
    assert!(shown.get("choice:c59").is_some_and(|node| node.offscreen));
    assert!(surface.can_act());
    assert!(!surface.can_act_on_choice());
    assert_eq!(surface.key(key(Key::Activate)), Input::Redraw);
    frame(&mut surface, &mut target);
    let shown = surface.accessibility().unwrap();
    assert!(shown.get("choice:c59").is_some_and(|node| !node.offscreen));
    assert!(surface.can_act_on_choice());
    assert_eq!(
        surface.key(key(Key::Activate)),
        Input::Select(Select {
            screen_id: "s".into(),
            choice_id: "c59".into(),
        })
    );
}

#[test]
fn the_application_reveals_the_cursor_before_acting_itself() {
    // KG-08c: an application acting on its own key asks first, and shows
    // the cursor instead while it is not seen.
    let mut surface = Surface::new(Theme::default(), crate::MissingGlyphs::Replace).unwrap();
    surface.resize(800, 600, 1.0);
    assert!(!surface.can_act_on_choice());
    assert!(!surface.reveal_focused_choice(), "no gate");
    surface.show_focused(long(), Some("c59")).unwrap();
    let mut target = Memory::new(2);
    assert!(!surface.reveal_focused_choice(), "not presented");
    frame(&mut surface, &mut target);
    assert!(!surface.can_act_on_choice());
    assert!(surface.reveal_focused_choice());
    assert!(surface.needs_redraw());
    assert!(!surface.can_act_on_choice(), "not shown yet");
    assert!(!surface.reveal_focused_choice(), "a key was taken since");
    frame(&mut surface, &mut target);
    assert!(surface.can_act_on_choice());
    assert!(!surface.reveal_focused_choice(), "already seen");
    assert_eq!(surface.focused_choice(), Some("c59"));
}

/// The window's loop (`window.rs`, `redraw`) with a host that answers
/// nothing: a frame whenever the surface asks for one, then one release
/// per presented frame, else the queued action of assistive technology.
/// What they gave, but redraws.
pub(super) fn settle(surface: &mut Surface, target: &mut Memory) -> Vec<Input> {
    let mut given = Vec::new();
    for _ in 0..100 {
        if !surface.needs_redraw() || frame(surface, target) != Presented::Frame {
            return given;
        }
        let mut input = surface.release_held();
        if input == Input::Ignored {
            input = surface.run_queued();
        }
        if !matches!(input, Input::Ignored | Input::Redraw) {
            given.push(input);
        }
    }
    panic!("the window never settled");
}

/// A list of `a` and `b` with OK and Back, at `revision`.
fn with_ok_and_back(revision: u64) -> Document {
    choices().with_ok().with_back().with_revision(revision)
}

#[test]
fn an_enter_behind_a_tab_waiting_for_a_frame_is_dropped() {
    // MUI-052: the list has the focus, a revision is shown and not
    // presented yet; Tab waits for its frame, and the Enter typed after it
    // would act on OK or Back, which no frame showed focused.
    for (tabs, then) in [(1, Input::Cancel), (2, select("a"))] {
        let mut surface = surface(with_ok_and_back(1));
        let mut target = Memory::new(2);
        frame(&mut surface, &mut target);
        surface.show(with_ok_and_back(2)).unwrap();
        for _ in 0..tabs {
            assert_eq!(surface.key(key(Key::NextZone)), Input::Ignored);
        }
        assert_eq!(surface.key(key(Key::Activate)), Input::Ignored);
        // The Tabs move the focus on the frames; the Enter gives nothing.
        assert_eq!(settle(&mut surface, &mut target), [], "{tabs} Tab");
        assert!(!surface.keys_wait());
        assert_eq!(surface.focused_choice(), Some("a"), "the cursor");
        // Typed now, on the frame showing where the focus went, it acts.
        assert_eq!(surface.key(key(Key::Activate)), then, "{tabs} Tab");
    }
}

#[test]
fn an_enter_before_the_frame_of_a_relabelled_choice_is_dropped() {
    // The same choice, a new label: what the person saw is not what Enter
    // would act on.
    let labelled = |label: &str, revision| {
        let go = Widget::Choice(Choice {
            id: "go".into(),
            label: label.into(),
            enabled: true,
        });
        document("s", vec![go, choice("b")]).with_revision(revision)
    };
    let mut surface = surface(labelled("Continue", 1));
    let mut target = Memory::new(2);
    frame(&mut surface, &mut target);
    surface.show(labelled("Erase the disk", 2)).unwrap();
    assert_eq!(
        surface.key(key(Key::Activate)),
        Input::Refused(GateError::NotOnScreen)
    );
    assert_eq!(settle(&mut surface, &mut target), []);
    assert!(!surface.keys_wait());
    // Shown, it acts.
    assert_eq!(surface.key(key(Key::Activate)), select("go"));
    // The same label and state: the Enter waits, and acts on that frame.
    let mut surface = self::surface(labelled("Continue", 1));
    let mut target = Memory::new(2);
    frame(&mut surface, &mut target);
    surface.show(labelled("Continue", 2)).unwrap();
    assert_eq!(surface.key(key(Key::Activate)), Input::Ignored);
    assert_eq!(settle(&mut surface, &mut target), [select("go")]);
}
