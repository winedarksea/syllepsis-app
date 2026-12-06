//! Publishing this device's cloud-index fragment at the end of a pass (see
//! [`cloud_index`](crate::sync::cloud_index)): what entry set to publish, and when a quiet pass may
//! skip the upload.

use std::collections::BTreeMap;

use chrono::Utc;

use super::{SyncEngine, SyncReport};
use crate::error::CoreResult;
use crate::sync::cloud_index::IndexEntry;
use crate::sync::state::SyncState;

/// The timestamp-free identity of one published cloud-index entry: the parts that actually say
/// *what* is published. [`IndexEntry::updated_at`] is deliberately excluded — it is restamped on
/// every pass by construction, so comparing whole entries could never distinguish "the entry set
/// changed" from "only the clock moved" (see [`SyncEngine::publish_index`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PublishedEntryIdentity {
    remote_revision: String,
    deleted: bool,
}

impl SyncEngine {
    /// Publish this device's cloud-index fragment from the just-persisted [`SyncState`]: one entry
    /// per live syncable primary file (its remote revision) plus a tombstone for each path deleted
    /// remotely this pass. Written once per pass (not per put) so the fragment is uploaded at most
    /// once. A no-op for providers without a cheap index (the default `publish_index`).
    ///
    /// Uploads nothing when the pass changed nothing *and* would publish the same entry set it
    /// started with: otherwise every idle auto-sync tick would write a fresh fragment whose only
    /// difference is `updated_at`, i.e. remote traffic (and, on a real cloud, a new revision of the
    /// fragment) for a book nobody touched. Skipping is safe because the fragment already on the
    /// remote carries exactly these entries — it was published by whichever earlier pass last
    /// changed them — and because the index is only an accelerator: if it were somehow missing or
    /// stale, readers fall back to download-and-hash, which is always correct (see
    /// [`cloud_index`](super::cloud_index)).
    pub(super) fn publish_index(
        &self,
        state: &SyncState,
        report: &SyncReport,
        published_entries_before_pass: &BTreeMap<String, PublishedEntryIdentity>,
    ) -> CoreResult<()> {
        let identities = self.index_entry_identities(state, report);
        if report.is_noop() && identities == *published_entries_before_pass {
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
                        updated_at: now,
                        deleted: identity.deleted,
                    },
                )
            })
            .collect();
        self.provider
            .publish_index(self.actor.as_str(), &self.author, &self.book_id, &entries)
    }

    /// The timestamp-free entry set this device would publish for `state` and `report`: one entry per
    /// live syncable primary file, overridden by a tombstone for each path deleted remotely this pass
    /// (a tombstone always wins over a leftover live entry for the same path).
    pub(super) fn index_entry_identities(
        &self,
        state: &SyncState,
        report: &SyncReport,
    ) -> BTreeMap<String, PublishedEntryIdentity> {
        let mut identities: BTreeMap<String, PublishedEntryIdentity> = BTreeMap::new();
        for (path, synced) in &state.files {
            if !self.is_syncable_primary_path(path) {
                continue;
            }
            identities.insert(
                path.clone(),
                PublishedEntryIdentity {
                    remote_revision: synced.remote_revision.clone(),
                    deleted: false,
                },
            );
        }
        for path in &report.deleted_remote {
            identities.insert(
                path.clone(),
                PublishedEntryIdentity {
                    remote_revision: String::new(),
                    deleted: true,
                },
            );
        }
        identities
    }
}
