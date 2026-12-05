//! Result snippets: a short body excerpt windowed around the first query term.

use crate::markdown::dialect::strip_comments;
use crate::text::tokenize;

/// Characters of body shown in a result snippet.
const SNIPPET_CHARS: usize = 200;
/// How far before the first match the snippet window begins.
const SNIPPET_LEAD_CHARS: usize = 40;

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

    let start = center.saturating_sub(SNIPPET_LEAD_CHARS);
    let end = (start + SNIPPET_CHARS).min(chars.len());
    let mut excerpt: String = chars[start..end].iter().collect();
    if start > 0 {
        excerpt.insert(0, '…');
    }
    if end < chars.len() {
        excerpt.push('…');
    }
    excerpt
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
}
