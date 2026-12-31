// SPDX-FileCopyrightText: 2026 ManyUI-rs contributors
// SPDX-License-Identifier: MIT

//! Where the caret of a text area is drawn (MUI-059 TA-53), for the input
//! method's candidates: `manyui-raster` 6281452 gives the caret's offset
//! and the area's box, but not the caret's place, so it is found on the
//! frame's pointer targets, which put a press on the nearest caret stop of
//! the nearest row drawn.
//!
//! Each pixel row of the box is hit at its left and right edges: the caret
//! stops between give the text row it falls on, and the rows are told
//! apart by those stops. The caret's row is the last one whose stops span
//! it (a soft wrap's offset ends one row and starts the next, where the
//! caret is drawn). On that row, the caret is at the middle of the pixels
//! a press would put it at. On a row mixing directions the stops between
//! its edges may not span the caret: then the caret is not found, and the
//! window uses the area's box, as for a text entry.

use manyui_raster::{PixelRect, Target, Targets};

/// The width of the caret given, in physical pixels: the raster draws a
/// 2-pixel bar at scale 1.
const WIDTH: u32 = 2;

/// The caret `caret` of the text area `entry` (its index in
/// [`Target::Entry`]), whose box the frame drew at `area` with rows of
/// `line` pixels, as the frame's `targets` place it: one row high,
/// [`WIDTH`] pixels wide. `None` when the frame does not show the caret's
/// row.
pub(super) fn caret_rect(
    targets: &Targets,
    entry: usize,
    caret: u32,
    area: PixelRect,
    line: u32,
) -> Option<PixelRect> {
    if area.width == 0 || area.height == 0 || line == 0 {
        return None;
    }
    let at = |x: u32, y: u32| match targets.hit(x, y) {
        Some(Target::Entry { entry: hit, caret }) if hit == entry => Some(caret),
        _ => None,
    };
    let left = area.x;
    let right = area.x + area.width - 1;
    let bottom = area.y + area.height;
    // The caret's row: its first pixel row, and the one after its last.
    // Above the first row and below the last, a press goes to them: those
    // pixels are counted in.
    let mut found: Option<(u32, u32)> = None;
    let mut row: Option<((u32, u32), u32)> = None;
    for y in area.y..=bottom {
        let span = if y < bottom {
            at(left, y)
                .zip(at(right, y))
                .map(|(a, b)| (a.min(b), a.max(b)))
        } else {
            None
        };
        match row {
            Some((current, _)) if Some(current) == span => continue,
            Some(((low, high), top)) if (low..=high).contains(&caret) => {
                found = Some((top, y));
            }
            _ => {}
        }
        row = span.map(|span| (span, y));
    }
    let (mut top, mut end) = found?;
    if end - top > line + line / 2 {
        // The first or the last row, with the box's margin: one row high
        // from its inner edge.
        if end == bottom {
            // The last row, or the only one: from its top.
            end = top + line;
        } else if top == area.y {
            // The first row: up to its bottom.
            top = end.saturating_sub(line).max(area.y);
        }
    }
    let middle = top + (end - top) / 2;
    // The pixels a press on that row puts each caret stop at, left to
    // right: the caret is half way between the stops' boundaries.
    let mut runs: Vec<(u32, u32, u32)> = Vec::new();
    for x in left..=right {
        let Some(stop) = at(x, middle) else {
            continue;
        };
        match runs.last_mut() {
            Some((last, _, to)) if *last == stop => *to = x,
            _ => runs.push((stop, x, x)),
        }
    }
    let index = runs.iter().position(|(stop, _, _)| *stop == caret)?;
    let (_, first, last) = runs[index];
    let centre = |(_, from, to): (u32, u32, u32)| from + (to - from) / 2;
    let x = match (first == left, last == right) {
        (false, false) => centre(runs[index]),
        // The row's last stop: as far past its boundary as the stop before
        // is before it.
        (false, true) if index > 0 => (2 * first).saturating_sub(centre(runs[index - 1])),
        // The row's first stop, likewise.
        (true, false) if index + 1 < runs.len() => {
            (2 * last).saturating_sub(centre(runs[index + 1]))
        }
        _ => left,
    };
    Some(PixelRect {
        x: x.clamp(first, last),
        y: top,
        width: WIDTH,
        height: end - top,
    })
}
