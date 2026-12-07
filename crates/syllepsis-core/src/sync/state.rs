//! [`SyncState`]: this device's memory of the last successful sync with one remote.
//!
//! For every synced path it records two things: the local content hash we last reconciled, and the
//! remote revision we last saw. Together they let the engine classify each path on the next pass:
//! - local hash differs from disk  ⇒ changed here.
//! - remote revision differs from the remote's list ⇒ changed there.
//! - neither differs ⇒ **skip** — the single most important loop-prevention rule, since a file we
//!   do not touch cannot trigger another sync.
//!
//! State is device-local (it describes *this* machine's view of the remote) so it lives under
//! `_sync/` and is never itself synced or committed.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::CoreResult;
use crate::storage::atomic::write_atomic;
use crate::storage::layout;
use crate::sync::provider::{RemoteFingerprint, RemoteRevision};

/// What we knew about one path at the end of the last sync.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncedFile {
    /// Content hash (see [`content_revision`](super::local_folder::content_revision)) of the local
    /// bytes the last time this path was reconciled with the remote.
    pub local_hash: String,
    /// The remote revision last observed for this path.
    pub remote_revision: RemoteRevision,
    /// What the remote reported for `remote_revision` (the listing on a pull, the write receipt on
    /// a push). While a listing still reports it, `remote_revision` is reused without a download.
    /// `None` only in state written before fingerprints existed: that state must keep loading,
    /// since losing it turns every file that differs on the two sides into a conflict.
    #[serde(default)]
    pub remote_fingerprint: Option<RemoteFingerprint>,
}

/// What [`SyncState::load_for_remote_root`] loaded.
#[derive(Debug)]
pub struct RootBoundSyncState {
    /// State bound to the resolved remote root (empty when the saved state was set aside).
    pub state: SyncState,
    /// The root the saved state was recorded against, when it differs from the resolved one and
    /// was therefore set aside. `None` when no state was saved (first sync, or after Forget sync
    /// state), when the roots match, and for legacy state without a recorded root.
    pub set_aside_remote_root: Option<String>,
}

/// Per-provider sync bookkeeping for one book. Serialized as JSON under `_sync/`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncState {
    /// The provider these records belong to (different remotes keep independent state).
    pub provider: String,
    /// path → last-synced fingerprint.
    pub files: BTreeMap<String, SyncedFile>,
    /// The cloud-index fragment on the remote may not match `files`: set before the state is
    /// saved, cleared only after a publish succeeds, so a failed publish is retried next pass.
    #[serde(default)]
    pub index_publish_pending: bool,
    /// Paths deleted remotely whose tombstones have not been published yet; kept until a
    /// publish succeeds, so a failed publish retries them with everything else.
    #[serde(default)]
    pub pending_index_tombstones: BTreeSet<String>,
    /// Listed fingerprints whose fetched bytes did not hash to the revision listed with them (a
    /// memoized or index-vouched revision gone stale). While a listing still reports that
    /// fingerprint for the path, its revision is derived from the bytes, never reused; otherwise
    /// every pass would list the stale revision and defer the path forever.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub distrusted_listings: BTreeMap<String, RemoteFingerprint>,
    /// path → how many passes in a row deferred it. Only paths the last pass deferred are kept.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub consecutive_deferrals: BTreeMap<String, u32>,
    /// The provider's resolved remote root these records describe. State recorded against one
    /// folder says nothing about another: see [`Self::load_for_remote_root`]. `None` only in state
    /// written before roots were recorded, which is adopted by the next pass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_root: Option<String>,
}

impl SyncState {
    pub fn new(provider: impl Into<String>) -> SyncState {
        SyncState {
            provider: provider.into(),
            files: BTreeMap::new(),
            index_publish_pending: false,
            pending_index_tombstones: BTreeSet::new(),
            distrusted_listings: BTreeMap::new(),
            consecutive_deferrals: BTreeMap::new(),
            remote_root: None,
        }
    }

