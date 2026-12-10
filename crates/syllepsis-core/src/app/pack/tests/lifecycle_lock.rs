//! A lifecycle lock (UnlockDelay, FactCheckGate) means "rewrites become proposals": pack import
//! must never replace the body of such a note directly, whatever the classification or the
//! requested resolution.

use super::*;
use crate::model::metadata::LockMode;

fn set_lifecycle_lock(book: &Book, note_id: &str, lock: LockMode) {
    let id = NoteId::parse(note_id).unwrap();
    let mut note = book.store.read_note(&id).unwrap();
    note.metadata.lifecycle.lock = lock;
    book.save_note(&note).unwrap();
}

fn proposal_bodies_for(book: &Book, note_id: &str) -> Vec<String> {
    book.read_all_commentary_notes()
        .unwrap()
        .into_iter()
        .filter(|child| {
            child.commentary.as_ref().is_some_and(|meta| {
                meta.parent_note_id.as_str() == note_id && meta.kind == CommentaryKind::Proposal
            })
        })
        .map(|child| child.body)
        .collect()
}

#[test]
fn unchanged_lifecycle_locked_note_is_never_auto_updated() {
    for lock in [LockMode::UnlockDelay, LockMode::FactCheckGate] {
        let fixture = version_update_fixture();
        set_lifecycle_lock(&fixture.target, &fixture.note_id, lock);

        let preview = preview_import(&fixture.target, &fixture.pack_v2).unwrap();
        assert_eq!(preview.notes[0].status, ImportStatus::LocallyModified);
        assert!(preview.notes[0].locked, "{lock:?}: previewed as locked");
        assert_eq!(
            preview.notes[0].available_resolutions,
            vec![
                NoteResolution::Skip,
                NoteResolution::Commentary,
                NoteResolution::Duplicate
            ],
            "{lock:?}: Overwrite/Merge must not be offered"
        );

        import_pack(&fixture.target, &fixture.pack_v2, &fixture.base_options).unwrap();

        let after = get_note(&fixture.target, &fixture.note_id).unwrap();
        assert_eq!(after.body, "v1 body", "{lock:?}: body rewritten");
        assert_eq!(after.title, "Compost", "{lock:?}: title rewritten");
    }
}

#[test]
fn overwrite_and_merge_of_a_lifecycle_locked_note_become_a_proposal() {
    for resolution in [NoteResolution::Overwrite, NoteResolution::Merge] {
        let fixture = version_update_fixture();
        set_lifecycle_lock(&fixture.target, &fixture.note_id, LockMode::UnlockDelay);
        let options = option_with_resolution(&fixture.base_options, &fixture.note_id, resolution);

        let report = import_pack(&fixture.target, &fixture.pack_v2, &options).unwrap();

        assert_eq!(
            report.commentary_created,
            vec![fixture.note_id.clone()],
            "{resolution:?}"
        );
        assert!(report.overwritten.is_empty() && report.merged.is_empty());
        assert_eq!(
            get_note(&fixture.target, &fixture.note_id).unwrap().body,
            "v1 body",
            "{resolution:?}: locked body rewritten"
        );
        assert_eq!(
            proposal_bodies_for(&fixture.target, &fixture.note_id),
            vec!["v1.1 body".to_string()],
            "{resolution:?}: the pack text must be kept as a proposal"
        );
        // The baseline still describes v1, so the pack change stays pending, not absorbed.
        assert_eq!(pack_manifest(&fixture.target).version, "1.0.0");
    }
}

#[test]
fn commentary_resolution_on_a_lifecycle_locked_note_keeps_both_texts() {
    let fixture = version_update_fixture();
    set_lifecycle_lock(&fixture.target, &fixture.note_id, LockMode::FactCheckGate);
    let options = option_with_resolution(
        &fixture.base_options,
        &fixture.note_id,
        NoteResolution::Commentary,
    );

    import_pack(&fixture.target, &fixture.pack_v2, &options).unwrap();

    assert_eq!(
        get_note(&fixture.target, &fixture.note_id).unwrap().body,
        "v1 body"
    );
    assert_eq!(
        proposal_bodies_for(&fixture.target, &fixture.note_id),
        vec!["v1.1 body".to_string()]
    );
}
