// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! The window's accessibility, through AccessKit (MUI-053, stage 5).
//!
//! `manyui-raster` builds a toolkit-independent tree with every frame it
//! draws ([`manyui_raster::AccessTree`]). The [`Surface`](crate::Surface)
//! keeps it with the frame and publishes it only once that frame is
//! presented, as it does with the frame's pointer targets
//! ([`Surface::accessibility`](crate::Surface::accessibility)).
//! [`AccessBridge`] maps that tree to an AccessKit [`TreeUpdate`], which
//! the window gives to `accesskit_winit` after each presented frame: AT-SPI
//! on Linux.
//!
//! What assistive technology asks ([`ActionRequest`]) comes back as an
//! [`AccessAction`] on a node's key, which
//! [`Surface::access_action`](crate::Surface::access_action) turns into the
//! keys a pointer would give, through the same gate: nothing acts on a
//! frame not presented.
//!
//! Only public documents reach the tree: a masked field says it is masked
//! and how many characters it holds, never its content, and takes no
//! action (MUI-047).
//!
//! A text entry (MUI-048 §5) is an editable `TextInput`, invalid while the
//! host gives it an error (kept in its description): a collapsed
//! `SetTextSelection` moves its caret ([`AccessAction::SetCaret`]) and
//! `ReplaceSelectedText` inserts at its caret ([`AccessAction::Insert`]),
//! both through the gate as keys are. `SetValue` is refused: the host owns
//! the value.
//!
//! A text area (MUI-059 stage 1) is an editable `MultilineTextInput` alike,
//! with one text run per logical line, each but the last ending with its
//! LF, and the caret as a collapsed text selection in the run of its line.
//! A run whose text, direction, language and bounds are those given last
//! is left out of the next update, which AccessKit keeps as it was: an
//! edit sends the lines it changed, not the whole value again. Not given
//! yet: one run per visual row, and each character's place and width and
//! the word starts, which `manyui-raster` does not publish; a screen
//! reader's line is then a logical line, and each run's bounds are the
//! area's box.
//!
//! Instruments (MUI-056) are mapped with what the document drawn says of
//! them ([`Instruments`]): see [`instrument`].
//!
//! The screen's language and base direction ([`Locale`]) are set on the
//! nodes, and each text entry is given a text run with its direction
//! (MUI-057): see [`text`] for what of them reaches AT-SPI.
//!
//! The row menu (MUI-068 CM-18, MK-21 to MK-23): an open menu is a `Menu`
//! of `MenuItem`s, each disabled where it cannot be chosen, with its
//! keyboard shortcut, also said in its description, since AT-SPI gives
//! every action an empty key binding (`accesskit_atspi_common` 0.21.2,
//! MK-22); the focus is in the menu while it is open, and a click on an
//! item chooses it through the same gate as Enter. Why a revision closed
//! a menu is a polite `Status`, said once. An action's shortcut is its
//! node's keyboard shortcut too, and a row or tile with a menu takes
//! `ShowContextMenu`, which opens it as the Menu key does ([`Commands`]).
//!
//! Layout regions (MUI-070 §7): each region is a landmark named by its
//! label, `Toolbar`, `Navigation`, `Main` or `Complementary`, never with a
//! role description, which the pinned AT-SPI adapter would turn into
//! `Extended` (LR-33, LR-34a); that adapter gives every landmark role one
//! AT-SPI `Landmark` without `xml-roles`, so a person tells them apart by
//! name. The footer is a `Group` named by `Labels::status`, not a
//! landmark, and the region bar a `Group` of buttons. Each splitter is a
//! vertical `Splitter` (AT-SPI `Separator`) whose numeric value is its
//! region's width in logical pixels, with its least and greatest width
//! and its step, and which takes `SetValue`, `Increment` and `Decrement`
//! ([`AccessAction::SetValue`], [`AccessAction::Increment`],
//! [`AccessAction::Decrement`], LR-30); AT-SPI reaches `SetValue` through
//! its Value interface.

use std::collections::{HashMap, HashSet};

