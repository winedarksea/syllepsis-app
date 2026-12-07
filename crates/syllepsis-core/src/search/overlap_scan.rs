//! [`OverlapScan`]: every flagged overlap pair in the corpus, for the diagnostics view and the
//! duplicate review queue.
//!
//! Comparing every passage of every note exactly is quadratic in passages, so candidate partners
//! come first, cheaply, and only those pairs are scored exactly:
//! - a full scan uses LSH buckets over all passages ([`lsh_partners_by_note`]) plus shared
//!   shingles;
//! - a rescan of a few changed notes compares their passages directly with every passage
//!   ([`OverlapContext::candidate_partners`]), which is cheaper than building the buckets.
//!
//! Rows are split across cores with [`parallel_map`].
//!
//! The scan is kept between calls and updated per changed note: a changed note's pairs are
//! dropped and its row rescanned against the whole corpus. The cache also marks as changed every
//! note holding a shingle whose document frequency crossed the cap, since that shifts their
//! lexical scores with every partner.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::search::overlap::{score_pair, OverlapDirection, PairScore};
use crate::search::overlap_context::OverlapContext;
use crate::search::overlap_lsh::lsh_partners_by_note;
use crate::search::parallel::parallel_map;

/// Which note of a pair holds the other. `a`/`b` are ordered by note ulid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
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

#[derive(Debug, Default, Clone)]
pub struct OverlapScan {
    /// (a ulid, b ulid) -> pair, a < b.
    pairs: HashMap<(String, String), OverlapPair>,
}

impl OverlapScan {
    pub fn full(context: &OverlapContext) -> OverlapScan {
        let rows: Vec<usize> = (0..context.corpus.notes().len()).collect();
        let lsh_partners = lsh_partners_by_note(context);
        let mut scan = OverlapScan::default();
        scan.insert_all(scan_rows(context, &rows, |row| {
            let mut partners = lsh_partners[row].clone();
            partners.extend(context.shingle_partners(row));
            partners
        }));
        scan
    }

    /// Drop every pair involving a changed note, then rescan the changed notes still in the
    /// corpus. A note that left the corpus (deleted or gated) simply loses its pairs. Many changed
    /// notes take the full scan's bucket route; a few compare directly.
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
        let pairs = if rows.len() <= context.cfg.linear_rescan_note_limit {
            scan_rows(context, &rows, |row| context.candidate_partners(row))
        } else {
            let lsh_partners = lsh_partners_by_note(context);
            scan_rows(context, &rows, |row| {
                let mut partners = lsh_partners[row].clone();
                partners.extend(context.shingle_partners(row));
                partners
            })
        };
        self.insert_all(pairs);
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

/// Flagged pairs for `rows` against `partners_of(row)`. A pair of two rows is scored once (from
/// the lower index); partner selection is symmetric so nothing is missed.
fn scan_rows(
    context: &OverlapContext,
    rows: &[usize],
    partners_of: impl Fn(usize) -> Vec<usize> + Sync,
) -> Vec<OverlapPair> {
    let row_set: HashSet<usize> = rows.iter().copied().collect();
    parallel_map(rows, |row| {
        let mut partners = partners_of(row);
        partners.sort_unstable();
        partners.dedup();
        partners
            .into_iter()
            .filter(|partner| *partner != row && !(row_set.contains(partner) && *partner < row))
            .filter_map(|partner| {
                let score = score_pair(context, row, partner);
                score
                    .flagged
                    .then(|| ordered_pair(context, row, partner, score))
            })
            .collect::<Vec<_>>()
    })
    .into_iter()
    .flatten()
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

#[cfg(test)]
#[path = "overlap_scan_tests.rs"]
mod tests;
