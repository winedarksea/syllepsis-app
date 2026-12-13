//! Placing notes in the book order: similarity-ranked suggestions, tagging with a
//! suggested category, and the "Place in book" dialog's place / remove commands and previews.

use serde::Serialize;
use tauri::{AppHandle, State};

use syllepsis_core::app::commands as app;
use syllepsis_core::app::dto::NoteDto;
use syllepsis_core::id::NoteId;
use syllepsis_core::search::CategoryPrivacyFlags;
use syllepsis_core::storage::{Book, NoteStore};

use crate::book_lock::{with_book, with_book_on_worker};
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

/// After notes' `prior`s were rewritten: drop derived caches, tell open editors (one open on a
/// moved note holds a stale `prior` and must reload before it saves over the new one), and
/// refresh the publish exclusion (moving into or out of a withheld category's section changes
/// whether a note is withheld).
fn announce_order_changes(
    app_handle: &AppHandle,
    state: &AppState,
    book: &Book,
    changed_note_ids: &[String],
) -> Result<(), String> {
    state.invalidate_derived_caches(CacheScope::for_note_ids(
        changed_note_ids.iter().map(String::as_str),
    ));
    for note_id in changed_note_ids {
        crate::commands::llm::emit_note_updated(app_handle, note_id.clone());
    }
    crate::commands::publish::refresh_git_exclusion_after_flag_change(book)
}

/// What `place_note` saved.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct PlaceNoteResult {
    /// The placed note as saved (with `add_category` applied).
    pub note: NoteDto,
    /// Notes that followed the anchor and now follow the placed note.
    pub repositioned_note_ids: Vec<String>,
    /// Successors that could not be moved (see `NotePlacement::warnings`).
    pub warnings: Vec<String>,
}

/// Place note `id` at `target` (after a note, or opening a category's section), then tag it with
/// `add_category`. The one write path of the "Place in book" dialog; the caller saves any unsaved
/// editor text first, since this writes the note from disk. Anchors that are not in the book or
/// are privacy-gated are refused (`placement_targets` never offers them, so only a stale pick
/// reaches that check).
///
/// An `Err` means nothing was written (`app::place_note`'s contract). Once anything is saved the
/// command answers `Ok`, after announcing every saved note; later problems become `warnings`.
#[tauri::command]
pub fn place_note(
    app_handle: AppHandle,
    state: State<AppState>,
    id: String,
    target: app::PlacementTarget,
    add_category: Option<String>,
) -> Result<PlaceNoteResult, String> {
    with_book!(state, book, {
        let note_id = NoteId::parse(&id).map_err(|e| e.to_string())?;
        let placement = app::place_note(book, &note_id, &target, add_category.as_deref())
            .map_err(|e| e.to_string())?;
        let saved_note_ids = note_id_strings(&placement.saved_note_ids);
        let announce_warning = announce_order_changes(&app_handle, &state, book, &saved_note_ids)
            .err()
            .map(publish_refresh_warning);
        let mut result = place_note_result(book, &note_id, &placement)?;
        result.warnings.extend(announce_warning);
        Ok(result)
    })
}

/// The command's answer for a placement already written.
pub(crate) fn place_note_result(
    book: &Book,
    note_id: &NoteId,
    placement: &app::NotePlacement,
) -> Result<PlaceNoteResult, String> {
    let note = book.store.read_note(note_id).map_err(|e| e.to_string())?;
    Ok(PlaceNoteResult {
        note: NoteDto::from_note(&note),
        repositioned_note_ids: note_id_strings(&placement.saved_note_ids[1..]),
        warnings: placement.warnings(),
    })
}

fn note_id_strings(ids: &[NoteId]) -> Vec<String> {
    ids.iter().map(|id| id.as_str().to_string()).collect()
}

fn publish_refresh_warning(error: String) -> String {
    format!(
        "The book order was saved, but the publish exclusion list could not be refreshed: {error}"
    )
}

