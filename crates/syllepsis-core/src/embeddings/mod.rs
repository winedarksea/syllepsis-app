//! Local, device-side embeddings: the vector half of search and the engine behind the
//! related-carousel and embedding diagnostics.
//!
//! Everything here is platform-agnostic and behind the [`EmbeddingProvider`] seam. The default
//! provider ([`HashingEmbedder`]) needs no model and no network, so the whole pipeline —
//! chunking, per-note/per-category vectors, similarity — works and is fully tested today; an
//! ONNX model run via `ort` / Transformers.js (see llm-ai-features.md, "Local Embeddings")
//! slots in as another `impl EmbeddingProvider` without touching callers. Persisting vectors to
//! persistent vector storage in `_derived/` sits below this same API.

pub mod chunk;
pub mod corpus_loader;
pub mod device_capability;
pub mod freshness;
pub mod hashing;
pub mod image_input;
pub mod image_preprocess;
mod image_resample;
pub mod image_source;
pub mod input;
pub mod note;
pub mod passage_set;
pub mod passage_vectors;
pub mod passages;
pub mod pooling;
pub mod provider;
pub mod quantized;
pub mod repository;
pub mod selection;
pub mod sidecar;
pub mod sidecar_images;
pub mod sidecar_passages;
#[cfg(test)]
pub(crate) mod test_images;
#[cfg(test)]
pub(crate) mod test_providers;
pub mod vector;

#[cfg(feature = "onnx")]
pub mod onnx;
#[cfg(feature = "onnx")]
mod onnx_graph_inputs;
#[cfg(feature = "onnx")]
mod onnx_image;
#[cfg(feature = "onnx")]
mod onnx_vision;
#[cfg(feature = "onnx")]
mod svg_raster;

pub use chunk::{chunk_text, Chunk};
pub use corpus_loader::{
    load_embedding_corpus, load_embedding_corpus_on_device, EmbeddingCoverage,
    LoadedEmbeddingCorpus,
};
pub use device_capability::EmbeddingDeviceCapability;
pub use freshness::{EmbeddingFreshnessContext, TextEmbeddingPolicy};
pub use hashing::HashingEmbedder;
pub use note::{
    category_vector, embed_note, embed_notes, note_has_embeddable_content,
    note_has_embeddable_text, AwaitingEmbeddingReason, CentroidSource, NoteEmbeddingStatus,
    NoteVectors,
};
pub use passage_set::build_passage_set;
pub use passage_vectors::{PassageRef, PassageVectors};
pub use passages::{segment_passages, PassageSpan};
pub use provider::{EmbeddingProvider, ImageEmbeddingOutcome, ProviderInfo};
pub use quantized::{QuantizedEmbedding, QuantizedView};
pub use repository::{
    configured_model_fingerprint, generate_note_sidecar, generate_note_sidecar_for_device,
    note_embedding_is_stale, note_embedding_is_stale_in, note_embedding_is_stale_on_device,
    sidecar_preference_rank, stale_or_missing_note_ids,
};
pub use selection::{
    run_embedding_memory_probe, select_embedder, try_select_embedder,
    try_select_embedder_for_device, try_select_embedder_with_capability,
};
pub use sidecar::{
    full_note_source_hash, read_sidecar, summary_source_hash, write_sidecar_atomic,
    EmbeddingModelFingerprint, NoteEmbeddingSidecar, StoredEmbedding, INPUT_POLICY_VERSION,
};
pub use sidecar_passages::{passage_body_hash, StoredPassage, StoredPassageSet};
pub use vector::Embedding;

#[cfg(feature = "onnx")]
pub use onnx::OnnxEmbedder;
