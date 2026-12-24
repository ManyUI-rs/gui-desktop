// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! The window's scale factor, as the renderer understands it.
//!
//! The window is drawn at its physical size, one canvas pixel per device
//! pixel. `manyui-raster` at `3244c40` has no scale factor of its own: it
//! chooses its text scale (1, 1.25, 1.5 or 2) from the display's dots per
//! inch, given as a physical size in millimetres. The desktop's scale
//! factor is therefore passed as the size the window would have at
//! 96 dots per inch times that factor: 1 → 1×, 1.25 → 1.25×, 1.5 → 1.5×,
//! 1.75 and above → 2×. Factors outside 0.75 to 4 leave the choice to the
//! renderer's fallback, by the window's height.

/// The physical size, in millimetres, that makes the renderer choose the
/// text scale of `scale_factor` for a `width` × `height` pixel canvas;
/// `None` for a factor that is not finite and positive.
#[must_use]
pub fn physical_mm(width: u32, height: u32, scale_factor: f64) -> Option<(u32, u32)> {
    if !scale_factor.is_finite() || scale_factor <= 0.0 {
        return None;
    }
    let dpi = 96.0 * scale_factor;
    let mm = |pixels: u32| {
        (f64::from(pixels) * 25.4 / dpi)
            .round()
            .clamp(1.0, f64::from(u32::MAX)) as u32
    };
    Some((mm(width), mm(height)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use manyui_raster::Scale;

    fn factor(width: u32, height: u32, scale_factor: f64) -> f32 {
        Scale::for_display(width, height, physical_mm(width, height, scale_factor)).factor()
    }

    #[test]
    fn the_desktop_factor_chooses_the_text_scale() {
        assert_eq!(factor(1024, 768, 1.0), 1.0);
        // A tall window at 1× is not mistaken for a large display.
        assert_eq!(factor(1920, 2100, 1.0), 1.0);
        assert_eq!(factor(1280, 960, 1.25), 1.25);
        assert_eq!(factor(1536, 1152, 1.5), 1.5);
        assert_eq!(factor(2048, 1536, 2.0), 2.0);
        assert_eq!(factor(1800, 1350, 1.75), 2.0);
        assert_eq!(factor(3000, 2000, 3.0), 2.0);
    }

    #[test]
    fn a_factor_that_is_not_one_falls_back_to_the_height() {
        assert_eq!(physical_mm(10, 10, 0.0), None);
        assert_eq!(physical_mm(10, 10, f64::NAN), None);
        assert_eq!(physical_mm(10, 10, -1.0), None);
        // Above 400 dots per inch, the renderer chooses by height.
        assert_eq!(factor(1024, 768, 5.0), 1.0);
    }
}
