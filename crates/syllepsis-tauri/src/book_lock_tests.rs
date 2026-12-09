use super::*;
use std::sync::Arc;

fn poison_book_mutex(book_mutex: &Arc<Mutex<Option<Book>>>) {
    let book_mutex_for_panicking_thread = Arc::clone(book_mutex);
    let join_result = std::thread::spawn(move || {
        let _guard = book_mutex_for_panicking_thread.lock().unwrap();
        panic!("simulated command panic while holding the book lock");
    })
    .join();
    assert!(join_result.is_err(), "the helper thread must have panicked");
    assert!(book_mutex.is_poisoned());
}

#[test]
fn lock_book_recovers_a_poisoned_book_mutex_and_clears_the_poison() {
    let temp_dir = tempfile::tempdir().unwrap();
    let book = Book::create(temp_dir.path(), "Test").unwrap();
    let book_mutex = Arc::new(Mutex::new(Some(book)));
    poison_book_mutex(&book_mutex);

    {
        let guard = lock_book(&book_mutex);
        assert!(
            guard.as_ref().is_some(),
            "the open book survives the poison"
        );
    }
    assert!(
        !book_mutex.is_poisoned(),
        "recovery clears the poison so later commands lock normally"
    );
    *lock_book(&book_mutex) = None;
    assert!(lock_book(&book_mutex).is_none());
}

struct FakeStateWithBook {
    book: Mutex<Option<Book>>,
}

#[test]
fn with_book_macro_works_after_poison_and_reports_no_open_book() {
    let shared_state = Arc::new(FakeStateWithBook {
        book: Mutex::new(None),
    });
    let state_for_panicking_thread = Arc::clone(&shared_state);
    let _ = std::thread::spawn(move || {
        let _guard = state_for_panicking_thread.book.lock().unwrap();
        panic!("simulated command panic");
    })
    .join();
    assert!(shared_state.book.is_poisoned());

    let result: Result<(), String> = with_book!(shared_state, _book, Ok(()));
    assert_eq!(result, Err("no book is open".to_string()));
}

#[test]
fn book_lock_timing_measures_a_nonzero_hold_and_records_the_test_file_as_caller() {
    let book_mutex: Mutex<Option<Book>> = Mutex::new(None);
    let guard = lock_book(&book_mutex);
    std::thread::sleep(std::time::Duration::from_millis(1));
    let sample = guard.timing_sample();

    assert!(
        sample.hold > std::time::Duration::ZERO,
        "hold is measured from acquisition"
    );
    assert!(
        sample.caller.file().ends_with("book_lock_tests.rs"),
        "lock_book is #[track_caller], so the caller must be this file, got {}",
        sample.caller
    );
}
