//! Commands that cut one note into two: split (at an offset or before a heading) and extract a
//! range to a linked note.

use serde::Serialize;
use tauri::{AppHandle, State};

use syllepsis_core::app::{commands as app, dto::NoteDto};
use syllepsis_core::storage::Book;

use crate::book_lock::with_book;
use crate::commands::publish::refresh_git_exclusion_after_flag_change;
use crate::state::{AppState, CacheScope};

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SplitNoteResult {
    pub first: NoteDto,
    pub second: NoteDto,
    /// Ordering problems after a split that did happen (see `app::SplitNoteOutcome`).
    pub placement_warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ExtractNoteRangeResult {
    /// The original note, with a link where the moved text was.
    pub source: NoteDto,
    pub extracted: NoteDto,
    /// Ordering problems after an extract that did happen (see `app::ExtractNoteRangeOutcome`).
    pub placement_warnings: Vec<String>,
}

#[tauri::command]
pub fn split_note(
    app_handle: AppHandle,
    state: State<AppState>,
    request: app::SplitNoteRequest,
) -> Result<SplitNoteResult, String> {
    with_book!(state, book, {
        let outcome = app::split_note(book, request).map_err(|e| e.to_string())?;
        after_note_restructured(
            &app_handle,
            &state,
            book,
            [&outcome.first.id, &outcome.second.id],
            outcome.repositioned_note_ids,
        )?;
        Ok(SplitNoteResult {
            first: outcome.first,
            second: outcome.second,
            placement_warnings: outcome.placement_warnings,
        })
    })
}

#[tauri::command]
pub fn extract_note_range(
    app_handle: AppHandle,
    state: State<AppState>,
    request: app::ExtractNoteRangeRequest,
) -> Result<ExtractNoteRangeResult, String> {
    with_book!(state, book, {
        let outcome = app::extract_note_range(book, request).map_err(|e| e.to_string())?;
        after_note_restructured(
            &app_handle,
            &state,
            book,
            [&outcome.source.id, &outcome.extracted.id],
            outcome.repositioned_note_ids,
        )?;
        Ok(ExtractNoteRangeResult {
            source: outcome.source,
            extracted: outcome.extracted,
            placement_warnings: outcome.placement_warnings,
        })
    })
}

/// The headings a "Split before this heading" can choose, from the editor's (possibly unsaved)
/// body text. Pure parsing: no book needed.
#[tauri::command]
pub fn note_heading_split_points(body: String) -> Vec<app::HeadingSplitPoint> {
    app::heading_split_points(&body)
}

/// Shared follow-up once both notes of a split or extract are saved.
fn after_note_restructured(
    app_handle: &AppHandle,
    state: &AppState,
    book: &Book,
    [original_id, new_note_id]: [&String; 2],
    repositioned_note_ids: Vec<String>,
) -> Result<(), String> {
    let _ = state
        .local_ai
        .enqueue_note(book, original_id.clone(), false);
    let _ = state
        .local_ai
        .enqueue_note(book, new_note_id.clone(), false);
    state.invalidate_derived_caches(CacheScope::All);
    // Both notes changed, and the original's former successors now follow the new note; an
    // editor open on any of them holds stale text or `prior` and must reload before it saves.
    let mut updated_note_ids = vec![original_id.clone(), new_note_id.clone()];
    for note_id in repositioned_note_ids {
        if !updated_note_ids.contains(&note_id) {
            updated_note_ids.push(note_id);
        }
    }
    for note_id in updated_note_ids {
        crate::commands::llm::emit_note_updated(app_handle, note_id);
    }
    // The new note is a new file that inherits the original's withholding.
    refresh_git_exclusion_after_flag_change(book)
}
