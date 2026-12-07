//! Event batching: bursts collapse into one batch, rescan flags, folder events and watcher errors
//! ask for a full rescan, and a panicking batch does not stop the thread.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use super::*;

fn paths(relative_paths: &[&str]) -> BTreeSet<String> {
    relative_paths.iter().map(|path| path.to_string()).collect()
}

fn batch(relative_paths: &[&str]) -> EventBatch {
    EventBatch {
        relative_paths: paths(relative_paths),
        needs_full_rescan: false,
    }
}

#[test]
fn event_batches_collect_a_burst_into_one_set_of_relative_paths() {
    let directory = tempfile::tempdir().unwrap();
    let roots = WatchedRoots {
        book_root: directory.path().to_path_buf(),
        canonical_book_root: std::fs::canonicalize(directory.path()).unwrap(),
    };
    let (sender, receiver) = mpsc::channel();
    for name in ["a.md", "b.md", "a.md"] {
        let event = notify::Event::new(notify::EventKind::Any)
            .add_path(roots.canonical_book_root.join(name));
        sender.send(Ok(event)).unwrap();
    }
    drop(sender);
    let timings = BookWatcherTimings {
        quiet_period: Duration::from_millis(50),
        maximum_batch_delay: Duration::from_millis(500),
    };
    let mut batches = Vec::new();
    process_event_batches(&receiver, &roots, &timings, |batch| {
        batches.push(batch.clone())
    });
    // The channel closed mid-batch: the watcher is gone, so the batch is not applied.
    assert!(batches.is_empty());

    let (sender, receiver) = mpsc::channel();
    for name in ["a.md", "b.md", "a.md"] {
        let event = notify::Event::new(notify::EventKind::Any).add_path(roots.book_root.join(name));
        sender.send(Ok(event)).unwrap();
    }
    let batching = std::thread::spawn(move || {
        let mut batches = Vec::new();
        process_event_batches(&receiver, &roots, &timings, |batch| {
            batches.push(batch.clone())
        });
        batches
    });
    std::thread::sleep(Duration::from_millis(200));
    drop(sender);
    assert_eq!(batching.join().unwrap(), vec![batch(&["a.md", "b.md"])]);
}

fn roots_for(directory: &Path) -> WatchedRoots {
    WatchedRoots {
        book_root: directory.to_path_buf(),
        canonical_book_root: std::fs::canonicalize(directory).unwrap(),
    }
}

fn fast_timings() -> BookWatcherTimings {
    BookWatcherTimings {
        quiet_period: Duration::from_millis(50),
        maximum_batch_delay: Duration::from_millis(500),
    }
}

