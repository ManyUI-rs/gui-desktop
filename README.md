# gui-desktop

`manyui-desktop`: the permissive desktop backend of ManyUI-rs (MUI-053).
It draws public ManyUI documents with `manyui-raster`, the renderer of the
KMS interface, in a `winit` window on Wayland and X11, presented with
`softbuffer`. MIT.

Design: `specification-gui-desktop/architecture/desktop-backend.md`.

## Status

Stage 3: the window, presentation, keyboard and pointer, and trees,
tables and tiles.

- **Not yet exposed to assistive technology.** Screen readers see nothing
  of the window. AccessKit is stage 5 of the design; until then, do not use
  this backend for a product that relies on assistive technology.
- **Private content is refused.** A document with a `Slot` is refused, and
  no `PrivateView` is ever taken: a compositor copies client buffers, so
  the wiping guarantees of MUI-050 cannot hold in a window.
- **Whole frames or nothing.** `manyui-raster` (`49c18fa`) refuses a frame
  holding right-to-left text or a control character anywhere (a row, a
  header, a tile label), and by default one holding a character its
  embedded Noto Sans cannot draw (CJK, emoji, …). The window then shows its
  background and the application is told (`Application::draw_failed`). A
  host showing arbitrary names (files, hosts) opts in to drawing such
  characters as U+FFFD: `Surface::set_missing_glyphs(MissingGlyphs::Replace)`.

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
(MIT OR Apache-2.0), Wayland data-control or X11, behind the default
feature `clipboard`; `run` installs it, a host may set its own
(`Surface::set_clipboard`).

## Drawn is not presented

`Surface::draw` draws into the renderer's canvas. `Surface::present` copies
the damage into the window's next buffer and presents it. Only when
`softbuffer` returned `Ok` for that buffer is the frame's token passed to
`ControllerGate::presented`, and only then do clicks hit that frame's
targets. On a desktop, `Ok` means the buffer was committed to the
compositor: the closest point a client can observe. Keys and clicks act
only on the frame presented (MUI-022, MUI-052).

## Keys

Arrows, Page Up and Down, Home and End move or scroll; Enter activates; Tab
and Shift+Tab move between trees, tables, tiles, the list and the buttons;
Escape cancels; Control+C or Control+Q interrupts. Backspace, Left, Right
and letters are returned to the application, except those a focused tree,
table or tiles takes (above). Keys during input-method composition, keys
the platform synthesises on focus, and auto-repeats of any key that is not
a navigation key are ignored: a held Enter never activates the next screen.

## Theme and scale

The application supplies light or dark and the accent (`Theme`); the
backend reads no desktop setting. The canvas is the window's physical size;
the scale factor chooses the renderer's text scale (1, 1.25, 1.5 or 2).

## What it does not do

No network, no files, no privileges. It returns selections, confirmations
and keys; the application acts on them.

## Licences

MIT. Every dependency is permissive: `cargo deny check licenses bans
sources` runs in the tests (MUI-054) and refuses copyleft and unknown
licences, `gui-slint` and Slint, and unknown git sources. `manyui-raster`
embeds Noto Sans under the SIL Open Font License 1.1: ship
`manyui_raster::NOTO_SANS_NOTICE` with any binary.

## Build

```sh
cargo test                      # headless; needs cargo-deny
cargo run --example demo        # needs a Wayland or X11 display
```
