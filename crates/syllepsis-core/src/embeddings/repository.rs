//! Writing and checking synced embedding sidecars: the configured model fingerprint, sidecar
//! generation with its privacy re-checks, and staleness queries for the embedding worker. Reading
//! a corpus of vectors lives in [`super::corpus_loader`].

use sha2::Digest;

use crate::config::EmbeddingConfig;
use crate::embeddings::device_capability::EmbeddingDeviceCapability;
use crate::embeddings::freshness::EmbeddingFreshnessContext;
use crate::embeddings::image_input::ImageInput;
use crate::embeddings::image_source::{image_source_hash, NoteImageExpectation};
use crate::embeddings::passage_set::build_passage_set;
use crate::embeddings::sidecar::{
    read_sidecar_for_model_dimensions, write_sidecar_atomic, EmbeddingModelFingerprint,
    NoteEmbeddingSidecar, INPUT_POLICY_VERSION,
};
use crate::embeddings::sidecar_images::StoredImageEmbedding;
use crate::embeddings::EmbeddingProvider;
use crate::embeddings::ImageEmbeddingOutcome;
use crate::error::{CoreError, CoreResult};
use crate::model::Note;
use crate::onnx::manifest::{self, Quantization};
use crate::search::CategoryPrivacyFlags;
use crate::storage::{layout, Book};

pub fn configured_model_fingerprint(
    config: &EmbeddingConfig,
) -> CoreResult<EmbeddingModelFingerprint> {
    let model = manifest::builtin(&config.model_id)
        .ok_or_else(|| CoreError::Model(format!("unknown embedding model {}", config.model_id)))?;
    let dimensions = config
        .matryoshka_dims
        .filter(|dimensions| *dimensions > 0)
        .unwrap_or(model.hidden_size)
        .min(model.hidden_size);
    Ok(EmbeddingModelFingerprint {
        model_id: model.id,
        model_revision: model.revision,
        quantization: quantization_name(model.quantization).to_string(),
        dimensions,
        input_policy_version: INPUT_POLICY_VERSION.to_string(),
    })
}

/// Embed `note` and write its sidecar. `note` is the snapshot the job read when it was queued; the
/// stored note is re-read before and after writing, and `Ok(None)` means nothing was kept because
/// the note was deleted, PIN-locked, or excluded from search in the meantime (any existing sidecar
/// is removed then, so a lock that raced the job leaves no plaintext-derived vector behind).
pub fn generate_note_sidecar(
    book: &Book,
    provider: &dyn EmbeddingProvider,
    note: &Note,
) -> CoreResult<Option<NoteEmbeddingSidecar>> {
    generate_note_sidecar_for_device(book, provider, note, &EmbeddingDeviceCapability::default())
}

