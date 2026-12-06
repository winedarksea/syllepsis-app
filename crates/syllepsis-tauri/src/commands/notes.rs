//! Commands for note CRUD, the unsorted queue, and the continuous book view.

use serde::{Deserialize, Serialize};
#[cfg(not(target_os = "android"))]
use tauri::Manager;
use tauri::{AppHandle, State};

use syllepsis_core::app::{commands as app, dto::NoteDto};
use syllepsis_core::model::{NoteStatus, NoteVisibility, ObjectType, PriorEdge};
#[cfg(not(target_os = "android"))]
use syllepsis_core::onnx::{self, ModelCache};
use syllepsis_core::sort::RenderItem;
use syllepsis_core::storage::NoteStore;

use crate::book_lock::{lock_book, with_book};
use crate::commands::plugins::PluginRuntime;
#[cfg(not(target_os = "android"))]
use crate::state::models_root_from_app_data;
use crate::state::{AppState, CacheScope};

/// The full sorted book as a sequence of render items.
#[tauri::command]
pub fn book_view(state: State<AppState>) -> Result<Vec<RenderItem>, String> {
    with_book!(state, book, {
        app::book_view(book).map_err(|e| e.to_string())
    })
}

/// Notes awaiting categorization, newest first.
#[tauri::command]
pub fn unsorted_notes(state: State<AppState>) -> Result<Vec<NoteDto>, String> {
    with_book!(state, book, {
        let dtos = app::unsorted_notes(book).map_err(|e| e.to_string())?;
        let mut session = state.pin_session.lock().unwrap();
        Ok(dtos
            .into_iter()
            .map(|dto| crate::commands::pinlock::present(book, dto, &mut session))
            .collect())
    })
}

