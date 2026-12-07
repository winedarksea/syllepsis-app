//! Semantic read tools behind the localhost REST/MCP API: related notes, a note's overlaps, and
//! the duplicate pairs of the review queue.
//!
//! Same gate as [`crate::app::query`]: a queried id is resolved with
//! [`resolve_served_note`](crate::app::query::resolve_served_note), so a gated note answers
//! exactly like a missing one (`None`), and every result comes from the cached `Active` corpus,
//! which holds only notes that pass `note_is_searchable_by_default`. The payloads are kept
//! minimal on purpose: an agent gets ids, titles and scores to follow up with `get_note`, never a
//! candidate's text, and category names pass the API's withholding rule.
//!
//! The overlap query and the duplicate scan can take seconds on a large book, so they are split
//! into a prepare step (book lock held) and an unlocked run, then re-checked against
//! [`CorpusMembership`] so a note gated meanwhile never appears.

use serde::{Deserialize, Serialize};

use crate::app::duplicate_review::DuplicateReviewPair;
use crate::app::query::resolve_served_note;
use crate::app::search_cache::{CorpusMembership, OverlapQueryJob, SearchCorpusCache};
use crate::error::CoreResult;
use crate::search::{DuplicateKind, OverlapCandidate, OverlapDirection, PairDirection};
use crate::storage::Book;

/// A note related to the queried one (vector neighbours, as in the related carousel).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApiRelatedNote {
    pub id: String,
    pub title: String,
    pub summary: String,
    /// The neighbour's categories minus any the API withholds.
    pub categories: Vec<String>,
    /// Plain cosine of the two notes' centroids (not the category-boosted ranking score).
    pub similarity: f32,
}

/// The `n` notes most related to `id`, or `None` when `id` is missing or gated. Cheap once the
/// cache holds the corpus, so it runs under the book lock like the in-app carousel.
pub fn served_related_notes(
    book: &Book,
    cache: &SearchCorpusCache,
    id: &str,
    n: usize,
) -> CoreResult<Option<Vec<ApiRelatedNote>>> {
    let Some((note, category_privacy)) = resolve_served_note(book, id)? else {
        return Ok(None);
    };
    let related = cache.engine(book)?.engine().related(note.id.as_str());
    Ok(Some(
        related
            .into_iter()
            .take(n)
            .map(|neighbour| ApiRelatedNote {
                id: neighbour.note_id,
                title: neighbour.title,
                summary: neighbour.summary,
                categories: neighbour
                    .categories
                    .into_iter()
                    .filter(|name| !category_privacy.withholds_category_from_api(name))
                    .collect(),
                similarity: neighbour.raw_similarity,
            })
            .collect(),
    ))
}

/// A note that repeats (part of) the queried note or that the queried note repeats.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApiOverlapMatch {
    pub id: String,
    pub title: String,
    /// The larger containment of the two directions, in [0, 1].
    pub score: f32,
    pub direction: OverlapDirection,
    /// The queried note's matched passages, in its reading order. The candidate's own passage
    /// text is left out: a client that wants it can fetch the candidate with `get_note`.
    pub query_passages: Vec<String>,
}

/// An overlap query for a served note, ready to run with no lock held.
pub struct ServedOverlapQuery {
    /// The resolved id (a merged note's id answers for the note it was merged into).
    pub query_note_id: String,
    pub job: OverlapQueryJob,
}

/// Prepare the overlap query for `id` under the book lock, or `None` when `id` is missing or
/// gated. Run `job` unlocked, then finish with [`served_overlaps_from_candidates`].
pub fn prepare_served_note_overlaps(
    book: &Book,
    cache: &SearchCorpusCache,
    id: &str,
) -> CoreResult<Option<ServedOverlapQuery>> {
    let Some((note, _)) = resolve_served_note(book, id)? else {
        return Ok(None);
    };
    let query_note_id = note.id.to_string();
    let job = cache.prepare_overlap_candidates(book, &query_note_id)?;
    Ok(Some(ServedOverlapQuery { query_note_id, job }))
}

/// The first `n` overlap matches, re-checked against the corpus as it is now: `None` when the
/// queried note left it while the job ran (it reads as not found, as it would have at the
/// start), and candidates that left it are dropped.
pub fn served_overlaps_from_candidates(
    membership: &CorpusMembership,
    query_note_id: &str,
    candidates: Vec<OverlapCandidate>,
    n: usize,
) -> Option<Vec<ApiOverlapMatch>> {
    if !membership.contains(query_note_id) {
        return None;
    }
    Some(
        membership
            .retain_in_candidates(query_note_id, candidates)
            .into_iter()
            .take(n)
            .map(|candidate| ApiOverlapMatch {
                id: candidate.note_id,
                title: candidate.title,
                score: candidate.score,
                direction: candidate.direction,
                query_passages: candidate
                    .matches
                    .into_iter()
                    .map(|passage| passage.query_text)
                    .collect(),
            })
            .collect(),
    )
}

/// One pair of likely duplicates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApiDuplicatePair {
    pub a_id: String,
    pub a_title: String,
    pub b_id: String,
    pub b_title: String,
    pub kind: DuplicateKind,
    /// Which note holds the other; `mutual` for a near-duplicate.
    pub direction: PairDirection,
    /// Orders the list: the similarity for a near-duplicate, the containment for a containment.
    pub score: f32,
    /// Cosine of the two centroids (0 when either has none).
    pub similarity: f32,
}

/// The first `n` pairs of the duplicate review queue
/// ([`crate::app::duplicate_review::duplicate_review_queue`]), stripped of book positions.
///
/// The API serves the review queue rather than the raw diagnostics, so pairs the user dismissed
/// (while neither note changed) and pairs that already link each other are left out: a dismissal
/// is the user's ruling that the pair is not a duplicate, and an agent re-raising it would undo
/// that ruling. The queue has already re-checked both notes against the default search gate.
pub fn api_duplicate_pairs(queue: Vec<DuplicateReviewPair>, n: usize) -> Vec<ApiDuplicatePair> {
    queue
        .into_iter()
        .take(n)
        .map(|entry| ApiDuplicatePair {
            a_id: entry.pair.a_id,
            a_title: entry.pair.a_title,
            b_id: entry.pair.b_id,
            b_title: entry.pair.b_title,
            kind: entry.pair.kind,
            direction: entry.pair.direction,
            score: entry.pair.score,
            similarity: entry.pair.similarity,
        })
        .collect()
}

#[cfg(test)]
#[path = "query_semantic_tests.rs"]
mod tests;
