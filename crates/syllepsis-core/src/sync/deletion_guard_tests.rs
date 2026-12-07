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
        .map(|n| SyncAction::DeleteRemote(format!("r{n}.md")))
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

fn confirmation_of(refusal: &MassDeletionRefusal) -> DeletionOverride {
    DeletionOverride::PropagateConfirmedDeletions {
        refusal_fingerprint: refusal.refusal_fingerprint.clone(),
    }
}

fn keep_of(refusal: &MassDeletionRefusal) -> DeletionOverride {
    DeletionOverride::KeepFiles {
        refusal_fingerprint: refusal.refusal_fingerprint.clone(),
    }
}

fn refused(
    direction: MassDeletionDirection,
    reason: MassDeletionReason,
) -> RefusedDeletionDirection {
    RefusedDeletionDirection { direction, reason }
}

#[test]
fn deletions_within_the_fraction_pass_and_most_of_a_side_is_refused_in_both_directions() {
    let none = DeletionOverride::None;
    assert!(guarded(local_deletions(2), 5, 7, &none).is_ok());
    assert!(guarded(remote_deletions(2), 7, 5, &none).is_ok());
    // Above the always-allowed count, allowed up to the fraction of the side deleted from...
    assert!(guarded(local_deletions(5), 10, 7, &none).is_ok());
    assert!(guarded(remote_deletions(5), 7, 10, &none).is_ok());
    // ...and refused past it.
    let local = refusal_of(guarded(local_deletions(6), 10, 7, &none));
    assert_eq!(
        local.refused_directions,
        vec![refused(
            MassDeletionDirection::Local,
            MassDeletionReason::ExceedsDeletionLimit
        )]
    );
    assert_eq!(
        (local.local_deletion_count, local.local_syncable_file_count),
        (6, 10)
    );
    let remote = refusal_of(guarded(remote_deletions(3), 7, 3, &none));
    assert_eq!(
        remote.refused_directions[0].direction,
        MassDeletionDirection::Remote
    );
    assert_eq!(remote.remote_syncable_file_count, 3);
}

#[test]
fn always_allowed_deletions_apply_only_when_enough_files_survive() {
    let none = DeletionOverride::None;
    // 3 notes, 2 deleted: above floor(0.5 × 3) = 1, and only 1 would survive (< 2).
    let local = refusal_of(guarded(local_deletions(2), 3, 3, &none));
    assert_eq!(
        local.refused_directions[0].reason,
        MassDeletionReason::ExceedsDeletionLimit
    );
    refusal_of(guarded(remote_deletions(2), 3, 3, &none));
    // 10 notes, 2 deleted.
    assert!(guarded(local_deletions(2), 10, 10, &none).is_ok());
    // 4 notes, 2 deleted: exactly floor(0.5 × 4).
    assert!(guarded(local_deletions(2), 4, 4, &none).is_ok());
    // Large books: the fraction alone decides.
    assert!(guarded(local_deletions(400), 1000, 1000, &none).is_ok());
    refusal_of(guarded(local_deletions(600), 1000, 1000, &none));
    // One of three is within the fraction; the only note of a one-note book is not.
    assert!(guarded(local_deletions(1), 3, 3, &none).is_ok());
    refusal_of(guarded(local_deletions(1), 1, 1, &none));
}

#[test]
fn always_allowed_deletions_admit_a_few_past_a_low_fraction() {
    let low_fraction = SyncMassDeletionGuardConfig {
        deletions_always_allowed_per_pass: 2,
        max_deletion_fraction_per_pass: 0.1,
    };
    let reason = |deletions, side| deletion_refusal_reason(deletions, side, side, &low_fraction);
    // floor(0.1 × 5) = 0, but 2 deletions leave 3 (>= 2) files.
    assert_eq!(reason(2, 5), None);
    // 2 deletions leaving 1 file, and 3 deletions (> always) are refused.
    assert_eq!(reason(2, 3), Some(MassDeletionReason::ExceedsDeletionLimit));
    assert_eq!(
        reason(3, 10),
        Some(MassDeletionReason::ExceedsDeletionLimit)
    );
}

