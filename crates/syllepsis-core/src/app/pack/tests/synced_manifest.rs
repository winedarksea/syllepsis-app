//! `_packs/` syncs: a second device updates an unmodified note from the synced baseline, conflict
//! copies are never loaded, and a PIN lock leaves no pack artifact holding the note's text or
//! its hash.

use super::*;
use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
use crate::storage::layout;

/// Two books sharing one book id and one remote folder: two devices of the same book.
pub(super) struct TwoDevices {
    _dir: tempfile::TempDir,
    pub remote: std::path::PathBuf,
    pub first: Book,
    pub second: Book,
}

pub(super) fn two_devices() -> TwoDevices {
    let dir = tempfile::tempdir().unwrap();
    let remote = dir.path().join("remote");
    std::fs::create_dir_all(&remote).unwrap();
    let first = Book::create(dir.path().join("first"), "Shared").unwrap();
    let mut second = Book::create(dir.path().join("second"), "Shared").unwrap();
    second.metadata.book_id = first.metadata.book_id.clone();
    second.save_metadata().unwrap();
    TwoDevices {
        _dir: dir,
        remote,
        first,
        second,
    }
}

/// One pass through the app's folder sync, so the post-pass pack scrub runs as in the app.
pub(super) fn sync(book: &Book, remote: &std::path::Path) {
    crate::app::sync::sync_to_local_folder(
        book,
        remote.to_str().unwrap(),
        crate::sync::DeletionOverride::None,
    )
    .unwrap();
}

/// A source book with one garden note, its v1 pack, and a v2 pack with a new body.
pub(super) fn source_with_two_pack_versions() -> (tempfile::TempDir, String, Pack, Pack) {
    let (dir, source) = book();
    let note_id = add(&source, "Compost", "v1 body", &["garden"]);
    let pack_v1 = build_pack(&source, &spec()).unwrap();
    let mut v2_note = source
        .store
        .read_note(&NoteId::parse(&note_id).unwrap())
        .unwrap();
    v2_note.body = "v2 body".into();
    source.save_note(&v2_note).unwrap();
    let mut v2_spec = spec();
    v2_spec.version = "2.0.0".into();
    let pack_v2 = build_pack(&source, &v2_spec).unwrap();
    (dir, note_id, pack_v1, pack_v2)
}

#[test]
fn a_synced_manifest_lets_a_second_device_update_an_unmodified_note() {
    let (_source_dir, note_id, pack_v1, pack_v2) = source_with_two_pack_versions();
    let devices = two_devices();
    let options = selected_options(&note_id);
    import_pack(&devices.first, &pack_v1, &options).unwrap();
    sync(&devices.first, &devices.remote);
    sync(&devices.second, &devices.remote);

    assert_eq!(
        note_import_status(&devices.second, "garden-pack", &note_id).unwrap(),
        ImportStatus::Update
    );
    import_pack(&devices.second, &pack_v2, &options).unwrap();
    assert_eq!(get_note(&devices.second, &note_id).unwrap().body, "v2 body");
}

#[test]
fn a_manifest_conflict_copy_is_never_loaded() {
    let (_source_dir, note_id, pack_v1, _pack_v2) = source_with_two_pack_versions();
    let (_d, target) = book();
    import_pack(&target, &pack_v1, &selected_options(&note_id)).unwrap();
    let manifest_path = layout::pack_manifest_path(&target.root, "garden-pack").unwrap();
    // The loser of a sync conflict holds the baseline; the winner does not.
    let conflict_copy = target
        .root
        .join("_packs/garden-pack.conflict-0123abcd.json");
    std::fs::copy(&manifest_path, &conflict_copy).unwrap();
    let mut winner = pack_manifest(&target);
    winner.notes.clear();
    winner.save(&target.root).unwrap();

    assert_eq!(
        note_import_status(&target, "garden-pack", &note_id).unwrap(),
        ImportStatus::LocallyModified,
        "only the winner counts: the note falls back to an explicit choice (default Skip)"
    );
    // Nor is a copy loaded under a pack id that spells its file stem.
    let as_pack_id = BookPackManifest::load(&target.root, "garden-pack.conflict-0123abcd").unwrap();
    assert!(as_pack_id.notes.is_empty());
}

#[test]
fn an_unreadable_manifest_is_backed_up_locally_before_an_import_replaces_it() {
    let (_source_dir, note_id, pack_v1, _pack_v2) = source_with_two_pack_versions();
    let (_d, target) = book();
    let manifest_path = layout::pack_manifest_path(&target.root, "garden-pack").unwrap();
    std::fs::create_dir_all(manifest_path.parent().unwrap()).unwrap();
    std::fs::write(&manifest_path, b"{ truncated by a crash").unwrap();

    import_pack(&target, &pack_v1, &selected_options(&note_id)).unwrap();

    let backups: Vec<_> =
        std::fs::read_dir(layout::unreadable_pack_manifest_backup_dir(&target.root))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
    assert_eq!(backups.len(), 1, "{backups:?}");
    assert_eq!(
        std::fs::read(&backups[0]).unwrap(),
        b"{ truncated by a crash"
    );
    let backup_rel = backups[0]
        .strip_prefix(&target.root)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/");
    assert!(crate::sync::is_local_only(&backup_rel), "{backup_rel}");
    assert!(pack_manifest(&target).notes.contains_key(&note_id));
}

