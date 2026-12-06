use super::*;
use crate::crdt::{CrdtBackend, LwwBackend};
use crate::model::ObjectType;
use crate::storage::atomic::write_atomic;
use crate::storage::layout;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    (dir, book)
}

#[test]
fn set_book_pin_then_unlock_round_trips() {
    let (_d, book) = book();
    assert!(!is_pin_configured(&book));
    let key = set_book_pin(&book, "1234", Some("hint".to_string())).unwrap();
    assert!(is_pin_configured(&book));
    assert_eq!(pin_hint(&book).unwrap().as_deref(), Some("hint"));

    let unlocked = unlock_book(&book, "1234").unwrap();
    assert_eq!(unlocked.key_id(), key.key_id());
    assert!(unlock_book(&book, "0000").is_err());
}

#[test]
fn set_book_pin_refuses_when_already_configured() {
    let (_d, book) = book();
    set_book_pin(&book, "1234", None).unwrap();
    assert!(set_book_pin(&book, "5678", None).is_err());
}

#[test]
fn lock_then_unlock_note_round_trips_content_and_hygiene() {
    let (_d, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let mut note = book.new_note(ObjectType::Note, "diary").unwrap();
    note.summary = "q".into();
    note.body = "secret content".into();
    book.save_note(&note).unwrap();
    crate::embeddings::repository::write_test_sidecars(&book, &[note.clone()]);
    assert!(layout::embedding_sidecar_path(&book.root, &note.id).exists());

    let locked_dto = set_note_pin_locked(&book, note.id.as_str(), true, &key)
        .unwrap()
        .note;
    assert!(locked_dto.pin_locked);
    assert!(!locked_dto.unlocked);
    assert!(locked_dto.summary.is_empty() && locked_dto.body.is_empty());

    let stored = book.store.read_note(&note.id).unwrap();
    assert!(stored.is_pin_locked());
    assert_ne!(stored.body, "secret content");
    // Hygiene: embedding sidecar purged, CRDT sidecar reseeded from ciphertext.
    assert!(!layout::embedding_sidecar_path(&book.root, &note.id).exists());
    let actor = crate::sync::actor_id_for(&book.root).unwrap();
    let sidecar_bytes = std::fs::read(layout::crdt_sidecar_path(&book.root, &note.id)).unwrap();
    let doc = LwwBackend.load_document(&actor, &sidecar_bytes).unwrap();
    assert_eq!(doc.text(), stored.body);
    assert!(!stored.is_searchable());

    // Re-locking must fail; asset notes must refuse entirely.
    assert!(set_note_pin_locked(&book, note.id.as_str(), true, &key).is_err());

    let unlocked_dto = set_note_pin_locked(&book, note.id.as_str(), false, &key)
        .unwrap()
        .note;
    assert!(!unlocked_dto.pin_locked);
    assert_eq!(unlocked_dto.body, "secret content");
    let stored = book.store.read_note(&note.id).unwrap();
    assert!(!stored.is_pin_locked());
    assert_eq!(stored.body, "secret content");
    assert!(stored.is_searchable());
}

#[test]
fn unlock_recovers_from_plaintext_sidecar_when_existing_ciphertext_is_corrupted() {
    let (_d, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let mut note = book.new_note(ObjectType::Note, "old broken lock").unwrap();
    note.summary = "short summary".into();
    note.body = "plaintext body left in an old sidecar".into();
    book.save_note(&note).unwrap();

    // Simulate the initial broken implementation: the old plaintext CRDT history was left
    // behind, then the markdown body ciphertext was later corrupted by a text merge.
    let actor = crate::sync::actor_id_for(&book.root).unwrap();
    let backend = select_crdt_backend(&book.config.sync);
    let plaintext_doc = backend.new_document(&actor, &note.body);
    write_atomic(
        &layout::crdt_sidecar_path(&book.root, &note.id),
        &plaintext_doc.snapshot().unwrap(),
    )
    .unwrap();
    pinlock::encrypt_note(&mut note, &key).unwrap();
    note.body.push('A');
    book.save_note(&note).unwrap();
    assert!(pinlock::decrypt_note(&note, &key).is_err());

    let unlocked = set_note_pin_locked(&book, note.id.as_str(), false, &key)
        .unwrap()
        .note;

    assert!(!unlocked.pin_locked);
    assert_eq!(unlocked.summary, "short summary");
    assert_eq!(unlocked.body, "plaintext body left in an old sidecar");
    let stored = book.store.read_note(&note.id).unwrap();
    assert!(!stored.is_pin_locked());
    assert_eq!(stored.body, "plaintext body left in an old sidecar");
}

#[test]
fn unlock_recovers_from_commentary_base_body_when_sidecar_text_is_corrupted_too() {
    let (_d, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let mut note = book
        .new_note(ObjectType::Note, "old broken lock with commentary")
        .unwrap();
    note.summary = "short summary".into();
    note.body = "body preserved in commentary metadata".into();
    book.save_note(&note).unwrap();

    let mut commentary = book
        .new_commentary_note(
            "rewrite proposal for old broken lock",
            crate::model::CommentaryMetadata::new(
                note.id.clone(),
                crate::model::CommentaryKind::Footnote,
                crate::model::CommentarySource::Ai,
            ),
        )
        .unwrap();
    commentary.commentary.as_mut().unwrap().base_body = Some(note.body.clone());
    book.save_commentary_note(&commentary).unwrap();

    pinlock::encrypt_note(&mut note, &key).unwrap();
    note.body.push('A');
    book.save_note(&note).unwrap();

    // Simulate the Loro-history failure mode: the sidecar loads, but its current text is the
    // same corrupted ciphertext body as the markdown, so it is not a usable plaintext source.
    let actor = crate::sync::actor_id_for(&book.root).unwrap();
    let backend = select_crdt_backend(&book.config.sync);
    let corrupted_doc = backend.new_document(&actor, &note.body);
    write_atomic(
        &layout::crdt_sidecar_path(&book.root, &note.id),
        &corrupted_doc.snapshot().unwrap(),
    )
    .unwrap();

    let unlocked = set_note_pin_locked(&book, note.id.as_str(), false, &key)
        .unwrap()
        .note;

    assert!(!unlocked.pin_locked);
    assert_eq!(unlocked.summary, "short summary");
    assert_eq!(unlocked.body, "body preserved in commentary metadata");
}

#[test]
fn asset_notes_refuse_lock() {
    let (_d, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let mut picture = book.new_note(ObjectType::Picture, "photo").unwrap();
    picture.summary = "caption".into();
    book.save_note(&picture).unwrap();
    assert!(set_note_pin_locked(&book, picture.id.as_str(), true, &key).is_err());
}

#[test]
fn change_book_pin_reencrypts_locked_notes_under_new_key() {
    let (_d, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let mut note = book.new_note(ObjectType::Note, "diary").unwrap();
    note.body = "secret".into();
    book.save_note(&note).unwrap();
    set_note_pin_locked(&book, note.id.as_str(), true, &key).unwrap();

    let new_key = change_book_pin(&book, "1234", "5678", Some("new hint".into()))
        .unwrap()
        .new_key;
    assert_ne!(new_key.key_id(), key.key_id());
    assert_eq!(pin_hint(&book).unwrap().as_deref(), Some("new hint"));

    // Old key no longer verifies; old PIN is rejected outright.
    assert!(unlock_book(&book, "1234").is_err());
    let reverified = unlock_book(&book, "5678").unwrap();
    assert_eq!(reverified.key_id(), new_key.key_id());

    let stored = book.store.read_note(&note.id).unwrap();
    assert_eq!(stored.encryption.as_ref().unwrap().key_id, new_key.key_id());
    assert_eq!(
        pinlock::decrypt_note(&stored, &new_key).unwrap().body,
        "secret"
    );
}

#[test]
fn remove_book_pin_unlocks_every_note_and_deletes_keycheck() {
    let (_d, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let mut a = book.new_note(ObjectType::Note, "a").unwrap();
    a.body = "secret a".into();
    book.save_note(&a).unwrap();
    set_note_pin_locked(&book, a.id.as_str(), true, &key).unwrap();
    let mut b = book.new_note(ObjectType::Note, "b").unwrap();
    b.body = "secret b".into();
    book.save_note(&b).unwrap();
    set_note_pin_locked(&book, b.id.as_str(), true, &key).unwrap();

    remove_book_pin(&book, &key).unwrap();

    assert!(!is_pin_configured(&book));
    assert_eq!(book.store.read_note(&a.id).unwrap().body, "secret a");
    assert_eq!(book.store.read_note(&b.id).unwrap().body, "secret b");
    assert!(!book.store.read_note(&a.id).unwrap().is_pin_locked());
}
