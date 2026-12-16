//! Finding a finish that was cut short: its follow-up was written but the original was never closed
//! against it (the second write failed, or the app quit in between). The follow-up names the task
//! it continues, so the pair can be found after a restart, or on another device.

use serde::{Deserialize, Serialize};

use super::follow_up::continuation_of_original;
use crate::error::CoreResult;
use crate::id::NoteId;
use crate::markdown::checklist_items;
use crate::storage::{Book, NoteStore};

/// A saved follow-up its original does not record yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct UnfinishedFollowUp {
    pub follow_up_id: String,
    pub title: String,
    pub categories: Vec<String>,
    /// PIN-locked since: its items cannot be shown, but the original can still be linked to it.
    pub pin_locked: bool,
    /// The follow-up's items as they are now, split where its record says the copied ones end.
    pub carried_items: Vec<String>,
    pub new_items: Vec<String>,
}

/// The newest follow-up of `original_id` that the original does not record. Trashed and merged
/// ones are skipped: the user dropped them, so a new follow-up may be made. Reads every note.
pub fn find_unfinished_follow_up(
    book: &Book,
    original_id: &str,
) -> CoreResult<Option<UnfinishedFollowUp>> {
    let original_id = NoteId::parse(original_id)?;
    let original = book.store.read_note(&original_id)?;
    let recorded = &original.metadata.handoff.handed_off_to;
    let newest_unrecorded = book
        .store
        .read_all_notes()?
        .into_iter()
        .filter(|note| {
            let lifecycle = &note.metadata.lifecycle;
            continuation_of_original(note, &original).is_some()
                && lifecycle.marked_for_deletion_at.is_none()
                && lifecycle.merged_into.is_none()
                && !recorded
                    .iter()
                    .any(|record| record.follow_up_id.same_identity(&note.id))
        })
        .max_by_key(|note| note.metadata.dates.created);
    let Some(follow_up) = newest_unrecorded else {
        return Ok(None);
    };
    let pin_locked = follow_up.is_pin_locked();
    let mut carried_items: Vec<String> = if pin_locked {
        Vec::new()
    } else {
        checklist_items(&follow_up.body)
            .into_iter()
            .map(|item| item.text)
            .filter(|text| !text.is_empty())
            .collect()
    };
    let copied_count = continuation_of_original(&follow_up, &original)
        .map_or(0, |continues| continues.copied_count as usize);
    let new_items = carried_items.split_off(copied_count.min(carried_items.len()));
    Ok(Some(UnfinishedFollowUp {
        follow_up_id: follow_up.id.to_string(),
        title: follow_up.title.clone(),
        categories: follow_up.categories.clone(),
        pin_locked,
        carried_items,
        new_items,
    }))
}
