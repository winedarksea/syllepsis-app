//! The configuration a stored vector's freshness is judged against.
//!
//! A sidecar part is fresh when its source hash matches the note's current content *and* the
//! settings that shape that part's input. [`TextEmbeddingPolicy`] carries the text-side settings:
//! the passage segmentation limits (passage set) and the full-note token budget (full-note
//! vector). Building it once per pass keeps every freshness caller — the corpus loader, the
//! worker's staleness checks, sync conflict ranking — on the same rule.

use crate::config::{EmbeddingConfig, PassageConfig};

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
