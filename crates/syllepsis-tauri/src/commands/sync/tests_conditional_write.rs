use super::conditional_write::*;
use super::*;
use opendal::raw::Timestamp;
use opendal::{EntryMode, ErrorKind, Metadata};
use syllepsis_core::sync::{PutReceipt, RemoteFingerprint, SyncState};

const DRIVE: RemoteFingerprintPolicy = RemoteFingerprintPolicy::SizeAndModified;

fn listed_metadata() -> Metadata {
    Metadata::new(EntryMode::FILE)
        .with_content_length(12)
        .with_etag("\"etag-1\"".to_string())
        .with_last_modified("2026-11-30T10:00:00.123Z".parse::<Timestamp>().unwrap())
}

#[test]
fn fingerprint_keeps_only_what_each_services_lister_reports() {
    let modified = Some("2026-11-30T10:00:00.123Z".parse().unwrap());
    for provider in ["google_drive", "dropbox"] {
        assert_eq!(
            RemoteFingerprintPolicy::for_provider(provider)
                .unwrap()
                .project(&listed_metadata()),
            RemoteFingerprint {
                size: 12,
                modified,
                etag: None
            },
            "{provider}: its lister reports no etag, so a receipt's etag must not count"
        );
    }
    assert_eq!(
        RemoteFingerprintPolicy::for_provider("onedrive")
            .unwrap()
            .project(&listed_metadata()),
        RemoteFingerprint {
            size: 12,
            modified,
            etag: Some("\"etag-1\"".to_string())
        }
    );
}

#[test]
fn onedrive_condition_not_match_means_the_remote_changed() {
    let refused = conditional_write_result(
        "a.md",
        Err(opendal::Error::new(
            ErrorKind::ConditionNotMatch,
            "412 Precondition Failed",
        )),
    );
    assert!(matches!(refused, Ok(None)));
    let failed = conditional_write_result(
        "a.md",
        Err(opendal::Error::new(ErrorKind::Unexpected, "500")),
    );
    assert!(failed.is_err(), "other failures stay errors");
    assert!(matches!(
        conditional_write_result("a.md", Ok(listed_metadata())),
        Ok(Some(_))
    ));
}

/// The in-memory service's lister reports no metadata at all, so these tests take the
/// expectation from a stat, the way a real lister reports it.
fn stat_expectation(op: &opendal::blocking::Operator, path: &str) -> RemoteExpectation {
    match current_remote_fingerprint(op, DRIVE, path).unwrap() {
        Some(fingerprint) => RemoteExpectation::Listed(fingerprint),
        None => RemoteExpectation::Absent,
    }
}

#[test]
fn a_change_between_listing_and_put_is_refused() {
    let op = in_memory_blocking_operator_for_tests();
    op.write("a.md", b"listed".to_vec()).unwrap();
    let listed = stat_expectation(&op, "a.md");
    op.write("a.md", b"rewritten by another device".to_vec())
        .unwrap();

    let outcome = put_if_remote_unchanged(&op, DRIVE, "a.md", b"ours", &listed).unwrap();

    assert_eq!(outcome, PutOutcome::RemoteChangedSinceListing);
    assert_eq!(
        op.read("a.md").unwrap().to_vec(),
        b"rewritten by another device"
    );
    assert_eq!(
        delete_if_remote_unchanged(&op, DRIVE, "a.md", &listed).unwrap(),
        DeleteOutcome::RemoteChangedSinceListing
    );
    assert!(op.exists("a.md").unwrap());
}

#[test]
fn a_create_is_refused_when_the_path_appeared_since_listing() {
    let op = in_memory_blocking_operator_for_tests();
    op.write("new.md", b"someone else's".to_vec()).unwrap();
    assert_eq!(
        put_if_remote_unchanged(&op, DRIVE, "new.md", b"ours", &RemoteExpectation::Absent).unwrap(),
        PutOutcome::RemoteChangedSinceListing
    );
}

#[test]
fn unknown_providers_have_no_fingerprint_policy() {
    assert!(RemoteFingerprintPolicy::for_provider("memory").is_err());
}

#[test]
fn onedrive_if_match_is_used_only_for_simple_uploads() {
    let policy = RemoteFingerprintPolicy::for_provider("onedrive").unwrap();
    let listed = RemoteExpectation::Listed(policy.project(&listed_metadata()));
    assert_eq!(
        policy.server_side_precondition(&listed, ONEDRIVE_SIMPLE_UPLOAD_MAX_BYTES),
        Some("\"etag-1\"".to_string())
    );
    assert_eq!(
        policy.server_side_precondition(&listed, ONEDRIVE_SIMPLE_UPLOAD_MAX_BYTES + 1),
        None,
        "a chunked upload commits without If-Match: it must be stat-compared instead"
    );
    assert_eq!(DRIVE.server_side_precondition(&listed, 1), None);
}

#[test]
fn only_a_write_response_tied_to_our_bytes_yields_a_receipt_fingerprint() {
    let onedrive = RemoteFingerprintPolicy::for_provider("onedrive").unwrap();
    assert_eq!(
        onedrive.receipt_fingerprint(&listed_metadata()),
        Some(onedrive.project(&listed_metadata()))
    );
    assert_eq!(onedrive.receipt_fingerprint(&Metadata::default()), None);
    assert_eq!(DRIVE.receipt_fingerprint(&listed_metadata()), None);
}

#[test]
fn an_unchanged_file_is_written_with_a_receipt_that_claims_no_fingerprint() {
    let op = in_memory_blocking_operator_for_tests();
    op.write("a.md", b"listed".to_vec()).unwrap();
    let listed = stat_expectation(&op, "a.md");

    let outcome = put_if_remote_unchanged(&op, DRIVE, "a.md", b"ours!", &listed).unwrap();

    // A stat now could report another writer's version; the engine learns it next pass instead.
    assert_eq!(
        outcome,
        PutOutcome::Written(PutReceipt {
            revision: content_revision(b"ours!"),
            remote_fingerprint: None,
        })
    );
    assert_eq!(op.read("a.md").unwrap().to_vec(), b"ours!");
    let now = stat_expectation(&op, "a.md");
    assert_eq!(
        delete_if_remote_unchanged(&op, DRIVE, "a.md", &now).unwrap(),
        DeleteOutcome::Deleted
    );
    assert!(!op.exists("a.md").unwrap());
}

#[test]
fn listing_reports_a_corrupt_index_fragment_instead_of_dropping_it() {
    let provider = OpenDalSyncProvider {
        provider: "google_drive".to_string(),
        op: in_memory_blocking_operator_for_tests(),
    };
    provider
        .op
        .write("_sync_index/index-alice-a1.json", b"{ truncated".to_vec())
        .unwrap();
    provider.op.write("note.md", b"body".to_vec()).unwrap();
    let state = SyncState::default();

    let listing = provider
        .list(&RemoteListingRequest {
            book_id: "book-1",
            synced_state: &state,
            folder_racy_mtime_window: std::time::Duration::from_millis(
                syllepsis_core::config::SyncConfig::default()
                    .folder_listing_racy_mtime_window_milliseconds,
            ),
            include_embedding_sidecars: true,
        })
        .unwrap();

    assert_eq!(listing.entries.len(), 1);
    assert_eq!(listing.entries[0].path, "note.md");
    assert_eq!(listing.entries[0].revision, content_revision(b"body"));
    assert_eq!(listing.unreadable_index_fragments.len(), 1);
    assert_eq!(
        listing.unreadable_index_fragments[0].path,
        "_sync_index/index-alice-a1.json"
    );
}
