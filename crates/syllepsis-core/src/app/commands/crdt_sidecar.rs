//! Loading a note's live CRDT sidecar without ever reseeding it under the device peer.
//!
//! A sidecar that exists but does not load (truncated or garbled by a sync copy) still stands for
//! this device's op history. Seeding a fresh document from text under the device actor would
//! restart the device peer's op counter at 0, and other replicas already hold those (peer, counter)
//! ids with different content, so their merges would drop this device's later edits. So callers
//! leave an unreadable sidecar untouched (bytes kept for recovery), skip only the sidecar step, and
//! log it; the markdown save itself still goes ahead, since the note text is the source of truth.
//!
//! The bytes are left in place rather than moved aside: a moved copy would escape the PIN-lock
//! sidecar hygiene (which replaces `_crdt/{ulid}.crdt` on every lock transition) and note deletion,
//! keeping old plaintext history around. The sync engine, which must replace such a sidecar to
//! adopt or rebuild a history, moves it to the expiring, local-only sync trash first (see
//! `keep_unreadable_sidecar_for_recovery` in `sync::engine::sidecar_lineage`).

use std::io::ErrorKind;
use std::path::Path;

use crate::crdt::{ActorId, CrdtBackend, NoteCrdt};
use crate::error::{CoreError, CoreResult};

/// What is stored at a note's sidecar path.
pub(crate) enum StoredCrdtSidecar {
    Missing,
    Loaded(Box<dyn NoteCrdt>),
    /// Present but not loadable by `backend`; the error says why.
    Unreadable(CoreError),
}

/// Load the sidecar at `sidecar_path` under `actor`. Only an I/O failure other than `NotFound` is
/// an `Err`; a parse failure is [`StoredCrdtSidecar::Unreadable`] so the caller decides.
pub(crate) fn load_stored_crdt_sidecar(
    backend: &dyn CrdtBackend,
    actor: &ActorId,
    sidecar_path: &Path,
) -> CoreResult<StoredCrdtSidecar> {
    let bytes = match std::fs::read(sidecar_path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(StoredCrdtSidecar::Missing),
        Err(error) => return Err(error.into()),
    };
    Ok(match backend.load_document(actor, &bytes) {
        Ok(doc) => StoredCrdtSidecar::Loaded(doc),
        Err(error) => StoredCrdtSidecar::Unreadable(error),
    })
}

/// Log a skipped sidecar step for an unreadable sidecar. `skipped_step` says what did not happen.
pub(crate) fn warn_unreadable_crdt_sidecar(
    sidecar_path: &Path,
    error: &CoreError,
    skipped_step: &str,
) {
    tracing::warn!(
        sidecar = %crate::log_redaction::loggable_file_name(&sidecar_path),
        %error,
        "CRDT sidecar is unreadable and was left untouched; {skipped_step}"
    );
}
