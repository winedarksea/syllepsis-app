//! Settings → Diagnostics: export the app's log files as one zip.
//!
//! The zip goes through the same writer as book exports, so a save-dialog path works on desktop
//! and a document-picker `content://` URI works on Android.

use std::fs::File;
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::path::PathBuf;

use tauri::{AppHandle, Manager};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::commands::export::write_export;
use crate::logging::{log_files_in, LoggingConfig};

/// Zip the newest log files into `path` and return how many files were included.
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
    let (archive, included_file_count) =
        zip_newest_log_files(&log_files, config.max_exported_log_bytes)?;
    write_export(&app_handle, &path, &archive).map_err(|error| format!("write logs: {error}"))?;
    Ok(included_file_count)
}

/// Deflate the newest files (names embed the date, so the last in `log_files` is newest) into
/// an in-memory zip, copying at most `max_exported_bytes` of log text in total. The archive is
/// in memory because the Android destination is a content URI written in one call; the byte
/// cap keeps that bounded on low-RAM devices. A file that crosses the cap contributes its tail,
/// the most recent lines, which are the ones a bug report needs.
fn zip_newest_log_files(
    log_files: &[PathBuf],
    max_exported_bytes: u64,
) -> Result<(Vec<u8>, usize), String> {
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut remaining_bytes = max_exported_bytes;
    let mut included_file_count = 0;
    for log_file in log_files.iter().rev() {
        if remaining_bytes == 0 {
            break;
        }
        let file_name = log_file
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| format!("log file has no usable name: {}", log_file.display()))?;
        let read_error = |error: io::Error| format!("read {file_name}: {error}");
        let mut file = File::open(log_file).map_err(read_error)?;
        // Today's file may grow while it is copied; `take` stops at the length measured here.
        let file_length = file.metadata().map_err(read_error)?.len();
        let copied_length = file_length.min(remaining_bytes);
        file.seek(SeekFrom::Start(file_length - copied_length))
            .map_err(read_error)?;
        archive
            .start_file(file_name, options)
            .map_err(|error| format!("zip {file_name}: {error}"))?;
        io::copy(&mut file.take(copied_length), &mut archive)
            .map_err(|error| format!("zip {file_name}: {error}"))?;
        remaining_bytes -= copied_length;
        included_file_count += 1;
    }
    let cursor = archive
        .finish()
        .map_err(|error| format!("finish log zip: {error}"))?;
    Ok((cursor.into_inner(), included_file_count))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_entry(archive: &mut zip::ZipArchive<Cursor<Vec<u8>>>, name: &str) -> String {
        let mut contents = String::new();
        archive
            .by_name(name)
            .unwrap()
            .read_to_string(&mut contents)
            .unwrap();
        contents
    }

    #[test]
    fn zip_newest_log_files_round_trips_every_file_by_name() {
        let directory = tempfile::tempdir().unwrap();
        let first = directory.path().join("syllepsis.2026-12-08.log");
        let second = directory.path().join("syllepsis.2026-12-09.log");
        std::fs::write(&first, "first day\n").unwrap();
        std::fs::write(&second, "second day\n").unwrap();

        let (archive_bytes, included) = zip_newest_log_files(
            &[first, second],
            LoggingConfig::default().max_exported_log_bytes,
        )
        .unwrap();

        assert_eq!(included, 2);
        let mut archive = zip::ZipArchive::new(Cursor::new(archive_bytes)).unwrap();
        assert_eq!(archive.len(), 2);
        assert_eq!(
            read_entry(&mut archive, "syllepsis.2026-12-09.log"),
            "second day\n"
        );
    }

    #[test]
    fn zip_newest_log_files_caps_total_bytes_keeping_newest_files_and_latest_lines() {
        let directory = tempfile::tempdir().unwrap();
        let oldest = directory.path().join("syllepsis.2026-12-07.log");
        let older = directory.path().join("syllepsis.2026-12-08.log");
        let newest = directory.path().join("syllepsis.2026-12-09.log");
        std::fs::write(&oldest, "never exported\n").unwrap();
        std::fs::write(&older, "AAAAtail\n").unwrap();
        std::fs::write(&newest, "newest\n").unwrap();
        let byte_cap = ("newest\n".len() + "tail\n".len()) as u64;

        let (archive_bytes, included) =
            zip_newest_log_files(&[oldest, older, newest], byte_cap).unwrap();

        assert_eq!(included, 2);
        let mut archive = zip::ZipArchive::new(Cursor::new(archive_bytes)).unwrap();
        assert_eq!(archive.len(), 2);
        assert_eq!(
            read_entry(&mut archive, "syllepsis.2026-12-09.log"),
            "newest\n"
        );
        assert_eq!(
            read_entry(&mut archive, "syllepsis.2026-12-08.log"),
            "tail\n"
        );
        assert!(archive.by_name("syllepsis.2026-12-07.log").is_err());
    }
}
