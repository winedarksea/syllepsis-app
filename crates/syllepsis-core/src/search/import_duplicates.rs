//! Text import duplicate check: is a preview item possibly already in the book?
//!
//! Two signals, each judged against every note of the corpus passed in (the cached `Active`
//! search corpus, so a gated note is never a match and its title never leaves the core):
//! - **lexical**: the share of the item's sampled shingles found in a note
//!   ([`ShingleIndex::containment_of_outside_text`]), which catches verbatim copies;
//! - **semantic**: the item's query embedding against the note's best chunk or paragraph passage,
//!   which catches reworded copies. Optional: without an embedder the check is lexical only and
//!   the caller says so.
//!
//! Nothing is skipped here: the result only informs the preview, where the user decides.

use serde::{Deserialize, Serialize};

use crate::config::{ImportDuplicateCheckConfig, OverlapConfig};
use crate::embeddings::{Embedding, NoteEmbeddingStatus, NoteVectors};
use crate::search::semantic_corpus::SemanticCorpus;
use crate::search::shingles::ShingleIndex;

/// One preview item to check, keyed by the frontend's stable preview item key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ImportDuplicateCheckItem {
    pub item_key: String,
    pub title: String,
    pub body: String,
}

impl ImportDuplicateCheckItem {
    /// The text embedded for the semantic signal, or `None` when the item is too short to judge
    /// by meaning (see `minimum_item_characters_for_semantic`).
    pub fn semantic_query_text(&self, cfg: &ImportDuplicateCheckConfig) -> Option<String> {
        let title = self.title.trim();
        let body = self.body.trim();
        let text = match (title.is_empty(), body.is_empty()) {
            (_, true) => title.to_string(),
            (true, false) => body.to_string(),
            (false, false) => format!("{title}\n\n{body}"),
        };
        (text.chars().count() >= cfg.minimum_item_characters_for_semantic.max(1)).then_some(text)
    }
}

/// An existing note the item may repeat. A signal is `None` when it was not computed or fell
/// below its threshold.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ImportDuplicateMatch {
    pub note_id: String,
    pub title: String,
    /// Share of the item's sampled shingles found in the note.
    pub lexical_containment: Option<f32>,
    /// Cosine of the item's query embedding with the note's closest chunk or passage.
    pub semantic_similarity: Option<f32>,
}

impl ImportDuplicateMatch {
    /// Ranking score: the stronger of the two signals.
    fn strength(&self) -> f32 {
        self.lexical_containment
            .unwrap_or(0.0)
            .max(self.semantic_similarity.unwrap_or(0.0))
    }
}

/// Whether an item was also checked by meaning, and if not, why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum ImportSemanticCoverage {
    Checked,
    /// Below `minimum_item_characters_for_semantic`: wording only, by design.
    TooShort,
    /// Long enough, but past `semantic_item_limit` for this request.
    PastLimit,
    /// Planned, but no query embedding could be computed (see the report's reason).
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ImportDuplicateItemResult {
    pub item_key: String,
    /// Best first, at most `max_matches_per_item`.
    pub matches: Vec<ImportDuplicateMatch>,
    pub semantic_coverage: ImportSemanticCoverage,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ImportDuplicateCheckReport {
    pub items: Vec<ImportDuplicateItemResult>,
    /// Why the semantic check did not run, or stopped part-way (no embedding model, worker
    /// stopped, superseded). Items it did not reach are `Unavailable`.
    pub semantic_unavailable_reason: Option<String>,
    /// Notes that have text but no current embedding (awaiting the worker), so a `Checked` item
    /// was compared with them by wording only. Zero when no item was checked by meaning.
    pub notes_compared_by_wording_only: usize,
}

/// Which items get a query embedding: those long enough, up to `semantic_item_limit`, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticQueryPlan {
    /// Parallel to the items: the text to embed, or `None` for a lexical-only item.
    pub query_texts: Vec<Option<String>>,
    pub items_past_semantic_limit: usize,
}

pub fn plan_semantic_queries(
    items: &[ImportDuplicateCheckItem],
    cfg: &ImportDuplicateCheckConfig,
) -> SemanticQueryPlan {
    let mut planned = 0usize;
    let mut items_past_semantic_limit = 0usize;
    let query_texts = items
        .iter()
        .map(|item| {
            let text = item.semantic_query_text(cfg)?;
            if planned >= cfg.semantic_item_limit {
                items_past_semantic_limit += 1;
                return None;
            }
            planned += 1;
            Some(text)
        })
        .collect();
    SemanticQueryPlan {
        query_texts,
        items_past_semantic_limit,
    }
}

