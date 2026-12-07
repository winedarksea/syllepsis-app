//! A mass deletion in either direction is refused before anything is touched, with one refusal
//! covering the pass's whole deletion set and bound to its destination: only an answer carrying
//! that exact fingerprint applies, propagating the set or re-creating the missing side instead.

use super::*;
use crate::error::CoreError;
use crate::sync::{
    refusal_fingerprint, DeletionOverride, MassDeletionDirection, MassDeletionReason,
    MassDeletionRefusal,
};

mod both_directions;

const NOTE_COUNT: usize = 6;

fn engine_with(device: &Device, deletion_override: DeletionOverride) -> SyncEngine {
    device
        .engine()
        .with_book_id(device.book.metadata.book_id.clone())
        .with_deletion_override(deletion_override)
}

fn refusal_of(result: CoreResult<SyncReport>) -> MassDeletionRefusal {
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

fn refused_directions_of(refusal: &MassDeletionRefusal) -> Vec<MassDeletionDirection> {
    refusal
        .refused_directions
        .iter()
        .map(|refused| refused.direction)
        .collect()
}

/// A device with [`NOTE_COUNT`] synced notes, then all of them deleted from the remote folder by
/// hand (another device, a wrong folder): the next pass plans a local deletion for each.
fn notes_deleted_from_the_remote() -> (tempfile::TempDir, Device, Vec<crate::id::NoteId>) {
    let (tmp, a, mut ids) = notes_deleted_from_the_remote_but(0);
    ids.truncate(NOTE_COUNT);
    (tmp, a, ids)
}

/// As [`notes_deleted_from_the_remote`], plus `kept_on_remote` more synced notes left on the
/// remote (returned after the deleted ones).
fn notes_deleted_from_the_remote_but(
    kept_on_remote: usize,
) -> (tempfile::TempDir, Device, Vec<crate::id::NoteId>) {
    let (tmp, a, _b) = two_devices();
    let ids: Vec<_> = (0..NOTE_COUNT + kept_on_remote)
        .map(|n| add_note(&a, &format!("note {n}"), &format!("body {n}")))
        .collect();
    a.sync();
    for id in &ids[..NOTE_COUNT] {
        std::fs::remove_file(a.remote.join(note_rel(id))).unwrap();
    }
    (tmp, a, ids)
}

fn assert_bodies_intact(device: &Device, ids: &[crate::id::NoteId]) {
    device.book.store.refresh().unwrap();
    for (n, id) in ids.iter().enumerate() {
        assert_eq!(body_of(&device.book, id), format!("body {n}"));
    }
}

#[test]
fn a_local_mass_deletion_refusal_names_its_destination_and_carries_a_fingerprint() {
    let (_tmp, a, ids) = notes_deleted_from_the_remote();

    let refusal = refusal_of(engine_with(&a, DeletionOverride::None).sync());

    assert_eq!(
        refused_directions_of(&refusal),
        [MassDeletionDirection::Local]
    );
    assert_eq!(
        refusal.refused_directions[0].reason,
        MassDeletionReason::ExceedsDeletionLimit
    );
    assert_eq!(refusal.book_id, a.book.metadata.book_id);
    assert_eq!(refusal.provider, crate::sync::LOCAL_FOLDER_ID);
    assert_eq!(
        refusal.resolved_remote_root,
        a.remote.canonicalize().unwrap().display().to_string()
    );
    let mut expected_paths: Vec<String> = ids.iter().map(note_rel).collect();
    expected_paths.sort();
    assert_eq!(refusal.local_deletion_paths, expected_paths);
    assert_eq!(refusal.local_deletion_count, NOTE_COUNT);
    assert!(refusal.remote_deletion_paths.is_empty());
    assert!(refusal.local_syncable_file_count >= NOTE_COUNT);
    assert_eq!(refusal.refusal_fingerprint, refusal_fingerprint(&refusal));
    assert_bodies_intact(&a, &ids);
    assert!(
        !sync_trash_dir(&a.book.root).exists(),
        "refused, not trashed"
    );
}

#[test]
fn the_matching_confirmation_moves_the_files_to_the_sync_trash() {
    let (_tmp, a, ids) = notes_deleted_from_the_remote();
    let refusal = refusal_of(engine_with(&a, DeletionOverride::None).sync());

    let report = engine_with(&a, confirmation_of(&refusal)).sync().unwrap();

    assert_eq!(report.deleted_local.len(), NOTE_COUNT, "{report:?}");
    assert!(ids.iter().all(|id| !note_file(&a.book, id).exists()));
    assert!(sync_trash_dir(&a.book.root).exists());
}

#[test]
fn a_stale_fingerprint_or_changed_deletion_set_still_refuses() {
    let (_tmp, a, ids) = notes_deleted_from_the_remote_but(1);
    let refusal = refusal_of(engine_with(&a, DeletionOverride::None).sync());

    // A made-up fingerprint never lifts the guard, whichever answer carries it.
    for made_up in [
        DeletionOverride::PropagateConfirmedDeletions {
            refusal_fingerprint: "0".repeat(64),
        },
        DeletionOverride::KeepFiles {
            refusal_fingerprint: "0".repeat(64),
        },
    ] {
        assert_eq!(refusal_of(engine_with(&a, made_up).sync()), refusal);
    }

    // The same deletions under another book id are another destination.
    let other_book = a
        .engine()
        .with_book_id("another-book")
        .with_deletion_override(confirmation_of(&refusal));
    assert_ne!(
        refusal_of(other_book.sync()).refusal_fingerprint,
        refusal.refusal_fingerprint
    );

    // One more remote deletion after the dialog opened: the answered set is stale, for a
    // confirmation and for keep alike.
    std::fs::remove_file(a.remote.join(note_rel(&ids[NOTE_COUNT]))).unwrap();
    for stale_answer in [confirmation_of(&refusal), keep_of(&refusal)] {
        let changed = refusal_of(engine_with(&a, stale_answer).sync());
        assert_eq!(changed.local_deletion_count, NOTE_COUNT + 1);
        assert_ne!(changed.refusal_fingerprint, refusal.refusal_fingerprint);
    }

    assert_bodies_intact(&a, &ids);
    assert!(
        !sync_trash_dir(&a.book.root).exists(),
        "refused, not trashed"
    );
}

#[test]
fn keep_files_re_uploads_the_local_side() {
    let (_tmp, a, ids) = notes_deleted_from_the_remote();
    let refusal = refusal_of(engine_with(&a, DeletionOverride::None).sync());

    let report = engine_with(&a, keep_of(&refusal)).sync().unwrap();

    assert_eq!(report.pushed.len(), NOTE_COUNT, "{report:?}");
    assert!(report.deleted_local.is_empty());
    assert!(ids.iter().all(|id| a.remote.join(note_rel(id)).exists()));
    assert_bodies_intact(&a, &ids);
    assert!(a.sync().is_noop());
}

/// Keep is a promise to keep the files: if most of the set comes back before the answer lands,
/// the one deletion left (within the ordinary limits) is refused again, not applied unasked.
#[test]
fn keep_on_a_set_that_shrank_under_the_limit_is_refused_again_and_nothing_is_trashed() {
    let (_tmp, a, ids) = notes_deleted_from_the_remote();
    let refusal = refusal_of(engine_with(&a, DeletionOverride::None).sync());
    for id in &ids[1..] {
        std::fs::copy(note_file(&a.book, id), a.remote.join(note_rel(id))).unwrap();
    }

    let shrunk = refusal_of(engine_with(&a, keep_of(&refusal)).sync());
    assert_eq!(shrunk.local_deletion_paths, vec![note_rel(&ids[0])]);
    assert_eq!(
        shrunk.refused_directions[0].reason,
        MassDeletionReason::DeletionSetChangedSinceAnswer
    );
    assert_bodies_intact(&a, &ids);
    assert!(
        !sync_trash_dir(&a.book.root).exists(),
        "refused, not trashed"
    );

    let report = engine_with(&a, keep_of(&shrunk)).sync().unwrap();
    assert!(report.deleted_local.is_empty(), "{report:?}");
    assert!(a.remote.join(note_rel(&ids[0])).exists());
    assert_bodies_intact(&a, &ids);
}

/// Notes kept in a `notes/` folder that then vanishes locally (moved, evicted by a cloud drive):
/// the planner would delete every quiet remote copy, and the remote-direction guard refuses.
#[test]
fn a_missing_local_notes_dir_triggers_the_remote_direction_guard_and_keep_re_pulls_it() {
    let (_tmp, a, _b) = two_devices();
    let notes_dir = a.book.root.join("notes");
    std::fs::create_dir_all(&notes_dir).unwrap();
    let ids: Vec<_> = (0..NOTE_COUNT)
        .map(|n| add_note(&a, &format!("note {n}"), &format!("body {n}")))
        .collect();
    for id in &ids {
        std::fs::rename(note_file(&a.book, id), notes_dir.join(note_rel(id))).unwrap();
    }
    a.sync();
    let remote_copies: Vec<PathBuf> = ids
        .iter()
        .map(|id| a.remote.join("notes").join(note_rel(id)))
        .collect();
    assert!(remote_copies.iter().all(|path| path.exists()));

    std::fs::remove_dir_all(&notes_dir).unwrap();
    let refusal = refusal_of(engine_with(&a, DeletionOverride::None).sync());
    assert_eq!(
        refused_directions_of(&refusal),
        [MassDeletionDirection::Remote]
    );
    assert_eq!(refusal.remote_deletion_count, NOTE_COUNT);
    assert!(refusal
        .remote_deletion_paths
        .iter()
        .all(|path| path.starts_with("notes/")));
    assert!(
        remote_copies.iter().all(|path| path.exists()),
        "refused before any remote delete"
    );

    let report = engine_with(&a, keep_of(&refusal)).sync().unwrap();
    assert_eq!(report.pulled.len(), NOTE_COUNT, "{report:?}");
    assert!(report.deleted_remote.is_empty());
    for (n, id) in ids.iter().enumerate() {
        let restored = std::fs::read_to_string(notes_dir.join(note_rel(id))).unwrap();
        assert!(restored.contains(&format!("body {n}")), "{restored}");
    }
}

#[test]
fn an_empty_remote_with_keep_files_pushes_everything() {
    let (_tmp, a, _b) = two_devices();
    let ids: Vec<_> = (0..NOTE_COUNT)
        .map(|n| add_note(&a, &format!("note {n}"), &format!("body {n}")))
        .collect();
    a.sync();
    std::fs::remove_dir_all(&a.remote).unwrap();
    std::fs::create_dir_all(&a.remote).unwrap();

    let refusal = refusal_of(engine_with(&a, DeletionOverride::None).sync());
    assert_eq!(
        refusal.refused_directions[0].reason,
        MassDeletionReason::OppositeSideEmpty
    );

    let report = engine_with(&a, keep_of(&refusal)).sync().unwrap();
    assert!(report.deleted_local.is_empty(), "{report:?}");
    assert!(ids.iter().all(|id| a.remote.join(note_rel(id)).exists()));
    assert!(a
        .remote
        .join(crate::storage::layout::BOOK_META_FILE)
        .exists());
    assert_bodies_intact(&a, &ids);
    assert!(a.sync().is_noop());
}
