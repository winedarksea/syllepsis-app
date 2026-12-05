use super::*;

#[test]
fn watch_filter_ignores_local_sidecar_and_scratch_paths() {
    assert!(should_ignore_watch_rel_path("_sync/activity.jsonl"));
    assert!(should_ignore_watch_rel_path("_derived/search.db"));
    assert!(should_ignore_watch_rel_path(
        "_crdt/01KVR92EBCQZQZ4ENNG2HJQ5KB.crdt"
    ));
    assert!(should_ignore_watch_rel_path(
        "note-tasks-syllepsis-01KVR92EBCQZQZ4ENNG2HJQ5KB.md.sb-1b9b6d00"
    ));
    assert!(should_ignore_watch_rel_path(".note.swp"));
    assert!(should_ignore_watch_rel_path("note.md~"));
}

#[test]
fn watch_filter_accepts_visible_note_paths() {
    assert!(!should_ignore_watch_rel_path(
        "note-tasks-syllepsis-01KVR92EBCQZQZ4ENNG2HJQ5KB.md"
    ));
    assert!(!should_ignore_watch_rel_path("_categories/tasks.md"));
}

#[test]
fn watch_kind_detects_real_conflict_copies() {
    assert_eq!(
        watch_activity_kind("note-a-01KVR92EBCQZQZ4ENNG2HJQ5KB.conflict-ab12.md"),
        "conflict_detected"
    );
    assert_eq!(
        watch_activity_kind("note-a-01KVR92EBCQZQZ4ENNG2HJQ5KB.md"),
        "external_update"
    );
}

#[test]
fn watch_debounce_collapses_repeated_path_events() {
    let recent = Arc::new(Mutex::new(HashMap::new()));
    let now = Instant::now();
    assert!(!should_debounce_watch_activity(&recent, "a.md", now));
    assert!(should_debounce_watch_activity(
        &recent,
        "a.md",
        now + Duration::from_millis(100)
    ));
    assert!(!should_debounce_watch_activity(
        &recent,
        "a.md",
        now + Duration::from_secs(2)
    ));
}
