//! A markdown body as the reader sees it: one [`RenderedTextBlock`] per paragraph, heading, list
//! item, table cell or code block, holding the block's visible text.
//!
//! Search passages quote text for Find to locate, and Read-mode Find searches the note's raw
//! markdown. So a quote must come from text that is both shown by the renderer and present
//! verbatim in the source: each block records its [`text_runs`](RenderedTextBlock::text_runs),
//! stretches of text that are copied unchanged from one contiguous piece of the markdown. Inline
//! markup, line breaks, backslash escapes, entities and removed `%%comments%%` all end a run.
//!
//! Each block also records [`shown_source`](RenderedTextBlock::shown_source), the source span
//! from its first shown character to the end of its last, which
//! [`VisibleMarkdown::note_offset`] maps back into the note (comments included): a search
//! passage's `passage_range`.

use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

use crate::markdown::dialect::comment_byte_ranges;

/// Markdown with its `%%comments%%` removed (as the renderer does), remembering where each one
/// was cut out: text on either side of a cut was not adjacent in the note.
pub(crate) struct VisibleMarkdown {
    pub(crate) text: String,
    /// Ascending byte offsets in [`text`](Self::text) where a comment was removed.
    comment_cuts: Vec<usize>,
    /// For each cut, the bytes removed at it and at every earlier cut: what to add back to map an
    /// offset past that cut into the original markdown.
    removed_bytes_through_cut: Vec<usize>,
}

/// Which side of a removed comment an offset sitting exactly at its cut maps to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommentCutSide {
    /// Before the comment: where shown text ending at the cut ends.
    Before,
    /// After the comment: where shown text starting at the cut starts.
    After,
}

impl VisibleMarkdown {
    pub(crate) fn of(markdown: &str) -> Self {
        let mut text = String::with_capacity(markdown.len());
        let mut comment_cuts = Vec::new();
        let mut removed_bytes_through_cut = Vec::new();
        let mut removed_so_far = 0;
        let mut kept_from = 0;
        for removed in comment_byte_ranges(markdown) {
            text.push_str(&markdown[kept_from..removed.start]);
            comment_cuts.push(text.len());
            removed_so_far += removed.len();
            removed_bytes_through_cut.push(removed_so_far);
            kept_from = removed.end;
        }
        text.push_str(&markdown[kept_from..]);
        Self {
            text,
            comment_cuts,
            removed_bytes_through_cut,
        }
    }

    /// The offset in the original markdown (comments included) of `offset` in
    /// [`text`](Self::text). Several comments can be cut at one offset; `side` picks before the
    /// first or after the last of them.
    pub(crate) fn note_offset(&self, offset: usize, side: CommentCutSide) -> usize {
        let cuts_counted = match side {
            CommentCutSide::Before => self.comment_cuts.partition_point(|&cut| cut < offset),
            CommentCutSide::After => self.comment_cuts.partition_point(|&cut| cut <= offset),
        };
        let removed_before = cuts_counted.checked_sub(1).map_or(0, |last_counted| {
            self.removed_bytes_through_cut[last_counted]
        });
        offset + removed_before
    }

    fn is_cut_at(&self, offset: usize) -> bool {
        self.comment_cuts.binary_search(&offset).is_ok()
    }

    /// Cuts strictly inside `range`, ascending.
    fn cuts_inside(&self, range: &Range<usize>) -> &[usize] {
        let first = self.comment_cuts.partition_point(|&cut| cut <= range.start);
        let past_last = self.comment_cuts.partition_point(|&cut| cut < range.end);
        &self.comment_cuts[first..past_last.max(first)]
    }
}

/// The visible text of one leaf block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RenderedTextBlock {
    /// Byte offset of the block's markdown in the parsed (comment-free) text.
    pub(crate) byte_start: usize,
    pub(crate) is_heading: bool,
    /// The block's text with inline markup removed; line breaks become one space.
    pub(crate) text: String,
    /// Byte ranges of [`text`](Self::text) that are shown verbatim and also occur verbatim,
    /// contiguously, in the markdown source.
    pub(crate) text_runs: Vec<Range<usize>>,
    /// Source span (in the parsed, comment-free text) from the start of the block's first shown
    /// text to the end of its last: block markers (`## `, `- `, a fence line) lie before it and
    /// closing markup (`**`, `](url)`) may lie after it.
    pub(crate) shown_source: Range<usize>,
}

/// A block whose events are still arriving.
struct OpenBlock {
    block: RenderedTextBlock,
    /// Start of the run being extended, and the source offset its last text ended at.
    open_run: Option<(usize, usize)>,
    /// Source span of the shown text so far; `None` until the first text arrives.
    shown_source: Option<Range<usize>>,
}

impl OpenBlock {
    fn new(byte_start: usize, is_heading: bool) -> Self {
        OpenBlock {
            block: RenderedTextBlock {
                byte_start,
                is_heading,
                text: String::new(),
                text_runs: Vec::new(),
                shown_source: byte_start..byte_start,
            },
            open_run: None,
            shown_source: None,
        }
    }

