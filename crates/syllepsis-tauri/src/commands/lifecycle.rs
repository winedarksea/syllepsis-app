//! Commands for the privacy & lifecycle policy (Phase 6, privacy-security.md): private/archived/
//! locked toggles, the delayed-deletion flow with its purge, and the centralized policy overview.

use tauri::State;

use syllepsis_core::app::dto::NoteDto;
use syllepsis_core::app::lifecycle::{self as app, PolicyOverview, TrashPurgeOutcome};
use syllepsis_core::model::LockMode;

use crate::book_lock::with_book;
use crate::state::{AppState, CacheScope};

/// The "what is restricted in this book" snapshot for the policy panel.
#[tauri::command]
pub fn policy_overview(state: State<AppState>) -> Result<PolicyOverview, String> {
    with_book!(state, book, {
        app::policy_overview(book).map_err(|e| e.to_string())
    })
}

/// Toggle a note's `private` **preset**: turns the three independent capabilities (hidden,
/// exclude-from-search, exclude-from-publish) on or off together.
#[tauri::command]
pub fn set_note_private(
    state: State<AppState>,
    id: String,
    private: bool,
) -> Result<NoteDto, String> {
    with_book!(state, book, {
        let updated = app::set_note_private(book, &id, private).map_err(|e| e.to_string())?;
        crate::commands::publish::refresh_git_exclusion_after_flag_change(book)?;
        state.invalidate_derived_caches(CacheScope::for_note_ids([updated.id.as_str()]));
        Ok(updated)
    })
}

/// Toggle a note's `hidden` flag (out of the main UI / default views / exports).
#[tauri::command]
pub fn set_note_hidden(
    state: State<AppState>,
    id: String,
    hidden: bool,
) -> Result<NoteDto, String> {
    with_book!(state, book, {
        let updated = app::set_note_hidden(book, &id, hidden).map_err(|e| e.to_string())?;
        // Hiding changes the default corpus the graph/RAG build over.
        state.invalidate_derived_caches(CacheScope::for_note_ids([updated.id.as_str()]));
        Ok(updated)
    })
}

/// Toggle a note's `exclude_from_search` flag (out of search + RAG retrieval).
#[tauri::command]
pub fn set_note_exclude_from_search(
    state: State<AppState>,
    id: String,
    exclude: bool,
) -> Result<NoteDto, String> {
    with_book!(state, book, {
        let updated =
            app::set_note_exclude_from_search(book, &id, exclude).map_err(|e| e.to_string())?;
        state.invalidate_derived_caches(CacheScope::for_note_ids([updated.id.as_str()]));
        Ok(updated)
    })
}

/// Toggle a note's `exclude_from_publish` flag (gitignored + withheld from the publish). Publish
/// reads from disk, so this does not invalidate the in-memory graph/RAG corpus.
#[tauri::command]
pub fn set_note_exclude_from_publish(
    state: State<AppState>,
    id: String,
    exclude: bool,
) -> Result<NoteDto, String> {
    with_book!(state, book, {
        let updated =
            app::set_note_exclude_from_publish(book, &id, exclude).map_err(|e| e.to_string())?;
        crate::commands::publish::refresh_git_exclusion_after_flag_change(book)?;
        Ok(updated)
    })
}

/// Toggle a note's archived flag (hidden from default views, reversible).
#[tauri::command]
pub fn set_note_archived(
    state: State<AppState>,
    id: String,
    archived: bool,
) -> Result<NoteDto, String> {
    with_book!(state, book, {
        let updated = app::set_note_archived(book, &id, archived).map_err(|e| e.to_string())?;
        state.invalidate_derived_caches(CacheScope::for_note_ids([updated.id.as_str()]));
        Ok(updated)
    })
}

/// Set a note's lock mode (`none`, `unlock_delay`, or `fact_check_gate`). `none` on a locked note
/// records a removal request that applies after `privacy.confirmation_delay_hours` (or at once
/// when that is 0, or when the existing request is already due).
#[tauri::command]
pub fn set_note_lock(
    state: State<AppState>,
    id: String,
    mode: LockMode,
) -> Result<NoteDto, String> {
    with_book!(state, book, {
        app::set_note_lock(book, &id, mode).map_err(|e| e.to_string())
    })
}

/// Withdraw a pending lock removal; the lock stays in force.
#[tauri::command]
pub fn cancel_note_unlock_request(state: State<AppState>, id: String) -> Result<NoteDto, String> {
    with_book!(state, book, {
        app::cancel_unlock_request(book, &id).map_err(|e| e.to_string())
    })
}

/// When a note's pending lock removal takes effect (RFC 3339), or `None` when none is pending.
#[tauri::command]
pub fn note_unlock_effective_at(
    state: State<AppState>,
    id: String,
) -> Result<Option<String>, String> {
    with_book!(state, book, {
        app::note_unlock_request_effective_at(book, &id)
            .map(|effective_at| effective_at.map(|instant| instant.to_rfc3339()))
            .map_err(|e| e.to_string())
    })
}

/// Toggle a category's `private` **preset**: turns all three independent capabilities on or off
/// together for the category.
#[tauri::command]
pub fn set_category_private(
    state: State<AppState>,
    name: String,
    private: bool,
) -> Result<(), String> {
    with_book!(state, book, {
        app::set_category_private(book, &name, private).map_err(|e| e.to_string())?;
        crate::commands::publish::refresh_git_exclusion_after_flag_change(book)?;
        state.invalidate_derived_caches(CacheScope::All);
        Ok(())
    })
}

