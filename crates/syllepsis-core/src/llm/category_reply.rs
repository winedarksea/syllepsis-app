//! Turns a model's category reply into tag names. A small model often answers with prose ("I
//! cannot determine the category of this note.") instead of a list; naive normalisation turned
//! that into a tag like `i-cannot-determine-the-category`, which auto-accept would then apply.
//! Entries are therefore dropped when they are too long to be a tag or read like a sentence.

use crate::config::LlmCategoryReplyLimits;

// The three lists below are the whole prose/refusal vocabulary; keep them together.

/// Words that make an entry a refusal or apology wherever they appear. No topic label needs them.
const REFUSAL_WORDS: &[&str] = &[
    "sorry",
    "cannot",
    "can't",
    "cant",
    "unable",
    "apologize",
    "apologise",
    "unfortunately",
];

/// Pronouns that, leading a phrase of [`MIN_WORDS_FOR_PRONOUN_LED_PROSE`] or more words, mark it
/// as the model talking ("I think this is about…"). A short label such as "My Garden" stays.
const PRONOUN_LEAD_WORDS: &[&str] = &[
    "i", "i'm", "im", "i've", "i'd", "me", "my", "we", "you", "your", "this", "it",
];

/// Shorter pronoun-led entries are read as labels, not sentences.
const MIN_WORDS_FOR_PRONOUN_LED_PROSE: usize = 3;

/// Whole entries (in normalized tag form) that mean "no category". A small model answers these
/// instead of an empty reply, and auto-accept must not apply them as tags.
const NON_ANSWER_TOKENS: &[&str] = &[
    "none",
    "none-apply",
    "na",
    "n-a",
    "nothing",
    "not-applicable",
    "no-categories",
    "no-category",
    "no-tags",
    "no-tag",
    "unknown",
    "unclear",
    "undetermined",
    "uncategorized",
    "null",
    "nil",
    "not-sure",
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
            .filter(|c| is_tag_character(*c))
            .collect();
        if !starts_like_a_tag(&token)
            || token.chars().count() > limits.max_chars_per_category
            || NON_ANSWER_TOKENS.contains(&token.as_str())
        {
            continue;
        }
        if !out.contains(&token) {
            out.push(token);
        }
    }
    out
}

/// Tag characters after the first, as the dialect's tag grammar reads them (`[\w-]`, Unicode
/// `\w`): `küche` stays `küche` rather than becoming `kche`.
fn is_tag_character(c: char) -> bool {
    c.is_alphanumeric() || c == '-' || c == '_' || COMBINING_DIACRITICAL_MARKS.contains(&c)
}

/// Decomposed accents (`u` + U+0308 for `ü`) are part of `\w`; dropping them would turn a word
/// into a different one.
const COMBINING_DIACRITICAL_MARKS: std::ops::RangeInclusive<char> = '\u{0300}'..='\u{036F}';

/// The dialect's tag grammar starts a tag with an ASCII letter or digit (`markdown::dialect`
/// `CATEGORY_RE`). An entry that cannot is dropped, never rewritten into a different word.
fn starts_like_a_tag(token: &str) -> bool {
    token
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric())
}

/// Sentence structure, not just punctuation: a `?` or `!`, a full stop or colon followed by a
/// space and more text (inner dots as in "Node.js" or "v2.0" are fine, and so is a trailing full
/// stop on the last list item), a refusal word anywhere, or a pronoun-led phrase of several words.
fn entry_reads_like_prose(entry: &str) -> bool {
    let without_trailing_full_stop = entry.trim_end_matches('.');
    if without_trailing_full_stop.contains(['?', '!'])
        || without_trailing_full_stop.contains(". ")
        || without_trailing_full_stop.contains(": ")
        || without_trailing_full_stop.ends_with(':')
    {
        return true;
    }
    let lowercase = entry.to_lowercase().replace('\u{2019}', "'");
    let words: Vec<&str> = lowercase
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|word| !word.is_empty())
        .collect();
    if words.iter().any(|word| REFUSAL_WORDS.contains(word)) {
        return true;
    }
    // Counted on spaces only: a hyphenated tag ("my-home-office") is one word, as the prompt
    // asks tags to be written.
    lowercase.split_whitespace().count() >= MIN_WORDS_FOR_PRONOUN_LED_PROSE
        && words
            .first()
            .is_some_and(|first| PRONOUN_LEAD_WORDS.contains(first))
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
    fn category_parser_drops_non_answers() {
        for non_answer in [
            "None",
            "N/A",
            "n/a.",
            "NA",
            "Not applicable",
            "No categories",
            "Unknown",
            "nothing",
            "None apply",
        ] {
            assert!(
                parse_category_list(non_answer, &default_limits()).is_empty(),
                "non-answer became a tag: {non_answer:?}"
            );
        }
    }

    #[test]
    fn category_parser_keeps_labels_with_inner_dots_and_short_pronoun_led_labels() {
        let parsed = parse_category_list("My Garden, Node.js, v2.0, e-bikes.", &default_limits());
        assert_eq!(parsed, vec!["my-garden", "nodejs", "v20", "e-bikes"]);
    }

    #[test]
    fn category_parser_drops_sentences_split_by_a_full_stop_and_pronoun_led_phrases() {
        for prose in [
            "Wiring. It is about the panel",
            "My best guess would be",
            "you could try electrical",
        ] {
            assert!(
                parse_category_list(prose, &default_limits()).is_empty(),
                "prose became a tag: {prose:?}"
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
    fn category_parser_keeps_non_ascii_letters_and_drops_entries_that_cannot_start_a_tag() {
        let parsed =
            parse_category_list("Küche, Straße, Ärger, 日本, café-notes", &default_limits());
        assert_eq!(parsed, vec!["küche", "straße", "café-notes"]);
        let hyphenated = parse_category_list("my-home-office, this-week-plan", &default_limits());
        assert_eq!(hyphenated, vec!["my-home-office", "this-week-plan"]);
        let decomposed = parse_category_list("Ku\u{308}che", &default_limits());
        assert_eq!(decomposed, vec!["ku\u{308}che"]);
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
