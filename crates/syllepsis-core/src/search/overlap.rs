//! Passage-level overlap: is (part of) this note already somewhere else in the book?
//!
//! The centroid comparison behind near-duplicate detection only sees whole notes, so a short
//! capture repeating one paragraph of a long note never registers. Here two signals are combined:
//! - **semantic containment**: the share (by bytes) of one note's passages whose best match among
//!   the other note's passages is at least `passage_match_similarity`;
//! - **lexical containment**: the share of one note's sampled shingles found in the other.
//!
//! Only passage vectors take part: a picture's image part is a whole-note signal with no byte
//! range to point at, so it never enters the overlap scan or its LSH buckets.
//!
//! Containment is directional (a 3-paragraph note can be fully inside a 30-paragraph one while
//! the reverse is 10%), so each pair is scored both ways and reported with a direction.
//!
//! Only notes of the corpus passed in (the cached `Active` search corpus, already privacy-gated)
//! are ever candidates. A match carries only the queried note's own passage text (sliced from its
//! in-memory body); the candidate's side is a byte range, which the caller resolves against a note
//! it may open anyway, so no other note's plaintext rides along in the result.

use serde::{Deserialize, Serialize};

use crate::search::overlap_context::OverlapContext;
use crate::sort::{BookPosition, BookPositionIndex};

/// Which note holds the other, relative to the queried note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum OverlapDirection {
    /// The queried note's text is (mostly) inside the candidate.
    QueryInCandidate,
    /// The candidate's text is (mostly) inside the queried note.
    CandidateInQuery,
    /// Each holds most of the other.
    Mutual,
}

/// A byte range into a note body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct PassageRange {
    pub byte_start: u32,
    pub byte_end: u32,
}

/// One passage of the queried note matched to one passage of the candidate. Index 0 of `ranges`
/// is the queried note, index 1 the candidate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct PassageMatch {
    pub ranges: [PassageRange; 2],
    /// The queried note's passage text, so a client can check the range still matches its body.
    pub query_text: String,
    pub similarity: f32,
}

/// A note that overlaps the queried one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct OverlapCandidate {
    pub note_id: String,
    pub title: String,
    /// The larger containment of the two directions, in [0, 1]; orders candidates.
    pub score: f32,
    pub direction: OverlapDirection,
    /// Semantic and lexical containment in the reported direction (query in candidate for
    /// `Mutual`).
    pub semantic_containment: f32,
    pub lexical_containment: f32,
    pub centroid_similarity: f32,
    /// Matched passages, in the queried note's reading order.
    pub matches: Vec<PassageMatch>,
    pub query_position: Option<BookPosition>,
    pub candidate_position: Option<BookPosition>,
}

/// The exact comparison of two notes, `query` against `candidate`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PairScore {
    pub score: f32,
    pub direction: OverlapDirection,
    pub semantic_containment: f32,
    pub lexical_containment: f32,
    pub centroid_similarity: f32,
    /// Whether the pair passes the flagging rule (containment or one very close passage pair).
    pub flagged: bool,
}

/// Score `query` against `candidate` (corpus indices) in both directions.
pub fn score_pair(context: &OverlapContext, query: usize, candidate: usize) -> PairScore {
    let cfg = context.cfg;
    let similarities = passage_similarities(context, query, candidate);
    let query_passages = &context.passages[query];
    let candidate_passages = &context.passages[candidate];
    let row_best: Vec<f32> = similarities
        .iter()
        .map(|row| row.iter().copied().fold(f32::NEG_INFINITY, f32::max))
        .collect();
    let column_best: Vec<f32> = (0..candidate_passages.len())
        .map(|column| {
            similarities
                .iter()
                .map(|row| row[column])
                .fold(f32::NEG_INFINITY, f32::max)
        })
        .collect();
    let semantic_query_in_candidate = matched_share(
        query_passages.iter().map(|p| p.byte_len()),
        &row_best,
        cfg.passage_match_similarity,
    );
    let semantic_candidate_in_query = matched_share(
        candidate_passages.iter().map(|p| p.byte_len()),
        &column_best,
        cfg.passage_match_similarity,
    );
    let query_ulid = context.note_ulid(query);
    let candidate_ulid = context.note_ulid(candidate);
    let minimum_shingles = cfg.minimum_sampled_shingles;
    let lexical_query_in_candidate =
        context
            .shingles
            .containment(query_ulid, candidate_ulid, minimum_shingles);
    let lexical_candidate_in_query =
        context
            .shingles
            .containment(candidate_ulid, query_ulid, minimum_shingles);

    let query_in_candidate = semantic_query_in_candidate.max(lexical_query_in_candidate);
    let candidate_in_query = semantic_candidate_in_query.max(lexical_candidate_in_query);
    let best_passage_similarity = row_best.iter().copied().fold(0.0_f32, f32::max);
    let direction = if query_in_candidate >= cfg.mutual_containment
        && candidate_in_query >= cfg.mutual_containment
    {
        OverlapDirection::Mutual
    } else if query_in_candidate >= candidate_in_query {
        OverlapDirection::QueryInCandidate
    } else {
        OverlapDirection::CandidateInQuery
    };
    let (semantic_containment, lexical_containment) = match direction {
        OverlapDirection::CandidateInQuery => {
            (semantic_candidate_in_query, lexical_candidate_in_query)
        }
        _ => (semantic_query_in_candidate, lexical_query_in_candidate),
    };
    let score = query_in_candidate.max(candidate_in_query);
    PairScore {
        score,
        direction,
        semantic_containment,
        lexical_containment,
        centroid_similarity: context.centroid_similarity(query, candidate),
        flagged: score >= cfg.minimum_containment
            || best_passage_similarity >= cfg.strong_passage_similarity,
    }
}

