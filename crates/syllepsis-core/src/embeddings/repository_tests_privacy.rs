//! Embedding jobs queued before a lock/exclusion must not write (or keep) a sidecar.

use super::*;
use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
use crate::embeddings::Embedding;
use crate::model::ObjectType;

struct UnitVectorProvider;

impl crate::embeddings::ProviderInfo for UnitVectorProvider {
    fn name(&self) -> &str {
        manifest::EMBEDDINGGEMMA_ID
    }
}

impl EmbeddingProvider for UnitVectorProvider {
    fn dimensions(&self) -> usize {
        256
    }

    fn embed(&self, _text: &str) -> Embedding {
        Embedding::zeros(256)
    }

    fn embed_note_summary(&self, _note: &Note) -> CoreResult<Option<Embedding>> {
        Ok(None)
    }

    fn embed_full_note(&self, _note: &Note) -> CoreResult<Option<Embedding>> {
        let mut values = vec![0.0; 256];
        values[0] = 1.0;
        Ok(Some(Embedding::new(values)))
    }
}

fn book_with_note() -> (tempfile::TempDir, Book, Note) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Test").unwrap();
    let mut note = book.new_note(ObjectType::Note, "Diary").unwrap();
    note.body = "secret plaintext".into();
    book.save_note(&note).unwrap();
    (dir, book, note)
}

#[test]
fn queued_job_for_a_since_locked_note_writes_no_sidecar() {
    let (_d, book, snapshot_before_lock) = book_with_note();
    let key = set_book_pin(&book, "1234", None).unwrap();
    set_note_pin_locked(&book, snapshot_before_lock.id.as_str(), true, &key).unwrap();

    // The job still carries the plaintext snapshot it read before the lock.
    let written = generate_note_sidecar(&book, &UnitVectorProvider, &snapshot_before_lock).unwrap();
    assert!(written.is_none());
    assert!(!layout::embedding_sidecar_path(&book.root, &snapshot_before_lock.id).exists());
}

#[test]
fn queued_job_for_a_since_excluded_note_removes_its_existing_sidecar() {
    let (_d, book, snapshot) = book_with_note();
    generate_note_sidecar(&book, &UnitVectorProvider, &snapshot)
        .unwrap()
        .expect("searchable note is embedded");
    let path = layout::embedding_sidecar_path(&book.root, &snapshot.id);
    assert!(path.exists());

    let mut excluded = snapshot.clone();
    excluded.metadata.lifecycle.exclude_from_search = true;
    book.save_note(&excluded).unwrap();

    assert!(generate_note_sidecar(&book, &UnitVectorProvider, &snapshot)
        .unwrap()
        .is_none());
    assert!(!path.exists());
}

#[test]
fn queued_job_for_a_deleted_note_writes_no_sidecar() {
    let (_d, book, snapshot) = book_with_note();
    book.delete_note(&snapshot.id).unwrap();
    assert!(generate_note_sidecar(&book, &UnitVectorProvider, &snapshot)
        .unwrap()
        .is_none());
    assert!(!layout::embedding_sidecar_path(&book.root, &snapshot.id).exists());
}

#[test]
fn locked_and_excluded_notes_are_never_reported_as_needing_embeddings() {
    let (_d, book, note) = book_with_note();
    let mut excluded = note.clone();
    excluded.metadata.lifecycle.exclude_from_search = true;
    assert!(stale_or_missing_note_ids(&book, &[excluded])
        .unwrap()
        .is_empty());
    assert_eq!(stale_or_missing_note_ids(&book, &[note]).unwrap().len(), 1);
}

#[test]
fn notes_in_hiding_or_excluded_categories_are_never_embedded() {
    let (_d, book, note) = book_with_note();
    let mut tagged = note.clone();
    tagged.categories = vec!["vault".into()];
    book.save_note(&tagged).unwrap();
    for (name, hide, exclude) in [("vault", true, false), ("vault", false, true)] {
        let mut category = crate::model::Category::new(name);
        category.hide_tagged_notes = hide;
        category.exclude_from_search = exclude;
        book.store.write_category(&category).unwrap();

        assert!(
            stale_or_missing_note_ids(&book, std::slice::from_ref(&tagged))
                .unwrap()
                .is_empty()
        );
        assert!(generate_note_sidecar(&book, &UnitVectorProvider, &tagged)
            .unwrap()
            .is_none());
        assert!(!layout::embedding_sidecar_path(&book.root, &tagged.id).exists());
    }
}

#[test]
fn a_since_locked_multi_paragraph_note_leaves_no_passage_vectors_behind() {
    let (_d, book, mut snapshot) = book_with_note();
    let paragraph = |word: &str| vec![word; 30].join(" ");
    snapshot.body = format!("{}\n\n{}", paragraph("secret"), paragraph("diary"));
    book.save_note(&snapshot).unwrap();
    let written = generate_note_sidecar(&book, &UnitVectorProvider, &snapshot).unwrap();
    assert!(written
        .unwrap()
        .passage_set
        .is_some_and(|set| set.passages.len() == 2));

    let key = set_book_pin(&book, "1234", None).unwrap();
    set_note_pin_locked(&book, snapshot.id.as_str(), true, &key).unwrap();
    // A job queued before the lock re-runs with the plaintext snapshot: nothing may be kept.
    assert!(generate_note_sidecar(&book, &UnitVectorProvider, &snapshot)
        .unwrap()
        .is_none());
    assert!(!layout::embedding_sidecar_path(&book.root, &snapshot.id).exists());
}