/// [`generate_note_sidecar`] on a device that may decline parts (see
/// [`EmbeddingDeviceCapability`]). It writes the parts it makes and keeps every stored part that
/// is still fresh; a declined part that is stale is left out, so a bigger device's complete
/// sidecar outranks this one in sync and replaces it.
pub fn generate_note_sidecar_for_device(
    book: &Book,
    provider: &dyn EmbeddingProvider,
    note: &Note,
    capability: &EmbeddingDeviceCapability,
) -> CoreResult<Option<NoteEmbeddingSidecar>> {
    let expected = configured_model_fingerprint(&book.config.embedding)?;
    if provider.name() != expected.model_id {
        return Err(CoreError::Model(format!(
            "active embedding provider {} does not match configured model {}",
            provider.name(),
            expected.model_id
        )));
    }
    if provider.dimensions() != expected.dimensions {
        return Err(CoreError::Model(format!(
            "active embedding provider emitted {} dimensions; expected {}",
            provider.dimensions(),
            expected.dimensions
        )));
    }
    let freshness = EmbeddingFreshnessContext::for_book_on_device(book, *capability);
    let text_policy = &freshness.text;
    let path = layout::embedding_sidecar_path(&book.root, &note.id);
    if !stored_note_permits_sidecar(book, note)? {
        remove_sidecar_if_present(&path)?;
        return Ok(None);
    }
    let existing = read_sidecar_for_model_dimensions(&path, expected.dimensions)
        .ok()
        .filter(|sidecar| sidecar.is_compatible_with(&expected));
    let summary = match existing.as_ref() {
        Some(sidecar) if sidecar.summary_is_fresh(note) => {
            sidecar.summary.as_ref().map(|stored| stored.vector.clone())
        }
        _ => provider.embed_note_summary(note)?,
    };
    let full_note = match existing.as_ref() {
        Some(sidecar) if sidecar.full_note_is_fresh(note, text_policy) => sidecar
            .full_note
            .as_ref()
            .map(|stored| stored.vector.clone()),
        _ if freshness.device_produces_full_note(note) => provider.embed_full_note(note)?,
        _ => None,
    };
    let passage_set = build_passage_set(
        provider,
        note,
        &book.config.embedding.passages,
        &book.metadata.book_id,
        existing
            .as_ref()
            .and_then(|sidecar| sidecar.passage_set.as_ref()),
    )?;
    let image = if capability.embed_images {
        note_image_embedding(
            provider,
            &freshness,
            note,
            existing.as_ref().and_then(|sidecar| sidecar.image.as_ref()),
        )?
    } else {
        existing
            .as_ref()
            .filter(|sidecar| sidecar.image_is_fresh(&freshness.image_expectation(note)))
            .and_then(|sidecar| sidecar.image.clone())
    };
    // Embedding is slow; the note may have been locked or excluded while it ran. Re-check just
    // before writing, and again after: a lock that saved the note and purged the sidecar between
    // the two would otherwise be undone by this write.
    if !stored_note_permits_sidecar(book, note)? {
        remove_sidecar_if_present(&path)?;
        return Ok(None);
    }
    // Passages live in the same file, so every gate above and below covers them too.
    let sidecar = NoteEmbeddingSidecar::new(note, expected, text_policy, summary, full_note)
        .with_passage_set(passage_set)
        .with_image(image);
    write_sidecar_atomic(&path, &sidecar)?;
    if !stored_note_permits_sidecar(book, note)? {
        remove_sidecar_if_present(&path)?;
        return Ok(None);
    }
    Ok(Some(sidecar))
}

/// The image part to store: a fresh stored part is reused, otherwise the image is embedded. Its
/// source hash is taken from the bytes actually embedded, so a file replaced mid-job is judged
/// by what the vector describes. An image not on disk keeps a stored part of the same asset.
fn note_image_embedding(
    provider: &dyn EmbeddingProvider,
    freshness: &EmbeddingFreshnessContext,
    note: &Note,
    existing: Option<&StoredImageEmbedding>,
) -> CoreResult<Option<StoredImageEmbedding>> {
    let keep_if_same_asset = |asset_uuid: &str| {
        existing
            .filter(|stored| stored.asset_uuid == asset_uuid)
            .cloned()
    };
    let source = match freshness.image_expectation(note) {
        NoteImageExpectation::NotApplicable => return Ok(None),
        NoteImageExpectation::Unavailable { asset_uuid } => {
            return Ok(keep_if_same_asset(&asset_uuid))
        }
        NoteImageExpectation::Available(source) => source,
    };
    if let Some(stored) = existing.filter(|stored| stored.source_hash == source.source_hash) {
        // Same bytes under a new asset (re-imported, say): re-key the part to the current asset,
        // or it would be dropped as another asset's while the current one is still syncing.
        return Ok(Some(StoredImageEmbedding {
            asset_uuid: source.asset_uuid.clone(),
            ..stored.clone()
        }));
    }
    let bytes = match std::fs::read(&source.path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(keep_if_same_asset(&source.asset_uuid))
        }
        Err(error) => return Err(error.into()),
    };
    let config = freshness.images.config();
    let image = ImageInput::from_bytes(bytes);
    let source_hash = image_source_hash(&image.content_sha256, config);
    Ok(Some(match provider.embed_image(&image, config)? {
        ImageEmbeddingOutcome::Embedded(vector) => {
            StoredImageEmbedding::vector(&source.asset_uuid, source_hash, vector)
        }
        ImageEmbeddingOutcome::Unembeddable(reason) => {
            StoredImageEmbedding::unembeddable(&source.asset_uuid, source_hash, &reason)
        }
    }))
}

fn read_stored_note(book: &Book, note: &Note) -> CoreResult<Option<Note>> {
    book.store.read_note_if_exists(&note.id)
}

/// Both the queued snapshot and the note as stored now may have search artifacts, with category
/// flags applied: a note in a hiding or search-excluded category is never embedded.
fn stored_note_permits_sidecar(book: &Book, note: &Note) -> CoreResult<bool> {
    let category_privacy = CategoryPrivacyFlags::for_book(book)?;
    Ok(category_privacy.note_may_have_search_artifacts(note)
        && read_stored_note(book, note)?
            .is_some_and(|stored| category_privacy.note_may_have_search_artifacts(&stored)))
}

