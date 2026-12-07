use super::*;
use crate::config::Config;
use crate::search::overlap_test_support::{body_of_paragraphs, embedded_corpus, test_note};
use crate::search::shingles::{ShingleIndex, ShingleSettings};
use crate::search::SemanticCorpus;

fn shingles_for(corpus: &SemanticCorpus, config: &Config) -> ShingleIndex {
    ShingleIndex::build(
        ShingleSettings::from_config(&config.overlap),
        corpus
            .notes()
            .iter()
            .map(|note| (note.id.ulid(), note.body.as_str())),
    )
}

#[test]
fn three_paragraphs_inside_a_thirty_paragraph_note_are_flagged_with_passages() {
    let config = Config::default();
    let long = test_note("Long", &body_of_paragraphs(0..30));
    let short = test_note("Short", &body_of_paragraphs([10, 11, 12]));
    let unrelated = test_note("Unrelated", &body_of_paragraphs(100..104));
    let corpus = embedded_corpus(vec![long.clone(), short.clone(), unrelated], &config);
    let shingles = shingles_for(&corpus, &config);
    let context = OverlapContext::new(&corpus, &shingles, &config.overlap);
    let positions = BookPositionIndex::default();

    let from_short = overlap_candidates(&context, &positions, short.id.as_str());
    assert_eq!(from_short.len(), 1, "{from_short:?}");
    let candidate = &from_short[0];
    assert_eq!(candidate.note_id, long.id.to_string());
    assert_eq!(candidate.direction, OverlapDirection::QueryInCandidate);
    assert!(candidate.score > 0.95, "{}", candidate.score);
    assert!(candidate.semantic_containment > 0.95);
    assert!(candidate.lexical_containment > 0.95);
    assert!(candidate.centroid_similarity < config.search.duplicate_similarity);
    assert_eq!(candidate.matches.len(), 3);
    let first = &candidate.matches[0];
    let long_body = &long.body;
    assert_eq!(
        &long_body[first.ranges[1].byte_start as usize..first.ranges[1].byte_end as usize],
        first.query_text,
        "the candidate range points at the same paragraph in the long note"
    );

    let from_long = overlap_candidates(&context, &positions, long.id.as_str());
    assert_eq!(from_long.len(), 1);
    assert_eq!(from_long[0].note_id, short.id.to_string());
    assert_eq!(from_long[0].direction, OverlapDirection::CandidateInQuery);
}

#[test]
fn identical_notes_are_mutual_and_unrelated_notes_are_not_candidates() {
    let config = Config::default();
    let first = test_note("First", &body_of_paragraphs(0..4));
    let copy = test_note("Copy", &body_of_paragraphs(0..4));
    let other = test_note("Other", &body_of_paragraphs(50..54));
    let corpus = embedded_corpus(vec![first.clone(), copy.clone(), other.clone()], &config);
    let shingles = shingles_for(&corpus, &config);
    let context = OverlapContext::new(&corpus, &shingles, &config.overlap);
    let found = overlap_candidates(&context, &BookPositionIndex::default(), first.id.as_str());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].direction, OverlapDirection::Mutual);
    assert!(
        overlap_candidates(&context, &BookPositionIndex::default(), other.id.as_str()).is_empty()
    );
    assert!(
        overlap_candidates(&context, &BookPositionIndex::default(), "note-missing-01").is_empty()
    );
}

#[test]
fn a_stale_out_of_range_or_mid_character_passage_is_dropped_not_sliced() {
    let config = Config::default();
    let long = test_note("Long", &body_of_paragraphs(0..6));
    let mut short = test_note("Short", &body_of_paragraphs([2, 3]));
    let mut corpus_notes = vec![long.clone(), short.clone()];
    corpus_notes.sort_by(|left, right| left.id.as_str().cmp(right.id.as_str()));
    let mut vectors: Vec<_> = corpus_notes
        .iter()
        .map(|note| crate::search::overlap_test_support::embedded_vectors(note, &config))
        .collect();
    // The body changes after the vectors were loaded: shorter, and starting with a multi-byte
    // character, so the stored ranges now overrun it or split a character.
    short.body = "é".to_string() + &short.body[..20];
    let short_index = corpus_notes
        .iter()
        .position(|note| note.id == short.id)
        .unwrap();
    corpus_notes[short_index] = short.clone();
    let passages = std::sync::Arc::make_mut(vectors[short_index].passages.as_mut().unwrap());
    passages.set_range(0, 1, 10);
    let corpus = SemanticCorpus::new(corpus_notes, vectors);
    let shingles = shingles_for(&corpus, &config);
    let context = OverlapContext::new(&corpus, &shingles, &config.overlap);
    assert!(
        context.passages[short_index].is_empty(),
        "no stored range fits the edited body"
    );
    // Querying either note must not panic; with no passages left there is nothing to slice.
    for candidate in overlap_candidates(&context, &BookPositionIndex::default(), long.id.as_str()) {
        assert!(candidate.matches.is_empty());
    }
    let _ = overlap_candidates(&context, &BookPositionIndex::default(), short.id.as_str());
}
