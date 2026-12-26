# Changelog

All notable changes to this repository are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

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

- The first key after a change of keyboard focus is no longer lost. A
  compositor enters the window again when a keyboard or its keymap
  changes (sway does for each virtual keyboard, so each `wtype` call lost
  its first key, and a lone End, Backspace, Tab or Enter did nothing),
  and winit gives that as `WindowEvent::Focused`, which closed keys until
  the next frame was presented: a key in the same batch of events came
  before that frame and was refused. The window now calls the new
  `Surface::focus_changed`: keys still close and a redraw is asked for,
  but an edit of the focused text entry typed meanwhile (text, an input
  method's text, Backspace, Delete, Left, Right, Home, End, Control+V)
  is held, at most `MAX_HELD_EDITS` (64), and `Surface::release_held`
  gives the edits after the next frame, one per frame and in key order,
  only while that frame shows the same screen, revision and entry. Any
  other key (Enter, Escape, Tab, Up, Down, Control+C or Q) is still
  refused and drops them, as do a click, the wheel, an action of
  assistive technology, another document or revision, and a key typed
  before they are given. Nothing is held while keys are closed for a
  revision not yet presented, nor while a masked field (`SecretEntry`,
  MUI-047) is on screen; `Surface::held_edits` gives their count, never
  their text.
- The documentation builds with `RUSTDOCFLAGS="-D warnings"`: the `pen`
  module docs name its private items as code instead of linking them,
  and the `Surface::set_missing_glyphs` docs are wrapped like the rest.
