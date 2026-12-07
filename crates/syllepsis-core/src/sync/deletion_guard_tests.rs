use super::*;

const DESTINATION: MassDeletionDestination<'static> = MassDeletionDestination {
    book_id: "book-1",
    provider: "local_folder",
    resolved_remote_root: "/remote",
};

fn guard() -> SyncMassDeletionGuardConfig {
    SyncMassDeletionGuardConfig {
        deletions_always_allowed_per_pass: 2,
        max_deletion_fraction_per_pass: 0.5,
    }
}

fn local_deletions(count: usize) -> Vec<SyncAction> {
    (0..count)
        .map(|n| SyncAction::DeleteLocal(format!("{n}.md")))
        .collect()
}

fn remote_deletions(count: usize) -> Vec<SyncAction> {
    (0..count)
        .map(|n| SyncAction::DeleteRemote(format!("{n}.md")))
        .collect()
}

fn guarded(
    actions: Vec<SyncAction>,
    local: usize,
    remote: usize,
    deletion_override: &DeletionOverride,
) -> CoreResult<Vec<SyncAction>> {
    guard_planned_deletions(
        actions,
        &SyncableFileCounts { local, remote },
        &DESTINATION,
        &guard(),
        deletion_override,
    )
}

fn refusal_of(result: CoreResult<Vec<SyncAction>>) -> MassDeletionRefusal {
    match result {
        Err(CoreError::MassDeletionRefused(refusal)) => *refusal,
        other => panic!("expected a mass-deletion refusal, got {other:?}"),
    }
}

#[test]
fn small_counts_pass_and_most_of_a_side_is_refused_in_both_directions() {
    let none = DeletionOverride::None;
    // At or under the always-allowed count, even when that is the whole side.
    assert!(guarded(local_deletions(2), 2, 5, &none).is_ok());
    assert!(guarded(remote_deletions(2), 5, 2, &none).is_ok());
    // Above it, allowed up to the fraction of the side deleted from...
    assert!(guarded(local_deletions(5), 10, 7, &none).is_ok());
    assert!(guarded(remote_deletions(5), 7, 10, &none).is_ok());
    // ...and refused past it.
    let local = refusal_of(guarded(local_deletions(6), 10, 7, &none));
    assert_eq!(local.direction, MassDeletionDirection::Local);
    assert_eq!(local.reason, MassDeletionReason::ExceedsDeletionLimit);
    assert_eq!((local.deletion_count, local.syncable_file_count), (6, 10));
    let remote = refusal_of(guarded(remote_deletions(3), 7, 3, &none));
    assert_eq!(remote.direction, MassDeletionDirection::Remote);
    assert_eq!(remote.syncable_file_count, 3);
}

#[test]
fn an_empty_opposite_side_refuses_any_deletion() {
    let local = refusal_of(guarded(local_deletions(1), 5, 0, &DeletionOverride::None));
    assert_eq!(local.reason, MassDeletionReason::OppositeSideEmpty);
    assert!(local.to_string().contains("remote is empty"), "{local}");
    let remote = refusal_of(guarded(remote_deletions(1), 0, 5, &DeletionOverride::None));
    assert_eq!(remote.reason, MassDeletionReason::OppositeSideEmpty);
    // An empty side with nothing to delete (first sync to a fresh folder) is fine.
    assert!(guarded(
        vec![SyncAction::Push("a.md".into())],
        1,
        0,
        &DeletionOverride::None
    )
    .is_ok());
}

type RefusalChange = Box<dyn Fn(&mut MassDeletionRefusal)>;

#[test]
fn fingerprint_covers_every_field_and_ignores_path_order() {
    let refusal = refusal_of(guarded(local_deletions(6), 10, 7, &DeletionOverride::None));
    assert_eq!(refusal.refusal_fingerprint, refusal_fingerprint(&refusal));
    assert_eq!(refusal.refusal_fingerprint.len(), 64);

    let mut reordered = refusal.clone();
    reordered.paths.reverse();
    assert_eq!(refusal_fingerprint(&reordered), refusal.refusal_fingerprint);

    let variants: Vec<RefusalChange> = vec![
        Box::new(|r| r.book_id.push('x')),
        Box::new(|r| r.provider.push('x')),
        Box::new(|r| r.resolved_remote_root.push('x')),
        Box::new(|r| r.direction = MassDeletionDirection::Remote),
        Box::new(|r| r.reason = MassDeletionReason::OppositeSideEmpty),
        Box::new(|r| r.paths[0].push('x')),
        Box::new(|r| r.deletion_count += 1),
        Box::new(|r| r.syncable_file_count += 1),
    ];
    for change in variants {
        let mut changed = refusal.clone();
        change(&mut changed);
        assert_ne!(refusal_fingerprint(&changed), refusal.refusal_fingerprint);
    }
}

#[test]
fn field_boundaries_are_framed_not_concatenated() {
    let refusal = refusal_of(guarded(local_deletions(6), 10, 7, &DeletionOverride::None));
    let mut shifted = refusal.clone();
    shifted.book_id = "book-1local_folder".into();
    shifted.provider = String::new();
    assert_ne!(refusal_fingerprint(&shifted), refusal.refusal_fingerprint);
}

#[test]
fn a_matching_confirmation_lifts_only_its_own_refusal() {
    let refusal = refusal_of(guarded(local_deletions(6), 10, 7, &DeletionOverride::None));
    let confirmed = DeletionOverride::PropagateConfirmedDeletions {
        refusal_fingerprint: refusal.refusal_fingerprint.clone(),
    };
    assert_eq!(
        guarded(local_deletions(6), 10, 7, &confirmed).unwrap(),
        local_deletions(6)
    );
    // A different deletion set recomputes a different fingerprint and still refuses.
    let changed = refusal_of(guarded(local_deletions(7), 10, 7, &confirmed));
    assert_ne!(changed.refusal_fingerprint, refusal.refusal_fingerprint);
    // The local confirmation does not lift a remote-direction refusal in the same pass.
    let mut both = local_deletions(6);
    both.extend((0..6).map(|n| SyncAction::DeleteRemote(format!("r{n}.md"))));
    let remote = refusal_of(guarded(both, 10, 10, &confirmed));
    assert_eq!(remote.direction, MassDeletionDirection::Remote);
}

#[test]
fn keep_files_turns_every_deletion_into_a_copy_back() {
    let actions = vec![
        SyncAction::DeleteLocal("a.md".into()),
        SyncAction::DeleteRemote("b.md".into()),
        SyncAction::Skip("c.md".into()),
    ];
    assert_eq!(
        guarded(actions, 2, 0, &DeletionOverride::KeepFiles).unwrap(),
        vec![
            SyncAction::Push("a.md".into()),
            SyncAction::Pull("b.md".into()),
            SyncAction::Skip("c.md".into()),
        ]
    );
}

#[test]
fn deletion_override_wire_format_is_tagged_by_kind() {
    let confirmed: DeletionOverride = serde_json::from_str(
        r#"{"kind":"propagate_confirmed_deletions","refusal_fingerprint":"abc"}"#,
    )
    .unwrap();
    assert_eq!(
        confirmed,
        DeletionOverride::PropagateConfirmedDeletions {
            refusal_fingerprint: "abc".into()
        }
    );
    let keep: DeletionOverride = serde_json::from_str(r#"{"kind":"keep_files"}"#).unwrap();
    assert_eq!(keep, DeletionOverride::KeepFiles);
    let none: DeletionOverride = serde_json::from_str(r#"{"kind":"none"}"#).unwrap();
    assert_eq!(none, DeletionOverride::None);
}
