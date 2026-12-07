//! Phase 4 sync: CRDT-backed, last-write-safe synchronization of a book to a user-owned remote.
//!
//! The pieces fit together as:
//! - [`crdt`](crate::crdt) — per-note convergent documents (the merge layer).
//! - [`SyncProvider`] — the remote-store seam ([`LocalFolderSync`] is the default).
//! - [`SyncState`](state::SyncState) — this device's last-sync fingerprints (loop prevention).
//! - [`plan`](plan::plan) — the pure who-changed-what decision matrix.
//! - [`SyncEngine`] — the orchestration that reconciles markdown ⇄ sidecars, runs the plan against
//!   the provider, and merges concurrent edits.
//!
//! Design rules realized here (sync-backup.md, platform-infra.md): markdown is the source of truth
//! for *local* edits; per-note CRDT sidecars merge across devices; binary assets are tracked by
//! UUID sidecars rather than CRDT'd; and conflicts on non-mergeable files become explicit
//! `.conflict-*` copies the user resolves.

mod activity;
mod assets;
mod cloud_index;
mod cloud_provider_marker;
mod deletion_guard;
mod engine;
mod folder_remote_files;
mod folder_revision_cache;
mod folder_root_guard;
#[cfg(test)]
mod indexed_local_folder;
mod local_folder;
mod managed;
mod paths;
mod plan;
mod provider;
mod remote_fingerprint;
mod state;
mod trash;
mod walk;

pub use activity::{
    append_activity, latest_note_activity, list_activity, prune_activity, summarize_activity,
    NoteSyncActivity, SyncActivityEvent, SyncActivitySummary,
};
pub use assets::{
    assign as assign_asset_uuid, is_asset as is_asset_path, AssetRegistry, AssetSidecar,
};
pub use cloud_index::{
    build_remote_entries, build_remote_listing, fragment_path, is_cloud_index_path,
    parse_index_fragment, CloudIndex, CloudIndexFragment, IndexEntry, ListedRemoteFile,
    MergedEntry, UnreadableIndexFragment, CLOUD_INDEX_DIR, CLOUD_INDEX_SCHEMA_VERSION,
};
pub use cloud_provider_marker::{
    cloud_provider_marker_path, forget_cloud_remote_root, load_cloud_provider_marker,
    save_cloud_remote_root, saved_cloud_remote_root, update_cloud_provider_marker,
    CloudProviderMarker, CLOUD_PROVIDER_MARKER_FILE,
};
pub use deletion_guard::{
    guard_planned_deletions, refusal_fingerprint, DeletionOverride, MassDeletionDestination,
    MassDeletionDirection, MassDeletionReason, MassDeletionRefusal, RefusedDeletionDirection,
    SyncableFileCounts,
};
pub use engine::deferral::{DeferralReason, DeferredSyncPath};
pub use engine::local_apply_gate::{LocalApplyGate, NoLocalApplyGate};
pub use engine::{SyncEngine, SyncReport};
pub use folder_root_guard::{refuse_sync_folder_overlapping_book, SyncFolderOverlap};
pub use local_folder::{content_revision, LocalFolderSync};
pub use managed::{
    BookManifest, ManagedCloudReport, ManagedCloudSyncEngine, ManagedCloudSyncState,
    ManagedObjectEntry, ManagedObjectListDepth, ManagedObjectStore, MemoryManagedObjectStore,
    WholeNoteBase,
};
pub use paths::{contained_join, is_containable_segment};
pub use plan::{plan, SyncAction};
pub use provider::{
    provider_descriptors, DeleteOutcome, PutOutcome, PutReceipt, RemoteEntry, RemoteExpectation,
    RemoteFingerprint, RemoteListing, RemoteListingRequest, RemoteRevision, SyncProvider,
    SyncProviderDescriptor, SyncProviderKind, GITHUB_ID, GOOGLE_DRIVE_ID, LOCAL_FOLDER_ID,
};
pub use state::{RootBoundSyncState, SyncState, SyncedFile};
pub use trash::{
    list_sync_trash_entries, move_to_sync_trash, purge_expired_sync_trash, sync_trash_dir,
    SyncTrashEntry, SYNC_TRASH_DIR,
};
pub use walk::{SkippedSyncPath, SkippedSyncPathReason};

use std::path::Path;

use crate::crdt::ActorId;
use crate::error::CoreResult;
use crate::id::NoteId;
use crate::storage::layout;

/// File name (under `_sync/`) holding this device's persistent actor id.
const ACTOR_FILE: &str = "actor-id";

/// Resolve this device's actor id, minting and persisting one under `_sync/` on first call. Every
/// device must have a *distinct, stable* actor so CRDT tie-breaks are deterministic — so it is
/// device-local (never synced) and survives restarts.
pub fn actor_id_for(book_root: &Path) -> CoreResult<ActorId> {
    let path = layout::sync_dir(book_root).join(ACTOR_FILE);
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let trimmed = existing.trim();
        if !trimmed.is_empty() {
            return Ok(ActorId::new(trimmed));
        }
    }
    let actor = ActorId::generate();
    std::fs::create_dir_all(layout::sync_dir(book_root))?;
    std::fs::write(&path, actor.as_str())?;
    Ok(actor)
}

