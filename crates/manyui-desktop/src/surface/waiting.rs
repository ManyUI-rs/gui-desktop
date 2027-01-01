// SPDX-FileCopyrightText: 2026 ManyUI-rs contributors
// SPDX-License-Identifier: MIT

//! What is typed before it can act waits, in order, or is dropped: the
//! inserts of a paste into a text area (MUI-059 TA-13), given one per
//! presented frame, then the keys, input method commits and inserts of
//! assistive technology typed during such a paste, or before the frame of
//! the state keys act on is on screen (the host's answer to the key
//! before, say), which the gate refuses (`GateError::NotOnScreen`).
//! [`Surface::release_held`] gives what waits once that frame is
//! presented, each on the frame the one before it led to.
//!
//! Typed text never vanishes while the focus stays where it was typed:
//! an edit (text, Backspace, Delete, a caret key, a paste, a copy, an
//! input method's commit, an insert of assistive technology into the
//! focused entry) always waits, and is given in order: it is relative,
//! and applies to the value the host holds when it is given. A key that
//! moves (an arrow, Tab) waits the same way. One exception, not fixed
//! yet: an insert of assistive technology into another entry, kept until
//! a frame shows that entry focused, is lost if the window's focus
//! changes first ([`Surface::invalidate`]). A key that acts ([`Acting`]:
//! Enter outside a text area, the row menu's Enter, Primary+Enter, a key
//! the screen binds to a command) waits only while all of these hold,
//! checked when it is typed and again when it is given (MUI-052: show,
//! then act):
//!
//! - everything waiting before it is an edit, and nothing but edits was
//!   taken since the last frame presented: no key moved the focus, the
//!   zone or the row menu the person saw;
//! - no row menu is open or opening;
//! - it aims at the same target as in the frame on screen ([`Aim`]): the
//!   same kind (choice, row, OK, Back, command), the same ID, label and
//!   enabled state; nothing is a target too. For Enter and Primary+Enter,
//!   the choice the frame marks as the answer (KG-07, the dot: the row
//!   its accessibility tree gives as selected) is the same too, read from
//!   the frame on screen when the key is typed and from the frame
//!   presented when it is given, since the state keys act on has no tree
//!   before its frame is drawn.
//!
//! Otherwise it is dropped. Dropped when typed, it gives
//! [`Input::Refused`], as the gate gave it, which the application can
//! tell the person, or [`Input::Ignored`] when it was typed behind keys
//! that wait; dropped when given, it gives nothing. So Down then Enter on
//! a table, the Enter typed before the frame of the host's answer to
//! Down, drops the Enter: Down is no edit, and moved the focus off the
//! row the frame on screen shows. The next Enter opens the row now
//! shown.
//!
//! An event that means nothing (Control, Shift or AltGr alone: no key, no
//! command, no text), and the auto-repeat of a key that does not repeat
//! (a held Enter), never wait: they would only stand before a key that
//! acts as keys that are not edits.
//!
//! So "x" then Enter, with Send already enabled, selects Send on the frame
//! of the answer to "x"; but "x" then Primary+Enter, when "x" is what
//! enables Send, is dropped: the frame then shows Send enabled, and the
//! next press sends. A held key's auto-repeat does not wait while the
//! same key already waits, during a paste too, so that a held key never
//! runs ahead of the frames: once it is released, at most one more step
//! remains.
//!
//! The host moving the focus or the screen meanwhile (a revision that
//! disables or removes the area, say) drops the rest of a paste and
//! everything waiting: typed for where the focus was, they would go to
//! whatever has it now. The focus the waiting keys move themselves (Tab)
//! is theirs. A revision that closes the row menu moves the focus out of
//! it, whatever row keeps it: a key typed for that menu does nothing
//! (MUI-068 CM-13). An insert of assistive technology into another
//! entry, which moves the focus there and waits for a frame showing it
//! focused ([`Surface::run_queued`]), counts as waiting: what is typed
//! after it waits behind it.

use std::collections::VecDeque;

use manyui_core::{Choice, Document, Shortcut, StandardCommand, Widget};
use manyui_gate::Controller as _;
use manyui_raster::{
    standard_key, GateError, KeyPlatform, RasterController, RasterKey, RasterPage, Target,
};

