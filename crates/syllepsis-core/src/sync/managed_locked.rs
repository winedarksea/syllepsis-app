//! The whole-note exchange: PIN-locked notes (and the unlock that ends a lock) through managed cloud.
//!
//! Object layout and the three-way decision live in `managed_whole_note_revisions.rs`. This file
//! applies decisions to disk. Rules, in priority order:
//! 1. Never put a decrypted body anywhere: what is uploaded is the stored file, byte for byte.
//! 2. No side is dropped silently. Lock-state mismatch: the locked side wins (a lock is a deliberate
//!    act of hiding text) and the plaintext loser goes to this device's sync trash, never to a synced
//!    copy that would re-publish what the lock hides, matching the folder engine's
//!    `resolve_lock_state_conflict`. Both locked: the newer `dates.updated` wins (content hash breaks
//!    ties, so every device picks the same winner) and the loser is kept as a conflict copy via
//!    `engine::conflict_copy` (verbatim `.md.txt`: its ciphertext is bound to its ulid).
//! 3. The losing bytes are on disk before the live file is replaced.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use chrono::Utc;

use super::revisions::{
    decide_whole_note_exchange, group_whole_note_revisions, whole_note_revision_path,
    LocalWholeNote, WholeNoteDecision, WholeNoteHistory, WholeNoteRevision,
};
use super::state::WholeNoteBase;
use super::{
    cloud_path, loro::version_vector_includes, ManagedCloudReport, ManagedCloudSyncEngine,
    ManagedCloudSyncState, ManagedObjectListDepth, ManagedObjectStore, EMPTY_VERSION_VECTOR_JSON,
};
use crate::crdt::ActorId;
use crate::error::CoreResult;
use crate::markdown::frontmatter;
use crate::model::Note;
use crate::pinlock::sidecar_hygiene::{purge_embedding_sidecar, reseed_locked_crdt_sidecar};
use crate::storage::{layout, write_atomic, NoteStore};
use crate::sync::engine::conflict_copy::{conflict_copy_of_bytes, conflict_path};
use crate::sync::{append_activity, content_revision, move_to_sync_trash, SyncActivityEvent};

/// Name prefix of the device-local staging file a remote plaintext variant is written to on its
/// way into the sync trash (which only moves files that already exist).
const PLAINTEXT_TRASH_STAGING_PREFIX: &str = "managed-sync-trash-staging-";

/// A note's stored file on this device.
pub(super) struct LocalNoteFile {
    path: PathBuf,
    bytes: Vec<u8>,
    note: Note,
}

/// A downloaded revision whose bytes match its name and parse as the expected note.
struct VerifiedRevision {
    revision: WholeNoteRevision,
    bytes: Vec<u8>,
    note: Note,
}

