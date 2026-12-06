//! Fingerprints and conditional writes for a remote that is a plain directory
//! ([`LocalFolderSync`](super::local_folder::LocalFolderSync) and the indexed test double).
//!
//! A folder file's fingerprint is its size and modification time (nanoseconds where the
//! filesystem records them), read the same way for listings and the pre-write check.
//!
//! The check is a stat right before an in-place write, as on Drive and Dropbox: a writer landing
//! between that stat and the end of the write is not caught; anything earlier is. Receipts carry
//! no fingerprint, since a stat after the write could describe another writer's file; the engine
//! learns it on a later pass.

use std::fs;
use std::path::Path;

use chrono::{DateTime, Utc};

use crate::error::{CoreError, CoreResult};
use crate::sync::local_folder::content_revision;
use crate::sync::provider::{
    DeleteOutcome, PutOutcome, PutReceipt, RemoteExpectation, RemoteFingerprint,
};

/// The fingerprint of an existing file from its metadata.
pub(crate) fn folder_fingerprint_from_metadata(metadata: &fs::Metadata) -> RemoteFingerprint {
    RemoteFingerprint {
        size: metadata.len(),
        modified: metadata.modified().ok().map(DateTime::<Utc>::from),
        etag: None,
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

/// Write `bytes` to `full` (remote path `rel`) only if the file still matches `expected`.
pub(crate) fn put_folder_file_if_unchanged(
    full: &Path,
    rel: &str,
    bytes: &[u8],
    expected: &RemoteExpectation,
) -> CoreResult<PutOutcome> {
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

/// Remove `full` (remote path `rel`) only if it still matches `expected`; already gone is fine.
pub(crate) fn delete_folder_file_if_unchanged(
    full: &Path,
    rel: &str,
    expected: &RemoteExpectation,
) -> CoreResult<DeleteOutcome> {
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
        let full = dir.path().join("a.md");
        let PutOutcome::Written(first) =
            put_folder_file_if_unchanged(&full, "a.md", b"one", &RemoteExpectation::Absent)
                .unwrap()
        else {
            panic!("an absent file accepts a create");
        };
        assert_eq!(first.remote_fingerprint, None);
        let listed = RemoteExpectation::Listed(folder_file_fingerprint(&full).unwrap().unwrap());
        assert_eq!(
            put_folder_file_if_unchanged(&full, "a.md", b"x", &RemoteExpectation::Absent).unwrap(),
            PutOutcome::RemoteChangedSinceListing
        );

        // Another writer replaces the file (different size, so this holds at any mtime precision).
        fs::write(&full, b"someone else").unwrap();
        assert_eq!(
            put_folder_file_if_unchanged(&full, "a.md", b"two", &listed).unwrap(),
            PutOutcome::RemoteChangedSinceListing
        );
        assert_eq!(
            delete_folder_file_if_unchanged(&full, "a.md", &listed).unwrap(),
            DeleteOutcome::RemoteChangedSinceListing
        );
        assert_eq!(fs::read(&full).unwrap(), b"someone else");

        let current = RemoteExpectation::Listed(folder_file_fingerprint(&full).unwrap().unwrap());
        assert_eq!(
            delete_folder_file_if_unchanged(&full, "a.md", &current).unwrap(),
            DeleteOutcome::Deleted
        );
        assert_eq!(
            delete_folder_file_if_unchanged(&full, "a.md", &current).unwrap(),
            DeleteOutcome::Deleted,
            "already gone"
        );
    }
}
