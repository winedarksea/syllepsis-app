//! Overlap state kept alongside the cached corpus: the [`ShingleIndex`], the whole-book
//! [`OverlapScan`] and the [`BookPositionIndex`]. All three follow the corpus note by note, so an
//! overlap query after a save costs one note's update, not a rebuild.
//!
//! Privacy: shingles are built only from corpus notes (the gated `Active` search corpus), so a
//! gated note can never be a candidate or have its text matched. The book order keeps every
//! note's prior and visibility (no text) because bridging over removed notes needs them; it only
//! ever yields positions of book-view notes, and hidden categories stay out of chapter paths.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use super::{NoteReread, SearchCorpusCache};
use crate::config::OverlapConfig;
use crate::error::CoreResult;
use crate::model::{Note, NoteVisibility};
use crate::search::overlap::{overlap_candidates, OverlapCandidate};
use crate::search::overlap_context::OverlapContext;
use crate::search::overlap_scan::OverlapScan;
use crate::search::shingles::{ShingleIndex, ShingleSettings};
use crate::search::{
    CategoryPrivacyFlags, DuplicateKind, DuplicatePair, EmbeddingDiagnostics, SemanticCorpus,
};
use crate::sort::BookPositionIndex;
use crate::storage::{Book, NoteStore};

/// A note reduced to what the book order needs: id, prior and lifecycle, with no text.
struct BookOrderNote {
    note: Note,
    in_book_view: bool,
}

impl BookOrderNote {
    fn new(note: &Note, category_privacy: &CategoryPrivacyFlags) -> BookOrderNote {
        let mut stripped = note.clone();
        stripped.title.clear();
        stripped.summary.clear();
        stripped.body.clear();
        BookOrderNote {
            note: stripped,
            in_book_view: category_privacy.note_matches_visibility(note, NoteVisibility::Active),
        }
    }
}

pub(super) struct OverlapCacheEntry {
    /// Every note in the store, by ulid.
    book_order_notes: HashMap<String, BookOrderNote>,
    /// Built on the first overlap request, then updated per changed note.
    shingles: Option<ShingleIndex>,
    /// Built on the first diagnostics request, then updated per changed note.
    scan: Option<OverlapScan>,
    notes_changed_since_scan: BTreeSet<String>,
    /// Rebuilt from `book_order_notes` (in memory) after any note change.
    positions: Option<BookPositionIndex>,
}

impl OverlapCacheEntry {
    pub(super) fn from_all_notes(
        all_notes: &[Note],
        category_privacy: &CategoryPrivacyFlags,
    ) -> OverlapCacheEntry {
        OverlapCacheEntry {
            book_order_notes: all_notes
                .iter()
                .map(|note| {
                    (
                        note.id.ulid().to_string(),
                        BookOrderNote::new(note, category_privacy),
                    )
                })
                .collect(),
            shingles: None,
            scan: None,
            notes_changed_since_scan: BTreeSet::new(),
            positions: None,
        }
    }

    /// Follow a per-note corpus refresh: `corpus` is the refreshed corpus.
    pub(super) fn apply_note_changes(
        &mut self,
        rereads: &[NoteReread],
        corpus: &SemanticCorpus,
        category_privacy: &CategoryPrivacyFlags,
    ) {
        for (note_ulid, reread) in rereads {
            match reread {
                Some(note) => {
                    self.book_order_notes.insert(
                        note_ulid.clone(),
                        BookOrderNote::new(note, category_privacy),
                    );
                }
                None => {
                    self.book_order_notes.remove(note_ulid);
                }
            }
            self.notes_changed_since_scan.insert(note_ulid.clone());
        }
        if let Some(shingles) = self.shingles.as_mut() {
            let changed: HashSet<&str> = rereads.iter().map(|(ulid, _)| ulid.as_str()).collect();
            for (note_ulid, _) in rereads {
                shingles.remove_note(note_ulid);
            }
            for note in corpus.notes() {
                if changed.contains(note.id.ulid()) {
                    shingles.upsert_note(note.id.ulid(), &note.body);
                }
            }
        }
        self.positions = None;
    }

    #[cfg(test)]
    pub(super) fn has_cached_scan_and_shingles(&self) -> bool {
        self.scan.is_some() && self.shingles.is_some() && self.notes_changed_since_scan.is_empty()
    }

    fn ensure_shingles(&mut self, corpus: &SemanticCorpus, cfg: &OverlapConfig) {
        if self.shingles.is_none() {
            self.shingles = Some(ShingleIndex::build(
                ShingleSettings::from_config(cfg),
                corpus
                    .notes()
                    .iter()
                    .map(|note| (note.id.ulid(), note.body.as_str())),
            ));
        }
    }

