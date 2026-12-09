//! Remote reads bound to this pass's listing, for decisions made from that listing.
//!
//! Sidecar lineage decides from the listing whether the remote note is the revision this device
//! last synced (the known ancestor of the local body), then acts on bytes fetched later. If another
//! device wrote in between, the fetched note is a revision this device never saw: treating it as
//! the ancestor and applying the local body on top would delete its new text from the local
//! sidecar, and the next pass would push that deletion with no conflict copy. So every read a
//! lineage decision acts on must hold exactly the listed bytes, or the path is deferred.
//!
//! Revisions are content hashes of the stored bytes on every provider (listings hash downloaded
//! bytes, write receipts hash the bytes written, cloud-index entries carry those receipts), so
//! hashing the fetched bytes is an exact check.

use std::collections::BTreeMap;

use super::deferral::DeferralReason;
use super::SyncEngine;
use crate::crdt::CrdtBackend;
use crate::sync::local_folder::content_revision;

/// Bytes read as listed, or `None` when the path was not listed. `Err`: the path is deferred.
pub(super) type ListedRemoteRead = Result<Option<Vec<u8>>, DeferralReason>;

impl SyncEngine {
    /// Read `rel` only if the remote still holds the revision this pass listed for it.
    pub(super) fn get_as_listed(
        &self,
        rel: &str,
        remote_all: &BTreeMap<String, String>,
    ) -> ListedRemoteRead {
        let Some(listed_revision) = remote_all.get(rel) else {
            return Ok(None);
        };
        let bytes = self.provider.get(rel).map_err(|error| {
            tracing::warn!(path = %crate::log_redaction::loggable(rel), error = %crate::log_redaction::loggable(&error), "cannot read a remote file a sync decision needs");
            DeferralReason::RemoteReadFailed
        })?;
        if &content_revision(&bytes) != listed_revision {
            tracing::info!(
                path = %crate::log_redaction::loggable(rel),
                "the remote file changed after this pass listed it; leaving it to the next pass"
            );
            // The listing itself may be the stale side (a memoized or index-vouched revision the
            // fingerprint did not invalidate), so the next listing must re-derive it.
            if let Some(listed) = self.listed_version(rel) {
                self.contradicted_listings
                    .lock()
                    .expect("contradiction lock")
                    .insert(rel.to_string(), listed.remote_fingerprint);
            }
            return Err(DeferralReason::RemoteChangedSinceListing);
        }
        Ok(Some(bytes))
    }

    /// The remote sidecar's bytes (as listed), only if it loads under `backend` and its text equals
    /// the remote note body. A sidecar out of step with its note (an upload caught between the two
    /// puts, or a stale copy) would merge edits the remote note does not show, or miss ones it
    /// does. `Ok(None)`: not listed or not trustworthy.
    pub(super) fn trusted_remote_sidecar(
        &self,
        sidecar_rel: &str,
        remote_all: &BTreeMap<String, String>,
        backend: &dyn CrdtBackend,
        remote_body: &str,
    ) -> ListedRemoteRead {
        let Some(bytes) = self.get_as_listed(sidecar_rel, remote_all)? else {
            return Ok(None);
        };
        Ok(match backend.load_document(&self.actor, &bytes) {
            Ok(remote_doc) if remote_doc.text() == remote_body => Some(bytes),
            _ => None,
        })
    }
}
