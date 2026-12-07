//! Cycle-safe recursive file listing shared by the sync engine, the folder provider and the asset
//! registry.
//!
//! Two symlink policies:
//! - [`walk_book_files_contained`] (the book side): a symlink, file or directory, whose canonical
//!   target leaves the book root is never followed. It is reported instead, so sync never reads a
//!   file from outside the book (and never pushes it) and never writes through such a link.
//! - [`walk_remote_folder_avoiding_book`] (a remote folder): symlinks are followed wherever they
//!   point, since a remote folder may link a subtree in, and dropping it would make sync see those
//!   files as deleted remotely and propagate the deletion. The one exception is a link whose
//!   target is the book, inside it, or contains it: following it would pull the book into itself
//!   and later write or delete through the link into the book's own files. It is reported.
//!
//! On both sides a link whose target cannot be resolved (dangling, e.g. onto an unplugged drive)
//! is reported, never silently dropped: dropping it would make every file synced under it look
//! deleted, and sync would propagate that deletion to the other side.
//!
//! Each directory is entered at most once by canonical path, so a link back to an ancestor
//! (`loop -> ..`) cannot recurse forever and overflow the stack.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{CoreError, CoreResult};

/// One listed file: its absolute path and its root-relative POSIX path.
pub(crate) struct WalkedFile {
    pub absolute_path: PathBuf,
    pub relative_posix_path: String,
}

/// Why sync left a path out of the pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum SkippedSyncPathReason {
    /// A book symlink whose canonical target is outside the book root: never followed, never
    /// synced.
    SymlinkLeavesBookRoot,
    /// A symlink (either side) whose target cannot be resolved right now (dangling, unmounted,
    /// unreadable). Its previously synced files are neither deleted nor re-pulled until it
    /// resolves again.
    SymlinkTargetUnavailable,
    /// A remote-folder symlink whose target is the book, lies inside it, or contains it.
    RemoteSymlinkOverlapsBook,
}

/// A path (book- or remote-relative; both sides share one namespace) sync left out of the pass,
/// and why. Paths under it are neither pushed, pulled nor deleted on either side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SkippedSyncPath {
    pub path: String,
    pub reason: SkippedSyncPathReason,
}

/// A listing: the files, plus the symlinks that were not followed.
pub(crate) struct SyncWalkListing {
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
) -> CoreResult<SyncWalkListing> {
    let canonical_book_root = canonical_existing_root(book_root)?;
    walk_with_policy(
        book_root,
        SymlinkPolicy::ContainWithinBook(&canonical_book_root),
        &skip_directory,
    )
}

/// Every file under the remote `root`, following symlinks wherever they point except into (or
/// around) the book at `canonical_book_root` (see the module docs), skipping any directory whose
/// root-relative POSIX path makes `skip_directory` return true.
///
/// A missing or non-directory `root` is an error, not an empty listing: callers diff this listing
/// against last-sync state, and an empty listing reads as "every file was deleted".
pub(crate) fn walk_remote_folder_avoiding_book(
    root: &Path,
    canonical_book_root: &Path,
    skip_directory: impl Fn(&str) -> bool,
) -> CoreResult<SyncWalkListing> {
    refuse_missing_root(root)?;
    walk_with_policy(
        root,
        SymlinkPolicy::AvoidBook(canonical_book_root),
        &skip_directory,
    )
}

/// Canonicalize an existing walk root, refusing a missing one first with the clear error.
fn canonical_existing_root(root: &Path) -> CoreResult<PathBuf> {
    refuse_missing_root(root)?;
    Ok(root.canonicalize()?)
}

