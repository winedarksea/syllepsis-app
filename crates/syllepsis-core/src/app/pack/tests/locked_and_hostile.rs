//! Locked-note handling and rejection of hostile pack ids/names that escape the book root.

use super::*;

fn book_key() -> crate::pinlock::BookKey {
    crate::pinlock::BookKey::new([11u8; 32], "test0001".to_string())
}

fn locked_note(book: &Book, title: &str, cat: &str, body: &str) {
    let mut dto = create_note(book, ObjectType::Note, title, None).unwrap();
    dto.categories = vec![cat.to_string()];
    dto.body = body.to_string();
    let saved = update_note(book, dto).unwrap();
    let mut note = book
        .store
        .read_note(&NoteId::parse(&saved.id).unwrap())
        .unwrap();
    crate::pinlock::encrypt_note(&mut note, &book_key()).unwrap();
    book.save_note(&note).unwrap();
}

#[test]
fn locked_note_is_skipped_by_default() {
    let (_d, book) = book();
    add(&book, "Public", "not a secret", &["garden"]);
    locked_note(&book, "Secret", "garden", "hush");

    let (pack, skipped) = build_pack_with_key(&book, &spec(), None).unwrap();
    assert_eq!(skipped, 1);
    assert_eq!(pack.notes.len(), 1);
    assert_eq!(pack.notes[0].title, "Public");
    assert!(pack.notes.iter().all(|n| n.encryption.is_none()));
}

#[test]
fn locked_note_decrypt_requires_a_key() {
    let (_d, book) = book();
    locked_note(&book, "Secret", "garden", "hush");

    let decrypt_spec = ExportSpec {
        locked_note_handling: LockedNoteHandling::Decrypt,
        ..spec()
    };
    assert!(build_pack_with_key(&book, &decrypt_spec, None).is_err());

    let (pack, skipped) = build_pack_with_key(&book, &decrypt_spec, Some(&book_key())).unwrap();
    assert_eq!(skipped, 0);
    assert_eq!(pack.notes.len(), 1);
    assert_eq!(pack.notes[0].body, "hush");
    assert!(pack.notes[0].encryption.is_none());
}

#[test]
fn import_rejects_a_pack_carrying_ciphertext_metadata() {
    let (_d, source) = book();
    let id = add(&source, "Compost", "greens", &["garden"]);
    let mut pack = build_pack(&source, &spec()).unwrap();
    pack.notes[0].encryption = Some(crate::model::EncryptionMeta::new(
        "deadbeef",
        "nonce-summary",
        "nonce-body",
    ));

    let (_td, target) = book();
    assert!(preview_import(&target, &pack).is_err());
    assert!(import_pack(&target, &pack, &selected_options(&id)).is_err());
}

/// A target book nested one level inside a tempdir, plus the names currently sitting *beside*
/// the book root. Any name appearing there after an import is a containment breach.
fn nested_target_book() -> (tempfile::TempDir, Book) {
    let enclosing = tempfile::tempdir().unwrap();
    let book = Book::create(enclosing.path().join("book"), "Target").unwrap();
    (enclosing, book)
}

fn sibling_names_of_book_root(enclosing: &tempfile::TempDir) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(enclosing.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn import_rejects_a_pack_note_id_that_escapes_the_book_root() {
    let (_d, source) = book();
    let id = add(&source, "Compost", "greens", &["garden"]);
    let mut pack = build_pack(&source, &spec()).unwrap();

    // Same ulid (so the id still looks structurally plausible), traversing slug.
    let ulid = NoteId::parse(&id).unwrap().ulid().to_string();
    let hostile_id = format!("note-../../escaped-{ulid}");
    pack.notes[0].id = hostile_id.clone();

    let (enclosing, target) = nested_target_book();
    let error = import_pack(&target, &pack, &selected_options(&hostile_id)).unwrap_err();
    assert!(
        matches!(error, CoreError::InvalidId(_)),
        "expected an invalid-id rejection, got {error:?}"
    );
    assert_eq!(
        sibling_names_of_book_root(&enclosing),
        vec!["book".to_string()],
        "the import must not create anything outside the book root"
    );
    assert!(target.store.read_all_notes().unwrap().is_empty());
}

#[test]
fn import_rejects_a_pack_manifest_id_that_escapes_the_book_root() {
    let (_d, source) = book();
    let id = add(&source, "Compost", "greens", &["garden"]);
    let mut pack = build_pack(&source, &spec()).unwrap();
    pack.manifest.id = "../../evil".into();

    let (enclosing, target) = nested_target_book();
    let error = import_pack(&target, &pack, &selected_options(&id)).unwrap_err();
    assert!(
        matches!(error, CoreError::InvalidId(_)),
        "expected an invalid-id rejection, got {error:?}"
    );
    assert_eq!(
        sibling_names_of_book_root(&enclosing),
        vec!["book".to_string()],
        "the pack manifest must not be written outside the book root"
    );
}

#[test]
fn import_rejects_a_pack_category_name_that_escapes_the_book_root() {
    let (_d, source) = book();
    let id = add(&source, "Compost", "greens", &["garden"]);
    let mut pack = build_pack(&source, &spec()).unwrap();
    // The category name travels with the note and is recreated in the target book.
    pack.notes[0].categories = vec!["../../evil".into()];
    pack.categories = vec![Category::new("../../evil")];

    let (enclosing, target) = nested_target_book();
    assert!(import_pack(&target, &pack, &selected_options(&id)).is_err());
    assert_eq!(
        sibling_names_of_book_root(&enclosing),
        vec!["book".to_string()],
        "a hostile category name must not create a file outside the book root"
    );
}

#[test]
fn no_pack_baseline_is_ever_captured_for_a_pin_locked_note() {
    let (_d, book) = book();
    locked_note(&book, "Secret", "garden", "hush");
    let locked = book
        .store
        .read_all_notes()
        .unwrap()
        .into_iter()
        .find(|note| note.is_pin_locked())
        .unwrap();
    let imported = super::super::classify::PackTrackedContent::of_note(&locked);

    let refused = super::super::baseline::prepare_baseline(&book, &locked.id, &imported, "x", "1");

    assert!(matches!(refused, Err(CoreError::PinLock(_))));
}
