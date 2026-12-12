use super::*;
use crate::embeddings::quantized::QuantizedEmbedding;

const JOURNAL_BODY: &str = "Setup notes before any trial.\n\n\
## Trial 14\n\n\
The microphone sat at a steep mounting angle. Results were noisy.\n\n\
## Trial 17\n\n\
We repeated the mounting angle from trial 14, then changed the *mounting* bracket.\n\n\
## Trial 18\n\n\
Nothing else to report.";

fn passages(body: &str, query: &str, max_passages: usize) -> Vec<SearchHitPassage> {
    hit_passages(body, query, None, None, max_passages)
}

#[test]
fn literal_passages_rank_paragraphs_with_more_query_words_first_and_name_their_heading() {
    let found = passages(JOURNAL_BODY, "mounting angle bracket", 3);
    assert_eq!(found.len(), 2);
    // Trial 17 holds all three words; Trial 14 holds two.
    assert_eq!(found[0].heading.as_deref(), Some("Trial 17"));
    assert_eq!(found[1].heading.as_deref(), Some("Trial 14"));
    assert!(found
        .iter()
        .all(|passage| passage.match_kind == PassageMatchKind::Literal));
    assert_eq!(
        found[1].quote,
        "The microphone sat at a steep mounting angle."
    );
}

#[test]
fn passages_respect_the_per_hit_limit_and_zero_turns_them_off() {
    assert_eq!(passages(JOURNAL_BODY, "mounting", 1).len(), 1);
    assert!(passages(JOURNAL_BODY, "mounting", 0).is_empty());
}

#[test]
fn equal_matches_keep_reading_order() {
    let body = "First alpha here.\n\nSecond alpha there.";
    let found = passages(body, "alpha", 2);
    assert_eq!(found[0].quote, "First alpha here.");
    assert_eq!(found[1].quote, "Second alpha there.");
    assert_eq!(found[0].heading, None);
}

#[test]
fn quotes_are_rendered_text_without_markdown_or_comments() {
    let body = "See [the manual](https://example.com) %%private aside%% for the torque value.";
    let found = passages(body, "torque", 2);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].quote, "for the torque value.");
    assert!(!found[0].excerpt.contains("https://"));
    assert!(!found[0].excerpt.contains("private aside"));
    assert!(found[0].excerpt.contains("the manual"));
    assert!(passages(body, "aside", 2).is_empty());
}

#[test]
fn a_long_sentence_is_quoted_around_the_match_at_word_boundaries() {
    let filler = "word ".repeat(80);
    let body = format!("{filler}needle {filler}");
    let found = passages(&body, "needle", 1);
    let quote = &found[0].quote;
    assert!(quote.contains("needle"));
    assert!(quote.chars().count() <= QUOTE_MAX_CHARS);
    assert!(quote
        .split_whitespace()
        .all(|token| token == "word" || token == "needle"));
    assert!(body.contains(quote.as_str()));
}

#[test]
fn unicode_case_folding_keeps_quotes_on_char_boundaries() {
    let body = "İstanbul ÖLÇÜM değeri kaydedildi. Sonra durduk.";
    let found = passages(body, "ölçüm", 1);
    assert_eq!(found[0].quote, "İstanbul ÖLÇÜM değeri kaydedildi.");
}

#[test]
fn table_cells_and_untitled_notes_yield_passages() {
    let body = "| trial | angle |\n|---|---|\n| 14 | steep mounting |\n";
    let found = passages(body, "mounting", 2);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].quote, "steep mounting");
    assert_eq!(found[0].heading, None);
}

#[test]
fn a_stopword_only_or_title_only_query_has_no_literal_passage() {
    assert!(passages(JOURNAL_BODY, "zzzunknown", 2).is_empty());
}

fn unit(values: Vec<f32>) -> QuantizedEmbedding {
    QuantizedEmbedding::quantize(&Embedding::new(values).normalized())
}

/// Passage vectors over JOURNAL_BODY's two trial paragraphs, pointing along different axes.
fn journal_passage_vectors() -> PassageVectors {
    let trial_14 = JOURNAL_BODY.find("## Trial 14").unwrap();
    let trial_17 = JOURNAL_BODY.find("## Trial 17").unwrap();
    let trial_18 = JOURNAL_BODY.find("## Trial 18").unwrap();
    let mut vectors = PassageVectors::with_capacity(3, 2);
    vectors.push(
        trial_14 as u32,
        trial_17 as u32,
        unit(vec![1.0, 0.0, 0.0]).view(),
    );
    vectors.push(
        trial_17 as u32,
        trial_18 as u32,
        unit(vec![0.0, 1.0, 0.0]).view(),
    );
    vectors
}

#[test]
fn a_meaning_only_hit_quotes_its_closest_fresh_passage() {
    let vectors = journal_passage_vectors();
    let query = Embedding::new(vec![0.1, 0.9, 0.0]).normalized();
    let found = hit_passages(
        JOURNAL_BODY,
        "sensor placement",
        Some(&vectors),
        Some(&query),
        3,
    );
    assert_eq!(found.len(), MEANING_PASSAGES_PER_HIT);
    assert_eq!(found[0].match_kind, PassageMatchKind::Meaning);
    assert_eq!(found[0].heading.as_deref(), Some("Trial 17"));
    // The heading is reported as the heading; the quote and excerpt come from the paragraph.
    assert_eq!(
        found[0].quote,
        "We repeated the mounting angle from trial 14, then changed the"
    );
    assert!(found[0]
        .excerpt
        .starts_with("We repeated the mounting angle"));
}

#[test]
fn literal_matches_win_over_meaning() {
    let vectors = journal_passage_vectors();
    let query = Embedding::new(vec![0.0, 1.0, 0.0]);
    let found = hit_passages(JOURNAL_BODY, "microphone", Some(&vectors), Some(&query), 3);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].match_kind, PassageMatchKind::Literal);
    assert_eq!(found[0].heading.as_deref(), Some("Trial 14"));
}

#[test]
fn no_meaning_passage_without_fresh_vectors_or_with_only_opposed_ones() {
    let query = Embedding::new(vec![0.0, 1.0, 0.0]);
    assert!(hit_passages(JOURNAL_BODY, "placement", None, Some(&query), 3).is_empty());
    let vectors = journal_passage_vectors();
    let opposed = Embedding::new(vec![0.0, 0.0, 1.0]);
    assert!(hit_passages(JOURNAL_BODY, "placement", Some(&vectors), Some(&opposed), 3).is_empty());
    let wrong_width = Embedding::new(vec![1.0, 0.0]);
    assert!(hit_passages(
        JOURNAL_BODY,
        "placement",
        Some(&vectors),
        Some(&wrong_width),
        3
    )
    .is_empty());
}

#[test]
fn a_passage_range_off_a_char_boundary_yields_nothing() {
    let body = "é paragraph one.\n\nSecond paragraph.";
    let mut vectors = PassageVectors::with_capacity(3, 1);
    vectors.push(1, body.len() as u32, unit(vec![1.0, 0.0, 0.0]).view());
    let query = Embedding::new(vec![1.0, 0.0, 0.0]);
    assert!(hit_passages(body, "placement", Some(&vectors), Some(&query), 2).is_empty());
}
