//! Regression tests for embedding status in ranking, related notes, and diagnostics.

use super::*;
use crate::embeddings::{AwaitingEmbeddingReason, CentroidSource, Embedding, NoteEmbeddingStatus};
use crate::model::ObjectType;

fn note_with_body(title: &str, body: &str) -> Note {
    let mut note = Note::new(ObjectType::Note, title, "syllepsis_001");
    note.body = body.to_string();
    note
}

fn unit_vector(dimensions: usize, index: usize) -> Embedding {
    let mut values = vec![0.0; dimensions];
    values[index] = 1.0;
    Embedding::new(values)
}

fn vectors_for(note: &Note, vector: Embedding, stale: bool) -> NoteVectors {
    if stale {
        return NoteVectors::without_signal(
            note,
            vector.len(),
            NoteEmbeddingStatus::Awaiting(AwaitingEmbeddingReason::Stale),
        );
    }
    NoteVectors {
        note_id: note.id.clone(),
        centroid: vector.clone(),
        parts: vec![vector.clone()],
        summary: None,
        full_note: Some(vector),
        image: None,
        passages: Some(std::sync::Arc::new(
            crate::embeddings::PassageVectors::with_capacity(0, 0),
        )),
        status: NoteEmbeddingStatus::Embedded {
            centroid_source: CentroidSource::FullNote,
            passages_fresh: true,
        },
    }
}

/// A unit vector at `cosine` to `unit_vector(dimensions, 0)`.
fn vector_at_cosine(dimensions: usize, cosine: f32) -> Embedding {
    let mut values = vec![0.0; dimensions];
    values[0] = cosine;
    values[1] = (1.0 - cosine * cosine).sqrt();
    Embedding::new(values)
}

#[test]
fn snippet_with_case_expanding_characters_does_not_panic() {
    // "İ" lowercases to two chars ("i" + combining dot), so lowercased char offsets run past the
    // end of the original text; the snippet must still window over the original characters.
    let body = "İ".repeat(300) + " needle at the end";
    let excerpt = snippet(&body, "needle");
    assert!(excerpt.contains("needle"), "excerpt was {excerpt:?}");
}

#[test]
fn stale_vectors_are_excluded_from_vector_ranking_related_and_diagnostics() {
    let config = Config::default();
    let fresh = note_with_body("Fresh", "alpha");
    let stale = note_with_body("Stale", "beta");
    let vectors = vec![
        vectors_for(&fresh, unit_vector(4, 0), false),
        vectors_for(&stale, unit_vector(4, 0), true),
    ];
    let engine =
        SearchEngine::build_from_vectors(vec![fresh.clone(), stale.clone()], vectors, &config);

    let ranked = engine.vector_ranking_embedding(&unit_vector(4, 0));
    assert_eq!(ranked.iter().map(|(i, _)| *i).collect::<Vec<_>>(), vec![0]);

    assert!(engine.related(fresh.id.as_str()).is_empty());
    assert!(engine.related(stale.id.as_str()).is_empty());
    let diagnostics = engine.diagnostics();
    assert!(diagnostics.duplicates.is_empty());
    // A stale note is awaiting re-embedding, not empty.
    assert!(diagnostics.empty_notes.is_empty());
    assert_eq!(
        diagnostics.awaiting_embedding,
        vec![crate::search::AwaitingEmbeddingNote {
            note_id: stale.id.to_string(),
            title: "Stale".into(),
            reason: AwaitingEmbeddingReason::Stale,
        }]
    );
}

#[test]
fn empty_notes_are_decided_by_text_and_missing_vectors_are_awaiting() {
    let config = Config::default();
    let mut blank = note_with_body("", "   ");
    blank.title.clear();
    let unembedded = note_with_body("Has text", "but no sidecar yet");
    let vectors = vec![
        NoteVectors::without_signal(&blank, 4, NoteEmbeddingStatus::NoText),
        NoteVectors::without_signal(
            &unembedded,
            4,
            NoteEmbeddingStatus::Awaiting(AwaitingEmbeddingReason::Missing),
        ),
    ];
    let engine =
        SearchEngine::build_from_vectors(vec![blank.clone(), unembedded.clone()], vectors, &config);
    let diagnostics = engine.diagnostics();
    assert_eq!(
        diagnostics
            .empty_notes
            .iter()
            .map(|note| note.note_id.clone())
            .collect::<Vec<_>>(),
        vec![blank.id.to_string()]
    );
    assert_eq!(diagnostics.awaiting_embedding.len(), 1);
    assert_eq!(
        diagnostics.awaiting_embedding[0].note_id,
        unembedded.id.as_str()
    );
    assert_eq!(
        diagnostics.awaiting_embedding[0].reason,
        AwaitingEmbeddingReason::Missing
    );
}

#[test]
fn related_ranks_by_boosted_score_but_reports_raw_cosine_and_drops_weak_neighbors() {
    let mut config = Config::default();
    config.search.related_minimum_similarity = 0.5;
    config.search.category_upweight = 1.25;
    let mut target = note_with_body("Target", "a");
    target.categories = vec!["garden".into()];
    let mut same_category = note_with_body("Same category", "b");
    same_category.categories = vec!["garden".into()];
    let other_category = note_with_body("Other category", "c");
    let mut weak_same_category = note_with_body("Weak", "d");
    weak_same_category.categories = vec!["garden".into()];
    let notes = vec![
        target.clone(),
        same_category.clone(),
        other_category.clone(),
        weak_same_category.clone(),
    ];
    let vectors = vec![
        vectors_for(&target, unit_vector(4, 0), false),
        vectors_for(&same_category, vector_at_cosine(4, 0.7), false),
        vectors_for(&other_category, vector_at_cosine(4, 0.8), false),
        // Boosted it would be 0.5, but its raw cosine is under the floor.
        vectors_for(&weak_same_category, vector_at_cosine(4, 0.4), false),
    ];
    let engine = SearchEngine::build_from_vectors(notes, vectors, &config);

    let related = engine.related(target.id.as_str());
    let titles: Vec<&str> = related.iter().map(|note| note.title.as_str()).collect();
    assert_eq!(titles, vec!["Same category", "Other category"]);
    assert!((related[0].similarity - 0.875).abs() < 1e-4);
    assert!((related[0].raw_similarity - 0.7).abs() < 1e-4);
    assert!((related[1].raw_similarity - 0.8).abs() < 1e-4);
}

#[test]
fn a_summary_centroid_keeps_a_body_edited_note_in_related() {
    let config = Config::default();
    let target = note_with_body("Target", "a");
    let edited = note_with_body("Edited", "b");
    let mut edited_vectors = vectors_for(&edited, unit_vector(4, 0), false);
    edited_vectors.status = NoteEmbeddingStatus::Embedded {
        centroid_source: CentroidSource::Summary,
        passages_fresh: false,
    };
    let vectors = vec![
        vectors_for(&target, unit_vector(4, 0), false),
        edited_vectors,
    ];
    let engine = SearchEngine::build_from_vectors(vec![target.clone(), edited], vectors, &config);
    assert_eq!(engine.related(target.id.as_str())[0].title, "Edited");
}
