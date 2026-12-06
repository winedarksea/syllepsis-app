//! Device policy validation and persistence: out-of-range seconds are refused on every path, and
//! a failed preferences write leaves the live policy untouched.

use super::*;

fn policy_with_debounce_seconds(seconds: u64) -> LocalAiDevicePolicy {
    LocalAiDevicePolicy {
        note_embedding_debounce_seconds: seconds,
        ..LocalAiDevicePolicy::default()
    }
}

#[test]
fn update_policy_refuses_overflowing_seconds_and_keeps_the_live_policy() {
    let worker = LocalAiWorker::new();
    let before = worker.policy();

    let error = worker
        .update_policy(policy_with_debounce_seconds(u64::MAX))
        .unwrap_err();
    assert!(error.contains("note_embedding_debounce_seconds"), "{error}");
    let idle_error = worker
        .update_policy(LocalAiDevicePolicy {
            model_idle_unload_seconds: 1_000_000_000_000,
            ..LocalAiDevicePolicy::default()
        })
        .unwrap_err();
    assert!(
        idle_error.contains("model_idle_unload_seconds"),
        "{idle_error}"
    );

    assert_eq!(worker.policy(), before);
    // Enqueueing still works: the overflowing delay never reached `Instant::now() + delay`.
    worker.enqueue_note_path(
        PathBuf::from("/tmp/book"),
        PathBuf::from("/tmp/models"),
        "note".into(),
        false,
    );
}

#[test]
fn update_policy_accepts_range_boundaries() {
    let worker = LocalAiWorker::new();
    let at_upper_bound = LocalAiDevicePolicy {
        note_embedding_debounce_seconds: *NOTE_EMBEDDING_DEBOUNCE_SECONDS_RANGE.end(),
        model_idle_unload_seconds: *MODEL_IDLE_UNLOAD_SECONDS_RANGE.start(),
        ..LocalAiDevicePolicy::default()
    };
    assert_eq!(
        worker.update_policy(at_upper_bound.clone()).unwrap(),
        at_upper_bound
    );
    assert_eq!(worker.policy(), at_upper_bound);
}

#[test]
fn out_of_range_preferences_file_is_not_applied_and_the_failure_is_visible() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("local-ai.json");
    std::fs::write(
        &path,
        serde_json::to_vec(&policy_with_debounce_seconds(u64::MAX)).unwrap(),
    )
    .unwrap();
    let worker = LocalAiWorker::new();

    worker.configure_preferences_path(path.clone());

    assert_eq!(worker.policy(), LocalAiDevicePolicy::default());
    let failures = worker.status().recent_failures;
    assert!(
        failures
            .iter()
            .any(|failure| failure.message.contains("note_embedding_debounce_seconds")),
        "{failures:?}"
    );
    // The hand-edited file is left for the user to fix, not overwritten at load.
    let on_disk: LocalAiDevicePolicy =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(on_disk.note_embedding_debounce_seconds, u64::MAX);
}

#[test]
fn valid_preferences_file_is_applied_and_a_missing_one_is_not_a_failure() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("local-ai.json");
    let worker = LocalAiWorker::new();
    worker.configure_preferences_path(path.clone());
    assert!(worker.status().recent_failures.is_empty());

    let saved = policy_with_debounce_seconds(5);
    std::fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
    worker.configure_preferences_path(path);
    assert_eq!(worker.policy(), saved);
}

#[test]
fn failed_preferences_write_leaves_the_live_policy_unchanged() {
    let directory = tempfile::tempdir().unwrap();
    let blocking_file = directory.path().join("not-a-directory");
    std::fs::write(&blocking_file, b"").unwrap();
    let worker = LocalAiWorker::new();
    worker.configure_preferences_path(blocking_file.join("local-ai.json"));
    let before = worker.policy();

    let rejected = LocalAiDevicePolicy {
        generate_note_embeddings: !before.generate_note_embeddings,
        note_embedding_debounce_seconds: 0,
        ..before.clone()
    };
    worker.update_policy(rejected).unwrap_err();

    assert_eq!(worker.policy(), before);
}
