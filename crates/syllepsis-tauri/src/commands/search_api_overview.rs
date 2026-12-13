//! Read-only commands behind the Settings search API panel: the MCP tool catalogue, what the
//! open book would serve, and a sample search through the exact path API clients use.

use serde::Serialize;

use crate::book_lock::{run_on_worker, OffLockQueryError};
use crate::server::api_search_hit::ApiSearchHit;
use crate::server::api_visibility::{
    read_all_notes_without_the_book_lock, search_api_book_visibility_off_lock,
    SearchApiBookVisibility,
};
use crate::server::mcp_catalogue::{tool_summaries, SearchApiToolSummary};
use crate::server::unlocked_search::search_open_book_for_api;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SearchApiOverview {
    pub tools: Vec<SearchApiToolSummary>,
    /// `None` when no book is open (Settings from the book picker): the API then answers 409.
    pub open_book: Option<SearchApiBookVisibility>,
}

/// Works whether or not the server is running: the panel shows what clients would get.
/// Scans every note, so it runs on a worker, with the book mutex released during the scan.
#[tauri::command]
pub async fn search_api_overview(
    app_handle: tauri::AppHandle,
) -> Result<SearchApiOverview, String> {
    run_on_worker(app_handle, |_, state| {
        let open_book = match search_api_book_visibility_off_lock(
            &state.book,
            read_all_notes_without_the_book_lock,
        ) {
            Ok(visibility) => Some(visibility),
            Err(OffLockQueryError::NoBookOpen) => None,
            Err(error) => return Err(error.to_string()),
        };
        Ok(SearchApiOverview {
            tools: tool_summaries(),
            open_book,
        })
    })
    .await
}

/// The hits `GET /api/search?q=<query>&n=<max_hits>` would return right now, without going
/// through HTTP or needing the server to be on.
#[tauri::command]
pub async fn search_api_sample_search(
    app_handle: tauri::AppHandle,
    query: String,
    max_hits: usize,
) -> Result<Vec<ApiSearchHit>, String> {
    run_on_worker(app_handle, move |_, state| {
        search_open_book_for_api(state, &query, max_hits).map_err(|failure| failure.message())
    })
    .await
}
