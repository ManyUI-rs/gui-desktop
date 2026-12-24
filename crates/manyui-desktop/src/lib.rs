// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! Draws public ManyUI documents in a desktop window (MUI-053).
//!
//! The permissive desktop backend of ManyUI-rs: the documents
//! `manyui-raster` draws for Linux KMS, in a `winit` window on Wayland or
//! X11, presented with `softbuffer`. The renderer is the same; only the
//! platform changes (design `desktop-backend.md`).
//!
//! # Drawn is not presented
//!
//! A [`Surface`] draws through a [`manyui_raster::ControllerGate`]. A frame
//! counts as presented only once `softbuffer` returned `Ok` for the buffer
//! holding it; only then is its token acknowledged and are its pointer
//! targets the ones clicks hit. Keys and clicks act on the frame presented,
//! never on one drawn and not yet shown (MUI-022, MUI-052). On a desktop,
//! `Ok` means the buffer was committed to the compositor.
//!
//! # Keys and pointer
//!
//! Keys map to the keys of the text console and KMS ([`Key`]); input-method
//! composition, synthetic keys and auto-repeated activation keys are
//! ignored (MUI-022). A press on a target focuses it; a release acts on a
//! button, or on a list row clicked twice ([`manyui_raster::Clicks`]).
//!
//! # Public screens only
//!
//! A document with a `Slot` is refused ([`ShowError::OnScreenOnly`]) and no
//! `PrivateView` is ever taken: a compositor copies client buffers, so the
//! wiping guarantees of MUI-050 cannot hold in a window. Trees, tables and
//! tiles are refused by the renderer at this revision
//! ([`DrawError::Refused`]).
//!
//! # Not yet
//!
//! The window is not exposed to assistive technology yet (AccessKit is
//! stage 5 of the design). No network, no files, no privileges: the
//! application acts on what the surface returns.
//!
//! # Fonts
//!
//! `manyui-raster` embeds Noto Sans under the SIL Open Font License 1.1:
//! ship [`manyui_raster::NOTO_SANS_NOTICE`] with any binary.

pub mod damage;
pub mod keys;
pub mod scale;
mod surface;
pub mod theme;
pub mod wheel;
mod window;

pub use keys::{decode, Key, KeyEvent, KeyFilter};
pub use surface::{
    DrawError, Fit, Input, PlatformError, PresentError, PresentTarget, Presented, ShowError,
    Surface,
};
pub use theme::{contrast, text_on, Scheme, Theme};
pub use window::{run, Application, Control, RunError, WindowOptions};

/// The documents and labels.
pub use manyui_core;
/// The renderer, for its colours, targets and errors.
pub use manyui_raster;
