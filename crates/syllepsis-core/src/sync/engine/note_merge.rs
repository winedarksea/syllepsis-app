//! Files changed on both sides since the last sync: note merges (whole-file conflicts are in
//! [`whole_file_conflict`](super::whole_file_conflict)).
//!
//! Rules every path here follows, in priority order:
//! 1. No edit is dropped silently. A body the merge cannot keep live (a concurrent LWW loser, or a
//!    local body replaced by a remote one with no trustworthy sidecar to merge through) is kept as
//!    a `.conflict-*` copy with a fresh note id (see [`conflict_copy`](super::conflict_copy)).
//! 2. A losing variant is durable before anything overwrites the copy it came from. The remote
//!    file is overwritten first (rule 5), so a copy of a *remote* variant is published before the
//!    live file is put (a plaintext loser that must never reach the remote goes to this device's
//!    sync trash instead); a copy of a *local* variant is written to disk first, outside the
//!    live file's hash check, so a deferral cannot drop it, and published after the gated write.
//! 3. Plaintext of a note that is PIN-locked on the other side never goes to the remote, not even
//!    as a conflict copy: it is kept only in this device's sync trash.
//! 4. The result is computed outside the gate from the local bytes read earlier; every local write
//!    of one resolution (copies, trash, sidecar, live file) then runs in one gated apply guarded by
//!    the hash of those bytes (see [`local_apply_gate`](super::local_apply_gate)).
//! 5. Remote before local: every put expects what the listing saw, and runs before the gated
//!    local write. Refused (the remote changed since the listing): nothing local is touched and
//!    the path is deferred. Applied remotely but the gate then finds an editor save: the local
//!    write is skipped and the path deferred; the remote holds the merge, and the next pass
//!    merges the save into it (CRDT merges and conflict-copy paths are deterministic, so this
//!    converges). Either way nothing is marked synced until both sides landed, so the next pass
//!    re-plans the path rather than trusting a half-applied resolution.

use std::collections::BTreeMap;

use super::conflict_copy::{conflict_copy_of_note, ConflictCopy};
use super::deferral::DeferralReason;
use super::local_apply_gate::LocalApplyOutcome;
use super::remote_writes::{record_all, PendingSyncMark};
use super::sidecar_lineage::{LocalSidecar, SidecarLineage, TrustedRemoteSidecar};
use super::sidecar_reconcile::SidecarReconcileOutcome;
use super::{push_once, SyncEngine, SyncReport};
use crate::crdt::{CrdtBackend, MergeDiscardedSide, NoteCrdt};
use crate::error::{CoreError, CoreResult};
use crate::markdown::frontmatter;
use crate::model::Note;
use crate::storage::atomic::write_atomic;
use crate::sync::local_folder::content_revision;
use crate::sync::sidecar_rel_path;
use crate::sync::state::SyncState;

/// How a path changed on both sides was resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BothSidesChangedOutcome {
    Merged,
    /// Resolved, but a variant was kept as a conflict copy (or the file was not mergeable).
    Conflicted,
    /// Left for the next pass (rule 5); nothing was marked synced.
    Deferred(DeferralReason),
}

/// Conflict copies split by where the losing bytes came from, which decides when they are
/// published (rule 2): a remote variant before the put that overwrites it, a local variant after
/// the gated write has put it on disk (publishing it earlier only adds remote noise when the gate
/// then defers).
#[derive(Default)]
struct ConflictCopiesByOrigin {
    of_remote_variants: Vec<ConflictCopy>,
    of_local_variants: Vec<ConflictCopy>,
}

impl ConflictCopiesByOrigin {
    fn is_empty(&self) -> bool {
        self.of_remote_variants.is_empty() && self.of_local_variants.is_empty()
    }
}

/// Parse `bytes` as a note, or `None` if they are not UTF-8 or not a parseable note.
pub(super) fn parse_note_bytes(bytes: &[u8]) -> Option<Note> {
    std::str::from_utf8(bytes)
        .ok()
        .and_then(|text| frontmatter::parse_note(text).ok())
}

