//! `privacy.confirmation_delay_hours`: lock removal is a pending request, and lock-mode notes stay
//! in the trash until the delay has passed since they were trashed.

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

fn locked_note(book: &Book, title: &str, mode: LockMode) -> String {
    let note = create_note(book, ObjectType::Note, title, None).unwrap();
    set_note_lock(book, &note.id, mode).unwrap();
    note.id
}

fn trash_at(book: &Book, id: &str, trashed_at: DateTime<Utc>) {
    let mut note = book.store.read_note(&NoteId::parse(id).unwrap()).unwrap();
    note.metadata.lifecycle.marked_for_deletion_at = Some(trashed_at);
    book.save_note(&note).unwrap();
}

#[test]
fn unlock_request_keeps_lock_until_the_confirmation_delay_passes() {
    let (_d, book) = book_with_confirmation_delay(24);
    let id = locked_note(&book, "guarded", LockMode::UnlockDelay);
    let requested_at = Utc::now();

    let pending = set_note_lock_at(&book, &id, LockMode::None, requested_at).unwrap();
    assert_eq!(pending.metadata.lifecycle.lock, LockMode::UnlockDelay);
    assert_eq!(
        pending.metadata.lifecycle.unlock_requested_at,
        Some(requested_at)
    );
    assert_eq!(
        note_unlock_request_effective_at(&book, &id).unwrap(),
        Some(requested_at + Duration::hours(24))
    );

    // The guards read the stored lock, which is still active.
    let stored = book.store.read_note(&NoteId::parse(&id).unwrap()).unwrap();
    let privacy = book.config.privacy.clone();
    assert!(guard_locked_merge(&stored, requested_at, false, &privacy, requested_at).is_err());

    let just_before = requested_at + Duration::hours(24) - Duration::seconds(1);
    assert!(finalize_due_unlock_requests(&book, just_before)
        .unwrap()
        .is_empty());
    assert_eq!(stored_lifecycle(&book, &id).lock, LockMode::UnlockDelay);

    let at_delay = requested_at + Duration::hours(24);
    assert_eq!(
        finalize_due_unlock_requests(&book, at_delay).unwrap(),
        vec![id.clone()]
    );
    let unlocked = stored_lifecycle(&book, &id);
    assert_eq!(unlocked.lock, LockMode::None);
    assert_eq!(unlocked.unlock_requested_at, None);
}

#[test]
fn repeating_a_due_unlock_request_applies_it() {
    let (_d, book) = book_with_confirmation_delay(24);
    let id = locked_note(&book, "gated", LockMode::FactCheckGate);
    let requested_at = Utc::now();
    set_note_lock_at(&book, &id, LockMode::None, requested_at).unwrap();

    let unlocked = set_note_lock_at(
        &book,
        &id,
        LockMode::None,
        requested_at + Duration::hours(25),
    )
    .unwrap();
    assert_eq!(unlocked.metadata.lifecycle.lock, LockMode::None);
    assert_eq!(unlocked.metadata.lifecycle.unlock_requested_at, None);
}

#[test]
fn repeating_an_unlock_request_keeps_the_original_request_time() {
    let (_d, book) = book_with_confirmation_delay(24);
    let id = locked_note(&book, "guarded", LockMode::UnlockDelay);
    let first_request = Utc::now();
    set_note_lock_at(&book, &id, LockMode::None, first_request).unwrap();

    let repeated = set_note_lock_at(
        &book,
        &id,
        LockMode::None,
        first_request + Duration::hours(5),
    )
    .unwrap();
    assert_eq!(
        repeated.metadata.lifecycle.unlock_requested_at,
        Some(first_request)
    );
    assert_eq!(repeated.metadata.lifecycle.lock, LockMode::UnlockDelay);
}