/// Notes overlapping `note_id`, best first, at most `max_candidates_per_note`. Empty when the
/// note is not in the corpus (gated, missing, or not `Active`).
pub fn overlap_candidates(
    context: &OverlapContext,
    positions: &BookPositionIndex,
    note_id: &str,
) -> Vec<OverlapCandidate> {
    let Some(query) = context.corpus.index_of(note_id) else {
        return Vec::new();
    };
    let mut scored: Vec<(usize, PairScore)> = context
        .candidate_partners(query)
        .into_iter()
        .map(|candidate| (candidate, score_pair(context, query, candidate)))
        .filter(|(_, score)| score.flagged)
        .collect();
    scored.sort_by(|left, right| right.1.score.total_cmp(&left.1.score));
    scored.truncate(context.cfg.max_candidates_per_note);
    let query_position = positions.position_of(context.note_ulid(query)).cloned();
    scored
        .into_iter()
        .map(|(candidate, score)| {
            let note = &context.corpus.notes()[candidate];
            OverlapCandidate {
                note_id: note.id.to_string(),
                title: note.title.clone(),
                score: score.score,
                direction: score.direction,
                semantic_containment: score.semantic_containment,
                lexical_containment: score.lexical_containment,
                centroid_similarity: score.centroid_similarity,
                matches: passage_matches(context, query, candidate),
                query_position: query_position.clone(),
                candidate_position: positions.position_of(note.id.ulid()).cloned(),
            }
        })
        .collect()
}

/// Passage pairs at least `passage_match_similarity` apart that are the best match for their
/// query passage or their candidate passage, in the query's reading order.
pub fn passage_matches(
    context: &OverlapContext,
    query: usize,
    candidate: usize,
) -> Vec<PassageMatch> {
    let threshold = context.cfg.passage_match_similarity;
    let similarities = passage_similarities(context, query, candidate);
    let candidate_count = context.passages[candidate].len();
    let column_best: Vec<f32> = (0..candidate_count)
        .map(|column| {
            similarities
                .iter()
                .map(|row| row[column])
                .fold(f32::NEG_INFINITY, f32::max)
        })
        .collect();
    let query_body = &context.corpus.notes()[query].body;
    let candidate_body = &context.corpus.notes()[candidate].body;
    let mut matches = Vec::new();
    for (row_index, row) in similarities.iter().enumerate() {
        let row_best = row.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        for (column_index, similarity) in row.iter().copied().enumerate() {
            let is_best = similarity >= row_best || similarity >= column_best[column_index];
            if similarity < threshold || !is_best {
                continue;
            }
            let query_passage = &context.passages[query][row_index];
            let candidate_passage = &context.passages[candidate][column_index];
            // Ranges were checked against these bodies when the context was built; `get` keeps a
            // mismatch from panicking or splitting a character all the same.
            let (Some(query_text), Some(_)) = (
                query_body.get(query_passage.byte_start as usize..query_passage.byte_end as usize),
                candidate_body.get(
                    candidate_passage.byte_start as usize..candidate_passage.byte_end as usize,
                ),
            ) else {
                continue;
            };
            matches.push(PassageMatch {
                ranges: [
                    PassageRange {
                        byte_start: query_passage.byte_start,
                        byte_end: query_passage.byte_end,
                    },
                    PassageRange {
                        byte_start: candidate_passage.byte_start,
                        byte_end: candidate_passage.byte_end,
                    },
                ],
                query_text: query_text.to_string(),
                similarity,
            });
        }
    }
    matches.sort_by(|left, right| {
        left.ranges[0]
            .byte_start
            .cmp(&right.ranges[0].byte_start)
            .then(right.similarity.total_cmp(&left.similarity))
    });
    matches.truncate(context.cfg.max_matches_per_candidate);
    matches
}

/// Exact int8 cosines between every query passage (rows) and candidate passage (columns).
fn passage_similarities(context: &OverlapContext, query: usize, candidate: usize) -> Vec<Vec<f32>> {
    context.passages[query]
        .iter()
        .map(|query_passage| {
            context.passages[candidate]
                .iter()
                .map(|candidate_passage| query_passage.vector().dot(&candidate_passage.vector()))
                .collect()
        })
        .collect()
}

/// Share of `lengths` whose best similarity reaches `threshold` (0 for no passages).
fn matched_share(lengths: impl Iterator<Item = u32>, best: &[f32], threshold: f32) -> f32 {
    let mut total: u64 = 0;
    let mut matched: u64 = 0;
    for (length, best) in lengths.zip(best) {
        total += u64::from(length);
        if *best >= threshold {
            matched += u64::from(length);
        }
    }
    if total == 0 {
        0.0
    } else {
        matched as f32 / total as f32
    }
}

#[cfg(test)]
#[path = "overlap_tests.rs"]
mod tests;