use super::{Input, Surface};
use crate::access::AccessAction;
use crate::keys::{CommandKey, Key, KeyEvent};

/// At most this many keys, input method commits and inserts of assistive
/// technology wait: more than anyone types while a paste arrives, a frame
/// per 64 KiB. Past it, what is typed does nothing.
pub(super) const MAX_WAITING: usize = 1024;

/// Something typed that waits for the frame it may act on.
#[derive(Clone, Debug)]
pub(super) enum Waiting {
    /// A key: `edit` when it edits the focused text entry or area, and
    /// when it acts, how and what it aimed at in the frame on screen.
    Key {
        event: KeyEvent,
        edit: bool,
        acts: Option<Acts>,
    },
    /// An input method's text, an edit.
    Commit(String),
    /// An insert of assistive technology into the node `key`: an edit
    /// when that node is the focused entry, else a move of the focus.
    Access {
        key: String,
        action: AccessAction,
        edit: bool,
    },
}

impl Waiting {
    /// Whether it is an edit, which moves no focus.
    fn edits(&self) -> bool {
        match self {
            Self::Key { edit, .. } | Self::Access { edit, .. } => *edit,
            Self::Commit(_) => true,
        }
    }

    /// Whether it is the key `event` names: the same key, command and text.
    fn is_key(&self, event: &KeyEvent) -> bool {
        matches!(
            self,
            Self::Key { event: waiting, .. }
                if waiting.key == event.key
                    && waiting.command == event.command
                    && waiting.text == event.text
        )
    }
}

/// The rest of a paste into a text area (MUI-059 TA-13): the inserts
/// `paste_keys` cut it into that are not given yet, for that area of that
/// screen only.
#[derive(Debug)]
pub(super) struct Paste {
    pub(super) screen: String,
    pub(super) widget: String,
    pub(super) rest: VecDeque<RasterKey>,
}

/// Where the focus is in the state keys act on: the screen, then the
/// focused text entry or area, else the focused choice and row, and
/// whether the row menu is open. The host moving it drops what waits.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct FocusMark {
    screen: Option<String>,
    entry: Option<String>,
    choice: Option<String>,
    item: Option<(String, String)>,
    /// The row menu is open: a revision closing it moves the focus out of
    /// it, whatever row keeps it (CM-13).
    menu: bool,
}

/// How a key that waits acts, and on what, in the frame on screen when
/// it was typed.
#[derive(Clone, Debug)]
pub(super) struct Acts {
    acting: Acting,
    aim: Aim,
    /// For Enter and Primary+Enter, the choice that frame marks as the
    /// answer ([`Surface::answering`]).
    answer: Option<String>,
}

/// How a key acts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Acting {
    /// Enter outside a text area: on the focused choice, row, OK or Back,
    /// in a text entry the screen's OK, in the open row menu its entry.
    Enter,
    /// Primary+Enter: the screen's OK (MUI-059 TA-23).
    PrimaryEnter,
    /// A key the screen binds to a command (MUI-068).
    Command(CommandKey),
}

/// What a key that acts acts on in one state: compared between the frame
/// the person saw when typing it and the state it is given on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Aim {
    /// Nothing: no focus, or a key that gives nothing there.
    Nothing,
    /// A choice, with its label and whether it is enabled.
    Choice {
        id: String,
        label: String,
        enabled: bool,
    },
    /// A row or tile, with its cells or label.
    Row {
        widget: String,
        item: String,
        label: Vec<String>,
    },
    /// OK, on the list's cursor, or without one the first choice.
    Ok(Box<Aim>),
    /// Back.
    Back,
    /// A text entry, where Enter is the screen's OK when it has one, on
    /// the list's cursor.
    Entry {
        id: String,
        ok: bool,
        cursor: Box<Aim>,
    },
    /// A splitter, a layout region or the open menu's box.
    Other(Target),
    /// A command key: the focused row, and what the screen binds the key
    /// to, action, item command or standard command.
    Commands {
        row: Box<Aim>,
        actions: Vec<Aim>,
        items: Vec<CommandMark>,
        standards: Vec<StandardMark>,
    },
}

/// An item command of the focused row's widget, as declared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CommandMark {
    id: String,
    label: String,
    enabled: bool,
    destructive: bool,
    applies: bool,
    shortcut: Option<Shortcut>,
}

