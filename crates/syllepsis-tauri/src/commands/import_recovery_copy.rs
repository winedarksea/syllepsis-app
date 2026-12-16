//! An opt-in copy of text pasted into Note Import, kept until it is imported. The page's draft
//! lives in memory only, so a restart loses a paste that may stand for years of writing.
//!
//! One file per book in this device's app data (`<app data>/import-recovery/<book_id>.json`),
//! never in the book folder: it is not a note yet, so it must not sync, publish or enter git.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use syllepsis_core::storage::atomic::write_atomic;
use syllepsis_core::storage::layout::validate_single_path_component_name;
use syllepsis_core::storage::Book;
use tauri::{AppHandle, Manager};

use crate::book_lock::with_book_on_worker;

const RECOVERY_DIRECTORY: &str = "import-recovery";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ImportRecoveryCopy {
    pub saved_at: DateTime<Utc>,
    pub source_text: String,
}

fn recovery_copy_path(app: &AppHandle, book: &Book) -> Result<PathBuf, String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("resolve app data dir: {error}"))?;
    recovery_copy_path_in(&app_data_dir, &book.metadata.book_id)
}

fn recovery_copy_path_in(app_data_dir: &Path, book_id: &str) -> Result<PathBuf, String> {
    validate_single_path_component_name(book_id, "book id").map_err(|error| error.to_string())?;
    Ok(app_data_dir
        .join(RECOVERY_DIRECTORY)
        .join(format!("{book_id}.json")))
}

fn write_copy(path: &Path, copy: &ImportRecoveryCopy) -> Result<(), String> {
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory)
            .map_err(|error| format!("create the recovery folder: {error}"))?;
    }
    let json = serde_json::to_vec(copy).map_err(|error| error.to_string())?;
    write_atomic(path, &json).map_err(|error| error.to_string())
}

fn read_copy(path: &Path) -> Result<Option<ImportRecoveryCopy>, String> {
    match std::fs::read(path) {
        Ok(json) => serde_json::from_slice(&json)
            .map(Some)
            .map_err(|error| format!("read the recovery copy: {error}")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("read the recovery copy: {error}")),
    }
}

fn delete_copy(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("delete the recovery copy: {error}"))
        }
        _ => Ok(()),
    }
}

/// Keep `source_text` for the open book, replacing an earlier copy. Returns when it was saved.
#[tauri::command]
pub async fn save_import_recovery_copy(
    app_handle: AppHandle,
    source_text: String,
) -> Result<DateTime<Utc>, String> {
    with_book_on_worker(app_handle, move |app, _state, book| {
        let copy = ImportRecoveryCopy {
            saved_at: Utc::now(),
            source_text,
        };
        write_copy(&recovery_copy_path(app, book)?, &copy)?;
        Ok(copy.saved_at)
    })
    .await
}

#[tauri::command]
pub async fn read_import_recovery_copy(
    app_handle: AppHandle,
) -> Result<Option<ImportRecoveryCopy>, String> {
    with_book_on_worker(app_handle, move |app, _state, book| {
        read_copy(&recovery_copy_path(app, book)?)
    })
    .await
}

#[tauri::command]
pub async fn delete_import_recovery_copy(app_handle: AppHandle) -> Result<(), String> {
    with_book_on_worker(app_handle, move |app, _state, book| {
        delete_copy(&recovery_copy_path(app, book)?)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_is_kept_per_book_until_it_is_deleted() {
        let app_data = tempfile::tempdir().unwrap();
        let path = recovery_copy_path_in(app_data.path(), "book-1").unwrap();
        assert_eq!(read_copy(&path).unwrap(), None);
        delete_copy(&path).unwrap();

        let mut copy = ImportRecoveryCopy {
            saved_at: Utc::now(),
            source_text: "Years of notes\n\twith tabs — and dashes".into(),
        };
        write_copy(&path, &copy).unwrap();
        assert_eq!(read_copy(&path).unwrap().as_ref(), Some(&copy));
        copy.source_text.push_str("\nmore");
        write_copy(&path, &copy).unwrap();
        assert_eq!(read_copy(&path).unwrap(), Some(copy));
        let other_book = recovery_copy_path_in(app_data.path(), "book-2").unwrap();
        assert_eq!(read_copy(&other_book).unwrap(), None);

        delete_copy(&path).unwrap();
        assert_eq!(read_copy(&path).unwrap(), None);
    }

    #[test]
    fn a_book_id_cannot_point_outside_the_recovery_folder() {
        for book_id in ["", "..", "../elsewhere", "a/b"] {
            assert!(recovery_copy_path_in(Path::new("/data"), book_id).is_err());
        }
    }
}
