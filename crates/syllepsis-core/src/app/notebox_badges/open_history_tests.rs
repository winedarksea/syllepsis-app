use chrono::{Duration, TimeZone, Utc};

use super::*;

const NOTE_ULID: &str = "01jh5k3q2x9y8w7v6t5s4r3q2p";

fn at_day(day: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap() + Duration::days(day)
}

#[test]
fn recording_prunes_opens_older_than_the_retention_window() {
    let mut history = NoteOpenHistory::default();
    assert!(history.adopt_retention_window(10, at_day(0)));
    history.record_open(NOTE_ULID, at_day(0));
    history.record_open(NOTE_ULID, at_day(5));
    // Exactly at the window edge, day 0 is still kept.
    history.record_open(NOTE_ULID, at_day(10));
    assert_eq!(history.recent_opens(NOTE_ULID).len(), 3);
    history.record_open(NOTE_ULID, at_day(11));
    assert_eq!(
        history.recent_opens(NOTE_ULID),
        &[at_day(5), at_day(10), at_day(11)]
    );
    assert_eq!(history.last_opened(NOTE_ULID), Some(at_day(11)));
}

#[test]
fn last_opened_survives_pruning_and_narrowing_the_window_prunes_now() {
    let mut history = NoteOpenHistory::default();
    history.record_open(NOTE_ULID, at_day(0));
    history.record_open(NOTE_ULID, at_day(20));
    assert!(history.adopt_retention_window(5, at_day(30)));
    assert!(history.recent_opens(NOTE_ULID).is_empty());
    assert_eq!(history.last_opened(NOTE_ULID), Some(at_day(20)));
    assert!(!history.adopt_retention_window(5, at_day(30)));
}

#[test]
fn opens_within_counts_only_the_requested_window() {
    let mut history = NoteOpenHistory::default();
    for day in [0, 10, 20, 25] {
        history.record_open(NOTE_ULID, at_day(day));
    }
    assert_eq!(
        history.opens_within(NOTE_ULID, at_day(25), Duration::days(5)),
        2
    );
    assert_eq!(
        history.opens_within(NOTE_ULID, at_day(25), Duration::days(30)),
        4
    );
    assert_eq!(
        history.opens_within("unknown", at_day(25), Duration::days(30)),
        0
    );
}

#[test]
fn stored_opens_are_capped_at_the_largest_evergreen_threshold() {
    let mut history = NoteOpenHistory::default();
    let most_opens_needed = *NoteboxBadgesConfig::EVERGREEN_MIN_OPENS_RANGE.end() as usize;
    for open_index in 0..(most_opens_needed + 5) {
        history.record_open(NOTE_ULID, at_day(0) + Duration::seconds(open_index as i64));
    }
    assert_eq!(history.recent_opens(NOTE_ULID).len(), most_opens_needed);
}

#[test]
fn save_and_load_round_trip_and_a_corrupt_file_starts_fresh() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("history").join("book.json");
    assert_eq!(
        NoteOpenHistory::load(&path).unwrap(),
        NoteOpenHistory::default()
    );
    let mut history = NoteOpenHistory::default();
    history.record_open(NOTE_ULID, at_day(3));
    history.save(&path).unwrap();
    assert_eq!(NoteOpenHistory::load(&path).unwrap(), history);

    std::fs::write(&path, b"{ not json").unwrap();
    assert_eq!(
        NoteOpenHistory::load(&path).unwrap(),
        NoteOpenHistory::default()
    );
}

#[test]
fn a_read_error_other_than_missing_is_returned_not_treated_as_empty() {
    let directory = tempfile::tempdir().unwrap();
    // A directory where the file should be: reading fails, but not with NotFound.
    let path = directory.path().join("book.json");
    std::fs::create_dir(&path).unwrap();
    assert!(NoteOpenHistory::load(&path).is_err());
}

#[test]
fn retaining_live_notes_drops_only_the_records_of_deleted_notes() {
    let mut history = NoteOpenHistory::default();
    history.record_open("01KEPTKEPTKEPTKEPTKEPTKEPT", at_day(0));
    history.record_open("01gonegonegonegonegonegone", at_day(0));
    assert_eq!(
        history.recorded_note_ulids(),
        vec!["01gonegonegonegonegonegone", "01keptkeptkeptkeptkeptkept"]
    );
    assert!(!history.retain_live_notes(|_| true));
    assert!(history.retain_live_notes(|note_ulid| note_ulid == "01keptkeptkeptkeptkeptkept"));
    assert!(history.last_opened("01keptkeptkeptkeptkeptkept").is_some());
    assert!(history.last_opened("01gonegonegonegonegonegone").is_none());
}
