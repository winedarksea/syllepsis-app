//! Merge several notes into one, and split one note in two.
//!
//! Both rewrite a note's body outside `update_note`, so each applies the same body-protection
//! policies itself: PIN-locked notes are refused (their stored body is ciphertext), and a
//! lifecycle lock (`UnlockDelay` / `FactCheckGate`) is enforced through
//! [`evaluate_merge_gate`](crate::app::lifecycle::evaluate_merge_gate).

use std::collections::HashSet;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use super::category_maintenance::ensure_categories_declared;
use super::merge_inline_categories;
use super::merge_privacy::{strictest_privacy_for_merge, MergedPrivacy};
use super::placement::insert_note_after;
use crate::app::dto::NoteDto;
use crate::app::lifecycle::{evaluate_merge_gate, MergeGate};
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::metadata::PackMembership;
use crate::model::{Note, PriorEdge, PriorKind};
use crate::storage::{Book, NoteStore};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeNotesRequest {
    pub target_note_id: String,
    pub source_note_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitNoteRequest {
    pub note_id: String,
    pub split_at: usize,
    pub second_title: Option<String>,
}

/// The merged target plus the privacy it took on, so the UI can show what was inherited.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MergeNotesResult {
    pub note: NoteDto,
    pub privacy: MergedPrivacy,
}

/// Both halves of a split, plus every note whose stored `prior` the tail's placement rewrote
/// (the tail itself and the original's former successors).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SplitNoteOutcome {
    pub first: NoteDto,
    pub second: NoteDto,
    pub repositioned_note_ids: Vec<String>,
    /// Ordering problems after both halves were saved (a successor not moved, unreadable notes).
    /// The split itself succeeded; the UI shows these and reloads.
    pub placement_warnings: Vec<String>,
}

/// Refuse a body rewrite of a lifecycle-locked note. A merge/split is a direct edit made now with
/// no fact-check attached, so an `UnlockDelay` note refuses (unless the delay is zero) and a
/// `FactCheckGate` note always refuses; the user unlocks or edits through a proposal instead.
///
/// The unlock-delay refusal names no retry time: the delay counts from a proposal, and a direct
/// edit has none, so any "after <time>" would move forward on every attempt and never arrive.
fn refuse_body_rewrite_of_lifecycle_locked_note(book: &Book, note: &Note) -> CoreResult<()> {
    let now = Utc::now();
    match evaluate_merge_gate(
        note.metadata.lifecycle.lock,
        now,
        false,
        &book.config.privacy,
        now,
    ) {
        MergeGate::Allowed => Ok(()),
        MergeGate::WaitUntil(_) => Err(CoreError::Locked(format!(
            "'{}' is locked with an unlock delay, so it cannot be merged or split directly; \
             remove the lock, or edit it through a proposal",
            note.title
        ))),
        MergeGate::NeedsFactCheck => Err(CoreError::Locked(format!(
            "'{}' requires a passing fact-check before its body can be rewritten",
            note.title
        ))),
    }
}

