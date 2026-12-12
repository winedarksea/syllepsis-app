//! [`SemanticCorpus`]: the notes, their vectors and an id index — everything related notes,
//! diagnostics and vector ranking need, and nothing lexical. Kept apart from the lexical index so
//! the related carousel (on every note open) and diagnostics never pay for document text or BM25.
//!
//! Notes and vectors are shared (`Arc`) so a cache refresh carries unchanged notes into the next
//! corpus by pointer instead of cloning their text and vectors.

use std::collections::HashMap;
use std::sync::Arc;

use crate::config::SearchConfig;
use crate::embeddings::{Embedding, NoteVectors, PassageVectors};
use crate::model::Note;
use crate::search::results::RelatedNote;

pub struct SemanticCorpus {
    notes: Vec<Arc<Note>>,
    /// Parallel to `notes`.
    vectors: Vec<Arc<NoteVectors>>,
    /// note id (string form) -> index into `notes`/`vectors`, for O(1) lookup by [`related`](Self::related).
    note_id_index: HashMap<String, usize>,
}

impl SemanticCorpus {
    pub fn new(notes: Vec<Note>, vectors: Vec<NoteVectors>) -> SemanticCorpus {
        SemanticCorpus::from_shared(
            notes.into_iter().map(Arc::new).collect(),
            vectors.into_iter().map(Arc::new).collect(),
        )
    }

    pub fn from_shared(notes: Vec<Arc<Note>>, vectors: Vec<Arc<NoteVectors>>) -> SemanticCorpus {
        debug_assert_eq!(notes.len(), vectors.len());
        let note_id_index = notes
            .iter()
            .enumerate()
            .map(|(index, note)| (note.id.to_string(), index))
            .collect();
        SemanticCorpus {
            notes,
            vectors,
            note_id_index,
        }
    }

    pub fn notes(&self) -> &[Arc<Note>] {
        &self.notes
    }

    pub fn vectors(&self) -> &[Arc<NoteVectors>] {
        &self.vectors
    }

    pub fn index_of(&self, note_id: &str) -> Option<usize> {
        self.note_id_index.get(note_id).copied()
    }

    /// The note's int8 passage vectors while its stored passage set matches its body (empty for
    /// a single-paragraph note); `None` while the note awaits (re-)embedding of its passages.
    pub fn passages_of(&self, index: usize) -> Option<&PassageVectors> {
        self.vectors.get(index)?.passages.as_deref()
    }

    /// Notes nearest the focused note in embedding space, upweighted when they share a category
    /// (the related carousel). Returns up to `related_limit` neighbors, best first. Neighbors
    /// whose raw cosine is below `related_minimum_similarity` are dropped; the upweight only
    /// reorders, so a weak same-category note cannot be lifted over the floor.
    pub fn related(&self, note_id: &str, search_cfg: &SearchConfig) -> Vec<RelatedNote> {
        let Some(target) = self.index_of(note_id) else {
            return Vec::new();
        };
        // Without a fresh centroid (no text, or awaiting embedding) the note neither seeds nor
        // joins the carousel; a body-only edit still has its summary centroid.
        if !self.vectors[target].has_semantic_signal() {
            return Vec::new();
        }
        let target_vec = &self.vectors[target].centroid;
        let target_cats = &self.notes[target].categories;

        let mut scored: Vec<RelatedNote> = self
            .vectors
            .iter()
            .enumerate()
            .filter(|(i, v)| *i != target && v.has_semantic_signal())
            .filter_map(|(i, v)| {
                // Both centroids are already unit-length (Embedding::average / the embedding
                // providers normalize their output), so the dot product alone is the cosine.
                let raw = v.centroid.dot(target_vec);
                if raw <= 0.0 || raw < search_cfg.related_minimum_similarity {
                    return None;
                }
                let note = &self.notes[i];
                let shares = note.categories.iter().any(|c| target_cats.contains(c));
                let weighted = if shares {
                    (raw * search_cfg.category_upweight).min(1.0)
                } else {
                    raw
                };
                Some(RelatedNote {
                    note_id: note.id.to_string(),
                    title: note.title.clone(),
                    summary: note.summary.clone(),
                    categories: note.categories.clone(),
                    similarity: weighted,
                    raw_similarity: raw,
                    shares_category: shares,
                })
            })
            .collect();

        // Top-k without a full sort: partition the top `related_limit`, then sort that slice.
        let limit = search_cfg.related_limit.min(scored.len());
        if limit < scored.len() {
            scored.select_nth_unstable_by(limit.saturating_sub(1), |a, b| {
                b.similarity.total_cmp(&a.similarity)
            });
            scored.truncate(limit);
        }
        scored.sort_by(|a, b| b.similarity.total_cmp(&a.similarity));
        scored
    }

    /// Vector ranking: best passage similarity per note against an embedded query, best first.
    pub fn vector_ranking(&self, query_embedding: &Embedding) -> Vec<(usize, f32)> {
        if query_embedding.magnitude() <= f32::EPSILON {
            return Vec::new();
        }
        let mut ranked: Vec<(usize, f32)> = self
            .vectors
            .iter()
            .enumerate()
            // Only fresh vectors are kept in `parts`; a note awaiting embedding has none and
            // would only rank by text it no longer contains.
            .filter(|(_, v)| v.has_semantic_signal())
            .map(|(i, v)| (i, v.best_similarity(query_embedding)))
            .filter(|(_, s)| *s > 0.0)
            .collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        ranked
    }
}
