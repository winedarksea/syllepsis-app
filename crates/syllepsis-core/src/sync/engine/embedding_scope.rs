//! Embedding records (`_embeddings/{ulid}.svec`) in a sync pass. They are regenerable data derived
//! from a note, not user content, and the pass treats them that way:
//!
//! - **Applied last**, after every note action, so a conflict ranks the two records against the
//!   notes as this pass leaves them, and a lock pulled this pass is seen before the note's record
//!   is exchanged.
//! - **Outside the mass-deletion guard.** Losing one costs a regeneration, never a note; and with
//!   one record per note, counting them would double each side's file count and so halve the
//!   guard's sensitivity for the notes it exists to protect.
//! - **Unlinked, never trashed**, when the remote deleted them: a sync-trash copy of a locked
//!   note's vectors would outlive the lock.
//! - **Withheld with their note.** A record whose note may not have search artifacts (PIN-locked or
//!   excluded from search) is never pushed or pulled and is purged on both sides. This mirrors the
//!   lock's local purge (`pinlock::sidecar_hygiene`) on the remote, and the managed-cloud rule that
//!   pulling a locked note drops its local record. A record whose note no longer exists here is
//!   purged the same way; one whose note has not arrived yet is just not pulled this pass.

use std::collections::{BTreeMap, BTreeSet};

use super::deferral::DeferralReason;
use super::local_apply_gate::LocalApplyOutcome;
use super::remote_writes::RemoteWriteOutcome;
use super::{SyncEngine, SyncReport};
use crate::error::CoreResult;
use crate::id::NoteId;
use crate::markdown::frontmatter;
use crate::storage::layout;
use crate::sync::plan::SyncAction;
use crate::sync::state::SyncState;
use crate::sync::{is_embedding_sidecar, is_note_md};

/// Split planned actions into (everything else, embedding records), each in plan order.
pub(super) fn split_embedding_record_actions(
    actions: Vec<SyncAction>,
) -> (Vec<SyncAction>, Vec<SyncAction>) {
    actions
        .into_iter()
        .partition(|action| !is_embedding_sidecar(action.path()))
}

/// How many of `paths` the mass-deletion guard counts (every path but embedding records).
pub(super) fn count_excluding_embedding_records(paths: &BTreeMap<String, String>) -> usize {
    paths
        .keys()
        .filter(|path| !is_embedding_sidecar(path))
        .count()
}

/// The ulid an embedding record is named after, if the name follows the layout.
fn embedding_record_ulid(record_path: &str) -> Option<&str> {
    record_path
        .strip_prefix(layout::EMBEDDINGS_DIR)?
        .strip_prefix('/')?
        .strip_suffix(".svec")
}

/// Every note path either side listed this pass, by ulid. Several paths can share a ulid while a
/// note moves between folders; all are consulted.
struct NotePathsByUlid {
    paths_by_ulid: BTreeMap<String, Vec<String>>,
}

/// What the embedding phase knows about the notes once every note action has run.
struct NotesAfterNoteActions {
    note_paths: NotePathsByUlid,
    /// Note paths this pass pulled, merged, conflicted or deleted: a record planned to stay as it
    /// is is re-checked only when its note changed, so a quiet pass reads no note files.
    changed_this_pass: BTreeSet<String>,
}

impl NotePathsByUlid {
    fn from_listed<'a>(listed_paths: impl IntoIterator<Item = &'a String>) -> Self {
        let mut paths_by_ulid: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for path in listed_paths {
            let Some(stem) = path
                .rsplit('/')
                .next()
                .and_then(|name| name.strip_suffix(".md"))
            else {
                continue;
            };
            if let Ok(id) = NoteId::parse(stem) {
                let paths = paths_by_ulid.entry(id.ulid().to_string()).or_default();
                if !paths.contains(path) {
                    paths.push(path.clone());
                }
            }
        }
        NotePathsByUlid { paths_by_ulid }
    }

    fn note_paths_for_record(&self, record_path: &str) -> &[String] {
        embedding_record_ulid(record_path)
            .and_then(|ulid| self.paths_by_ulid.get(ulid))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
}

/// What the record's note, as it is on disk after this pass's note actions, allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecordNoteStanding {
    /// The note exists and may have search artifacts: exchange the record normally.
    MayHaveSearchArtifacts,
    /// The note is PIN-locked or excluded from search: purge the record on both sides.
    Withheld,
    /// No note file for this record exists on this device.
    NoteAbsent,
    /// A note file exists but does not parse; the record is left alone until it does.
    NoteUnreadable,
}

impl SyncEngine {
    /// Apply the pass's planned embedding-record actions, after every other action.
    pub(super) fn apply_embedding_record_actions(
        &self,
        actions: Vec<SyncAction>,
        local: &BTreeMap<String, String>,
        remote_all: &BTreeMap<String, String>,
        state: &mut SyncState,
        report: &mut SyncReport,
    ) -> CoreResult<()> {
        if actions.is_empty() {
            return Ok(());
        }
        let notes = NotesAfterNoteActions {
            note_paths: NotePathsByUlid::from_listed(local.keys().chain(remote_all.keys())),
            changed_this_pass: [
                &report.pulled,
                &report.merged,
                &report.conflicted,
                &report.deleted_local,
                &report.deleted_remote,
            ]
            .into_iter()
            .flatten()
            .filter(|path| is_note_md(path))
            .cloned()
            .collect(),
        };
        for action in actions {
            // Deferred by step 2's reconcile: leave it entirely to the next pass.
            if report.deferred.iter().any(|d| d.path == action.path()) {
                continue;
            }
            self.apply_embedding_record_action(action, &notes, local, remote_all, state, report)?;
        }
        Ok(())
    }

