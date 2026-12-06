//! Queued jobs on a PIN-locked note (decision 6): the job takes the session key, stores its result
//! sealed, and keeps no plaintext copy in the job record.

use std::time::SystemTime;

use syllepsis_core::app::commands::{create_note, update_note};
use syllepsis_core::app::llm::QueuedLlmJobRequest;
use syllepsis_core::app::pinlock as app_pinlock;
use syllepsis_core::config::ModelRef;
use syllepsis_core::id::NoteId;
use syllepsis_core::llm::prompts::LlmTaskOptions;
use syllepsis_core::llm::{LlmTask, Proposal};
use syllepsis_core::model::ObjectType;
use syllepsis_core::storage::{Book, NoteStore};

use super::queued_jobs::{proposal_for_job_record, store_job_result};
use crate::book_lock::lock_book;
use crate::pin_session::PinKeySource;
use crate::state::AppState;

const SECRET_BODY: &str = "Okapi ledger: the safe is behind the painting.";
const AI_REWRITE: &str = "Pangolin rewrite of the ledger.";

/// An open book whose one note is PIN-locked, with the session locked.
fn state_with_locked_note() -> (tempfile::TempDir, AppState, String) {
    let directory = tempfile::tempdir().unwrap();
    let book = Book::create(directory.path().join("book"), "Book").unwrap();
    let mut note = create_note(&book, ObjectType::Note, "Ledger", None).unwrap();
    note.body = SECRET_BODY.into();
    let note = update_note(&book, note).unwrap();
    let key = app_pinlock::set_book_pin(&book, "1234", None).unwrap();
    app_pinlock::set_note_pin_locked(&book, &note.id, true, &key).unwrap();
    let state = AppState::new();
    *lock_book(&state.book) = Some(book);
    (directory, state, note.id)
}

fn unlock_session(state: &AppState) {
    let guard = lock_book(&state.book);
    let book = guard.as_ref().unwrap();
    let key = app_pinlock::unlock_book(book, "1234").unwrap();
    state
        .pin_session
        .lock()
        .unwrap()
        .unlock(key, book.metadata.book_id.clone(), SystemTime::now());
}

fn book_root(state: &AppState) -> std::path::PathBuf {
    lock_book(&state.book).as_ref().unwrap().root.clone()
}

fn rewrite_proposal(note_id: &str) -> Proposal {
    Proposal::new(
        NoteId::parse(note_id).unwrap(),
        LlmTask::Rewrite,
        ModelRef::new("anthropic", "claude-opus"),
        AI_REWRITE,
        true,
    )
}

fn rewrite_request(note_id: &str) -> QueuedLlmJobRequest {
    QueuedLlmJobRequest {
        target_note_id: note_id.into(),
        task: LlmTask::Rewrite,
        model_override: None,
        style_card_id: None,
        style_overrides: None,
        summary_variant: Default::default(),
        rewrite_mode: Default::default(),
        for_proposal_id: None,
    }
}

fn commentary_files(state: &AppState) -> Vec<String> {
    let root = book_root(state).join("_commentary");
    match std::fs::read_dir(root) {
        Ok(entries) => entries
            .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
            .collect(),
        Err(_) => Vec::new(),
    }
}

fn book_id(state: &AppState) -> String {
    lock_book(&state.book)
        .as_ref()
        .unwrap()
        .metadata
        .book_id
        .clone()
}

fn store(state: &AppState, note_id: &str) -> Result<super::queued_jobs::StoredJobResult, String> {
    store_job_result(
        state,
        &rewrite_request(note_id),
        "job",
        &rewrite_proposal(note_id),
        &LlmTaskOptions::default(),
        &book_root(state),
    )
}

#[test]
fn a_locked_session_refuses_to_store_a_locked_notes_result() {
    let (_directory, state, note_id) = state_with_locked_note();
    let error = store(&state, &note_id).unwrap_err();
    assert!(error.contains("PIN-locked"), "{error}");
    assert!(commentary_files(&state).is_empty());
}

#[test]
fn a_relock_after_the_job_started_refuses_the_result() {
    let (_directory, state, note_id) = state_with_locked_note();
    unlock_session(&state);
    // The user relocks while the job is still running.
    state.pin_session.lock().unwrap().lock();
    assert!(store(&state, &note_id).is_err());
    assert!(commentary_files(&state).is_empty());
}

/// The local lane resolves the key when it picks the job up, so a relock while the job waits in
/// the queue leaves it with no key (core then refuses the locked note).
#[test]
fn the_lane_key_source_follows_the_live_session() {
    let (_directory, state, _note_id) = state_with_locked_note();
    let source = PinKeySource::new(std::sync::Arc::clone(&state.pin_session), book_id(&state));
    assert!(source.current_key().is_none());
    unlock_session(&state);
    assert!(source.current_key().is_some());
    state.pin_session.lock().unwrap().lock();
    assert!(source.current_key().is_none());

    unlock_session(&state);
    let other_book = PinKeySource::new(std::sync::Arc::clone(&state.pin_session), "other".into());
    assert!(other_book.current_key().is_none());
}

#[test]
fn an_unlocked_session_stores_the_result_sealed_and_the_record_drops_its_text() {
    let (_directory, state, note_id) = state_with_locked_note();
    unlock_session(&state);
    let root = book_root(&state);

    let stored = store(&state, &note_id).unwrap();
    assert!(!stored.auto_applied);

    let files = commentary_files(&state);
    assert_eq!(files.len(), 1);
    assert!(!files[0].contains(AI_REWRITE));
    assert!(!files[0].contains(SECRET_BODY));
    let guard = lock_book(&state.book);
    let commentary = guard
        .as_ref()
        .unwrap()
        .read_commentary_note(&NoteId::parse(&stored.commentary_id).unwrap())
        .unwrap();
    assert!(commentary.is_pin_locked());
    drop(guard);

    assert!(proposal_for_job_record(&state, &root, rewrite_proposal(&note_id)).is_none());
}

#[test]
fn a_plain_note_keeps_its_proposal_in_the_job_record() {
    let (_directory, state, _locked_note_id) = state_with_locked_note();
    let plain_note_id = {
        let guard = lock_book(&state.book);
        let book = guard.as_ref().unwrap();
        let note = create_note(book, ObjectType::Note, "Plain", None).unwrap();
        assert!(!book
            .store
            .read_note(&NoteId::parse(&note.id).unwrap())
            .unwrap()
            .is_pin_locked());
        note.id
    };
    let root = book_root(&state);
    assert!(proposal_for_job_record(&state, &root, rewrite_proposal(&plain_note_id)).is_some());
}
