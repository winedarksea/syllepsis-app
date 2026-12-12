//! The passages attached to a search hit: where inside the note the query matched.
//!
//! A hit names a note; a long note still leaves the reader to find the place. Each passage gives
//! the nearest heading, a display excerpt and a verbatim `quote` that Find can locate in the
//! rendered note. Two kinds, never mixed for one hit:
//! - **literal**: paragraphs whose visible text contains query words, ranked by how many distinct
//!   words they hold, then how many occurrences, then reading order;
//! - **meaning**: when no paragraph holds a query word, the single stored passage vector closest
//!   to the query, and only while the note's passage set is fresh (cut from the current body).
//!   A stale set would point at text that may no longer exist, so then there is none.
//!
//! Called only for the hits a search returns (after `result_limit`), never for candidates, and it
//! never feeds back into ranking.

use std::ops::Range;

use crate::embeddings::passage_vectors::PassageVectors;
use crate::embeddings::Embedding;
use crate::markdown::dialect::strip_comments;
use crate::markdown::{heading_spans, HeadingSpan};
use crate::search::rendered_text_blocks::{rendered_text_blocks, RenderedTextBlock};
use crate::search::results::{PassageMatchKind, SearchHitPassage};
use crate::search::snippet::excerpt_around_char;
use crate::search::stopwords::without_search_stopwords;
use crate::text::tokenize;

