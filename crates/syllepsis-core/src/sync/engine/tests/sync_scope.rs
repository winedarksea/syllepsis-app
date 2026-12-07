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

/// The skips a report lists, sorted, as `(path, reason)`.
fn skipped_in(report: &SyncReport) -> Vec<(String, SkippedSyncPathReason)> {
    let mut skipped: Vec<_> = report
        .skipped_paths
        .iter()
        .map(|s| (s.path.clone(), s.reason))
        .collect();
    skipped.sort();
    skipped
}

/// Sync a real in-book `linked/photo.txt` once, then move the directory out of the book and leave
/// a symlink to `link_target` in its place.
#[cfg(unix)]
fn sync_linked_dir_then_replace_it_with_a_symlink(device: &Device, link_target: &Path) {
    add_note(device, "note", "body");
    std::fs::create_dir_all(device.book.root.join("linked")).unwrap();
    std::fs::write(device.book.root.join("linked/photo.txt"), b"photo").unwrap();
    device.sync();
    assert!(device.remote.join("linked/photo.txt").exists());
    std::fs::remove_dir_all(device.book.root.join("linked")).unwrap();
    std::os::unix::fs::symlink(link_target, device.book.root.join("linked")).unwrap();
}

#[cfg(unix)]
#[test]
fn a_synced_dir_replaced_by_an_outside_symlink_deletes_nothing_remotely() {
    let (tmp, a, _b) = two_devices();
    let outside = tmp.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("photo.txt"), b"photo").unwrap();
    sync_linked_dir_then_replace_it_with_a_symlink(&a, &outside);

    let report = a.sync();

    assert!(report.deleted_remote.is_empty(), "{report:?}");
    assert!(report.deleted_local.is_empty(), "{report:?}");
    assert_eq!(
        skipped_in(&report),
        vec![(
            "linked".to_string(),
            SkippedSyncPathReason::SymlinkLeavesBookRoot
        )]
    );
    assert_eq!(
        std::fs::read(a.remote.join("linked/photo.txt")).unwrap(),
        b"photo"
    );
}

#[cfg(unix)]
#[test]
fn a_dangling_book_symlink_is_skipped_and_its_synced_files_are_not_deleted() {
    let (tmp, a, _b) = two_devices();
    // `photos -> /Volumes/Backup/photos` with the drive unplugged.
    let unplugged = tmp.path().join("unplugged-drive/photos");
    sync_linked_dir_then_replace_it_with_a_symlink(&a, &unplugged);

    let report = a.sync();
    let report_again = a.sync();

    for pass in [&report, &report_again] {
        assert!(pass.deleted_remote.is_empty(), "{pass:?}");
        assert!(pass.deleted_local.is_empty(), "{pass:?}");
        assert!(pass.pulled.is_empty(), "{pass:?}");
        assert_eq!(
            skipped_in(pass),
            vec![(
                "linked".to_string(),
                SkippedSyncPathReason::SymlinkTargetUnavailable
            )]
        );
    }
    assert_eq!(
        std::fs::read(a.remote.join("linked/photo.txt")).unwrap(),
        b"photo"
    );
    assert!(!unplugged.exists(), "nothing is written through the link");
}

#[test]
fn state_recorded_for_git_metadata_before_it_was_excluded_deletes_nothing() {
    let (_tmp, a, _b) = two_devices();
    add_note(&a, "note", "body");
    a.sync();
    // Before git metadata was local-only it was synced, so old state may record it. Here the local
    // repository holds HEAD only and the remote copy holds config only: both look deleted on the
    // other side by that old state.
    std::fs::create_dir_all(a.book.root.join(".git")).unwrap();
    std::fs::write(a.book.root.join(".git/HEAD"), b"local head").unwrap();
    std::fs::create_dir_all(a.remote.join(".git")).unwrap();
    std::fs::write(a.remote.join(".git/config"), b"remote config").unwrap();
    let mut state = SyncState::load(&a.book.root, crate::sync::provider::LOCAL_FOLDER_ID).unwrap();
    for (path, bytes) in [
        (".git/HEAD", &b"local head"[..]),
        (".git/config", b"remote config"),
    ] {
        let revision = content_revision(bytes);
        state.mark_synced(path, revision.clone(), revision, None);
    }
    state.save(&a.book.root).unwrap();

    let report = a.sync();

    assert!(report.deleted_remote.is_empty(), "{report:?}");
    assert!(report.deleted_local.is_empty(), "{report:?}");
    assert!(report.pulled.iter().all(|p| !p.starts_with(".git/")));
    assert!(report.pushed.iter().all(|p| !p.starts_with(".git/")));
    assert_eq!(
        std::fs::read(a.book.root.join(".git/HEAD")).unwrap(),
        b"local head"
    );
    assert_eq!(
        std::fs::read(a.remote.join(".git/config")).unwrap(),
        b"remote config"
    );
    assert!(!a.remote.join(".git/HEAD").exists());
    assert!(!a.book.root.join(".git/config").exists());
}

#[cfg(unix)]
#[test]
fn a_remote_symlink_into_the_book_is_skipped_and_never_written_or_deleted_through() {
    let (_tmp, a, _b) = two_devices();
    let id = add_note(&a, "note", "body");
    // A real remote `Book/` directory synced from the book, so state records `Book/stale.txt`.
    std::fs::create_dir_all(a.book.root.join("Book")).unwrap();
    std::fs::write(a.book.root.join("Book/stale.txt"), b"synced once").unwrap();
    a.sync();
    assert!(a.remote.join("Book/stale.txt").exists());
    // Then the remote `Book/` becomes a link to the book itself, plus a file link to a note.
    std::fs::remove_dir_all(a.remote.join("Book")).unwrap();
    std::os::unix::fs::symlink(&a.book.root, a.remote.join("Book")).unwrap();
    std::os::unix::fs::symlink(note_file(&a.book, &id), a.remote.join("note_link.md")).unwrap();
    let book_note_before = std::fs::read(note_file(&a.book, &id)).unwrap();

    let report = a.sync();
    let report_again = a.sync();

    let overlap = SkippedSyncPathReason::RemoteSymlinkOverlapsBook;
    assert_eq!(
        skipped_in(&report),
        vec![
            ("Book".to_string(), overlap),
            ("note_link.md".to_string(), overlap)
        ]
    );
    for pass in [&report, &report_again] {
        assert!(pass.deleted_local.is_empty(), "{pass:?}");
        assert!(pass.deleted_remote.is_empty(), "{pass:?}");
        assert!(pass.pulled.is_empty(), "{pass:?}");
        assert!(pass.pushed.is_empty(), "{pass:?}");
    }
    assert_eq!(
        std::fs::read(a.book.root.join("Book/stale.txt")).unwrap(),
        b"synced once"
    );
    assert!(
        !a.book.root.join("Book/Book").exists(),
        "book not pulled into itself"
    );
    assert!(!a.book.root.join("note_link.md").exists());
    assert_eq!(
        std::fs::read(note_file(&a.book, &id)).unwrap(),
        book_note_before
    );
    assert_eq!(body_of(&a.book, &id), "body");
}
