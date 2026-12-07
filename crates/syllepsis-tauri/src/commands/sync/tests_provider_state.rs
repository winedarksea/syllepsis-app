use super::*;
use std::fs::{create_dir_all, write};
use tempfile::tempdir;

#[test]
fn cloud_provider_discovery_reads_both_state_layouts_and_the_active_marker() {
    let temp = tempdir().unwrap();
    let sync_dir = layout::sync_dir(temp.path());
    create_dir_all(&sync_dir).unwrap();
    write(sync_dir.join("managed-cloud-dropbox.json"), b"{}").unwrap();
    write(sync_dir.join("managed-cloud-dropbox.json.bak"), b"{}").unwrap();
    write(sync_dir.join("state-google_drive.json"), b"{}").unwrap();
    write(sync_dir.join("state-not_a_provider.json"), b"{}").unwrap();
    write(sync_dir.join("activity.jsonl"), b"{}").unwrap();
    write(
        sync_dir.join(syllepsis_core::sync::CLOUD_PROVIDER_MARKER_FILE),
        br#"{"provider":"onedrive"}"#,
    )
    .unwrap();

    let providers = cloud_providers_with_sync_state_for_book(temp.path()).unwrap();

    assert_eq!(providers, vec!["dropbox", "google_drive", "onedrive"]);
}

#[test]
fn truncated_active_provider_marker_is_treated_as_absent() {
    let temp = tempdir().unwrap();
    let sync_dir = layout::sync_dir(temp.path());
    create_dir_all(&sync_dir).unwrap();
    write(
        sync_dir.join(syllepsis_core::sync::CLOUD_PROVIDER_MARKER_FILE),
        b"{\"provi",
    )
    .unwrap();
    write(sync_dir.join("state-google_drive.json"), b"{}").unwrap();

    assert_eq!(
        active_cloud_provider_for_book_root(temp.path())
            .unwrap()
            .as_deref(),
        Some("google_drive"),
        "falls back to the absent-file inference and rewrites the marker"
    );
    assert!(std::fs::read_to_string(
        sync_dir.join(syllepsis_core::sync::CLOUD_PROVIDER_MARKER_FILE)
    )
    .unwrap()
    .contains("google_drive"));
}

#[test]
fn truncated_connection_markers_file_is_treated_as_absent_and_rewritten() {
    let temp = tempdir().unwrap();
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    write(&path, b"{\"providers\": [\"goo").unwrap();

    assert!(load_cloud_sync_connection_markers_from_path(&path)
        .unwrap()
        .is_empty());

    mark_cloud_sync_provider_connected_at_path(&path, "dropbox", true).unwrap();
    assert_eq!(
        load_cloud_sync_connection_markers_from_path(&path).unwrap(),
        BTreeSet::from(["dropbox".to_string()])
    );
}

/// Read permission removed: the file exists and is intact, it just cannot be read right now (the
/// same class as a Windows sharing violation). Reconnecting one provider must not drop the others.
#[cfg(unix)]
#[test]
fn unreadable_connection_markers_file_refuses_to_reconnect_instead_of_overwriting() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempdir().unwrap();
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    let both = BTreeSet::from(["dropbox".to_string(), "google_drive".to_string()]);
    save_cloud_sync_connection_markers_to_path(&path, both.clone()).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();

    let reconnect = mark_cloud_sync_provider_connected_at_path(&path, "dropbox", true);
    let load = load_cloud_sync_connection_markers_from_path(&path);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();

    assert!(reconnect.is_err(), "{reconnect:?}");
    assert!(load.is_err(), "{load:?}");
    assert_eq!(
        load_cloud_sync_connection_markers_from_path(&path).unwrap(),
        both
    );
}

#[cfg(unix)]
#[test]
fn unreadable_active_provider_marker_is_an_error_not_a_reinference() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempdir().unwrap();
    save_active_cloud_provider_for_book_root(temp.path(), Some("dropbox")).unwrap();
    let sync_dir = layout::sync_dir(temp.path());
    write(sync_dir.join("state-google_drive.json"), b"{}").unwrap();
    let marker = sync_dir.join(syllepsis_core::sync::CLOUD_PROVIDER_MARKER_FILE);
    std::fs::set_permissions(&marker, std::fs::Permissions::from_mode(0o000)).unwrap();

    let active = active_cloud_provider_for_book_root(temp.path());
    std::fs::set_permissions(&marker, std::fs::Permissions::from_mode(0o600)).unwrap();

    assert!(active.is_err(), "{active:?}");
    assert!(std::fs::read_to_string(&marker)
        .unwrap()
        .contains("dropbox"));
}

#[test]
fn active_cloud_provider_marker_round_trips() {
    let temp = tempdir().unwrap();

    assert_eq!(
        active_cloud_provider_for_book_root(temp.path()).unwrap(),
        None
    );
    save_active_cloud_provider_for_book_root(temp.path(), Some("google_drive")).unwrap();
    assert_eq!(
        active_cloud_provider_for_book_root(temp.path())
            .unwrap()
            .as_deref(),
        Some("google_drive")
    );
    save_active_cloud_provider_for_book_root(temp.path(), None).unwrap();
    assert_eq!(
        active_cloud_provider_for_book_root(temp.path()).unwrap(),
        None
    );
}

#[test]
fn missing_active_marker_infers_single_known_cloud_provider() {
    let temp = tempdir().unwrap();
    let sync_dir = layout::sync_dir(temp.path());
    create_dir_all(&sync_dir).unwrap();
    write(sync_dir.join("state-google_drive.json"), b"{}").unwrap();

    assert_eq!(
        active_cloud_provider_for_book_root(temp.path())
            .unwrap()
            .as_deref(),
        Some("google_drive")
    );
    assert_eq!(
        active_cloud_provider_for_book_root(temp.path())
            .unwrap()
            .as_deref(),
        Some("google_drive")
    );
}

#[test]
fn missing_active_marker_does_not_guess_between_multiple_cloud_providers() {
    let temp = tempdir().unwrap();
    let sync_dir = layout::sync_dir(temp.path());
    create_dir_all(&sync_dir).unwrap();
    write(sync_dir.join("state-google_drive.json"), b"{}").unwrap();
    write(sync_dir.join("state-dropbox.json"), b"{}").unwrap();

    assert_eq!(
        active_cloud_provider_for_book_root(temp.path()).unwrap(),
        None
    );
}

#[test]
fn switching_the_active_provider_keeps_saved_remote_roots() {
    let temp = tempdir().unwrap();
    syllepsis_core::sync::save_cloud_remote_root(temp.path(), "dropbox", "/Syllepsis/a-1/")
        .unwrap();
    save_active_cloud_provider_for_book_root(temp.path(), Some("dropbox")).unwrap();
    save_active_cloud_provider_for_book_root(temp.path(), None).unwrap();

    assert_eq!(
        active_cloud_provider_for_book_root(temp.path()).unwrap(),
        None
    );
    assert_eq!(
        syllepsis_core::sync::saved_cloud_remote_root(temp.path(), "dropbox")
            .unwrap()
            .as_deref(),
        Some("/Syllepsis/a-1/")
    );
}
