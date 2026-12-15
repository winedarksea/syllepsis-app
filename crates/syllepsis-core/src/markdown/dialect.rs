//! The Syllepsis markdown dialect: the inline tokens layered on top of CommonMark.
//!
//! Phase 1 ships the **full token grammar** so the on-disk format is stable from the start,
//! even though some tokens are only acted on later (e.g. `loc:` picking in the spatial phase,
//! cloze study mode in the AI phase). This module is pure parsing — no rendering — exposing
//! the extraction the rest of the crate needs now: categories (`#tag`), references (`@ref`),
//! locations (`loc:`), cloze/spoiler spans (`||..||`), and comment stripping (`%%..%%`).

use std::sync::LazyLock;

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag};
use regex::Regex;

// Compiled once. A leading boundary (start-of-string or whitespace) avoids matching `#`/`@`
// inside words, URLs, or fragments like `a#b`.
static CATEGORY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|\s)#([A-Za-z0-9][\w-]*)").unwrap());
/// `@reference` tokens; note links reuse it for legacy `@<id>` mentions
/// ([`crate::note_links::outgoing`]).
pub(crate) static REFERENCE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|\s)@([A-Za-z0-9][\w-]*)").unwrap());
static LOCATION_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"loc:(\S+)").unwrap());
static COMMENT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)%%.*?%%").unwrap());
static CLOZE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\|\|(.+?)\|\|").unwrap());

/// A cloze deletion / spoiler span `||hidden||`, optionally with a group and a hint:
/// `||c1::hidden|hint||`. The group lets multiple spans reveal together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cloze {
    /// The hidden text.
    pub hidden: String,
    /// Optional hint shown in place of the blank.
    pub hint: Option<String>,
    /// Optional group id (`c1`) so co-grouped spans reveal as one.
    pub group: Option<String>,
}

/// Extract unique inline `#category` names, in first-seen order. Text inside fenced code blocks
/// and inline code spans is code, not prose (`#include`, `#!/bin/sh`), so it never yields a tag.
pub fn extract_categories(text: &str) -> Vec<String> {
    unique_captures(&CATEGORY_RE, &mask_code_regions(text))
}

/// Like [`extract_categories`] but also reads tags inside code. Only for recognising categories
/// that builds before code masking derived from code (`#include` in a fence), so a save can drop
/// them; never for deriving new categories.
pub fn extract_categories_including_code_regions(text: &str) -> Vec<String> {
    unique_captures(&CATEGORY_RE, text)
}

/// Stand-in for each non-whitespace char inside code. Non-whitespace on purpose: a tag right after
/// a code span (`` `x`#tag ``) must still fail the leading-boundary check, exactly as unmasked.
/// Not a tag character (`[\w-]`) either, so a tag right before a code span (`` #rust`cargo` ``)
/// ends at the span instead of absorbing the mask.
const CODE_MASK_CHAR: char = '\u{0}';

/// Replace every non-whitespace char inside fenced code blocks and inline code spans with
/// [`CODE_MASK_CHAR`], keeping whitespace (notably newlines) so the regex boundaries of the
/// surrounding prose are unchanged. Indented code blocks are left alone: casual indentation in
/// notes is common, and treating it as code would silently drop tags users meant.
pub(crate) fn mask_code_regions(text: &str) -> String {
    mask_code_where(text, |block| matches!(block, CodeBlockKind::Fenced(_)))
}

/// [`mask_code_regions`] with indented code blocks masked too, for checklists: the note shows such
/// a line as code, so ticking it would edit the sample. A nested list item is merely indented, not
/// code, and stays.
pub(crate) fn mask_code_regions_and_indented_code(text: &str) -> String {
    mask_code_where(text, |_| true)
}

/// Mask inline code and the code blocks `masks_block` picks.
fn mask_code_where(text: &str, masks_block: impl Fn(&CodeBlockKind) -> bool) -> String {
    let mut code_ranges: Vec<std::ops::Range<usize>> = Vec::new();
    for (event, range) in Parser::new_ext(text, Options::empty()).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(block)) if masks_block(&block) => code_ranges.push(range),
            Event::Code(_) => code_ranges.push(range),
            _ => {}
        }
    }
    if code_ranges.is_empty() {
        return text.to_string();
    }
    let mut masked = String::with_capacity(text.len());
    let mut ranges = code_ranges.iter().peekable();
    for (offset, ch) in text.char_indices() {
        while ranges.peek().is_some_and(|range| range.end <= offset) {
            ranges.next();
        }
        let in_code = ranges.peek().is_some_and(|range| range.contains(&offset));
        masked.push(if in_code && !ch.is_whitespace() {
            CODE_MASK_CHAR
        } else {
            ch
        });
    }
    masked
}

