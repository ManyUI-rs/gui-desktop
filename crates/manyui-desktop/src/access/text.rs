// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! Text in both directions for assistive technology (MUI-057, UT-34): the
//! screen's language and base direction, and a text entry's text run.
//!
//! The bridge sets the screen's language ([`Locale::language`], the
//! document's `lang`) on every node (`Node::language`), the base direction
//! on the window (`Node::text_direction`), and gives each text entry one
//! AccessKit text run holding its value, its characters (grapheme
//! clusters) and its direction by the first-strong rule within the field,
//! else the screen's base direction (UT-05). The entry's caret is a
//! collapsed text selection in that run.
//!
//! What reaches AT-SPI on Linux (`accesskit_atspi_common` 0.21.2): the
//! language only as the AT-SPI text attribute `language`, and only on
//! nodes with the Text interface, which are nodes with text runs: here,
//! text entries. The Accessible interface's `Locale` is always empty, and
//! no direction is exported. Speech follows the logical order, which is
//! right for right-to-left text, and is also why an override cannot
//! disguise a name in speech.

use accesskit::{Node, NodeId, Rect, Role, TextDirection, TextPosition, TextSelection};
use manyui_core::{Direction, Document};
use unicode_segmentation::UnicodeSegmentation;

/// A screen's language and base direction, as its document sets them:
/// what the bridge tells assistive technology of its text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Locale {
    language: Option<String>,
    direction: Direction,
}

impl Locale {
    /// The language (`Document::lang`) and base direction
    /// (`Document::base_direction`) of `document`.
    #[must_use]
    pub fn of(document: &Document) -> Self {
        Self {
            language: document.lang().map(str::to_owned),
            direction: document.base_direction(),
        }
    }

    /// The screen's language, a BCP 47 tag, if the document sets one.
    #[must_use]
    pub fn language(&self) -> Option<&str> {
        self.language.as_deref()
    }

    /// The screen's base direction: left to right unless the document
    /// sets one.
    #[must_use]
    pub fn direction(&self) -> Direction {
        self.direction
    }

    /// The direction of one text field of the screen: that of its first
    /// strong character, else the base direction (UT-05).
    #[must_use]
    pub fn text_direction(&self, text: &str) -> Direction {
        manyui_core::text_direction(text, self.direction)
    }
}

/// The AccessKit direction of `direction`.
#[must_use]
pub fn text_direction(direction: Direction) -> TextDirection {
    match direction {
        Direction::Ltr => TextDirection::LeftToRight,
        Direction::Rtl => TextDirection::RightToLeft,
    }
}

/// The text run of a text entry holding `value`, in `direction`, laid
/// over the entry's `bounds`.
pub(crate) fn run(value: &str, direction: Direction, bounds: Option<Rect>) -> Node {
    let mut run = Node::new(Role::TextRun);
    run.set_value(value);
    run.set_character_lengths(character_lengths(value));
    run.set_text_direction(text_direction(direction));
    if let Some(bounds) = bounds {
        run.set_bounds(bounds);
    }
    run
}

/// The logical lines of a text area's `value` (MUI-059), each with the
/// caret at its start, in scalar values, and its text, LF included: one
/// text run each. A value that is empty or ends with LF has a last line
/// that is empty, where the caret can be.
pub(crate) fn lines(value: &str) -> Vec<(u32, &str)> {
    let mut lines = Vec::new();
    let mut start = 0u32;
    for line in value.split_inclusive('\n') {
        lines.push((start, line));
        let count = u32::try_from(line.chars().count()).unwrap_or(u32::MAX);
        start = start.saturating_add(count);
    }
    if value.is_empty() || value.ends_with('\n') {
        lines.push((start, ""));
    }
    lines
}

/// The caret, `caret` scalar values into `value`, as a collapsed selection
/// in the entry's text run `run`.
pub(crate) fn caret(run: NodeId, value: &str, caret: u32) -> TextSelection {
    let position = TextPosition {
        node: run,
        character_index: character_index(value, caret),
    };
    TextSelection {
        anchor: position,
        focus: position,
    }
}