    /// Records that the text of `source` is shown (verbatim or not).
    fn note_shown_source(&mut self, source: &Range<usize>) {
        let shown = self.shown_source.get_or_insert(source.clone());
        shown.end = shown.end.max(source.end);
    }

    /// `None` when the block shows no text.
    fn finish(mut self) -> Option<RenderedTextBlock> {
        self.close_run();
        if self.block.text.trim().is_empty() {
            return None;
        }
        self.block.shown_source = self.shown_source?;
        Some(self.block)
    }

    fn close_run(&mut self) {
        if let Some((start, _)) = self.open_run.take() {
            if start < self.block.text.len() {
                self.block.text_runs.push(start..self.block.text.len());
            }
        }
    }

    /// Text shown but not copied verbatim from the source (an escape, an entity): readable in
    /// the block, never part of a quote.
    fn push_unquotable_text(&mut self, text: &str) {
        self.close_run();
        self.block.text.push_str(text);
    }

    /// Text equal to `visible.text[source]`: extends the open run when it continues the same
    /// stretch of source, and is split wherever a comment was cut out of it.
    fn push_verbatim_text(&mut self, visible: &VisibleMarkdown, source: &Range<usize>) {
        let continues_run =
            matches!(self.open_run, Some((_, run_source_end)) if run_source_end == source.start);
        if !continues_run || visible.is_cut_at(source.start) {
            self.close_run();
        }
        let mut piece_start = source.start;
        for &cut in visible.cuts_inside(source) {
            self.extend_run(&visible.text[piece_start..cut], cut);
            self.close_run();
            piece_start = cut;
        }
        self.extend_run(&visible.text[piece_start..source.end], source.end);
    }

    fn extend_run(&mut self, piece: &str, source_end: usize) {
        let run_start = self
            .open_run
            .map_or(self.block.text.len(), |(start, _)| start);
        self.block.text.push_str(piece);
        self.open_run = Some((run_start, source_end));
    }
}

