//! [`SearchEngine::diagnostics`]: the embedding-health report (near-duplicates, blind spots,
//! notes with no text, notes awaiting embedding).
//!
//! "Empty" is decided from the note's text, never from a zero vector: a missing, foreign-model or
//! stale sidecar also leaves a zero vector, and reading that as empty made a whole book look empty
//! after a model change. Which notes are listed at all is the engine's corpus, which the app
//! builds from `CategoryPrivacyFlags::note_is_searchable_in`; that already drops notes that may
//! not have search artifacts (locked, excluded or category-hidden), so they never show as awaiting.

use super::SearchEngine;
use crate::embeddings::{Embedding, NoteEmbeddingStatus};
use crate::search::overlap_scan::PairDirection;
use crate::search::results::{
    AwaitingEmbeddingNote, BlindSpot, DuplicateKind, DuplicatePair, EmbeddingDiagnostics, EmptyNote,
};

impl SearchEngine {
    /// Duplicate detection and blind-spot detection both need every pairwise similarity among
    /// embedded notes, so they share a single upper-triangle pass: each pair's similarity is
    /// computed once (as a dot product of pre-normalized centroids) and fed to both a duplicate
    /// check and a running per-row max (the nearest-neighbor similarity blind-spot needs).
    pub fn diagnostics(&self) -> EmbeddingDiagnostics {
        let count = self.vectors().len();
        let normalized: Vec<Option<Embedding>> = self
            .vectors()
            .iter()
            .map(|v| v.has_semantic_signal().then(|| v.centroid.normalized()))
            .collect();

        let mut duplicates = Vec::new();
        let mut nearest = vec![f32::NEG_INFINITY; count];
        for i in 0..count {
            let Some(a) = &normalized[i] else { continue };
            for j in (i + 1)..count {
                let Some(b) = &normalized[j] else { continue };
                let sim = a.dot(b);
                if sim >= self.search_cfg.duplicate_similarity {
                    duplicates.push(DuplicatePair {
                        a_id: self.notes()[i].id.to_string(),
                        a_title: self.notes()[i].title.clone(),
                        b_id: self.notes()[j].id.to_string(),
                        b_title: self.notes()[j].title.clone(),
                        similarity: sim,
                        kind: DuplicateKind::NearDuplicate,
                        score: sim,
                        direction: PairDirection::Mutual,
                    });
                }
                if sim > nearest[i] {
                    nearest[i] = sim;
                }
                if sim > nearest[j] {
                    nearest[j] = sim;
                }
            }
        }
        duplicates.sort_by(|a, b| b.score.total_cmp(&a.score));

        let mut blind_spots = Vec::new();
        for i in 0..count {
            if normalized[i].is_none() {
                continue;
            }
            let nearest = nearest[i];
            // NEG_INFINITY means no other embedded note exists; not a blind spot, just alone.
            if nearest.is_finite() && nearest < self.search_cfg.blind_spot_similarity {
                blind_spots.push(BlindSpot {
                    note_id: self.notes()[i].id.to_string(),
                    title: self.notes()[i].title.clone(),
                    nearest_similarity: nearest,
                });
            }
        }
        blind_spots.sort_by(|a, b| a.nearest_similarity.total_cmp(&b.nearest_similarity));

        let mut empty_notes = Vec::new();
        let mut awaiting_embedding = Vec::new();
        for (note, vectors) in self.notes().iter().zip(self.vectors()) {
            match vectors.status {
                NoteEmbeddingStatus::NoText => empty_notes.push(EmptyNote {
                    note_id: note.id.to_string(),
                    title: note.title.clone(),
                }),
                NoteEmbeddingStatus::Awaiting(reason) => {
                    awaiting_embedding.push(AwaitingEmbeddingNote {
                        note_id: note.id.to_string(),
                        title: note.title.clone(),
                        reason,
                    })
                }
                NoteEmbeddingStatus::Embedded { .. } => {}
            }
        }
        empty_notes.sort_by(|a, b| a.title.cmp(&b.title));
        awaiting_embedding.sort_by(|a, b| a.title.cmp(&b.title));

        EmbeddingDiagnostics {
            duplicates,
            blind_spots,
            empty_notes,
            awaiting_embedding,
        }
    }
}
