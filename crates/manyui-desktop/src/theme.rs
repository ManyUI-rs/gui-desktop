// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT
//
// Ported from manyui-slint theme.rs (gui-slint c6f3072), relicensed under
// MIT by its sole author Sébastien Celles on 2026-12-24.

//! Light and dark colours, and an accent such as the desktop's (A11Y-004).
//!
//! The host supplies the theme: `manyui-desktop` reads no desktop setting
//! by itself. The renderer then checks every colour pair of the scheme it
//! draws with ([`manyui_raster::Scheme::accessible`]).

use manyui_raster::{Rgb, Scheme as Colours, Style};

/// The colour scheme the desktop prefers, as the host reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    /// The host says nothing (a desktop without the setting).
    Unknown,
    /// Light backgrounds.
    Light,
    /// Dark backgrounds.
    Dark,
}

/// The colours of a window: light or dark, and an accent for the focus,
/// such as the desktop's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Theme {
    /// Light text on dark backgrounds.
    pub dark: bool,
    /// The focus's background, the marks and the links; `None` for the
    /// scheme's own blue. The text on it is black or white, whichever
    /// contrasts more. The renderer's check keeps it as a fill and mark
    /// from 3:1 against the background and the surface, and as the links'
    /// colour from 4.5:1; below, each is replaced by the scheme's own.
    pub accent: Option<Rgb>,
}

impl Theme {
    /// The theme for a scheme the desktop reports, with `accent`: dark only
    /// when the desktop says dark.
    #[must_use]
    pub fn for_scheme(scheme: Scheme, accent: Option<Rgb>) -> Self {
        Self {
            dark: scheme == Scheme::Dark,
            accent,
        }
    }

    /// The renderer's colours for this theme, before its contrast check.
    #[must_use]
    pub fn colours(self) -> Colours {
        let mut colours = if self.dark {
            Colours::dark()
        } else {
            Colours::light()
        };
        if let Some(accent) = self.accent {
            colours.accent = accent;
            colours.on_accent = text_on(accent);
            colours.focus = accent;
            colours.link = accent;
        }
        colours
    }

    /// The renderer's style for this theme, with the product name shown in
    /// the header, if any.
    #[must_use]
    pub fn style(self, product: Option<String>) -> Style {
        Style {
            scheme: self.colours(),
            product,
            logo_svg: None,
        }
    }
}

/// Contrast ratio (WCAG 2) of two colours, from 1 to 21.
#[must_use]
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    a.contrast(b)
}

/// Black or white, whichever reads better on `background`.
#[must_use]
pub fn text_on(background: Rgb) -> Rgb {
    let (black, white) = (Rgb(0, 0, 0), Rgb(0xff, 0xff, 0xff));
    if contrast(black, background) >= contrast(white, background) {
        black
    } else {
        white
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use manyui_raster::TEXT_CONTRAST;

    #[test]
    fn text_on_any_accent_reaches_aa() {
        for value in (0..=0xff_ffff_u32).step_by(0x01_0305) {
            let background = Rgb((value >> 16) as u8, (value >> 8) as u8, value as u8);
            assert!(contrast(text_on(background), background) >= TEXT_CONTRAST);
        }
        assert_eq!(text_on(Rgb(0, 0, 0)), Rgb(255, 255, 255));
        assert_eq!(text_on(Rgb(255, 255, 255)), Rgb(0, 0, 0));
    }

    #[test]
    fn the_scheme_follows_dark_and_the_accent() {
        assert_eq!(Theme::default().colours(), Colours::light());
        let dark = Theme::for_scheme(Scheme::Dark, None);
        assert_eq!(dark.colours(), Colours::dark());
        assert_eq!(Theme::for_scheme(Scheme::Unknown, None), Theme::default());
        let accent = Rgb(120, 0, 120);
        let themed = Theme {
            dark: false,
            accent: Some(accent),
        }
        .colours();
        assert_eq!(themed.accent, accent);
        assert_eq!(themed.focus, accent);
        assert_eq!(themed.on_accent, Rgb(255, 255, 255));
        // A brand accent that passes is kept by the renderer's check.
        assert_eq!(themed.accessible().accent, accent);
    }

    #[test]
    fn an_unreadable_accent_is_replaced_by_the_check() {
        let themed = Theme {
            dark: false,
            accent: Some(Rgb(250, 250, 120)),
        }
        .style(Some("Demo".into()));
        assert_eq!(themed.product.as_deref(), Some("Demo"));
        let checked = themed.scheme.accessible();
        assert!(checked.passes());
        assert_eq!(checked.accent, Colours::light().accent);
    }

    #[test]
    fn links_take_the_accent_and_a_mark_needs_only_three_to_one() {
        // A passing accent colours the links too.
        let accent = Rgb(120, 0, 120);
        let themed = Theme {
            dark: false,
            accent: Some(accent),
        }
        .colours();
        assert_eq!(themed.link, accent);
        assert_eq!(themed.accessible().link, accent);
        // An accent between 3:1 and 4.5:1 on the background and the
        // surface is a mark the renderer keeps, while links, which are
        // text, fall back to the scheme's own.
        let light = Colours::light();
        let mark = Rgb(48, 128, 208);
        for background in [light.background, light.surface] {
            let ratio = contrast(mark, background);
            assert!((3.0..4.5).contains(&ratio), "{ratio}");
        }
        let checked = Theme {
            dark: false,
            accent: Some(mark),
        }
        .colours()
        .accessible();
        assert_eq!((checked.accent, checked.focus), (mark, mark));
        assert_eq!(checked.link, light.link);
        assert!(checked.passes());
    }
}
