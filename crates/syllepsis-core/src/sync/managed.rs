//! Managed cloud sync over an append-only Loro patch log.
//!
//! This engine deliberately does not use [`SyncEngine`](super::SyncEngine): API-backed cloud
//! stores should not race on one overwritten book file. Each note gets append-only Loro updates
//! named by timestamp/device id, plus occasional snapshots for cheap bootstrap.

use std::collections::{BTreeMap, BTreeSet};

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::config::SyncConfig;
use crate::crdt::{select_crdt_backend, ActorId};
use crate::error::{CoreError, CoreResult};
use crate::model::Note;
use crate::storage::{layout, write_atomic, Book, NoteStore};
use crate::sync::{actor_id_for, append_activity, content_revision, SyncActivityEvent};

#[path = "managed_inventory.rs"]
mod inventory;
#[path = "managed_state.rs"]
mod state;

use inventory::LocalNoteInventory;
pub use state::ManagedCloudSyncState;
use state::ManagedStateOrigin;

const MANIFEST_PATH: &str = "manifest.json";
const EMPTY_VERSION_VECTOR_JSON: &str = "{}";
const SNAPSHOT_DIR_SEGMENT: &str = "/snapshots/";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagedObjectEntry {
    pub path: String,
    pub size: u64,
}

/// How deep `ManagedObjectStore::list` walks below the prefix. Explicit because cloud backends
/// (OpenDAL) list only immediate children by default; a caller that must see every nested object
/// (e.g. deleting a notebook's whole prefix) has to ask for `Recursive`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagedObjectListDepth {
    /// Files directly under the prefix; nested directories are not descended into.
    ImmediateChildren,
    /// Every file at any depth under the prefix.
    Recursive,
}

pub trait ManagedObjectStore {
    /// Files (never directories) under `prefix`, walked to `depth`.
    fn list(
        &self,
        prefix: &str,
        depth: ManagedObjectListDepth,
    ) -> CoreResult<Vec<ManagedObjectEntry>>;
    fn get(&self, path: &str) -> CoreResult<Vec<u8>>;
    fn put(&mut self, path: &str, bytes: &[u8]) -> CoreResult<()>;
    fn delete(&mut self, path: &str) -> CoreResult<()>;
}

#[derive(Debug, Default, Clone)]
pub struct MemoryManagedObjectStore {
    objects: BTreeMap<String, Vec<u8>>,
}

impl MemoryManagedObjectStore {
    pub fn objects(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.objects
    }
}

impl ManagedObjectStore for MemoryManagedObjectStore {
    /// Mirrors OpenDAL semantics: `ImmediateChildren` hides anything below a further `/`.
    fn list(
        &self,
        prefix: &str,
        depth: ManagedObjectListDepth,
    ) -> CoreResult<Vec<ManagedObjectEntry>> {
        Ok(self
            .objects
            .iter()
            .filter(|(path, _)| match path.strip_prefix(prefix) {
                None => false,
                Some(remainder) => {
                    depth == ManagedObjectListDepth::Recursive || !remainder.contains('/')
                }
            })
            .map(|(path, bytes)| ManagedObjectEntry {
                path: path.clone(),
                size: bytes.len() as u64,
            })
            .collect())
    }

    fn get(&self, path: &str) -> CoreResult<Vec<u8>> {
        self.objects
            .get(path)
            .cloned()
            .ok_or_else(|| CoreError::Sync(format!("cloud object not found: {path}")))
    }

    fn put(&mut self, path: &str, bytes: &[u8]) -> CoreResult<()> {
        self.objects.insert(path.to_string(), bytes.to_vec());
        Ok(())
    }

