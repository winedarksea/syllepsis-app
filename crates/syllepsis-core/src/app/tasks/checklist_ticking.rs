//! Ticking one checklist item from outside the editor (the Tasks checklist sheet, a list row).
//!
//! The caller never sends text: it reads the items with [`note_checklist`], then names one by its
//! index together with the revision it read. The index is the item's identity, so two items with
//! the same words are told apart, and the revision makes sure that index still means the item the
//! user saw. The write goes through [`update_note`], the editor's save path, so the CRDT sidecar,
//! pack marking and privacy purges apply. The task's own status is never changed here: the user
//! finishes a task explicitly.

use serde::{Deserialize, Serialize};

use crate::app::commands::save_reconcile::sha256_hex_of_parts;
use crate::app::commands::update_note;
use crate::app::dto::NoteDto;
use crate::app::search::category_privacy_flags;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::markdown::{
    checklist_items, checklist_progress, located_checklist_items, ChecklistItem, ChecklistProgress,
};
use crate::model::{LockMode, Note, NoteStatus};
use crate::storage::{Book, NoteStore};

/// A note's checklist as stored, for a view that ticks items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct NoteChecklist {
    pub note_id: String,
    /// Identifies this exact list of items (their order, text and state). Text outside the
    /// checklist does not change it.
    pub revision: String,
    /// Every item in document order, cancelled ones included (they keep their index).
    pub items: Vec<NoteChecklistItem>,
    pub progress: ChecklistProgress,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct NoteChecklistItem {
    /// Position in [`NoteChecklist::items`]; what [`set_checklist_item_checked`] takes.
    pub index: usize,
    /// `done` is checked, `cancelled` is dropped work that cannot be ticked, the rest are open.
    pub status: NoteStatus,
    pub text: String,
}

/// How a tick ended. `StaleChecklist` wrote nothing.
#[derive(Debug, Clone, PartialEq)]
pub enum SetChecklistItemOutcome {
    Saved(Box<SavedChecklistItem>),
    /// The checklist changed since the caller read it; here is what it is now.
    StaleChecklist(NoteChecklist),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SavedChecklistItem {
    pub note: NoteDto,
    /// The checklist after the change, with the revision the next tick must send.
    pub checklist: NoteChecklist,
}

/// The stored checklist of a note (empty `items` when it has none). A PIN-locked note is refused:
/// its body is ciphertext.
pub fn note_checklist(book: &Book, id: &str) -> CoreResult<NoteChecklist> {
    let note = read_note_with_readable_checklist(book, id)?;
    Ok(checklist_of(&note.id, &note.body))
}

/// Check or uncheck the item at `item_index`, only if the checklist is still at
/// `expected_revision`. An item already in the asked state is left as it is (so unchecking never
/// turns an in-progress `[/]` into a plain `[ ]`) and nothing is written.
///
/// Refused: a PIN-locked note, a lifecycle-locked one (its save would turn into a proposal while
/// the tick appeared to succeed), an unknown index, and a cancelled item.
pub fn set_checklist_item_checked(
    book: &Book,
    id: &str,
    item_index: usize,
    checked: bool,
    expected_revision: &str,
) -> CoreResult<SetChecklistItemOutcome> {
    let stored = read_note_with_readable_checklist(book, id)?;
    if stored.metadata.lifecycle.lock != LockMode::None {
        return Err(CoreError::Locked(format!(
            "'{}' is locked, so its checklist cannot be ticked; remove the lock, or edit it \
             through a proposal",
            stored.title
        )));
    }
    let current = checklist_of(&stored.id, &stored.body);
    if current.revision != expected_revision {
        return Ok(SetChecklistItemOutcome::StaleChecklist(current));
    }
    let Some(located) = located_checklist_items(&stored.body)
        .into_iter()
        .nth(item_index)
    else {
        return Err(CoreError::NotFound(format!(
            "this checklist has no item {item_index}"
        )));
    };
    let already_checked = match located.item.status {
        NoteStatus::Cancelled => {
            return Err(CoreError::InvalidBook(
                "a cancelled checklist item cannot be ticked; reopen it in the note first"
                    .to_string(),
            ))
        }
        NoteStatus::Done => true,
        _ => false,
    };
    if already_checked == checked {
        let category_privacy = category_privacy_flags(book)?;
        let unchanged = NoteDto::with_hidden_by_categories(&stored, &category_privacy);
        return Ok(saved(unchanged, current));
    }

    let new_status = if checked {
        NoteStatus::Done
    } else {
        NoteStatus::Open
    };
    let mut edit = NoteDto::from_note(&stored);
    edit.body
        .replace_range(located.marker_range, new_status.checkbox_marker());
    // The stored body is the baseline, so the CRDT reconcile records exactly this one change.
    edit.baseline_body = Some(stored.body.clone());
    let note = update_note(book, edit)?;
    let checklist = checklist_of(&stored.id, &note.body);
    Ok(saved(note, checklist))
}

fn saved(note: NoteDto, checklist: NoteChecklist) -> SetChecklistItemOutcome {
    SetChecklistItemOutcome::Saved(Box::new(SavedChecklistItem { note, checklist }))
}

fn read_note_with_readable_checklist(book: &Book, id: &str) -> CoreResult<Note> {
    let note = book.store.read_note(&NoteId::parse(id)?)?;
    if note.is_pin_locked() {
        return Err(CoreError::PinLock(
            "the checklist of a PIN-locked note cannot be read or ticked; unlock the note first"
                .to_string(),
        ));
    }
    Ok(note)
}

fn checklist_of(note_id: &NoteId, body: &str) -> NoteChecklist {
    let items = checklist_items(body);
    NoteChecklist {
        note_id: note_id.to_string(),
        revision: checklist_revision(&items),
        progress: checklist_progress(body),
        items: items
            .into_iter()
            .enumerate()
            .map(|(index, item)| NoteChecklistItem {
                index,
                status: item.status,
                text: item.text,
            })
            .collect(),
    }
}

fn checklist_revision(items: &[ChecklistItem]) -> String {
    let parts: Vec<&str> = items
        .iter()
        .flat_map(|item| [item.status.checkbox_marker(), item.text.as_str()])
        .collect();
    sha256_hex_of_parts(&parts)
}

#[cfg(test)]
#[path = "checklist_ticking_tests.rs"]
mod tests;
