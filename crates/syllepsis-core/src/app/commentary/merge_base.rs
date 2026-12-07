//! Proposal merge bases, and applying a body proposal to a parent that has moved on.
//!
//! A body proposal records the parent body it was written against (text, hash and, under Loro, a
//! CRDT snapshot sharing history with the live sidecar), so a later apply can merge instead of
//! overwriting edits made in the meantime.

use base64::Engine as _;

use super::{sha256_hex, ApplyCommentaryOptions};
use crate::app::commands::crdt_sidecar::{
    load_stored_crdt_sidecar, warn_unreadable_crdt_sidecar, StoredCrdtSidecar,
};
use crate::error::{CoreError, CoreResult};
use crate::model::{CommentaryMetadata, Note};
use crate::storage::{layout, write_atomic, Book};

pub(super) fn body_after_apply(
    book: &Book,
    parent: &Note,
    commentary: &Note,
    meta: &CommentaryMetadata,
    options: &ApplyCommentaryOptions,
) -> CoreResult<String> {
    let current_hash = sha256_hex(&parent.body);
    if meta.base_body_sha256.as_deref() == Some(current_hash.as_str()) {
        return Ok(commentary.body.clone());
    }
    if let Some(merged) = try_crdt_merge_body(book, parent, commentary, meta)? {
        return Ok(merged);
    }
    if options.force_replace {
        return Ok(commentary.body.clone());
    }
    Err(CoreError::InvalidBook(
        "commentary proposal is stale; review the diff before replacing the current body"
            .to_string(),
    ))
}

fn try_crdt_merge_body(
    book: &Book,
    parent: &Note,
    commentary: &Note,
    meta: &CommentaryMetadata,
) -> CoreResult<Option<String>> {
    if meta.crdt_backend.as_deref() != Some(crate::crdt::LORO_BACKEND) {
        return Ok(None);
    }
    let Some(base_snapshot) = meta.base_crdt_snapshot_b64.as_deref() else {
        return Ok(None);
    };
    let backend = crate::crdt::select_crdt_backend(&book.config.sync);
    if backend.name() != crate::crdt::LORO_BACKEND {
        return Ok(None);
    }
    let actor = crate::sync::actor_id_for(&book.root)?;
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(base_snapshot)
        .map_err(|error| {
            CoreError::InvalidBook(format!("decode commentary base snapshot: {error}"))
        })?;
    // The proposal replica needs its own peer: under the device actor its edit would get
    // (peer, counter) ids the live sidecar already used for later edits, so `merge` would skip it.
    // Deterministic per commentary, so re-applying the same proposal yields identical ops.
    let proposal_actor = crate::crdt::ActorId::new(format!("proposal-{}", commentary.id.ulid()));
    let mut proposal_doc = backend.load_document(&proposal_actor, &decoded)?;
    proposal_doc.set_text(&commentary.body);

    let sidecar = layout::crdt_sidecar_path(&book.root, &parent.id);
    // The proposal's base shares history only with the live sidecar. A document rebuilt from text
    // shares none, and merging two unrelated histories splices both texts together, so without a
    // readable sidecar there is nothing to merge against: the caller's stale-proposal path decides.
    let mut current_doc = match load_stored_crdt_sidecar(backend.as_ref(), &actor, &sidecar)? {
        StoredCrdtSidecar::Loaded(doc) => doc,
        StoredCrdtSidecar::Missing => return Ok(None),
        StoredCrdtSidecar::Unreadable(error) => {
            warn_unreadable_crdt_sidecar(&sidecar, &error, "the proposal is not merged");
            return Ok(None);
        }
    };
    // A sidecar replaced since the proposal was written (reseeded after a loss, restored from an
    // unrelated copy) holds none of the base's history: merging would splice both texts
    // together, so the proposal goes through the diff/review path instead. At least one common op
    // is required: a base with none (an op-less sidecar of an empty body, e.g. a deterministic
    // empty seed) proves nothing about descent and would let any later sidecar through.
    if !current_doc.shares_common_ops_with(&decoded)? {
        return Ok(None);
    }
    // Markdown is the source of truth: an edit that bypassed the sidecar (external editor, a
    // direct save) is folded in as a device edit first, as the next in-app save would do.
    current_doc.set_text(&parent.body);
    current_doc.merge(&proposal_doc.snapshot()?)?;
    Ok(Some(current_doc.text()))
}