/// A standard command declared by a widget.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct StandardMark {
    widget: String,
    command: StandardCommand,
    enabled: bool,
    shortcut: Option<Shortcut>,
}

/// What the keys that act aim at in one state of the controller and its
/// document: the frame on screen's, kept when it is presented, or the
/// state keys act on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ActView {
    /// What Enter acts on.
    focus: Aim,
    /// The list's cursor, which OK selects, or without one the first
    /// choice, which OK puts it on.
    cursor: Aim,
    /// The screen has OK.
    ok: bool,
    /// It holds a masked field: Primary+Enter gives nothing (MK-06).
    masked: bool,
    /// The focused row or tile.
    row: Aim,
    /// The row menu is open.
    menu: bool,
    /// Each action's shortcut, and its choice.
    actions: Vec<(Shortcut, Aim)>,
    /// The item commands of the focused row's widget.
    items: Vec<CommandMark>,
    /// Every standard command declared.
    standards: Vec<StandardMark>,
}

impl ActView {
    fn of(document: &Document, controller: &RasterController) -> Self {
        let choices = document.choice_screen().choices;
        let choice = |choice: Option<&Choice>| {
            choice.map_or(Aim::Nothing, |choice| Aim::Choice {
                id: choice.id.clone(),
                label: choice.label.clone(),
                enabled: choice.enabled,
            })
        };
        let find = |id: &str| choices.iter().find(|choice| choice.id == id);
        // Without a cursor, OK puts it on the first choice, if enabled.
        let cursor = choice(
            controller
                .focused_choice()
                .and_then(find)
                .or(choices.first()),
        );
        let focused_item = controller.focused_item();
        let row = focused_item.map_or(Aim::Nothing, |(widget, item)| Aim::Row {
            widget: widget.to_owned(),
            item: item.to_owned(),
            label: item_label(document, widget, item),
        });
        let ok = document.has_ok();
        let focus = match controller.focus() {
            None => Aim::Nothing,
            Some(Target::Row(index) | Target::Button(index)) => choice(choices.get(index)),
            Some(Target::Ok) => Aim::Ok(Box::new(cursor.clone())),
            Some(Target::Back) => Aim::Back,
            Some(Target::Item { .. }) => row.clone(),
            Some(Target::Entry { .. }) => Aim::Entry {
                id: controller.focused_entry().unwrap_or_default().to_owned(),
                ok,
                cursor: Box::new(cursor.clone()),
            },
            Some(other) => Aim::Other(other),
        };
        let items = focused_item.map_or_else(Vec::new, |(widget, item)| {
            document
                .item_commands(widget)
                .iter()
                .map(|command| CommandMark {
                    id: command.id.clone(),
                    label: command.label.clone(),
                    enabled: command.enabled,
                    destructive: command.destructive,
                    applies: document.command_applies(widget, item, &command.id),
                    shortcut: command.shortcut,
                })
                .collect()
        });
        let standards = document
            .standard_command_marks()
            .iter()
            .flat_map(|(widget, declared)| {
                declared.iter().map(move |declared| StandardMark {
                    widget: widget.clone(),
                    command: declared.command,
                    enabled: declared.enabled,
                    shortcut: declared.shortcut,
                })
            })
            .collect();
        let actions = document
            .shortcuts()
            .iter()
            .map(|(id, shortcut)| (*shortcut, choice(find(id))))
            .collect();
        Self {
            focus,
            cursor,
            ok,
            masked: document.has_secret_entry(),
            row,
            menu: controller.menu_target().is_some(),
            actions,
            items,
            standards,
        }
    }

