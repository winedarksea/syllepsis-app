//! Merge preview/commit and merge-redirect link resolution over the core merge commands.

use tauri::{AppHandle, State};

use syllepsis_core::app::commands as app;
use syllepsis_core::app::merge_redirects::resolve_note_redirect;
use syllepsis_core::storage::Book;

use crate::book_lock::with_book;
use crate::state::{AppState, CacheScope};

/// The editable merge preview. Writes nothing.
#[tauri::command]
pub fn prepare_merge(
    state: State<AppState>,
    request: app::MergeNotesRequest,
) -> Result<app::MergeDraft, String> {
    with_book!(state, book, {
        app::prepare_merge(book, request).map_err(|e| e.to_string())
    })
}

/// Write an edited merge draft (refused with a conflict if any participant changed since the
/// preview), then trash its sources and re-point their successors.
#[tauri::command]
pub fn commit_merge(
    app_handle: AppHandle,
    state: State<AppState>,
    request: app::MergeCommitRequest,
) -> Result<app::MergeNotesResult, String> {
    with_book!(state, book, {
        let merged = app::commit_merge(book, request).map_err(|e| e.to_string())?;
        after_merge(&app_handle, &state, book, &merged);
        Ok(merged)
    })
}

/// One-step merge: the unedited preview, committed.
#[tauri::command]
pub fn merge_notes(
    app_handle: AppHandle,
    state: State<AppState>,
    request: app::MergeNotesRequest,
) -> Result<app::MergeNotesResult, String> {
    with_book!(state, book, {
        let merged = app::merge_notes(book, request).map_err(|e| e.to_string())?;
        after_merge(&app_handle, &state, book, &merged);
        Ok(merged)
    })
}

/// The note a link to `id` should open: `id` itself, or the note a merged `id` now lives in.
/// `None` when nothing exists under `id`.
#[tauri::command]
pub fn resolve_note_link(state: State<AppState>, id: String) -> Result<Option<String>, String> {
    with_book!(state, book, {
        resolve_note_redirect(book, &id)
            .map(|resolved| resolved.map(|note_id| note_id.as_str().to_string()))
            .map_err(|e| e.to_string())
    })
}

/// The target's text changed, the sources left the book views, and successors moved: re-embed the
/// target, drop every derived cache, and tell editors open on any changed note to reload before
/// they save over it.
fn after_merge(
    app_handle: &AppHandle,
    state: &AppState,
    book: &Book,
    merged: &app::MergeNotesResult,
) {
    let _ = state
        .local_ai
        .enqueue_note(book, merged.note.id.clone(), false);
    state.invalidate_derived_caches(CacheScope::All);
    let mut updated_note_ids = vec![merged.note.id.clone()];
    for note_id in merged
        .trashed_source_note_ids
        .iter()
        .chain(&merged.repositioned_note_ids)
    {
        if !updated_note_ids.contains(note_id) {
            updated_note_ids.push(note_id.clone());
        }
    }
    for note_id in updated_note_ids {
        crate::commands::llm::emit_note_updated(app_handle, note_id);
    }
}
