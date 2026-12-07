//! [`OverlapScan`]: every flagged overlap pair in the corpus, for the diagnostics view and the
//! duplicate review queue.
//!
//! Comparing every passage of every note exactly is quadratic in passages, so each note first
//! gathers candidate partners cheaply ([`OverlapContext::candidate_partners`]: close centroids,
//! shared shingles, passage pairs passing a truncated-vector prefilter) and only those pairs are
//! scored exactly. Rows are split across cores with `std::thread::scope`.
//!
//! The scan is kept between calls and updated per changed note: a changed note's pairs are
//! dropped and its row rescanned against the whole corpus. Pairs between two unchanged notes are
//! kept as they were, which can leave a lexical score slightly stale when a change moved a
//! shingle across the document-frequency cap; a full rescan happens on any book-wide change.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::search::overlap::{score_pair, OverlapDirection, PairScore};
use crate::search::overlap_context::OverlapContext;

/// Which note of a pair holds the other. `a`/`b` are ordered by note ulid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairDirection {
    AInB,
    BInA,
    Mutual,
}

/// One flagged pair, `a_ulid < b_ulid`.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlapPair {
    pub a_ulid: String,
    pub b_ulid: String,
    pub score: f32,
    pub direction: PairDirection,
    pub semantic_containment: f32,
    pub lexical_containment: f32,
    pub centroid_similarity: f32,
}

#[derive(Debug, Default)]
pub struct OverlapScan {
    /// (a ulid, b ulid) -> pair, a < b.
    pairs: HashMap<(String, String), OverlapPair>,
}

impl OverlapScan {
    pub fn full(context: &OverlapContext) -> OverlapScan {
        let rows: Vec<usize> = (0..context.corpus.notes().len()).collect();
        let mut scan = OverlapScan::default();
        scan.insert_all(scan_rows(context, &rows));
        scan
    }

    /// Drop every pair involving a changed note, then rescan the changed notes still in the
    /// corpus. A note that left the corpus (deleted or gated) simply loses its pairs.
    pub fn refresh_notes(&mut self, context: &OverlapContext, changed_ulids: &BTreeSet<String>) {
        if changed_ulids.is_empty() {
            return;
        }
        self.pairs.retain(|(a_ulid, b_ulid), _| {
            !changed_ulids.contains(a_ulid) && !changed_ulids.contains(b_ulid)
        });
        let rows: Vec<usize> = changed_ulids
            .iter()
            .filter_map(|ulid| context.index_by_ulid.get(ulid.as_str()).copied())
            .collect();
        self.insert_all(scan_rows(context, &rows));
    }

    pub fn pairs(&self) -> impl Iterator<Item = &OverlapPair> {
        self.pairs.values()
    }

    fn insert_all(&mut self, pairs: Vec<OverlapPair>) {
        for pair in pairs {
            self.pairs
                .insert((pair.a_ulid.clone(), pair.b_ulid.clone()), pair);
        }
    }
}

/// Flagged pairs for `rows` against the whole corpus. A pair of two rows is scored once (from
/// the lower index); partner selection is symmetric so nothing is missed.
fn scan_rows(context: &OverlapContext, rows: &[usize]) -> Vec<OverlapPair> {
    if rows.is_empty() {
        return Vec::new();
    }
    let row_set: HashSet<usize> = rows.iter().copied().collect();
    let worker_count = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
        .min(rows.len());
    if worker_count <= 1 {
        return rows
            .iter()
            .flat_map(|row| scan_row(context, *row, &row_set))
            .collect();
    }
    std::thread::scope(|scope| {
        let row_set = &row_set;
        let workers: Vec<_> = (0..worker_count)
            .map(|worker| {
                // Interleaved so long and short notes spread evenly over the workers.
                let worker_rows: Vec<usize> = rows
                    .iter()
                    .copied()
                    .skip(worker)
                    .step_by(worker_count)
                    .collect();
                scope.spawn(move || {
                    worker_rows
                        .into_iter()
                        .flat_map(|row| scan_row(context, row, row_set))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| match worker.join() {
                Ok(pairs) => pairs,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    })
}

fn scan_row(context: &OverlapContext, row: usize, row_set: &HashSet<usize>) -> Vec<OverlapPair> {
    context
        .candidate_partners(row)
        .into_iter()
        .filter(|partner| !(row_set.contains(partner) && *partner < row))
        .filter_map(|partner| {
            let score = score_pair(context, row, partner);
            score
                .flagged
                .then(|| ordered_pair(context, row, partner, score))
        })
        .collect()
}

/// The pair with `a` the lower ulid and the direction translated from query/candidate to a/b.
fn ordered_pair(
    context: &OverlapContext,
    query: usize,
    candidate: usize,
    score: PairScore,
) -> OverlapPair {
    let query_ulid = context.note_ulid(query);
    let candidate_ulid = context.note_ulid(candidate);
    let query_is_a = query_ulid < candidate_ulid;
    let direction = match (score.direction, query_is_a) {
        (OverlapDirection::Mutual, _) => PairDirection::Mutual,
        (OverlapDirection::QueryInCandidate, true)
        | (OverlapDirection::CandidateInQuery, false) => PairDirection::AInB,
        _ => PairDirection::BInA,
    };
    let (a_ulid, b_ulid) = if query_is_a {
        (query_ulid, candidate_ulid)
    } else {
        (candidate_ulid, query_ulid)
    };
    OverlapPair {
        a_ulid: a_ulid.to_string(),
        b_ulid: b_ulid.to_string(),
        score: score.score,
        direction,
        semantic_containment: score.semantic_containment,
        lexical_containment: score.lexical_containment,
        centroid_similarity: score.centroid_similarity,
    }
}
