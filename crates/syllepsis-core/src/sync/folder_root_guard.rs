//! Mounted-folder sync refuses a remote folder that overlaps the book itself. Syncing a book into
//! itself (or into a folder holding it) would list the book's own files as "remote" and copy the
//! book into its own subtree on every pass.

use std::fmt;
use std::path::{Component, Path, PathBuf};

use crate::error::{CoreError, CoreResult};

/// How a refused remote folder overlaps the book root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncFolderOverlap {
    SameAsBook,
    InsideBook,
    ContainsBook,
}

impl fmt::Display for SyncFolderOverlap {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            SyncFolderOverlap::SameAsBook => "is the book folder itself",
            SyncFolderOverlap::InsideBook => "is inside the book folder",
            SyncFolderOverlap::ContainsBook => "contains the book folder",
        })
    }
}

/// Refuse a sync folder equal to, inside, or containing the book root, compared by canonical
/// path so symlinks and `..` cannot disguise an overlap. A remote path that does not exist yet is
/// resolved through its nearest existing ancestor.
pub fn refuse_sync_folder_overlapping_book(book_root: &Path, remote_root: &Path) -> CoreResult<()> {
    let canonical_book_root = book_root.canonicalize()?;
    let canonical_remote_root = canonicalize_through_nearest_existing_ancestor(remote_root)?;
    let overlap = if canonical_remote_root == canonical_book_root {
        SyncFolderOverlap::SameAsBook
    } else if canonical_remote_root.starts_with(&canonical_book_root) {
        SyncFolderOverlap::InsideBook
    } else if canonical_book_root.starts_with(&canonical_remote_root) {
        SyncFolderOverlap::ContainsBook
    } else {
        return Ok(());
    };
    Err(CoreError::SyncFolderOverlapsBook {
        overlap,
        remote_root: remote_root.to_path_buf(),
        book_root: book_root.to_path_buf(),
    })
}

/// Canonicalize the deepest existing ancestor of `path` and re-append the missing tail. The tail
/// does not exist, so it holds no symlinks and is resolved lexically: `missing/..` cancels out
/// (a `..` left over after the tail is spent climbs above the canonical ancestor).
pub(crate) fn canonicalize_through_nearest_existing_ancestor(path: &Path) -> CoreResult<PathBuf> {
    let absolute = std::path::absolute(path)?;
    let mut missing_tail: Vec<std::ffi::OsString> = Vec::new();
    let mut pending_parent_steps = 0usize;
    let mut existing = absolute.as_path();
    loop {
        match existing.canonicalize() {
            Ok(mut canonical) => {
                for _ in 0..pending_parent_steps {
                    canonical.pop();
                }
                return Ok(missing_tail
                    .into_iter()
                    .rev()
                    .fold(canonical, |joined, part| joined.join(part)));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let (Some(parent), Some(last)) =
                    (existing.parent(), existing.components().next_back())
                else {
                    return Err(error.into());
                };
                match last {
                    Component::ParentDir => pending_parent_steps += 1,
                    Component::CurDir => {}
                    Component::Normal(_) if pending_parent_steps > 0 => pending_parent_steps -= 1,
                    Component::Normal(name) => missing_tail.push(name.to_os_string()),
                    Component::RootDir | Component::Prefix(_) => return Err(error.into()),
                }
                existing = parent;
            }
            Err(error) => return Err(error.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overlap_of(book_root: &Path, remote_root: &Path) -> Option<SyncFolderOverlap> {
        match refuse_sync_folder_overlapping_book(book_root, remote_root) {
            Ok(()) => None,
            Err(CoreError::SyncFolderOverlapsBook { overlap, .. }) => Some(overlap),
            Err(other) => panic!("unexpected error: {other}"),
        }
    }

    #[test]
    fn identical_nested_and_containing_roots_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let book = dir.path().join("book");
        std::fs::create_dir_all(book.join("notes")).unwrap();
        assert_eq!(
            overlap_of(&book, &book),
            Some(SyncFolderOverlap::SameAsBook)
        );
        assert_eq!(
            overlap_of(&book, &book.join("notes/..")),
            Some(SyncFolderOverlap::SameAsBook)
        );
        assert_eq!(
            overlap_of(&book, &book.join("notes")),
            Some(SyncFolderOverlap::InsideBook)
        );
        assert_eq!(
            overlap_of(&book, dir.path()),
            Some(SyncFolderOverlap::ContainsBook)
        );
        std::fs::create_dir_all(dir.path().join("remote")).unwrap();
        assert_eq!(overlap_of(&book, &dir.path().join("remote")), None);
    }

    #[test]
    fn a_missing_remote_resolves_through_its_nearest_existing_ancestor() {
        let dir = tempfile::tempdir().unwrap();
        let book = dir.path().join("book");
        std::fs::create_dir_all(&book).unwrap();
        assert_eq!(
            overlap_of(&book, &book.join("not/yet/there")),
            Some(SyncFolderOverlap::InsideBook)
        );
        assert_eq!(overlap_of(&book, &dir.path().join("elsewhere/new")), None);
    }

    #[test]
    fn a_missing_remote_ending_in_dot_dot_is_resolved_lexically() {
        let dir = tempfile::tempdir().unwrap();
        let book = dir.path().join("book");
        std::fs::create_dir_all(&book).unwrap();
        assert_eq!(
            overlap_of(&book, &book.join("missing/..")),
            Some(SyncFolderOverlap::SameAsBook)
        );
        assert_eq!(
            overlap_of(&book, &book.join("missing/../..")),
            Some(SyncFolderOverlap::ContainsBook)
        );
        assert_eq!(
            overlap_of(&book, &book.join("a/b/../../c/./d")),
            Some(SyncFolderOverlap::InsideBook)
        );
        assert_eq!(overlap_of(&book, &dir.path().join("x/../elsewhere")), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_cannot_disguise_the_book_as_the_remote() {
        let dir = tempfile::tempdir().unwrap();
        let book = dir.path().join("book");
        std::fs::create_dir_all(&book).unwrap();
        let alias = dir.path().join("alias");
        std::os::unix::fs::symlink(&book, &alias).unwrap();
        assert_eq!(
            overlap_of(&book, &alias),
            Some(SyncFolderOverlap::SameAsBook)
        );
        assert_eq!(
            overlap_of(&book, &alias.join("inner")),
            Some(SyncFolderOverlap::InsideBook)
        );
    }

    #[test]
    fn the_error_names_both_folders_and_the_overlap() {
        let dir = tempfile::tempdir().unwrap();
        let book = dir.path().join("book");
        std::fs::create_dir_all(&book).unwrap();
        let message = refuse_sync_folder_overlapping_book(&book, &book.join("sub"))
            .unwrap_err()
            .to_string();
        assert!(message.contains("is inside the book folder"), "{message}");
        assert!(message.contains(&book.display().to_string()), "{message}");
    }
}
