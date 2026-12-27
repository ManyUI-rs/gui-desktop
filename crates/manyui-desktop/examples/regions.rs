// SPDX-FileCopyrightText: 2026 ManyUI-rs contributors
// SPDX-License-Identifier: MIT

//! Layout regions (MUI-070): a file browser with a path bar (`Toolbar`),
//! places (`Navigation`), files (`Main`), a preview (`Aside`) that follows
//! the file focused, and a status footer. From 960 logical pixels wide
//! they stand side by side, with a splitter beside each sidebar; narrower,
//! one region at a time, the others named by the region bar. F6 and
//! Shift+F6 move between regions; drag a splitter, or focus it with a
//! click and press Left or Right, to resize its region, Enter or a double
//! click to collapse it. The application keeps each width the person gave
//! (`Input::Split`) and gives it back as a `SplitHint` in the next
//! revision, as a host keeps a preference. Escape closes the window.
//!
//! For the hand test and the Orca run: each region is a landmark named
//! by its label, the splitters are separators with a value, and the
//! footer is a group named "Status".
//!
//! `cargo run --example regions` (needs a Wayland or X11 display).

use std::process::ExitCode;

use manyui_desktop::manyui_core::{
    Align, Column, Document, DocumentError, EntryIntent, ItemAction, Labels, RegionRole, SplitHint,
    SplitIntent, TableRow, Widget,
};
use manyui_desktop::{run, Application, Control, Input, Surface, WindowOptions};

/// The screen's ID.
const SCREEN: &str = "browser";

/// The most characters the path holds.
const MAX_LENGTH: u32 = 1024;

/// The files, and what the preview says of each.
const FILES: [(&str, &str); 3] = [
    ("notes.txt", "notes.txt: text, 4 KiB"),
    ("photo.png", "photo.png: image, 2.1 MiB"),
    ("report.pdf", "report.pdf: document, 380 KiB"),
];

struct Browser {
    path: String,
    caret: u32,
    /// The file focused in `Main`, which the preview shows (LR-21a).
    focused: &'static str,
    /// The widths the person gave, per region: given back as hints.
    splits: Vec<(String, SplitHint)>,
    /// The revision of the screen last shown: one more for every answer.
    revision: u64,
}

impl Browser {
    fn new() -> Self {
        Self {
            path: "/home/user".into(),
            caret: 10,
            focused: FILES[0].0,
            splits: Vec::new(),
            revision: 0,
        }
    }

    fn document(&self) -> Result<Document, DocumentError> {
        let group = |id: &str, label: &str, children| Widget::Group {
            id: id.into(),
            label: label.into(),
            children,
        };
        let table = |id: &str, header: &str, rows: Vec<&str>| Widget::Table {
            id: id.into(),
            columns: vec![Column {
                header: header.into(),
                align: Align::Start,
            }],
            sort: None,
            rows: rows
                .into_iter()
                .map(|row| TableRow {
                    id: row.into(),
                    cells: vec![row.into()],
                })
                .collect(),
            window: None,
            focused: None,
        };
        let path = Widget::TextEntry {
            id: "path".into(),
            label: "Path".into(),
            value: self.path.clone(),
            caret: self.caret,
            max_length: MAX_LENGTH,
            enabled: true,
            error: None,
        };
        let preview = FILES
            .iter()
            .find(|(id, _)| *id == self.focused)
            .map_or("", |(_, text)| *text);
        let files = FILES.iter().map(|(id, _)| *id).collect();
        let details = Widget::Text {
            id: "details".into(),
            text: preview.into(),
        };
        let root = group(
            "root",
            "",
            vec![
                group("bar", "Location", vec![path]),
                group(
                    "places",
                    "Places",
                    vec![table("place-list", "Place", vec!["Home", "Music", "USB"])],
                ),
                group("files", "Files", vec![table("file-list", "Name", files)]),
                group("preview", "Preview", vec![details]),
            ],
        );
        let roles = [
            ("bar", RegionRole::Toolbar),
            ("places", RegionRole::Navigation),
            ("files", RegionRole::Main),
            ("preview", RegionRole::Aside),
        ];
        let status = Widget::Text {
            id: "status".into(),
            text: format!("{} files", FILES.len()),
        };
        let mut document = Document::new(SCREEN.into(), "Home".into(), root)?
            .with_revision(self.revision)
            .with_footer(vec![status])?
            .with_regions(&roles)?;
        for (region, hint) in &self.splits {
            document = document.with_split_hint(region, *hint)?;
        }
        Ok(document)
    }