use accesskit::{
    Action, ActionData, ActionRequest, Invalid, Live, Node, NodeId, Orientation, Rect,
    Role as AkRole, SortDirection, Toggled, TreeId, TreeInfo, TreeUpdate,
};
use manyui_raster::{AccessNode, AccessTree, Role};

pub mod commands;
pub mod instrument;
pub mod text;

pub use commands::Commands;
pub use instrument::Instruments;
pub use text::Locale;

/// The key of the window node, root of every tree.
const WINDOW: &str = "window";

/// What assistive technology asked of a node, in the terms of the surface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccessAction {
    /// Focus it, as a pointer press does.
    Focus,
    /// Press it: a button, a choice, a row or the selected tile, as Enter
    /// on it once it has the focus.
    Click,
    /// Expand a collapsed tree row, as its expander does.
    Expand,
    /// Collapse an expanded tree row, as its expander does.
    Collapse,
    /// Bring it into view: it takes the focus, which the controller scrolls
    /// into view.
    ScrollIntoView,
    /// Put a text entry's caret here, in Unicode scalar values into its
    /// value: a collapsed text selection (MUI-048 §5), as a press at that
    /// place does (`CaretMove::To`, bound to the revision shown).
    SetCaret(u32),
    /// Insert this text at a text entry's caret: a replacement of the
    /// empty selection a caret is (MUI-048 §5), as typing it does.
    Insert(String),
    /// Open the menu of a row or tile (MUI-068 MK-23), as the Menu key
    /// does on it once it has the focus.
    ShowContextMenu,
    /// Give a splitter's region this width, in logical pixels (MUI-070
    /// LR-30): clamped to the splitter's bounds, it gives a split intent.
    SetValue(u16),
    /// Widen a splitter's region by one step (LR-30).
    Increment,
    /// Narrow a splitter's region by one step (LR-30).
    Decrement,
}

/// The words the bridge adds to what the document says, in the host's
/// language: a tree row's state and level, which AccessKit's AT-SPI
/// adapter (`accesskit_atspi_common` 0.21) does not pass on from its own
/// properties, so they are also said in the row's description; and what
/// an instrument shows by shape (MUI-056, [`instrument`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessLabels {
    /// An expandable row that is expanded.
    pub expanded: String,
    /// An expandable row that is collapsed.
    pub collapsed: String,
    /// Before a row's level, from 1: "level" gives "level 2".
    pub level: String,
    /// Between the parts of a description.
    pub separator: String,
    /// An instrument's value drawn in one of the host's `Normal` ranges.
    pub normal_range: String,
    /// … in a `Warning` range.
    pub warning_range: String,
    /// … in an `Alarm` range.
    pub alarm_range: String,
    /// An LED or a stack light tier that is on.
    pub on: String,
    /// … that is off.
    pub off: String,
    /// A stack light tier that blinks.
    pub blinking: String,
    /// Before a KPI tile's difference from its target.
    pub from_target: String,
    /// Between a tier's or a bar's label and its state or value.
    pub colon: String,
}

impl AccessLabels {
    /// "expanded", "collapsed", "level n"; "in the normal range", "on",
    /// "blinking", "from target", …
    #[must_use]
    pub fn english() -> Self {
        Self {
            expanded: "expanded".into(),
            collapsed: "collapsed".into(),
            level: "level".into(),
            separator: ", ".into(),
            normal_range: "in the normal range".into(),
            warning_range: "in the warning range".into(),
            alarm_range: "in the alarm range".into(),
            on: "on".into(),
            off: "off".into(),
            blinking: "blinking".into(),
            from_target: "from target".into(),
            colon: ": ".into(),
        }
    }

    /// « déplié », « replié », « niveau n » ; « dans la plage normale »,
    /// « allumé », « clignotant », « écart à la cible », …
    #[must_use]
    pub fn french() -> Self {
        Self {
            expanded: "déplié".into(),
            collapsed: "replié".into(),
            level: "niveau".into(),
            separator: ", ".into(),
            normal_range: "dans la plage normale".into(),
            warning_range: "dans la plage d’avertissement".into(),
            alarm_range: "dans la plage d’alarme".into(),
            on: "allumé".into(),
            off: "éteint".into(),
            blinking: "clignotant".into(),
            from_target: "écart à la cible".into(),
            colon: "\u{a0}: ".into(),
        }
    }
}

