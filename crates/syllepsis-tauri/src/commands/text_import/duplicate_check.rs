//! "Possibly already in the book" for text import preview items. Same lock discipline as the
//! overlap banner: prepare under the book lock, embed and score with no lock, then re-check under
//! the book lock that the same book is open and every match is still in the gated corpus.

use std::path::{Path, PathBuf};

use syllepsis_core::app::search_cache::ImportDuplicateQueryEmbeddings;
use syllepsis_core::embeddings::Embedding;
use syllepsis_core::search::import_duplicates::{
    ImportDuplicateCheckItem, ImportDuplicateCheckReport,
};

use super::duplicate_check_scope::ImportDuplicateCheckScope;
use crate::book_lock::with_book;
use crate::state::AppState;

/// Shown when the book has no models folder, so no query can be embedded.
const NO_EMBEDDING_MODEL_REASON: &str = "no embedding model is available for this book";
/// Reported when a newer preview (or leaving the view) stopped this check's embedding.
const SUPERSEDED_REASON: &str = "superseded by a newer preview";

/// Check preview items against the book's notes. Nothing is skipped: the preview shows the
/// matches and the user decides. Without an embedder the check is lexical only, and the report's
/// `semantic_unavailable_reason` says so.
#[tauri::command]
pub async fn check_text_import_duplicates(
    app_handle: tauri::AppHandle,
    scope_id: String,
    items: Vec<ImportDuplicateCheckItem>,
) -> Result<ImportDuplicateCheckReport, String> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app_handle.state::<AppState>();
        let scope = app_handle.state::<ImportDuplicateCheckScope>();
        scope.enter(&scope_id);
        let still_current = || scope.is_current(&scope_id);
        check_text_import_duplicates_off_lock(
            &state,
            items,
            still_current,
            |book_root, models_root, text| {
                state.local_ai.submit_query_for_roots(
                    book_root.to_path_buf(),
                    models_root.to_path_buf(),
                    text,
                )
            },
        )
    })
    .await
    .map_err(|error| format!("import duplicate check worker failed: {error}"))?
}

/// Stop embedding this view's checks (it closed); the rest of a running check is lexical only.
#[tauri::command]
pub fn cancel_text_import_duplicate_checks(
    scope: tauri::State<ImportDuplicateCheckScope>,
    scope_id: String,
) {
    scope.leave(&scope_id);
}

/// `embed_query(book_root, models_root, text)` runs with no lock held; the first error stops
/// embedding (the worker or model is unavailable, so later items would fail the same way) and the
/// remaining items are checked lexically. `still_current()` is asked before each embedding, so a
/// superseded check stops queueing work on the worker.
pub(crate) fn check_text_import_duplicates_off_lock(
    state: &AppState,
    items: Vec<ImportDuplicateCheckItem>,
    still_current: impl Fn() -> bool,
    mut embed_query: impl FnMut(&Path, &Path, String) -> Result<Embedding, String>,
) -> Result<ImportDuplicateCheckReport, String> {
    let (book_root, models_root, job) = with_book!(state, book, {
        let job = state
            .search_cache
            .prepare_import_duplicate_check(book, items)
            .map_err(|e| e.to_string())?;
        Ok((
            book.root.clone(),
            book.models_root().map(PathBuf::from),
            job,
        ))
    })?;

    let plan = job.semantic_query_plan();
    let mut query_embeddings = ImportDuplicateQueryEmbeddings {
        embeddings: vec![None; plan.query_texts.len()],
        semantic_unavailable_reason: None,
    };
    let any_planned = plan.query_texts.iter().any(Option::is_some);
    match models_root {
        None if any_planned => {
            query_embeddings.semantic_unavailable_reason = Some(NO_EMBEDDING_MODEL_REASON.into());
        }
        None => {}
        Some(models_root) => {
            for (position, text) in plan.query_texts.into_iter().enumerate() {
                let Some(text) = text else { continue };
                if !still_current() {
                    query_embeddings.semantic_unavailable_reason = Some(SUPERSEDED_REASON.into());
                    break;
                }
                match embed_query(&book_root, &models_root, text) {
                    Ok(embedding) => query_embeddings.embeddings[position] = Some(embedding),
                    Err(reason) => {
                        query_embeddings.semantic_unavailable_reason = Some(reason);
                        break;
                    }
                }
            }
        }
    }

    let mut report = job.run(query_embeddings);
    with_book!(state, book, {
        if book.root != book_root {
            return Err("the open book changed while the import check was running".to_string());
        }
        let membership = state
            .search_cache
            .current_corpus_membership(book)
            .map_err(|e| e.to_string())?;
        membership.retain_in_import_duplicates(&mut report);
        Ok(report)
    })
}

#[cfg(test)]
#[path = "duplicate_check_tests.rs"]
mod tests;
