//! File and sidecar primitives every plan action builds on: push/pull of a file and its CRDT
//! sidecar, local writes, the local fingerprint walk, and book-root path containment.

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::local_apply_gate::LocalApplyOutcome;
use super::SyncEngine;
use crate::error::{CoreError, CoreResult};
use crate::markdown::frontmatter;
use crate::storage::atomic::write_atomic;
use crate::sync::local_folder::content_revision;
use crate::sync::paths::contained_join;
use crate::sync::state::SyncState;
use crate::sync::walk::walk_files_without_cycles;
use crate::sync::{
    is_containable_segment, is_embedding_sidecar, is_local_only, is_note_md, is_sidecar,
    sidecar_rel_path,
};

impl SyncEngine {
    pub(super) fn push_file(&self, rel: &str, state: &mut SyncState) -> CoreResult<()> {
        let bytes = std::fs::read(self.full_contained(rel)?)?;
        let rev = self.provider.put(rel, &bytes)?;
        state.mark_synced(rel, content_revision(&bytes), rev);
        Ok(())
    }

    pub(super) fn push_sidecar_of(&self, note_path: &str, state: &mut SyncState) -> CoreResult<()> {
        if !self.sync_crdt_sidecars {
            return Ok(());
        }
        if let Some(sidecar) = sidecar_rel_path(note_path) {
            if self.full_contained(&sidecar)?.exists() {
                self.push_file(&sidecar, state)?;
            }
        }
        Ok(())
    }

    pub(super) fn pull_sidecar_of(
        &self,
        note_path: &str,
        remote_all: &BTreeMap<String, String>,
        state: &mut SyncState,
    ) -> CoreResult<()> {
        if !self.sync_crdt_sidecars {
            return Ok(());
        }
        let Some(sidecar) = sidecar_rel_path(note_path) else {
            return Ok(());
        };
        let Some(rev) = remote_all.get(&sidecar) else {
            return Ok(());
        };
        let bytes = self.provider.get(&sidecar)?;
        // Only a sidecar describing the note just pulled is kept. One caught mid-upload (sidecar
        // already new, note still old) would make the next reconcile record the old body as a
        // fresh local edit and revert the remote change; the local sidecar stays instead and the
        // matching pair arrives with the next pull of the note. Checked under the gate, so an
        // editor save (which rewrites note and sidecar together) cannot slip in between.
        let mut kept = false;
        self.apply_local_under_gate(&mut || {
            kept = self.sidecar_describes_local_note(note_path, &bytes)?;
            if kept {
                self.write_local(&sidecar, &bytes)?;
            }
            Ok(())
        })?;
        if kept {
            state.mark_synced(&sidecar, content_revision(&bytes), rev);
        }
        Ok(())
    }

    /// True if `sidecar_bytes` load under the note's backend and hold exactly its on-disk body.
    pub(super) fn sidecar_describes_local_note(
        &self,
        note_path: &str,
        sidecar_bytes: &[u8],
    ) -> CoreResult<bool> {
        let markdown = std::fs::read_to_string(self.full_contained(note_path)?)?;
        let Ok(note) = frontmatter::parse_note(&markdown) else {
            return Ok(false);
        };
        Ok(self
            .doc_backend_for(&note)
            .load_document(&self.actor, sidecar_bytes)
            .is_ok_and(|doc| doc.text() == note.body))
    }

    /// Unlink the local sidecar of a note that is absent locally, under the gate and only while the
    /// note is still absent: a sidecar is never removed beside a live note. Non-notes have no
    /// sidecar, but the absence check still tells the caller whether the file reappeared.
    pub(super) fn unlink_local_sidecar_if_note_absent(
        &self,
        note_path: &str,
    ) -> CoreResult<LocalApplyOutcome> {
        self.apply_local_if_unchanged(note_path, None, &mut || {
            self.unlink_local_sidecar(note_path)
        })
    }