/// True if a book-relative path is a note markdown file — the only kind synced through a CRDT
/// sidecar. The test is the id scheme itself: a note's filename stem is its `{type}-{slug}-{ulid}`
/// id, so it parses as a [`NoteId`]; category files (`_categories/x.md`), `_book.md`, and conflict
/// copies do not, and are synced as plain files.
pub fn is_note_md(path: &str) -> bool {
    path.rsplit('/')
        .next()
        .and_then(|name| name.strip_suffix(".md"))
        .map(|stem| NoteId::parse(stem).is_ok())
        .unwrap_or(false)
}

/// The CRDT sidecar's book-relative path for a note markdown path, or `None` if the path is not a
/// note. Keyed on the ulid, so it is independent of the note's slug/folder.
pub fn sidecar_rel_path(note_path: &str) -> Option<String> {
    let stem = note_path.rsplit('/').next()?.strip_suffix(".md")?;
    let id = NoteId::parse(stem).ok()?;
    Some(format!(
        "{}/{}.{}",
        layout::CRDT_DIR,
        id.ulid(),
        layout::CRDT_EXTENSION
    ))
}

/// The name of a git repository's metadata: a directory in a normal checkout, a file pointing
/// elsewhere in a worktree or submodule.
pub const GIT_METADATA_NAME: &str = ".git";

/// True if any component of a POSIX path is git metadata (see [`GIT_METADATA_NAME`]). Git owns
/// these files; syncing them would copy (or overwrite) another tool's repository state.
pub fn is_git_metadata_path(path: &str) -> bool {
    path.split('/')
        .any(|component| component == GIT_METADATA_NAME)
}

/// True if a book-relative path is device-local bookkeeping, ephemeral cache data, git metadata,
/// or OS metadata that must never be synced. Applied to both sides, so an excluded path is never
/// planned: a local copy is never pushed or deleted, a remote copy never pulled or deleted.
pub fn is_local_only(path: &str) -> bool {
    let first = path.split('/').next().unwrap_or("");
    first == layout::SYNC_DIR
        || first == layout::DERIVED_DIR
        || is_git_metadata_path(path)
        || path.split('/').any(|component| component == ".DS_Store")
        // Crash leftovers from `storage::write_atomic`'s temp-then-rename: never real content.
        || path
            .rsplit('/')
            .next()
            .is_some_and(|name| name.contains(".tmp-"))
}

/// True if a path is a CRDT sidecar (`_crdt/*.crdt`). Sidecars are synced, but as *dependents* of
/// their note rather than as independently-planned files, so the planner skips them.
pub fn is_sidecar(path: &str) -> bool {
    path.starts_with(&format!("{}/", layout::CRDT_DIR))
        && path.ends_with(&format!(".{}", layout::CRDT_EXTENSION))
}

/// True for generated per-note embedding records. These are synced as ordinary primary files,
/// except concurrent writes converge to one record without creating user-facing conflict copies.
pub fn is_embedding_sidecar(path: &str) -> bool {
    path.starts_with(&format!("{}/", layout::EMBEDDINGS_DIR)) && path.ends_with(".svec")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ObjectType;

    #[test]
    fn note_files_are_detected_by_the_id_scheme() {
        let id = NoteId::generate(ObjectType::Note.id_prefix(), "kitchen wiring");
        let note_path = format!("{}.md", id.as_str());
        assert!(is_note_md(&note_path));
        assert!(is_note_md(&format!("subdir/{note_path}")));
        // Non-notes:
        assert!(!is_note_md("_categories/electrical.md"));
        assert!(!is_note_md("_book.md"));
        assert!(!is_note_md("note-x.conflict-ab12.md"));
    }

    #[test]
    fn sidecar_path_is_keyed_on_the_ulid() {
        let id = NoteId::generate(ObjectType::Note.id_prefix(), "title here");
        let note_path = format!("{}.md", id.as_str());
        let sidecar = sidecar_rel_path(&note_path).unwrap();
        assert_eq!(sidecar, format!("_crdt/{}.crdt", id.ulid()));
        assert!(is_sidecar(&sidecar));
        assert!(sidecar_rel_path("_book.md").is_none());
    }

    #[test]
    fn os_metadata_files_are_local_only() {
        assert!(is_local_only(".DS_Store"));
        assert!(is_local_only("_categories/.DS_Store"));
        assert!(!is_local_only("_categories/real.md"));
    }

    #[test]
    fn git_metadata_is_local_only_at_any_depth() {
        assert!(is_local_only(".git/HEAD"));
        assert!(is_local_only(".git"));
        assert!(is_local_only("vendor/submodule/.git"));
        assert!(is_local_only("vendor/submodule/.git/config"));
        assert!(!is_local_only(".gitignore"));
        assert!(!is_local_only("notes/.gitkeep"));
        assert!(!is_local_only("my.git/notes.md"));
    }

    #[test]
    fn actor_id_is_stable_across_calls() {
        let dir = tempfile::tempdir().unwrap();
        let a = actor_id_for(dir.path()).unwrap();
        let b = actor_id_for(dir.path()).unwrap();
        assert_eq!(a.as_str(), b.as_str());
    }
}
