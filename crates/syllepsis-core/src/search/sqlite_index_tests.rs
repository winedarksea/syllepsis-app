//! Persisted index: rebuild, FTS and vector lanes, filters, facets, schema migration.

use super::*;
use crate::config::Config;
use crate::embeddings::HashingEmbedder;
use crate::model::{ClassificationKind, Note, ObjectType};
use crate::search::filter::SearchFilter;

fn note(title: &str, body: &str, cats: &[&str]) -> Note {
    let mut note = Note::new(ObjectType::Note, title, "syllepsis_001");
    note.body = body.to_string();
    note.categories = cats.iter().map(|c| c.to_string()).collect();
    note
}

fn engine_from(notes: Vec<Note>) -> SearchEngine {
    let config = Config::default();
    SearchEngine::build(
        notes,
        Box::new(HashingEmbedder::new(config.embedding.dimensions)),
        &config,
    )
}

fn engine() -> SearchEngine {
    engine_from(vec![
        note("Kitchen wiring", "breaker panel outlets", &["electrical"]),
        note("Garden", "compost roses soil", &["garden"]),
    ])
}

fn open_index(engine: &mut SearchEngine) -> (tempfile::TempDir, SqliteSearchIndex) {
    let dir = tempfile::tempdir().unwrap();
    let mut index = SqliteSearchIndex::open(dir.path()).unwrap();
    index.rebuild_from_engine(engine).unwrap();
    (dir, index)
}

#[test]
fn rebuild_persists_notes_vectors_and_fts_results() {
    let mut eng = engine();
    let (dir, index) = open_index(&mut eng);

    assert_eq!(index.persisted_note_count().unwrap(), 2);
    assert_eq!(index.vector_backend().unwrap(), "sqlite-blob-f32");
    let query_emb = eng.query_embedding("breaker panel");
    let results = index
        .search(
            &eng,
            "breaker panel",
            &SearchFilter::default(),
            Some(&query_emb),
        )
        .unwrap();
    assert_eq!(results.hits[0].title, "Kitchen wiring");
    assert!(results.facets.iter().any(|f| f.category == "electrical"));
    assert!(dir.path().join(SQLITE_SEARCH_DB).exists());
}

#[test]
fn vector_similarity_is_populated() {
    let mut eng = engine();
    let (_dir, index) = open_index(&mut eng);
    let query_emb = eng.query_embedding("breaker panel");
    let results = index
        .search(
            &eng,
            "breaker panel",
            &SearchFilter::default(),
            Some(&query_emb),
        )
        .unwrap();
    assert!(!results.hits.is_empty());
    // The top hit should have a non-zero vector_similarity when a matching embedding exists.
    assert!(
        results.hits[0].ranking_signals.vector_similarity > 0.0,
        "expected non-zero cosine similarity for a matching note"
    );
}

#[test]
fn length_filter_excludes_title_only_note() {
    // The tiebreaker only applies when RRF scores are equal; a title-only note can still
    // legitimately outscore a full note on exact/BM25 for a query matching its title exactly.
    // The correct user-facing lever is the length filter.
    let full = note(
        "Breaker panel wiring",
        "Install the breaker panel and run the outlets to each room. Use 20-amp breakers.",
        &["electrical"],
    );
    let title_only = note("Breaker panel", "", &["electrical"]);
    let mut eng = engine_from(vec![full, title_only]);
    let (_dir, index) = open_index(&mut eng);
    let query_emb = eng.query_embedding("breaker panel");

    // Without a length filter both appear.
    let all = index
        .search(
            &eng,
            "breaker panel",
            &SearchFilter::default(),
            Some(&query_emb),
        )
        .unwrap();
    assert_eq!(all.hits.len(), 2);

    // With min_body_len the title-only note is filtered out.
    let filter = SearchFilter {
        min_body_len: Some(10),
        ..Default::default()
    };
    let filtered = index
        .search(&eng, "breaker panel", &filter, Some(&query_emb))
        .unwrap();
    assert_eq!(filtered.hits.len(), 1);
    assert_eq!(filtered.hits[0].title, "Breaker panel wiring");
}

#[test]
fn updated_after_filter_narrows_hits() {
    use chrono::Utc;
    let mut notes = vec![
        note("Old note", "old content about breaker", &["electrical"]),
        note("New note", "new content about breaker", &["electrical"]),
    ];
    // Manually push the "New note" updated timestamp into the future.
    let future = Utc::now() + chrono::Duration::hours(1);
    notes[1].metadata.dates.updated = future;

    let mut eng = engine_from(notes);
    let (_dir, index) = open_index(&mut eng);
    let query_emb = eng.query_embedding("breaker");

    // Filter: only notes updated after "now" — should keep only the future-dated one.
    let filter = SearchFilter {
        updated_after: Some(Utc::now()),
        ..Default::default()
    };
    let results = index
        .search(&eng, "breaker", &filter, Some(&query_emb))
        .unwrap();
    assert_eq!(results.hits.len(), 1);
    assert_eq!(results.hits[0].title, "New note");
}

