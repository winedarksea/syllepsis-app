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
//! `ConditionNotMatch`). Elsewhere, and for creates, the file is stat'ed and compared right before
//! the write: a writer landing inside that one-request window is not caught. On Drive and Dropbox
//! the receipt fingerprint comes from a stat after the write, for the same reason; a writer landing
//! between the write and that stat makes this device record the other writer's fingerprint
//! against its own revision, which only matters if that writer kept the same size and timestamp.

use chrono::{DateTime, Utc};
use opendal::blocking::Operator;
use opendal::options::WriteOptions;
use opendal::{ErrorKind, Metadata};
use syllepsis_core::sync::{
    DeleteOutcome, PutOutcome, PutReceipt, RemoteExpectation, RemoteFingerprint,
};
use syllepsis_core::{CoreError, CoreResult};

use super::content_revision;

/// Which metadata a service's lister reports, and so what a fingerprint may contain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RemoteFingerprintPolicy {
    /// Google Drive and Dropbox: size and modification time, no etag.
    SizeAndModified,
    /// OneDrive: etag, size and modification time; writes honour `If-Match`.
    EtagSizeAndModified,
}

impl RemoteFingerprintPolicy {
    pub(super) fn for_provider(provider: &str) -> RemoteFingerprintPolicy {
        match provider {
            "onedrive" => RemoteFingerprintPolicy::EtagSizeAndModified,
            _ => RemoteFingerprintPolicy::SizeAndModified,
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

    /// The etag to send as `If-Match`, when the service enforces it and the listing had one.
    fn server_side_precondition(self, expected: &RemoteExpectation) -> Option<String> {
        match (self, expected) {
            (
                RemoteFingerprintPolicy::EtagSizeAndModified,
                RemoteExpectation::Listed(RemoteFingerprint {
                    etag: Some(etag), ..
                }),
            ) => Some(etag.clone()),
            _ => None,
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
    let written = match policy.server_side_precondition(expected) {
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
    let remote_fingerprint = match policy {
        RemoteFingerprintPolicy::EtagSizeAndModified => policy.project(&written),
        RemoteFingerprintPolicy::SizeAndModified => current_remote_fingerprint(op, policy, path)?
            .ok_or_else(|| {
            CoreError::Sync(format!(
                "opendal write {path}: file missing right after writing"
            ))
        })?,
    };
    Ok(PutOutcome::Written(PutReceipt {
        revision: content_revision(bytes),
        remote_fingerprint,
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
