//! [`OverlapContext`]: one corpus snapshot prepared for overlap scoring, shared by the per-note
//! query ([`super::overlap`]) and the whole-book scan ([`super::overlap_scan`]).
//!
//! Each note gets a list of comparable passages:
//! - its stored passage vectors, when fresh;
//! - for a one-paragraph note (fresh but empty passage set), its centroid standing in for the
//!   whole body, so a short capture can still be found inside a long note's paragraph;
//! - nothing while its passages await re-embedding (it is then compared lexically and by centroid).
//!
//! Passage byte ranges are checked against the in-memory body here, once: the ranges were only
//! validated against the body at load time, so a range that does not fit or splits a UTF-8
//! character is dropped rather than sliced.

use std::borrow::Cow;
use std::collections::HashMap;

use crate::config::OverlapConfig;
use crate::embeddings::{NoteEmbeddingStatus, QuantizedEmbedding, QuantizedView};
use crate::search::semantic_corpus::SemanticCorpus;
use crate::search::shingles::ShingleIndex;

/// A passage that can be compared: its byte range in the note body and its int8 vector
/// (borrowed from the note's passage arena, or owned for a centroid standing in for the body).
pub struct ComparablePassage<'a> {
    pub byte_start: u32,
    pub byte_end: u32,
    scale: f32,
    values: Cow<'a, [i8]>,
    /// Sum of squares of the prefilter dimensions, for the truncated cosine.
    prefix_norm_squared: i64,
}

impl ComparablePassage<'_> {
    pub fn byte_len(&self) -> u32 {
        self.byte_end - self.byte_start
    }

    /// The leading components the prefilter and LSH signatures look at.
    pub fn prefix(&self, dimensions: usize) -> &[i8] {
        &self.values[..dimensions.min(self.values.len())]
    }

    pub fn vector(&self) -> QuantizedView<'_> {
        QuantizedView {
            scale: self.scale,
            values: &self.values,
        }
    }
}

pub struct OverlapContext<'a> {
    pub corpus: &'a SemanticCorpus,
    pub shingles: &'a ShingleIndex,
    pub cfg: &'a OverlapConfig,
    /// Parallel to the corpus notes.
    pub passages: Vec<Vec<ComparablePassage<'a>>>,
    /// note ulid -> corpus index.
    pub index_by_ulid: HashMap<&'a str, usize>,
    prefilter_dimensions: usize,
}

