// SPDX-FileCopyrightText: 2026 ManyUI-rs contributors
// SPDX-License-Identifier: MIT

//! A short reply (MUI-059 stage 1): one text area, on a screen marked OK.
//! Type in any script, Enter for a new line, Up, Down, Home and End by the
//! rows drawn, Control+Home and Control+End (Cmd on macOS) to the start
//! and end, paste with Control+V and copy the whole text with Control+C;
//! Control+Enter (Cmd+Enter) or OK sends, Tab reaches OK and Back, Escape
//! or Back quits.
//!
//! The application owns the value: each edit it gives (`Input::Entry`) is
//! checked against the screen shown, applied with `TextEdit::apply_area`,
//! and answered with exactly one new revision of the screen.
//!
//! `cargo run --example reply`. Needs a Wayland or X11 display.

use std::process::ExitCode;
use std::sync::Arc;

use manyui_desktop::manyui_core::{Document, DocumentError, EntryIntent, Labels, Widget};
use manyui_desktop::{run, Application, Control, Input, Surface, WindowOptions};

/// The screen's ID.
const SCREEN: &str = "reply";

/// The most characters and lines the reply holds.
const MAX_LENGTH: u32 = 10_000;
const MAX_LINES: u32 = 500;

struct Reply {
    value: Arc<str>,
    caret: u32,
    /// The revision of the screen last shown: one more for every answer.
    revision: u64,
    /// What OK sent, once sent.
    sent: Option<String>,
}

impl Reply {
    fn new() -> Self {
        Self {
            value: Arc::from(""),
            caret: 0,
            revision: 0,
            sent: None,
        }
    }

    fn document(&self) -> Result<Document, DocumentError> {
        let mut children = vec![
            Widget::Text {
                id: "to".into(),
                text: "Reply to: the team".into(),
            },
            Widget::TextArea {
                id: "body".into(),
                label: "Message".into(),
                value: Arc::clone(&self.value),
                caret: self.caret,
                anchor: self.caret,
                max_length: MAX_LENGTH,
                max_lines: MAX_LINES,
                enabled: true,
                error: None,
                marks: Vec::new(),
            },
        ];
        if let Some(sent) = &self.sent {
            children.push(Widget::Text {
                id: "sent".into(),
                text: sent.clone(),
            });
        }
        let root = Widget::Group {
            id: "root".into(),
            label: String::new(),
            children,
        };
        let document = Document::new(SCREEN.into(), "Reply".into(), root)?
            .with_revision(self.revision)
            .with_ok()
            .with_back();
        Ok(document)
    }

    /// One edit, checked against the screen shown and applied; answered
    /// with one revision even when refused.
    fn edit(&mut self, shown: Option<&Document>, intent: &EntryIntent) {
        let checked = shown.map(|doc| doc.check_entry_intent(intent));
        if checked == Some(Ok(())) && intent.widget == "body" {
            let applied =
                intent
                    .edit
                    .apply_area(&self.value, self.caret, self.caret, MAX_LENGTH, MAX_LINES);
            self.value = applied.value;
            self.caret = applied.caret;
        }
        self.sent = None;
        self.revision += 1;
    }

    /// OK: what would be sent.
    fn send(&mut self) {
        let lines = self.value.lines().count();
        self.sent = Some(format!("Would send {lines} lines."));
        self.revision += 1;
    }

    fn show(&self, surface: &mut Surface) -> Control {
        match self.document().map(|document| surface.show(document)) {
            Ok(Ok(())) => Control::Continue,
            _ => Control::Quit,
        }
    }
}

impl Application for Reply {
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
            Input::Confirm => self.send(),
            _ => return Control::Continue,
        }
        self.show(surface)
    }
}