fn remove_sidecar_if_present(path: &std::path::Path) -> CoreResult<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

pub fn stale_or_missing_note_ids(book: &Book, notes: &[Note]) -> CoreResult<Vec<String>> {
    let expected = configured_model_fingerprint(&book.config.embedding)?;
    let freshness = EmbeddingFreshnessContext::for_book(book);
    let category_privacy = CategoryPrivacyFlags::for_book(book)?;
    Ok(notes
        .iter()
        // Locked/excluded/category-hidden notes are never embedded, so they are never pending work.
        .filter(|note| category_privacy.note_may_have_search_artifacts(note))
        .filter(|note| {
            let path = layout::embedding_sidecar_path(&book.root, &note.id);
            let Ok(sidecar) = read_sidecar_for_model_dimensions(&path, expected.dimensions) else {
                return true;
            };
            !sidecar.is_compatible_with(&expected) || sidecar.has_work_for_device(note, &freshness)
        })
        .map(|note| note.id.to_string())
        .collect())
}

pub fn note_embedding_is_stale(book: &Book, note: &Note) -> CoreResult<bool> {
    note_embedding_is_stale_in(book, note, &EmbeddingFreshnessContext::for_book(book))
}

/// Whether `note` has embedding work this device can do: [`note_embedding_is_stale`] with the
/// parts a device declines left out (see [`NoteEmbeddingSidecar::has_work_for_device`]).
pub fn note_embedding_is_stale_on_device(
    book: &Book,
    note: &Note,
    capability: &EmbeddingDeviceCapability,
) -> CoreResult<bool> {
    note_embedding_is_stale_in(
        book,
        note,
        &EmbeddingFreshnessContext::for_book_on_device(book, *capability),
    )
}

/// [`note_embedding_is_stale`] for a sweep over many notes: one context means one asset-registry
/// scan for the whole sweep instead of one per image note.
pub fn note_embedding_is_stale_in(
    book: &Book,
    note: &Note,
    freshness: &EmbeddingFreshnessContext,
) -> CoreResult<bool> {
    let expected = configured_model_fingerprint(&book.config.embedding)?;
    let path = layout::embedding_sidecar_path(&book.root, &note.id);
    let Ok(sidecar) = read_sidecar_for_model_dimensions(&path, expected.dimensions) else {
        return Ok(true);
    };
    Ok(!sidecar.is_compatible_with(&expected) || sidecar.has_work_for_device(note, freshness))
}

/// Deterministic preference used when two devices generated the same note's sidecar concurrently.
/// Current-content/model matches outrank recency; the content hash is the final convergence tie.
pub fn sidecar_preference_rank(book: &Book, bytes: &[u8]) -> (bool, u8, i64, String) {
    let content_hash = format!("{:x}", sha2::Sha256::digest(bytes));
    let Ok(sidecar) = crate::embeddings::sidecar::decode(bytes) else {
        return (false, 0, i64::MIN, content_hash);
    };
    let compatible = configured_model_fingerprint(&book.config.embedding)
        .map(|expected| sidecar.is_compatible_with(&expected))
        .unwrap_or(false);
    // Found through the in-memory id index, then one file read: a full note scan per call made a
    // sync pass ranking N concurrent records cost N whole-book reads.
    let note = book
        .store
        .indexed_note_ids_including_unparseable()
        .into_iter()
        .find(|id| id.ulid() == sidecar.note_ulid)
        .and_then(|id| book.store.read_note_if_exists(&id).ok().flatten());
    let freshness = EmbeddingFreshnessContext::for_book(book);
    let fresh_fields = note
        .as_ref()
        .map(|note| {
            u8::from(sidecar.summary_is_fresh(note))
                + u8::from(sidecar.full_note_is_fresh(note, &freshness.text))
                + u8::from(sidecar.passage_set_is_fresh(note, &freshness.text.passages))
                + u8::from(sidecar.image_is_fresh(&freshness.image_expectation(note)))
        })
        .unwrap_or(0);
    (
        compatible,
        fresh_fields,
        sidecar.generated_at_unix_ms,
        content_hash,
    )
}

