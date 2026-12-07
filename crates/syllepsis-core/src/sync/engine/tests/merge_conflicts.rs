//! Both-sides-changed notes: no edit is ever dropped silently, conflict copies get a fresh id, the
//! conflict copy exists before the live file is overwritten, and a PIN-locked side never loses its
//! plaintext twin to the remote.

use super::*;

/// Every note the store can open on `device`, after a rescan.
fn readable_notes(device: &Device) -> Vec<crate::model::Note> {
    device.book.store.refresh().unwrap();
    device.book.store.read_all_notes().unwrap()
}

/// Both devices share `body` in one note, then each saves its own edit without syncing.
fn concurrent_body_edits(
    a: &Device,
    b: &Device,
    sync_device: impl Fn(&Device),
) -> crate::id::NoteId {
    let id = add_note(a, "shared", "base");
    sync_device(a);
    sync_device(b);
    b.book.store.refresh().unwrap();
    for (device, body) in [(a, "edit from A"), (b, "edit from B")] {
        let mut note = device.book.store.read_note(&id).unwrap();
        note.body = body.into();
        device.book.save_note(&note).unwrap();
    }
    id
}

/// The note on `device` that is not `original` and whose body is `body` (a conflict copy).
fn conflict_copy_with_body(
    device: &Device,
    original: &crate::id::NoteId,
    body: &str,
) -> Option<crate::model::Note> {
    readable_notes(device)
        .into_iter()
        .find(|note| note.id.ulid() != original.ulid() && note.body == body)
}

fn assert_both_edits_survive_with_fresh_copy_id(device: &Device, id: &crate::id::NoteId) {
    let live = device
        .book
        .store
        .read_note(id)
        .expect("the live note must stay openable (no duplicate id)");
    let losing_body = if live.body == "edit from A" {
        "edit from B"
    } else {
        assert_eq!(live.body, "edit from B");
        "edit from A"
    };
    let copy = conflict_copy_with_body(device, id, losing_body)
        .unwrap_or_else(|| panic!("the losing body {losing_body:?} must survive as a copy"));
    assert_ne!(
        copy.id.ulid(),
        id.ulid(),
        "a conflict copy needs its own id"
    );
    assert!(
        copy.title.contains("conflict"),
        "the copy's title marks it: {:?}",
        copy.title
    );
    assert_eq!(
        copy.metadata.fork.as_ref().map(|fork| &fork.forked_from),
        Some(id),
        "the copy records which note it came from"
    );
}

#[test]
fn human_readable_concurrent_edits_keep_the_local_body_as_a_fresh_id_copy() {
    let (_tmp, a, b) = two_devices();
    let sync_hr = |device: &Device| {
        device.human_readable_engine().sync().unwrap();
    };
    let id = concurrent_body_edits(&a, &b, sync_hr);

    sync_hr(&a);
    let report = b.human_readable_engine().sync().unwrap();
    assert!(
        report.conflicted.iter().any(|path| path.ends_with(".md")),
        "a body replaced without a sidecar to merge through is a conflict: {report:?}"
    );
    assert_both_edits_survive_with_fresh_copy_id(&b, &id);

    sync_hr(&a);
    assert_both_edits_survive_with_fresh_copy_id(&a, &id);
    assert!(a.human_readable_engine().sync().unwrap().is_noop());
    assert!(b.human_readable_engine().sync().unwrap().is_noop());
}

#[test]
fn lww_concurrent_edits_through_sidecars_keep_the_losing_body_as_a_copy() {
    let (_tmp, a, b) = two_devices();
    let id = concurrent_body_edits(&a, &b, |device| {
        device.sync();
    });

    a.sync();
    let report = b.sync();
    assert!(
        report.conflicted.iter().any(|path| path.ends_with(".md")),
        "concurrent LWW edits are a conflict: {report:?}"
    );
    assert_both_edits_survive_with_fresh_copy_id(&b, &id);

    a.sync();
    assert_both_edits_survive_with_fresh_copy_id(&a, &id);
    assert_eq!(body_of(&a.book, &id), body_of(&b.book, &id));
    assert!(a.sync().is_noop() && b.sync().is_noop(), "must settle");
}

