//! Concurrent-edit detection: the version vector tells a sequential edit from a concurrent one,
//! and only a concurrent loser is reported.

use super::*;

fn synced_pair(base_text: &str) -> (LwwTextDocument, LwwTextDocument) {
    let origin = LwwTextDocument::new(&ActorId::new("device-a"), base_text);
    let base_snapshot = origin.snapshot().unwrap();
    let on_b = LwwTextDocument::from_snapshot(&ActorId::new("device-b"), &base_snapshot).unwrap();
    (origin, on_b)
}

#[test]
fn sequential_edit_on_top_of_the_other_replica_reports_nothing() {
    let (mut a, mut b) = synced_pair("base");
    b.set_text_at("edited on b", b.clock.wall_ms + 10);

    let discarded = a
        .merge_reporting_discarded_concurrent_edit(&b.snapshot().unwrap())
        .unwrap();

    assert_eq!(discarded, None, "b's edit descends from a's state");
    assert_eq!(a.text(), "edited on b");
}

#[test]
fn concurrent_edits_report_the_losing_body_from_either_direction() {
    let (mut a, mut b) = synced_pair("base");
    let base_ms = a.clock.wall_ms;
    a.set_text_at("edit from a", base_ms + 10);
    b.set_text_at("edit from b", base_ms + 20); // later wall time: b wins
    let snapshot_a = a.snapshot().unwrap();
    let snapshot_b = b.snapshot().unwrap();

    let on_a = a
        .merge_reporting_discarded_concurrent_edit(&snapshot_b)
        .unwrap();
    let on_b = b
        .merge_reporting_discarded_concurrent_edit(&snapshot_a)
        .unwrap();

    assert_eq!(
        on_a,
        Some(DiscardedConcurrentEdit {
            side: MergeDiscardedSide::Local,
            text: "edit from a".into()
        })
    );
    assert_eq!(
        on_b,
        Some(DiscardedConcurrentEdit {
            side: MergeDiscardedSide::Incoming,
            text: "edit from a".into()
        })
    );
    assert_eq!(a.text(), "edit from b");
    assert_eq!(
        a.snapshot().unwrap(),
        b.snapshot().unwrap(),
        "replicas converge"
    );
}

#[test]
fn concurrent_edits_with_identical_text_report_nothing() {
    let (mut a, mut b) = synced_pair("base");
    let base_ms = a.clock.wall_ms;
    a.set_text_at("same words", base_ms + 10);
    b.set_text_at("same words", base_ms + 20);

    let discarded = a
        .merge_reporting_discarded_concurrent_edit(&b.snapshot().unwrap())
        .unwrap();

    assert_eq!(
        discarded, None,
        "nothing is lost when both wrote the same text"
    );
}

#[test]
fn merged_state_is_not_concurrent_with_either_input_afterwards() {
    let (mut a, mut b) = synced_pair("base");
    let base_ms = a.clock.wall_ms;
    a.set_text_at("edit from a", base_ms + 10);
    b.set_text_at("edit from b", base_ms + 20);
    let stale_b = b.snapshot().unwrap();
    a.merge(&stale_b).unwrap();

    // b receiving the merged state must fast-forward, not report the conflict a second time.
    let discarded = b
        .merge_reporting_discarded_concurrent_edit(&a.snapshot().unwrap())
        .unwrap();
    assert_eq!(discarded, None);
    // And re-merging an already-incorporated snapshot is idempotent and silent.
    assert_eq!(
        a.merge_reporting_discarded_concurrent_edit(&stale_b)
            .unwrap(),
        None
    );
}
