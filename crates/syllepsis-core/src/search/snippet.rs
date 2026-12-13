//! Result snippets: a short body excerpt windowed around the first query term.

use crate::markdown::dialect::{mask_clozes, strip_comments, MASKED_CLOZE_PREVIEW_TEXT};
use crate::text::tokenize;

/// Characters of body shown in a result snippet.
const SNIPPET_CHARS: usize = 200;
/// How far before the first match the snippet window begins.
const SNIPPET_LEAD_CHARS: usize = 40;
/// How far a window edge may move to land on whitespace instead of mid-word. Beyond this (a long
/// unbroken token such as a URL) the hard cut stays, so the window size stays predictable.
const SNIPPET_WORD_BOUNDARY_TOLERANCE_CHARS: usize = 16;

/// A short body excerpt, windowed around the first query term when present (else the start).
/// `%%comments%%` are removed and every `||cloze||` is masked, so a result row never reveals a
/// quiz answer the note itself hides. Public so cross-book search (tauri) excerpts hits the same
/// way in-book search does.
pub fn snippet(body: &str, query: &str) -> String {
    let clean = mask_clozes(&strip_comments(body), MASKED_CLOZE_PREVIEW_TEXT);
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    let (lowered, original_char_index_by_lowered_byte) = lowercase_with_char_origins(&chars);
    let query_terms = tokenize(query);
    let center = query_terms
        .iter()
        .filter_map(|term| lowered.find(term.as_str()))
        .min()
        .map(|byte| original_char_index_by_lowered_byte[byte])
        .unwrap_or(0);

    window_excerpt(
        &chars,
        &lowered,
        &original_char_index_by_lowered_byte,
        &query_terms,
        center,
    )
}

/// A snippet-sized excerpt of `text` windowed so it opens just before char `center` (a match a
/// caller already located), with the same word snapping and "…" marks as [`snippet`].
pub(crate) fn excerpt_around_char(text: &str, center: usize, query_terms: &[String]) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return String::new();
    }
    let center = center.min(chars.len() - 1);
    let (lowered, original_char_index_by_lowered_byte) = lowercase_with_char_origins(&chars);
    window_excerpt(
        &chars,
        &lowered,
        &original_char_index_by_lowered_byte,
        query_terms,
        center,
    )
}

fn window_excerpt(
    chars: &[char],
    lowered: &str,
    original_char_index_by_lowered_byte: &[usize],
    query_terms: &[String],
    center: usize,
) -> String {
    let hard_start = center.saturating_sub(SNIPPET_LEAD_CHARS);
    let hard_end = (hard_start + SNIPPET_CHARS).min(chars.len());
    let matched_terms_end = end_of_last_matched_term_in_window(
        query_terms,
        lowered,
        original_char_index_by_lowered_byte,
        center,
        hard_end,
    );
    // Snap the start only to whitespace before the first match and the end only to whitespace
    // after the last term matched inside the window, so snapping never cuts a match.
    let start = if cut_splits_word(chars, hard_start) {
        nearest_whitespace_index(chars, hard_start, 0..center).map_or(hard_start, |w| w + 1)
    } else {
        hard_start
    };
    let end = if cut_splits_word(chars, hard_end) {
        nearest_whitespace_index(chars, hard_end, matched_terms_end..chars.len())
            .unwrap_or(hard_end)
    } else {
        hard_end
    };
    let mut excerpt: String = chars[start..end]
        .iter()
        .collect::<String>()
        .trim()
        .to_string();
    if start > 0 {
        excerpt.insert(0, '…');
    }
    if end < chars.len() {
        excerpt.push('…');
    }
    excerpt
}

/// The char index just past the last query-term occurrence that starts at or after `center` and
/// ends within `hard_end`; `center + 1` when none does (no query, or only the first match).
fn end_of_last_matched_term_in_window(
    query_terms: &[String],
    lowered: &str,
    original_char_index_by_lowered_byte: &[usize],
    center: usize,
    hard_end: usize,
) -> usize {
    query_terms
        .iter()
        .flat_map(|term| lowered.match_indices(term.as_str()))
        .map(|(byte, term)| {
            let term_start = original_char_index_by_lowered_byte[byte];
            let term_end = original_char_index_by_lowered_byte[byte + term.len() - 1] + 1;
            (term_start, term_end)
        })
        .filter(|&(term_start, term_end)| term_start >= center && term_end <= hard_end)
        .map(|(_, term_end)| term_end)
        .max()
        .unwrap_or(center + 1)
}

/// Whether a cut before char `position` falls between two non-whitespace chars.
fn cut_splits_word(chars: &[char], position: usize) -> bool {
    position > 0
        && position < chars.len()
        && !chars[position - 1].is_whitespace()
        && !chars[position].is_whitespace()
}

