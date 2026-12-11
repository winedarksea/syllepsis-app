use super::*;
use crate::error::CoreResult;
use crate::markdown::frontmatter;
use crate::model::ObjectType;
use crate::storage::{Book, NoteStore};
use crate::sync::indexed_local_folder::IndexedLocalFolderSync;
use crate::sync::local_folder::content_revision;
use crate::sync::provider::{
    DeleteOutcome, PutOutcome, PutReceipt, RemoteEntry, RemoteExpectation, RemoteFingerprint,
    RemoteListing, RemoteListingRequest,
};
use crate::sync::{actor_id_for, sidecar_rel_path, LocalFolderSync};
use chrono::Utc;
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;

/// One device: a book dir plus a freshly-built engine sharing the given remote folder.
struct Device {
    book: Book,
    remote: PathBuf,
    cfg: SyncConfig,
}

impl Device {
    fn engine(&self) -> SyncEngine {
        let provider = Box::new(LocalFolderSync::open(&self.remote, &self.book.root).unwrap());
        let actor = actor_id_for(self.book.root.as_path()).unwrap();
        SyncEngine::new(self.book.root.clone(), provider, actor, &self.cfg)
    }
    fn human_readable_engine(&self) -> SyncEngine {
        let provider = Box::new(LocalFolderSync::open(&self.remote, &self.book.root).unwrap());
        let actor = actor_id_for(self.book.root.as_path()).unwrap();
        SyncEngine::new_human_readable_remote(
            self.book.root.clone(),
            provider,
            actor,
            &self.cfg,
            self.book.metadata.book_id.clone(),
            "",
        )
    }
    /// A human-readable engine over the fragment-aware [`IndexedLocalFolderSync`] test double,
    /// returned alongside a handle to its content-fetch counter (the bandwidth metric).
    fn indexed_engine(&self) -> (SyncEngine, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        let provider = self.indexed_provider();
        let counter = provider.get_count_handle();
        (self.indexed_engine_over(provider), counter)
    }
    /// The fragment-aware double over this device's remote, for a test to set hooks on.
    fn indexed_provider(&self) -> IndexedLocalFolderSync {
        IndexedLocalFolderSync::open(&self.remote, &self.book.root).unwrap()
    }
    fn indexed_engine_over(&self, provider: IndexedLocalFolderSync) -> SyncEngine {
        let actor = actor_id_for(self.book.root.as_path()).unwrap();
        SyncEngine::new_human_readable_remote(
            self.book.root.clone(),
            Box::new(provider),
            actor,
            &self.cfg,
            self.book.metadata.book_id.clone(),
            "",
        )
    }
    fn sync(&self) -> SyncReport {
        self.engine().sync().unwrap()
    }
}

fn two_devices() -> (tempfile::TempDir, Device, Device) {
    two_devices_with(SyncConfig {
        crdt_backend: crate::crdt::LWW_BACKEND.to_string(),
        ..SyncConfig::default()
    })
}

fn two_devices_with(cfg: SyncConfig) -> (tempfile::TempDir, Device, Device) {
    let tmp = tempfile::tempdir().unwrap();
    let remote = tmp.path().join("remote");
    // The folder provider refuses a missing root, so a test remote is created up front.
    std::fs::create_dir_all(&remote).unwrap();
    let a = Book::create(tmp.path().join("device-a"), "Shared").unwrap();
    let mut b = Book::create(tmp.path().join("device-b"), "Shared").unwrap();
    b.metadata.book_id = a.metadata.book_id.clone();
    b.save_metadata().unwrap();
    (
        tmp,
        Device {
            book: a,
            remote: remote.clone(),
            cfg: cfg.clone(),
        },
        Device {
            book: b,
            remote,
            cfg,
        },
    )
}

/// The one fingerprint a scripted (hostile) remote reports for every file.
fn fixed_remote_fingerprint() -> RemoteFingerprint {
    RemoteFingerprint {
        size: 0,
        modified: None,
        etag: Some("scripted".into()),
    }
}

/// What a scripted remote answers to every put.
fn accepted_put(revision: &str) -> PutOutcome {
    PutOutcome::Written(PutReceipt {
        revision: revision.to_string(),
        remote_fingerprint: Some(fixed_remote_fingerprint()),
    })
}

fn body_of(book: &Book, id: &crate::id::NoteId) -> String {
    book.store.read_note(id).unwrap().body
}

fn add_note(device: &Device, title: &str, body: &str) -> crate::id::NoteId {
    let mut note = device.book.new_note(ObjectType::Note, title).unwrap();
    note.body = body.into();
    device.book.save_note(&note).unwrap();
    note.id
}

/// The note's markdown file (notes live at the book root as `{id}.md`).
fn note_file(book: &Book, id: &crate::id::NoteId) -> PathBuf {
    book.root.join(format!("{}.md", id.as_str()))
}

fn note_rel(id: &crate::id::NoteId) -> String {
    format!("{}.md", id.as_str())
}

/// A note file's bytes with a new body, the way an editor save landing mid-pass writes it.
fn serialized_with_body(book: &Book, id: &crate::id::NoteId, body: &str) -> String {
    let mut note = book.store.read_note(id).unwrap();
    note.body = body.into();
    frontmatter::serialize_note(&note).unwrap()
}

mod basic;
mod delete_safety;
mod embedding_records;
mod indexed;
mod indexed_fingerprint_learning;
mod indexed_preconditions;
mod local_apply_gate;
mod locked;
mod merge_conflicts;
mod robustness;
mod sidecar_lineage;
mod sidecar_loss;
mod stale_listing;
mod sync_scope;