/// The leaf blocks of `visible` that show text, in document order. Tables, strikethrough and task
/// list markers are parsed as the reader renders them (a `[ ]` marker is a checkbox, not text).
/// Image alt text is not shown, so not included.
pub(crate) fn rendered_text_blocks(visible: &VisibleMarkdown) -> Vec<RenderedTextBlock> {
    let markdown = visible.text.as_str();
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    let mut finished = Vec::new();
    // A stack because a loose list item holds paragraphs and a tight one holds text directly:
    // text always belongs to the innermost open block.
    let mut open_blocks: Vec<OpenBlock> = Vec::new();
    let mut image_nesting = 0usize;

    for (event, range) in Parser::new_ext(markdown, options).into_offset_iter() {
        match event {
            Event::Start(tag) if is_text_block(&tag) => {
                if let Some(parent) = open_blocks.last_mut() {
                    parent.close_run();
                }
                open_blocks.push(OpenBlock::new(
                    range.start,
                    matches!(tag, Tag::Heading { .. }),
                ));
            }
            Event::End(tag_end) if is_text_block_end(&tag_end) => {
                if let Some(block) = open_blocks.pop().and_then(OpenBlock::finish) {
                    finished.push(block);
                }
            }
            Event::Text(_) | Event::Code(_) if image_nesting > 0 => {}
            Event::Text(text) => {
                if let Some(open) = open_blocks.last_mut() {
                    open.note_shown_source(&with_escaping_backslash(markdown, &range));
                    if markdown.get(range.clone()) == Some(&*text) {
                        open.push_verbatim_text(visible, &range);
                    } else {
                        open.push_unquotable_text(&text);
                    }
                }
            }
            Event::Code(code) => {
                if let Some(open) = open_blocks.last_mut() {
                    open.note_shown_source(&code_span_content(markdown, &range, &code));
                    open.close_run();
                    let start = open.block.text.len();
                    open.block.text.push_str(&code);
                    // A code span is its own run (the backticks sit between it and its
                    // neighbours in the source), unless its content was normalised.
                    let is_verbatim = markdown
                        .get(range.clone())
                        .is_some_and(|source| source.contains(&*code));
                    if is_verbatim && visible.cuts_inside(&range).is_empty() {
                        open.block.text_runs.push(start..open.block.text.len());
                    }
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some(open) = open_blocks.last_mut() {
                    open.push_unquotable_text(" ");
                }
            }
            other => {
                match other {
                    Event::Start(Tag::Image { .. }) => image_nesting += 1,
                    Event::End(TagEnd::Image) => image_nesting = image_nesting.saturating_sub(1),
                    _ => {}
                }
                // Any other event (emphasis, link, image, inline HTML) is a markup boundary.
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

/// The parser reports a backslash escape (`\*`) as text at the escaped character only; the
/// backslash belongs to what shows it, so a span starting there must not split the pair.
fn with_escaping_backslash(markdown: &str, text_source: &Range<usize>) -> Range<usize> {
    let escapes = text_source.start > 0
        && markdown.as_bytes()[text_source.start - 1] == b'\\'
        && markdown[text_source.clone()]
            .chars()
            .next()
            .is_some_and(|first| first.is_ascii_punctuation());
    if escapes {
        text_source.start - 1..text_source.end
    } else {
        text_source.clone()
    }
}

/// The source of a code span's shown text, without its backtick fences (pulldown's range
/// includes them), so a passage starting or ending on code starts or ends on a shown character.
fn code_span_content(markdown: &str, span_source: &Range<usize>, code: &str) -> Range<usize> {
    let source = &markdown[span_source.clone()];
    let fence_length = source.len() - source.trim_start_matches('`').len();
    let inner_start = span_source.start + fence_length;
    let inner = inner_start
        ..span_source
            .end
            .saturating_sub(fence_length)
            .max(inner_start);
    // Exact where the content is verbatim; a normalised one (a line break, a padding space) keeps
    // the whole inside of the fences.
    match markdown[inner.clone()].find(code) {
        Some(offset) if !code.is_empty() => inner.start + offset..inner.start + offset + code.len(),
        _ => inner,
    }
}

fn is_text_block(tag: &Tag) -> bool {
    matches!(
        tag,
        Tag::Paragraph | Tag::Heading { .. } | Tag::Item | Tag::TableCell | Tag::CodeBlock(_)
    )
}

fn is_text_block_end(tag_end: &TagEnd) -> bool {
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

    fn blocks_of(markdown: &str) -> Vec<RenderedTextBlock> {
        rendered_text_blocks(&VisibleMarkdown::of(markdown))
    }

    fn run_texts(block: &RenderedTextBlock) -> Vec<&str> {
        block
            .text_runs
            .iter()
            .map(|run| &block.text[run.clone()])
            .collect()
    }

    #[test]
    fn inline_markup_is_removed_and_splits_runs() {
        let blocks = blocks_of("See *this* [link](https://x.y) now.");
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
        let texts: Vec<String> = blocks_of(markdown)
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
        let blocks = blocks_of("alpha beta\ngamma delta");
        assert_eq!(run_texts(&blocks[0]), vec!["alpha beta", "gamma delta"]);
    }

    #[test]
    fn block_starts_are_offsets_into_the_markdown() {
        let markdown = "Intro.\n\n## Results\n\nBody.";
        let blocks = blocks_of(markdown);
        assert!(markdown[blocks[1].byte_start..].starts_with("## Results"));
        assert!(markdown[blocks[2].byte_start..].starts_with("Body."));
    }

    #[test]
    fn image_alt_text_is_not_visible_text() {
        let blocks = blocks_of("![wiring diagram](w.png)\n\nSee ![alt words](x.png) here.");
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].text, "See  here.");
    }

    #[test]
    fn a_removed_comment_splits_a_run_because_the_sides_were_not_adjacent() {
        let visible = VisibleMarkdown::of("The pump %%check later%% failed at noon.");
        assert_eq!(visible.text, "The pump  failed at noon.");
        let blocks = rendered_text_blocks(&visible);
        assert_eq!(run_texts(&blocks[0]), vec!["The pump ", " failed at noon."]);
    }

    #[test]
    fn note_offsets_add_back_removed_comments_on_the_chosen_side_of_a_cut() {
        let markdown = "%%a%%The pump %%bb%%%%c%% failed.";
        let visible = VisibleMarkdown::of(markdown);
        assert_eq!(visible.text, "The pump  failed.");
        assert_eq!(visible.note_offset(0, CommentCutSide::Before), 0);
        assert_eq!(visible.note_offset(0, CommentCutSide::After), 5);
        let cut = "The pump ".len();
        assert_eq!(
            &markdown[..visible.note_offset(cut, CommentCutSide::Before)],
            "%%a%%The pump "
        );
        assert_eq!(
            &markdown[visible.note_offset(cut, CommentCutSide::After)..],
            " failed."
        );
        assert_eq!(
            visible.note_offset(visible.text.len(), CommentCutSide::Before),
            markdown.len()
        );
    }

    #[test]
    fn shown_source_spans_the_first_to_the_last_shown_text() {
        let markdown = "## Title ##\n\n- [ ] task *done* `x`\n";
        let blocks = blocks_of(markdown);
        let shown: Vec<&str> = blocks
            .iter()
            .map(|block| &markdown[block.shown_source.clone()])
            .collect();
        assert_eq!(shown, vec!["Title", "task *done* `x"]);
        assert_eq!(blocks[1].text, "task done x");
    }

    #[test]
    fn escapes_and_entities_are_shown_but_never_inside_a_run() {
        let markdown = r"Use a\*b and fish &amp; chips here.";
        let blocks = blocks_of(markdown);
        assert_eq!(blocks[0].text, "Use a*b and fish & chips here.");
        let runs = run_texts(&blocks[0]);
        assert!(!runs.is_empty());
        for run in runs {
            assert!(markdown.contains(run), "{run:?} is not in the source");
        }
    }
}
