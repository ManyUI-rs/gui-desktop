// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! A small public document in a window: text, choices, actions and
//! progress. Choose a scheme with the arrows and Enter, or with a double
//! click; Quit or Escape closes the window.
//!
//! `cargo run --example demo` (needs a Wayland or X11 display).

use std::process::ExitCode;
use std::time::Duration;

use manyui_desktop::manyui_core::{Choice, Document, DocumentError, Labels, Widget};
use manyui_desktop::{run, Application, Control, Input, Surface, Theme, WindowOptions};

/// Units of progress per poll, and the total.
const STEP: u64 = 3;
const TOTAL: u64 = 120;

struct Demo {
    done: u64,
    revision: u64,
    selected: Option<String>,
}

impl Demo {
    fn document(&self) -> Result<Document, DocumentError> {
        let choice = |id: &str, label: &str| {
            Widget::Choice(Choice {
                id: id.into(),
                label: label.into(),
                enabled: true,
            })
        };
        let chosen = match self.selected.as_deref() {
            Some("dark") => "Dark scheme chosen.",
            Some("light") => "Light scheme chosen.",
            _ => "No scheme chosen yet.",
        };
        let root = Widget::Group {
            id: "root".into(),
            label: String::new(),
            children: vec![
                Widget::Text {
                    id: "intro".into(),
                    text: "This window is drawn by manyui-raster and presented with softbuffer. \
                           Keys and clicks act only on the frame on screen."
                        .into(),
                },
                Widget::Muted {
                    id: "hint".into(),
                    text: "Arrows and Enter, or a double click on a row.".into(),
                },
                Widget::Progress {
                    id: "progress".into(),
                    label: "Example work".into(),
                    done: self.done,
                    total: Some(TOTAL),
                    unit: Some("items".into()),
                },
                Widget::Text {
                    id: "chosen".into(),
                    text: chosen.into(),
                },
                choice("light", "Light scheme"),
                choice("dark", "Dark scheme"),
                choice("quit", "Quit"),
            ],
        };
        Ok(Document::new("demo".into(), "ManyUI desktop".into(), root)?
            .with_action("quit")?
            .with_revision(self.revision))
    }

    fn show(&mut self, surface: &mut Surface) -> Control {
        self.revision += 1;
        match self.document().map(|document| surface.show(document)) {
            Ok(Ok(())) => Control::Continue,
            _ => Control::Quit,
        }
    }
}

impl Application for Demo {
    fn labels(&self) -> Labels<'_> {
        Labels::english()
    }

    fn start(&mut self, surface: &mut Surface) -> Control {
        self.show(surface)
    }

    fn input(&mut self, surface: &mut Surface, input: Input) -> Control {
        match input {
            Input::Cancel | Input::Interrupt => Control::Quit,
            Input::Select(select) => match select.choice_id.as_str() {
                "quit" => Control::Quit,
                scheme => {
                    surface.set_theme(Theme {
                        dark: scheme == "dark",
                        accent: None,
                    });
                    self.selected = Some(scheme.to_owned());
                    self.show(surface)
                }
            },
            _ => Control::Continue,
        }
    }

    fn poll_interval(&self) -> Option<Duration> {
        Some(Duration::from_millis(250))
    }

    fn poll(&mut self, surface: &mut Surface) -> Control {
        if self.done >= TOTAL {
            return Control::Continue;
        }
        self.done = (self.done + STEP).min(TOTAL);
        self.show(surface)
    }
}

fn main() -> ExitCode {
    let options = WindowOptions {
        title: "ManyUI desktop demo".into(),
        product: Some("ManyUI".into()),
        // Names and texts here are the example's own: a character none of
        // the fonts draws is replaced, never refused.
        ..WindowOptions::new(manyui_desktop::MissingGlyphs::Replace)
    };
    let demo = Demo {
        done: 0,
        revision: 0,
        selected: None,
    };
    match run(options, demo) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("demo: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demo_document_is_drawn_headless_in_both_schemes() {
        let mut demo = Demo {
            done: TOTAL / 2,
            revision: 0,
            selected: None,
        };
        for dark in [false, true] {
            let mut surface = Surface::new(
                Theme { dark, accent: None },
                manyui_desktop::MissingGlyphs::Replace,
            )
            .unwrap();
            surface.resize(1024, 768, 1.0);
            assert_eq!(demo.show(&mut surface), Control::Continue);
            surface.draw(&demo.labels()).unwrap();
        }
    }
}
