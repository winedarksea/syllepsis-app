//! "Finish and create follow-up": close a task, carrying the chosen unchecked items and any newly
//! typed work into a new to-do that links back to it. A task with nothing left open can be
//! finished this way too, with new work only.
//!
//! Order protects the user's work: the follow-up is written first and the original is closed only
//! after that succeeded, so a failed create leaves the original open with every item still in it.
//! The original's body is never edited; its unchecked items stay where they are. What moved is
//! recorded in both notes' `metadata.handoff` (see [`super::handoff_record`]), each in the same
//! write as the note itself, so there is never a follow-up without its record or a closed task
//! whose record is still owed.
//!
//! The client mints the follow-up's ulid once per dialog and sends it with every attempt, so a
//! retry (after a lost response, or a failure closing the original) finds the note the first
//! attempt wrote and reuses it instead of creating a second. The lookup resolves on the ulid alone,
//! so a retry finds it even if the title (the id's slug) changed. A reused follow-up is kept as
//! saved: the retry's items and title are not applied, so the dialog freezes them after a failure.
//! Callers serialize writes per book (the Tauri book lock), so two attempts never race between the
//! existence check and the write.

use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use super::handoff_record::{
    handoff_record_for_original, open_item_texts, refuse_items_other_than_saved, take_each_once,
    FollowUpItems,
};
use super::status_dates::{apply_workflow_status_change, parse_client_local_date};
use crate::app::commands::ensure_categories_declared;
use crate::app::dto::NoteDto;
use crate::app::note_link_targets::note_link_label;
use crate::error::{CoreError, CoreResult};
use crate::id::{is_valid_ulid, NoteId};
use crate::model::{
    ClassificationKind, Note, NoteStatus, ObjectType, TaskContinuationRecord, TaskHistoryEvent,
};
use crate::note_links::{linked_note_ulids, note_link_markdown};
use crate::storage::{Book, NoteStore};

