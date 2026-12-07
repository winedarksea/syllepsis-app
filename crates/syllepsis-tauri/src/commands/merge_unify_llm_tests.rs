//! AI unify jobs: cancel, the job's book binding, and the PIN-session rule on the cloud send.

use std::time::SystemTime;

use syllepsis_core::app::commands::{create_note, update_note};
use syllepsis_core::app::dto::NoteDto;
use syllepsis_core::app::pinlock as app_pinlock;
use syllepsis_core::model::ObjectType;
use syllepsis_core::storage::Book;

use super::*;

fn job(status: QueuedLlmJobStatus) -> MergeUnifyJobResult {
    MergeUnifyJobResult {
        job_id: "job".into(),
        target_note_id: "target".into(),
        source_note_ids: vec!["source".into()],
        status,
        draft_body: None,
        truncated: false,
        error: None,
        cancellation: LlmCancellationFlag::new(),
        book_root: PathBuf::from("/book"),
    }
}

fn seed(book: &Book, title: &str, body: &str) -> NoteDto {
    let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
    note.body = body.into();
    update_note(book, note).unwrap()
}

fn unify_request(target: &NoteDto, source: &NoteDto) -> MergeUnifyJobRequest {
    MergeUnifyJobRequest {
        target_note_id: target.id.clone(),
        source_note_ids: vec![source.id.clone()],
        // Routed to a cloud provider: a missed check would build the prompt and try to send it.
        model_override: Some(ModelRef::new("anthropic", "cloud-model")),
    }
}

#[test]
fn cancelling_a_live_unify_job_raises_its_flag_and_a_finished_one_is_left_alone() {
    for status in [QueuedLlmJobStatus::Queued, QueuedLlmJobStatus::Running] {
        let mut jobs = HashMap::from([("job".to_string(), job(status))]);
        let cancelled = cancel_merge_unify_job_record(&mut jobs, "job").unwrap();
        assert_eq!(cancelled.status, QueuedLlmJobStatus::Cancelled);
        assert!(jobs["job"].cancellation.is_cancelled());
    }
    let mut jobs = HashMap::from([("job".to_string(), job(QueuedLlmJobStatus::Complete))]);
    let finished = cancel_merge_unify_job_record(&mut jobs, "job").unwrap();
    assert_eq!(finished.status, QueuedLlmJobStatus::Complete);
    assert!(!jobs["job"].cancellation.is_cancelled());
    assert!(cancel_merge_unify_job_record(&mut jobs, "missing").is_err());
}

#[test]
fn a_cancelled_unify_job_keeps_cancelled_over_a_late_draft() {
    let state = AppState::new();
    state
        .merge_unify_jobs
        .lock()
        .unwrap()
        .insert("job".into(), job(QueuedLlmJobStatus::Cancelled));

    update_merge_unify_job(&state, "job", |job| {
        job.status = QueuedLlmJobStatus::Complete;
        job.draft_body = Some("late draft".into());
    });

    let jobs = state.merge_unify_jobs.lock().unwrap();
    assert_eq!(jobs["job"].status, QueuedLlmJobStatus::Cancelled);
    assert_eq!(jobs["job"].draft_body, None);
}

#[test]
fn a_cancelled_unify_job_never_reaches_a_model() {
    let directory = tempfile::tempdir().unwrap();
    let book = Book::create(directory.path().join("book"), "Book").unwrap();
    let target = seed(&book, "Target", "Alpha.");
    let source = seed(&book, "Source", "Beta.");
    let book_root = book.root.clone();
    let state = AppState::new();
    *lock_book(&state.book) = Some(book);
    let cancellation = LlmCancellationFlag::new();
    cancellation.cancel();

    let error = run_merge_unify_job_inner(
        &state,
        &unify_request(&target, &source),
        cancellation,
        &book_root,
    )
    .unwrap_err();

    assert!(error.contains("cancelled"), "{error}");
}

#[test]
fn a_unify_job_queued_in_another_book_reads_nothing_from_the_open_one() {
    let directory = tempfile::tempdir().unwrap();
    let book = Book::create(directory.path().join("book"), "Book").unwrap();
    let target = seed(&book, "Target", "Alpha.");
    let source = seed(&book, "Source", "Beta.");
    let state = AppState::new();
    *lock_book(&state.book) = Some(book);

    let error = run_merge_unify_job_inner(
        &state,
        &unify_request(&target, &source),
        LlmCancellationFlag::new(),
        &directory.path().join("other-book"),
    )
    .unwrap_err();

    assert!(error.contains("the book changed"), "{error}");
}

#[test]
fn a_pin_locked_participant_is_never_sent_to_the_cloud_while_the_session_is_locked() {
    let directory = tempfile::tempdir().unwrap();
    let book = Book::create(directory.path().join("book"), "Book").unwrap();
    let target = seed(&book, "Target", "Alpha.");
    let source = seed(&book, "Vault", "Okapi ledger behind the painting.");
    let key = app_pinlock::set_book_pin(&book, "1234", None).unwrap();
    app_pinlock::set_note_pin_locked(&book, &source.id, true, &key).unwrap();
    let book_root = book.root.clone();
    let book_id = book.metadata.book_id.clone();
    let state = AppState::new();
    *lock_book(&state.book) = Some(book);
    let merge = unify_request(&target, &source).merge();

    // Unlocked and relocked: the key is looked up at the read, so the relock refuses the send.
    state
        .pin_session
        .lock()
        .unwrap()
        .unlock(key, book_id, SystemTime::now());
    state.pin_session.lock().unwrap().lock();
    let error = cloud_llm::generate_cloud_unify_proposal(
        &state,
        &book_root,
        &merge,
        Some(ModelRef::new("anthropic", "cloud-model")),
        &LlmTaskOptions::default(),
    )
    .unwrap_err();

    assert!(error.contains("PIN-locked"), "{error}");
}
