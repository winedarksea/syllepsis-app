//! Plan actions that overwrite or remove local bytes, applied so an editor save is never lost.
//!
//! The plan is computed from fingerprints taken at the start of the pass, and the pass reads the
//! network without holding the host's writer lock, so an editor save can land between
//! "fingerprint" and "apply". Two checks protect it:
//! - **Early re-hash** (no lock), after the remote bytes are downloaded: if the file already moved,
//!   take the path the planner would have chosen had it seen the edit — Pull becomes a both-sides
//!   merge (notes) or conflict copy (other files); DeleteLocal becomes a Push (keep our work).
//! - **Gated apply** ([`local_apply_gate`](super::local_apply_gate)): the write itself re-checks
//!   the hash inside the host's writer lock, so a save is wholly before the check (write skipped)
//!   or wholly after the write (the save path's stale-baseline merge handles it). This closes the
//!   check-then-act window the early re-hash leaves.
//!
//! Still exposed: writers that do not take the host's lock — external editors and the local-AI
//! worker's own `Book` handle (which writes only `_embeddings/`). An external edit inside the
//! window is still caught by the hash check unless it lands between the check and the rename.

use std::collections::BTreeMap;

use chrono::Utc;

use super::deferral::DeferralReason;
use super::local_apply_gate::LocalApplyOutcome;
use super::note_merge::BothSidesChangedOutcome;
use super::remote_writes::RemoteWriteOutcome;
use super::sidecar_reconcile::SidecarReconcileOutcome;
use super::{SyncEngine, SyncReport};
use crate::error::{CoreError, CoreResult};
use crate::sync::local_folder::content_revision;
use crate::sync::state::SyncState;
use crate::sync::trash::move_to_sync_trash;
use crate::sync::{is_embedding_sidecar, is_note_md};

impl SyncEngine {
    /// Pull `path` over the local file, unless the local file changed since the plan's fingerprint
    /// (`planned_local_hash`, `None` if it was absent then); a changed file is merged instead.
    pub(super) fn pull_unless_edited_during_pass(
        &self,
        path: &str,
        planned_local_hash: Option<&String>,
        remote_all: &BTreeMap<String, String>,
        state: &mut SyncState,
        report: &mut SyncReport,
    ) -> CoreResult<()> {
        let listed = self.listed_version(path).ok_or_else(|| {
            CoreError::Sync(format!("pull of {path}: not in this pass's remote listing"))
        })?;
        // Deliberately not bound to the listing (`get_as_listed`): no merge or lineage decision is
        // made from these bytes. A newer revision is still a real remote state, written over the
        // local file only through the gated apply, and marked synced under the *listed* revision
        // and fingerprint, so the next listing differs and re-plans the path from what it holds.
        let remote_bytes = self.provider.get(path)?;
        // A file deleted locally mid-pass has nothing to protect: the planner pulls a remote
        // edit over a local deletion anyway. So "still absent" is as good as "still planned".
        let expected_local_hash = match self.current_local_hash(path)? {
            None => None,
            Some(current) if Some(&current) == planned_local_hash => Some(current),
            Some(_) => return self.resolve_changed_on_both_sides(path, remote_all, state, report),
        };
        let outcome =
            self.apply_local_if_unchanged(path, expected_local_hash.as_deref(), &mut || {
                self.write_local(path, &remote_bytes)
            })?;
        if outcome == LocalApplyOutcome::ChangedDuringPass {
            // Saved between the early re-hash and the gate: merge like the early case. Removed
            // instead: nothing to merge against, so let the next pass re-plan it.
            if self.current_local_hash(path)?.is_some() {
                return self.resolve_changed_on_both_sides(path, remote_all, state, report);
            }
            report.defer(path, DeferralReason::LocalEditDuringPass);
            return Ok(());
        }
        // Revision and fingerprint both come from the listing. If the file changed between the
        // listing and the download, the next listing's fingerprint differs and it is re-priced.
        state.mark_synced(
            path,
            content_revision(&remote_bytes),
            listed.revision,
            Some(listed.remote_fingerprint),
        );
        self.pull_sidecar_of(path, remote_all, state)?;
        report.pulled.push(path.to_string());
        Ok(())
    }

