//! REST handlers for the search API.

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Json, Response},
};
use serde::{Deserialize, Serialize};
use tauri::Manager;

use syllepsis_core::{
    app::{
        dto::NoteDto,
        query::{
            core_notes, notes_by_category, recent_notes, served_note_by_id, served_unsorted_notes,
        },
        query_outline::served_book_outline,
    },
    error::CoreResult,
    search::SearchHit,
    storage::Book,
};

use crate::state::AppState;

use super::semantic_tools::{
    duplicate_pairs_without_holding_lock, note_overlaps_without_holding_lock,
    related_notes_for_api, ApiToolFailure,
};
use super::unlocked_search::{search_open_book_without_holding_lock, ApiSearchFailure};
use super::ApiState;
use crate::book_lock::lock_book;

// ── Compact search hit ────────────────────────────────────────────────────────

#[derive(Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ApiSearchHit {
    pub id: String,
    pub title: String,
    pub summary: String,
    /// First body line as plain text, for labelling untitled notes.
    pub first_line: String,
    pub relevance: f32,
    pub score: f32,
    pub object_type: String,
    pub categories: Vec<String>,
    pub updated: String,
}

impl ApiSearchHit {
    fn from_hit(hit: &SearchHit) -> Self {
        ApiSearchHit {
            id: hit.note_id.clone(),
            title: hit.title.clone(),
            summary: hit.summary.clone(),
            first_line: hit.first_line.clone(),
            relevance: hit.relevance(),
            score: hit.score,
            object_type: serde_json::to_value(hit.object_type)
                .ok()
                .and_then(|v| v.as_str().map(String::from))
                .unwrap_or_default(),
            categories: hit.categories.clone(),
            updated: hit.updated.to_rfc3339(),
        }
    }
}

// ── Error helpers ─────────────────────────────────────────────────────────────

/// Shared by REST and MCP so a missing note and a gated one read identically on both surfaces.
pub(crate) const NOTE_NOT_FOUND_MESSAGE: &str = "note not found";

fn no_book() -> Response {
    (
        StatusCode::CONFLICT,
        Json(serde_json::json!({ "error": "no book is open" })),
    )
        .into_response()
}

fn note_not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({ "error": NOTE_NOT_FOUND_MESSAGE })),
    )
        .into_response()
}

fn internal(msg: impl std::fmt::Display) -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(serde_json::json!({ "error": msg.to_string() })),
    )
        .into_response()
}

// ── Handlers ──────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SearchParams {
    pub q: String,
    #[serde(default = "default_n")]
    pub n: usize,
}

#[derive(Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CountParams {
    #[serde(default = "default_n")]
    pub n: usize,
}

fn default_n() -> usize {
    10
}

pub async fn search_handler(
    State(api): State<ApiState>,
    Query(params): Query<SearchParams>,
) -> Response {
    tauri::async_runtime::spawn_blocking(move || {
        let state = api.handle.state::<AppState>();
        match search_open_book_without_holding_lock(&state, &params.q) {
            Ok(results) => {
                let hits: Vec<ApiSearchHit> = results
                    .hits
                    .iter()
                    .take(params.n)
                    .map(ApiSearchHit::from_hit)
                    .collect();
                Json(hits).into_response()
            }
            Err(ApiSearchFailure::NoBookOpen) => no_book(),
            Err(ApiSearchFailure::BookChangedDuringSearch) => (
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": ApiSearchFailure::BookChangedDuringSearch.message()
                })),
            )
                .into_response(),
            Err(failure) => internal(failure.message()),
        }
    })
    .await
    .unwrap_or_else(|e| internal(format!("worker failed: {e}")))
}

/// Run `respond` against the open book on a blocking worker (the book lock is a std mutex).
async fn respond_with_open_book(
    api: ApiState,
    respond: impl FnOnce(&Book) -> Response + Send + 'static,
) -> Response {
    tauri::async_runtime::spawn_blocking(move || {
        let state = api.handle.state::<AppState>();
        let guard = lock_book(&state.book);
        match guard.as_ref() {
            Some(book) => respond(book),
            None => no_book(),
        }
    })
    .await
    .unwrap_or_else(|e| internal(format!("worker failed: {e}")))
}