/// Feeds `events` (with a pause between groups so each group closes its own batch) and returns
/// what the batch handler received.
fn batches_for(
    roots: WatchedRoots,
    event_groups: Vec<Vec<notify::Event>>,
    mut handle_batch: impl FnMut(&EventBatch) + Send + 'static,
) -> Vec<EventBatch> {
    let (sender, receiver) = mpsc::channel();
    let received = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let thread_received = std::sync::Arc::clone(&received);
    let batching = std::thread::spawn(move || {
        process_event_batches(&receiver, &roots, &fast_timings(), |batch| {
            thread_received.lock().unwrap().push(batch.clone());
            handle_batch(batch);
        });
    });
    for group in event_groups {
        for event in group {
            sender.send(Ok(event)).unwrap();
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    drop(sender);
    batching.join().unwrap();
    let batches = received.lock().unwrap().clone();
    batches
}

#[test]
fn a_rescan_flag_or_a_note_folder_event_asks_for_a_full_rescan() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(directory.path().join("chapter")).unwrap();
    std::fs::create_dir_all(directory.path().join("_derived/cache")).unwrap();
    let roots = roots_for(directory.path());
    let rescan_flag = notify::Event::new(notify::EventKind::Other)
        .set_flag(notify::event::Flag::Rescan)
        .add_path(roots.book_root.clone());
    let note_folder =
        notify::Event::new(notify::EventKind::Any).add_path(roots.book_root.join("chapter"));
    let derived_folder =
        notify::Event::new(notify::EventKind::Any).add_path(roots.book_root.join("_derived/cache"));

    let batches = batches_for(
        roots,
        vec![vec![rescan_flag], vec![note_folder], vec![derived_folder]],
        |_| {},
    );
    let rescans: Vec<bool> = batches
        .iter()
        .map(|batch| batch.needs_full_rescan)
        .collect();
    assert_eq!(
        rescans,
        vec![true, true],
        "a derived-cache folder is not a batch at all"
    );
}

#[test]
fn a_panicking_batch_does_not_stop_later_batches() {
    let directory = tempfile::tempdir().unwrap();
    let roots = roots_for(directory.path());
    let first = notify::Event::new(notify::EventKind::Any).add_path(roots.book_root.join("a.md"));
    let second = notify::Event::new(notify::EventKind::Any).add_path(roots.book_root.join("b.md"));
    let batches = batches_for(roots, vec![vec![first], vec![second]], |batch| {
        if batch.relative_paths.contains("a.md") {
            panic!("simulated batch failure");
        }
    });
    assert_eq!(batches, vec![batch(&["a.md"]), batch(&["b.md"])]);
}

#[test]
fn a_watcher_error_asks_for_a_full_rescan() {
    let directory = tempfile::tempdir().unwrap();
    let roots = roots_for(directory.path());
    let (sender, receiver) = mpsc::channel();
    let batching = std::thread::spawn(move || {
        let mut batches = Vec::new();
        process_event_batches(&receiver, &roots, &fast_timings(), |batch| {
            batches.push(batch.clone())
        });
        batches
    });
    sender
        .send(Err(notify::Error::generic("events dropped")))
        .unwrap();
    std::thread::sleep(Duration::from_millis(200));
    drop(sender);
    let batches = batching.join().unwrap();
    assert_eq!(batches.len(), 1);
    assert!(batches[0].needs_full_rescan);
}

#[test]
fn a_removed_or_renamed_away_folder_asks_for_a_full_rescan() {
    use notify::event::{ModifyKind, RemoveKind, RenameMode};
    let directory = tempfile::tempdir().unwrap();
    let roots = roots_for(directory.path());
    let removed_folder = notify::Event::new(notify::EventKind::Remove(RemoveKind::Any))
        .add_path(roots.book_root.join("chapter"));
    let renamed_away = notify::Event::new(notify::EventKind::Modify(ModifyKind::Name(
        RenameMode::From,
    )))
    .add_path(roots.book_root.join("part-two"));
    let removed_note = notify::Event::new(notify::EventKind::Remove(RemoveKind::File))
        .add_path(roots.book_root.join("gone.md"));

    let batches = batches_for(
        roots,
        vec![vec![removed_folder], vec![renamed_away], vec![removed_note]],
        |_| {},
    );
    let rescans: Vec<bool> = batches
        .iter()
        .map(|batch| batch.needs_full_rescan)
        .collect();
    assert_eq!(rescans, vec![true, true, false]);
    assert_eq!(batches[2].relative_paths, paths(&["gone.md"]));
}

#[test]
fn reads_reported_by_inotify_are_not_changes_but_a_close_after_writing_is() {
    use notify::event::{AccessKind, AccessMode};
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("note.md"), "body").unwrap();
    let roots = roots_for(directory.path());
    let access = |kind: AccessKind, path: std::path::PathBuf| {
        notify::Event::new(notify::EventKind::Access(kind)).add_path(path)
    };
    let reads = vec![
        // Listing the book folder opens it: before the fix this asked for a full rescan.
        access(AccessKind::Open(AccessMode::Any), roots.book_root.clone()),
        access(
            AccessKind::Open(AccessMode::Any),
            roots.book_root.join("note.md"),
        ),
        access(
            AccessKind::Close(AccessMode::Read),
            roots.book_root.join("note.md"),
        ),
        access(AccessKind::Read, roots.book_root.join("note.md")),
    ];
    let write_close = access(
        AccessKind::Close(AccessMode::Write),
        roots.book_root.join("note.md"),
    );

    let batches = batches_for(roots, vec![reads, vec![write_close]], |_| {});
    assert_eq!(batches, vec![batch(&["note.md"])]);
}
