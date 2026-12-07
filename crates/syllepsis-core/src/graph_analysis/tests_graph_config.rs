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
    let with_placement_change = current_corpus_fingerprint(&book).unwrap();
    assert_ne!(with_timeline_change, with_placement_change);

    book.config.graph.automatic_layout.maximum_theme_count += 1;
    let with_automatic_change = current_corpus_fingerprint(&book).unwrap();
    assert_ne!(with_placement_change, with_automatic_change);

    book.config.graph.layout_geometry.cluster_island_ring_radius += 0.01;
    assert_ne!(
        with_automatic_change,
        current_corpus_fingerprint(&book).unwrap()
    );
}

#[test]
fn a_hand_edited_hostile_graph_config_neither_panics_nor_stalls_any_mode() {
    let (_directory, mut book) = book_with_four_garden_notes();
    let graph = &mut book.config.graph;
    graph.semantic_layout.umap_epochs = 1_000_000_000;
    graph.semantic_layout.minimum_umap_neighbors = 400;
    graph.semantic_layout.maximum_umap_neighbors = 3;
    graph.semantic_layout.minimum_hdbscan_cluster_size = 0;
    graph.automatic_layout.pillars_minimum_neighbors = 90;
    graph.automatic_layout.pillars_maximum_neighbors = 0;
    graph.timeline_layout.axis_padding_buckets_before = 1_000_000_000;
    graph.timeline_layout.maximum_axis_ticks = 0;
    graph.timeline_layout.minimum_lane_gap_axis_divisor = 0;
    graph.timeline_layout.focus_start_percentile = -1.0;
    graph.timeline_layout.focus_end_percentile = 5.0;
    let corpus = SemanticGraphCorpus::build(&book).unwrap();
    for mode in [
        GraphMode::Categories,
        GraphMode::Pillars,
        GraphMode::Communities,
        GraphMode::Density,
        GraphMode::Timeline,
        GraphMode::Kanban,
    ] {
        for automatic_cluster_defaults in [true, false] {
            let result = corpus
                .analyze(&GraphAnalysisRequest {
                    mode,
                    automatic_cluster_defaults,
                    timeline_range_end_date: Some(TimelineDateField::Updated),
                    ..GraphAnalysisRequest::default()
                })
                .unwrap();
            assert_eq!(result.nodes.len(), 4, "{mode:?}");
        }
    }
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