/// Refuses PIN-locked notes on either side of the merge: `book.store.read_note` returns the raw
/// stored `Note`, which for a locked note means base64 ciphertext in `summary`/`body`. Merging that
/// as if it were plaintext would splice ciphertext together with unrelated text, corrupting it —
/// `B64.decode` (or the AEAD tag) then fails the next time anyone tries to unlock it.
///
/// The lifecycle gate runs on the sources as well as the target: their text is being moved (and
/// they will be trashed once merge follow-through lands), so a locked source refuses too.
///
/// The target takes the strictest privacy flags and lock of itself and every source
/// ([`strictest_privacy_for_merge`]), so a hidden or excluded source's text stays as private
/// inside the target as it was on its own.
pub fn merge_notes(book: &Book, request: MergeNotesRequest) -> CoreResult<MergeNotesResult> {
    let target_id = NoteId::parse(&request.target_note_id)?;
    let mut target = book.store.read_note(&target_id)?;
    if target.is_pin_locked() {
        return Err(CoreError::PinLock(
            "cannot merge into a PIN-locked note; unlock it first".to_string(),
        ));
    }
    refuse_body_rewrite_of_lifecycle_locked_note(book, &target)?;
    let mut sources = Vec::new();
    for source_id in distinct_source_ids(&target_id, &request.source_note_ids)? {
        let source = book.store.read_note(&source_id)?;
        if source.is_pin_locked() {
            return Err(CoreError::PinLock(
                "cannot merge a PIN-locked note; unlock it first".to_string(),
            ));
        }
        refuse_body_rewrite_of_lifecycle_locked_note(book, &source)?;
        sources.push(source);
    }
    let privacy = strictest_privacy_for_merge(book, &target, &sources)?;

    let original_target_body = target.body.clone();
    let mut merged_sections = vec![target.body.trim().to_string()]
        .into_iter()
        .filter(|section| !section.is_empty())
        .collect::<Vec<_>>();
    for source in &sources {
        if !source.summary.trim().is_empty() && target.summary.trim().is_empty() {
            target.summary = source.summary.clone();
        }
        merge_string_set(&mut target.categories, &source.categories);
        if target.location.is_none() {
            target.location = source.location.clone();
        }
        if !source.body.trim().is_empty() {
            merged_sections.push(source.body.trim().to_string());
        }
    }
    target.body = merged_sections.join("\n\n---\n\n");
    let now = Utc::now();
    privacy.apply_to(&mut target, now);
    mark_pack_note_locally_modified_if_body_changed(&mut target, &original_target_body);
    target.metadata.dates.updated = now;
    merge_inline_categories(&mut target);
    ensure_categories_declared(book, &target.categories)?;
    book.save_note(&target)?;
    Ok(MergeNotesResult {
        note: NoteDto::from_note(&target),
        privacy,
    })
}

/// The requested sources in request order, each once, without the target. Compared by ULID so a
/// stale slug for the same note (or for the target) cannot append a body twice.
fn distinct_source_ids(target_id: &NoteId, source_ids: &[String]) -> CoreResult<Vec<NoteId>> {
    let mut seen_ulids: HashSet<String> = HashSet::from([target_id.ulid().to_string()]);
    let mut distinct = Vec::new();
    for source_id in source_ids {
        let source_id = NoteId::parse(source_id)?;
        if seen_ulids.insert(source_id.ulid().to_string()) {
            distinct.push(source_id);
        }
    }
    Ok(distinct)
}

/// Same rule as `note_save`: a pack note whose body changed must not be overwritten by a later
/// pack re-import.
fn mark_pack_note_locally_modified_if_body_changed(note: &mut Note, stored_body: &str) {
    if !note.metadata.packs.packs.is_empty() && note.body != stored_body {
        note.metadata.packs.locally_modified = true;
    }
}

fn merge_string_set(target: &mut Vec<String>, source: &[String]) {
    for item in source {
        if !target.contains(item) {
            target.push(item.clone());
        }
    }
}

/// Refuses PIN-locked notes: like [`merge_notes`], the offset and body it operates on come from
/// `book.store.read_note`'s raw stored representation — base64 ciphertext for a locked note — so
/// splitting it would slice ciphertext at an arbitrary byte offset with no relation to the AEAD
/// tag or the encoded chunks, corrupting both halves.
///
/// `split_at` is a UTF-8 byte offset into the stored body (the frontend converts from its UTF-16
/// index), and must fall on a character boundary.
///
/// The second note (holding the tail) is fully written before the first note is truncated, so a
/// failed save can never lose the tail text. If truncating the first note then fails, the second
/// note is removed again so the original note stays the only copy of its text.
///
/// The tail is placed right after the original ([`insert_note_after`]): the original's former
/// successors move to follow the tail. It joins as a list item of the same kind when the
/// original is one, else as a new paragraph. It is not a member of the original's packs: no pack
/// shipped it.
pub fn split_note(book: &Book, request: SplitNoteRequest) -> CoreResult<SplitNoteOutcome> {
    split_note_saving_with(book, request, |book, note| book.save_note(note))
}