/// What `place_note` with the same arguments would do; writes nothing. Runs on a worker: it
/// reads every note.
#[tauri::command]
pub async fn preview_note_placement(
    app_handle: AppHandle,
    id: String,
    target: app::PlacementTarget,
    add_category: Option<String>,
) -> Result<app::PlacementPreview, String> {
    with_book_on_worker(app_handle, move |_, _, book| {
        let note_id = NoteId::parse(&id).map_err(|e| e.to_string())?;
        app::preview_note_placement(book, &note_id, &target, add_category.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
}

/// The notes `id` can be placed after, in Book View order (see `app::placement_targets`).
#[tauri::command]
pub async fn placement_targets(
    app_handle: AppHandle,
    id: String,
) -> Result<Vec<app::PlacementTargetNote>, String> {
    with_book_on_worker(app_handle, move |_, _, book| {
        let note_id = NoteId::parse(&id).map_err(|e| e.to_string())?;
        app::placement_targets(book, &note_id).map_err(|e| e.to_string())
    })
    .await
}

/// Take note `id` (and, by `scope`, the rest of its section) out of the book. Nothing is deleted;
/// removed notes return to the Notebox and their followers re-attach (see
/// `app::remove_note_from_book`).
#[tauri::command]
pub fn remove_note_from_book(
    app_handle: AppHandle,
    state: State<AppState>,
    id: String,
    scope: app::RemovalScope,
) -> Result<app::NoteRemoval, String> {
    with_book!(state, book, {
        let note_id = NoteId::parse(&id).map_err(|e| e.to_string())?;
        // An `Err` means nothing was written (`app::remove_note_from_book`'s contract).
        let mut removal =
            app::remove_note_from_book(book, &note_id, scope).map_err(|e| e.to_string())?;
        if let Err(error) =
            announce_order_changes(&app_handle, &state, book, &removal.saved_note_ids)
        {
            removal.warnings.push(publish_refresh_warning(error));
        }
        Ok(removal)
    })
}

/// What `remove_note_from_book` with the same arguments would do; writes nothing.
#[tauri::command]
pub async fn preview_note_removal(
    app_handle: AppHandle,
    id: String,
    scope: app::RemovalScope,
) -> Result<app::NoteRemovalPreview, String> {
    with_book_on_worker(app_handle, move |_, _, book| {
        let note_id = NoteId::parse(&id).map_err(|e| e.to_string())?;
        app::preview_note_removal(book, &note_id, scope).map_err(|e| e.to_string())
    })
    .await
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

/// Tag each of `ids` with `category` (the Notebox's multi-select "Add category"). Every note gets
/// its own outcome in the report, so a partial failure is never silent; an unusable category is
/// an `Err` with nothing written. Each written note is announced like a single `add_note_category`.
#[tauri::command]
pub fn bulk_add_note_category(
    app_handle: AppHandle,
    state: State<AppState>,
    ids: Vec<String>,
    category: String,
) -> Result<app::BulkCategoryReport, String> {
    with_book!(state, book, {
        let mut report =
            app::bulk_add_note_category(book, &ids, &category).map_err(|e| e.to_string())?;
        let written_note_ids: Vec<String> = report.written_note_ids().map(str::to_string).collect();
        if written_note_ids.is_empty() {
            return Ok(report);
        }
        state.invalidate_derived_caches(CacheScope::for_note_ids(
            written_note_ids.iter().map(String::as_str),
        ));
        for note_id in written_note_ids {
            crate::commands::llm::emit_note_updated(&app_handle, note_id);
        }
        // The categories are saved; a failed exclusion refresh must not hide that report.
        if let Err(error) = crate::commands::publish::refresh_git_exclusion_after_flag_change(book)
        {
            report.warnings.push(format!(
                "The categories were added, but the publish exclusion list could not be \
                 refreshed: {error}"
            ));
        }
        Ok(report)
    })
}

#[cfg(test)]
#[path = "placement_tests.rs"]
mod tests;