#[test]
fn cancelling_an_unlock_request_keeps_the_lock() {
    let (_d, book) = book_with_confirmation_delay(24);
    let id = locked_note(&book, "guarded", LockMode::UnlockDelay);
    let requested_at = Utc::now();
    set_note_lock_at(&book, &id, LockMode::None, requested_at).unwrap();

    let cancelled = cancel_unlock_request(&book, &id).unwrap();
    assert_eq!(cancelled.metadata.lifecycle.lock, LockMode::UnlockDelay);
    assert_eq!(cancelled.metadata.lifecycle.unlock_requested_at, None);
    assert!(
        finalize_due_unlock_requests(&book, requested_at + Duration::days(30))
            .unwrap()
            .is_empty()
    );
    assert_eq!(stored_lifecycle(&book, &id).lock, LockMode::UnlockDelay);
}

#[test]
fn setting_a_lock_mode_clears_a_pending_unlock_request() {
    let (_d, book) = book_with_confirmation_delay(24);
    let id = locked_note(&book, "guarded", LockMode::UnlockDelay);
    set_note_lock_at(&book, &id, LockMode::None, Utc::now()).unwrap();

    let relocked = set_note_lock(&book, &id, LockMode::FactCheckGate).unwrap();
    assert_eq!(relocked.metadata.lifecycle.lock, LockMode::FactCheckGate);
    assert_eq!(relocked.metadata.lifecycle.unlock_requested_at, None);
}

#[test]
fn zero_confirmation_delay_unlocks_immediately() {
    let (_d, book) = book_with_confirmation_delay(0);
    let id = locked_note(&book, "guarded", LockMode::UnlockDelay);

    let unlocked = set_note_lock(&book, &id, LockMode::None).unwrap();
    assert_eq!(unlocked.metadata.lifecycle.lock, LockMode::None);
    assert_eq!(unlocked.metadata.lifecycle.unlock_requested_at, None);
}

#[test]
fn update_note_cannot_drop_a_lock_or_its_pending_request() {
    let (_d, book) = book_with_confirmation_delay(24);
    let id = locked_note(&book, "guarded", LockMode::UnlockDelay);
    let requested_at = Utc::now();
    set_note_lock_at(&book, &id, LockMode::None, requested_at).unwrap();

    let mut stale_editor_copy = crate::app::commands::get_note(&book, &id).unwrap();
    stale_editor_copy.metadata.lifecycle.lock = LockMode::None;
    stale_editor_copy.metadata.lifecycle.unlock_requested_at = None;
    crate::app::commands::update_note(&book, stale_editor_copy).unwrap();

    let stored = stored_lifecycle(&book, &id);
    assert_eq!(stored.lock, LockMode::UnlockDelay);
    assert_eq!(stored.unlock_requested_at, Some(requested_at));
}

#[test]
fn huge_confirmation_delay_never_elapses_and_does_not_panic() {
    let (_d, book) = book_with_confirmation_delay(u32::MAX);
    let id = locked_note(&book, "guarded", LockMode::UnlockDelay);
    let requested_at = Utc::now();
    set_note_lock_at(&book, &id, LockMode::None, requested_at).unwrap();

    assert_eq!(note_unlock_request_effective_at(&book, &id).unwrap(), None);
    assert!(
        finalize_due_unlock_requests(&book, DateTime::<Utc>::MAX_UTC)
            .unwrap()
            .is_empty()
    );

    trash_at(&book, &id, requested_at);
    let outcome = purge_all_trash_at(&book, DateTime::<Utc>::MAX_UTC).unwrap();
    assert!(outcome.purged.is_empty());
    assert_eq!(outcome.skipped_awaiting_confirmation_delay, vec![id]);
}

#[test]
fn scheduled_purge_skips_lock_mode_notes_trashed_within_the_confirmation_delay() {
    let (_d, mut book) = book_with_confirmation_delay(48);
    // A deletion delay shorter than the confirmation delay, so only the new gate holds the note.
    book.config.cleanup.deletion_delay_days = 1;
    let locked_id = locked_note(&book, "locked", LockMode::UnlockDelay);
    let plain = create_note(&book, ObjectType::Note, "plain", None).unwrap();
    let trashed_at = Utc::now();
    trash_at(&book, &locked_id, trashed_at);
    trash_at(&book, &plain.id, trashed_at);

    let outcome = purge_expired(&book, trashed_at + Duration::hours(30)).unwrap();
    assert_eq!(outcome.purged, vec![plain.id.clone()]);
    assert_eq!(
        outcome.skipped_awaiting_confirmation_delay,
        vec![locked_id.clone()]
    );
    assert!(book
        .store
        .read_note(&NoteId::parse(&locked_id).unwrap())
        .is_ok());

    let outcome = purge_expired(&book, trashed_at + Duration::hours(48)).unwrap();
    assert_eq!(outcome.purged, vec![locked_id]);
    assert!(outcome.skipped_awaiting_confirmation_delay.is_empty());
}