/// [`split_note`] with the two note saves routed through `save_note`, so tests can fail either
/// save and prove the rollback keeps the original text whole.
pub(super) fn split_note_saving_with(
    book: &Book,
    request: SplitNoteRequest,
    mut save_note: impl FnMut(&Book, &Note) -> CoreResult<()>,
) -> CoreResult<SplitNoteOutcome> {
    let note_id = NoteId::parse(&request.note_id)?;
    let mut first = book.store.read_note(&note_id)?;
    if first.is_pin_locked() {
        return Err(CoreError::PinLock(
            "cannot split a PIN-locked note; unlock it first".to_string(),
        ));
    }
    refuse_body_rewrite_of_lifecycle_locked_note(book, &first)?;
    let split_at = request.split_at.min(first.body.len());
    if !first.body.is_char_boundary(split_at) {
        return Err(CoreError::InvalidBook(
            "split offset must be a UTF-8 character boundary".to_string(),
        ));
    }
    let second_body = first.body[split_at..].trim_start().to_string();
    let first_body = first.body[..split_at].trim_end().to_string();

    // `new_note` already persists an empty note; the filled-in copy is saved right after.
    let mut second = book.new_note(
        first.object_type,
        request
            .second_title
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| format!("{} (split)", first.title)),
    )?;
    second.summary = first.summary.clone();
    second.body = second_body;
    second.categories = first.categories.clone();
    second.location = first.location.clone();
    let tail_join_kind = first
        .prior
        .as_ref()
        .map(|edge| edge.kind)
        .filter(|kind| kind.is_list_item())
        .unwrap_or(PriorKind::NewParagraph);
    // Placed after the original already, so the tail is never unsorted even if the re-pointing
    // of the original's successors below fails.
    second.prior = Some(PriorEdge::follows(first.id.clone(), tail_join_kind));
    second.metadata.classification = first.metadata.classification.clone();
    second.metadata.lifecycle = first.metadata.lifecycle.clone();
    second.metadata.packs = PackMembership::default();
    second.metadata.kanban = first.metadata.kanban.clone();
    if let Err(save_error) = save_note(book, &second) {
        return Err(remove_partial_split_note(book, &second.id, save_error));
    }

    let original_body = std::mem::replace(&mut first.body, first_body);
    mark_pack_note_locally_modified_if_body_changed(&mut first, &original_body);
    first.metadata.dates.updated = Utc::now();
    if let Err(save_error) = save_note(book, &first) {
        // The first note is untouched on disk (atomic write), so it still holds the whole text.
        return Err(remove_partial_split_note(book, &second.id, save_error));
    }

    // Both halves are saved, so the split has happened: a placement problem from here on is
    // about order only, never text, and is reported as a warning. Returning an error instead
    // would invite a retry that splits the already-truncated original again.
    let (repositioned_note_ids, placement_warnings) =
        match insert_note_after(book, &second.id, &first.id, tail_join_kind) {
            Ok(placement) => (placement.saved_note_ids.clone(), placement.warnings()),
            Err(placement_error) => (
                Vec::new(),
                vec![format!(
                    "The note was split, but the notes that followed it could not be moved after \
                     the new note: {placement_error}"
                )],
            ),
        };
    // The in-memory tail matches what was saved apart from placement's `updated` stamp; a re-read
    // could fail and turn a completed split into an error.
    Ok(SplitNoteOutcome {
        first: NoteDto::from_note(&first),
        second: NoteDto::from_note(&second),
        repositioned_note_ids: repositioned_note_ids
            .iter()
            .map(|id| id.as_str().to_string())
            .collect(),
        placement_warnings,
    })
}

/// Roll back the second half of a failed split, returning the error that caused the rollback.
/// A failed rollback is reported alongside it: the leftover note duplicates text, it loses none.
fn remove_partial_split_note(book: &Book, second_id: &NoteId, cause: CoreError) -> CoreError {
    match book.delete_note(second_id) {
        Ok(()) => cause,
        Err(rollback_error) => CoreError::InvalidBook(format!(
            "split failed ({cause}); removing the partially created note {} also failed \
             ({rollback_error}), so it may duplicate part of the original note",
            second_id.as_str()
        )),
    }
}
