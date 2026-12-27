// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! A form of two text entries (MUI-048): a new file name and a folder, as
//! the rename and go-to-location screens of a file manager ask for. Type
//! in any script, move with Left, Right, Home and End, delete with
//! Backspace and Delete, paste with Control+V, and move between the
//! entries, Back and OK with Tab; Enter or OK checks the form, Escape or
//! Back quits.
//!
//! The application owns the values: the window never echoes a key. Each
//! edit it gives (`Input::Entry`) is checked against the screen shown,
//! applied with `TextEdit::apply`, and answered with exactly one new
//! revision of the screen, whatever it did.
//!
//! `cargo run --example form`. Needs a Wayland or X11 display.

use std::process::ExitCode;

use manyui_desktop::manyui_core::{Document, DocumentError, EntryIntent, Labels, Widget};
use manyui_desktop::{run, Application, Control, Input, Surface, WindowOptions};

/// The screen's ID.
const SCREEN: &str = "form";

/// The most characters an entry holds.
const MAX_LENGTH: u32 = 255;

/// A value the application keeps, and its caret, in scalar values.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Field {
    value: String,
    caret: u32,
    /// The application's message for it, once the form is checked.
    error: Option<String>,
}

impl Field {
    fn new(value: &str) -> Self {
        Self {
            value: value.into(),
            caret: u32::try_from(value.chars().count()).unwrap_or(0),
            error: None,
        }
    }

    fn widget(&self, id: &str, label: &str) -> Widget {
        Widget::TextEntry {
            id: id.into(),
            label: label.into(),
            value: self.value.clone(),
            caret: self.caret,
            max_length: MAX_LENGTH,
            enabled: true,
            error: self.error.clone(),
        }
    }
}

struct Form {
    name: Field,
    folder: Field,
    /// The revision of the screen last shown: one more for every answer.
    revision: u64,
    /// What OK found, once the form is valid.
    done: Option<String>,
}

impl Form {
    fn new() -> Self {
        Self {
            name: Field::new("report.pdf"),
            folder: Field::new("/home"),
            revision: 0,
            done: None,
        }
    }

    fn document(&self) -> Result<Document, DocumentError> {
        let mut children = vec![
            Widget::Text {
                id: "intro".into(),
                text: "Type a new name and a folder. Tab moves between them and OK.".into(),
            },
            self.name.widget("name", "New name"),
            self.folder.widget("folder", "Folder"),
        ];
        if let Some(done) = &self.done {
            children.push(Widget::Text {
                id: "done".into(),
                text: done.clone(),
            });
        }
        let root = Widget::Group {
            id: "root".into(),
            label: String::new(),
            children,
        };
        let document = Document::new(SCREEN.into(), "Rename".into(), root)?
            .with_revision(self.revision)
            .with_ok()
            .with_back();
        Ok(document)
    }

    /// One edit, checked against the screen shown and applied to the
    /// field it names; answered with one revision even when refused.
    fn edit(&mut self, shown: Option<&Document>, intent: &EntryIntent) {
        let checked = shown.map(|doc| doc.check_entry_intent(intent));
        let field = match intent.widget.as_str() {
            "name" => Some(&mut self.name),
            "folder" => Some(&mut self.folder),
            _ => None,
        };
        if let (Some(Ok(())), Some(field)) = (checked, field) {
            let applied = intent.edit.apply(&field.value, field.caret, MAX_LENGTH);
            field.value = applied.value;
            field.caret = applied.caret;
        }
        self.done = None;
        self.revision += 1;
    }

    /// OK: a message on each field in error, else what would be done.
    fn check(&mut self) {
        self.name.error = if self.name.value.trim().is_empty() {
            Some("A name is needed.".into())
        } else if self.name.value.contains('/') {
            Some("A name holds no slash.".into())
        } else {
            None
        };
        self.folder.error = if self.folder.value.starts_with('/') {
            None
        } else {
            Some("A folder starts with a slash.".into())
        };
        let valid = self.name.error.is_none() && self.folder.error.is_none();
        self.done = valid.then(|| {
            let folder = self.folder.value.trim_end_matches('/');
            format!("Would rename to {folder}/{}.", self.name.value)
        });
        self.revision += 1;
    }

    fn show(&self, surface: &mut Surface) -> Control {
        match self.document().map(|document| surface.show(document)) {
            Ok(Ok(())) => Control::Continue,
            _ => Control::Quit,
        }
    }
}

