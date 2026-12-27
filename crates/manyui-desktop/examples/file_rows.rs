// SPDX-FileCopyrightText: 2026 ManyUI-rs contributors
// SPDX-License-Identifier: MIT

//! Commands on rows (MUI-068): a file list whose rows take item commands,
//! standard commands and a row menu, for a hand test on Wayland, X11 and
//! with Orca. Nothing touches a file: the list is the application's own.
//!
//! - F2 duplicates the focused row, Ctrl+I says what it is, Delete moves
//!   it to the trash (Ctrl+Z brings it back);
//! - Ctrl+C and Ctrl+X copy and cut it, Ctrl+V pastes into the folder
//!   shown; Ctrl+C never closes the window here, Ctrl+Q does;
//! - Enter opens a folder, Alt+Left and Alt+Right (the mouse's Back and
//!   Forward buttons) go back and forward;
//! - Shift+F10, the Menu key or a right click opens the row's menu, with
//!   each command's key; F5 refreshes, Escape closes the window.
//!
//! `cargo run --example file_rows` (needs a Wayland or X11 display).

use std::process::ExitCode;

use manyui_desktop::manyui_core::{
    Align, Choice, Column, CommandIntent, CommandName, CommandTarget, Document, DocumentError,
    ItemAction, ItemCommand, ItemIntent, Labels, Shortcut, ShortcutKey, StandardCommand,
    StandardDecl, TableRow, Widget,
};
use manyui_desktop::{run, Application, Control, Input, Surface, WindowOptions};

const F2: Shortcut = Shortcut::new(ShortcutKey::F(2));
const F5: Shortcut = Shortcut::new(ShortcutKey::F(5));
const DELETE: Shortcut = Shortcut::new(ShortcutKey::Delete);
const CTRL_I: Shortcut = Shortcut::new(ShortcutKey::Letter('i')).with_primary();

/// The folders and what each holds at the start; a name ending in `/` is
/// a folder.
const FOLDERS: [(&str, &[&str]); 2] = [
    ("home", &["docs/", "notes.txt", "photo.png", "todo.md"]),
    ("docs", &["report.pdf", "letter.odt"]),
];

struct Files {
    revision: u64,
    /// The folder shown, an index into [`FOLDERS`].
    folder: usize,
    /// What each folder holds.
    names: Vec<Vec<String>>,
    back: Vec<usize>,
    forward: Vec<usize>,
    /// The name copied or cut, and whether it was cut.
    clipboard: Option<(String, bool)>,
    /// Rows moved to the trash, last first: folder, place and name.
    trash: Vec<(usize, usize, String)>,
    /// What the last command did.
    said: String,
}

impl Files {
    fn new() -> Self {
        Self {
            revision: 0,
            folder: 0,
            names: FOLDERS
                .iter()
                .map(|(_, names)| names.iter().map(|name| (*name).to_owned()).collect())
                .collect(),
            back: Vec::new(),
            forward: Vec::new(),
            clipboard: None,
            trash: Vec::new(),
            said: "Press Shift+F10 on a row for its commands.".into(),
        }
    }

    fn shown(&self) -> &[String] {
        &self.names[self.folder]
    }

    fn document(&self) -> Result<Document, DocumentError> {
        let rows = self
            .shown()
            .iter()
            .map(|name| TableRow {
                id: name.clone(),
                cells: vec![name.clone(), kind(name).into()],
            })
            .collect();
        let table = Widget::Table {
            id: "files".into(),
            columns: vec![column("Name"), column("Kind")],
            sort: None,
            rows,
            window: None,
            focused: None,
        };
        let root = Widget::Group {
            id: "root".into(),
            label: String::new(),
            children: vec![
                Widget::Text {
                    id: "folder".into(),
                    text: format!("Folder {}. {}", FOLDERS[self.folder].0, self.said),
                },
                table,
                choice("refresh", "Refresh"),
                choice("close", "Close"),
            ],
        };
        let commands = vec![
            ItemCommand {
                shortcut: Some(F2),
                ..ItemCommand::new("duplicate", "Duplicate")
            },
            ItemCommand {
                shortcut: Some(CTRL_I),
                ..ItemCommand::new("info", "Information")
            },
            ItemCommand {
                destructive: true,
                shortcut: Some(DELETE),
                ..ItemCommand::new("trash", "Move to the trash")
            },
        ];
        let standards = vec![
            standard(StandardCommand::Copy, true),
            standard(StandardCommand::Cut, true),
            standard(StandardCommand::Paste, self.clipboard.is_some()),
            standard(StandardCommand::Undo, !self.trash.is_empty()),
            standard(StandardCommand::Back, !self.back.is_empty()),
            standard(StandardCommand::Forward, !self.forward.is_empty()),
        ];
        let document = Document::new("files".into(), "Files".into(), root)?
            .with_action("refresh")?
            .with_action("close")?
            .with_shortcut("refresh", F5)?
            .with_item_commands("files", commands)?
            .with_standard_commands("files", standards)?
            .with_revision(self.revision);
        Ok(document)
    }

