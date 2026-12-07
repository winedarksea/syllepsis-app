//! The image part of a generated sidecar: embedded once, reused while the bytes and settings are
//! unchanged, re-embedded when the asset changes, kept while the asset is not on disk.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use super::*;
use crate::config::ImageEmbeddingConfig;
use crate::embeddings::sidecar_images::StoredImageOutcome;
use crate::embeddings::test_images::{picture_note, replace_picture};
use crate::embeddings::{Embedding, HashingEmbedder};

const DIMENSIONS: usize = 256;
const RED: [u8; 3] = [200, 30, 30];
const BLUE: [u8; 3] = [30, 30, 200];

/// The hashing embedder under the configured model's name, counting image calls; `verdict` makes
/// every image unembeddable.
struct ImageCountingProvider {
    text: HashingEmbedder,
    image_calls: AtomicUsize,
    verdict: Mutex<Option<String>>,
}

impl ImageCountingProvider {
    fn new() -> Self {
        ImageCountingProvider {
            text: HashingEmbedder::new(DIMENSIONS),
            image_calls: AtomicUsize::new(0),
            verdict: Mutex::new(None),
        }
    }

    fn calls(&self) -> usize {
        self.image_calls.load(Ordering::SeqCst)
    }
}

impl crate::embeddings::ProviderInfo for ImageCountingProvider {
    fn name(&self) -> &str {
        manifest::EMBEDDINGGEMMA_ID
    }
}

impl EmbeddingProvider for ImageCountingProvider {
    fn dimensions(&self) -> usize {
        DIMENSIONS
    }

    fn embed(&self, text: &str) -> Embedding {
        self.text.embed(text)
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

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Test").unwrap();
    assert_eq!(
        configured_model_fingerprint(&book.config.embedding)
            .unwrap()
            .dimensions,
        DIMENSIONS
    );
    (dir, book)
}

fn generate(book: &Book, provider: &ImageCountingProvider, note: &Note) -> NoteEmbeddingSidecar {
    generate_note_sidecar(book, provider, note)
        .unwrap()
        .unwrap()
}

#[test]
fn a_picture_is_embedded_once_and_reused_while_unchanged() {
    let (_dir, book) = book();
    let (note, _) = picture_note(&book, RED, 64, 48);
    let provider = ImageCountingProvider::new();
    assert!(note_embedding_is_stale(&book, &note).unwrap());

    let first = generate(&book, &provider, &note);
    let image = first
        .image
        .clone()
        .expect("picture notes carry an image part");
    assert_eq!(image.asset_uuid, note.asset.as_ref().unwrap().uuid);
    assert!(image.embedding().is_some());
    assert!(!note_embedding_is_stale(&book, &note).unwrap());

    let second = generate(&book, &provider, &note);
    assert_eq!(provider.calls(), 1, "a fresh image part is reused");
    assert_eq!(second.image, Some(image));
}

#[test]
fn replacing_the_asset_re_embeds_the_image() {
    let (_dir, book) = book();
    let (note, path) = picture_note(&book, RED, 64, 48);
    let provider = ImageCountingProvider::new();
    let first = generate(&book, &provider, &note).image.unwrap();

    replace_picture(&path, BLUE);
    assert!(note_embedding_is_stale(&book, &note).unwrap());
    let second = generate(&book, &provider, &note).image.unwrap();
    assert_eq!(provider.calls(), 2);
    assert_ne!(second.source_hash, first.source_hash);
    assert_ne!(second.embedding(), first.embedding());
    assert!(!note_embedding_is_stale(&book, &note).unwrap());
}

#[test]
fn an_unembeddable_verdict_is_stored_and_not_retried() {
    let (_dir, book) = book();
    let (note, _) = picture_note(&book, RED, 64, 48);
    let provider = ImageCountingProvider::new();
    *provider.verdict.lock().unwrap() = Some("degenerate image".into());

    let first = generate(&book, &provider, &note).image.unwrap();
    assert_eq!(
        first.outcome,
        StoredImageOutcome::Unembeddable("degenerate image".into())
    );
    assert!(first.embedding().is_none());
    assert!(!note_embedding_is_stale(&book, &note).unwrap());
    generate(&book, &provider, &note);
    assert_eq!(provider.calls(), 1);
}

#[test]
fn a_missing_asset_keeps_the_stored_image_part() {
    let (_dir, book) = book();
    let (note, path) = picture_note(&book, RED, 64, 48);
    let provider = ImageCountingProvider::new();
    let stored = generate(&book, &provider, &note).image.unwrap();

    // Still syncing, say: the note arrived but its bytes have not.
    std::fs::remove_file(&path).unwrap();
    assert!(!note_embedding_is_stale(&book, &note).unwrap());
    let kept = generate(&book, &provider, &note).image;
    assert_eq!(kept, Some(stored));
    assert_eq!(provider.calls(), 1);
}

#[test]
fn image_settings_shape_freshness() {
    let (_dir, mut book) = book();
    let (note, _) = picture_note(&book, RED, 64, 48);
    let provider = ImageCountingProvider::new();
    let first = generate(&book, &provider, &note).image.unwrap();

    book.config.embedding.images.soft_token_budget = 560;
    assert!(note_embedding_is_stale(&book, &note).unwrap());
    let rebudgeted = generate(&book, &provider, &note).image.unwrap();
    assert_ne!(rebudgeted.source_hash, first.source_hash);

    book.config.embedding.images.enabled = false;
    assert!(note_embedding_is_stale(&book, &note).unwrap());
    assert_eq!(generate(&book, &provider, &note).image, None);
    assert!(!note_embedding_is_stale(&book, &note).unwrap());
    assert_eq!(provider.calls(), 2);
}

#[test]
fn a_sweep_shares_one_freshness_context() {
    let (_dir, book) = book();
    let (red, _) = picture_note(&book, RED, 64, 48);
    let (blue, _) = picture_note(&book, BLUE, 48, 64);
    let provider = ImageCountingProvider::new();
    generate(&book, &provider, &red);
    let freshness = EmbeddingFreshnessContext::for_book(&book);
    assert!(!note_embedding_is_stale_in(&book, &red, &freshness).unwrap());
    assert!(note_embedding_is_stale_in(&book, &blue, &freshness).unwrap());
    assert_eq!(
        stale_or_missing_note_ids(&book, &[red, blue.clone()]).unwrap(),
        vec![blue.id.to_string()]
    );
}
