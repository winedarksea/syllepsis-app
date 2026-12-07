//! Wire types for the config commands. Mirrored in `frontend/src/types.ts` (`BookConfig`,
//! `ConfigCommandError`).

use serde::Serialize;

use syllepsis_core::config::Config;
use syllepsis_core::storage::{Book, ConfigUpdateError};

/// The live config plus the revision of the `_config.yaml` bytes it came from and the book it
/// belongs to. The client sends both back with every update so a save made against an older file,
/// or meant for a book that is no longer open, is refused.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct BookConfigDto {
    #[serde(flatten)]
    pub config: Config,
    pub config_revision: String,
    /// `_book.md`'s `book_id`: stable across folder renames, unlike the root path.
    pub book_id: String,
    /// Why `_config.yaml` on disk does not parse, when it does not: `config` is then the last
    /// version that did, and every save is refused until the file is fixed or removed.
    pub config_file_error: Option<String>,
}

impl BookConfigDto {
    pub fn of_book(book: &Book) -> Self {
        BookConfigDto {
            config: book.config.clone(),
            config_revision: book.config_revision().to_string(),
            book_id: book.metadata.book_id.clone(),
            config_file_error: book.config_file_unparseable_reason().map(str::to_string),
        }
    }

    /// What a save of a form loaded from this config sends back.
    #[cfg(test)]
    pub fn save_expectation(&self) -> ConfigSaveExpectation<'_> {
        ConfigSaveExpectation::new(&self.book_id, &self.config_revision)
    }
}

/// What a config update must find to be applied: the book the form was loaded from, still open,
/// with `_config.yaml` still at the revision the form was loaded at.
#[derive(Debug, Clone, Copy)]
pub struct ConfigSaveExpectation<'a> {
    pub book_id: &'a str,
    pub config_revision: &'a str,
}

impl<'a> ConfigSaveExpectation<'a> {
    pub fn new(book_id: &'a str, config_revision: &'a str) -> Self {
        ConfigSaveExpectation {
            book_id,
            config_revision,
        }
    }
}

/// A config update's failure. `StaleConfig` is typed so the client can swap in `current` and ask
/// the user to re-apply; `UnparseableConfig` so it can show the file-error banner without waiting
/// for the watcher; `OtherBookOpen` means the save was meant for a book that is no longer open
/// (nothing written). `Failed` is a message to show.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum ConfigCommandError {
    StaleConfig {
        current: Box<BookConfigDto>,
    },
    UnparseableConfig {
        message: String,
        config_file_error: String,
    },
    OtherBookOpen {
        message: String,
    },
    Failed {
        message: String,
    },
}

impl ConfigCommandError {
    pub fn failed(message: impl Into<String>) -> Self {
        ConfigCommandError::Failed {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ConfigCommandError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigCommandError::StaleConfig { .. } => {
                formatter.write_str("_config.yaml changed outside the app; settings reloaded")
            }
            ConfigCommandError::UnparseableConfig { message, .. }
            | ConfigCommandError::OtherBookOpen { message }
            | ConfigCommandError::Failed { message } => formatter.write_str(message),
        }
    }
}

impl ConfigCommandError {
    /// `book` is the handle the update ran on; on `Stale` it has already adopted the file.
    pub fn from_update_error(error: ConfigUpdateError, book: &Book) -> Self {
        match error {
            ConfigUpdateError::Stale { .. } => ConfigCommandError::StaleConfig {
                current: Box::new(BookConfigDto::of_book(book)),
            },
            ConfigUpdateError::UnparseableOnDisk(ref reason) => {
                ConfigCommandError::UnparseableConfig {
                    config_file_error: reason.clone(),
                    message: error.to_string(),
                }
            }
            ConfigUpdateError::Storage(_) => ConfigCommandError::failed(error.to_string()),
        }
    }
}