/// Text before the link back to the original, on the follow-up's last line.
pub const FOLLOW_UP_LINK_BACK_PREFIX: &str = "Follow-up to ";
/// Checkbox every carried and new item gets in the follow-up: it is all open work there.
const OPEN_CHECKLIST_ITEM_PREFIX: &str = "- [ ] ";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct FinishTaskWithFollowUpRequest {
    pub original_id: String,
    /// Minted by the client once per finish dialog and resent unchanged on every retry.
    pub follow_up_ulid: String,
    pub follow_up_title: String,
    /// Texts of the original's unchecked items to carry over (as the checklist shows them, after
    /// the checkbox). Each must still be an unchecked item of the stored original.
    pub carried_items: Vec<String>,
    /// Newly typed work, one item per entry; blank entries are skipped.
    pub new_items: Vec<String>,
    pub categories: Vec<String>,
    /// The client's local `YYYY-MM-DD`, for the original's completion date.
    pub today_date: String,
    /// Link a follow-up found by [`super::find_unfinished_follow_up`], which may have been edited
    /// since: never creates one, and its items as they are now need not match its record.
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub links_saved_follow_up_only: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct FinishTaskWithFollowUpOutcome {
    /// The original, now Done, with the handoff last in its `metadata.handoff.handed_off_to`.
    pub original: NoteDto,
    pub follow_up: NoteDto,
    /// A retry found the follow-up an earlier attempt wrote and reused it.
    pub reused_existing_follow_up: bool,
}

/// See the module docs. Errors before the follow-up is written leave the book untouched; an error
/// closing the original leaves the follow-up saved (a retry with the same ulid then finishes).
pub fn finish_task_with_follow_up(
    book: &Book,
    request: FinishTaskWithFollowUpRequest,
) -> CoreResult<FinishTaskWithFollowUpOutcome> {
    finish_task_with_follow_up_saving_with(book, request, |book, note| book.save_note(note))
}

/// [`finish_task_with_follow_up`] with both note writes routed through `save_note`, so tests can
/// fail either one.
pub(super) fn finish_task_with_follow_up_saving_with(
    book: &Book,
    request: FinishTaskWithFollowUpRequest,
    mut save_note: impl FnMut(&Book, &Note) -> CoreResult<()>,
) -> CoreResult<FinishTaskWithFollowUpOutcome> {
    let today = parse_client_local_date(&request.today_date)?;
    let original_id = NoteId::parse(&request.original_id)?;
    let mut original = book.store.read_note(&original_id)?;
    if original.is_pin_locked() {
        // Its items are ciphertext on disk: they can be neither checked nor copied in plaintext.
        return Err(CoreError::PinLock(
            "cannot create a follow-up from a PIN-locked task".to_string(),
        ));
    }
    let follow_up_id = follow_up_note_id(&request, &original_id)?;
    let items = FollowUpItems {
        carried: single_line_items(&request.carried_items)?,
        new: single_line_items(&request.new_items)?,
    };

    let (follow_up, reused_existing_follow_up) =
        match book.store.read_note_if_exists(&follow_up_id)? {
            Some(existing) => (
                adopt_follow_up_from_earlier_attempt(existing, &original)?,
                true,
            ),
            None if request.links_saved_follow_up_only => {
                return Err(CoreError::NotFound(
                    "the saved follow-up is gone; nothing was changed".to_string(),
                ));
            }
            None => {
                if book.identity_is_registered(&follow_up_id) {
                    return Err(CoreError::InvalidId(format!(
                        "the follow-up id {} already belongs to another object; nothing was \
                         changed",
                        follow_up_id.as_str()
                    )));
                }
                let follow_up =
                    new_follow_up_note(book, &request, &original, follow_up_id, &items, today)?;
                ensure_categories_declared(book, &follow_up.categories)?;
                save_note(book, &follow_up)?;
                (follow_up, false)
            }
        };

    let continuation = continuation_of_original(&follow_up, &original);
    let already_recorded = original
        .metadata
        .handoff
        .handed_off_to
        .iter()
        .any(|record| record.follow_up_id.same_identity(&follow_up.id));
    // Only a Done original that already has its record is skipped (a retry after it was closed):
    // finishing a Cancelled task still moves it to Done, which is what the user chose.
    let record_owed = continuation.is_some() && !already_recorded;
    if original.metadata.status != Some(NoteStatus::Done) || record_owed {
        // Before the handoff is recorded, so the history starts without it and gains it once.
        apply_workflow_status_change(&mut original.metadata, Some(NoteStatus::Done), today);
        // A follow-up saved before records were kept has none to copy; then neither has the task.
        if let Some(continuation) = continuation {
            if !request.links_saved_follow_up_only {
                refuse_items_other_than_saved(continuation, &items)?;
            }
            let record = handoff_record_for_original(
                &original,
                &follow_up.id,
                continuation,
                &items.carried,
                today,
            );
            original.metadata.handoff.record_handoff(record);
            if record_owed {
                original
                    .metadata
                    .task_history
                    .push(TaskHistoryEvent::handed_off(follow_up.id.clone(), today));
            }
        }
        original.metadata.dates.updated = Utc::now();
        save_note(book, &original).map_err(|error| {
            CoreError::InvalidBook(format!(
                "the follow-up was saved, but the task could not be marked done ({error}); try \
                 again to finish it"
            ))
        })?;
    }

    Ok(FinishTaskWithFollowUpOutcome {
        original: NoteDto::from_note(&original),
        follow_up: NoteDto::from_note(&follow_up),
        reused_existing_follow_up,
    })
}

/// The follow-up's body: carried items, then new items, each as an open checkbox, then a line
/// linking back to the original. `frontend/src/lib/followUpBody.ts` builds the same text.
pub fn follow_up_body(items: &[String], original_link_label: &str, original_id: &str) -> String {
    let checklist: String = items
        .iter()
        .map(|item| format!("{OPEN_CHECKLIST_ITEM_PREFIX}{item}\n"))
        .collect();
    let link_back = note_link_markdown(original_link_label, original_id, None);
    format!("{checklist}\n{FOLLOW_UP_LINK_BACK_PREFIX}{link_back}\n")
}

fn follow_up_note_id(
    request: &FinishTaskWithFollowUpRequest,
    original_id: &NoteId,
) -> CoreResult<NoteId> {
    let ulid = request.follow_up_ulid.trim().to_ascii_lowercase();
    if !is_valid_ulid(&ulid) {
        return Err(CoreError::InvalidId(format!(
            "invalid follow-up ulid: {}",
            request.follow_up_ulid
        )));
    }
    if ulid == original_id.ulid() {
        return Err(CoreError::InvalidId(
            "the follow-up cannot reuse the task's own id".to_string(),
        ));
    }
    Ok(NoteId::with_ulid(
        ObjectType::Note.id_prefix(),
        request.follow_up_title.trim(),
        &ulid,
    ))
}

/// The follow-up's record of continuing `original`, if it carries one.
pub(super) fn continuation_of_original<'note>(
    follow_up: &'note Note,
    original: &Note,
) -> Option<&'note TaskContinuationRecord> {
    follow_up
        .metadata
        .handoff
        .continues
        .as_ref()
        .filter(|continues| continues.original_id.same_identity(&original.id))
}

