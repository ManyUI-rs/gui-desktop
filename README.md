# gui-desktop

`manyui-desktop`: the permissive desktop backend of ManyUI-rs (MUI-053).
It draws public ManyUI documents with `manyui-raster`, the renderer of the
KMS interface, in a `winit` window on Wayland and X11, presented with
`softbuffer`. MIT. It also builds for macOS and Windows, which are not
qualified yet (see Platforms).

Design: `specification-gui-desktop/architecture/desktop-backend.md`.

## Status

Stages 3 and 5: the window, presentation, keyboard and pointer, trees,
tables and tiles, and assistive technology through AccessKit.

- **Assistive technology: instruments heard with Orca.** The tree and the
  actions are covered by headless tests; instruments are also read by
  Orca 50.3 in a NixOS VM (`nix/`, below). The other widgets have not
  been through Orca yet.
- **Private content is refused.** A document with a `Slot` is refused, and
  no `PrivateView` is ever taken: a compositor copies client buffers, so
  the wiping guarantees of MUI-050 cannot hold in a window.
- **Whole frames or nothing.** `manyui-raster` (`main` `be39e06`,
  MUI-057) draws public text in both directions, shaped, with
  Noto Sans Arabic and Hebrew beside Noto Sans, each field as its own
  bidirectional isolate, and control characters as visible escapes; a
  right-to-left document is laid out mirrored (UT-20). A
  character none of its fonts can draw (CJK, emoji, …) is drawn as the
  host chose, with no default: `Surface::new(theme, missing)` and
  `WindowOptions::new(missing)` take a `MissingGlyphs`. Most screens
  choose `Replace`, one U+FFFD per grapheme cluster. A screen where a
  replaced character could mislead (a destructive confirmation, where two
  different names must never look alike) chooses `Refuse`, also with
  `Surface::set_missing_glyphs` for that screen; the window then
  shows its background and the application is told
  (`Application::draw_failed`), with the script and the offset, never the
  text.

## Platforms

- **Linux, Wayland and X11: qualified.** Every test below runs there.
- **macOS and Windows: not qualified (MUI-060 PF-03).** The crate builds
  for them with the same `winit`, `softbuffer` and AccessKit crates
  (PF-01), but until its tests, headless goldens and window tests, have
  passed on a machine of that platform, neither is supported.
- What differs there: Primary is Cmd on macOS (shortcuts, Cmd+V in a
  text entry, PF-05), Option types text and is never a shortcut (PF-06),
  Ctrl+click is the secondary click, Control+C and Control+Q still
  interrupt, and Cmd+Q is the application menu's Quit, which ends the
  process without `run` returning. Assistive technology goes through
  AccessKit's NSAccessibility and UI Automation adapters, which no screen
  reader has checked yet (PF-09). On macOS, `softbuffer` gives a new
  buffer on every present, so the whole canvas is copied each time.
- Linux only (PF-10): the pen input of tablets (`tablet-v2`, MUI-055),
  the KMS interface (`manyui-kms`). Drawing areas are drawn everywhere.
- Xcode's command-line tools and the Windows SDK are build tools, never
  in the dependency graph (PF-11).

### On a Mac

