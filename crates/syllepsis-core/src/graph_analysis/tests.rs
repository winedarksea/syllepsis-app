use super::*;
use crate::model::{ClassificationKind, NoteStatus, ObjectType, Priority};
use crate::storage::Book;

pub(super) fn test_book() -> (tempfile::TempDir, Book) {
    let directory = tempfile::tempdir().unwrap();
    let book = Book::create(directory.path(), "Graph analysis").unwrap();
    (directory, book)
}

fn add_note(book: &Book, title: &str, body: &str, category: &str) -> String {
    let mut note = book.new_note(ObjectType::Note, title).unwrap();
    note.body = body.into();
    note.categories = vec![category.into()];
    book.save_note(&note).unwrap();
    note.id.to_string()
}

#[test]
fn hidden_notes_are_excluded_from_the_corpus() {
    let (_directory, book) = test_book();
    add_note(&book, "Visible", "garden compost soil", "garden");
    let mut hidden = book.new_note(ObjectType::Note, "Hidden").unwrap();
    hidden.body = "private electrical breaker".into();
    hidden.metadata.lifecycle.hidden = true;
    book.save_note(&hidden).unwrap();

    let corpus = SemanticGraphCorpus::build(&book).unwrap();
    let result = corpus.analyze(&GraphAnalysisRequest::default()).unwrap();

    assert_eq!(result.nodes.len(), 1);
    assert_eq!(result.nodes[0].title, "Visible");
}

#[test]
fn link_edges_join_visible_notes_once_whichever_way_they_link() {
    let (_directory, book) = test_book();
    let link = |id: &str| format!("See [it](syllepsis://note/{id}).");
    let mut hidden = book.new_note(ObjectType::Note, "Hidden").unwrap();
    hidden.metadata.lifecycle.hidden = true;
    book.save_note(&hidden).unwrap();
    let method = add_note(&book, "Method", "Compare responses.", "methods");
    let plan = add_note(
        &book,
        "Plan",
        &format!("{} {}", link(&method), link(hidden.id.as_str())),
        "methods",
    );
    let mut method_note = book
        .store
        .read_note(&crate::id::NoteId::parse(&method).unwrap())
        .unwrap();
    method_note.body = format!("{} {}", link(&plan), link(&method));
    book.save_note(&method_note).unwrap();

    let corpus = SemanticGraphCorpus::build(&book).unwrap();
    let edges = corpus
        .analyze(&GraphAnalysisRequest::default())
        .unwrap()
        .link_edges;

    assert_eq!(edges.len(), 1, "{edges:?}");
    let joined = [edges[0].source.as_str(), edges[0].target.as_str()];
    assert!(joined.contains(&method.as_str()) && joined.contains(&plan.as_str()));
}

#[test]
fn category_mode_nodes_carry_workflow_metadata() {
    let (_directory, book) = test_book();
    let mut note = book.new_note(ObjectType::Note, "Board task").unwrap();
    note.summary = "Small board card".into();
    note.categories = vec!["work".into()];
    note.metadata.status = Some(NoteStatus::Deferred);
    note.metadata.classification.kind = ClassificationKind::Todo;
    note.metadata.classification.priority = Priority::Core;
    note.metadata.classification.starred = true;
    book.save_note(&note).unwrap();

    let corpus = SemanticGraphCorpus::build(&book).unwrap();
    let result = corpus
        .analyze(&GraphAnalysisRequest {
            mode: GraphMode::Categories,
            ..Default::default()
        })
        .unwrap();

    assert_eq!(result.mode, GraphMode::Categories);
    assert_eq!(result.nodes.len(), 1);
    let node = &result.nodes[0];
    assert_eq!(node.title, "Board task");
    assert_eq!(node.summary, "Small board card");
    assert_eq!(node.status, Some(NoteStatus::Deferred));
    assert_eq!(node.classification, ClassificationKind::Todo);
    assert_eq!(node.priority, Priority::Core);
    assert!(node.starred);
}

#[test]
fn untitled_graph_node_carries_its_first_plain_body_line() {
    let (_directory, book) = test_book();
    let mut note = book.new_note(ObjectType::Note, "").unwrap();
    note.body = "\n- [ ] Call the **plumber** ||secret||\nsecond line".into();
    note.metadata.classification.kind = ClassificationKind::Todo;
    book.save_note(&note).unwrap();

    let corpus = SemanticGraphCorpus::build(&book).unwrap();
    let result = corpus
        .analyze(&GraphAnalysisRequest {
            mode: GraphMode::Categories,
            ..Default::default()
        })
        .unwrap();

    let node = &result.nodes[0];
    assert_eq!(node.title, "(untitled)");
    // Markdown is stripped and the cloze answer stays hidden.
    assert!(
        node.body_first_line.contains("Call the plumber"),
        "{}",
        node.body_first_line
    );
    assert!(!node.body_first_line.contains("secret"));
    assert!(!node.body_first_line.contains("second line"));
}

#[test]
fn corpus_fingerprint_changes_when_note_content_changes() {
    let (_directory, book) = test_book();
    let id = add_note(&book, "Draft", "first body", "writing");
    let first = current_corpus_fingerprint(&book).unwrap();
    let note_id = crate::id::NoteId::parse(&id).unwrap();
    let mut note = book.store.read_note(&note_id).unwrap();
    note.body = "second body".into();
    book.save_note(&note).unwrap();
    let second = current_corpus_fingerprint(&book).unwrap();
    assert_ne!(first, second);
}

