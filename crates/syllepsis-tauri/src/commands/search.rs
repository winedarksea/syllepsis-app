//! Commands for retrieval: full search, the related carousel, and embedding diagnostics.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::State;

use syllepsis_core::app::search as app;
use syllepsis_core::graph_analysis::{GraphAnalysisRequest, GraphAnalysisResult};
use syllepsis_core::model::Note;
use syllepsis_core::search::search_stage_timings::fractional_millis;
use syllepsis_core::search::snippet::snippet;
use syllepsis_core::search::{
    CategoryPrivacyFlags, EmbeddingDiagnostics, OverlapCandidate, RelatedNote, SearchFilter,
    SearchResults,
};
use syllepsis_core::storage::{Book, NoteStore};

use crate::book_lock::{lock_book, with_book, with_book_on_worker, OffLockQueryError};
use crate::state::{models_root_from_app_data, AppState};

/// A note stub from another book: enough to show why it matched and to open it in that book.
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CrossBookNote {
    pub book_name: String,
    pub book_path: String,
    pub note_id: String,
    pub title: String,
    pub summary: String,
    /// Body text windowed around the first query term (markdown, comments stripped), the same
    /// excerpt an in-book hit's `snippet` carries. Empty when the body is empty.
    pub excerpt: String,
}

/// Longest summary a cross-book hit carries; the row shows one preview line.
const CROSS_BOOK_SUMMARY_MAX_CHARS: usize = 200;

/// Run a full search; `filter` narrows the hits (empty filter = return all matches).
/// `lexical_only` skips the query embedding: the search view shows those hits while a cold
/// embedder is still loading (seconds on a phone), then replaces them with the full results.
#[tauri::command]
pub async fn search(
    app_handle: tauri::AppHandle,
    query: String,
    filter: SearchFilter,
    lexical_only: Option<bool>,
) -> Result<SearchResults, String> {
    let wants_query_embedding = !lexical_only.unwrap_or(false);
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app_handle.state::<AppState>();
        // The query embedding can wait behind a long local generation, so it is computed with the
        // book mutex released; holding it would freeze every other book command meanwhile.
        let (book_root, models_root) = with_book!(state, book, {
            Ok((book.root.clone(), book.models_root().map(PathBuf::from)))
        })?;
        let models_root = models_root.filter(|_| wants_query_embedding);
        let embedding_wait_started = std::time::Instant::now();
        let query_embedding = models_root.and_then(|models_root| {
            state
                .local_ai
                .submit_query_for_roots(book_root.clone(), models_root, query.clone())
                .ok()
        });
        tracing::debug!(
            embedded = query_embedding.is_some(),
            wait_ms = fractional_millis(embedding_wait_started.elapsed()),
            "search: query embedding wait"
        );
        with_book!(state, book, {
            if book.root != book_root {
                return Err("the open book changed while the search was running".to_string());
            }
            app::search_with_query_embedding(
                book,
                &state.search_cache,
                &query,
                &filter,
                query_embedding.as_ref(),
            )
            .map_err(|e| e.to_string())
        })
    })
    .await
    .map_err(|error| format!("search worker failed: {error}"))?
}

/// Search just opened: get the corpus, its text and the index ready, and ask the embedding lane
/// to load the query model, so the first query waits for neither. Never blocks on the model: the
/// load is queued, gated like a query (free memory), and unloaded again by the query idle cap if
/// no search follows.
#[tauri::command]
pub async fn prepare_search(app_handle: tauri::AppHandle) -> Result<(), String> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app_handle.state::<AppState>();
        let (book_root, models_root) = with_book!(state, book, {
            app::prepare_search(book, &state.search_cache).map_err(|e| e.to_string())?;
            Ok((book.root.clone(), book.models_root().map(PathBuf::from)))
        })?;
        match models_root {
            Some(models_root) => state
                .local_ai
                .request_query_embedder_warm_up(book_root, models_root),
            None => Ok(()),
        }
    })
    .await
    .map_err(|error| format!("search preparation worker failed: {error}"))?
}

/// Notes related to `id` for the related carousel.
#[tauri::command]
pub async fn related_notes(
    app_handle: tauri::AppHandle,
    id: String,
) -> Result<Vec<RelatedNote>, String> {
    with_book_on_worker(app_handle, move |_, state, book| {
        app::related_notes(book, &state.search_cache, &id).map_err(|e| e.to_string())
    })
    .await
}

/// Embedding health report (near-duplicates, containment pairs, blind spots, empty and awaiting
/// notes). The overlap scan can take seconds on a large book, so it runs on a blocking worker
/// with neither the book lock nor the search cache lock held.
#[tauri::command]
pub async fn embedding_diagnostics(
    app_handle: tauri::AppHandle,
) -> Result<EmbeddingDiagnostics, String> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        embedding_diagnostics_off_lock(&app_handle.state::<AppState>()).map_err(String::from)
    })
    .await
    .map_err(|error| format!("diagnostics worker failed: {error}"))?
}

/// Notes that repeat (part of) note `id` or that it repeats, with matched passages and book
/// positions (the editor's "possibly already in the book" banner). Scored off the locks like
/// the diagnostics.
#[tauri::command]
pub async fn overlap_candidates(
    app_handle: tauri::AppHandle,
    id: String,
) -> Result<Vec<OverlapCandidate>, String> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        overlap_candidates_off_lock(&app_handle.state::<AppState>(), &id)
    })
    .await
    .map_err(|error| format!("overlap worker failed: {error}"))?
}

