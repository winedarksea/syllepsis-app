use super::classify::note_import_status;
use super::*;
use crate::app::commands::{create_note, get_note, update_note};
use crate::app::pack_manifest::BookPackManifest;
use crate::error::CoreError;
use crate::id::NoteId;
use crate::model::ObjectType;
use crate::model::{Category, CommentaryKind};
use crate::pack::ExportKind;
use crate::pack::Pack;
use crate::storage::{Book, NoteStore};
use std::collections::BTreeMap;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    (dir, book)
}

fn add(book: &Book, title: &str, body: &str, cats: &[&str]) -> String {
    let mut n = create_note(book, ObjectType::Note, title, None).unwrap();
    n.body = body.into();
    n.categories = cats.iter().map(|c| c.to_string()).collect();
    update_note(book, n).unwrap().id
}

fn spec() -> ExportSpec {
    ExportSpec {
        id: "garden-pack".into(),
        name: "Garden Pack".into(),
        version: "1.0.0".into(),
        description: "garden notes".into(),
        categories: vec!["garden".into()],
        note_ids: vec![],
        export_all: false,
        include_commentary: false,
        locked_note_handling: LockedNoteHandling::Skip,
    }
}

struct VersionUpdateFixture {
    _target_dir: tempfile::TempDir,
    target: Book,
    note_id: String,
    base_options: ImportOptions,
    pack_v2: Pack,
}

fn version_update_fixture() -> VersionUpdateFixture {
    version_update_fixture_with_v1_body("v1 body")
}

/// [`version_update_fixture`] with the pack's v1 note body chosen by the test.
fn version_update_fixture_with_v1_body(v1_body: &str) -> VersionUpdateFixture {
    let (_source_dir, source) = book();
    let note_id = add(&source, "Compost", v1_body, &["garden"]);
    source
        .store
        .write_category(&Category::new("garden"))
        .unwrap();
    let pack_v1 = build_pack(&source, &spec()).unwrap();

    let (target_dir, target) = book();
    let base_options = selected_options(&note_id);
    import_pack(&target, &pack_v1, &base_options).unwrap();

    let mut v2_note = source
        .store
        .read_note(&NoteId::parse(&note_id).unwrap())
        .unwrap();
    v2_note.title = "Compost Updated".into();
    v2_note.summary = "v1.1 summary".into();
    v2_note.body = "v1.1 body".into();
    source.save_note(&v2_note).unwrap();
    let mut v2_spec = spec();
    v2_spec.version = "1.1.0".into();
    let pack_v2 = build_pack(&source, &v2_spec).unwrap();

    VersionUpdateFixture {
        _target_dir: target_dir,
        target,
        note_id,
        base_options,
        pack_v2,
    }
}

fn selected_options(note_id: &str) -> ImportOptions {
    ImportOptions {
        selected_note_ids: vec![note_id.to_string()],
        category_map: BTreeMap::new(),
        resolutions: BTreeMap::new(),
    }
}

fn edit_local_body(book: &Book, note_id: &str, body: &str) {
    let mut edited = get_note(book, note_id).unwrap();
    edited.body = body.into();
    update_note(book, edited).unwrap();
}

fn pack_manifest(book: &Book) -> BookPackManifest {
    BookPackManifest::load(&book.root, "garden-pack").unwrap()
}

fn option_with_resolution(
    base: &ImportOptions,
    note_id: &str,
    resolution: NoteResolution,
) -> ImportOptions {
    let mut options = base.clone();
    options.resolutions.insert(note_id.to_string(), resolution);
    options
}

mod baseline_sidecar;
mod export_import;
mod export_privacy;
mod import_atomicity;
mod lifecycle_lock;
mod local_edit_protection;
mod locked_and_hostile;
mod pin_lock_pack_scrub;
mod reimport;
mod synced_manifest;