fn walk_with_policy(
    root: &Path,
    symlink_policy: SymlinkPolicy<'_>,
    skip_directory: &impl Fn(&str) -> bool,
) -> CoreResult<SyncWalkListing> {
    let mut walk = Walk {
        root,
        skip_directory,
        symlink_policy,
        visited_canonical_directories: HashSet::new(),
        files: Vec::new(),
        skipped_paths: Vec::new(),
    };
    walk.directory(root)?;
    Ok(SyncWalkListing {
        files: walk.files,
        skipped_paths: walk.skipped_paths,
    })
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

/// Which symlinks a walk follows; both policies take the canonical book root.
#[derive(Clone, Copy)]
enum SymlinkPolicy<'a> {
    /// The book side: links resolving outside the book are skipped.
    ContainWithinBook(&'a Path),
    /// A remote folder: links resolving to, into or around the book are skipped.
    AvoidBook(&'a Path),
}

struct Walk<'a, F: Fn(&str) -> bool> {
    root: &'a Path,
    skip_directory: &'a F,
    symlink_policy: SymlinkPolicy<'a>,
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
            if entry.file_type()?.is_symlink() {
                if let Some(reason) = self.symlink_skip_reason(&path) {
                    if !(self.skip_directory)(&relative_posix_path) {
                        self.skipped_paths.push(SkippedSyncPath {
                            path: relative_posix_path,
                            reason,
                        });
                    }
                    continue;
                }
            }
            // `is_dir` follows the symlinks the policy allowed; the visited set stops cycles.
            if path.is_dir() {
                if !(self.skip_directory)(&relative_posix_path) {
                    self.directory(&path)?;
                }
            } else if path.exists() {
                // False only for an entry removed since `read_dir` listed it.
                self.files.push(WalkedFile {
                    absolute_path: path,
                    relative_posix_path,
                });
            }
        }
        Ok(())
    }

    /// Why `link` must not be followed, or `None` to follow it. A target that cannot be resolved
    /// is skipped on both sides (see the module docs).
    fn symlink_skip_reason(&self, link: &Path) -> Option<SkippedSyncPathReason> {
        let Ok(target) = link.canonicalize() else {
            return Some(SkippedSyncPathReason::SymlinkTargetUnavailable);
        };
        match self.symlink_policy {
            SymlinkPolicy::ContainWithinBook(canonical_book_root) => (!target
                .starts_with(canonical_book_root))
            .then_some(SkippedSyncPathReason::SymlinkLeavesBookRoot),
            SymlinkPolicy::AvoidBook(canonical_book_root) => (target
                .starts_with(canonical_book_root)
                || canonical_book_root.starts_with(&target))
            .then_some(SkippedSyncPathReason::RemoteSymlinkOverlapsBook),
        }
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

    /// A remote walk of `root` guarding `book` (canonicalized here): sorted files and skips.
    fn remote_listing(
        root: &Path,
        book: &Path,
    ) -> (Vec<String>, Vec<(String, SkippedSyncPathReason)>) {
        let listing =
            walk_remote_folder_avoiding_book(root, &book.canonicalize().unwrap(), |_| false)
                .unwrap();
        let mut paths: Vec<String> = listing
            .files
            .into_iter()
            .map(|f| f.relative_posix_path)
            .collect();
        paths.sort();
        let mut skipped: Vec<_> = listing
            .skipped_paths
            .into_iter()
            .map(|s| (s.path, s.reason))
            .collect();
        skipped.sort();
        (paths, skipped)
    }

    fn listed(root: &Path) -> Vec<String> {
        let unrelated_book = tempfile::tempdir().unwrap();
        remote_listing(root, unrelated_book.path()).0
    }

    #[test]
    fn missing_root_is_an_error_not_an_empty_listing() {
        let dir = tempfile::tempdir().unwrap();
        let absent = dir.path().join("absent");
        assert!(walk_remote_folder_avoiding_book(&absent, dir.path(), |_| false).is_err());
        assert!(walk_book_files_contained(&absent, |_| false).is_err());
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

    #[cfg(unix)]
    #[test]
    fn dangling_links_are_reported_on_both_sides_not_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let unplugged = dir.path().join("unplugged/photos");
        let book = dir.path().join("book");
        let remote = dir.path().join("remote");
        std::fs::create_dir_all(&book).unwrap();
        std::fs::create_dir_all(&remote).unwrap();
        std::os::unix::fs::symlink(&unplugged, book.join("photos")).unwrap();
        std::os::unix::fs::symlink(&unplugged, remote.join("photos")).unwrap();

        let (files, skipped) = contained_listing(&book);
        assert!(files.is_empty());
        assert_eq!(skipped.len(), 1);
        assert_eq!(skipped[0].path, "photos");
        assert_eq!(
            skipped[0].reason,
            SkippedSyncPathReason::SymlinkTargetUnavailable
        );
        assert_eq!(
            remote_listing(&remote, &book).1,
            vec![(
                "photos".to_string(),
                SkippedSyncPathReason::SymlinkTargetUnavailable
            )]
        );
    }

    #[cfg(unix)]
    #[test]
    fn remote_walk_skips_links_to_into_or_around_the_book() {
        let dir = tempfile::tempdir().unwrap();
        let book = dir.path().join("book");
        let remote = dir.path().join("remote");
        std::fs::create_dir_all(book.join("notes")).unwrap();
        std::fs::write(book.join("notes/a.md"), b"a").unwrap();
        std::fs::create_dir_all(&remote).unwrap();
        std::fs::write(remote.join("kept.md"), b"k").unwrap();
        std::os::unix::fs::symlink(&book, remote.join("Book")).unwrap();
        std::os::unix::fs::symlink(book.join("notes"), remote.join("notes_link")).unwrap();
        std::os::unix::fs::symlink(book.join("notes/a.md"), remote.join("a_link.md")).unwrap();
        std::os::unix::fs::symlink(dir.path(), remote.join("around")).unwrap();

        let (files, skipped) = remote_listing(&remote, &book);
        assert_eq!(files, vec!["kept.md".to_string()]);
        let overlap = SkippedSyncPathReason::RemoteSymlinkOverlapsBook;
        assert_eq!(
            skipped,
            vec![
                ("Book".to_string(), overlap),
                ("a_link.md".to_string(), overlap),
                ("around".to_string(), overlap),
                ("notes_link".to_string(), overlap),
            ]
        );
    }
}
