use super::*;
use std::time::Duration;

const BOOK_A: &str = "book-a";
const BOOK_B: &str = "book-b";

fn key() -> BookKey {
    BookKey::new([1u8; 32], "abcd1234".to_string())
}

fn at(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}

#[test]
fn starts_locked() {
    let session = PinSession::new();
    assert!(!session.is_unlocked());
    assert!(session.key().is_none());
}

#[test]
fn unlock_then_lock_round_trips() {
    let mut session = PinSession::new();
    session.unlock(key(), BOOK_A, at(0));
    assert!(session.is_unlocked());
    assert_eq!(session.key().unwrap().key_id(), "abcd1234");

    session.lock();
    assert!(!session.is_unlocked());
}

#[test]
fn relocks_after_idle_timeout_elapses() {
    let mut session = PinSession::new();
    session.unlock(key(), BOOK_A, at(0));

    assert!(!session.relock_if_idle(at(14 * 60), 15), "not idle yet");
    assert!(session.is_unlocked());

    assert!(session.relock_if_idle(at(15 * 60), 15), "idle timeout hit");
    assert!(!session.is_unlocked());
}

#[test]
fn touch_resets_the_idle_clock() {
    let mut session = PinSession::new();
    session.unlock(key(), BOOK_A, at(0));
    session.touch(at(10 * 60));

    assert!(
        !session.relock_if_idle(at(20 * 60), 15),
        "touch should have reset the 15-minute window"
    );
    assert!(session.is_unlocked());
}

#[test]
fn zero_minute_timeout_never_relocks() {
    let mut session = PinSession::new();
    session.unlock(key(), BOOK_A, at(0));
    assert!(!session.relock_if_idle(at(1_000_000), 0));
    assert!(session.is_unlocked());
}

#[test]
fn relock_on_a_locked_session_is_a_noop() {
    let mut session = PinSession::new();
    assert!(!session.relock_if_idle(at(100), 15));
}

#[test]
fn key_for_the_bound_book_is_returned() {
    let mut session = PinSession::new();
    session.unlock(key(), BOOK_A, at(0));
    assert_eq!(session.key_for_book(BOOK_A).unwrap().key_id(), "abcd1234");
    assert!(session.is_unlocked_for_book(BOOK_A));
}

#[test]
fn asking_for_another_books_key_clears_the_session() {
    let mut session = PinSession::new();
    session.unlock(key(), BOOK_A, at(0));

    assert!(session.key_for_book(BOOK_B).is_none());
    // Cleared, not merely hidden: switching back does not resurrect the old key.
    assert!(!session.is_unlocked());
    assert!(session.key_for_book(BOOK_A).is_none());
}

#[test]
fn forget_unless_bound_to_clears_when_no_book_or_another_book_is_open() {
    let mut session = PinSession::new();
    session.unlock(key(), BOOK_A, at(0));
    assert!(!session.forget_unless_bound_to(Some(BOOK_A)));
    assert!(session.is_unlocked());

    assert!(session.forget_unless_bound_to(None));
    assert!(!session.is_unlocked());
    assert!(
        !session.forget_unless_bound_to(Some(BOOK_B)),
        "a locked session reports nothing to clear"
    );
}