fn main() -> ExitCode {
    let options = WindowOptions {
        title: "ManyUI reply".into(),
        product: Some("ManyUI".into()),
        // A character none of the fonts draws is replaced, never refused:
        // the person may type any.
        ..WindowOptions::new(manyui_desktop::MissingGlyphs::Replace)
    };
    match run(options, Reply::new()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("reply: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use manyui_desktop::manyui_raster::PixelRect;
    use manyui_desktop::{
        decode, decode_command, Clipboard, Key, KeyEvent, Platform, PlatformError, PresentTarget,
        Presented, Theme,
    };
    use std::cell::RefCell;
    use std::rc::Rc;
    use winit::keyboard::{Key as WinitKey, KeyCode, ModifiersState, NamedKey, PhysicalKey};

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

    /// A clipboard in memory.
    #[derive(Clone, Default)]
    struct Board(Rc<RefCell<String>>);

    impl Clipboard for Board {
        fn set_text(
            &mut self,
            text: &str,
        ) -> Result<(), manyui_desktop::clipboard::ClipboardFailed> {
            self.0.replace(text.into());
            Ok(())
        }

        fn text(&mut self) -> Result<String, manyui_desktop::clipboard::ClipboardFailed> {
            Ok(self.0.borrow().clone())
        }
    }

    /// A key with `modifiers`, as the window decodes it on a PC.
    fn key(key: WinitKey, modifiers: ModifiersState) -> KeyEvent {
        let nowhere = PhysicalKey::Code(KeyCode::Space);
        KeyEvent {
            key: decode(&key, modifiers, Platform::Pc),
            command: decode_command(&key, nowhere, modifiers, Platform::Pc),
            text: None,
            pressed: true,
            repeat: false,
            synthetic: false,
        }
    }

    fn typed(text: &str) -> KeyEvent {
        KeyEvent {
            key: None,
            command: None,
            text: Some(text.into()),
            pressed: true,
            repeat: false,
            synthetic: false,
        }
    }

    /// Draw and present, then give the application what the surface gives
    /// after a frame, as the window does: a held key, or the next insert of
    /// a long paste.
    fn present(reply: &mut Reply, surface: &mut Surface) {
        surface.draw(&Labels::english()).unwrap();
        assert_eq!(surface.present(&mut Screen), Ok(Presented::Frame));
        let held = surface.release_held();
        if held != Input::Ignored {
            reply.input(surface, held);
            present(reply, surface);
        }
    }

    /// One key, as the window gives it, and the frame after it.
    fn press(reply: &mut Reply, surface: &mut Surface, key: KeyEvent) {
        let input = surface.key(key);
        if input != Input::Ignored {
            assert_eq!(reply.input(surface, input), Control::Continue);
        }
        present(reply, surface);
    }

    #[test]
    fn typing_enter_paste_copy_and_control_enter_send() {
        let mut reply = Reply::new();
        let mut surface =
            Surface::new(Theme::default(), manyui_desktop::MissingGlyphs::Replace).unwrap();
        surface.resize(1024, 768, 1.0);
        surface.set_platform(Platform::Pc);
        let board = Board::default();
        surface.set_clipboard(Some(Box::new(board.clone())));
        assert_eq!(reply.start(&mut surface), Control::Continue);
        present(&mut reply, &mut surface);
        assert_eq!(surface.focused_entry(), Some("body"));
        assert!(surface.focused_area());
        let none = ModifiersState::empty();
        for text in ["H", "i", ","] {
            press(&mut reply, &mut surface, typed(text));
        }
        press(
            &mut reply,
            &mut surface,
            key(WinitKey::Named(NamedKey::Enter), none),
        );
        board.0.replace("see\tbelow\r\nthanks".into());
        let control = ModifiersState::CONTROL;
        press(
            &mut reply,
            &mut surface,
            key(WinitKey::Character("v".into()), control),
        );
        assert_eq!(&*reply.value, "Hi,\nsee below\nthanks");
        // Control+C copies the whole text, and never quits.
        board.0.replace(String::new());
        press(
            &mut reply,
            &mut surface,
            key(WinitKey::Character("c".into()), control),
        );
        assert!(board.0.borrow().contains("see below"));
        assert_eq!(reply.sent, None);
        // Control+Enter sends, and inserts nothing.
        let send = key(WinitKey::Named(NamedKey::Enter), control);
        assert_eq!(send.key, Some(Key::PrimaryEnter));
        press(&mut reply, &mut surface, send);
        assert_eq!(reply.sent.as_deref(), Some("Would send 3 lines."));
        assert_eq!(&*reply.value, "Hi,\nsee below\nthanks");
        assert_eq!(surface.release_held(), Input::Ignored);
    }
}
