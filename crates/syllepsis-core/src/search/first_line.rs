//! A result's first body line as plain text, so the UI can label an untitled note by its
//! opening words instead of "(untitled)".

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use unicode_segmentation::UnicodeSegmentation;

use crate::markdown::dialect::{mask_clozes, strip_comments};

/// Longest `SearchHit::first_line` sent; a result row shows one line, so more is wasted payload.
pub const SEARCH_HIT_FIRST_LINE_MAX_CHARS: usize = 120;
/// What a `||cloze||` span shows as in a first line: the answer stays hidden.
const MASKED_CLOZE_TEXT: &str = "…";
/// A code fence opens with at least this many backticks or tildes (CommonMark).
const MIN_CODE_FENCE_RUN: usize = 3;

/// The first body line that has visible text once markdown syntax (heading markers, list
/// bullets, emphasis, link targets), `%%comments%%` and image alt text are removed, with every
/// `||cloze||` masked. Fence lines are skipped but fenced content counts, taken raw (code is not
/// markdown). Lines with no visible text (`---`, a bare image) are skipped. Capped at
/// [`SEARCH_HIT_FIRST_LINE_MAX_CHARS`] on a grapheme boundary. Empty when nothing is visible.
pub(crate) fn first_plain_text_line(body: &str) -> String {
    let visible_body = mask_clozes(&strip_comments(body), MASKED_CLOZE_TEXT);
    let mut open_fence: Option<CodeFence> = None;
    for line in visible_body.lines() {
        let trimmed = line.trim();
        let candidate = match open_fence {
            Some(fence) if fence.is_closed_by(trimmed) => {
                open_fence = None;
                continue;
            }
            Some(_) => trimmed.split_whitespace().collect::<Vec<_>>().join(" "),
            None => {
                if let Some(fence) = CodeFence::opened_by(trimmed) {
                    open_fence = Some(fence);
                    continue;
                }
                plain_text_of_markdown_line(trimmed)
            }
        };
        if !candidate.is_empty() {
            return capped_on_grapheme_boundary(&candidate);
        }
    }
    String::new()
}

/// An open fenced code block: its fence char and run length.
#[derive(Clone, Copy)]
struct CodeFence {
    fence_char: char,
    run_length: usize,
}

impl CodeFence {
    fn opened_by(trimmed_line: &str) -> Option<Self> {
        let fence_char = trimmed_line
            .chars()
            .next()
            .filter(|c| matches!(c, '`' | '~'))?;
        let run_length = trimmed_line
            .chars()
            .take_while(|&c| c == fence_char)
            .count();
        (run_length >= MIN_CODE_FENCE_RUN).then_some(CodeFence {
            fence_char,
            run_length,
        })
    }

    /// A closing fence: the same char, at least as long as the opener, nothing after it.
    fn is_closed_by(self, trimmed_line: &str) -> bool {
        let run_length = trimmed_line
            .chars()
            .take_while(|&c| c == self.fence_char)
            .count();
        run_length >= self.run_length && trimmed_line.chars().count() == run_length
    }
}

/// Parse one line on its own so block syntax (`# `, `- `, `1. `, `> `) is consumed by the
/// parser rather than by hand-written prefix rules. Image alt text is not a label, so skipped.
fn plain_text_of_markdown_line(line: &str) -> String {
    let mut visible_text = String::new();
    let mut image_nesting = 0usize;
    for event in Parser::new_ext(line, Options::empty()) {
        match event {
            Event::Start(Tag::Image { .. }) => image_nesting += 1,
            Event::End(TagEnd::Image) => image_nesting = image_nesting.saturating_sub(1),
            Event::Text(text) | Event::Code(text) if image_nesting == 0 => {
                visible_text.push_str(&text)
            }
            _ => {}
        }
    }
    visible_text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// At most [`SEARCH_HIT_FIRST_LINE_MAX_CHARS`] chars, never splitting a grapheme (an emoji with
/// modifiers stays whole or is dropped whole), without trailing whitespace.
fn capped_on_grapheme_boundary(line: &str) -> String {
    let mut capped = String::new();
    let mut char_count = 0;
    for grapheme in line.graphemes(true) {
        let grapheme_chars = grapheme.chars().count();
        if char_count + grapheme_chars > SEARCH_HIT_FIRST_LINE_MAX_CHARS {
            break;
        }
        capped.push_str(grapheme);
        char_count += grapheme_chars;
    }
    capped.trim_end().to_string()
}

#[cfg(test)]
#[path = "first_line_tests.rs"]
mod tests;
