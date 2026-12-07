//! Refuses a first pass that would mix two populated folders after the remote root changed.
//!
//! When the saved [`SyncState`](crate::sync::SyncState) was recorded against another remote root
//! (sync re-pointed at another folder, or a cloud root moved), the pass starts from empty state:
//! it never deletes, but it would still pull every foreign file into the book, push every note
//! into the foreign folder, and turn each differing pair into a conflict. That is only safe when
//! one side is empty. With files on both sides the pass is refused before anything is written
//! (this runs before the sidecar reconcile), and the user decides via Forget sync state, which
//! deletes the saved state: an absent state is a fresh first sync, never refused here.

use std::collections::BTreeMap;

use super::SyncEngine;
use crate::error::{CoreError, CoreResult};

impl SyncEngine {
    /// `set_aside_remote_root` is the root the saved state was recorded against, when it differs
    /// from the provider's (see [`SyncState::load_for_remote_root`](crate::sync::SyncState::load_for_remote_root)).
    pub(super) fn refuse_populated_folder_change(
        &self,
        set_aside_remote_root: Option<&str>,
        remote_all: &BTreeMap<String, String>,
    ) -> CoreResult<()> {
        let Some(previous_remote_root) = set_aside_remote_root else {
            return Ok(());
        };
        let remote_file_count = remote_all
            .keys()
            .filter(|path| self.is_syncable_primary_path(path))
            .count();
        if remote_file_count == 0 {
            return Ok(());
        }
        let local_has_syncable_files = self
            .walk_files()?
            .iter()
            .any(|path| self.is_syncable_local_path(path));
        if !local_has_syncable_files {
            return Ok(());
        }
        Err(CoreError::SyncFolderChangedWithExistingFiles {
            previous_remote_root: previous_remote_root.to_string(),
            new_remote_root: self.provider.resolved_remote_root(),
            remote_file_count,
        })
    }
}
