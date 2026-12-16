//! Commands for knowledge packs (Phase 6, core-concepts.md): export a curated pack to a file, and
//! preview / import an incoming pack file with category mapping and local-modification protection.

use std::path::Path;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use syllepsis_core::app::pack::{
    self as app, ExportPreview, ExportSpec, ImportOptions, ImportPreview, ImportReport,
    LockedNoteHandling,
};
use syllepsis_core::pack::{Pack, PackManifest};

use crate::book_lock::{lock_book, with_book, with_book_on_worker};
use crate::commands::book::{folder_name_for_book, track_book_path, BookInfo};
use crate::commands::export::write_export;
use crate::commands::picked_file_localizer::{localize_picked_file, PickedFileConsumer};
use crate::commands::text_import::PickedFileAllowlist;
use crate::state::{models_root_from_app_data, AppState, CacheScope};

/// The export command's result: the manifest for the confirmation toast, plus how many PIN-locked
/// notes were skipped from the selection (`spec.locked_note_handling == Skip`, the default).
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ExportPackResult {
    pub manifest: PackManifest,
    pub skipped_locked_notes: usize,
}

/// Export the notes selected by `spec` to a `.synpack.json` file at `path`.
///
/// `spec.locked_note_handling == Decrypt` requires an unlocked PIN-lock session; if the session is
/// locked this returns the literal error string `"pin_required"`, which the frontend maps to the
/// unlock modal rather than a generic error toast (privacy-security.md "PIN-Locked Notes": packs
/// never contain ciphertext, so a locked note is either skipped or decrypted, never bundled as-is).
#[tauri::command]
pub fn export_pack(
    app_handle: AppHandle,
    state: State<AppState>,
    spec: ExportSpec,
    path: String,
) -> Result<ExportPackResult, String> {
    let key = state.pin_session.lock().unwrap().key().cloned();
    if spec.locked_note_handling == LockedNoteHandling::Decrypt && key.is_none() {
        return Err("pin_required".to_string());
    }
    let (pack, skipped_locked_notes) = with_book!(state, book, {
        app::build_pack_with_key(book, &spec, key.as_ref()).map_err(|e| e.to_string())
    })?;
    let json = pack.to_json().map_err(|e| e.to_string())?;
    write_export(&app_handle, &path, json.as_bytes()).map_err(|e| format!("write pack: {e}"))?;
    Ok(ExportPackResult {
        manifest: pack.manifest,
        skipped_locked_notes,
    })
}

/// Count what `spec` would put in a pack and what it would leave out. Needs no unlocked session:
/// it reads no locked text. On a worker, since the form asks again at every choice.
#[tauri::command]
pub async fn preview_pack_export(
    app_handle: AppHandle,
    spec: ExportSpec,
) -> Result<ExportPreview, String> {
    with_book_on_worker(app_handle, move |_app, _state, book| {
        app::preview_export(book, &spec).map_err(|e| e.to_string())
    })
    .await
}

/// Read a pack file and dry-run it against the open book (per-note status + category suggestions).
/// Only a file the user picked in a dialog is read (see `PickedFileAllowlist`).
#[tauri::command]
pub fn preview_pack(
    app: AppHandle,
    state: State<AppState>,
    picked_files: State<PickedFileAllowlist>,
    path: String,
) -> Result<ImportPreview, String> {
    let local_pack =
        localize_picked_file(&app, &picked_files, &path, PickedFileConsumer::Document)?;
    let canonical_path = picked_files.require_picked_file(local_pack.path())?;
    with_book!(state, book, {
        let pack = app::read_pack(&canonical_path).map_err(|e| e.to_string())?;
        app::preview_import(book, &pack).map_err(|e| e.to_string())
    })
}

/// Read only the manifest from a pack file the user picked in a dialog. Used before any book is
/// open.
#[tauri::command]
pub fn read_pack_manifest(
    app: AppHandle,
    picked_files: State<PickedFileAllowlist>,
    path: String,
) -> Result<PackManifest, String> {
    let local_pack =
        localize_picked_file(&app, &picked_files, &path, PickedFileConsumer::Document)?;
    let canonical_path = picked_files.require_picked_file(local_pack.path())?;
    let pack = app::read_pack(&canonical_path).map_err(|e| e.to_string())?;
    Ok(pack.manifest)
}

/// Read a pack only from a file the user picked in a dialog, so an injected script cannot make
/// an import read an arbitrary path.
fn read_picked_pack(picked_files: &PickedFileAllowlist, path: &str) -> Result<Pack, String> {
    let canonical_path = picked_files.require_picked_file(path)?;
    app::read_pack(&canonical_path).map_err(|e| e.to_string())
}

/// Import a pack file the user picked into the open book using their selection and category
/// mapping.
#[tauri::command]
pub fn import_pack(
    app: AppHandle,
    state: State<AppState>,
    picked_files: State<PickedFileAllowlist>,
    path: String,
    options: ImportOptions,
) -> Result<ImportReport, String> {
    let local_pack =
        localize_picked_file(&app, &picked_files, &path, PickedFileConsumer::Document)?;
    let pack = read_picked_pack(&picked_files, local_pack.path())?;
    with_book!(state, book, {
        let report = app::import_pack(book, &pack, &options).map_err(|e| e.to_string())?;
        let _ = state.local_ai.enqueue_all_stale(book, false);
        Ok(report)
    })
}

/// Load a pack file the user picked and create a brand-new book from its contents, then open it.
#[tauri::command]
pub fn import_pack_as_book(
    app: AppHandle,
    state: State<AppState>,
    picked_files: State<PickedFileAllowlist>,
    pack_path: String,
    parent_path: String,
    book_name: String,
) -> Result<BookInfo, String> {
    let local_pack = localize_picked_file(
        &app,
        &picked_files,
        &pack_path,
        PickedFileConsumer::Document,
    )?;
    let pack = read_picked_pack(&picked_files, local_pack.path())?;
    drop(local_pack);
    let folder_name = folder_name_for_book(&book_name);
    let book_path = Path::new(&parent_path).join(&folder_name);

    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("resolve app data dir: {e}"))?;
    let models_root = models_root_from_app_data(&app_data_dir);

    let book = app::import_pack_as_new_book(&book_path, &book_name, &pack)
        .map_err(|e| e.to_string())?
        .with_models_root(models_root);
    let info = BookInfo {
        name: book.metadata.name.clone(),
        path: book_path.to_string_lossy().into(),
        book_id: book.metadata.book_id.clone(),
        open_warning: None,
        sync_notice: None,
    };
    track_book_path(&app, &book_path)?;
    state.replace_open_book(Some(book));
    state.pin_session.lock().unwrap().lock();
    // As every other book open: nothing read from the previous book may linger in caches.
    state.invalidate_derived_caches(CacheScope::All);
    state.invalidate_llm_service();
    if let Some(book) = lock_book(&state.book).as_ref() {
        let _ = state.local_ai.enqueue_all_stale(book, false);
    }
    crate::book_watcher::start_for_open_book_or_log(&app);
    Ok(info)
}

#[cfg(test)]
#[path = "pack_tests.rs"]
mod tests;
