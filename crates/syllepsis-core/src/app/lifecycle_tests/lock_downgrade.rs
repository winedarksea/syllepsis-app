//! Any lowering of a note's protection (fact-check gate to unlock delay, or any lock to none)
//! waits `privacy.confirmation_delay_hours` as a pending request; strengthening applies at once.
//! The lock also records when it took effect, so the unlock delay runs from then.

use super::*;

fn book_with_confirmation_delay(hours: u32) -> (tempfile::TempDir, Book) {
    let (dir, mut book) = book();
    book.config.privacy.confirmation_delay_hours = hours;
    (dir, book)
}

fn stored_lifecycle(book: &Book, id: &str) -> crate::model::metadata::Lifecycle {
    book.store
        .read_note(&NoteId::parse(id).unwrap())
        .unwrap()
        .metadata
        .lifecycle
}

fn note_locked_at(book: &Book, mode: LockMode, at: DateTime<Utc>) -> String {
    let note = create_note(book, ObjectType::Note, "guarded", None).unwrap();
    set_note_lock_at(book, &note.id, mode, at).unwrap();
    note.id
}

#[test]
fn fact_check_gate_to_unlock_delay_waits_for_the_confirmation_delay() {
    let (_d, book) = book_with_confirmation_delay(24);
    let locked_at = Utc::now() - Duration::hours(100);
    let id = note_locked_at(&book, LockMode::FactCheckGate, locked_at);
    let requested_at = Utc::now();

    let pending = set_note_lock_at(&book, &id, LockMode::UnlockDelay, requested_at).unwrap();
    let lifecycle = &pending.metadata.lifecycle;
    assert_eq!(lifecycle.lock, LockMode::FactCheckGate);
    assert_eq!(lifecycle.unlock_requested_at, Some(requested_at));
    assert_eq!(lifecycle.unlock_request_target, LockMode::UnlockDelay);
    assert_eq!(
        note_unlock_request_effective_at(&book, &id).unwrap(),
        Some(requested_at + Duration::hours(24))
    );
    // The fact-check gate still guards the body.
    let stored = book.store.read_note(&NoteId::parse(&id).unwrap()).unwrap();
    assert!(guard_locked_merge(
        &stored,
        locked_at,
        false,
        &book.config.privacy,
        requested_at
    )
    .is_err());

    // Repeating the same request keeps the original time.
    let repeated = set_note_lock_at(
        &book,
        &id,
        LockMode::UnlockDelay,
        requested_at + Duration::hours(1),
    )
    .unwrap();
    assert_eq!(
        repeated.metadata.lifecycle.unlock_requested_at,
        Some(requested_at)
    );

    let due = requested_at + Duration::hours(24);
    assert_eq!(
        finalize_due_unlock_requests(&book, due).unwrap(),
        vec![id.clone()]
    );
    let lowered = stored_lifecycle(&book, &id);
    assert_eq!(lowered.lock, LockMode::UnlockDelay);
    assert_eq!(lowered.unlock_requested_at, None);
    assert_eq!(lowered.unlock_request_target, LockMode::None);
    // The unlock delay starts when it took effect, not when the stronger lock was set.
    assert_eq!(lowered.lock_set_at, Some(due));
}

#[test]
fn repeating_a_due_downgrade_applies_its_target() {
    let (_d, book) = book_with_confirmation_delay(24);
    let id = note_locked_at(&book, LockMode::FactCheckGate, Utc::now());
    let requested_at = Utc::now();
    set_note_lock_at(&book, &id, LockMode::UnlockDelay, requested_at).unwrap();
    let applied = set_note_lock_at(
        &book,
        &id,
        LockMode::UnlockDelay,
        requested_at + Duration::hours(24),
    )
    .unwrap();
    assert_eq!(applied.metadata.lifecycle.lock, LockMode::UnlockDelay);
    assert_eq!(applied.metadata.lifecycle.unlock_requested_at, None);
}

#[test]
fn cancelling_a_downgrade_keeps_the_stronger_lock() {
    let (_d, book) = book_with_confirmation_delay(24);
    let id = note_locked_at(&book, LockMode::FactCheckGate, Utc::now());
    set_note_lock_at(&book, &id, LockMode::UnlockDelay, Utc::now()).unwrap();
    let cancelled = cancel_unlock_request(&book, &id).unwrap();
    assert_eq!(cancelled.metadata.lifecycle.lock, LockMode::FactCheckGate);
    assert_eq!(cancelled.metadata.lifecycle.unlock_requested_at, None);
    assert_eq!(
        cancelled.metadata.lifecycle.unlock_request_target,
        LockMode::None
    );
    assert!(
        finalize_due_unlock_requests(&book, Utc::now() + Duration::days(30))
            .unwrap()
            .is_empty()
    );
    assert_eq!(stored_lifecycle(&book, &id).lock, LockMode::FactCheckGate);
}