    fn delete(&mut self, path: &str) -> CoreResult<()> {
        self.objects.remove(path);
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BookManifest {
    pub schema_version: u32,
    pub book_id: String,
    pub name: String,
    pub updated_at: chrono::DateTime<Utc>,
    pub notes: Vec<CloudNoteRecord>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CloudNoteRecord {
    pub note: Note,
    pub note_path: String,
    pub latest_snapshot_path: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct ManagedCloudReport {
    pub uploaded_patches: Vec<String>,
    pub downloaded_patches: Vec<String>,
    pub uploaded_snapshots: Vec<String>,
    pub reconstructed_notes: Vec<String>,
    pub uploaded_embeddings: Vec<String>,
    pub downloaded_embeddings: Vec<String>,
    pub skipped_notes: usize,
    /// Local notes that exist but failed to parse (or share an id with another file). Managed
    /// sync neither uploads nor overwrites them until the user repairs the file.
    pub skipped_unparseable_notes: Vec<String>,
    /// PIN-locked notes, left out of the Loro patch log: see [`excluded_from_loro`].
    pub skipped_pin_locked_notes: Vec<String>,
}

pub struct ManagedCloudSyncEngine<'a, S: ManagedObjectStore> {
    book: &'a Book,
    store: S,
    provider: String,
}

impl<'a, S: ManagedObjectStore> ManagedCloudSyncEngine<'a, S> {
    pub fn new(
        book: &'a Book,
        store: S,
        provider: impl Into<String>,
    ) -> ManagedCloudSyncEngine<'a, S> {
        ManagedCloudSyncEngine {
            book,
            store,
            provider: provider.into(),
        }
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    pub fn into_store(self) -> S {
        self.store
    }

    pub fn sync(&mut self) -> CoreResult<ManagedCloudReport> {
        ensure_loro_enabled(&self.book.config.sync)?;
        let actor = actor_id_for(&self.book.root)?;
        let backend = select_crdt_backend(&self.book.config.sync);
        if backend.name() != crate::crdt::LORO_BACKEND {
            return Err(CoreError::Sync(
                "managed cloud sync requires a build with the Loro feature enabled".into(),
            ));
        }

        let mut report = ManagedCloudReport::default();
        let mut state = self.load_state()?;
        let inventory = LocalNoteInventory::scan(self.book)?;
        report.skipped_unparseable_notes = inventory
            .unreadable_note_ids
            .iter()
            .map(|id| id.as_str().to_string())
            .collect();

        // Reconstruct notes that exist in cloud but not locally, seeding proper Loro history.
        self.reconstruct_remote_only_notes(&actor, &inventory, &mut state, &mut report)?;
        // Bring local markdown changes into CRDT sidecars before diffing.
        self.reconcile_local_notes_to_sidecars(&actor)?;
        // Upload local ops BEFORE downloading remote ones: keeps exported_version_vectors clean
        // and prevents re-uploading remote ops that were just merged into the local doc.
        self.upload_local_patches(&actor, &mut state, &mut report)?;
        // Merge remote patches in; the exported VV is advanced to include the remote frontier so
        // the next upload step only sends genuinely new local ops.
        self.apply_remote_patches(&actor, &mut state, &mut report)?;
        self.sync_embedding_sidecars(&mut report)?;
        self.upload_manifest(&state, &inventory)?;

        state.save(&self.book.root)?;
        self.book.store.refresh()?;
        append_activity(
            &self.book.root,
            &SyncActivityEvent::new(
                "managed_cloud",
                "sync_complete",
                None,
                format!(
                    "{} uploaded, {} downloaded",
                    report.uploaded_patches.len(),
                    report.downloaded_patches.len()
                ),
            ),
        )?;
        Ok(report)
    }

    pub fn compact(&mut self) -> CoreResult<ManagedCloudReport> {
        ensure_loro_enabled(&self.book.config.sync)?;
        let actor = actor_id_for(&self.book.root)?;
        let inventory = LocalNoteInventory::scan(self.book)?;
        self.reconcile_local_notes_to_sidecars(&actor)?;
        let mut state = self.load_state()?;
        let mut report = ManagedCloudReport::default();
        for note in self.book.store.read_all_notes()? {
            if excluded_from_loro(&note) {
                report
                    .skipped_pin_locked_notes
                    .push(note.id.as_str().to_string());
                continue;
            }
            let ulid = note.id.ulid().to_string();
            let sidecar = layout::crdt_sidecar_path(&self.book.root, &note.id);
            if !sidecar.exists() {
                continue;
            }
            let snap_path = snapshot_path(self.book.metadata.book_id.as_str(), &ulid);
            let snapshot = std::fs::read(&sidecar)?;
            self.store.put(&snap_path, &snapshot)?;
            state
                .latest_snapshots
                .insert(ulid.clone(), snap_path.clone());
            report.uploaded_snapshots.push(snap_path);
            // Delete superseded patches so cloud storage doesn't grow unboundedly.
            for entry in self.patch_entries(&ulid)? {
                let _ = self.store.delete(&entry.path);
                state.seen_patches.remove(&entry.path);
            }
        }
        self.upload_manifest(&state, &inventory)?;
        state.save(&self.book.root)?;
        Ok(report)
    }

    /// Load the local progress cache; when it had to start empty, re-derive the snapshot map from
    /// the cloud so the manifest keeps pointing at the snapshots compaction relies on (see
    /// `managed_state.rs` for why that one field cannot simply start empty).
    fn load_state(&self) -> CoreResult<ManagedCloudSyncState> {
        let (mut state, origin) =
            ManagedCloudSyncState::load_with_origin(&self.book.root, &self.provider)?;
        if origin == ManagedStateOrigin::StartedEmpty {
            self.rebuild_latest_snapshots_from_cloud(&mut state)?;
        }
        Ok(state)
    }

    fn rebuild_latest_snapshots_from_cloud(
        &self,
        state: &mut ManagedCloudSyncState,
    ) -> CoreResult<()> {
        let notes_prefix = cloud_path(self.book.metadata.book_id.as_str(), "notes/");
        // Recursive: snapshots live at notes/{ulid}/snapshots/, below the immediate children.
        for entry in self
            .store
            .list(&notes_prefix, ManagedObjectListDepth::Recursive)?
        {
            let Some(relative) = entry.path.strip_prefix(&notes_prefix) else {
                continue;
            };
            let Some((ulid, _)) = relative.split_once(SNAPSHOT_DIR_SEGMENT) else {
                continue;
            };
            // Snapshot names are nanosecond timestamps, so the greatest path is the newest.
            let newer = state
                .latest_snapshots
                .get(ulid)
                .is_none_or(|known| entry.path > *known);
            if newer {
                state
                    .latest_snapshots
                    .insert(ulid.to_string(), entry.path.clone());
            }
        }
        Ok(())
    }

    pub fn load_manifest(&self) -> CoreResult<Option<BookManifest>> {
        let path = cloud_path(self.book.metadata.book_id.as_str(), MANIFEST_PATH);
        match self.store.get(&path) {
            Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
            Err(CoreError::Sync(message)) if message.contains("not found") => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn reconstruct_remote_only_notes(
        &mut self,
        actor: &ActorId,
        inventory: &LocalNoteInventory,
        state: &mut ManagedCloudSyncState,
        report: &mut ManagedCloudReport,
    ) -> CoreResult<()> {
        let Some(manifest) = self.load_manifest()? else {
            return Ok(());
        };
        for record in manifest.notes {
            // Any local file for this note, even one that fails to parse, means "not remote-only":
            // rebuilding over it would discard local edits that were never uploaded.
            if inventory.has_local_file_for(&self.book.root, &record.note.id) {
                continue;
            }
            if excluded_from_loro(&record.note) {
                report
                    .skipped_pin_locked_notes
                    .push(record.note.id.as_str().to_string());
                continue;
            }
            let ulid = record.note.id.ulid().to_string();
            self.reconstruct_note_from_cloud(actor, &record, &ulid, state, report)?;
        }
        Ok(())
    }

    /// Download a note that exists only in the cloud, saving both the markdown and a proper Loro
    /// sidecar. Using the cloud Loro history rather than starting a fresh local doc prevents the
    /// two histories from being treated as concurrent and producing duplicated text on merge.
    fn reconstruct_note_from_cloud(
        &mut self,
        actor: &ActorId,
        record: &CloudNoteRecord,
        ulid: &str,
        state: &mut ManagedCloudSyncState,
        report: &mut ManagedCloudReport,
    ) -> CoreResult<()> {
        let backend = select_crdt_backend(&self.book.config.sync);
        let mut doc = if let Some(path) = &record.latest_snapshot_path {
            backend.load_document(actor, &self.store.get(path)?)?
        } else {
            backend.new_document(actor, "")
        };
        let patch_entries = self.patch_entries(ulid)?;
        for entry in &patch_entries {
            doc.import_updates(&self.store.get(&entry.path)?)?;
            state.seen_patches.insert(entry.path.clone());
        }
        let mut note = record.note.clone();
        note.body = doc.text();
        self.book.save_note(&note)?;

        // Save the Loro sidecar with the cloud history so reconcile sees it as already up-to-date
        // and upload_local_patches sees no new local ops to emit.
        let sidecar = layout::crdt_sidecar_path(&self.book.root, &note.id);
        write_atomic(&sidecar, &doc.snapshot()?)?;

        // Mark the cloud VV as already exported: these ops came from the cloud, no need to
        // re-upload them.
        if let Ok(vv) = doc.version_vector_json() {
            state.exported_version_vectors.insert(ulid.to_string(), vv);
        }
        if let Some(snapshot) = &record.latest_snapshot_path {
            state
                .latest_snapshots
                .insert(ulid.to_string(), snapshot.clone());
        }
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

    fn reconcile_local_notes_to_sidecars(&self, actor: &ActorId) -> CoreResult<()> {
        let backend = select_crdt_backend(&self.book.config.sync);
        for note in self.book.store.read_all_notes()? {
            if excluded_from_loro(&note) {
                continue;
            }
            let sidecar = layout::crdt_sidecar_path(&self.book.root, &note.id);
            let mut doc = if sidecar.exists() {
                match backend.load_document(actor, &std::fs::read(&sidecar)?) {
                    Ok(doc) => doc,
                    // Corrupt sidecar: markdown is the source of truth, rebuild from it.
                    Err(_) => backend.new_document(actor, &note.body),
                }
            } else {
                backend.new_document(actor, &note.body)
            };
            if doc.text() != note.body {
                doc.set_text(&note.body);
            }
            write_atomic(&sidecar, &doc.snapshot()?)?;
        }
        Ok(())
    }

    fn apply_remote_patches(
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
            let mut doc = if sidecar.exists() {
                match backend.load_document(actor, &std::fs::read(&sidecar)?) {
                    Ok(doc) => doc,
                    // Corrupt sidecar: markdown is the source of truth, rebuild from it.
                    Err(_) => backend.new_document(actor, &note.body),
                }
            } else {
                backend.new_document(actor, &note.body)
            };
            let mut changed = false;
            let downloaded_count_before_note = report.downloaded_patches.len();
            for entry in self.patch_entries(&ulid)? {
                if state.seen_patches.contains(&entry.path) {
                    continue;
                }
                doc.import_updates(&self.store.get(&entry.path)?)?;
                state.seen_patches.insert(entry.path.clone());
                report.downloaded_patches.push(entry.path);
                changed = true;
            }
            if changed {
                note.body = doc.text();
                self.book.save_note(&note)?;
                write_atomic(&sidecar, &doc.snapshot()?)?;
                // Advance the exported frontier to include the remote peers' ops so the NEXT
                // upload pass only emits genuinely new local work.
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
                            "remote Loro merge applied ({} new patch{})",
                            report.downloaded_patches.len() - downloaded_count_before_note,
                            if report.downloaded_patches.len() - downloaded_count_before_note == 1 {
                                ""
                            } else {
                                "es"
                            }
                        ),
                    ),
                )?;
            }
        }
        Ok(())
    }

    fn upload_local_patches(
        &mut self,
        actor: &ActorId,
        state: &mut ManagedCloudSyncState,
        report: &mut ManagedCloudReport,
    ) -> CoreResult<()> {
        let backend = select_crdt_backend(&self.book.config.sync);
        for note in self.book.store.read_all_notes()? {
            if excluded_from_loro(&note) {
                report
                    .skipped_pin_locked_notes
                    .push(note.id.as_str().to_string());
                continue;
            }
            let ulid = note.id.ulid().to_string();
            let sidecar = layout::crdt_sidecar_path(&self.book.root, &note.id);
            let doc = if sidecar.exists() {
                match backend.load_document(actor, &std::fs::read(&sidecar)?) {
                    Ok(doc) => doc,
                    // Corrupt sidecar: markdown is the source of truth, rebuild from it.
                    Err(_) => backend.new_document(actor, &note.body),
                }
            } else {
                backend.new_document(actor, &note.body)
            };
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

    fn upload_manifest(
        &mut self,
        state: &ManagedCloudSyncState,
        inventory: &LocalNoteInventory,
    ) -> CoreResult<()> {
        let mut notes: Vec<CloudNoteRecord> = self
            .book
            .store
            .read_all_notes()?
            .into_iter()
            .map(|mut note| {
                let ulid = note.id.ulid().to_string();
                let note_path = layout::note_filename(&note.id);
                note.body.clear();
                CloudNoteRecord {
                    note,
                    note_path,
                    latest_snapshot_path: state.latest_snapshots.get(&ulid).cloned(),
                }
            })
            .collect();
        // A note this device cannot read still exists; keep its cloud record so other devices
        // are not told it vanished.
        if inventory.has_unreadable_files() {
            if let Some(previous) = self.load_manifest()? {
                notes.extend(previous.notes.into_iter().filter(|record| {
                    !inventory.is_readable(&record.note.id)
                        && inventory.has_local_file_for(&self.book.root, &record.note.id)
                }));
            }
        }
        let manifest = BookManifest {
            schema_version: 1,
            book_id: self.book.metadata.book_id.clone(),
            name: self.book.metadata.name.clone(),
            updated_at: Utc::now(),
            notes,
        };
        let bytes = serde_json::to_vec_pretty(&manifest)?;
        self.store.put(
            &cloud_path(self.book.metadata.book_id.as_str(), MANIFEST_PATH),
            &bytes,
        )
    }

    fn sync_embedding_sidecars(&mut self, report: &mut ManagedCloudReport) -> CoreResult<()> {
        let local_dir = layout::embeddings_dir(&self.book.root);
        std::fs::create_dir_all(&local_dir)?;
        // Includes notes that fail to parse: their embeddings are not orphans.
        let local_note_ulids = self
            .book
            .store
            .indexed_note_ids_including_unparseable()
            .iter()
            .map(|id| id.ulid().to_string())
            .collect::<BTreeSet<_>>();
        let remote_prefix = cloud_path(self.book.metadata.book_id.as_str(), "embeddings/");
        let remote_entries = self
            .store
            .list(&remote_prefix, ManagedObjectListDepth::ImmediateChildren)?;
        let mut remote_by_name = remote_entries
            .into_iter()
            .filter_map(|entry| {
                entry
                    .path
                    .strip_prefix(&remote_prefix)
                    .map(|name| (name.to_string(), entry.path.clone()))
            })
            .collect::<BTreeMap<_, _>>();

        for entry in std::fs::read_dir(&local_dir)? {
            let path = entry?.path();
            if path.extension().and_then(|extension| extension.to_str()) != Some("svec") {
                continue;
            }
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let ulid = name.strip_suffix(".svec").unwrap_or(name);
            if !local_note_ulids.contains(ulid) {
                let _ = std::fs::remove_file(&path);
                continue;
            }
            let local_bytes = std::fs::read(&path)?;
            let remote_path = remote_by_name.remove(name);
            match remote_path {
                None => {
                    let destination = format!("{remote_prefix}{name}");
                    self.store.put(&destination, &local_bytes)?;
                    report.uploaded_embeddings.push(destination);
                }
                Some(remote_path) => {
                    let remote_bytes = self.store.get(&remote_path)?;
                    let local_rank =
                        crate::embeddings::sidecar_preference_rank(self.book, &local_bytes);
                    let remote_rank =
                        crate::embeddings::sidecar_preference_rank(self.book, &remote_bytes);
                    if local_rank > remote_rank {
                        self.store.put(&remote_path, &local_bytes)?;
                        report.uploaded_embeddings.push(remote_path);
                    } else if remote_rank > local_rank {
                        crate::embeddings::write_sidecar_atomic(
                            &path,
                            &crate::embeddings::sidecar::decode(&remote_bytes)?,
                        )?;
                        report.downloaded_embeddings.push(remote_path);
                    }
                }
            }
        }

        for (name, remote_path) in remote_by_name {
            let ulid = name.strip_suffix(".svec").unwrap_or(&name);
            if !local_note_ulids.contains(ulid) {
                self.store.delete(&remote_path)?;
                continue;
            }
            let remote_bytes = self.store.get(&remote_path)?;
            crate::embeddings::write_sidecar_atomic(
                &local_dir.join(name),
                &crate::embeddings::sidecar::decode(&remote_bytes)?,
            )?;
            report.downloaded_embeddings.push(remote_path);
        }
        Ok(())
    }

    fn patch_entries(&self, ulid: &str) -> CoreResult<Vec<ManagedObjectEntry>> {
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

/// PIN-locked notes stay out of the Loro patch log. Their body is ciphertext whose nonces live
/// in frontmatter, which this engine does not sync, so a patched body could never be decrypted
/// on a peer, and a character-level merge of two ciphertexts is garbage. The LWW backend that
/// `SyncEngine::doc_backend_for` switches to cannot be used here: it has no incremental-update
/// API, which is all this engine exchanges. Locked notes therefore do not sync through managed
/// cloud until a whole-note exchange exists; they are reported in `skipped_pin_locked_notes`.
fn excluded_from_loro(note: &Note) -> bool {
    note.is_pin_locked()
}

fn ensure_loro_enabled(cfg: &SyncConfig) -> CoreResult<()> {
    if cfg.crdt_backend != crate::crdt::LORO_BACKEND {
        return Err(CoreError::Sync(
            "managed cloud sync requires Loro; enable the Loro merge strategy in Sync settings"
                .into(),
        ));
    }
    Ok(())
}

fn cloud_path(book_id: &str, path: &str) -> String {
    format!("syllepsis-sync/books/{book_id}/{path}")
}

fn patch_path(book_id: &str, ulid: &str, actor: &ActorId) -> String {
    format!(
        "syllepsis-sync/books/{book_id}/notes/{ulid}/patches/{}_{}.loro_patch",
        Utc::now().timestamp_nanos_opt().unwrap_or_default(),
        actor.as_str()
    )
}

fn snapshot_path(book_id: &str, ulid: &str) -> String {
    format!(
        "syllepsis-sync/books/{book_id}/notes/{ulid}/snapshots/{}.loro_snapshot",
        Utc::now().timestamp_nanos_opt().unwrap_or_default()
    )
}

#[cfg(test)]
#[path = "managed_tests.rs"]
mod tests;