    /// The next revision, the application's answer to each intent.
    fn show(&mut self, surface: &mut Surface) -> Control {
        self.revision += 1;
        match self.document().map(|document| surface.show(document)) {
            Ok(Ok(())) => Control::Continue,
            _ => Control::Quit,
        }
    }

    /// A command, checked again against the application's own document.
    fn command(&mut self, intent: CommandIntent) {
        let checked = self
            .document()
            .is_ok_and(|document| document.check_command_intent(&intent).is_ok());
        if !checked {
            return;
        }
        let item = match &intent.target {
            CommandTarget::Item(item) => Some(item.clone()),
            _ => None,
        };
        match (&intent.command, item) {
            (CommandName::Host(id), Some(name)) => match id.as_str() {
                "duplicate" => {
                    self.add(format!("copy of {name}"));
                    self.said = format!("{name} duplicated.");
                }
                "info" => self.said = format!("{name}: {}.", kind(&name)),
                "trash" => {
                    let folder = &mut self.names[self.folder];
                    if let Some(at) = folder.iter().position(|shown| *shown == name) {
                        folder.remove(at);
                        self.trash.push((self.folder, at, name.clone()));
                        self.said = format!("{name} moved to the trash.");
                    }
                }
                _ => {}
            },
            (CommandName::Standard(StandardCommand::Copy), Some(name)) => {
                self.said = format!("{name} copied.");
                self.clipboard = Some((name, false));
            }
            (CommandName::Standard(StandardCommand::Cut), Some(name)) => {
                self.said = format!("{name} cut.");
                self.clipboard = Some((name, true));
            }
            (CommandName::Standard(StandardCommand::Paste), None) => self.paste(),
            (CommandName::Standard(StandardCommand::Undo), None) => {
                if let Some((folder, at, name)) = self.trash.pop() {
                    let names = &mut self.names[folder];
                    names.insert(at.min(names.len()), name.clone());
                    self.said = format!("{name} back from the trash.");
                }
            }
            _ => {}
        }
    }

    fn paste(&mut self) {
        let Some((name, cut)) = self.clipboard.clone() else {
            return;
        };
        if cut {
            for names in &mut self.names {
                names.retain(|shown| *shown != name);
            }
            self.clipboard = None;
            self.add(name.clone());
        } else {
            self.add(format!("copy of {name}"));
        }
        self.said = format!("{name} pasted.");
    }

    /// Add `name` to the folder shown, under another name if it is taken.
    fn add(&mut self, mut name: String) {
        while self.shown().contains(&name) {
            name = format!("copy of {name}");
        }
        self.names[self.folder].push(name);
    }

    /// An intent on the list: open a folder, go back or forward.
    fn intent(&mut self, intent: ItemIntent) {
        match intent.action {
            ItemAction::Activate(name) if name.ends_with('/') => {
                let folder = FOLDERS
                    .iter()
                    .position(|(folder, _)| name.trim_end_matches('/') == *folder);
                if let Some(folder) = folder {
                    self.back.push(self.folder);
                    self.forward.clear();
                    self.folder = folder;
                }
            }
            ItemAction::Back => {
                if let Some(folder) = self.back.pop() {
                    self.forward.push(self.folder);
                    self.folder = folder;
                }
            }
            ItemAction::Forward => {
                if let Some(folder) = self.forward.pop() {
                    self.back.push(self.folder);
                    self.folder = folder;
                }
            }
            _ => {}
        }
    }
}

impl Application for Files {
    fn labels(&self) -> Labels<'_> {
        Labels::english()
    }

    fn start(&mut self, surface: &mut Surface) -> Control {
        self.show(surface)
    }

    fn input(&mut self, surface: &mut Surface, input: Input) -> Control {
        match input {
            Input::Cancel | Input::Interrupt => return Control::Quit,
            Input::Select(select) if select.choice_id == "close" => return Control::Quit,
            Input::Select(_) => self.said = "Refreshed.".into(),
            Input::Command(intent) => self.command(intent),
            Input::Intent(intent) => {
                let before = self.folder;
                self.intent(intent);
                if self.folder == before {
                    return Control::Continue;
                }
                self.said = "Opened.".into();
            }
            _ => return Control::Continue,
        }
        self.show(surface)
    }
}