    /// One edit of the path, checked against the screen shown and applied;
    /// answered with one revision even when refused (MUI-048).
    fn edit(&mut self, shown: Option<&Document>, intent: &EntryIntent) {
        let checked = shown.map(|doc| doc.check_entry_intent(intent));
        if checked == Some(Ok(())) && intent.widget == "path" {
            let applied = intent.edit.apply(&self.path, self.caret, MAX_LENGTH);
            self.path = applied.value;
            self.caret = applied.caret;
        }
        self.revision += 1;
    }

    /// The person moved or collapsed a splitter: kept, and given back.
    fn split(&mut self, shown: Option<&Document>, intent: &SplitIntent) -> bool {
        if shown.map(|doc| doc.check_split_intent(intent)) != Some(Ok(())) {
            return false;
        }
        let hint = SplitHint {
            pixels: Some(intent.pixels),
            cells: None,
            collapsed: intent.collapsed,
        };
        self.splits.retain(|(region, _)| *region != intent.region);
        self.splits.push((intent.region.clone(), hint));
        self.revision += 1;
        true
    }

    fn show(&self, surface: &mut Surface) -> Control {
        match self.document().map(|document| surface.show(document)) {
            Ok(Ok(())) => Control::Continue,
            _ => Control::Quit,
        }
    }
}

impl Application for Browser {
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
            Input::Split(intent) => {
                if !self.split(surface.document(), &intent) {
                    return Control::Continue;
                }
            }
            Input::Intent(intent) if intent.widget == "file-list" => {
                let ItemAction::Select(item) = &intent.action else {
                    return Control::Continue;
                };
                let Some(&(file, _)) = FILES.iter().find(|(id, _)| *id == item.as_str()) else {
                    return Control::Continue;
                };
                self.focused = file;
                self.revision += 1;
            }
            _ => return Control::Continue,
        }
        self.show(surface)
    }
}

fn main() -> ExitCode {
    let options = WindowOptions {
        title: "ManyUI regions".into(),
        ..WindowOptions::new(manyui_desktop::MissingGlyphs::Replace)
    };
    match run(options, Browser::new()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("regions: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use manyui_desktop::manyui_raster::PixelRect;
    use manyui_desktop::{AccessAction, PlatformError, PresentTarget, Presented, Theme};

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

    fn present(surface: &mut Surface) {
        surface.draw(&Labels::english()).unwrap();
        assert_eq!(surface.present(&mut Screen), Ok(Presented::Frame));
    }

    fn width(surface: &Surface) -> u16 {
        let tree = surface.accessibility().unwrap();
        let node = tree.get("splitter:places").unwrap();
        node.value_range.unwrap().value
    }

    #[test]
    fn a_width_given_is_kept_and_given_back_as_a_hint() {
        let mut browser = Browser::new();
        let theme = Theme {
            dark: false,
            accent: None,
        };
        let mut surface = Surface::new(theme, manyui_desktop::MissingGlyphs::Replace).unwrap();
        surface.resize(1280, 800, 1.0);
        assert_eq!(browser.start(&mut surface), Control::Continue);
        present(&mut surface);
        assert_eq!(width(&surface), 220);
        let input = surface.access_action("splitter:places", AccessAction::SetValue(300));
        assert!(matches!(input, Input::Split(_)), "{input:?}");
        assert_eq!(browser.input(&mut surface, input), Control::Continue);
        present(&mut surface);
        assert_eq!(width(&surface), 300);
        let hint = surface.document().unwrap().split_hint("places");
        assert_eq!(hint.and_then(|hint| hint.pixels), Some(300));
    }
}
