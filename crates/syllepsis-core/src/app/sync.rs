//! Application command surface for Phase 4 sync. Framework-agnostic operations over a [`Book`]
//! that the Tauri shell wraps as commands (and a PWA worker can call directly).
//!
//! Only the local/mounted-folder provider is wired in-core today (the cloud HTTP providers are
//! declared in [`provider_descriptors`] for the UI roadmap), so the one action here runs a sync
//! pass against a folder — which is exactly how the Google Drive / Dropbox desktop clients expose
//! the cloud, so it is real sync, not a placeholder.

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::storage::Book;
use crate::sync::{
    self, DeletionOverride, LocalFolderSync, SyncEngine, SyncProviderDescriptor, SyncReport,
    SyncState,
};

/// A snapshot of the book's sync configuration for the settings UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncStatusDto {
    /// Whether sync is enabled in config.
    pub enabled: bool,
    /// The selected CRDT backend (`lww` or `loro`).
    pub crdt_backend: String,
    /// This device's stable actor id (for diagnostics / "this device" labeling).
    pub actor_id: String,
    /// Every sync target the app advertises, with honest `implemented` flags.
    pub providers: Vec<SyncProviderDescriptor>,
}

/// The sync targets the app knows how to offer.
pub fn provider_descriptors() -> Vec<SyncProviderDescriptor> {
    sync::provider_descriptors()
}

/// Report this book's sync configuration and this device's identity.
pub fn sync_status(book: &Book) -> CoreResult<SyncStatusDto> {
    Ok(SyncStatusDto {
        enabled: book.config.sync.enabled,
        crdt_backend: book.config.sync.crdt_backend.clone(),
        actor_id: sync::actor_id_for(&book.root)?.as_str().to_string(),
        providers: provider_descriptors(),
    })
}

/// Run one sync pass against a local/mounted folder at `remote_path` (a cloud-drive mount, an
/// external disk, or a plain directory). Refreshes the note store afterward so pulled notes are
/// immediately visible. A folder that is the book, lies inside it, or contains it is refused.
/// `deletion_override` is the user's answer to an earlier mass-deletion refusal for this folder
/// (see [`DeletionOverride`]).
pub fn sync_to_local_folder(
    book: &Book,
    remote_path: &str,
    deletion_override: DeletionOverride,
) -> CoreResult<SyncReport> {
    if !book.config.sync.enabled {
        return Err(CoreError::Sync(
            "sync is disabled in this book's config".into(),
        ));
    }
    sync::refuse_sync_folder_overlapping_book(&book.root, std::path::Path::new(remote_path))?;
    let provider = Box::new(LocalFolderSync::open(remote_path, &book.root)?);
    let actor = sync::actor_id_for(&book.root)?;
    let report = SyncEngine::new(book.root.clone(), provider, actor, &book.config.sync)
        .with_book_id(book.metadata.book_id.clone())
        .with_deletion_override(deletion_override)
        .sync()?;
    // A pull may have written new note files; rebuild the id index so they resolve.
    book.store.refresh()?;
    remove_locked_note_text_after_sync_pass(book, &report);
    Ok(report)
}

/// What [`forget_sync_state`] removed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ForgetSyncStateReport {
    /// Whether a saved sync state existed for the provider.
    pub sync_state_deleted: bool,
    /// Whether a saved cloud remote root (`_sync/cloud-provider.json`) was forgotten with it.
    pub saved_remote_root_forgotten: bool,
}

/// Forget everything this device remembers about syncing `book` with `provider`: the next pass
/// treats both sides as new, so it pushes, pulls or compares by content and never deletes. The
/// recovery for a pass refused as a mass deletion when the remote really is a different folder.
///
/// The provider's saved remote root goes too, so the next pass resolves its folder afresh (by
/// notebook identity, then by name) instead of returning to the one the user is recovering from.
///
/// The caller must hold the sync lock (no pass may be running, or it would save its state back).
pub fn forget_sync_state(book: &Book, provider: &str) -> CoreResult<ForgetSyncStateReport> {
    let is_provider_id = !provider.is_empty()
        && provider
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
    if !is_provider_id {
        return Err(CoreError::Sync(format!(
            "not a sync provider id: {provider:?}"
        )));
    }
    Ok(ForgetSyncStateReport {
        sync_state_deleted: SyncState::delete_saved(&book.root, provider)?,
        saved_remote_root_forgotten: sync::forget_cloud_remote_root(&book.root, provider)?,
    })
}

