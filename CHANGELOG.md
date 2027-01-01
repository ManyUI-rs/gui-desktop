# Changelog

All notable changes to this repository are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Text areas (MUI-059 stage 1, part 2b), on `manyui-raster`'s drawing,
  height, scrolling and keys (part 2a). **Pins:** `manyui-raster` at
  main `88600ee` (the merge of `area-host-api`: `RasterKey::PrimaryEnter`,
  `RasterPage::caret` and KG-08e as narrowed on 2027-01-01) and
  `manyui-core` and
  `manyui-gate` at `manyui-rs` main `03069fe`, which merges part 1; the
  lock holds one `manyui-core` and one `manyui-raster`. Every key below
  is tested on a PC and on a Mac where the platform changes it.
  - **Keys.** While a text area has the focus (`Surface::focused_entry`
    names it, `Surface::focused_area` is true), typed text and an input
    method's commit insert, and Enter, Shift+Enter included, inserts LF
    (TA-22); Backspace, Delete, Left and Right edit as in an entry; Up,
    Down, Page Up, Page Down, Home and End (the visual row's ends) go to
    the renderer, which sends `Caret(To(n))` computed from the frame on
    screen (TA-21); Primary+Home and Primary+End (new `Key::PrimaryHome`,
    `Key::PrimaryEnd`) send the relative `Home` and `End`, and do the same
    in a text entry. Tab and Shift+Tab leave the area. Ctrl+Enter, and
    Cmd+Enter on macOS, is the new `Key::PrimaryEnter`, never
    `Key::Activate`: it never inserts a line break. Shift with an arrow,
    Page Up, Page Down, Home or End is the new `Key::ShiftCaret`, which
    the surface reads as the key alone everywhere but in a text area,
    where it gives nothing, as Primary+A, Primary+X, Primary+Z and
    Primary+Y do, with or without Shift (TA-60).
  - **Primary+Enter (TA-23, TA-23a).** The renderer's
    `RasterKey::PrimaryEnter` (`Key::raster` maps it), in a text area and
    in a text entry alike: on a screen marked `with_ok()` holding no
    `SecretEntry` (MK-06), the act of Enter in a text entry, with all its
    guards (the first choice, or a cursor the person put on a choice,
    shown first when not seen, `Input::Confirm` without choices). After a
    revision, KG-08e as narrowed, the renderer's: a cursor nobody chose,
    placed while nothing answered (on nothing, an action or a disabled
    choice), goes to the new first enabled choice while a field or OK has
    the focus, and the first press takes it at once (a reply whose Send a
    revision enabled sends on the first Primary+Enter); when a choice
    already answered and a revision puts another first, that is a KG-08d
    move, and the first press only shows the new target. Held
    while edits are in flight, given by `Surface::release_held` once they
    are answered, dropped by an edit or a focus move. Nothing elsewhere:
    the surface does not send it on a screen not marked OK, with a masked
    field, with the row menu open or outside a field, since a key through
    the gate marks the state moved even when it gives nothing. Never the
    application's key, never a line break, sent once per press: never on
    auto-repeat, never while an input method composes.
    `ShortcutKey::Enter` (MK-07c) is not part of this.
  - **Clipboard (TA-30, TA-31).** Primary+V pastes the clipboard's plain
    text through `manyui_raster::paste_keys` (TA-11, TA-13): CR LF, CR,
    NEL, U+2028 and U+2029 become LF, each TAB one space, other controls
    are removed, and a paste longer than `MAX_AREA_INSERT_BYTES` is cut at
    grapheme clusters into several inserts: the first is given at once,
    each other by `Surface::release_held` after a presented frame, while
    that area of that screen keeps the focus. One per frame, since the
    raster counts one revision seen per edit and the gate takes no key
    between a revision shown and its frame presented: all at once, the
    host's answers would leave edits counted in flight for good. What is
    typed meanwhile, keys (a held Primary+V's auto-repeat included), an
    input method's commit and an insert of assistive technology, waits
    behind the rest and is given after it, in the order typed, one per
    frame; the interrupt keys never wait, and a press, primary or
    secondary, or a place-naming action of assistive technology does
    nothing then, since it names a place the rest of the paste moves.
    When the host moves the focus or the screen meanwhile (a revision
    that disables or removes the area), the rest of the paste and
    everything waiting are dropped, never given to what has the focus
    now; where the waiting keys move it themselves (Tab) is theirs. While
    anything waits, the surface asks for a redraw after each release, so
    that a next frame comes even when the host answers with nothing (a
    Cancel it ignores, a key it does not use). A
    paste into a text entry is unchanged: one insert, refused
    whole when too long, never cut. Primary+C copies the whole value of
    the frame on screen as plain text (no selection in stage 1), LF line
    breaks, CR LF on Windows; nothing for an empty value or one holding
    another control or a bidirectional formatting character; in a text
    area Ctrl+C is never Interrupt, even on a PC, and Ctrl+Q stays
    Interrupt. Primary+X gives nothing.
  - **Control+C in a public text entry (SC-06a (draft)).** On a PC
    (Linux, Windows), Control+C in a focused text entry now copies its
    whole value as drawn, as plain text, once per press, as in a text
    area, whether or not the screen declares Copy, and gives no intent:
    no longer `Input::Interrupt` there. Control+Q still interrupts. On
    macOS Cmd+C copies in an entry, where it gave nothing, and Control+C
    still interrupts. In a document holding a `SecretEntry` anywhere, no
    field is copied and Control+C stays Interrupt, even in a public entry
    and in a text area (MK-06, the guard of Primary+Enter); a masked field
    takes no key, so Control+C there is Interrupt. Outside a text field
    Control+C is unchanged: Interrupt, or Copy on a screen that declares
    it (SC-06). The keys are decoded as before; the surface reads
    Primary+C as Copy in a field.
  - **Input methods (TA-53).** Allowed while a text area has the focus,
    as for an entry, its purpose normal; only committed text is an
    insert, and keys during composition, Enter and Primary+Enter
    included, are dropped. `Surface::focused_entry_rect` gives the caret
    bar the frame on screen drew (`RasterPage::caret`, physical pixels,
    clipped), for a text entry and a text area alike, and `None` when it
    is out of view; the window then leaves the input method where it
    was. An entry's box is no longer used. The composition is still not
    drawn in the window.
  - **AccessKit.** The raster's `Role::MultilineTextInput` is AccessKit's
    `MultilineTextInput`, named by the label, with the value, editable
    (`SetTextSelection`, `ReplaceSelectedText`) or read-only, `invalid`
    and the error in its description, and one text run per logical line,
    each but the last ending with its LF, the caret a collapsed text
    selection in its line's run; a collapsed `SetTextSelection` in any run
    sets the caret. A run unchanged since the last update is left out of
    the next one (`AccessBridge::forget_sent` gives every node again; the
    window calls it when assistive technology asks for the first tree or
    stops reading). Missing for screen readers: runs per visual row (a
    line is a logical line), each character's place and width and the
    word starts, which the raster does not publish, so each run's bounds
    are the area's box; marks (stage 2).
  - Example `reply`: a short reply in a text area on a screen marked OK,
    sent with Control+Enter; its test types, breaks a line, pastes, copies
    and sends headless.
  - Tests (`surface/area_tests.rs`, `keys.rs`): typing and Enter insert
    LF; Up and Home computed from the frame; Ctrl+Enter gives nothing on a
    screen not marked OK; Primary+Enter gives OK on a screen marked OK,
    nothing without the mark or with a masked field, as Enter in an entry
    with choices and a cursor out of view, waits for edits in flight in
    an area and in an entry; Primary+Enter in a text entry; Tab leaves; a
    paste normalised; a long paste in full in an area and refused
    unchanged in an entry; keys, a second paste, a held Primary+V, an
    input method's commit and assistive technology's insert typed during
    a long paste given after it in order, and a press then doing nothing,
    against a host applying each edit; through the window's loop (one
    release per presented frame), what waits dropped when a revision
    disables or removes the area, and given in full when the host answers
    a Cancel or a key with nothing; a copy of the value; Control+C
    and Cmd+C copying a public entry, with and without Copy declared, and
    an area, and Interrupt with a `SecretEntry` in the document, in a
    masked field and outside a field, Control+Q interrupting (SC-08);
    the deferred
    keys; an input method's commit; the caret drawn as the input method's
    place, in an area and an entry, none out of view; the AccessKit node, its runs, its caret, an incremental update
    read by AccessKit's consumer, and a caret set in a run.

- macOS and Windows builds (MUI-060), not qualified: the crate builds
  for them with the same `winit`, `softbuffer` and AccessKit crates
  (PF-01), checked from Linux with `cargo check` and `cargo clippy`.
  The tests have run once on a Mac, all passing but the licence check,
  which needs `cargo-deny`; none has run on Windows. The eight manual
  window checks ran once on a Mac (macOS 26.6.2, arm64, Retina, French
  keyboard, debug build, revision `3fa8d64`): (1) memory 174 MB at open,
  185 MB after the checks, about 1 % CPU, with a peak of 1015 MB within
  the first 44 s, not exceeded later, cause unknown, `MALLOC_LARGE`
  127 MB (ticket); (2) Retina sharpness, (3) a held arrow, Cmd+Tab,
  release, return, (4) Cmd+S then Cmd+F, (5) the dead key ^ then e,
  (6) Cmd+V twice with text from another application, (7) VoiceOver in
  the list and (8) Cmd+Q: ok. Not tried: a release build, an input
  method (Japanese, say), several screens, an Intel Mac. Checks 3 and 4
  are being redone on the revision with `main`'s key queue. Both stay
  not qualified, and the README
  says so (PF-03), with the command that opens an example on a Mac. Pen input stays
  Linux's only (PF-10): the Wayland glue (`pen::wayland`, its reader
  thread) and its crates (`wayland-client`, `wayland-backend`,
  `wayland-protocols`, `rustix`, `raw-window-handle`) are built for
  Linux only; the host's pen types and `Application::pen` stay on every
  platform, so that a host's code is the same everywhere, and
  `Application::pen` is never called on macOS or Windows.
