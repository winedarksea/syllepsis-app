//! The PIN-lock scrub of `_packs/` beyond the lock itself: the cleared hash keeps an unlocked
//! note from auto-updates, import never records one for a locked note, manifests synced back by
//! a device the lock had not reached are scrubbed after the pass, unknown fields survive, and an
//! unreadable pack file blocks neither git nor the lock's explanation.

use super::synced_manifest::{source_with_two_pack_versions, sync, two_devices};
use super::*;
use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
use crate::storage::layout;

/// Every `_packs/` file in `dir` as `(path, baseline of note_id)`; panics on a file that is not
/// a manifest naming the note.
fn baselines_in(
    dir: &std::path::Path,
    note_id: &str,
) -> Vec<(std::path::PathBuf, crate::app::pack_manifest::NoteBaseline)> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            let manifest: BookPackManifest =
                serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            let baseline = manifest.notes[note_id].clone();
            (path, baseline)
        })
        .collect()
}

fn assert_no_private_baseline_fields(dir: &std::path::Path, note_id: &str) {
    for (path, baseline) in baselines_in(dir, note_id) {
        assert!(
            baseline.base_crdt_snapshot_b64.is_empty()
                && baseline.base_tracked_content_sha256.is_empty(),
            "{} still holds a snapshot or hash",
            path.display()
        );
    }
}

#[test]
fn import_never_keeps_a_hash_for_a_locked_note_and_an_unlocked_one_is_not_silently_overwritten() {
    let (_source_dir, note_id, pack_v1, pack_v2) = source_with_two_pack_versions();
    let (_d, target) = book();
    let options = selected_options(&note_id);
    import_pack(&target, &pack_v1, &options).unwrap();
    let hash_before_lock = pack_manifest(&target).notes[&note_id]
        .base_tracked_content_sha256
        .clone();
    let key = set_book_pin(&target, "1234", None).unwrap();
    set_note_pin_locked(&target, &note_id, true, &key).unwrap();
    // A baseline captured elsewhere before the lock reached this device (synced in unscrubbed).
    let mut stale = pack_manifest(&target);
    stale
        .notes
        .get_mut(&note_id)
        .unwrap()
        .base_tracked_content_sha256 = hash_before_lock;
    stale.save(&target.root).unwrap();

    import_pack(&target, &pack_v2, &options).unwrap();

    assert!(pack_manifest(&target).notes[&note_id]
        .base_tracked_content_sha256
        .is_empty());
    set_note_pin_locked(&target, &note_id, false, &key).unwrap();
    assert_eq!(
        note_import_status(&target, "garden-pack", &note_id).unwrap(),
        ImportStatus::LocallyModified,
        "a cleared hash proves nothing: explicit choice, default Skip"
    );
    import_pack(&target, &pack_v2, &options).unwrap();
    assert_eq!(get_note(&target, &note_id).unwrap().body, "v1 body");
}

/// The second device imported (and edits its manifest) before the first device's lock reaches
/// it: its stale baseline goes up as a conflict copy and comes back to the locking device. The
/// post-pass scrub clears it on both devices, and the next passes leave the remote clean too.
#[test]
fn a_stale_manifest_synced_in_after_a_lock_is_scrubbed_after_the_pass() {
    let (_source_dir, note_id, pack_v1, _pack_v2) = source_with_two_pack_versions();
    let devices = two_devices();
    import_pack(&devices.first, &pack_v1, &selected_options(&note_id)).unwrap();
    sync(&devices.first, &devices.remote);
    sync(&devices.second, &devices.remote);
    let key = set_book_pin(&devices.first, "1234", None).unwrap();
    set_note_pin_locked(&devices.first, &note_id, true, &key).unwrap();
    sync(&devices.first, &devices.remote);
    let mut stale = pack_manifest(&devices.second);
    stale.imported_at = "2026-01-01T00:00:00+00:00".into();
    stale.save(&devices.second.root).unwrap();

    sync(&devices.second, &devices.remote);
    let remote_packs = devices.remote.join(layout::PACKS_DIR);
    assert!(
        baselines_in(&remote_packs, &note_id)
            .iter()
            .any(|(_, baseline)| !baseline.base_tracked_content_sha256.is_empty()),
        "fixture: the second device pushed its stale baseline"
    );
    assert_no_private_baseline_fields(&layout::packs_dir(&devices.second.root), &note_id);
    sync(&devices.first, &devices.remote);
    assert_no_private_baseline_fields(&layout::packs_dir(&devices.first.root), &note_id);

    sync(&devices.second, &devices.remote);
    sync(&devices.first, &devices.remote);
    assert_no_private_baseline_fields(&remote_packs, &note_id);
}

