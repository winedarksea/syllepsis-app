//! Writing an (edited) merge draft. The steps run in a fixed order so that a failure at any point
//! loses no text:
//!
//! 1. every participant is re-read and checked against the draft's base hashes (a Conflict if
//!    any changed), so newer text is never overwritten by a stale preview;
//! 2. the target is written atomically, holding all the merged text, before anything else moves;
//! 3. each source's successors are re-pointed to the source's nearest kept predecessor;
//! 4. each source is trashed with `merged_into: <target>`, its commentary with it.
//!
//! Until step 2 succeeds nothing is written. After it, the merge has happened: a failure in steps
//! 3-4 can only leave text duplicated (a source not yet trashed) or a note out of order, so it is
//! reported as a warning rather than an error that would invite a retry.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::body_rewrite_guards::mark_pack_note_locally_modified_if_body_changed;
use super::category_maintenance::ensure_categories_declared;
use super::merge_draft::{
    merge_content_hash, plan_successor_repoints, MergeDraft, MergeNotesRequest, MergeParticipants,
    PlannedSuccessorRepoint,
};
use super::merge_inline_categories;
use super::merge_privacy::{strictest_privacy_for_merge, MergedPrivacy};
use crate::app::dto::NoteDto;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::{Note, PriorRef};
use crate::storage::{Book, NoteStore};

/// A merge draft as the user left it. `base_content_hashes` must come unchanged from
/// [`super::merge_draft::prepare_merge`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct MergeCommitRequest {
    pub target_note_id: String,
    pub source_note_ids: Vec<String>,
    pub title: String,
    pub summary: String,
    pub body: String,
    pub categories: Vec<String>,
    pub base_content_hashes: BTreeMap<String, String>,
}

impl From<MergeDraft> for MergeCommitRequest {
    fn from(draft: MergeDraft) -> Self {
        MergeCommitRequest {
            target_note_id: draft.target_note_id,
            source_note_ids: draft.source_note_ids,
            title: draft.title,
            summary: draft.summary,
            body: draft.body,
            categories: draft.categories,
            base_content_hashes: draft.base_content_hashes,
        }
    }
}

/// The merged target, the privacy it took on, and what the follow-through changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct MergeNotesResult {
    pub note: NoteDto,
    pub privacy: MergedPrivacy,
    /// Sources now in the trash with `merged_into` set.
    pub trashed_source_note_ids: Vec<String>,
    /// Notes whose stored `prior` was re-pointed past a source (the target included, if it
    /// followed one). Open editors on them must reload before saving.
    pub repositioned_note_ids: Vec<String>,
    /// Problems after the target was written: a source not trashed (its text is now in two
    /// places), a successor not moved, unreadable notes. The merge itself succeeded.
    pub follow_through_warnings: Vec<String>,
}

/// Merge `request`'s sources into its target exactly as [`super::merge_draft::prepare_merge`]
/// proposes, with no edits: the one-step form of preview then commit.
pub fn merge_notes(book: &Book, request: MergeNotesRequest) -> CoreResult<MergeNotesResult> {
    let draft = super::merge_draft::prepare_merge(book, request)?;
    commit_merge(book, draft.into())
}

/// Write an edited merge draft in the order described in the module docs. The target takes the
/// strictest privacy and lock of every participant as they are now, whatever the draft showed.
pub fn commit_merge(book: &Book, edited: MergeCommitRequest) -> CoreResult<MergeNotesResult> {
    let participants =
        MergeParticipants::load(book, &edited.target_note_id, &edited.source_note_ids)?;
    refuse_changed_participants(&edited.base_content_hashes, &participants)?;
    let privacy = strictest_privacy_for_merge(book, &participants.target, &participants.sources)?;
    let (planned_repoints, unreadable_note_count) = plan_successor_repoints(book, &participants)?;
    let (target_repoint, successor_repoints): (Vec<_>, Vec<_>) = planned_repoints
        .into_iter()
        .partition(|planned| planned.successor.id.same_identity(&participants.target.id));
    let now = Utc::now();

    let target = merged_target(
        book,
        &participants,
        &edited,
        &privacy,
        target_repoint.first(),
        now,
    )?;
    book.save_note(&target)?;

    let mut follow_through_warnings = Vec::new();
    if unreadable_note_count > 0 {
        follow_through_warnings.push(format!(
            "{unreadable_note_count} note file(s) could not be read; any that followed a merged \
             note were not moved"
        ));
    }
    let mut repositioned_note_ids: Vec<String> = target_repoint
        .iter()
        .map(|_| target.id.as_str().to_string())
        .collect();
    for planned in &successor_repoints {
        match repoint_successor(book, planned, now) {
            Ok(true) => repositioned_note_ids.push(planned.successor.id.as_str().to_string()),
            Ok(false) => {}
            Err(error) => follow_through_warnings.push(format!(
                "'{}' could not be moved past the merged note: {error}",
                planned.successor.title
            )),
        }
    }

    let mut trashed_source_note_ids = Vec::new();
    for source in &participants.sources {
        match trash_merged_source(book, source, &target.id, now) {
            Ok(changed_since_draft) => {
                trashed_source_note_ids.push(source.id.as_str().to_string());
                if changed_since_draft {
                    follow_through_warnings.push(format!(
                        "'{}' changed while the merge ran; its newest text is in the trash",
                        source.title
                    ));
                }
            }
            Err(error) => follow_through_warnings.push(format!(
                "'{}' was merged but could not be moved to the trash, so its text is now in two \
                 places: {error}",
                source.title
            )),
        }
    }

    Ok(MergeNotesResult {
        note: NoteDto::from_note(&target),
        privacy,
        trashed_source_note_ids,
        repositioned_note_ids,
        follow_through_warnings,
    })
}

