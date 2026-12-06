//! Commands for commentary child objects.
//!
//! Listing and applying pass the PIN session key to core, so the sealed commentary of a PIN-locked
//! note the user unlocked can be read and applied (decision 6); without a key core refuses or
//! blanks it.

use tauri::State;

use syllepsis_core::app::{commentary as app, dto::NoteDto};
use syllepsis_core::model::CommentaryKind;

use crate::book_lock::with_book;
use crate::commands::pinlock::{present, session_key_for_book};
use crate::state::{AppState, CacheScope};

#[tauri::command]
pub fn list_commentary(
    state: State<AppState>,
    parent_note_id: String,
    include_resolved: Option<bool>,
) -> Result<Vec<app::CommentarySummary>, String> {
    with_book!(state, book, {
        let pin_key = session_key_for_book(&state, book);
        app::list_commentary_with_pin_key(
            book,
            &parent_note_id,
            include_resolved.unwrap_or(false),
            pin_key.as_ref(),
        )
        .map_err(|error| error.to_string())
    })
}

#[tauri::command]
pub fn get_commentary(state: State<AppState>, commentary_id: String) -> Result<NoteDto, String> {
    with_book!(state, book, {
        app::get_commentary(book, &commentary_id).map_err(|error| error.to_string())
    })
}

#[tauri::command]
pub fn create_commentary(
    state: State<AppState>,
    parent_note_id: String,
    kind: CommentaryKind,
    body: String,
) -> Result<NoteDto, String> {
    with_book!(state, book, {
        app::create_commentary(book, &parent_note_id, kind, &body)
            .map_err(|error| error.to_string())
    })
}

#[tauri::command]
pub fn update_commentary(state: State<AppState>, commentary: NoteDto) -> Result<NoteDto, String> {
    with_book!(state, book, {
        app::update_commentary(book, commentary).map_err(|error| error.to_string())
    })
}

#[tauri::command]
pub fn apply_commentary(
    state: State<AppState>,
    commentary_id: String,
    options: Option<app::ApplyCommentaryOptions>,
) -> Result<NoteDto, String> {
    with_book!(state, book, {
        let pin_key = session_key_for_book(&state, book);
        let updated = app::apply_commentary_with_pin_key(
            book,
            &commentary_id,
            options.unwrap_or_default(),
            pin_key.as_ref(),
        )
        .map_err(|error| error.to_string())?;
        // Skips PIN-locked notes itself: no embedding is derived from their text.
        let _ = state.local_ai.enqueue_note(book, updated.id.clone(), false);
        state.invalidate_derived_caches(CacheScope::for_note_ids([updated.id.as_str()]));
        // Core returns a PIN-locked parent blanked; the editor needs the unlocked text back.
        let mut session = state.pin_session.lock().unwrap();
        Ok(present(book, updated, &mut session))
    })
}

#[tauri::command]
pub fn dismiss_commentary(
    state: State<AppState>,
    commentary_id: String,
) -> Result<NoteDto, String> {
    with_book!(state, book, {
        app::dismiss_commentary(book, &commentary_id).map_err(|error| error.to_string())
    })
}

#[tauri::command]
pub fn pin_commentary(state: State<AppState>, commentary_id: String) -> Result<NoteDto, String> {
    with_book!(state, book, {
        app::pin_commentary(book, &commentary_id).map_err(|error| error.to_string())
    })
}