fn column(header: &str) -> Column {
    Column {
        header: header.into(),
        align: Align::Start,
    }
}

fn choice(id: &str, label: &str) -> Widget {
    Widget::Choice(Choice {
        id: id.into(),
        label: label.into(),
        enabled: true,
    })
}

fn standard(command: StandardCommand, enabled: bool) -> StandardDecl {
    StandardDecl {
        command,
        enabled,
        shortcut: None,
    }
}

fn kind(name: &str) -> &'static str {
    if name.ends_with('/') {
        "Folder"
    } else {
        "File"
    }
}

fn main() -> ExitCode {
    let options = WindowOptions {
        title: "ManyUI file rows".into(),
        ..WindowOptions::new(manyui_desktop::MissingGlyphs::Replace)
    };
    match run(options, Files::new()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("file_rows: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use manyui_desktop::manyui_raster::PixelRect;
    use manyui_desktop::{
        CommandKey, Key, KeyEvent, Platform, PlatformError, PresentTarget, Presented, Theme,
    };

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

    /// A key as the window gives it on Linux: what it means elsewhere, and
    /// the command it names.
    fn event(key: Option<Key>, command: Option<CommandKey>) -> KeyEvent {
        KeyEvent {
            key,
            command,
            text: None,
            pressed: true,
            repeat: false,
            synthetic: false,
        }
    }

    fn ctrl(letter: char) -> KeyEvent {
        let key = match letter {
            'c' => Some(Key::Interrupt),
            'v' => Some(Key::Paste),
            _ => None,
        };
        let shortcut = Shortcut::new(ShortcutKey::Letter(letter)).with_primary();
        event(key, Some(CommandKey::Shortcut(shortcut)))
    }

    fn present(surface: &mut Surface) {
        surface.draw(&Labels::english()).unwrap();
        assert_eq!(surface.present(&mut Screen), Ok(Presented::Frame));
    }

    /// One key, answered by the application, and the frame after it.
    fn press(files: &mut Files, surface: &mut Surface, key: KeyEvent) -> Input {
        let input = surface.key(key);
        if input != Input::Ignored {
            assert_eq!(files.input(surface, input.clone()), Control::Continue);
        }
        present(surface);
        input
    }

    fn focused(surface: &Surface) -> String {
        surface.focused_item().unwrap().1.to_owned()
    }

    #[test]
    fn keys_and_the_menu_give_commands_the_application_answers() {
        let mut files = Files::new();
        let theme = Theme {
            dark: false,
            accent: None,
        };
        let mut surface = Surface::new(theme, manyui_desktop::MissingGlyphs::Replace).unwrap();
        surface.resize(1024, 768, 1.0);
        surface.set_platform(Platform::Pc);
        assert_eq!(files.start(&mut surface), Control::Continue);
        present(&mut surface);
        assert_eq!(focused(&surface), "docs/");

        // Enter opens the folder, Alt+Left goes back.
        let enter = event(Some(Key::Activate), None);
        assert!(matches!(
            press(&mut files, &mut surface, enter),
            Input::Intent(_)
        ));
        assert_eq!(files.folder, 1);
        let back = event(None, Some(CommandKey::Standard(StandardCommand::Back)));
        assert!(matches!(
            press(&mut files, &mut surface, back),
            Input::Intent(_)
        ));
        assert_eq!(files.folder, 0);

        // Delete moves the focused row to the trash, Ctrl+Z brings it back.
        let row = focused(&surface);
        let delete = event(Some(Key::Delete), Some(CommandKey::Shortcut(DELETE)));
        press(&mut files, &mut surface, delete);
        assert!(!files.shown().contains(&row));
        press(&mut files, &mut surface, ctrl('z'));
        assert!(files.shown().contains(&row));

        // Ctrl+C copies, never quits; Ctrl+V pastes.
        let row = focused(&surface);
        assert!(matches!(
            press(&mut files, &mut surface, ctrl('c')),
            Input::Command(_)
        ));
        press(&mut files, &mut surface, ctrl('v'));
        assert!(files.shown().contains(&format!("copy of {row}")));

        // Shift+F10 opens the menu; Enter chooses its first entry, Copy.
        let menu = event(None, Some(CommandKey::Menu));
        assert_eq!(press(&mut files, &mut surface, menu), Input::Redraw);
        let enter = event(Some(Key::Activate), None);
        assert!(matches!(
            press(&mut files, &mut surface, enter),
            Input::Command(_)
        ));
        assert_eq!(files.clipboard, Some((focused(&surface), false)));

        // Ctrl+Q quits.
        let quit = surface.key(event(Some(Key::Interrupt), None));
        assert_eq!(files.input(&mut surface, quit), Control::Quit);
    }
}
