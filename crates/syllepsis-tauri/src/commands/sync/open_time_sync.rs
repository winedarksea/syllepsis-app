//! The sync pass run when opening a cloud notebook that already has a local copy, and how its
//! outcome feeds the pending mass-deletion refusals that background and manual passes share.

use super::*;
use syllepsis_core::sync::{LocalApplyGate, MassDeletionRefusal};

/// Whether opening ran the sync engine against an existing local copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum OpenTimeSyncOutcome {
    /// The pass committed. A failed git-exclusion refresh after it is a message for the user,
    /// never a failed open: failing would block opening the notebook until `.gitignore` is fixed.
    Synced {
        git_exclusion_refresh_failure: Option<String>,
    },
    SkippedBecauseSyncDisabled,
    /// The pass planned a mass deletion and applied nothing, so the notebook still opens; the
    /// user answers the refusal from the workspace's dialog.
    MassDeletionRefused(Box<MassDeletionRefusal>),
}

/// Runs the human-readable engine for an already-downloaded notebook, unless the user turned
/// sync off for it. `connect_remote` is only called when syncing, so a disabled notebook makes
/// no network calls at all.
///
/// `local_apply_gate` serialises the pass's local writes with other writers of the same folder:
/// the folder being opened may already be the open book, whose editor saves run under the book
/// mutex.
pub(super) fn sync_existing_local_book_on_open(
    book: &Book,
    local_apply_gate: Arc<dyn LocalApplyGate>,
    connect_remote: impl FnOnce() -> Result<Box<dyn SyncProvider>, String>,
) -> Result<OpenTimeSyncOutcome, String> {
    if !book.config.sync.enabled {
        return Ok(OpenTimeSyncOutcome::SkippedBecauseSyncDisabled);
    }
    let remote = connect_remote()?;
    let actor = syllepsis_core::sync::actor_id_for(&book.root).map_err(|e| e.to_string())?;
    let author = if book.config.sync.author.trim().is_empty() {
        actor.as_str().to_string()
    } else {
        book.config.sync.author.clone()
    };
    let pass_result = SyncEngine::new_human_readable_remote(
        book.root.clone(),
        remote,
        actor,
        &book.config.sync,
        book.metadata.book_id.clone(),
        author,
    )
    .with_local_apply_gate(Arc::clone(&local_apply_gate))
    .sync()
    .map_err(SyncPassFailure::from);
    let report = match pass_result {
        Ok(report) => report,
        Err(SyncPassFailure::MassDeletionRefused(refusal)) => {
            return Ok(OpenTimeSyncOutcome::MassDeletionRefused(refusal))
        }
        Err(SyncPassFailure::Message(message)) => return Err(message),
    };
    // The withheld set is read from the in-memory index, which predates the pass, so it is re-read
    // first. `book` is a separate instance, but its folder may be the open book's: run through the
    // gate (the book mutex in the app) so the `.gitignore`/git-index rewrite cannot interleave
    // with an editor save changing that book's withheld set.
    let mut git_exclusion_refresh_failure = None;
    local_apply_gate
        .run(&mut || {
            git_exclusion_refresh_failure =
                crate::commands::publish::refresh_index_then_git_exclusion_after_committed_writes(
                    book,
                    OPEN_TIME_SYNC_COMPLETED_CHANGE,
                );
            syllepsis_core::app::sync::remove_locked_note_text_after_sync_pass(book, &report);
            Ok(())
        })
        .map_err(|e| e.to_string())?;
    Ok(OpenTimeSyncOutcome::Synced {
        git_exclusion_refresh_failure,
    })
}

const OPEN_TIME_SYNC_COMPLETED_CHANGE: &str = "notebook synced";

/// Keeps the pending-refusal record in step with an open-time pass for `provider` and `book_id`,
/// exactly as a manual or background pass would. Returns the `cloud-sync-finished` payload to emit
/// once the notebook is open when the pass was refused. The workspace is not mounted yet, so the
/// event usually has no listener; the dialog also reads the recorded refusal when it mounts.
pub(super) fn record_open_time_sync_outcome_for_pending_refusals(
    state: &AppState,
    provider: &str,
    book_id: &str,
    outcome: &OpenTimeSyncOutcome,
) -> Option<CloudSyncFinished> {
    match outcome {
        OpenTimeSyncOutcome::Synced { .. } => {
            note_pass_outcome_for_pending_refusals::<()>(state, provider, book_id, &Ok(()));
            None
        }
        OpenTimeSyncOutcome::SkippedBecauseSyncDisabled => None,
        OpenTimeSyncOutcome::MassDeletionRefused(refusal) => {
            let refused: Result<SyncReport, SyncPassFailure> =
                Err(SyncPassFailure::MassDeletionRefused(refusal.clone()));
            note_pass_outcome_for_pending_refusals(state, provider, book_id, &refused);
            Some(CloudSyncFinished::from_pass_result(
                provider,
                Some(book_id.to_string()),
                refused,
            ))
        }
    }
}