/// A path planned as changed on both sides must be in the listing that planned it.
pub(super) fn not_listed_for_both_sides_change(path: &str) -> CoreError {
    CoreError::Sync(format!(
        "{path} was planned as changed on both sides but is not in the remote listing"
    ))
}

impl SyncEngine {
    /// Both sides changed a note: merge the two CRDT sidecars, render the merged body back into the
    /// markdown, and push both. Markdown frontmatter takes the local copy (a known POC limitation —
    /// concurrent *metadata* edits last-writer-win).
    ///
    /// `Merged` is a clean merge. `Conflicted`: a body was preserved as a conflict copy, or there
    /// was no reliable body to merge against (the local note failed to parse, the remote is not
    /// valid UTF-8 or fails to parse, or either side is PIN-locked) and the file went through
    /// [`resolve_conflict`](Self::resolve_conflict). A local sidecar that is missing, corrupt or
    /// unrelated to a trusted remote one goes through [`sidecar_lineage`](super::sidecar_lineage):
    /// the remote history is adopted and a local body it does not hold is kept as a conflict
    /// copy. With no trusted remote sidecar, a corrupt local one is rebuilt from the local body
    /// (recorded in `report.rebuilt_sidecars`) and the merge proceeds. `Deferred`: see rule 5.
    pub(super) fn merge_note(
        &self,
        path: &str,
        remote_all: &BTreeMap<String, String>,
        state: &mut SyncState,
        report: &mut SyncReport,
    ) -> CoreResult<BothSidesChangedOutcome> {
        // Step 2 reconciled the sidecar from the body on disk then; an editor save since would be
        // missing from it, and the merge below renders `doc.text()` over the note file, so fold
        // the current body in first or that save is overwritten and kept nowhere.
        if let SidecarReconcileOutcome::Deferred(reason) =
            self.reconcile_note_sidecar(path, state, remote_all, report)?
        {
            return Ok(BothSidesChangedOutcome::Deferred(reason));
        }
        let sidecar_rel = sidecar_rel_path(path).expect("merge target is a note");
        let sidecar_full = self.full(&sidecar_rel);
        let local_bytes = std::fs::read(self.full(path))?;
        let local_hash = content_revision(&local_bytes);
        // Bound to the listing like every lineage read (see `listed_remote_read`): the known-
        // ancestor check below and the conditional puts both describe the listed revision.
        let remote_bytes = match self.get_as_listed(path, remote_all) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return Err(not_listed_for_both_sides_change(path)),
            Err(reason) => return Ok(BothSidesChangedOutcome::Deferred(reason)),
        };
        let (Some(mut note), Some(remote_note)) = (
            parse_note_bytes(&local_bytes),
            parse_note_bytes(&remote_bytes),
        ) else {
            return self.resolve_conflict_between(path, local_bytes, remote_bytes, state);
        };
        if note.is_pin_locked() || remote_note.is_pin_locked() {
            // Whole-file: ciphertext and its nonce-bearing frontmatter must stay paired, and a
            // locked side must beat a plaintext one (see `resolve_lock_state_conflict`).
            return self.resolve_conflict_between(path, local_bytes, remote_bytes, state);
        }

