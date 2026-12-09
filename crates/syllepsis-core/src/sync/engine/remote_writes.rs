//! Every remote write and delete of a pass, each conditional on what the pass's listing saw.
//!
//! The pass lists the remote once and remembers what it saw per path ([`ListedRemoteVersion`]).
//! A put or delete names that as its expectation (`Absent` when the path was not listed), so a
//! file another device changed after the listing is never overwritten or removed: the provider
//! reports `RemoteChangedSinceListing` and the caller defers the path
//! ([`DeferralReason::RemoteChangedSinceListing`](super::deferral::DeferralReason)), touching
//! nothing local and marking nothing synced. The next pass lists again and re-plans.
//!
//! A successful put returns a [`PendingSyncMark`] instead of updating `SyncState` directly: in the
//! merge and conflict paths the remote is written *before* the gated local write, and the path
//! may be marked synced only once both have landed.

use std::collections::BTreeMap;

use super::conflict_copy::ConflictCopy;
use super::SyncEngine;
use crate::error::CoreResult;
use crate::sync::local_folder::content_revision;
use crate::sync::provider::{
    DeleteOutcome, PutOutcome, PutReceipt, RemoteExpectation, RemoteFingerprint, RemoteRevision,
};
use crate::sync::state::SyncState;

/// What this pass's listing (or this pass's own later write) says is stored at one path.
#[derive(Debug, Clone)]
pub(super) struct ListedRemoteVersion {
    pub(super) revision: RemoteRevision,
    pub(super) remote_fingerprint: RemoteFingerprint,
}

/// Whether a remote write of a pass went through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RemoteWriteOutcome {
    Written,
    /// The remote changed after this pass listed it; nothing was written.
    RemoteChangedSinceListing,
}

/// A `SyncState` record to write once every effect of resolving a path has landed.
#[derive(Debug)]
pub(super) struct PendingSyncMark {
    path: String,
    local_hash: String,
    receipt: PutReceipt,
}

impl PendingSyncMark {
    /// `bytes` are what now sits on both sides of `path`.
    pub(super) fn new(path: &str, bytes: &[u8], receipt: PutReceipt) -> PendingSyncMark {
        PendingSyncMark {
            path: path.to_string(),
            local_hash: content_revision(bytes),
            receipt,
        }
    }

    pub(super) fn record(self, state: &mut SyncState) {
        state.mark_synced(
            &self.path,
            self.local_hash,
            self.receipt.revision,
            self.receipt.remote_fingerprint,
        );
    }
}

/// Record every mark (all effects of the resolution landed).
pub(super) fn record_all(marks: Vec<PendingSyncMark>, state: &mut SyncState) {
    for mark in marks {
        mark.record(state);
    }
}

impl SyncEngine {
    /// Replace the pass's view of the remote with a fresh listing.
    pub(super) fn remember_listing(&self, listed: BTreeMap<String, ListedRemoteVersion>) {
        *self.listed_remote_versions.lock().expect("listing lock") = listed;
    }

    /// What the listing says is at `rel`, if anything.
    pub(super) fn listed_version(&self, rel: &str) -> Option<ListedRemoteVersion> {
        self.listed_remote_versions
            .lock()
            .expect("listing lock")
            .get(rel)
            .cloned()
    }

    fn listed_expectation(&self, rel: &str) -> RemoteExpectation {
        match self.listed_version(rel) {
            Some(listed) => RemoteExpectation::Listed(listed.remote_fingerprint),
            None => RemoteExpectation::Absent,
        }
    }

