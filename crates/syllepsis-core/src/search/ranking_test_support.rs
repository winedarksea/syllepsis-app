//! Fixtures for ranking tests that need hand-placed vectors: unit vectors at a chosen cosine to
//! the query axis, wrapped as fresh embedded note vectors.

use crate::embeddings::{CentroidSource, Embedding, NoteEmbeddingStatus, NoteVectors};
use crate::model::Note;

/// The axis `unit_vector(dimensions, 0)` that test queries embed to.
pub(crate) fn unit_vector(dimensions: usize, index: usize) -> Embedding {
    let mut values = vec![0.0; dimensions];
    values[index] = 1.0;
    Embedding::new(values)
}

/// A unit vector at `cosine` to `unit_vector(dimensions, 0)`.
pub(crate) fn vector_at_cosine(dimensions: usize, cosine: f32) -> Embedding {
    let mut values = vec![0.0; dimensions];
    values[0] = cosine;
    values[1] = (1.0 - cosine * cosine).sqrt();
    Embedding::new(values)
}

/// Fresh (non-stale) vectors whose every rankable part is `vector`.
pub(crate) fn fresh_vectors(note: &Note, vector: Embedding) -> NoteVectors {
    NoteVectors {
        note_id: note.id.clone(),
        centroid: vector.clone(),
        parts: vec![vector.clone()],
        summary: None,
        full_note: Some(vector),
        image: None,
        passages: Some(std::sync::Arc::new(
            crate::embeddings::PassageVectors::with_capacity(0, 0),
        )),
        status: NoteEmbeddingStatus::Embedded {
            centroid_source: CentroidSource::FullNote,
            passages_fresh: true,
        },
    }
}
