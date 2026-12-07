//! [`LocalFolderSync`]: a [`SyncProvider`] backed by a plain directory.
//!
//! This is the realistic default, not a test double: the Google Drive and Dropbox desktop clients
//! both expose the cloud as an ordinary synced folder, so pointing this provider at that folder
//! *is* cloud sync. It is also exactly what the engine tests use — two book directories sharing one
//! "remote" folder stand in for two devices sharing one Drive.
//!
//! The revision token is the content hash (sha256), so a file's revision changes if and only if its
//! bytes change. That is what gives the engine precise, loop-free change detection.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sha2::{Digest, Sha256};

use crate::error::{CoreError, CoreResult};
use crate::sync::folder_remote_files::{
    delete_folder_file_if_unchanged, folder_change_token, folder_file_fingerprint,
    folder_fingerprint_from_metadata, put_folder_file_if_unchanged,
};
use crate::sync::folder_revision_cache::{RevisionCache, REVISION_CACHE_DIR};
use crate::sync::folder_root_guard::canonicalize_through_nearest_existing_ancestor;
use crate::sync::is_git_metadata_path;
use crate::sync::paths::contained_join;
use crate::sync::provider::{
    DeleteOutcome, PutOutcome, RemoteEntry, RemoteExpectation, RemoteFingerprint, RemoteListing,
    RemoteListingRequest, RemoteRevision, SyncProvider, LOCAL_FOLDER_ID,
};
use crate::sync::walk::{walk_remote_folder_avoiding_book, SkippedSyncPath};

pub struct LocalFolderSync {
    root: PathBuf,
    /// `root` canonicalized, as [`SyncProvider::resolved_remote_root`] reports it: the same folder
    /// typed another way (trailing slash, `..`, a symlinked parent) is the same remote, so its
    /// sync state and any mass-deletion answer still apply.
    normalized_root: String,
    /// The book this remote syncs, canonicalized: the listing never follows a link into it and
    /// no remote write or delete may resolve into it.
    canonical_book_root: PathBuf,
    /// Whether listings key the revision memo on the platform's change token. Always
    /// [`FolderChangeTokens::FromPlatform`] outside tests; tests switch it off to exercise, on
    /// unix, the path a platform without change tokens takes.
    change_tokens: FolderChangeTokens,
}

/// Where a listing's change tokens come from (see [`folder_change_token`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FolderChangeTokens {
    FromPlatform,
    #[cfg(test)]
    SimulatedUnavailable,
}

impl FolderChangeTokens {
    fn for_metadata(self, metadata: &fs::Metadata) -> Option<String> {
        match self {
            FolderChangeTokens::FromPlatform => folder_change_token(metadata),
            #[cfg(test)]
            FolderChangeTokens::SimulatedUnavailable => None,
        }
    }
}

impl LocalFolderSync {
    /// Open a folder-backed remote rooted at an **existing** directory, for the book at
    /// `book_root` (which must exist).
    ///
    /// Deliberately does not create `root`: a missing sync folder usually means an unmounted drive
    /// or a signed-out cloud client, and silently creating an empty stand-in would make the next
    /// pass read as "the remote deleted everything". Use [`create`](Self::create) to set up a new
    /// remote folder on purpose.
    pub fn open(root: impl Into<PathBuf>, book_root: &Path) -> CoreResult<LocalFolderSync> {
        let root = root.into();
        if !root.is_dir() {
            return Err(CoreError::Sync(format!(
                "sync folder {} does not exist or is not a directory (unmounted drive or \
                 signed-out cloud client?)",
                root.display()
            )));
        }
        let normalized_root = canonicalize_through_nearest_existing_ancestor(&root)?
            .display()
            .to_string();
        Ok(LocalFolderSync {
            root,
            normalized_root,
            canonical_book_root: book_root.canonicalize()?,
            change_tokens: FolderChangeTokens::FromPlatform,
        })
    }

    /// Create `root` (and parents) if needed, then [`open`](Self::open) it: the explicit "start a
    /// new remote folder here" entry point.
    pub fn create(root: impl Into<PathBuf>, book_root: &Path) -> CoreResult<LocalFolderSync> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        LocalFolderSync::open(root, book_root)
    }

    /// Test hook: list as a platform without change tokens (Windows) does.
    #[cfg(test)]
    pub(crate) fn simulating_no_change_tokens(mut self) -> LocalFolderSync {
        self.change_tokens = FolderChangeTokens::SimulatedUnavailable;
        self
    }

    /// Resolve a remote-relative POSIX path under the remote root, refusing any path that is not
    /// strictly contained (`..`, absolute, empty segments) rather than writing elsewhere.
    fn full_path(&self, rel: &str) -> CoreResult<PathBuf> {
        contained_join(&self.root, rel).ok_or_else(|| {
            CoreError::Sync(format!(
                "refusing remote path {rel:?}: not contained in the remote folder"
            ))
        })
    }
}

