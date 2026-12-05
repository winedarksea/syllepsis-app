//! Crash journal for PIN rotation (`_sync/pin_rotation_journal.json`, device-local, never synced).
//!
//! In-memory rollback covers a rotation that *fails*; it cannot cover one that is *interrupted*
//! (crash, power loss, killed process) after some notes were rewritten under the new key. Without
//! a record, the book is then split between two keys and only one PIN is ever typed again.
//!
//! The journal is written before the first change and removed after the last. It holds both
//! keychecks plus each key wrapped (AEAD) under the other, so *either* PIN recovers *both* keys —
//! no raw key material is ever written. The wrapped keys are exactly as strong as the PINs that
//! already guard the synced keycheck, and the file stays in device-local `_sync/`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::keycheck::{serialize_keycheck, verify_pin_against_keycheck, KeyCheck};
use super::notecrypt::{open_bytes_under_key, seal_bytes_under_key};
use super::BookKey;
use crate::error::{CoreError, CoreResult};
use crate::storage::atomic::write_atomic;
use crate::storage::layout;

const ROTATION_JOURNAL_FILE: &str = "pin_rotation_journal.json";
const ROTATION_JOURNAL_VERSION: u32 = 1;

pub(crate) fn rotation_journal_path(root: &Path) -> PathBuf {
    layout::sync_dir(root).join(ROTATION_JOURNAL_FILE)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct WrappedBookKey {
    nonce: String,
    ciphertext: String,
}

/// Both sides of an in-progress rotation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct PinRotationJournal {
    version: u32,
    /// Exact bytes of `_pinlock.json` before the rotation, restorable verbatim.
    old_keycheck_json: String,
    /// Exact bytes the rotation writes as the new `_pinlock.json`.
    new_keycheck_json: String,
    new_key_wrapped_under_old_key: WrappedBookKey,
    old_key_wrapped_under_new_key: WrappedBookKey,
}

/// The two keys of an interrupted rotation, recovered from either PIN.
pub(crate) struct RotationKeyPair {
    pub old_key: BookKey,
    pub new_key: BookKey,
}

fn wrapping_aad(wrapped_key_id: &str, wrapping_key_id: &str) -> Vec<u8> {
    format!("syllepsis-pin-rotation-journal:v1:{wrapped_key_id}:under:{wrapping_key_id}")
        .into_bytes()
}

fn wrap_key(wrapped: &BookKey, wrapping: &BookKey) -> CoreResult<WrappedBookKey> {
    let raw = Zeroizing::new(wrapped.expose_for_vault_storage());
    let (nonce, ciphertext) = seal_bytes_under_key(
        raw.as_ref(),
        wrapping,
        &wrapping_aad(wrapped.key_id(), wrapping.key_id()),
    )?;
    Ok(WrappedBookKey { nonce, ciphertext })
}

fn unwrap_key(
    wrapped: &WrappedBookKey,
    wrapped_key_id: &str,
    wrapping: &BookKey,
) -> CoreResult<BookKey> {
    let raw = Zeroizing::new(open_bytes_under_key(
        &wrapped.nonce,
        &wrapped.ciphertext,
        wrapping,
        &wrapping_aad(wrapped_key_id, wrapping.key_id()),
    )?);
    let key_bytes: [u8; 32] = raw.as_slice().try_into().map_err(|_| {
        CoreError::PinLock("rotation journal holds a key of the wrong length".to_string())
    })?;
    Ok(BookKey::new(key_bytes, wrapped_key_id))
}

impl PinRotationJournal {
    pub(crate) fn new(
        old_keycheck_json: String,
        old_key: &BookKey,
        new_keycheck: &KeyCheck,
        new_key: &BookKey,
    ) -> CoreResult<Self> {
        let new_keycheck_json = String::from_utf8(serialize_keycheck(new_keycheck)?)
            .map_err(|_| CoreError::PinLock("keycheck was not valid UTF-8".to_string()))?;
        Ok(PinRotationJournal {
            version: ROTATION_JOURNAL_VERSION,
            old_keycheck_json,
            new_keycheck_json,
            new_key_wrapped_under_old_key: wrap_key(new_key, old_key)?,
            old_key_wrapped_under_new_key: wrap_key(old_key, new_key)?,
        })
    }

    pub(crate) fn load(root: &Path) -> CoreResult<Option<Self>> {
        match std::fs::read(rotation_journal_path(root)) {
            Ok(bytes) => {
                let journal: PinRotationJournal = serde_json::from_slice(&bytes)?;
                if journal.version != ROTATION_JOURNAL_VERSION {
                    return Err(CoreError::PinLock(format!(
                        "unsupported PIN rotation journal version {}",
                        journal.version
                    )));
                }
                Ok(Some(journal))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    pub(crate) fn write(&self, root: &Path) -> CoreResult<()> {
        write_atomic(
            &rotation_journal_path(root),
            serde_json::to_string_pretty(self)?.as_bytes(),
        )
    }

    pub(crate) fn remove(root: &Path) -> CoreResult<()> {
        match std::fs::remove_file(rotation_journal_path(root)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    pub(crate) fn old_keycheck_bytes(&self) -> &[u8] {
        self.old_keycheck_json.as_bytes()
    }

    pub(crate) fn new_keycheck_bytes(&self) -> &[u8] {
        self.new_keycheck_json.as_bytes()
    }

    fn old_keycheck(&self) -> CoreResult<KeyCheck> {
        Ok(serde_json::from_str(&self.old_keycheck_json)?)
    }

    pub(crate) fn new_keycheck(&self) -> CoreResult<KeyCheck> {
        Ok(serde_json::from_str(&self.new_keycheck_json)?)
    }

    /// Recover both keys from whichever PIN the user typed (old or new).
    pub(crate) fn unlock_both_keys(&self, pin: &str) -> CoreResult<RotationKeyPair> {
        let old_keycheck = self.old_keycheck()?;
        let new_keycheck = self.new_keycheck()?;
        if let Ok(old_key) = verify_pin_against_keycheck(&old_keycheck, pin) {
            let new_key = unwrap_key(
                &self.new_key_wrapped_under_old_key,
                &new_keycheck.key_id,
                &old_key,
            )?;
            return Ok(RotationKeyPair { old_key, new_key });
        }
        if let Ok(new_key) = verify_pin_against_keycheck(&new_keycheck, pin) {
            let old_key = unwrap_key(
                &self.old_key_wrapped_under_new_key,
                &old_keycheck.key_id,
                &new_key,
            )?;
            return Ok(RotationKeyPair { old_key, new_key });
        }
        Err(CoreError::PinLock("incorrect PIN".to_string()))
    }
}