- The licence check covers the macOS and Windows graphs (MUI-060
  PF-02): `deny.toml` names their targets beside Linux's in `[graph]
  targets`, and a test checks that it does.
- Layout regions (MUI-070 step 4). `manyui-raster` arranges a document
  with regions under the desktop's rule (`SideBySide::Expanded`, set on
  every canvas): side by side from 960 logical pixels, `Main` keeping
  320, one region at a time below that, the others named by the region
  bar, whose buttons show their region. F6 and Shift+F6
  (`Key::NextRegion`, `Key::PreviousRegion`) move between regions, never
  on auto-repeat (LR-22), also from a text entry; Control+F6 and Alt+F6
  stay the platform's (LR-24). A press on a splitter focuses it and
  starts a drag: each pointer move (`Surface::pointer_moved`, which now
  returns an `Input`) moves it as renderer state, nothing reaching the
  application, and the window draws again (LR-26); the release gives
  `Input::Split` once, if it moved, checked against the document shown,
  never a click (LR-27). A click without a move gives nothing, a double
  click collapses its region (LR-31). Focused, Left and Right move it by
  16 logical pixels and Enter collapses its region; Tab goes back where
  the focus came from (LR-30). `Input::Split` is a preference: the
  application may keep it and give it back as a `SplitHint`; it is never
  held behind edits. A resize keeps each sidebar's width in logical
  pixels, gives `Main` the rest and sends nothing (LR-29): the split is
  the controller's, which a new canvas keeps.
- Layout regions for assistive technology (MUI-070 §7). Each region is
  an AccessKit landmark named by its label, `Toolbar`, `Navigation`,
  `Main` or `Complementary`, never with a role description (LR-33,
  LR-34a); the pinned `accesskit_atspi_common` 0.21.2 gives all but
  `Toolbar` one AT-SPI `Landmark` without `xml-roles`, so a person tells
  them apart by name. The footer is a `Group` named by `Labels::status`,
  the region bar a `Group` of buttons. Each splitter is a vertical
  `Splitter` (AT-SPI `Separator`) whose numeric value is its region's
  width in logical pixels, with its least and greatest width and a step
  of 16, taking `SetValue`, `Increment` and `Decrement`
  (`AccessAction::SetValue`, `AccessAction::Increment`,
  `AccessAction::Decrement`; AT-SPI reaches `SetValue` through its Value
  interface), each giving `Input::Split` at once without moving the
  focus (LR-30). `SetValue` stays refused everywhere else.
- The `regions` example: a file browser with a path bar, places, files,
  a preview that follows the file focused and a status footer, which
  keeps each width the person gives and gives it back as a hint, for the
  hand test and the Orca run.
- Commands on rows and tiles, standard commands and shortcuts (MUI-068
  stage 5). The window decodes F1 to F12, Delete, Insert, letters and
  digits with Ctrl (Cmd on macOS), Alt and Shift (`decode_command`,
  `CommandKey`, `Platform`; a letter is the layout's, else the US
  layout's at its place, MK-09), and `Surface::key` gives a key the
  screen binds to `manyui-raster` (`RasterKey::Shortcut`, Alt+Left and
  Alt+Right, Cmd+[ and Cmd+] on macOS, as `RasterKey::Standard`, the
  mouse's Back and Forward buttons, `Surface::standard_button`, as
  `RasterKey::StandardButton`), which routes it with the core's
  `route_shortcut`, as the text console does, under the same guards:
  only on the frame presented and the focus drawn (a focused row out of
  view is first scrolled into view, CM-05), a held key acting once,
  since no auto-repeat ever names a command (IA-15), a second press
  giving nothing until the host's next revision once a shortcut or a
  menu entry has given an outcome (MK-12a), held while edits are in flight
  and given by `Surface::release_held` (MK-03), never on a screen with a
  secret entry or a slot (MK-06), and in a text entry only with Ctrl or
  Alt, or a function key alone (MK-17). It gives `Input::Command` for an
  item command, Copy, Cut, Paste and Undo, `Input::Select` for an
  action's shortcut, `Input::Intent` (`ItemAction::Back`, `Forward`) for
  Back and Forward; a focused tree, table or tiles without a focused row
  still takes Paste, Undo, Back and Forward, and the mouse's buttons act
  on the one widget declaring them wherever the focus is (SC-09). A
  command key the renderer refuses gives `Input::Ignored` and a redraw;
  as any key taken, the next action waits for that frame. The renderer
  routes with the platform's keys (`Platform::key_platform`:
  `KeyPlatform::Desktop` on Linux and Windows, `KeyPlatform::MacOs` on
  macOS, from the start and on `Surface::set_platform`), so that the row
  menu's hints and `Surface::receivable`, `manyui_raster::receivable`,
  are the platform's: on macOS never Cmd+H, Cmd+M, nor Option with a
  letter or digit (MK-11, MK-12).
- The row menu in the window (CM-03, CM-18): Shift+F10, the Menu key, a
  right click (Ctrl+click on macOS, `Surface::secondary_button`) and
  AccessKit's `ShowContextMenu` (`AccessAction::ShowContextMenu`) open
  the menu of the focused or pointed row or tile, which `manyui-raster`
  draws with the platform's key hints (Ctrl+C for Copy, Cmd+C on
  macOS); its chosen entry
  is `Input::Command`. On a screen without commands nothing changes.
- AccessKit (MK-21 to MK-23): the open menu is a `Menu` of `MenuItem`s,
  disabled where they cannot be chosen, the focus in it, each with its
  `keyboard_shortcut`, also said in its description since AT-SPI gives
  no key binding (MK-22); a revision that closes the menu is said by a
  polite `Status`; an action's node has its shortcut too, and rows with
  a menu take `ShowContextMenu`. `AccessBridge::update_with_commands`
  takes the `Commands` the surface publishes with each frame
  (`Surface::commands`).
- The `file_rows` example: a file list with item commands, standard
  commands, an action's shortcut and the row menu, for the hand test on
  Wayland, X11 and with Orca; its test gives the keys and the menu
  headless.
- The `revision_focus` example: a list whose focus the application
  keeps and moves by a revision after each pick (KG-08c, KG-08d). The
  first Enter on the moved cursor only shows it and the next acts; its
  test checks that headless, and a window run shows it on screen.
- A stroke cache for drawing areas (MUI-055), opt-in, for an application
  that shows a new document on each pen event, such as Sketcher:
  `WindowOptions::stroke_cache` (0, none, from `WindowOptions::new`) or
  `Surface::set_stroke_cache(areas)` keeps, for up to `areas` drawing
  areas (`MAX_STROKE_CACHE_AREAS`, 8, at most), the pixels of the
  strokes already drawn, so that a frame whose earlier strokes are
  unchanged paints only the stroke being drawn instead of every stroke
  again. It is `manyui-raster`'s `GraphicalRenderer::set_stroke_cache`,
  given to the current renderer and to every renderer the surface makes
  for a new size, scale, theme or product, which starts with nothing
  kept. Every frame stays byte-identical to a full repaint, and nothing
  private is ever kept (the surface draws no private view). Each area
  kept takes 4 bytes per visible pixel, all together at most a canvas.
  `Surface::stroke_cache` reads the setting and
  `Surface::stroke_cache_stats` gives the renderer's hits and misses
  (`StrokeCacheStats`, re-exported with `MAX_STROKE_CACHE_AREAS`), a
  diagnostic for an application checking its wiring.
- `Surface::show_focused_by(document, focus, FocusCause)`: a host that
  keeps the selection itself says why its focus changed on the screen
  shown (KG-08d), `FocusCause::Person` when it moved its selection for
  the person's key this turn, else `FocusCause::Revision`, what
  `show_focused` now assumes. `FocusCause` is re-exported.
- `Surface::can_act_on_choice` and `Surface::reveal_focused_choice`
  (`manyui-raster`'s `HostActivation`, KG-08c), for an application that
  acts on the focused choice on a key of its own: while the list's
  cursor is not seen, it acts on nothing and reveals it instead.

- Text entries are edited in the window (MUI-048 §4, §5 "Desktop"). While
  a `TextEntry` is focused, typed text in any script (winit's
  `KeyEvent::text`, or an input method's commit) is a
  `RasterKey::Edit(TextEdit::Insert)`, and Backspace, Delete, Left,
  Right, Home and End are edits; Enter, Escape, Tab, Shift+Tab, Up, Down,
  Page Up, Page Down, Ctrl+C and Ctrl+Q keep their meaning, and outside
  an entry every key is the application's, as before. The renderer's answer comes back as the new
  `Input::Entry(EntryIntent)`, which the application checks against its
  document (`Document::check_entry_intent`), applies and answers with
  a new revision; a key typed while edits are unanswered is held by the
  renderer and released by `Surface::release_held` once the answer is
  shown (the window does it after each frame). A press in an entry's box
  moves the caret as an edit.
- Paste: Ctrl+V inserts the clipboard's text (`Clipboard::text`, with a
  default that fails, and `SystemClipboard::text`) into the focused text
  entry only, the renderer turning line breaks into spaces and refusing,
  never cutting, an insert over `MAX_INSERT_BYTES`. Nothing is read from
  the clipboard outside a text entry.
- Input methods: the window allows one (`set_ime_allowed`) only while a
  text entry is focused, never for a masked field, places its candidate
  window at the entry (`set_ime_cursor_area`), and turns its commit into
  one insert (`Surface::commit`); keys go to the input method while it
  composes. The composition itself is not drawn yet (TODO MUI-048 §4
  "Input methods"): the renderer has no draw-time parameter for it.
- `Surface::focused_entry` and `Surface::focused_entry_rect` name the
  focused text entry and where it is shown; `keys::decode_text` keeps the
  text of a key that types, without Ctrl, Alt or Super and without
  control characters.
- Assistive technology edits a text entry (`Role::TextInput`, MUI-048,
  MUI-057 UT-34), an AccessKit `TextInput` with one text run holding its
  value and its caret as a collapsed text selection: `SetTextSelection`
  (collapsed, in its run) moves the caret (`AccessAction::SetCaret`) and
  `ReplaceSelectedText` inserts at the caret (`AccessAction::Insert`),
  both through the renderer, like a key; `SetValue` is refused, as the
  host owns the value. A disabled entry is read only, and an entry with
  an error is `invalid`. A masked field (`SecretEntry`, MUI-047) takes
  no key, no paste, no input method and no edit of assistive technology,
  and its value is never in the tree.
- `examples/form.rs`: a form whose two text entries are edited by typing,
  with the application's checks on OK (`cargo run --example form`).

### Changed

- **Breaking for hosts:** Enter in a text entry answers only a screen
  marked `with_ok()` (MUI-052). `manyui-raster` pinned at `main`
  `bf85efb`, and `manyui-core` and `manyui-gate` (and raster's
  `manyui-cli`) at `manyui-rs` `main` `4cedf12`, both merging
  `enter-needs-ok` (one `manyui-core` and one `manyui-raster` per build;
  `Cargo.lock` changes only in the pinned revisions). Enter in a field
  and OK are one act: on a screen marked OK they answer with its first
  choice when it is enabled and not an action, or with a choice the
  person put the cursor on, never a later choice by default; on a screen
  without `with_ok()` Enter in a field selects nothing, where it used to
  select the list's cursor, its first enabled choice. A host with a text
  entry and choices marks OK where its first choice is the answer, never
  on a delete, power or drain screen. A focus move by the person now
  drops an Enter held behind an edit (MUI-048). The code builds
  unchanged. Tests: the form marked OK and marked on its entry still
  selects Next from Enter in the field, now as the rule; a new
  `enter_in_a_field_selects_nothing_on_a_screen_not_marked_ok` (an entry,
  then Erase and Back, without `with_ok()`) selects nothing, twice, where
  it selected Erase at `3a34943`. The README's keys say so.
- `decode` and `decode_text` take the `Platform`, as `decode_command`
  does, and the window passes the surface's (MUI-060). On macOS, Option
  types text in a text entry and is never a shortcut (PF-06: it typed
  nothing, Alt being refused), and Cmd+V pastes there (PF-05, Primary+V:
  it was Control+V); Control+C and Control+Q still interrupt, and Cmd+Q
  is the system's Quit. A PC's keys do not change.
- `pen::MAX_PENDING` is defined in `pen` itself, the same value.
- `manyui-raster` pinned at `main` `776117a`, and `manyui-core` and
  `manyui-gate` (and raster's `manyui-cli`) at `manyui-rs` `main`
  `3a34943`, the revision raster uses (one `manyui-core` and one
  `manyui-raster` per build; `Cargo.lock` changes only in the pinned
  revisions). From the core: `no_std` with `alloc` (this crate keeps
  `std`), `ListFocus::reached()`, `CollectionPlan`, the initial focus
  (MUI-075), `OnScreenError` `non_exhaustive` and the JSON depth
  (`json.depth`, MUI-076). Every match here on `Target` has a wildcard
  arm, and none is made on `OnScreenError` or `DocumentError`, so the
  code builds unchanged.
  From raster: `RasterController::new` starts a new screen on the
  document's initial focus (IF-11, IF-16 to IF-19, IF-27), and tells the
  row a `need` reached from `ListFocus::reached()`. A document without
  the mark draws and behaves as before: no golden image changes.
- The initial focus chosen by the host (MUI-075 IF-27). A document built
  with `Document::with_initial_focus` starts its new screen on the zone
  it names: a tree or table on its `focused` row, an entry, or a choice.
  `Surface::show_focused` and `show_focused_by` with `None` on another
  screen marked so is no choice from the host, and the screen starts on
  the mark (IF-14); `Some(id)` still wins (IF-13); without the mark,
  `None` focuses no choice, as before. On a new revision of the screen
  already shown, `None` still clears the focused choice, marked or not,
  as the mark applies to a new screen only (IF-12): a question marked on
  Back, then its revision 2 given `None`, has no choice focused,
  AccessKit's focus on the window, Enter acting on nothing and Down
  going to Erase, its first choice. Safe, since Enter never selects
  Erase, but a host that keeps the person's choice calls `show`, or
  gives its focused choice, rather than `show_focused(doc, None)` every
  time; the documentation of both says so (Installer's review). A mark on a tree, table or entry
  leaves the list without a cursor, so that Enter in a marked entry never
  selects the first choice, unless the screen is marked OK, where the
  first enabled choice stays the cursor for Enter in the field (MUI-052,
  `text-entry.md` "Enter in a field": a host marks OK only where its
  first enabled choice is the screen's answer). The window's first
  AccessKit update for the new screen has its focus on the zone's node,
  as it takes the frame's focus already (`item:<widget>/<row>` in a tree
  or table, `widget:<entry>`, `choice:<id>`), with no live region and no
  node added; it is said as any focus on a new screen is, after the
  window's and the screen's names. Whether Orca says that focus from the
  first tree update or needs the focus in a second one (the
  specification's open question 8) is left to the Orca run (IF-29).
  On a marked empty tree or table (IF-06), `manyui-raster`'s tree has the
  collection's `widget:<id>` node, but does not give it the focus when
  the collection has the focus and no row, so AccessKit's focus is the
  window's, as on an empty table reached by Tab. The fix is raster's, and
  small: with a collection focused and no row, the focus on its
  `widget:<id>` node.
  Tests: a marked table on its `focused` row, Enter acting on the row; a
  marked entry, Enter in it selecting nothing; Installer's question whose
  first choice is Erase, marked on Back, started by `show`,
  `show_focused` with `None`, and both from another screen, AccessKit's
  focus on Back, never Erase, the host's `Some("erase")` still winning; a
  marked empty table, Enter acting on nothing; Installer's probe, a
  revision of the question given `None`, no choice focused, and `show`
  keeping Back; a form marked OK, marked on its entry, AccessKit's focus
  on the entry, the cursor on Next and Enter selecting it; a document
  without the mark unchanged; FileManager's browser (IF-32), the places marked after a
  question, at 800 × 600 one at a time (the places drawn, `Main` in the
  region bar, F6 to `Main`'s first row) and side by side at 1280 × 800.
- `manyui-raster` pinned at `main` `f513e2e`, the merge of
  `focus-fixes` (MUI-026, MUI-027); `manyui-core` and `manyui-gate` stay
  at `manyui-rs` `e1687ec`, the revision raster uses (one `manyui-core`
  per build; `Cargo.lock` changes only in the pinned revision). A text
  entry a revision removes or disables is kept by ID, and a letter alone
  acts on nothing meanwhile; the cursor it leaves is first confirmed. The
  wheel asks for rows past a windowed tree or table at the end of the
  page. When the revision answering a person's `need` holds the row it
  asked for, `RasterKey::ReleaseHeld` gives that row's select; raster
  asks hosts to send it after every presented revision, even when no key
  is held. `Surface::release_held` is called after every frame presented
  (`run` calls it). It probes a copy of the gate's controller, now also
  for a document with a tree or table, and sends `ReleaseHeld` through
  the gate only when that gives something other than `Continue`: the key
  held behind edits, as before, or the reached row's select, as
  `Input::Intent` with `ItemAction::Select`, once a frame of that
  revision has shown the row focused, once, and never when the host's
  focus is that row. Otherwise it gives `Input::Ignored` and leaves the
  gate as it was: a key the gate accepts, even one giving nothing, marks
  its state moved and would make Enter wait for one more frame. Before,
  it sent `ReleaseHeld` only when a key was held, so the select never
  came. A person who leaves the table before the answer is presented and
  comes back gets that select once the frame showing the row back in the
  table is presented, late but needed: the host would otherwise still
  believe the focus on the row it had.
- `manyui-raster` pinned at `main` `9541878`, and `manyui-core` and
  `manyui-gate` (and raster's `manyui-cli`) at `manyui-rs` `main`
  `e1687ec`, the revision raster uses (one `manyui-core` per build;
  `Cargo.lock` changes only in the pinned revisions): row icons, grid
  presentations and the `Center`, `Number` and `Decimal(mark)` column
  alignments in the core (MUI-071 step 2), and the text console
  following a revision's choices and entries (MUI-027). Raster draws a
  `Center` column centred and `Number` and `Decimal` as `End`; icons and
  grid presentations are not drawn yet, such a document drawing as a
  table without markers (GV-40). Nothing drawn here changes otherwise.
  Assistive technology hears no column alignment, as before: raster's
  access nodes do not carry it, and AccessKit's `TextAlign` reaches
  AT-SPI only as a text run's attribute. The instruments example's
  French labels gain `icons`, raster's words. Breaking, from the core:
  `Align` is `non_exhaustive`, `Labels` needs `icons`, `CollectionLayout`
  needs `direction` and `icons`, and `DocumentError`, `CollectionProblem`
  and `OnScreenError` gain variants.
- `manyui-raster` pinned at `cb31f34` (branch `layout-regions`): layout
  regions arranged side by side and one at a time, splitters and
  `SplitIntent`, F6, landmarks (MUI-070 step 4). `manyui-core` and
  `manyui-gate` stay at `manyui-rs` `main` `8249789`; `Cargo.lock`
  changes only in the pinned revision. Breaking: `Input` gains `Split`,
  `Key` gains `NextRegion` and `PreviousRegion`, `AccessAction` gains
  `SetValue`, `Increment` and `Decrement`, and `Surface::pointer_moved`
  returns an `Input`.
- Which keys a screen binds is the core's rule (MUI-068 MK-16, MK-16a):
  `manyui_core::ShortcutBindings`, through `manyui_raster::shortcut_bindings`
  with the renderer's platform, with the focus of the state keys act on.
  The window's own screen-wide matching of the declarations is gone.
  Three keys change, on purpose: a letter alone that the host gives Back,
  Forward or Undo, which never acts since the row menu does not list them
  (IA-13), is no longer swallowed and keeps its meaning (`Input::Key`);
  a screen holding a slot binds nothing (MK-06), though the window
  refuses to show one anyway; and in a text entry, an item command's or
  a standard command's key with Ctrl or Alt, Alt+Left and Alt+Right
  included, is no longer sent to the renderer, which refused it there,
  but falls to the entry, as in `manyui-tui`, so that it no longer
  counts as a key taken and the next action needs no redraw first
  (MK-16, MK-17, SC-09). Ctrl+C in a text entry on a screen that
  declares Copy still gives nothing, never Interrupt (SC-06). Elsewhere,
  Alt+Left and Alt+Right are bound for the whole screen once a tree,
  table or tiles of the body declares Back or Forward; the renderer now
  routes them, and the mouse's buttons, with the core's `route_standard`
  (SC-09a). The mouse's Back or Forward button is still not sent at all
  where no tree, table or tiles of the body declares the command, now
  as the core's bindings say, so that it never counts as a key taken nor
  replaces a key held while edits are in flight.
- `manyui-raster` pinned at `6919eca` (branch `core-key-helpers`), and
  `manyui-core` and `manyui-gate` at `manyui-rs` `main` `8249789`, the
  revision raster uses (one `manyui-core` per build): `route_standard`,
  `StandardSource`, `ShortcutBindings` in the core, and
  `shortcut_bindings`, `RasterController::binds` and
  `RasterController::binds_standard` in raster. Nothing drawn changes.
- **Breaking.** `KeyEvent` has a `command` field, the command key the
  key names (`decode_command`, `None` for none); `Input` has a
  `Command` variant and `AccessAction` a `ShowContextMenu` variant.
- On a screen that declares Copy, Ctrl+C is Copy where Copy applies and
  nothing elsewhere, never Interrupt (SC-06); Ctrl+Q, and Ctrl+C on any
  other screen, still interrupt. A key a screen binds to a command, an
  action or a standard command no longer reaches the application as
  `Input::Key` (Delete, Ctrl+V, a letter), and while the row menu is
  open no key does (CM-17).
- `clipboard::is_public_text` is `manyui_core::is_public_text`,
  re-exported: one rule for every front end's copy of public text.
- `manyui-raster` pinned at `e9747c5`, and `manyui-core` and `manyui-gate` at `manyui-rs` `main` `7a48de2`, the revision raster uses (one `manyui-core` per build): layout regions arranged in `manyui-tui` (MUI-070 step 3), and `Labels::regions` and `Labels::status`, set in the instruments example's French labels. Nothing drawn here changes.
- `manyui-raster` pinned at `main` `7737c5d`, and `manyui-core` and `manyui-gate` at `manyui-rs` `main` `1a0dba8` (one `manyui-core` per build): raster routes shortcuts with the core's `route_shortcut` (`RasterKey::Shortcut`, `Standard`, `StandardButton`, `KeyPlatform::MacOs`, `receivable`), which this window does not send yet; `Shortcut::is_reserved`. Nothing drawn changes.
- `manyui-raster` pinned at `6487de2`, and `manyui-core` and `manyui-gate` at `manyui-rs` `main` `a322b82`, the revision raster uses (one `manyui-core` per build): shortcut routing in the core, layout regions in the core (drawn stacked), `is_public_text`. Nothing drawn changes.
- `manyui-raster` pinned at `a3d093f`, its row menu (MUI-068 stage 4, CM-18), and `manyui-core` and `manyui-gate` at `manyui-rs` `641a01a`, the row menu's model in `manyui-core` (one `manyui-core` per build). This window does not send the menu's keys or secondary click yet (stage 5), so the menu never opens here. Nothing drawn changes.
- `manyui-raster` pinned at `main` `0079fc2`, and `manyui-core` and `manyui-gate` at `manyui-rs` `main` `8335d89`, the revision raster uses (one `manyui-core` per build): the kitty keyboard protocol in `manyui-tui` (MUI-068 stage 3c), with no change to `manyui-core`. Nothing drawn changes.
- `manyui-raster` pinned at `main` `be39e06`, and `manyui-core` and `manyui-gate` at `manyui-rs` `main` `7784f53`, the revision raster uses (one `manyui-core` per build): shortcuts and the row menu in `manyui-tui` (MUI-068 stages 3a and 3b), and new `Labels` fields for shortcut keys and the menu, which `examples/instruments.rs`'s French labels now give. This window does not route or draw shortcuts or menus yet. Nothing drawn changes.
- `manyui-raster` pinned at `main` `70793ed`, and `manyui-core` and `manyui-gate` at `manyui-rs` `main` `497d364`, the revision raster uses (one `manyui-core` per build): a product can declare item commands, shortcuts and standard commands in its documents (MUI-068 stage 2); this window does not draw or route them yet. `ItemAction` is `non_exhaustive`. Nothing drawn changes.
- `manyui-raster` pinned at `main` `e50a7a8`, which reaches the list from the keyboard when no choice has the focus: on a screen shown with no focused choice (`show_focused(document, None)`), the first Down focuses the first enabled choice and the first Up the last, and Tab or Shift+Tab into the list lands on its first enabled choice, as the person's own move; Enter still acts only once a frame shows the cursor, and with no focus picks nothing. Before, only a pointer could reach such a list. Nothing changes on a screen with no enabled choice.
- `manyui-raster` pinned at `main` `95d1919`, and `manyui-core`,
  `manyui-gate` (and raster's `manyui-cli`) at `manyui-rs` `main`
  `410082d`, the revision raster uses (one `manyui-core` per build; the
  lock changes only these revisions). What changes in the window:
  - **A new screen opens at the top** (KG-01), whatever has the focus;
    the focus is scrolled into view once a key, a click or an edit moves
    it or acts on it. A new revision of the same screen keeps its scroll.
  - **Show, then act** (KG-08a, KG-08d): Enter, or a click on OK, on a
    list's cursor the frame on screen did not draw whole in view only
    scrolls it into view, and on a cursor a new revision moved by itself
    (the choice it was on became unavailable or was removed) only
    confirms it; both give `Input::Redraw`, and the next press, once a
    frame shows the cursor, acts. The arrows, Tab, the wheel, the page
    keys and a click on a choice acknowledge a moved cursor at once.
    `Surface::show_focused` on the screen shown takes a focus on
    another choice as such a move: a host that moved its focus for the
    person's key says so with `show_focused_by` and `FocusCause::Person`,
    or each move needs one more press before Enter acts.
  - The radio dot marks the list's cursor only where Enter or OK acts on
    it, and assistive technology hears it as selected only then; OK and
    Enter in a text entry never act on an action row.
  - **Right-to-left documents are laid out mirrored** (UT-20): texts end
    at the right edge, the buttons stand at the bottom left with OK
    leftmost, the scroll bar is on the left, tree rows indent leftwards;
    instruments stay physical. Clicks, the input method's area and
    assistive technology's bounds follow, as they all come from the
    renderer's layout; nothing in the window hard-codes a side, and keys
    are unchanged (Left still collapses a tree row).
  - A stack light's green tier is drawn green.
  - `manyui-core` gains the full-view mark (`Document::requires_full_view`,
    MUI-072); `manyui-raster` `95d1919` does not act on it yet, nor does
    the window.

  An application's own capture goldens of a screen that opened scrolled,
  of a choice list drawn with a dot while something else had the focus,
  or of a right-to-left screen need recording again, and a test that
  pressed Enter on a cursor below the fold or one a revision moved must
  press it twice, with a frame between.
- **BREAKING:** `WindowOptions` gains `stroke_cache`: a struct literal
  without `..WindowOptions::new(missing)` must set it.

- **BREAKING:** `KeyEvent` gains `text`, the text the key typed, and is
  no longer `Copy`; its `Debug` says whether the key typed text, never
  the text. `KeyFilter::accept` takes a `&KeyEvent`. `Key` is
  `#[non_exhaustive]` and gains `Delete` and `Paste` (Ctrl+V), which,
  like `Left`, `Right` and `Letter`, are no raster key.
