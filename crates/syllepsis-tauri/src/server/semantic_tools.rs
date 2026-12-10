//! The API's semantic tools (related notes, note overlaps, duplicate pairs) against the open book
//! and the app's shared [`SearchCorpusCache`], so the API reuses the corpus the app already built.
//!
//! The overlap query and the duplicate scan run with the book lock released (prepare locked, scan
//! unlocked, re-check locked), like the in-app commands: an agent polling for duplicates must not
//! stall every book command behind an O(N²) scan. Related notes are a cheap lookup in the cached
//! corpus and run under the lock, as the in-app carousel does. Privacy lives in core
//! (`app::query_semantic`): a gated note answers [`ApiToolFailure::NoteNotFound`].

use syllepsis_core::app::query_semantic::{
    api_duplicate_pairs, prepare_served_note_overlaps, served_overlaps_from_candidates,
    served_related_notes, ApiDuplicatePair, ApiOverlapMatch, ApiRelatedNote,
};

use crate::book_lock::{lock_book, OffLockQueryError};
use crate::commands::duplicate_review::duplicate_review_queue_off_lock;
use crate::state::AppState;

/// Why a semantic tool produced no result. REST and MCP map each to their own error shape.
#[derive(Debug, PartialEq)]
pub(crate) enum ApiToolFailure {
    NoBookOpen,
    /// Missing, malformed, or gated: deliberately one case so a client cannot probe for private
    /// notes.
    NoteNotFound,
    /// Another book was opened while the unlocked part ran; its notes must not answer.
    BookChangedDuringQuery,
    Internal(String),
}

impl ApiToolFailure {
    pub(crate) fn message(&self) -> String {
        match self {
            ApiToolFailure::NoBookOpen => "no book is open".to_string(),
            ApiToolFailure::NoteNotFound => super::rest::NOTE_NOT_FOUND_MESSAGE.to_string(),
            ApiToolFailure::BookChangedDuringQuery => {
                "the open book changed while the query was running".to_string()
            }
            ApiToolFailure::Internal(message) => message.clone(),
        }
    }
}

fn internal(error: impl std::fmt::Display) -> ApiToolFailure {
    ApiToolFailure::Internal(error.to_string())
}

/// The `n` notes most related to `id`.
pub(crate) fn related_notes_for_api(
    state: &AppState,
    id: &str,
    n: usize,
) -> Result<Vec<ApiRelatedNote>, ApiToolFailure> {
    let guard = lock_book(&state.book);
    let book = guard.as_ref().ok_or(ApiToolFailure::NoBookOpen)?;
    served_related_notes(book, &state.search_cache, id, n)
        .map_err(internal)?
        .ok_or(ApiToolFailure::NoteNotFound)
}

/// The first `n` overlap matches of `id`, scored with no lock held.
pub(crate) fn note_overlaps_without_holding_lock(
    state: &AppState,
    id: &str,
    n: usize,
) -> Result<Vec<ApiOverlapMatch>, ApiToolFailure> {
    let (book_root, query) = {
        let guard = lock_book(&state.book);
        let book = guard.as_ref().ok_or(ApiToolFailure::NoBookOpen)?;
        let query = prepare_served_note_overlaps(book, &state.search_cache, id)
            .map_err(internal)?
            .ok_or(ApiToolFailure::NoteNotFound)?;
        (book.root.clone(), query)
    };
    let candidates = query.job.run();
    let guard = lock_book(&state.book);
    let book = guard.as_ref().ok_or(ApiToolFailure::NoBookOpen)?;
    if book.root != book_root {
        return Err(ApiToolFailure::BookChangedDuringQuery);
    }
    let membership = state
        .search_cache
        .current_corpus_membership(book)
        .map_err(internal)?;
    served_overlaps_from_candidates(&membership, &query.query_note_id, candidates, n)
        .ok_or(ApiToolFailure::NoteNotFound)
}

/// The first `n` pairs of the duplicate review queue (dismissed and already-linked pairs left
/// out; see `api_duplicate_pairs`). Reuses the review queue command's off-lock path, which
/// re-checks the open book and every note's gate after the scan.
pub(crate) fn duplicate_pairs_without_holding_lock(
    state: &AppState,
    n: usize,
) -> Result<Vec<ApiDuplicatePair>, ApiToolFailure> {
    let queue = duplicate_review_queue_off_lock(state).map_err(|error| match error {
        OffLockQueryError::NoBookOpen => ApiToolFailure::NoBookOpen,
        OffLockQueryError::BookChanged => ApiToolFailure::BookChangedDuringQuery,
        OffLockQueryError::Failed(message) => ApiToolFailure::Internal(message),
    })?;
    Ok(api_duplicate_pairs(queue, n))
}