        let backend = self.doc_backend_for(&note);
        let local = self.load_local_sidecar(&sidecar_full, backend)?;
        let local_sidecar_is_unreadable = matches!(local, LocalSidecar::Unreadable);
        let remote_sidecar =
            match self.trusted_remote_sidecar(&sidecar_rel, remote_all, backend, &remote_note.body)
            {
                Ok(remote_sidecar) => remote_sidecar,
                Err(reason) => return Ok(BothSidesChangedOutcome::Deferred(reason)),
            };
        let mut copies = ConflictCopiesByOrigin::default();
        let doc = match remote_sidecar {
            Some(snapshot) if !Self::local_sidecar_shares_history(&local, &snapshot)? => {
                // Missing, unreadable or unrelated local history: merging would splice two copies
                // of the text together (see `sidecar_lineage`).
                let remote = TrustedRemoteSidecar {
                    remote_body: remote_note.body.clone(),
                    snapshot,
                };
                let remote_is_known_ancestor =
                    Self::remote_is_known_ancestor(path, state, remote_all);
                match self.resolve_sidecar_lineage(
                    &note.body,
                    &remote,
                    remote_is_known_ancestor,
                    backend,
                )? {
                    SidecarLineage::AdoptedRemote(doc)
                    | SidecarLineage::LocalBodyRebasedOntoRemote(doc) => doc,
                    SidecarLineage::UnknownAncestor { adopted_remote } => {
                        copies.of_local_variants.push(conflict_copy_of_note(
                            path,
                            &self.conflict_marker,
                            &note,
                        )?);
                        adopted_remote
                    }
                }
            }
            remote_sidecar => self.merge_through_local_sidecar(
                path,
                local,
                &note,
                &remote_note,
                remote_sidecar,
                backend,
                &mut copies,
                report,
            )?,
        };

