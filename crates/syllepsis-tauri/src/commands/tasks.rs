//! Task listings for the Tasks view and the completion log (see `syllepsis_core::app::tasks`).
//! The listings run async on a worker: each reads every note, and a sync command would hold the
//! Android WebView's JS thread. Finishing with a follow-up is a write of two notes, so it stays
//! sync under the book lock like the other note writes.

use tauri::{AppHandle, State};

use syllepsis_core::app::tasks;

use crate::book_lock::{with_book, with_book_on_worker};
use crate::commands::publish::refresh_git_exclusion_or_notify;
use crate::state::{AppState, CacheScope};

/// Every visible task (to-do kind or any status), most recently updated first; `scope`
/// `all_notes` adds the other visible notes (absent means tasks only). `today_date` is the
/// client's local `YYYY-MM-DD`, which `aged_out` is measured against.
#[tauri::command]
pub async fn task_list(
    app_handle: AppHandle,
    today_date: String,
    scope: Option<tasks::TaskListScope>,
) -> Result<Vec<tasks::TaskEntry>, String> {
    with_book_on_worker(app_handle, move |_, _, book| {
        tasks::task_list_in_scope(book, &today_date, scope.unwrap_or_default())
            .map_err(|e| e.to_string())
    })
    .await
}

/// Finished tasks: Done grouped by completion day (newest first), undated Done, and Cancelled.
/// `include_archived` (absent means false) adds archived tasks, never hidden or trashed ones.
#[tauri::command]
pub async fn completion_log(
    app_handle: AppHandle,
    today_date: String,
    include_archived: Option<bool>,
) -> Result<tasks::CompletionLog, String> {
    with_book_on_worker(app_handle, move |_, _, book| {
        tasks::completion_log(book, &today_date, include_archived.unwrap_or(false))
            .map_err(|e| e.to_string())
    })
    .await
}

/// A follow-up that an interrupted finish saved without closing its task (see
/// `syllepsis_core::app::tasks::unfinished_follow_up`).
#[tauri::command]
pub async fn find_unfinished_follow_up(
    app_handle: AppHandle,
    original_id: String,
) -> Result<Option<tasks::UnfinishedFollowUp>, String> {
    with_book_on_worker(app_handle, move |_, _, book| {
        tasks::find_unfinished_follow_up(book, &original_id).map_err(|e| e.to_string())
    })
    .await
}

/// Undo the reopening `token` names (from `set_note_workflow_status`): core restores what it
/// captured itself, or refuses with a conflict if the task changed since (see
/// `syllepsis_core::app::tasks::reopening_undo`). Open editors reload, as after any write behind them.
#[tauri::command]
pub fn undo_task_reopening(
    app_handle: AppHandle,
    state: State<AppState>,
    note_id: String,
    token: String,
) -> Result<syllepsis_core::app::NoteDto, String> {
    with_book!(state, book, {
        let reopening = state
            .task_reopening_undos
            .lock()
            .unwrap()
            .take(&token, &note_id)
            .map_err(|e| e.to_string())?;
        let restored = tasks::undo_task_reopening(book, &reopening).map_err(|e| e.to_string())?;
        state.invalidate_derived_caches(CacheScope::for_note_ids([restored.id.as_str()]));
        crate::commands::llm::emit_note_updated(&app_handle, restored.id.clone());
        Ok(restored)
    })
}

/// Mark a task done and create its follow-up to-do (follow-up first; see
/// `syllepsis_core::app::tasks::follow_up`). Resending the same request after a failure or a lost
/// response reuses the follow-up the first attempt wrote.
#[tauri::command]
pub fn finish_task_with_follow_up(
    app_handle: AppHandle,
    state: State<AppState>,
    request: tasks::FinishTaskWithFollowUpRequest,
) -> Result<tasks::FinishTaskWithFollowUpOutcome, String> {
    with_book!(state, book, {
        let outcome =
            tasks::finish_task_with_follow_up(book, request).map_err(|e| e.to_string())?;
        if !outcome.reused_existing_follow_up {
            let _ = state
                .local_ai
                .enqueue_note(book, outcome.follow_up.id.clone(), false);
        }
        state.invalidate_derived_caches(CacheScope::for_note_ids([
            outcome.original.id.as_str(),
            outcome.follow_up.id.as_str(),
        ]));
        // The follow-up inherits the original's publish exclusion and categories. Both notes are
        // already saved, so a failed refresh is a notice, not an error that would read as "the
        // task is still open" and invite a retry.
        refresh_git_exclusion_or_notify(
            &app_handle,
            book,
            "the task was finished and its follow-up saved",
        );
        Ok(outcome)
    })
}
