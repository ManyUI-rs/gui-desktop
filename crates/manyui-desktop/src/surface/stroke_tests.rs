// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! The stroke cache on the surface headless (MUI-055): the setting is
//! given to every renderer the surface makes, and frames drawn with it are
//! those drawn without it.

use super::tests::{frame, Memory};
use super::*;
use manyui_core::{Stroke, StrokePoint};

/// The screen `pen`: a drawing area holding `strokes` under a paragraph.
fn pad(strokes: Vec<Stroke>) -> Document {
    Document::new(
        "pen".into(),
        "Pen".into(),
        Widget::Group {
            id: "root".into(),
            label: String::new(),
            children: vec![
                Widget::Text {
                    id: "intro".into(),
                    text: "Draw with the pen.".into(),
                },
                Widget::Drawing {
                    id: "pad".into(),
                    name: "Test area".into(),
                    text: "Strokes".into(),
                    strokes,
                },
            ],
        },
    )
    .unwrap()
}

/// A stroke of `points` points from the left edge, `y` down, its width
/// growing, as the pen draws it.
fn line(y: f32, points: usize) -> Stroke {
    Stroke {
        points: (0..points)
            .map(|index| {
                let t = (index as f32 / 24.0).min(1.0);
                StrokePoint {
                    x: t,
                    y: (y + t / 4.0).min(1.0),
                    width: t,
                }
            })
            .collect(),
    }
}

/// The hits and misses of the surface's current canvas.
fn stats(surface: &Surface) -> (u64, u64) {
    let stats = surface.stroke_cache_stats().unwrap();
    (stats.hits, stats.misses)
}

/// Show `strokes` and present the frame.
fn draw(surface: &mut Surface, target: &mut Memory, strokes: Vec<Stroke>) {
    surface.show(pad(strokes)).unwrap();
    assert_eq!(frame(surface, target), Presented::Frame);
}

#[test]
fn the_stroke_cache_is_off_by_default_and_capped() {
    let mut surface = Surface::new(Theme::default(), MissingGlyphs::Replace).unwrap();
    assert_eq!(surface.stroke_cache(), 0);
    assert_eq!(surface.stroke_cache_stats(), None, "no canvas yet");
    surface.resize(800, 600, 1.0);
    let mut target = Memory::new(2);
    let (a, b) = (line(0.1, 30), line(0.5, 9));
    draw(&mut surface, &mut target, vec![a.clone(), b.clone()]);
    draw(&mut surface, &mut target, vec![a, b]);
    // Off: every stroke painted again, nothing counted.
    assert_eq!(
        surface.stroke_cache_stats(),
        Some(StrokeCacheStats::default())
    );
    surface.set_stroke_cache(usize::MAX);
    assert_eq!(surface.stroke_cache(), MAX_STROKE_CACHE_AREAS);
    surface.set_stroke_cache(0);
    assert_eq!(surface.stroke_cache(), 0);
}

#[test]
fn the_stroke_cache_is_kept_for_every_new_canvas() {
    let mut surface = Surface::new(Theme::default(), MissingGlyphs::Replace).unwrap();
    // Set before the window has a size: the first renderer gets it.
    surface.set_stroke_cache(1);
    assert_eq!(surface.stroke_cache(), 1);
    surface.resize(800, 600, 1.0);
    assert_eq!(stats(&surface), (0, 0));
    let mut target = Memory::new(2);
    let (a, b) = (line(0.1, 30), line(0.5, 9));
    // The first stroke painted and kept, then only the one being drawn.
    draw(&mut surface, &mut target, vec![a.clone(), b.clone()]);
    assert_eq!(stats(&surface), (0, 1));
    draw(&mut surface, &mut target, vec![a.clone(), line(0.5, 20)]);
    assert_eq!(stats(&surface), (1, 1));
    // A new size: a new renderer, nothing kept, the same setting.
    surface.resize(1024, 768, 1.0);
    assert_eq!(surface.stroke_cache(), 1);
    assert_eq!(stats(&surface), (0, 0));
    draw(&mut surface, &mut target, vec![a.clone(), line(0.5, 20)]);
    draw(&mut surface, &mut target, vec![a.clone(), line(0.5, 30)]);
    assert_eq!(stats(&surface), (1, 1));
    // A new scale and a new theme: the same.
    surface.resize(1600, 1200, 2.0);
    draw(&mut surface, &mut target, vec![a.clone(), b.clone()]);
    draw(&mut surface, &mut target, vec![a.clone(), b.clone()]);
    assert_eq!(stats(&surface), (1, 1));
    surface.set_theme(Theme {
        dark: true,
        accent: None,
    });
    assert_eq!(stats(&surface), (0, 0));
    draw(&mut surface, &mut target, vec![a.clone(), b.clone()]);
    draw(&mut surface, &mut target, vec![a, b]);
    assert_eq!(stats(&surface), (1, 1));
}

#[test]
fn frames_with_the_stroke_cache_are_those_without_it() {
    let mut plain = Surface::new(Theme::default(), MissingGlyphs::Replace).unwrap();
    let mut cached = Surface::new(Theme::default(), MissingGlyphs::Replace).unwrap();
    cached.set_stroke_cache(MAX_STROKE_CACHE_AREAS);
    let (mut plain_target, mut cached_target) = (Memory::new(2), Memory::new(2));
    let (a, c) = (line(0.1, 30), line(0.8, 4));
    let frames = [
        vec![a.clone()],
        vec![a.clone(), line(0.4, 2)],
        vec![a.clone(), line(0.4, 12)],
        vec![a.clone(), line(0.4, 25), c.clone()],
        // Undone: the last stroke gone.
        vec![a.clone(), line(0.4, 25)],
        vec![a, line(0.4, 25), c],
    ];
    for (size, strokes) in [(800, 600), (640, 480)]
        .into_iter()
        .flat_map(|size| frames.iter().map(move |strokes| (size, strokes)))
    {
        for (surface, target) in [
            (&mut plain, &mut plain_target),
            (&mut cached, &mut cached_target),
        ] {
            surface.resize(size.0, size.1, 1.0);
            draw(surface, target, strokes.clone());
        }
        assert!(
            plain.pixels() == cached.pixels(),
            "{size:?}, {} strokes",
            strokes.len()
        );
    }
    assert!(stats(&cached).0 > 0, "the cache was used");
}