#[test]
fn a_deeper_downgrade_restarts_the_clock_and_a_milder_one_keeps_it() {
    let (_d, book) = book_with_confirmation_delay(24);
    let id = note_locked_at(&book, LockMode::FactCheckGate, Utc::now());
    let first = Utc::now();
    set_note_lock_at(&book, &id, LockMode::UnlockDelay, first).unwrap();

    // Asking for full removal instead lowers protection further: it waits from now.
    let deeper_at = first + Duration::hours(20);
    let deeper = set_note_lock_at(&book, &id, LockMode::None, deeper_at).unwrap();
    assert_eq!(
        deeper.metadata.lifecycle.unlock_requested_at,
        Some(deeper_at)
    );
    assert_eq!(
        deeper.metadata.lifecycle.unlock_request_target,
        LockMode::None
    );
    assert_eq!(deeper.metadata.lifecycle.lock, LockMode::FactCheckGate);

    // Going back to the milder target keeps the time already waited.
    let milder = set_note_lock_at(
        &book,
        &id,
        LockMode::UnlockDelay,
        deeper_at + Duration::hours(1),
    )
    .unwrap();
    assert_eq!(
        milder.metadata.lifecycle.unlock_requested_at,
        Some(deeper_at)
    );
    assert_eq!(
        milder.metadata.lifecycle.unlock_request_target,
        LockMode::UnlockDelay
    );
}

#[test]
fn strengthening_applies_at_once_and_clears_a_pending_downgrade() {
    let (_d, book) = book_with_confirmation_delay(24);
    let set_at = Utc::now();
    let id = note_locked_at(&book, LockMode::UnlockDelay, set_at);
    assert_eq!(stored_lifecycle(&book, &id).lock_set_at, Some(set_at));

    set_note_lock_at(&book, &id, LockMode::None, set_at + Duration::hours(1)).unwrap();
    let strengthened_at = set_at + Duration::hours(2);
    let strengthened =
        set_note_lock_at(&book, &id, LockMode::FactCheckGate, strengthened_at).unwrap();
    let lifecycle = &strengthened.metadata.lifecycle;
    assert_eq!(lifecycle.lock, LockMode::FactCheckGate);
    assert_eq!(lifecycle.unlock_requested_at, None);
    assert_eq!(lifecycle.lock_set_at, Some(strengthened_at));

    // Re-selecting the current mode keeps the lock and its start time.
    let same = set_note_lock_at(
        &book,
        &id,
        LockMode::FactCheckGate,
        strengthened_at + Duration::hours(5),
    )
    .unwrap();
    assert_eq!(same.metadata.lifecycle.lock_set_at, Some(strengthened_at));
}

#[test]
fn zero_confirmation_delay_downgrades_immediately() {
    let (_d, book) = book_with_confirmation_delay(0);
    let id = note_locked_at(&book, LockMode::FactCheckGate, Utc::now());
    let lowered = set_note_lock(&book, &id, LockMode::UnlockDelay).unwrap();
    assert_eq!(lowered.metadata.lifecycle.lock, LockMode::UnlockDelay);
    let removed = set_note_lock(&book, &id, LockMode::None).unwrap();
    assert_eq!(removed.metadata.lifecycle.lock, LockMode::None);
    assert_eq!(removed.metadata.lifecycle.lock_set_at, None);
}

#[test]
fn unlock_delay_runs_from_when_the_lock_was_set_not_from_an_older_proposal() {
    let (_d, book) = book();
    let privacy = book.config.privacy.clone();
    let lock_set_at = Utc::now();
    let id = note_locked_at(&book, LockMode::UnlockDelay, lock_set_at);
    let stored = book.store.read_note(&NoteId::parse(&id).unwrap()).unwrap();
    let proposed_long_before = lock_set_at - Duration::days(30);
    assert!(guard_locked_merge(
        &stored,
        proposed_long_before,
        false,
        &privacy,
        lock_set_at + Duration::hours(1)
    )
    .is_err());
    let eligible = lock_set_at + Duration::hours(i64::from(privacy.unlock_delay_hours));
    assert!(guard_locked_merge(&stored, proposed_long_before, false, &privacy, eligible).is_ok());
}
