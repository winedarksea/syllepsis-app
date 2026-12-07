use super::*;
use crate::search::overlap_test_support::{body_of_paragraphs, distinct_paragraph};

fn settings() -> ShingleSettings {
    ShingleSettings::from_config(&OverlapConfig::default())
}

#[test]
fn a_copied_paragraph_is_fully_contained_in_the_longer_note() {
    let long_body = body_of_paragraphs(0..30);
    let short_body = body_of_paragraphs([4, 5, 6]);
    let index = ShingleIndex::build(
        settings(),
        [("long", long_body.as_str()), ("short", short_body.as_str())],
    );
    let minimum = OverlapConfig::default().minimum_sampled_shingles;
    assert_eq!(index.containment("short", "long", minimum), 1.0);
    let reverse = index.containment("long", "short", minimum);
    assert!(
        reverse < 0.2,
        "the long note is mostly elsewhere: {reverse}"
    );
    assert!(index.co_posting_counts("short")["long"] >= 2);
}

#[test]
fn sampling_and_normalization_ignore_case_punctuation_and_comments() {
    let paragraph = distinct_paragraph(7);
    let shouted = format!(
        "{}!! %%a private aside%%",
        paragraph.to_uppercase().replace(' ', ", ")
    );
    assert_eq!(
        sampled_shingles(&paragraph, settings()),
        sampled_shingles(&shouted, settings())
    );
    assert!(!sampled_shingles(&paragraph, settings()).is_empty());
}

#[test]
fn updating_a_note_replaces_its_shingles_and_removal_clears_postings() {
    let mut index = ShingleIndex::build(
        settings(),
        [
            ("a", distinct_paragraph(1).as_str()),
            ("b", distinct_paragraph(1).as_str()),
        ],
    );
    assert!(index.co_posting_counts("a").contains_key("b"));
    index.upsert_note("b", &distinct_paragraph(2));
    assert!(!index.co_posting_counts("a").contains_key("b"));
    index.remove_note("a");
    assert!(!index.contains_note("a"));
    assert!(index.co_posting_counts("b").is_empty());
}

#[test]
fn shingles_above_the_document_frequency_cap_are_ignored() {
    let cfg = OverlapConfig {
        shingle_max_document_frequency: 2,
        ..OverlapConfig::default()
    };
    let boilerplate = distinct_paragraph(9);
    let index = ShingleIndex::build(
        ShingleSettings::from_config(&cfg),
        [
            ("a", boilerplate.as_str()),
            ("b", boilerplate.as_str()),
            ("c", boilerplate.as_str()),
        ],
    );
    assert!(index.informative_shingles("a").is_empty());
    assert_eq!(index.containment("a", "b", 1), 0.0);
}

#[test]
fn upsert_and_remove_report_shingles_crossing_the_frequency_cap() {
    let cfg = OverlapConfig {
        shingle_max_document_frequency: 2,
        ..OverlapConfig::default()
    };
    let shared = distinct_paragraph(3);
    let mut index = ShingleIndex::build(
        ShingleSettings::from_config(&cfg),
        [("a", shared.as_str()), ("b", shared.as_str())],
    );
    let crossed_up = index.upsert_note("c", &shared);
    assert_eq!(crossed_up, sampled_shingles(&shared, index.settings()));
    let mut holders: Vec<&str> = index.holders_of(crossed_up[0]).collect();
    holders.sort();
    assert_eq!(holders, ["a", "b", "c"]);
    assert_eq!(
        index.remove_note("c"),
        crossed_up,
        "falling back to the cap crosses too"
    );
    assert!(index.upsert_note("d", &distinct_paragraph(4)).is_empty());
}

#[test]
fn outside_text_containment_finds_the_note_holding_a_copied_paragraph() {
    let long_body = body_of_paragraphs(0..30);
    let other_body = body_of_paragraphs(100..110);
    let index = ShingleIndex::build(
        settings(),
        [("long", long_body.as_str()), ("other", other_body.as_str())],
    );
    let cfg = OverlapConfig::default();
    let item = body_of_paragraphs([12, 13]);
    let found = index.containment_of_outside_text(
        &item,
        cfg.minimum_sampled_shingles,
        cfg.minimum_shared_shingles,
    );
    assert_eq!(found, vec![("long", 1.0)]);
    // Too short to judge lexically: nothing, rather than a noisy fraction.
    assert!(index
        .containment_of_outside_text("a few words", cfg.minimum_sampled_shingles, 1)
        .is_empty());
}
