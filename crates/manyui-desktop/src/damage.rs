// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! Which pixels to copy into the window's next buffer.
//!
//! `softbuffer` names a buffer by its age, not by an index: 0 when its
//! contents are unknown, 1 when it holds the frame presented last, 2 the
//! one before, and so on. The renderer's own damage (buffer 0 of
//! [`manyui_raster::GraphicalRenderer::damage_into`]) is taken once per
//! presented frame: what changed since the frame before. This module keeps
//! those changes for the last few frames, so a buffer of age `n` gets the
//! union of the last `n` changes, and anything older gets the whole
//! canvas.

use std::collections::VecDeque;

use manyui_raster::PixelRect;

/// How many frames of changes are kept: older buffers are copied whole.
pub const HISTORY: usize = 8;

/// The changes of the last frames presented, newest last.
#[derive(Clone, Debug, Default)]
pub struct DamageHistory {
    frames: VecDeque<Vec<PixelRect>>,
}

impl DamageHistory {
    /// An empty history: every buffer is copied whole.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record what the frame about to be presented changed since the frame
    /// before.
    pub fn push(&mut self, changes: Vec<PixelRect>) {
        if self.frames.len() == HISTORY {
            self.frames.pop_front();
        }
        self.frames.push_back(changes);
    }

    /// The rectangles to copy into a buffer of age `age` so that it holds
    /// the frame recorded last; `whole` when the buffer's contents are
    /// unknown or older than the history.
    #[must_use]
    pub fn for_age(&self, age: u8, whole: PixelRect) -> Vec<PixelRect> {
        let age = usize::from(age);
        if age == 0 || age > self.frames.len() {
            return vec![whole];
        }
        let mut rects: Vec<PixelRect> = self
            .frames
            .iter()
            .skip(self.frames.len() - age)
            .flatten()
            .copied()
            .filter(|rect| rect.width > 0 && rect.height > 0)
            .collect();
        if rects.len() > 64 {
            rects = rects
                .into_iter()
                .reduce(PixelRect::union)
                .into_iter()
                .collect();
        }
        rects
    }

    /// The presented buffers no longer match the history (a failed
    /// present, a new renderer): every buffer is copied whole next time.
    pub fn reset(&mut self) {
        self.frames.clear();
    }
}

/// Copy `rects` of `source` into `target`, both `width` pixels per row.
/// Rectangles, or parts of them, outside either buffer are skipped.
pub fn copy_rects(source: &[u32], target: &mut [u32], width: u32, rects: &[PixelRect]) {
    let stride = width as usize;
    if stride == 0 {
        return;
    }
    let rows = source.len().min(target.len()) / stride;
    for rect in rects {
        let x0 = (rect.x as usize).min(stride);
        let x1 = (rect.x as usize + rect.width as usize).min(stride);
        let y0 = (rect.y as usize).min(rows);
        let y1 = (rect.y as usize + rect.height as usize).min(rows);
        for row in y0..y1 {
            let start = row * stride;
            target[start + x0..start + x1].copy_from_slice(&source[start + x0..start + x1]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: u32, y: u32, width: u32, height: u32) -> PixelRect {
        PixelRect {
            x,
            y,
            width,
            height,
        }
    }

    const WHOLE: PixelRect = PixelRect {
        x: 0,
        y: 0,
        width: 4,
        height: 3,
    };

    #[test]
    fn a_buffer_of_age_n_gets_the_last_n_changes() {
        let mut history = DamageHistory::new();
        assert_eq!(history.for_age(1, WHOLE), vec![WHOLE]);
        history.push(vec![WHOLE]);
        history.push(vec![rect(0, 0, 1, 1)]);
        history.push(vec![rect(1, 1, 1, 1), rect(2, 2, 1, 1)]);
        assert_eq!(history.for_age(0, WHOLE), vec![WHOLE]);
        assert_eq!(
            history.for_age(1, WHOLE),
            vec![rect(1, 1, 1, 1), rect(2, 2, 1, 1)]
        );
        assert_eq!(
            history.for_age(2, WHOLE),
            vec![rect(0, 0, 1, 1), rect(1, 1, 1, 1), rect(2, 2, 1, 1)]
        );
        assert!(history.for_age(3, WHOLE).contains(&WHOLE));
        assert_eq!(history.for_age(4, WHOLE), vec![WHOLE]);
        history.reset();
        assert_eq!(history.for_age(1, WHOLE), vec![WHOLE]);
    }

    #[test]
    fn the_history_keeps_the_last_frames_only() {
        let mut history = DamageHistory::new();
        for x in 0..(HISTORY as u32 + 2) {
            history.push(vec![rect(x, 0, 1, 1)]);
        }
        assert_eq!(history.for_age(HISTORY as u8 + 1, WHOLE), vec![WHOLE]);
        let all = history.for_age(HISTORY as u8, WHOLE);
        assert_eq!(all.len(), HISTORY);
        assert_eq!(all[0], rect(2, 0, 1, 1));
        // Nothing changed: nothing to copy.
        history.push(vec![]);
        assert!(history.for_age(1, WHOLE).is_empty());
    }

    #[test]
    fn copies_only_the_rectangles_and_clips_them() {
        let source: Vec<u32> = (0..12).collect();
        let mut target = vec![99; 12];
        copy_rects(
            &source,
            &mut target,
            4,
            &[rect(1, 1, 2, 1), rect(3, 2, 5, 5)],
        );
        assert_eq!(target, vec![99, 99, 99, 99, 99, 5, 6, 99, 99, 99, 99, 11]);
        copy_rects(&source, &mut target, 0, &[WHOLE]);
        copy_rects(&source, &mut target, 4, &[WHOLE]);
        assert_eq!(target, source);
    }
}
