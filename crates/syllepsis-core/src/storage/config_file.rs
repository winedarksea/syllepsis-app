//! `_config.yaml` on disk and the revision that guards it against lost updates.
//!
//! The config revision is a digest of the exact bytes this handle last read from or wrote to
//! `_config.yaml`. A settings save names the revision its form was loaded from; the save re-reads
//! the file and is refused when the bytes differ, so a hand edit (or a sync pull) made after the
//! form loaded is never overwritten by a whole-section assignment. Stale saves are rejected rather
//! than merged: the caller reloads and asks the user to re-apply.

use std::path::Path;

use sha2::{Digest, Sha256};

use crate::config::{Config, UnknownTaskPromptOverrides};
use crate::error::{CoreError, CoreResult};
use crate::storage::atomic::write_atomic;
use crate::storage::book::Book;
use crate::storage::layout;

/// Revision of a book whose `_config.yaml` does not exist (the book then runs on defaults).
pub const ABSENT_CONFIG_REVISION: &str = "absent";

/// The revision for `_config.yaml` holding `bytes`, or [`ABSENT_CONFIG_REVISION`] for `None`.
pub fn config_revision_for_bytes(bytes: Option<&[u8]>) -> String {
    match bytes {
        Some(bytes) => Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
        None => ABSENT_CONFIG_REVISION.to_string(),
    }
}

/// Why a revision-checked config update did not land. In every case the file on disk is untouched.
#[derive(Debug)]
pub enum ConfigUpdateError {
    /// `_config.yaml` changed since the caller's revision. The book has adopted the file's
    /// current contents; `current` is that config, `current_revision` its revision.
    Stale {
        current: Box<Config>,
        current_revision: String,
    },
    /// `_config.yaml` cannot be parsed. Writing would replace the user's edit with the stale
    /// in-memory config, so the save is refused until the file is fixed or removed.
    UnparseableOnDisk(String),
    /// Reading or writing the file failed.
    Storage(CoreError),
}

impl std::fmt::Display for ConfigUpdateError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigUpdateError::Stale { .. } => formatter
                .write_str("_config.yaml changed outside the app since these settings were loaded"),
            ConfigUpdateError::UnparseableOnDisk(reason) => write!(
                formatter,
                "_config.yaml on disk cannot be read, so it was not overwritten ({reason}). \
                 Fix or remove the file, then save again."
            ),
            ConfigUpdateError::Storage(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for ConfigUpdateError {}

/// What [`Book::reload_config_if_changed_on_disk`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigReloadOutcome {
    /// The file holds the bytes the live config came from.
    Unchanged,
    /// The live config (or whether the file parses) changed: views showing it should refetch.
    Reloaded,
    /// The file cannot be parsed; the previous config stays live and saves are refused.
    Unparseable(String),
}

/// `_config.yaml` as it is on disk now: its parsed config (legacy values migrated in memory) and
/// its revision. `Ok(None)` config when the file is absent.
pub(super) struct ConfigOnDisk {
    pub(super) config: Option<Config>,
    pub(super) revision: String,
    /// `migrate_legacy_values` changed the parsed config, so the file still holds legacy values.
    pub(super) migrated: bool,
    /// Entries the typed config dropped; pass them to [`write_config`] so a write keeps them.
    pub(super) unknown_task_prompt_overrides: UnknownTaskPromptOverrides,
}

pub(super) fn read_config_on_disk(root: &Path) -> CoreResult<ConfigOnDisk> {
    let bytes = match std::fs::read(layout::config_path(root)) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let revision = config_revision_for_bytes(bytes.as_deref());
    let Some(bytes) = bytes else {
        return Ok(ConfigOnDisk {
            config: None,
            revision,
            migrated: false,
            unknown_task_prompt_overrides: UnknownTaskPromptOverrides::default(),
        });
    };
    let text = String::from_utf8(bytes)
        .map_err(|error| CoreError::InvalidBook(format!("_config.yaml is not UTF-8: {error}")))?;
    let mut config: Config = serde_yaml::from_str(&text)?;
    let migrated = config.migrate_legacy_values();
    Ok(ConfigOnDisk {
        config: Some(config),
        revision,
        migrated,
        unknown_task_prompt_overrides: UnknownTaskPromptOverrides::from_config_yaml(&text)?,
    })
}

