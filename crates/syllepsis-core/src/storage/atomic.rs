//! Atomic file writes: temp file in the same directory, fsync, rename over the target. This is
//! what stops a crash mid-write from ever leaving a truncated note (or sidecar, or manifest) on
//! disk — the reader either sees the old bytes or the new ones, never a partial write.
//!
//! Temp files are named `{filename}.tmp-{pid}-{seq}`; every reserved-dir/extension scan in the
//! codebase (`collect_note_files`, category/world scans, etc.) already filters on exact
//! extensions, so a `.tmp-...` leftover from a crash is invisible to them without extra code.
//! `sync::is_local_only` also excludes `.tmp-` paths so a crash leftover can never be pushed to a
//! remote.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use crate::error::{CoreError, CoreResult};

static SEQ: AtomicU64 = AtomicU64::new(0);

/// Total `fs::rename` attempts before considering the destructive fallback. Both platforms
/// replace an existing target in one atomic call (Unix natively, Windows via
/// `MOVEFILE_REPLACE_EXISTING`), so a failure here means something transient is holding the file
/// open — typically an antivirus scanner or search indexer on Windows.
const RENAME_ATTEMPT_LIMIT: u32 = 4;

/// Pause between rename attempts. Sharing violations clear in milliseconds, so the whole retry
/// budget stays well under a frame while still riding out a scanner's grab on the file.
const RENAME_RETRY_BACKOFF: Duration = Duration::from_millis(20);

/// Atomically replace `path` with `bytes`: write to a temp file in the same directory, fsync it,
/// then rename over the target. Creates the parent directory if it doesn't exist.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> CoreResult<()> {
    write_atomic_with_rename(path, bytes, &mut |from, to| fs::rename(from, to))
}

/// `write_atomic` with the rename primitive injected, so tests can simulate a rename that fails
/// after the destructive fallback has already removed the target.
fn write_atomic_with_rename(
    path: &Path,
    bytes: &[u8],
    rename: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>,
) -> CoreResult<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;

    let temp = temp_path(path);
    let write_result = (|| -> std::io::Result<()> {
        let mut file = File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()
    })();
    let result = match write_result {
        Err(error) => {
            // The target was never touched, so a partial temp file is pure clutter.
            let _ = fs::remove_file(&temp);
            Err(error.into())
        }
        Ok(()) => match rename_over(&temp, path, rename) {
            Ok(()) => Ok(()),
            Err(RenameOverFailure::TargetIntact(error)) => {
                let _ = fs::remove_file(&temp);
                Err(error.into())
            }
            // The temp file is now the only copy of the content: never delete it.
            Err(RenameOverFailure::TargetRemovedReplacementStranded(error)) => Err(error),
        },
    };

    #[cfg(unix)]
    if result.is_ok() {
        // Best-effort: fsync the parent directory so the rename itself is durable. Not fatal if
        // it fails (e.g. platforms/filesystems that don't support opening a directory).
        if let Ok(dir) = File::open(parent) {
            let _ = dir.sync_all();
        }
    }

    result
}

fn temp_path(path: &Path) -> PathBuf {
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    path.with_file_name(format!("{file_name}.tmp-{}-{seq}", std::process::id()))
}

/// Why [`rename_over`] failed, which decides whether the temp file may be cleaned up.
enum RenameOverFailure {
    /// The target still holds its previous bytes (or never existed); the temp file is disposable.
    TargetIntact(std::io::Error),
    /// The destructive fallback removed the target and then could not move the temp file into
    /// place. The temp file is the sole copy of the content; the error names its path.
    TargetRemovedReplacementStranded(CoreError),
}