- **BREAKING:** `AccessAction` is no longer `Copy` and gains `SetCaret`
  and `Insert`.
- No pin changes: `manyui-raster` `93ccd4f` already edits entries
  (`RasterKey::Edit`, `RasterKey::ReleaseHeld`, `RasterOutcome::Entry`).
- **BREAKING:** the missing-glyph choice is explicit, with no default,
  as in `manyui-raster` `93ccd4f` (MUI-057, UT-14, UT-14a).
  `Surface::new(theme, missing_glyphs)` takes a `MissingGlyphs`, and
  `WindowOptions` gains `missing_glyphs`, with `WindowOptions::new(missing_glyphs)`
  in place of `impl Default`: code written for the old signatures no
  longer builds instead of silently changing what it draws. Choose
  `MissingGlyphs::Replace` for most screens (one U+FFFD per grapheme
  cluster), and `MissingGlyphs::Refuse` where a replaced character could
  mislead, such as a destructive confirmation. `set_missing_glyphs` still
  changes it between screens. The examples choose `Replace`.
- Font notices: ship every notice of `manyui_raster::FONT_NOTICES` (each
  family, its directory under `fonts/` and its `OFL.txt`), instead of
  naming the `NOTO_SANS_*_NOTICE` constants one by one.
- `manyui-raster` pinned at `unicode-raster` `93ccd4f` (MUI-057 stage 4,
  with the explicit missing-glyph choice and `FONT_NOTICES`; first at `3f65c66`),
  and `manyui-core` / `manyui-gate` at `manyui-rs` `main` `d615274`, the
  revision that raster uses (one `manyui-core` per build; raster adds
  `manyui-cli` from the same revision). Public text is drawn in both
  directions, shaped with harfrust, with Noto Sans Arabic and Hebrew as
  fallback fonts, and control characters are drawn as visible escapes:
  a frame is no longer refused for them. A refusal for a missing glyph,
  `manyui_raster::DrawError::MissingGlyph`, now names the cluster's
  script and its offset in the field, never the text.