/// Returns the bytes written, so a caller can record them as its own write.
/// `unknown_task_prompt_overrides` come from the file being replaced ([`ConfigOnDisk`]).
pub(super) fn write_config(
    root: &Path,
    config: &Config,
    unknown_task_prompt_overrides: &UnknownTaskPromptOverrides,
) -> CoreResult<String> {
    let serialized = unknown_task_prompt_overrides.serialize_config_with_them(config)?;
    write_atomic(&layout::config_path(root), serialized.as_bytes())?;
    Ok(serialized)
}

impl Book {
    /// Revision of the `_config.yaml` bytes `self.config` was last read from or written as.
    pub fn config_revision(&self) -> &str {
        &self.config_revision
    }

    /// Why `_config.yaml` on disk could not be parsed at the last reload, or `None` when the last
    /// read or write of it succeeded. The live config is then the last one that parsed.
    pub fn config_file_unparseable_reason(&self) -> Option<&str> {
        self.config_file_unparseable_reason.as_deref()
    }

    /// Apply `mutate` to the config on disk and write it, only if `_config.yaml` still holds the
    /// bytes of `expected_revision`. On success `self.config` is the written config. On
    /// [`ConfigUpdateError::Stale`] the book adopts the file's current config. Nothing is written
    /// on any error.
    pub fn update_config_if_unchanged(
        &mut self,
        expected_revision: &str,
        mutate: impl FnOnce(&mut Config),
    ) -> Result<(), ConfigUpdateError> {
        // Residual window: an external editor can still write between this read and the atomic
        // rename below, and that edit is then replaced. Other programs cannot be locked out of
        // the file, so the check narrows the race to milliseconds rather than closing it.
        let on_disk = match read_config_on_disk(&self.root) {
            Ok(on_disk) => on_disk,
            Err(error @ (CoreError::Yaml(_) | CoreError::InvalidBook(_))) => {
                let reason = error.to_string();
                self.config_file_unparseable_reason = Some(reason.clone());
                return Err(ConfigUpdateError::UnparseableOnDisk(reason));
            }
            Err(error) => return Err(ConfigUpdateError::Storage(error)),
        };
        let disk_config = on_disk.config.unwrap_or_default();
        let unknown_task_prompt_overrides = on_disk.unknown_task_prompt_overrides;
        if on_disk.revision != expected_revision {
            self.config = disk_config.clone();
            self.config_revision = on_disk.revision.clone();
            self.config_file_unparseable_reason = None;
            return Err(ConfigUpdateError::Stale {
                current: Box::new(disk_config),
                current_revision: on_disk.revision,
            });
        }
        let mut candidate = disk_config.clone();
        mutate(&mut candidate);
        // Callers replace whole sub-configs; unknown keys inside them stay the stored ones.
        candidate.restore_nested_unknown_keys_from(&disk_config);
        let serialized = write_config(&self.root, &candidate, &unknown_task_prompt_overrides)
            .map_err(ConfigUpdateError::Storage)?;
        self.config = candidate;
        self.record_config_write(&serialized);
        Ok(())
    }

    /// Reconcile the live config with `_config.yaml` as it is on disk: adopt the file when its
    /// bytes differ from this handle's revision (an external edit, a sync pull, or a revert to
    /// any earlier bytes). An unparseable file keeps the previous config live and is reported, not
    /// returned as an error; only a failed read is an error.
    pub fn reload_config_if_changed_on_disk(&mut self) -> CoreResult<ConfigReloadOutcome> {
        let on_disk = match read_config_on_disk(&self.root) {
            Ok(on_disk) => on_disk,
            Err(error @ (CoreError::Yaml(_) | CoreError::InvalidBook(_))) => {
                let reason = error.to_string();
                self.config_file_unparseable_reason = Some(reason.clone());
                return Ok(ConfigReloadOutcome::Unparseable(reason));
            }
            Err(error) => return Err(error),
        };
        let was_unparseable = self.config_file_unparseable_reason.take().is_some();
        if on_disk.revision == self.config_revision {
            // Fixed back to the bytes last loaded: the config is unchanged, but its readability is.
            return Ok(if was_unparseable {
                ConfigReloadOutcome::Reloaded
            } else {
                ConfigReloadOutcome::Unchanged
            });
        }
        self.config = on_disk.config.unwrap_or_default();
        self.config_revision = on_disk.revision;
        Ok(ConfigReloadOutcome::Reloaded)
    }

    fn record_config_write(&mut self, serialized: &str) {
        self.config_file_unparseable_reason = None;
        self.store
            .record_own_write(&layout::config_path(&self.root), serialized.as_bytes());
        self.config_revision = config_revision_for_bytes(Some(serialized.as_bytes()));
    }
}

#[cfg(test)]
#[path = "config_file_tests.rs"]
mod tests;
