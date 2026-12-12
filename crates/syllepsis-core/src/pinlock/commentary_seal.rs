//! Sealing a commentary child of a PIN-locked note under the book key.
//!
//! Commentary holds plaintext copies of its parent: a proposal or "previous version" body, plus
//! merge-base metadata (`base_body`, its sha256, the summary's sha256, and a base64 CRDT snapshot
//! of the parent). A digest of a short summary can be confirmed by guessing, so hashes count too. Locking
//! only the parent would leave all of those on disk, synced and readable. Sealing encrypts them
//! instead of deleting them: commentary can be user-authored, and unlocking must give it back.
//!
//! The commentary's own `summary`/`body` go through [`super::encrypt_note`] (same `EncryptionMeta`,
//! so `Note::is_pin_locked` / `is_searchable` and the sync engine's locked-object rules apply to
//! it unchanged). Each optional merge-base field is stored in place as `{nonce}:{ciphertext}`
//! (base64 never contains `:`), with an AAD naming the commentary ulid and the field, so a sealed
//! value cannot be moved to another commentary or field.

use super::notecrypt::{field_aad, open_bytes_under_key, seal_bytes_under_key};
use super::{decrypt_note, encrypt_note, BookKey};
use crate::error::{CoreError, CoreResult};
use crate::model::{CommentaryMetadata, Note, ObjectType};

const SEALED_FIELD_SEPARATOR: char = ':';
const SEALED_BASE_BODY_FIELD: &str = "commentary_base_body";
const SEALED_BASE_BODY_SHA256_FIELD: &str = "commentary_base_body_sha256";
const SEALED_BASE_CRDT_SNAPSHOT_FIELD: &str = "commentary_base_crdt_snapshot";
const SEALED_BASE_SUMMARY_SHA256_FIELD: &str = "commentary_base_summary_sha256";
const SEALED_FACT_CHECKED_TEXT_SHA256_FIELD: &str = "commentary_fact_checked_text_sha256";