- Instruments are given to assistive technology as Orca 50.3 reads them
  (`docs/accessibility.md`): the name says what the drawing shows (name,
  value text, states, range) and the description is the host's text; no
  number and no bounds (no AT-SPI Value interface); a box drawn as text is
  named with its text and has no description. With the number, Orca's
  flat review said "blank" for a level bar and its object speech said the
  number as Python writes it ("4.2" on a French screen); images said no
  state in flat review; the box said its text twice.
- `manyui-raster` pinned at `main` `7d31370`, and `manyui-core` /
  `manyui-gate` at `manyui-rs` `main` `ed39b33`, the revision that raster
  uses (one `manyui-core` per build). Instruments (`Widget::Instrument`,
  MUI-056) are drawn natively, or as their text equivalent in a box
  (`Targets::instrument_fallbacks`), and come with `Role::Instrument`
  in the accessibility tree. Text entries (MUI-048) are drawn by the
  renderer (and edited in the window, see Added).
- `AccessLabels` gains the words said of instruments (`normal_range`,
  `warning_range`, `alarm_range`, `on`, `off`, `blinking`,
  `from_target`, `colon`): a host building it as a struct literal must
  add them.
- `manyui-raster` pinned at `main` `8bc3d11`, and `manyui-core` /
  `manyui-gate` at `manyui-rs` `main` `ccb18aa`, the revision that raster
  uses (one `manyui-core` per build). Drawing areas (`Widget::Drawing`,
  MUI-055) are drawn and given to assistive technology as an AccessKit
  `Canvas`, named with their name and described by the host's text
  equivalent. `Theme`'s accent now also colours the links
  (`Scheme::link`); the renderer keeps it as a fill and mark from 3:1
  against the background and the surface (was 4.5:1, as links were drawn
  in it) and as the links' colour from 4.5:1, and puts the scheme's own
  colour in place of either below that.
