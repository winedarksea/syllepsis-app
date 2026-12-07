//! Sync re-pointed at another folder sets the saved state aside. Mixing two populated folders is
//! refused before anything is written; an empty folder, a copy of the same notebook (same
//! `book_id` in its `_book.md`) or a forgotten state syncs as a first pass.

use super::*;
use crate::error::CoreError;
use crate::sync::LOCAL_FOLDER_ID;

const NOTE_COUNT: usize = 5;

/// Every file under `root` (relative path → bytes), to prove a refused pass wrote nothing. The
/// folder remote's revision cache is skipped: listing refreshes it, and it holds no user data.
fn snapshot_of_every_file(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn visit(root: &Path, dir: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.ends_with(crate::sync::folder_revision_cache::REVISION_CACHE_DIR) {
                continue;
            }
            if path.is_dir() {
                visit(root, &path, files);
            } else {
                let bytes = std::fs::read(&path).unwrap();
                files.insert(path.strip_prefix(root).unwrap().to_path_buf(), bytes);
            }
        }
    }
    let mut files = BTreeMap::new();
    visit(root, root, &mut files);
    files
}

/// A device whose notes synced with its usual folder, plus a second folder at `folder_name`.
fn synced_device_and_other_folder(
    folder_name: &str,
) -> (tempfile::TempDir, Device, Vec<crate::id::NoteId>, PathBuf) {
    let (tmp, a, _b) = two_devices();
    let ids: Vec<_> = (0..NOTE_COUNT)
        .map(|n| add_note(&a, &format!("note {n}"), &format!("body {n}")))
        .collect();
    a.sync();
    let other_folder = tmp.path().join(folder_name);
    std::fs::create_dir_all(&other_folder).unwrap();
    (tmp, a, ids, other_folder)
}

#[test]
fn populated_foreign_folder_is_refused_and_nothing_is_written() {
    let (_tmp, a, ids, foreign_folder) = synced_device_and_other_folder("foreign-remote");
    std::fs::write(foreign_folder.join("readme.txt"), b"someone else's file").unwrap();
    std::fs::write(
        foreign_folder.join("unrelated.md"),
        b"# not this book's note\n",
    )
    .unwrap();
    let book_before = snapshot_of_every_file(&a.book.root);
    let foreign_before = snapshot_of_every_file(&foreign_folder);

    let error = engine_for_folder(&a, &foreign_folder).sync().unwrap_err();
    let CoreError::SyncFolderChangedWithExistingFiles {
        previous_remote_root,
        new_remote_root,
        remote_file_count,
    } = &error
    else {
        panic!("expected a folder-change refusal, got {error}");
    };
    assert_eq!(*remote_file_count, 2);
    assert_eq!(
        previous_remote_root,
        &a.remote.canonicalize().unwrap().display().to_string()
    );
    assert_eq!(
        new_remote_root,
        &foreign_folder.canonicalize().unwrap().display().to_string()
    );
    let message = error.to_string();
    assert!(message.contains(previous_remote_root.as_str()), "{message}");
    assert!(message.contains(new_remote_root.as_str()), "{message}");
    assert!(message.contains("Forget sync state"), "{message}");

    assert_eq!(snapshot_of_every_file(&a.book.root), book_before);
    assert_eq!(snapshot_of_every_file(&foreign_folder), foreign_before);
    for (n, id) in ids.iter().enumerate() {
        assert_eq!(body_of(&a.book, id), format!("body {n}"));
    }
}

/// Empty state plans no deletions: the notes are pushed into the empty folder, which becomes the
/// recorded root.
#[test]
fn empty_foreign_folder_syncs_as_a_first_pass() {
    let (_tmp, a, ids, empty_folder) = synced_device_and_other_folder("empty-remote");

    let report = engine_for_folder(&a, &empty_folder).sync().unwrap();
    assert!(
        report.pushed.iter().filter(|p| p.ends_with(".md")).count() >= ids.len(),
        "{report:?}"
    );
    assert!(report.deleted_local.is_empty() && report.deleted_remote.is_empty());
    let recorded = SyncState::load(&a.book.root, LOCAL_FOLDER_ID).unwrap();
    assert_eq!(
        recorded.remote_root,
        Some(empty_folder.canonicalize().unwrap().display().to_string())
    );
}

