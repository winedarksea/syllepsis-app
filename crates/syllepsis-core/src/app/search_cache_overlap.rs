//! Overlap state kept alongside the cached corpus: the [`ShingleIndex`], the whole-book
//! [`OverlapScan`] and the [`BookPositionIndex`]. All three follow the corpus note by note, so an
//! overlap query after a save costs one note's update, not a rebuild.
//!
//! The cache mutex is held only to refresh and to take `Arc`s of what a query needs; the scoring
//! and the scan run unlocked on those snapshots ([`OverlapQueryJob`], [`DiagnosticsJob`] in
//! `search_cache_overlap_jobs.rs`), so search and related notes never wait behind a scan.
//!
//! Privacy: shingles are built only from corpus notes (the gated `Active` search corpus), so a
//! gated note can never be a candidate or have its text matched. The book order keeps every
//! note's prior and visibility (no text) because bridging over removed notes needs them; it only
//! ever yields positions of book-view notes, and hidden categories stay out of chapter paths.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use super::{NoteReread, SearchCorpusCache};
use crate::app::commands::prior_note_target;
use crate::config::OverlapConfig;
use crate::error::CoreResult;
use crate::id::NoteId;
use crate::model::{Note, NoteVisibility};
use crate::search::overlap_scan::OverlapScan;
use crate::search::shingles::{ShingleIndex, ShingleSettings};
use crate::search::{CategoryPrivacyFlags, SemanticCorpus};
use crate::sort::BookPositionIndex;
use crate::storage::{Book, NoteStore};

pub use jobs::{CorpusMembership, DiagnosticsJob, OverlapQueryJob};

#[path = "search_cache_overlap_jobs.rs"]
mod jobs;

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
    /// Built on the first overlap request, then updated per changed note (copied on write while
    /// an unlocked job still holds the previous one).
    shingles: Option<Arc<ShingleIndex>>,
    /// Built on the first diagnostics request, then updated per changed note.
    scan: Option<OverlapScan>,
    notes_changed_since_scan: BTreeSet<String>,
    /// Rebuilt from `book_order_notes` (in memory) after any note change.
    positions: Option<Arc<BookPositionIndex>>,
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
        cfg: &OverlapConfig,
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
            let shingles = Arc::make_mut(shingles);
            let changed: HashSet<&str> = rereads.iter().map(|(ulid, _)| ulid.as_str()).collect();
            let mut crossed_frequency_cap: Vec<u64> = Vec::new();
            for (note_ulid, _) in rereads {
                crossed_frequency_cap.extend(shingles.remove_note(note_ulid));
            }
            for note in corpus.notes() {
                if changed.contains(note.id.ulid()) {
                    crossed_frequency_cap.extend(shingles.upsert_note(note.id.ulid(), &note.body));
                }
            }
            if self.scan.is_some() {
                match holders_of_crossed_shingles(shingles, crossed_frequency_cap, cfg) {
                    Some(holders) => self.notes_changed_since_scan.extend(holders),
                    None => {
                        self.scan = None;
                        self.notes_changed_since_scan.clear();
                    }
                }
            }
        }
        self.positions = None;
    }

    /// Note ulid → ulids of the notes whose stored `prior` names it, over every note in the store
    /// (removed ones included), for finding a note's descendants.
    pub(super) fn successor_ulids_by_prior_ulid(&self) -> HashMap<String, Vec<String>> {
        let mut successors: HashMap<String, Vec<String>> = HashMap::new();
        for (note_ulid, entry) in &self.book_order_notes {
            if let Some(prior_ulid) = prior_note_target(&entry.note).map(NoteId::ulid) {
                successors
                    .entry(prior_ulid.to_string())
                    .or_default()
                    .push(note_ulid.clone());
            }
        }
        successors
    }

    #[cfg(test)]
    pub(super) fn has_cached_positions(&self) -> bool {
        self.positions.is_some()
    }

    #[cfg(test)]
    pub(super) fn has_cached_scan_and_shingles(&self) -> bool {
        self.scan.is_some() && self.shingles.is_some() && self.notes_changed_since_scan.is_empty()
    }

    pub(super) fn ensure_shingles(
        &mut self,
        corpus: &SemanticCorpus,
        cfg: &OverlapConfig,
    ) -> Arc<ShingleIndex> {
        let shingles = self.shingles.get_or_insert_with(|| {
            Arc::new(ShingleIndex::build(
                ShingleSettings::from_config(cfg),
                corpus
                    .notes()
                    .iter()
                    .map(|note| (note.id.ulid(), note.body.as_str())),
            ))
        });
        Arc::clone(shingles)
    }

    pub(super) fn ensure_positions(
        &mut self,
        book: &Book,
        category_privacy: &CategoryPrivacyFlags,
    ) -> CoreResult<Arc<BookPositionIndex>> {
        match self.positions_or_inputs(book, category_privacy)? {
            BookPositions::Ready(positions) => Ok(positions),
            BookPositions::ToBuild(inputs) => {
                let positions = Arc::new((*inputs).build());
                self.positions = Some(Arc::clone(&positions));
                Ok(positions)
            }
        }
    }

    /// The cached positions, or what building them needs (copied out, so the build can run with
    /// no lock held; hand the result back with [`keep_positions`](Self::keep_positions)).
    pub(super) fn positions_or_inputs(
        &self,
        book: &Book,
        category_privacy: &CategoryPrivacyFlags,
    ) -> CoreResult<BookPositions> {
        if let Some(positions) = &self.positions {
            return Ok(BookPositions::Ready(Arc::clone(positions)));
        }
        let mut inputs = BookPositionInputs {
            category_privacy: category_privacy.clone(),
            categories: book.store.categories()?,
            ..BookPositionInputs::default()
        };
        for entry in self.book_order_notes.values() {
            if entry.in_book_view {
                inputs.book_view_notes.push(entry.note.clone());
            } else {
                inputs.removed_notes.push(entry.note.clone());
            }
        }
        Ok(BookPositions::ToBuild(Box::new(inputs)))
    }

    /// Keep positions built off-lock. Callers check first that the corpus they were built for is
    /// still the cached one (any note change replaces the snapshot and clears the positions).
    pub(super) fn keep_positions(&mut self, positions: Arc<BookPositionIndex>) {
        if self.positions.is_none() {
            self.positions = Some(positions);
        }
    }
}

