//! Regression tests for stale-vector exclusion from ranking, related notes, and diagnostics.

use super::*;
use crate::embeddings::Embedding;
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
    NoteVectors {
        note_id: note.id.clone(),
        centroid: vector.clone(),
        parts: vec![vector.clone()],
        summary: None,
        full_note: Some(vector),
        stale,
    }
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
}