/// Forget sync state deletes the saved state; an absent state is not a set-aside one, so the next
/// pass syncs with the populated folder as a fresh first sync.
#[test]
fn after_forget_sync_state_a_populated_folder_syncs() {
    let (_tmp, a, ids, foreign_folder) = synced_device_and_other_folder("foreign-remote");
    std::fs::write(foreign_folder.join("readme.txt"), b"someone else's file").unwrap();
    assert!(engine_for_folder(&a, &foreign_folder).sync().is_err());

    let forgotten = crate::app::sync::forget_sync_state(&a.book, LOCAL_FOLDER_ID).unwrap();
    assert!(forgotten.sync_state_deleted);
    let report = engine_for_folder(&a, &foreign_folder).sync().unwrap();
    assert_eq!(report.pulled, vec!["readme.txt".to_string()], "{report:?}");
    assert!(
        report.pushed.iter().filter(|p| p.ends_with(".md")).count() >= ids.len(),
        "{report:?}"
    );
    assert!(
        !sync_trash_dir(&a.book.root).exists(),
        "nothing was deleted"
    );
}

/// The new folder holds another copy of this same notebook (another device synced it there): the
/// copies share history, so the pass proceeds and merges, deleting nothing.
#[test]
fn a_folder_holding_a_copy_of_the_same_notebook_syncs() {
    let (tmp, a, b) = two_devices();
    let ids: Vec<_> = (0..NOTE_COUNT)
        .map(|n| add_note(&a, &format!("note {n}"), &format!("body {n}")))
        .collect();
    a.sync();
    let copy_folder = tmp.path().join("copy-of-shared");
    std::fs::create_dir_all(&copy_folder).unwrap();
    let from_b = add_note(&b, "from b", "written on b");
    engine_for_folder(&b, &copy_folder).sync().unwrap();
    assert!(copy_folder
        .join(crate::storage::layout::BOOK_META_FILE)
        .exists());

    let report = engine_for_folder(&a, &copy_folder).sync().unwrap();
    assert!(report.pulled.contains(&note_rel(&from_b)), "{report:?}");
    assert!(report.deleted_local.is_empty() && report.deleted_remote.is_empty());
    for (n, id) in ids.iter().enumerate() {
        assert_eq!(body_of(&a.book, id), format!("body {n}"));
    }
}

/// A `_book.md` naming another notebook (or none) is not this notebook's copy: refused.
#[test]
fn a_folder_whose_book_file_names_another_notebook_is_refused() {
    let (_tmp, a, _ids, foreign_folder) = synced_device_and_other_folder("other-notebook");
    let foreign_book_file = foreign_folder.join(crate::storage::layout::BOOK_META_FILE);
    std::fs::write(
        &foreign_book_file,
        b"---\nbook_id: another-notebook\nname: Other\n---\n",
    )
    .unwrap();
    std::fs::write(foreign_folder.join("theirs.md"), b"# their note\n").unwrap();
    let foreign_before = snapshot_of_every_file(&foreign_folder);

    let error = engine_for_folder(&a, &foreign_folder).sync().unwrap_err();
    assert!(
        matches!(error, CoreError::SyncFolderChangedWithExistingFiles { .. }),
        "{error}"
    );
    // A `_book.md` without a book_id is not a match either.
    std::fs::write(&foreign_book_file, b"---\nname: Other\n---\n").unwrap();
    let error = engine_for_folder(&a, &foreign_folder).sync().unwrap_err();
    assert!(
        matches!(error, CoreError::SyncFolderChangedWithExistingFiles { .. }),
        "{error}"
    );
    std::fs::write(
        &foreign_book_file,
        b"---\nbook_id: another-notebook\nname: Other\n---\n",
    )
    .unwrap();
    assert_eq!(snapshot_of_every_file(&foreign_folder), foreign_before);
}