- `unsafe_code` is denied instead of forbidden, so that one function,
  `pen::wayland::connect`, may share winit's `wl_display`; its safety
  argument is beside it.
- `manyui-raster` pinned at `1498ed0` (`feat/accessibility`): trees,
  tables and tiles are drawn instead of refused, and each frame comes with
  its accessibility tree.

### Security

- `deny.toml` sets `unmaintained = "all"`: `cargo deny check` reports
  every unmaintained crate, the dependencies' too, where cargo-deny 0.22
  reports the workspace's alone by default. It ignores, by ID and with a
  reason, only RUSTSEC-2026-0370 (`zvariant`), RUSTSEC-2026-0371
  (`zbus_names`) and RUSTSEC-2026-0372 (`zvariant_derive`): pulled in by
  `accesskit` and `atspi` (the Linux accessibility bridge), with no
  maintained version; to revisit when `accesskit` or `atspi` move off
  them, or by 2027-04-01. Any other advisory still fails.
- `zbus` and `zbus_macros` 5.19.3 in `Cargo.lock` (were 5.19.2), through
  `accesskit_unix` and `atspi`, for RUSTSEC-2026-0752 (a deadlock can
  stop a D-Bus service from answering calls). The manifests and the pins
  are unchanged. The same update of the lock also moves six dependencies
  from `windows-sys` 0.59 to 0.52 (`arboard`, `errno`, `os_pipe`, both
  `rustix`, `tempfile`), and drops `windows-sys` 0.59 from it.
