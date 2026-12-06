//! Files changed on both sides since the last sync: note merges and conflict resolution.
//!
//! Rules every path here follows, in priority order:
//! 1. No edit is dropped silently. A body the merge cannot keep live (a concurrent LWW loser, or a
//!    local body replaced by a remote one with no trustworthy sidecar to merge through) is kept as
//!    a `.conflict-*` copy with a fresh note id (see [`conflict_copy`](super::conflict_copy)).
//! 2. The losing variant is on disk (copy or sync trash) *before* anything overwrites the local
//!    file, so a failure part-way never leaves a local edit only in memory.
//! 3. Plaintext of a note that is PIN-locked on the other side never goes to the remote, not even
//!    as a conflict copy: it is kept only in this device's sync trash.

use std::collections::BTreeMap;

use chrono::Utc;

use super::conflict_copy::{
    conflict_copy_of_bytes, conflict_copy_of_note, conflict_path, ConflictCopy,
};
use super::{SyncEngine, SyncReport};
use crate::crdt::{CrdtBackend, MergeDiscardedSide};
use crate::error::CoreResult;
use crate::markdown::frontmatter;
use crate::model::Note;
use crate::storage::atomic::write_atomic;
use crate::storage::layout;
use crate::sync::local_folder::content_revision;
use crate::sync::sidecar_rel_path;
use crate::sync::state::SyncState;
use crate::sync::trash::move_to_sync_trash;

/// Name prefix of the device-local staging file a remote plaintext variant is written to on its
/// way into the sync trash (which only moves files that already exist).
const PLAINTEXT_TRASH_STAGING_PREFIX: &str = "sync-trash-staging-";

/// Parse `bytes` as a note, or `None` if they are not UTF-8 or not a parseable note.
pub(super) fn parse_note_bytes(bytes: &[u8]) -> Option<Note> {
    std::str::from_utf8(bytes)
        .ok()
        .and_then(|text| frontmatter::parse_note(text).ok())
}

impl SyncEngine {
    /// Both sides changed a note: merge the two CRDT sidecars, render the merged body back into the
    /// markdown, and push both. Markdown frontmatter takes the local copy (a known POC limitation —
    /// concurrent *metadata* edits last-writer-win).
    ///
    /// Returns `true` for a clean merge and `false` when the path should be reported as conflicted:
    /// a body was preserved as a conflict copy, or there was no reliable body to merge against (the
    /// local note failed to parse, the remote is not valid UTF-8 or fails to parse, or either side
    /// is PIN-locked) and the file went through [`resolve_conflict`](Self::resolve_conflict). A
    /// corrupt *local* sidecar is not such a case: markdown is the source of truth, so it is rebuilt
    /// from the local body (recorded in `report.rebuilt_sidecars`) and the merge proceeds.
    pub(super) fn merge_note(
        &self,
        path: &str,
        remote_all: &BTreeMap<String, String>,
        state: &mut SyncState,
        report: &mut SyncReport,
    ) -> CoreResult<bool> {
        // Step 2 reconciled the sidecar from the body on disk then; an editor save since would be
        // missing from it, and the merge below renders `doc.text()` over the note file, so fold
        // the current body in first or that save is overwritten and kept nowhere.
        self.reconcile_note_sidecar(path, state, remote_all, report)?;
        let sidecar_rel = sidecar_rel_path(path).expect("merge target is a note");
        let sidecar_full = self.full(&sidecar_rel);
        let local_bytes = std::fs::read(self.full(path))?;
        let remote_bytes = self.provider.get(path)?;
        let (Some(mut note), Some(remote_note)) = (
            parse_note_bytes(&local_bytes),
            parse_note_bytes(&remote_bytes),
        ) else {
            self.resolve_conflict_between(path, local_bytes, remote_bytes, state)?;
            return Ok(false);
        };
        if note.is_pin_locked() || remote_note.is_pin_locked() {
            // Whole-file: ciphertext and its nonce-bearing frontmatter must stay paired, and a
            // locked side must beat a plaintext one (see `resolve_lock_state_conflict`).
            self.resolve_conflict_between(path, local_bytes, remote_bytes, state)?;
            return Ok(false);
        }

        let backend = self.doc_backend_for(&note);
        let mut doc = if sidecar_full.exists() {
            match backend.load_document(&self.actor, &std::fs::read(&sidecar_full)?) {
                Ok(doc) => doc,
                Err(_) => {
                    // Corrupt local sidecar: markdown is the source of truth, rebuild from it.
                    report.rebuilt_sidecars.push(path.to_string());
                    backend.new_document(&self.actor, &note.body)
                }
            }
        } else {
            backend.new_document(&self.actor, &note.body)
        };

        let mut preserved_a_conflict_copy = false;
        match self.trusted_remote_sidecar(&sidecar_rel, remote_all, backend, &remote_note.body)? {
            Some(remote_sidecar) => {
                if let Some(discarded) =
                    doc.merge_reporting_discarded_concurrent_edit(&remote_sidecar)?
                {
                    let mut losing_note = match discarded.side {
                        MergeDiscardedSide::Local => note.clone(),
                        MergeDiscardedSide::Incoming => remote_note.clone(),
                    };
                    losing_note.body = discarded.text;
                    self.write_and_push_conflict_copy(
                        &conflict_copy_of_note(path, &self.conflict_marker, &losing_note)?,
                        state,
                    )?;
                    preserved_a_conflict_copy = true;
                }
            }
            // No sidecar that provably describes the remote body (none published — the
            // human-readable engine never publishes them — or corrupt, or torn from its note):
            // there is no history to merge through, so the remote body is adopted and a differing
            // local body is kept as a copy rather than replaced.
            None if note.body != remote_note.body => {
                self.write_and_push_conflict_copy(
                    &conflict_copy_of_note(path, &self.conflict_marker, &note)?,
                    state,
                )?;
                doc.set_text(&remote_note.body);
                preserved_a_conflict_copy = true;
            }
            None => {}
        }

        note.body = doc.text();
        self.write_sidecar(&sidecar_full, doc.as_ref())?;
        let serialized = frontmatter::serialize_note(&note)?;
        write_atomic(&self.full(path), serialized.as_bytes())?;

        // Sidecar first: the remote sidecar then never lags its note, and a reader that catches the
        // gap (new sidecar, old note) fails `trusted_remote_sidecar`'s check instead of merging.
        self.push_sidecar_of(path, state)?;
        let note_rev = self.provider.put(path, serialized.as_bytes())?;
        state.mark_synced(path, content_revision(serialized.as_bytes()), note_rev);
        Ok(!preserved_a_conflict_copy)
    }

