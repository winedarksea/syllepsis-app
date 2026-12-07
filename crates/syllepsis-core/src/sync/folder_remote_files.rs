//! Fingerprints and conditional writes for a remote that is a plain directory
//! ([`LocalFolderSync`](super::local_folder::LocalFolderSync) and the indexed test double).
//!
//! A folder file's fingerprint is its size, modification time (nanoseconds where the filesystem
//! records them) and, where the platform exposes one, a change token (see
//! [`folder_change_token`]), read the same way for listings and the pre-write check.
//!
//! The check is a stat right before an in-place write, as on Drive and Dropbox: a writer landing
//! between that stat and the end of the write is not caught; anything earlier is. Receipts carry
//! no fingerprint, since a stat after the write could describe another writer's file; the engine
//! learns it on a later pass.
//!
//! Every write and delete first refuses a target that resolves into the book: a symlink inside
//! the remote folder pointing at the book would otherwise turn a remote write or delete into one
//! on the book's own files. The listing already skips such links; this is the last line.

use std::fs;
use std::path::Path;

use chrono::{DateTime, Utc};

use crate::error::{CoreError, CoreResult};
use crate::sync::folder_root_guard::canonicalize_through_nearest_existing_ancestor;
use crate::sync::local_folder::content_revision;
use crate::sync::provider::{
    DeleteOutcome, PutOutcome, PutReceipt, RemoteExpectation, RemoteFingerprint,
};

/// The fingerprint of an existing file from its metadata.
pub(crate) fn folder_fingerprint_from_metadata(metadata: &fs::Metadata) -> RemoteFingerprint {
    RemoteFingerprint {
        size: metadata.len(),
        modified: metadata.modified().ok().map(DateTime::<Utc>::from),
        etag: folder_change_token(metadata),
    }
}

/// What any rewrite changes even when size and mtime are preserved (`rsync -t`, `cp -p`, a backup
/// restore): the inode change time, which user tools cannot set, plus device and inode so a
/// replace-by-rename shows too. `None` where the platform does not expose them; size and mtime
/// then stand alone, as before.
pub(crate) fn folder_change_token(metadata: &fs::Metadata) -> Option<String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some(format!(
            "{}:{}:{}.{}",
            metadata.dev(),
            metadata.ino(),
            metadata.ctime(),
            metadata.ctime_nsec()
        ))
    }
    #[cfg(not(unix))]
    {
        let _ = metadata;
        None
    }
}

