// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! The pointer's events: the mouse's, and a pen's outside every drawing
//! area (MUI-055). Both reach the surface through [`Pointer::apply`]: the
//! same hover, the same targets of the frame on screen and the same gate.

use crate::surface::{Input, Surface};

/// One event of the pointer, as `winit` gives the mouse's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Pointer {
    /// It moved to (`x`, `y`), in physical pixels of the window.
    Moved { x: f64, y: f64 },
    /// It left the window: nothing is under it any more.
    Left,
    /// The primary button went down (`pressed`) or up.
    Button { pressed: bool },
    /// The secondary button went down: the right button, or Ctrl with the
    /// primary one on macOS (MUI-068 CM-03).
    Secondary,
}

impl Pointer {
    /// Give the event to `surface`, at `now_ms` on a monotonic clock: a
    /// move or a leave is hover only ([`Input::Ignored`]), but a move that
    /// drags a splitter ([`Surface::pointer_moved`]); a press and a
    /// release are [`Surface::button`]'s, and a secondary press
    /// [`Surface::secondary_button`]'s, hit-tested against the frame on
    /// screen and acting only through the gate.
    pub(crate) fn apply(self, surface: &mut Surface, now_ms: u64) -> Input {
        match self {
            Self::Moved { x, y } => surface.pointer_moved(x, y),
            Self::Left => {
                surface.pointer_left();
                Input::Ignored
            }
            Self::Button { pressed } => surface.button(pressed, now_ms),
            Self::Secondary => surface.secondary_button(),
        }
    }
}