/// Book positions, cached or still to build.
pub(super) enum BookPositions {
    Ready(Arc<BookPositionIndex>),
    // Boxed: the inputs are large and the cached `Ready` case is the common one.
    ToBuild(Box<BookPositionInputs>),
}

/// Everything [`BookPositionIndex::build`] reads; text-free (book-order notes are stripped).
#[derive(Default)]
pub(super) struct BookPositionInputs {
    book_view_notes: Vec<Note>,
    removed_notes: Vec<Note>,
    categories: Vec<crate::model::Category>,
    category_privacy: CategoryPrivacyFlags,
}

impl BookPositionInputs {
    pub(super) fn build(self) -> BookPositionIndex {
        let category_privacy = self.category_privacy;
        BookPositionIndex::build(
            self.book_view_notes,
            &self.removed_notes,
            self.categories,
            |name| category_privacy.hides_category(name),
        )
    }
}

impl SearchCorpusCache {
    /// Refresh, then take what an overlap query for `note_id` needs. Run the job with no lock.
    pub fn prepare_overlap_candidates(
        &self,
        book: &Book,
        note_id: &str,
    ) -> CoreResult<OverlapQueryJob> {
        let mut state = self.refreshed_state(book)?;
        let cached = state
            .cached
            .as_mut()
            .expect("refreshed state holds a corpus");
        let snapshot = Arc::clone(&cached.snapshot);
        let cfg = book.config.overlap.clone();
        let entry = &mut cached.overlap;
        let shingles = entry.ensure_shingles(snapshot.engine().semantic_corpus(), &cfg);
        let positions = entry.ensure_positions(book, &cached.category_privacy)?;
        Ok(OverlapQueryJob::new(
            snapshot, shingles, positions, cfg, note_id,
        ))
    }

