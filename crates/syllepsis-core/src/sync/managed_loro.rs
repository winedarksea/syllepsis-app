//! The Loro patch-log half of managed sync: plaintext notes exchange append-only Loro updates.
//!
//! Every step here skips PIN-locked notes ([`excluded_from_loro`]); those travel as whole files
//! (`managed_locked.rs`).

use std::collections::BTreeMap;

use super::{
    excluded_from_loro, patch_path, CloudNoteRecord, ManagedCloudReport, ManagedCloudSyncEngine,
    ManagedCloudSyncState, ManagedObjectEntry, ManagedObjectListDepth, ManagedObjectStore,
    EMPTY_VERSION_VECTOR_JSON,
};
use crate::crdt::{select_crdt_backend, ActorId, NoteCrdt};
use crate::error::{CoreError, CoreResult};
use crate::storage::{layout, write_atomic, NoteStore};
use crate::sync::{append_activity, content_revision, SyncActivityEvent};

impl<S: ManagedObjectStore> ManagedCloudSyncEngine<'_, S> {
    /// A Loro document holding the note's whole cloud history (latest snapshot plus every patch),
    /// stamped with this device's actor. Marks those patches seen and exported, since they came from
    /// the cloud. Starting a local doc from this, instead of a fresh doc seeded with the body, is what
    /// keeps this device's later ops a continuation of the shared history: a fresh doc would be
    /// concurrent with it (duplicated text on merge) and would reuse this peer's op counters.
    pub(super) fn seed_loro_document_from_cloud(
        &self,
        actor: &ActorId,
        ulid: &str,
        state: &mut ManagedCloudSyncState,
    ) -> CoreResult<Box<dyn NoteCrdt>> {
        let backend = select_crdt_backend(&self.book.config.sync);
        let mut doc = match state.latest_snapshots.get(ulid) {
            Some(path) => backend.load_document(actor, &self.store.get(path)?)?,
            None => backend.new_document_with_deterministic_op_ids(actor, ""),
        };
        for entry in self.patch_entries(ulid)? {
            doc.import_updates(&self.store.get(&entry.path)?)?;
            state.seen_patches.insert(entry.path);
        }
        state
            .exported_version_vectors
            .insert(ulid.to_string(), doc.version_vector_json()?);
        Ok(doc)
    }

    /// Download a note that exists only in the cloud, saving both the markdown and a Loro sidecar
    /// built from the cloud history (see [`Self::seed_loro_document_from_cloud`]).
    pub(super) fn reconstruct_note_from_cloud(
        &mut self,
        actor: &ActorId,
        record: &CloudNoteRecord,
        state: &mut ManagedCloudSyncState,
        report: &mut ManagedCloudReport,
    ) -> CoreResult<()> {
        let ulid = record.note.id.ulid().to_string();
        if let Some(snapshot) = &record.latest_snapshot_path {
            state
                .latest_snapshots
                .entry(ulid.clone())
                .or_insert_with(|| snapshot.clone());
        }
        let doc = self.seed_loro_document_from_cloud(actor, &ulid, state)?;
        let mut note = record.note.clone();
        note.body = doc.text();
        self.book.save_note(&note)?;
        write_atomic(
            &layout::crdt_sidecar_path(&self.book.root, &note.id),
            &doc.snapshot()?,
        )?;
        report
            .reconstructed_notes
            .push(note.id.as_str().to_string());
        append_activity(
            &self.book.root,
            &SyncActivityEvent::new(
                "managed_cloud",
                "remote_loro_merge",
                Some(layout::note_filename(&note.id)),
                "note reconstructed from cloud Loro history",
            ),
        )?;
        Ok(())
    }

    /// Fold each plaintext note's markdown body into its sidecar. A sidecar that is missing,
    /// corrupt, or no longer continues the cloud history (see [`Self::sidecar_was_replaced`]) is
    /// rebuilt from the cloud history first, so the body change is recorded as a diff against it.
    pub(super) fn reconcile_local_notes_to_sidecars(
        &self,
        actor: &ActorId,
        state: &mut ManagedCloudSyncState,
    ) -> CoreResult<()> {
        let backend = select_crdt_backend(&self.book.config.sync);
        for note in self.book.store.read_all_notes()? {
            if excluded_from_loro(&note) {
                continue;
            }
            let ulid = note.id.ulid().to_string();
            let sidecar = layout::crdt_sidecar_path(&self.book.root, &note.id);
            let local_doc = if sidecar.exists() {
                backend.load_document(actor, &std::fs::read(&sidecar)?).ok()
            } else {
                None
            };
            let trusted_doc = match local_doc {
                Some(doc) if !self.sidecar_was_replaced(&ulid, doc.as_ref(), state)? => Some(doc),
                _ => None,
            };
            let mut doc = match trusted_doc {
                Some(doc) => doc,
                None => self.seed_loro_document_from_cloud(actor, &ulid, state)?,
            };
            if doc.text() != note.body {
                doc.set_text(&note.body);
            }
            write_atomic(&sidecar, &doc.snapshot()?)?;
        }
        Ok(())
    }

    /// True when the local sidecar provably does not continue what this device last synced: the
    /// note was locked when last synced (unlocking replaces the CRDT history), or the sidecar lacks
    /// ops this device already exported or imported (it was rebuilt from text).
    fn sidecar_was_replaced(
        &self,
        ulid: &str,
        doc: &dyn NoteCrdt,
        state: &ManagedCloudSyncState,
    ) -> CoreResult<bool> {
        if state
            .whole_note_bases
            .get(ulid)
            .is_some_and(|base| base.pin_locked)
        {
            return Ok(true);
        }
        let Some(exported) = state.exported_version_vectors.get(ulid) else {
            return Ok(false);
        };
        Ok(!version_vector_includes(
            &doc.version_vector_json()?,
            exported,
        )?)
    }

    pub(super) fn apply_remote_patches(
        &mut self,
        actor: &ActorId,
        state: &mut ManagedCloudSyncState,
        report: &mut ManagedCloudReport,
    ) -> CoreResult<()> {
        let backend = select_crdt_backend(&self.book.config.sync);
        for mut note in self.book.store.read_all_notes()? {
            if excluded_from_loro(&note) {
                continue;
            }
            let ulid = note.id.ulid().to_string();
            let sidecar = layout::crdt_sidecar_path(&self.book.root, &note.id);
            let mut doc =
                load_sidecar_or_seed_from_body(actor, &sidecar, &note.body, backend.as_ref())?;
            let downloaded_count_before_note = report.downloaded_patches.len();
            for entry in self.patch_entries(&ulid)? {
                if state.seen_patches.contains(&entry.path) {
                    continue;
                }
                let version_before_import = doc.version_vector_json()?;
                doc.import_updates(&self.store.get(&entry.path)?)?;
                state.seen_patches.insert(entry.path.clone());
                // A patch the sidecar already held (e.g. `seen_patches` lost with the state cache)
                // is not new: counting it would rewrite the note file and log a phantom merge.
                if doc.version_vector_json()? != version_before_import {
                    report.downloaded_patches.push(entry.path);
                }
            }
            let new_patch_count = report.downloaded_patches.len() - downloaded_count_before_note;
            if new_patch_count == 0 {
                continue;
            }
            note.body = doc.text();
            self.book.save_note(&note)?;
            write_atomic(&sidecar, &doc.snapshot()?)?;
            // Advance the exported frontier to include the remote peers' ops so the NEXT upload
            // pass only emits genuinely new local work.
            if let Ok(vv) = doc.version_vector_json() {
                state.exported_version_vectors.insert(ulid, vv);
            }
            append_activity(
                &self.book.root,
                &SyncActivityEvent::new(
                    "managed_cloud",
                    "remote_loro_merge",
                    Some(layout::note_filename(&note.id)),
                    format!(
                        "remote Loro merge applied ({new_patch_count} new patch{})",
                        if new_patch_count == 1 { "" } else { "es" }
                    ),
                ),
            )?;
        }
        Ok(())
    }

    pub(super) fn upload_local_patches(
        &mut self,
        actor: &ActorId,
        state: &mut ManagedCloudSyncState,
        report: &mut ManagedCloudReport,
    ) -> CoreResult<()> {
        let backend = select_crdt_backend(&self.book.config.sync);
        for note in self.book.store.read_all_notes()? {
            if excluded_from_loro(&note) {
                continue;
            }
            let ulid = note.id.ulid().to_string();
            let sidecar = layout::crdt_sidecar_path(&self.book.root, &note.id);
            let doc =
                load_sidecar_or_seed_from_body(actor, &sidecar, &note.body, backend.as_ref())?;
            let previous_vv = state
                .exported_version_vectors
                .get(&ulid)
                .map(String::as_str)
                .unwrap_or(EMPTY_VERSION_VECTOR_JSON);
            let current_vv = doc.version_vector_json()?;
            // Skip when the version vector hasn't advanced — more reliable than hashing the
            // export bytes, which may be non-empty even for a no-op export.
            if current_vv == previous_vv {
                report.skipped_notes += 1;
                continue;
            }
            let updates = doc.updates_since_json(previous_vv)?;
            // Guard against a truly empty export (e.g. backend quirk) to avoid uploading noise.
            if content_revision(&updates) == content_revision(&[]) {
                state.exported_version_vectors.insert(ulid, current_vv);
                report.skipped_notes += 1;
                continue;
            }
            let path = patch_path(self.book.metadata.book_id.as_str(), &ulid, actor);
            self.store.put(&path, &updates)?;
            state.seen_patches.insert(path.clone());
            state.exported_version_vectors.insert(ulid, current_vv);
            report.uploaded_patches.push(path);
        }
        Ok(())
    }

    pub(super) fn patch_entries(&self, ulid: &str) -> CoreResult<Vec<ManagedObjectEntry>> {
        let prefix = format!(
            "syllepsis-sync/books/{}/notes/{ulid}/patches/",
            self.book.metadata.book_id
        );
        let mut entries = self
            .store
            .list(&prefix, ManagedObjectListDepth::ImmediateChildren)?;
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(entries)
    }
}

