//! A markdown body as the reader sees it: one [`RenderedTextBlock`] per paragraph, heading, list
//! item, table cell or code block, holding the block's visible text.
//!
//! Search passages quote text for Find to locate in the open note, and Find searches rendered
//! text, not markdown. So a quote must come from text the renderer shows unchanged: each block
//! records its [`text_runs`](RenderedTextBlock::text_runs), the stretches of plain text with no
//! inline markup (emphasis, link, code span) or line break inside them.

use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser, Tag};

/// The visible text of one leaf block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RenderedTextBlock {
    /// Byte offset of the block's markdown in the parsed text.
    pub(crate) byte_start: usize,
    pub(crate) is_heading: bool,
    /// The block's text with inline markup removed; line breaks become one space.
    pub(crate) text: String,
    /// Byte ranges of [`text`](Self::text) that the renderer shows verbatim and contiguously.
    pub(crate) text_runs: Vec<Range<usize>>,
}

/// A block whose events are still arriving.
struct OpenBlock {
    block: RenderedTextBlock,
    /// Start of the plain-text run being extended, if the previous event was text.
    open_run_start: Option<usize>,
}

impl OpenBlock {
    fn close_run(&mut self) {
        if let Some(start) = self.open_run_start.take() {
            if start < self.block.text.len() {
                self.block.text_runs.push(start..self.block.text.len());
            }
        }
    }
}

/// The leaf blocks of `markdown` that show text, in document order. Tables and strikethrough
/// are parsed as the reader renders them.
pub(crate) fn rendered_text_blocks(markdown: &str) -> Vec<RenderedTextBlock> {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    let mut finished = Vec::new();
    // A stack because a loose list item holds paragraphs and a tight one holds text directly:
    // text always belongs to the innermost open block.
    let mut open_blocks: Vec<OpenBlock> = Vec::new();

    for (event, range) in Parser::new_ext(markdown, options).into_offset_iter() {
        match event {
            Event::Start(tag) if is_text_block(&tag) => {
                if let Some(parent) = open_blocks.last_mut() {
                    parent.close_run();
                }
                open_blocks.push(OpenBlock {
                    block: RenderedTextBlock {
                        byte_start: range.start,
                        is_heading: matches!(tag, Tag::Heading { .. }),
                        text: String::new(),
                        text_runs: Vec::new(),
                    },
                    open_run_start: None,
                });
            }
            Event::End(tag_end) if is_text_block_end(&tag_end) => {
                if let Some(mut open) = open_blocks.pop() {
                    open.close_run();
                    if !open.block.text.trim().is_empty() {
                        finished.push(open.block);
                    }
                }
            }
            Event::Text(text) => {
                if let Some(open) = open_blocks.last_mut() {
                    if open.open_run_start.is_none() {
                        open.open_run_start = Some(open.block.text.len());
                    }
                    open.block.text.push_str(&text);
                }
            }
            Event::Code(code) => {
                if let Some(open) = open_blocks.last_mut() {
                    open.close_run();
                    let start = open.block.text.len();
                    open.block.text.push_str(&code);
                    open.block.text_runs.push(start..open.block.text.len());
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some(open) = open_blocks.last_mut() {
                    open.close_run();
                    open.block.text.push(' ');
                }
            }
            _ => {
                // Any other event (emphasis, link, inline HTML) is a markup boundary.
                if let Some(open) = open_blocks.last_mut() {
                    open.close_run();
                }
            }
        }
    }
    // Inner blocks finish before their parents; report them in reading order.
    finished.sort_by_key(|block| block.byte_start);
    finished
}

fn is_text_block(tag: &Tag) -> bool {
    matches!(
        tag,
        Tag::Paragraph | Tag::Heading { .. } | Tag::Item | Tag::TableCell | Tag::CodeBlock(_)
    )
}

fn is_text_block_end(tag_end: &pulldown_cmark::TagEnd) -> bool {
    use pulldown_cmark::TagEnd;
    matches!(
        tag_end,
        TagEnd::Paragraph
            | TagEnd::Heading(_)
            | TagEnd::Item
            | TagEnd::TableCell
            | TagEnd::CodeBlock
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_texts(block: &RenderedTextBlock) -> Vec<&str> {
        block
            .text_runs
            .iter()
            .map(|run| &block.text[run.clone()])
            .collect()
    }

    #[test]
    fn inline_markup_is_removed_and_splits_runs() {
        let blocks = rendered_text_blocks("See *this* [link](https://x.y) now.");
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].text, "See this link now.");
        assert_eq!(
            run_texts(&blocks[0]),
            vec!["See ", "this", " ", "link", " now."]
        );
    }

    #[test]
    fn each_leaf_block_is_its_own_block_in_reading_order() {
        let markdown = "# Trial 14\n\nFirst para\nwraps here.\n\n- one\n- two\n  - nested\n\n| a | b |\n|---|---|\n| c | d |\n";
        let texts: Vec<String> = rendered_text_blocks(markdown)
            .into_iter()
            .map(|block| block.text)
            .collect();
        assert_eq!(
            texts,
            vec![
                "Trial 14",
                "First para wraps here.",
                "one",
                "two",
                "nested",
                "a",
                "b",
                "c",
                "d"
            ]
        );
    }

    #[test]
    fn a_line_break_ends_a_run_so_quotes_never_span_lines() {
        let blocks = rendered_text_blocks("alpha beta\ngamma delta");
        assert_eq!(run_texts(&blocks[0]), vec!["alpha beta", "gamma delta"]);
    }

    #[test]
    fn block_starts_are_offsets_into_the_markdown() {
        let markdown = "Intro.\n\n## Results\n\nBody.";
        let blocks = rendered_text_blocks(markdown);
        assert!(markdown[blocks[1].byte_start..].starts_with("## Results"));
        assert!(markdown[blocks[2].byte_start..].starts_with("Body."));
    }
}