/// Every caller of a sync pass runs this once the pass has committed and the store has been
/// refreshed: a device that imported a pack before a PIN lock reached it syncs back a manifest
/// (or conflict copy) still holding the locked note's snapshot and hash, so those are cleared
/// again here (see [`pack_manifest_privacy`](crate::app::pack_manifest_privacy)). In the same way
/// it can bring in an open question about the note, which is deleted; the next pass then deletes
/// it on the other devices. A failure is logged, not returned: the pass's writes have committed,
/// and the next pass that brings in such a file, or the next open of the book, retries.
pub fn remove_locked_note_text_after_sync_pass(book: &Book, report: &SyncReport) {
    use crate::app::{open_questions, pack_manifest_privacy};
    if pack_manifest_privacy::sync_pass_may_need_pack_scrub(report) {
        if let Err(error) = pack_manifest_privacy::scrub_pack_history_of_pin_locked_notes(book) {
            tracing::warn!(%error, "scrubbing synced pack manifests of PIN-locked notes failed");
        }
    }
    if open_questions::sync_pass_may_need_question_cleanup(report) {
        if let Err(error) = open_questions::delete_open_questions_about_pin_locked_notes(book) {
            tracing::warn!(
                error = %crate::log_redaction::loggable(&error),
                "deleting synced open questions about PIN-locked notes failed"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ObjectType;
    use crate::storage::NoteStore;

    fn book_at(path: std::path::PathBuf) -> Book {
        Book::create(path, "Shared").unwrap()
    }

    #[test]
    fn status_reports_config_and_a_stable_actor() {
        let dir = tempfile::tempdir().unwrap();
        let book = book_at(dir.path().join("b"));
        let status = sync_status(&book).unwrap();
        assert!(status.enabled);
        assert_eq!(status.crdt_backend, crate::crdt::LORO_BACKEND);
        assert!(!status.actor_id.is_empty());
        assert!(status.providers.iter().any(|p| p.implemented));
    }

    #[test]
    fn sync_round_trips_a_note_between_two_books_via_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let remote = dir.path().join("remote");
        std::fs::create_dir_all(&remote).unwrap(); // the folder provider refuses a missing root
        let remote = remote.to_str().unwrap();
        let a = book_at(dir.path().join("a"));
        let b = book_at(dir.path().join("b"));

        let note = a.new_note(ObjectType::Note, "wiring").unwrap();
        let mut n = note.clone();
        n.body = "panel".into();
        a.save_note(&n).unwrap();

        sync_to_local_folder(&a, remote, DeletionOverride::None).unwrap();
        let report = sync_to_local_folder(&b, remote, DeletionOverride::None).unwrap();
        assert!(report.pulled.iter().any(|p| p.ends_with(".md")));
        assert_eq!(b.store.read_note(&note.id).unwrap().body, "panel");
    }

    #[test]
    fn a_sync_folder_overlapping_the_book_is_refused_before_any_write() {
        let dir = tempfile::tempdir().unwrap();
        let book = book_at(dir.path().join("b"));
        let inside = book.root.join("mirror");
        std::fs::create_dir_all(&inside).unwrap();
        for remote in [&book.root, &inside, &dir.path().to_path_buf()] {
            let err = sync_to_local_folder(&book, remote.to_str().unwrap(), DeletionOverride::None)
                .unwrap_err();
            assert!(
                matches!(err, CoreError::SyncFolderOverlapsBook { .. }),
                "{err}"
            );
        }
        assert_eq!(std::fs::read_dir(&inside).unwrap().count(), 0);
    }

    #[test]
    fn forgetting_sync_state_lets_the_next_pass_start_fresh() {
        let dir = tempfile::tempdir().unwrap();
        let remote = dir.path().join("remote");
        std::fs::create_dir_all(&remote).unwrap();
        let book = book_at(dir.path().join("b"));
        sync_to_local_folder(&book, remote.to_str().unwrap(), DeletionOverride::None).unwrap();
        let provider = sync::LOCAL_FOLDER_ID;
        assert!(!SyncState::load(&book.root, provider)
            .unwrap()
            .files
            .is_empty());

        let forgotten = forget_sync_state(&book, provider).unwrap();
        assert!(forgotten.sync_state_deleted);
        assert!(!forgotten.saved_remote_root_forgotten);
        assert!(SyncState::load(&book.root, provider)
            .unwrap()
            .files
            .is_empty());
        assert!(
            !forget_sync_state(&book, provider)
                .unwrap()
                .sync_state_deleted
        );
        for not_an_id in ["", "../config", "Local Folder"] {
            assert!(
                forget_sync_state(&book, not_an_id).is_err(),
                "{not_an_id:?}"
            );
        }
    }

    #[test]
    fn forgetting_sync_state_clears_only_that_providers_saved_remote_root() {
        let dir = tempfile::tempdir().unwrap();
        let book = book_at(dir.path().join("b"));
        sync::save_cloud_remote_root(&book.root, "dropbox", "/Syllepsis/Shared-1/").unwrap();
        sync::save_cloud_remote_root(&book.root, "onedrive", "/Syllepsis/Shared-1/").unwrap();

        let forgotten = forget_sync_state(&book, "dropbox").unwrap();

        assert!(forgotten.saved_remote_root_forgotten);
        assert!(!forgotten.sync_state_deleted);
        assert_eq!(
            sync::saved_cloud_remote_root(&book.root, "dropbox").unwrap(),
            None
        );
        assert!(sync::saved_cloud_remote_root(&book.root, "onedrive")
            .unwrap()
            .is_some());
    }

    #[test]
    fn sync_errors_clearly_when_disabled() {
        let dir = tempfile::tempdir().unwrap();
        let mut book = book_at(dir.path().join("b"));
        book.config.sync.enabled = false;
        let err = sync_to_local_folder(
            &book,
            dir.path().join("r").to_str().unwrap(),
            DeletionOverride::None,
        )
        .unwrap_err();
        assert!(matches!(err, CoreError::Sync(_)));
    }
}