    /// The remote sidecar's bytes, only if it loads under `backend` and its text equals the remote
    /// note body. A sidecar out of step with its note (an upload caught between the two puts, or a
    /// stale copy) would merge edits the remote note does not show, or miss ones it does.
    pub(super) fn trusted_remote_sidecar(
        &self,
        sidecar_rel: &str,
        remote_all: &BTreeMap<String, String>,
        backend: &dyn CrdtBackend,
        remote_body: &str,
    ) -> CoreResult<Option<Vec<u8>>> {
        if !remote_all.contains_key(sidecar_rel) {
            return Ok(None);
        }
        let bytes = self.provider.get(sidecar_rel)?;
        Ok(match backend.load_document(&self.actor, &bytes) {
            Ok(remote_doc) if remote_doc.text() == remote_body => Some(bytes),
            _ => None,
        })
    }

    /// Both sides changed a non-mergeable file: pick a deterministic winner (greater content hash),
    /// keep it live everywhere, and preserve the loser as a `.conflict-{hash}` copy. Because the
    /// winner is a pure function of the two contents, both devices converge on the same pair.
    pub(super) fn resolve_conflict(&self, path: &str, state: &mut SyncState) -> CoreResult<()> {
        let local_bytes = std::fs::read(self.full(path))?;
        let remote_bytes = self.provider.get(path)?;
        self.resolve_conflict_between(path, local_bytes, remote_bytes, state)
    }

    fn resolve_conflict_between(
        &self,
        path: &str,
        local_bytes: Vec<u8>,
        remote_bytes: Vec<u8>,
        state: &mut SyncState,
    ) -> CoreResult<()> {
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
        let (winner, loser) = if content_revision(&local_bytes) >= content_revision(&remote_bytes) {
            (local_bytes, remote_bytes)
        } else {
            (remote_bytes, local_bytes)
        };
        self.write_and_push_conflict_copy(
            &conflict_copy_of_bytes(path, &self.conflict_marker, &loser)?,
            state,
        )?;
        write_atomic(&self.full(path), &winner)?;
        let win_rev = self.provider.put(path, &winner)?;
        state.mark_synced(path, content_revision(&winner), win_rev);
        Ok(())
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
    ) -> CoreResult<()> {
        if local_is_locked {
            self.keep_remote_plaintext_in_sync_trash(path, &remote_bytes)?;
            // The local sidecar is the LWW register over the ciphertext; pushing it also replaces
            // any plaintext-derived sidecar the remote holds.
            self.push_sidecar_of(path, state)?;
            let rev = self.provider.put(path, &local_bytes)?;
            state.mark_synced(path, content_revision(&local_bytes), rev);
        } else {
            // A rename, so the plaintext is never copied anywhere sync could pick it up.
            move_to_sync_trash(
                &self.book_root,
                &self.full_contained(path)?,
                path,
                Utc::now(),
            )?;
            // The sidecar is derived from the trashed plaintext; the next pass rebuilds it (as an
            // LWW register) from the locked body.
            self.drop_sidecar(path, state, false)?;
            self.write_local(path, &remote_bytes)?;
            let rev = self.provider.put(path, &remote_bytes)?;
            state.mark_synced(path, content_revision(&remote_bytes), rev);
        }
        Ok(())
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

    /// Write a conflict copy locally, then publish it. Always called before the live file is
    /// overwritten.
    fn write_and_push_conflict_copy(
        &self,
        copy: &ConflictCopy,
        state: &mut SyncState,
    ) -> CoreResult<()> {
        self.write_local(&copy.relative_path, &copy.bytes)?;
        let rev = self.provider.put(&copy.relative_path, &copy.bytes)?;
        state.mark_synced(&copy.relative_path, content_revision(&copy.bytes), rev);
        Ok(())
    }
}
