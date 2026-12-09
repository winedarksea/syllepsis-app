//! Commands for note CRUD, the unsorted queue, and the continuous book view.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use syllepsis_core::app::{commands as app, dto::NoteDto};
use syllepsis_core::model::{NoteStatus, NoteVisibility, ObjectType};
use syllepsis_core::sort::RenderItem;
use syllepsis_core::storage::NoteStore;

use crate::book_lock::{with_book, with_book_on_worker};
use crate::commands::deferred_category_cleanup::schedule_deferred_category_cleanup;
use crate::commands::plugins::PluginRuntime;
use crate::commands::publish::{
    refresh_git_exclusion_after_flag_change, refresh_git_exclusion_or_notify,
    NoteGitWithholdingInputs,
};
use crate::state::{AppState, CacheScope};

/// The full sorted book as a sequence of render items.
#[tauri::command]
pub async fn book_view(app_handle: AppHandle) -> Result<Vec<RenderItem>, String> {
    with_book_on_worker(app_handle, |_, _, book| {
        app::book_view(book).map_err(|e| e.to_string())
    })
    .await
}

/// Notes awaiting categorization, newest first.
#[tauri::command]
pub async fn unsorted_notes(app_handle: AppHandle) -> Result<Vec<NoteDto>, String> {
    with_book_on_worker(app_handle, |_, state, book| {
        let dtos = app::unsorted_notes(book).map_err(|e| e.to_string())?;
        let mut session = state.pin_session.lock().unwrap();
        Ok(dtos
            .into_iter()
            .map(|dto| crate::commands::pinlock::present(book, dto, &mut session))
            .collect())
    })
    .await
}

/// The sidebar's categories and Notebox count from one note scan (see `SidebarSummary`).
#[tauri::command]
pub async fn sidebar_summary(app_handle: AppHandle) -> Result<app::SidebarSummary, String> {
    with_book_on_worker(app_handle, |_, _, book| {
        app::sidebar_summary(book).map_err(|e| e.to_string())
    })
    .await
}