impl Default for AccessLabels {
    fn default() -> Self {
        Self::english()
    }
}

/// Maps the trees of presented frames to AccessKit, with node IDs stable
/// across frames for the same key (widget, item, choice).
#[derive(Debug)]
pub struct AccessBridge {
    title: String,
    labels: AccessLabels,
    ids: HashMap<String, NodeId>,
    keys: HashMap<NodeId, String>,
    /// The text runs of the last tree given: no action is taken on them.
    runs: HashSet<NodeId>,
    /// Each enabled text entry or text area of the last tree given: its
    /// text runs, each with the caret at its start, in scalar values, and
    /// its text (public, MUI-048, MUI-059), to read a caret set by
    /// assistive technology.
    entries: HashMap<NodeId, Vec<(NodeId, u32, String)>>,
    /// The text runs of text areas given in the last updates, as given:
    /// one the same is left out of the next update (MUI-059).
    sent: HashMap<NodeId, SentRun>,
    /// The rows and tiles of the last tree given that have a menu
    /// (MUI-068 MK-23): only they take `ShowContextMenu`.
    menus: HashSet<NodeId>,
    /// The splitters of the last tree given (MUI-070 LR-30): only they
    /// take `SetValue`, `Increment` and `Decrement`.
    adjustable: HashSet<NodeId>,
    next: u64,
}

impl AccessBridge {
    /// A bridge for a window titled `title` (public text): the window's
    /// name until a frame is presented.
    #[must_use]
    pub fn new(title: &str) -> Self {
        Self {
            title: title.to_owned(),
            labels: AccessLabels::english(),
            ids: HashMap::new(),
            keys: HashMap::new(),
            runs: HashSet::new(),
            entries: HashMap::new(),
            sent: HashMap::new(),
            menus: HashSet::new(),
            adjustable: HashSet::new(),
            next: 0,
        }
    }

    /// Give every node in the next update, the text areas' runs included,
    /// even those unchanged: when assistive technology asks for the first
    /// tree, or no longer reads the updates (the window does).
    pub fn forget_sent(&mut self) {
        self.sent.clear();
    }

    /// Say tree rows' state and level with `labels` from the next update.
    pub fn set_labels(&mut self, labels: AccessLabels) {
        self.labels = labels;
    }

    /// The whole tree of the frame presented, or the window alone when
    /// none is (`None`, or a tree without nodes: the background is shown).
    /// Every update is whole, the tree and its focus, but for the runs of
    /// text areas left as they were given last ([`Self::forget_sent`]). Instruments are
    /// groups saying their value text: [`Self::update_with`] says more.
    pub fn update(&mut self, tree: Option<&AccessTree>) -> TreeUpdate {
        self.update_with(tree, None)
    }

    /// As [`Self::update`], with the instruments of the document that
    /// frame was drawn from ([`crate::Surface::instruments`]): each is
    /// given a role, its numbers and, in its description, what its
    /// drawing shows by shape ([`instrument`]).
    pub fn update_with(
        &mut self,
        tree: Option<&AccessTree>,
        instruments: Option<&Instruments>,
    ) -> TreeUpdate {
        self.update_with_locale(tree, instruments, None)
    }

    /// As [`Self::update_with`], with the language and base direction of
    /// the document that frame was drawn from ([`crate::Surface::locale`],
    /// MUI-057): the language on every node, the base direction on the
    /// window. Text entries get their text run either way, in the
    /// direction of their first strong character, else the base direction
    /// (left to right without a locale).
    pub fn update_with_locale(
        &mut self,
        tree: Option<&AccessTree>,
        instruments: Option<&Instruments>,
        locale: Option<&Locale>,
    ) -> TreeUpdate {
        self.update_with_commands(tree, instruments, locale, None)
    }

