//! Settings → Diagnostics: export the app's log files as one zip.
//!
//! The zip goes through the same writer as book exports, so a save-dialog path works on desktop
//! and a document-picker `content://` URI works on Android.

use std::io::{Cursor, Write};
use std::path::PathBuf;

use tauri::{AppHandle, Manager};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::commands::export::write_export;
use crate::logging::{log_files_in, LoggingConfig};

/// Zip every log file into `path` and return how many files were included.
#[tauri::command]
pub fn export_logs(app_handle: AppHandle, path: String) -> Result<usize, String> {
    let config = LoggingConfig::default();
    let log_directory = app_handle
        .path()
        .app_log_dir()
        .map_err(|error| format!("find log directory: {error}"))?;
    let log_files = log_files_in(&config, &log_directory)?;
    if log_files.is_empty() {
        return Err("No log files have been written yet.".to_string());
    }
    tracing::info!(files = log_files.len(), "exporting logs");
    let archive = zip_log_files(&log_files)?;
    write_export(&app_handle, &path, &archive).map_err(|error| format!("write logs: {error}"))?;
    Ok(log_files.len())
}

/// The files, flat (by file name), deflated into an in-memory zip. In memory because the
/// Android destination is a content URI written in one call; retention keeps only a few days
/// of info-level logs, so the archive stays small.
fn zip_log_files(log_files: &[PathBuf]) -> Result<Vec<u8>, String> {
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for log_file in log_files {
        let file_name = log_file
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| format!("log file has no usable name: {}", log_file.display()))?;
        // Today's file may be appended to while it is read; a read is a consistent prefix.
        let contents =
            std::fs::read(log_file).map_err(|error| format!("read {file_name}: {error}"))?;
        archive
            .start_file(file_name, options)
            .map_err(|error| format!("zip {file_name}: {error}"))?;
        archive
            .write_all(&contents)
            .map_err(|error| format!("zip {file_name}: {error}"))?;
    }
    let cursor = archive
        .finish()
        .map_err(|error| format!("finish log zip: {error}"))?;
    Ok(cursor.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn zip_log_files_round_trips_every_file_by_name() {
        let directory = tempfile::tempdir().unwrap();
        let first = directory.path().join("syllepsis.2026-12-08.log");
        let second = directory.path().join("syllepsis.2026-12-09.log");
        std::fs::write(&first, "first day\n").unwrap();
        std::fs::write(&second, "second day\n").unwrap();

        let archive_bytes = zip_log_files(&[first, second]).unwrap();

        let mut archive = zip::ZipArchive::new(Cursor::new(archive_bytes)).unwrap();
        assert_eq!(archive.len(), 2);
        let mut contents = String::new();
        archive
            .by_name("syllepsis.2026-12-09.log")
            .unwrap()
            .read_to_string(&mut contents)
            .unwrap();
        assert_eq!(contents, "second day\n");
    }
}
