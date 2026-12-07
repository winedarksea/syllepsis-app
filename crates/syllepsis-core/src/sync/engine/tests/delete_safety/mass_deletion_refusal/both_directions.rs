//! A pass deleting on both sides is refused once, for its whole deletion set: one answer settles
//! both directions, and a small deletion on the side that tripped nothing is listed and answered
//! with the rest instead of applied unseen.

use super::*;

/// [`NOTE_COUNT`] notes at the book root and [`NOTE_COUNT`] more in `notes/`, synced; then the
/// root notes vanish from the remote and the `notes/` folder vanishes locally. The next pass
/// plans a local deletion for each root note and a remote deletion for each `notes/` note.
fn notes_vanished_on_both_sides() -> (
    tempfile::TempDir,
    Device,
    Vec<crate::id::NoteId>,
    Vec<crate::id::NoteId>,
) {
    let (tmp, a, _b) = two_devices();
    let notes_dir = a.book.root.join("notes");
    std::fs::create_dir_all(&notes_dir).unwrap();
    let root_ids: Vec<_> = (0..NOTE_COUNT)
        .map(|n| add_note(&a, &format!("root {n}"), &format!("body {n}")))
        .collect();
    let folder_ids: Vec<_> = (0..NOTE_COUNT)
        .map(|n| add_note(&a, &format!("folder {n}"), &format!("folder body {n}")))
        .collect();
    for id in &folder_ids {
        std::fs::rename(note_file(&a.book, id), notes_dir.join(note_rel(id))).unwrap();
    }
    a.sync();
    for id in &root_ids {
        std::fs::remove_file(a.remote.join(note_rel(id))).unwrap();
    }
    std::fs::remove_dir_all(&notes_dir).unwrap();
    (tmp, a, root_ids, folder_ids)
}

#[test]
fn a_refusal_in_both_directions_is_confirmed_in_one_step() {
    let (_tmp, a, root_ids, folder_ids) = notes_vanished_on_both_sides();

    let refusal = refusal_of(engine_with(&a, DeletionOverride::None).sync());
    assert_eq!(
        refused_directions_of(&refusal),
        [MassDeletionDirection::Local, MassDeletionDirection::Remote]
    );
    assert_eq!(refusal.local_deletion_count, NOTE_COUNT);
    assert_eq!(refusal.remote_deletion_count, NOTE_COUNT);

    let report = engine_with(&a, confirmation_of(&refusal)).sync().unwrap();
    assert_eq!(report.deleted_local.len(), NOTE_COUNT, "{report:?}");
    assert_eq!(report.deleted_remote.len(), NOTE_COUNT, "{report:?}");
    assert!(root_ids.iter().all(|id| !note_file(&a.book, id).exists()));
    assert!(folder_ids
        .iter()
        .all(|id| !a.remote.join("notes").join(note_rel(id)).exists()));
    assert!(a.sync().is_noop());
}

#[test]
fn keep_files_restores_both_directions_in_one_step() {
    let (_tmp, a, root_ids, folder_ids) = notes_vanished_on_both_sides();
    let refusal = refusal_of(engine_with(&a, DeletionOverride::None).sync());

    let report = engine_with(&a, keep_of(&refusal)).sync().unwrap();
    assert_eq!(report.pushed.len(), NOTE_COUNT, "{report:?}");
    assert_eq!(report.pulled.len(), NOTE_COUNT, "{report:?}");
    assert!(root_ids
        .iter()
        .all(|id| a.remote.join(note_rel(id)).exists()));
    assert!(folder_ids
        .iter()
        .all(|id| a.book.root.join("notes").join(note_rel(id)).exists()));
    assert!(a.sync().is_noop());
}

/// Most notes vanish from the remote (refused) while one note is deleted on this device (within
/// the limits): the refusal lists the local deletion too, and keep restores exactly the listed
/// set — the remote copy comes back down instead of being deleted unseen.
#[test]
fn a_small_deletion_in_the_other_direction_is_shown_and_kept_with_the_rest() {
    let (_tmp, a, ids) = notes_deleted_from_the_remote_but(1);
    let deleted_here = &ids[NOTE_COUNT];
    std::fs::remove_file(note_file(&a.book, deleted_here)).unwrap();

    let refusal = refusal_of(engine_with(&a, DeletionOverride::None).sync());
    assert_eq!(
        refused_directions_of(&refusal),
        [MassDeletionDirection::Local]
    );
    assert_eq!(refusal.remote_deletion_paths, vec![note_rel(deleted_here)]);
    assert!(
        a.remote.join(note_rel(deleted_here)).exists(),
        "refused before the small remote deletion too"
    );

    let report = engine_with(&a, keep_of(&refusal)).sync().unwrap();
    assert_eq!(report.pushed.len(), NOTE_COUNT, "{report:?}");
    assert_eq!(report.pulled, vec![note_rel(deleted_here)], "{report:?}");
    assert!(report.deleted_remote.is_empty());
    assert_bodies_intact(&a, &ids);
}

#[test]
fn a_confirmation_applies_the_small_other_direction_deletion_it_listed() {
    let (_tmp, a, ids) = notes_deleted_from_the_remote_but(1);
    let deleted_here = &ids[NOTE_COUNT];
    std::fs::remove_file(note_file(&a.book, deleted_here)).unwrap();
    let refusal = refusal_of(engine_with(&a, DeletionOverride::None).sync());

    let report = engine_with(&a, confirmation_of(&refusal)).sync().unwrap();
    assert_eq!(report.deleted_local.len(), NOTE_COUNT, "{report:?}");
    assert_eq!(report.deleted_remote, vec![note_rel(deleted_here)]);
}