/// The file's fingerprint now, or `None` if it does not exist.
pub(crate) fn folder_file_fingerprint(full: &Path) -> CoreResult<Option<RemoteFingerprint>> {
    match fs::metadata(full) {
        Ok(metadata) => Ok(Some(folder_fingerprint_from_metadata(&metadata))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Refuse a remote write or delete of `full` (remote path `rel`) whose resolved location is in
/// the book at `canonical_book_root`. A write follows a symlinked file, so its whole path is
/// resolved; a delete removes the link itself, so only its parent is.
fn refuse_remote_target_inside_book(
    full: &Path,
    rel: &str,
    canonical_book_root: &Path,
    operation: RemoteFolderOperation,
) -> CoreResult<()> {
    let resolved = match (operation, full.parent(), full.file_name()) {
        (RemoteFolderOperation::Delete, Some(parent), Some(name)) => {
            canonicalize_through_nearest_existing_ancestor(parent)?.join(name)
        }
        _ => canonicalize_through_nearest_existing_ancestor(full)?,
    };
    if resolved.starts_with(canonical_book_root) {
        return Err(CoreError::Sync(format!(
            "refusing remote {} of {rel:?}: it resolves to {} inside the book folder (a symlink \
             in the remote folder points into the book)",
            operation.verb(),
            resolved.display()
        )));
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum RemoteFolderOperation {
    Put,
    Delete,
}

impl RemoteFolderOperation {
    fn verb(self) -> &'static str {
        match self {
            RemoteFolderOperation::Put => "put",
            RemoteFolderOperation::Delete => "delete",
        }
    }
}

/// Write `bytes` to `full` (remote path `rel`) only if the file still matches `expected`, and
/// never into the book at `canonical_book_root`.
pub(crate) fn put_folder_file_if_unchanged(
    full: &Path,
    rel: &str,
    bytes: &[u8],
    expected: &RemoteExpectation,
    canonical_book_root: &Path,
) -> CoreResult<PutOutcome> {
    refuse_remote_target_inside_book(full, rel, canonical_book_root, RemoteFolderOperation::Put)?;
    if !expected.is_met_by(folder_file_fingerprint(full)?.as_ref()) {
        return Ok(PutOutcome::RemoteChangedSinceListing);
    }
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(full, bytes).map_err(|e| CoreError::Sync(format!("remote put {rel}: {e}")))?;
    // No fingerprint: a stat now could already describe another writer's file (see
    // `PutReceipt`). The engine learns it on a later pass instead.
    Ok(PutOutcome::Written(PutReceipt {
        revision: content_revision(bytes),
        remote_fingerprint: None,
    }))
}

/// Remove `full` (remote path `rel`) only if it still matches `expected`, and never from the book
/// at `canonical_book_root`; already gone is fine.
pub(crate) fn delete_folder_file_if_unchanged(
    full: &Path,
    rel: &str,
    expected: &RemoteExpectation,
    canonical_book_root: &Path,
) -> CoreResult<DeleteOutcome> {
    refuse_remote_target_inside_book(
        full,
        rel,
        canonical_book_root,
        RemoteFolderOperation::Delete,
    )?;
    let current = folder_file_fingerprint(full)?;
    if current.is_none() {
        return Ok(DeleteOutcome::Deleted);
    }
    if !expected.is_met_by(current.as_ref()) {
        return Ok(DeleteOutcome::RemoteChangedSinceListing);
    }
    match fs::remove_file(full) {
        Ok(()) => Ok(DeleteOutcome::Deleted),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(DeleteOutcome::Deleted),
        Err(e) => Err(CoreError::Sync(format!("remote delete {rel}: {e}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn put_and_delete_refuse_a_file_changed_since_listing() {
        let dir = tempfile::tempdir().unwrap();
        let book_dir = tempfile::tempdir().unwrap();
        let book = book_dir.path().canonicalize().unwrap();
        let full = dir.path().join("a.md");
        let PutOutcome::Written(first) =
            put_folder_file_if_unchanged(&full, "a.md", b"one", &RemoteExpectation::Absent, &book)
                .unwrap()
        else {
            panic!("an absent file accepts a create");
        };
        assert_eq!(first.remote_fingerprint, None);
        let listed = RemoteExpectation::Listed(folder_file_fingerprint(&full).unwrap().unwrap());
        assert_eq!(
            put_folder_file_if_unchanged(&full, "a.md", b"x", &RemoteExpectation::Absent, &book)
                .unwrap(),
            PutOutcome::RemoteChangedSinceListing
        );

        // Another writer replaces the file (different size, so this holds at any mtime precision).
        fs::write(&full, b"someone else").unwrap();
        assert_eq!(
            put_folder_file_if_unchanged(&full, "a.md", b"two", &listed, &book).unwrap(),
            PutOutcome::RemoteChangedSinceListing
        );
        assert_eq!(
            delete_folder_file_if_unchanged(&full, "a.md", &listed, &book).unwrap(),
            DeleteOutcome::RemoteChangedSinceListing
        );
        assert_eq!(fs::read(&full).unwrap(), b"someone else");

        let current = RemoteExpectation::Listed(folder_file_fingerprint(&full).unwrap().unwrap());
        assert_eq!(
            delete_folder_file_if_unchanged(&full, "a.md", &current, &book).unwrap(),
            DeleteOutcome::Deleted
        );
        assert_eq!(
            delete_folder_file_if_unchanged(&full, "a.md", &current, &book).unwrap(),
            DeleteOutcome::Deleted,
            "already gone"
        );
    }

    #[cfg(unix)]
    #[test]
    fn put_and_delete_refuse_targets_resolving_into_the_book() {
        let dir = tempfile::tempdir().unwrap();
        let book = dir.path().join("book");
        let remote = dir.path().join("remote");
        std::fs::create_dir_all(&book).unwrap();
        std::fs::create_dir_all(&remote).unwrap();
        std::fs::write(book.join("a.md"), b"the book's own note").unwrap();
        std::os::unix::fs::symlink(&book, remote.join("Book")).unwrap();
        std::os::unix::fs::symlink(book.join("a.md"), remote.join("a_link.md")).unwrap();
        let canonical_book = book.canonicalize().unwrap();
        let absent = RemoteExpectation::Absent;
        let note = folder_file_fingerprint(&book.join("a.md"))
            .unwrap()
            .unwrap();
        let listed_note = RemoteExpectation::Listed(note);

        for (full, rel) in [
            (remote.join("Book/a.md"), "Book/a.md"),
            (remote.join("a_link.md"), "a_link.md"),
        ] {
            let error = put_folder_file_if_unchanged(
                &full,
                rel,
                b"overwrite",
                &listed_note,
                &canonical_book,
            )
            .unwrap_err()
            .to_string();
            assert!(error.contains("inside the book folder"), "{error}");
        }
        assert!(put_folder_file_if_unchanged(
            &remote.join("Book/new/b.md"),
            "Book/new/b.md",
            b"x",
            &absent,
            &canonical_book,
        )
        .is_err());
        assert!(delete_folder_file_if_unchanged(
            &remote.join("Book/a.md"),
            "Book/a.md",
            &listed_note,
            &canonical_book,
        )
        .is_err());
        assert_eq!(fs::read(book.join("a.md")).unwrap(), b"the book's own note");
        assert!(!book.join("new").exists());

        // Deleting the file link itself only removes the link in the remote folder.
        assert_eq!(
            delete_folder_file_if_unchanged(
                &remote.join("a_link.md"),
                "a_link.md",
                &listed_note,
                &canonical_book,
            )
            .unwrap(),
            DeleteOutcome::Deleted
        );
        assert_eq!(fs::read(book.join("a.md")).unwrap(), b"the book's own note");
    }
}
