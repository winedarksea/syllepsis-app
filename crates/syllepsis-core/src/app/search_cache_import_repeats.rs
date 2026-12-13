//! "Possible repeats" for import review: imported notes whose wording is mostly found in another
//! note of the book. Lexical only (the overlap shingle index the cache already keeps), so it costs
//! no embedding and is the same signal the import preview's duplicate hint uses for wording:
//! `import_duplicates.minimum_lexical_containment` of the note's informative shingles.
//!
//! Only notes in the gated search corpus take part, on either side: a hidden, search-excluded or
//! PIN-locked note is never flagged and never makes another note a repeat.

use std::collections::HashSet;

use super::SearchCorpusCache;
use crate::error::CoreResult;
use crate::search::shingles::ShingleIndex;
use crate::storage::Book;

/// Thresholds for one repeat check, from the book's config.
struct RepeatThresholds {
    minimum_sampled_shingles: usize,
    minimum_shared_shingles: usize,
    minimum_lexical_containment: f32,
}

fn note_repeats_another(
    shingles: &ShingleIndex,
    note_ulid: &str,
    thresholds: &RepeatThresholds,
) -> bool {
    shingles
        .co_posting_counts(note_ulid)
        .into_iter()
        .filter(|(_, shared)| *shared >= thresholds.minimum_shared_shingles.max(1))
        .any(|(other_ulid, _)| {
            shingles.containment(note_ulid, other_ulid, thresholds.minimum_sampled_shingles)
                >= thresholds.minimum_lexical_containment
        })
}

impl SearchCorpusCache {
    /// Of `note_ulids`, those whose text another note largely contains. The shingle index is
    /// taken under the cache lock and read after it is released.
    pub fn possible_repeat_ulids(
        &self,
        book: &Book,
        note_ulids: &[&str],
    ) -> CoreResult<HashSet<String>> {
        let overlap_cfg = book.config.overlap.clone();
        let thresholds = RepeatThresholds {
            minimum_sampled_shingles: overlap_cfg.minimum_sampled_shingles,
            minimum_shared_shingles: overlap_cfg.minimum_shared_shingles,
            minimum_lexical_containment: book.config.import_duplicates.minimum_lexical_containment,
        };
        let shingles = {
            let mut state = self.refreshed_state(book)?;
            let cached = state
                .cached
                .as_mut()
                .expect("refreshed state holds a corpus");
            let corpus_snapshot = std::sync::Arc::clone(&cached.snapshot);
            cached
                .overlap
                .ensure_shingles(corpus_snapshot.engine().semantic_corpus(), &overlap_cfg)
        };
        Ok(note_ulids
            .iter()
            .filter(|ulid| shingles.contains_note(ulid))
            .filter(|ulid| note_repeats_another(&shingles, ulid, &thresholds))
            .map(|ulid| ulid.to_string())
            .collect())
    }
}

#[cfg(test)]
#[path = "search_cache_import_repeats_tests.rs"]
mod tests;