#[test]
fn starred_only_filter_narrows_hits() {
    let mut notes = vec![
        note("Regular note", "content about breaker", &["electrical"]),
        note(
            "Starred note",
            "more content about breaker",
            &["electrical"],
        ),
    ];
    notes[1].metadata.classification.starred = true;

    let mut eng = engine_from(notes);
    let (_dir, index) = open_index(&mut eng);
    let query_emb = eng.query_embedding("breaker");

    let filter = SearchFilter {
        starred_only: true,
        ..Default::default()
    };
    let results = index
        .search(&eng, "breaker", &filter, Some(&query_emb))
        .unwrap();
    assert_eq!(results.hits.len(), 1);
    assert_eq!(results.hits[0].title, "Starred note");
    assert!(results.hits[0].starred);
}

#[test]
fn classification_filter_narrows_hits() {
    let mut notes = vec![note("A note", "content about breaker", &["electrical"])];
    let mut todo = Note::new(ObjectType::Note, "A todo", "syllepsis_001");
    todo.metadata.classification.kind = ClassificationKind::Todo;
    todo.body = "todo content about breaker".into();
    todo.categories = vec!["electrical".into()];
    notes.push(todo);

    let mut eng = engine_from(notes);
    let (_dir, index) = open_index(&mut eng);
    let query_emb = eng.query_embedding("breaker");

    let filter = SearchFilter {
        classifications: vec![ClassificationKind::Todo],
        ..Default::default()
    };
    let results = index
        .search(&eng, "breaker", &filter, Some(&query_emb))
        .unwrap();
    assert_eq!(results.hits.len(), 1);
    assert_eq!(results.hits[0].object_type, ObjectType::Note);
    assert_eq!(results.hits[0].classification, ClassificationKind::Todo);
}

#[test]
fn length_filter_narrows_hits() {
    let notes = vec![
        note("Short note", "breaker", &["electrical"]),
        note(
            "Long note",
            &"breaker panel wiring outlet ".repeat(20),
            &["electrical"],
        ),
    ];
    let mut eng = engine_from(notes);
    let (_dir, index) = open_index(&mut eng);
    let query_emb = eng.query_embedding("breaker");

    let filter = SearchFilter {
        min_body_len: Some(50),
        ..Default::default()
    };
    let results = index
        .search(&eng, "breaker", &filter, Some(&query_emb))
        .unwrap();
    assert_eq!(results.hits.len(), 1);
    assert_eq!(results.hits[0].title, "Long note");
}

#[test]
fn facets_remain_full_under_active_filter() {
    // Both notes must match the query so they both appear in the fused (unfiltered) set.
    // A category filter then narrows hits but facets should still include the filtered category.
    let notes = vec![
        note(
            "Electrical note",
            "the breaker panel has outlets",
            &["electrical"],
        ),
        note(
            "Garden note",
            "the garden has compost and roses",
            &["garden"],
        ),
    ];
    let mut eng = engine_from(notes);
    let (_dir, index) = open_index(&mut eng);

    // "the" appears in both note bodies → both land in the fused set.
    let filter = SearchFilter {
        categories: vec!["electrical".into()],
        ..Default::default()
    };
    let results = index.search(&eng, "the", &filter, None).unwrap();
    // Filtered hits contain only electrical.
    assert!(results
        .hits
        .iter()
        .all(|h| h.categories.contains(&"electrical".into())));
    // But facets are from the unfiltered set, so both categories appear.
    assert!(
        results.facets.iter().any(|f| f.category == "garden"),
        "garden facet should appear even when filtered to electrical"
    );
    assert!(results.facets.iter().any(|f| f.category == "electrical"));
}

#[test]
fn schema_v1_is_rebuilt_for_blob_vectors() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(SQLITE_SEARCH_DB);
    let connection = Connection::open(&path).unwrap();
    connection
        .execute_batch(
            "
            CREATE TABLE search_meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
            INSERT INTO search_meta VALUES ('schema_version', '1');
            CREATE TABLE note_vectors(
                note_index INTEGER,
                part_index INTEGER,
                dim INTEGER,
                vector_json TEXT
            );
            ",
        )
        .unwrap();
    drop(connection);

    let index = SqliteSearchIndex::open(dir.path()).unwrap();
    assert_eq!(index.vector_backend().unwrap(), "sqlite-blob-f32");
    let column: String = index
        .conn
        .query_row(
            "SELECT name FROM pragma_table_info('note_vectors') WHERE name = 'vector_blob'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(column, "vector_blob");
}

#[test]
fn persisted_vector_ranking_keeps_each_notes_best_part_once() {
    // Multi-chunk bodies store several vector rows per note; the merge must keep one entry per
    // note with its best part, matching the in-memory ranking.
    let mut eng = engine_from(vec![
        note(
            "Long kitchen note",
            &"breaker panel outlets wiring circuit ".repeat(200),
            &["electrical"],
        ),
        note(
            "Garden",
            &"compost roses soil watering ".repeat(200),
            &["garden"],
        ),
    ]);
    assert!(eng.vectors().iter().all(|vectors| vectors.parts.len() > 2));
    let (_dir, index) = open_index(&mut eng);
    let query = eng.query_embedding("breaker panel");
    let persisted = index.vector_ranked_indices(&query).unwrap();
    let in_memory = eng.vector_ranking_embedding(&query);
    assert_eq!(persisted.len(), in_memory.len());
    for ((persisted_index, persisted_score), (memory_index, memory_score)) in
        persisted.iter().zip(&in_memory)
    {
        assert_eq!(persisted_index, memory_index);
        assert!((persisted_score - memory_score).abs() < 1e-5);
    }
}
