//! The passages attached to a search hit: where inside the note the query matched.
//!
//! A hit names a note; a long note still leaves the reader to find the place. Each passage gives
//! the nearest heading, a display excerpt and a `quote` that occurs verbatim in the note's
//! markdown, which Read-mode Find searches (see [`passage_quotes`](super::passage_quotes)). Kinds, never mixed for one hit:
//! - **literal**: paragraphs whose visible text contains query words, ranked by how many distinct
//!   words they hold, then how many occurrences, then reading order;
//! - **meaning**: when no paragraph holds a query word, the single stored passage vector closest
//!   to the query, and only while the note's passage set is fresh (cut from the current body).
//!   A stale set would point at text that may no longer exist, so then there is none.
//!
//! Each passage also carries `passage_range`, its shown text's byte range in the body: the
//! literal block's, or the meaning passage's blocks' from first to last.
//!
//! Called only for the hits a search returns (after `result_limit`), never for candidates, and it
//! never feeds back into ranking.

use std::ops::Range;

use crate::embeddings::passage_vectors::PassageVectors;
use crate::embeddings::Embedding;
use crate::markdown::{heading_spans, visible_heading_spans, HeadingSpan, SectionAnchor};
use crate::search::overlap::PassageRange;
use crate::search::passage_quotes::{literal_quote, meaning_quote};
use crate::search::rendered_text_blocks::{
    rendered_text_blocks, CommentCutSide, RenderedTextBlock, VisibleMarkdown,
};
use crate::search::results::{passage_fingerprint, PassageMatchKind, SearchHitPassage};
use crate::search::snippet::excerpt_around_char;
use crate::search::stopwords::without_search_stopwords;
use crate::text::tokenize;

/// A meaning match is one stored passage: the closest, not a ranked list of weak neighbours.
const MEANING_PASSAGES_PER_HIT: usize = 1;

/// The passages of one hit's note, best first, at most `max_passages`.
pub(crate) fn hit_passages(
    body: &str,
    query: &str,
    fresh_passage_vectors: Option<&PassageVectors>,
    query_embedding: Option<&Embedding>,
    max_passages: usize,
) -> Vec<SearchHitPassage> {
    if max_passages == 0 {
        return Vec::new();
    }
    let mut content_terms = without_search_stopwords(tokenize(query));
    content_terms.sort();
    content_terms.dedup();
    let literal = literal_passages(body, &content_terms, max_passages);
    if !literal.is_empty() {
        return literal;
    }
    match (fresh_passage_vectors, query_embedding) {
        (Some(passage_vectors), Some(query_embedding)) => {
            meaning_passage(body, passage_vectors, query_embedding)
                .into_iter()
                .take(MEANING_PASSAGES_PER_HIT.min(max_passages))
                .collect()
        }
        _ => Vec::new(),
    }
}

/// One query word found in a block's text: a byte range of the block text.
struct TermOccurrence {
    range: Range<usize>,
    term_index: usize,
}

fn literal_passages(
    body: &str,
    content_terms: &[String],
    max_passages: usize,
) -> Vec<SearchHitPassage> {
    if content_terms.is_empty() {
        return Vec::new();
    }
    // The gate, the terms and the block text all fold case by the same rule, so a word that
    // passes the gate is always found again in its block.
    let folded_terms: Vec<String> = content_terms
        .iter()
        .map(|term| fold_case_for_matching(term))
        .collect();
    let visible = VisibleMarkdown::of(body);
    // Most hits of a long result list match by meaning or title only: skip the markdown parse
    // when no query word occurs anywhere in the body.
    let folded_body = fold_case_for_matching(&visible.text);
    if !folded_terms
        .iter()
        .any(|term| folded_body.contains(term.as_str()))
    {
        return Vec::new();
    }
    let mut matching_blocks: Vec<((usize, usize), RenderedTextBlock, Vec<TermOccurrence>)> =
        rendered_text_blocks(&visible)
            .into_iter()
            .filter_map(|block| {
                let occurrences = term_occurrences(&block.text, &folded_terms);
                if occurrences.is_empty() {
                    return None;
                }
                let mut distinct_terms: Vec<usize> =
                    occurrences.iter().map(|found| found.term_index).collect();
                distinct_terms.sort_unstable();
                distinct_terms.dedup();
                Some((
                    (distinct_terms.len(), occurrences.len()),
                    block,
                    occurrences,
                ))
            })
            .collect();
    // Stable: equal scores keep reading order.
    matching_blocks.sort_by(|(left_score, ..), (right_score, ..)| right_score.cmp(left_score));
    let headings = heading_spans(&visible.text);
    matching_blocks
        .into_iter()
        .filter_map(|(_, block, occurrences)| {
            literal_passage(
                body,
                &visible,
                &block,
                &occurrences,
                content_terms,
                &headings,
            )
        })
        .take(max_passages)
        .collect()
}