    /// As [`Self::update_with_locale`], with the commands of the document
    /// that frame was drawn from ([`crate::Surface::commands`], MUI-068):
    /// each action's shortcut, and `ShowContextMenu` on each row or tile
    /// with a menu (MK-21, MK-23). Without them, only the shortcuts the
    /// tree itself holds, those of an open menu's items, are given.
    pub fn update_with_commands(
        &mut self,
        tree: Option<&AccessTree>,
        instruments: Option<&Instruments>,
        locale: Option<&Locale>,
        commands: Option<&Commands>,
    ) -> TreeUpdate {
        let nodes = tree.map_or(&[][..], AccessTree::nodes);
        let root = self.id(WINDOW);
        if nodes.is_empty() {
            self.runs.clear();
            self.entries.clear();
            self.sent.clear();
            self.menus.clear();
            self.adjustable.clear();
            self.keep(&[WINDOW]);
            let mut window = Node::new(AkRole::Window);
            window.set_label(self.title.clone());
            return TreeUpdate {
                nodes: vec![(root, window)],
                tree: Some(tree_info(root)),
                tree_id: TreeId::ROOT,
                focus: root,
            };
        }
        let ids: Vec<NodeId> = nodes.iter().map(|node| self.id(&node.key)).collect();
        // AccessKit reads the size of a set on its container: the parent
        // of the items with a position.
        let mut set_sizes: Vec<Option<usize>> = vec![None; nodes.len()];
        for (parent, node) in nodes.iter().enumerate() {
            let size = node
                .children
                .iter()
                .find_map(|child| nodes.get(*child)?.position.map(|(_, size)| size));
            set_sizes[parent] = size;
        }
        let fallback = Locale::default();
        let text = locale.unwrap_or(&fallback);
        let mut update = Vec::with_capacity(nodes.len());
        let mut keys: Vec<String> = nodes.iter().map(|node| node.key.clone()).collect();
        let mut runs = Vec::new();
        let mut run_ids = Vec::new();
        let mut entries = HashMap::new();
        let mut sent = HashMap::new();
        let mut menus = HashSet::new();
        let mut adjustable = HashSet::new();
        for (index, node) in nodes.iter().enumerate() {
            let shortcut = node
                .keyboard_shortcut
                .as_deref()
                .or_else(|| commands.and_then(|commands| commands.shortcut(&node.key)));
            let mut out = map_node(node, instruments, &self.labels, shortcut);
            let menu = commands.is_some_and(|commands| commands.has_menu(&node.key));
            if menu && node.actions.focus {
                // Opened as the Menu key opens it (MK-23); never on a row
                // under an open menu, which has no action (CM-17).
                out.add_action(Action::ShowContextMenu);
                menus.insert(ids[index]);
            }
            if node.actions.adjust && node.value_range.is_some() {
                adjustable.insert(ids[index]);
            }
            if let Some(size) = set_sizes[index] {
                out.set_size_of_set(size);
            }
            let mut children: Vec<NodeId> = node
                .children
                .iter()
                .filter_map(|child| ids.get(*child).copied())
                .collect();
            if node.role == Role::TextInput {
                // Its text run, after its children, under a key no raster
                // node has.
                let key = format!("text-run:{}", node.key);
                let run = self.id(&key);
                let value = node.value.as_deref().unwrap_or_default();
                let mut run_node = text::run(value, text.text_direction(value), out.bounds());
                if let Some(language) = locale.and_then(Locale::language) {
                    run_node.set_language(language);
                }
                if let Some(caret) = node.caret {
                    out.set_text_selection(text::caret(run, value, caret));
                }
                if editable(node) {
                    entries.insert(ids[index], vec![(run, 0, value.to_owned())]);
                }
                children.push(run);
                runs.push((run, run_node));
                run_ids.push(run);
                keys.push(key);
            }
            if node.role == Role::MultilineTextInput {
                // One run per logical line, after its children (MUI-059).
                let value = node.value.as_deref().unwrap_or_default();
                let lines = text::lines(value);
                let caret = node.caret.map(|caret| {
                    let line = lines.iter().rposition(|(start, _)| *start <= caret);
                    (line.unwrap_or(0), caret)
                });
                let language = locale.and_then(Locale::language);
                let bounds = out.bounds();
                let mut texts = Vec::with_capacity(lines.len());
                for (line, (start, line_text)) in lines.iter().enumerate() {
                    let key = format!("text-run:{}:{line}", node.key);
                    let run = self.id(&key);
                    let direction = text.text_direction(line_text);
                    let given = SentRun {
                        text: (*line_text).to_owned(),
                        direction,
                        language: language.map(str::to_owned),
                        bounds,
                    };
                    if self.sent.get(&run) != Some(&given) {
                        let mut run_node = text::run(line_text, direction, bounds);
                        if let Some(language) = language {
                            run_node.set_language(language);
                        }
                        runs.push((run, run_node));
                    }
                    sent.insert(run, given);
                    if let Some((_, caret)) = caret.filter(|(at, _)| *at == line) {
                        let offset = caret.saturating_sub(*start);
                        out.set_text_selection(text::caret(run, line_text, offset));
                    }
                    texts.push((run, *start, (*line_text).to_owned()));
                    children.push(run);
                    run_ids.push(run);
                    keys.push(key);
                }
                if editable(node) {
                    entries.insert(ids[index], texts);
                }
            }
            out.set_children(children);
            if index == 0 && out.label().is_none_or(str::is_empty) {
                out.set_label(self.title.clone());
            }
            if let Some(locale) = locale {
                if let Some(language) = locale.language() {
                    out.set_language(language);
                }
                if index == 0 {
                    out.set_text_direction(text::text_direction(locale.direction()));
                }
            }
            update.push((ids[index], out));
        }
        self.runs = run_ids.into_iter().collect();
        self.entries = entries;
        self.sent = sent;
        self.menus = menus;
        self.adjustable = adjustable;
        update.extend(runs);
        let focus = tree
            .and_then(AccessTree::focus)
            .and_then(|node| self.ids.get(&node.key).copied())
            .unwrap_or(ids[0]);
        let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
        self.keep(&keys);
        TreeUpdate {
            nodes: update,
            tree: Some(tree_info(ids[0])),
            tree_id: TreeId::ROOT,
            focus,
        }
    }