    /// What a key acting as `acting` aims at here, on `platform`.
    fn aim(&self, acting: Acting, platform: KeyPlatform) -> Aim {
        match acting {
            Acting::Enter => self.focus.clone(),
            Acting::PrimaryEnter if self.ok && !self.masked => {
                Aim::Ok(Box::new(self.cursor.clone()))
            }
            Acting::PrimaryEnter => Aim::Nothing,
            Acting::Command(command) => {
                let (actions, items, standards) = match command {
                    CommandKey::Shortcut(shortcut) => (
                        self.actions
                            .iter()
                            .filter(|(bound, _)| *bound == shortcut)
                            .map(|(_, aim)| aim.clone())
                            .collect(),
                        self.items
                            .iter()
                            .filter(|command| command.shortcut == Some(shortcut))
                            .cloned()
                            .collect(),
                        self.standards
                            .iter()
                            .filter(|declared| {
                                declared.shortcut == Some(shortcut)
                                    || standard_key(platform, declared.command) == Some(shortcut)
                            })
                            .cloned()
                            .collect(),
                    ),
                    CommandKey::Standard(standard) => (
                        Vec::new(),
                        Vec::new(),
                        self.standards
                            .iter()
                            .filter(|declared| declared.command == standard)
                            .cloned()
                            .collect(),
                    ),
                    _ => (Vec::new(), Vec::new(), Vec::new()),
                };
                Aim::Commands {
                    row: Box::new(self.row.clone()),
                    actions,
                    items,
                    standards,
                }
            }
        }
    }
}

/// The cells of the row `item` of the tree or table `widget`, or the
/// label and detail of that tile.
fn item_label(document: &Document, widget: &str, item: &str) -> Vec<String> {
    document
        .entries()
        .into_iter()
        .find_map(|entry| match entry.widget {
            Widget::Tree { id, rows, .. } if id == widget => rows
                .iter()
                .find(|row| row.id == item)
                .map(|row| row.cells.clone()),
            Widget::Table { id, rows, .. } if id == widget => rows
                .iter()
                .find(|row| row.id == item)
                .map(|row| row.cells.clone()),
            Widget::Tiles { id, tiles, .. } if id == widget => {
                tiles.iter().find(|tile| tile.id == item).map(|tile| {
                    [tile.label.clone(), tile.detail.clone()]
                        .into_iter()
                        .flatten()
                        .collect()
                })
            }
            _ => None,
        })
        .unwrap_or_default()
}

impl Surface {
    /// Where the focus is in the state keys act on ([`FocusMark`]).
    pub(super) fn focus_mark(&self) -> FocusMark {
        let screen = self.document().map(|d| d.screen_id().to_owned());
        let entry = self.entry.clone();
        let (choice, item) = if entry.is_some() {
            (None, None)
        } else {
            let choice = self.focused_choice().map(str::to_owned);
            let item = self
                .focused_item()
                .map(|(widget, item)| (widget.to_owned(), item.to_owned()));
            (choice, item)
        };
        FocusMark {
            screen,
            entry,
            choice,
            item,
            menu: self.menu,
        }
    }

    /// What the keys that act aim at in the state keys act on.
    pub(super) fn state_view(&mut self) -> Option<ActView> {
        let gate = self.gate.as_mut()?;
        let mut view = None;
        let _ = gate.draw(|draft| -> Result<(RasterPage, ()), ()> {
            let document = draft.document();
            view = Some(ActView::of(document, draft.controller()));
            Err(())
        });
        view
    }

    /// Drop the rest of a paste and everything waiting behind it.
    pub(super) fn drop_waiting(&mut self) {
        self.pasting = None;
        self.waiting.clear();
        self.waiting_focus = None;
    }

    /// Whether keys wait: the inserts of a paste into a text area are still
    /// to be given, or keys, input method commits or inserts of assistive
    /// technology typed during a paste or before a frame was on screen
    /// still wait. What is typed now waits behind them.
    ///
    /// An insert of assistive technology into another entry, which moved
    /// the focus there and is given once a frame shows it focused
    /// ([`Surface::run_queued`]), counts as waiting: a key typed meanwhile
    /// waits behind it, and would otherwise drop it.
    pub(super) fn keys_wait(&self) -> bool {
        self.pasting.is_some() || !self.waiting.is_empty() || self.insert_queued()
    }

    /// Whether an insert of assistive technology waits for a frame that
    /// shows its entry focused ([`Surface::run_queued`]).
    fn insert_queued(&self) -> bool {
        matches!(self.queued, Some((_, AccessAction::Insert(_))))
    }

    /// Whether `event` edits the focused text entry or area: text,
    /// Backspace, Delete, a caret key, Primary+V, Primary+C.
    fn edits(&self, event: &KeyEvent) -> bool {
        if self.area {
            self.keys.accept_area_edit(event).is_some()
        } else {
            self.entry.is_some() && self.keys.accept_edit(&event.clone().unshifted()).is_some()
        }
    }