#[test]
fn an_empty_opposite_side_refuses_any_deletion() {
    let local = refusal_of(guarded(local_deletions(1), 5, 0, &DeletionOverride::None));
    assert_eq!(
        local.refused_directions[0].reason,
        MassDeletionReason::OppositeSideEmpty
    );
    assert!(local.to_string().contains("remote is empty"), "{local}");
    let remote = refusal_of(guarded(remote_deletions(1), 0, 5, &DeletionOverride::None));
    assert_eq!(
        remote.refused_directions[0].reason,
        MassDeletionReason::OppositeSideEmpty
    );
    // An empty side with nothing to delete (first sync to a fresh folder) is fine.
    assert!(guarded(
        vec![SyncAction::Push("a.md".into())],
        1,
        0,
        &DeletionOverride::None
    )
    .is_ok());
}

#[test]
fn a_refusal_lists_the_small_allowed_deletions_of_the_other_side_too() {
    let mut actions = local_deletions(6);
    actions.push(SyncAction::DeleteRemote("small.md".into()));
    let refusal = refusal_of(guarded(actions, 10, 10, &DeletionOverride::None));
    assert_eq!(refusal.refused_directions.len(), 1);
    assert_eq!(refusal.local_deletion_count, 6);
    assert_eq!(refusal.remote_deletion_paths, vec!["small.md".to_string()]);
    assert_eq!(refusal.remote_deletion_count, 1);
    assert_eq!(refusal.remote_syncable_file_count, 10);
}

#[test]
fn a_refusal_in_both_directions_is_confirmed_in_one_step() {
    let mut both = local_deletions(6);
    both.extend(remote_deletions(6));
    let refusal = refusal_of(guarded(both.clone(), 10, 10, &DeletionOverride::None));
    assert_eq!(
        refusal.refused_directions,
        vec![
            refused(
                MassDeletionDirection::Local,
                MassDeletionReason::ExceedsDeletionLimit
            ),
            refused(
                MassDeletionDirection::Remote,
                MassDeletionReason::ExceedsDeletionLimit
            ),
        ]
    );
    let message = refusal.to_string();
    assert!(
        message.contains("6 of 10 local") && message.contains("6 of 10 remote"),
        "{message}"
    );
    assert_eq!(
        guarded(both.clone(), 10, 10, &confirmation_of(&refusal)).unwrap(),
        both
    );
}

#[test]
fn keep_files_converts_exactly_the_refused_set_in_both_directions() {
    let actions = vec![
        SyncAction::DeleteLocal("a.md".into()),
        SyncAction::DeleteLocal("b.md".into()),
        SyncAction::DeleteRemote("c.md".into()),
        SyncAction::Skip("d.md".into()),
        SyncAction::Push("e.md".into()),
    ];
    // Local side of 3 loses 2 (refused); the single remote deletion is listed with it.
    let refusal = refusal_of(guarded(actions.clone(), 3, 10, &DeletionOverride::None));
    assert_eq!(refusal.refused_directions.len(), 1);
    assert_eq!(
        guarded(actions, 3, 10, &keep_of(&refusal)).unwrap(),
        vec![
            SyncAction::Push("a.md".into()),
            SyncAction::Push("b.md".into()),
            SyncAction::Pull("c.md".into()),
            SyncAction::Skip("d.md".into()),
            SyncAction::Push("e.md".into()),
        ]
    );
}

#[test]
fn a_stale_answer_of_either_kind_is_refused_again() {
    let refusal = refusal_of(guarded(local_deletions(6), 10, 7, &DeletionOverride::None));
    for answer in [confirmation_of(&refusal), keep_of(&refusal)] {
        // One more local deletion: a different set.
        let changed = refusal_of(guarded(local_deletions(7), 10, 7, &answer));
        assert_ne!(changed.refusal_fingerprint, refusal.refusal_fingerprint);
        // A small remote deletion appearing alongside is also a different set.
        let mut with_remote = local_deletions(6);
        with_remote.push(SyncAction::DeleteRemote("new.md".into()));
        let changed = refusal_of(guarded(with_remote, 10, 7, &answer));
        assert_ne!(changed.refusal_fingerprint, refusal.refusal_fingerprint);
    }
}