    /// Where every book-view note sits (chapter path and ordinal), for labelling review pairs.
    pub fn book_positions(&self, book: &Book) -> CoreResult<Arc<BookPositionIndex>> {
        let mut state = self.refreshed_state(book)?;
        let cached = state
            .cached
            .as_mut()
            .expect("refreshed state holds a corpus");
        let category_privacy = cached.category_privacy.clone();
        cached.overlap.ensure_positions(book, &category_privacy)
    }

    /// Notes in the cached `Active` corpus that overlap `note_id` (see
    /// [`crate::search::overlap`]). Empty for a note outside the corpus.
    pub fn overlap_candidates(
        &self,
        book: &Book,
        note_id: &str,
    ) -> CoreResult<Vec<crate::search::OverlapCandidate>> {
        Ok(self.prepare_overlap_candidates(book, note_id)?.run())
    }

    /// Refresh, then take what the diagnostics need (the corpus, shingles, and the previous scan
    /// with the notes changed since). Finish with [`finish_embedding_diagnostics`] unlocked.
    ///
    /// [`finish_embedding_diagnostics`]: SearchCorpusCache::finish_embedding_diagnostics
    pub fn prepare_embedding_diagnostics(&self, book: &Book) -> CoreResult<DiagnosticsJob> {
        let mut state = self.refreshed_state(book)?;
        let cached = state
            .cached
            .as_mut()
            .expect("refreshed state holds a corpus");
        let snapshot = Arc::clone(&cached.snapshot);
        let cfg = book.config.overlap.clone();
        let entry = &mut cached.overlap;
        let shingles = entry.ensure_shingles(snapshot.engine().semantic_corpus(), &cfg);
        Ok(DiagnosticsJob::new(
            snapshot,
            shingles,
            entry.scan.clone(),
            entry.notes_changed_since_scan.clone(),
            cfg,
        ))
    }

    /// Run the diagnostics job (no lock held while scanning), then keep its scan for next time if
    /// the cache still holds the corpus it was computed from; otherwise the result is returned
    /// for that corpus but not kept, and the next call scans the newer corpus.
    pub fn finish_embedding_diagnostics(&self, job: DiagnosticsJob) -> EmbeddingDiagnostics {
        let (diagnostics, snapshot, scan) = job.run();
        let mut state = self.lock_state();
        if let Some(cached) = state.cached.as_mut() {
            if Arc::ptr_eq(&cached.snapshot, &snapshot) {
                cached.overlap.scan = Some(scan);
                cached.overlap.notes_changed_since_scan.clear();
            }
        }
        diagnostics
    }

    /// The embedding health report plus containment pairs from the overlap scan.
    pub fn embedding_diagnostics(&self, book: &Book) -> CoreResult<EmbeddingDiagnostics> {
        let job = self.prepare_embedding_diagnostics(book)?;
        Ok(self.finish_embedding_diagnostics(job))
    }

    /// Which notes are in the corpus now: for dropping, after an unlocked job, any note that left
    /// the corpus (became gated) while the job ran.
    pub fn current_corpus_membership(&self, book: &Book) -> CoreResult<CorpusMembership> {
        Ok(CorpusMembership::new(self.engine(book)?))
    }
}

use crate::search::EmbeddingDiagnostics;

/// A shingle whose document frequency crossed the cap became (or stopped being) boilerplate,
/// which changes the lexical containment of every note holding it with every partner, so those
/// notes must be rescanned too. `None` past `shingle_frequency_rescan_note_limit`: rebuild the
/// scan instead.
fn holders_of_crossed_shingles(
    shingles: &ShingleIndex,
    mut crossed_frequency_cap: Vec<u64>,
    cfg: &OverlapConfig,
) -> Option<BTreeSet<String>> {
    crossed_frequency_cap.sort_unstable();
    crossed_frequency_cap.dedup();
    let mut holders: BTreeSet<String> = BTreeSet::new();
    for shingle in crossed_frequency_cap {
        holders.extend(shingles.holders_of(shingle).map(str::to_string));
        if holders.len() > cfg.shingle_frequency_rescan_note_limit {
            return None;
        }
    }
    Some(holders)
}

#[cfg(test)]
#[path = "search_cache_overlap_tests.rs"]
mod tests;
