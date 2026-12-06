//! Fingerprints and conditional writes for OpenDAL cloud remotes.
//!
//! A fingerprint must compare equal for the same stored version whether it came from a listing,
//! a stat or a write receipt, so it is built only from what each service's *lister* returns
//! (OpenDAL 0.57):
//! - Google Drive: size + `modifiedTime` (list and stat read the same fields; a write returns
//!   empty metadata).
//! - Dropbox: size + `client_modified` (list and stat agree; a write receipt reports
//!   `server_modified` and a content hash the lister never returns, so it is not used).
//! - OneDrive: etag + size + `lastModifiedDateTime` from list, stat and write alike.
//!
//! OneDrive enforces the precondition server-side (`If-Match` on the listed etag, refused with
//! `ConditionNotMatch`), but only for simple uploads: above
//! [`ONEDRIVE_SIMPLE_UPLOAD_MAX_BYTES`] the upload is chunked and `If-Match` guards only the
//! session creation, not the commit. Elsewhere, for large OneDrive uploads and for creates, the
//! file is stat'ed and compared right before the write: a writer landing inside that window is
//! not caught.
//!
//! A receipt carries a fingerprint only when it comes from our own write's response (OneDrive).
//! Drive and Dropbox return nothing usable, and a stat after the write could report another
//! writer that landed in between, binding our revision to their bytes; so their receipts carry
//! none, and the engine learns the fingerprint on a later pass by hashing the listed file.

use chrono::{DateTime, Utc};
use opendal::blocking::Operator;
use opendal::options::WriteOptions;
use opendal::{ErrorKind, Metadata};
use syllepsis_core::sync::{
    DeleteOutcome, PutOutcome, PutReceipt, RemoteExpectation, RemoteFingerprint,
};
use syllepsis_core::{CoreError, CoreResult};

use super::content_revision;

/// Largest OneDrive upload OpenDAL sends as one simple PUT, which honours `If-Match`. Larger
/// ones go through an upload session where `If-Match` is sent only on `createUploadSession`
/// (opendal-service-onedrive 0.57.0: `writer.rs:39` `MAX_SIMPLE_SIZE`, `writer.rs:57` the
/// switch to chunked, `core.rs:393` the only `If-Match`). Must track that constant.
pub(super) const ONEDRIVE_SIMPLE_UPLOAD_MAX_BYTES: usize = 4 * 1024 * 1024;

/// Which metadata a service's lister reports, and so what a fingerprint may contain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RemoteFingerprintPolicy {
    /// Google Drive and Dropbox: size and modification time, no etag.
    SizeAndModified,
    /// OneDrive: etag, size and modification time; writes honour `If-Match`.
    EtagSizeAndModified,
}

impl RemoteFingerprintPolicy {
    /// An unknown provider is an error: guessing a policy could make fingerprints from its
    /// listings and receipts disagree, or trust ones that cannot identify a version.
    pub(super) fn for_provider(provider: &str) -> CoreResult<RemoteFingerprintPolicy> {
        match provider {
            "google_drive" | "dropbox" => Ok(RemoteFingerprintPolicy::SizeAndModified),
            "onedrive" => Ok(RemoteFingerprintPolicy::EtagSizeAndModified),
            other => Err(CoreError::Sync(format!(
                "no remote fingerprint policy for sync provider {other:?}"
            ))),
        }
    }

    /// Project OpenDAL metadata onto the fields this service's lister supplies.
    pub(super) fn project(self, metadata: &Metadata) -> RemoteFingerprint {
        RemoteFingerprint {
            size: metadata.content_length(),
            modified: metadata
                .last_modified()
                .map(|timestamp| DateTime::<Utc>::from(std::time::SystemTime::from(timestamp))),
            etag: match self {
                RemoteFingerprintPolicy::EtagSizeAndModified => metadata.etag().map(str::to_string),
                RemoteFingerprintPolicy::SizeAndModified => None,
            },
        }
    }

