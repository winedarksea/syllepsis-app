//! Device-local sync trash: where a sync pass puts a file the remote deleted, instead of unlinking it.
//!
//! A remote deletion is the one sync action that destroys local bytes on the strength of someone
//! else's say-so (another device, a cloud client, a mistaken folder change), so it must stay
//! recoverable. The trash lives under `_derived/`, which sync never plans (`is_local_only`), git
//! ignores (the book `.gitignore`), and the note scan skips (`RESERVED_DIRS`), so a trashed note
//! neither resurrects through sync nor shows up as a live note. Entries are purged by
//! [`purge_expired_sync_trash`] after the book's `deletion_delay_days`.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Duration, NaiveDateTime, Utc};

use crate::error::{CoreError, CoreResult};
use crate::storage::layout;

/// Directory under `_derived/` holding trashed files.
pub const SYNC_TRASH_DIR: &str = "sync-trash";

/// Timestamp prefix of a trash entry's file name. Contains no `-`, so the first `-` in a name
/// always ends the timestamp.
const TRASH_TIMESTAMP_FORMAT: &str = "%Y%m%dT%H%M%S%.3fZ";

/// Stands in for `/` when a book-relative path is flattened into one trash file name.
const FLATTENED_PATH_SEPARATOR: &str = "~";

/// `_derived/sync-trash/` for the given book root.
pub fn sync_trash_dir(book_root: &Path) -> PathBuf {
    layout::derived_dir(book_root).join(SYNC_TRASH_DIR)
}

/// Move `absolute_path` (whose book-relative path is `relative_path`) into the sync trash as
/// `<timestamp>-<relative path flattened>`, returning where it went. Never overwrites an earlier
/// trash entry: a same-millisecond collision gets a numeric suffix.
pub fn move_to_sync_trash(
    book_root: &Path,
    absolute_path: &Path,
    relative_path: &str,
    now: DateTime<Utc>,
) -> CoreResult<PathBuf> {
    let trash_dir = sync_trash_dir(book_root);
    std::fs::create_dir_all(&trash_dir)?;
    let base_name = format!(
        "{}-{}",
        now.format(TRASH_TIMESTAMP_FORMAT),
        relative_path.replace('/', FLATTENED_PATH_SEPARATOR)
    );
    let mut destination = trash_dir.join(&base_name);
    let mut collision_suffix = 1u32;
    while destination.exists() {
        destination = trash_dir.join(format!("{base_name}.{collision_suffix}"));
        collision_suffix += 1;
    }
    // Same volume (both under the book root), so this is an atomic rename, never a copy.
    std::fs::rename(absolute_path, &destination).map_err(|e| {
        CoreError::Sync(format!(
            "move {relative_path} to sync trash {}: {e}",
            destination.display()
        ))
    })?;
    Ok(destination)
}

/// Delete every sync-trash entry trashed at least `retention` before `now`, returning their file
/// names. Entries whose name does not start with a trash timestamp are left alone: this only ever
/// removes what [`move_to_sync_trash`] put there.
pub fn purge_expired_sync_trash(
    book_root: &Path,
    retention: Duration,
    now: DateTime<Utc>,
) -> CoreResult<Vec<String>> {
    let trash_dir = sync_trash_dir(book_root);
    let entries = match std::fs::read_dir(&trash_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut purged = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(trashed_at) = trashed_at_from_name(&name) else {
            continue;
        };
        // A retention past chrono's representable range means "never", not a panic.
        let Some(purge_due_at) = trashed_at.checked_add_signed(retention) else {
            continue;
        };
        if now >= purge_due_at && entry.file_type()?.is_file() {
            std::fs::remove_file(entry.path())?;
            purged.push(name);
        }
    }
    Ok(purged)
}

/// One file [`move_to_sync_trash`] put in the sync trash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncTrashEntry {
    pub path: PathBuf,
    /// The book-relative path it was trashed from, rebuilt from the flattened file name. Only
    /// approximate when the original path itself contained the flattening separator.
    pub original_relative_path: String,
}

