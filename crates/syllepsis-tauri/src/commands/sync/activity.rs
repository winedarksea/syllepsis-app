//! File-watch commands, sync activity log, and operational activity summaries.

use super::*;
use crate::book_lock::with_book;

/// Restart the open book's external-change watcher. Opening or creating a book already starts it
/// (`book_watcher`); this stays for an explicit restart.
#[tauri::command]
pub fn start_file_watch(app: AppHandle) -> Result<(), String> {
    crate::book_watcher::start_for_open_book(&app)
}

#[tauri::command]
pub fn stop_file_watch(state: State<AppState>) -> Result<(), String> {
    crate::book_watcher::stop(&state);
    Ok(())
}

#[tauri::command]
pub fn sync_activity(state: State<AppState>) -> Result<Vec<SyncActivityEvent>, String> {
    with_book!(state, book, {
        prune_activity(&book.root, ACTIVITY_RETENTION_DAYS).map_err(|e| e.to_string())?;
        list_activity(&book.root).map_err(|e| e.to_string())
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationalGitSummary {
    pub available: bool,
    pub is_repository: bool,
    pub branch: Option<String>,
    pub changed_file_count: usize,
    pub commit_safe_note_change_count: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationalCloudSummary {
    pub provider_count: usize,
    pub connected_provider_count: usize,
    pub connected_provider_names: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationalCrdtSummary {
    pub backend: String,
    pub sync_enabled: bool,
    pub note_count: usize,
    pub sidecar_count: usize,
    pub loro_sidecar_coverage_percent: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationalActivitySummary {
    pub activity: SyncActivitySummary,
    pub git: OperationalGitSummary,
    pub cloud: OperationalCloudSummary,
    pub crdt: OperationalCrdtSummary,
}

#[tauri::command]
pub fn operational_activity_summary(
    app: AppHandle,
    state: State<AppState>,
) -> Result<OperationalActivitySummary, String> {
    with_book!(state, book, {
        prune_activity(&book.root, ACTIVITY_RETENTION_DAYS).map_err(|e| e.to_string())?;
        let events = list_activity(&book.root).map_err(|e| e.to_string())?;
        let activity = summarize_activity(&events, Utc::now());
        let git = operational_git_summary(book);
        let cloud = operational_cloud_summary(&app);
        let crdt = operational_crdt_summary(book).map_err(|e| e.to_string())?;
        Ok(OperationalActivitySummary {
            activity,
            git,
            cloud,
            crdt,
        })
    })
}

#[tauri::command]
pub fn note_sync_activity(
    state: State<AppState>,
    note_id: String,
) -> Result<Option<NoteSyncActivity>, String> {
    with_book!(state, book, {
        let note_id = NoteId::parse(&note_id).map_err(|e| e.to_string())?;
        prune_activity(&book.root, ACTIVITY_RETENTION_DAYS).map_err(|e| e.to_string())?;
        let events = list_activity(&book.root).map_err(|e| e.to_string())?;
        Ok(latest_note_activity(&events, &note_id, Utc::now()))
    })
}

fn operational_git_summary(book: &Book) -> OperationalGitSummary {
    match git_app::git_status(book) {
        Ok(status) => OperationalGitSummary {
            available: status.available,
            is_repository: status.is_repository,
            branch: status.branch,
            changed_file_count: status.changed_files.len(),
            commit_safe_note_change_count: status
                .changed_files
                .iter()
                .filter(|file| file.stage_by_default)
                .count(),
            error: status.error,
        },
        Err(error) => OperationalGitSummary {
            available: false,
            is_repository: false,
            branch: None,
            changed_file_count: 0,
            commit_safe_note_change_count: 0,
            error: Some(error.to_string()),
        },
    }
}

fn operational_cloud_summary(app: &AppHandle) -> OperationalCloudSummary {
    match load_cloud_sync_connection_markers(app) {
        Ok(connected_provider_ids) => OperationalCloudSummary {
            provider_count: cloud_descriptors().len(),
            connected_provider_count: connected_provider_ids.len(),
            connected_provider_names: cloud_descriptors()
                .into_iter()
                .filter(|descriptor| connected_provider_ids.contains(&descriptor.provider))
                .map(|descriptor| descriptor.display_name)
                .collect(),
            error: None,
        },
        Err(error) => OperationalCloudSummary {
            provider_count: cloud_descriptors().len(),
            connected_provider_count: 0,
            connected_provider_names: Vec::new(),
            error: Some(error),
        },
    }
}

fn operational_crdt_summary(
    book: &Book,
) -> syllepsis_core::error::CoreResult<OperationalCrdtSummary> {
    let note_count = book
        .store
        .read_all_notes()?
        .into_iter()
        .filter(|note| note.metadata.lifecycle.marked_for_deletion_at.is_none())
        .count();
    let sidecar_count = std::fs::read_dir(layout::crdt_dir(&book.root))
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(Result::ok))
        .filter(|entry| {
            entry
                .path()
                .extension()
                .and_then(|extension| extension.to_str())
                == Some(layout::CRDT_EXTENSION)
        })
        .count();
    let loro_sidecar_coverage_percent = if note_count == 0 {
        100
    } else {
        ((sidecar_count.min(note_count) * 100) / note_count) as u8
    };
    Ok(OperationalCrdtSummary {
        backend: book.config.sync.crdt_backend.clone(),
        sync_enabled: book.config.sync.enabled,
        note_count,
        sidecar_count,
        loro_sidecar_coverage_percent,
    })
}
