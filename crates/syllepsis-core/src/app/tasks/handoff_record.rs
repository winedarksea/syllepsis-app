//! The counts a handoff leaves on both notes, worked out from the stored checklist and the items
//! actually copied, never taken from the client.

use chrono::NaiveDate;

use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::markdown::{checklist_items, checklist_progress};
use crate::model::{Note, TaskContinuationRecord, TaskHandoffRecord};

/// The items a follow-up was asked to hold, already trimmed and checked to be single lines.
pub(super) struct FollowUpItems {
    pub carried: Vec<String>,
    pub new: Vec<String>,
}

impl FollowUpItems {
    pub fn continuation_of(&self, original: &Note, today: NaiveDate) -> TaskContinuationRecord {
        TaskContinuationRecord {
            original_id: original.id.clone(),
            created_on: today,
            copied_count: count(&self.carried),
            new_count: count(&self.new),
            extra: Default::default(),
        }
    }
}

/// Texts of a task's open items, in order. Blank ones are left out: there is nothing in them to
/// carry over or to leave behind.
pub(super) fn open_item_texts(task: &Note) -> Vec<String> {
    checklist_items(&task.body)
        .into_iter()
        .filter(|item| item.is_open() && !item.text.is_empty())
        .map(|item| item.text)
        .collect()
}

/// Take one occurrence of each of `taken` out of `items`, so two items with the same words count
/// twice. Returns the first one that is not there (any more).
pub(super) fn take_each_once<'taken>(
    items: &mut Vec<String>,
    taken: &'taken [String],
) -> Option<&'taken String> {
    let mut first_missing = None;
    for wanted in taken {
        match items.iter().position(|item| item == wanted) {
            Some(index) => {
                items.swap_remove(index);
            }
            None => first_missing = first_missing.or(Some(wanted)),
        }
    }
    first_missing
}

/// On a retry the follow-up was written by an earlier attempt and is kept as saved, so a retry
/// naming other items is refused rather than recorded.
pub(super) fn refuse_items_other_than_saved(
    continuation: &TaskContinuationRecord,
    items: &FollowUpItems,
) -> CoreResult<()> {
    let requested = (count(&items.carried), count(&items.new));
    if requested == (continuation.copied_count, continuation.new_count) {
        return Ok(());
    }
    Err(CoreError::Conflict(
        "the follow-up was already saved with different items, so the task was left open; \
         open the follow-up to change it, then mark the task done"
            .to_string(),
    ))
}

/// What the original records when it is closed against `follow_up_id`.
///
/// Copied and new counts come from the follow-up's own record. Completed and left-behind counts
/// are read from the original now, since the user may have ticked an item between the attempts.
pub(super) fn handoff_record_for_original(
    original: &Note,
    follow_up_id: &NoteId,
    continuation: &TaskContinuationRecord,
    carried_items: &[String],
    today: NaiveDate,
) -> TaskHandoffRecord {
    let mut left_behind = open_item_texts(original);
    if count(carried_items) == continuation.copied_count {
        // A carried item ticked since the follow-up was saved is no longer open: nothing to take
        // out.
        let _ = take_each_once(&mut left_behind, carried_items);
    } else {
        // A follow-up edited or locked since no longer says which items it took, only how many.
        let still_owed = left_behind
            .len()
            .saturating_sub(continuation.copied_count as usize);
        left_behind.truncate(still_owed);
    }
    TaskHandoffRecord {
        follow_up_id: follow_up_id.clone(),
        handed_off_on: today,
        completed_count: checklist_progress(&original.body).done,
        carried_count: continuation.copied_count,
        new_count: continuation.new_count,
        left_behind_count: count(&left_behind),
        reopened: false,
        extra: Default::default(),
    }
}

fn count(items: &[String]) -> u32 {
    u32::try_from(items.len()).unwrap_or(u32::MAX)
}
