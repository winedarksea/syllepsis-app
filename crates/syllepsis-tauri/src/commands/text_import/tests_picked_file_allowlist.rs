//! The read commands accept only files the user picked in a dialog.

use std::path::PathBuf;

use tauri::scope::fs::Event as FsScopeEvent;
use tempfile::tempdir;

use super::picked_file_allowlist::PickedFileAllowlist;
use super::read_picked_text_file;

#[test]
fn unpicked_file_is_refused() {
    let dir = tempdir().unwrap();
    let secret = dir.path().join("secret.txt");
    std::fs::write(&secret, "do not leak").unwrap();
    let allowlist = PickedFileAllowlist::default();

    let error = read_picked_text_file(&allowlist, secret.to_str().unwrap()).unwrap_err();

    assert!(error.contains("not chosen in a file dialog"), "{error}");
    assert!(!error.contains("do not leak"));
}

#[test]
fn file_from_a_dialog_scope_event_is_readable() {
    let dir = tempdir().unwrap();
    let picked = dir.path().join("notes.md");
    std::fs::write(&picked, "# Imported").unwrap();
    let allowlist = PickedFileAllowlist::default();

    allowlist.record_dialog_scope_event(&FsScopeEvent::PathAllowed(picked.clone()));

    assert_eq!(
        read_picked_text_file(&allowlist, picked.to_str().unwrap()).unwrap(),
        "# Imported"
    );
}

#[test]
fn a_different_spelling_of_a_picked_file_is_accepted() {
    let dir = tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    let picked = dir.path().join("notes.md");
    std::fs::write(&picked, "text").unwrap();
    let allowlist = PickedFileAllowlist::default();
    allowlist.record_picked_path(&picked);

    let roundabout: PathBuf = dir.path().join("sub").join("..").join("notes.md");

    assert!(allowlist
        .require_picked_file(roundabout.to_str().unwrap())
        .is_ok());
}

#[test]
fn a_picked_directory_does_not_allow_its_files() {
    let dir = tempdir().unwrap();
    let sibling = dir.path().join("sibling.txt");
    std::fs::write(&sibling, "private").unwrap();
    let allowlist = PickedFileAllowlist::default();

    allowlist.record_dialog_scope_event(&FsScopeEvent::PathAllowed(dir.path().to_path_buf()));

    assert!(allowlist
        .require_picked_file(sibling.to_str().unwrap())
        .is_err());
    assert!(allowlist
        .require_picked_file(dir.path().to_str().unwrap())
        .is_err());
}

#[test]
fn a_forbid_event_does_not_allow_the_path() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("file.txt");
    std::fs::write(&file, "x").unwrap();
    let allowlist = PickedFileAllowlist::default();

    allowlist.record_dialog_scope_event(&FsScopeEvent::PathForbidden(file.clone()));

    assert!(allowlist
        .require_picked_file(file.to_str().unwrap())
        .is_err());
}

#[test]
fn picking_one_file_does_not_allow_its_neighbour() {
    let dir = tempdir().unwrap();
    let picked = dir.path().join("picked.md");
    let neighbour = dir.path().join("neighbour.md");
    std::fs::write(&picked, "a").unwrap();
    std::fs::write(&neighbour, "b").unwrap();
    let allowlist = PickedFileAllowlist::default();
    allowlist.record_picked_path(&picked);

    assert!(allowlist
        .require_picked_file(neighbour.to_str().unwrap())
        .is_err());
}