    /// How `event`, given now, acts ([`Acting`]); `None` for a key that
    /// edits or moves: a field's edit, a letter the screen does not bind,
    /// an arrow, Tab, the menu key.
    pub(super) fn acting(&self, event: &KeyEvent) -> Option<Acting> {
        if self.edits(event) {
            return None;
        }
        let event = event.clone().unshifted();
        if let Some(command) = self.keys.accept_command(&event) {
            if command != CommandKey::Menu && self.screen_binds(command) {
                return Some(Acting::Command(command));
            }
        }
        match self.keys.accept(&event) {
            Some(Key::PrimaryEnter) => Some(Acting::PrimaryEnter),
            Some(Key::Activate) if !self.area => Some(Acting::Enter),
            _ => None,
        }
    }

    /// `event`, a key taken while keys wait or refused before a frame is
    /// on screen: it waits, unless it means nothing (a modifier alone), is
    /// the auto-repeat of a key that does not repeat (a held Enter) or of
    /// a key that already waits, which do nothing, or is a key that acts
    /// and may not wait ([`Self::aim_to_wait`]), which gives `dropped`.
    pub(super) fn wait_key(&mut self, event: KeyEvent, dropped: Input) -> Input {
        if event.key.is_none() && event.command.is_none() && event.text.is_none() {
            return Input::Ignored;
        }
        // The frame on screen shows the row menu open, and a revision not
        // presented yet closed it: the key was meant for that menu, and
        // does nothing (CM-13). After the person's own key that closed it
        // (Escape), the next ones are theirs.
        let shown_menu = self.shown_view.as_ref().is_some_and(|view| view.menu);
        if shown_menu && !self.menu && !self.moved_unseen {
            return dropped;
        }
        let edit = self.edits(&event);
        if event.repeat && !edit && !event.key.is_some_and(Key::repeats) {
            return Input::Ignored;
        }
        if event.repeat && self.waiting.iter().any(|waiting| waiting.is_key(&event)) {
            return Input::Ignored;
        }
        let acts = match self.acting(&event) {
            None => None,
            Some(acting) => match self.aim_to_wait(acting) {
                Some(aim) => Some(Acts {
                    acting,
                    aim,
                    answer: self.answer_for(acting),
                }),
                None => return dropped,
            },
        };
        self.wait(Waiting::Key { event, edit, acts })
    }

    /// The choice the frame on screen marks as the answer of OK and of
    /// Enter in a text entry (KG-07, the dot): the one its accessibility
    /// tree gives as selected.
    fn answering(&self) -> Option<String> {
        self.access.as_ref()?.nodes().iter().find_map(|node| {
            let id = node.key.strip_prefix("choice:")?;
            (node.selected == Some(true)).then(|| id.to_owned())
        })
    }

    /// [`Self::answering`] for a key acting as `acting`: Enter and
    /// Primary+Enter only, which OK's answer changes.
    fn answer_for(&self, acting: Acting) -> Option<String> {
        match acting {
            Acting::Enter | Acting::PrimaryEnter => self.answering(),
            Acting::Command(_) => None,
        }
    }

    /// An insert of assistive technology into `key`, waiting as typed
    /// text does: an edit when into the focused entry.
    pub(super) fn wait_access(&mut self, key: &str, action: AccessAction) -> Input {
        let widget = key.strip_prefix("widget:");
        let edit = widget.is_some() && widget == self.entry.as_deref();
        self.wait(Waiting::Access {
            key: key.to_owned(),
            action,
            edit,
        })
    }

    /// What a key acting as `acting` aims at in the frame on screen, when
    /// it may wait: only edits wait before it and were taken since that
    /// frame, no row menu is open there or in the state keys act on, and
    /// the state keys act on aims it at the same. `None` otherwise.
    fn aim_to_wait(&mut self, acting: Acting) -> Option<Aim> {
        if self.moved_unseen || self.menu || !self.waiting.iter().all(Waiting::edits) {
            return None;
        }
        let platform = self.platform.key_platform();
        let shown = self.shown_view.as_ref().filter(|view| !view.menu)?;
        let aim = shown.aim(acting, platform);
        let now = self.state_view().filter(|view| !view.menu)?;
        (now.aim(acting, platform) == aim).then_some(aim)
    }

