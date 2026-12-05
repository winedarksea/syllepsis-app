//! Import baselines (hash + CRDT seed of what was imported) and the Loro 3-way merge that uses
//! them.

use base64::Engine as _;
use sha2::{Digest, Sha256};

use super::classify::PackTrackedContent;
use crate::app::pack_manifest::{BookPackManifest, NoteBaseline};
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::storage::{layout, write_atomic, Book, NoteStore};

/// Capture a baseline for a note: seed a CRDT doc from the imported body, write its snapshot as
/// the note's `_crdt/{ulid}.crdt` sidecar (so the live doc descends from the baseline for clean
/// Loro merges later), and return the `NoteBaseline` to store in the manifest. `imported` is the
/// pack's version of the tracked fields, which may differ from the note as saved (Merge keeps the
/// local title), so a later re-import still sees those local differences.
pub(super) fn capture_baseline(
    book: &Book,
    id: &NoteId,
    imported: &PackTrackedContent<'_>,
    pack_version: &str,
) -> CoreResult<NoteBaseline> {
    let backend = crate::crdt::select_crdt_backend(&book.config.sync);
    let body = imported.body;
    // Seed under a peer derived from the note and the baseline text, not the device actor: a
    // text-rebuilt seed under the device peer reuses (peer, counter) ids that this device's earlier
    // history for the note already holds elsewhere. Deterministic, so every device importing the
    // same pack body produces identical seed ops that merge without duplicating the text.
    let baseline_actor =
        crate::crdt::ActorId::new(format!("pack-baseline-{}-{}", id.ulid(), sha256_hex(body)));
    let doc = backend.new_document(&baseline_actor, body);
    let snapshot = doc.snapshot()?;
    let sidecar = layout::crdt_sidecar_path(&book.root, id);
    write_atomic(&sidecar, &snapshot)?;
    Ok(NoteBaseline {
        pack_version: pack_version.to_string(),
        base_tracked_content_sha256: imported.sha256_hex(),
        crdt_backend: backend.name().to_string(),
        base_crdt_snapshot_b64: base64::engine::general_purpose::STANDARD.encode(&snapshot),
    })
}

/// 3-way CRDT merge of the body for a locally-modified note. Mirrors `try_crdt_merge_body` in
/// `commentary.rs`: load the ancestor from the stored baseline snapshot, set the pack body as the
/// remote edit, merge into the local live sidecar. Errors (never substitutes the pack body) when
/// no real merge is possible; callers gate on `classify::loro_merge_is_possible` first.
pub(super) fn crdt_merge_body(
    book: &Book,
    id: &NoteId,
    raw_id: &str,
    pack_body: &str,
    manifest: &BookPackManifest,
) -> CoreResult<String> {
    let unavailable = || CoreError::Sync(format!("no Loro merge baseline for pack note {raw_id}"));
    let baseline = manifest.notes.get(raw_id).ok_or_else(unavailable)?;
    if baseline.base_crdt_snapshot_b64.is_empty()
        || baseline.crdt_backend != crate::crdt::LORO_BACKEND
    {
        return Err(unavailable());
    }
    let backend = crate::crdt::select_crdt_backend(&book.config.sync);
    if backend.name() != crate::crdt::LORO_BACKEND {
        return Err(CoreError::Sync(
            "pack Merge requires the Loro CRDT backend to be active".to_string(),
        ));
    }
    let actor = crate::sync::actor_id_for(&book.root)?;
    let pack_actor = crate::crdt::ActorId::new(format!("pack-import-{raw_id}"));
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(&baseline.base_crdt_snapshot_b64)
        .map_err(|e| CoreError::InvalidBook(format!("decode pack baseline: {e}")))?;

    // Build a "proposal" doc from the ancestor, then set it to the pack body.
    let mut proposal_doc = backend.load_document(&pack_actor, &decoded)?;
    proposal_doc.set_text(pack_body);

    // Load the live local sidecar, fold in the current markdown body, then merge.
    let sidecar = layout::crdt_sidecar_path(&book.root, id);
    let current_note = book.store.read_note(id)?;
    let mut current_doc = if sidecar.exists() {
        // Corrupt sidecar: markdown is the source of truth, rebuild from it (the equality check
        // below then folds the current body in, which is a no-op since it's freshly seeded).
        backend
            .load_document(&actor, &std::fs::read(&sidecar)?)
            .unwrap_or_else(|_| backend.new_document(&actor, &current_note.body))
    } else {
        backend.new_document(&actor, &current_note.body)
    };
    if current_doc.text() != current_note.body {
        current_doc.set_text(&current_note.body);
    }
    current_doc.merge(&proposal_doc.snapshot()?)?;
    Ok(current_doc.text())
}

pub(super) fn sha256_hex(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}