    fn ensure_positions(
        &mut self,
        book: &Book,
        category_privacy: &CategoryPrivacyFlags,
    ) -> CoreResult<()> {
        if self.positions.is_some() {
            return Ok(());
        }
        let mut book_view_notes = Vec::new();
        let mut removed_notes = Vec::new();
        for entry in self.book_order_notes.values() {
            if entry.in_book_view {
                book_view_notes.push(entry.note.clone());
            } else {
                removed_notes.push(entry.note.clone());
            }
        }
        let categories = book.store.categories()?;
        self.positions = Some(BookPositionIndex::build(
            book_view_notes,
            &removed_notes,
            categories,
            |name| category_privacy.hides_category(name),
        ));
        Ok(())
    }
}

impl SearchCorpusCache {
    /// Notes in the cached `Active` corpus that overlap `note_id` (see
    /// [`crate::search::overlap`]). Empty for a note outside the corpus.
    pub fn overlap_candidates(
        &self,
        book: &Book,
        note_id: &str,
    ) -> CoreResult<Vec<OverlapCandidate>> {
        let mut state = self.refreshed_state(book)?;
        let cached = state
            .cached
            .as_mut()
            .expect("refreshed state holds a corpus");
        let snapshot = Arc::clone(&cached.snapshot);
        let corpus = snapshot.engine().semantic_corpus();
        if corpus.index_of(note_id).is_none() {
            return Ok(Vec::new());
        }
        let cfg = &book.config.overlap;
        let entry = &mut cached.overlap;
        entry.ensure_shingles(corpus, cfg);
        entry.ensure_positions(book, &cached.category_privacy)?;
        let shingles = entry.shingles.as_ref().expect("shingles were just built");
        let positions = entry.positions.as_ref().expect("positions were just built");
        let context = OverlapContext::new(corpus, shingles, cfg);
        Ok(overlap_candidates(&context, positions, note_id))
    }

    /// The embedding health report plus containment pairs from the overlap scan. A pair that is
    /// already a near-duplicate is listed once, as a near-duplicate.
    pub fn embedding_diagnostics(&self, book: &Book) -> CoreResult<EmbeddingDiagnostics> {
        let mut state = self.refreshed_state(book)?;
        let cached = state
            .cached
            .as_mut()
            .expect("refreshed state holds a corpus");
        let snapshot = Arc::clone(&cached.snapshot);
        let engine = snapshot.engine();
        let corpus = engine.semantic_corpus();
        let cfg = &book.config.overlap;
        let entry = &mut cached.overlap;
        entry.ensure_shingles(corpus, cfg);
        let shingles = entry.shingles.as_ref().expect("shingles were just built");
        let context = OverlapContext::new(corpus, shingles, cfg);
        match entry.scan.as_mut() {
            None => entry.scan = Some(OverlapScan::full(&context)),
            Some(scan) => scan.refresh_notes(&context, &entry.notes_changed_since_scan),
        }
        entry.notes_changed_since_scan.clear();
        let scan = entry.scan.as_ref().expect("scan was just built");

        let mut diagnostics = engine.diagnostics();
        let near_duplicate_ulids: HashSet<(String, String)> = diagnostics
            .duplicates
            .iter()
            .map(|pair| ordered_ulids(&pair.a_id, &pair.b_id))
            .collect();
        for pair in scan.pairs() {
            if near_duplicate_ulids.contains(&(pair.a_ulid.clone(), pair.b_ulid.clone())) {
                continue;
            }
            let (Some(a_index), Some(b_index)) = (
                context.index_by_ulid.get(pair.a_ulid.as_str()),
                context.index_by_ulid.get(pair.b_ulid.as_str()),
            ) else {
                continue;
            };
            let a_note = &corpus.notes()[*a_index];
            let b_note = &corpus.notes()[*b_index];
            diagnostics.duplicates.push(DuplicatePair {
                a_id: a_note.id.to_string(),
                a_title: a_note.title.clone(),
                b_id: b_note.id.to_string(),
                b_title: b_note.title.clone(),
                similarity: pair.centroid_similarity,
                kind: DuplicateKind::Containment,
                score: pair.score,
                direction: pair.direction,
            });
        }
        diagnostics.duplicates.sort_by(|left, right| {
            right
                .score
                .total_cmp(&left.score)
                .then_with(|| left.a_id.cmp(&right.a_id))
                .then_with(|| left.b_id.cmp(&right.b_id))
        });
        Ok(diagnostics)
    }
}

/// The two notes' ulids, lower first, from full note id strings.
fn ordered_ulids(left_id: &str, right_id: &str) -> (String, String) {
    let ulid_of = |id: &str| {
        crate::id::NoteId::parse(id)
            .map(|parsed| parsed.ulid().to_string())
            .unwrap_or_else(|_| id.to_string())
    };
    let (left, right) = (ulid_of(left_id), ulid_of(right_id));
    if left <= right {
        (left, right)
    } else {
        (right, left)
    }
}

#[cfg(test)]
#[path = "search_cache_overlap_tests.rs"]
mod tests;
