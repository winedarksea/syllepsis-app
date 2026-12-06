use super::*;
use std::sync::Mutex;

#[test]
fn background_sync_while_another_pass_runs_reports_already_running_not_success() {
    let state = AppState::new();
    let _running_sync_pass = state.sync_lock.lock().unwrap();
    let result = upload_book_to_cloud_inner(&state, "google_drive", SyncPassTrigger::Background);
    assert_eq!(result.unwrap_err(), SYNC_ALREADY_RUNNING_ERROR);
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
    let result = upload_book_to_cloud_inner(&state, "google_drive", SyncPassTrigger::UserInitiated);
    assert_eq!(result.unwrap_err(), "no book is open");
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
