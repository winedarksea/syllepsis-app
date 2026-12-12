//! A result's first body line as plain text, so the UI can label an untitled note by its
//! opening words instead of "(untitled)".

use pulldown_cmark::{Event, Options, Parser};

use crate::markdown::dialect::strip_comments;

/// Longest `SearchHit::first_line` sent; a result row shows one line, so more is wasted payload.
pub const SEARCH_HIT_FIRST_LINE_MAX_CHARS: usize = 120;

/// The first body line that has visible text once markdown syntax (heading markers, list
/// bullets, emphasis, link targets) and `%%comments%%` are removed, capped at
/// [`SEARCH_HIT_FIRST_LINE_MAX_CHARS`]. Lines that render to nothing (`---`, a bare image, a
/// code fence opener) are skipped. Empty when no line has visible text.
pub(crate) fn first_plain_text_line(body: &str) -> String {
    let without_comments = strip_comments(body);
    without_comments
        .lines()
        .map(plain_text_of_markdown_line)
        .find(|line| !line.is_empty())
        .map(|line| line.chars().take(SEARCH_HIT_FIRST_LINE_MAX_CHARS).collect())
        .unwrap_or_default()
}

/// Parse one line on its own so block syntax (`# `, `- `, `1. `, `> `) is consumed by the
/// parser rather than by hand-written prefix rules.
fn plain_text_of_markdown_line(line: &str) -> String {
    let mut visible_text = String::new();
    for event in Parser::new_ext(line.trim(), Options::empty()) {
        if let Event::Text(text) | Event::Code(text) = event {
            visible_text.push_str(&text);
        }
    }
    visible_text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_line_skips_blank_lines_and_strips_heading_marker() {
        assert_eq!(
            first_plain_text_line("\n\n# Hello world\nmore"),
            "Hello world"
        );
    }

    #[test]
    fn first_line_strips_bullets_and_emphasis() {
        assert_eq!(
            first_plain_text_line("- a **bold** and _soft_ [link](http://x)"),
            "a bold and soft link"
        );
        assert_eq!(first_plain_text_line("1. numbered item"), "numbered item");
    }

    #[test]
    fn first_line_ignores_comments_and_syntax_only_lines() {
        assert_eq!(
            first_plain_text_line("%%private note%%\n---\nVisible text"),
            "Visible text"
        );
        assert_eq!(first_plain_text_line("%%only a comment%%"), "");
    }

    #[test]
    fn first_line_is_capped_by_the_named_limit() {
        let long_line = "word ".repeat(100);
        assert_eq!(
            first_plain_text_line(&long_line).chars().count(),
            SEARCH_HIT_FIRST_LINE_MAX_CHARS
        );
    }
}
