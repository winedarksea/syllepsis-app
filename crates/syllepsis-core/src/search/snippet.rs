//! Result snippets: a short body excerpt windowed around the first query term.

use crate::markdown::dialect::strip_comments;
use crate::text::tokenize;

/// Characters of body shown in a result snippet.
const SNIPPET_CHARS: usize = 200;
/// How far before the first match the snippet window begins.
const SNIPPET_LEAD_CHARS: usize = 40;
/// How far a window edge may move to land on whitespace instead of mid-word. Beyond this (a long
/// unbroken token such as a URL) the hard cut stays, so the window size stays predictable.
const SNIPPET_WORD_BOUNDARY_TOLERANCE_CHARS: usize = 16;

/// A short body excerpt, windowed around the first query term when present (else the start).
pub(crate) fn snippet(body: &str, query: &str) -> String {
    let clean = strip_comments(body);
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    let (lowered, original_char_index_by_lowered_byte) = lowercase_with_char_origins(&chars);
    let center = tokenize(query)
        .iter()
        .filter_map(|term| lowered.find(term.as_str()))
        .min()
        .map(|byte| original_char_index_by_lowered_byte[byte])
        .unwrap_or(0);

    let hard_start = center.saturating_sub(SNIPPET_LEAD_CHARS);
    let hard_end = (hard_start + SNIPPET_CHARS).min(chars.len());
    // Snap the start only to whitespace before the match and the end only to whitespace after
    // the match start, so snapping never hides the match.
    let start = if cut_splits_word(&chars, hard_start) {
        nearest_whitespace_index(&chars, hard_start, 0..center).map_or(hard_start, |w| w + 1)
    } else {
        hard_start
    };
    let end = if cut_splits_word(&chars, hard_end) {
        nearest_whitespace_index(&chars, hard_end, center + 1..chars.len()).unwrap_or(hard_end)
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
}