/// Every regular file in the sync trash whose name carries a trash timestamp, so callers that
/// must not lose track of trashed notes (the orphan-asset sweep) can read them.
pub fn list_sync_trash_entries(book_root: &Path) -> CoreResult<Vec<SyncTrashEntry>> {
    let entries = match std::fs::read_dir(sync_trash_dir(book_root)) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut listed = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if trashed_at_from_name(&name).is_none() || !entry.file_type()?.is_file() {
            continue;
        }
        let Some((_, flattened_path)) = name.split_once('-') else {
            continue;
        };
        listed.push(SyncTrashEntry {
            path: entry.path(),
            original_relative_path: without_collision_suffix(flattened_path)
                .replace(FLATTENED_PATH_SEPARATOR, "/"),
        });
    }
    Ok(listed)
}

/// Drop the `.<n>` that [`move_to_sync_trash`] appends on a same-millisecond collision.
fn without_collision_suffix(flattened_path: &str) -> &str {
    match flattened_path.rsplit_once('.') {
        Some((stem, suffix))
            if !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            stem
        }
        _ => flattened_path,
    }
}

fn trashed_at_from_name(name: &str) -> Option<DateTime<Utc>> {
    let (timestamp, _) = name.split_once('-')?;
    NaiveDateTime::parse_from_str(timestamp, TRASH_TIMESTAMP_FORMAT)
        .ok()
        .map(|naive| naive.and_utc())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trashed_file_keeps_its_bytes_and_is_named_by_time_and_path() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("sub")).unwrap();
        let original = dir.path().join("sub/a.md");
        std::fs::write(&original, b"keep me").unwrap();
        let now = Utc::now();

        let destination = move_to_sync_trash(dir.path(), &original, "sub/a.md", now).unwrap();

        assert!(!original.exists());
        assert_eq!(std::fs::read(&destination).unwrap(), b"keep me");
        let name = destination
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert!(name.ends_with("-sub~a.md"), "{name}");
        assert!(destination.starts_with(sync_trash_dir(dir.path())));
    }

    #[test]
    fn same_millisecond_trash_entries_never_overwrite_each_other() {
        let dir = tempfile::tempdir().unwrap();
        let now = Utc::now();
        std::fs::write(dir.path().join("a.md"), b"first").unwrap();
        let first = move_to_sync_trash(dir.path(), &dir.path().join("a.md"), "a.md", now).unwrap();
        std::fs::write(dir.path().join("a.md"), b"second").unwrap();
        let second = move_to_sync_trash(dir.path(), &dir.path().join("a.md"), "a.md", now).unwrap();
        assert_ne!(first, second);
        assert_eq!(std::fs::read(first).unwrap(), b"first");
        assert_eq!(std::fs::read(second).unwrap(), b"second");
    }

    #[test]
    fn purge_removes_only_entries_past_retention() {
        let dir = tempfile::tempdir().unwrap();
        let now = Utc::now();
        let retention = Duration::days(30);
        std::fs::write(dir.path().join("old.md"), b"old").unwrap();
        std::fs::write(dir.path().join("new.md"), b"new").unwrap();
        let old = move_to_sync_trash(
            dir.path(),
            &dir.path().join("old.md"),
            "old.md",
            now - Duration::days(31),
        )
        .unwrap();
        let new = move_to_sync_trash(
            dir.path(),
            &dir.path().join("new.md"),
            "new.md",
            now - Duration::days(1),
        )
        .unwrap();
        let foreign = sync_trash_dir(dir.path()).join("not-a-trash-entry.md");
        std::fs::write(&foreign, b"untouched").unwrap();

        let purged = purge_expired_sync_trash(dir.path(), retention, now).unwrap();

        assert_eq!(purged.len(), 1);
        assert!(!old.exists());
        assert!(new.exists());
        assert!(foreign.exists());
    }

    #[test]
    fn retention_past_the_representable_range_never_purges_and_never_panics() {
        let dir = tempfile::tempdir().unwrap();
        let now = Utc::now();
        std::fs::write(dir.path().join("old.md"), b"old").unwrap();
        let old = move_to_sync_trash(
            dir.path(),
            &dir.path().join("old.md"),
            "old.md",
            now - Duration::days(400),
        )
        .unwrap();
        // About 274,000 years: `try_days` accepts it, but `trashed_at + retention` overflows chrono.
        let retention = Duration::try_days(100_000_000).unwrap();

        let purged = purge_expired_sync_trash(dir.path(), retention, now).unwrap();

        assert!(purged.is_empty());
        assert!(old.exists());
    }

    #[test]
    fn purge_without_a_trash_dir_is_a_no_op() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            purge_expired_sync_trash(dir.path(), Duration::days(1), Utc::now())
                .unwrap()
                .is_empty()
        );
    }
}
