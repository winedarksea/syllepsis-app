//! Placing notes in the book order: similarity-ranked suggestions, "insert after", and tagging
//! with a suggested category.

use serde::Serialize;
use tauri::{AppHandle, State};

use syllepsis_core::app::commands as app;
use syllepsis_core::app::dto::NoteDto;
use syllepsis_core::id::NoteId;
use syllepsis_core::model::PriorKind;
use syllepsis_core::search::CategoryPrivacyFlags;
use syllepsis_core::storage::{Book, NoteStore};

use crate::book_lock::with_book;
use crate::state::{AppState, CacheScope};

/// Suggested anchors and category for each of `ids` (one call per visible page of notes).
/// Scoring runs with the book lock released, like `overlap_candidates`.
#[tauri::command]
pub async fn placement_suggestions(
    app_handle: AppHandle,
    ids: Vec<String>,
) -> Result<Vec<app::PlacementSuggestions>, String> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        placement_suggestions_off_lock(&app_handle.state::<AppState>(), &ids)
    })
    .await
    .map_err(|error| format!("placement worker failed: {error}"))?
}

/// Prepare under the book lock, score with no lock, then re-check under the book lock: the same
/// book is still open, and every requested note and anchor is still in the (privacy-gated)
/// corpus, and no suggested category became withheld meanwhile.
pub(crate) fn placement_suggestions_off_lock(
    state: &AppState,
    ids: &[String],
) -> Result<Vec<app::PlacementSuggestions>, String> {
    let (book_root, mut job) = with_book!(state, book, {
        let job = state
            .search_cache
            .prepare_placement_suggestions(book, ids)
            .map_err(|e| e.to_string())?;
        Ok((book.root.clone(), job))
    })?;
    let suggestions = job.run();
    with_book!(state, book, {
        if book.root != book_root {
            return Err(
                "the open book changed while placement suggestions were running".to_string(),
            );
        }
        let membership = state
            .search_cache
            .current_corpus_membership(book)
            .map_err(|e| e.to_string())?;
        let category_privacy = CategoryPrivacyFlags::for_book(book).map_err(|e| e.to_string())?;
        state.search_cache.keep_placement_positions(&job);
        Ok(membership.retain_in_placement_suggestions(suggestions, &category_privacy))
    })
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct InsertNoteAfterResult {
    /// The moved note as saved.
    pub note: NoteDto,
    /// Notes that followed `after_id` and now follow the moved note.
    pub repositioned_note_ids: Vec<String>,
    /// Successors that could not be moved (see `NotePlacement::warnings`).
    pub warnings: Vec<String>,
}

/// Put note `id` directly after `after_id`, moving `after_id`'s former successors to follow it.
/// The caller saves any unsaved editor text first: this writes the note from disk.
///
/// `anchor_from_suggestion`: the anchor came from `placement_suggestions` rather than the user's
/// own pick, so it must still be in the default search corpus (it may have been hidden, excluded
/// or PIN-locked since). A note the user picks from the full list may legitimately be hidden.
#[tauri::command]
pub fn insert_note_after(
    app_handle: AppHandle,
    state: State<AppState>,
    id: String,
    after_id: String,
    kind: PriorKind,
    anchor_from_suggestion: Option<bool>,
) -> Result<InsertNoteAfterResult, String> {
    with_book!(state, book, {
        if anchor_from_suggestion.unwrap_or(false) {
            refuse_gated_suggested_anchor(book, &after_id)?;
        }
        let result = insert_note_after_in_book(book, &id, &after_id, kind)?;
        let mut changed_note_ids = vec![result.note.id.clone()];
        changed_note_ids.extend(result.repositioned_note_ids.iter().cloned());
        state.invalidate_derived_caches(CacheScope::for_note_ids(
            changed_note_ids.iter().map(String::as_str),
        ));
        // An editor open on a moved successor holds a stale `prior` and must reload before it
        // saves over the new one.
        for note_id in changed_note_ids {
            crate::commands::llm::emit_note_updated(&app_handle, note_id);
        }
        // Moving into a withheld category's section withholds the note.
        crate::commands::publish::refresh_git_exclusion_after_flag_change(book)?;
        Ok(result)
    })
}

/// Tag note `id` with `category` (accepting a suggested category). Only the category list of the
/// stored note changes.
#[tauri::command]
pub fn add_note_category(
    app_handle: AppHandle,
    state: State<AppState>,
    id: String,
    category: String,
) -> Result<NoteDto, String> {
    with_book!(state, book, {
        let note_id = NoteId::parse(&id).map_err(|e| e.to_string())?;
        let tagged =
            app::add_note_category(book, &note_id, &category).map_err(|e| e.to_string())?;
        state.invalidate_derived_caches(CacheScope::note(&note_id));
        crate::commands::llm::emit_note_updated(&app_handle, tagged.id.clone());
        crate::commands::publish::refresh_git_exclusion_after_flag_change(book)?;
        Ok(tagged)
    })
}

/// A suggested anchor that left the default search corpus since it was suggested is refused, so
/// accepting a stale suggestion never sorts a note next to a now-private one.
pub(crate) fn refuse_gated_suggested_anchor(book: &Book, after_id: &str) -> Result<(), String> {
    let after_note_id = NoteId::parse(after_id).map_err(|e| e.to_string())?;
    let anchor = book
        .store
        .read_note(&after_note_id)
        .map_err(|e| e.to_string())?;
    let category_privacy = CategoryPrivacyFlags::for_book(book).map_err(|e| e.to_string())?;
    if category_privacy.note_is_searchable_by_default(&anchor) {
        return Ok(());
    }
    Err(
        "the suggested note is no longer visible (hidden, locked or excluded from search); \
         choose where to place this note from the list"
            .to_string(),
    )
}

pub(crate) fn insert_note_after_in_book(
    book: &Book,
    id: &str,
    after_id: &str,
    kind: PriorKind,
) -> Result<InsertNoteAfterResult, String> {
    let note_id = NoteId::parse(id).map_err(|e| e.to_string())?;
    let after_note_id = NoteId::parse(after_id).map_err(|e| e.to_string())?;
    let placement =
        app::insert_note_after(book, &note_id, &after_note_id, kind).map_err(|e| e.to_string())?;
    let note = book.store.read_note(&note_id).map_err(|e| e.to_string())?;
    Ok(InsertNoteAfterResult {
        note: NoteDto::from_note(&note),
        repositioned_note_ids: placement
            .saved_note_ids
            .iter()
            .skip(1)
            .map(|saved| saved.as_str().to_string())
            .collect(),
        warnings: placement.warnings(),
    })
}

#[cfg(test)]
#[path = "placement_tests.rs"]
mod tests;
