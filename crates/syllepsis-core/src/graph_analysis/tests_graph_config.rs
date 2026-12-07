//! Graph layout settings come from `book.config.graph`, and changing one invalidates the cached
//! corpus (its fingerprint) so a stale layout is never reused.

use super::*;
use crate::model::ObjectType;
use crate::storage::Book;

fn book_with_four_garden_notes() -> (tempfile::TempDir, Book) {
    let directory = tempfile::tempdir().unwrap();
    let book = Book::create(directory.path(), "Graph config").unwrap();
    for (title, body) in [
        ("Compost A", "compost soil greens browns garden"),
        ("Compost B", "garden compost pile soil watering"),
        ("Compost C", "soil garden compost worms greens"),
        ("Compost D", "garden soil compost browns leaves"),
    ] {
        let mut note = book.new_note(ObjectType::Note, title).unwrap();
        note.body = body.into();
        note.categories = vec!["garden".into()];
        book.save_note(&note).unwrap();
    }
    let notes = book.store.read_all_notes().unwrap();
    crate::embeddings::repository::write_test_sidecars(&book, &notes);
    (directory, book)
}

#[test]
fn corpus_fingerprint_changes_with_any_graph_layout_setting_but_not_unknown_keys() {
    let (_directory, mut book) = book_with_four_garden_notes();
    let initial = current_corpus_fingerprint(&book).unwrap();

    book.config
        .graph
        .extra
        .insert("future_knob".into(), serde_yaml::Value::from(3));
    assert_eq!(initial, current_corpus_fingerprint(&book).unwrap());

    book.config.graph.semantic_layout.umap_epochs += 1;
    let with_semantic_change = current_corpus_fingerprint(&book).unwrap();
    assert_ne!(initial, with_semantic_change);

    book.config.graph.timeline_layout.maximum_axis_ticks += 1;
    let with_timeline_change = current_corpus_fingerprint(&book).unwrap();
    assert_ne!(with_semantic_change, with_timeline_change);

    book.config.graph.unembedded_note_placement.peer_offset += 0.01;
    assert_ne!(
        with_timeline_change,
        current_corpus_fingerprint(&book).unwrap()
    );
}

#[test]
fn semantic_edges_per_note_follow_the_configured_maximum() {
    let (_directory, mut book) = book_with_four_garden_notes();
    let request = GraphAnalysisRequest {
        mode: GraphMode::Categories,
        ..GraphAnalysisRequest::default()
    };
    let default_edges = SemanticGraphCorpus::build(&book)
        .unwrap()
        .analyze(&request)
        .unwrap()
        .semantic_edges;
    assert_eq!(default_edges.len(), 6, "four similar notes link every pair");

    book.config
        .graph
        .semantic_layout
        .maximum_semantic_edges_per_note = 1;
    let limited_edges = SemanticGraphCorpus::build(&book)
        .unwrap()
        .analyze(&request)
        .unwrap()
        .semantic_edges;
    assert!(
        limited_edges.len() <= 4,
        "one edge per note before pair dedup: {limited_edges:?}"
    );
}