/// What scoring reads; all borrowed from one cache snapshot.
pub struct ImportDuplicateScoringInputs<'a> {
    pub corpus: &'a SemanticCorpus,
    pub shingles: &'a ShingleIndex,
    pub overlap_cfg: &'a OverlapConfig,
    pub cfg: &'a ImportDuplicateCheckConfig,
}

/// Matches for one item. `query_embedding` is the embedding of the item's
/// [`semantic_query_text`](ImportDuplicateCheckItem::semantic_query_text), if one was computed.
pub fn import_duplicate_matches(
    inputs: &ImportDuplicateScoringInputs,
    item: &ImportDuplicateCheckItem,
    query_embedding: Option<&Embedding>,
) -> Vec<ImportDuplicateMatch> {
    let corpus = inputs.corpus;
    // Indexed by corpus position: (lexical, semantic).
    let mut signals: Vec<(Option<f32>, Option<f32>)> = vec![(None, None); corpus.notes().len()];

    for (note_ulid, containment) in inputs.shingles.containment_of_outside_text(
        &item.body,
        inputs.overlap_cfg.minimum_sampled_shingles,
        inputs.overlap_cfg.minimum_shared_shingles,
    ) {
        if containment < inputs.cfg.minimum_lexical_containment {
            continue;
        }
        if let Some(index) = corpus_index_of_ulid(corpus, note_ulid) {
            signals[index].0 = Some(containment);
        }
    }

    if let Some(query) = query_embedding.filter(|query| query.magnitude() > f32::EPSILON) {
        let unit_query = query.normalized();
        for (index, vectors) in corpus.vectors().iter().enumerate() {
            let similarity = best_semantic_similarity(vectors, &unit_query);
            if similarity >= inputs.cfg.minimum_semantic_similarity {
                signals[index].1 = Some(similarity);
            }
        }
    }

    let mut matches: Vec<ImportDuplicateMatch> = signals
        .into_iter()
        .enumerate()
        .filter(|(_, (lexical, semantic))| lexical.is_some() || semantic.is_some())
        .map(|(index, (lexical, semantic))| {
            let note = &corpus.notes()[index];
            ImportDuplicateMatch {
                note_id: note.id.to_string(),
                title: note.title.clone(),
                lexical_containment: lexical,
                semantic_similarity: semantic,
            }
        })
        .collect();
    matches.sort_by(|left, right| {
        right
            .strength()
            .total_cmp(&left.strength())
            .then_with(|| left.note_id.cmp(&right.note_id))
    });
    matches.truncate(inputs.cfg.max_matches_per_item);
    matches
}

/// Best of the note's chunk vectors and its paragraph passages (an item repeating one paragraph
/// of a long note is diluted in that note's chunks, so every passage is compared; int8 dots are
/// cheap next to the query embedding itself). A picture's image part is among the chunk vectors;
/// text against an image scored at most 0.82 even for the image's own caption (EmbeddingGemma 2
/// adoption measurements, S7), under `minimum_semantic_similarity`, so pixels alone never flag a
/// text item as already imported.
fn best_semantic_similarity(vectors: &NoteVectors, unit_query: &Embedding) -> f32 {
    if !vectors.has_semantic_signal() {
        return 0.0;
    }
    let best_chunk = vectors.best_similarity(unit_query);
    let Some(passages) = vectors
        .passages
        .as_deref()
        .filter(|passages| passages.dimensions() == unit_query.0.len())
    else {
        return best_chunk;
    };
    (0..passages.len())
        .filter_map(|index| passages.get(index))
        .map(|passage| passage.vector.dot_embedding(unit_query))
        .fold(best_chunk, f32::max)
}

/// Notes a semantic query cannot see yet: they have text but no fresh vectors.
pub fn notes_awaiting_embedding(corpus: &SemanticCorpus) -> usize {
    corpus
        .vectors()
        .iter()
        .filter(|vectors| matches!(vectors.status, NoteEmbeddingStatus::Awaiting(_)))
        .count()
}

fn corpus_index_of_ulid(corpus: &SemanticCorpus, note_ulid: &str) -> Option<usize> {
    corpus
        .notes()
        .iter()
        .position(|note| note.id.ulid() == note_ulid)
}

#[cfg(test)]
#[path = "import_duplicates_tests.rs"]
mod tests;
