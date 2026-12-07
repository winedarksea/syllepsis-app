//! Files changed on both sides that cannot be merged: a deterministic winner stays live, the loser
//! is kept as a conflict copy, and a PIN-locked side always beats a plaintext one. Follows the
//! rules in [`note_merge`](super::note_merge): losers durable first, remote before local, nothing
//! marked synced until both sides landed.

use std::collections::BTreeMap;

use chrono::Utc;

use super::conflict_copy::{conflict_copy_of_bytes, conflict_path};
use super::deferral::DeferralReason;
use super::file_primitives::SidecarPut;
use super::local_apply_gate::LocalApplyOutcome;
use super::note_merge::{
    not_listed_for_both_sides_change, parse_note_bytes, BothSidesChangedOutcome,
};
use super::remote_writes::record_all;
use super::SyncEngine;
use crate::error::CoreResult;
use crate::storage::atomic::write_atomic;
use crate::storage::layout;
use crate::sync::local_folder::content_revision;
use crate::sync::state::SyncState;
use crate::sync::trash::move_to_sync_trash;

/// Name prefix of the device-local staging file a remote plaintext variant is written to on its
/// way into the sync trash (which only moves files that already exist).
const PLAINTEXT_TRASH_STAGING_PREFIX: &str = "sync-trash-staging-";

const REMOTE_CHANGED: BothSidesChangedOutcome =
    BothSidesChangedOutcome::Deferred(DeferralReason::RemoteChangedSinceListing);
const LOCAL_EDITED: BothSidesChangedOutcome =
    BothSidesChangedOutcome::Deferred(DeferralReason::LocalEditDuringPass);

