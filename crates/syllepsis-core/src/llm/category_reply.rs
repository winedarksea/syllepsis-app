//! Turns a model's category reply into tag names. A small model often answers with prose ("I
//! cannot determine the category of this note.") instead of a list; naive normalisation turned
//! that into a tag like `i-cannot-determine-the-category`, which auto-accept would then apply.
//! Entries are therefore dropped when they are too long to be a tag or read like a sentence.

use crate::config::LlmCategoryReplyLimits;

/// Whole words that mark an entry as conversational prose, not a topic label. A category reply
/// never needs to talk about itself, the user, or what it can't do.
const PROSE_MARKER_WORDS: &[&str] = &[
    "i",
    "i'm",
    "im",
    "i've",
    "me",
    "my",
    "you",
    "your",
    "sorry",
    "cannot",
    "can't",
    "cant",
    "unable",
    "apologize",
    "apologise",
    "unfortunately",
    "however",
];

/// Parse a model's comma/newline/semicolon-separated category reply into normalized tag names:
/// lowercase, `#` and surrounding punctuation stripped, spaces collapsed to hyphens, deduplicated.
/// Entries over the word or character caps in `limits`, or that read like prose, are dropped.
pub fn parse_category_list(text: &str, limits: &LlmCategoryReplyLimits) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in text.split([',', '\n', ';']) {
        let entry = raw.trim().trim_start_matches('#').trim();
        if entry_reads_like_prose(entry) {
            continue;
        }
        let words: Vec<String> = entry
            .to_lowercase()
            .split_whitespace()
            .map(str::to_string)
            .collect();
        if words.len() > limits.max_words_per_category {
            continue;
        }
        let token: String = words
            .join("-")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if token.is_empty() || token.chars().count() > limits.max_chars_per_category {
            continue;
        }
        if !out.contains(&token) {
            out.push(token);
        }
    }
    out
}

/// A sentence-ending mark inside the entry (a trailing full stop on the last list item is common
/// and harmless), a question or exclamation mark anywhere, or a conversational marker word.
fn entry_reads_like_prose(entry: &str) -> bool {
    let without_trailing_full_stop = entry.trim_end_matches('.');
    if without_trailing_full_stop.contains(['.', '?', '!', ':']) {
        return true;
    }
    entry
        .to_lowercase()
        .replace('\u{2019}', "'")
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .any(|word| PROSE_MARKER_WORDS.contains(&word))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_limits() -> LlmCategoryReplyLimits {
        LlmCategoryReplyLimits::default()
    }

    #[test]
    fn category_parser_normalizes_messy_model_output() {
        let parsed = parse_category_list(
            "#Electrical, Main Panel ; safety\nsafety.",
            &default_limits(),
        );
        assert_eq!(parsed, vec!["electrical", "main-panel", "safety"]);
    }

    #[test]
    fn category_parser_drops_a_refusal_sentence() {
        let refusals = [
            "I cannot determine the category of this note.",
            "I'm sorry, but I can't categorize this.",
            "Sorry",
            "Unable to determine",
            "There is not enough information here to pick categories.",
            "Categories: none apply",
            "What is this note about?",
        ];
        for refusal in refusals {
            assert!(
                parse_category_list(refusal, &default_limits()).is_empty(),
                "refusal became tags: {refusal:?} -> {:?}",
                parse_category_list(refusal, &default_limits())
            );
        }
    }

    #[test]
    fn category_parser_keeps_real_tags_beside_dropped_prose() {
        let parsed = parse_category_list(
            "electrical, I think this is mostly about wiring the panel",
            &default_limits(),
        );
        assert_eq!(parsed, vec!["electrical"]);
    }

    #[test]
    fn category_parser_applies_the_configured_word_and_character_caps() {
        let limits = LlmCategoryReplyLimits {
            max_words_per_category: 2,
            max_chars_per_category: 10,
        };
        let parsed = parse_category_list("hot tub, garden shed roof, abcdefghijk, yard", &limits);
        assert_eq!(parsed, vec!["hot-tub", "yard"]);
    }
}