/// The whitespace char index nearest `position`, within the tolerance and inside `allowed`.
fn nearest_whitespace_index(
    chars: &[char],
    position: usize,
    allowed: std::ops::Range<usize>,
) -> Option<usize> {
    let lowest = position
        .saturating_sub(SNIPPET_WORD_BOUNDARY_TOLERANCE_CHARS)
        .max(allowed.start);
    let highest = (position + SNIPPET_WORD_BOUNDARY_TOLERANCE_CHARS).min(allowed.end);
    (lowest..highest)
        .filter(|&index| chars[index].is_whitespace())
        .min_by_key(|&index| index.abs_diff(position))
}

/// Lowercase `chars`, recording for every byte of the lowered string which original char produced
/// it. Lowercasing can change the char count ("İ" becomes two chars), so offsets found in the
/// lowered text cannot index the original text directly.
fn lowercase_with_char_origins(chars: &[char]) -> (String, Vec<usize>) {
    let mut lowered = String::with_capacity(chars.len());
    let mut original_char_index_by_lowered_byte = Vec::with_capacity(chars.len());
    for (original_index, character) in chars.iter().enumerate() {
        for lowered_char in character.to_lowercase() {
            lowered.push(lowered_char);
            original_char_index_by_lowered_byte
                .extend(std::iter::repeat_n(original_index, lowered_char.len_utf8()));
        }
    }
    (lowered, original_char_index_by_lowered_byte)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snippet_masks_cloze_answers() {
        let excerpt = snippet(
            "Capital of France ||Paris|| and of Spain ||Madrid::hint||",
            "capital",
        );
        assert_eq!(excerpt, "Capital of France … and of Spain …");
    }

    #[test]
    fn snippet_windows_around_the_match() {
        let body = "intro text ".repeat(10) + "the special breaker keyword is here";
        let s = snippet(&body, "special breaker");
        assert!(s.contains("special breaker"));
        assert!(s.starts_with('…'));
    }

    #[test]
    fn snippet_centers_on_the_match_after_case_expanding_prefix() {
        let body = "İİİİ ".repeat(40) + "the needle sits here";
        let excerpt = snippet(&body, "needle");
        assert!(excerpt.starts_with('…'));
        assert!(excerpt.contains("the needle sits here"));
    }

    fn body_words() -> Vec<String> {
        (0..120).map(|index| format!("word{index:03}")).collect()
    }

    #[test]
    fn snippet_cut_edges_never_split_a_word_when_whitespace_is_near() {
        let words = body_words();
        let body = words.join(" ");
        let excerpt = snippet(&body, "word060");
        assert!(excerpt.starts_with('…') && excerpt.ends_with('…'));
        assert!(excerpt.contains("word060"));
        let inner = excerpt.trim_matches('…');
        for token in inner.split_whitespace() {
            assert!(
                words.iter().any(|word| word == token),
                "split word: {token}"
            );
        }
    }

    #[test]
    fn snippet_keeps_the_hard_cut_inside_a_long_unbroken_token() {
        let body = "x".repeat(500);
        let excerpt = snippet(&body, "");
        assert_eq!(excerpt.chars().count(), SNIPPET_CHARS + 1);
        assert!(excerpt.ends_with('…'));
    }

    #[test]
    fn snippet_snaps_a_mid_word_hard_cut_back_to_a_whole_word() {
        let word = "abcdefghij";
        let body = vec![word; 40].join(" ");
        let chars: Vec<char> = body.chars().collect();
        assert!(
            cut_splits_word(&chars, SNIPPET_CHARS),
            "fixture must cut mid-word"
        );
        let excerpt = snippet(&body, "");
        let inner = excerpt.trim_end_matches('…');
        assert!(inner.chars().count() < SNIPPET_CHARS);
        assert!(inner.split_whitespace().all(|token| token == word));
    }

    #[test]
    fn snippet_end_snap_keeps_a_later_query_term_near_the_edge() {
        // "alpha" opens the window; "omega" ends just before the hard cut, inside a long token,
        // and the nearest whitespace lies before it. Snapping there would drop the match.
        let mut body = String::from("alpha");
        while body.len() + " abcd".len() <= 192 {
            body.push_str(" abcd");
        }
        while body.len() < 192 {
            body.push('x');
        }
        body.push_str(" omega");
        body.push_str(&"q".repeat(40));
        let excerpt = snippet(&body, "alpha omega");
        assert!(excerpt.contains("alpha"));
        assert!(excerpt.contains("omega"), "{excerpt}");
    }

    #[test]
    fn snippet_snaps_on_multibyte_text_without_splitting_words() {
        let word = "日本語テキスト";
        let mut words = vec![word; 60];
        words[30] = "needle";
        let excerpt = snippet(&words.join(" "), "needle");
        assert!(excerpt.contains("needle"));
        let inner = excerpt.trim_matches('…');
        assert!(inner
            .split_whitespace()
            .all(|token| token == word || token == "needle"));
    }
}