impl<S: ManagedObjectStore> ManagedCloudSyncEngine<'_, S> {
    /// Every note's whole-note history, from one recursive listing of the book's `notes/` prefix.
    pub(super) fn load_whole_note_histories(
        &self,
    ) -> CoreResult<BTreeMap<String, WholeNoteHistory>> {
        let notes_prefix = cloud_path(self.book.metadata.book_id.as_str(), "notes/");
        let entries = self
            .store
            .list(&notes_prefix, ManagedObjectListDepth::Recursive)?;
        Ok(group_whole_note_revisions(&notes_prefix, entries))
    }

    /// Run the exchange for every readable local note. Runs after the Loro steps so that an unlock's
    /// Loro diff is in the cloud before the plaintext revision announcing the unlock: a device that
    /// adopts that revision then rebuilds its sidecar from a history that already holds the diff.
    pub(super) fn exchange_whole_notes(
        &mut self,
        actor: &ActorId,
        histories: &mut BTreeMap<String, WholeNoteHistory>,
        state: &mut ManagedCloudSyncState,
        report: &mut ManagedCloudReport,
    ) -> CoreResult<()> {
        for note in self.book.store.read_all_notes()? {
            let ulid = note.id.ulid().to_string();
            let Some(path) = self.book.store.indexed_note_file_path(&note.id)? else {
                continue;
            };
            let bytes = std::fs::read(&path)?;
            let local_side = LocalWholeNote {
                file_sha256: content_revision(&bytes),
                pin_locked: note.is_pin_locked(),
            };
            let history = histories.get(&ulid).cloned();
            let head = history.as_ref().and_then(|h| h.head()).cloned();
            let base = state
                .whole_note_bases
                .get(&ulid)
                .map(|base| base.file_sha256.clone());
            let decision =
                decide_whole_note_exchange(Some(&local_side), history.as_ref(), base.as_deref());
            let local = LocalNoteFile { path, bytes, note };
            // Under a keycheck conflict the two sides may hold ciphertext under different keys:
            // moving whole files either way could leave a note no PIN on the receiving device opens.
            let moves_whole_files = !matches!(
                decision,
                WholeNoteDecision::NotEngaged | WholeNoteDecision::InSync
            );
            if moves_whole_files && report.pinlock_keycheck_conflict {
                continue;
            }
            match (decision, head) {
                (WholeNoteDecision::NotEngaged, head) => {
                    // Both plaintext: Loro owns the body, so the head counts as caught up with.
                    if let Some(head) = head {
                        record_base(state, &ulid, &head.file_sha256, head.pin_locked);
                    }
                }
                (WholeNoteDecision::InSync, Some(head))
                    if head.size != local.bytes.len() as u64 =>
                {
                    // Same hash in the name, wrong size: an interrupted upload left a truncated
                    // head that other devices refuse. Only this device holds the right bytes.
                    let parent = Some(head.file_sha256.clone());
                    self.upload_whole_note(actor, &local, parent, histories, state, report)?;
                }
                (WholeNoteDecision::InSync, _) => {
                    record_base(state, &ulid, &local_side.file_sha256, local_side.pin_locked);
                }
                (WholeNoteDecision::UploadLocal { parent_sha256 }, _) => {
                    self.upload_whole_note(actor, &local, parent_sha256, histories, state, report)?;
                }
                (WholeNoteDecision::AdoptHead, Some(head)) => {
                    let Some(remote) = self.fetch_verified_revision(&ulid, &head, report)? else {
                        continue;
                    };
                    self.adopt_revision(actor, Some(&local), remote, state, report)?;
                }
                (WholeNoteDecision::Conflict, Some(head)) => {
                    let Some(remote) = self.fetch_verified_revision(&ulid, &head, report)? else {
                        continue;
                    };
                    self.resolve_whole_note_conflict(
                        actor, &local, remote, histories, state, report,
                    )?;
                }
                (WholeNoteDecision::AdoptHead | WholeNoteDecision::Conflict, None) => {
                    unreachable!("adopt and conflict decisions require a remote head")
                }
            }
        }
        Ok(())
    }

    /// Download a locked note this device has no file for.
    pub(super) fn adopt_remote_only_whole_note(
        &mut self,
        actor: &ActorId,
        ulid: &str,
        head: &WholeNoteRevision,
        state: &mut ManagedCloudSyncState,
        report: &mut ManagedCloudReport,
    ) -> CoreResult<()> {
        if report.pinlock_keycheck_conflict {
            return Ok(());
        }
        match self.fetch_verified_revision(ulid, head, report)? {
            Some(remote) => self.adopt_revision(actor, None, remote, state, report),
            None => Ok(()),
        }
    }

    fn upload_whole_note(
        &mut self,
        actor: &ActorId,
        local: &LocalNoteFile,
        parent_sha256: Option<String>,
        histories: &mut BTreeMap<String, WholeNoteHistory>,
        state: &mut ManagedCloudSyncState,
        report: &mut ManagedCloudReport,
    ) -> CoreResult<()> {
        let ulid = local.note.id.ulid().to_string();
        let file_sha256 = content_revision(&local.bytes);
        let pin_locked = local.note.is_pin_locked();
        let path = whole_note_revision_path(
            self.book.metadata.book_id.as_str(),
            &ulid,
            actor,
            pin_locked,
            &file_sha256,
            parent_sha256.as_deref(),
        );
        self.store.put(&path, &local.bytes)?;
        histories
            .entry(ulid.clone())
            .or_default()
            .push(WholeNoteRevision {
                path: path.clone(),
                file_sha256: file_sha256.clone(),
                parent_sha256,
                pin_locked,
                size: local.bytes.len() as u64,
            });
        record_base(state, &ulid, &file_sha256, pin_locked);
        report.uploaded_whole_note_revisions.push(path);
        Ok(())
    }

    fn resolve_whole_note_conflict(
        &mut self,
        actor: &ActorId,
        local: &LocalNoteFile,
        remote: VerifiedRevision,
        histories: &mut BTreeMap<String, WholeNoteHistory>,
        state: &mut ManagedCloudSyncState,
        report: &mut ManagedCloudReport,
    ) -> CoreResult<()> {
        let relative_path = self.book_relative(&local.path);
        let remote_parent = Some(remote.revision.file_sha256.clone());
        if local.note.is_pin_locked() != remote.note.is_pin_locked() {
            if local.note.is_pin_locked() {
                self.keep_remote_plaintext_in_sync_trash(&relative_path, &remote.bytes, report)?;
                return self.upload_whole_note(
                    actor,
                    local,
                    remote_parent,
                    histories,
                    state,
                    report,
                );
            }
            // `adopt_revision` moves the local plaintext to the sync trash before replacing it.
            return self.adopt_revision(actor, Some(local), remote, state, report);
        }
        let local_rank = (
            local.note.metadata.dates.updated,
            content_revision(&local.bytes),
        );
        let remote_rank = (
            remote.note.metadata.dates.updated,
            remote.revision.file_sha256.clone(),
        );
        let marker = self.book.config.sync.conflict_marker.clone();
        let local_wins = local_rank > remote_rank;
        let loser_bytes = if local_wins {
            &remote.bytes
        } else {
            &local.bytes
        };
        let copy = conflict_copy_of_bytes(&relative_path, &marker, loser_bytes)?;
        write_atomic(&self.book.root.join(&copy.relative_path), &copy.bytes)?;
        report
            .whole_note_conflict_copies
            .push(copy.relative_path.clone());
        append_activity(
            &self.book.root,
            &SyncActivityEvent::new(
                "managed_cloud",
                "locked_note_conflict",
                Some(relative_path),
                format!(
                    "both sides changed; the older version kept as {}",
                    copy.relative_path
                ),
            ),
        )?;
        if local_wins {
            self.upload_whole_note(actor, local, remote_parent, histories, state, report)
        } else {
            self.adopt_revision(actor, Some(local), remote, state, report)
        }
    }

    /// Replace (or create) the local file with `remote`. A local plaintext file replaced by a
    /// locked revision goes to the sync trash first; any other replaced local file is either the
    /// base (already in the cloud) or has just been kept as a conflict copy.
    fn adopt_revision(
        &mut self,
        actor: &ActorId,
        local: Option<&LocalNoteFile>,
        remote: VerifiedRevision,
        state: &mut ManagedCloudSyncState,
        report: &mut ManagedCloudReport,
    ) -> CoreResult<()> {
        let directory = local
            .and_then(|local| local.path.parent())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.book.root.clone());
        let target = directory.join(layout::note_filename(&remote.note.id));
        let ulid = remote.note.id.ulid().to_string();
        // A plain revision only announces an unlock; once Loro resumes, later edits arrive as
        // patches while the head stays put, so its body may be stale. The cloud Loro history
        // already holds the unlock diff (uploaded before the revision) and every later edit: take
        // the body from it. Writing the revision's body instead would record the rollback of those
        // edits as a new local op and upload it.
        let (bytes_to_write, plain_doc) = if remote.note.is_pin_locked() {
            (remote.bytes.clone(), None)
        } else {
            let mut doc = self.seed_loro_document_from_cloud(actor, &ulid, state)?;
            if version_vector_includes(EMPTY_VERSION_VECTOR_JSON, &doc.version_vector_json()?)? {
                // No Loro history at all: the revision is the only copy of the text.
                doc.set_text(&remote.note.body);
                (remote.bytes.clone(), Some(doc))
            } else if doc.text() == remote.note.body {
                (remote.bytes.clone(), Some(doc))
            } else {
                let mut current = remote.note.clone();
                current.body = doc.text();
                (
                    frontmatter::serialize_note(&current)?.into_bytes(),
                    Some(doc),
                )
            }
        };
        if let Some(local) = local {
            if !local.note.is_pin_locked() && remote.note.is_pin_locked() {
                let relative_path = self.book_relative(&local.path);
                move_to_sync_trash(&self.book.root, &local.path, &relative_path, Utc::now())?;
                report.plaintext_moved_to_sync_trash.push(relative_path);
            }
        }
        write_atomic(&target, &bytes_to_write)?;
        if let Some(local) = local {
            if local.path != target && local.path.exists() {
                std::fs::remove_file(&local.path)?;
            }
        }
        self.book.store.refresh()?;
        // The channel bypassed Loro, so the old sidecar is not a history of this body.
        match plain_doc {
            None => {
                purge_embedding_sidecar(self.book, &remote.note.id)?;
                reseed_locked_crdt_sidecar(self.book, &remote.note.id, &remote.note.body)?;
            }
            Some(doc) => write_atomic(
                &layout::crdt_sidecar_path(&self.book.root, &remote.note.id),
                &doc.snapshot()?,
            )?,
        }
        record_base(
            state,
            &ulid,
            &remote.revision.file_sha256,
            remote.note.is_pin_locked(),
        );
        append_activity(
            &self.book.root,
            &SyncActivityEvent::new(
                "managed_cloud",
                "whole_note_download",
                Some(self.book_relative(&target)),
                if remote.note.is_pin_locked() {
                    "locked note downloaded from cloud"
                } else {
                    "unlocked note downloaded from cloud"
                },
            ),
        )?;
        report
            .downloaded_whole_note_revisions
            .push(remote.revision.path);
        Ok(())
    }

    /// Download `revision` and check it is what its name claims, for note `ulid`. Unverifiable bytes
    /// are never written (they could replace a note with a truncated file or another note's file);
    /// the revision is reported and `None` returned, so this note waits and the rest of the book
    /// still syncs. A failed download is still an error: retrying the pass can fix it.
    fn fetch_verified_revision(
        &self,
        ulid: &str,
        revision: &WholeNoteRevision,
        report: &mut ManagedCloudReport,
    ) -> CoreResult<Option<VerifiedRevision>> {
        let bytes = self.store.get(&revision.path)?;
        match verify_revision_bytes(ulid, revision, &bytes) {
            Ok(note) => Ok(Some(VerifiedRevision {
                revision: revision.clone(),
                bytes,
                note,
            })),
            Err(reason) => {
                tracing::warn!(path = %crate::log_redaction::loggable(&revision.path), reason = %crate::log_redaction::loggable(&reason), "skipping unverifiable cloud revision");
                report
                    .skipped_unverifiable_whole_note_revisions
                    .push(format!("{}: {reason}", revision.path));
                Ok(None)
            }
        }
    }

    /// Keep a remote plaintext variant in this device's sync trash, labelled like a conflict copy.
    fn keep_remote_plaintext_in_sync_trash(
        &self,
        relative_path: &str,
        bytes: &[u8],
        report: &mut ManagedCloudReport,
    ) -> CoreResult<()> {
        let hash = content_revision(bytes);
        let staging = layout::derived_dir(&self.book.root)
            .join(format!("{PLAINTEXT_TRASH_STAGING_PREFIX}{hash}"));
        write_atomic(&staging, bytes)?;
        let label = conflict_path(relative_path, &self.book.config.sync.conflict_marker, &hash);
        move_to_sync_trash(&self.book.root, &staging, &label, Utc::now())?;
        report.plaintext_moved_to_sync_trash.push(label);
        Ok(())
    }

    fn book_relative(&self, path: &Path) -> String {
        path.strip_prefix(&self.book.root)
            .unwrap_or(path)
            .components()
            .filter_map(|component| component.as_os_str().to_str())
            .collect::<Vec<_>>()
            .join("/")
    }
}

fn record_base(state: &mut ManagedCloudSyncState, ulid: &str, file_sha256: &str, pin_locked: bool) {
    state.whole_note_bases.insert(
        ulid.to_string(),
        WholeNoteBase {
            file_sha256: file_sha256.to_string(),
            pin_locked,
        },
    );
}

/// The note in `bytes`, if they are exactly what `revision`'s name promises for note `ulid`.
fn verify_revision_bytes(
    ulid: &str,
    revision: &WholeNoteRevision,
    bytes: &[u8],
) -> Result<Note, String> {
    if content_revision(bytes) != revision.file_sha256 {
        return Err("does not match its content hash".into());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "is not UTF-8".to_string())?;
    let note = frontmatter::parse_note(text).map_err(|e| e.to_string())?;
    if note.id.ulid() != ulid {
        return Err("belongs to a different note".into());
    }
    if note.is_pin_locked() != revision.pin_locked {
        return Err("has a different lock state than its name".into());
    }
    Ok(note)
}
