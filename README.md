# gui-desktop

`manyui-desktop`: the permissive desktop backend of ManyUI-rs (MUI-053).
It draws public ManyUI documents with `manyui-raster`, the renderer of the
KMS interface, in a `winit` window on Wayland and X11, presented with
`softbuffer`. MIT.

Design: `specification-gui-desktop/architecture/desktop-backend.md`.

## Status

Stage 3, first part: the window, presentation, keyboard and pointer.

- **Not yet exposed to assistive technology.** Screen readers see nothing
  of the window. AccessKit is stage 5 of the design; until then, do not use
  this backend for a product that relies on assistive technology.
- **Private content is refused.** A document with a `Slot` is refused, and
  no `PrivateView` is ever taken: a compositor copies client buffers, so
  the wiping guarantees of MUI-050 cannot hold in a window.
- Trees, tables and tiles are refused by `manyui-raster` at the pinned
  revision (`3244c40`); the host falls back to another renderer.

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
and Shift+Tab move between the list and the buttons; Escape cancels;
Control+C or Control+Q interrupts. Backspace, Left, Right and letters are
returned to the application. Keys during input-method composition, keys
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
