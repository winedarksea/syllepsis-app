//! Allowlist of files the user picked in a native file dialog.
//!
//! Commands that read a path sent by the webview (text-import file, theme file, pack preview)
//! would otherwise let any injected script read any file on disk, since the app runs without a
//! CSP. The dialog plugin extends the fs plugin's scope with every path the user picks and emits a
//! `PathAllowed` event; this allowlist records exact *files* from those events, and the read
//! commands accept only recorded files. Directory picks are deliberately not recorded: the scope
//! would allow their children, but a folder chosen as a book location is no consent to read
//! every file in it.
//!
//! Entries live for the app session: the pack flow previews and later imports the same picked
//! path, and the frontend keeps using the plugin's `open()` unchanged.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use tauri::scope::fs::Event as FsScopeEvent;
use tauri::{Manager, Runtime};
use tauri_plugin_fs::FsExt;

#[derive(Clone, Default)]
pub struct PickedFileAllowlist {
    /// Canonical paths, so `a/../b` or a symlinked spelling cannot dodge the lookup.
    canonical_picked_files: Arc<Mutex<HashSet<PathBuf>>>,
}

impl PickedFileAllowlist {
    /// Record the file behind a dialog scope event. Directories, paths that do not exist yet (a
    /// save-dialog target) and forbid events are ignored.
    pub fn record_dialog_scope_event(&self, event: &FsScopeEvent) {
        if let FsScopeEvent::PathAllowed(path) = event {
            self.record_picked_path(path);
        }
    }

    pub fn record_picked_path(&self, path: &Path) {
        let Ok(canonical_path) = std::fs::canonicalize(path) else {
            return;
        };
        if !canonical_path.is_file() {
            return;
        }
        self.canonical_picked_files
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(canonical_path);
    }

    /// Return the canonical path when `path` names a file the user picked, else an error that
    /// says why the read was refused.
    pub fn require_picked_file(&self, path: &str) -> Result<PathBuf, String> {
        let refused = || format!("refusing to read {path}: it was not chosen in a file dialog");
        let canonical_path = std::fs::canonicalize(path).map_err(|_| refused())?;
        let picked = self
            .canonical_picked_files
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&canonical_path);
        if picked {
            Ok(canonical_path)
        } else {
            Err(refused())
        }
    }
}

/// Manage the allowlist as app state and feed it from the fs scope the dialog plugin extends.
/// Requires `tauri_plugin_fs` to be registered (its scope state exists only then).
pub fn install_picked_file_allowlist<R: Runtime, M: Manager<R>>(manager: &M) {
    let allowlist = PickedFileAllowlist::default();
    manager.manage(allowlist.clone());
    manager
        .fs_scope()
        .listen(move |event| allowlist.record_dialog_scope_event(event));
}