#[test]
fn the_lock_scrub_keeps_fields_a_newer_version_wrote() {
    let (_source_dir, note_id, pack_v1, _pack_v2) = source_with_two_pack_versions();
    let (_d, target) = book();
    import_pack(&target, &pack_v1, &selected_options(&note_id)).unwrap();
    let manifest_path = layout::pack_manifest_path(&target.root, "garden-pack").unwrap();
    let mut raw: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&manifest_path).unwrap()).unwrap();
    raw["future_manifest_field"] = serde_json::json!({"kept": true});
    raw["notes"][&note_id]["future_baseline_field"] = serde_json::json!(7);
    std::fs::write(&manifest_path, serde_json::to_vec(&raw).unwrap()).unwrap();
    let key = set_book_pin(&target, "1234", None).unwrap();

    set_note_pin_locked(&target, &note_id, true, &key).unwrap();

    let scrubbed: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&manifest_path).unwrap()).unwrap();
    assert_eq!(
        scrubbed["future_manifest_field"],
        serde_json::json!({"kept": true})
    );
    assert_eq!(
        scrubbed["notes"][&note_id]["future_baseline_field"],
        serde_json::json!(7)
    );
    assert_eq!(
        scrubbed["notes"][&note_id]["base_tracked_content_sha256"],
        ""
    );
}

/// A file the OS will not let us read (a permission problem, a cloud placeholder) is withheld
/// from git like an unparseable one, and a lock refuses over it with a message saying where it
/// is and what deleting it costs.
#[cfg(unix)]
#[test]
fn an_unreadable_pack_file_is_withheld_from_git_and_refuses_the_lock_clearly() {
    use std::os::unix::fs::PermissionsExt;
    let (_source_dir, note_id, pack_v1, _pack_v2) = source_with_two_pack_versions();
    let (_d, target) = book();
    import_pack(&target, &pack_v1, &selected_options(&note_id)).unwrap();
    let unreadable = target.root.join("_packs/placeholder-pack.json");
    std::fs::write(&unreadable, b"{}").unwrap();
    std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&unreadable).is_ok() {
        return; // running as root: permissions cannot make the file unreadable
    }

    let excluded = crate::app::git::privacy::refresh_private_gitignore(&target)
        .unwrap()
        .excluded_paths;
    let key = set_book_pin(&target, "1234", None).unwrap();
    let refused = set_note_pin_locked(&target, &note_id, true, &key)
        .unwrap_err()
        .to_string();
    std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o644)).unwrap();

    assert!(
        excluded.contains(&"_packs/placeholder-pack.json".to_string()),
        "{excluded:?}"
    );
    for expected in [
        unreadable.display().to_string(),
        "other synced devices".to_string(),
        "default Skip".to_string(),
        "hidden in the app".to_string(),
    ] {
        assert!(
            refused.contains(&expected),
            "missing {expected:?}: {refused}"
        );
    }
    let stored = target
        .store
        .read_note(&NoteId::parse(&note_id).unwrap())
        .unwrap();
    assert!(!stored.is_pin_locked(), "nothing was locked");
}
