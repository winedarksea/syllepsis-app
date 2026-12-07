//! What sync carries: git metadata stays out in both directions, and symlinks leaving the book
//! root are never followed (skipped and reported).

use super::*;
use crate::sync::SkippedSyncPathReason;

#[test]
fn a_git_backed_book_syncs_without_git_metadata_reaching_the_remote() {
    let (_tmp, a, b) = two_devices();
    let id = add_note(&a, "tracked", "in git");
    std::fs::create_dir_all(a.book.root.join(".git/objects/ab")).unwrap();
    std::fs::write(a.book.root.join(".git/HEAD"), b"ref: refs/heads/main\n").unwrap();
    std::fs::write(a.book.root.join(".git/objects/ab/cdef"), b"blob").unwrap();
    std::fs::write(a.book.root.join(".gitignore"), b"_derived/\n").unwrap();

    let report = a.sync();

    assert!(!a.remote.join(".git").exists(), "{report:?}");
    assert!(report.pushed.iter().all(|p| !p.starts_with(".git/")));
    assert!(
        a.remote.join(".gitignore").exists(),
        ".gitignore is content"
    );
    // The excluded files never look "new" to a later pass either.
    assert!(a.sync().is_noop());
    b.sync();
    b.book.store.refresh().unwrap();
    assert_eq!(body_of(&b.book, &id), "in git");
    assert!(!b.book.root.join(".git").exists());
}

#[test]
fn a_stale_remote_git_directory_survives_and_is_never_pulled() {
    let (_tmp, a, _b) = two_devices();
    add_note(&a, "note", "body");
    std::fs::create_dir_all(a.remote.join(".git")).unwrap();
    std::fs::write(a.remote.join(".git/HEAD"), b"stale remote repo").unwrap();
    // The local repository differs; neither side may touch the other.
    std::fs::create_dir_all(a.book.root.join(".git")).unwrap();
    std::fs::write(a.book.root.join(".git/HEAD"), b"local repo").unwrap();

    let report = a.sync();
    let report_again = a.sync();

    assert!(
        report.pulled.iter().all(|p| !p.contains(".git")),
        "{report:?}"
    );
    assert!(report.deleted_remote.is_empty() && report.deleted_local.is_empty());
    assert!(report_again.is_noop(), "{report_again:?}");
    assert_eq!(
        std::fs::read(a.remote.join(".git/HEAD")).unwrap(),
        b"stale remote repo"
    );
    assert_eq!(
        std::fs::read(a.book.root.join(".git/HEAD")).unwrap(),
        b"local repo"
    );
}

#[test]
fn a_worktree_or_submodule_git_file_is_excluded() {
    let (_tmp, a, b) = two_devices();
    add_note(&a, "note", "body");
    std::fs::write(
        a.book.root.join(".git"),
        b"gitdir: /elsewhere/.git/worktrees/book\n",
    )
    .unwrap();
    std::fs::create_dir_all(a.book.root.join("vendor/sub")).unwrap();
    std::fs::write(
        a.book.root.join("vendor/sub/.git"),
        b"gitdir: ../../.git/modules/sub\n",
    )
    .unwrap();
    std::fs::write(a.book.root.join("vendor/sub/readme.txt"), b"kept").unwrap();

    a.sync();
    b.sync();

    assert!(!a.remote.join(".git").exists());
    assert!(!a.remote.join("vendor/sub/.git").exists());
    assert!(a.remote.join("vendor/sub/readme.txt").exists());
    assert!(!b.book.root.join("vendor/sub/.git").exists());
}

#[cfg(unix)]
#[test]
fn a_symlink_leaving_the_book_is_skipped_reported_and_never_written_through() {
    let (tmp, a, _b) = two_devices();
    add_note(&a, "note", "body");
    let outside = tmp.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("private.txt"), b"not part of the book").unwrap();
    std::os::unix::fs::symlink(&outside, a.book.root.join("linked")).unwrap();
    std::os::unix::fs::symlink(
        outside.join("private.txt"),
        a.book.root.join("linked_file.txt"),
    )
    .unwrap();
    // A remote copy under the link must not be pulled through it into `outside`.
    std::fs::create_dir_all(a.remote.join("linked")).unwrap();
    std::fs::write(a.remote.join("linked/pulled.txt"), b"remote").unwrap();

    let report = a.sync();

    let mut skipped: Vec<_> = report
        .skipped_paths
        .iter()
        .map(|s| (s.path.as_str(), s.reason))
        .collect();
    skipped.sort();
    assert_eq!(
        skipped,
        vec![
            ("linked", SkippedSyncPathReason::SymlinkLeavesBookRoot),
            (
                "linked_file.txt",
                SkippedSyncPathReason::SymlinkLeavesBookRoot
            ),
        ]
    );
    assert!(!a.remote.join("linked/private.txt").exists());
    assert!(!a.remote.join("linked_file.txt").exists());
    assert!(!outside.join("pulled.txt").exists());
    assert!(
        a.remote.join("linked/pulled.txt").exists(),
        "remote copy left alone"
    );
    assert!(report.deleted_remote.is_empty(), "{report:?}");
}
