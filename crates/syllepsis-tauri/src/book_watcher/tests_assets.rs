//! An image file changed outside the app re-embeds the Picture note it belongs to.

use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;

use syllepsis_core::app::image_assets::import_image_object;
use syllepsis_core::id::NoteId;
use syllepsis_core::storage::NoteStore;
use syllepsis_core::sync::AssetRegistry;

use super::resolve::resolve_external_changes;
use super::tests::{batch, book_root, edit_externally, saved_note, state_with_open_book};
use super::*;

/// Two different real PNGs from the core crate's embedding fixtures.
const FIRST_PICTURE: &str = "red_disc_640x480.png";
const SECOND_PICTURE: &str = "blue_stripes_300x1200.png";

fn fixture_picture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../syllepsis-core/tests/fixtures/embeddinggemma2/images")
        .join(name)
}

/// Import a picture; returns its note id and its asset's book-relative path.
fn imported_picture(book: &syllepsis_core::storage::Book, source_dir: &Path) -> (String, String) {
    let source = source_dir.join("photo.png");
    std::fs::copy(fixture_picture(FIRST_PICTURE), &source).unwrap();
    let dto = import_image_object(book, source.to_str().unwrap(), None).unwrap();
    let note = book
        .store
        .read_note(&NoteId::parse(&dto.id).unwrap())
        .unwrap();
    let relative = AssetRegistry::scan(&book.root)
        .unwrap()
        .resolve(&note.asset.unwrap().uuid)
        .unwrap()
        .to_string();
    (dto.id, relative)
}

#[test]
fn a_replaced_picture_file_queues_its_note_without_reloading_views() {
    let directory = tempfile::tempdir().unwrap();
    let state = state_with_open_book(directory.path());
    let (note_id, asset_path) = {
        let guard = lock_book(&state.book);
        imported_picture(guard.as_ref().unwrap(), directory.path())
    };
    std::fs::copy(
        fixture_picture(SECOND_PICTURE),
        book_root(&state).join(&asset_path),
    )
    .unwrap();

    let payload = apply_external_changes(
        &state,
        &book_root(&state),
        &batch(&[&asset_path]),
        &AtomicBool::new(false),
    );
    assert!(payload.is_none(), "no note file changed: no view reload");
    assert_eq!(state.local_ai.pending_note_job_ids(), vec![note_id]);
}

#[test]
fn asset_changes_are_resolved_off_lock_and_uuid_sidecars_are_ignored() {
    let directory = tempfile::tempdir().unwrap();
    let state = state_with_open_book(directory.path());
    let guard = lock_book(&state.book);
    let book = guard.as_ref().unwrap();
    let (_note_id, asset_path) = imported_picture(book, directory.path());

    let resolution = resolve_external_changes(book, &BTreeSet::from([asset_path.clone()])).unwrap();
    // Only the path is recorded under the lock; matching it to notes happens after release.
    assert_eq!(
        resolution.changed_asset_paths,
        BTreeSet::from([asset_path.clone()])
    );
    assert!(!resolution.note_files_changed);
    let uuid_only =
        resolve_external_changes(book, &BTreeSet::from([format!("{asset_path}.uuid")])).unwrap();
    assert!(uuid_only.is_empty());
}

#[test]
fn an_unreadable_asset_id_never_drops_the_batchs_note_edits() {
    let directory = tempfile::tempdir().unwrap();
    let state = state_with_open_book(directory.path());
    let (note_id, note_path, asset_path) = {
        let guard = lock_book(&state.book);
        let book = guard.as_ref().unwrap();
        let (_, asset_path) = imported_picture(book, directory.path());
        let note = saved_note(book, "Edited", |_| {});
        let note_path = edit_externally(book, &note, "edited in another app");
        (note.id.to_string(), note_path, asset_path)
    };
    // A corrupt id sidecar makes the asset scan fail.
    std::fs::write(
        book_root(&state).join(format!("{asset_path}.uuid")),
        [0xff, 0xfe, 0x00],
    )
    .unwrap();

    let payload = apply_external_changes(
        &state,
        &book_root(&state),
        &batch(&[&note_path, &asset_path]),
        &AtomicBool::new(false),
    )
    .expect("the note edit still reaches the frontend");
    assert_eq!(payload.note_ids, vec![note_id.clone()]);
    assert_eq!(state.local_ai.pending_note_job_ids(), vec![note_id]);
}
