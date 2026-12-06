//! Loading a set of notes' vectors from their synced sidecars, without inference.
//!
//! Search, diagnostics and the graph all read vectors through [`load_embedding_corpus`], so they
//! agree on compatibility and freshness. Each note gets a [`NoteEmbeddingStatus`]: a note with no
//! text is `NoText` whatever is on disk, and a missing, unreadable, foreign-model or wholly stale
//! sidecar is `Awaiting` with its reason. [`EmbeddingCoverage`] counts the same sidecar states the
//! embedding worker queues on (`stale_or_missing_note_ids`), so its totals match pending work.

use serde::{Deserialize, Serialize};

use crate::embeddings::note::{
    note_has_embeddable_text, AwaitingEmbeddingReason, NoteEmbeddingStatus, NoteVectors,
};
use crate::embeddings::repository::configured_model_fingerprint;
use crate::embeddings::sidecar::read_sidecar_for_model_dimensions;
use crate::error::{CoreError, CoreResult};
use crate::model::Note;
use crate::storage::{layout, Book};

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmbeddingCoverage {
    pub total_notes: usize,
    pub fresh_notes: usize,
    /// At least one stored vector is out of date (the note may still be `Embedded` through the
    /// other one, but the worker has work to do).
    pub stale_notes: usize,
    pub missing_notes: usize,
    pub incompatible_notes: usize,
    pub blocked_notes: usize,
}

#[derive(Debug, Clone)]
pub struct LoadedEmbeddingCorpus {
    pub vectors: Vec<NoteVectors>,
    pub coverage: EmbeddingCoverage,
}

pub fn load_embedding_corpus(book: &Book, notes: &[Note]) -> CoreResult<LoadedEmbeddingCorpus> {
    let expected = configured_model_fingerprint(&book.config.embedding)?;
    let mut coverage = EmbeddingCoverage {
        total_notes: notes.len(),
        ..EmbeddingCoverage::default()
    };
    let mut vectors = Vec::with_capacity(notes.len());

    for note in notes {
        let awaiting = |reason| {
            let status = if note_has_embeddable_text(note) {
                NoteEmbeddingStatus::Awaiting(reason)
            } else {
                NoteEmbeddingStatus::NoText
            };
            NoteVectors::without_signal(note, expected.dimensions, status)
        };
        let path = layout::embedding_sidecar_path(&book.root, &note.id);
        let sidecar = match read_sidecar_for_model_dimensions(&path, expected.dimensions) {
            Ok(sidecar) => sidecar,
            Err(CoreError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => {
                coverage.missing_notes += 1;
                vectors.push(awaiting(AwaitingEmbeddingReason::Missing));
                continue;
            }
            Err(error) => {
                tracing::warn!(note = %note.id, error = %error, "ignoring unreadable embedding sidecar");
                coverage.incompatible_notes += 1;
                vectors.push(awaiting(AwaitingEmbeddingReason::Incompatible));
                continue;
            }
        };
        if sidecar.note_ulid != note.id.ulid() || !sidecar.is_compatible_with(&expected) {
            coverage.incompatible_notes += 1;
            vectors.push(awaiting(AwaitingEmbeddingReason::Incompatible));
            continue;
        }
        if sidecar.summary_is_fresh(note) && sidecar.full_note_is_fresh(note) {
            coverage.fresh_notes += 1;
        } else {
            coverage.stale_notes += 1;
        }
        vectors.push(NoteVectors::from_sidecar(note, &sidecar));
    }

    Ok(LoadedEmbeddingCorpus { vectors, coverage })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embeddings::repository::write_test_sidecars;
    use crate::embeddings::sidecar::{write_sidecar_atomic, NoteEmbeddingSidecar};
    use crate::embeddings::{CentroidSource, Embedding};
    use crate::model::ObjectType;

    fn saved_note(book: &Book, title: &str, summary: &str, body: &str) -> Note {
        let mut note = book.new_note(ObjectType::Note, title).unwrap();
        note.summary = summary.into();
        note.body = body.into();
        book.save_note(&note).unwrap();
        note
    }

    #[test]
    fn missing_sidecar_is_reported_without_embedding() {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::create(dir.path().join("book"), "Test").unwrap();
        let note = Note::new(ObjectType::Note, "Title", "syllepsis_001");
        let loaded = load_embedding_corpus(&book, &[note]).unwrap();
        assert_eq!(loaded.coverage.missing_notes, 1);
        assert_eq!(loaded.vectors[0].centroid.magnitude(), 0.0);
        assert_eq!(
            loaded.vectors[0].status,
            NoteEmbeddingStatus::Awaiting(AwaitingEmbeddingReason::Missing)
        );
    }

    #[test]
    fn statuses_distinguish_no_text_incompatible_and_partially_stale_notes() {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::create(dir.path().join("book"), "Test").unwrap();
        let blank = saved_note(&book, "", "", "");
        let foreign_model = saved_note(&book, "Foreign", "", "body");
        let mut body_edited = saved_note(&book, "Edited", "kept summary", "old body");
        write_test_sidecars(&book, &[foreign_model.clone(), body_edited.clone()]);
        // A model change: the sidecar's fingerprint no longer matches the configured model.
        let mut fingerprint = configured_model_fingerprint(&book.config.embedding).unwrap();
        fingerprint.model_revision = "older-revision".into();
        let dimensions = fingerprint.dimensions;
        let foreign = NoteEmbeddingSidecar::new(
            &foreign_model,
            fingerprint,
            None,
            Some(Embedding::new(vec![1.0; dimensions])),
        );
        write_sidecar_atomic(
            &layout::embedding_sidecar_path(&book.root, &foreign_model.id),
            &foreign,
        )
        .unwrap();
        body_edited.body = "new body".into();

        let loaded = load_embedding_corpus(&book, &[blank, foreign_model, body_edited]).unwrap();
        let statuses: Vec<NoteEmbeddingStatus> = loaded
            .vectors
            .iter()
            .map(|vectors| vectors.status)
            .collect();
        assert_eq!(
            statuses,
            vec![
                NoteEmbeddingStatus::NoText,
                NoteEmbeddingStatus::Awaiting(AwaitingEmbeddingReason::Incompatible),
                NoteEmbeddingStatus::Embedded {
                    centroid_source: CentroidSource::Summary,
                    passages_fresh: false,
                },
            ]
        );
        assert_eq!(loaded.coverage.missing_notes, 1);
        assert_eq!(loaded.coverage.incompatible_notes, 1);
        assert_eq!(loaded.coverage.stale_notes, 1);
    }
}
