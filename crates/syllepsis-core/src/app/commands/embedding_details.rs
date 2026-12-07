//! The Advanced panel's view of one note's stored embedding: status, model, the text vectors and
//! the image part.

use serde::{Deserialize, Serialize};

use crate::embeddings::freshness::EmbeddingFreshnessContext;
use crate::embeddings::image_source::NoteImageExpectation;
use crate::embeddings::repository::configured_model_fingerprint;
use crate::embeddings::sidecar::is_retired_schema_error;
use crate::embeddings::sidecar_images::StoredImageOutcome;
use crate::embeddings::{read_sidecar, NoteEmbeddingSidecar, StoredEmbedding};
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::storage::{layout, Book, NoteStore};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct NoteEmbeddingDetails {
    pub status: String,
    pub generated_at_unix_ms: Option<i64>,
    pub model_id: Option<String>,
    pub dimensions: Option<usize>,
    pub summary_vector: Option<Vec<f32>>,
    pub full_note_vector: Option<Vec<f32>>,
    /// `None` for a note without an embeddable image; otherwise `embedded`, `stale`,
    /// `awaiting embedding`, `awaiting asset` (not synced yet) or `unembeddable: <reason>`.
    pub image_status: Option<String>,
    pub image_vector: Option<Vec<f32>>,
}

impl NoteEmbeddingDetails {
    fn without_sidecar(status: String, model_id: String, dimensions: usize) -> Self {
        NoteEmbeddingDetails {
            status,
            generated_at_unix_ms: None,
            model_id: Some(model_id),
            dimensions: Some(dimensions),
            summary_vector: None,
            full_note_vector: None,
            image_status: None,
            image_vector: None,
        }
    }
}

pub fn note_embedding_details(book: &Book, id: &str) -> CoreResult<NoteEmbeddingDetails> {
    let note_id = NoteId::parse(id)?;
    let note = book.store.read_note(&note_id)?;
    let expected = configured_model_fingerprint(&book.config.embedding)?;
    let freshness = EmbeddingFreshnessContext::for_book(book);
    let image_expectation = freshness.image_expectation(&note);
    let path = layout::embedding_sidecar_path(&book.root, &note.id);
    let sidecar = match read_sidecar(&path) {
        Ok(sidecar) => sidecar,
        Err(error) => {
            let status = match &error {
                CoreError::Io(io) if io.kind() == std::io::ErrorKind::NotFound => {
                    "missing".to_string()
                }
                error if is_retired_schema_error(error) => "incompatible".to_string(),
                error => format!("unreadable: {error}"),
            };
            return Ok(NoteEmbeddingDetails::without_sidecar(
                status,
                expected.model_id,
                expected.dimensions,
            ));
        }
    };
    let status = if sidecar.note_ulid != note.id.ulid() || !sidecar.is_compatible_with(&expected) {
        "incompatible"
    } else if !sidecar.is_fully_fresh(&note, &freshness) {
        "stale"
    } else {
        "fresh"
    };
    Ok(NoteEmbeddingDetails {
        status: status.to_string(),
        generated_at_unix_ms: Some(sidecar.generated_at_unix_ms),
        image_status: image_status(&sidecar, &image_expectation),
        image_vector: sidecar
            .image
            .as_ref()
            .and_then(|image| image.embedding())
            .map(|vector| vector.0.clone()),
        model_id: Some(sidecar.model.model_id),
        dimensions: Some(sidecar.model.dimensions),
        summary_vector: sidecar.summary.as_ref().map(stored_vector),
        full_note_vector: sidecar.full_note.as_ref().map(stored_vector),
    })
}

fn image_status(sidecar: &NoteEmbeddingSidecar, expected: &NoteImageExpectation) -> Option<String> {
    if matches!(expected, NoteImageExpectation::NotApplicable) {
        return None;
    }
    let Some(stored) = sidecar.image.as_ref() else {
        return Some(match expected {
            NoteImageExpectation::Unavailable { .. } => "awaiting asset".into(),
            _ => "awaiting embedding".into(),
        });
    };
    if !sidecar.image_is_fresh(expected) {
        return Some("stale".into());
    }
    Some(match &stored.outcome {
        StoredImageOutcome::Vector(_) => "embedded".into(),
        StoredImageOutcome::Unembeddable(reason) => format!("unembeddable: {reason}"),
    })
}

fn stored_vector(stored: &StoredEmbedding) -> Vec<f32> {
    stored.vector.0.clone()
}