    /// Whether `event`, which waited, may be given now: if it acts now, it
    /// acted as it does when typed, aimed at what it aims at now, nothing
    /// but edits was taken since the frame presented, no row menu is open,
    /// and the frame presented, the state's, marks the same answer as the
    /// frame it was typed on.
    fn still_aims(&mut self, event: &KeyEvent, acts: Option<&Acts>) -> bool {
        let Some(acting) = self.acting(event) else {
            return acts.is_none();
        };
        let Some(acts) = acts else {
            return false;
        };
        if acting != acts.acting || self.moved_unseen || self.menu {
            return false;
        }
        if self.answer_for(acting) != acts.answer {
            return false;
        }
        let platform = self.platform.key_platform();
        self.state_view()
            .filter(|view| !view.menu)
            .is_some_and(|view| view.aim(acting, platform) == acts.aim)
    }

    /// `waiting` behind what waits already; nothing past [`MAX_WAITING`].
    pub(super) fn wait(&mut self, waiting: Waiting) -> Input {
        if self.waiting.is_empty() {
            self.waiting_focus = Some(self.focus_mark());
        }
        if self.waiting.len() < MAX_WAITING {
            self.waiting.push_back(waiting);
        }
        // A next frame, and with it the next release.
        self.redraw = true;
        Input::Ignored
    }

    /// The next insert of a paste into a text area, while that area of
    /// that screen has the focus; `None` when no insert is to be given.
    /// When the focus or the screen changed, the rest is dropped with
    /// everything waiting behind it; when an insert was not taken, the
    /// rest is dropped, since given after it, it would not follow the text
    /// before it.
    pub(super) fn next_paste(&mut self) -> Option<Input> {
        let mut paste = self.pasting.take()?;
        let screen = self.document().map(Document::screen_id);
        let focused = self.area
            && self.entry.as_deref() == Some(paste.widget.as_str())
            && screen == Some(paste.screen.as_str());
        if !focused {
            self.drop_waiting();
            return None;
        }
        let key = paste.rest.pop_front()?;
        let input = self.handle(key);
        if matches!(input, Input::Entry(_)) && !paste.rest.is_empty() {
            self.pasting = Some(paste);
        }
        Some(input)
    }

    /// What waits, in order, until one gives something: after one that
    /// gives nothing there (Primary+V held down, or a key dropped), the
    /// next is given in the same call. One the gate refuses before a frame
    /// is on screen waits for it. A composition begun since does not hold
    /// back a key typed before it.
    pub(super) fn next_waiting(&mut self) -> Input {
        if self.insert_queued() {
            // The insert into another entry first, where it moved the
            // focus: what was typed after it is for that entry.
            let input = self.run_queued();
            if input != Input::Ignored {
                return input;
            }
        }
        if self.waiting.is_empty() {
            return Input::Ignored;
        }
        if self.waiting_focus.as_ref() != Some(&self.focus_mark()) {
            // The host moved the focus or the screen: typed for where it
            // was, the rest would go elsewhere.
            self.drop_waiting();
            return Input::Ignored;
        }
        while let Some(waiting) = self.waiting.pop_front() {
            let again = waiting.clone();
            let input = match waiting {
                Waiting::Key { event, acts, .. } => {
                    let composing = self.keys.composing();
                    self.keys.set_composing(false);
                    let input = if self.still_aims(&event, acts.as_ref()) {
                        self.key_now(event)
                    } else {
                        Input::Ignored
                    };
                    self.keys.set_composing(composing);
                    input
                }
                Waiting::Commit(text) => self.commit_now(&text),
                Waiting::Access { key, action, .. } => self.access_action_now(&key, action),
            };
            if input == Input::Refused(GateError::NotOnScreen) {
                // Given before a frame is on screen: it waits for it.
                self.waiting.push_front(again);
                return Input::Ignored;
            }
            // Where this one left the focus is the queue's own.
            self.waiting_focus = Some(self.focus_mark());
            if input != Input::Ignored {
                return input;
            }
        }
        self.waiting_focus = None;
        Input::Ignored
    }
}
