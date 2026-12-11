//! The [`SyncProvider`] seam: a user-owned remote store the book is pushed to and pulled from.
//!
//! Syllepsis hosts nothing itself — the user connects their own cloud (Google Drive, GitHub; see
//! sync-backup.md). Every such target is reduced to a few operations over book-relative paths, so
//! the [`SyncEngine`](super::engine::SyncEngine) never knows which cloud it is talking to. The
//! built-in [`LocalFolderSync`](super::local_folder::LocalFolderSync) implements this against a
//! plain directory, which is exactly how the Google Drive / Dropbox desktop apps expose a synced
//! folder — so it is a genuinely useful default, not a stub, and the one the tests run against.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::CoreResult;
use crate::sync::cloud_index::{IndexEntry, UnreadableIndexFragment};
pub use crate::sync::remote_fingerprint::{
    DeleteOutcome, PutOutcome, PutReceipt, RemoteExpectation, RemoteFingerprint,
};
use crate::sync::state::SyncState;
use crate::sync::walk::SkippedSyncPath;

/// An opaque per-file revision token (an etag, a Drive version id, a git blob sha, or — for the
/// local-folder provider — a content hash). The engine compares these for *equality only*; it
/// never parses one. A changed file yields a different revision; an unchanged file the same one.
pub type RemoteRevision = String;

/// One file present on the remote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteEntry {
    /// Book-relative POSIX path (forward slashes on every platform).
    pub path: String,
    /// Revision of the bytes currently at `path`.
    pub revision: RemoteRevision,
    /// What the listing reported about the stored version; writes and deletes expect it.
    pub remote_fingerprint: RemoteFingerprint,
}

/// What [`SyncProvider::list`] may use to avoid downloading files.
pub struct RemoteListingRequest<'a> {
    /// The book index fragments must belong to; any other fragment is reported, never trusted.
    pub book_id: &'a str,
    /// This device's state for this provider. A recorded revision is reused while the listing
    /// still reports the fingerprint recorded with it.
    pub synced_state: &'a SyncState,
    /// Plain-folder remotes only: how old a file's mtime must be before its hash is memoized
    /// ([`SyncConfig::folder_listing_racy_mtime_window_milliseconds`]).
    ///
    /// [`SyncConfig::folder_listing_racy_mtime_window_milliseconds`]: crate::config::SyncConfig::folder_listing_racy_mtime_window_milliseconds
    pub folder_racy_mtime_window: std::time::Duration,
    /// False when the pass leaves embedding records out of scope (sharing them over this remote is
    /// turned off): a listing may then leave `_embeddings/` out instead of downloading records
    /// nobody vouches for just to hash them. The engine ignores any it still returns.
    pub include_embedding_sidecars: bool,
}

/// One listing of the remote.
#[derive(Debug, Clone, Default)]
pub struct RemoteListing {
    pub entries: Vec<RemoteEntry>,
    /// Cloud-index fragments that could not be used (unreadable, unparseable, another book's).
    /// Skipping them only costs downloads: no revision is trusted without a fingerprint match.
    pub unreadable_index_fragments: Vec<UnreadableIndexFragment>,
    /// Remote symlinks the listing did not follow (see [`walk`](super::walk)). The engine leaves
    /// paths under them out of the pass on both sides, so nothing is pulled through them and the
    /// files they hide are not mistaken for remote deletions.
    pub skipped_paths: Vec<SkippedSyncPath>,
}

impl RemoteListing {
    /// A listing from a provider without a cloud index.
    pub fn from_entries(entries: Vec<RemoteEntry>) -> RemoteListing {
        RemoteListing {
            entries,
            unreadable_index_fragments: Vec::new(),
            skipped_paths: Vec::new(),
        }
    }
}

/// A user-owned remote the book syncs to. Implementations return [`CoreError::Sync`] on I/O
/// failure rather than panicking, so a flaky network never corrupts the local book.
///
/// Every write and delete is conditional on what this pass listed ([`RemoteExpectation`]), so a
/// change another device made after the listing is never overwritten or removed unseen.
pub trait SyncProvider: Send {
    /// Short identifier for diagnostics and sync state (`local_folder`, `google_drive`, `github`).
    fn name(&self) -> &str;

    /// Where this provider's files live (a folder path, a cloud root), as resolved for this pass.
    /// Stamped into mass-deletion refusals so a confirmation binds to this exact destination, and
    /// recorded in [`SyncState::remote_root`](crate::sync::SyncState::remote_root). Normalized, so
    /// one destination always yields the same string (a folder is canonicalized).
    fn resolved_remote_root(&self) -> String;

    /// Every file currently on the remote, with its revision and fingerprint.
    fn list(&self, request: &RemoteListingRequest) -> CoreResult<RemoteListing>;