    /// Move `path` to the sync trash to honor a remote deletion, unless the local file changed
    /// since the plan's fingerprint — then it is re-pushed, keeping the newer local work.
    ///
    /// A change caught only inside the gate defers instead of pushing: the file may have been
    /// edited *or* removed there, and the next pass's fresh fingerprint plans whichever it was
    /// (Push for an edit). Either way the edited file is never trashed.
    pub(super) fn trash_local_unless_edited_during_pass(
        &self,
        path: &str,
        planned_local_hash: Option<&String>,
        remote_all: &BTreeMap<String, String>,
        state: &mut SyncState,
        report: &mut SyncReport,
    ) -> CoreResult<()> {
        match self.current_local_hash(path)? {
            Some(current) if Some(&current) != planned_local_hash => {
                // The sidecar was reconciled before this edit; refresh it so the pushed pair
                // agrees. Saved again meanwhile: let the next pass push the settled pair.
                if is_note_md(path) {
                    if let SidecarReconcileOutcome::Deferred(reason) =
                        self.reconcile_note_sidecar(path, state, remote_all, report)?
                    {
                        report.defer(path, reason);
                        return Ok(());
                    }
                }
                // Not listed, so these expect the path still absent: recreated remotely
                // meanwhile, the next pass plans both versions.
                // Sidecar first, as for a planned Push.
                if self.push_sidecar_of(path, state)?
                    == RemoteWriteOutcome::RemoteChangedSinceListing
                    || self.push_file(path, state)? == RemoteWriteOutcome::RemoteChangedSinceListing
                {
                    report.defer(path, DeferralReason::RemoteChangedSinceListing);
                    return Ok(());
                }
                report.pushed.push(path.to_string());
                return Ok(());
            }
            Some(current) => {
                let live_note = self.full_contained(path)?;
                let outcome = self.apply_local_if_unchanged(path, Some(&current), &mut || {
                    move_to_sync_trash(&self.book_root, &live_note, path, Utc::now())?;
                    self.unlink_local_sidecar(path)
                })?;
                if outcome == LocalApplyOutcome::ChangedDuringPass {
                    report.defer(path, DeferralReason::LocalEditDuringPass);
                    return Ok(());
                }
                self.forget_sidecar(path, state, true)?;
            }
            // Already gone locally: nothing to trash, only the sidecar and bookkeeping to drop.
            None => {
                if self.unlink_local_sidecar_if_note_absent(path)?
                    == LocalApplyOutcome::ChangedDuringPass
                {
                    report.defer(path, DeferralReason::LocalEditDuringPass);
                    return Ok(());
                }
                self.forget_sidecar(path, state, true)?;
            }
        }
        state.forget(path);
        report.deleted_local.push(path.to_string());
        Ok(())
    }

    /// Route a path changed on both sides — planned that way, or a Pull whose local file was
    /// edited mid-pass: notes merge through their sidecars, embedding records pick the preferred
    /// record, anything else becomes a conflict copy (both variants kept). Each records the path
    /// as merged, conflicted or deferred.
    pub(super) fn resolve_changed_on_both_sides(
        &self,
        path: &str,
        remote_all: &BTreeMap<String, String>,
        state: &mut SyncState,
        report: &mut SyncReport,
    ) -> CoreResult<()> {
        let merge_outcome = if is_note_md(path) {
            // `merge_note` folds a mid-pass edit into the sidecar before merging.
            self.merge_note(path, remote_all, state, report)?
        } else if is_embedding_sidecar(path) {
            self.resolve_embedding_conflict(path, remote_all, state)?
        } else {
            self.resolve_conflict(path, remote_all, state)?
        };
        match merge_outcome {
            BothSidesChangedOutcome::Merged => report.merged.push(path.to_string()),
            BothSidesChangedOutcome::Conflicted => report.conflicted.push(path.to_string()),
            BothSidesChangedOutcome::Deferred(reason) => report.defer(path, reason),
        }
        Ok(())
    }
}
