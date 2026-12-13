//! Adding one category to many notes at once (the Notebox's multi-select "Add category").
//!
//! Each note is tagged on its own, through the same path as a single "Add category", so one bad
//! note never blocks the rest. The report names every requested note and what happened to it:
//! a partial failure is always visible, never silent.

use serde::{Deserialize, Serialize};

use super::placement::{refuse_unaddable_category, tag_note_with_checked_category};
use crate::app::dto::NoteDto;
use crate::error::CoreResult;
use crate::id::NoteId;
use crate::storage::Book;

/// What happened to one requested note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum BulkCategoryNoteOutcome {
    /// The category was added and the note saved.
    Added,
    /// The note already carried the category; nothing was written.
    AlreadyTagged,
    /// Nothing was written for this note.
    Failed { reason: String },
}

/// One requested note, in request order.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct BulkCategoryNoteReport {
    pub note_id: String,
    pub outcome: BulkCategoryNoteOutcome,
    /// The note as stored after the call; absent when it failed.
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub note: Option<NoteDto>,
}

/// The answer of [`bulk_add_note_category`]: one entry per requested note.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct BulkCategoryReport {
    pub category: String,
    pub notes: Vec<BulkCategoryNoteReport>,
    /// Problems after the notes were saved (the shell's publish-exclusion refresh); the saves
    /// stand. Always empty from core.
    pub warnings: Vec<String>,
}

impl BulkCategoryReport {
    /// Ids of the notes this call wrote (the shell announces and re-indexes these).
    pub fn written_note_ids(&self) -> impl Iterator<Item = &str> {
        self.notes
            .iter()
            .filter(|report| report.outcome == BulkCategoryNoteOutcome::Added)
            .map(|report| report.note_id.as_str())
    }
}

/// Tag each of `note_ids` with `category_name`. An unusable category (bad name, or one the API may
/// not name) is an `Err` and nothing is written; after that every note gets its own outcome.
pub fn bulk_add_note_category(
    book: &Book,
    note_ids: &[String],
    category_name: &str,
) -> CoreResult<BulkCategoryReport> {
    let category_privacy = crate::app::search::category_privacy_flags(book)?;
    refuse_unaddable_category(category_name, &category_privacy)?;
    let notes = note_ids
        .iter()
        .map(|note_id| {
            let tagged = NoteId::parse(note_id).and_then(|parsed_id| {
                tag_note_with_checked_category(book, &parsed_id, category_name, &category_privacy)
            });
            match tagged {
                Ok((note, written)) => BulkCategoryNoteReport {
                    note_id: note_id.clone(),
                    outcome: if written {
                        BulkCategoryNoteOutcome::Added
                    } else {
                        BulkCategoryNoteOutcome::AlreadyTagged
                    },
                    note: Some(note),
                },
                Err(error) => BulkCategoryNoteReport {
                    note_id: note_id.clone(),
                    outcome: BulkCategoryNoteOutcome::Failed {
                        reason: error.to_string(),
                    },
                    note: None,
                },
            }
        })
        .collect();
    Ok(BulkCategoryReport {
        category: category_name.to_string(),
        notes,
        warnings: Vec::new(),
    })
}
