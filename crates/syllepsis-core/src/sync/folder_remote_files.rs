//! Fingerprints and conditional writes for a remote that is a plain directory
//! ([`LocalFolderSync`](super::local_folder::LocalFolderSync) and the indexed test double).
//!
//! A folder file's fingerprint is its size and modification time (nanoseconds where the
//! filesystem records them), read the same way for listings, the pre-write check and the receipt.
//! The check and the rename are a few syscalls apart, so a writer landing exactly between them
//! is not caught; anything earlier is.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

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
    // Write a private temp file, fingerprint *it*, then rename it into place: a rename keeps
    // size and mtime, so the receipt describes exactly our bytes. A stat of the target after
    // writing could already describe another writer's file (see `PutReceipt`).
    let staged = staging_path(full);
    let staged_fingerprint = fs::write(&staged, bytes)
        .and_then(|()| fs::metadata(&staged))
        .map(|metadata| folder_fingerprint_from_metadata(&metadata))
        .and_then(|fingerprint| fs::rename(&staged, full).map(|()| fingerprint));
    let remote_fingerprint = match staged_fingerprint {
        Ok(fingerprint) => fingerprint,
        Err(e) => {
            let _ = fs::remove_file(&staged);
            return Err(CoreError::Sync(format!("remote put {rel}: {e}")));
        }
    };
    Ok(PutOutcome::Written(PutReceipt {
        revision: content_revision(bytes),
        remote_fingerprint: Some(remote_fingerprint),
    }))
}

/// A sibling temp path for a staged put. The `.tmp-` marker keeps a crash leftover out of every
/// sync plan (`sync::is_local_only`).
fn staging_path(full: &Path) -> std::path::PathBuf {
    static NEXT_STAGING_SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let sequence = NEXT_STAGING_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let file_name = full
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    full.with_file_name(format!(
        "{file_name}.tmp-put-{}-{sequence}",
        std::process::id()
    ))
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
        let listed = RemoteExpectation::Listed(first.remote_fingerprint.clone().unwrap());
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