impl<'a> OverlapContext<'a> {
    pub fn new(
        corpus: &'a SemanticCorpus,
        shingles: &'a ShingleIndex,
        cfg: &'a OverlapConfig,
    ) -> OverlapContext<'a> {
        let prefilter_dimensions = cfg.passage_prefilter_dimensions.max(1);
        let passages = (0..corpus.notes().len())
            .map(|index| comparable_passages(corpus, index, prefilter_dimensions))
            .collect();
        let index_by_ulid = corpus
            .notes()
            .iter()
            .enumerate()
            .map(|(index, note)| (note.id.ulid(), index))
            .collect();
        OverlapContext {
            corpus,
            shingles,
            cfg,
            passages,
            index_by_ulid,
            prefilter_dimensions,
        }
    }

    pub fn note_ulid(&self, index: usize) -> &'a str {
        self.corpus.notes()[index].id.ulid()
    }

    /// Cosine of the two notes' centroids, or 0 unless both have a fresh one.
    pub fn centroid_similarity(&self, left: usize, right: usize) -> f32 {
        let vectors = self.corpus.vectors();
        if !vectors[left].has_semantic_signal() || !vectors[right].has_semantic_signal() {
            return 0.0;
        }
        // Centroids are unit-length (the providers normalize), so the dot product is the cosine.
        vectors[left].centroid.dot(&vectors[right].centroid)
    }

    /// Every other note worth scoring exactly against `query`, found by comparing its passages
    /// with every passage of the corpus (the truncated-vector prefilter) plus shared shingles.
    /// Linear in corpus passages: right for one note, too slow for every note (the whole-book
    /// scan uses LSH buckets instead, `overlap_lsh`). Symmetric; sorted, without `query`.
    ///
    /// No centroid route: a pair can only be flagged through passage matches (which the prefilter
    /// finds; a one-paragraph note's centroid is its passage) or lexical containment (which needs
    /// shared shingles), so close centroids alone would only add pairs that are never flagged.
    pub fn candidate_partners(&self, query: usize) -> Vec<usize> {
        let mut partners: Vec<usize> = Vec::new();
        if !self.passages[query].is_empty() {
            for other in 0..self.corpus.notes().len() {
                if other != query && self.any_passage_passes_prefilter(query, other) {
                    partners.push(other);
                }
            }
        }
        partners.extend(self.shingle_partners(query));
        partners.sort_unstable();
        partners.dedup();
        partners
    }

    /// Notes sharing at least `minimum_shared_shingles` informative shingles with `query`.
    pub fn shingle_partners(&self, query: usize) -> impl Iterator<Item = usize> + '_ {
        self.shingles
            .co_posting_counts(self.note_ulid(query))
            .into_iter()
            .filter(|(_, shared)| *shared >= self.cfg.minimum_shared_shingles)
            .filter_map(|(other_ulid, _)| self.index_by_ulid.get(other_ulid).copied())
    }

    pub fn prefilter_dimensions(&self) -> usize {
        self.prefilter_dimensions
    }

    pub fn any_passage_passes_prefilter(&self, left: usize, right: usize) -> bool {
        let threshold = self.cfg.passage_prefilter_similarity;
        self.passages[left].iter().any(|left_passage| {
            self.passages[right]
                .iter()
                .any(|right_passage| self.prefix_cosine(left_passage, right_passage) >= threshold)
        })
    }

    /// Cosine over the first `passage_prefilter_dimensions` components, in integers.
    fn prefix_cosine(&self, left: &ComparablePassage, right: &ComparablePassage) -> f32 {
        if left.prefix_norm_squared == 0 || right.prefix_norm_squared == 0 {
            return 0.0;
        }
        let dimensions = self.prefilter_dimensions;
        let integer_dot: i32 = left.values[..dimensions.min(left.values.len())]
            .iter()
            .zip(right.values.iter())
            .map(|(left, right)| i32::from(*left) * i32::from(*right))
            .sum();
        integer_dot as f32
            / ((left.prefix_norm_squared as f64 * right.prefix_norm_squared as f64).sqrt() as f32)
    }
}

fn comparable_passages(
    corpus: &SemanticCorpus,
    index: usize,
    prefilter_dimensions: usize,
) -> Vec<ComparablePassage<'_>> {
    let note = &corpus.notes()[index];
    let vectors = &corpus.vectors()[index];
    if !matches!(vectors.status, NoteEmbeddingStatus::Embedded { .. }) {
        return Vec::new();
    }
    let Some(stored) = corpus.passages_of(index) else {
        return Vec::new();
    };
    if stored.is_empty() {
        let Ok(body_len) = u32::try_from(note.body.len()) else {
            return Vec::new();
        };
        if note.body.trim().is_empty() {
            return Vec::new();
        }
        let vector = QuantizedEmbedding::quantize(&vectors.centroid);
        return vec![comparable(
            0,
            body_len,
            vector.scale,
            Cow::Owned(vector.values.into_vec()),
            prefilter_dimensions,
        )];
    }
    stored
        .iter()
        .filter(|passage| {
            let fits = passage.byte_start < passage.byte_end
                && note
                    .body
                    .get(passage.byte_start as usize..passage.byte_end as usize)
                    .is_some();
            if !fits {
                tracing::warn!(
                    note = %crate::log_redaction::loggable(&note.id),
                    byte_start = passage.byte_start,
                    byte_end = passage.byte_end,
                    "overlap: dropping a passage whose range does not fit the note body"
                );
            }
            fits
        })
        .map(|passage| {
            comparable(
                passage.byte_start,
                passage.byte_end,
                passage.vector.scale,
                Cow::Borrowed(passage.vector.values),
                prefilter_dimensions,
            )
        })
        .collect()
}

fn comparable(
    byte_start: u32,
    byte_end: u32,
    scale: f32,
    values: Cow<'_, [i8]>,
    prefilter_dimensions: usize,
) -> ComparablePassage<'_> {
    let prefix_norm_squared = values[..prefilter_dimensions.min(values.len())]
        .iter()
        .map(|value| i64::from(*value) * i64::from(*value))
        .sum();
    ComparablePassage {
        byte_start,
        byte_end,
        scale,
        values,
        prefix_norm_squared,
    }
}