fn note_list_response(notes: CoreResult<Vec<NoteDto>>) -> Response {
    match notes {
        Ok(notes) => Json(notes).into_response(),
        Err(e) => internal(e),
    }
}

pub(crate) fn recent_response(book: &Book, n: usize) -> Response {
    note_list_response(recent_notes(book, n))
}

pub(crate) fn core_response(book: &Book) -> Response {
    note_list_response(core_notes(book))
}

pub(crate) fn category_response(book: &Book, category: &str) -> Response {
    note_list_response(notes_by_category(book, category))
}

/// A gated note (hidden, excluded, PIN-locked, ...) gets the exact 404 a missing id gets, so the
/// API never confirms that a private note exists.
pub(crate) fn note_response(book: &Book, id: &str) -> Response {
    match served_note_by_id(book, id) {
        Ok(Some(note)) => Json(note).into_response(),
        Ok(None) => note_not_found(),
        Err(e) => internal(e),
    }
}

pub(crate) fn unsorted_response(book: &Book, n: usize) -> Response {
    note_list_response(served_unsorted_notes(book, n))
}

pub(crate) fn outline_response(book: &Book) -> Response {
    match served_book_outline(book) {
        Ok(outline) => Json(outline).into_response(),
        Err(e) => internal(e),
    }
}

/// A semantic tool's result; a gated note gets the same 404 as `GET /api/notes/{id}`.
pub(crate) fn semantic_tool_response<T: Serialize>(outcome: Result<T, ApiToolFailure>) -> Response {
    match outcome {
        Ok(payload) => Json(payload).into_response(),
        Err(ApiToolFailure::NoteNotFound) => note_not_found(),
        Err(failure @ (ApiToolFailure::NoBookOpen | ApiToolFailure::BookChangedDuringQuery)) => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({ "error": failure.message() })),
        )
            .into_response(),
        Err(failure) => internal(failure.message()),
    }
}

/// Run a semantic tool on a blocking worker: it locks the book itself, releasing it while
/// scoring where the scoring is heavy.
async fn respond_with_semantic_tool<T: Serialize>(
    api: ApiState,
    tool: impl FnOnce(&AppState) -> Result<T, ApiToolFailure> + Send + 'static,
) -> Response {
    tauri::async_runtime::spawn_blocking(move || {
        semantic_tool_response(tool(&api.handle.state::<AppState>()))
    })
    .await
    .unwrap_or_else(|e| internal(format!("worker failed: {e}")))
}

pub async fn recent_handler(
    State(api): State<ApiState>,
    Query(params): Query<CountParams>,
) -> Response {
    respond_with_open_book(api, move |book| recent_response(book, params.n)).await
}

pub async fn core_handler(State(api): State<ApiState>) -> Response {
    respond_with_open_book(api, core_response).await
}

pub async fn category_handler(State(api): State<ApiState>, Path(cat): Path<String>) -> Response {
    respond_with_open_book(api, move |book| category_response(book, &cat)).await
}

pub async fn note_handler(State(api): State<ApiState>, Path(id): Path<String>) -> Response {
    respond_with_open_book(api, move |book| note_response(book, &id)).await
}

pub async fn unsorted_handler(
    State(api): State<ApiState>,
    Query(params): Query<CountParams>,
) -> Response {
    respond_with_open_book(api, move |book| unsorted_response(book, params.n)).await
}

pub async fn outline_handler(State(api): State<ApiState>) -> Response {
    respond_with_open_book(api, outline_response).await
}

pub async fn related_handler(
    State(api): State<ApiState>,
    Path(id): Path<String>,
    Query(params): Query<CountParams>,
) -> Response {
    respond_with_semantic_tool(api, move |state| {
        related_notes_for_api(state, &id, params.n)
    })
    .await
}

pub async fn overlaps_handler(
    State(api): State<ApiState>,
    Path(id): Path<String>,
    Query(params): Query<CountParams>,
) -> Response {
    respond_with_semantic_tool(api, move |state| {
        note_overlaps_without_holding_lock(state, &id, params.n)
    })
    .await
}

pub async fn duplicates_handler(
    State(api): State<ApiState>,
    Query(params): Query<CountParams>,
) -> Response {
    respond_with_semantic_tool(api, move |state| {
        duplicate_pairs_without_holding_lock(state, params.n)
    })
    .await
}