    /// The node key and action of `request`, when it is one the surface
    /// handles, on a node of the last tree given. On an enabled text entry
    /// (MUI-048 §5): a collapsed `SetTextSelection` in its text run, as
    /// [`AccessAction::SetCaret`] (a selection that is not collapsed is
    /// refused: an entry has none), and `ReplaceSelectedText` with its
    /// text, as [`AccessAction::Insert`]. `SetValue` is refused: the host
    /// owns the value. `ShowContextMenu` only on a row or tile given with
    /// it, one that has a menu ([`AccessAction::ShowContextMenu`]). On a
    /// splitter (MUI-070 LR-30), and only there, `SetValue` with a finite
    /// number, rounded to a whole logical pixel
    /// ([`AccessAction::SetValue`]), `Increment` and `Decrement`.
    #[must_use]
    pub fn request(&self, request: &ActionRequest) -> Option<(&str, AccessAction)> {
        if request.target_tree != TreeId::ROOT {
            return None;
        }
        let action = match request.action {
            Action::Focus => AccessAction::Focus,
            Action::Click => AccessAction::Click,
            Action::Expand => AccessAction::Expand,
            Action::Collapse => AccessAction::Collapse,
            Action::ScrollIntoView => AccessAction::ScrollIntoView,
            Action::SetTextSelection => self.caret_request(request)?,
            Action::ReplaceSelectedText => self.insert_request(request)?,
            Action::ShowContextMenu if self.menus.contains(&request.target_node) => {
                AccessAction::ShowContextMenu
            }
            Action::SetValue if self.adjustable.contains(&request.target_node) => {
                width_request(request)?
            }
            Action::Increment if self.adjustable.contains(&request.target_node) => {
                AccessAction::Increment
            }
            Action::Decrement if self.adjustable.contains(&request.target_node) => {
                AccessAction::Decrement
            }
            _ => return None,
        };
        if self.runs.contains(&request.target_node) {
            return None;
        }
        let key = self.keys.get(&request.target_node)?;
        Some((key.as_str(), action))
    }

