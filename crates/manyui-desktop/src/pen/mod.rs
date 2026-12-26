// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! Pen input from graphics tablets (MUI-055).
//!
//! `winit` does not handle the compositor's tablet protocol, so the window
//! binds `tablet-v2` itself, on `winit`'s own Wayland connection
//! (`wayland`): the compositor sends a client tablet events only for its
//! own surfaces, so a second connection would never get any. On X11, or
//! on a compositor without the protocol, there is no pen input.
//!
//! The compositor's tablet events wake the window's event loop through a
//! reader thread (`watch`): winit reads the socket but wakes only for its
//! own events.
//!
//! The glue is thin and behind `PenSource`; everything else is headless:
//! `Assembler` holds each tool's events until its frame and reports the
//! frame, located over the drawing areas of the frame on screen
//! (`Shown`). The host gets [`PenEvent`]s through
//! [`crate::Application::pen`]: input, never an intent.
//!
//! Outside every drawing area the tool is the pointer instead: its tip
//! is the primary button and its motion the hover, which the window gives
//! the surface exactly as the mouse's (`PenOutput::Pointer`), so that a
//! pen taps buttons, choices, rows and tiles. A compositor no longer
//! emulates the pointer for a tool once the client binds `tablet-v2`.

mod assemble;
mod event;
mod locate;
mod raw;
mod watch;
pub(crate) mod wayland;

#[cfg(test)]
mod tests;

pub(crate) use assemble::{Assembler, PenOutput};
pub use assemble::MAX_PENDING;
pub use event::{
    Capabilities, PenEvent, PenPosition, TabletId, TabletInfo, ToolId, ToolInfo, ToolKind,
};
pub(crate) use locate::{Locate, Shown};
#[cfg(test)]
use raw::ToolEvent;
pub(crate) use raw::{PenSource, RawPen};

/// A window's pen input: where events come from and their state.
pub(crate) struct PenInput {
    source: Box<dyn PenSource>,
    assembler: Assembler,
    raw: Vec<RawPen>,
}

impl PenInput {
    pub fn new(source: Box<dyn PenSource>) -> Self {
        Self {
            source,
            assembler: Assembler::new(),
            raw: Vec::new(),
        }
    }

    /// The pen and pointer events received since the last call, in order,
    /// located with `locate`.
    pub fn pump(&mut self, locate: &dyn Locate) -> Vec<PenOutput> {
        self.source.read(&mut self.raw);
        let mut events = Vec::new();
        for raw in self.raw.drain(..) {
            self.assembler.feed(raw, locate, &mut events);
        }
        events
    }

    /// Why events stopped coming promptly, given once (see
    /// [`PenSource::failure`]).
    pub fn failure(&mut self) -> Option<std::io::Error> {
        self.source.failure()
    }
}
