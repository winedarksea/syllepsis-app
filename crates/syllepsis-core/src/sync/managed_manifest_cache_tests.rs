//! The manifest lists each note once, and a lost state cache does not make sync rewrite notes.

use super::safety::note_synced_to_second_device;
use super::*;
use crate::model::ObjectType;

#[test]
fn note_reconstructed_beside_an_unparseable_note_is_listed_once_in_the_manifest() {
    let tmp = tempfile::tempdir().unwrap();
    let (a, b, remote, broken_on_b) = note_synced_to_second_device(tmp.path());
    let broken_path = b.root.join(layout::note_filename(&broken_on_b.id));
    std::fs::write(
        &broken_path,
        format!(
            "---\nid: {}\ntype: not_a_real_type\n---\nbroken",
            broken_on_b.id
        ),
    )
    .unwrap();
    let mut second = a.new_note(ObjectType::Note, "second").unwrap();
    second.body = "second body".into();
    a.save_note(&second).unwrap();
    let remote = ManagedCloudSyncEngine::new(&a, remote, "memory")
        .into_store_after_sync()
        .unwrap();

    let mut engine = ManagedCloudSyncEngine::new(&b, remote, "memory");
    let report = engine.sync().unwrap();
    let manifest = engine.load_manifest().unwrap().unwrap();

    assert_eq!(
        report.reconstructed_notes,
        vec![second.id.as_str().to_string()]
    );
    let listings = manifest
        .notes
        .iter()
        .filter(|record| record.note.id == second.id)
        .count();
    assert_eq!(listings, 1);
}

#[test]
fn lost_state_cache_does_not_count_known_patches_as_new() {
    let tmp = tempfile::tempdir().unwrap();
    let (_a, b, remote, note) = note_synced_to_second_device(tmp.path());
    let note_path = b.root.join(layout::note_filename(&note.id));
    let bytes_before = std::fs::read(&note_path).unwrap();
    std::fs::remove_file(state::state_path(&b.root, "memory")).unwrap();

    let mut engine = ManagedCloudSyncEngine::new(&b, remote, "memory");
    let report = engine.sync().unwrap();

    assert!(
        report.downloaded_patches.is_empty(),
        "patches the sidecar already holds are not new: {:?}",
        report.downloaded_patches
    );
    assert_eq!(std::fs::read(&note_path).unwrap(), bytes_before);
}
