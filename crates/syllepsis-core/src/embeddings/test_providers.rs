//! Test helper: the offline hashing embedder under the configured model's name (so the sidecar
//! generator accepts it), counting each kind of embedding call. `verdict` makes every image
//! unembeddable.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use crate::config::ImageEmbeddingConfig;
use crate::embeddings::image_input::ImageInput;
use crate::embeddings::{
    Embedding, EmbeddingProvider, HashingEmbedder, ImageEmbeddingOutcome, ProviderInfo,
};
use crate::error::CoreResult;
use crate::model::Note;
use crate::onnx::manifest::EMBEDDINGGEMMA_ID;

/// Test books use 256-dimension Matryoshka vectors (see `configured_model_fingerprint`).
pub(crate) const TEST_BOOK_DIMENSIONS: usize = 256;

pub(crate) struct ConfiguredModelProvider {
    text: HashingEmbedder,
    summary_calls: AtomicUsize,
    full_note_calls: AtomicUsize,
    image_calls: AtomicUsize,
    pub(crate) verdict: Mutex<Option<String>>,
}

impl ConfiguredModelProvider {
    pub(crate) fn new() -> Self {
        ConfiguredModelProvider {
            text: HashingEmbedder::new(TEST_BOOK_DIMENSIONS),
            summary_calls: AtomicUsize::new(0),
            full_note_calls: AtomicUsize::new(0),
            image_calls: AtomicUsize::new(0),
            verdict: Mutex::new(None),
        }
    }

    pub(crate) fn summary_calls(&self) -> usize {
        self.summary_calls.load(Ordering::SeqCst)
    }

    pub(crate) fn full_note_calls(&self) -> usize {
        self.full_note_calls.load(Ordering::SeqCst)
    }

    pub(crate) fn image_calls(&self) -> usize {
        self.image_calls.load(Ordering::SeqCst)
    }
}

impl ProviderInfo for ConfiguredModelProvider {
    fn name(&self) -> &str {
        EMBEDDINGGEMMA_ID
    }
}

impl EmbeddingProvider for ConfiguredModelProvider {
    fn dimensions(&self) -> usize {
        TEST_BOOK_DIMENSIONS
    }

    fn embed(&self, text: &str) -> Embedding {
        self.text.embed(text)
    }

    fn embed_note_summary(&self, note: &Note) -> CoreResult<Option<Embedding>> {
        self.summary_calls.fetch_add(1, Ordering::SeqCst);
        self.text.embed_note_summary(note)
    }

    fn embed_full_note(&self, note: &Note) -> CoreResult<Option<Embedding>> {
        self.full_note_calls.fetch_add(1, Ordering::SeqCst);
        self.text.embed_full_note(note)
    }

    fn embed_image(
        &self,
        image: &ImageInput,
        config: &ImageEmbeddingConfig,
    ) -> CoreResult<ImageEmbeddingOutcome> {
        self.image_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(reason) = self.verdict.lock().unwrap().clone() {
            return Ok(ImageEmbeddingOutcome::Unembeddable(reason));
        }
        self.text.embed_image(image, config)
    }
}
