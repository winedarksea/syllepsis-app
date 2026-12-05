//! File-watch observability, sync activity log, and operational activity summaries.

use super::*;
use crate::book_lock::{lock_book, with_book};

#[tauri::command]
pub fn start_file_watch(state: State<AppState>) -> Result<(), String> {
    let (root, models_root) = {
        let guard = lock_book(&state.book);
        let book = guard
            .as_ref()
            .ok_or_else(|| "no book is open".to_string())?;
        (
            book.root.clone(),
            book.models_root()
                .ok_or_else(|| "local model directory unavailable".to_string())?
                .to_path_buf(),
        )
    };
    let watch_root = root.clone();
    let local_ai = state.local_ai.clone();
    let recent_watch_activity = Arc::new(Mutex::new(HashMap::<String, Instant>::new()));
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let event = match event {
            Ok(event) => event,
            Err(error) => {
                let _ = syllepsis_core::sync::append_activity(
                    &watch_root,
                    &SyncActivityEvent::new(
                        "file_watch",
                        "error",
                        None,
                        format!("watch error: {error}"),
                    ),
                );
                return;
            }
        };
        for path in event.paths {
            let Some(rel) = watch_activity_path(&watch_root, &path) else {
                continue;
            };
            if should_debounce_watch_activity(&recent_watch_activity, &rel, Instant::now()) {
                continue;
            }
            let kind = watch_activity_kind(&rel);
            if let Some(file_name) = path.file_stem().and_then(|name| name.to_str()) {
                if let Ok(note_id) = NoteId::parse(file_name) {
                    local_ai.enqueue_note_path(
                        watch_root.clone(),
                        models_root.clone(),
                        note_id.to_string(),
                        false,
                    );
                }
            }
            let detail = if kind == "conflict_detected" {
                "conflict copy detected"
            } else {
                "external save detected"
            };
            let _ = syllepsis_core::sync::append_activity(
                &watch_root,
                &SyncActivityEvent::new("file_watch", kind, Some(rel), detail),
            );
        }
        let _ = prune_activity(&watch_root, ACTIVITY_RETENTION_DAYS);
    })
    .map_err(|e| format!("start file watcher: {e}"))?;
    watcher
        .watch(&root, RecursiveMode::Recursive)
        .map_err(|e| format!("watch book folder: {e}"))?;
    *state.file_watcher.lock().unwrap() = Some(watcher);
    Ok(())
}

#[tauri::command]
pub fn stop_file_watch(state: State<AppState>) -> Result<(), String> {
    *state.file_watcher.lock().unwrap() = None;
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

fn watch_activity_path(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let rel = rel.to_str()?.replace('\\', "/");
    if should_ignore_watch_rel_path(&rel) {
        None
    } else {
        Some(rel)
    }
}

pub(super) fn should_ignore_watch_rel_path(rel: &str) -> bool {
    let mut components = rel.split('/');
    let first = components.next().unwrap_or("");
    if first == "_sync" || first == "_derived" || first == "_crdt" {
        return true;
    }
    rel.split('/').any(is_ignored_watch_file_name)
}

fn is_ignored_watch_file_name(name: &str) -> bool {
    name.is_empty()
        || name.starts_with('.')
        || name.ends_with('~')
        || name.ends_with(".tmp")
        || name.ends_with(".temp")
        || name.ends_with(".swp")
        || name.ends_with(".swx")
        || name.contains(".sb-")
}

pub(super) fn should_debounce_watch_activity(
    recent: &Arc<Mutex<HashMap<String, Instant>>>,
    rel: &str,
    now: Instant,
) -> bool {
    let mut recent = recent.lock().unwrap();
    let should_skip = recent
        .get(rel)
        .map(|previous| now.duration_since(*previous) < WATCH_ACTIVITY_DEBOUNCE)
        .unwrap_or(false);
    recent.insert(rel.to_string(), now);
    if recent.len() > 256 {
        recent.retain(|_, previous| now.duration_since(*previous) < WATCH_ACTIVITY_DEBOUNCE);
    }
    should_skip
}

pub(super) fn watch_activity_kind(rel: &str) -> &'static str {
    if rel.contains(".conflict-") || rel.contains("Conflicted copy") {
        "conflict_detected"
    } else {
        "external_update"
    }
}
