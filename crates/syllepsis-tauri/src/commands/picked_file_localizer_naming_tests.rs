//! Picked-image copies are named from an injected display-name lookup, as Android's
//! `PickedFilePlugin` supplies it, and the imported picture's title follows that name.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use syllepsis_core::storage::Book;
use tempfile::tempdir;

use super::*;
use crate::commands::picked_file_display_name::{
    MAXIMUM_PICKED_FILE_STEM_BYTES, PICKED_IMAGE_FALLBACK_FILE_STEM,
};

const APP_IDENTIFIER: &str = "com.example.syllepsis";
const PHOTO_PICKER_URI: &str =
    "content://media/picker/0/com.android.providers.media.photopicker/media/1000012";
/// A complete 1x1 RGBA PNG, so core's image import accepts it.
const ONE_PIXEL_PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x06\x00\x00\x00\x1f\x15\xc4\x89\x00\x00\x00\x0dIDAT\x78\xda\x63\x64\x60\xf8\x5f\x0f\x00\x02\x87\x01\x80\xeb\x47\xba\x92\x00\x00\x00\x00IEND\xae\x42\x60\x82";

/// Localize a picked PNG whose provider reports `display_name` (`None`: the lookup failed).
fn localize_image_named(
    display_name: Option<&str>,
    copies_root: &Path,
    picked_files: &PickedFileAllowlist,
) -> LocalPickedFile {
    localize_picked_file_with(
        PHOTO_PICKER_URI,
        APP_IDENTIFIER,
        picked_files,
        PickedFileConsumer::Image,
        |_| Ok(Cursor::new(ONE_PIXEL_PNG.to_vec())),
        |content_uri| {
            assert_eq!(content_uri, PHOTO_PICKER_URI);
            display_name.map(str::to_string)
        },
        || Ok(copies_root.to_path_buf()),
    )
    .unwrap()
}

fn copy_file_name(local: &LocalPickedFile) -> String {
    PathBuf::from(local.path())
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_string()
}

#[test]
fn good_display_name_names_the_copy_and_the_imported_title() {
    let dir = tempdir().unwrap();
    let picked_files = PickedFileAllowlist::default();
    let local = localize_image_named(
        Some("wave-probe.png"),
        &dir.path().join("copies"),
        &picked_files,
    );

    assert_eq!(copy_file_name(&local), "wave-probe.png");
    picked_files.require_picked_file(local.path()).unwrap();

    let book = Book::create(dir.path().join("book"), "Test").unwrap();
    let imported =
        syllepsis_core::app::image_assets::import_image_object(&book, local.path(), None).unwrap();
    assert_eq!(imported.title, "wave-probe");
}

#[test]
fn display_name_with_separators_stays_inside_its_copy_folder() {
    let dir = tempdir().unwrap();
    let copies_root = dir.path().join("copies");
    let picked_files = PickedFileAllowlist::default();
    let local = localize_image_named(Some("../../outside/evil.png"), &copies_root, &picked_files);

    assert_eq!(copy_file_name(&local), "outsideevil.png");
    let copy_path = PathBuf::from(local.path());
    assert_eq!(copy_path.parent().unwrap().parent().unwrap(), copies_root);
    assert_eq!(std::fs::read(&copy_path).unwrap(), ONE_PIXEL_PNG);
}

#[test]
fn too_long_display_name_is_capped() {
    let dir = tempdir().unwrap();
    let picked_files = PickedFileAllowlist::default();
    let long_name = format!("{}.png", "x".repeat(MAXIMUM_PICKED_FILE_STEM_BYTES * 3));
    let local = localize_image_named(Some(&long_name), dir.path(), &picked_files);

    assert_eq!(
        copy_file_name(&local),
        format!("{}.png", "x".repeat(MAXIMUM_PICKED_FILE_STEM_BYTES))
    );
}

#[test]
fn failed_or_unusable_lookup_falls_back_to_the_neutral_name() {
    let dir = tempdir().unwrap();
    let picked_files = PickedFileAllowlist::default();
    let expected = format!("{PICKED_IMAGE_FALLBACK_FILE_STEM}.png");

    let failed = localize_image_named(None, dir.path(), &picked_files);
    assert_eq!(copy_file_name(&failed), expected);
    let unusable = localize_image_named(Some(" /\u{0}/ "), dir.path(), &picked_files);
    assert_eq!(copy_file_name(&unusable), expected);
    let photo_picker_media_id = PHOTO_PICKER_URI.rsplit('/').next().unwrap();
    let only_the_uri_id =
        localize_image_named(Some(photo_picker_media_id), dir.path(), &picked_files);
    assert_eq!(copy_file_name(&only_the_uri_id), expected);
}

#[test]
fn documents_never_look_up_a_display_name() {
    let dir = tempdir().unwrap();
    let local = localize_picked_file_with(
        PHOTO_PICKER_URI,
        APP_IDENTIFIER,
        &PickedFileAllowlist::default(),
        PickedFileConsumer::Document,
        |_| Ok(Cursor::new(b"{}".to_vec())),
        |_| panic!("document copies keep their neutral name"),
        || Ok(dir.path().to_path_buf()),
    )
    .unwrap();

    assert_eq!(copy_file_name(&local), PICKED_DOCUMENT_COPY_FILE_NAME);
}