    /// A collapsed text selection in a text run of the entry or area
    /// `request` targets, as the caret it puts there.
    fn caret_request(&self, request: &ActionRequest) -> Option<AccessAction> {
        let runs = self.entries.get(&request.target_node)?;
        let Some(ActionData::SetTextSelection(selection)) = &request.data else {
            return None;
        };
        if selection.anchor != selection.focus {
            return None;
        }
        let (_, start, text) = runs
            .iter()
            .find(|(run, _, _)| *run == selection.focus.node)?;
        let caret = text::caret_at(text, selection.focus.character_index);
        Some(AccessAction::SetCaret(start.saturating_add(caret)))
    }

    /// The text that `request` puts in place of the entry's empty
    /// selection, its caret.
    fn insert_request(&self, request: &ActionRequest) -> Option<AccessAction> {
        if !self.entries.contains_key(&request.target_node) {
            return None;
        }
        match &request.data {
            Some(ActionData::Value(text)) => Some(AccessAction::Insert(String::from(&**text))),
            _ => None,
        }
    }

    /// The ID of `key`, given once for as long as the key stays in the
    /// trees given.
    fn id(&mut self, key: &str) -> NodeId {
        if let Some(id) = self.ids.get(key) {
            return *id;
        }
        let id = NodeId(self.next);
        self.next += 1;
        self.ids.insert(key.to_owned(), id);
        self.keys.insert(id, key.to_owned());
        id
    }

    /// Forget the keys that are not in `keys`: a later request for them
    /// finds nothing. Their IDs are never given again.
    fn keep(&mut self, keys: &[&str]) {
        let keep: std::collections::HashSet<&str> = keys.iter().copied().collect();
        self.ids.retain(|key, _| keep.contains(key.as_str()));
        self.keys.retain(|_, key| keep.contains(key.as_str()));
    }
}

/// The width `request` gives a splitter's region: a finite number, rounded
/// to a whole logical pixel within what a width can be.
fn width_request(request: &ActionRequest) -> Option<AccessAction> {
    let Some(ActionData::NumericValue(value)) = request.data else {
        return None;
    };
    if !value.is_finite() {
        return None;
    }
    // Rounded and clamped first: the cast neither wraps nor loses a sign.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let pixels = value.round().clamp(0.0, f64::from(u16::MAX)) as u16;
    Some(AccessAction::SetValue(pixels))
}

fn tree_info(root: NodeId) -> TreeInfo {
    let mut info = TreeInfo::new(root);
    info.toolkit_name = Some("ManyUI-rs".into());
    info.toolkit_version = Some(env!("CARGO_PKG_VERSION").into());
    info
}

/// The AccessKit role of a raster role.
#[must_use]
pub fn role(role: Role) -> AkRole {
    match role {
        Role::Window => AkRole::Window,
        Role::Heading => AkRole::Heading,
        Role::Group => AkRole::Group,
        Role::Link => AkRole::Link,
        Role::Button => AkRole::Button,
        Role::ListItem | Role::Tile => AkRole::ListItem,
        Role::Progress => AkRole::ProgressIndicator,
        Role::MaskedField => AkRole::PasswordInput,
        Role::Tree => AkRole::Tree,
        Role::TreeItem => AkRole::TreeItem,
        Role::Table => AkRole::Table,
        Role::Row => AkRole::Row,
        Role::Cell => AkRole::Cell,
        Role::ColumnHeader => AkRole::ColumnHeader,
        Role::Tiles => AkRole::List,
        Role::Drawing => AkRole::Canvas,
        // Without the document's instrument: a group. The bridge makes it
        // a meter or an image from the instrument's kind.
        Role::Instrument => AkRole::Group,
        // A text entry (MUI-048), with its text run (MUI-057).
        Role::TextInput => AkRole::TextInput,
        // A text area (MUI-059), with a text run per logical line.
        Role::MultilineTextInput => AkRole::MultilineTextInput,
        // The row menu and its items (MUI-068 CM-18).
        Role::Menu => AkRole::Menu,
        Role::MenuItem => AkRole::MenuItem,
        // Why a revision closed the menu (CM-13): a polite live region.
        Role::Status => AkRole::Status,
        // Layout regions' landmarks and splitters (MUI-070 LR-30, LR-33):
        // never a role description (LR-34a).
        Role::Toolbar => AkRole::Toolbar,
        Role::Navigation => AkRole::Navigation,
        Role::Main => AkRole::Main,
        Role::Complementary => AkRole::Complementary,
        Role::Splitter => AkRole::Splitter,
        // Role is non-exhaustive: text, and anything newer, is read as text.
        _ => AkRole::Label,
    }
}