    /// Count this pass's deferrals onto each path's streak (a path not deferred this pass loses
    /// its streak) and return the paths whose streak reached `report_after_passes`.
    pub fn record_pass_deferrals<'a>(
        &mut self,
        deferred_paths: impl IntoIterator<Item = &'a str>,
        report_after_passes: u32,
    ) -> Vec<String> {
        let deferred_this_pass: BTreeSet<&str> = deferred_paths.into_iter().collect();
        let previous = std::mem::take(&mut self.consecutive_deferrals);
        self.consecutive_deferrals = deferred_this_pass
            .into_iter()
            .map(|path| {
                let streak = previous.get(path).copied().unwrap_or(0).saturating_add(1);
                (path.to_string(), streak)
            })
            .collect();
        self.consecutive_deferrals
            .iter()
            .filter(|(_, streak)| **streak >= report_after_passes)
            .map(|(path, _)| path.clone())
            .collect()
    }

    /// Load the state for `provider` from `_sync/`, or a fresh empty one on first sync.
    pub fn load(book_root: &Path, provider: &str) -> CoreResult<SyncState> {
        let path = state_path(book_root, provider);
        if !path.exists() {
            return Ok(SyncState::new(provider));
        }
        let bytes = std::fs::read(&path)?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    /// [`Self::load`], bound to `resolved_remote_root`: state saved against a different root (the
    /// remote folder moved, or another folder was chosen) is set aside for an empty state, held in
    /// memory until the pass saves over it, and the root it was recorded against is returned so
    /// the engine can refuse to mix two populated folders (see
    /// [`RootBoundSyncState::set_aside_remote_root`]). Empty state plans no deletions (a deletion
    /// needs a record of the file having synced), so records from a foreign folder can never
    /// delete anything. State without a recorded root (written before roots were recorded) is
    /// adopted, and records `resolved_remote_root` the next time it is saved.
    pub fn load_for_remote_root(
        book_root: &Path,
        provider: &str,
        resolved_remote_root: &str,
    ) -> CoreResult<RootBoundSyncState> {
        let mut state = SyncState::load(book_root, provider)?;
        let mut set_aside_remote_root = None;
        match state.remote_root.as_deref() {
            Some(recorded) if recorded != resolved_remote_root => {
                tracing::warn!(
                    provider,
                    recorded_remote_root = recorded,
                    resolved_remote_root,
                    "sync state belongs to another remote folder; starting from empty state"
                );
                set_aside_remote_root = Some(recorded.to_string());
                state = SyncState::new(provider);
            }
            _ => {}
        }
        state.remote_root = Some(resolved_remote_root.to_string());
        Ok(RootBoundSyncState {
            state,
            set_aside_remote_root,
        })
    }

    /// Persist this state under `_sync/` (creating the directory if needed).
    pub fn save(&self, book_root: &Path) -> CoreResult<()> {
        let bytes = serde_json::to_vec_pretty(self)?;
        write_atomic(&state_path(book_root, &self.provider), &bytes)?;
        Ok(())
    }

    /// Delete the saved state for `provider`, so its next pass starts from empty state (every file
    /// on both sides is then new: pushed, pulled, or compared by content, never deleted). Returns
    /// whether a state file existed.
    pub fn delete_saved(book_root: &Path, provider: &str) -> CoreResult<bool> {
        match std::fs::remove_file(state_path(book_root, provider)) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    pub fn get(&self, path: &str) -> Option<&SyncedFile> {
        self.files.get(path)
    }

    /// Record that `path` is now in sync at the given local hash and remote revision, which the
    /// remote reports as `remote_fingerprint` (`None`: not known to belong to these bytes).
    pub fn mark_synced(
        &mut self,
        path: &str,
        local_hash: impl Into<String>,
        remote_revision: impl Into<String>,
        remote_fingerprint: Option<RemoteFingerprint>,
    ) {
        // The revision recorded now was verified against bytes this pass read or wrote.
        self.distrusted_listings.remove(path);
        self.files.insert(
            path.to_string(),
            SyncedFile {
                local_hash: local_hash.into(),
                remote_revision: remote_revision.into(),
                remote_fingerprint,
            },
        );
    }

    /// Whether `remote_fingerprint` would be new information for `path`'s record, whose remote
    /// revision is `listed_revision`: it identifies a stored version (the same test the read
    /// side applies before trusting one) and differs from what is recorded.
    pub fn could_learn_remote_fingerprint(
        &self,
        path: &str,
        listed_revision: &str,
        remote_fingerprint: &RemoteFingerprint,
    ) -> bool {
        remote_fingerprint.identifies_stored_version()
            && self.files.get(path).is_some_and(|synced| {
                synced.remote_revision == listed_revision
                    && synced.remote_fingerprint.as_ref() != Some(remote_fingerprint)
            })
    }

    /// Record `remote_fingerprint` for `path`, which the caller has bound to `listed_revision`:
    /// the listing reported it, the file was then downloaded and hashed to that revision, and a
    /// stat taken *after* the download still reports it, so all three describe the same version.
    /// Only the fingerprint changes. Returns whether the record changed.
    pub fn learn_remote_fingerprint(
        &mut self,
        path: &str,
        listed_revision: &str,
        remote_fingerprint: &RemoteFingerprint,
    ) -> bool {
        if !self.could_learn_remote_fingerprint(path, listed_revision, remote_fingerprint) {
            return false;
        }
        if let Some(synced) = self.files.get_mut(path) {
            synced.remote_fingerprint = Some(remote_fingerprint.clone());
        }
        true
    }

    /// Forget `path` (it was deleted on both sides).
    pub fn forget(&mut self, path: &str) {
        self.files.remove(path);
        self.distrusted_listings.remove(path);
    }

    /// Whether `path`'s revision must be re-derived from its bytes while it lists as `fingerprint`
    /// (see [`Self::distrusted_listings`]).
    pub fn distrusts_listing(&self, path: &str, fingerprint: &RemoteFingerprint) -> bool {
        self.distrusted_listings.get(path) == Some(fingerprint)
    }
}

/// `_sync/state-{provider}.json` — one file per remote so two providers never clobber each other.
fn state_path(book_root: &Path, provider: &str) -> std::path::PathBuf {
    layout::sync_dir(book_root).join(format!("state-{provider}.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_disk() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(layout::sync_dir(dir.path())).unwrap();

        let mut state = SyncState::new("local_folder");
        let fingerprint = RemoteFingerprint {
            size: 3,
            modified: None,
            etag: Some("etag-a".into()),
        };
        state.mark_synced("a.md", "hash-a", "rev-a", Some(fingerprint.clone()));
        state.index_publish_pending = true;
        state.save(dir.path()).unwrap();

        let loaded = SyncState::load(dir.path(), "local_folder").unwrap();
        assert_eq!(loaded.get("a.md").unwrap().local_hash, "hash-a");
        assert_eq!(loaded.get("a.md").unwrap().remote_revision, "rev-a");
        assert_eq!(
            loaded.get("a.md").unwrap().remote_fingerprint,
            Some(fingerprint)
        );
        assert!(loaded.index_publish_pending);
    }

    #[test]
    fn state_saved_against_another_remote_root_loads_empty() {
        let dir = tempfile::tempdir().unwrap();
        let loaded = SyncState::load_for_remote_root(dir.path(), "dropbox", "/old/").unwrap();
        assert_eq!(loaded.set_aside_remote_root, None, "no saved state");
        let mut state = loaded.state;
        state.mark_synced("a.md", "hash-a", "rev-a", None);
        state.save(dir.path()).unwrap();

        let same = SyncState::load_for_remote_root(dir.path(), "dropbox", "/old/").unwrap();
        assert!(same.state.get("a.md").is_some());
        assert_eq!(same.set_aside_remote_root, None);

        let other = SyncState::load_for_remote_root(dir.path(), "dropbox", "/new/").unwrap();
        assert!(other.state.files.is_empty());
        assert_eq!(other.state.remote_root.as_deref(), Some("/new/"));
        assert_eq!(other.set_aside_remote_root.as_deref(), Some("/old/"));
        assert!(
            SyncState::load(dir.path(), "dropbox")
                .unwrap()
                .get("a.md")
                .is_some(),
            "set aside in memory only: the saved file is untouched until a pass saves over it"
        );
    }

    #[test]
    fn state_without_a_recorded_remote_root_is_adopted() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = SyncState::new("dropbox");
        state.mark_synced("a.md", "hash-a", "rev-a", None);
        state.save(dir.path()).unwrap();

        let adopted = SyncState::load_for_remote_root(dir.path(), "dropbox", "/root/").unwrap();
        assert_eq!(
            adopted.set_aside_remote_root, None,
            "legacy state is adopted"
        );
        assert!(adopted.state.get("a.md").is_some());
        assert_eq!(adopted.state.remote_root.as_deref(), Some("/root/"));

        // The first save records the root, so the next pass against another folder sets it aside.
        adopted.state.save(dir.path()).unwrap();
        let recorded = SyncState::load(dir.path(), "dropbox").unwrap();
        assert_eq!(recorded.remote_root.as_deref(), Some("/root/"));
        let elsewhere = SyncState::load_for_remote_root(dir.path(), "dropbox", "/other/").unwrap();
        assert_eq!(elsewhere.set_aside_remote_root.as_deref(), Some("/root/"));
    }

    #[test]
    fn state_written_before_fingerprints_still_loads() {
        let dir = tempfile::tempdir().unwrap();
        let legacy = br#"{"provider":"local_folder","files":{"a.md":{"local_hash":"h","remote_revision":"r"}}}"#;
        std::fs::create_dir_all(layout::sync_dir(dir.path())).unwrap();
        std::fs::write(state_path(dir.path(), "local_folder"), legacy).unwrap();
        let loaded = SyncState::load(dir.path(), "local_folder").unwrap();
        assert_eq!(loaded.get("a.md").unwrap().remote_fingerprint, None);
        assert!(!loaded.index_publish_pending);
    }

    #[test]
    fn only_a_version_identifying_fingerprint_of_the_recorded_revision_is_learned() {
        let mut state = SyncState::new("local_folder");
        state.mark_synced("a.md", "hash-a", "rev-a", None);
        let size_only = RemoteFingerprint {
            size: 3,
            modified: None,
            etag: None,
        };
        let identifying = RemoteFingerprint {
            etag: Some("etag-a".into()),
            ..size_only.clone()
        };
        assert!(!state.learn_remote_fingerprint("a.md", "rev-a", &size_only));
        assert!(!state.learn_remote_fingerprint("a.md", "rev-other", &identifying));
        assert!(!state.learn_remote_fingerprint("missing.md", "rev-a", &identifying));
        assert!(state.learn_remote_fingerprint("a.md", "rev-a", &identifying));
        assert_eq!(
            state.get("a.md").unwrap().remote_fingerprint,
            Some(identifying.clone())
        );
        assert_eq!(state.get("a.md").unwrap().local_hash, "hash-a");
        assert!(!state.learn_remote_fingerprint("a.md", "rev-a", &identifying));
    }

    #[test]
    fn missing_state_loads_empty() {
        let dir = tempfile::tempdir().unwrap();
        let loaded = SyncState::load(dir.path(), "local_folder").unwrap();
        assert!(loaded.files.is_empty());
        assert_eq!(loaded.provider, "local_folder");
    }
}
