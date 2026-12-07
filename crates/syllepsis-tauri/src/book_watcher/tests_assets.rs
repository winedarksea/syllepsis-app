//! An image file changed outside the app re-embeds the Picture note it belongs to.

use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;

use syllepsis_core::app::image_assets::import_image_object;
use syllepsis_core::id::NoteId;
use syllepsis_core::storage::NoteStore;
use syllepsis_core::sync::AssetRegistry;

use super::resolve::resolve_external_changes;
use super::tests::{batch, book_root, state_with_open_book};
use super::*;
use crate::state::CacheScope;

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
fn asset_changes_scope_caches_to_their_notes_and_uuid_sidecars_are_ignored() {
    let directory = tempfile::tempdir().unwrap();
    let state = state_with_open_book(directory.path());
    let guard = lock_book(&state.book);
    let book = guard.as_ref().unwrap();
    let (note_id, asset_path) = imported_picture(book, directory.path());

    let resolution = resolve_external_changes(book, &BTreeSet::from([asset_path.clone()])).unwrap();
    assert_eq!(
        resolution.asset_changed_note_ids,
        BTreeSet::from([note_id.clone()])
    );
    assert_eq!(
        resolution.derived_cache_scope(),
        CacheScope::for_note_ids([note_id.as_str()])
    );
    let uuid_only =
        resolve_external_changes(book, &BTreeSet::from([format!("{asset_path}.uuid")])).unwrap();
    assert!(uuid_only.is_empty());
}
