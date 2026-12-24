// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! Pen positions over the frame on screen.

use manyui_raster::Targets;

use super::event::PenPosition;

/// Turns a surface-local position into a position over a drawing area.
pub trait Locate {
    /// The drawing area under surface-local (`x`, `y`), in logical
    /// pixels, and where in it; `None` outside every visible area.
    fn locate(&self, x: f64, y: f64) -> Option<PenPosition>;
}

/// The drawing areas of the frame on screen, for a window whose physical
/// pixels are `scale` logical ones. Without a frame, nothing is located.
pub struct Shown<'a> {
    pub targets: Option<&'a Targets>,
    pub scale: f64,
}

impl Locate for Shown<'_> {
    fn locate(&self, x: f64, y: f64) -> Option<PenPosition> {
        let (px, py) = (x * self.scale, y * self.scale);
        let (area, at) = self.targets?.drawing_at(px, py)?;
        Some(PenPosition {
            widget: area.id.clone(),
            surface: (px, py),
            area: at,
        })
    }
}