/// Keep promises the user keeps the files: when the set shrinks under the limits before the
/// answer lands, the remaining deletions are not applied unasked but refused again.
#[test]
fn keep_on_a_set_that_shrank_under_the_limit_is_refused_again_then_kept() {
    let refusal = refusal_of(guarded(local_deletions(6), 10, 7, &DeletionOverride::None));
    // One local deletion is now within the fraction: no guard trips, but it was not the set kept.
    let shrunk = refusal_of(guarded(local_deletions(1), 10, 7, &keep_of(&refusal)));
    assert_eq!(shrunk.local_deletion_paths, vec!["0.md".to_string()]);
    assert_eq!(
        shrunk.refused_directions,
        vec![refused(
            MassDeletionDirection::Local,
            MassDeletionReason::DeletionSetChangedSinceAnswer
        )]
    );
    assert_ne!(shrunk.refusal_fingerprint, refusal.refusal_fingerprint);
    // Keep on the new fingerprint keeps exactly the smaller set.
    assert_eq!(
        guarded(local_deletions(1), 10, 7, &keep_of(&shrunk)).unwrap(),
        vec![SyncAction::Push("0.md".into())]
    );
    // Confirming it applies it.
    assert_eq!(
        guarded(local_deletions(1), 10, 7, &confirmation_of(&shrunk)).unwrap(),
        local_deletions(1)
    );
    // Without an answer the small set runs as usual.
    assert_eq!(
        guarded(local_deletions(1), 10, 7, &DeletionOverride::None).unwrap(),
        local_deletions(1)
    );
}

#[test]
fn an_answer_to_a_pass_that_now_deletes_nothing_runs_it() {
    let refusal = refusal_of(guarded(local_deletions(6), 10, 7, &DeletionOverride::None));
    let actions = vec![SyncAction::Push("a.md".into())];
    for answer in [confirmation_of(&refusal), keep_of(&refusal)] {
        assert_eq!(guarded(actions.clone(), 10, 7, &answer).unwrap(), actions);
    }
}

#[test]
fn an_answer_without_a_book_id_is_an_error() {
    let refusal = refusal_of(guarded(local_deletions(6), 10, 7, &DeletionOverride::None));
    let without_book = MassDeletionDestination {
        book_id: "",
        ..DESTINATION
    };
    for answer in [confirmation_of(&refusal), keep_of(&refusal)] {
        let result = guard_planned_deletions(
            local_deletions(6),
            &SyncableFileCounts {
                local: 10,
                remote: 7,
            },
            &without_book,
            &guard(),
            &answer,
        );
        assert!(
            matches!(result, Err(CoreError::Sync(ref message)) if message.contains("notebook id")),
            "{result:?}"
        );
    }
}

type RefusalChange = Box<dyn Fn(&mut MassDeletionRefusal)>;

#[test]
fn fingerprint_covers_every_field_and_ignores_path_order() {
    let mut actions = local_deletions(6);
    actions.extend(remote_deletions(2));
    let refusal = refusal_of(guarded(actions, 10, 7, &DeletionOverride::None));
    assert_eq!(refusal.refusal_fingerprint, refusal_fingerprint(&refusal));
    assert_eq!(refusal.refusal_fingerprint.len(), 64);

    let mut reordered = refusal.clone();
    reordered.local_deletion_paths.reverse();
    reordered.remote_deletion_paths.reverse();
    assert_eq!(refusal_fingerprint(&reordered), refusal.refusal_fingerprint);

    let variants: Vec<RefusalChange> = vec![
        Box::new(|r| r.book_id.push('x')),
        Box::new(|r| r.provider.push('x')),
        Box::new(|r| r.resolved_remote_root.push('x')),
        Box::new(|r| r.refused_directions[0].direction = MassDeletionDirection::Remote),
        Box::new(|r| r.refused_directions[0].reason = MassDeletionReason::OppositeSideEmpty),
        Box::new(|r| {
            r.refused_directions.push(refused(
                MassDeletionDirection::Remote,
                MassDeletionReason::ExceedsDeletionLimit,
            ))
        }),
        Box::new(|r| r.local_deletion_paths[0].push('x')),
        Box::new(|r| r.remote_deletion_paths[0].push('x')),
        Box::new(|r| r.local_deletion_count += 1),
        Box::new(|r| r.remote_deletion_count += 1),
        Box::new(|r| r.local_syncable_file_count += 1),
        Box::new(|r| r.remote_syncable_file_count += 1),
        // A path moved from one side's list to the other's.
        Box::new(|r| {
            let moved = r.local_deletion_paths.pop().unwrap();
            r.remote_deletion_paths.push(moved);
        }),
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
    let keep: DeletionOverride =
        serde_json::from_str(r#"{"kind":"keep_files","refusal_fingerprint":"abc"}"#).unwrap();
    assert_eq!(
        keep,
        DeletionOverride::KeepFiles {
            refusal_fingerprint: "abc".into()
        }
    );
    assert!(serde_json::from_str::<DeletionOverride>(r#"{"kind":"keep_files"}"#).is_err());
    let none: DeletionOverride = serde_json::from_str(r#"{"kind":"none"}"#).unwrap();
    assert_eq!(none, DeletionOverride::None);
}