/// Toggle a category's `hidden` flag (the category itself leaves the sidebar and facets; its
/// notes stay visible).
#[tauri::command]
pub fn set_category_hidden(
    state: State<AppState>,
    name: String,
    hidden: bool,
) -> Result<(), String> {
    with_book!(state, book, {
        app::set_category_hidden(book, &name, hidden).map_err(|e| e.to_string())?;
        state.invalidate_derived_caches(CacheScope::All);
        Ok(())
    })
}

/// Toggle a category's `hide_tagged_notes` flag (its tagged notes are hidden from default views,
/// the graph, exports and the API).
#[tauri::command]
pub fn set_category_hide_tagged_notes(
    state: State<AppState>,
    name: String,
    hide: bool,
) -> Result<(), String> {
    with_book!(state, book, {
        app::set_category_hide_tagged_notes(book, &name, hide).map_err(|e| e.to_string())?;
        state.invalidate_derived_caches(CacheScope::All);
        Ok(())
    })
}

/// How many notes `hide_tagged_notes` on `name` would hide, for the confirm dialog.
#[tauri::command]
pub fn category_tagged_note_count(state: State<AppState>, name: String) -> Result<usize, String> {
    with_book!(state, book, {
        app::category_tagged_note_count(book, &name).map_err(|e| e.to_string())
    })
}

/// How many notes tagged `name` a category currently hides (count-only line on the category page).
#[tauri::command]
pub fn category_hidden_note_count(state: State<AppState>, name: String) -> Result<usize, String> {
    with_book!(state, book, {
        app::category_hidden_note_count(book, &name).map_err(|e| e.to_string())
    })
}

/// Toggle a category's `exclude_from_search` flag.
#[tauri::command]
pub fn set_category_exclude_from_search(
    state: State<AppState>,
    name: String,
    exclude: bool,
) -> Result<(), String> {
    with_book!(state, book, {
        app::set_category_exclude_from_search(book, &name, exclude).map_err(|e| e.to_string())?;
        state.invalidate_derived_caches(CacheScope::All);
        Ok(())
    })
}

/// Toggle a category's `exclude_from_publish` flag (publish reads from disk; no corpus invalidation).
#[tauri::command]
pub fn set_category_exclude_from_publish(
    state: State<AppState>,
    name: String,
    exclude: bool,
) -> Result<(), String> {
    with_book!(state, book, {
        app::set_category_exclude_from_publish(book, &name, exclude).map_err(|e| e.to_string())?;
        crate::commands::publish::refresh_git_exclusion_after_flag_change(book)?;
        Ok(())
    })
}

/// Mark a note for deletion (starts the deletion-delay window instead of removing it now).
#[tauri::command]
pub fn request_deletion(state: State<AppState>, id: String) -> Result<NoteDto, String> {
    with_book!(state, book, {
        let updated = app::request_deletion(book, &id).map_err(|e| e.to_string())?;
        state.invalidate_derived_caches(CacheScope::for_note_ids([updated.id.as_str()]));
        Ok(updated)
    })
}

/// Cancel a pending deletion.
#[tauri::command]
pub fn restore_note(
    state: State<AppState>,
    id: String,
) -> Result<syllepsis_core::app::lifecycle::RestoredNote, String> {
    with_book!(state, book, {
        let updated = app::restore_note(book, &id).map_err(|e| e.to_string())?;
        state.invalidate_derived_caches(CacheScope::for_note_ids([updated.note.id.as_str()]));
        Ok(updated)
    })
}

/// Permanently remove every note whose deletion delay elapsed or `vanish_at` passed; returns the
/// purged ids (plus lock-mode notes kept back by the confirmation delay, and locks whose removal
/// request became due). The shell calls this on startup and from a "sweep now" action.
#[tauri::command]
pub fn purge_expired(state: State<AppState>) -> Result<TrashPurgeOutcome, String> {
    with_book!(state, book, {
        let outcome = app::purge_expired_now(book).map_err(|e| e.to_string())?;
        if !outcome.purged.is_empty() {
            state.invalidate_derived_caches(CacheScope::All);
        }
        Ok(outcome)
    })
}

/// Permanently remove every note in the trash immediately, ignoring the deletion delay; lock-mode
/// notes trashed within the confirmation delay are skipped and reported.
#[tauri::command]
pub fn purge_all_trash(state: State<AppState>) -> Result<TrashPurgeOutcome, String> {
    with_book!(state, book, {
        let outcome = app::purge_all_trash(book).map_err(|e| e.to_string())?;
        if !outcome.purged.is_empty() {
            state.invalidate_derived_caches(CacheScope::All);
        }
        Ok(outcome)
    })
}

/// Permanently delete a Picture/Drawing note and its tracked asset immediately.
#[tauri::command]
pub fn delete_image_object_now(state: State<AppState>, id: String) -> Result<(), String> {
    with_book!(state, book, {
        app::delete_image_object_now(book, &id).map_err(|e| e.to_string())?;
        state.invalidate_derived_caches(CacheScope::for_note_ids([id.as_str()]));
        Ok(())
    })
}