#[test]
fn empty_trash_now_skips_young_lock_mode_notes_and_their_commentary() {
    let (_d, book) = book_with_confirmation_delay(24);
    let locked_id = locked_note(&book, "locked", LockMode::FactCheckGate);
    let comment = create_commentary(
        &book,
        &locked_id,
        crate::model::CommentaryKind::Comment,
        "keep me with my parent",
    )
    .unwrap();
    let plain = create_note(&book, ObjectType::Note, "plain", None).unwrap();
    request_deletion(&book, &locked_id).unwrap();
    request_deletion(&book, &plain.id).unwrap();

    let outcome = purge_all_trash(&book).unwrap();
    assert_eq!(outcome.purged, vec![plain.id]);
    assert_eq!(
        outcome.skipped_awaiting_confirmation_delay,
        vec![locked_id.clone()]
    );
    let remaining = list_commentary(&book, &locked_id, true).unwrap();
    assert_eq!(
        remaining.len(),
        1,
        "commentary must not outlive-purge its parent"
    );
    assert_eq!(remaining[0].id, comment.id);

    let later = Utc::now() + Duration::hours(25);
    let outcome = purge_all_trash_at(&book, later).unwrap();
    assert!(outcome.purged.contains(&locked_id));
    assert!(book.read_all_commentary_notes().unwrap().is_empty());
}

#[test]
fn scheduled_sweep_applies_due_unlock_requests() {
    let (_d, book) = book_with_confirmation_delay(1);
    let id = locked_note(&book, "guarded", LockMode::UnlockDelay);
    let requested_at = Utc::now();
    set_note_lock_at(&book, &id, LockMode::None, requested_at).unwrap();

    let outcome = purge_expired(&book, requested_at + Duration::hours(2)).unwrap();
    assert_eq!(outcome.unlocked, vec![id.clone()]);
    assert_eq!(stored_lifecycle(&book, &id).lock, LockMode::None);
}

#[test]
fn policy_overview_reports_pending_unlock_time() {
    let (_d, book) = book_with_confirmation_delay(24);
    let id = locked_note(&book, "guarded", LockMode::UnlockDelay);
    let requested_at = Utc::now();
    set_note_lock_at(&book, &id, LockMode::None, requested_at).unwrap();

    let overview = policy_overview(&book).unwrap();
    assert_eq!(overview.confirmation_delay_hours, 24);
    assert_eq!(
        overview.locked_notes[0].unlock_effective_at,
        Some(requested_at + Duration::hours(24))
    );
}

#[test]
fn policy_overview_reports_pending_downgrade_target() {
    let (_d, book) = book_with_confirmation_delay(24);
    let id = locked_note(&book, "guarded", LockMode::FactCheckGate);
    let requested_at = Utc::now();
    set_note_lock_at(&book, &id, LockMode::UnlockDelay, requested_at).unwrap();

    let overview = policy_overview(&book).unwrap();
    let entry = &overview.locked_notes[0];
    assert_eq!(entry.mode, LockMode::FactCheckGate);
    assert_eq!(entry.unlock_target, LockMode::UnlockDelay);
    assert_eq!(
        entry.unlock_effective_at,
        Some(requested_at + Duration::hours(24))
    );
}

#[test]
fn policy_overview_reports_removal_target_as_none() {
    let (_d, book) = book_with_confirmation_delay(24);
    let id = locked_note(&book, "guarded", LockMode::UnlockDelay);
    set_note_lock_at(&book, &id, LockMode::None, Utc::now()).unwrap();

    let overview = policy_overview(&book).unwrap();
    assert_eq!(overview.locked_notes[0].unlock_target, LockMode::None);
}
