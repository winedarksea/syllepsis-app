//! Cycle-safe recursive file listing shared by the sync engine, the folder provider and the asset
//! registry.
//!
//! Two symlink policies:
//! - [`walk_book_files_contained`] (the book side): a symlink, file or directory, whose canonical
//!   target leaves the book root is never followed. It is reported instead, so sync never reads a
//!   file from outside the book (and never pushes it) and never writes through such a link.
//! - [`walk_files_without_cycles`] (a remote folder): symlinked directories are followed wherever
//!   they point, since a remote folder may link a subtree in, and dropping it would make sync see
//!   those files as deleted remotely and propagate the deletion.
//!
//! Either way each directory is entered at most once by canonical path, so a link back to an
//! ancestor (`loop -> ..`) cannot recurse forever and overflow the stack.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{CoreError, CoreResult};

/// One listed file: its absolute path and its root-relative POSIX path.
pub(crate) struct WalkedFile {
    pub absolute_path: PathBuf,
    pub relative_posix_path: String,
}

/// Why sync left a book path out of the pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum SkippedSyncPathReason {
    /// A symlink whose canonical target is outside the book root: never followed, never synced.
    SymlinkLeavesBookRoot,
}

/// A book path sync left out of the pass, and why. Paths under it are neither pushed, pulled nor
/// deleted on either side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkippedSyncPath {
    pub path: String,
    pub reason: SkippedSyncPathReason,
}

/// The book-side listing: the files, plus the symlinks that were not followed.
pub(crate) struct ContainedBookListing {
    pub files: Vec<WalkedFile>,
    pub skipped_paths: Vec<SkippedSyncPath>,
}

/// Every file under the book root (see the module docs for the symlink rule), skipping any
/// directory whose root-relative POSIX path makes `skip_directory` return true. A link that
/// `skip_directory` rejects is excluded anyway, so it is not reported.
///
/// A missing root is an error, as for [`walk_files_without_cycles`].
pub(crate) fn walk_book_files_contained(
    book_root: &Path,
    skip_directory: impl Fn(&str) -> bool,
) -> CoreResult<ContainedBookListing> {
    refuse_missing_root(book_root)?;
    let canonical_book_root = book_root.canonicalize()?;
    let mut walk = Walk {
        root: book_root,
        skip_directory: &skip_directory,
        contain_within_canonical_root: Some(&canonical_book_root),
        visited_canonical_directories: HashSet::new(),
        files: Vec::new(),
        skipped_paths: Vec::new(),
    };
    walk.directory(book_root)?;
    Ok(ContainedBookListing {
        files: walk.files,
        skipped_paths: walk.skipped_paths,
    })
}

/// Every file under `root`, following symlinked directories wherever they point, skipping any
/// directory whose root-relative POSIX path makes `skip_directory` return true.
///
/// A missing or non-directory `root` is an error, not an empty listing: callers diff this listing
/// against last-sync state, and an empty listing reads as "every file was deleted".
pub(crate) fn walk_files_without_cycles(
    root: &Path,
    skip_directory: impl Fn(&str) -> bool,
) -> CoreResult<Vec<WalkedFile>> {
    refuse_missing_root(root)?;
    let mut walk = Walk {
        root,
        skip_directory: &skip_directory,
        contain_within_canonical_root: None,
        visited_canonical_directories: HashSet::new(),
        files: Vec::new(),
        skipped_paths: Vec::new(),
    };
    walk.directory(root)?;
    Ok(walk.files)
}

fn refuse_missing_root(root: &Path) -> CoreResult<()> {
    if root.is_dir() {
        return Ok(());
    }
    Err(CoreError::Sync(format!(
        "sync folder {} is missing or not a directory (unmounted drive or signed-out cloud \
         client?); refusing to treat it as empty",
        root.display()
    )))
}

struct Walk<'a, F: Fn(&str) -> bool> {
    root: &'a Path,
    skip_directory: &'a F,
    /// `Some` for the book side: links resolving outside this canonical root are skipped.
    contain_within_canonical_root: Option<&'a Path>,
    visited_canonical_directories: HashSet<PathBuf>,
    files: Vec<WalkedFile>,
    skipped_paths: Vec<SkippedSyncPath>,
}

