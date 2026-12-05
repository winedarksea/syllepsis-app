//! Cycle-safe recursive file listing shared by the sync engine, the folder provider and the asset
//! registry.
//!
//! Symlinked directories are still followed (a book or remote folder may legitimately link a
//! subtree in, and dropping it would make sync see those files as deleted and propagate the
//! deletion), but each directory is entered at most once by canonical path, so a link back to an
//! ancestor (`loop -> ..`) cannot recurse forever and overflow the stack.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::error::{CoreError, CoreResult};

/// One listed file: its absolute path and its root-relative POSIX path.
pub(crate) struct WalkedFile {
    pub absolute_path: PathBuf,
    pub relative_posix_path: String,
}

/// Every file under `root`, skipping any directory whose root-relative POSIX path makes
/// `skip_directory` return true.
///
/// A missing or non-directory `root` is an error, not an empty listing: callers diff this listing
/// against last-sync state, and an empty listing reads as "every file was deleted".
pub(crate) fn walk_files_without_cycles(
    root: &Path,
    skip_directory: impl Fn(&str) -> bool,
) -> CoreResult<Vec<WalkedFile>> {
    if !root.is_dir() {
        return Err(CoreError::Sync(format!(
            "sync folder {} is missing or not a directory (unmounted drive or signed-out cloud \
             client?); refusing to treat it as empty",
            root.display()
        )));
    }
    let mut visited_canonical_directories = HashSet::new();
    let mut out = Vec::new();
    walk_directory(
        root,
        root,
        &skip_directory,
        &mut visited_canonical_directories,
        &mut out,
    )?;
    Ok(out)
}

fn walk_directory(
    directory: &Path,
    root: &Path,
    skip_directory: &impl Fn(&str) -> bool,
    visited_canonical_directories: &mut HashSet<PathBuf>,
    out: &mut Vec<WalkedFile>,
) -> CoreResult<()> {
    if !visited_canonical_directories.insert(directory.canonicalize()?) {
        return Ok(());
    }
    for entry in std::fs::read_dir(directory)? {
        let path = entry?.path();
        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        let relative_posix_path = to_posix(relative);
        // `is_dir` follows symlinks on purpose (see module docs); the visited set stops cycles.
        if path.is_dir() {
            if !skip_directory(&relative_posix_path) {
                walk_directory(
                    &path,
                    root,
                    skip_directory,
                    visited_canonical_directories,
                    out,
                )?;
            }
        } else if path.exists() {
            // `exists` is false for a dangling symlink: nothing readable to list.
            out.push(WalkedFile {
                absolute_path: path,
                relative_posix_path,
            });
        }
    }
    Ok(())
}

/// Render a relative path with forward slashes regardless of host separator.
pub(crate) fn to_posix(relative: &Path) -> String {
    relative
        .components()
        .filter_map(|c| c.as_os_str().to_str())
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(root: &Path) -> Vec<String> {
        let mut paths: Vec<String> = walk_files_without_cycles(root, |_| false)
            .unwrap()
            .into_iter()
            .map(|f| f.relative_posix_path)
            .collect();
        paths.sort();
        paths
    }

    #[test]
    fn missing_root_is_an_error_not_an_empty_listing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(walk_files_without_cycles(&dir.path().join("absent"), |_| false).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn symlink_cycle_terminates_and_lists_each_file_once() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("sub/a.md"), b"a").unwrap();
        std::os::unix::fs::symlink(dir.path(), dir.path().join("sub/loop")).unwrap();
        assert_eq!(listed(dir.path()), vec!["sub/a.md".to_string()]);
    }

    #[cfg(unix)]
    #[test]
    fn non_cyclic_symlinked_directory_is_still_followed() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("linked.md"), b"x").unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("linked")).unwrap();
        assert_eq!(listed(dir.path()), vec!["linked/linked.md".to_string()]);
    }
}
