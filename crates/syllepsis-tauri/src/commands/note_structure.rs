//! Commands that cut one note into two: split (at an offset or before a heading) and extract a
//! range to a linked note.

use serde::Serialize;
use tauri::{AppHandle, State};

use syllepsis_core::app::{commands as app, dto::NoteDto};
use syllepsis_core::storage::Book;

use crate::book_lock::with_book;
use crate::commands::publish::refresh_git_exclusion_after_committed_writes;
use crate::state::{AppState, CacheScope};

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SplitNoteResult {
    pub first: NoteDto,
    pub second: NoteDto,
    /// Problems after a split that did happen: ordering (see `app::SplitNoteOutcome`) or a failed
    /// git-exclusion refresh.
    pub placement_warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ExtractNoteRangeResult {
    /// The original note, with a link where the moved text was.
    pub source: NoteDto,
    pub extracted: NoteDto,
    /// Problems after an extract that did happen: ordering (see `app::ExtractNoteRangeOutcome`) or
    /// a failed git-exclusion refresh.
    pub placement_warnings: Vec<String>,
}

#[tauri::command]
pub fn split_note(
    app_handle: AppHandle,
    state: State<AppState>,
    request: app::SplitNoteRequest,
) -> Result<SplitNoteResult, String> {
    let (result, updated_note_ids) = split_note_with_state(&state, request)?;
    announce_updated_notes(&app_handle, updated_note_ids);
    Ok(result)
}

/// [`split_note`] without the window events: also returns the ids of every note an open editor
/// must reload.
pub(crate) fn split_note_with_state(
    state: &AppState,
    request: app::SplitNoteRequest,
) -> Result<(SplitNoteResult, Vec<String>), String> {
    with_book!(state, book, {
        let outcome = app::split_note(book, request).map_err(|e| e.to_string())?;
        let mut placement_warnings = outcome.placement_warnings;
        let updated_note_ids = after_note_restructured(
            state,
            book,
            [&outcome.first.id, &outcome.second.id],
            outcome.repositioned_note_ids,
            &mut placement_warnings,
        );
        let result = SplitNoteResult {
            first: outcome.first,
            second: outcome.second,
            placement_warnings,
        };
        Ok((result, updated_note_ids))
    })
}

#[tauri::command]
pub fn extract_note_range(
    app_handle: AppHandle,
    state: State<AppState>,
    request: app::ExtractNoteRangeRequest,
) -> Result<ExtractNoteRangeResult, String> {
    let (result, updated_note_ids) = extract_note_range_with_state(&state, request)?;
    announce_updated_notes(&app_handle, updated_note_ids);
    Ok(result)
}

/// [`extract_note_range`] without the window events: also returns the ids of every note an open
/// editor must reload.
pub(crate) fn extract_note_range_with_state(
    state: &AppState,
    request: app::ExtractNoteRangeRequest,
) -> Result<(ExtractNoteRangeResult, Vec<String>), String> {
    with_book!(state, book, {
        let outcome = app::extract_note_range(book, request).map_err(|e| e.to_string())?;
        let mut placement_warnings = outcome.placement_warnings;
        let updated_note_ids = after_note_restructured(
            state,
            book,
            [&outcome.source.id, &outcome.extracted.id],
            outcome.repositioned_note_ids,
            &mut placement_warnings,
        );
        let result = ExtractNoteRangeResult {
            source: outcome.source,
            extracted: outcome.extracted,
            placement_warnings,
        };
        Ok((result, updated_note_ids))
    })
}

/// The headings a "Split before this heading" can choose, from the editor's (possibly unsaved)
/// body text. Pure parsing: no book needed.
#[tauri::command]
pub fn note_heading_split_points(body: String) -> Vec<app::HeadingSplitPoint> {
    app::heading_split_points(&body)
}

/// Shared follow-up once both notes of a split or extract are saved. Returns every note whose text
/// or `prior` changed. Nothing here may fail the command: both notes are already saved, and an
/// error would invite a retry that cuts the shortened original again, so a failed git-exclusion
/// refresh joins `warnings` instead.
fn after_note_restructured(
    state: &AppState,
    book: &Book,
    [original_id, new_note_id]: [&String; 2],
    repositioned_note_ids: Vec<String>,
    warnings: &mut Vec<String>,
) -> Vec<String> {
    let _ = state
        .local_ai
        .enqueue_note(book, original_id.clone(), false);
    let _ = state
        .local_ai
        .enqueue_note(book, new_note_id.clone(), false);
    state.invalidate_derived_caches(CacheScope::All);
    // The new note is a new file that inherits the original's withholding.
    if let Some(warning) =
        refresh_git_exclusion_after_committed_writes(book, "Both notes were saved")
    {
        warnings.push(warning);
    }
    // Both notes changed, and the original's former successors now follow the new note; an
    // editor open on any of them holds stale text or `prior` and must reload before it saves.
    let mut updated_note_ids = vec![original_id.clone(), new_note_id.clone()];
    for note_id in repositioned_note_ids {
        if !updated_note_ids.contains(&note_id) {
            updated_note_ids.push(note_id);
        }
    }
    updated_note_ids
}

fn announce_updated_notes(app_handle: &AppHandle, updated_note_ids: Vec<String>) {
    for note_id in updated_note_ids {
        crate::commands::llm::emit_note_updated(app_handle, note_id);
    }
}

#[cfg(test)]
#[path = "tests_note_structure.rs"]
mod tests;
