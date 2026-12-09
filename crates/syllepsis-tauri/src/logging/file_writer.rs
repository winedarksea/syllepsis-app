//! The file sink: a rolling appender that is attached once the app log dir is known.
//!
//! Writes are synchronous (no `tracing_appender::non_blocking`). A non-blocking writer buffers
//! lines in a worker thread that only flushes when its `WorkerGuard` drops, and Android kills
//! app processes without running destructors (as does `std::process::exit` on desktop quit), so
//! the last lines before a crash or kill, the ones worth exporting, would be lost. At info
//! level the extra write latency is negligible.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use tracing_appender::rolling::{RollingFileAppender, RollingWriter};
use tracing_subscriber::fmt::writer::{MakeWriter, OptionalWriter};

use super::LoggingConfig;

/// The process-wide appender, set once by [`attach_log_directory`].
static LOG_FILE_APPENDER: OnceLock<RollingFileAppender> = OnceLock::new();

/// `MakeWriter` for the file layer: a sink until a log directory is attached.
pub(super) struct DeferredLogFileWriter;

impl<'a> MakeWriter<'a> for DeferredLogFileWriter {
    type Writer = OptionalWriter<RollingWriter<'static>>;

    fn make_writer(&'a self) -> Self::Writer {
        LOG_FILE_APPENDER
            .get()
            .map(|appender| appender.make_writer())
            .into()
    }
}

/// Start writing log files into `log_directory`. Only the first call takes effect, since
/// the process has one log directory for its lifetime.
pub fn attach_log_directory(config: &LoggingConfig, log_directory: &Path) -> Result<(), String> {
    if LOG_FILE_APPENDER.get().is_some() {
        return Ok(());
    }
    fs::create_dir_all(log_directory).map_err(|error| format!("create log directory: {error}"))?;
    let appender = RollingFileAppender::builder()
        .rotation(config.rotation.clone())
        .filename_prefix(config.file_name_prefix)
        .filename_suffix(config.file_name_suffix)
        .max_log_files(config.max_log_files)
        .build(log_directory)
        .map_err(|error| format!("open log file: {error}"))?;
    // A concurrent first call may win the race; its appender is equivalent.
    let _ = LOG_FILE_APPENDER.set(appender);
    Ok(())
}

/// The log files this app wrote into `log_directory`, oldest first by name (names embed the
/// date). Other files in the directory (from plugins or the OS) are left out of exports.
pub fn log_files_in(config: &LoggingConfig, log_directory: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = match fs::read_dir(log_directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("read log directory: {error}")),
    };
    let name_prefix = format!("{}.", config.file_name_prefix);
    let name_suffix = format!(".{}", config.file_name_suffix);
    let mut log_files: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_ok_and(|file_type| file_type.is_file()))
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(&name_prefix) && name.ends_with(&name_suffix))
        })
        .collect();
    log_files.sort();
    Ok(log_files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_files_in_lists_only_this_apps_log_files_sorted() {
        let config = LoggingConfig::default();
        let directory = tempfile::tempdir().unwrap();
        let prefix = config.file_name_prefix;
        let suffix = config.file_name_suffix;
        fs::write(
            directory
                .path()
                .join(format!("{prefix}.2026-12-09.{suffix}")),
            "b",
        )
        .unwrap();
        fs::write(
            directory
                .path()
                .join(format!("{prefix}.2026-12-08.{suffix}")),
            "a",
        )
        .unwrap();
        fs::write(directory.path().join("other-plugin.log"), "x").unwrap();
        fs::create_dir(directory.path().join(format!("{prefix}.dir.{suffix}"))).unwrap();

        let files = log_files_in(&config, directory.path()).unwrap();

        let names: Vec<String> = files
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            vec![
                format!("{prefix}.2026-12-08.{suffix}"),
                format!("{prefix}.2026-12-09.{suffix}")
            ]
        );
    }

    #[test]
    fn log_files_in_treats_a_missing_directory_as_empty() {
        let directory = tempfile::tempdir().unwrap();
        let missing = directory.path().join("never-created");
        assert!(log_files_in(&LoggingConfig::default(), &missing)
            .unwrap()
            .is_empty());
    }
}