#[test]
fn lww_body_edit_against_a_metadata_only_edit_merges_without_a_copy() {
    let (_tmp, a, b) = two_devices();
    let id = add_note(&a, "shared", "base");
    a.sync();
    b.sync();
    b.book.store.refresh().unwrap();

    let mut metadata_edit = a.book.store.read_note(&id).unwrap();
    metadata_edit.summary = "summary from A".into();
    a.book.save_note(&metadata_edit).unwrap();
    let mut body_edit = b.book.store.read_note(&id).unwrap();
    body_edit.body = "body from B".into();
    b.book.save_note(&body_edit).unwrap();

    b.sync();
    let report = a.sync();
    assert!(
        report.merged.iter().any(|path| path.ends_with(".md")),
        "a sequential body edit merges: {report:?}"
    );
    assert_eq!(body_of(&a.book, &id), "body from B");
    assert_eq!(readable_notes(&a).len(), 1, "no spurious conflict copy");
}

#[test]
fn remote_sidecar_out_of_step_with_its_note_is_not_trusted() {
    let (_tmp, a, b) = two_devices();
    let id = add_note(&a, "shared", "base");
    a.sync();
    b.sync();
    b.book.store.refresh().unwrap();
    let sidecar_rel = sidecar_rel_path(&format!("{}.md", id.as_str())).unwrap();
    let stale_remote_sidecar = std::fs::read(a.remote.join(&sidecar_rel)).unwrap();

    for (device, body) in [(&a, "edit from A"), (&b, "edit from B")] {
        let mut note = device.book.store.read_note(&id).unwrap();
        note.body = body.into();
        device.book.save_note(&note).unwrap();
    }
    a.sync();
    // A torn upload: the remote note carries A's edit but its sidecar is the pre-edit one.
    std::fs::write(a.remote.join(&sidecar_rel), &stale_remote_sidecar).unwrap();

    b.sync();
    b.book.store.refresh().unwrap();
    let bodies: Vec<String> = readable_notes(&b).into_iter().map(|n| n.body).collect();
    assert!(
        bodies.iter().any(|body| body == "edit from A"),
        "A's edit, visible only in the remote note body, must not be dropped: {bodies:?}"
    );
    assert!(
        bodies.iter().any(|body| body == "edit from B"),
        "{bodies:?}"
    );
}

#[test]
fn conflict_copy_is_written_before_the_local_file_is_overwritten() {
    let (_tmp, a, b) = two_devices();
    let shared = "shared.txt";
    std::fs::write(a.book.root.join(shared), "base").unwrap();
    a.sync();
    b.sync();

    // Pick edits so B's local variant loses the deterministic hash comparison.
    let (local_b, remote_a) = (0..)
        .map(|n| (format!("edit from B {n}"), format!("edit from A {n}")))
        .find(|(local, remote)| {
            content_revision(local.as_bytes()) < content_revision(remote.as_bytes())
        })
        .unwrap();
    std::fs::write(a.book.root.join(shared), &remote_a).unwrap();
    a.sync();
    std::fs::write(b.book.root.join(shared), &local_b).unwrap();

    // Make B's conflict copy unwritable: a directory squats on its path.
    let copy_rel = conflict_copy::conflict_path(
        shared,
        &b.cfg.conflict_marker,
        &content_revision(local_b.as_bytes()),
    );
    std::fs::create_dir_all(b.book.root.join(&copy_rel).join("squatter")).unwrap();

    assert!(b.engine().sync().is_err(), "the copy cannot be written");
    assert_eq!(
        std::fs::read_to_string(b.book.root.join(shared)).unwrap(),
        local_b,
        "the local edit must not be overwritten before its conflict copy exists"
    );
}

// --- one side PIN-locked, the other plaintext ---

fn book_key() -> crate::pinlock::BookKey {
    crate::pinlock::BookKey::new([42u8; 32], "test0001".to_string())
}

const SENTINEL: &str = "SENTINEL-PLAINTEXT-MUST-NOT-SYNC";

fn remote_contains_sentinel(remote: &Path) -> bool {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(remote, &mut files);
    files
        .iter()
        .any(|path| String::from_utf8_lossy(&std::fs::read(path).unwrap()).contains(SENTINEL))
}

fn sync_trash_contains_sentinel(device: &Device) -> bool {
    std::fs::read_dir(crate::sync::sync_trash_dir(&device.book.root))
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            String::from_utf8_lossy(&std::fs::read(entry.path()).unwrap()).contains(SENTINEL)
        })
}