/// `None` when nothing in the block can be quoted so that Find locates it.
fn literal_passage(
    body: &str,
    visible: &VisibleMarkdown,
    block: &RenderedTextBlock,
    occurrences: &[TermOccurrence],
    content_terms: &[String],
    headings: &[HeadingSpan],
) -> Option<SearchHitPassage> {
    let occurrence_ranges: Vec<Range<usize>> = occurrences
        .iter()
        .map(|found| found.range.clone())
        .collect();
    let (chosen_index, quote) = literal_quote(block, &occurrence_ranges, body)?;
    let center_char = block.text[..occurrence_ranges[chosen_index].start]
        .chars()
        .count();
    let heading = nearest_heading(headings, block.byte_start);
    let passage_range = passage_range_in_body(body, std::slice::from_ref(block), visible, 0);
    Some(SearchHitPassage {
        heading: heading.map(|anchor| anchor.text.clone()),
        heading_slug: heading.map(|anchor| anchor.slug.clone()),
        excerpt: excerpt_around_char(&block.text, center_char, content_terms),
        quote,
        match_kind: PassageMatchKind::Literal,
        passage_fingerprint: fingerprint_of_range(body, passage_range),
        passage_range,
    })
}

fn meaning_passage(
    body: &str,
    passage_vectors: &PassageVectors,
    query_embedding: &Embedding,
) -> Option<SearchHitPassage> {
    if passage_vectors.dimensions() != query_embedding.len() {
        return None;
    }
    let (_, best) = passage_vectors
        .iter()
        .map(|passage| (passage.vector.dot_embedding(query_embedding), passage))
        .filter(|(similarity, _)| similarity.is_finite() && *similarity > 0.0)
        .max_by(|(left, _), (right, _)| left.total_cmp(right))?;
    let byte_start = best.byte_start as usize;
    // Fresh passages were cut from this body, but a range that is not a char boundary here must
    // yield nothing rather than a panic or a quote of the wrong text.
    let passage_markdown = body.get(byte_start..best.byte_end as usize)?;
    let passage_visible = VisibleMarkdown::of(passage_markdown);
    let mut blocks = rendered_text_blocks(&passage_visible);
    // A passage usually opens with its section heading, which `heading` already names: quote
    // and excerpt the text under it, unless the passage is nothing but headings.
    if blocks.iter().any(|block| !block.is_heading) {
        blocks.retain(|block| !block.is_heading);
    }
    let quote = meaning_quote(&blocks, body)?;
    let joined_text = blocks
        .iter()
        .map(|block| block.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let visible_headings = visible_heading_spans(body);
    let heading = nearest_heading(&visible_headings, byte_start);
    let passage_range = passage_range_in_body(body, &blocks, &passage_visible, byte_start);
    Some(SearchHitPassage {
        heading: heading.map(|anchor| anchor.text.clone()),
        heading_slug: heading.map(|anchor| anchor.slug.clone()),
        excerpt: excerpt_around_char(&joined_text, 0, &[]),
        quote,
        match_kind: PassageMatchKind::Meaning,
        passage_fingerprint: fingerprint_of_range(body, passage_range),
        passage_range,
    })
}

/// The body byte range from the first shown character of `blocks` to the end of their last.
/// `blocks` were parsed from `visible`, whose markdown starts at `markdown_start` in `body`.
/// `None` when that is not a char-boundary range of `body` (never expected: parser offsets sit on
/// boundaries) or does not fit in u32.
fn passage_range_in_body(
    body: &str,
    blocks: &[RenderedTextBlock],
    visible: &VisibleMarkdown,
    markdown_start: usize,
) -> Option<PassageRange> {
    // Nested blocks (a list item and its sub-items) overlap, so take the extremes, not the ends
    // of the first and last block.
    let shown_start = blocks.iter().map(|block| block.shown_source.start).min()?;
    let shown_end = blocks.iter().map(|block| block.shown_source.end).max()?;
    // A comment cut at either edge lies outside the passage: it is not shown.
    let mut byte_start = markdown_start + visible.note_offset(shown_start, CommentCutSide::After);
    let mut byte_end = markdown_start + visible.note_offset(shown_end, CommentCutSide::Before);
    let shown = body.get(byte_start..byte_end)?;
    // Edge whitespace is not seen, and a code block's text ends with the newline before its
    // closing fence: a client marking the range at its ends must not land on a fence line.
    byte_start += shown.len() - shown.trim_start().len();
    byte_end -= shown.len() - shown.trim_end().len();
    if byte_start >= byte_end {
        return None;
    }
    Some(PassageRange {
        byte_start: u32::try_from(byte_start).ok()?,
        byte_end: u32::try_from(byte_end).ok()?,
    })
}

fn fingerprint_of_range(body: &str, range: Option<PassageRange>) -> Option<u32> {
    let range = range?;
    body.get(range.byte_start as usize..range.byte_end as usize)
        .map(passage_fingerprint)
}

/// The last heading starting at or before `byte_offset`.
fn nearest_heading(headings: &[HeadingSpan], byte_offset: usize) -> Option<&SectionAnchor> {
    let preceding = headings.partition_point(|heading| heading.byte_start <= byte_offset);
    preceding
        .checked_sub(1)
        .map(|index| &headings[index].anchor)
}

/// Every occurrence of every (already folded) term in `text`, case-insensitively, in text order.
fn term_occurrences(text: &str, folded_terms: &[String]) -> Vec<TermOccurrence> {
    let (folded, original_byte_by_folded_byte) = fold_case_with_byte_origins(text);
    let mut occurrences: Vec<TermOccurrence> = folded_terms
        .iter()
        .enumerate()
        .flat_map(|(term_index, term)| {
            let folded = &folded;
            let origins = &original_byte_by_folded_byte;
            folded
                .match_indices(term.as_str())
                .map(move |(folded_start, matched)| {
                    let start = origins[folded_start];
                    let last_char_start = origins[folded_start + matched.len() - 1];
                    let last_char_len = text[last_char_start..]
                        .chars()
                        .next()
                        .map_or(0, char::len_utf8);
                    TermOccurrence {
                        range: start..last_char_start + last_char_len,
                        term_index,
                    }
                })
        })
        .collect();
    occurrences.sort_by_key(|found| found.range.start);
    occurrences
}

/// The one case rule for literal matching: lowercase char by char (no context-dependent final
/// sigma), with final sigma folded to medial sigma. `str::to_lowercase` would turn a word-final
/// "Σ" into "ς" in one string and per-char lowercasing into "σ" in another, so they never meet.
fn fold_char_case(character: char) -> impl Iterator<Item = char> {
    character.to_lowercase().map(|lowered| match lowered {
        'ς' => 'σ',
        other => other,
    })
}

fn fold_case_for_matching(text: &str) -> String {
    text.chars().flat_map(fold_char_case).collect()
}

/// Case-fold `text` like [`fold_case_for_matching`], recording for every byte of the result the
/// byte offset of the original char that produced it: folding can change byte lengths ("İ"
/// becomes two chars).
fn fold_case_with_byte_origins(text: &str) -> (String, Vec<usize>) {
    let mut folded = String::with_capacity(text.len());
    let mut original_byte_by_folded_byte = Vec::with_capacity(text.len());
    for (original_byte, character) in text.char_indices() {
        for folded_char in fold_char_case(character) {
            folded.push(folded_char);
            original_byte_by_folded_byte
                .extend(std::iter::repeat_n(original_byte, folded_char.len_utf8()));
        }
    }
    (folded, original_byte_by_folded_byte)
}

#[cfg(test)]
#[path = "hit_passages_tests.rs"]
mod tests;
