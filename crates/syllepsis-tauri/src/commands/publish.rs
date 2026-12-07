//! Commands for publishing & serving (Phase 6, platform-infra.md): export a read-only static site
//! and refresh the private-content git exclusion.

use std::path::Path;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use syllepsis_core::app::image_assets::asset_references_in_body;
use syllepsis_core::app::publish::{self as app, GitignoreReport, PublishReport};
use syllepsis_core::model::{Note, PriorRef};
use syllepsis_core::storage::Book;

use crate::book_lock::with_book;
use crate::commands::plugins::PluginRuntime;
use crate::state::AppState;

/// Render the book's public view (private content excluded) to `index.html` under `out_dir`.
/// Plugin-claimed code blocks are rendered via the loaded WASM plugin host.
#[tauri::command]
pub fn publish_site(
    state: State<AppState>,
    plugins: State<PluginRuntime>,
    out_dir: String,
) -> Result<PublishReport, String> {
    with_book!(state, book, {
        plugins.set_book_root(Some(book.root.clone()));
        let report = app::publish_site(book, Path::new(&out_dir), &|lang, code| {
            plugins.render_code_block(lang, code)
        })
        .map_err(|e| e.to_string())?;
        // The site and a git publish share one withheld set; keep the git half in step.
        app::refresh_private_gitignore_if_git_book(book).map_err(|e| e.to_string())?;
        Ok(report)
    })
}

/// Rewrite the managed `.gitignore` block to exclude private notes and private categories.
#[tauri::command]
pub fn refresh_private_gitignore(state: State<AppState>) -> Result<GitignoreReport, String> {
    with_book!(state, book, {
        app::refresh_private_gitignore(book).map_err(|e| e.to_string())
    })
}

/// Re-sync the git exclusion after an exclude/private flag change, so a commit made from a
/// terminal never picks up a newly withheld note. For callers whose purpose is the privacy change
/// itself, so a failure fails the command; the flag is already saved, and the error says so.
pub(crate) fn refresh_git_exclusion_after_flag_change(book: &Book) -> Result<(), String> {
    refresh_git_exclusion_after(book, "setting saved")
}

/// The managed `.gitignore` refresh, its error prefixed by what had already been saved.
fn refresh_git_exclusion_after(book: &Book, completed_change: &str) -> Result<(), String> {
    app::refresh_private_gitignore_if_git_book(book)
        .map(|_| ())
        .map_err(|e| format!("{completed_change}, but updating the git exclusion failed: {e}"))
}

/// Mirrored by the frontend's `useGitExclusionRefreshFailed`.
pub(crate) const GIT_EXCLUSION_REFRESH_FAILED_EVENT: &str = "git-exclusion-refresh-failed";

/// Payload of [`GIT_EXCLUSION_REFRESH_FAILED_EVENT`].
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct GitExclusionRefreshFailed {
    pub book_root: String,
    pub message: String,
}

/// The refresh for operations (imports, creates, sync passes) whose writes have already
/// committed: failing them would hide a finished change and invite a duplicating retry, so the
/// error is returned as a user-facing message instead. `completed_change` names what was saved.
#[must_use = "a refresh failure must be shown to the user"]
pub(crate) fn refresh_git_exclusion_after_committed_writes(
    book: &Book,
    completed_change: &str,
) -> Option<String> {
    refresh_git_exclusion_after(book, completed_change).err()
}

/// [`refresh_git_exclusion_after_committed_writes`] after a pass that may have written notes behind
/// the in-memory index (sync): the withheld set is read from that index, so it is re-read first.
/// A failed re-read is reported the same way, since the pass's writes have committed either way.
#[must_use = "a refresh failure must be shown to the user"]
pub(crate) fn refresh_index_then_git_exclusion_after_committed_writes(
    book: &Book,
    completed_change: &str,
) -> Option<String> {
    match book.store.refresh() {
        Ok(()) => refresh_git_exclusion_after_committed_writes(book, completed_change),
        Err(error) => Some(format!(
            "{completed_change}, but re-reading the notebook to update the git exclusion \
             failed: {error}"
        )),
    }
}

/// [`refresh_git_exclusion_after_committed_writes`], with a failure sent to the open window as a
/// workspace notice (and logged).
pub(crate) fn refresh_git_exclusion_or_notify(
    app: &AppHandle,
    book: &Book,
    completed_change: &str,
) {
    if let Some(message) = refresh_git_exclusion_after_committed_writes(book, completed_change) {
        notify_git_exclusion_refresh_failed(app, &book.root, message);
    }
}

pub(crate) fn notify_git_exclusion_refresh_failed(
    app: &AppHandle,
    book_root: &Path,
    message: String,
) {
    tracing::warn!(book_root = %book_root.display(), error = %message, "git exclusion refresh failed");
    let payload = GitExclusionRefreshFailed {
        book_root: book_root.display().to_string(),
        message,
    };
    if let Err(error) = app.emit(GIT_EXCLUSION_REFRESH_FAILED_EVENT, payload) {
        tracing::warn!(error = %error, "failed to emit git-exclusion-refresh-failed");
    }
}

/// The note fields that decide what a git publish withholds for it (`publish::withheld` plus the
/// withheld-only asset rule in `app::git_privacy`). Editor saves compare these before and after
/// so an ordinary text edit skips the full-book rescan the exclusion refresh costs, while a
/// Private toggle, a category/section move or a new image reference still refreshes it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct NoteGitWithholdingInputs {
    exclude_from_publish: bool,
    pin_locked: bool,
    categories: Vec<String>,
    prior_target: Option<PriorRef>,
    /// `None` when unknowable (a locked note without recorded refs).
    inline_asset_references: Option<Vec<String>>,
}

impl NoteGitWithholdingInputs {
    pub(crate) fn of(note: &Note) -> Self {
        let inline_asset_references = if note.is_pin_locked() {
            note.metadata.locked_asset_refs.clone()
        } else {
            Some(asset_references_in_body(&note.body))
        };
        Self {
            exclude_from_publish: note.metadata.lifecycle.exclude_from_publish,
            pin_locked: note.is_pin_locked(),
            categories: note.categories.clone(),
            prior_target: note.prior.as_ref().map(|edge| edge.target.clone()),
            inline_asset_references,
        }
    }
}

#[cfg(test)]
#[path = "tests_git_exclusion_refresh.rs"]
mod tests;