/// Base text and hash only, with no CRDT snapshot, so apply replaces on a fresh base and needs an
/// explicit replace on a stale one (PIN-locked notes are whole-body last-write-wins).
pub(super) fn attach_text_only_merge_base(parent: &Note, metadata: &mut CommentaryMetadata) {
    metadata.base_body_sha256 = Some(sha256_hex(&parent.body));
    metadata.base_body = Some(parent.body.clone());
    metadata.crdt_backend = None;
    metadata.base_crdt_snapshot_b64 = None;
}

pub(super) fn attach_merge_base(
    book: &Book,
    parent: &Note,
    metadata: &mut CommentaryMetadata,
) -> CoreResult<()> {
    metadata.base_body_sha256 = Some(sha256_hex(&parent.body));
    metadata.base_body = Some(parent.body.clone());
    let backend = crate::crdt::select_crdt_backend(&book.config.sync);
    let base_snapshot = if backend.name() == crate::crdt::LORO_BACKEND {
        loro_merge_base_snapshot(book, backend.as_ref(), parent)?
    } else {
        // LWW never merges against the base (`try_crdt_merge_body` is Loro-only); a text
        // snapshot under a derived actor records the base without touching the live sidecar.
        backend
            .new_document(&merge_base_actor(parent), &parent.body)
            .snapshot()?
    };
    metadata.crdt_backend = Some(backend.name().to_string());
    metadata.base_crdt_snapshot_b64 =
        Some(base64::engine::general_purpose::STANDARD.encode(base_snapshot));
    Ok(())
}

/// The merge base must share history with the parent's live sidecar, or the later merge has no
/// common ancestor. Ops minted here under the device peer but never persisted would collide with
/// the (peer, counter) ids a text-rebuilt sidecar later gives to different text, so the device's
/// own sidecar is brought up to date with the markdown and persisted first (exactly what the next
/// in-app save would do), and the base is only *read* from it, under a derived actor.
fn loro_merge_base_snapshot(
    book: &Book,
    backend: &dyn crate::crdt::CrdtBackend,
    parent: &Note,
) -> CoreResult<Vec<u8>> {
    let device_actor = crate::sync::actor_id_for(&book.root)?;
    let sidecar = layout::crdt_sidecar_path(&book.root, &parent.id);
    let stored_sidecar_bytes = match std::fs::read(&sidecar) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let mut live_doc = match load_stored_crdt_sidecar(backend, &device_actor, &sidecar)? {
        StoredCrdtSidecar::Loaded(doc) => doc,
        StoredCrdtSidecar::Missing => backend.new_document(&device_actor, &parent.body),
        StoredCrdtSidecar::Unreadable(error) => {
            // Never reseed it under the device peer (see `crdt_sidecar`). A text base under the
            // derived actor still records the base body; the later apply finds no readable
            // history and takes the stale-proposal path instead of merging.
            warn_unreadable_crdt_sidecar(&sidecar, &error, "the proposal base is text-only");
            return backend
                .new_document(&merge_base_actor(parent), &parent.body)
                .snapshot();
        }
    };
    live_doc.set_text(&parent.body);
    let live_snapshot = live_doc.snapshot()?;
    if stored_sidecar_bytes.as_deref() != Some(live_snapshot.as_slice()) {
        write_atomic(&sidecar, &live_snapshot)?;
    }
    backend
        .load_document(&merge_base_actor(parent), &live_snapshot)?
        .snapshot()
}

/// Deterministic per parent state, distinct from the device peer and from every other derived
/// replica (`proposal-{commentary ulid}`, `reconcile-…`, `pack-baseline-…`).
fn merge_base_actor(parent: &Note) -> crate::crdt::ActorId {
    crate::crdt::ActorId::new(format!(
        "proposal-base-{}-{}",
        parent.id.ulid(),
        sha256_hex(&parent.body)
    ))
}
