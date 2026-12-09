//! File-watch commands, sync activity log, and operational activity summaries.

use super::*;
use crate::book_lock::with_book_on_worker;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct OperationalGitSummary {
    pub available: bool,
    pub is_repository: bool,
    pub branch: Option<String>,
    pub changed_file_count: usize,
    pub commit_safe_note_change_count: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct OperationalCloudSummary {
    pub provider_count: usize,
    pub connected_provider_count: usize,
    pub connected_provider_names: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct OperationalCrdtSummary {
    pub backend: String,
    pub sync_enabled: bool,
    pub note_count: usize,
    pub sidecar_count: usize,
    pub loro_sidecar_coverage_percent: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct OperationalActivitySummary {
    pub activity: SyncActivitySummary,
    pub git: OperationalGitSummary,
    pub cloud: OperationalCloudSummary,
    pub crdt: OperationalCrdtSummary,
}

/// Read paths below must not write the activity log: `note_sync_activity` runs on every note
/// open, and rewriting the file there is wasted I/O on low-end phones. Pruning happens on append
/// in core, and reads filter expired events in memory.
pub(crate) fn activity_summary_for_book_root(
    book_root: &std::path::Path,
) -> syllepsis_core::error::CoreResult<SyncActivitySummary> {
    let events = list_activity(book_root)?;
    Ok(summarize_activity(&events, Utc::now()))
}

pub(crate) fn note_sync_activity_for_book_root(
    book_root: &std::path::Path,
    note_id: &NoteId,
    now: chrono::DateTime<Utc>,
) -> syllepsis_core::error::CoreResult<Option<NoteSyncActivity>> {
    let events = list_activity(book_root)?;
    Ok(latest_note_activity(&events, note_id, now))
}

#[tauri::command]
pub async fn operational_activity_summary(
    app_handle: AppHandle,
) -> Result<OperationalActivitySummary, String> {
    with_book_on_worker(app_handle, |app, _, book| {
        let activity = activity_summary_for_book_root(&book.root).map_err(|e| e.to_string())?;
        let git = operational_git_summary(book);
        let cloud = operational_cloud_summary(app);
        let crdt = operational_crdt_summary(book).map_err(|e| e.to_string())?;
        Ok(OperationalActivitySummary {
            activity,
            git,
            cloud,
            crdt,
        })
    })
    .await
}

#[tauri::command]
pub async fn note_sync_activity(
    app_handle: AppHandle,
    note_id: String,
) -> Result<Option<NoteSyncActivity>, String> {
    with_book_on_worker(app_handle, move |_, _, book| {
        let note_id = NoteId::parse(&note_id).map_err(|e| e.to_string())?;
        note_sync_activity_for_book_root(&book.root, &note_id, Utc::now())
            .map_err(|e| e.to_string())
    })
    .await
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};
    use std::time::{Duration as StdDuration, SystemTime};
    use syllepsis_core::storage::layout;
    use syllepsis_core::sync::SyncActivityEvent;

    /// Writes a log with one expired and one recent event for `note_id`, then pins its mtime to a
    /// fixed past instant so any rewrite is visible as a changed mtime, not just changed bytes.
    fn write_log_with_expired_events(
        book_root: &std::path::Path,
        note_id: &NoteId,
    ) -> std::path::PathBuf {
        let sync_dir = layout::sync_dir(book_root);
        fs::create_dir_all(&sync_dir).unwrap();
        let path = sync_dir.join("activity.jsonl");
        let note_path = format!("{}.md", note_id.as_str());
        let now = Utc::now();
        let lines = [
            SyncActivityEvent {
                happened_at: now - chrono::Duration::days(200),
                source: "test".into(),
                kind: "external_update".into(),
                path: Some(note_path.clone()),
                detail: "expired".into(),
            },
            SyncActivityEvent {
                happened_at: now - chrono::Duration::minutes(5),
                source: "test".into(),
                kind: "remote_loro_merge".into(),
                path: Some(note_path),
                detail: "recent".into(),
            },
        ];
        let body: String = lines
            .iter()
            .map(|event| format!("{}\n", serde_json::to_string(event).unwrap()))
            .collect();
        fs::write(&path, body).unwrap();
        let pinned = SystemTime::UNIX_EPOCH + StdDuration::from_secs(1_700_000_000);
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(pinned)
            .unwrap();
        path
    }

    #[test]
    fn note_sync_activity_read_leaves_expired_log_byte_identical_and_mtime_unchanged() {
        let temp = tempfile::tempdir().unwrap();
        let note_id = NoteId::generate("note", "Switch target");
        let path = write_log_with_expired_events(temp.path(), &note_id);
        let bytes_before = fs::read(&path).unwrap();
        let mtime_before = fs::metadata(&path).unwrap().modified().unwrap();

        let latest = note_sync_activity_for_book_root(temp.path(), &note_id, Utc::now()).unwrap();

        assert_eq!(
            latest.map(|activity| activity.kind).as_deref(),
            Some("remote_loro_merge")
        );
        assert_eq!(
            fs::read(&path).unwrap(),
            bytes_before,
            "read must not rewrite the log"
        );
        assert_eq!(
            fs::metadata(&path).unwrap().modified().unwrap(),
            mtime_before,
            "read must not touch the log's mtime"
        );
    }

    #[test]
    fn operational_activity_read_leaves_expired_log_byte_identical_and_mtime_unchanged() {
        let temp = tempfile::tempdir().unwrap();
        let note_id = NoteId::generate("note", "Summary target");
        let path = write_log_with_expired_events(temp.path(), &note_id);
        let bytes_before = fs::read(&path).unwrap();
        let mtime_before = fs::metadata(&path).unwrap().modified().unwrap();

        let summary = activity_summary_for_book_root(temp.path()).unwrap();

        assert_eq!(
            summary.external_updates_7d, 0,
            "expired external update is not visible"
        );
        assert_eq!(summary.remote_loro_merges_7d, 1);
        assert_eq!(fs::read(&path).unwrap(), bytes_before);
        assert_eq!(
            fs::metadata(&path).unwrap().modified().unwrap(),
            mtime_before
        );
    }
}
