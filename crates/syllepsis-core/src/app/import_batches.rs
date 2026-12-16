//! Import review progress: every import batch (`metadata.origin.import_batch`) with how far the
//! user got reviewing it. Nothing here is stored: "reviewed" is read from each note's current
//! state, so placing, keeping as reference, merging or trashing a note anywhere in the app counts,
//! and undoing it (restore from trash, unplace) un-counts it, with no counter to drift.
//!
//! A note is reviewed when it is placed in the book, kept as reference, merged into another note,
//! or in the trash. Notes outside the default views (hidden, archived, hidden by a category) are
//! left out of every count, matching the Notebox list they would otherwise be missing from. A
//! note the trash purge deleted is gone, and so leaves its batch's total.

use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::app::search::category_privacy_flags;
use crate::app::search_cache::{RepeatedNotePair, SearchCorpusCache};
use crate::error::CoreResult;
use crate::id::NoteId;
use crate::model::{Note, NoteVisibility};
use crate::search::wording_difference::{compare_wording, WordingDifference, WordingRelation};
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

/// Repeats per import whose wording is compared: it is the costly part, and the list shows a few
/// at a time. The rest are still listed and compared when opened.
const MAX_REPEATS_WITH_WORDING: usize = 60;

/// An imported note and the note that already holds its wording: one pair to decide about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct PossibleRepeat {
    pub note_id: String,
    pub match_note_id: String,
    pub match_title: String,
    /// The label of the import the matching note came from; `None` for one written here.
    pub match_import_label: Option<String>,
    /// The matching note is awaiting review in this import too and repeats this one in turn, so
    /// this entry stands for both.
    pub match_is_same_pair: bool,
    /// How the wordings relate; `None` past [`MAX_REPEATS_WITH_WORDING`].
    pub relation: Option<WordingRelation>,
    /// The difference to name on one line (`own_text` is this note's).
    pub difference: Option<WordingDifference>,
}

impl PossibleRepeat {
    fn of(pair: &RepeatedNotePair) -> PossibleRepeat {
        let import = pair.holder.metadata.origin.import_batch.as_ref();
        PossibleRepeat {
            note_id: pair.repeat.id.to_string(),
            match_note_id: pair.holder.id.to_string(),
            match_title: pair.holder.title.clone(),
            match_import_label: import.map(|batch| batch.label.trim().to_string()),
            match_is_same_pair: false,
            relation: None,
            difference: None,
        }
    }

    fn describe_wording(&mut self, repeated_pairs: &HashMap<String, RepeatedNotePair>) {
        let pair = NoteId::parse(&self.note_id)
            .ok()
            .and_then(|id| repeated_pairs.get(id.ulid()));
        if let Some(pair) = pair {
            let comparison = compare_wording(&pair.repeat.body, &pair.holder.body);
            self.difference = comparison.most_telling_difference().cloned();
            self.relation = Some(comparison.relation);
        }
    }
}

/// Two imported notes that repeat each other are one decision, so the later entry is dropped and
/// the earlier one says it stands for both. Sorted by note id.
fn each_pair_once(mut repeats: Vec<PossibleRepeat>) -> Vec<PossibleRepeat> {
    repeats.sort_by(|left, right| left.note_id.cmp(&right.note_id));
    let match_of: HashMap<String, String> = repeats
        .iter()
        .map(|repeat| (repeat.note_id.clone(), repeat.match_note_id.clone()))
        .collect();
    repeats.retain_mut(|repeat| {
        repeat.match_is_same_pair = match_of.get(&repeat.match_note_id) == Some(&repeat.note_id);
        !repeat.match_is_same_pair || repeat.note_id < repeat.match_note_id
    });
    repeats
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
    /// [`SearchCorpusCache::possible_repeats`]), each pair once, by note id.
    pub possible_repeats: Vec<PossibleRepeat>,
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
            possible_repeats: Vec::new(),
        }
    }

    fn count_note(&mut self, note: &Note, repeated_pairs: &HashMap<String, RepeatedNotePair>) {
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
                if let Some(pair) = repeated_pairs.get(note.id.ulid()) {
                    self.possible_repeats.push(PossibleRepeat::of(pair));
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
/// `repeated_pairs` holds the notes (by ulid) whose wording repeats another note.
pub fn summarize_import_batches(
    notes: &[Note],
    category_privacy: &CategoryPrivacyFlags,
    repeated_pairs: &HashMap<String, RepeatedNotePair>,
) -> Vec<ImportBatchSummary> {
    let mut batches: BTreeMap<&str, ImportBatchSummary> = BTreeMap::new();
    for note in notes {
        let Some(batch_id) = counted_batch_id(note, category_privacy) else {
            continue;
        };
        batches
            .entry(batch_id)
            .or_insert_with(|| ImportBatchSummary::new(batch_id))
            .count_note(note, repeated_pairs);
    }
    let mut summaries: Vec<ImportBatchSummary> = batches.into_values().collect();
    for summary in &mut summaries {
        summary.possible_repeats = each_pair_once(std::mem::take(&mut summary.possible_repeats));
        for repeat in summary
            .possible_repeats
            .iter_mut()
            .take(MAX_REPEATS_WITH_WORDING)
        {
            repeat.describe_wording(repeated_pairs);
        }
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
    let repeated_pairs = if awaiting_review_ulids.is_empty() {
        HashMap::new()
    } else {
        search_cache.possible_repeats(book, &awaiting_review_ulids)?
    };
    Ok(summarize_import_batches(
        &notes,
        &category_privacy,
        &repeated_pairs,
    ))
}

#[cfg(test)]
#[path = "import_batches_tests.rs"]
mod tests;
