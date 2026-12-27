// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! A host focus moved by a revision (KG-08c, KG-08d): a fixed list of
//! schemes whose focus the application keeps. Pick one with the arrows and
//! Enter; the application then shows a new revision with its focus on the
//! other scheme, as a host does when its own state moved the selection.
//! The first Enter on that moved cursor only shows it (its mark fills);
//! the next Enter acts on it. Escape closes the window.
//!
//! `cargo run --example revision_focus` (needs a Wayland or X11 display).

use std::process::ExitCode;

use manyui_desktop::manyui_core::{Choice, Document, DocumentError, Labels, Widget};
use manyui_desktop::{run, Application, Control, Input, Surface, Theme, WindowOptions};

/// The schemes, in the order the list shows them.
const SCHEMES: [(&str, &str); 2] = [("light", "Light scheme"), ("dark", "Dark scheme")];

struct Schemes {
    revision: u64,
    /// The scheme last picked.
    picked: Option<String>,
    /// The application's own focus: the first scheme, then the scheme not
    /// picked.
    focus: &'static str,
}

impl Schemes {
    fn new() -> Self {
        Self {
            revision: 0,
            picked: None,
            focus: SCHEMES[0].0,
        }
    }

    fn document(&self) -> Result<Document, DocumentError> {
        let mut children = vec![Widget::Text {
            id: "picked".into(),
            text: match self.picked.as_deref() {
                Some("dark") => "Dark scheme picked; the focus moved to the light one.".into(),
                Some(_) => "Light scheme picked; the focus moved to the dark one.".into(),
                None => "No scheme picked yet.".into(),
            },
        }];
        children.extend(SCHEMES.iter().map(|(id, label)| {
            Widget::Choice(Choice {
                id: (*id).into(),
                label: (*label).into(),
                enabled: true,
            })
        }));
        let root = Widget::Group {
            id: "root".into(),
            label: String::new(),
            children,
        };
        Ok(
            Document::new("schemes".into(), "Revision focus".into(), root)?
                .with_revision(self.revision),
        )
    }

    /// A new revision with the application's focus, which a revision moved
    /// ([`Surface::show_focused`] takes the cause to be the revision).
    fn show(&mut self, surface: &mut Surface) -> Control {
        self.revision += 1;
        match self
            .document()
            .map(|document| surface.show_focused(document, Some(self.focus)))
        {
            Ok(Ok(())) => Control::Continue,
            _ => Control::Quit,
        }
    }
}

impl Application for Schemes {
    fn labels(&self) -> Labels<'_> {
        Labels::english()
    }

    fn start(&mut self, surface: &mut Surface) -> Control {
        self.show(surface)
    }

    fn input(&mut self, surface: &mut Surface, input: Input) -> Control {
        match input {
            Input::Cancel | Input::Interrupt => Control::Quit,
            Input::Select(select) => {
                let Some(&(picked, _)) = SCHEMES.iter().find(|(id, _)| *id == select.choice_id)
                else {
                    return Control::Continue;
                };
                surface.set_theme(Theme {
                    dark: picked == "dark",
                    accent: None,
                });
                self.picked = Some(picked.to_owned());
                self.focus = SCHEMES
                    .iter()
                    .map(|(id, _)| *id)
                    .find(|id| *id != picked)
                    .unwrap_or(picked);
                self.show(surface)
            }
            _ => Control::Continue,
        }
    }
}

fn main() -> ExitCode {
    let options = WindowOptions {
        title: "ManyUI revision focus".into(),
        ..WindowOptions::new(manyui_desktop::MissingGlyphs::Replace)
    };
    match run(options, Schemes::new()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("revision_focus: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use manyui_desktop::manyui_raster::PixelRect;
    use manyui_desktop::{Key, KeyEvent, PlatformError, PresentTarget, Presented};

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

    fn enter() -> KeyEvent {
        KeyEvent {
            key: Some(Key::Activate),
            command: None,
            text: None,
            pressed: true,
            repeat: false,
            synthetic: false,
        }
    }

    fn present(surface: &mut Surface) {
        surface.draw(&Labels::english()).unwrap();
        assert_eq!(surface.present(&mut Screen), Ok(Presented::Frame));
    }

    /// One Enter, as the window gives it, answered by the application,
    /// and the frame after it.
    fn press_enter(schemes: &mut Schemes, surface: &mut Surface) -> Input {
        let input = surface.key(enter());
        if input != Input::Ignored {
            assert_eq!(schemes.input(surface, input.clone()), Control::Continue);
        }
        present(surface);
        input
    }

    #[test]
    fn enter_on_a_cursor_a_revision_moved_first_shows_it() {
        let mut schemes = Schemes::new();
        let mut surface = Surface::new(
            Theme {
                dark: false,
                accent: None,
            },
            manyui_desktop::MissingGlyphs::Replace,
        )
        .unwrap();
        surface.resize(1024, 768, 1.0);
        assert_eq!(schemes.start(&mut surface), Control::Continue);
        present(&mut surface);
        assert_eq!(surface.focused_choice(), Some("light"));

        // The focus the application gave on a new screen is shown: Enter
        // acts on it, and the application moves its focus by a revision.
        let Input::Select(picked) = press_enter(&mut schemes, &mut surface) else {
            panic!("Enter on the first frame should pick light");
        };
        assert_eq!(picked.choice_id, "light");
        assert_eq!(surface.focused_choice(), Some("dark"));
        assert!(!surface.can_act_on_choice());

        // The first Enter on the moved cursor only shows it.
        assert_eq!(press_enter(&mut schemes, &mut surface), Input::Redraw);
        assert_eq!(schemes.picked.as_deref(), Some("light"));
        assert!(surface.can_act_on_choice());

        // The next one acts on it.
        let Input::Select(picked) = press_enter(&mut schemes, &mut surface) else {
            panic!("the second Enter should pick dark");
        };
        assert_eq!(picked.choice_id, "dark");
        assert_eq!(surface.focused_choice(), Some("light"));
    }
}
