//! The `quote` of a search passage: a stretch of the note the reader can jump to with Find.
//!
//! Read-mode Find searches the note's raw markdown, so every quote returned here is a verbatim
//! substring of the body. Quotes are cut from one [`text run`](RenderedTextBlock::text_runs) (text
//! that is shown and also contiguous in the source) and then checked against the body, so a
//! quote never spans markup, a removed `%%comment%%`, an escape or an entity.

use std::ops::Range;

use crate::search::rendered_text_blocks::RenderedTextBlock;

/// Longest quote, in characters. Long enough to be unique in a note, short enough for Find.
pub(crate) const QUOTE_MAX_CHARS: usize = 160;
/// How much of the sentence before the match a capped quote keeps.
const QUOTE_LEAD_CHARS: usize = 60;
/// A meaning quote shorter than this is usually a label ("Note:", "Steps") that recurs across
/// the note, so Find would land elsewhere; a longer sentence is preferred.
const MEANING_QUOTE_MIN_CHARS: usize = 20;

/// The quote for a literal passage and the index of the occurrence it quotes. Prefers the
/// sentence around the first occurrence that lies inside one run; falls back to the matched
/// word itself. `None` when no occurrence can be located verbatim in `body` (a word cut in two
/// by markup or a comment).
pub(crate) fn literal_quote(
    block: &RenderedTextBlock,
    occurrence_ranges: &[Range<usize>],
    body: &str,
) -> Option<(usize, String)> {
    let sentence_quote = occurrence_ranges
        .iter()
        .enumerate()
        .find_map(|(index, matched)| {
            let run = block
                .text_runs
                .iter()
                .find(|run| run.start <= matched.start && matched.end <= run.end)?;
            let quote = quote_in_run(&block.text, run, matched);
            body.contains(quote.as_str()).then_some((index, quote))
        });
    sentence_quote.or_else(|| {
        occurrence_ranges
            .iter()
            .enumerate()
            .find_map(|(index, matched)| {
                let word = &block.text[matched.clone()];
                body.contains(word).then(|| (index, word.to_string()))
            })
    })
}

/// The quote for a meaning passage (no query word to center on): the first sentence of
/// meaningful length that occurs once in the note, else the first of meaningful length, else
/// the longest locatable one.
pub(crate) fn meaning_quote(blocks: &[RenderedTextBlock], body: &str) -> Option<String> {
    // Find matches case-insensitively, so uniqueness is judged the same way.
    let lowered_body = body.to_lowercase();
    let mut first_meaningful: Option<String> = None;
    let mut longest_short: Option<String> = None;
    let candidates = blocks.iter().flat_map(|block| {
        block
            .text_runs
            .iter()
            .flat_map(|run| sentence_quotes(&block.text[run.clone()]))
    });
    for candidate in candidates {
        if !body.contains(candidate.as_str()) {
            continue;
        }
        let candidate_chars = candidate.chars().count();
        if candidate_chars >= MEANING_QUOTE_MIN_CHARS {
            if occurs_once(&lowered_body, &candidate.to_lowercase()) {
                return Some(candidate);
            }
            first_meaningful.get_or_insert(candidate);
        } else if longest_short
            .as_ref()
            .is_none_or(|longest| longest.chars().count() < candidate_chars)
        {
            longest_short = Some(candidate);
        }
    }
    first_meaningful.or(longest_short)
}

fn occurs_once(haystack: &str, needle: &str) -> bool {
    let mut found = haystack.match_indices(needle);
    found.next().is_some() && found.next().is_none()
}

/// Each sentence of `run_text`, capped to [`QUOTE_MAX_CHARS`] from its start, trimmed.
fn sentence_quotes(run_text: &str) -> Vec<String> {
    let mut quotes = Vec::new();
    let mut sentence_start = 0;
    while sentence_start < run_text.len() {
        let sentence = sentence_bounds(run_text, &(sentence_start..sentence_start));
        let sentence_text = &run_text[sentence.clone()];
        let quote = sentence_text[cap_around_match(sentence_text, &(0..0))].trim();
        if !quote.is_empty() {
            quotes.push(quote.to_string());
        }
        // Step past the sentence's end (and a newline that ended it).
        let next_start = run_text[sentence.end..]
            .chars()
            .next()
            .map_or(run_text.len(), |next| sentence.end + next.len_utf8());
        sentence_start = next_start.max(sentence.end);
    }
    quotes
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
