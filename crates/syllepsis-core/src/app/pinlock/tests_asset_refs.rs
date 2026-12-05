//! A locked note's body is ciphertext, so the orphan-asset sweep relies on
//! `metadata.locked_asset_refs` recorded from the plaintext. Lock must record them, every save
//! path must keep them in step with the ciphertext, and unlock must clear them.

use super::*;
use crate::app::commands::{get_note, update_note};
use crate::model::ObjectType;

const BODY_WITH_IMAGE: &str = "diary ![photo](assets/first.png) end";

#[test]
fn lock_records_asset_refs_and_editor_saves_keep_them_in_step() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let mut note = book.new_note(ObjectType::Note, "diary").unwrap();
    note.body = BODY_WITH_IMAGE.into();
    book.save_note(&note).unwrap();

    set_note_pin_locked(&book, note.id.as_str(), true, &key).unwrap();
    let stored = book.store.read_note(&note.id).unwrap();
    assert_eq!(
        stored.metadata.locked_asset_refs,
        Some(vec!["assets/first.png".to_string()])
    );

    // A metadata-only save from a blanked (session-locked) DTO keeps the recorded refs.
    let mut blanked = get_note(&book, note.id.as_str()).unwrap();
    blanked.title = "renamed diary".into();
    blanked.metadata.locked_asset_refs = None;
    update_note(&book, blanked).unwrap();
    let stored = book.store.read_note(&note.id).unwrap();
    assert_eq!(
        pinlock::decrypt_note(&stored, &key).unwrap().body,
        BODY_WITH_IMAGE,
        "a blanked DTO save must keep the ciphertext"
    );
    assert_eq!(
        stored.metadata.locked_asset_refs,
        Some(vec!["assets/first.png".to_string()])
    );

    // A content save through `encrypt_for_save` (the unlocked editor path) re-records them.
    let mut ciphertext_note = stored.clone();
    pinlock::encrypt_for_save(
        &mut ciphertext_note,
        "",
        "now ![other](assets/second.png)",
        &key,
    )
    .unwrap();
    let mut dto = get_note(&book, note.id.as_str()).unwrap();
    dto.summary = ciphertext_note.summary;
    dto.body = ciphertext_note.body;
    dto.encryption = ciphertext_note.encryption;
    dto.metadata.locked_asset_refs = ciphertext_note.metadata.locked_asset_refs;
    update_note(&book, dto).unwrap();
    let stored = book.store.read_note(&note.id).unwrap();
    assert_eq!(
        stored.metadata.locked_asset_refs,
        Some(vec!["assets/second.png".to_string()])
    );

    set_note_pin_locked(&book, note.id.as_str(), false, &key).unwrap();
    assert_eq!(
        book.store
            .read_note(&note.id)
            .unwrap()
            .metadata
            .locked_asset_refs,
        None
    );
}