/// Extract unique inline `@reference` ids, in first-seen order.
pub fn extract_references(text: &str) -> Vec<String> {
    unique_captures(&REFERENCE_RE, text)
}

/// Extract raw `loc:` location tokens (the value after `loc:`), in first-seen order.
/// Resolution into worlds/coordinates happens in the spatial phase.
pub fn extract_locations(text: &str) -> Vec<String> {
    unique_captures(&LOCATION_RE, text)
}

/// Parse all cloze/spoiler spans in document order.
pub fn parse_clozes(text: &str) -> Vec<Cloze> {
    CLOZE_RE
        .captures_iter(text)
        .map(|c| parse_cloze_inner(&c[1]))
        .collect()
}

/// What a `||cloze||` span shows as in plain-text previews (first lines, result snippets).
pub const MASKED_CLOZE_PREVIEW_TEXT: &str = "…";

/// Replace every `||cloze||` span (delimiters included) with `replacement`, so a preview never
/// reveals the hidden answer.
pub fn mask_clozes(text: &str, replacement: &str) -> String {
    CLOZE_RE
        .replace_all(text, regex::NoExpand(replacement))
        .into_owned()
}

/// Remove `%%comment%%` spans (including multi-line) from rendered output.
pub fn strip_comments(text: &str) -> String {
    COMMENT_RE.replace_all(text, "").into_owned()
}

/// The `%%comment%%` spans (delimiters included, multi-line allowed) in first-seen order.
pub fn comment_spans(text: &str) -> Vec<&str> {
    COMMENT_RE
        .find_iter(text)
        .map(|span| span.as_str())
        .collect()
}

/// The whole `||cloze||` spans (delimiters, group and hint included), in document order.
pub fn cloze_spans(text: &str) -> Vec<&str> {
    CLOZE_RE.find_iter(text).map(|span| span.as_str()).collect()
}

/// The source text of each fenced code block (fences included) and inline code span (backticks
/// included), in document order: the regions [`mask_code_regions`] treats as code.
pub fn code_region_texts(text: &str) -> Vec<&str> {
    Parser::new_ext(text, Options::empty())
        .into_offset_iter()
        .filter(|(event, _)| {
            matches!(
                event,
                Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(_))) | Event::Code(_)
            )
        })
        // A block's range ends after its closing fence's newline; a reply ending at the fence is
        // the same code.
        .map(|(_, range)| text[range].trim_end())
        .collect()
}

/// Byte ranges of the `%%comment%%` spans (delimiters included), in order and disjoint. Lets a
/// caller drop comments while still mapping what remains back to positions in `text`.
pub fn comment_byte_ranges(text: &str) -> Vec<std::ops::Range<usize>> {
    COMMENT_RE
        .find_iter(text)
        .map(|span| span.range())
        .collect()
}

/// `text` with every `%%comment%%` span turned into spaces, byte for byte and keeping line breaks:
/// what [`strip_comments`] leaves, at unchanged positions.
pub(crate) fn blank_comments(text: &str) -> String {
    let mut blanked = String::with_capacity(text.len());
    let mut copied_up_to = 0;
    for comment in comment_byte_ranges(text) {
        blanked.push_str(&text[copied_up_to..comment.start]);
        for character in text[comment.clone()].chars() {
            match character {
                '\n' | '\r' => blanked.push(character),
                _ => blanked.extend(std::iter::repeat_n(' ', character.len_utf8())),
            }
        }
        copied_up_to = comment.end;
    }
    blanked.push_str(&text[copied_up_to..]);
    blanked
}

/// Parse the inside of a `||..||` span into its group / hidden / hint parts.
fn parse_cloze_inner(inner: &str) -> Cloze {
    // Optional `group::` prefix.
    let (group, remainder) = match inner.split_once("::") {
        Some((g, rest)) if is_group_id(g) => (Some(g.to_string()), rest),
        _ => (None, inner),
    };
    // Optional `|hint` suffix.
    let (hidden, hint) = match remainder.split_once('|') {
        Some((h, hint)) => (h.to_string(), Some(hint.to_string())),
        None => (remainder.to_string(), None),
    };
    Cloze {
        hidden,
        hint,
        group,
    }
}