fn quantization_name(quantization: Quantization) -> &'static str {
    match quantization {
        Quantization::Fp32 => "fp32",
        Quantization::Fp16 => "fp16",
        Quantization::Int8 => "int8",
        Quantization::Q4 => "q4",
        Quantization::Q4F16 => "q4f16",
        Quantization::Q2F16 => "q2f16",
    }
}

#[cfg(test)]
pub(crate) fn write_test_sidecars(book: &Book, notes: &[Note]) {
    use crate::embeddings::HashingEmbedder;

    let fingerprint = configured_model_fingerprint(&book.config.embedding).unwrap();
    let provider = HashingEmbedder::new(fingerprint.dimensions);
    let freshness = EmbeddingFreshnessContext::for_book(book);
    for note in notes {
        let (summary, full_note) = provider.embed_note_fields(note).unwrap();
        let passage_set = build_passage_set(
            &provider,
            note,
            &book.config.embedding.passages,
            &book.metadata.book_id,
            None,
        )
        .unwrap();
        let sidecar = NoteEmbeddingSidecar::new(
            note,
            fingerprint.clone(),
            &freshness.text,
            summary,
            full_note,
        )
        .with_passage_set(passage_set)
        .with_image(note_image_embedding(&provider, &freshness, note, None).unwrap());
        write_sidecar_atomic(
            &layout::embedding_sidecar_path(&book.root, &note.id),
            &sidecar,
        )
        .unwrap();
    }
}

#[cfg(test)]
#[path = "repository_tests_privacy.rs"]
mod privacy_tests;

#[cfg(test)]
#[path = "repository_image_tests.rs"]
mod image_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embeddings::test_providers::{ConfiguredModelProvider, TEST_BOOK_DIMENSIONS};
    use crate::embeddings::HashingEmbedder;
    use crate::model::ObjectType;

    #[test]
    fn incompatible_provider_cannot_write_canonical_sidecar() {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::create(dir.path().join("book"), "Test").unwrap();
        let note = Note::new(ObjectType::Note, "Title", "syllepsis_001");
        let provider = HashingEmbedder::new(256);
        assert!(generate_note_sidecar(&book, &provider, &note).is_err());
    }

    #[test]
    fn summary_change_reuses_fresh_full_note_vector() {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::create(dir.path().join("book"), "Test").unwrap();
        // Saved: the generator re-reads the stored note and skips ones that no longer exist.
        let mut note = book.new_note(ObjectType::Note, "Title").unwrap();
        note.summary = "first".into();
        note.body = "body".into();
        book.save_note(&note).unwrap();
        let provider = ConfiguredModelProvider::new();
        generate_note_sidecar(&book, &provider, &note).unwrap();
        note.summary = "second".into();
        book.save_note(&note).unwrap();
        generate_note_sidecar(&book, &provider, &note).unwrap();
        assert_eq!(provider.summary_calls(), 2);
        assert_eq!(provider.full_note_calls(), 1);
    }

    #[test]
    fn generated_sidecar_stores_passages_and_reuses_unchanged_ones() {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::create(dir.path().join("book"), "Test").unwrap();
        let fingerprint = configured_model_fingerprint(&book.config.embedding).unwrap();
        assert_eq!(fingerprint.dimensions, TEST_BOOK_DIMENSIONS);
        let paragraph = |word: &str| vec![word; 30].join(" ");
        let mut note = book.new_note(ObjectType::Note, "Title").unwrap();
        note.body = format!("{}\n\n{}", paragraph("kitchen"), paragraph("garden"));
        book.save_note(&note).unwrap();
        let provider = ConfiguredModelProvider::new();

        let first = generate_note_sidecar(&book, &provider, &note)
            .unwrap()
            .unwrap();
        let first_set = first
            .passage_set
            .clone()
            .expect("v2 sidecars carry passages");
        assert_eq!(first_set.passages.len(), 2);
        assert!(!note_embedding_is_stale(&book, &note).unwrap());

        note.body = format!("{}\n\n{}", paragraph("kitchen"), paragraph("attic"));
        book.save_note(&note).unwrap();
        assert!(note_embedding_is_stale(&book, &note).unwrap());
        let second = generate_note_sidecar(&book, &provider, &note)
            .unwrap()
            .unwrap();
        let second_set = second.passage_set.unwrap();
        assert_eq!(second_set.passages[0], first_set.passages[0]);
        assert_ne!(
            second_set.passages[1].text_hash,
            first_set.passages[1].text_hash
        );
        assert!(stale_or_missing_note_ids(&book, &[note])
            .unwrap()
            .is_empty());
    }
}
