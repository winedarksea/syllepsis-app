use super::*;
use std::sync::Mutex;
use syllepsis_core::sync::DeletionOverride;

#[test]
fn background_sync_while_another_pass_runs_reports_already_running_not_success() {
    let state = AppState::new();
    let _running_sync_pass = state.sync_lock.lock().unwrap();
    let result = upload_book_to_cloud_inner(
        &state,
        "google_drive",
        "book-1",
        SyncPassTrigger::Background,
        DeletionOverride::None,
    );
    assert_eq!(
        result.unwrap_err().message(),
        Some(SYNC_ALREADY_RUNNING_ERROR)
    );
}

#[test]
fn user_initiated_sync_waits_for_the_running_pass_then_runs() {
    let state = AppState::new();
    let sync_lock = Arc::clone(&state.sync_lock);
    let (pass_started_sender, pass_started) = std::sync::mpsc::channel();
    let running_pass = thread::spawn(move || {
        let _guard = sync_lock.lock().unwrap();
        pass_started_sender.send(()).unwrap();
        thread::sleep(Duration::from_millis(300));
    });
    pass_started.recv().unwrap();

    // After the running pass releases the lock, this pass actually runs and reaches the book
    // check (no book is open in this test) instead of returning an empty "success" report.
    let result = upload_book_to_cloud_inner(
        &state,
        "google_drive",
        "book-1",
        SyncPassTrigger::UserInitiated,
        DeletionOverride::None,
    );
    assert_eq!(result.unwrap_err().message(), Some("no book is open"));
    running_pass.join().unwrap();
}

#[test]
fn acquire_sync_lock_gives_up_after_its_wait_limit() {
    let sync_lock = Mutex::new(());
    let _running_sync_pass = sync_lock.lock().unwrap();
    let started = Instant::now();
    let result = acquire_sync_lock(&sync_lock, Duration::from_millis(150));
    assert_eq!(result.unwrap_err(), SYNC_ALREADY_RUNNING_ERROR);
    assert!(started.elapsed() >= Duration::from_millis(150));
}

#[test]
fn acquire_sync_lock_recovers_a_poisoned_lock() {
    let sync_lock = Arc::new(Mutex::new(()));
    let poisoner = Arc::clone(&sync_lock);
    let _ = thread::spawn(move || {
        let _guard = poisoner.lock().unwrap();
        panic!("simulated panic inside a sync pass");
    })
    .join();
    assert!(sync_lock.is_poisoned());
    assert!(acquire_sync_lock(&sync_lock, Duration::ZERO).is_ok());
}

fn sample_refusal() -> Box<syllepsis_core::sync::MassDeletionRefusal> {
    use syllepsis_core::sync::{MassDeletionDirection, MassDeletionReason};
    let mut refusal = syllepsis_core::sync::MassDeletionRefusal {
        book_id: "book-1".into(),
        provider: "google_drive".into(),
        resolved_remote_root: "/Syllepsis/book-1/".into(),
        refused_directions: vec![syllepsis_core::sync::RefusedDeletionDirection {
            direction: MassDeletionDirection::Remote,
            reason: MassDeletionReason::ExceedsDeletionLimit,
        }],
        local_deletion_paths: vec!["d.md".into()],
        remote_deletion_paths: vec!["a.md".into(), "b.md".into(), "c.md".into()],
        local_deletion_count: 1,
        remote_deletion_count: 3,
        local_syncable_file_count: 10,
        remote_syncable_file_count: 4,
        refusal_fingerprint: String::new(),
    };
    refusal.refusal_fingerprint = syllepsis_core::sync::refusal_fingerprint(&refusal);
    Box::new(refusal)
}

