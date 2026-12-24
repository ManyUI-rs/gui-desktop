// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! The mouse wheel and touchpad scrolling, as lines of the controller.
//!
//! A wheel step is [`WHEEL_LINES`] lines, as on KMS; a touchpad reports
//! pixels, turned into lines of body text. Fractions are kept until they
//! make a whole line. Positive is away from the user: up.

use manyui_raster::{RasterKey, WHEEL_LINES};

/// Most lines one event scrolls, as `manyui_raster::wheel_keys`.
pub const MAX_LINES: u32 = 300;

/// Scrolling not yet turned into whole lines.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wheel {
    lines: f64,
}

impl Wheel {
    /// No scrolling pending.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Wheel steps (`winit`'s line delta).
    pub fn steps(&mut self, steps: f64) -> Vec<RasterKey> {
        self.add(steps * f64::from(WHEEL_LINES))
    }

    /// Pixels (`winit`'s pixel delta), with `line` pixels per line of body
    /// text (at least 1).
    pub fn pixels(&mut self, pixels: f64, line: u32) -> Vec<RasterKey> {
        self.add(pixels / f64::from(line.max(1)))
    }

    /// Forget a fraction left over, after a new screen.
    pub fn reset(&mut self) {
        self.lines = 0.0;
    }

    fn add(&mut self, lines: f64) -> Vec<RasterKey> {
        if !lines.is_finite() {
            return Vec::new();
        }
        self.lines += lines;
        let whole = self.lines.trunc();
        self.lines -= whole;
        let count = (whole.abs().min(f64::from(MAX_LINES))) as usize;
        let key = if whole > 0.0 {
            RasterKey::LineUp
        } else {
            RasterKey::LineDown
        };
        vec![key; count]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_is_three_lines_and_fractions_add_up() {
        let mut wheel = Wheel::new();
        assert_eq!(wheel.steps(1.0), vec![RasterKey::LineUp; 3]);
        assert_eq!(wheel.steps(-2.0), vec![RasterKey::LineDown; 6]);
        assert!(wheel.pixels(-10.0, 24).is_empty());
        assert_eq!(wheel.pixels(-20.0, 24), vec![RasterKey::LineDown]);
        wheel.reset();
        assert!(wheel.pixels(-20.0, 24).is_empty());
        assert_eq!(wheel.pixels(1e9, 0).len(), MAX_LINES as usize);
        assert!(wheel.steps(f64::NAN).is_empty());
        assert!(wheel.steps(f64::INFINITY).is_empty());
    }
}