/// One node, without its children, with its keyboard `shortcut`, if any
/// (MUI-068 MK-21).
fn map_node(
    node: &AccessNode,
    instruments: Option<&Instruments>,
    labels: &AccessLabels,
    shortcut: Option<&str>,
) -> Node {
    if node.role == Role::Instrument {
        return map_instrument(node, instruments, labels);
    }
    let mut out = Node::new(role(node.role));
    if matches!(node.role, Role::Text | Role::Status) {
        // A label's name is its value for AccessKit.
        out.set_value(node.name.clone());
        if node.role == Role::Status {
            // Said once, without moving the focus (CM-13).
            out.set_live(Live::Polite);
        }
    } else {
        if !node.name.is_empty() {
            out.set_label(node.name.clone());
        }
        if let Some(value) = &node.value {
            out.set_value(value.clone());
        }
    }
    let mut said = Vec::new();
    if let Some(description) = &node.description {
        match (node.role, description.as_str()) {
            (Role::ColumnHeader, "ascending") => {
                out.set_sort_direction(SortDirection::Ascending);
            }
            (Role::ColumnHeader, "descending") => {
                out.set_sort_direction(SortDirection::Descending);
            }
            // A tile's detail is already in its name: said once.
            _ if node.name.contains(description.as_str()) => {}
            _ => said.push(description.clone()),
        }
    }
    if node.role == Role::TreeItem {
        // The AT-SPI adapter drops the expanded state and the level: say
        // them in the description too, never in the name.
        match node.expanded {
            Some(true) => said.push(labels.expanded.clone()),
            Some(false) => said.push(labels.collapsed.clone()),
            None => {}
        }
        if let Some(level) = node.level {
            said.push(format!("{} {level}", labels.level));
        }
    }
    if let Some(shortcut) = shortcut {
        out.set_keyboard_shortcut(shortcut);
        // AT-SPI gives every action an empty key binding
        // (accesskit_atspi_common 0.21.2): the shortcut is said in the
        // description too, until the atspi-probe shows it arrives (MK-22).
        said.push(shortcut.to_owned());
    }
    if !said.is_empty() {
        out.set_description(said.join(&labels.separator));
    }
    // AccessKit levels and positions are zero-based; the raster's from 1.
    if node.role == Role::Heading {
        out.set_level(0);
    }
    set_bounds(&mut out, node);
    if let Some(selected) = node.selected {
        out.set_selected(selected);
    }
    if let Some(expanded) = node.expanded {
        out.set_expanded(expanded);
    }
    if node.disabled {
        out.set_disabled();
    }
    if matches!(node.role, Role::TextInput | Role::MultilineTextInput) {
        if editable(node) {
            // MUI-048 §5: the caret and inserts; never SetValue, the host
            // owns the value.
            out.add_action(Action::SetTextSelection);
            out.add_action(Action::ReplaceSelectedText);
        } else {
            out.set_read_only();
        }
        if node.description.is_some() {
            // The host's error, also in the description.
            out.set_invalid(Invalid::True);
        }
    }
    if let Some(checked) = node.checked {
        out.set_toggled(Toggled::from(checked));
    }
    if let Some(level) = node.level {
        out.set_level(level.saturating_sub(1));
    }
    if let Some((position, _)) = node.position {
        out.set_position_in_set(position.saturating_sub(1));
        if matches!(node.role, Role::TreeItem | Role::Row) {
            out.set_row_index(position.saturating_sub(1));
        }
    }
    if let Some(rows) = node.rows {
        out.set_row_count(rows);
    }
    if let Some(columns) = node.columns {
        out.set_column_count(columns);
    }
    if let Some(column) = node.column {
        out.set_column_index(column);
    }
    if let Some((done, total)) = node.numeric {
        // Amounts beyond 2^53 lose precision; the value says them exactly.
        #[allow(clippy::cast_precision_loss)]
        {
            out.set_numeric_value(done as f64);
            out.set_min_numeric_value(0.0);
            if let Some(total) = total {
                out.set_max_numeric_value(total as f64);
            }
        }
    }
    if let Some(range) = node.value_range {
        // A splitter between columns (MUI-070 LR-30): its region's width
        // in logical pixels, which AT-SPI gives through its Value
        // interface.
        out.set_orientation(Orientation::Vertical);
        out.set_numeric_value(f64::from(range.value));
        out.set_min_numeric_value(f64::from(range.min));
        out.set_max_numeric_value(f64::from(range.max));
        out.set_numeric_value_step(f64::from(range.step));
        if node.actions.adjust {
            out.add_action(Action::SetValue);
            out.add_action(Action::Increment);
            out.add_action(Action::Decrement);
        }
    }
    if node.actions.focus {
        out.add_action(Action::Focus);
        out.add_action(Action::ScrollIntoView);
    }
    if node.actions.click && !node.disabled {
        out.add_action(Action::Click);
    }
    if node.actions.toggle {
        match node.expanded {
            Some(true) => out.add_action(Action::Collapse),
            Some(false) => out.add_action(Action::Expand),
            None => {}
        }
    }
    out
}

