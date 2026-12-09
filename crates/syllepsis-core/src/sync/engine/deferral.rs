//! Paths a pass deliberately left for the next one.
//!
//! A deferred path is neither written locally nor marked synced in `SyncState`, so the next pass
//! fingerprints it afresh and re-plans it. The engine never retries within a pass: a busy editor
//! must not turn one pass into a loop.

use serde::Serialize;

use super::SyncReport;

/// Why a path was deferred.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum DeferralReason {
    /// The local file changed (an editor save) after the pass read it, so applying the pass's
    /// result would have overwritten or trashed that change.
    LocalEditDuringPass,
    /// The remote file changed (another device, an outside tool) after the pass listed it, so
    /// the planned put or delete would have overwritten or removed that change unseen.
    RemoteChangedSinceListing,
    /// Reading the remote note or its CRDT sidecar failed while choosing which history the local
    /// sidecar should carry; deciding without it could duplicate text or keep the wrong history.
    RemoteReadFailed,
}

/// One deferred path and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct DeferredSyncPath {
    pub path: String,
    pub reason: DeferralReason,
}

impl SyncReport {
    pub(super) fn defer(&mut self, path: &str, reason: DeferralReason) {
        tracing::info!(path = %crate::log_redaction::loggable(path), ?reason, "sync deferred a path to the next pass");
        self.deferred.push(DeferredSyncPath {
            path: path.to_string(),
            reason,
        });
    }
}
