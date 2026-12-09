//! Managed cloud sync over an append-only Loro patch log, plus a whole-note exchange for
//! PIN-locked notes.
//!
//! This engine deliberately does not use [`SyncEngine`](super::SyncEngine): API-backed cloud
//! stores should not race on one overwritten book file. Each plaintext note gets append-only Loro
//! updates named by timestamp/device id, plus occasional snapshots for cheap bootstrap
//! (`managed_loro.rs`). A PIN-locked note cannot ride that log (see [`excluded_from_loro`]); its
//! stored file travels whole, as immutable revisions (`managed_whole_note_revisions.rs`,
//! `managed_locked.rs`).

use std::collections::BTreeMap;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::config::SyncConfig;
use crate::crdt::{select_crdt_backend, ActorId};
use crate::error::{CoreError, CoreResult};
use crate::model::Note;
use crate::storage::{layout, Book, NoteStore};
use crate::sync::{actor_id_for, append_activity, SyncActivityEvent};

#[path = "managed_embeddings.rs"]
mod embeddings;
#[path = "managed_inventory.rs"]
mod inventory;
#[path = "managed_keycheck.rs"]
mod keycheck;
#[path = "managed_locked.rs"]
mod locked;
#[path = "managed_loro.rs"]
mod loro;
#[path = "managed_whole_note_revisions.rs"]
mod revisions;
#[path = "managed_state.rs"]
mod state;
#[path = "managed_store.rs"]
mod store;

use inventory::LocalNoteInventory;
use revisions::{decide_whole_note_exchange, WholeNoteDecision, WholeNoteHistory};
use state::ManagedStateOrigin;
pub use state::{ManagedCloudSyncState, WholeNoteBase};
pub use store::{
    ManagedObjectEntry, ManagedObjectListDepth, ManagedObjectStore, MemoryManagedObjectStore,
};