impl SyncProvider for LocalFolderSync {
    fn name(&self) -> &str {
        LOCAL_FOLDER_ID
    }

    fn resolved_remote_root(&self) -> String {
        self.normalized_root.clone()
    }

    /// Revisions come from this folder's own hash cache; of the request's hints only the listings
    /// this device found contradicted (re-hashed, never memoized) are used.
    fn list(&self, request: &RemoteListingRequest) -> CoreResult<RemoteListing> {
        let mut cache = RevisionCache::load(&self.root);
        let mut entries = Vec::new();
        let skipped_paths = collect(
            &self.root,
            &self.canonical_book_root,
            &mut entries,
            &mut cache,
            request,
            self.change_tokens,
        )?;
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        let live_paths: HashSet<&str> = entries.iter().map(|e| e.path.as_str()).collect();
        cache
            .entries
            .retain(|path, _| live_paths.contains(path.as_str()));
        // Best-effort: a failure to persist the cache just means the next pass rehashes, same as
        // a first run — it must never turn into a `list()` failure.
        let _ = cache.save(&self.root);
        Ok(RemoteListing {
            skipped_paths,
            ..RemoteListing::from_entries(entries)
        })
    }

    fn get(&self, path: &str) -> CoreResult<Vec<u8>> {
        let full = self.full_path(path)?;
        fs::read(&full).map_err(|e| CoreError::Sync(format!("remote get {path}: {e}")))
    }

    fn current_fingerprint(&self, path: &str) -> CoreResult<Option<RemoteFingerprint>> {
        folder_file_fingerprint(&self.full_path(path)?)
    }

    fn put_if_remote_unchanged(
        &self,
        path: &str,
        bytes: &[u8],
        expected: &RemoteExpectation,
    ) -> CoreResult<PutOutcome> {
        put_folder_file_if_unchanged(
            &self.full_path(path)?,
            path,
            bytes,
            expected,
            &self.canonical_book_root,
        )
    }

    fn delete_if_remote_unchanged(
        &self,
        path: &str,
        expected: &RemoteExpectation,
    ) -> CoreResult<DeleteOutcome> {
        delete_folder_file_if_unchanged(
            &self.full_path(path)?,
            path,
            expected,
            &self.canonical_book_root,
        )
    }
}

/// The content revision of some bytes: their sha256 as lowercase hex. Stable and collision-safe;
/// shared by the provider and the engine's local-change detection so both speak the same language.
pub fn content_revision(bytes: &[u8]) -> RemoteRevision {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

/// Gather every file under `root` as root-relative POSIX entries, reusing `cache` for any file
/// whose `(mtime, size, change token)` haven't changed since it was last hashed (see
/// [`folder_revision_cache`](crate::sync::folder_revision_cache)), and return the symlinks not
/// followed. A missing root is an error (see [`walk_remote_folder_avoiding_book`]), never an
/// empty listing.
fn collect(
    root: &Path,
    canonical_book_root: &Path,
    out: &mut Vec<RemoteEntry>,
    cache: &mut RevisionCache,
    request: &RemoteListingRequest,
    change_tokens: FolderChangeTokens,
) -> CoreResult<Vec<SkippedSyncPath>> {
    // Git metadata is never synced (`is_local_only`), so don't hash a remote repository's objects.
    let skip_directory = |rel: &str| rel == REVISION_CACHE_DIR || is_git_metadata_path(rel);
    let listing = walk_remote_folder_avoiding_book(root, canonical_book_root, skip_directory)?;
    for file in listing.files {
        let rel_posix = file.relative_posix_path;
        let metadata = fs::metadata(&file.absolute_path)?;
        let remote_fingerprint = folder_fingerprint_from_metadata(&metadata);
        let change_token = change_tokens.for_metadata(&metadata);
        let memoized = cache
            .memoized_revision(&rel_posix, &metadata, change_token.as_deref())
            .filter(|_| {
                !request
                    .synced_state
                    .distrusts_listing(&rel_posix, &remote_fingerprint)
            });
        let revision = match memoized {
            Some(memoized) => memoized.to_string(),
            None => {
                let hashed_at = SystemTime::now();
                let hash = content_revision(&fs::read(&file.absolute_path)?);
                cache.memoize_unless_racy(
                    &rel_posix,
                    &metadata,
                    change_token,
                    hashed_at,
                    request.folder_racy_mtime_window,
                    &hash,
                );
                hash
            }
        };

        out.push(RemoteEntry {
            path: rel_posix,
            revision,
            remote_fingerprint,
        });
    }
    Ok(listing.skipped_paths)
}

#[cfg(test)]
#[path = "local_folder_tests.rs"]
mod tests;
