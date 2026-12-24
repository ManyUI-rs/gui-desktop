# Changelog

All notable changes to this repository are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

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
