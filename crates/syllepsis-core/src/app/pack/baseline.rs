//! Import baselines (hash + CRDT ancestor of what was imported) and the Loro 3-way merge that uses
//! them.

use base64::Engine as _;
use sha2::{Digest, Sha256};

use super::classify::PackTrackedContent;
use crate::app::pack_manifest::{BookPackManifest, NoteBaseline};
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::storage::{layout, write_atomic, Book, NoteStore};

/// A baseline ready to record, plus the live sidecar to write once the note itself is saved.
/// Nothing touches disk until [`PreparedBaseline::write_live_sidecar`], so a failure here (an
/// unreadable sidecar) stops the import before the note is changed.
pub(super) struct PreparedBaseline {
    pub baseline: NoteBaseline,
    live_sidecar_snapshot: Vec<u8>,
    sidecar_path: std::path::PathBuf,
}

impl PreparedBaseline {
    pub fn write_live_sidecar(&self) -> CoreResult<()> {
        write_atomic(&self.sidecar_path, &self.live_sidecar_snapshot)
    }
}

/// Prepare a baseline for a note whose saved body is `saved_body`. `imported` is the pack's
/// version of the tracked fields, which may differ from the note as saved (Merge keeps the local
/// title and merges the body), so a later re-import still sees those local differences.
///
/// The baseline snapshot must be an ancestor of the live sidecar, or a later Loro Merge would see
/// the pack text and the live text as unrelated inserts and duplicate it. So the baseline is
/// derived *from* the live sidecar (pack body set under a fresh derived peer), merged back into
/// it, and the saved body is then applied as an ordinary device edit. The live sidecar is
/// extended, never replaced: replacing it would drop this device's history, and its next edits
/// would reuse (peer, counter) ids other replicas already hold with different text, so sync would
/// lose them.
pub(super) fn prepare_baseline(
    book: &Book,
    id: &NoteId,
    imported: &PackTrackedContent<'_>,
    saved_body: &str,
    pack_version: &str,
) -> CoreResult<PreparedBaseline> {
    // `_packs/` syncs, so a snapshot here would be a plaintext copy of a sealed note. Import never
    // rewrites a locked note (`refuse_locked_body_rewrite`); this keeps every capture path honest.
    if book
        .store
        .read_note_if_exists(id)?
        .is_some_and(|note| note.is_pin_locked())
    {
        return Err(CoreError::PinLock(format!(
            "refusing to record a pack baseline for PIN-locked note {id}"
        )));
    }
    let backend = crate::crdt::select_crdt_backend(&book.config.sync);
    let device_actor = crate::sync::actor_id_for(&book.root)?;
    let sidecar_path = layout::crdt_sidecar_path(&book.root, id);

    let (baseline_snapshot, mut live_doc) = if sidecar_path.exists() {
        // An unreadable sidecar is refused rather than reseeded: a rebuilt history under the
        // device peer is exactly the op-id reuse this function exists to avoid.
        let mut live_doc = backend
            .load_document(&device_actor, &std::fs::read(&sidecar_path)?)
            .map_err(|error| {
                CoreError::Sync(format!(
                    "CRDT sidecar for {id} cannot be read ({error}); refusing to replace it"
                ))
            })?;
        // Fresh per capture: two devices deriving from different histories must never share a
        // peer, or their (peer, counter) ids would collide with different content.
        let baseline_actor =
            crate::crdt::ActorId::new(format!("pack-baseline-{}-{}", id.ulid(), ulid::Ulid::new()));
        let mut baseline_doc = backend.load_document(&baseline_actor, &live_doc.snapshot()?)?;
        baseline_doc.set_text(imported.body);
        let baseline_snapshot = baseline_doc.snapshot()?;
        live_doc.merge(&baseline_snapshot)?;
        (baseline_snapshot, live_doc)
    } else {
        // No local history to keep. Deterministic seed peer, so every device importing the same
        // pack body produces identical seed ops that merge without duplicating the text.
        let baseline_actor = crate::crdt::ActorId::new(format!(
            "pack-baseline-{}-{}",
            id.ulid(),
            sha256_hex(imported.body)
        ));
        let baseline_snapshot = backend
            .new_document_with_deterministic_op_ids(&baseline_actor, imported.body)
            .snapshot()?;
        // The device's own ops on top of the shared seed get a fresh op-id space: this branch
        // also runs after a lost sidecar, when ops this device minted before are still on peers.
        let live_doc = backend.load_document_in_fresh_history(&device_actor, &baseline_snapshot)?;
        (baseline_snapshot, live_doc)
    };
    live_doc.set_text(saved_body);

    Ok(PreparedBaseline {
        baseline: NoteBaseline {
            pack_version: pack_version.to_string(),
            base_tracked_content_sha256: imported.sha256_hex(),
            crdt_backend: backend.name().to_string(),
            base_crdt_snapshot_b64: base64::engine::general_purpose::STANDARD
                .encode(&baseline_snapshot),
            unknown_fields: Default::default(),
        },
        live_sidecar_snapshot: live_doc.snapshot()?,
        sidecar_path,
    })
}

/// 3-way CRDT merge of the body for a locally-modified note. Mirrors `try_crdt_merge_body` in
/// `commentary.rs`: load the ancestor from the stored baseline snapshot, set the pack body as the
/// remote edit, merge into the local live sidecar. Errors (never substitutes the pack body) when
/// no real merge is possible (no baseline, no sidecar, or a sidecar unrelated to the baseline);
/// callers gate on `classify::loro_merge_is_possible` first.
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
    // Never persisted or merged into the live sidecar (only the merged text is kept), so a
    // per-note actor cannot leak colliding op ids to other replicas.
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
    // A missing or unreadable sidecar fails the merge: a text-rebuilt stand-in shares no history
    // with the baseline, so the merge would duplicate text. So does one replaced since import,
    // and any sidecar against an empty baseline (an empty pack body seeds no ops).
    if !sidecar.exists() {
        return Err(unavailable());
    }
    let mut current_doc = backend.load_document(&actor, &std::fs::read(&sidecar)?)?;
    if !current_doc.shares_common_ops_with(&decoded)? {
        return Err(unavailable());
    }
    if current_doc.text() != current_note.body {
        current_doc.set_text(&current_note.body);
    }
    current_doc.merge(&proposal_doc.snapshot()?)?;
    Ok(current_doc.text())
}

pub(super) fn sha256_hex(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}
