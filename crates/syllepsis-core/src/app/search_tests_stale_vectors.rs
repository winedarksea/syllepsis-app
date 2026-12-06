//! A note whose content changed since it was embedded must not rank through the vector lane of
//! the persisted SQLite search (the path the app's search actually uses).

use super::*;
use crate::app::commands::{create_note, update_note};
use crate::embeddings::repository::configured_model_fingerprint;
use crate::embeddings::{EmbeddingProvider, HashingEmbedder};
use crate::model::ObjectType;
use crate::storage::Book;

fn note_with(book: &Book, title: &str, body: &str) -> Note {
    let mut dto = create_note(book, ObjectType::Note, title, None).unwrap();
    dto.body = body.to_string();
    let id = update_note(book, dto).unwrap().id;
    book.store.read_note(&NoteId::parse(&id).unwrap()).unwrap()
}

fn full_note_embedding(book: &Book, note: &Note) -> Embedding {
    let fingerprint = configured_model_fingerprint(&book.config.embedding).unwrap();
    HashingEmbedder::new(fingerprint.dimensions)
        .embed_note_fields(note)
        .unwrap()
        .1
        .expect("a note with a body has a full-note embedding")
}

fn vector_lane_titles(book: &Book, query_embedding: &Embedding) -> Vec<String> {
    // A query with no lexical match, so any hit comes from the vector lane.
    search_with_query_embedding(
        book,
        &SearchCorpusCache::default(),
        "qqqzzzunmatched",
        &SearchFilter::default(),
        Some(query_embedding),
    )
    .unwrap()
    .hits
    .into_iter()
    .map(|hit| hit.title)
    .collect()
}

#[test]
fn a_stale_embedding_does_not_rank_through_the_persisted_vector_lane() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let target = note_with(&book, "Target", "orchard pruning schedule for apple trees");
    note_with(&book, "Other", "kitchen breaker panel wiring");
    let notes = book.store.read_all_notes().unwrap();
    crate::embeddings::repository::write_test_sidecars(&book, &notes);
    let target_embedding = full_note_embedding(&book, &target);
    assert!(
        vector_lane_titles(&book, &target_embedding).contains(&"Target".to_string()),
        "precondition: a fresh vector ranks through the vector lane"
    );

    // Edit the body without re-embedding: the sidecar no longer describes the note.
    let mut edited = target.clone();
    edited.body = "completely different text now".to_string();
    book.save_note(&edited).unwrap();

    assert!(
        !vector_lane_titles(&book, &target_embedding).contains(&"Target".to_string()),
        "a stale vector ranked the note through the SQLite vector lane"
    );
}

#[test]
fn diagnostics_list_unembedded_notes_as_awaiting_never_as_empty_and_skip_withheld_ones() {
    use crate::app::lifecycle::set_category_exclude_from_search;
    use crate::embeddings::AwaitingEmbeddingReason;

    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let embedded = note_with(&book, "Embedded", "orchard pruning");
    let unembedded = note_with(&book, "Unembedded", "written before the model change");
    let mut withheld = note_with(&book, "Withheld", "excluded through its category");
    withheld.categories = vec!["private".into()];
    book.save_note(&withheld).unwrap();
    set_category_exclude_from_search(&book, "private", true).unwrap();
    note_with(&book, "", "");
    crate::embeddings::repository::write_test_sidecars(&book, &[embedded]);

    let diagnostics = embedding_diagnostics(&book, &SearchCorpusCache::default()).unwrap();
    let awaiting: Vec<(String, AwaitingEmbeddingReason)> = diagnostics
        .awaiting_embedding
        .iter()
        .map(|note| (note.title.clone(), note.reason))
        .collect();
    assert_eq!(
        awaiting,
        vec![("Unembedded".to_string(), AwaitingEmbeddingReason::Missing)]
    );
    assert_eq!(diagnostics.empty_notes.len(), 1);
    assert!(diagnostics.empty_notes[0].title.is_empty());
    assert_ne!(diagnostics.empty_notes[0].note_id, unembedded.id.as_str());
}