impl SyncEngine {
    /// Both sides changed a non-mergeable file: pick a deterministic winner (greater content hash),
    /// keep it live everywhere, and preserve the loser as a `.conflict-{hash}` copy. Because the
    /// winner is a pure function of the two contents, both devices converge on the same pair.
    pub(super) fn resolve_conflict(
        &self,
        path: &str,
        remote_all: &BTreeMap<String, String>,
        state: &mut SyncState,
    ) -> CoreResult<BothSidesChangedOutcome> {
        let local_bytes = std::fs::read(self.full(path))?;
        // Bound to the listing: the winner and the conflict copy are chosen from these bytes, and
        // an unlisted newer revision would be judged against a listing that never saw it.
        let remote_bytes = match self.get_as_listed(path, remote_all) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return Err(not_listed_for_both_sides_change(path)),
            Err(reason) => return Ok(BothSidesChangedOutcome::Deferred(reason)),
        };
        self.resolve_conflict_between(path, local_bytes, remote_bytes, state)
    }

    pub(super) fn resolve_conflict_between(
        &self,
        path: &str,
        local_bytes: Vec<u8>,
        remote_bytes: Vec<u8>,
        state: &mut SyncState,
    ) -> CoreResult<BothSidesChangedOutcome> {
        if path.ends_with(".md") {
            if let (Some(local), Some(remote)) = (
                parse_note_bytes(&local_bytes),
                parse_note_bytes(&remote_bytes),
            ) {
                if local.is_pin_locked() != remote.is_pin_locked() {
                    return self.resolve_lock_state_conflict(
                        path,
                        local_bytes,
                        remote_bytes,
                        local.is_pin_locked(),
                        state,
                    );
                }
            }
        }
        let local_hash = content_revision(&local_bytes);
        let local_wins = local_hash >= content_revision(&remote_bytes);
        let (winner, loser) = if local_wins {
            (local_bytes, remote_bytes)
        } else {
            (remote_bytes, local_bytes)
        };
        let copies = [conflict_copy_of_bytes(path, &self.conflict_marker, &loser)?];
        // A remote loser goes up before the winner's put replaces it; a local loser goes to disk
        // first, outside the hash check (note_merge rule 2).
        let mut marks = Vec::new();
        if local_wins {
            let Some(copy_marks) = self.publish_conflict_copies(&copies)? else {
                return Ok(REMOTE_CHANGED);
            };
            marks = copy_marks;
        } else if !self.keep_local_variant_copies_on_disk(&copies)? {
            return Ok(LOCAL_EDITED);
        }
        let Some(winner_mark) = self.put_bytes_as_listed(path, &winner)? else {
            return Ok(REMOTE_CHANGED);
        };
        marks.push(winner_mark);
        let live_path = self.full_contained(path)?;
        let outcome = self.apply_local_if_unchanged(path, Some(&local_hash), &mut || {
            if local_wins {
                self.write_conflict_copies_locally(&copies)?;
            }
            write_atomic(&live_path, &winner)
        })?;
        if outcome == LocalApplyOutcome::ChangedDuringPass {
            return Ok(LOCAL_EDITED);
        }
        record_all(marks, state);
        if !local_wins {
            self.publish_local_variant_copies(&copies, state)?;
        }
        Ok(BothSidesChangedOutcome::Conflicted)
    }

    /// One side is PIN-locked, the other plaintext. The locked side always wins, whatever the
    /// content hashes say, and the plaintext loser is kept only in this device's sync trash.
    ///
    /// Why the sync trash: it is the existing device-local, recoverable home for bytes sync
    /// displaced (under `_derived/`: never planned by sync, git-ignored, skipped by the note scan),
    /// so the plaintext can never ride a later pass to the remote and never shows up as a second
    /// live note. A synced `.conflict-*` copy would publish exactly what the lock was meant to hide.
    /// The trade-off is that trash entries expire after the book's `deletion_delay_days`.
    fn resolve_lock_state_conflict(
        &self,
        path: &str,
        local_bytes: Vec<u8>,
        remote_bytes: Vec<u8>,
        local_is_locked: bool,
        state: &mut SyncState,
    ) -> CoreResult<BothSidesChangedOutcome> {
        let local_hash = content_revision(&local_bytes);
        if local_is_locked {
            // The remote plaintext lives only on the remote, which the put below overwrites: trash
            // it first. Outside the hash check (the live note is not touched), so a deferral
            // below can leave a redundant trash entry, never a lost variant.
            self.apply_local_under_gate(&mut || {
                self.keep_remote_plaintext_in_sync_trash(path, &remote_bytes)
            })?;
            // The local sidecar is the LWW register over the ciphertext; pushing it also replaces
            // any plaintext-derived sidecar the remote holds.
            let mut marks = Vec::new();
            match self.put_local_sidecar_of(path)? {
                SidecarPut::NotSynced => {}
                SidecarPut::Written(mark) => marks.push(mark),
                SidecarPut::RemoteChangedSinceListing => return Ok(REMOTE_CHANGED),
            }
            let Some(note_mark) = self.put_bytes_as_listed(path, &local_bytes)? else {
                return Ok(REMOTE_CHANGED);
            };
            marks.push(note_mark);
            // Nothing to write locally; the check only confirms the pushed bytes are still live.
            if self.apply_local_if_unchanged(path, Some(&local_hash), &mut || Ok(()))?
                == LocalApplyOutcome::ChangedDuringPass
            {
                return Ok(LOCAL_EDITED);
            }
            record_all(marks, state);
            return Ok(BothSidesChangedOutcome::Conflicted);
        }
        // Confirms the remote still holds the locked variant before the local plaintext is
        // trashed in its favour.
        let Some(note_mark) = self.put_bytes_as_listed(path, &remote_bytes)? else {
            return Ok(REMOTE_CHANGED);
        };
        let live_note = self.full_contained(path)?;
        let outcome = self.apply_local_if_unchanged(path, Some(&local_hash), &mut || {
            // A rename, so the plaintext is never copied anywhere sync could pick it up.
            move_to_sync_trash(&self.book_root, &live_note, path, Utc::now())?;
            // The sidecar is derived from the trashed plaintext; the next pass rebuilds it (as an
            // LWW register) from the locked body.
            self.unlink_local_sidecar(path)?;
            self.write_local(path, &remote_bytes)
        })?;
        if outcome == LocalApplyOutcome::ChangedDuringPass {
            return Ok(LOCAL_EDITED);
        }
        self.forget_sidecar(path, state, false)?;
        record_all(vec![note_mark], state);
        Ok(BothSidesChangedOutcome::Conflicted)
    }

    /// Put a remote plaintext variant of `path` into the sync trash, labelled like a conflict copy
    /// so it reads as "the other side of a conflict", not as a remote deletion.
    fn keep_remote_plaintext_in_sync_trash(&self, path: &str, bytes: &[u8]) -> CoreResult<()> {
        let hash = content_revision(bytes);
        let staging = layout::derived_dir(&self.book_root)
            .join(format!("{PLAINTEXT_TRASH_STAGING_PREFIX}{hash}"));
        write_atomic(&staging, bytes)?;
        let label = conflict_path(path, &self.conflict_marker, &hash);
        move_to_sync_trash(&self.book_root, &staging, &label, Utc::now())?;
        Ok(())
    }
}
