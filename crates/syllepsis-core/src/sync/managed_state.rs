//! The device-local managed-sync progress cache (`.syllepsis/sync/managed-cloud-<provider>.json`).
//!
//! It is only a cache: a full pass rebuilds it. So an unreadable file is treated as absent (with a
//! warning) instead of blocking every cloud command. What "absent" costs, field by field:
//! - `exported_version_vectors` empty: every note re-uploads its full history once. Loro import
//!   is idempotent, so peers see no duplicated text, only redundant bytes.
//! - `seen_patches` empty: every cloud patch is re-imported once; idempotent for the same reason.
//! - `latest_snapshots` empty: NOT harmless on its own. The manifest would advertise no snapshot,
//!   and compaction deletes the patches a snapshot supersedes, so a device reconstructing a note
//!   would rebuild it from a partial patch log. The engine therefore re-derives this map from the
//!   cloud listing whenever the cache was not loaded (see `rebuild_latest_snapshots_from_cloud`).
//!
//! No field drives deletion of notes, so an absent cache can never delete or overwrite a note.

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::CoreResult;
use crate::storage::{layout, write_atomic};

const STATE_PREFIX: &str = "managed-cloud";

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagedCloudSyncState {
    pub provider: String,
    pub exported_version_vectors: BTreeMap<String, String>,
    pub seen_patches: BTreeSet<String>,
    pub latest_snapshots: BTreeMap<String, String>,
}

/// Whether [`ManagedCloudSyncState::load_with_origin`] read a cache or started from empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ManagedStateOrigin {
    LoadedFromDisk,
    /// No file, or a file that failed to parse.
    StartedEmpty,
}

impl ManagedCloudSyncState {
    pub fn load(book_root: &Path, provider: &str) -> CoreResult<ManagedCloudSyncState> {
        Ok(Self::load_with_origin(book_root, provider)?.0)
    }

    /// Load the cache. A missing or unparseable file yields an empty state; other I/O errors
    /// (permissions, a directory in the way) still fail, since a rebuild would not fix them.
    pub(super) fn load_with_origin(
        book_root: &Path,
        provider: &str,
    ) -> CoreResult<(ManagedCloudSyncState, ManagedStateOrigin)> {
        let path = state_path(book_root, provider);
        let empty = ManagedCloudSyncState {
            provider: provider.to_string(),
            ..ManagedCloudSyncState::default()
        };
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok((empty, ManagedStateOrigin::StartedEmpty))
            }
            Err(error) => return Err(error.into()),
        };
        match serde_json::from_slice(&bytes) {
            Ok(state) => Ok((state, ManagedStateOrigin::LoadedFromDisk)),
            Err(error) => {
                tracing::warn!(
                    path = %path.display(),
                    %error,
                    "managed-sync state unreadable; rebuilding it from a full pass"
                );
                Ok((empty, ManagedStateOrigin::StartedEmpty))
            }
        }
    }

    pub fn save(&self, book_root: &Path) -> CoreResult<()> {
        std::fs::create_dir_all(layout::sync_dir(book_root))?;
        write_atomic(
            &state_path(book_root, &self.provider),
            &serde_json::to_vec_pretty(self)?,
        )
    }
}

pub(super) fn state_path(book_root: &Path, provider: &str) -> PathBuf {
    layout::sync_dir(book_root).join(format!("{STATE_PREFIX}-{provider}.json"))
}
