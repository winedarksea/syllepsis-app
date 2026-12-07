//! The configuration a stored vector's freshness is judged against.
//!
//! A sidecar part is fresh when its source hash matches the note's current content *and* the
//! settings that shape that part's input. [`TextEmbeddingPolicy`] carries the text-side settings:
//! the passage segmentation limits (passage set) and the full-note token budget (full-note
//! vector). [`EmbeddingFreshnessContext`] adds the image side (which image a Picture or Drawing
//! note's vector must describe). Building it once per pass keeps every freshness caller — the
//! corpus loader, the worker's staleness checks, sync conflict ranking — on the same rule.

use crate::config::{EmbeddingConfig, PassageConfig};
use crate::embeddings::image_source::{ImageSourceResolver, NoteImageExpectation};
use crate::model::Note;
use crate::onnx::manifest::builtin;
use crate::storage::Book;

/// Text-side inputs to freshness, taken from the book's [`EmbeddingConfig`].
#[derive(Debug, Clone, PartialEq)]
pub struct TextEmbeddingPolicy {
    /// Full-note token budget; part of the full-note source hash, so changing it re-embeds only
    /// full-note vectors.
    pub max_document_tokens: usize,
    /// Segmentation limits; part of the passage body hash.
    pub passages: PassageConfig,
}

impl TextEmbeddingPolicy {
    pub fn from_config(config: &EmbeddingConfig) -> TextEmbeddingPolicy {
        TextEmbeddingPolicy {
            max_document_tokens: config.max_document_tokens,
            passages: config.passages.clone(),
        }
    }
}

/// Everything one pass judges freshness by: the text policy and the note → image resolver. Built
/// once per pass (the resolver scans assets at most once and shares the book's hash cache).
pub struct EmbeddingFreshnessContext {
    pub text: TextEmbeddingPolicy,
    pub images: ImageSourceResolver,
}

impl EmbeddingFreshnessContext {
    pub fn for_book(book: &Book) -> EmbeddingFreshnessContext {
        let config = &book.config.embedding;
        EmbeddingFreshnessContext {
            text: TextEmbeddingPolicy::from_config(config),
            images: ImageSourceResolver::new(
                &book.root,
                &config.images,
                builtin(&config.model_id).is_some_and(|manifest| manifest.vision.is_some()),
                book.asset_content_hashes.clone(),
            ),
        }
    }

    pub fn image_expectation(&self, note: &Note) -> NoteImageExpectation {
        self.images.resolve(note)
    }
}