impl<F: Fn(&str) -> bool> Walk<'_, F> {
    fn directory(&mut self, directory: &Path) -> CoreResult<()> {
        if !self
            .visited_canonical_directories
            .insert(directory.canonicalize()?)
        {
            return Ok(());
        }
        for entry in std::fs::read_dir(directory)? {
            let entry = entry?;
            let path = entry.path();
            let Ok(relative) = path.strip_prefix(self.root) else {
                continue;
            };
            let relative_posix_path = to_posix(relative);
            if entry.file_type()?.is_symlink() && self.symlink_leaves_root(&path) {
                if !(self.skip_directory)(&relative_posix_path) {
                    self.skipped_paths.push(SkippedSyncPath {
                        path: relative_posix_path,
                        reason: SkippedSyncPathReason::SymlinkLeavesBookRoot,
                    });
                }
                continue;
            }
            // `is_dir` follows (in-root, on the book side) symlinks; the visited set stops cycles.
            if path.is_dir() {
                if !(self.skip_directory)(&relative_posix_path) {
                    self.directory(&path)?;
                }
            } else if path.exists() {
                // `exists` is false for a dangling symlink: nothing readable to list.
                self.files.push(WalkedFile {
                    absolute_path: path,
                    relative_posix_path,
                });
            }
        }
        Ok(())
    }

    /// True if containment is on and the link's canonical target is outside the root. A dangling
    /// link has no target to read or write through; the caller's `exists` check drops it.
    fn symlink_leaves_root(&self, link: &Path) -> bool {
        let Some(canonical_root) = self.contain_within_canonical_root else {
            return false;
        };
        link.canonicalize()
            .is_ok_and(|target| !target.starts_with(canonical_root))
    }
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
    fn contained_listing(root: &Path) -> (Vec<String>, Vec<SkippedSyncPath>) {
        let listing = walk_book_files_contained(root, |rel| rel == "excluded").unwrap();
        let mut paths: Vec<String> = listing
            .files
            .into_iter()
            .map(|f| f.relative_posix_path)
            .collect();
        paths.sort();
        (paths, listing.skipped_paths)
    }

    #[cfg(unix)]
    #[test]
    fn book_walk_skips_and_reports_links_leaving_the_root() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret.md"), b"x").unwrap();
        std::fs::write(dir.path().join("kept.md"), b"k").unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("linked_dir")).unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("secret.md"),
            dir.path().join("linked_file.md"),
        )
        .unwrap();
        // Excluded by the caller's predicate anyway: not reported.
        std::os::unix::fs::symlink(outside.path(), dir.path().join("excluded")).unwrap();

        let (files, mut skipped) = contained_listing(dir.path());
        assert_eq!(files, vec!["kept.md".to_string()]);
        skipped.sort_by(|a, b| a.path.cmp(&b.path));
        let skipped_paths: Vec<&str> = skipped.iter().map(|s| s.path.as_str()).collect();
        assert_eq!(skipped_paths, vec!["linked_dir", "linked_file.md"]);
        assert!(skipped
            .iter()
            .all(|s| s.reason == SkippedSyncPathReason::SymlinkLeavesBookRoot));
    }

    #[cfg(unix)]
    #[test]
    fn book_walk_follows_in_root_links_with_the_cycle_guard() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("sub/a.md"), b"a").unwrap();
        std::os::unix::fs::symlink(dir.path(), dir.path().join("sub/loop")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("sub/a.md"), dir.path().join("alias.md"))
            .unwrap();
        let (files, skipped) = contained_listing(dir.path());
        assert_eq!(files, vec!["alias.md".to_string(), "sub/a.md".to_string()]);
        assert!(skipped.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn remote_walk_still_follows_a_non_cyclic_symlinked_directory() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("linked.md"), b"x").unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("linked")).unwrap();
        assert_eq!(listed(dir.path()), vec!["linked/linked.md".to_string()]);
    }
}