/// Longest quote, in characters. Long enough to be unique in a note, short enough for Find.
const QUOTE_MAX_CHARS: usize = 160;
/// How much of the sentence before the match a capped quote keeps.
const QUOTE_LEAD_CHARS: usize = 60;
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
    let visible_body = strip_comments(body);
    // Most hits of a long result list match by meaning or title only: skip the markdown parse
    // when no query word occurs anywhere in the body.
    let lowered_body = visible_body.to_lowercase();
    if !content_terms
        .iter()
        .any(|term| lowered_body.contains(term.as_str()))
    {
        return Vec::new();
    }
    let mut matching_blocks: Vec<((usize, usize), RenderedTextBlock, Vec<TermOccurrence>)> =
        rendered_text_blocks(&visible_body)
            .into_iter()
            .filter_map(|block| {
                let occurrences = term_occurrences(&block.text, content_terms);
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
    let headings = heading_spans(&visible_body);
    matching_blocks
        .into_iter()
        .take(max_passages)
        .map(|(_, block, occurrences)| {
            literal_passage(&block, &occurrences, content_terms, &headings)
        })
        .collect()
}

fn literal_passage(
    block: &RenderedTextBlock,
    occurrences: &[TermOccurrence],
    content_terms: &[String],
    headings: &[HeadingSpan],
) -> SearchHitPassage {
    // Prefer a match that lies inside one plain-text run: its quote is shown verbatim. A word
    // split by inline markup ("**mount**ing") still reads contiguously, so it is the fallback.
    let within_run = occurrences.iter().find_map(|found| {
        block
            .text_runs
            .iter()
            .find(|run| run.start <= found.range.start && found.range.end <= run.end)
            .map(|run| (found, run))
    });
    let (chosen, quote) = match within_run {
        Some((found, run)) => (found, quote_in_run(&block.text, run, &found.range)),
        None => (
            &occurrences[0],
            block.text[occurrences[0].range.clone()].to_string(),
        ),
    };
    let center_char = block.text[..chosen.range.start].chars().count();
    SearchHitPassage {
        heading: nearest_heading(headings, block.byte_start),
        excerpt: excerpt_around_char(&block.text, center_char, content_terms),
        quote,
        match_kind: PassageMatchKind::Literal,
    }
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
    let mut blocks = rendered_text_blocks(&strip_comments(passage_markdown));
    // A passage usually opens with its section heading, which `heading` already names: quote
    // and excerpt the text under it, unless the passage is nothing but headings.
    if blocks.iter().any(|block| !block.is_heading) {
        blocks.retain(|block| !block.is_heading);
    }
    let first_block = blocks.first()?;
    let first_run = first_block.text_runs.first()?;
    let joined_text = blocks
        .iter()
        .map(|block| block.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    Some(SearchHitPassage {
        heading: nearest_heading(&heading_spans(body), byte_start),
        excerpt: excerpt_around_char(&joined_text, 0, &[]),
        quote: quote_in_run(
            &first_block.text,
            first_run,
            &(first_run.start..first_run.start),
        ),
        match_kind: PassageMatchKind::Meaning,
    })
}

/// The text of the last heading starting at or before `byte_offset`.
fn nearest_heading(headings: &[HeadingSpan], byte_offset: usize) -> Option<String> {
    let preceding = headings.partition_point(|heading| heading.byte_start <= byte_offset);
    preceding
        .checked_sub(1)
        .map(|index| headings[index].anchor.text.clone())
}

/// Every occurrence of every term in `text`, case-insensitively, in text order.
fn term_occurrences(text: &str, content_terms: &[String]) -> Vec<TermOccurrence> {
    let (lowered, original_byte_by_lowered_byte) = lowercase_with_byte_origins(text);
    let mut occurrences: Vec<TermOccurrence> = content_terms
        .iter()
        .enumerate()
        .flat_map(|(term_index, term)| {
            let lowered = &lowered;
            let origins = &original_byte_by_lowered_byte;
            lowered
                .match_indices(term.as_str())
                .map(move |(lowered_start, matched)| {
                    let start = origins[lowered_start];
                    let last_char_start = origins[lowered_start + matched.len() - 1];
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

/// Lowercase `text`, recording for every byte of the result the byte offset of the original char
/// that produced it: lowercasing can change byte lengths ("İ" becomes two chars).
fn lowercase_with_byte_origins(text: &str) -> (String, Vec<usize>) {
    let mut lowered = String::with_capacity(text.len());
    let mut original_byte_by_lowered_byte = Vec::with_capacity(text.len());
    for (original_byte, character) in text.char_indices() {
        for lowered_char in character.to_lowercase() {
            lowered.push(lowered_char);
            original_byte_by_lowered_byte
                .extend(std::iter::repeat_n(original_byte, lowered_char.len_utf8()));
        }
    }
    (lowered, original_byte_by_lowered_byte)
}

/// The sentence of `text[run]` holding `matched` (a range of `text`), capped to
/// [`QUOTE_MAX_CHARS`] around the match at word boundaries. Always a verbatim slice of the run.
fn quote_in_run(text: &str, run: &Range<usize>, matched: &Range<usize>) -> String {
    let run_text = &text[run.clone()];
    let local_match = matched.start - run.start..matched.end - run.start;
    let sentence = sentence_bounds(run_text, &local_match);
    let sentence_text = &run_text[sentence.clone()];
    let in_sentence = local_match.start - sentence.start..local_match.end - sentence.start;
    sentence_text[cap_around_match(sentence_text, &in_sentence)]
        .trim()
        .to_string()
}

fn is_sentence_terminator(character: char) -> bool {
    matches!(character, '.' | '!' | '?')
}

/// Byte range of the sentence in `run_text` containing `local_match`. A sentence ends at a
/// terminator followed by whitespace (or the run end), or at a newline (inside code blocks).
fn sentence_bounds(run_text: &str, local_match: &Range<usize>) -> Range<usize> {
    let mut start = 0;
    let mut previous_was_terminator = false;
    for (index, character) in run_text[..local_match.start].char_indices() {
        if character == '\n' || (previous_was_terminator && character.is_whitespace()) {
            start = index + character.len_utf8();
        }
        previous_was_terminator = is_sentence_terminator(character);
    }
    let after_match = &run_text[local_match.end..];
    let mut end = run_text.len();
    let mut characters = after_match.char_indices().peekable();
    while let Some((index, character)) = characters.next() {
        if character == '\n' {
            end = local_match.end + index;
            break;
        }
        let next_is_boundary = characters
            .peek()
            .is_none_or(|(_, next)| next.is_whitespace());
        if is_sentence_terminator(character) && next_is_boundary {
            end = local_match.end + index + character.len_utf8();
            break;
        }
    }
    start..end
}

/// The part of `sentence` to quote: all of it when short, else a window opening up to
/// [`QUOTE_LEAD_CHARS`] before the match, snapped inward to whole words but never cutting it.
fn cap_around_match(sentence: &str, in_sentence: &Range<usize>) -> Range<usize> {
    let chars: Vec<char> = sentence.chars().collect();
    if chars.len() <= QUOTE_MAX_CHARS {
        return 0..sentence.len();
    }
    let char_byte_starts: Vec<usize> = sentence.char_indices().map(|(byte, _)| byte).collect();
    let char_index_of = |byte: usize| char_byte_starts.partition_point(|&start| start < byte);
    let byte_of = |char_index: usize| {
        char_byte_starts
            .get(char_index)
            .copied()
            .unwrap_or(sentence.len())
    };
    let match_start = char_index_of(in_sentence.start);
    let match_end = char_index_of(in_sentence.end);
    let mut start = match_start.saturating_sub(QUOTE_LEAD_CHARS);
    let mut end = (start + QUOTE_MAX_CHARS).min(chars.len()).max(match_end);
    while start > 0 && start < match_start && !chars[start - 1].is_whitespace() {
        start += 1;
    }
    while end < chars.len() && end > match_end && !chars[end].is_whitespace() {
        end -= 1;
    }
    byte_of(start)..byte_of(end)
}

#[cfg(test)]
#[path = "hit_passages_tests.rs"]
mod tests;
