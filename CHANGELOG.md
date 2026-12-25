# Changelog

All notable changes to this repository are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- `manyui-raster` pinned at `main` `7d31370`, and `manyui-core` /
  `manyui-gate` at `manyui-rs` `main` `ed39b33`, the revision that raster
  uses (one `manyui-core` per build). Instruments (`Widget::Instrument`,
  MUI-056) are drawn natively, or as their text equivalent in a box
  (`Targets::instrument_fallbacks`), and come with `Role::Instrument`
  in the accessibility tree. Text entries (MUI-048) are drawn by the
  renderer, but this window does not edit them yet: it sends no
  `RasterKey::Edit`, so no edit is ever in flight and no key is held
  (`RasterKey::ReleaseHeld` is never needed); `RasterOutcome::Entry`
  would be a redraw, a press in an entry's box (`Target::Entry`) only
  focuses it, and a `Role::TextInput` node is given as a label.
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

### Added

- Instruments for assistive technology (MUI-056): `Surface::instruments`
  (the instruments of the document the frame on screen was drawn from,
  published and dropped with its tree), `Instruments`, and
  `AccessBridge::update_with`, which the window uses. Kinds with one
  value are AccessKit `Meter`s with the number and, drawn on a scale,
  its bounds; LEDs, stack lights and bar graphs are `Image`s; an
  instrument drawn as its text equivalent is a `Group` saying only that
  text. As the AT-SPI adapter drops value texts, the description says
  the value text, what the drawing shows by shape (on, off, blinking,
  each tier by its label, each bar, a KPI tile's difference from its
  target), the role of the range the value is drawn in, then the host's
  text, in English or French; never a colour, never an alarm the bridge
  works out. `AccessBridge::update` alone gives an instrument as a
  `Group` saying its value text.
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
