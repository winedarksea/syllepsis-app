//! Managed sync must never overwrite a local note it cannot parse (unparseable notes were
//! invisible to `read_all_notes`, so the cloud copy was "reconstructed" over them).

use super::*;
use crate::model::ObjectType;

/// Two books sharing one `book_id`, with one note created on `a` and synced to `b` through cloud.
pub(super) fn note_synced_to_second_device(
    root: &Path,
) -> (Book, Book, MemoryManagedObjectStore, crate::model::Note) {
    let a = book_at(root.join("a"));
    let mut b = book_at(root.join("b"));
    b.metadata.book_id = a.metadata.book_id.clone();
    b.save_metadata().unwrap();
    let mut note = a.new_note(ObjectType::Note, "shared").unwrap();
    note.body = "cloud body".into();
    a.save_note(&note).unwrap();
    let mut remote = MemoryManagedObjectStore::default();
    remote = ManagedCloudSyncEngine::new(&a, remote, "memory")
        .into_store_after_sync()
        .unwrap();
    remote = ManagedCloudSyncEngine::new(&b, remote, "memory")
        .into_store_after_sync()
        .unwrap();
    (a, b, remote, note)
}

fn note_file_on(book: &Book, note: &crate::model::Note) -> PathBuf {
    book.root.join(layout::note_filename(&note.id))
}

#[test]
fn unparseable_local_note_with_readable_id_is_not_overwritten_by_cloud_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let (_a, b, remote, note) = note_synced_to_second_device(tmp.path());
    let path = note_file_on(&b, &note);
    // Readable id, invalid `type`: indexed, but `parse_note` fails.
    let broken = format!(
        "---\nid: {}\ntype: not_a_real_type\n---\nlocal edits never uploaded",
        note.id
    );
    std::fs::write(&path, &broken).unwrap();
    b.store.refresh().unwrap();

    let mut engine = ManagedCloudSyncEngine::new(&b, remote, "memory");
    let report = engine.sync().unwrap();

    assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
    assert!(report.reconstructed_notes.is_empty());
    assert_eq!(
        report.skipped_unparseable_notes,
        vec![note.id.as_str().to_string()]
    );
}

#[test]
fn local_note_with_unreadable_frontmatter_is_not_overwritten_by_cloud_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let (_a, b, remote, note) = note_synced_to_second_device(tmp.path());
    let path = note_file_on(&b, &note);
    // No readable id at all: not indexed, only listed by path.
    let broken = "---\nid: [unterminated\n---\nlocal edits never uploaded".to_string();
    std::fs::write(&path, &broken).unwrap();
    b.store.refresh().unwrap();

    let mut engine = ManagedCloudSyncEngine::new(&b, remote, "memory");
    let report = engine.sync().unwrap();

    assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
    assert!(report.reconstructed_notes.is_empty());
}

#[test]
fn unparseable_local_note_keeps_its_embedding_and_manifest_record() {
    let tmp = tempfile::tempdir().unwrap();
    let (_a, b, remote, note) = note_synced_to_second_device(tmp.path());
    let embedding = layout::embeddings_dir(&b.root).join(format!("{}.svec", note.id.ulid()));
    std::fs::create_dir_all(embedding.parent().unwrap()).unwrap();
    std::fs::write(&embedding, b"embedding bytes").unwrap();
    std::fs::write(
        note_file_on(&b, &note),
        format!("---\nid: {}\ntype: not_a_real_type\n---\nbroken", note.id),
    )
    .unwrap();
    b.store.refresh().unwrap();

    let mut engine = ManagedCloudSyncEngine::new(&b, remote, "memory");
    engine.sync().unwrap();

    assert!(
        embedding.exists(),
        "a broken note's embedding is not an orphan"
    );
    let manifest = engine.load_manifest().unwrap().unwrap();
    assert!(
        manifest
            .notes
            .iter()
            .any(|record| record.note.id == note.id),
        "the cloud record of a locally unparseable note must be carried forward"
    );
}
