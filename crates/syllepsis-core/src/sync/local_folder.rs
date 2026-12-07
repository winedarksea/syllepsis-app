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
    delete_folder_file_if_unchanged, folder_file_fingerprint, folder_fingerprint_from_metadata,
    put_folder_file_if_unchanged,
};
use crate::sync::folder_revision_cache::{RevisionCache, REVISION_CACHE_DIR};
use crate::sync::is_git_metadata_path;
use crate::sync::paths::contained_join;
use crate::sync::provider::{
    DeleteOutcome, PutOutcome, RemoteEntry, RemoteExpectation, RemoteFingerprint, RemoteListing,
    RemoteListingRequest, RemoteRevision, SyncProvider, LOCAL_FOLDER_ID,
};
use crate::sync::state::SyncState;
use crate::sync::walk::{walk_remote_folder_avoiding_book, SkippedSyncPath};

pub struct LocalFolderSync {
    root: PathBuf,
    /// The book this remote syncs, canonicalized: the listing never follows a link into it and
    /// no remote write or delete may resolve into it.
    canonical_book_root: PathBuf,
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
        Ok(LocalFolderSync {
            root,
            canonical_book_root: book_root.canonicalize()?,
        })
    }

    /// Create `root` (and parents) if needed, then [`open`](Self::open) it: the explicit "start a
    /// new remote folder here" entry point.
    pub fn create(root: impl Into<PathBuf>, book_root: &Path) -> CoreResult<LocalFolderSync> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        LocalFolderSync::open(root, book_root)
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
            request.synced_state,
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
/// whose `(mtime, size)` haven't changed since it was last hashed (see
/// [`folder_revision_cache`](crate::sync::folder_revision_cache)), and return the symlinks not
/// followed. A missing root is an error (see [`walk_remote_folder_avoiding_book`]), never an
/// empty listing.
fn collect(
    root: &Path,
    canonical_book_root: &Path,
    out: &mut Vec<RemoteEntry>,
    cache: &mut RevisionCache,
    synced_state: &SyncState,
) -> CoreResult<Vec<SkippedSyncPath>> {
    // Git metadata is never synced (`is_local_only`), so don't hash a remote repository's objects.
    let skip_directory = |rel: &str| rel == REVISION_CACHE_DIR || is_git_metadata_path(rel);
    let listing = walk_remote_folder_avoiding_book(root, canonical_book_root, skip_directory)?;
    for file in listing.files {
        let rel_posix = file.relative_posix_path;
        let metadata = fs::metadata(&file.absolute_path)?;
        let remote_fingerprint = folder_fingerprint_from_metadata(&metadata);
        let memoized = cache
            .memoized_revision(&rel_posix, &metadata)
            .filter(|_| !synced_state.distrusts_listing(&rel_posix, &remote_fingerprint));
        let revision = match memoized {
            Some(memoized) => memoized.to_string(),
            None => {
                let hashed_at = SystemTime::now();
                let hash = content_revision(&fs::read(&file.absolute_path)?);
                cache.memoize_unless_racy(&rel_posix, &metadata, hashed_at, &hash);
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
mod tests {
    use super::*;
    use crate::sync::folder_remote_files::folder_file_fingerprint;
    use crate::sync::folder_revision_cache::cache_path;
    use crate::sync::state::SyncState;

    fn request(state: &SyncState) -> RemoteListingRequest<'_> {
        RemoteListingRequest {
            book_id: "",
            synced_state: state,
        }
    }

    fn list(remote: &LocalFolderSync) -> Vec<RemoteEntry> {
        remote
            .list(&request(&SyncState::default()))
            .unwrap()
            .entries
    }

    /// The file's current state as the expectation, i.e. an overwrite nothing raced.
    fn current_expectation(remote: &LocalFolderSync, path: &str) -> RemoteExpectation {
        match folder_file_fingerprint(&remote.full_path(path).unwrap()).unwrap() {
            Some(fingerprint) => RemoteExpectation::Listed(fingerprint),
            None => RemoteExpectation::Absent,
        }
    }

    fn put(remote: &LocalFolderSync, path: &str, bytes: &[u8]) -> RemoteRevision {
        let expected = current_expectation(remote, path);
        match remote
            .put_if_remote_unchanged(path, bytes, &expected)
            .unwrap()
        {
            PutOutcome::Written(receipt) => receipt.revision,
            PutOutcome::RemoteChangedSinceListing => panic!("nothing raced this put"),
        }
    }

    /// Set `path`'s mtime to one fixed instant long past the racy window, so its hash may be
    /// memoized; calling it again after a rewrite forces the mtime back to that same instant.
    fn force_old_mtime(remote: &LocalFolderSync, path: &str) {
        crate::sync::folder_revision_cache::force_fixed_old_mtime(&remote.full_path(path).unwrap());
    }

    fn delete(remote: &LocalFolderSync, path: &str) {
        let expected = current_expectation(remote, path);
        assert_eq!(
            remote.delete_if_remote_unchanged(path, &expected).unwrap(),
            DeleteOutcome::Deleted
        );
    }

    #[test]
    fn put_receipt_claims_no_fingerprint_and_a_stat_matches_the_listing() {
        let dir = tempfile::tempdir().unwrap();
        let book = tempfile::tempdir().unwrap();
        let remote = LocalFolderSync::create(dir.path(), book.path()).unwrap();
        let PutOutcome::Written(receipt) = remote
            .put_if_remote_unchanged("a.md", b"hello", &RemoteExpectation::Absent)
            .unwrap()
        else {
            panic!("absent path accepts a create");
        };
        assert_eq!(receipt.remote_fingerprint, None);
        assert_eq!(
            Some(list(&remote)[0].remote_fingerprint.clone()),
            remote.current_fingerprint("a.md").unwrap()
        );
    }

    #[test]
    fn put_get_list_delete_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let book = tempfile::tempdir().unwrap();
        let remote = LocalFolderSync::create(dir.path(), book.path()).unwrap();

        let rev = put(&remote, "notes/a.md", b"hello");
        assert_eq!(rev, content_revision(b"hello"));
        assert_eq!(remote.get("notes/a.md").unwrap(), b"hello");

        let listed = list(&remote);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].path, "notes/a.md");
        assert_eq!(listed[0].revision, rev);

        delete(&remote, "notes/a.md");
        assert!(list(&remote).is_empty());
        delete(&remote, "notes/a.md"); // idempotent
    }

    #[test]
    fn missing_root_is_an_error_at_open_and_at_list() {
        let dir = tempfile::tempdir().unwrap();
        let absent = dir.path().join("unmounted");
        let book = tempfile::tempdir().unwrap();
        assert!(LocalFolderSync::open(&absent, book.path()).is_err());
        assert!(!absent.exists(), "open must not create a stand-in folder");

        let remote = LocalFolderSync::create(&absent, book.path()).unwrap();
        put(&remote, "a.md", b"x");
        std::fs::remove_dir_all(&absent).unwrap(); // the drive goes away mid-session
        assert!(remote.list(&request(&SyncState::default())).is_err());
    }

    #[test]
    fn escaping_paths_are_refused_for_every_operation() {
        let dir = tempfile::tempdir().unwrap();
        let book = tempfile::tempdir().unwrap();
        let remote = LocalFolderSync::create(dir.path().join("remote"), book.path()).unwrap();
        for hostile in [
            "../escape.md",
            "/etc/escape.md",
            "a/../../escape.md",
            "",
            "a//b",
        ] {
            assert!(
                remote
                    .put_if_remote_unchanged(hostile, b"x", &RemoteExpectation::Absent)
                    .is_err(),
                "{hostile:?}"
            );
            assert!(remote.get(hostile).is_err(), "{hostile:?}");
            assert!(
                remote
                    .delete_if_remote_unchanged(hostile, &RemoteExpectation::Absent)
                    .is_err(),
                "{hostile:?}"
            );
        }
        assert!(!dir.path().join("escape.md").exists());
    }

    #[test]
    fn revision_changes_only_when_content_changes() {
        let dir = tempfile::tempdir().unwrap();
        let book = tempfile::tempdir().unwrap();
        let remote = LocalFolderSync::create(dir.path(), book.path()).unwrap();
        let r1 = put(&remote, "x", b"one");
        let r2 = put(&remote, "x", b"one");
        let r3 = put(&remote, "x", b"two");
        assert_eq!(r1, r2);
        assert_ne!(r1, r3);
    }

    #[test]
    fn revision_cache_directory_is_excluded_from_listing() {
        let dir = tempfile::tempdir().unwrap();
        let book = tempfile::tempdir().unwrap();
        let remote = LocalFolderSync::create(dir.path(), book.path()).unwrap();
        put(&remote, "a.md", b"content");
        list(&remote); // writes the cache directory as a side effect

        assert!(dir.path().join(REVISION_CACHE_DIR).is_dir());
        let listed = list(&remote);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].path, "a.md");
    }

    #[test]
    fn second_list_reuses_the_cached_hash_for_an_unchanged_file() {
        let dir = tempfile::tempdir().unwrap();
        let book = tempfile::tempdir().unwrap();
        let remote = LocalFolderSync::create(dir.path(), book.path()).unwrap();
        let real_rev = put(&remote, "a.md", b"hello");
        force_old_mtime(&remote, "a.md");

        let first = list(&remote);
        assert_eq!(first[0].revision, real_rev);

        // Tamper with the persisted cache entry directly: if the second `list()` still recomputed
        // the hash from the (unchanged) file bytes, it would overwrite this back to `real_rev`.
        // Seeing the tampered value survive proves the cached hash was reused, not the file re-read.
        let cache_file = cache_path(dir.path());
        let mut cache = RevisionCache::load(dir.path());
        let entry = cache.entries.get_mut("a.md").expect("a.md was cached");
        entry.sha256 = "tampered-hash-not-recomputed".into();
        cache.save(dir.path()).unwrap();
        assert!(cache_file.exists());

        let second = list(&remote);
        assert_eq!(second[0].revision, "tampered-hash-not-recomputed");
    }

    #[test]
    fn changed_file_is_rehashed_even_with_a_cache_present() {
        let dir = tempfile::tempdir().unwrap();
        let book = tempfile::tempdir().unwrap();
        let remote = LocalFolderSync::create(dir.path(), book.path()).unwrap();
        put(&remote, "a.md", b"hello");
        list(&remote);

        // A real content change of different length trips the cache's size guard, so this must
        // rehash regardless of filesystem mtime resolution.
        let new_rev = put(&remote, "a.md", b"goodbye");

        let listed = list(&remote);
        assert_eq!(listed[0].revision, new_rev);
        assert_eq!(listed[0].revision, content_revision(b"goodbye"));
    }

    #[test]
    fn a_just_modified_file_is_never_memoized() {
        let dir = tempfile::tempdir().unwrap();
        let book = tempfile::tempdir().unwrap();
        let remote = LocalFolderSync::create(dir.path(), book.path()).unwrap();
        put(&remote, "a.md", b"hello");
        list(&remote);

        // A same-size rewrite inside the mtime granularity is indistinguishable by stat, so the
        // first hash must not have been memoized.
        assert!(!RevisionCache::load(dir.path()).entries.contains_key("a.md"));
    }

    #[cfg(unix)]
    #[test]
    fn a_same_size_rewrite_with_a_restored_mtime_is_rehashed() {
        let dir = tempfile::tempdir().unwrap();
        let book = tempfile::tempdir().unwrap();
        let remote = LocalFolderSync::create(dir.path(), book.path()).unwrap();
        put(&remote, "a.md", b"first");
        force_old_mtime(&remote, "a.md");
        assert_eq!(list(&remote)[0].revision, content_revision(b"first"));
        // `rsync -t` / `cp -p`: same size, mtime put back. Only the change time moves.
        fs::write(remote.full_path("a.md").unwrap(), b"other").unwrap();
        force_old_mtime(&remote, "a.md");

        assert_eq!(list(&remote)[0].revision, content_revision(b"other"));
    }

    #[test]
    fn a_distrusted_listing_is_rehashed_despite_a_matching_memo() {
        let dir = tempfile::tempdir().unwrap();
        let book = tempfile::tempdir().unwrap();
        let remote = LocalFolderSync::create(dir.path(), book.path()).unwrap();
        put(&remote, "a.md", b"first");
        force_old_mtime(&remote, "a.md");
        list(&remote);
        // A memo stat cannot tell is stale (a platform without a change token).
        crate::sync::folder_revision_cache::pin_memo_to_current_metadata(
            dir.path(),
            &remote.full_path("a.md").unwrap(),
            "a.md",
            "stale-revision",
        );
        let stale = list(&remote);
        assert_eq!(stale[0].revision, "stale-revision", "fixture: memo reused");
        let mut state = SyncState::default();
        state
            .distrusted_listings
            .insert("a.md".into(), stale[0].remote_fingerprint.clone());

        let relisted = remote.list(&request(&state)).unwrap().entries;

        assert_eq!(relisted[0].revision, content_revision(b"first"));
    }
}