/// Fetch a single note by id string.
#[tauri::command]
pub async fn get_note(app_handle: AppHandle, id: String) -> Result<NoteDto, String> {
    with_book_on_worker(app_handle, move |_, state, book| {
        let dto = app::get_note(book, &id).map_err(|e| e.to_string())?;
        let mut session = state.pin_session.lock().unwrap();
        Ok(crate::commands::pinlock::present(book, dto, &mut session))
    })
    .await
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct RenderNoteMarkdownRequest {
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub note_id: Option<String>,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub markdown: Option<String>,
}

/// Async because Book View calls it once per note as notes scroll into view; on the main thread
/// each call held the Android WebView's JS thread mid-scroll.
#[tauri::command]
pub async fn render_note_markdown(
    app_handle: AppHandle,
    request: RenderNoteMarkdownRequest,
) -> Result<String, String> {
    with_book_on_worker(app_handle, move |app_handle, _, book| {
        let plugins = app_handle.state::<PluginRuntime>();
        plugins.set_book_root(Some(book.root.clone()));
        app::render_note_markdown(
            book,
            request.note_id.as_deref(),
            request.markdown.as_deref(),
            &|lang, code| plugins.render_code_block(lang, code),
        )
        .map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn note_neighbors(
    app_handle: AppHandle,
    note_id: String,
) -> Result<app::NoteNeighbors, String> {
    with_book_on_worker(app_handle, move |_, _, book| {
        app::note_neighbors(book, &note_id).map_err(|e| e.to_string())
    })
    .await
}

/// Every visible note, title-sorted (backs the graph view). With `body_preview`, each body is cut
/// to a short preview (`NoteDto::into_body_preview`) for list cards; such DTOs cannot be saved.
#[tauri::command]
pub async fn list_notes(
    app_handle: AppHandle,
    visibility: Option<NoteVisibility>,
    body_preview: Option<bool>,
) -> Result<Vec<NoteDto>, String> {
    with_book_on_worker(app_handle, move |_, state, book| {
        let dtos = app::list_notes_with_visibility(book, visibility.unwrap_or_default())
            .map_err(|e| e.to_string())?;
        let mut session = state.pin_session.lock().unwrap();
        Ok(dtos
            .into_iter()
            // Cut after `present`, which rebuilds an unlocked note's DTO from the decrypted body.
            .map(|dto| crate::commands::pinlock::present(book, dto, &mut session))
            .map(|dto| match body_preview {
                Some(true) => dto.into_body_preview(app::LIST_BODY_PREVIEW_MAX_CHARS),
                _ => dto,
            })
            .collect())
    })
    .await
}

/// Note files that failed to load on the last scan (bad frontmatter, unparseable id or body).
/// Call after `list_notes`/`unsorted_notes`, which populate this; the affected files are left
/// untouched on disk.
#[tauri::command]
pub async fn note_load_issues(
    app_handle: AppHandle,
) -> Result<Vec<syllepsis_core::storage::NoteLoadIssue>, String> {
    with_book_on_worker(app_handle, |_, _, book| Ok(app::note_load_issues(book))).await
}

/// Create a new note, optionally inheriting categories from `inherit_from`.
#[tauri::command]
pub fn create_note(
    state: State<AppState>,
    object_type: ObjectType,
    title: String,
    inherit_from: Option<String>,
    options: Option<app::CreateNoteOptions>,
) -> Result<NoteDto, String> {
    with_book!(state, book, {
        let created = app::create_note_with_options(
            book,
            object_type,
            &title,
            inherit_from.as_deref(),
            options.unwrap_or_default(),
        )
        .map_err(|e| e.to_string())?;
        let _ = state.local_ai.enqueue_note(book, created.id.clone(), false);
        // Inherited categories or a placement can withhold the new note from the start.
        refresh_git_exclusion_after_flag_change(book)?;
        Ok(created)
    })
}

/// Persist edits to a note (bumps updated timestamp, folds inline #tags).
///
/// A locked note's `summary`/`body` can only change when the incoming DTO carries real plaintext
/// (`unlocked: true`, from `present()` on the read side) *and* the session currently holds a key —
/// otherwise a locked note's ciphertext is preserved untouched and only its other fields (title,
/// categories, …) move, so a locked note can still be retitled without unlocking. Trying to save
/// actual content changes to a locked note while the session is locked is the one case that
/// surfaces a typed error the frontend turns into the unlock modal (privacy-security.md
/// "PIN-Locked Notes").
///
/// A save that dropped a category reference queues the unused-category cleanup to run after this
/// returns (see `deferred_category_cleanup`), so autosave never scans the book.
#[tauri::command]
pub fn update_note(
    app_handle: AppHandle,
    state: State<AppState>,
    note: NoteDto,
) -> Result<NoteDto, String> {
    let mut category_cleanup_owed = false;
    let saved = save_note_recording_owed_cleanup(&state, note, &mut category_cleanup_owed);
    // Scheduled even when a step after the write failed (git exclusion, embedding queue): the
    // note is on disk either way, and so is the category reference it dropped.
    if category_cleanup_owed {
        schedule_deferred_category_cleanup(&app_handle);
    }
    saved.map(|outcome| outcome.note)
}

/// The save, without scheduling the cleanup it may owe (`category_cleanup_needed`). For tests.
#[cfg(test)]
pub(crate) fn update_note_with_state(
    state: &AppState,
    note: NoteDto,
) -> Result<app::NoteSaveOutcome, String> {
    let mut category_cleanup_owed = false;
    save_note_recording_owed_cleanup(state, note, &mut category_cleanup_owed)
}

/// `category_cleanup_owed` is set as soon as the note is written, so an error from a later step
/// cannot lose it.
fn save_note_recording_owed_cleanup(
    state: &AppState,
    note: NoteDto,
    category_cleanup_owed: &mut bool,
) -> Result<app::NoteSaveOutcome, String> {
    with_book!(state, book, {
        let note_id = syllepsis_core::id::NoteId::parse(&note.id).map_err(|e| e.to_string())?;
        // An unreadable stored note (parse/I/O error) or a vanished one must refuse the save: as a
        // "new note" it would skip the PIN guard below and could overwrite a conflicted file or
        // recreate a deleted locked note as plaintext. `app::update_note` enforces the same.
        let stored = book
            .store
            .read_note_if_exists(&note_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| {
                format!(
                    "note {} no longer exists on disk; reload before saving",
                    note.id
                )
            })?;
        let mut note = note;
        if stored.is_pin_locked() {
            if note.unlocked {
                let key = {
                    let mut session = state.pin_session.lock().unwrap();
                    let key = session
                        .key()
                        .cloned()
                        .ok_or_else(|| "book is locked".to_string())?;
                    session.touch(std::time::SystemTime::now());
                    key
                };
                // Locked notes skip core's CRDT stale-save merge (ciphertext), so a stale editor
                // must be caught here, where the key can decrypt the stored body.
                app::refuse_stale_pin_locked_editor_save(
                    &stored,
                    &note.body,
                    note.baseline_body.as_deref(),
                    &key,
                )
                .map_err(|e| e.to_string())?;
                let mut ciphertext_note = stored.clone();
                syllepsis_core::pinlock::encrypt_for_save(
                    &mut ciphertext_note,
                    &note.summary,
                    &note.body,
                    &key,
                )
                .map_err(|e| e.to_string())?;
                note.summary = ciphertext_note.summary;
                note.body = ciphertext_note.body;
                note.encryption = ciphertext_note.encryption;
                note.metadata.locked_asset_refs = ciphertext_note.metadata.locked_asset_refs;
            } else {
                // Not unlocked (or a stale/placeholder DTO): never let this touch ciphertext —
                // only non-content fields (title, categories, …) can move.
                note.summary = stored.summary.clone();
                note.body = stored.body.clone();
                note.encryption = stored.encryption.clone();
                note.metadata.locked_asset_refs = stored.metadata.locked_asset_refs.clone();
            }
        }
        let was_pin_locked = stored.is_pin_locked();
        let withholding_before = NoteGitWithholdingInputs::of(&stored);
        let app::NoteSaveOutcome {
            note: updated,
            category_cleanup_needed,
        } = app::update_note_deferring_category_cleanup(book, note).map_err(|e| e.to_string())?;
        *category_cleanup_owed = category_cleanup_needed;
        let stored = book
            .store
            .read_note(&syllepsis_core::id::NoteId::parse(&updated.id).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        // The Private chip saves through here, so a terminal `git add -A` must not stage a note
        // that just became withheld.
        if NoteGitWithholdingInputs::of(&stored) != withholding_before {
            refresh_git_exclusion_after_flag_change(book)?;
        }
        // Locked notes never get automatic embedding jobs — no plaintext-derived artifact should
        // be generated from content the session may not even be able to see.
        if !was_pin_locked
            && syllepsis_core::embeddings::note_embedding_is_stale(book, &stored)
                .map_err(|e| e.to_string())?
        {
            state
                .local_ai
                .enqueue_note(book, updated.id.clone(), false)?;
        }
        state.invalidate_derived_caches(CacheScope::for_note_ids([updated.id.as_str()]));
        // Without this, saving any metadata change on an already-unlocked locked note (including
        // the lock toggle itself, which marks the note dirty and triggers an autosave) would
        // re-blank the response and flip `unlocked` back to false in the UI even though the
        // session still holds the key.
        let mut session = state.pin_session.lock().unwrap();
        Ok(app::NoteSaveOutcome {
            note: crate::commands::pinlock::present(book, updated, &mut session),
            category_cleanup_needed,
        })
    })
}

#[tauri::command]
pub fn set_note_workflow_status(
    state: State<AppState>,
    id: String,
    status: Option<NoteStatus>,
    today_date: String,
) -> Result<NoteDto, String> {
    with_book!(state, book, {
        let updated = app::set_note_workflow_status(book, &id, status, &today_date)
            .map_err(|e| e.to_string())?;
        state.invalidate_derived_caches(CacheScope::for_note_ids([updated.id.as_str()]));
        Ok(updated)
    })
}

/// Fork a note: new identity, lineage recorded.
#[tauri::command]
pub fn fork_note(state: State<AppState>, id: String) -> Result<NoteDto, String> {
    with_book!(state, book, {
        let forked = app::fork_note(book, &id).map_err(|e| e.to_string())?;
        let _ = state.local_ai.enqueue_note(book, forked.id.clone(), false);
        state.invalidate_derived_caches(CacheScope::for_note_ids([forked.id.as_str()]));
        // A fork copies the original's categories and flags, so it may be withheld too.
        refresh_git_exclusion_after_flag_change(book)?;
        Ok(forked)
    })
}

/// Delete a note by id, routed through the soft-delete lifecycle rather than removing the file
/// outright: pictures/drawings are purged immediately (their asset has no separate lifecycle),
/// everything else is marked for deletion and only purged once the configured delay elapses.
fn delete_note_via_lifecycle(book: &syllepsis_core::storage::Book, id: &str) -> Result<(), String> {
    let note_id = syllepsis_core::id::NoteId::parse(id).map_err(|e| e.to_string())?;
    let note = book.store.read_note(&note_id).map_err(|e| e.to_string())?;
    if matches!(note.object_type, ObjectType::Picture | ObjectType::Drawing) {
        syllepsis_core::app::lifecycle::delete_image_object_now(book, id).map_err(|e| e.to_string())
    } else {
        syllepsis_core::app::lifecycle::request_deletion(book, id)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// Delete a note by id. The frontend never calls this command directly (only `request_deletion`,
/// `purge_*`, and `delete_image_object_now`), but it stays registered on the IPC surface, so
/// anything that did call it goes through [`delete_note_via_lifecycle`]'s safety net rather than
/// an instant, unrecoverable delete.
#[tauri::command]
pub fn delete_note(state: State<AppState>, id: String) -> Result<(), String> {
    with_book!(state, book, { delete_note_via_lifecycle(book, &id) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use syllepsis_core::app::commands::create_note;
    use syllepsis_core::app::lifecycle::restore_note;
    use syllepsis_core::storage::Book;

    fn book() -> (tempfile::TempDir, Book) {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::create(dir.path(), "Test").unwrap();
        (dir, book)
    }

    #[test]
    fn delete_note_marks_for_deletion_instead_of_removing_the_file() {
        let (_dir, book) = book();
        let note = create_note(&book, ObjectType::Note, "doomed", None).unwrap();

        delete_note_via_lifecycle(&book, &note.id).unwrap();

        // The file is still on disk (marked, not removed) and can be restored.
        let stored = book
            .store
            .read_note(&syllepsis_core::id::NoteId::parse(&note.id).unwrap())
            .unwrap();
        assert!(stored.metadata.lifecycle.marked_for_deletion_at.is_some());

        restore_note(&book, &note.id).unwrap();
        let restored = book
            .store
            .read_note(&syllepsis_core::id::NoteId::parse(&note.id).unwrap())
            .unwrap();
        assert!(restored.metadata.lifecycle.marked_for_deletion_at.is_none());
    }

    #[test]
    fn delete_note_purges_pictures_and_drawings_immediately() {
        let (_dir, book) = book();
        // No tracked asset needed to exercise the routing: pictures/drawings without a
        // resolvable asset simply skip the file removal and still purge the note itself.
        let note = create_note(&book, ObjectType::Drawing, "sketch", None).unwrap();

        delete_note_via_lifecycle(&book, &note.id).unwrap();

        assert!(book
            .store
            .read_note(&syllepsis_core::id::NoteId::parse(&note.id).unwrap())
            .is_err());
    }
}

/// Serve a tracked image asset as a self-contained data URL.
#[tauri::command]
pub async fn asset_data(
    app_handle: AppHandle,
    asset_uuid: String,
) -> Result<Option<String>, String> {
    with_book_on_worker(app_handle, move |_, _, book| {
        let Some((path, media_type)) =
            syllepsis_core::app::image_assets::asset_file(book, &asset_uuid)
                .map_err(|e| e.to_string())?
        else {
            return Ok(None);
        };
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        use base64::Engine as _;
        Ok(Some(format!(
            "data:{media_type};base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        )))
    })
    .await
}

/// Create a new blank Drawing note with an empty Excalidraw canvas as the SVG asset.
#[tauri::command]
pub fn create_drawing(
    app_handle: AppHandle,
    state: State<AppState>,
    title: String,
) -> Result<NoteDto, String> {
    with_book!(state, book, {
        let dto = syllepsis_core::app::image_assets::create_drawing_object(book, &title)
            .map_err(|e| e.to_string())?;
        let _ = state.local_ai.enqueue_note(book, dto.id.clone(), false);
        state.invalidate_derived_caches(CacheScope::for_note_ids([dto.id.as_str()]));
        refresh_git_exclusion_or_notify(&app_handle, book, "drawing created");
        Ok(dto)
    })
}

/// Save the Excalidraw-exported SVG for a Drawing note (validates, then atomically overwrites).
#[tauri::command]
pub fn save_drawing_svg(
    state: State<AppState>,
    note_id: String,
    svg: String,
) -> Result<NoteDto, String> {
    with_book!(state, book, {
        let dto = syllepsis_core::app::image_assets::save_drawing_svg(book, &note_id, &svg)
            .map_err(|e| e.to_string())?;
        // The drawing's pixels are its image vector's source: re-embed, and drop cached
        // vectors so search stops serving the old drawing's centroid meanwhile.
        let _ = state.local_ai.enqueue_note(book, dto.id.clone(), false);
        state.invalidate_derived_caches(CacheScope::for_note_ids([dto.id.as_str()]));
        Ok(dto)
    })
}

/// Return the raw SVG text for a Drawing note's asset, used to seed the Excalidraw editor.
#[tauri::command]
pub async fn read_drawing_svg(app_handle: AppHandle, note_id: String) -> Result<String, String> {
    with_book_on_worker(app_handle, move |_, _, book| {
        syllepsis_core::app::image_assets::read_drawing_svg(book, &note_id)
            .map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn note_embedding_details(
    app_handle: AppHandle,
    note_id: String,
) -> Result<app::NoteEmbeddingDetails, String> {
    with_book_on_worker(app_handle, move |_, _, book| {
        app::note_embedding_details(book, &note_id).map_err(|e| e.to_string())
    })
    .await
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SplitNoteResult {
    pub first: NoteDto,
    pub second: NoteDto,
    /// Ordering problems after a split that did happen (see `app::SplitNoteOutcome`).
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
        let _ = state
            .local_ai
            .enqueue_note(book, outcome.first.id.clone(), false);
        let _ = state
            .local_ai
            .enqueue_note(book, outcome.second.id.clone(), false);
        state.invalidate_derived_caches(CacheScope::All);
        // Both halves changed, and the original's former successors now follow the tail; an
        // editor open on any of them holds stale text or `prior` and must reload before it saves.
        let mut updated_note_ids = vec![outcome.first.id.clone(), outcome.second.id.clone()];
        for note_id in outcome.repositioned_note_ids {
            if !updated_note_ids.contains(&note_id) {
                updated_note_ids.push(note_id);
            }
        }
        for note_id in updated_note_ids {
            crate::commands::llm::emit_note_updated(&app_handle, note_id);
        }
        // The new second half is a new file that inherits the original's withholding.
        refresh_git_exclusion_after_flag_change(book)?;
        Ok(SplitNoteResult {
            first: outcome.first,
            second: outcome.second,
            placement_warnings: outcome.placement_warnings,
        })
    })
}

/// Aggregate statistics about the open book.
#[tauri::command]
pub async fn book_stats(app_handle: AppHandle) -> Result<app::BookStats, String> {
    with_book_on_worker(app_handle, |_, _, book| {
        app::book_stats(book).map_err(|e| e.to_string())
    })
    .await
}