        note.body = doc.text();
        let sidecar_snapshot = doc.snapshot()?;
        let serialized = frontmatter::serialize_note(&note)?;
        if !self.keep_local_variant_copies_on_disk(&copies.of_local_variants)? {
            return Ok(BothSidesChangedOutcome::Deferred(
                DeferralReason::LocalEditDuringPass,
            ));
        }
        let Some(marks) = self.put_merge_result_as_listed(
            path,
            &sidecar_rel,
            &copies.of_remote_variants,
            &sidecar_snapshot,
            serialized.as_bytes(),
        )?
        else {
            return Ok(BothSidesChangedOutcome::Deferred(
                DeferralReason::RemoteChangedSinceListing,
            ));
        };
        // Resolved like `current_local_hash`, so the file guarded is the file written.
        let live_path = self.full_contained(path)?;
        let outcome = self.apply_local_if_unchanged(path, Some(&local_hash), &mut || {
            self.write_conflict_copies_locally(&copies.of_remote_variants)?;
            if local_sidecar_is_unreadable {
                self.keep_unreadable_sidecar_for_recovery(&sidecar_rel, &sidecar_full, &note)?;
            }
            write_atomic(&sidecar_full, &sidecar_snapshot)?;
            write_atomic(&live_path, serialized.as_bytes())
        })?;
        if outcome == LocalApplyOutcome::ChangedDuringPass {
            return Ok(BothSidesChangedOutcome::Deferred(
                DeferralReason::LocalEditDuringPass,
            ));
        }
        record_all(marks, state);
        self.publish_local_variant_copies(&copies.of_local_variants, state)?;
        Ok(if copies.is_empty() {
            BothSidesChangedOutcome::Merged
        } else {
            BothSidesChangedOutcome::Conflicted
        })
    }

    /// The ordinary merge: the local sidecar (rebuilt from the body if unreadable) with the local
    /// body folded in, then the trusted remote sidecar merged in. With none, the remote body is
    /// adopted and a differing local body kept as a copy.
    #[allow(clippy::too_many_arguments)]
    fn merge_through_local_sidecar(
        &self,
        path: &str,
        local: LocalSidecar,
        note: &Note,
        remote_note: &Note,
        remote_sidecar: Option<Vec<u8>>,
        backend: &dyn CrdtBackend,
        copies: &mut ConflictCopiesByOrigin,
        report: &mut SyncReport,
    ) -> CoreResult<Box<dyn NoteCrdt>> {
        let mut doc = match local {
            LocalSidecar::Loaded { document, .. } => document,
            LocalSidecar::Unreadable => {
                // Corrupt local sidecar: markdown is the source of truth, rebuild from it.
                push_once(&mut report.rebuilt_sidecars, path);
                backend.new_document(&self.actor, &note.body)
            }
            LocalSidecar::Missing => backend.new_document(&self.actor, &note.body),
        };
        // The reconcile before this skips its write if a save lands right after it; fold the body
        // read here so the merge always starts from `local_bytes`, the bytes the gate guards.
        if doc.text() != note.body {
            doc.set_text(&note.body);
        }
        match remote_sidecar {
            Some(remote_sidecar) => {
                if let Some(discarded) =
                    doc.merge_reporting_discarded_concurrent_edit(&remote_sidecar)?
                {
                    let (mut losing_note, origin) = match discarded.side {
                        MergeDiscardedSide::Local => (note.clone(), &mut copies.of_local_variants),
                        MergeDiscardedSide::Incoming => {
                            (remote_note.clone(), &mut copies.of_remote_variants)
                        }
                    };
                    losing_note.body = discarded.text;
                    origin.push(conflict_copy_of_note(
                        path,
                        &self.conflict_marker,
                        &losing_note,
                    )?);
                }
            }
            // No sidecar that provably describes the remote body (none published — the
            // human-readable engine never publishes them — or corrupt, or torn from its note):
            // there is no history to merge through, so the remote body is adopted and a differing
            // local body is kept as a copy rather than replaced.
            None if note.body != remote_note.body => {
                copies.of_local_variants.push(conflict_copy_of_note(
                    path,
                    &self.conflict_marker,
                    note,
                )?);
                doc.set_text(&remote_note.body);
            }
            None => {}
        }
        Ok(doc)
    }

    /// The remote half of a merge, in the order rules 2 and 5 need: copies of remote variants,
    /// then the sidecar (so the remote sidecar never lags its note, and a reader that catches the
    /// gap fails `trusted_remote_sidecar`'s check instead of merging), then the note. `None`: a put
    /// was refused; whatever went up before it is a harmless extra (a copy, or a sidecar no reader
    /// trusts until its note matches).
    fn put_merge_result_as_listed(
        &self,
        path: &str,
        sidecar_rel: &str,
        copies_of_remote_variants: &[ConflictCopy],
        sidecar_snapshot: &[u8],
        serialized_note: &[u8],
    ) -> CoreResult<Option<Vec<PendingSyncMark>>> {
        let Some(mut marks) = self.publish_conflict_copies(copies_of_remote_variants)? else {
            return Ok(None);
        };
        if self.sync_crdt_sidecars {
            let Some(sidecar_mark) = self.put_bytes_as_listed(sidecar_rel, sidecar_snapshot)?
            else {
                return Ok(None);
            };
            marks.push(sidecar_mark);
        }
        let Some(note_mark) = self.put_bytes_as_listed(path, serialized_note)? else {
            return Ok(None);
        };
        marks.push(note_mark);
        Ok(Some(marks))
    }

    /// Put copies of local variants on disk before anything else of the resolution happens, and
    /// outside the live file's hash check: if the check then defers (an editor save, or an outside
    /// writer replacing the file), the losing local bytes must still exist somewhere. They go to
    /// fresh conflict-copy paths, so they cannot clobber the user's file; a path already holding
    /// other bytes is never overwritten (`false`: the caller defers before touching anything).
    /// A copy left behind by a deferral is pushed by the next pass as a new file.
    pub(super) fn keep_local_variant_copies_on_disk(
        &self,
        copies: &[ConflictCopy],
    ) -> CoreResult<bool> {
        let mut kept = true;
        self.apply_local_under_gate(&mut || {
            for copy in copies {
                let full = self.full_contained(&copy.relative_path)?;
                match std::fs::read(&full) {
                    Ok(existing) if existing == copy.bytes => {}
                    Ok(_) => {
                        kept = false;
                        return Ok(());
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        write_atomic(&full, &copy.bytes)?
                    }
                    Err(e) => return Err(e.into()),
                }
            }
            Ok(())
        })?;
        Ok(kept)
    }

    /// Write conflict copies locally: inside the gated apply, before the live file is overwritten.
    pub(super) fn write_conflict_copies_locally(&self, copies: &[ConflictCopy]) -> CoreResult<()> {
        for copy in copies {
            self.write_local(&copy.relative_path, &copy.bytes)?;
        }
        Ok(())
    }
}
