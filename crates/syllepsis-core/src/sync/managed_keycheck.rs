//! The book's PIN keycheck (`_pinlock.json`) through managed cloud.
//!
//! Locked notes arriving on a device are useless without the keycheck: it holds the salt and KDF
//! parameters the PIN is stretched with, so a device that set its own PIN would derive a different
//! key. The file holds no note content (see `pinlock::keycheck`), so it travels as one cloud object
//! with a three-way rule against the hash last synced. If both sides changed (two PINs set or
//! changed independently), neither is touched and the report flags it: overwriting either could
//! leave notes encrypted under a key no PIN can derive any more.

use super::ManagedObjectStore;
use super::{cloud_path, ManagedCloudReport, ManagedCloudSyncEngine, ManagedCloudSyncState};
use crate::error::{CoreError, CoreResult};
use crate::pinlock::keycheck::KeyCheck;
use crate::storage::{layout, write_atomic};
use crate::sync::content_revision;

const KEYCHECK_OBJECT_NAME: &str = "pinlock.json";

impl<S: ManagedObjectStore> ManagedCloudSyncEngine<'_, S> {
    pub(super) fn exchange_pinlock_keycheck(
        &mut self,
        state: &mut ManagedCloudSyncState,
        report: &mut ManagedCloudReport,
    ) -> CoreResult<()> {
        let remote_path = cloud_path(self.book.metadata.book_id.as_str(), KEYCHECK_OBJECT_NAME);
        let local_path = layout::pinlock_path(&self.book.root);
        let local = match std::fs::read(&local_path) {
            Ok(bytes) => Some(bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        let remote = match self.store.get(&remote_path) {
            Ok(bytes) => Some(bytes),
            Err(CoreError::Sync(message)) if message.contains("not found") => None,
            Err(error) => return Err(error),
        };
        let local_hash = local.as_deref().map(content_revision);
        let remote_hash = remote.as_deref().map(content_revision);
        let base = state.pinlock_keycheck_base.clone();
        let Some(remote) = remote else {
            // A cloud deletion is not propagated: removing the local keycheck could strand
            // locked notes this device still holds.
            if let Some(local) = local {
                self.store.put(&remote_path, &local)?;
                state.pinlock_keycheck_base = local_hash;
                report.pinlock_keycheck_transferred = true;
            }
            return Ok(());
        };
        if local_hash == remote_hash {
            state.pinlock_keycheck_base = local_hash;
            return Ok(());
        }
        // No local keycheck counts as unchanged: a device without a PIN takes the book's.
        let local_unchanged = local.is_none() || base == local_hash;
        let remote_unchanged = base == remote_hash;
        match local {
            _ if local_unchanged => {
                serde_json::from_slice::<KeyCheck>(&remote).map_err(|e| {
                    CoreError::Sync(format!(
                        "cloud PIN keycheck {remote_path} is unreadable: {e}"
                    ))
                })?;
                write_atomic(&local_path, &remote)?;
                state.pinlock_keycheck_base = remote_hash;
                report.pinlock_keycheck_transferred = true;
            }
            Some(local) if remote_unchanged => {
                self.store.put(&remote_path, &local)?;
                state.pinlock_keycheck_base = local_hash;
                report.pinlock_keycheck_transferred = true;
            }
            _ => report.pinlock_keycheck_conflict = true,
        }
        Ok(())
    }
}
