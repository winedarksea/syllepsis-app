//! The plain folder provider's memo of content revisions, keyed by `(mtime, size, change token)`.
//!
//! Purely a cache: every value is re-derivable from the file's bytes, so a stale, corrupt, or
//! missing cache degrades to rehashing, never to wrong output. Three rules keep a stale memo from
//! outliving the bytes it describes:
//! - **Racy mtimes are never memoized** (the racy-git rule). A file modified within the racy
//!   window ([`SyncConfig::folder_listing_racy_mtime_window_milliseconds`]) of being hashed could
//!   be rewritten again, at the same size, without its mtime moving at the filesystem's
//!   granularity; such a file is rehashed on every listing until its mtime is safely in the past.
//! - **The change token is part of the key** (see
//!   [`folder_change_token`](crate::sync::folder_remote_files::folder_change_token)): a rewrite that
//!   preserves size and mtime (`rsync -t`, `cp -p`, a backup restore) still moves the inode
//!   change time, which no user tool can set.
//! - **No change token, no memo.** Where the platform exposes none (Windows), `(mtime, size)`
//!   alone cannot see such a rewrite, and a stale revision there lets a push overwrite it; every
//!   listing hashes every file instead (correctness over speed).
//!
//! A memo stat cannot tell apart from a valid one is still caught by the engine's
//! contradicted-listing record ([`SyncState::distrusts_listing`]), which makes `list()` rehash.
//!
//! [`SyncState::distrusts_listing`]: crate::sync::state::SyncState::distrusts_listing
//! [`SyncConfig::folder_listing_racy_mtime_window_milliseconds`]: crate::config::SyncConfig::folder_listing_racy_mtime_window_milliseconds

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::CoreResult;
#[cfg(test)]
use crate::sync::folder_remote_files::folder_change_token;

/// Reserved directory (excluded from listing) holding this device's memoized file hashes for a
/// remote root. Lives inside the root so it travels with a relocated/renamed remote folder.
pub(super) const REVISION_CACHE_DIR: &str = ".syllepsis_sync_cache";
const REVISION_CACHE_FILE: &str = "revision_cache.json";

/// One file's memoized fingerprint: if `(mtime, size)` still match on disk, `sha256` is reused
/// rather than re-reading and re-hashing the file's bytes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct CachedRevision {
    mtime_secs: u64,
    mtime_nanos: u32,
    size: u64,
    #[serde(default)]
    change_token: Option<String>,
    pub(super) sha256: String,
}

/// Per-remote-root memoization of `content_revision`, so an unchanged file across sync passes
/// skips a full read + hash.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct RevisionCache {
    pub(super) entries: BTreeMap<String, CachedRevision>,
}

impl RevisionCache {
    pub(super) fn load(root: &Path) -> RevisionCache {
        fs::read(cache_path(root))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub(super) fn save(&self, root: &Path) -> CoreResult<()> {
        fs::create_dir_all(root.join(REVISION_CACHE_DIR))?;
        fs::write(cache_path(root), serde_json::to_vec(self)?)?;
        Ok(())
    }

    /// The memoized revision of `rel`, if its `metadata` and `change_token` still match what was
    /// hashed. Never one without a change token (see the module docs).
    pub(super) fn memoized_revision(
        &self,
        rel: &str,
        metadata: &fs::Metadata,
        change_token: Option<&str>,
    ) -> Option<&str> {
        let change_token = change_token?;
        let (secs, nanos) = mtime_key(metadata.modified().ok()?)?;
        self.entries
            .get(rel)
            .filter(|cached| {
                cached.size == metadata.len()
                    && cached.mtime_secs == secs
                    && cached.mtime_nanos == nanos
                    && cached.change_token.as_deref() == Some(change_token)
            })
            .map(|cached| cached.sha256.as_str())
    }

    /// Record `sha256` for `rel`, hashed from bytes read no earlier than `hashed_at`, unless the
    /// file's mtime is within `racy_mtime_window` of that (too recent to rule out a same-size
    /// rewrite the mtime would not show) or there is no `change_token` to key it on.
    pub(super) fn memoize_unless_racy(
        &mut self,
        rel: &str,
        metadata: &fs::Metadata,
        change_token: Option<String>,
        hashed_at: SystemTime,
        racy_mtime_window: Duration,
        sha256: &str,
    ) {
        self.entries.remove(rel);
        let Some(change_token) = change_token else {
            return;
        };
        let Ok(modified) = metadata.modified() else {
            return;
        };
        let modified_long_enough_ago = hashed_at
            .duration_since(modified)
            .is_ok_and(|age| age >= racy_mtime_window);
        let Some((mtime_secs, mtime_nanos)) = mtime_key(modified) else {
            return;
        };
        if modified_long_enough_ago {
            self.entries.insert(
                rel.to_string(),
                CachedRevision {
                    mtime_secs,
                    mtime_nanos,
                    size: metadata.len(),
                    change_token: Some(change_token),
                    sha256: sha256.to_string(),
                },
            );
        }
    }
}

pub(super) fn cache_path(root: &Path) -> PathBuf {
    root.join(REVISION_CACHE_DIR).join(REVISION_CACHE_FILE)
}

fn mtime_key(modified: SystemTime) -> Option<(u64, u32)> {
    let since_epoch = modified.duration_since(UNIX_EPOCH).ok()?;
    Some((since_epoch.as_secs(), since_epoch.subsec_nanos()))
}

/// Test helper: set `path`'s mtime to one fixed instant long past the racy window, so its hash
/// may be memoized and a later rewrite can be forced back to the very same mtime.
#[cfg(test)]
pub(super) fn force_fixed_old_mtime(path: &Path) {
    const FIXED_OLD_MTIME_SECS: u64 = 1_700_000_000;
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(FIXED_OLD_MTIME_SECS))
        .unwrap();
}

/// Test helper: make the memo for `rel` (file at `full`) match the file's current metadata while
/// claiming `sha256`, i.e. a stale memo stat cannot tell apart from a valid one.
#[cfg(test)]
pub(super) fn pin_memo_to_current_metadata(root: &Path, full: &Path, rel: &str, sha256: &str) {
    let metadata = fs::metadata(full).unwrap();
    let (mtime_secs, mtime_nanos) = mtime_key(metadata.modified().unwrap()).unwrap();
    let mut cache = RevisionCache::load(root);
    cache.entries.insert(
        rel.to_string(),
        CachedRevision {
            mtime_secs,
            mtime_nanos,
            size: metadata.len(),
            change_token: folder_change_token(&metadata),
            sha256: sha256.to_string(),
        },
    );
    cache.save(root).unwrap();
}
