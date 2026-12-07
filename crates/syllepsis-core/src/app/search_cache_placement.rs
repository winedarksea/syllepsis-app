//! Placement suggestions on the cached corpus: [`SearchCorpusCache::prepare_placement_suggestions`]
//! takes snapshots under the cache lock, [`PlacementSuggestionJob::run`] scores with no lock held
//! (like the overlap query), and [`CorpusMembership::retain_in_placement_suggestions`] drops
//! anything that became gated while it ran.
//!
//! The book position index (needed after any note change) is built inside the unlocked run, and
//! handed back with [`SearchCorpusCache::keep_placement_positions`] for later queries.

use std::collections::HashMap;
use std::sync::Arc;

use super::overlap::BookPositions;
use super::{CachedSearchEngine, CorpusMembership, SearchCorpusCache};
use crate::app::commands::placement_suggestions::{
    rank_placement_suggestions, PlacementRankingInputs, PlacementSuggestions,
};
use crate::config::PlacementConfig;
use crate::error::{CoreError, CoreResult};
use crate::model::Category;
use crate::search::CategoryPrivacyFlags;
use crate::sort::BookPositionIndex;
use crate::storage::{Book, NoteStore};

pub struct PlacementSuggestionJob {
    snapshot: Arc<CachedSearchEngine>,
    positions: BookPositions,
    /// Set when `run` built the positions, for the cache to keep.
    built_positions: Option<Arc<BookPositionIndex>>,
    successor_ulids_by_prior_ulid: HashMap<String, Vec<String>>,
    suggestible_categories: Vec<Category>,
    cfg: PlacementConfig,
    note_ids: Vec<String>,
}

impl PlacementSuggestionJob {
    pub fn run(&mut self) -> Vec<PlacementSuggestions> {
        let positions = self.resolved_positions();
        let inputs = PlacementRankingInputs {
            corpus: self.snapshot.engine().semantic_corpus(),
            positions: &positions,
            successor_ulids_by_prior_ulid: &self.successor_ulids_by_prior_ulid,
            suggestible_categories: &self.suggestible_categories,
            cfg: &self.cfg,
        };
        rank_placement_suggestions(&inputs, &self.note_ids)
    }

    fn resolved_positions(&mut self) -> Arc<BookPositionIndex> {
        let positions = match &mut self.positions {
            BookPositions::Ready(positions) => return Arc::clone(positions),
            BookPositions::ToBuild(inputs) => Arc::new((*std::mem::take(inputs)).build()),
        };
        self.positions = BookPositions::Ready(Arc::clone(&positions));
        self.built_positions = Some(Arc::clone(&positions));
        positions
    }
}

impl SearchCorpusCache {
    /// Refresh, then take what placement suggestions for `note_ids` need. Run the job unlocked.
    pub fn prepare_placement_suggestions(
        &self,
        book: &Book,
        note_ids: &[String],
    ) -> CoreResult<PlacementSuggestionJob> {
        let note_limit = book.config.placement.suggestion_batch_note_limit;
        if note_ids.len() > note_limit {
            return Err(CoreError::InvalidBook(format!(
                "asked for placement suggestions for {} notes at once; the limit is {note_limit}",
                note_ids.len()
            )));
        }
        let mut state = self.refreshed_state(book)?;
        let cached = state
            .cached
            .as_mut()
            .expect("refreshed state holds a corpus");
        let snapshot = Arc::clone(&cached.snapshot);
        let category_privacy = cached.category_privacy.clone();
        let positions = cached
            .overlap
            .positions_or_inputs(book, &category_privacy)?;
        let successor_ulids_by_prior_ulid = cached.overlap.successor_ulids_by_prior_ulid();
        drop(state);
        let suggestible_categories = suggestible_categories(book, &category_privacy)?;
        Ok(PlacementSuggestionJob {
            snapshot,
            positions,
            built_positions: None,
            successor_ulids_by_prior_ulid,
            suggestible_categories,
            cfg: book.config.placement.clone(),
            note_ids: note_ids.to_vec(),
        })
    }
}

impl SearchCorpusCache {
    /// Keep the positions a finished job built, if the cache still holds the corpus it ran on.
    pub fn keep_placement_positions(&self, job: &PlacementSuggestionJob) {
        let Some(positions) = &job.built_positions else {
            return;
        };
        let mut state = self.lock_state();
        if let Some(cached) = state.cached.as_mut() {
            if Arc::ptr_eq(&cached.snapshot, &job.snapshot) {
                cached.overlap.keep_positions(Arc::clone(positions));
            }
        }
    }
}

/// A category the API may not name (hidden, hiding its notes, or excluded from search) is never
/// suggested: tagging a note with it would hide or exclude the note as a side effect.
fn suggestible_categories(
    book: &Book,
    category_privacy: &CategoryPrivacyFlags,
) -> CoreResult<Vec<Category>> {
    Ok(book
        .store
        .categories()?
        .into_iter()
        .filter(|category| !category_privacy.withholds_category_from_api(&category.name))
        .collect())
}

impl CorpusMembership {
    /// After an unlocked job: nothing for a requested note that left the corpus, no anchor that
    /// left it, and no category that became withheld (`category_privacy` read under the lock now).
    pub fn retain_in_placement_suggestions(
        &self,
        suggestions: Vec<PlacementSuggestions>,
        category_privacy: &CategoryPrivacyFlags,
    ) -> Vec<PlacementSuggestions> {
        suggestions
            .into_iter()
            .map(|mut entry| {
                if !self.contains(&entry.note_id) {
                    entry.anchors.clear();
                    entry.category = None;
                    return entry;
                }
                entry
                    .anchors
                    .retain(|anchor| self.contains(&anchor.note_id));
                if entry.category.as_ref().is_some_and(|category| {
                    category_privacy.withholds_category_from_api(&category.name)
                }) {
                    entry.category = None;
                }
                entry
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "search_cache_placement_tests.rs"]
mod tests;