impl Application for Form {
    fn labels(&self) -> Labels<'_> {
        Labels::english()
    }

    fn start(&mut self, surface: &mut Surface) -> Control {
        self.show(surface)
    }

    fn input(&mut self, surface: &mut Surface, input: Input) -> Control {
        match input {
            Input::Cancel | Input::Interrupt => return Control::Quit,
            Input::Entry(intent) => self.edit(surface.document(), &intent),
            Input::Confirm => self.check(),
            _ => return Control::Continue,
        }
        self.show(surface)
    }
}

fn main() -> ExitCode {
    let options = WindowOptions {
        title: "ManyUI form".into(),
        product: Some("ManyUI".into()),
        // A character none of the fonts draws is replaced, never refused:
        // the person may type any.
        ..WindowOptions::new(manyui_desktop::MissingGlyphs::Replace)
    };
    match run(options, Form::new()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("form: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use manyui_desktop::manyui_core::TextEdit;
    use manyui_desktop::manyui_raster::PixelRect;
    use manyui_desktop::{Key, KeyEvent, PlatformError, PresentTarget, Presented, Theme};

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

    fn event(key: Option<Key>, text: Option<&str>) -> KeyEvent {
        KeyEvent {
            key,
            command: None,
            text: text.map(str::to_owned),
            pressed: true,
            repeat: false,
            synthetic: false,
        }
    }

    /// Draw and present, then give the application a key held meanwhile,
    /// as the window does.
    fn present(form: &mut Form, surface: &mut Surface) {
        surface.draw(&Labels::english()).unwrap();
        assert_eq!(surface.present(&mut Screen), Ok(Presented::Frame));
        let held = surface.release_held();
        if held != Input::Ignored {
            form.input(surface, held);
            present(form, surface);
        }
    }

    /// One key, as the window gives it, and the frame after it.
    fn press(form: &mut Form, surface: &mut Surface, key: KeyEvent) {
        let input = surface.key(key);
        if input != Input::Ignored {
            assert_eq!(form.input(surface, input), Control::Continue);
        }
        present(form, surface);
    }

    #[test]
    fn typing_edits_the_applications_values_and_ok_checks_them() {
        let mut form = Form::new();
        let mut surface =
            Surface::new(Theme::default(), manyui_desktop::MissingGlyphs::Replace).unwrap();
        surface.resize(1024, 768, 1.0);
        assert_eq!(form.start(&mut surface), Control::Continue);
        present(&mut form, &mut surface);
        assert_eq!(surface.focused_entry(), Some("name"));
        // "report.pdf" becomes "report.txt", then "rapport-été.txt".
        for _ in 0..3 {
            press(&mut form, &mut surface, event(Some(Key::Back), None));
        }
        for text in ["t", "x", "t"] {
            press(&mut form, &mut surface, event(None, Some(text)));
        }
        assert_eq!(form.name.value, "report.txt");
        press(&mut form, &mut surface, event(Some(Key::Home), None));
        for _ in 0..6 {
            press(&mut form, &mut surface, event(Some(Key::Delete), None));
        }
        for text in ["r", "a", "p", "p", "o", "r", "t", "-", "é", "t", "é"] {
            press(&mut form, &mut surface, event(None, Some(text)));
        }
        assert_eq!(form.name.value, "rapport-été.txt");
        assert_eq!(form.name.caret, 11);
        // The folder: Tab, then a slash removed, which OK refuses.
        press(&mut form, &mut surface, event(Some(Key::NextZone), None));
        assert_eq!(surface.focused_entry(), Some("folder"));
        press(&mut form, &mut surface, event(Some(Key::Home), None));
        press(&mut form, &mut surface, event(Some(Key::Delete), None));
        assert_eq!(form.folder.value, "home");
        press(&mut form, &mut surface, event(Some(Key::Activate), None));
        assert!(form.folder.error.is_some());
        assert_eq!(form.done, None);
        // Put back, and OK again.
        press(&mut form, &mut surface, event(None, Some("/")));
        press(&mut form, &mut surface, event(Some(Key::Activate), None));
        assert_eq!(form.folder.error, None);
        let done = form.done.as_deref();
        assert_eq!(done, Some("Would rename to /home/rapport-été.txt."));
        // Every edit was answered by one revision: nothing is held.
        assert_eq!(surface.release_held(), Input::Ignored);
    }

    #[test]
    fn an_edit_on_another_screen_changes_nothing_but_is_answered() {
        let mut form = Form::new();
        let shown = form.document().unwrap();
        let intent = EntryIntent {
            screen_id: "other".into(),
            revision: Some(0),
            widget: "name".into(),
            edit: TextEdit::Insert("x".into()),
        };
        form.edit(Some(&shown), &intent);
        assert_eq!(form.name.value, "report.pdf");
        assert_eq!(form.revision, 1);
    }
}
