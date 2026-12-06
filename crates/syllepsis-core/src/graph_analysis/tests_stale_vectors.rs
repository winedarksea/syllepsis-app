//! A note edited since it was embedded must not place or link through its old vector.

use super::*;
use crate::model::ObjectType;
use crate::storage::Book;

#[test]
fn a_note_with_a_stale_embedding_has_no_semantic_signal_or_edges() {
    let directory = tempfile::tempdir().unwrap();
    let book = Book::create(directory.path(), "Graph analysis").unwrap();
    for (title, body) in [
        ("Compost A", "compost soil greens browns garden"),
        ("Compost B", "garden compost pile soil watering"),
    ] {
        let mut note = book.new_note(ObjectType::Note, title).unwrap();
        note.body = body.into();
        book.save_note(&note).unwrap();
    }
    let notes = book.store.read_all_notes().unwrap();
    crate::embeddings::repository::write_test_sidecars(&book, &notes);
    let fresh_result = SemanticGraphCorpus::build(&book)
        .unwrap()
        .analyze(&GraphAnalysisRequest::default())
        .unwrap();
    assert!(
        !fresh_result.semantic_edges.is_empty(),
        "precondition: fresh vectors link the two compost notes"
    );

    let mut edited = notes
        .iter()
        .find(|note| note.title == "Compost B")
        .unwrap()
        .clone();
    edited.body = "an entirely rewritten body about tax filing".into();
    book.save_note(&edited).unwrap();

    let result = SemanticGraphCorpus::build(&book)
        .unwrap()
        .analyze(&GraphAnalysisRequest::default())
        .unwrap();
    let edited_node = result
        .nodes
        .iter()
        .find(|node| node.id == edited.id.as_str())
        .unwrap();
    assert!(edited_node.no_semantic_signal);
    assert!(
        result.semantic_edges.is_empty(),
        "{:?}",
        result.semantic_edges
    );
}