/// A note already holding the follow-up's ulid is reused only if its record or its body points
/// back at this original, i.e. it is what an earlier attempt of this same finish wrote. Anything
/// else is someone else's note, and adopting it would close the task against the wrong follow-up.
fn adopt_follow_up_from_earlier_attempt(existing: Note, original: &Note) -> CoreResult<Note> {
    let links_back = || {
        !existing.is_pin_locked() && linked_note_ulids(&existing.body).contains(original.id.ulid())
    };
    if continuation_of_original(&existing, original).is_none() && !links_back() {
        return Err(CoreError::InvalidId(format!(
            "the follow-up id {} already belongs to a note that is not a follow-up of this task; \
             nothing was changed",
            existing.id.as_str()
        )));
    }
    Ok(existing)
}

fn new_follow_up_note(
    book: &Book,
    request: &FinishTaskWithFollowUpRequest,
    original: &Note,
    follow_up_id: NoteId,
    items: &FollowUpItems,
    today: NaiveDate,
) -> CoreResult<Note> {
    refuse_items_no_longer_open_in(original, &items.carried)?;
    let checklist: Vec<String> = items.carried.iter().chain(&items.new).cloned().collect();
    if checklist.is_empty() {
        return Err(CoreError::InvalidBook(
            "choose at least one item for the follow-up".to_string(),
        ));
    }

    let mut follow_up = Note::new(
        ObjectType::Note,
        request.follow_up_title.trim(),
        book.config.markdown.dialect_version.clone(),
    );
    follow_up.id = follow_up_id;
    follow_up.body = follow_up_body(&checklist, &note_link_label(original), original.id.as_str());
    follow_up.metadata.handoff.continues = Some(items.continuation_of(original, today));
    follow_up.categories = request.categories.clone();
    follow_up.metadata.classification.kind = ClassificationKind::Todo;
    follow_up.metadata.classification.priority = original.metadata.classification.priority;
    // The carried items are the original's text, so they stay as private as the original was.
    let original_lifecycle = &original.metadata.lifecycle;
    let follow_up_lifecycle = &mut follow_up.metadata.lifecycle;
    follow_up_lifecycle.hidden = original_lifecycle.hidden;
    follow_up_lifecycle.exclude_from_search = original_lifecycle.exclude_from_search;
    follow_up_lifecycle.exclude_from_publish = original_lifecycle.exclude_from_publish;
    Ok(follow_up)
}

/// Trimmed, non-blank items. A line break inside one would split it into several lines (and
/// possibly not a checklist item at all), so it is refused rather than silently rewritten.
fn single_line_items(items: &[String]) -> CoreResult<Vec<String>> {
    let mut single_line = Vec::with_capacity(items.len());
    for item in items {
        let trimmed = item.trim();
        if trimmed.contains(['\n', '\r']) {
            return Err(CoreError::InvalidBook(
                "a follow-up item cannot span several lines".to_string(),
            ));
        }
        if !trimmed.is_empty() {
            single_line.push(trimmed.to_string());
        }
    }
    Ok(single_line)
}

/// Each carried item must still be unchecked in the stored original (counted, so an item listed
/// twice must be there twice). A task edited after the dialog opened is refused rather than
/// carrying work that was meanwhile ticked off or reworded.
fn refuse_items_no_longer_open_in(original: &Note, carried_items: &[String]) -> CoreResult<()> {
    match take_each_once(&mut open_item_texts(original), carried_items) {
        Some(carried) => Err(CoreError::InvalidBook(format!(
            "'{carried}' is no longer an unchecked item of this task, so nothing was changed; \
             review the task and try again"
        ))),
        None => Ok(()),
    }
}

#[cfg(test)]
#[path = "follow_up_handoff_tests.rs"]
mod handoff_tests;
#[cfg(test)]
#[path = "follow_up_tests.rs"]
mod tests;
