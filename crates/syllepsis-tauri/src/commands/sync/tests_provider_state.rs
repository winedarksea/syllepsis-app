use super::*;
use std::fs::{create_dir_all, write};
use tempfile::tempdir;

#[test]
fn managed_cloud_provider_discovery_reads_state_files() {
    let temp = tempdir().unwrap();
    let sync_dir = layout::sync_dir(temp.path());
    create_dir_all(&sync_dir).unwrap();
    write(sync_dir.join("managed-cloud-google_drive.json"), b"{}").unwrap();
    write(sync_dir.join("managed-cloud-dropbox.json"), b"{}").unwrap();
    write(sync_dir.join("managed-cloud-dropbox.json.bak"), b"{}").unwrap();
    write(sync_dir.join("activity.jsonl"), b"{}").unwrap();

    let providers = managed_cloud_state_providers_for_book(temp.path());

    assert_eq!(providers, vec!["dropbox", "google_drive"]);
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