    /// The etag to send as `If-Match`, when the service enforces it for a write of
    /// `write_len` bytes and the listing had one.
    pub(super) fn server_side_precondition(
        self,
        expected: &RemoteExpectation,
        write_len: usize,
    ) -> Option<String> {
        match (self, expected) {
            (
                RemoteFingerprintPolicy::EtagSizeAndModified,
                RemoteExpectation::Listed(RemoteFingerprint {
                    etag: Some(etag), ..
                }),
            ) if write_len <= ONEDRIVE_SIMPLE_UPLOAD_MAX_BYTES => Some(etag.clone()),
            _ => None,
        }
    }

    /// The fingerprint a write's own response proves belongs to the bytes written, if any.
    /// OneDrive's simple and chunked uploads both answer with the stored item; Drive and
    /// Dropbox do not report lister-compatible fields. A response without an etag (OpenDAL's
    /// default metadata when the final chunk is not recognised) proves nothing.
    pub(super) fn receipt_fingerprint(self, written: &Metadata) -> Option<RemoteFingerprint> {
        match self {
            RemoteFingerprintPolicy::EtagSizeAndModified => {
                let fingerprint = self.project(written);
                fingerprint.etag.is_some().then_some(fingerprint)
            }
            RemoteFingerprintPolicy::SizeAndModified => None,
        }
    }
}

/// `Ok(None)` when the service refused the write's precondition; other failures are errors.
pub(super) fn conditional_write_result(
    path: &str,
    result: opendal::Result<Metadata>,
) -> CoreResult<Option<Metadata>> {
    match result {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == ErrorKind::ConditionNotMatch => Ok(None),
        Err(error) => Err(CoreError::Sync(format!("opendal write {path}: {error}"))),
    }
}

/// The file's fingerprint now, or `None` if it does not exist.
pub(super) fn current_remote_fingerprint(
    op: &Operator,
    policy: RemoteFingerprintPolicy,
    path: &str,
) -> CoreResult<Option<RemoteFingerprint>> {
    match op.stat(path) {
        Ok(metadata) => Ok(Some(policy.project(&metadata))),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(CoreError::Sync(format!("opendal stat {path}: {error}"))),
    }
}

pub(super) fn put_if_remote_unchanged(
    op: &Operator,
    policy: RemoteFingerprintPolicy,
    path: &str,
    bytes: &[u8],
    expected: &RemoteExpectation,
) -> CoreResult<PutOutcome> {
    let written = match policy.server_side_precondition(expected, bytes.len()) {
        Some(etag) => {
            let options = WriteOptions {
                if_match: Some(etag),
                ..Default::default()
            };
            match conditional_write_result(path, op.write_options(path, bytes.to_vec(), options))? {
                Some(metadata) => metadata,
                None => return Ok(PutOutcome::RemoteChangedSinceListing),
            }
        }
        None => {
            let current = current_remote_fingerprint(op, policy, path)?;
            if !expected.is_met_by(current.as_ref()) {
                return Ok(PutOutcome::RemoteChangedSinceListing);
            }
            op.write(path, bytes.to_vec())
                .map_err(|e| CoreError::Sync(format!("opendal write {path}: {e}")))?
        }
    };
    Ok(PutOutcome::Written(PutReceipt {
        revision: content_revision(bytes),
        remote_fingerprint: policy.receipt_fingerprint(&written),
    }))
}

/// Stat, compare, delete: OpenDAL offers no conditional delete for these services.
pub(super) fn delete_if_remote_unchanged(
    op: &Operator,
    policy: RemoteFingerprintPolicy,
    path: &str,
    expected: &RemoteExpectation,
) -> CoreResult<DeleteOutcome> {
    let current = current_remote_fingerprint(op, policy, path)?;
    if current.is_none() {
        return Ok(DeleteOutcome::Deleted);
    }
    if !expected.is_met_by(current.as_ref()) {
        return Ok(DeleteOutcome::RemoteChangedSinceListing);
    }
    op.delete(path)
        .map_err(|e| CoreError::Sync(format!("opendal delete {path}: {e}")))?;
    Ok(DeleteOutcome::Deleted)
}