#[test]
fn pin_lock_refuses_while_an_unreadable_pack_file_names_the_note() {
    let (_source_dir, note_id, pack_v1, _pack_v2) = source_with_two_pack_versions();
    let (_d, target) = book();
    import_pack(&target, &pack_v1, &selected_options(&note_id)).unwrap();
    let broken = target
        .root
        .join("_packs/garden-pack.conflict-0123abcd.json");
    std::fs::write(&broken, format!("{{\"notes\": {{\"{note_id}\": \"v1 bo")).unwrap();
    let key = set_book_pin(&target, "1234", None).unwrap();

    let refused = set_note_pin_locked(&target, &note_id, true, &key).unwrap_err();

    assert!(
        refused
            .to_string()
            .contains("garden-pack.conflict-0123abcd.json"),
        "{refused}"
    );
    let stored = target
        .store
        .read_note(&NoteId::parse(&note_id).unwrap())
        .unwrap();
    assert!(!stored.is_pin_locked(), "nothing was locked");
}

/// Import, edit, re-import, an unreadable-manifest backup and a manifest conflict copy, then
/// PIN-lock and sync to a second device: no pack artifact anywhere holds the note's text, a
/// snapshot of it, or its hash (an unsalted hash of known text confirms a guess).
#[test]
fn after_pin_lock_no_pack_artifact_holds_the_note_text_snapshot_or_hash() {
    let (_source_dir, note_id, pack_v1, pack_v2) = source_with_two_pack_versions();
    let devices = two_devices();
    let book = &devices.first;
    let options = selected_options(&note_id);
    import_pack(book, &pack_v1, &options).unwrap();
    edit_local_body(book, &note_id, "user's own careful notes");
    import_pack(book, &pack_v2, &options).unwrap(); // default Skip keeps the v1 baseline
    let manifest_path = layout::pack_manifest_path(&book.root, "garden-pack").unwrap();
    std::fs::copy(
        &manifest_path,
        book.root.join("_packs/garden-pack.conflict-0123abcd.json"),
    )
    .unwrap();
    let readable_manifest = std::fs::read(&manifest_path).unwrap();
    // An unreadable manifest (naming the note and its text) is backed up by the next import.
    std::fs::write(
        &manifest_path,
        format!("{{\"notes\": {{\"{note_id}\": \"v1 body"),
    )
    .unwrap();
    import_pack(book, &pack_v2, &options).unwrap();
    std::fs::write(&manifest_path, &readable_manifest).unwrap();
    let baseline_before_lock = &pack_manifest(book).notes[&note_id];
    assert!(
        !baseline_before_lock.base_crdt_snapshot_b64.is_empty()
            && !baseline_before_lock.base_tracked_content_sha256.is_empty(),
        "fixture: the baseline carries a snapshot and a hash before the lock"
    );

    let key = set_book_pin(book, "1234", None).unwrap();
    set_note_pin_locked(book, &note_id, true, &key).unwrap();
    sync(book, &devices.remote);
    sync(&devices.second, &devices.remote);

    let artifact_dirs = [
        layout::packs_dir(&book.root),
        layout::unreadable_pack_manifest_backup_dir(&book.root),
        layout::packs_dir(&devices.second.root),
        layout::unreadable_pack_manifest_backup_dir(&devices.second.root),
        devices.remote.join(layout::PACKS_DIR),
    ];
    let mut manifests_seen = 0;
    for dir in artifact_dirs.iter().filter(|dir| dir.is_dir()) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            for plaintext in ["v1 body", "v2 body", "careful notes"] {
                assert!(
                    !text.contains(plaintext),
                    "{} holds {plaintext:?}",
                    path.display()
                );
            }
            let manifest: BookPackManifest = serde_json::from_str(&text)
                .unwrap_or_else(|_| panic!("{} should be a scrubbed manifest", path.display()));
            let baseline = &manifest.notes[&note_id];
            assert!(
                baseline.base_crdt_snapshot_b64.is_empty(),
                "{}",
                path.display()
            );
            assert!(
                baseline.base_tracked_content_sha256.is_empty(),
                "{} keeps the hash",
                path.display()
            );
            manifests_seen += 1;
        }
    }
    assert_eq!(
        manifests_seen, 6,
        "manifest + conflict copy on each device and the remote"
    );
}