/// The merge-base fields (and the fact-checked text hash) that carry plaintext derived from the
/// parent or its proposals, with their AAD labels.
fn merge_base_fields(
    metadata: &mut CommentaryMetadata,
) -> [(&'static str, &mut Option<String>); 5] {
    [
        (SEALED_BASE_BODY_FIELD, &mut metadata.base_body),
        (
            SEALED_BASE_BODY_SHA256_FIELD,
            &mut metadata.base_body_sha256,
        ),
        (
            SEALED_BASE_CRDT_SNAPSHOT_FIELD,
            &mut metadata.base_crdt_snapshot_b64,
        ),
        (
            SEALED_BASE_SUMMARY_SHA256_FIELD,
            &mut metadata.base_summary_sha256,
        ),
        (
            SEALED_FACT_CHECKED_TEXT_SHA256_FIELD,
            &mut metadata.fact_checked_text_sha256,
        ),
    ]
}

/// Builds before the summary hash was sealed left it as plain hex on sealed commentary. Hex never
/// contains the separator, so such a value is read back as-is (it is re-sealed on the next seal)
/// instead of failing the whole unlock.
fn is_legacy_unsealed_summary_hash(field: &str, value: &str) -> bool {
    field == SEALED_BASE_SUMMARY_SHA256_FIELD
        && !value.contains(SEALED_FIELD_SEPARATOR)
        && value.len() == 64
        && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Encrypt a plaintext commentary note in place: `summary`/`body` plus every merge-base field.
/// Refuses non-commentary notes and already-sealed commentary.
pub fn seal_commentary_note(commentary: &mut Note, key: &BookKey) -> CoreResult<()> {
    if commentary.object_type != ObjectType::Commentary {
        return Err(CoreError::PinLock(
            "only commentary notes can be sealed as commentary".to_string(),
        ));
    }
    encrypt_note(commentary, key)?;
    let ulid = commentary.id.ulid().to_string();
    if let Some(metadata) = commentary.commentary.as_mut() {
        for (field, value) in merge_base_fields(metadata) {
            if let Some(plain) = value.take() {
                let (nonce, ciphertext) =
                    seal_bytes_under_key(plain.as_bytes(), key, &field_aad(&ulid, field))?;
                *value = Some(format!("{nonce}{SEALED_FIELD_SEPARATOR}{ciphertext}"));
            }
        }
    }
    Ok(())
}

/// Seal a summary hash that an older build left in clear on already-sealed commentary. Returns
/// whether the note changed (the caller then saves it). Plain commentary is left alone.
pub fn reseal_legacy_summary_hash(commentary: &mut Note, key: &BookKey) -> CoreResult<bool> {
    // Sealed under another key, the hash would become unreadable with the note's own key.
    let sealed_under_this_key = commentary
        .encryption
        .as_ref()
        .is_some_and(|encryption| encryption.key_id == key.key_id());
    if !sealed_under_this_key {
        return Ok(false);
    }
    let ulid = commentary.id.ulid().to_string();
    let Some(metadata) = commentary.commentary.as_mut() else {
        return Ok(false);
    };
    let Some(value) = metadata.base_summary_sha256.as_ref() else {
        return Ok(false);
    };
    if !is_legacy_unsealed_summary_hash(SEALED_BASE_SUMMARY_SHA256_FIELD, value) {
        return Ok(false);
    }
    let (nonce, ciphertext) = seal_bytes_under_key(
        value.as_bytes(),
        key,
        &field_aad(&ulid, SEALED_BASE_SUMMARY_SHA256_FIELD),
    )?;
    metadata.base_summary_sha256 = Some(format!("{nonce}{SEALED_FIELD_SEPARATOR}{ciphertext}"));
    Ok(true)
}

/// Return a plaintext copy of a sealed commentary note (the stored note is untouched).
pub fn unseal_commentary_note(commentary: &Note, key: &BookKey) -> CoreResult<Note> {
    let mut plain = decrypt_note(commentary, key)?;
    let ulid = plain.id.ulid().to_string();
    if let Some(metadata) = plain.commentary.as_mut() {
        for (field, value) in merge_base_fields(metadata) {
            if let Some(sealed) = value.take() {
                if is_legacy_unsealed_summary_hash(field, &sealed) {
                    *value = Some(sealed);
                    continue;
                }
                let (nonce, ciphertext) =
                    sealed.split_once(SEALED_FIELD_SEPARATOR).ok_or_else(|| {
                        CoreError::PinLock(format!("malformed sealed {field} in commentary"))
                    })?;
                let bytes = open_bytes_under_key(nonce, ciphertext, key, &field_aad(&ulid, field))?;
                *value = Some(String::from_utf8(bytes).map_err(|_| {
                    CoreError::PinLock(format!("sealed {field} was not valid UTF-8"))
                })?);
            }
        }
    }
    Ok(plain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{CommentaryKind, CommentarySource};

    fn key() -> BookKey {
        BookKey::new([3u8; 32], "feedf00d".to_string())
    }

    fn proposal_with_merge_base() -> Note {
        let mut commentary = Note::new(ObjectType::Commentary, "proposal", "syllepsis_001");
        let parent = Note::new(ObjectType::Note, "parent", "syllepsis_001");
        let mut metadata = CommentaryMetadata::new(
            parent.id.clone(),
            CommentaryKind::Proposal,
            CommentarySource::Ai,
        );
        metadata.base_body = Some("parent plaintext".to_string());
        metadata.base_body_sha256 = Some("abc123".to_string());
        metadata.base_crdt_snapshot_b64 = Some("c25hcHNob3Q=".to_string());
        metadata.base_summary_sha256 = Some("d".repeat(64));
        metadata.fact_checked_text_sha256 = Some("e".repeat(64));
        commentary.commentary = Some(metadata);
        commentary.body = "proposed rewrite".to_string();
        commentary
    }

    #[test]
    fn seal_then_unseal_round_trips_body_and_every_merge_base_field() {
        let original = proposal_with_merge_base();
        let mut sealed = original.clone();
        seal_commentary_note(&mut sealed, &key()).unwrap();

        assert!(sealed.is_pin_locked());
        assert_ne!(sealed.body, original.body);
        let sealed_meta = sealed.commentary.as_ref().unwrap();
        for value in [
            &sealed_meta.base_body,
            &sealed_meta.base_body_sha256,
            &sealed_meta.base_crdt_snapshot_b64,
            &sealed_meta.base_summary_sha256,
            &sealed_meta.fact_checked_text_sha256,
        ] {
            let value = value.as_deref().unwrap();
            assert!(!value.contains("parent plaintext") && value != "abc123");
            assert!(!value.contains(&"d".repeat(64)) && !value.contains(&"e".repeat(64)));
            assert!(value.contains(SEALED_FIELD_SEPARATOR));
        }

        let unsealed = unseal_commentary_note(&sealed, &key()).unwrap();
        assert_eq!(unsealed, original);
    }

    #[test]
    fn a_summary_hash_left_unsealed_by_an_older_build_still_unseals() {
        let original = proposal_with_merge_base();
        let mut sealed = original.clone();
        seal_commentary_note(&mut sealed, &key()).unwrap();
        sealed.commentary.as_mut().unwrap().base_summary_sha256 = original
            .commentary
            .as_ref()
            .unwrap()
            .base_summary_sha256
            .clone();
        assert_eq!(unseal_commentary_note(&sealed, &key()).unwrap(), original);
    }

    #[test]
    fn a_legacy_clear_summary_hash_is_resealed_in_place() {
        let original = proposal_with_merge_base();
        let mut sealed = original.clone();
        seal_commentary_note(&mut sealed, &key()).unwrap();
        let clear_hash = original
            .commentary
            .as_ref()
            .unwrap()
            .base_summary_sha256
            .clone();
        sealed.commentary.as_mut().unwrap().base_summary_sha256 = clear_hash.clone();

        assert!(reseal_legacy_summary_hash(&mut sealed, &key()).unwrap());
        let resealed = sealed
            .commentary
            .as_ref()
            .unwrap()
            .base_summary_sha256
            .clone();
        assert_ne!(resealed, clear_hash);
        assert!(!reseal_legacy_summary_hash(&mut sealed, &key()).unwrap());
        assert_eq!(unseal_commentary_note(&sealed, &key()).unwrap(), original);
    }

    #[test]
    fn a_sealed_field_cannot_be_moved_to_another_commentary() {
        let mut first = proposal_with_merge_base();
        seal_commentary_note(&mut first, &key()).unwrap();
        // `Note::new` mints a fresh ulid, so this is a different commentary object.
        let mut second = proposal_with_merge_base();
        assert_ne!(first.id.ulid(), second.id.ulid());
        seal_commentary_note(&mut second, &key()).unwrap();
        second.commentary.as_mut().unwrap().base_body =
            first.commentary.as_ref().unwrap().base_body.clone();
        assert!(unseal_commentary_note(&second, &key()).is_err());
    }

    #[test]
    fn sealing_refuses_ordinary_notes_and_double_sealing() {
        let mut ordinary = Note::new(ObjectType::Note, "n", "syllepsis_001");
        assert!(seal_commentary_note(&mut ordinary, &key()).is_err());
        let mut commentary = proposal_with_merge_base();
        seal_commentary_note(&mut commentary, &key()).unwrap();
        assert!(seal_commentary_note(&mut commentary, &key()).is_err());
    }
}
