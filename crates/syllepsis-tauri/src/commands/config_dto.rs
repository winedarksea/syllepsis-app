//! Wire types for the config commands. Mirrored in `frontend/src/types.ts` (`BookConfig`,
//! `ConfigCommandError`).

use serde::Serialize;

use syllepsis_core::config::Config;
use syllepsis_core::storage::{Book, ConfigUpdateError};

/// The live config plus the revision of the `_config.yaml` bytes it came from. The client sends
/// the revision back with every update so a save made against an older file is refused.
#[derive(Debug, Clone, Serialize)]
pub struct BookConfigDto {
    #[serde(flatten)]
    pub config: Config,
    pub config_revision: String,
    /// Why `_config.yaml` on disk does not parse, when it does not: `config` is then the last
    /// version that did, and every save is refused until the file is fixed or removed.
    pub config_file_error: Option<String>,
}

impl BookConfigDto {
    pub fn of_book(book: &Book) -> Self {
        BookConfigDto {
            config: book.config.clone(),
            config_revision: book.config_revision().to_string(),
            config_file_error: book.config_file_unparseable_reason().map(str::to_string),
        }
    }
}

/// A config update's failure. `StaleConfig` is typed so the client can swap in `current` and ask
/// the user to re-apply; everything else is a message to show.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConfigCommandError {
    StaleConfig { current: Box<BookConfigDto> },
    Failed { message: String },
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
            ConfigCommandError::Failed { message } => formatter.write_str(message),
        }
    }
}

impl From<ConfigUpdateError> for ConfigCommandError {
    fn from(error: ConfigUpdateError) -> Self {
        match error {
            ConfigUpdateError::Stale {
                current,
                current_revision,
            } => ConfigCommandError::StaleConfig {
                current: Box::new(BookConfigDto {
                    config: *current,
                    config_revision: current_revision,
                    // The stale path parsed the file to adopt it.
                    config_file_error: None,
                }),
            },
            other => ConfigCommandError::failed(other.to_string()),
        }
    }
}
