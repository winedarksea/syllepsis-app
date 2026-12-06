//! Session status, vault caching, decrypt-on-read (`present`), and the lock command's
//! side effects.

use super::*;
use crate::secrets::test_support::MemoryVaultStore;
use syllepsis_core::app::commands::{create_note, update_note};
use syllepsis_core::model::ObjectType;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    (dir, book)
}

fn locked_note(book: &Book) -> String {
    let key = app::set_book_pin(book, "1234", None).unwrap();
    let mut dto = create_note(book, ObjectType::Note, "Diary", None).unwrap();
    dto.body = "secret content".to_string();
    let saved = update_note(book, dto).unwrap();
    app::set_note_pin_locked(book, &saved.id, true, &key).unwrap();
    saved.id
}

#[test]
fn present_returns_blanked_dto_when_session_is_locked() {
    let (_d, book) = book();
    let id = locked_note(&book);
    let dto = syllepsis_core::app::commands::get_note(&book, &id).unwrap();
    assert!(dto.pin_locked && !dto.unlocked && dto.body.is_empty());

    let mut session = PinSession::new();
    let presented = present(&book, dto, &mut session);
    assert!(presented.pin_locked);
    assert!(!presented.unlocked);
    assert!(presented.body.is_empty());
}

#[test]
fn present_decrypts_and_touches_session_when_unlocked() {
    let (_d, book) = book();
    let id = locked_note(&book);
    let dto = syllepsis_core::app::commands::get_note(&book, &id).unwrap();

    let mut session = PinSession::new();
    let keycheck = syllepsis_core::pinlock::load_pinlock(&book.root).unwrap();
    let key = syllepsis_core::pinlock::keycheck::derive_key(&keycheck, "1234").unwrap();
    session.unlock(key, book.metadata.book_id.clone(), SystemTime::UNIX_EPOCH);

    let presented = present(&book, dto, &mut session);
    assert!(presented.pin_locked);
    assert!(presented.unlocked);
    assert_eq!(presented.body, "secret content");
    // Viewing decrypted content is activity: the idle clock moved off the unlock instant.
    assert!(!session.relock_if_idle(SystemTime::UNIX_EPOCH, 0));
}

#[test]
fn present_falls_back_to_blanked_on_wrong_key() {
    let (_d, book) = book();
    let id = locked_note(&book);
    let dto = syllepsis_core::app::commands::get_note(&book, &id).unwrap();

    let mut session = PinSession::new();
    session.unlock(
        BookKey::new([9u8; 32], "wrongkey".to_string()),
        book.metadata.book_id.clone(),
        SystemTime::now(),
    );

    let presented = present(&book, dto, &mut session);
    assert!(!presented.unlocked);
    assert!(presented.body.is_empty());
}

#[test]
fn repeated_status_reads_touch_the_vault_store_at_most_once() {
    let (_dir, book) = book();
    let state = AppState::new();
    *lock_book(&state.book) = Some(book);
    let mut store = MemoryVaultStore::default();

    let first = status_with_vault_store(&state, &mut store).unwrap();
    let reads_after_first_status = store.vault_get_count();
    for _ in 0..3 {
        status_with_vault_store(&state, &mut store).unwrap();
    }

    assert!(!first.remembered_key_available);
    // The status card is polled on every settings render; only the cold call may read the vault.
    assert!(reads_after_first_status <= 1);
    assert_eq!(store.vault_get_count(), reads_after_first_status);
}

#[test]
fn remembered_key_written_through_the_cache_is_visible_to_the_next_status_read() {
    let (_dir, book) = book();
    let key = app::set_book_pin(&book, "1234", None).unwrap();
    let book_id = book.metadata.book_id.clone();
    let state = AppState::new();
    *lock_book(&state.book) = Some(book);
    let mut store = MemoryVaultStore::default();
    status_with_vault_store(&state, &mut store).unwrap();

    {
        let mut vault = state.secrets_vault_cache.lock().unwrap();
        vault
            .write_pinlock_key(
                &mut store,
                &book_id,
                StoredBookKey {
                    key_b64: B64.encode(key.expose_for_vault_storage()),
                    key_id: key.key_id().to_string(),
                },
            )
            .unwrap();
    }
    let reads_after_write = store.vault_get_count();
    let status = status_with_vault_store(&state, &mut store).unwrap();

    assert!(status.remembered_key_available);
    assert_eq!(store.vault_get_count(), reads_after_write);
}

#[test]
fn present_is_a_noop_for_unlocked_notes() {
    let (_d, book) = book();
    let dto = create_note(&book, ObjectType::Note, "Plain", None).unwrap();
    let mut session = PinSession::new();
    let presented = present(&book, dto.clone(), &mut session);
    assert_eq!(presented, dto);
}
