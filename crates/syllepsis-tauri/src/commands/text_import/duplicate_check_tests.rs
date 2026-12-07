//! The import duplicate check command: lexical-only without a models folder (and says so), the
//! query embedding runs with the book lock released, an embedder failure is reported, and a note
//! hidden while the check runs is never shown.

use super::*;
use crate::book_lock::lock_book;
use crate::commands::text_import::ImportDuplicateCheckScope;
use syllepsis_core::app::lifecycle::set_note_hidden;
use syllepsis_core::embeddings::{EmbeddingProvider, HashingEmbedder};
use syllepsis_core::model::{Note, ObjectType};
use syllepsis_core::search::import_duplicates::ImportSemanticCoverage;
use syllepsis_core::storage::Book;

/// Paragraphs of 40 words that share no vocabulary across seeds.
fn paragraphs(seed: usize, count: usize) -> Vec<String> {
    (0..count)
        .map(|paragraph| {
            (0..40)
                .map(|word| format!("w{seed}x{paragraph}y{word}"))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

fn open_book_with_long_note(state: &AppState, with_models_root: bool) -> (tempfile::TempDir, Note) {
    let dir = tempfile::tempdir().unwrap();
    let mut book = Book::create(dir.path().join("book"), "Import check").unwrap();
    if with_models_root {
        book = book.with_models_root(dir.path().join("models"));
    }
    let mut long = book.new_note(ObjectType::Note, "Long").unwrap();
    long.body = paragraphs(1, 8).join("\n\n");
    book.save_note(&long).unwrap();
    *lock_book(&state.book) = Some(book);
    (dir, long)
}

fn pasted_item() -> ImportDuplicateCheckItem {
    ImportDuplicateCheckItem {
        item_key: "1:0".into(),
        title: "Pasted".into(),
        body: paragraphs(1, 8)[2..5].join("\n\n"),
    }
}

#[test]
fn without_a_models_folder_the_check_is_lexical_and_says_so() {
    let state = AppState::new();
    let (_dir, long) = open_book_with_long_note(&state, false);

    let report = check_text_import_duplicates_off_lock(
        &state,
        vec![pasted_item()],
        || true,
        |_, _, _| panic!("no query is embedded without a models folder"),
    )
    .unwrap();

    assert_eq!(report.items[0].matches.len(), 1);
    assert_eq!(report.items[0].matches[0].note_id, long.id.to_string());
    assert_eq!(report.items[0].matches[0].title, "Long");
    assert_eq!(
        report.items[0].semantic_coverage,
        ImportSemanticCoverage::Unavailable
    );
    assert_eq!(
        report.semantic_unavailable_reason.as_deref(),
        Some(NO_EMBEDDING_MODEL_REASON)
    );
}

#[test]
fn an_embedder_failure_is_reported_and_the_lexical_matches_remain() {
    let state = AppState::new();
    let (_dir, _long) = open_book_with_long_note(&state, true);

    let report = check_text_import_duplicates_off_lock(
        &state,
        vec![pasted_item()],
        || true,
        |_, _, _| Err("embedding model not downloaded".to_string()),
    )
    .unwrap();

    assert_eq!(report.items[0].matches.len(), 1);
    assert_eq!(
        report.items[0].semantic_coverage,
        ImportSemanticCoverage::Unavailable
    );
    assert_eq!(
        report.semantic_unavailable_reason.as_deref(),
        Some("embedding model not downloaded")
    );
}

#[test]
fn the_query_embeds_unlocked_and_a_note_hidden_meanwhile_is_dropped() {
    let state = AppState::new();
    let (_dir, long) = open_book_with_long_note(&state, true);
    let embedder = HashingEmbedder::new(64);

    let report = check_text_import_duplicates_off_lock(
        &state,
        vec![pasted_item()],
        || true,
        |_, _, text| {
            // Taking the book lock here would deadlock if the command still held it.
            with_book!(state, book, {
                set_note_hidden(book, long.id.as_str(), true).map_err(|e| e.to_string())
            })?;
            Ok(embedder.embed(&text))
        },
    )
    .unwrap();

    assert_eq!(
        report.items[0].semantic_coverage,
        ImportSemanticCoverage::Checked
    );
    assert!(report.items[0].matches.is_empty());
    assert_eq!(report.semantic_unavailable_reason, None);
}

#[test]
fn a_superseded_check_stops_embedding_between_items() {
    let state = AppState::new();
    let (_dir, _long) = open_book_with_long_note(&state, true);
    let scope = ImportDuplicateCheckScope::default();
    scope.enter("view-1:1");
    let embedder = HashingEmbedder::new(64);
    let mut second = pasted_item();
    second.item_key = "1:1".into();
    let mut embedded_count = 0;

    let report = check_text_import_duplicates_off_lock(
        &state,
        vec![pasted_item(), second],
        || scope.is_current("view-1:1"),
        |_, _, text| {
            embedded_count += 1;
            // A newer preview arrives while the first item embeds.
            scope.enter("view-1:2");
            Ok(embedder.embed(&text))
        },
    )
    .unwrap();

    assert_eq!(embedded_count, 1);
    assert_eq!(
        report.items[1].semantic_coverage,
        ImportSemanticCoverage::Unavailable
    );
    assert_eq!(
        report.semantic_unavailable_reason.as_deref(),
        Some(SUPERSEDED_REASON)
    );
    // Leaving an older scope does not end the newer one.
    scope.leave("view-1:1");
    assert!(scope.is_current("view-1:2"));
}
