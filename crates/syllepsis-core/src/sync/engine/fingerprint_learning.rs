//! Learning the fingerprint of a version this device wrote, after the fact.
//!
//! Receipts carry no fingerprint where a stat after the write could describe another writer's
//! file (Drive, Dropbox, the local folder). Such a record is never trusted, so the next listing
//! downloads and hashes the file. When that hash equals the recorded revision, the listed
//! fingerprint is a candidate, but the download alone does not bind it: the file may have changed
//! between the listing and the download, so the hashed bytes and the listed fingerprint describe
//! different versions. So a stat is taken *after* the download, and the fingerprint is learned
//! only if it still reports the listed one: the file did not change across the download, so
//! listing, download and stat describe one version (a change and change back in between is
//! harmless). A provider whose reads can serve bytes older than its own stat is not covered.
//! This costs one extra request per file, once.

use super::SyncEngine;
use crate::error::CoreResult;
use crate::sync::provider::RemoteEntry;
use crate::sync::state::SyncState;

impl SyncEngine {
    /// Record `entry`'s listed fingerprint against this device's matching revision, if a stat
    /// taken now (after `list()` priced the entry) confirms the listed version is still stored.
    pub(super) fn learn_confirmed_remote_fingerprint(
        &self,
        entry: &RemoteEntry,
        state: &mut SyncState,
    ) -> CoreResult<()> {
        if !state.could_learn_remote_fingerprint(
            &entry.path,
            &entry.revision,
            &entry.remote_fingerprint,
        ) {
            return Ok(());
        }
        let current = self.provider.current_fingerprint(&entry.path)?;
        if current.as_ref() == Some(&entry.remote_fingerprint) {
            state.learn_remote_fingerprint(&entry.path, &entry.revision, &entry.remote_fingerprint);
        }
        Ok(())
    }
}