/// An instrument (MUI-056): a meter, an image or a group by its kind
/// ([`instrument`]), named with its name and what its drawing shows (value
/// text, states, range), described by the host's text. No number (no
/// Value interface) and no action.
fn map_instrument(
    node: &AccessNode,
    instruments: Option<&Instruments>,
    labels: &AccessLabels,
) -> Node {
    let mapped = instrument::map(
        node.value.as_deref(),
        node.description.as_deref(),
        instruments.and_then(|instruments| instruments.get(&node.key)),
        labels,
    );
    let mut out = Node::new(mapped.role);
    let name: Vec<&str> = std::iter::once(node.name.as_str())
        .chain(mapped.named.iter().map(String::as_str))
        .filter(|part| !part.trim().is_empty())
        .collect();
    if !name.is_empty() {
        out.set_label(name.join(&labels.separator));
    }
    if mapped.value {
        if let Some(value) = &node.value {
            out.set_value(value.clone());
        }
    }
    let mut said = mapped.said;
    if let Some(text) = &node.description {
        // The host's text, unless it only repeats what is already said.
        let repeats = |part: &String| part.trim() == text.trim();
        if !text.trim().is_empty() && !said.iter().chain(&mapped.named).any(repeats) {
            said.push(text.clone());
        }
    }
    if !said.is_empty() {
        out.set_description(said.join(&labels.separator));
    }
    set_bounds(&mut out, node);
    out
}

/// Whether `node` is a text entry or area the person can edit: enabled,
/// and a target of the frame drawn. A masked field never is (MUI-047).
fn editable(node: &AccessNode) -> bool {
    matches!(node.role, Role::TextInput | Role::MultilineTextInput)
        && !node.disabled
        && node.actions.focus
}

/// A text area's run as last given (MUI-059): given again only when one
/// of these changed.
#[derive(Clone, Debug, PartialEq)]
struct SentRun {
    text: String,
    direction: manyui_core::Direction,
    language: Option<String>,
    bounds: Option<Rect>,
}

fn set_bounds(out: &mut Node, node: &AccessNode) {
    if let Some(bounds) = node.bounds {
        out.set_bounds(Rect {
            x0: f64::from(bounds.x),
            y0: f64::from(bounds.y),
            x1: f64::from(bounds.x) + f64::from(bounds.width),
            y1: f64::from(bounds.y) + f64::from(bounds.height),
        });
    }
}

#[cfg(test)]
mod menu_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod text_tests;
