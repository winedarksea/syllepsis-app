//! The duplicate review queue (core `app::duplicate_review`): the queue itself, built from the
//! diagnostics scan off the locks, and its Dismiss and Link actions. Merge goes through the merge
//! preview commands (`prepare_merge` / `commit_merge`).

use tauri::{AppHandle, State};

use syllepsis_core::app::dto::NoteDto;
use syllepsis_core::app::duplicate_review::{self as app, DuplicateReviewPair};
use syllepsis_core::id::NoteId;
use syllepsis_core::search::wording_difference::{
    compare_text_wording as core_compare_text_wording, compare_wording, TextWordingComparison,
    WordingComparison,
};
use syllepsis_core::storage::NoteStore;

use crate::book_lock::{lock_book, with_book, with_book_on_worker, OffLockQueryError};
use crate::commands::search::embedding_diagnostics_off_lock;
use crate::state::{AppState, CacheScope};

/// The review queue: the diagnostics pairs, minus dismissed and already-linked pairs, with book
/// positions. The scan runs with no lock held, as for the diagnostics view.
#[tauri::command]
pub async fn duplicate_review_queue(
    app_handle: AppHandle,
) -> Result<Vec<DuplicateReviewPair>, String> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        duplicate_review_queue_off_lock(&app_handle.state::<AppState>()).map_err(String::from)
    })
    .await
    .map_err(|error| format!("review queue worker failed: {error}"))?
}

pub(crate) fn duplicate_review_queue_off_lock(
    state: &AppState,
) -> Result<Vec<DuplicateReviewPair>, OffLockQueryError> {
    let book_root = lock_book(&state.book)
        .as_ref()
        .map(|book| book.root.clone())
        .ok_or(OffLockQueryError::NoBookOpen)?;
    let diagnostics = embedding_diagnostics_off_lock(state)?;
    let guard = lock_book(&state.book);
    let book = guard.as_ref().ok_or(OffLockQueryError::NoBookOpen)?;
    if book.root != book_root {
        return Err(OffLockQueryError::BookChanged);
    }
    let positions = state
        .search_cache
        .book_positions(book)
        .map_err(OffLockQueryError::failed)?;
    app::duplicate_review_queue(book, &positions, diagnostics.duplicates)
        .map_err(OffLockQueryError::failed)
}

/// Where the words of two notes differ, for a side-by-side comparison. `None` when either is
/// PIN-locked: its stored text is ciphertext, and a comparison would quote what the lock hides.
#[tauri::command]
pub async fn compare_note_wording(
    app_handle: AppHandle,
    first_id: String,
    second_id: String,
) -> Result<Option<WordingComparison>, String> {
    with_book_on_worker(app_handle, move |_, _, book| {
        let read = |id: &str| {
            NoteId::parse(id)
                .and_then(|id| book.store.read_note(&id))
                .map_err(|error| error.to_string())
        };
        let (first, second) = (read(&first_id)?, read(&second_id)?);
        if first.is_pin_locked() || second.is_pin_locked() {
            return Ok(None);
        }
        Ok(Some(compare_wording(&first.body, &second.body)))
    })
    .await
}

/// Where the words of two texts the writer holds differ: a found passage and their draft ("Compare
/// with draft"). Both texts come from the client, which already shows them, so no note is read and
/// no lock applies here; the client offers this only for notes it may show.
#[tauri::command]
pub async fn compare_text_wording(
    own_text: String,
    other_text: String,
) -> Result<TextWordingComparison, String> {
    // Off the IPC thread: aligning two long texts is bounded but not free.
    tauri::async_runtime::spawn_blocking(move || core_compare_text_wording(&own_text, &other_text))
        .await
        .map_err(|error| format!("wording comparison worker failed: {error}"))
}

/// Keep the pair out of the queue until either note's text changes (a synced dismissal file).
#[tauri::command]
pub fn dismiss_duplicate_pair(
    state: State<AppState>,
    first_id: String,
    second_id: String,
) -> Result<(), String> {
    with_book!(state, book, {
        app::dismiss_duplicate_pair(book, &first_id, &second_id).map_err(|e| e.to_string())
    })
}

/// Append "See also: [<to title>](syllepsis://note/<to id>)" to `from_id`, then re-embed it, drop
/// its cached search state, and tell an editor open on it to reload before it saves over the link.
#[tauri::command]
pub fn link_duplicate_pair(
    app_handle: AppHandle,
    state: State<AppState>,
    from_id: String,
    to_id: String,
) -> Result<NoteDto, String> {
    with_book!(state, book, {
        let updated =
            app::link_duplicate_pair(book, &from_id, &to_id).map_err(|e| e.to_string())?;
        let stored = book
            .store
            .read_note(&NoteId::parse(&updated.id).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        // The core gate refused locked notes, but re-check before queuing a plaintext embedding.
        if !stored.is_pin_locked() && state.local_ai.note_has_embedding_work(book, &stored)? {
            state
                .local_ai
                .enqueue_note(book, updated.id.clone(), false)?;
        }
        state.invalidate_derived_caches(CacheScope::for_note_ids([updated.id.as_str()]));
        crate::commands::llm::emit_note_updated(&app_handle, updated.id.clone());
        Ok(updated)
    })
}