/// Prepare under the book lock, scan with no lock, then re-check under the book lock: the same
/// book is still open, and every listed note is still in the (privacy-gated) corpus.
pub(crate) fn embedding_diagnostics_off_lock(
    state: &AppState,
) -> Result<EmbeddingDiagnostics, OffLockQueryError> {
    let (book_root, job) = {
        let guard = lock_book(&state.book);
        let book = guard.as_ref().ok_or(OffLockQueryError::NoBookOpen)?;
        let job = state
            .search_cache
            .prepare_embedding_diagnostics(book)
            .map_err(OffLockQueryError::failed)?;
        (book.root.clone(), job)
    };
    let mut diagnostics = state.search_cache.finish_embedding_diagnostics(job);
    let guard = lock_book(&state.book);
    let book = guard.as_ref().ok_or(OffLockQueryError::NoBookOpen)?;
    if book.root != book_root {
        return Err(OffLockQueryError::BookChanged);
    }
    let membership = state
        .search_cache
        .current_corpus_membership(book)
        .map_err(OffLockQueryError::failed)?;
    membership.retain_in_diagnostics(&mut diagnostics);
    Ok(diagnostics)
}

pub(crate) fn overlap_candidates_off_lock(
    state: &AppState,
    id: &str,
) -> Result<Vec<OverlapCandidate>, String> {
    let (book_root, job) = with_book!(state, book, {
        let job = state
            .search_cache
            .prepare_overlap_candidates(book, id)
            .map_err(|e| e.to_string())?;
        Ok((book.root.clone(), job))
    })?;
    let candidates = job.run();
    with_book!(state, book, {
        if book.root != book_root {
            return Err("the open book changed while the overlap query was running".to_string());
        }
        let membership = state
            .search_cache
            .current_corpus_membership(book)
            .map_err(|e| e.to_string())?;
        Ok(membership.retain_in_candidates(id, candidates))
    })
}

/// Build a semantic graph snapshot without blocking the Tauri event loop.
#[tauri::command]
pub async fn graph_analysis(
    app_handle: tauri::AppHandle,
    request: GraphAnalysisRequest,
) -> Result<GraphAnalysisResult, String> {
    use tauri::Manager;

    tauri::async_runtime::spawn_blocking(move || {
        app_handle.state::<AppState>().analyze_graph(&request)
    })
    .await
    .map_err(|error| format!("graph analysis worker failed: {error}"))?
}

/// Search notes across all tracked books (not just the open one).
/// Opens each tracked book temporarily; skips books that fail to open.
#[tauri::command]
pub fn search_across_books(
    app_handle: tauri::AppHandle,
    state: State<AppState>,
    query: String,
) -> Result<Vec<CrossBookNote>, String> {
    use tauri::Manager;

    let app_data_dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| format!("resolve app data dir: {e}"))?;

    // Load tracked paths (reuse the JSON directly to avoid circular imports).
    #[derive(serde::Deserialize, Default)]
    struct TrackedBookPaths {
        paths: Vec<String>,
    }
    let tracked_path = app_data_dir.join("tracked-books.json");
    let tracked: TrackedBookPaths = if tracked_path.exists() {
        let content = std::fs::read_to_string(&tracked_path).unwrap_or_default();
        serde_json::from_str(&content).unwrap_or_default()
    } else {
        TrackedBookPaths::default()
    };

    // Skip the currently-open book to avoid conflicts.
    let open_path = {
        let guard = lock_book(&state.book);
        guard.as_ref().map(|b| b.root.display().to_string())
    };

    let models_root = models_root_from_app_data(&app_data_dir);
    let mut results = Vec::new();

    for path_str in &tracked.paths {
        if open_path.as_deref() == Some(path_str.as_str()) {
            continue;
        }
        let book_path = PathBuf::from(path_str);
        let book = match Book::open(&book_path) {
            Ok(b) => b.with_models_root(models_root.clone()),
            Err(_) => continue,
        };
        let notes = match book.store.read_all_notes() {
            Ok(n) => n,
            Err(_) => continue,
        };
        // A book whose categories cannot be read is skipped like an unreadable one: searching it
        // without its category flags could surface notes the user made private.
        let category_privacy = match app::category_privacy_flags(&book) {
            Ok(flags) => flags,
            Err(_) => continue,
        };
        results.extend(cross_book_hits(
            &book.metadata.name,
            path_str,
            notes,
            &category_privacy,
            &query,
        ));
    }
    Ok(results)
}

/// The hits among one other book's `notes` for `query` (matched case-insensitively).
fn cross_book_hits(
    book_name: &str,
    book_path: &str,
    notes: Vec<Note>,
    category_privacy: &CategoryPrivacyFlags,
    query: &str,
) -> Vec<CrossBookNote> {
    let lowercased_query = query.to_lowercase();
    notes
        .into_iter()
        .filter(|note| cross_book_note_matches(note, category_privacy, &lowercased_query))
        .map(|note| CrossBookNote {
            book_name: book_name.to_string(),
            book_path: book_path.to_string(),
            note_id: note.id.to_string(),
            excerpt: snippet(&note.body, query),
            summary: note
                .summary
                .chars()
                .take(CROSS_BOOK_SUMMARY_MAX_CHARS)
                .collect(),
            title: note.title,
        })
        .collect()
}

/// Whether `note` from another book is a hit for `lowercased_query`. Applies the same corpus rule
/// as in-book search (`CategoryPrivacyFlags::note_is_searchable_by_default`): locked notes would
/// otherwise match on ciphertext and leak it into the summary, and notes excluded or hidden (by
/// their own flags or a category's) opted out of search entirely.
fn cross_book_note_matches(
    note: &Note,
    category_privacy: &CategoryPrivacyFlags,
    lowercased_query: &str,
) -> bool {
    category_privacy.note_is_searchable_by_default(note)
        && (note.title.to_lowercase().contains(lowercased_query)
            || note.summary.to_lowercase().contains(lowercased_query)
            || note.body.to_lowercase().contains(lowercased_query))
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
