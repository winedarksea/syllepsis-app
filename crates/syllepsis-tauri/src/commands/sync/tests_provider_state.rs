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
        sync_dir.join(ACTIVE_CLOUD_PROVIDER_FILE),
        br#"{"provider":"onedrive"}"#,
    )
    .unwrap();

    let providers = cloud_providers_with_sync_state_for_book(temp.path());

    assert_eq!(providers, vec!["dropbox", "google_drive", "onedrive"]);
}

#[test]
fn truncated_active_provider_marker_is_treated_as_absent() {
    let temp = tempdir().unwrap();
    let sync_dir = layout::sync_dir(temp.path());
    create_dir_all(&sync_dir).unwrap();
    write(sync_dir.join(ACTIVE_CLOUD_PROVIDER_FILE), b"{\"provi").unwrap();
    write(sync_dir.join("state-google_drive.json"), b"{}").unwrap();

    assert_eq!(
        active_cloud_provider_for_book_root(temp.path())
            .unwrap()
            .as_deref(),
        Some("google_drive"),
        "falls back to the absent-file inference and rewrites the marker"
    );
    assert!(
        std::fs::read_to_string(sync_dir.join(ACTIVE_CLOUD_PROVIDER_FILE))
            .unwrap()
            .contains("google_drive")
    );
}

#[test]
fn truncated_connection_markers_file_is_treated_as_absent_and_rewritten() {
    let temp = tempdir().unwrap();
    let path = temp.path().join(CLOUD_SYNC_CONNECTION_MARKERS_FILE);
    write(&path, b"{\"providers\": [\"goo").unwrap();

    assert!(load_cloud_sync_connection_markers_from_path(&path).is_empty());

    save_cloud_sync_connection_markers_to_path(&path, BTreeSet::from(["dropbox".to_string()]))
        .unwrap();
    assert_eq!(
        load_cloud_sync_connection_markers_from_path(&path),
        BTreeSet::from(["dropbox".to_string()])
    );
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