/// The caret at character `index` of the text run of `value`, in scalar
/// values into it: what assistive technology's text selection there
/// means (MUI-048 §5), the inverse of [`caret`]. An index past the end is
/// the end; one inside a grapheme cluster longer than 255 bytes is inside
/// that cluster, which the document's check refuses.
pub(crate) fn caret_at(value: &str, index: usize) -> u32 {
    let byte: usize = character_lengths(value)
        .iter()
        .take(index)
        .map(|length| usize::from(*length))
        .sum();
    let before = value.get(..byte).unwrap_or(value);
    u32::try_from(before.chars().count()).unwrap_or(u32::MAX)
}

/// The UTF-8 length of each character of `text`: of each grapheme
/// cluster, as assistive technology moves by characters. AccessKit holds
/// one byte per length: a cluster longer than 255 bytes is given as
/// several characters, cut between scalar values.
fn character_lengths(text: &str) -> Vec<u8> {
    let mut lengths = Vec::new();
    for cluster in text.graphemes(true) {
        let mut length = 0usize;
        for c in cluster.chars() {
            if length + c.len_utf8() > usize::from(u8::MAX) {
                lengths.push(u8::try_from(length).unwrap_or(u8::MAX));
                length = 0;
            }
            length += c.len_utf8();
        }
        lengths.push(u8::try_from(length).unwrap_or(u8::MAX));
    }
    lengths
}

/// The index, in the characters of [`character_lengths`], of the caret
/// `caret` scalar values into `text`. The core keeps the caret on a
/// cluster boundary; one inside a cluster counts that cluster as before
/// it.
fn character_index(text: &str, caret: u32) -> usize {
    let caret = usize::try_from(caret).unwrap_or(usize::MAX);
    let byte = text
        .char_indices()
        .nth(caret)
        .map_or(text.len(), |(at, _)| at);
    let mut index = 0;
    let mut start = 0;
    for length in character_lengths(text) {
        if start >= byte {
            break;
        }
        start += usize::from(length);
        index += 1;
    }
    index
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_cluster_is_cut_into_characters_of_at_most_255_bytes() {
        // One base letter and 200 combining marks of two bytes: 401 bytes.
        let text: String = std::iter::once('a')
            .chain(std::iter::repeat_n('\u{301}', 200))
            .collect();
        let lengths = character_lengths(&text);
        assert!(lengths.len() > 1);
        assert_eq!(
            lengths.iter().map(|n| usize::from(*n)).sum::<usize>(),
            text.len()
        );
        assert_eq!(character_index(&text, 201), lengths.len());
        assert_eq!(character_index(&text, 0), 0);
    }

    #[test]
    fn a_text_area_has_one_run_per_logical_line() {
        assert_eq!(lines(""), vec![(0, "")]);
        assert_eq!(lines("ab"), vec![(0, "ab")]);
        assert_eq!(lines("ab\ncd"), vec![(0, "ab\n"), (3, "cd")]);
        assert_eq!(lines("é\n"), vec![(0, "é\n"), (2, "")]);
        assert_eq!(lines("\n\n"), vec![(0, "\n"), (1, "\n"), (2, "")]);
    }

    #[test]
    fn a_caret_past_the_end_is_at_the_end() {
        assert_eq!(character_index("ab", 9), 2);
        assert_eq!(caret_at("ab", 9), 2);
    }

    #[test]
    fn a_character_index_gives_back_the_caret_in_scalar_values() {
        // An e with a combining acute, then x; beh with kasra, then meem.
        for value in ["e\u{301}x", "بِم", "a.txt", ""] {
            for caret in manyui_core::entry_boundaries(value) {
                let index = character_index(value, caret);
                assert_eq!(caret_at(value, index), caret, "{value:?} {caret}");
            }
        }
    }
}
