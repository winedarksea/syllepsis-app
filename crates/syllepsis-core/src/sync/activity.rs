//! Device-local sync activity log for UI observability.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use crate::error::CoreResult;
use crate::id::NoteId;
use crate::storage::layout;

const ACTIVITY_FILE: &str = "activity.jsonl";

/// How long activity events stay visible and on disk. Owned here (not by the app layer) because
/// appends prune against it.
pub const ACTIVITY_RETENTION_DAYS: i64 = 90;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SyncActivityEvent {
    pub happened_at: DateTime<Utc>,
    pub source: String,
    pub kind: String,
    pub path: Option<String>,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SyncActivitySummary {
    pub external_updates_24h: usize,
    pub external_updates_7d: usize,
    pub external_note_updates_24h: usize,
    pub latest_external_update_at: Option<DateTime<Utc>>,
    pub conflict_copies_7d: usize,
    pub latest_conflict_path: Option<String>,
    pub latest_conflict_at: Option<DateTime<Utc>>,
    pub remote_loro_merges_7d: usize,
    pub latest_remote_loro_merge_note: Option<String>,
    pub latest_remote_loro_merge_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct NoteSyncActivity {
    pub kind: String,
    pub happened_at: DateTime<Utc>,
    pub detail: String,
}

impl SyncActivityEvent {
    pub fn new(
        source: impl Into<String>,
        kind: impl Into<String>,
        path: Option<String>,
        detail: impl Into<String>,
    ) -> SyncActivityEvent {
        SyncActivityEvent {
            happened_at: Utc::now(),
            source: source.into(),
            kind: kind.into(),
            path,
            detail: detail.into(),
        }
    }
}

pub fn summarize_activity(events: &[SyncActivityEvent], now: DateTime<Utc>) -> SyncActivitySummary {
    let day_cutoff = now - Duration::hours(24);
    let week_cutoff = now - Duration::days(7);
    let mut external_paths_24h = BTreeSet::new();
    let mut external_paths_7d = BTreeSet::new();
    let mut external_notes_24h = BTreeSet::new();
    let mut latest_external_update_at = None;
    let mut conflict_copies_7d = 0;
    let mut latest_conflict_path = None;
    let mut latest_conflict_at = None;
    let mut remote_loro_merges_7d = 0;
    let mut latest_remote_loro_merge_note = None;
    let mut latest_remote_loro_merge_at = None;

    for event in events {
        if event.kind == "external_update" {
            if let Some(path) = event.path.as_deref() {
                if event.happened_at >= day_cutoff {
                    external_paths_24h.insert(path.to_string());
                    if let Some(note_id) = note_id_from_activity_path(path) {
                        external_notes_24h.insert(note_id.as_str().to_string());
                    }
                }
                if event.happened_at >= week_cutoff {
                    external_paths_7d.insert(path.to_string());
                }
            }
            latest_external_update_at = latest_time(latest_external_update_at, event.happened_at);
        } else if event.kind == "conflict_detected" && event.happened_at >= week_cutoff {
            conflict_copies_7d += 1;
            if latest_conflict_at
                .map(|current| event.happened_at > current)
                .unwrap_or(true)
            {
                latest_conflict_at = Some(event.happened_at);
                latest_conflict_path = event.path.clone();
            }
        } else if event.kind == "remote_loro_merge" && event.happened_at >= week_cutoff {
            remote_loro_merges_7d += 1;
            if latest_remote_loro_merge_at
                .map(|current| event.happened_at > current)
                .unwrap_or(true)
            {
                latest_remote_loro_merge_at = Some(event.happened_at);
                latest_remote_loro_merge_note = event.path.clone();
            }
        }
    }

    SyncActivitySummary {
        external_updates_24h: external_paths_24h.len(),
        external_updates_7d: external_paths_7d.len(),
        external_note_updates_24h: external_notes_24h.len(),
        latest_external_update_at,
        conflict_copies_7d,
        latest_conflict_path,
        latest_conflict_at,
        remote_loro_merges_7d,
        latest_remote_loro_merge_note,
        latest_remote_loro_merge_at,
    }
}

pub fn latest_note_activity(
    events: &[SyncActivityEvent],
    note_id: &NoteId,
    now: DateTime<Utc>,
) -> Option<NoteSyncActivity> {
    let cutoff = now - Duration::days(7);
    events
        .iter()
        .filter(|event| event.happened_at >= cutoff)
        .filter(|event| {
            matches!(
                event.kind.as_str(),
                "external_update" | "remote_loro_merge" | "conflict_detected"
            )
        })
        .filter(|event| {
            event
                .path
                .as_deref()
                .and_then(note_id_from_activity_path)
                .as_ref()
                == Some(note_id)
        })
        .max_by(|a, b| a.happened_at.cmp(&b.happened_at))
        .map(|event| NoteSyncActivity {
            kind: event.kind.clone(),
            happened_at: event.happened_at,
            detail: event.detail.clone(),
        })
}

/// Appends one event. Pruning rides on this call so reads can stay write-free: the rewrite happens
/// only when the oldest line is past retention plus [`PRUNE_SLACK_DAYS`]. Without the slack, a
/// steady stream of events would push the oldest line out of the window on almost every append and
/// rewrite the whole file each time; with it, the file is rewritten about once a day at most.
pub fn append_activity(book_root: &Path, event: &SyncActivityEvent) -> CoreResult<()> {
    let _guard = lock_activity_file();
    std::fs::create_dir_all(layout::sync_dir(book_root))?;
    let now = Utc::now();
    if oldest_line_is_prunable(book_root, now)? {
        rewrite_retaining(book_root, ACTIVITY_RETENTION_DAYS, now)?;
    }
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(activity_path(book_root))?;
    writeln!(file, "{}", serde_json::to_string(event)?)?;
    Ok(())
}

/// Read-only: events within [`ACTIVITY_RETENTION_DAYS`], newest first. Expired lines still on disk
/// (pruning is lazy) are filtered here in memory and never written back.
pub fn list_activity(book_root: &Path) -> CoreResult<Vec<SyncActivityEvent>> {
    let cutoff = Utc::now() - Duration::days(ACTIVITY_RETENTION_DAYS);
    let mut events = read_events_from_disk(book_root)?;
    events.retain(|event| event.happened_at >= cutoff);
    events.sort_by(|a, b| b.happened_at.cmp(&a.happened_at));
    Ok(events)
}

/// Drops events older than `retention_days` from disk now. Normal operation does not need this:
/// [`append_activity`] prunes lazily and reads filter in memory.
pub fn prune_activity(book_root: &Path, retention_days: i64) -> CoreResult<()> {
    let _guard = lock_activity_file();
    rewrite_retaining(book_root, retention_days, Utc::now())
}

/// Days a line may sit past retention before an append rewrites the file.
const PRUNE_SLACK_DAYS: i64 = 1;

/// Serialises appends and rewrites within the process. The watcher thread and the sync pass both
/// append, so an unlocked rewrite could silently drop an event appended in between.
static ACTIVITY_FILE_LOCK: Mutex<()> = Mutex::new(());

fn lock_activity_file() -> MutexGuard<'static, ()> {
    // A panic while holding the lock leaves no partial state (the rewrite is a rename), so a
    // poisoned lock is still safe to reuse.
    ACTIVITY_FILE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Reads only the first line, which is the oldest because the file is kept in time order. An
/// unparseable non-blank first line counts as prunable so a rewrite drops it.
fn oldest_line_is_prunable(book_root: &Path, now: DateTime<Utc>) -> CoreResult<bool> {
    let file = match std::fs::File::open(activity_path(book_root)) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    let mut first_line = String::new();
    BufReader::new(file).read_line(&mut first_line)?;
    let first_line = first_line.trim();
    if first_line.is_empty() {
        return Ok(false);
    }
    let prune_before = now - Duration::days(ACTIVITY_RETENTION_DAYS + PRUNE_SLACK_DAYS);
    Ok(
        match serde_json::from_str::<SyncActivityEvent>(first_line) {
            Ok(event) => event.happened_at < prune_before,
            Err(_) => true,
        },
    )
}

fn read_events_from_disk(book_root: &Path) -> CoreResult<Vec<SyncActivityEvent>> {
    let path = activity_path(book_root);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let mut events = Vec::new();
    for line in std::fs::read_to_string(path)?.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(event) = serde_json::from_str::<SyncActivityEvent>(line) {
            events.push(event);
        }
    }
    Ok(events)
}

/// Rewrites the log in time order via a temp file and rename, so a crash mid-write leaves the
/// previous log intact. Callers must hold [`lock_activity_file`].
fn rewrite_retaining(book_root: &Path, retention_days: i64, now: DateTime<Utc>) -> CoreResult<()> {
    let cutoff = now - Duration::days(retention_days.max(0));
    let mut events = read_events_from_disk(book_root)?;
    events.retain(|event| event.happened_at >= cutoff);
    events.sort_by(|a, b| a.happened_at.cmp(&b.happened_at));
    let body = events
        .into_iter()
        .map(|event| serde_json::to_string(&event))
        .collect::<Result<Vec<_>, _>>()?
        .join("\n");
    let contents = if body.is_empty() {
        body
    } else {
        format!("{body}\n")
    };
    let path = activity_path(book_root);
    let temp_path = path.with_extension("jsonl.tmp");
    std::fs::write(&temp_path, contents)?;
    std::fs::rename(temp_path, path)?;
    Ok(())
}

fn activity_path(book_root: &Path) -> std::path::PathBuf {
    layout::sync_dir(book_root).join(ACTIVITY_FILE)
}

fn latest_time(current: Option<DateTime<Utc>>, candidate: DateTime<Utc>) -> Option<DateTime<Utc>> {
    Some(match current {
        Some(current) if current > candidate => current,
        _ => candidate,
    })
}

fn note_id_from_activity_path(path: &str) -> Option<NoteId> {
    let file_name = path.rsplit('/').next()?;
    let stem = file_name.strip_suffix(".md").unwrap_or(file_name);
    let stem = stem
        .split(".conflict-")
        .next()
        .unwrap_or(stem)
        .split(".sb-")
        .next()
        .unwrap_or(stem);
    NoteId::parse(stem).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ObjectType;

    #[test]
    fn activity_summary_counts_unique_visible_notes_and_latest_times() {
        let now = Utc::now();
        let note_id = NoteId::generate(ObjectType::Note.id_prefix(), "tasks");
        let note_path = format!("{}.md", note_id.as_str());
        let old_path = "note-old-01HX0J0Q2MZP9GE23YB8D7FZ9K.md".to_string();
        let events = vec![
            event_at(
                now - Duration::minutes(5),
                "external_update",
                Some(&note_path),
            ),
            event_at(
                now - Duration::minutes(4),
                "external_update",
                Some(&note_path),
            ),
            event_at(now - Duration::days(2), "external_update", Some(&old_path)),
            event_at(
                now - Duration::minutes(3),
                "conflict_detected",
                Some(&note_path),
            ),
            event_at(
                now - Duration::minutes(2),
                "remote_loro_merge",
                Some(&note_path),
            ),
        ];

        let summary = summarize_activity(&events, now);

        assert_eq!(summary.external_updates_24h, 1);
        assert_eq!(summary.external_updates_7d, 2);
        assert_eq!(summary.external_note_updates_24h, 1);
        assert_eq!(summary.conflict_copies_7d, 1);
        assert_eq!(summary.remote_loro_merges_7d, 1);
        assert_eq!(
            summary.latest_external_update_at,
            Some(now - Duration::minutes(4))
        );
    }

    #[test]
    fn latest_note_activity_prefers_newest_relevant_event() {
        let now = Utc::now();
        let note_id = NoteId::generate(ObjectType::Note.id_prefix(), "merge");
        let note_path = format!("{}.md", note_id.as_str());
        let events = vec![
            event_at(
                now - Duration::minutes(10),
                "external_update",
                Some(&note_path),
            ),
            event_at(
                now - Duration::minutes(1),
                "remote_loro_merge",
                Some(&note_path),
            ),
        ];

        let latest = latest_note_activity(&events, &note_id, now).unwrap();

        assert_eq!(latest.kind, "remote_loro_merge");
        assert_eq!(latest.happened_at, now - Duration::minutes(1));
    }

    fn event_at(happened_at: DateTime<Utc>, kind: &str, path: Option<&str>) -> SyncActivityEvent {
        SyncActivityEvent {
            happened_at,
            source: "test".to_string(),
            kind: kind.to_string(),
            path: path.map(str::to_string),
            detail: "detail".to_string(),
        }
    }

    fn write_activity_lines(book_root: &Path, events: &[SyncActivityEvent]) {
        std::fs::create_dir_all(layout::sync_dir(book_root)).unwrap();
        let body: String = events
            .iter()
            .map(|event| format!("{}\n", serde_json::to_string(event).unwrap()))
            .collect();
        std::fs::write(activity_path(book_root), body).unwrap();
    }

    fn read_happened_at_values(book_root: &Path) -> Vec<DateTime<Utc>> {
        std::fs::read_to_string(activity_path(book_root))
            .unwrap()
            .lines()
            .map(|line| {
                serde_json::from_str::<SyncActivityEvent>(line)
                    .unwrap()
                    .happened_at
            })
            .collect()
    }

    #[test]
    fn append_prunes_expired_events_once_oldest_line_passes_retention_plus_slack() {
        let temp = tempfile::tempdir().unwrap();
        let now = Utc::now();
        let oldest_expired = now - Duration::days(ACTIVITY_RETENTION_DAYS + 5);
        let middle_expired = now - Duration::days(ACTIVITY_RETENTION_DAYS + 1) + Duration::hours(1);
        let kept = now - Duration::days(1);
        // Oldest first, as the file is kept in time order. The first line is past
        // retention + slack, so this append must rewrite the file.
        write_activity_lines(
            temp.path(),
            &[
                event_at(oldest_expired, "external_update", Some("a.md")),
                event_at(middle_expired, "external_update", Some("b.md")),
                event_at(kept, "external_update", Some("c.md")),
            ],
        );

        append_activity(temp.path(), &event_at(now, "external_update", Some("d.md"))).unwrap();

        let remaining = read_happened_at_values(temp.path());
        assert_eq!(
            remaining.len(),
            2,
            "expired events must be dropped: {remaining:?}"
        );
        assert_eq!(remaining[0], kept);
        assert_eq!(remaining[1], now);
    }

    #[test]
    fn append_within_slack_only_appends_and_leaves_existing_bytes_alone() {
        let temp = tempfile::tempdir().unwrap();
        let now = Utc::now();
        // Past retention but inside the slack window: no rewrite yet, so the existing bytes are
        // a prefix of the file after append.
        let just_expired = now - Duration::days(ACTIVITY_RETENTION_DAYS) - Duration::hours(2);
        write_activity_lines(
            temp.path(),
            &[event_at(just_expired, "external_update", Some("a.md"))],
        );
        let before = std::fs::read(activity_path(temp.path())).unwrap();

        append_activity(temp.path(), &event_at(now, "external_update", Some("b.md"))).unwrap();

        let after = std::fs::read(activity_path(temp.path())).unwrap();
        assert!(
            after.starts_with(&before),
            "existing lines must not be rewritten"
        );
        assert_eq!(read_happened_at_values(temp.path()).len(), 2);
    }
}