    /// Unlink a note's local sidecar. Call only inside a gated apply. The sidecar is derived from
    /// the note's markdown, so it is unlinked, not trashed.
    pub(super) fn unlink_local_sidecar(&self, note_path: &str) -> CoreResult<()> {
        if !is_note_md(note_path) {
            return Ok(());
        }
        if let Some(sidecar) = sidecar_rel_path(note_path) {
            let _ = std::fs::remove_file(self.full_contained(&sidecar)?);
        }
        Ok(())
    }

    /// Forget a note's sidecar state and (when `from_remote`) delete it remotely; local files are
    /// left alone (see [`Self::unlink_local_sidecar`]).
    pub(super) fn forget_sidecar(
        &self,
        note_path: &str,
        state: &mut SyncState,
        from_remote: bool,
    ) -> CoreResult<()> {
        if !is_note_md(note_path) {
            return Ok(());
        }
        if let Some(sidecar) = sidecar_rel_path(note_path) {
            if from_remote {
                self.provider.delete(&sidecar)?;
            }
            state.forget(&sidecar);
        }
        Ok(())
    }

    pub(super) fn write_local(&self, rel: &str, bytes: &[u8]) -> CoreResult<()> {
        write_atomic(&self.full_contained(rel)?, bytes)
    }

    /// All syncable local files: every file under the book except device-local bookkeeping
    /// (`_sync/`), ephemeral caches (`_derived/`), and the CRDT sidecars (`_crdt/`, handled with
    /// their notes), each mapped to its content hash.
    ///
    /// **Invariant**: this must include *every* on-disk file that isn't excluded above,
    /// parseable or not — hashed as raw bytes, never opened/parsed. `plan()` treats a path's
    /// absence here as "deleted locally", so an unparseable note dropping out of this map would
    /// make sync delete it on the remote. A corrupt note must still show up as present, just
    /// unmergeable ([`merge_note`](Self::merge_note) and [`reconcile_sidecars`](Self::reconcile_sidecars)
    /// handle that by falling back to conflict resolution or skipping, never by omission).
    pub(super) fn local_fingerprints(&self) -> CoreResult<BTreeMap<String, String>> {
        let mut map = BTreeMap::new();
        for rel in self.walk_files()? {
            if is_local_only(&rel) || is_sidecar(&rel) {
                continue;
            }
            if !self.sync_embedding_sidecars && is_embedding_sidecar(&rel) {
                continue;
            }
            map.insert(
                rel.clone(),
                content_revision(&std::fs::read(self.full_contained(&rel)?)?),
            );
        }
        Ok(map)
    }

    /// Every file under the book root as a book-relative POSIX path, skipping device-local dirs
    /// (`_sync/`, `_derived/` — the latter holds the sync trash). Cycle-safe, and a missing book
    /// root is an error: an empty listing would read as "every note was deleted locally".
    pub(super) fn walk_files(&self) -> CoreResult<Vec<String>> {
        Ok(walk_files_without_cycles(&self.book_root, is_local_only)?
            .into_iter()
            .map(|file| file.relative_posix_path)
            .collect())
    }

    /// Strictly resolve a book-relative POSIX path under the book root, refusing (with an error)
    /// any path that is not contained — the variant every pull, delete and write goes through.
    pub(super) fn full_contained(&self, rel: &str) -> CoreResult<PathBuf> {
        contained_join(&self.book_root, rel).ok_or_else(|| {
            CoreError::Sync(format!(
                "refusing path {rel:?}: not contained in the book root"
            ))
        })
    }

    /// Resolve a book-relative POSIX path against the book root, **containing** it there.
    ///
    /// Only the merge/conflict paths still use this lenient form; remote paths reaching them were
    /// already validated by `sync()` (non-contained entries are refused before planning), so the
    /// segment dropping below is a second line of defence, not the primary check.
    ///
    /// `rel` is often remote-supplied (the remote index names the paths to pull), so a hostile
    /// index could otherwise write anywhere on disk via `../`. Traversal segments are dropped
    /// rather than erroring: sync must keep making progress on the rest of a pull, and a dropped
    /// segment can only ever land the file *inside* the book root.
    pub(super) fn full(&self, rel: &str) -> PathBuf {
        let mut path = self.book_root.clone();
        for segment in rel.split('/').filter(|s| is_containable_segment(s)) {
            path.push(segment);
        }
        path
    }
}
