//! Publishing this device's cloud-index fragment at the end of a pass (see
//! [`cloud_index`](crate::sync::cloud_index)): what entry set to publish, and when.
//!
//! The fragment is published when its entry set changed, and retried until it succeeds:
//! `SyncState::index_publish_pending` is set before the state is saved and cleared only after a
//! publish succeeded. A stale fragment cannot mislead readers (each entry is trusted only while
//! its fingerprint matches the listing), but it does make them download files the fresh one
//! would have priced for free.

use std::collections::BTreeMap;

use chrono::Utc;

use super::{SyncEngine, SyncReport};
use crate::error::CoreResult;
use crate::sync::cloud_index::{fragment_path, IndexEntry, UnreadableIndexFragment};
use crate::sync::provider::RemoteFingerprint;
use crate::sync::state::SyncState;

/// The timestamp-free identity of one published cloud-index entry: the parts that actually say
/// *what* is published. [`IndexEntry::updated_at`] is deliberately excluded — it is restamped on
/// every publish, so comparing whole entries could never tell "the entry set changed" from "only
/// the clock moved".
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PublishedEntryIdentity {
    remote_revision: String,
    remote_fingerprint: RemoteFingerprint,
    deleted: bool,
}

impl SyncEngine {
    /// Report fragments the listing could not use. If this device's own fragment is among them it
    /// is republished at the end of the pass, so its own entries become usable again.
    pub(super) fn note_unreadable_index_fragments(
        &self,
        unreadable_index_fragments: Vec<UnreadableIndexFragment>,
        state: &mut SyncState,
        report: &mut SyncReport,
    ) {
        let own_fragment = fragment_path(&self.author, self.actor.as_str());
        for unreadable in unreadable_index_fragments {
            tracing::warn!(
                path = %unreadable.path,
                reason = %unreadable.reason,
                "cloud-index fragment unreadable; its files are downloaded and hashed instead"
            );
            if unreadable.path == own_fragment {
                state.index_publish_pending = true;
            }
            report.unreadable_index_fragments.push(unreadable);
        }
    }

    /// Persist `state`, then publish this device's fragment if the entry set changed this pass or
    /// an earlier publish never succeeded. A quiet pass uploads nothing: otherwise every idle
    /// auto-sync tick would write a fragment differing only in `updated_at`.
    pub(super) fn save_state_and_publish_index(
        &self,
        state: &mut SyncState,
        report: &SyncReport,
        published_entries_before_pass: &BTreeMap<String, PublishedEntryIdentity>,
    ) -> CoreResult<()> {
        // Persisted with the pending flag, so a failed publish retries the tombstones too.
        state
            .pending_index_tombstones
            .extend(report.deleted_remote.iter().cloned());
        let identities = self.index_entry_identities(state);
        if identities != *published_entries_before_pass {
            state.index_publish_pending = true;
        }
        state.save(&self.book_root)?;
        if !state.index_publish_pending {
            return Ok(());
        }
        let now = Utc::now();
        let entries: BTreeMap<String, IndexEntry> = identities
            .into_iter()
            .map(|(path, identity)| {
                (
                    path,
                    IndexEntry {
                        revision: identity.remote_revision,
                        remote_fingerprint: identity.remote_fingerprint,
                        updated_at: now,
                        deleted: identity.deleted,
                    },
                )
            })
            .collect();
        // A failure leaves the pending flag saved, so the next pass retries.
        self.provider
            .publish_index(self.actor.as_str(), &self.author, &self.book_id, &entries)?;
        state.index_publish_pending = false;
        state.pending_index_tombstones.clear();
        state.save(&self.book_root)
    }

    /// The timestamp-free entry set this device would publish for `state`: one entry per live
    /// syncable primary file with a recorded fingerprint, plus a tombstone for each remote delete
    /// not yet published (unless the path is live again). A record without a fingerprint (old
    /// state, or a put whose receipt could not be tied to our bytes) is left out: nobody could
    /// verify it.
    pub(super) fn index_entry_identities(
        &self,
        state: &SyncState,
    ) -> BTreeMap<String, PublishedEntryIdentity> {
        let mut identities: BTreeMap<String, PublishedEntryIdentity> = BTreeMap::new();
        for (path, synced) in &state.files {
            if !self.is_syncable_primary_path(path) {
                continue;
            }
            let Some(remote_fingerprint) = &synced.remote_fingerprint else {
                continue;
            };
            identities.insert(
                path.clone(),
                PublishedEntryIdentity {
                    remote_revision: synced.remote_revision.clone(),
                    remote_fingerprint: remote_fingerprint.clone(),
                    deleted: false,
                },
            );
        }
        for path in &state.pending_index_tombstones {
            if state.files.contains_key(path) {
                continue;
            }
            identities.insert(
                path.clone(),
                PublishedEntryIdentity {
                    remote_revision: String::new(),
                    remote_fingerprint: RemoteFingerprint {
                        size: 0,
                        modified: None,
                        etag: None,
                    },
                    deleted: true,
                },
            );
        }
        identities
    }
}
