//! Where a note can be split before a heading: the "Split before this heading" choices.

use serde::{Deserialize, Serialize};

use crate::markdown::dialect::comment_byte_ranges;
use crate::markdown::heading_spans;

/// A heading the note can be split before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct HeadingSplitPoint {
    /// Heading depth 1–6.
    pub level: u8,
    pub text: String,
    /// UTF-8 byte offset where the heading's markdown starts: the `split_at` that makes this
    /// heading the first line of the second note.
    pub byte_start: usize,
}

/// The headings of `body` (the editor's text, saved or not) that a split can land before, in
/// document order. Uses the same markdown parser as the rest of core, so a `#` inside a code
/// block or a `%%comment%%` is never offered. A heading with nothing but whitespace before it is
/// left out: splitting there would leave the first note empty.
pub fn heading_split_points(body: &str) -> Vec<HeadingSplitPoint> {
    let comments = comment_byte_ranges(body);
    heading_spans(body)
        .into_iter()
        .filter(|heading| {
            !comments
                .iter()
                .any(|comment| comment.start < heading.byte_end && heading.byte_start < comment.end)
        })
        .filter(|heading| !body[..heading.byte_start].trim().is_empty())
        .map(|heading| HeadingSplitPoint {
            level: heading.anchor.level,
            text: heading.anchor.text,
            byte_start: heading.byte_start,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_split_points_skip_the_leading_heading_code_and_comments() {
        let body = "# Intro\n\nText.\n\n```\n# not a heading\n```\n\n%%\n## hidden\n%%\n\n## Trial 2\n\nMore.";
        let points = heading_split_points(body);
        assert_eq!(points.len(), 1, "{points:?}");
        assert_eq!(points[0].text, "Trial 2");
        assert_eq!(points[0].level, 2);
        assert!(body[points[0].byte_start..].starts_with("## Trial 2"));
    }

    #[test]
    fn heading_split_points_use_utf8_byte_offsets() {
        let body = "Café ☕ notes.\n\n# Zweite Hälfte\n\nText.";
        let points = heading_split_points(body);
        assert_eq!(points.len(), 1);
        assert!(body[points[0].byte_start..].starts_with("# Zweite"));
    }
}
