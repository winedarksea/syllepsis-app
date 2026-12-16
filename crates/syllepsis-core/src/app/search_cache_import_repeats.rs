//! "Possible repeats" for import review: imported notes whose wording is mostly found in another
//! note of the book. Lexical only (the overlap shingle index the cache already keeps), so it costs
//! no embedding and is the same signal the import preview's duplicate hint uses for wording:
//! `import_duplicates.minimum_lexical_containment` of the note's informative shingles.
//!
//! Only notes in the gated search corpus take part, on either side: a hidden, search-excluded or
//! PIN-locked note is never flagged and never makes another note a repeat.

use std::collections::HashMap;
use std::sync::Arc;

use super::SearchCorpusCache;
use crate::error::CoreResult;
use crate::model::Note;
use crate::search::shingles::ShingleIndex;
use crate::storage::Book;

/// Thresholds for one repeat check, from the book's config.
struct RepeatThresholds {
    minimum_sampled_shingles: usize,
    minimum_shared_shingles: usize,
    minimum_lexical_containment: f32,
}

/// A note and the one that holds most of its wording, both as the search corpus has them.
pub struct RepeatedNotePair {
    pub repeat: Arc<Note>,
    pub holder: Arc<Note>,
}

/// The note holding the largest share of `note_ulid`'s wording, when that share makes it a repeat.
fn holder_of<'index>(
    shingles: &'index ShingleIndex,
    note_ulid: &str,
    thresholds: &RepeatThresholds,
) -> Option<&'index str> {
    shingles
        .co_posting_counts(note_ulid)
        .into_iter()
        .filter(|(_, shared)| *shared >= thresholds.minimum_shared_shingles.max(1))
        .map(|(other_ulid, _)| {
            let share =
                shingles.containment(note_ulid, other_ulid, thresholds.minimum_sampled_shingles);
            (share, other_ulid)
        })
        .filter(|(share, _)| *share >= thresholds.minimum_lexical_containment)
        // Equal shares go to the older note, so the answer does not change between scans.
        .max_by(|left, right| left.0.total_cmp(&right.0).then(right.1.cmp(left.1)))
        .map(|(_, other_ulid)| other_ulid)
}

impl SearchCorpusCache {
    /// Of `note_ulids`, those whose text another note largely contains, by ulid, with that note.
    /// The shingle index is taken under the cache lock and read after it is released.
    pub fn possible_repeats(
        &self,
        book: &Book,
        note_ulids: &[&str],
    ) -> CoreResult<HashMap<String, RepeatedNotePair>> {
        let overlap_cfg = book.config.overlap.clone();
        let thresholds = RepeatThresholds {
            minimum_sampled_shingles: overlap_cfg.minimum_sampled_shingles,
            minimum_shared_shingles: overlap_cfg.minimum_shared_shingles,
            minimum_lexical_containment: book.config.import_duplicates.minimum_lexical_containment,
        };
        let (corpus_snapshot, shingles) = {
            let mut state = self.refreshed_state(book)?;
            let cached = state
                .cached
                .as_mut()
                .expect("refreshed state holds a corpus");
            let corpus_snapshot = std::sync::Arc::clone(&cached.snapshot);
            let shingles = cached
                .overlap
                .ensure_shingles(corpus_snapshot.engine().semantic_corpus(), &overlap_cfg);
            (corpus_snapshot, shingles)
        };
        let holders: HashMap<&str, &str> = note_ulids
            .iter()
            .filter(|ulid| shingles.contains_note(ulid))
            .filter_map(|ulid| Some((*ulid, holder_of(&shingles, ulid, &thresholds)?)))
            .collect();
        if holders.is_empty() {
            return Ok(HashMap::new());
        }
        let notes_by_ulid: HashMap<&str, &Arc<Note>> = corpus_snapshot
            .engine()
            .semantic_corpus()
            .notes()
            .iter()
            .map(|note| (note.id.ulid(), note))
            .collect();
        Ok(holders
            .into_iter()
            .filter_map(|(repeat_ulid, holder_ulid)| {
                let pair = RepeatedNotePair {
                    repeat: Arc::clone(notes_by_ulid.get(repeat_ulid)?),
                    holder: Arc::clone(notes_by_ulid.get(holder_ulid)?),
                };
                Some((repeat_ulid.to_string(), pair))
            })
            .collect())
    }
}

#[cfg(test)]
#[path = "search_cache_import_repeats_tests.rs"]
mod tests;
