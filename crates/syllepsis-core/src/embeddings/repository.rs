//! Writing and checking synced embedding sidecars: the configured model fingerprint, sidecar
//! generation with its privacy re-checks, and staleness queries for the embedding worker. Reading
//! a corpus of vectors lives in [`super::corpus_loader`].

use sha2::Digest;

use crate::config::EmbeddingConfig;
use crate::embeddings::freshness::TextEmbeddingPolicy;
use crate::embeddings::passage_set::build_passage_set;
use crate::embeddings::sidecar::{
    read_sidecar_for_model_dimensions, write_sidecar_atomic, EmbeddingModelFingerprint,
    NoteEmbeddingSidecar, INPUT_POLICY_VERSION,
};
use crate::embeddings::EmbeddingProvider;
use crate::error::{CoreError, CoreResult};
use crate::model::Note;
use crate::onnx::manifest::{self, Quantization};
use crate::search::CategoryPrivacyFlags;
use crate::storage::{layout, Book, NoteStore};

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
    let text_policy = TextEmbeddingPolicy::from_config(&book.config.embedding);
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
        Some(sidecar) if sidecar.full_note_is_fresh(note, &text_policy) => sidecar
            .full_note
            .as_ref()
            .map(|stored| stored.vector.clone()),
        _ => provider.embed_full_note(note)?,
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
    // Embedding is slow; the note may have been locked or excluded while it ran. Re-check just
    // before writing, and again after: a lock that saved the note and purged the sidecar between
    // the two would otherwise be undone by this write.
    if !stored_note_permits_sidecar(book, note)? {
        remove_sidecar_if_present(&path)?;
        return Ok(None);
    }
    // Passages live in the same file, so every gate above and below covers them too.
    let sidecar = NoteEmbeddingSidecar::new(note, expected, &text_policy, summary, full_note)
        .with_passage_set(passage_set);
    write_sidecar_atomic(&path, &sidecar)?;
    if !stored_note_permits_sidecar(book, note)? {
        remove_sidecar_if_present(&path)?;
        return Ok(None);
    }
    Ok(Some(sidecar))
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
    let text_policy = TextEmbeddingPolicy::from_config(&book.config.embedding);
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
            !sidecar.is_compatible_with(&expected) || !sidecar.is_fully_fresh(note, &text_policy)
        })
        .map(|note| note.id.to_string())
        .collect())
}

pub fn note_embedding_is_stale(book: &Book, note: &Note) -> CoreResult<bool> {
    let expected = configured_model_fingerprint(&book.config.embedding)?;
    let path = layout::embedding_sidecar_path(&book.root, &note.id);
    let Ok(sidecar) = read_sidecar_for_model_dimensions(&path, expected.dimensions) else {
        return Ok(true);
    };
    let text_policy = TextEmbeddingPolicy::from_config(&book.config.embedding);
    Ok(!sidecar.is_compatible_with(&expected) || !sidecar.is_fully_fresh(note, &text_policy))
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
    let note = book.store.read_all_notes().ok().and_then(|notes| {
        notes
            .into_iter()
            .find(|note| note.id.ulid() == sidecar.note_ulid)
    });
    let text_policy = TextEmbeddingPolicy::from_config(&book.config.embedding);
    let fresh_fields = note
        .as_ref()
        .map(|note| {
            u8::from(sidecar.summary_is_fresh(note))
                + u8::from(sidecar.full_note_is_fresh(note, &text_policy))
                + u8::from(sidecar.passage_set_is_fresh(note, &text_policy.passages))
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
            &TextEmbeddingPolicy::from_config(&book.config.embedding),
            summary,
            full_note,
        )
        .with_passage_set(passage_set);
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
mod tests {
    use super::*;
    use crate::embeddings::HashingEmbedder;
    use crate::model::ObjectType;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn incompatible_provider_cannot_write_canonical_sidecar() {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::create(dir.path().join("book"), "Test").unwrap();
        let note = Note::new(ObjectType::Note, "Title", "syllepsis_001");
        let provider = HashingEmbedder::new(256);
        assert!(generate_note_sidecar(&book, &provider, &note).is_err());
    }

    struct CountingProvider {
        summary_calls: AtomicUsize,
        full_calls: AtomicUsize,
    }

    impl crate::embeddings::ProviderInfo for CountingProvider {
        fn name(&self) -> &str {
            manifest::EMBEDDINGGEMMA_ID
        }
    }

    impl EmbeddingProvider for CountingProvider {
        fn dimensions(&self) -> usize {
            256
        }

        fn embed(&self, _text: &str) -> crate::embeddings::Embedding {
            crate::embeddings::Embedding::zeros(256)
        }

        fn embed_note_summary(
            &self,
            note: &Note,
        ) -> CoreResult<Option<crate::embeddings::Embedding>> {
            self.summary_calls.fetch_add(1, Ordering::SeqCst);
            Ok((!note.summary.is_empty()).then(|| unit_vector(0)))
        }

        fn embed_full_note(
            &self,
            _note: &Note,
        ) -> CoreResult<Option<crate::embeddings::Embedding>> {
            self.full_calls.fetch_add(1, Ordering::SeqCst);
            Ok(Some(unit_vector(1)))
        }
    }

    fn unit_vector(index: usize) -> crate::embeddings::Embedding {
        let mut values = vec![0.0; 256];
        values[index] = 1.0;
        crate::embeddings::Embedding::new(values)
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
        let provider = CountingProvider {
            summary_calls: AtomicUsize::new(0),
            full_calls: AtomicUsize::new(0),
        };
        generate_note_sidecar(&book, &provider, &note).unwrap();
        note.summary = "second".into();
        book.save_note(&note).unwrap();
        generate_note_sidecar(&book, &provider, &note).unwrap();
        assert_eq!(provider.summary_calls.load(Ordering::SeqCst), 2);
        assert_eq!(provider.full_calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn generated_sidecar_stores_passages_and_reuses_unchanged_ones() {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::create(dir.path().join("book"), "Test").unwrap();
        let provider = HashingEmbedder::new(256);
        let fingerprint = configured_model_fingerprint(&book.config.embedding).unwrap();
        assert_eq!(fingerprint.dimensions, 256);
        let paragraph = |word: &str| vec![word; 30].join(" ");
        let mut note = book.new_note(ObjectType::Note, "Title").unwrap();
        note.body = format!("{}\n\n{}", paragraph("kitchen"), paragraph("garden"));
        book.save_note(&note).unwrap();
        let provider = NamedAsConfiguredModel(provider);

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

    /// The hashing embedder under the configured model's name, so the generator accepts it.
    struct NamedAsConfiguredModel(HashingEmbedder);

    impl crate::embeddings::ProviderInfo for NamedAsConfiguredModel {
        fn name(&self) -> &str {
            manifest::EMBEDDINGGEMMA_ID
        }
    }

    impl EmbeddingProvider for NamedAsConfiguredModel {
        fn dimensions(&self) -> usize {
            self.0.dimensions()
        }
        fn embed(&self, text: &str) -> crate::embeddings::Embedding {
            self.0.embed(text)
        }
    }
}
