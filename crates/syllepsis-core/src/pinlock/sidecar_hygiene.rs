//! Derived-artifact hygiene shared by every PIN transition (lock, unlock, rotation, rollback).
//!
//! A note's CRDT sidecar and embedding sidecar are copies derived from its body. Whenever the body
//! changes between plaintext and ciphertext, or between two keys, those copies must be replaced
//! (never merged), or the old content survives in history and is synced.

use crate::crdt::{CrdtBackend, LwwBackend};
use crate::error::CoreResult;
use crate::id::NoteId;
use crate::storage::atomic::write_atomic;
use crate::storage::{layout, Book};

/// Delete the note's embedding sidecar, so a stale vector can never surface it.
pub(crate) fn purge_embedding_sidecar(book: &Book, id: &NoteId) -> CoreResult<()> {
    let path = layout::embedding_sidecar_path(&book.root, id);
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

/// Overwrite the note's CRDT sidecar with a brand-new document seeded from `body` under
/// `backend`. A full replace, not a merge, so no prior history survives. The new history's op ids
/// are disjoint from the destroyed one's (`CrdtBackend::new_document` mints a fresh op-id space):
/// other replicas may still hold the old history, and an op id reused for different text would
/// make them skip it.
pub(crate) fn reseed_crdt_sidecar(
    book: &Book,
    id: &NoteId,
    body: &str,
    backend: &dyn CrdtBackend,
) -> CoreResult<()> {
    let actor = crate::sync::actor_id_for(&book.root)?;
    let doc = backend.new_document(&actor, body);
    write_atomic(&layout::crdt_sidecar_path(&book.root, id), &doc.snapshot()?)
}

/// Reseed the sidecar of a locked object from its ciphertext body. Locked objects always use the
/// LWW backend (the sync engine's `doc_backend_for` rule): fine-grained merge over ciphertext is
/// meaningless, and a fresh LWW timestamp outranks any older ciphertext still on other devices.
pub(crate) fn reseed_locked_crdt_sidecar(
    book: &Book,
    id: &NoteId,
    ciphertext_body: &str,
) -> CoreResult<()> {
    reseed_crdt_sidecar(book, id, ciphertext_body, &LwwBackend)
}
