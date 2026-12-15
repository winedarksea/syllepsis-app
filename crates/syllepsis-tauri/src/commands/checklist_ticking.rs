//! Reading a note's checklist and ticking one item of it (core `app::tasks::checklist_ticking`).
//! A tick is revision-checked: the view sends the revision it read, and a checklist changed since
//! is refused with `ChecklistCommandError::StaleChecklist` instead of written. Mirrored in
//! `frontend/src/lib/checklistTickErrors.ts`.

use serde::Serialize;
use tauri::{AppHandle, State};

use syllepsis_core::app::tasks::{
    self, NoteChecklist, SavedChecklistItem, SetChecklistItemOutcome,
};
use syllepsis_core::id::NoteId;
use syllepsis_core::storage::{Book, NoteStore};

use crate::book_lock::{lock_book, with_book_on_worker};
use crate::state::{AppState, CacheScope};

/// A note's checklist items as stored, with the revision a tick must send back. A PIN-locked note
/// is refused.
#[tauri::command]
pub async fn note_checklist(
    app_handle: AppHandle,
    note_id: String,
) -> Result<NoteChecklist, String> {
    with_book_on_worker(app_handle, move |_, _, book| {
        tasks::note_checklist(book, &note_id).map_err(|e| e.to_string())
    })
    .await
}

/// A tick's failure; nothing was written in either case. `StaleChecklist` is typed so the view can
/// show the current items and let the user tick again.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum ChecklistCommandError {
    StaleChecklist {
        message: String,
        current_checklist: NoteChecklist,
    },
    Failed {
        message: String,
    },
}

const STALE_CHECKLIST_MESSAGE: &str =
    "the checklist changed since it was read, so nothing was ticked; check it and try again";

impl ChecklistCommandError {
    fn failed(message: impl ToString) -> Self {
        ChecklistCommandError::Failed {
            message: message.to_string(),
        }
    }
}

/// Check or uncheck the item at `item_index` if the checklist is still at `expected_revision`.
/// Never changes the note's status.
#[tauri::command]
pub fn set_checklist_item_checked(
    app_handle: AppHandle,
    state: State<AppState>,
    note_id: String,
    item_index: usize,
    checked: bool,
    expected_revision: String,
) -> Result<SavedChecklistItem, ChecklistCommandError> {
    let saved = set_checklist_item_checked_with_state(
        &state,
        &note_id,
        item_index,
        checked,
        &expected_revision,
    )?;
    // An editor open on the note reloads before it saves over the tick.
    crate::commands::llm::emit_note_updated(&app_handle, saved.note.id.clone());
    Ok(saved)
}

pub(crate) fn set_checklist_item_checked_with_state(
    state: &AppState,
    note_id: &str,
    item_index: usize,
    checked: bool,
    expected_revision: &str,
) -> Result<SavedChecklistItem, ChecklistCommandError> {
    let guard = lock_book(&state.book);
    let book = guard
        .as_ref()
        .ok_or_else(|| ChecklistCommandError::failed("no book is open"))?;
    let outcome =
        tasks::set_checklist_item_checked(book, note_id, item_index, checked, expected_revision)
            .map_err(ChecklistCommandError::failed)?;
    let saved = match outcome {
        SetChecklistItemOutcome::Saved(saved) => *saved,
        SetChecklistItemOutcome::StaleChecklist(current_checklist) => {
            return Err(ChecklistCommandError::StaleChecklist {
                message: STALE_CHECKLIST_MESSAGE.to_string(),
                current_checklist,
            })
        }
    };
    // The tick is saved: a failed enqueue must not read as "not ticked". The note stays stale in
    // the embedding store, so the next whole-book enqueue picks it up.
    if let Err(error) = enqueue_embedding_if_text_changed(state, book, &saved.note.id) {
        tracing::warn!(%error, "could not queue an embedding after a checklist tick");
    }
    state.invalidate_derived_caches(CacheScope::for_note_ids([saved.note.id.as_str()]));
    Ok(saved)
}

fn enqueue_embedding_if_text_changed(
    state: &AppState,
    book: &Book,
    note_id: &str,
) -> Result<(), String> {
    let parsed_id = NoteId::parse(note_id).map_err(|e| e.to_string())?;
    let stored = book
        .store
        .read_note(&parsed_id)
        .map_err(|e| e.to_string())?;
    if state.local_ai.note_has_embedding_work(book, &stored)? {
        state
            .local_ai
            .enqueue_note(book, note_id.to_string(), false)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use syllepsis_core::app::commands::{create_note_with_options, CreateNoteOptions};
    use syllepsis_core::model::ObjectType;

    #[test]
    fn stale_tick_is_a_typed_refusal_carrying_the_current_checklist() {
        let directory = tempfile::tempdir().unwrap();
        let book = Book::create(directory.path().join("book"), "Test Book").unwrap();
        let options = CreateNoteOptions {
            body: Some("- [ ] one\n- [ ] one\n".to_string()),
            ..CreateNoteOptions::default()
        };
        let note =
            create_note_with_options(&book, ObjectType::Note, "Task", None, options).unwrap();
        let read = tasks::note_checklist(&book, &note.id).unwrap();
        let state = AppState::new();
        *lock_book(&state.book) = Some(book);

        let saved =
            set_checklist_item_checked_with_state(&state, &note.id, 1, true, &read.revision)
                .unwrap();
        assert_eq!(saved.note.body, "- [ ] one\n- [x] one\n");

        let error =
            set_checklist_item_checked_with_state(&state, &note.id, 0, true, &read.revision)
                .unwrap_err();
        let wire = serde_json::to_value(&error).unwrap();
        assert_eq!(wire["kind"], "stale_checklist");
        assert_eq!(
            wire["current_checklist"]["revision"],
            saved.checklist.revision
        );
        let unchanged =
            set_checklist_item_checked_with_state(&state, &note.id, 9, true, "any").unwrap_err();
        assert!(matches!(
            unchanged,
            ChecklistCommandError::StaleChecklist { .. }
        ));
    }
}