    /// Put `bytes` at `rel` if it still holds what the listing saw. `None`: the remote changed
    /// since the listing and nothing was written.
    pub(super) fn put_bytes_as_listed(
        &self,
        rel: &str,
        bytes: &[u8],
    ) -> CoreResult<Option<PendingSyncMark>> {
        let expected = self.listed_expectation(rel);
        match self
            .provider
            .put_if_remote_unchanged(rel, bytes, &expected)?
        {
            PutOutcome::Written(receipt) => {
                // A later write to the same path in this pass must expect what was just written.
                // Without a fingerprint tied to our bytes there is nothing safe to expect: the
                // path is dropped from the view, so a later write expects it absent and is
                // refused (deferred) rather than trusting a possibly foreign fingerprint.
                let mut listed = self.listed_remote_versions.lock().expect("listing lock");
                match &receipt.remote_fingerprint {
                    Some(remote_fingerprint) => listed.insert(
                        rel.to_string(),
                        ListedRemoteVersion {
                            revision: receipt.revision.clone(),
                            remote_fingerprint: remote_fingerprint.clone(),
                        },
                    ),
                    None => listed.remove(rel),
                };
                drop(listed);
                Ok(Some(PendingSyncMark::new(rel, bytes, receipt)))
            }
            PutOutcome::RemoteChangedSinceListing => {
                tracing::info!(path = %crate::log_redaction::loggable(rel), "remote changed since listing; put refused");
                Ok(None)
            }
        }
    }

    /// Put the local file at `rel` (as it is on disk now) if the remote still holds what the
    /// listing saw.
    pub(super) fn put_local_file_as_listed(
        &self,
        rel: &str,
    ) -> CoreResult<Option<PendingSyncMark>> {
        let bytes = std::fs::read(self.full_contained(rel)?)?;
        self.put_bytes_as_listed(rel, &bytes)
    }

    /// Delete `rel` remotely if it still holds what the listing saw.
    pub(super) fn delete_remote_as_listed(&self, rel: &str) -> CoreResult<RemoteWriteOutcome> {
        let expected = self.listed_expectation(rel);
        match self.provider.delete_if_remote_unchanged(rel, &expected)? {
            DeleteOutcome::Deleted => {
                self.listed_remote_versions
                    .lock()
                    .expect("listing lock")
                    .remove(rel);
                Ok(RemoteWriteOutcome::Written)
            }
            DeleteOutcome::RemoteChangedSinceListing => {
                tracing::info!(path = %crate::log_redaction::loggable(rel), "remote changed since listing; delete refused");
                Ok(RemoteWriteOutcome::RemoteChangedSinceListing)
            }
        }
    }

    /// Publish copies of local variants once the gated local write has put them on disk. A copy
    /// refused here stays local and unmarked, so the next pass plans it like any new file.
    pub(super) fn publish_local_variant_copies(
        &self,
        copies: &[ConflictCopy],
        state: &mut SyncState,
    ) -> CoreResult<()> {
        for copy in copies {
            if let Some(marks) = self.publish_conflict_copies(std::slice::from_ref(copy))? {
                record_all(marks, state);
            }
        }
        Ok(())
    }

    /// Publish conflict copies, unrecorded. Copies of *remote* variants go through here before
    /// the live file is put: the put overwrites the only other place those bytes exist. `None`:
    /// some copy's path changed remotely since the listing; the caller defers.
    ///
    /// Copy paths are content-addressed, so a listed copy holding exactly these bytes was
    /// published by another device resolving the same conflict and is reused as is. A listed
    /// file holding anything else is never overwritten.
    pub(super) fn publish_conflict_copies(
        &self,
        copies: &[ConflictCopy],
    ) -> CoreResult<Option<Vec<PendingSyncMark>>> {
        let mut marks = Vec::new();
        for copy in copies {
            let copy_hash = content_revision(&copy.bytes);
            let mark = match self.listed_version(&copy.relative_path) {
                Some(listed) if listed.revision == copy_hash => Some(PendingSyncMark::new(
                    &copy.relative_path,
                    &copy.bytes,
                    PutReceipt {
                        revision: listed.revision,
                        remote_fingerprint: Some(listed.remote_fingerprint),
                    },
                )),
                Some(_) => None,
                None => self.put_bytes_as_listed(&copy.relative_path, &copy.bytes)?,
            };
            match mark {
                Some(mark) => marks.push(mark),
                None => return Ok(None),
            }
        }
        Ok(Some(marks))
    }
}
