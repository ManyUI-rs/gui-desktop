// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! A fixed screen of file names in Arabic or Hebrew (MUI-057), for
//! checking what a screen reader is given of text in both directions: a
//! right-to-left screen with its language, a paragraph, and text entries
//! holding a right-to-left name, a name with Arabic-Indic digits or
//! Arabic marks, a mixed-direction name whose first strong letter is
//! Latin, and a name of digits only, which takes the screen's direction.
//! Escape quits.
//!
//! `cargo run --example names -- ar` (or `he`). Needs a Wayland or X11
//! display.

use std::process::ExitCode;

use manyui_desktop::manyui_core::{Choice, Direction, Document, DocumentError, Labels, Widget};
use manyui_desktop::{run, Application, Control, Input, Surface, WindowOptions};

/// The screen's language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Language {
    Arabic,
    Hebrew,
}

impl Language {
    fn parse(code: &str) -> Option<Self> {
        match code {
            "ar" => Some(Self::Arabic),
            "he" => Some(Self::Hebrew),
            _ => None,
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::Arabic => "ar",
            Self::Hebrew => "he",
        }
    }

    fn pick(self, arabic: &'static str, hebrew: &'static str) -> &'static str {
        match self {
            Self::Arabic => arabic,
            Self::Hebrew => hebrew,
        }
    }
}

/// The entries of the screen: ID, label and value.
fn entries(language: Language) -> [(&'static str, &'static str, &'static str); 4] {
    match language {
        Language::Arabic => [
            ("report", "اسم الملف", "تقرير-٢٠٢٤.pdf"),
            ("marked", "العنوان", "بِسْمِ"),
            ("mixed", "اسم مختلط", "pdf.2024-تقرير"),
            ("digits", "الرقم", "2024-12-25"),
        ],
        Language::Hebrew => [
            ("report", "שם הקובץ", "דוח-שנתי.pdf"),
            ("marked", "כותרת", "שָׁלוֹם"),
            ("mixed", "שם מעורב", "pdf.2024-חוד"),
            ("digits", "מספר", "2024-12-25"),
        ],
    }
}

fn document(language: Language) -> Result<Document, DocumentError> {
    let mut children = vec![
        Widget::Choice(Choice {
            id: "quit".into(),
            label: language.pick("خروج", "יציאה").into(),
            enabled: true,
        }),
        Widget::Text {
            id: "intro".into(),
            text: language
                .pick("أسماء الملفات في الاتجاهين.", "שמות קבצים בשני הכיוונים.")
                .into(),
        },
    ];
    for (id, label, value) in entries(language) {
        children.push(Widget::TextEntry {
            id: id.into(),
            label: label.into(),
            value: value.into(),
            caret: u32::try_from(value.chars().count()).unwrap_or(0),
            max_length: 64,
            enabled: true,
            error: None,
        });
    }
    let root = Widget::Group {
        id: "root".into(),
        label: String::new(),
        children,
    };
    Document::new("names".into(), language.pick("أسماء", "שמות").into(), root)?
        .with_dir(Direction::Rtl)
        .with_lang(language.code())
}

struct Names {
    language: Language,
}

impl Application for Names {
    fn labels(&self) -> Labels<'_> {
        Labels::english()
    }

    fn start(&mut self, surface: &mut Surface) -> Control {
        match document(self.language).map(|document| surface.show(document)) {
            Ok(Ok(())) => Control::Continue,
            _ => Control::Quit,
        }
    }

    fn input(&mut self, _surface: &mut Surface, input: Input) -> Control {
        match input {
            Input::Cancel | Input::Interrupt => Control::Quit,
            Input::Select(select) if select.choice_id == "quit" => Control::Quit,
            _ => Control::Continue,
        }
    }
}

fn main() -> ExitCode {
    let Some(language) = std::env::args().nth(1).as_deref().and_then(Language::parse) else {
        eprintln!("usage: names ar|he");
        return ExitCode::FAILURE;
    };
    let options = WindowOptions {
        title: language.pick("أسماء ManyUI", "שמות ManyUI").into(),
        product: Some("ManyUI".into()),
        // Names and texts here are the example's own: a character none of
        // the fonts draws is replaced, never refused.
        ..WindowOptions::new(manyui_desktop::MissingGlyphs::Replace)
    };
    match run(options, Names { language }) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("names: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use accesskit::{Role as AkRole, TextDirection};
    use manyui_desktop::manyui_raster::PixelRect;
    use manyui_desktop::{AccessBridge, PlatformError, PresentTarget, Presented, Theme};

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

    #[test]
    fn every_entry_is_drawn_and_given_with_its_language_and_direction() {
        for language in [Language::Arabic, Language::Hebrew] {
            let mut surface =
                Surface::new(Theme::default(), manyui_desktop::MissingGlyphs::Replace).unwrap();
            surface.resize(1024, 768, 1.0);
            surface.show(document(language).unwrap()).unwrap();
            surface.draw(&Labels::english()).unwrap();
            assert_eq!(surface.present(&mut Screen), Ok(Presented::Frame));
            let mut bridge = AccessBridge::new("names");
            let update = bridge.update_with_locale(
                surface.accessibility(),
                surface.instruments(),
                surface.locale(),
            );
            let runs: Vec<_> = update
                .nodes
                .iter()
                .filter(|(_, node)| node.role() == AkRole::TextRun)
                .map(|(_, node)| {
                    (
                        node.value().unwrap_or_default().to_owned(),
                        node.text_direction(),
                        node.language(),
                    )
                })
                .collect();
            let expected: Vec<_> = entries(language)
                .iter()
                .map(|(id, _, value)| {
                    let direction = if *id == "mixed" {
                        TextDirection::LeftToRight
                    } else {
                        TextDirection::RightToLeft
                    };
                    ((*value).to_owned(), Some(direction), Some(language.code()))
                })
                .collect();
            assert_eq!(runs, expected, "{language:?}");
            // Every entry is drawn whole in the window.
            let tree = surface.accessibility().unwrap();
            for (id, _, _) in entries(language) {
                let node = tree.get(&format!("widget:{id}")).unwrap();
                let bounds = node.bounds.unwrap();
                assert!(!node.offscreen, "{language:?} {id}");
                assert!(bounds.y + bounds.height <= 768, "{language:?} {id}");
            }
        }
    }
}
