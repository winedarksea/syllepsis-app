//! Commands that copy a picked image into the book: inline Markdown images and Picture/Drawing
//! objects (also the world-backdrop flow, which imports a Picture first). Like the other read
//! commands, they accept only files the user chose in a dialog: an imported image can be read
//! back through `asset_data`, so an arbitrary path would let a script read any file.

use tauri::{AppHandle, State};

use syllepsis_core::app::{commands as app, dto::NoteDto};

use crate::book_lock::with_book;
use crate::commands::picked_file_localizer::{localize_picked_file, PickedFileConsumer};
use crate::commands::publish::refresh_git_exclusion_or_notify;
use crate::commands::text_import::PickedFileAllowlist;
use crate::state::{AppState, CacheScope};

/// Copy an external file into the book's `assets/` folder; returns the book-relative path.
#[tauri::command]
pub fn import_asset(
    app_handle: AppHandle,
    state: State<AppState>,
    picked_files: State<PickedFileAllowlist>,
    source_path: String,
) -> Result<String, String> {
    let local_image = localize_picked_file(
        &app_handle,
        &picked_files,
        &source_path,
        PickedFileConsumer::Image,
    )?;
    picked_files.require_picked_file(local_image.path())?;
    with_book!(state, book, {
        app::import_asset(book, local_image.path()).map_err(|e| e.to_string())
    })
}

/// Import a raster image or SVG as a first-class Picture/Drawing note.
#[tauri::command]
pub fn import_image_object(
    app_handle: AppHandle,
    state: State<AppState>,
    picked_files: State<PickedFileAllowlist>,
    source_path: String,
    title: Option<String>,
) -> Result<NoteDto, String> {
    let local_image = localize_picked_file(
        &app_handle,
        &picked_files,
        &source_path,
        PickedFileConsumer::Image,
    )?;
    picked_files.require_picked_file(local_image.path())?;
    with_book!(state, book, {
        let imported = syllepsis_core::app::image_assets::import_image_object(
            book,
            local_image.path(),
            title.as_deref(),
        )
        .map_err(|e| e.to_string())?;
        let _ = state
            .local_ai
            .enqueue_note(book, imported.id.clone(), false);
        state.invalidate_derived_caches(CacheScope::for_note_ids([imported.id.as_str()]));
        refresh_git_exclusion_or_notify(&app_handle, book, "image imported");
        Ok(imported)
    })
}
