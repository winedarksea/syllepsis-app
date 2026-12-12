//! The one stopword list both keyword lanes (in-memory BM25 and SQLite FTS5) filter queries by.
//!
//! Why filter at all: a word like "a" occurs in nearly every note, so a query such as
//! "fixing a bike" would otherwise put every note containing "a" into the keyword ranking. RRF
//! uses only rank position, so those weak matches earn the same top-of-list credit as a real
//! keyword hit and can outrank a semantically close note that only the vector lane found.
//! Filtering happens on the *query* only; documents are indexed whole, so a query made solely
//! of stopwords can still match them.

/// Articles, pronouns, auxiliary verbs, conjunctions and plain prepositions: words that carry
/// no topic on their own. Negations ("no", "not", "nor") are deliberately absent, since dropping
/// them turns "not working" into "working"; so are direction particles ("up", "down", "off",
/// "out", "over", "under"), which change a phrasal verb's meaning ("turn off", "set up").
// One compact block: rustfmt would otherwise spread the list one word per line.
#[rustfmt::skip]
pub const SEARCH_STOPWORDS: &[&str] = &[
    "a", "about", "after", "all", "also", "am", "an", "and", "any", "are", "as", "at", "be",
    "because", "been", "before", "being", "between", "both", "but", "by", "can", "could", "did",
    "do", "does", "doing", "during", "each", "few", "for", "from", "further", "had", "has", "have",
    "having", "he", "her", "here", "hers", "herself", "him", "himself", "his", "how", "i", "if",
    "in", "into", "is", "it", "its", "itself", "just", "me", "more", "most", "my", "myself", "of",
    "on", "once", "only", "or", "other", "our", "ours", "ourselves", "own", "same", "she",
    "should", "so", "some", "such", "than", "that", "the", "their", "theirs", "them", "themselves",
    "then", "there", "these", "they", "this", "those", "through", "to", "too", "until", "very",
    "was", "we", "were", "what", "when", "where", "which", "while", "who", "whom", "why", "will",
    "with", "would", "you", "your", "yours", "yourself", "yourselves",
];

/// True when `token` (already lowercased by [`crate::text::tokenize`]) is a search stopword.
pub fn is_search_stopword(token: &str) -> bool {
    SEARCH_STOPWORDS.contains(&token)
}

/// Drop stopwords from tokenized query terms. A query made *entirely* of stopwords keeps all
/// of its terms: the user asked for exactly those words, and an empty keyword query would
/// silently return nothing from the keyword lanes.
pub fn without_search_stopwords(query_terms: Vec<String>) -> Vec<String> {
    let content_terms: Vec<String> = query_terms
        .iter()
        .filter(|term| !is_search_stopword(term))
        .cloned()
        .collect();
    if content_terms.is_empty() {
        query_terms
    } else {
        content_terms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| word.to_string()).collect()
    }

    #[test]
    fn stopwords_are_dropped_from_a_mixed_query() {
        assert_eq!(
            without_search_stopwords(terms(&["fixing", "a", "bike"])),
            terms(&["fixing", "bike"])
        );
    }

    #[test]
    fn an_all_stopword_query_keeps_every_term() {
        assert_eq!(
            without_search_stopwords(terms(&["the", "a"])),
            terms(&["the", "a"])
        );
    }

    #[test]
    fn negations_and_direction_particles_survive_filtering() {
        assert_eq!(
            without_search_stopwords(terms(&["the", "breaker", "is", "not", "working"])),
            terms(&["breaker", "not", "working"])
        );
        assert_eq!(
            without_search_stopwords(terms(&["turn", "off", "the", "breaker"])),
            terms(&["turn", "off", "breaker"])
        );
    }

    #[test]
    fn empty_query_stays_empty() {
        assert!(without_search_stopwords(Vec::new()).is_empty());
    }
}