- `zbus` 5.19.2 and `zvariant` 5.15.2 in `Cargo.lock` (were 5.19.1 and
  5.15.1), through `accesskit_unix` and `atspi`, for RUSTSEC-2026-0740 (one
  D-Bus message can cut a program off the bus or use up its memory) and
  RUSTSEC-2026-0741 (untrusted data can use up memory or panic).
- `zbus` 5.19.1 in `Cargo.lock` (was 5.19.0), through `accesskit_unix`
  and `atspi`, for RUSTSEC-2026-0724: a D-Bus message with an unknown
  header field could stop the AT-SPI connection reading. The lock alone
  changes. `deny.toml` no longer ignores RUSTSEC-2026-0370, -0371 and
  -0372, which `cargo deny check` no longer meets. zbus 6 waits for
  releases of `accesskit_unix` (0.24.2 needs `zbus` ^5.19) and `atspi`
  (0.30 needs ^5.5).

### Added

- The screen's language and direction for assistive technology
  (MUI-057, UT-34): `access::Locale` (the document's `lang` and base
  direction), `Surface::locale`, published with the frame's tree, and
  `AccessBridge::update_with_locale`, which the window uses: the
  language on every node, the base direction on the window, each text
  entry's run in the direction of its first strong character, else the
  base direction (UT-05). Over AT-SPI (`accesskit_atspi_common` 0.21.2)
  only text entries say the language, as the text attribute `language`;
  no direction is exported (`docs/accessibility.md`).