    /// Fetch the bytes at `path`.
    fn get(&self, path: &str) -> CoreResult<Vec<u8>>;

    /// The fingerprint `path` has right now (as its listing would report it), or `None` if it
    /// does not exist. Used to confirm a fingerprint before it is learned.
    fn current_fingerprint(&self, path: &str) -> CoreResult<Option<RemoteFingerprint>>;

    /// Write `bytes` to `path` only if it still matches `expected`.
    fn put_if_remote_unchanged(
        &self,
        path: &str,
        bytes: &[u8],
        expected: &RemoteExpectation,
    ) -> CoreResult<PutOutcome>;

    /// Remove `path` only if it still matches `expected`. Removing an already-absent path is not
    /// an error.
    fn delete_if_remote_unchanged(
        &self,
        path: &str,
        expected: &RemoteExpectation,
    ) -> CoreResult<DeleteOutcome>;

    /// Publish this device's cloud-index fragment (revision and fingerprint of each path as this
    /// device last synced it), so other devices learn revisions from `list()` without downloading
    /// every file. The one unconditional write: only this device writes its own fragment. Default
    /// is a no-op for providers without a cheap index (the plain local folder).
    fn publish_index(
        &self,
        _actor: &str,
        _author: &str,
        _book_id: &str,
        _entries: &BTreeMap<String, IndexEntry>,
    ) -> CoreResult<()> {
        Ok(())
    }
}

/// How a remote stores data, which determines how the app treats it (sync-backup.md): a *drive*
/// gets the full backup and is the primary CRDT target; *git* is the lower-priority "public,
/// partial rolling release" carrying only human-readable markdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncProviderKind {
    /// A synced folder (local filesystem, or a cloud drive's desktop mount).
    Drive,
    /// A git remote (commits as deliberate releases, not every keystroke).
    Git,
}

/// UI-facing description of a sync target the app knows how to offer. Pure data (no I/O), so the
/// settings screen can list targets and label which are wired in this build honestly via
/// [`implemented`](SyncProviderDescriptor::implemented).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncProviderDescriptor {
    /// Stable id used in [`SyncConfig`](crate::config::SyncConfig) and sync state.
    pub id: String,
    pub display_name: String,
    pub kind: SyncProviderKind,
    /// Whether connecting needs OAuth / a token (vs. a local path).
    pub requires_auth: bool,
    /// Whether a working `impl SyncProvider` exists for this target. The core implements only the
    /// local folder provider; a shell that wires a cloud provider itself (the Tauri app builds
    /// Google Drive on OpenDAL) sets this to `true` for that id before serving the list, so the
    /// flag always describes the running build (kept honest per AGENTS.md — no pretend support).
    pub implemented: bool,
}

/// Stable id of the built-in local-folder sync provider.
pub const LOCAL_FOLDER_ID: &str = "local_folder";
/// Stable id of the Google Drive provider (implemented by the Tauri shell, not the core).
pub const GOOGLE_DRIVE_ID: &str = "google_drive";
/// Stable id of the (planned) GitHub provider.
pub const GITHUB_ID: &str = "github";

/// Every sync target the app advertises, with `implemented` describing the core alone (see
/// [`SyncProviderDescriptor::implemented`]). Downloaded/authorized lazily; presence here does not
/// imply a connection is configured.
pub fn provider_descriptors() -> Vec<SyncProviderDescriptor> {
    vec![
        SyncProviderDescriptor {
            id: LOCAL_FOLDER_ID.to_string(),
            display_name: "Local / mounted folder".to_string(),
            kind: SyncProviderKind::Drive,
            requires_auth: false,
            implemented: true,
        },
        SyncProviderDescriptor {
            id: GOOGLE_DRIVE_ID.to_string(),
            display_name: "Google Drive".to_string(),
            kind: SyncProviderKind::Drive,
            requires_auth: true,
            implemented: false,
        },
        SyncProviderDescriptor {
            id: GITHUB_ID.to_string(),
            display_name: "GitHub".to_string(),
            kind: SyncProviderKind::Git,
            requires_auth: true,
            implemented: false,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_implements_only_the_local_folder_provider() {
        let descriptors = provider_descriptors();
        let implemented: Vec<&str> = descriptors
            .iter()
            .filter(|d| d.implemented)
            .map(|d| d.id.as_str())
            .collect();
        assert_eq!(implemented, vec![LOCAL_FOLDER_ID]);
        // Cloud providers are advertised; a shell that wires one flips its flag (Tauri does so
        // for Google Drive in `commands::sync::folder_sync`).
        assert!(descriptors
            .iter()
            .any(|d| d.id == GOOGLE_DRIVE_ID && !d.implemented));
        assert!(descriptors
            .iter()
            .any(|d| d.id == GITHUB_ID && d.requires_auth));
    }
}