#[test]
fn corpus_fingerprint_changes_with_relationship_and_embedding_configuration() {
    let (_directory, mut book) = test_book();
    let first_id = add_note(&book, "First", "alpha beta", "one");
    let second_id = add_note(&book, "Second", "beta gamma", "two");
    let initial = current_corpus_fingerprint(&book).unwrap();

    let mut second = book
        .store
        .read_note(&crate::id::NoteId::parse(&second_id).unwrap())
        .unwrap();
    second.prior = Some(crate::model::PriorEdge::follows(
        crate::id::NoteId::parse(&first_id).unwrap(),
        crate::model::PriorKind::NewParagraph,
    ));
    book.save_note(&second).unwrap();
    let with_relationship = current_corpus_fingerprint(&book).unwrap();
    assert_ne!(initial, with_relationship);

    book.config.embedding.dimensions += 1;
    let with_embedding_change = current_corpus_fingerprint(&book).unwrap();
    assert_ne!(with_relationship, with_embedding_change);
}

#[test]
fn every_mode_returns_nodes_edges_and_finite_coordinates() {
    let (_directory, book) = test_book();
    for index in 0..8 {
        let (body, category) = if index < 4 {
            ("garden soil compost flowers", "garden")
        } else {
            ("electrical breaker circuit wiring", "electrical")
        };
        add_note(&book, &format!("Note {index}"), body, category);
    }
    let notes = book.store.read_all_notes().unwrap();
    crate::embeddings::repository::write_test_sidecars(&book, &notes);
    let corpus = SemanticGraphCorpus::build(&book).unwrap();

    for mode in [
        GraphMode::Categories,
        GraphMode::Pillars,
        GraphMode::Communities,
        GraphMode::Density,
    ] {
        let result = corpus
            .analyze(&GraphAnalysisRequest {
                mode,
                umap_neighbors: 3,
                kmeans_k: 2,
                louvain_resolution: 1.0,
                hdbscan_min_cluster_size: 2,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(result.nodes.len(), 8);
        assert!(result
            .nodes
            .iter()
            .all(|node| node.x.is_finite() && node.y.is_finite()));
        assert!(result.nodes.iter().all(|node| node.timeline_date.is_none()));
        assert!(serde_json::to_value(&result.nodes[0])
            .unwrap()
            .get("timeline_date")
            .is_none());
        assert!(!result.semantic_edges.is_empty());
    }
}

#[test]
fn empty_notes_are_marked_as_having_no_semantic_signal() {
    let (_directory, book) = test_book();
    book.new_note(ObjectType::Note, "").unwrap();
    let corpus = SemanticGraphCorpus::build(&book).unwrap();
    let result = corpus.analyze(&GraphAnalysisRequest::default()).unwrap();
    assert_eq!(result.summary.no_signal_count, 1);
    assert!(result.nodes[0].no_semantic_signal);
}

#[test]
fn request_and_result_shapes_serialize() {
    let request_json = serde_json::to_string(&GraphAnalysisRequest::default()).unwrap();
    assert!(request_json.contains("\"mode\":\"categories\""));
    assert!(request_json.contains("\"automatic_cluster_defaults\":true"));
    assert!(request_json.contains("\"timeline_primary_date\":\"created\""));
    assert!(request_json.contains("\"timeline_range_end_date\":null"));

    let result = empty_result(GraphMode::Density, "hashing-bow");
    let result_json = serde_json::to_string(&result).unwrap();
    assert!(result_json.contains("\"semantic\":false"));
    // `timeline` is None for non-timeline modes and skipped.
    assert!(!result_json.contains("\"timeline\""));
}

#[test]
fn cluster_modes_use_a_two_dimensional_category_fallback_until_embeddings_are_complete() {
    let (_directory, book) = test_book();
    for index in 0..9 {
        let category = if index < 3 {
            "garden"
        } else if index < 6 {
            "electrical"
        } else {
            "writing"
        };
        add_note(
            &book,
            &format!("Note {index}"),
            "embedding pending",
            category,
        );
    }

    let corpus = SemanticGraphCorpus::build(&book).unwrap();
    let result = corpus
        .analyze(&GraphAnalysisRequest {
            mode: GraphMode::Communities,
            ..Default::default()
        })
        .unwrap();

    assert!(!result.provider.semantic);
    assert_eq!(result.summary.embedded_note_count, 0);
    assert_eq!(result.summary.no_signal_count, 9);
    assert_eq!(result.summary.cluster_count, 3);
    let distinct_x: HashSet<i32> = result
        .nodes
        .iter()
        .map(|node| (node.x * 1_000.0).round() as i32)
        .collect();
    let distinct_y: HashSet<i32> = result
        .nodes
        .iter()
        .map(|node| (node.y * 1_000.0).round() as i32)
        .collect();
    assert!(distinct_x.len() > 2, "fallback must not collapse to a line");
    assert!(distinct_y.len() > 2, "fallback must not collapse to a line");
}