Prerequisites: Xcode's command-line tools (`xcode-select --install`) and
Rust through rustup (<https://rustup.rs>, 1.85 or later). The pinned
ManyUI-rs crates come from GitHub on the first build. Then, from the
repository's root:

```sh
cargo run -p manyui-desktop --example regions
```

Any other example runs the same way (`demo`, `form`, `file_rows`,
`instruments -- en`, `names -- ar`), and `cargo test` runs the headless
tests (it needs `cargo-deny`: `cargo install cargo-deny`).

## Assistive technology

`manyui-raster` builds an accessibility tree with every frame it draws,
from the public document only. The surface keeps it with the frame and
publishes it only once that frame is presented (`Surface::accessibility`),
as with the frame's pointer targets; the window gives it whole to
`accesskit_winit` after each presented frame (AT-SPI on Linux), and the
window alone, named by its title, while the background is shown.

- Roles: the window, the title (heading), texts (label), groups, links,
  buttons (choices drawn as buttons, OK, Back), list items (choices drawn
  as rows), progress bars (value and range), masked fields (password
  input, value "masked field, N characters": never content), trees and
  their rows (level, position in set, expanded, selected), tables (row and
  column counts), header rows, column headers (sort direction), rows and
  cells, tiles (a list holding the selected tile, named with its label and
  detail), drawing areas (canvas, named with their name and described by
  the host's text equivalent, MUI-055), instruments (MUI-056, below).
- AccessKit's AT-SPI adapter (`accesskit_atspi_common` 0.21.2) passes on
  neither a tree row's expanded state nor its level, nor Expand and
  Collapse actions (only click, focus and scroll). The bridge keeps the
  AccessKit properties and also says the state ("expanded", "collapsed",
  for expandable rows) and "level n" in the row's description, in the
  host's language (`AccessLabels`, `Application::access_labels`); the
  name stays the row's cells.
- Instruments (MUI-056, display only), no action, no focus:
  - gauges, meters, dials, tanks, thermometers, fills, analog indicators,
    seven-segment displays and KPI tiles are AccessKit `Meter`s (AT-SPI
    level bar); LEDs, stack lights and bar graphs are `Image`s; an
    instrument the renderer drew as its text equivalent in a box
    (`Targets::instrument_fallbacks`) is a `Group` (AT-SPI panel);
  - the name says what the drawing shows, in this order and in the
    host's language (`AccessLabels`): the instrument's name, its value
    text (`display`, or the value as drawn with its unit, from
    `manyui_raster::instrument_value_text`), what it shows by shape (an
    LED on or off; each stack light tier by its label: on, off, blinking;
    each bar's name and value; a KPI tile's difference from its target),
    then the role of the host's range the value is drawn in ("in the
    alarm range"); a box drawn as text is named with its name and text.
    Never a colour. The description is the host's text, unless it only
    repeats the value. The bridge works out no alarm: it says where the
    scale draws the value; the host's text says what the host derived;
  - no number and no bounds (no AT-SPI Value interface): Orca 50.3 speaks
    a Value number as Python writes it ("4.2" on a French screen) and its
    flat review then says "blank" instead of the name. What Orca says for
    each kind, in French and English, is in `docs/accessibility.md`,
    observed by the VM test `nix build -f nix tests.orca`. The surface
    keeps the instruments of the document drawn with the frame and
    publishes them with its tree (`Surface::instruments`,
    `AccessBridge::update_with`).
- Text in both directions (MUI-057, UT-34): the screen's language
  (`Document::with_lang`) is set on every node (`Node::language`) and its
  base direction on the window (`Node::text_direction`). A text entry
  (MUI-048) is an AccessKit `TextInput`, editable unless disabled
  (caret and insert through the renderer, never `SetValue`), holding one
  text run: its value, its characters
  (grapheme clusters), and its direction by the first strong character
  of the field, else the screen's base direction (UT-05); its caret is a
  collapsed text selection. The surface keeps the document's language
  and direction with the frame (`Surface::locale`,
  `AccessBridge::update_with_locale`). What reaches AT-SPI on Linux with
  `accesskit_atspi_common` 0.21.2: the language only as the text
  attribute `language`, and only on nodes with the Text interface, which
  are those with text runs: text entries. Labels, buttons and the other
  nodes say no language over AT-SPI, the Accessible interface's locale
  is always empty, and no direction is exported. Speech follows the
  logical order, which is right for right-to-left text and is also why
  an override cannot disguise a name in speech. Masked fields have no
  text run. See `docs/accessibility.md`.
- Bounds in window pixels; focus is the controller's focus as the
  presented frame drew it.
- Actions (`Surface::access_action`): focus and scroll into view point at
  the node as a pointer press does; click presses it as Enter does once a
  presented frame shows it focused, pointing at it first otherwise
  (`Surface::run_queued` after the next presented frame); expand and
  collapse use the row's expander the same way. All go through the gate:
  nothing acts on a frame not presented, and one action per frame as with
  keys.

`accesskit` (MIT OR Apache-2.0) and `accesskit_winit` (Apache-2.0) bring
`zbus` 5 and the `atspi` crates (MIT, or MIT OR Apache-2.0); three of the
`zbus` value crates are flagged unmaintained (no vulnerability) and
ignored in `deny.toml` with their reason.

## Trees, tables and tiles

`manyui-raster` draws them and its controller keeps one focus per tree,
table or tiles (MUI-024 to MUI-031). Keys and clicks on them give
`Input::Intent`, already checked against the document shown; the
application checks it again and decides. Activation, toggles, sorting and
zooming out act only on a focus that a presented frame drew whole and in
view. While one has the focus it also takes Left and Right, `s` and `S` on
a table, and Backspace on tiles; elsewhere these are the application's
(`Input::Key`). `Surface::focused_item`, `focused_collection` and
`pointed_item` name what has the focus and what is under the pointer;
`Surface::tiles_size` is the area to lay tiles out for.

## Footnote and clipboard

`Surface::set_footnote` adds a line of public text under the footer of every
screen shown after it (the application's keys, say), in place while the body
scrolls. `Surface::copy_text` copies one line of public text (no control or
bidirectional formatting character) to the system clipboard: `arboard`
(MIT OR Apache-2.0), Wayland data-control or X11 (the general pasteboard
on macOS, the Windows clipboard), behind the default
feature `clipboard`; `run` installs it, a host may set its own
(`Surface::set_clipboard`).

## Drawn is not presented

`Surface::draw` draws into the renderer's canvas. `Surface::present` copies
the damage into the window's next buffer and presents it. Only when
`softbuffer` returned `Ok` for that buffer is the frame's token passed to
`ControllerGate::presented`, and only then do clicks hit that frame's
targets. On a desktop, `Ok` means the buffer was committed to the
compositor: the closest point a client can observe. Keys and clicks act
only on the frame presented (MUI-022, MUI-052). Text typed before that
frame is on screen (an edit, a paste, an input method's commit, an
insert of assistive technology) is not lost while the focus stays where
it was typed: it waits, and is given on the frame once presented, in
order, as a key that moves (an arrow, Tab) is; a click then does
nothing. One exception, not fixed yet: an insert of assistive technology
into another entry is lost if the window's focus changes before the
next frame. A key that acts (Enter outside a text area, the row menu's
Enter, Primary+Enter, a key bound to a command) waits only behind edits,
with no row menu open or opening, and while it aims at the same choice,
row, OK, Back or command as the frame on screen, with the same label and
enabled state. Otherwise it is dropped, and the application gets
`Input::Refused`, which it can tell the person, or `Input::Ignored` when
the key was typed behind keys that wait. So Down then Enter on a table,
the Enter typed before the frame of the host's answer to Down, drops the
Enter, and the next Enter opens the row now shown. "x" then Enter with
Send already enabled sends on the next frame, but "x" then
Primary+Enter, when "x" is what enables Send, is dropped: the frame
shows Send, and the next press sends. The answer the frame marks (the
dot) must be the same too. A modifier pressed alone waits for nothing,
and a held key's auto-repeat does not pile up behind the frames.

## Keys

Arrows, Page Up and Down, Home and End move or scroll; Enter activates; Tab
and Shift+Tab move between trees, tables, tiles, the list and the buttons;
Escape cancels; Control+C or Control+Q interrupts, on macOS too. Backspace, Left, Right
and letters are returned to the application, except those a focused tree,
table or tiles takes (above). Keys during input-method composition, keys
the platform synthesises on focus, and auto-repeats of any key that is not
a navigation key are ignored: a held Enter never activates the next screen.

In a focused text entry (MUI-048), typed text in any script, an input
method's commit and Control+V (Cmd+V on macOS: the clipboard's text) are
inserts, and
Backspace, Delete, Left, Right, Home and End are edits, all sent to the
renderer, whose answer comes back as `Input::Entry` for the application
to check and apply; Escape, Tab, Shift+Tab, Up, Down, Page Up and Down and
Control+Q keep their meaning. Control+C (Cmd+C on macOS) copies the
entry's whole value and never interrupts there, but on a screen holding a
masked field, where it stays Interrupt; on macOS Control+C still
interrupts. Enter in a field answers only a screen
marked `with_ok()`, as OK does: with its first choice when it is enabled
and not an action, or a choice the person put the cursor on; elsewhere it
selects nothing (MUI-052). The input method is allowed
only while a text entry is focused, and a masked field takes no key, no
paste and no input method. The composition is not drawn yet.
Control+Enter (Cmd+Enter on macOS) does what Enter does there on a screen
marked `with_ok()` without a masked field, and nothing elsewhere;
Control+Home and Control+End (Cmd) go to the start and end.

In a focused text area (MUI-059 stage 1), typed text and an input
method's commit insert, and Enter inserts a line break; Backspace,
Delete, Left and Right edit; Up, Down, Page Up, Page Down, Home and End
move the caret by the rows of the frame on screen; Control+Home and
Control+End (Cmd on macOS) go to the start and end of the value.
Control+V (Cmd+V) pastes the clipboard's plain text, line breaks made LF
and each TAB one space, a long paste cut into several edits, one per
frame, what is typed meanwhile following it in order and a click doing
nothing until it is in; Control+C
(Cmd+C) copies the whole value, and never interrupts there but beside a
masked field; Control+Q does. Control+Enter (Cmd+Enter) never inserts a line break: on a screen
marked `with_ok()` without a masked field it is OK, and elsewhere
nothing. Tab and Shift+Tab leave the area, Escape is Back. Shift with a
caret key, Control+A, X, Z and Y (Cmd) do nothing until selections and
undo come. The input method's candidates go by the caret. Assistive
technology reads a multiline text input, one text run per line, with
its caret.

## Theme and scale

The application supplies light or dark and the accent (`Theme`); the
backend reads no desktop setting. The accent fills the focus and marks and
colours the links: `manyui-raster` keeps it as a fill and mark from 3:1
against the background and the surface, and in links from 4.5:1, and puts
the scheme's own colour in its place otherwise. The canvas is the window's physical size;
the scale factor chooses the renderer's text scale (1, 1.25, 1.5 or 2).

## What it does not do

No network, no files, no privileges. It returns selections, confirmations,
entry edits and keys; the application acts on them.

## Licences

MIT. Every dependency is permissive: `cargo deny check licenses bans
sources` runs in the tests (MUI-054) and refuses copyleft and unknown
licences, `gui-slint` and Slint, and unknown git sources, in the graph
of every target `deny.toml` names: Linux, macOS and Windows (MUI-060
PF-02). `manyui-raster`
embeds Noto Sans, Noto Sans Arabic and Noto Sans Hebrew under the SIL
Open Font License 1.1: ship every notice of `manyui_raster::FONT_NOTICES`
(each family, its directory under `fonts/` and its `OFL.txt`) with any
binary, rather than naming a font directory.

## Build

```sh
cargo test                      # headless; needs cargo-deny
cargo run --example demo        # needs a Wayland or X11 display
cargo run --example instruments -- fr   # instrument pages, fr or en
cargo run --example names -- he         # file names, ar or he
cargo run --example form        # two text entries, checked on OK
cargo run --example revision_focus  # a focus moved by a revision
cargo run --example file_rows   # item commands and a row menu
cargo run --example regions     # layout regions, splitters
nix build -f nix tests.orca     # what Orca says for them (NixOS VMs)
```

`nix/` pins nixpkgs (nixos-26.05) and crane as DiskMap's NixOS
repository does (`pins.json`), packages the instruments example
(`instruments.nix`) and holds the VM test (`tests/orca-instruments.nix`,
with the pyatspi probe `tests/atspi-probe.py`). It writes `report.json`,
the AT-SPI trees and Orca's debug logs to its output.