const MANIFEST_PATH: &str = "manifest.json";
const EMPTY_VERSION_VECTOR_JSON: &str = "{}";
const SNAPSHOT_DIR_SEGMENT: &str = "/snapshots/";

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
    /// Frontmatter only (body cleared). For a locked note that includes its encryption metadata.
    pub note: Note,
    pub note_path: String,
    pub latest_snapshot_path: Option<String>,
    /// Newest whole-note revision (the stored file, as on disk), if the note was ever exchanged
    /// whole. For a locked note this, not the Loro log, is how a new device rebuilds it.
    #[serde(default)]
    pub whole_note_revision_path: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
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
    /// Cloud paths of whole-note revisions uploaded (locked notes, and unlocks).
    pub uploaded_whole_note_revisions: Vec<String>,
    /// Cloud paths of whole-note revisions written to this device.
    pub downloaded_whole_note_revisions: Vec<String>,
    /// Book-relative paths of conflict copies kept for locked notes changed on both sides.
    pub whole_note_conflict_copies: Vec<String>,
    /// Book-relative labels of plaintext variants that lost to a locked version and were moved to
    /// this device's sync trash (`_derived/sync-trash/`).
    pub plaintext_moved_to_sync_trash: Vec<String>,
    /// Whole-note revisions whose bytes did not match their name (hash, note, lock state), as
    /// `path: reason`. Nothing was written for them; the note waits for a good revision while the
    /// rest of the book syncs.
    pub skipped_unverifiable_whole_note_revisions: Vec<String>,
    /// The PIN keycheck (`_pinlock.json`) was uploaded or downloaded.
    pub pinlock_keycheck_transferred: bool,
    /// This device and the cloud hold different PIN keychecks, both changed since the last sync.
    /// Neither was touched; locked notes from the other side will not open with this device's PIN.
    pub pinlock_keycheck_conflict: bool,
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
        // First, so locked notes adopted below can be opened with the book's PIN.
        self.exchange_pinlock_keycheck(&mut state, &mut report)?;
        let mut histories = self.load_whole_note_histories()?;

        // Notes in the cloud but not here: locked ones whole, the rest from their Loro history.
        self.reconstruct_remote_only_notes(
            &actor,
            &inventory,
            &histories,
            &mut state,
            &mut report,
        )?;
        // Bring local markdown changes into CRDT sidecars before diffing.
        self.reconcile_local_notes_to_sidecars(&actor, &mut state)?;
        // Upload local ops BEFORE downloading remote ones: keeps exported_version_vectors clean
        // and prevents re-uploading remote ops that were just merged into the local doc.
        self.upload_local_patches(&actor, &mut state, &mut report)?;
        // Merge remote patches in; the exported VV is advanced to include the remote frontier so
        // the next upload step only sends genuinely new local ops.
        self.apply_remote_patches(&actor, &mut state, &mut report)?;
        self.exchange_whole_notes(&actor, &mut histories, &mut state, &mut report)?;
        self.sync_embedding_sidecars(&mut report)?;
        self.upload_manifest(&state, &inventory, &histories)?;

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
                    report.uploaded_patches.len() + report.uploaded_whole_note_revisions.len(),
                    report.downloaded_patches.len() + report.downloaded_whole_note_revisions.len()
                ),
            ),
        )?;
        Ok(report)
    }

    /// Snapshot each plaintext note's sidecar and delete the patches it supersedes. Locked notes
    /// are skipped: their sidecar is an LWW register over ciphertext, not a Loro history, and their
    /// pre-lock plaintext patches stay (see `excluded_from_loro`).
    pub fn compact(&mut self) -> CoreResult<ManagedCloudReport> {
        ensure_loro_enabled(&self.book.config.sync)?;
        let actor = actor_id_for(&self.book.root)?;
        let inventory = LocalNoteInventory::scan(self.book)?;
        let mut state = self.load_state()?;
        self.reconcile_local_notes_to_sidecars(&actor, &mut state)?;
        let mut report = ManagedCloudReport::default();
        for note in self.book.store.read_all_notes()? {
            if excluded_from_loro(&note) {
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
        let histories = self.load_whole_note_histories()?;
        self.upload_manifest(&state, &inventory, &histories)?;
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
        histories: &BTreeMap<String, WholeNoteHistory>,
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
            let ulid = record.note.id.ulid().to_string();
            let history = histories.get(&ulid);
            if decide_whole_note_exchange(None, history, None) == WholeNoteDecision::AdoptHead {
                let head = history.and_then(WholeNoteHistory::head).cloned();
                let head = head.expect("adopting requires a head");
                self.adopt_remote_only_whole_note(actor, &ulid, &head, state, report)?;
            } else if record.note.is_pin_locked() {
                // Locked in the manifest but never uploaded whole: its Loro log (if any) holds no
                // decryptable body, so there is nothing safe to rebuild until its owner syncs.
                tracing::warn!(note = %crate::log_redaction::loggable(&record.note.id), "locked cloud note has no whole-note revision");
            } else {
                self.reconstruct_note_from_cloud(actor, &record, state, report)?;
            }
        }
        Ok(())
    }

    fn upload_manifest(
        &mut self,
        state: &ManagedCloudSyncState,
        inventory: &LocalNoteInventory,
        histories: &BTreeMap<String, WholeNoteHistory>,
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
                    whole_note_revision_path: histories
                        .get(&ulid)
                        .and_then(WholeNoteHistory::head)
                        .map(|head| head.path.clone()),
                }
            })
            .collect();
        // A note this device cannot read still exists; keep its cloud record so other devices
        // are not told it vanished.
        // The inventory predates this pass's reconstructions, so a note rebuilt in this pass can
        // still look unreadable to it: skip any record already listed from the store.
        if inventory.has_unreadable_files() {
            let listed_ulids: std::collections::BTreeSet<String> = notes
                .iter()
                .map(|record| record.note.id.ulid().to_string())
                .collect();
            if let Some(previous) = self.load_manifest()? {
                notes.extend(previous.notes.into_iter().filter(|record| {
                    !listed_ulids.contains(record.note.id.ulid())
                        && !inventory.is_readable(&record.note.id)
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
}

/// PIN-locked notes stay out of the Loro patch log. Their body is ciphertext whose nonces live in
/// frontmatter, which the log does not carry, so a patched body could never be decrypted on a
/// peer, and a character-level merge of two ciphertexts is garbage. They travel as whole stored
/// files instead (`managed_locked.rs`). Once a note is locked no further Loro patches are uploaded
/// for it; the plaintext patches uploaded before the lock are left in the cloud (acceptable under
/// the "safe at rest" threat model, and they are the history an unlocking device rebuilds its
/// sidecar from), and compaction never snapshots a locked note's sidecar.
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
