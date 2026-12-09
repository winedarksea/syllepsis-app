//! `_sync/cloud-provider.json`: the cloud provider this notebook syncs with, and the remote folder
//! each provider's copy lives in.
//!
//! The remote folder is named from the notebook's name when first created, so it must be
//! remembered: recomputing it after a rename would start a fresh, empty copy beside the real one.
//! The file is device-local (under `_sync/`) and never synced.
//!
//! One with bad *content* (truncated, not JSON) reads as absent with a warning: this is a
//! convenience marker, and a damaged file must never block every cloud command. One that cannot be
//! *read* is an error instead: its content may be intact, and rebuilding it from "absent" would
//! overwrite it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::error::CoreResult;
use crate::storage::{layout, write_atomic};

/// File name under `_sync/`.
pub const CLOUD_PROVIDER_MARKER_FILE: &str = "cloud-provider.json";

/// Contents of `_sync/cloud-provider.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudProviderMarker {
    /// The provider background sync uses; `None` once the user disconnects it.
    pub provider: Option<String>,
    /// provider id → the remote root (`/Syllepsis/{folder}/`) this notebook's copy lives in.
    /// Kept when the active provider changes or is disconnected, so reconnecting finds the copy.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub remote_roots: BTreeMap<String, String>,
}

pub fn cloud_provider_marker_path(book_root: &Path) -> PathBuf {
    layout::sync_dir(book_root).join(CLOUD_PROVIDER_MARKER_FILE)
}

/// `Ok(None)` for a missing file and for one whose content does not parse (logged).
pub fn load_cloud_provider_marker(book_root: &Path) -> CoreResult<Option<CloudProviderMarker>> {
    let path = cloud_provider_marker_path(book_root);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    match serde_json::from_str(&text) {
        Ok(marker) => Ok(Some(marker)),
        Err(error) => {
            tracing::warn!(
                file = %crate::log_redaction::loggable_file_name(&path),
                %error,
                "unparseable cloud provider marker; treating it as absent"
            );
            Ok(None)
        }
    }
}

/// Unlocked whole-file write: only [`update_cloud_provider_marker`] calls it, under its lock.
fn save_cloud_provider_marker(book_root: &Path, marker: &CloudProviderMarker) -> CoreResult<()> {
    let bytes = serde_json::to_vec_pretty(marker)?;
    write_atomic(&cloud_provider_marker_path(book_root), &bytes)?;
    Ok(())
}

/// Serializes every marker read-modify-write in this process. All writers (activate, disconnect,
/// the post-pass root save, provider inference) run in the app process, so a process-wide lock is
/// enough to stop two updates from each writing back a marker missing the other's change. One lock
/// for every book: updates are rare and tiny.
static CLOUD_PROVIDER_MARKER_UPDATE_LOCK: Mutex<()> = Mutex::new(());

/// Read-modify-write, so changing one field keeps the others; serialized with every other update
/// in the process. An absent or unparseable file starts from the default; an unreadable one aborts
/// before anything is written. Skips the write when `change` leaves the marker as it was.
pub fn update_cloud_provider_marker(
    book_root: &Path,
    change: impl FnOnce(&mut CloudProviderMarker),
) -> CoreResult<()> {
    // A panic in another update's `change` leaves no partial write behind (the write is atomic and
    // happens after `change`), so a poisoned lock is safe to take over.
    let _update_guard = CLOUD_PROVIDER_MARKER_UPDATE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let before = load_cloud_provider_marker(book_root)?.unwrap_or_default();
    let mut marker = before.clone();
    change(&mut marker);
    if marker == before {
        return Ok(());
    }
    save_cloud_provider_marker(book_root, &marker)
}

/// The remote root saved for `provider`, if any.
pub fn saved_cloud_remote_root(book_root: &Path, provider: &str) -> CoreResult<Option<String>> {
    Ok(load_cloud_provider_marker(book_root)?
        .and_then(|mut marker| marker.remote_roots.remove(provider)))
}

pub fn save_cloud_remote_root(
    book_root: &Path,
    provider: &str,
    remote_root: &str,
) -> CoreResult<()> {
    update_cloud_provider_marker(book_root, |marker| {
        marker
            .remote_roots
            .insert(provider.to_string(), remote_root.to_string());
    })
}

/// Forget `provider`'s saved remote root; returns whether one was saved.
pub fn forget_cloud_remote_root(book_root: &Path, provider: &str) -> CoreResult<bool> {
    let mut forgotten = false;
    update_cloud_provider_marker(book_root, |marker| {
        forgotten = marker.remote_roots.remove(provider).is_some();
    })?;
    Ok(forgotten)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_a_remote_root_keeps_the_active_provider_and_other_roots() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        save_cloud_provider_marker(
            root,
            &CloudProviderMarker {
                provider: Some("dropbox".into()),
                remote_roots: BTreeMap::from([("onedrive".into(), "/Syllepsis/a-1/".into())]),
            },
        )
        .unwrap();

        save_cloud_remote_root(root, "dropbox", "/Syllepsis/b-2/").unwrap();

        let marker = load_cloud_provider_marker(root).unwrap().unwrap();
        assert_eq!(marker.provider.as_deref(), Some("dropbox"));
        assert_eq!(marker.remote_roots.len(), 2);
        assert_eq!(
            saved_cloud_remote_root(root, "dropbox").unwrap().as_deref(),
            Some("/Syllepsis/b-2/")
        );
        assert!(forget_cloud_remote_root(root, "dropbox").unwrap());
        assert!(!forget_cloud_remote_root(root, "dropbox").unwrap());
        assert_eq!(saved_cloud_remote_root(root, "dropbox").unwrap(), None);
        assert_eq!(
            saved_cloud_remote_root(root, "onedrive")
                .unwrap()
                .as_deref(),
            Some("/Syllepsis/a-1/")
        );
    }

    #[test]
    fn a_marker_written_before_remote_roots_existed_still_loads() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(layout::sync_dir(dir.path())).unwrap();
        std::fs::write(
            cloud_provider_marker_path(dir.path()),
            br#"{"provider":"google_drive"}"#,
        )
        .unwrap();
        let marker = load_cloud_provider_marker(dir.path()).unwrap().unwrap();
        assert_eq!(marker.provider.as_deref(), Some("google_drive"));
        assert!(marker.remote_roots.is_empty());
    }

    #[test]
    fn concurrent_updates_keep_every_change() {
        const WRITER_THREADS: usize = 8;
        const UPDATES_PER_THREAD: usize = 10;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::thread::scope(|scope| {
            for thread in 0..WRITER_THREADS {
                scope.spawn(move || {
                    for update in 0..UPDATES_PER_THREAD {
                        let provider = format!("provider_{thread}_{update}");
                        save_cloud_remote_root(root, &provider, "/Syllepsis/x-1/").unwrap();
                    }
                });
            }
        });
        let marker = load_cloud_provider_marker(root).unwrap().unwrap();
        assert_eq!(
            marker.remote_roots.len(),
            WRITER_THREADS * UPDATES_PER_THREAD
        );
    }

    #[test]
    fn forgetting_without_a_marker_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!forget_cloud_remote_root(dir.path(), "dropbox").unwrap());
        assert!(!cloud_provider_marker_path(dir.path()).exists());
    }
}