- `examples/names.rs`: a right-to-left screen of file names in Arabic or
  Hebrew, with its language, for the VM test's AT-SPI probe.
- `nix/`: the VM test also runs the names example under Wayland, Arabic
  then Hebrew, and checks over AT-SPI that each entry has the Text
  interface, its value as text and the screen's language as its
  `language` text attribute, and that labels have no Text interface.
- `unicode-segmentation` (MIT OR Apache-2.0, already in the graph through
  `manyui-raster`) for the characters of a text run, and
  `accesskit_consumer` (MIT OR Apache-2.0, already in the graph through
  `accesskit_winit`) as a dev-dependency.
- `examples/instruments.rs`: the instruments of `manyui-raster`'s plant
  golden screens and four more (a KPI tile below its target, a box drawn
  as text), on six pages that fit 1024 × 768, in French or English.
- `nix/`: nixpkgs (nixos-26.05) and crane pinned, the example packaged,
  and the NixOS VM test `nix build -f nix tests.orca`: the example under
  X11 with Orca 50.3 (flat review, current object, object navigator) and
  under Wayland, its AT-SPI tree read with pyatspi, Orca's speech recorded
  from its debug log and from a speech-dispatcher module writing text
  instead of audio, and asserted. `docs/accessibility.md` records what
  Orca says for each kind, before and after.
- Instruments for assistive technology (MUI-056): `Surface::instruments`
  (the instruments of the document the frame on screen was drawn from,
  published and dropped with its tree), `Instruments`, and
  `AccessBridge::update_with`, which the window uses. As first written,
  kinds with one value are AccessKit `Meter`s with the number and, drawn
  on a scale, its bounds; LEDs, stack lights and bar graphs are `Image`s; an
  instrument drawn as its text equivalent is a `Group` saying only that
  text. As the AT-SPI adapter drops value texts, the description says
  the value text, what the drawing shows by shape (on, off, blinking,
  each tier by its label, each bar, a KPI tile's difference from its
  target), the role of the range the value is drawn in, then the host's
  text, in English or French; never a colour, never an alarm the bridge
  works out. `AccessBridge::update` alone gives an instrument as a
  `Group` saying its value text. Value, bar and KPI difference texts come
  from `manyui-raster`'s public `instrument_value_text`, `bargraph_texts`
  and `kpi_difference_text`, so what is said has one source with what is
  drawn.
- Pen input (MUI-055, for Sketcher): on Wayland the window binds
  `tablet-v2` on winit's own connection (a guest `wayland-backend` on its
  `wl_display`, dropped when the event loop exits) and reports
  `PenEvent`s to the new `Application::pen`, which does nothing by
  default: tablet and tool added or removed, proximity in and out, tip
  down and up, motion, pressure, tilt, distance, buttons and frames. Each
  tool's events are held until its frame, then reported only over a
  drawing area of the frame on screen, with positions in window pixels
  and in the area's own 0..1 coordinates; entering or leaving an area is
  reported as proximity (and tip) in or out, so each tool's events stay
  well formed. A pen event activates nothing. Pads, rotation, slider and
  wheel are not reported; no pen input on X11. `Surface::scale_factor`.
  New dependencies, all MIT or permissive: `wayland-client`,
  `wayland-backend`, `wayland-protocols`, `raw-window-handle` (already in
  the graph through winit).

- `AccessLabels` and `Application::access_labels`: a tree row's expanded
  or collapsed state and its level are also said in its description, in
  the host's language, since AccessKit's AT-SPI adapter drops them.
- Assistive technology through AccessKit (MUI-053 stage 5): the window
  gives `accesskit_winit` the accessibility tree of each presented frame
  (`AccessBridge`, `Surface::accessibility`), focus following the
  controller's; focus, click, expand, collapse and scroll into view come
  back as `AccessAction` through the same gate as keys and clicks
  (`Surface::access_action`, `Surface::run_queued`). The window is created
  hidden and shown once the adapter exists. `deny.toml` ignores the
  unmaintained `zvariant`, `zbus_names` and `zvariant_derive` advisories
  (no vulnerability) with their reason.
- Trees, tables and tiles (MUI-024 to MUI-031): `Input::Intent` with an
  intent checked against the document shown; Left and Right, `s` and `S`
  on a table and Backspace on tiles go to the focused collection;
  `Surface::focused_item`, `focused_collection`, `pointed_item` and
  `tiles_size`. Activation only on a focus a presented frame drew in view.
- `Surface::set_missing_glyphs` and `MissingGlyphs`: refuse a frame with a
  character the font cannot draw (the default), or draw it as U+FFFD.
- `Surface::set_footnote`: a public line under every screen shown, in the
  document's footer (`FOOTNOTE_ID`).
- `Surface::copy_text` and the `Clipboard` trait; `SystemClipboard` on
  `arboard` (MIT OR Apache-2.0, Wayland data-control and X11) behind the
  default feature `clipboard`, installed by `run`. Public text only:
  `is_public_text` is ported from manyui-slint `rows.rs` (gui-slint
  `c6f3072`), relicensed under MIT by its sole author Sébastien Celles on
  2026-12-24.

- `manyui-desktop` (MUI-053, stage 3, first part): public ManyUI documents
  drawn by `manyui-raster` (`3244c40`) in a `winit` window on Wayland and
  X11, presented with `softbuffer` and its damage.
- `Surface`: the headless core. A frame is acknowledged to the
  `ControllerGate` only once `present` returned `Ok` for its buffer; keys
  and clicks act only on the frame presented, and clicks are hit-tested
  against that frame's targets (MUI-022, MUI-052).
- Keys mapped as in the text console and KMS; input-method composition,
  synthetic keys and auto-repeats of non-navigation keys are ignored
  (MUI-022). Mouse clicks through `manyui_raster::Clicks`; wheel and
  touchpad scrolling.
- `Theme` and `Scheme` supplied by the host (light or dark, accent);
  `contrast` and `text_on`. Ported from manyui-slint `theme.rs` and
  `keys.rs` (gui-slint `c6f3072`), relicensed under MIT by their sole
  author Sébastien Celles on 2026-12-24.
- The window's scale factor chooses the renderer's text scale; the canvas
  is the window's physical size.
