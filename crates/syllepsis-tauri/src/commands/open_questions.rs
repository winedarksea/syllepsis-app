//! Open questions about two notes (core `app::open_questions`). They change no note, so nothing
//! is re-embedded and no cache is dropped.

use tauri::{AppHandle, State};

use syllepsis_core::app::open_questions::{self as app, CreateOpenQuestionRequest, OpenQuestion};

use crate::book_lock::{with_book, with_book_on_worker};
use crate::commands::publish::refresh_git_exclusion_or_notify;
use crate::state::AppState;

/// Every question whose two notes are visible, open and resolved, newest first.
#[tauri::command]
pub async fn list_open_questions(app_handle: AppHandle) -> Result<Vec<OpenQuestion>, String> {
    with_book_on_worker(app_handle, |_, _, book| {
        app::list_open_questions(book).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub fn create_open_question(
    app_handle: AppHandle,
    state: State<AppState>,
    request: CreateOpenQuestionRequest,
) -> Result<OpenQuestion, String> {
    with_book!(state, book, {
        let created = app::create_open_question(book, request).map_err(|e| e.to_string())?;
        // The question is a new file holding private text: it must be ignored before a terminal
        // `git add -A` can stage it.
        refresh_git_exclusion_or_notify(&app_handle, book, "question saved");
        Ok(created)
    })
}

#[tauri::command]
pub fn update_open_question_text(
    state: State<AppState>,
    id: String,
    text: String,
) -> Result<OpenQuestion, String> {
    with_book!(state, book, {
        app::update_open_question_text(book, &id, &text).map_err(|e| e.to_string())
    })
}

#[tauri::command]
pub fn resolve_open_question(state: State<AppState>, id: String) -> Result<OpenQuestion, String> {
    with_book!(state, book, {
        app::resolve_open_question(book, &id).map_err(|e| e.to_string())
    })
}

#[tauri::command]
pub fn reopen_open_question(state: State<AppState>, id: String) -> Result<OpenQuestion, String> {
    with_book!(state, book, {
        app::reopen_open_question(book, &id).map_err(|e| e.to_string())
    })
}

/// Delete the question only; its two notes are not touched.
#[tauri::command]
pub fn delete_open_question(state: State<AppState>, id: String) -> Result<(), String> {
    with_book!(state, book, {
        app::delete_open_question(book, &id).map_err(|e| e.to_string())
    })
}