/// A and B share a plain note; A locks it while B writes plaintext containing [`SENTINEL`].
fn locked_on_a_plaintext_edit_on_b(
    a: &Device,
    b: &Device,
    sync_device: impl Fn(&Device),
) -> crate::id::NoteId {
    let id = add_note(a, "diary", "base");
    sync_device(a);
    sync_device(b);
    b.book.store.refresh().unwrap();

    let mut locked = a.book.store.read_note(&id).unwrap();
    crate::pinlock::encrypt_note(&mut locked, &book_key()).unwrap();
    a.book.save_note(&locked).unwrap();
    let mut plain = b.book.store.read_note(&id).unwrap();
    plain.body = format!("plaintext {SENTINEL}");
    b.book.save_note(&plain).unwrap();
    id
}

fn assert_locked_and_readable(device: &Device, id: &crate::id::NoteId) {
    device.book.store.refresh().unwrap();
    let note = device.book.store.read_note(id).unwrap();
    assert!(note.is_pin_locked(), "the locked side wins");
}

#[test]
fn plaintext_local_edit_loses_to_a_remote_lock_and_stays_device_local() {
    for human_readable in [true, false] {
        let (_tmp, a, b) = two_devices();
        let sync_device = |device: &Device| {
            let engine = if human_readable {
                device.human_readable_engine()
            } else {
                device.engine()
            };
            engine.sync().unwrap();
        };
        let id = locked_on_a_plaintext_edit_on_b(&a, &b, sync_device);

        sync_device(&a); // pushes the locked note
        sync_device(&b); // both changed: local plaintext vs remote lock

        assert!(
            !remote_contains_sentinel(&a.remote),
            "plaintext reached the remote"
        );
        assert_locked_and_readable(&b, &id);
        assert!(
            sync_trash_contains_sentinel(&b),
            "B's plaintext edit is kept in B's device-local sync trash"
        );
        sync_device(&a);
        assert_locked_and_readable(&a, &id);
        assert!(!remote_contains_sentinel(&a.remote));
    }
}

#[test]
fn local_lock_overwrites_a_remote_plaintext_edit_and_keeps_it_device_local() {
    for human_readable in [true, false] {
        let (_tmp, a, b) = two_devices();
        let sync_device = |device: &Device| {
            let engine = if human_readable {
                device.human_readable_engine()
            } else {
                device.engine()
            };
            engine.sync().unwrap();
        };
        let id = locked_on_a_plaintext_edit_on_b(&a, &b, sync_device);

        sync_device(&b); // B (unaware of the lock) pushes its plaintext edit
        sync_device(&a); // both changed: local lock vs remote plaintext

        assert_locked_and_readable(&a, &id);
        assert!(
            sync_trash_contains_sentinel(&a),
            "B's plaintext edit is kept in A's device-local sync trash"
        );
        assert!(
            !remote_contains_sentinel(&a.remote),
            "the lock replaced the remote plaintext and no plaintext copy was pushed"
        );
        sync_device(&b);
        assert_locked_and_readable(&b, &id);
    }
}

/// A conflict copy a pass publishes was in neither of its start-of-pass views; it must still be
/// remembered as synced, or any later local change to it (a PIN-lock scrub of a pack manifest
/// copy) reads as both sides changed and spawns a copy of the copy.
#[test]
fn a_conflict_copy_published_by_a_pass_is_remembered_as_synced() {
    let (_tmp, a, b) = two_devices();
    let rel = "_packs/garden-pack.json";
    let write = |device: &Device, text: &str| {
        let path = device.book.root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(&a, "{\"base\": true}");
    a.sync();
    b.sync();
    write(&a, "{\"side\": \"a\"}");
    write(&b, "{\"side\": \"b\"}");
    a.sync();

    let report = b.sync();

    assert_eq!(report.conflicted, vec![rel.to_string()]);
    let state = SyncState::load(&b.book.root, crate::sync::provider::LOCAL_FOLDER_ID).unwrap();
    let copies: Vec<String> = std::fs::read_dir(b.book.root.join("_packs"))
        .unwrap()
        .map(|entry| format!("_packs/{}", entry.unwrap().file_name().to_string_lossy()))
        .filter(|path| path != rel)
        .collect();
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert!(state.get(&copies[0]).is_some(), "{} forgotten", copies[0]);
}
