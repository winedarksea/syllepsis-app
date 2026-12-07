//! Commands for publishing & serving (Phase 6, platform-infra.md): export a read-only static site
//! and refresh the private-content git exclusion.

use std::path::Path;

use tauri::State;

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
/// terminal never picks up a newly withheld note. The flag is already saved when this runs, so the
/// error says so rather than implying the toggle failed.
pub(crate) fn refresh_git_exclusion_after_flag_change(book: &Book) -> Result<(), String> {
    app::refresh_private_gitignore_if_git_book(book)
        .map(|_| ())
        .map_err(|e| format!("setting saved, but updating the git exclusion failed: {e}"))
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