/// Rename `temp` over `target`, preferring the atomic single-call replace and only degrading to
/// remove-then-rename as a last resort.
///
/// A plain `fs::rename` already replaces an existing target on both platforms — Unix natively,
/// Windows because std passes `MOVEFILE_REPLACE_EXISTING` — so the destructive fallback is
/// exceptional, not the normal path for an existing file. The realistic cause of failure is a
/// transient Windows sharing violation (antivirus or the search indexer holding the target open
/// for a moment), which a short retry rides out while keeping the replace atomic. Only after the
/// retries are exhausted do we unlink the target, because that opens a window where the note
/// exists nowhere on disk.
fn rename_over(
    temp: &Path,
    target: &Path,
    rename: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>,
) -> Result<(), RenameOverFailure> {
    let mut attempts_remaining = RENAME_ATTEMPT_LIMIT;
    let last_error = loop {
        match rename(temp, target) {
            Ok(()) => return Ok(()),
            Err(error) => {
                attempts_remaining -= 1;
                // Retrying only helps while the replacement still exists; if the temp file is gone
                // the write has already failed and nothing can be salvaged.
                if attempts_remaining == 0 || !temp.exists() {
                    break error;
                }
                thread::sleep(RENAME_RETRY_BACKOFF);
            }
        }
    };

    // Never unlink the target unless the replacement is still on disk to take its place —
    // otherwise a failing write would destroy the user's existing file outright.
    if temp.exists() && target.exists() {
        fs::remove_file(target).map_err(RenameOverFailure::TargetIntact)?;
        return rename(temp, target).map_err(|error| {
            RenameOverFailure::TargetRemovedReplacementStranded(CoreError::Io(std::io::Error::new(
                error.kind(),
                format!(
                    "removed {} to replace it, then could not move the new content into place \
                     ({error}); the new content is preserved at {}",
                    target.display(),
                    temp.display()
                ),
            )))
        });
    }
    Err(RenameOverFailure::TargetIntact(last_error))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("note.md");
        write_atomic(&path, b"hello").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"hello");
    }

    #[test]
    fn overwrites_existing_with_no_tmp_siblings_left() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("note.md");
        write_atomic(&path, b"first").unwrap();
        write_atomic(&path, b"second").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");

        let leftovers: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
            .collect();
        assert!(leftovers.is_empty(), "leftover temp files: {leftovers:?}");
    }

    #[test]
    fn creates_missing_parent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/deeper/note.md");
        write_atomic(&path, b"hello").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"hello");
    }

    #[test]
    fn leftover_temp_is_ignored_by_note_scan() {
        use crate::model::{Note, ObjectType};
        use crate::storage::{FsNoteStore, NoteStore};

        let dir = tempfile::tempdir().unwrap();
        let store = FsNoteStore::open(dir.path()).unwrap();
        let mut note = Note::new(ObjectType::Note, "n", "syllepsis_001");
        note.body = "x".into();
        store.write_note(&note).unwrap();

        // Simulate a crash leftover next to the note.
        let leftover = dir.path().join("leftover.md.tmp-1-1");
        fs::write(&leftover, b"partial").unwrap();
        store.refresh().unwrap();

        assert_eq!(store.read_all_notes().unwrap().len(), 1);
    }

    #[test]
    fn rename_over_leaves_target_intact_when_the_replacement_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("note.md");
        fs::write(&target, b"precious").unwrap();

        let vanished_temp = dir.path().join("note.md.tmp-0-0");
        assert!(
            rename_over(&vanished_temp, &target, &mut |from, to| fs::rename(
                from, to
            ))
            .is_err()
        );
        // The remove-then-rename fallback must never leave the note deleted with no replacement.
        assert_eq!(fs::read(&target).unwrap(), b"precious");
    }

    #[test]
    fn failed_fallback_rename_keeps_the_new_bytes_and_names_the_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("note.md");
        fs::write(&target, b"old bytes").unwrap();

        // Every rename fails while both files exist, so `rename_over` exhausts its retries, takes
        // the destructive fallback (removing the target), and then its final rename fails too.
        let mut always_failing_rename =
            |_: &Path, _: &Path| Err(std::io::Error::other("simulated rename failure"));
        let error = write_atomic_with_rename(&target, b"new bytes", &mut always_failing_rename)
            .expect_err("the write must report failure");

        let stranded_temps: Vec<PathBuf> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.to_string_lossy().contains(".tmp-"))
            .collect();
        assert_eq!(
            stranded_temps.len(),
            1,
            "with the target gone, the temp file is the only copy of the note and must survive"
        );
        assert_eq!(fs::read(&stranded_temps[0]).unwrap(), b"new bytes");
        let message = error.to_string();
        assert!(
            message.contains(&stranded_temps[0].display().to_string()),
            "the error must tell the user where the content is: {message}"
        );
    }

    #[test]
    fn failed_rename_with_target_intact_still_cleans_up_the_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("note.md");
        // No existing target: the fallback never runs, the rename just fails.
        let mut always_failing_rename =
            |_: &Path, _: &Path| Err(std::io::Error::other("simulated rename failure"));
        assert!(write_atomic_with_rename(&target, b"new", &mut always_failing_rename).is_err());
        let leftovers = fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(
            leftovers, 0,
            "a temp file is only kept when it holds the sole copy"
        );
    }

    #[test]
    fn leftover_temp_is_local_only() {
        assert!(crate::sync::is_local_only("notes/note.md.tmp-123-4"));
    }
}
