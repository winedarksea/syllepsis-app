//! Tests for [`LocalFolderSync`](super::LocalFolderSync): listing, the revision memo, and conditional writes.

use super::*;
use crate::sync::folder_remote_files::folder_file_fingerprint;
use crate::sync::folder_revision_cache::cache_path;
use crate::sync::state::SyncState;

fn request(state: &SyncState) -> RemoteListingRequest<'_> {
    RemoteListingRequest {
        book_id: "",
        synced_state: state,
        folder_racy_mtime_window: std::time::Duration::from_millis(
            crate::config::SyncConfig::default().folder_listing_racy_mtime_window_milliseconds,
        ),
        include_embedding_sidecars: true,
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

/// Without a change token (Windows) `(mtime, size)` cannot see a `cp -p`-style rewrite, so
/// nothing is memoized and every listing hashes.
#[test]
fn without_change_tokens_a_same_size_rewrite_with_a_restored_mtime_is_rehashed() {
    let dir = tempfile::tempdir().unwrap();
    let book = tempfile::tempdir().unwrap();
    let remote = LocalFolderSync::create(dir.path(), book.path())
        .unwrap()
        .simulating_no_change_tokens();
    put(&remote, "a.md", b"first");
    force_old_mtime(&remote, "a.md");
    assert_eq!(list(&remote)[0].revision, content_revision(b"first"));
    assert!(!RevisionCache::load(dir.path()).entries.contains_key("a.md"));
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