/// Fetch a single note by id string.
#[tauri::command]
pub fn get_note(state: State<AppState>, id: String) -> Result<NoteDto, String> {
    with_book!(state, book, {
        let dto = app::get_note(book, &id).map_err(|e| e.to_string())?;
        let mut session = state.pin_session.lock().unwrap();
        Ok(crate::commands::pinlock::present(book, dto, &mut session))
    })
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderNoteMarkdownRequest {
    pub note_id: Option<String>,
    pub markdown: Option<String>,
}

#[tauri::command]
pub fn render_note_markdown(
    state: State<AppState>,
    plugins: State<PluginRuntime>,
    request: RenderNoteMarkdownRequest,
) -> Result<String, String> {
    with_book!(state, book, {
        plugins.set_book_root(Some(book.root.clone()));
        app::render_note_markdown(
            book,
            request.note_id.as_deref(),
            request.markdown.as_deref(),
            &|lang, code| plugins.render_code_block(lang, code),
        )
        .map_err(|e| e.to_string())
    })
}

#[tauri::command]
pub fn note_neighbors(
    state: State<AppState>,
    note_id: String,
) -> Result<app::NoteNeighbors, String> {
    with_book!(state, book, {
        app::note_neighbors(book, &note_id).map_err(|e| e.to_string())
    })
}

/// Every visible note, title-sorted (backs the graph view).
#[tauri::command]
pub fn list_notes(
    state: State<AppState>,
    visibility: Option<NoteVisibility>,
) -> Result<Vec<NoteDto>, String> {
    with_book!(state, book, {
        let dtos = app::list_notes_with_visibility(book, visibility.unwrap_or_default())
            .map_err(|e| e.to_string())?;
        let mut session = state.pin_session.lock().unwrap();
        Ok(dtos
            .into_iter()
            .map(|dto| crate::commands::pinlock::present(book, dto, &mut session))
            .collect())
    })
}

/// Note files that failed to load on the last scan (bad frontmatter, unparseable id or body).
/// Call after `list_notes`/`unsorted_notes`, which populate this; the affected files are left
/// untouched on disk.
#[tauri::command]
pub fn note_load_issues(
    state: State<AppState>,
) -> Result<Vec<syllepsis_core::storage::NoteLoadIssue>, String> {
    with_book!(state, book, { Ok(app::note_load_issues(book)) })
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
#[tauri::command]
pub fn update_note(state: State<AppState>, note: NoteDto) -> Result<NoteDto, String> {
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
        let updated = app::update_note(book, note).map_err(|e| e.to_string())?;
        let stored = book
            .store
            .read_note(&syllepsis_core::id::NoteId::parse(&updated.id).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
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
        Ok(crate::commands::pinlock::present(
            book,
            updated,
            &mut session,
        ))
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

/// Set (or clear) a note's sort position.
#[tauri::command]
pub fn set_prior(
    state: State<AppState>,
    id: String,
    prior: Option<PriorEdge>,
) -> Result<NoteDto, String> {
    with_book!(state, book, {
        app::set_prior(book, &id, prior).map_err(|e| e.to_string())
    })
}

/// Fork a note: new identity, lineage recorded.
#[tauri::command]
pub fn fork_note(state: State<AppState>, id: String) -> Result<NoteDto, String> {
    with_book!(state, book, {
        let forked = app::fork_note(book, &id).map_err(|e| e.to_string())?;
        let _ = state.local_ai.enqueue_note(book, forked.id.clone(), false);
        state.invalidate_derived_caches(CacheScope::for_note_ids([forked.id.as_str()]));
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

/// Export the full book as a single linear markdown manuscript.
#[tauri::command]
pub fn export_markdown(state: State<AppState>) -> Result<String, String> {
    with_book!(state, book, {
        app::export_markdown(book).map_err(|e| e.to_string())
    })
}

/// Copy an external file into the book's `assets/` folder; returns the book-relative path.
#[tauri::command]
pub fn import_asset(state: State<AppState>, source_path: String) -> Result<String, String> {
    with_book!(state, book, {
        app::import_asset(book, &source_path).map_err(|e| e.to_string())
    })
}

/// Import a raster image or SVG as a first-class Picture/Drawing note.
#[tauri::command]
pub fn import_image_object(
    state: State<AppState>,
    source_path: String,
    title: Option<String>,
) -> Result<NoteDto, String> {
    with_book!(state, book, {
        let imported = syllepsis_core::app::image_assets::import_image_object(
            book,
            &source_path,
            title.as_deref(),
        )
        .map_err(|e| e.to_string())?;
        let _ = state
            .local_ai
            .enqueue_note(book, imported.id.clone(), false);
        state.invalidate_derived_caches(CacheScope::for_note_ids([imported.id.as_str()]));
        Ok(imported)
    })
}

/// Serve a tracked image asset as a self-contained data URL.
#[tauri::command]
pub fn asset_data(state: State<AppState>, asset_uuid: String) -> Result<Option<String>, String> {
    with_book!(state, book, {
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
}

/// Create a new blank Drawing note with an empty Excalidraw canvas as the SVG asset.
#[tauri::command]
pub fn create_drawing(state: State<AppState>, title: String) -> Result<NoteDto, String> {
    with_book!(state, book, {
        let dto = syllepsis_core::app::image_assets::create_drawing_object(book, &title)
            .map_err(|e| e.to_string())?;
        let _ = state.local_ai.enqueue_note(book, dto.id.clone(), false);
        state.invalidate_derived_caches(CacheScope::for_note_ids([dto.id.as_str()]));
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
        syllepsis_core::app::image_assets::save_drawing_svg(book, &note_id, &svg)
            .map_err(|e| e.to_string())
    })
}

/// Return the raw SVG text for a Drawing note's asset, used to seed the Excalidraw editor.
#[tauri::command]
pub fn read_drawing_svg(state: State<AppState>, note_id: String) -> Result<String, String> {
    with_book!(state, book, {
        syllepsis_core::app::image_assets::read_drawing_svg(book, &note_id)
            .map_err(|e| e.to_string())
    })
}

/// Read the CSV companion file for a Table note. Returns an empty 5×3 grid if absent.
#[tauri::command]
pub fn read_table_data(
    state: State<AppState>,
    note_id: String,
) -> Result<Vec<Vec<String>>, String> {
    with_book!(state, book, {
        app::read_table_data(book, &note_id).map_err(|e| e.to_string())
    })
}

/// Write the CSV companion file for a Table note.
#[tauri::command]
pub fn save_table_data(
    state: State<AppState>,
    note_id: String,
    rows: Vec<Vec<String>>,
) -> Result<(), String> {
    with_book!(state, book, {
        app::save_table_data(book, &note_id, rows).map_err(|e| e.to_string())
    })
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteTokenCountRequest {
    pub note_id: Option<String>,
    pub text: Option<String>,
}

#[tauri::command]
pub fn note_token_count(
    app_handle: AppHandle,
    state: State<AppState>,
    request: NoteTokenCountRequest,
) -> Result<app::NoteTokenCount, String> {
    let (text, embedding_model_id) = {
        let guard = lock_book(&state.book);
        let book = guard
            .as_ref()
            .ok_or_else(|| "no book is open".to_string())?;
        let text = match (&request.text, &request.note_id) {
            (Some(text), _) => text.clone(),
            (None, Some(note_id)) => {
                let note = app::get_note(book, note_id).map_err(|e| e.to_string())?;
                note.body
            }
            (None, None) => String::new(),
        };
        (text, book.config.embedding.model_id.clone())
    };
    if let Ok(exact) = exact_embedding_token_count(&app_handle, &embedding_model_id, &text) {
        return Ok(exact);
    }
    Ok(app::note_token_count_from_shared_tokenizer(&text))
}

/// No `onnx` on Android (Cargo.toml target split) — the caller falls back to the shared-tokenizer
/// estimate.
#[cfg(target_os = "android")]
fn exact_embedding_token_count(
    _app_handle: &AppHandle,
    _embedding_model_id: &str,
    _text: &str,
) -> Result<app::NoteTokenCount, String> {
    Err("embedding tokenizer is not available on Android".to_string())
}

#[cfg(not(target_os = "android"))]
fn exact_embedding_token_count(
    app_handle: &AppHandle,
    embedding_model_id: &str,
    text: &str,
) -> Result<app::NoteTokenCount, String> {
    let manifest = onnx::builtin(embedding_model_id)
        .ok_or_else(|| format!("unknown embedding model {embedding_model_id}"))?;
    let tokenizer_file = manifest
        .tokenizer_file()
        .ok_or_else(|| format!("embedding model {embedding_model_id} has no tokenizer"))?;
    let app_data_dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|error| format!("resolve app data dir: {error}"))?;
    let cache = ModelCache::new(models_root_from_app_data(&app_data_dir));
    if !cache.is_cached(&manifest) {
        return Err(format!(
            "embedding model {embedding_model_id} is not cached"
        ));
    }
    let tokenizer = onnx::ModelTokenizer::from_file(&cache.file_path(&manifest, tokenizer_file))
        .map_err(|error| error.to_string())?;
    let count = tokenizer
        .encode(text, true)
        .map_err(|error| error.to_string())?
        .len();
    Ok(app::NoteTokenCount {
        count,
        method: app::NoteTokenCountMethod::EmbeddingTokenizer,
        warning: count > 2_000,
    })
}

#[tauri::command]
pub fn note_embedding_details(
    state: State<AppState>,
    note_id: String,
) -> Result<app::NoteEmbeddingDetails, String> {
    with_book!(state, book, {
        app::note_embedding_details(book, &note_id).map_err(|e| e.to_string())
    })
}

#[tauri::command]
pub fn merge_notes(
    state: State<AppState>,
    request: app::MergeNotesRequest,
) -> Result<app::MergeNotesResult, String> {
    with_book!(state, book, {
        let merged = app::merge_notes(book, request).map_err(|e| e.to_string())?;
        let _ = state
            .local_ai
            .enqueue_note(book, merged.note.id.clone(), false);
        state.invalidate_derived_caches(CacheScope::All);
        Ok(merged)
    })
}

#[derive(Debug, Clone, Serialize)]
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
        Ok(SplitNoteResult {
            first: outcome.first,
            second: outcome.second,
            placement_warnings: outcome.placement_warnings,
        })
    })
}

/// Export the full book as a single HTML document, writing it to `path`. Fenced code blocks whose
/// language is claimed by a code-block-renderer plugin are rendered via that plugin.
#[tauri::command]
pub fn export_html(
    state: State<AppState>,
    plugins: State<PluginRuntime>,
    path: String,
) -> Result<(), String> {
    with_book!(state, book, {
        plugins.set_book_root(Some(book.root.clone()));
        let html = app::export_html(book, &|lang, code| plugins.render_code_block(lang, code))
            .map_err(|e| e.to_string())?;
        std::fs::write(&path, html).map_err(|e| format!("write HTML: {e}"))
    })
}

/// Export the full book as Markdown, writing it to `path`.
#[tauri::command]
pub fn export_markdown_to_file(state: State<AppState>, path: String) -> Result<(), String> {
    with_book!(state, book, {
        let md = app::export_markdown(book).map_err(|e| e.to_string())?;
        std::fs::write(&path, md).map_err(|e| format!("write Markdown: {e}"))
    })
}

/// Aggregate statistics about the open book.
#[tauri::command]
pub fn book_stats(state: State<AppState>) -> Result<app::BookStats, String> {
    with_book!(state, book, {
        app::book_stats(book).map_err(|e| e.to_string())
    })
}