    /// Apply one planned embedding-record action (see the module docs for the rules).
    fn apply_embedding_record_action(
        &self,
        action: SyncAction,
        notes: &NotesAfterNoteActions,
        local: &BTreeMap<String, String>,
        remote_all: &BTreeMap<String, String>,
        state: &mut SyncState,
        report: &mut SyncReport,
    ) -> CoreResult<()> {
        let candidates = notes.note_paths.note_paths_for_record(action.path());
        let needs_standing = match &action {
            SyncAction::Push(_)
            | SyncAction::Pull(_)
            | SyncAction::Merge(_)
            | SyncAction::Conflict(_) => true,
            SyncAction::Skip(_) => candidates
                .iter()
                .any(|note_path| notes.changed_this_pass.contains(note_path)),
            SyncAction::DeleteLocal(_) | SyncAction::DeleteRemote(_) => false,
        };
        if needs_standing {
            match (self.record_note_standing(candidates)?, &action) {
                (RecordNoteStanding::MayHaveSearchArtifacts, _) => {}
                // Not here yet (a deferred note pull): adopt the record once its note arrives.
                (RecordNoteStanding::NoteAbsent, SyncAction::Pull(_))
                | (RecordNoteStanding::NoteUnreadable, _) => {
                    report.skipped += 1;
                    return Ok(());
                }
                (RecordNoteStanding::Withheld | RecordNoteStanding::NoteAbsent, _) => {
                    return self.purge_embedding_record(action.path(), state, report);
                }
            }
        }
        match action {
            SyncAction::DeleteLocal(path) => {
                self.unlink_embedding_record(&path, local.get(&path), state, report)
            }
            other => self.apply(other, local, remote_all, state, report),
        }
    }

    fn record_note_standing(&self, note_paths: &[String]) -> CoreResult<RecordNoteStanding> {
        let mut standing = RecordNoteStanding::NoteAbsent;
        for note_path in note_paths {
            let bytes = match std::fs::read(self.full_contained(note_path)?) {
                Ok(bytes) => bytes,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error.into()),
            };
            let parsed = String::from_utf8(bytes)
                .ok()
                .and_then(|text| frontmatter::parse_note(&text).ok());
            match parsed {
                Some(note) if !crate::search::note_may_have_search_artifacts(&note) => {
                    return Ok(RecordNoteStanding::Withheld);
                }
                Some(_) if standing != RecordNoteStanding::NoteUnreadable => {
                    standing = RecordNoteStanding::MayHaveSearchArtifacts;
                }
                Some(_) => {}
                None => standing = RecordNoteStanding::NoteUnreadable,
            }
        }
        Ok(standing)
    }

    /// Remove the record on both sides and forget it. Either side changing since this pass read
    /// it defers the path; the next pass plans it again and purges whatever is still there.
    fn purge_embedding_record(
        &self,
        path: &str,
        state: &mut SyncState,
        report: &mut SyncReport,
    ) -> CoreResult<()> {
        if let Some(local_hash) = self.current_local_hash(path)? {
            let full_path = self.full_contained(path)?;
            let outcome = self.apply_local_if_unchanged(path, Some(&local_hash), &mut || {
                remove_file_if_present(&full_path)
            })?;
            if outcome == LocalApplyOutcome::ChangedDuringPass {
                report.defer(path, DeferralReason::LocalEditDuringPass);
                return Ok(());
            }
            report.deleted_local.push(path.to_string());
        }
        if self.listed_version(path).is_some() {
            if self.delete_remote_as_listed(path)? == RemoteWriteOutcome::RemoteChangedSinceListing
            {
                report.defer(path, DeferralReason::RemoteChangedSinceListing);
                return Ok(());
            }
            report.deleted_remote.push(path.to_string());
        }
        state.forget(path);
        Ok(())
    }

    /// Honor a remote deletion of a record by unlinking the local copy, unless it changed since
    /// the plan (regenerated meanwhile): then the next pass plans it afresh.
    fn unlink_embedding_record(
        &self,
        path: &str,
        planned_local_hash: Option<&String>,
        state: &mut SyncState,
        report: &mut SyncReport,
    ) -> CoreResult<()> {
        let full_path = self.full_contained(path)?;
        let outcome = self.apply_local_if_unchanged(
            path,
            planned_local_hash.map(String::as_str),
            &mut || remove_file_if_present(&full_path),
        )?;
        if outcome == LocalApplyOutcome::ChangedDuringPass {
            report.defer(path, DeferralReason::LocalEditDuringPass);
            return Ok(());
        }
        state.forget(path);
        report.deleted_local.push(path.to_string());
        Ok(())
    }
}

fn remove_file_if_present(path: &std::path::Path) -> CoreResult<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}
