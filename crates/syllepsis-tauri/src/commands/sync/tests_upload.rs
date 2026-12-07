use super::*;
use std::sync::Mutex;
use syllepsis_core::sync::DeletionOverride;

fn pass_target(provider: &str, book_id: &str, book_root: &Path) -> CloudSyncPassTarget {
    CloudSyncPassTarget {
        book_id: book_id.into(),
        book_root: book_root.into(),
        provider: provider.into(),
    }
}

#[test]
fn background_sync_while_another_pass_runs_reports_already_running_not_success() {
    let state = AppState::new();
    let _running_sync_pass = state.sync_lock.lock().unwrap();
    let result = upload_book_to_cloud_inner(
        &state,
        &pass_target("google_drive", "book-1", Path::new("/no-such-book")),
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
        &pass_target("google_drive", "book-1", Path::new("/no-such-book")),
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
        &pass_target(
            "google_drive",
            "a-book-that-was-closed",
            Path::new("/no-such-book"),
        ),
        SyncPassTrigger::UserInitiated,
        DeletionOverride::None,
    );
    assert_eq!(
        result.unwrap_err().message(),
        Some(OPEN_BOOK_CHANGED_BEFORE_SYNC_ERROR)
    );
}

/// Same book id, different folder (another copy of the notebook opened in the meantime): the
/// target is the book root too, so the pass is not run against the copy.
#[test]
fn a_pass_for_another_copy_of_the_same_notebook_is_not_run() {
    let state = AppState::new();
    let temp = tempfile::tempdir().unwrap();
    let book = Book::create(temp.path().join("copy"), "Copy").unwrap();
    let target = pass_target(
        "google_drive",
        &book.metadata.book_id,
        &temp.path().join("original"),
    );
    *state.book.lock().unwrap() = Some(book);
    let result = upload_book_to_cloud_inner(
        &state,
        &target,
        SyncPassTrigger::UserInitiated,
        DeletionOverride::None,
    );
    assert_eq!(
        result.unwrap_err().message(),
        Some(OPEN_BOOK_CHANGED_BEFORE_SYNC_ERROR)
    );
}

/// The background target is book id, root and active provider from one lock; a background pass
/// whose provider is no longer the book's active one is not run.
#[test]
fn a_background_pass_runs_only_for_the_provider_still_active_for_its_book() {
    let state = AppState::new();
    let temp = tempfile::tempdir().unwrap();
    let book = Book::create(temp.path().join("open"), "Open").unwrap();
    let book_root = book.root.clone();
    let book_id = book.metadata.book_id.clone();
    *state.book.lock().unwrap() = Some(book);
    save_active_cloud_provider_for_book_root(&book_root, Some("dropbox")).unwrap();
    let target = open_book_target_for_active_provider(&state)
        .unwrap()
        .unwrap();
    assert_eq!(target, pass_target("dropbox", &book_id, &book_root));

    save_active_cloud_provider_for_book_root(&book_root, Some("onedrive")).unwrap();
    let result = upload_book_to_cloud_inner(
        &state,
        &target,
        SyncPassTrigger::Background,
        DeletionOverride::None,
    );
    assert_eq!(
        result.unwrap_err().message(),
        Some(ACTIVE_PROVIDER_CHANGED_BEFORE_SYNC_ERROR)
    );
}

/// A refusal stays queryable for the open book until a pass succeeds, so Settings can show it
/// after the dialog was cancelled and repeats were deduplicated.
#[test]
fn a_pending_refusal_is_listed_for_its_open_book_until_a_pass_succeeds() {
    let state = AppState::new();
    let temp = tempfile::tempdir().unwrap();
    let mut book = Book::create(temp.path().join("open"), "Open").unwrap();
    let refusal = sample_refusal();
    book.metadata.book_id = refusal.book_id.clone();
    assert!(pending_refusals_of_open_book(&state).is_empty());
    *state.book.lock().unwrap() = Some(book);
    let refused: Result<(), SyncPassFailure> =
        Err(SyncPassFailure::MassDeletionRefused(refusal.clone()));
    note_pass_outcome_for_pending_refusals(&state, &refusal.provider, &refusal.book_id, &refused);
    note_pass_outcome_for_pending_refusals(&state, &refusal.provider, &refusal.book_id, &refused);
    assert_eq!(
        pending_refusals_of_open_book(&state),
        vec![*refusal.clone()]
    );
    note_pass_outcome_for_pending_refusals(&state, &refusal.provider, &refusal.book_id, &Ok(()));
    assert!(pending_refusals_of_open_book(&state).is_empty());
}

#[test]
fn background_refusals_are_shown_once_per_fingerprint_until_a_pass_succeeds() {
    let state = AppState::new();
    let refused: Result<(), SyncPassFailure> =
        Err(SyncPassFailure::MassDeletionRefused(sample_refusal()));
    assert!(note_pass_outcome_for_pending_refusals(
        &state,
        "google_drive",
        "book-1",
        &refused
    ));
    assert!(!note_pass_outcome_for_pending_refusals(
        &state,
        "google_drive",
        "book-1",
        &refused
    ));
    let offline: Result<(), SyncPassFailure> = Err("offline".to_string().into());
    assert!(!note_pass_outcome_for_pending_refusals(
        &state,
        "google_drive",
        "book-1",
        &offline
    ));
    assert!(!note_pass_outcome_for_pending_refusals(
        &state,
        "google_drive",
        "book-1",
        &refused
    ));
    note_pass_outcome_for_pending_refusals(&state, "google_drive", "book-1", &Ok(()));
    assert!(note_pass_outcome_for_pending_refusals(
        &state,
        "google_drive",
        "book-1",
        &refused
    ));
}