/// Load the sidecar; a missing or corrupt one is rebuilt from the body (markdown is the source of
/// truth). Only reached after reconcile, which has already written a trusted sidecar.
fn load_sidecar_or_seed_from_body(
    actor: &ActorId,
    sidecar: &std::path::Path,
    body: &str,
    backend: &dyn crate::crdt::CrdtBackend,
) -> CoreResult<Box<dyn NoteCrdt>> {
    if sidecar.exists() {
        if let Ok(doc) = backend.load_document(actor, &std::fs::read(sidecar)?) {
            return Ok(doc);
        }
    }
    Ok(backend.new_document(actor, body))
}

/// True if version vector `candidate` holds every op counted in `required` (both as the backend's
/// JSON encoding: an object mapping peer to op count).
pub(super) fn version_vector_includes(candidate: &str, required: &str) -> CoreResult<bool> {
    let parse = |json: &str| -> CoreResult<BTreeMap<String, u64>> {
        if json.trim().is_empty() {
            return Ok(BTreeMap::new());
        }
        serde_json::from_str(json)
            .map_err(|e| CoreError::Sync(format!("unreadable version vector {json:?}: {e}")))
    };
    let candidate = parse(candidate)?;
    Ok(parse(required)?
        .iter()
        .all(|(peer, count)| candidate.get(peer).copied().unwrap_or(0) >= *count))
}
