//! The two plan actions that overwrite or remove local bytes — Pull and DeleteLocal — re-check the
//! local file immediately before acting.
//!
//! The plan is computed from fingerprints taken at the start of the pass, and a sync pass holds no
//! book lock, so an editor save can land between "fingerprint" and "apply". Acting on the stale
//! fingerprint would silently overwrite or trash that save. So each action re-hashes the file as
//! late as possible (after the remote bytes are already downloaded, for Pull) and, if the bytes
//! moved, takes the path the planner itself would have chosen had it seen the edit:
//! - Pull + local edit → both sides changed → Merge (notes) or Conflict copy (other files);
//! - DeleteLocal + local edit → "edited locally since the remote deleted it" → Push (keep our work).
//!
//! A residual window between the re-hash and the write remains; closing it fully needs a book lock
//! around the pass, which the callers do not take today.

use std::collections::BTreeMap;

use chrono::Utc;

use super::{SyncEngine, SyncReport};
use crate::error::CoreResult;
use crate::sync::local_folder::content_revision;
use crate::sync::state::SyncState;
use crate::sync::trash::move_to_sync_trash;
use crate::sync::{is_embedding_sidecar, is_note_md};

impl SyncEngine {
    /// The local file's content hash right now, or `None` if it does not exist.
    fn current_local_hash(&self, rel: &str) -> CoreResult<Option<String>> {
        match std::fs::read(self.full_contained(rel)?) {
            Ok(bytes) => Ok(Some(content_revision(&bytes))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Pull `path` over the local file, unless the local file changed since the plan's fingerprint
    /// (`planned_local_hash`, `None` if it was absent then); a changed file is merged instead.
    pub(super) fn pull_unless_edited_during_pass(
        &self,
        path: &str,
        planned_local_hash: Option<&String>,
        remote_primary: &BTreeMap<String, String>,
        remote_all: &BTreeMap<String, String>,
        state: &mut SyncState,
        report: &mut SyncReport,
    ) -> CoreResult<()> {
        let remote_revision = remote_primary.get(path).cloned().unwrap_or_default();
        let remote_bytes = self.provider.get(path)?;
        // A file deleted locally mid-pass has nothing to protect: the planner pulls a remote
        // edit over a local deletion anyway.
        let current_local_hash = self.current_local_hash(path)?;
        if current_local_hash.is_some() && current_local_hash.as_ref() != planned_local_hash {
            return self.merge_edit_made_during_pass(path, remote_all, state, report);
        }
        self.write_local(path, &remote_bytes)?;
        state.mark_synced(path, content_revision(&remote_bytes), remote_revision);
        self.pull_sidecar_of(path, remote_all, state)?;
        report.pulled.push(path.to_string());
        Ok(())
    }

    /// Move `path` to the sync trash to honor a remote deletion, unless the local file changed
    /// since the plan's fingerprint — then it is re-pushed, keeping the newer local work.
    pub(super) fn trash_local_unless_edited_during_pass(
        &self,
        path: &str,
        planned_local_hash: Option<&String>,
        state: &mut SyncState,
        report: &mut SyncReport,
    ) -> CoreResult<()> {
        match self.current_local_hash(path)? {
            Some(current) if Some(&current) != planned_local_hash => {
                if is_note_md(path) {
                    // The sidecar was reconciled before this edit; refresh it so the pushed pair
                    // agrees.
                    self.reconcile_note_sidecar(path, report)?;
                }
                self.push_file(path, state)?;
                self.push_sidecar_of(path, state)?;
                report.pushed.push(path.to_string());
                return Ok(());
            }
            Some(_) => {
                move_to_sync_trash(
                    &self.book_root,
                    &self.full_contained(path)?,
                    path,
                    Utc::now(),
                )?;
            }
            // Already gone locally: nothing to trash, only the bookkeeping to drop.
            None => {}
        }
        self.drop_sidecar(path, state, true)?;
        state.forget(path);
        report.deleted_local.push(path.to_string());
        Ok(())
    }

    /// Route a Pull whose local file was edited mid-pass the way the planner routes "changed on
    /// both sides": notes merge through their sidecars, embedding records pick the preferred
    /// record, anything else becomes a conflict copy (both variants kept).
    fn merge_edit_made_during_pass(
        &self,
        path: &str,
        remote_all: &BTreeMap<String, String>,
        state: &mut SyncState,
        report: &mut SyncReport,
    ) -> CoreResult<()> {
        if is_note_md(path) {
            // Step 1 reconciled the sidecar before this edit; fold the edit in first or the merge
            // would start from the pre-edit body and drop it.
            self.reconcile_note_sidecar(path, report)?;
            if self.merge_note(path, remote_all, state, report)? {
                report.merged.push(path.to_string());
            } else {
                report.conflicted.push(path.to_string());
            }
        } else {
            if is_embedding_sidecar(path) {
                self.resolve_embedding_conflict(path, state)?;
            } else {
                self.resolve_conflict(path, state)?;
            }
            report.conflicted.push(path.to_string());
        }
        Ok(())
    }
}