/// Step 1: every participant must still match the hash the draft recorded for it. A participant
/// with no recorded hash is refused too: the draft never showed its text.
fn refuse_changed_participants(
    base_content_hashes: &BTreeMap<String, String>,
    participants: &MergeParticipants,
) -> CoreResult<()> {
    let mut base_hash_by_ulid = BTreeMap::new();
    for (note_id, hash) in base_content_hashes {
        base_hash_by_ulid.insert(NoteId::parse(note_id)?.ulid().to_string(), hash);
    }
    for note in participants.all() {
        let Some(base_hash) = base_hash_by_ulid.get(note.id.ulid()) else {
            return Err(CoreError::InvalidBook(format!(
                "the merge preview does not include '{}'; prepare the merge again",
                note.title
            )));
        };
        if **base_hash != merge_content_hash(note) {
            return Err(CoreError::Conflict(format!(
                "'{}' changed after the merge preview was made; review the merge again",
                note.title
            )));
        }
    }
    Ok(())
}

/// Step 2's note: the target with the edited text, the inherited privacy, a location adopted from
/// the first source that has one, and its own prior re-pointed if it followed a source.
fn merged_target(
    book: &Book,
    participants: &MergeParticipants,
    edited: &MergeCommitRequest,
    privacy: &MergedPrivacy,
    target_repoint: Option<&PlannedSuccessorRepoint>,
    now: DateTime<Utc>,
) -> CoreResult<Note> {
    let mut target = participants.target.clone();
    target.title = edited.title.clone();
    target.summary = edited.summary.clone();
    target.body = edited.body.clone();
    target.categories = edited.categories.clone();
    if target.location.is_none() {
        target.location = participants
            .sources
            .iter()
            .find_map(|source| source.location.clone());
    }
    if let (Some(planned), Some(edge)) = (target_repoint, target.prior.as_mut()) {
        edge.target = planned.new_prior.clone();
    }
    privacy.apply_to(&mut target, now);
    mark_pack_note_locally_modified_if_body_changed(&mut target, &participants.target.body);
    target.metadata.dates.updated = now;
    merge_inline_categories(&mut target);
    ensure_categories_declared(book, &target.categories)?;
    Ok(target)
}

/// Step 3 for one successor. Re-read so an edit made since the plan is kept, and only the prior
/// changes; `Ok(false)` when it no longer follows the source (moved meanwhile: left alone).
fn repoint_successor(
    book: &Book,
    planned: &PlannedSuccessorRepoint,
    now: DateTime<Utc>,
) -> CoreResult<bool> {
    let mut successor = book.store.read_note(&planned.successor.id)?;
    let Some(edge) = successor.prior.as_mut() else {
        return Ok(false);
    };
    if !matches!(&edge.target, PriorRef::Note(id) if id.same_identity(&planned.source_id)) {
        return Ok(false);
    }
    edge.target = planned.new_prior.clone();
    successor.metadata.dates.updated = now;
    book.save_note(&successor)?;
    Ok(true)
}

/// Step 4 for one source: mark it (re-read, so a concurrent edit is kept in the trash rather than
/// overwritten) and its commentary for deletion with the merge pointer. Returns whether its text
/// changed since the draft was checked.
fn trash_merged_source(
    book: &Book,
    checked_source: &Note,
    target_id: &NoteId,
    now: DateTime<Utc>,
) -> CoreResult<bool> {
    let mut source = book.store.read_note(&checked_source.id)?;
    let changed_since_draft = merge_content_hash(&source) != merge_content_hash(checked_source);
    source.metadata.lifecycle.merged_into = Some(target_id.clone());
    source.metadata.lifecycle.marked_for_deletion_at = Some(now);
    source.metadata.dates.updated = now;
    book.save_note(&source)?;
    crate::app::commentary::mark_parent_commentary_for_deletion(book, source.id.as_str())?;
    Ok(changed_since_draft)
}