- Documents with a `Slot` are refused; no `PrivateView` is taken.
- `run`, `Application` and `WindowOptions`: the thin `winit` glue.
- `examples/demo.rs`: text, choices, an action and progress.
- `deny.toml` and a test running `cargo deny check licenses bans sources`
  (MUI-054).

### Fixed

- Two faults of the wait for a frame (the `waiting` module). A key
  typed for the row menu on screen, before the frame of a revision that
  closes it while its row keeps the focus (the row's commands no longer
  declared), waited and then acted outside the menu: Escape gave
  `Input::Cancel`, and the application left the screen; Down moved the
  rows. It now does nothing (MUI-068 CM-13), typed before that
  revision or already waiting when it comes: where the focus is now
  includes whether the row menu is open, and a key typed while the frame
  on screen shows a menu the state keys act on no longer has does
  nothing, unless the person's own key closed it (Escape, then Down,
  waits and moves the rows). And an insert of assistive technology into
  another entry, which moves the focus there and is given once a frame
  shows it focused, was lost when a key followed it before that frame:
  the key went to that entry, and dropped the insert. The insert now
  counts as waiting: the key waits behind it, and `release_held` gives
  the insert first ("AT" then "y", with a key waiting before the insert
  too).
- Text typed faster than frames is no longer lost (MUI-022, MUI-048;
  reported by MailClient on X11). A key or an input method's text that
  arrived between the application's `show()` and the next presented
  frame was refused by the gate (`GateError::NotOnScreen`) and given as
  `Input::Refused`: typing in a text entry or area lost every key but one
  per frame ("after" became "aftr" in a large area, and most of what was
  typed during a long paste). Such a key now gives `Input::Ignored` and
  waits in the queue behind a paste, with its rules: given by
  `Surface::release_held` after the frame, in order, one per presented
  frame, through the gate and the renderer as if pressed then (a held
  Enter, the KG-08a and KG-08d reveal first, edits counted in flight);
  dropped when the host moves the focus or the screen; a redraw asked
  while anything waits; at most `MAX_WAITING`; the interrupt keys never
  wait; a press, and a secondary press, do nothing meanwhile. Typed text
  (an edit, a paste, an input method's commit, an insert of assistive
  technology) never vanishes while the focus stays where it was typed:
  it waits, and is given in order. One exception, not fixed yet: an
  insert of assistive technology into another entry is lost if the
  window's focus changes before the next frame (`Surface::invalidate`
  drops it). A key that moves (a list's arrows, Tab) waits the same way.
  The other actions of assistive technology do nothing meanwhile. Show,
  then act (MUI-052): a key that acts (Enter outside a text area, the
  row menu's Enter, Primary+Enter, a key the screen binds to a command)
  waits only if all of these hold, checked when it is typed and again
  when it is given, and is dropped otherwise: typed, it gives
  `Input::Refused` as the gate refused it, which the application can
  tell the person, or `Input::Ignored` behind keys that wait; given, it
  gives nothing. The conditions: everything waiting before it is an
  edit, an input method's text or an insert, and nothing but edits was
  taken since the last frame presented, so no key moved the focus,
  the zone or the row menu (a Tab to Back or OK, a Down in the menu, the
  Menu key); no row menu is open or opening; and the state keys act on
  aims it at the same target as the frame on screen, the same kind
  (choice, row, OK, Back, command), ID, label and enabled state, nothing
  counting as a target; for Enter and Primary+Enter, the choice the
  frame marks as the answer (KG-07, the dot, the row its accessibility
  tree gives as selected) is the same too, compared between the frame
  it was typed on and the frame it is given on (a revision that removes
  a disabled first choice, or makes an action an ordinary choice, makes
  the cursor the answer with the same ID, label and state). An event that
  means nothing (Control, Shift or AltGr alone) never waits, nor does
  the auto-repeat of a key that does not repeat (a held Enter): the
  window sends both, and they would stand before the key that acts, as
  keys that are not edits. So "x" then Enter, with Send already enabled,
  still selects Send on the frame of the answer to "x"; "x" then
  Primary+Enter, when "x" is what enables Send, is dropped: the frame
  then shows Send enabled, and the next press sends. Down then Enter on
  a table, the Enter typed before the frame of the host's answer to
  Down, drops the Enter (`Input::Refused`), and the next Enter opens the
  row now shown. A choice enabled or relabelled by a revision not
  presented yet is never selected by an
  Enter typed before its frame. A held key's auto-repeat does not wait
  while the same key already waits, during a paste too: a held Down or
  Backspace moves one step per frame, and at most one more once it is
  released. The queue is its own module (`surface/waiting.rs`). A press
  and the other actions of assistive technology before a frame stay
  refused. The gate and the renderer are unchanged. The defect dates
  from the gate's first version (`manyui-gate` `d615274`): the surface
  always gave that refusal to the host, on `main` and `macos` too.
- A wheel notch no longer loses the `need` one of its lines gives (MUI-026,
  MUI-027; reported by FileManager). `Surface::scroll` kept only the last
  line's input, so a `need` from the first or second of a notch's lines was
  overwritten by the next line's redraw, and the wheel stayed at the edge
  of the rows held. The batch now stops at the first input the host must
  act on.
- A pen can click again outside drawing areas (MUI-055; reported by the
  owner, through Sketcher, on KWin/Wayland with a Wacom One). Once the
  window binds `tablet-v2`, the compositor delivers the tool through it
  only and no longer emulates the pointer, and pen events outside every
  drawing area were dropped: a pen could not press a button, a choice, a
  tree row or a tile. Outside every drawing area, tip down, tip up and
  motion are now the pointer's press, release and hover, as GTK and Qt
  treat a tablet tool outside a canvas: positions are converted to
  physical pixels with the window's scale factor, and the window gives
  them to the surface through the mouse's own path (the same targets of
  the frame on screen, the same gate, MUI-022, and the same show-then-act
  rules), on the event loop's thread. Over a drawing area pen events stay
  `PenEvent`s. Where the tip goes down decides until it comes up: a
  stroke begun over an area never clicks, even where it leaves the area
  (it is closed and reopened for the host at the area's edge, as
  before), and a press begun outside never gives pen events, even over
  an area. Leaving proximity clears the hover, the pointer leaving before
  a release cut short, so that it acts on nothing. Barrel buttons are not
  mapped.
- Pen events reach the application within a frame on Wayland, without a
  `poll_interval` (reported by Sketcher: with tablet events only, `pen`
  was called in batches of hundreds of frames, up to 30 s late). winit
  reads its socket but wakes its loop only for its own events, so tablet
  events read alone waited for some other event. A reader thread now
  blocks on the socket beside winit, as libwayland allows several
  threads to, moves the pen's events to its queue, and the queue's waker
  sends the event loop a user event; the events are still dispatched on
  the main thread, and a document the application shows for them is
  drawn in the same turn of the loop. The thread blocks in `poll` (no
  busy loop, tablet or not), stops when the window closes, and ends on
  the first error on the connection, which `run` returns as the new
  `RunError::Pen` (pen events then wait for other events, as before).
  New dependency: `rustix` (Apache-2.0 WITH LLVM-exception OR Apache-2.0
  OR MIT, already in the graph through wayland-client), for `poll`.
- The documentation builds with `RUSTDOCFLAGS="-D warnings"`: the `pen`
  module docs name its private items as code instead of linking them,
  and the `Surface::set_missing_glyphs` docs are wrapped like the rest.
