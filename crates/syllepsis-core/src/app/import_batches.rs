//! Import review progress: every import batch (`metadata.origin.import_batch`) with how far the
//! user got reviewing it. Nothing here is stored: "reviewed" is read from each note's current
//! state, so placing, keeping as reference, merging or trashing a note anywhere in the app counts,
//! and undoing it (restore from trash, unplace) un-counts it, with no counter to drift.
//!
//! A note is reviewed when it is placed in the book, kept as reference, merged into another note,
//! or in the trash. Notes outside the default views (hidden, archived, hidden by a category) are
//! left out of every count, matching the Notebox list they would otherwise be missing from. A
//! note the trash purge deleted is gone, and so leaves its batch's total.

use std::collections::{BTreeMap, HashSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::app::search::category_privacy_flags;
use crate::app::search_cache::SearchCorpusCache;
use crate::error::CoreResult;
use crate::model::{Note, NoteVisibility};
use crate::search::CategoryPrivacyFlags;
use crate::storage::{Book, NoteStore};

/// How one imported note stands in review. Checked in this order: a merged note is also in the
/// trash, and a trashed note may still carry its old place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportedNoteReviewState {
    MergedIntoAnotherNote,
    Trashed,
    PlacedInBook,
    KeptAsReference,
    AwaitingReview,
}

impl ImportedNoteReviewState {
    pub fn of(note: &Note) -> ImportedNoteReviewState {
        let lifecycle = &note.metadata.lifecycle;
        if lifecycle.marked_for_deletion_at.is_some() {
            if lifecycle.merged_into.is_some() {
                return ImportedNoteReviewState::MergedIntoAnotherNote;
            }
            return ImportedNoteReviewState::Trashed;
        }
        if note.is_sorted() {
            return ImportedNoteReviewState::PlacedInBook;
        }
        if lifecycle.reference_only {
            return ImportedNoteReviewState::KeptAsReference;
        }
        ImportedNoteReviewState::AwaitingReview
    }
}

/// Reviewed notes of one batch, by how they were reviewed (sums to `reviewed_count`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ImportBatchReviewedCounts {
    pub placed_in_book: usize,
    pub kept_as_reference: usize,
    pub merged_into_another_note: usize,
    pub trashed: usize,
}

/// One import batch and its review progress.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ImportBatchSummary {
    pub id: String,
    /// The batch's label (usually the file name); empty when the import had none.
    pub label: String,
    /// When the batch's first note was imported (a retry of a part-way import keeps the batch but
    /// stamps a later time on the notes it saves).
    pub imported_at: Option<DateTime<Utc>>,
    /// Notes of the batch that still exist and are in the default views, trashed ones included.
    pub total_count: usize,
    pub reviewed_count: usize,
    pub reviewed: ImportBatchReviewedCounts,
    /// Notes awaiting review that have no category.
    pub uncategorized_count: usize,
    /// Notes awaiting review whose wording is mostly found in another note (lexical check, see
    /// [`SearchCorpusCache::possible_repeat_ulids`]), as note ids, in no particular order.
    pub possible_repeat_note_ids: Vec<String>,
}

impl ImportBatchSummary {
    fn new(id: &str) -> ImportBatchSummary {
        ImportBatchSummary {
            id: id.to_string(),
            label: String::new(),
            imported_at: None,
            total_count: 0,
            reviewed_count: 0,
            reviewed: ImportBatchReviewedCounts::default(),
            uncategorized_count: 0,
            possible_repeat_note_ids: Vec::new(),
        }
    }

    fn count_note(&mut self, note: &Note, possible_repeat_ulids: &HashSet<String>) {
        if let Some(batch) = &note.metadata.origin.import_batch {
            if self.label.is_empty() {
                self.label = batch.label.trim().to_string();
            }
            if let Some(imported_at) = batch.imported_at {
                self.imported_at = Some(
                    self.imported_at
                        .map_or(imported_at, |known| known.min(imported_at)),
                );
            }
        }
        self.total_count += 1;
        let reviewed = &mut self.reviewed;
        match ImportedNoteReviewState::of(note) {
            ImportedNoteReviewState::MergedIntoAnotherNote => {
                reviewed.merged_into_another_note += 1
            }
            ImportedNoteReviewState::Trashed => reviewed.trashed += 1,
            ImportedNoteReviewState::PlacedInBook => reviewed.placed_in_book += 1,
            ImportedNoteReviewState::KeptAsReference => reviewed.kept_as_reference += 1,
            ImportedNoteReviewState::AwaitingReview => {
                if note.categories.is_empty() {
                    self.uncategorized_count += 1;
                }
                if possible_repeat_ulids.contains(note.id.ulid()) {
                    self.possible_repeat_note_ids.push(note.id.to_string());
                }
                return;
            }
        }
        self.reviewed_count += 1;
    }
}

/// The batch a note belongs to, if it is one the review counts (see the module docs).
fn counted_batch_id<'a>(
    note: &'a Note,
    category_privacy: &CategoryPrivacyFlags,
) -> Option<&'a str> {
    let batch_id = note.metadata.origin.import_batch.as_ref()?.id.as_str();
    if batch_id.is_empty() {
        return None;
    }
    let in_default_views = category_privacy.note_matches_visibility(note, NoteVisibility::Active)
        || category_privacy.note_matches_visibility(note, NoteVisibility::Trash);
    in_default_views.then_some(batch_id)
}

/// Every batch among `notes`, newest import first (undated batches last, then by id).
/// `possible_repeat_ulids` names the notes (by ulid) whose wording repeats another note.
pub fn summarize_import_batches(
    notes: &[Note],
    category_privacy: &CategoryPrivacyFlags,
    possible_repeat_ulids: &HashSet<String>,
) -> Vec<ImportBatchSummary> {
    let mut batches: BTreeMap<&str, ImportBatchSummary> = BTreeMap::new();
    for note in notes {
        let Some(batch_id) = counted_batch_id(note, category_privacy) else {
            continue;
        };
        batches
            .entry(batch_id)
            .or_insert_with(|| ImportBatchSummary::new(batch_id))
            .count_note(note, possible_repeat_ulids);
    }
    let mut summaries: Vec<ImportBatchSummary> = batches.into_values().collect();
    for summary in &mut summaries {
        summary.possible_repeat_note_ids.sort();
    }
    summaries.sort_by(|left, right| {
        right
            .imported_at
            .cmp(&left.imported_at)
            .then_with(|| right.id.cmp(&left.id))
    });
    summaries
}

/// [`summarize_import_batches`] for the open book, with possible repeats from the search cache.
pub fn import_batches(
    book: &Book,
    search_cache: &SearchCorpusCache,
) -> CoreResult<Vec<ImportBatchSummary>> {
    let category_privacy = category_privacy_flags(book)?;
    let notes = book.store.read_all_notes()?;
    let awaiting_review_ulids: Vec<&str> = notes
        .iter()
        .filter(|note| counted_batch_id(note, &category_privacy).is_some())
        .filter(|note| ImportedNoteReviewState::of(note) == ImportedNoteReviewState::AwaitingReview)
        .map(|note| note.id.ulid())
        .collect();
    let possible_repeat_ulids = if awaiting_review_ulids.is_empty() {
        HashSet::new()
    } else {
        search_cache.possible_repeat_ulids(book, &awaiting_review_ulids)?
    };
    Ok(summarize_import_batches(
        &notes,
        &category_privacy,
        &possible_repeat_ulids,
    ))
}

#[cfg(test)]
#[path = "import_batches_tests.rs"]
mod tests;
