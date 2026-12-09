//! File and sidecar primitives every plan action builds on: push/pull of a file and its CRDT
//! sidecar, local writes, the local fingerprint walk, and book-root path containment.

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::local_apply_gate::LocalApplyOutcome;
use super::remote_writes::{PendingSyncMark, RemoteWriteOutcome};
use super::SyncEngine;
use crate::error::{CoreError, CoreResult};
use crate::markdown::frontmatter;
use crate::storage::atomic::write_atomic;
use crate::sync::local_folder::content_revision;
use crate::sync::paths::contained_join;
use crate::sync::state::SyncState;
use crate::sync::walk::{walk_book_files_contained, SkippedSyncPath};
use crate::sync::{
    is_containable_segment, is_embedding_sidecar, is_local_only, is_note_md, is_sidecar,
    sidecar_rel_path,
};

/// The local side of a pass: each syncable file's content hash, and the book symlinks not
/// followed (leaving the book root, or unresolvable).
pub(super) struct LocalFingerprints {
    pub fingerprints: BTreeMap<String, String>,
    pub skipped_paths: Vec<SkippedSyncPath>,
}

/// True if `path` is a skipped path or lies beneath one.
pub(super) fn is_under_skipped_path(path: &str, skipped_paths: &[SkippedSyncPath]) -> bool {
    skipped_paths.iter().any(|skipped| {
        path == skipped.path
            || path
                .strip_prefix(skipped.path.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

/// What happened to a note's sidecar when the note was put.
pub(super) enum SidecarPut {
    /// Human-readable engine, or no local sidecar: nothing to put.
    NotSynced,
    Written(PendingSyncMark),
    RemoteChangedSinceListing,
}

impl SyncEngine {
    /// Push the local file at `rel` if the remote still holds what the listing saw, and mark it
    /// synced. Refused: nothing is marked; the caller defers.
    pub(super) fn push_file(
        &self,
        rel: &str,
        state: &mut SyncState,
    ) -> CoreResult<RemoteWriteOutcome> {
        match self.put_local_file_as_listed(rel)? {
            Some(mark) => {
                mark.record(state);
                Ok(RemoteWriteOutcome::Written)
            }
            None => Ok(RemoteWriteOutcome::RemoteChangedSinceListing),
        }
    }

    /// Put the note's local sidecar (CRDT-sidecar engine only, if it exists), returning its mark
    /// unrecorded so a caller can record it once the note's resolution has landed.
    pub(super) fn put_local_sidecar_of(&self, note_path: &str) -> CoreResult<SidecarPut> {
        if !self.sync_crdt_sidecars {
            return Ok(SidecarPut::NotSynced);
        }
        let Some(sidecar) = sidecar_rel_path(note_path) else {
            return Ok(SidecarPut::NotSynced);
        };
        if !self.full_contained(&sidecar)?.exists() {
            return Ok(SidecarPut::NotSynced);
        }
        Ok(match self.put_local_file_as_listed(&sidecar)? {
            Some(mark) => SidecarPut::Written(mark),
            None => SidecarPut::RemoteChangedSinceListing,
        })
    }

    pub(super) fn push_sidecar_of(
        &self,
        note_path: &str,
        state: &mut SyncState,
    ) -> CoreResult<RemoteWriteOutcome> {
        Ok(match self.put_local_sidecar_of(note_path)? {
            SidecarPut::NotSynced => RemoteWriteOutcome::Written,
            SidecarPut::Written(mark) => {
                mark.record(state);
                RemoteWriteOutcome::Written
            }
            SidecarPut::RemoteChangedSinceListing => RemoteWriteOutcome::RemoteChangedSinceListing,
        })
    }

    /// Adopt the remote sidecar as the just-pulled note's local history, if it is the listed one
    /// and describes that note.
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
        let Some(listed) = self.listed_version(&sidecar) else {
            return Ok(());
        };
        // Bound to the listing (see `listed_remote_read`): these bytes become local lineage and
        // are marked synced under the listed revision. On a mismatch or a failed read nothing is
        // adopted; the local sidecar stays, exactly as for a sidecar that does not describe the
        // note, and the next pass's sidecar reconcile settles it against a fresh listing.
        let bytes = match self.get_as_listed(&sidecar, remote_all) {
            Ok(Some(bytes)) => bytes,
            Ok(None) | Err(_) => return Ok(()),
        };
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
            state.mark_synced(
                &sidecar,
                content_revision(&bytes),
                listed.revision,
                Some(listed.remote_fingerprint),
            );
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
    ///
    /// A remote sidecar rewritten since the listing is left in place: the note it belongs to is
    /// already gone remotely, so it is an orphan that only a reappearing note would read, and
    /// then only after the trust check against that note's body.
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
            if from_remote
                && self.delete_remote_as_listed(&sidecar)?
                    == RemoteWriteOutcome::RemoteChangedSinceListing
            {
                tracing::warn!(
                    sidecar = %crate::log_redaction::loggable(&sidecar),
                    "remote sidecar changed since listing; left in place"
                );
            }
            state.forget(&sidecar);
        }
        Ok(())
    }

    pub(super) fn write_local(&self, rel: &str, bytes: &[u8]) -> CoreResult<()> {
        write_atomic(&self.full_contained(rel)?, bytes)
    }

    /// All syncable local files: every file under the book except device-local bookkeeping
    /// (`_sync/`), ephemeral caches (`_derived/`), git metadata, and the CRDT sidecars (`_crdt/`,
    /// handled with their notes), each mapped to its content hash. Symlinks leaving the book root
    /// are not followed; they come back in `skipped_paths`.
    ///
    /// **Invariant**: this must include *every* on-disk file that isn't excluded above,
    /// parseable or not — hashed as raw bytes, never opened/parsed. `plan()` treats a path's
    /// absence here as "deleted locally", so an unparseable note dropping out of this map would
    /// make sync delete it on the remote. A corrupt note must still show up as present, just
    /// unmergeable ([`merge_note`](Self::merge_note) and [`reconcile_sidecars`](Self::reconcile_sidecars)
    /// handle that by falling back to conflict resolution or skipping, never by omission). Paths
    /// under a skipped link are absent here, so `sync()` drops them from the remote side too.
    pub(super) fn local_fingerprints(&self) -> CoreResult<LocalFingerprints> {
        let listing = self.walk_book()?;
        let mut fingerprints = BTreeMap::new();
        for file in listing.files {
            let rel = file.relative_posix_path;
            if !self.is_syncable_local_path(&rel) {
                continue;
            }
            let hash = content_revision(&std::fs::read(self.full_contained(&rel)?)?);
            fingerprints.insert(rel, hash);
        }
        Ok(LocalFingerprints {
            fingerprints,
            skipped_paths: listing.skipped_paths,
        })
    }

    /// Whether a walked local file takes part in the plan (see [`Self::local_fingerprints`]).
    pub(super) fn is_syncable_local_path(&self, rel: &str) -> bool {
        !is_local_only(rel)
            && !is_sidecar(rel)
            && (self.sync_embedding_sidecars || !is_embedding_sidecar(rel))
    }

    /// Every file under the book root as a book-relative POSIX path, skipping device-local dirs
    /// (`_sync/`, `_derived/` — the latter holds the sync trash) and links leaving the book.
    /// Cycle-safe, and a missing book root is an error: an empty listing would read as "every note
    /// was deleted locally".
    pub(super) fn walk_files(&self) -> CoreResult<Vec<String>> {
        Ok(self
            .walk_book()?
            .files
            .into_iter()
            .map(|file| file.relative_posix_path)
            .collect())
    }

    fn walk_book(&self) -> CoreResult<crate::sync::walk::SyncWalkListing> {
        walk_book_files_contained(&self.book_root, is_local_only)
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
