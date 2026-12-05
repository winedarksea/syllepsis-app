//! A nonce that base64-decodes to the wrong length must surface as an error, never a panic: the
//! decrypt paths run under the tauri book mutex, and a panic there poisons it for every later
//! command.

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;

use super::{
    create_pinlock, decrypt_note, encrypt_for_save, encrypt_note, load_pinlock, verify_pin,
};
use crate::model::{Note, ObjectType};
use crate::pinlock::BookKey;
use crate::storage::layout;

fn test_key() -> BookKey {
    BookKey::new([7u8; 32], "abcd1234".to_string())
}

fn locked_note_with_short_body_nonce() -> Note {
    let mut note = Note::new(ObjectType::Note, "Title", "syllepsis_001");
    note.summary = "summary".to_string();
    note.body = "body".to_string();
    encrypt_note(&mut note, &test_key()).unwrap();
    note.encryption.as_mut().unwrap().body_nonce = B64.encode([0u8; 12]);
    note
}

#[test]
fn decrypt_note_with_wrong_length_nonce_returns_an_error_instead_of_panicking() {
    let note = locked_note_with_short_body_nonce();
    let outcome = std::panic::catch_unwind(|| decrypt_note(&note, &test_key()));
    let result = outcome.expect("a malformed nonce must not panic");
    let error = result.expect_err("a malformed nonce must be rejected");
    assert!(error.to_string().contains("nonce"), "{error}");
}

#[test]
fn encrypt_for_save_with_wrong_length_nonce_does_not_panic() {
    let mut note = locked_note_with_short_body_nonce();
    let outcome = std::panic::catch_unwind(move || {
        encrypt_for_save(&mut note, "summary", "new body", &test_key())
    });
    assert!(
        outcome.is_ok(),
        "a malformed stored nonce must not panic on save"
    );
}

#[test]
fn verify_pin_with_wrong_length_keycheck_nonce_returns_an_error_instead_of_panicking() {
    let dir = tempfile::tempdir().unwrap();
    create_pinlock(dir.path(), "1234", None).unwrap();
    let mut keycheck = load_pinlock(dir.path()).unwrap();
    keycheck.key_check.nonce = B64.encode([0u8; 5]);
    std::fs::write(
        layout::pinlock_path(dir.path()),
        serde_json::to_string(&keycheck).unwrap(),
    )
    .unwrap();

    let root = dir.path().to_path_buf();
    let outcome = std::panic::catch_unwind(move || verify_pin(&root, "1234"));
    let result = outcome.expect("a malformed keycheck nonce must not panic");
    assert!(result.is_err());
}
