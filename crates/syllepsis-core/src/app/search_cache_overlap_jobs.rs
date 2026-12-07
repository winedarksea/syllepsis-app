//! Overlap work that runs with no lock held, on snapshots taken from the cache: the per-note
//! query ([`OverlapQueryJob`]) and the diagnostics scan ([`DiagnosticsJob`]). Each holds `Arc`s
//! of the corpus it was prepared from, so a save meanwhile cannot change what it reads.
//!
//! [`CorpusMembership`] lets a caller that released the book lock while a job ran drop every
//! note that left the corpus (became gated) in the meantime, before anything is shown.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use super::super::CachedSearchEngine;
use crate::config::OverlapConfig;
use crate::search::overlap::{overlap_candidates, OverlapCandidate};
use crate::search::overlap_context::OverlapContext;
use crate::search::overlap_scan::OverlapScan;
use crate::search::shingles::ShingleIndex;
use crate::search::{DuplicateKind, DuplicatePair, EmbeddingDiagnostics};
use crate::sort::BookPositionIndex;

pub struct OverlapQueryJob {
    snapshot: Arc<CachedSearchEngine>,
    shingles: Arc<ShingleIndex>,
    positions: Arc<BookPositionIndex>,
    cfg: OverlapConfig,
    note_id: String,
}

impl OverlapQueryJob {
    pub(super) fn new(
        snapshot: Arc<CachedSearchEngine>,
        shingles: Arc<ShingleIndex>,
        positions: Arc<BookPositionIndex>,
        cfg: OverlapConfig,
        note_id: &str,
    ) -> OverlapQueryJob {
        OverlapQueryJob {
            snapshot,
            shingles,
            positions,
            cfg,
            note_id: note_id.to_string(),
        }
    }

    pub fn run(&self) -> Vec<OverlapCandidate> {
        let corpus = self.snapshot.engine().semantic_corpus();
        if corpus.index_of(&self.note_id).is_none() {
            return Vec::new();
        }
        let context = OverlapContext::new(corpus, &self.shingles, &self.cfg);
        overlap_candidates(&context, &self.positions, &self.note_id)
    }
}

pub struct DiagnosticsJob {
    snapshot: Arc<CachedSearchEngine>,
    shingles: Arc<ShingleIndex>,
    previous_scan: Option<OverlapScan>,
    notes_changed_since_scan: BTreeSet<String>,
    cfg: OverlapConfig,
}

impl DiagnosticsJob {
    pub(super) fn new(
        snapshot: Arc<CachedSearchEngine>,
        shingles: Arc<ShingleIndex>,
        previous_scan: Option<OverlapScan>,
        notes_changed_since_scan: BTreeSet<String>,
        cfg: OverlapConfig,
    ) -> DiagnosticsJob {
        DiagnosticsJob {
            snapshot,
            shingles,
            previous_scan,
            notes_changed_since_scan,
            cfg,
        }
    }

    /// The report, plus the snapshot it describes and the updated scan (for the cache to keep).
    /// A pair that is already a near-duplicate is listed once, as a near-duplicate.
    pub(super) fn run(self) -> (EmbeddingDiagnostics, Arc<CachedSearchEngine>, OverlapScan) {
        let engine = self.snapshot.engine();
        let corpus = engine.semantic_corpus();
        let context = OverlapContext::new(corpus, &self.shingles, &self.cfg);
        let scan = match self.previous_scan {
            None => OverlapScan::full(&context),
            Some(mut scan) => {
                scan.refresh_notes(&context, &self.notes_changed_since_scan);
                scan
            }
        };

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
        drop(context);
        (diagnostics, self.snapshot, scan)
    }
}

/// The notes of the corpus as it is now.
pub struct CorpusMembership {
    snapshot: Arc<CachedSearchEngine>,
}

impl CorpusMembership {
    pub(super) fn new(snapshot: Arc<CachedSearchEngine>) -> CorpusMembership {
        CorpusMembership { snapshot }
    }

    pub fn contains(&self, note_id: &str) -> bool {
        self.snapshot
            .engine()
            .semantic_corpus()
            .index_of(note_id)
            .is_some()
    }

    /// Drop every entry naming a note no longer in the corpus.
    pub fn retain_in_diagnostics(&self, diagnostics: &mut EmbeddingDiagnostics) {
        diagnostics
            .duplicates
            .retain(|pair| self.contains(&pair.a_id) && self.contains(&pair.b_id));
        diagnostics
            .blind_spots
            .retain(|spot| self.contains(&spot.note_id));
        diagnostics
            .empty_notes
            .retain(|note| self.contains(&note.note_id));
        diagnostics
            .awaiting_embedding
            .retain(|note| self.contains(&note.note_id));
    }

    /// Nothing for a queried note that left the corpus (its passage text is in every match);
    /// otherwise only candidates still in it.
    pub fn retain_in_candidates(
        &self,
        query_note_id: &str,
        candidates: Vec<OverlapCandidate>,
    ) -> Vec<OverlapCandidate> {
        if !self.contains(query_note_id) {
            return Vec::new();
        }
        candidates
            .into_iter()
            .filter(|candidate| self.contains(&candidate.note_id))
            .collect()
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