#[test]
fn a_refused_pass_reaches_the_ui_as_both_a_message_and_a_structured_refusal() {
    let refusal = sample_refusal();
    let payload = CloudSyncFinished::from_pass_result(
        "google_drive",
        Some("book-1".into()),
        Err(SyncPassFailure::MassDeletionRefused(refusal.clone())),
    );
    let json = serde_json::to_value(&payload).unwrap();
    assert!(json["error"]
        .as_str()
        .unwrap()
        .contains("refusing to delete"));
    assert_eq!(json["book_id"], "book-1");
    assert_eq!(
        json["mass_deletion_refusal"]["refused_directions"][0]["direction"],
        "remote"
    );
    assert_eq!(
        json["mass_deletion_refusal"]["refusal_fingerprint"],
        refusal.refusal_fingerprint
    );

    let plain = CloudSyncFinished::from_pass_result(
        "google_drive",
        None,
        Err("offline".to_string().into()),
    );
    let json = serde_json::to_value(&plain).unwrap();
    assert_eq!(json["error"], "offline");
    assert!(json["book_id"].is_null());
    assert!(json.get("mass_deletion_refusal").is_none());
}

#[test]
fn a_changed_sync_folder_with_files_reaches_the_user_as_a_message() {
    let failure = SyncPassFailure::from(
        syllepsis_core::CoreError::SyncFolderChangedWithExistingFiles {
            previous_remote_root: "/Syllepsis/Old-1/".to_string(),
            new_remote_root: "/Syllepsis/New-2/".to_string(),
            remote_file_count: 4,
        },
    );
    let detail = failure.message().expect("shown as a plain message");
    for expected in [
        "/Syllepsis/Old-1/",
        "/Syllepsis/New-2/",
        "Forget sync state",
    ] {
        assert!(detail.contains(expected), "{detail}");
    }
}

#[test]
fn sync_pass_failure_is_tagged_by_kind_with_its_detail() {
    let message = serde_json::to_value(SyncPassFailure::from("offline".to_string())).unwrap();
    assert_eq!(
        message,
        serde_json::json!({"kind": "message", "detail": "offline"})
    );
    let refused = serde_json::to_value(SyncPassFailure::from(
        syllepsis_core::CoreError::MassDeletionRefused(sample_refusal()),
    ))
    .unwrap();
    assert_eq!(refused["kind"], "mass_deletion_refused");
    assert_eq!(
        refused["detail"]["refused_directions"][0]["reason"],
        "exceeds_deletion_limit"
    );
    assert_eq!(
        refused["detail"]["remote_deletion_paths"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(refused["detail"]["local_deletion_paths"][0], "d.md");
}

#[test]
fn a_pass_for_a_notebook_that_is_no_longer_open_is_not_run() {
    let state = AppState::new();
    let temp = tempfile::tempdir().unwrap();
    let book = Book::create(temp.path().join("open"), "Open").unwrap();
    *state.book.lock().unwrap() = Some(book);
    let result = upload_book_to_cloud_inner(
        &state,
        "google_drive",
        "a-book-that-was-closed",
        SyncPassTrigger::UserInitiated,
        DeletionOverride::None,
    );
    assert_eq!(
        result.unwrap_err().message(),
        Some(OPEN_BOOK_CHANGED_BEFORE_SYNC_ERROR)
    );
}

#[test]
fn background_refusals_are_shown_once_per_fingerprint_until_a_pass_succeeds() {
    let state = AppState::new();
    let refused: Result<(), SyncPassFailure> =
        Err(SyncPassFailure::MassDeletionRefused(sample_refusal()));
    assert!(note_pass_outcome_for_refusal_dedupe(
        &state,
        "google_drive",
        "book-1",
        &refused
    ));
    assert!(!note_pass_outcome_for_refusal_dedupe(
        &state,
        "google_drive",
        "book-1",
        &refused
    ));
    let offline: Result<(), SyncPassFailure> = Err("offline".to_string().into());
    assert!(!note_pass_outcome_for_refusal_dedupe(
        &state,
        "google_drive",
        "book-1",
        &offline
    ));
    assert!(!note_pass_outcome_for_refusal_dedupe(
        &state,
        "google_drive",
        "book-1",
        &refused
    ));
    note_pass_outcome_for_refusal_dedupe(&state, "google_drive", "book-1", &Ok(()));
    assert!(note_pass_outcome_for_refusal_dedupe(
        &state,
        "google_drive",
        "book-1",
        &refused
    ));
}