/// A group id is a short alphanumeric/underscore token (e.g. `c1`); anything else means the
/// `::` was part of the hidden content, not a group prefix.
fn is_group_id(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Collect capture group 1 across all matches, de-duplicated, preserving first-seen order.
fn unique_captures(re: &Regex, text: &str) -> Vec<String> {
    let mut seen = Vec::new();
    for cap in re.captures_iter(text) {
        let value = cap[1].to_string();
        if !seen.contains(&value) {
            seen.push(value);
        }
    }
    seen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloze_spans_and_code_region_texts_are_returned_verbatim() {
        let text = "See ||c1::Paris|city|| and `ls -a`.\n\n```sh\necho hi\n```\n";
        assert_eq!(cloze_spans(text), vec!["||c1::Paris|city||"]);
        assert_eq!(
            code_region_texts(text),
            vec!["`ls -a`", "```sh\necho hi\n```"]
        );
    }

    #[test]
    fn extracts_categories_not_headings_or_fragments() {
        let text = "Wire the #kitchen and #main-panel. See ref note-x#section (not a tag).";
        assert_eq!(extract_categories(text), vec!["kitchen", "main-panel"]);
    }

    #[test]
    fn code_fences_and_inline_code_never_yield_categories() {
        let backtick_fence = "#real\n\n```c\n#include <stdio.h>\n```\n";
        assert_eq!(extract_categories(backtick_fence), vec!["real"]);
        let tilde_fence = "~~~\n#define X 1\n~~~\nafter #tilde-ok";
        assert_eq!(extract_categories(tilde_fence), vec!["tilde-ok"]);
        let inline = "Use `#include` or ` #pragma` but tag #inline-ok.";
        assert_eq!(extract_categories(inline), vec!["inline-ok"]);
        // A tag on the line right after a closing fence still counts (newlines are preserved).
        assert_eq!(
            extract_categories("```\ncode\n```\n#next-line"),
            vec!["next-line"]
        );
        // A tag glued to a code span still fails the boundary check, as before masking.
        assert!(extract_categories("`x`#glued").is_empty());
        // An unterminated fence runs to the end of the document (CommonMark), so it masks too.
        assert!(extract_categories("```\n#include").is_empty());
    }

    #[test]
    fn a_tag_directly_followed_by_a_code_span_ends_at_the_span() {
        assert_eq!(extract_categories("Use #rust`cargo`"), vec!["rust"]);
        assert_eq!(extract_categories("Use #rust`cargo build`"), vec!["rust"]);
    }

    #[test]
    fn including_code_regions_also_returns_tags_inside_code() {
        let body = "#real\n\n```c\n#include <stdio.h>\n```\n";
        assert_eq!(
            extract_categories_including_code_regions(body),
            vec!["real", "include"]
        );
    }

    #[test]
    fn extracts_references_and_locations() {
        assert_eq!(
            extract_references("As @montaigne argued, per @aristotle."),
            vec!["montaigne", "aristotle"]
        );
        assert_eq!(
            extract_locations("Meet at loc:47.6062,-122.3321 then loc:firstfloor/0.42,0.31"),
            vec!["47.6062,-122.3321", "firstfloor/0.42,0.31"]
        );
    }

    #[test]
    fn parses_cloze_variants() {
        assert_eq!(
            parse_clozes("The capital is ||Paris||."),
            vec![Cloze {
                hidden: "Paris".into(),
                hint: None,
                group: None
            }]
        );
        assert_eq!(
            parse_clozes("||c1::mitochondria|the powerhouse||"),
            vec![Cloze {
                hidden: "mitochondria".into(),
                hint: Some("the powerhouse".into()),
                group: Some("c1".into())
            }]
        );
        // A bare `||hidden|hint||` with no group.
        assert_eq!(
            parse_clozes("||answer|a hint||")[0],
            Cloze {
                hidden: "answer".into(),
                hint: Some("a hint".into()),
                group: None
            }
        );
    }

    #[test]
    fn strips_inline_and_multiline_comments() {
        assert_eq!(strip_comments("keep %%drop this%% keep"), "keep  keep");
        assert_eq!(strip_comments("a %%multi\nline%% b"), "a  b");
    }
}
