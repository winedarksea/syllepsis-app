//! Picked-file localization: desktop paths pass through, content URIs become allowlisted copies.

use std::io::{self, Cursor};
use std::path::{Path, PathBuf};

use tempfile::tempdir;

use super::*;
use crate::commands::picked_file_display_name::PICKED_IMAGE_FALLBACK_FILE_STEM;

const APP_IDENTIFIER: &str = "com.example.syllepsis";
const PHOTO_PICKER_URI: &str =
    "content://media/picker/0/com.android.providers.media.photopicker/media/1000012";
const DOWNLOADS_DOCUMENT_URI: &str =
    "content://com.android.providers.downloads.documents/document/msf%3A42";
const PNG_BYTES: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

fn localize_from_bytes(
    picked: &str,
    bytes: &[u8],
    copies_root: &Path,
    picked_files: &PickedFileAllowlist,
    consumer: PickedFileConsumer,
) -> Result<LocalPickedFile, String> {
    localize_picked_file_with(
        picked,
        APP_IDENTIFIER,
        picked_files,
        consumer,
        |_| Ok(Cursor::new(bytes.to_vec())),
        |_| None,
        || Ok(copies_root.to_path_buf()),
    )
}

#[test]
fn ordinary_path_passes_through_without_opening_or_recording() {
    let dir = tempdir().unwrap();
    let picked = dir.path().join("photo.png");
    std::fs::write(&picked, PNG_BYTES).unwrap();
    let picked_files = PickedFileAllowlist::default();

    let local = localize_picked_file_with(
        picked.to_str().unwrap(),
        APP_IDENTIFIER,
        &picked_files,
        PickedFileConsumer::Image,
        |_| -> io::Result<Cursor<Vec<u8>>> { panic!("a path must not be opened as a URI") },
        |_| panic!("a path has a real name and needs no lookup"),
        || panic!("a path must not touch the copies folder"),
    )
    .unwrap();

    assert_eq!(local.path(), picked.to_str().unwrap());
    // Pass-through must not widen the allowlist: desktop relies on the dialog's scope event.
    assert!(picked_files
        .require_picked_file(picked.to_str().unwrap())
        .is_err());
    drop(local);
    assert!(
        picked.exists(),
        "dropping a passed-through path must not delete it"
    );
}

#[test]
fn recognises_content_uris_only() {
    assert!(is_content_uri(PHOTO_PICKER_URI));
    assert!(is_content_uri(DOWNLOADS_DOCUMENT_URI));
    assert!(!is_content_uri(
        "/storage/emulated/0/Download/garden.synpack.json"
    ));
    assert!(!is_content_uri("C:\\Users\\me\\photo.png"));
    assert!(!is_content_uri("file:///tmp/photo.png"));
}

#[test]
fn content_uri_is_copied_recorded_as_picked_and_removed_on_drop() {
    let dir = tempdir().unwrap();
    let copies_root = dir.path().join("copies");
    let picked_files = PickedFileAllowlist::default();

    let local = localize_from_bytes(
        PHOTO_PICKER_URI,
        PNG_BYTES,
        &copies_root,
        &picked_files,
        PickedFileConsumer::Image,
    )
    .unwrap();

    let copy_path = PathBuf::from(local.path());
    assert!(copy_path.starts_with(&copies_root));
    assert_eq!(copy_path.file_name().unwrap(), "Picked image.png");
    assert_eq!(std::fs::read(&copy_path).unwrap(), PNG_BYTES);
    picked_files.require_picked_file(local.path()).unwrap();

    drop(local);
    assert!(!copy_path.exists());
    assert_eq!(std::fs::read_dir(&copies_root).unwrap().count(), 0);
}

#[test]
fn copy_streams_content_longer_than_the_sniff_prefix() {
    let dir = tempdir().unwrap();
    let content: Vec<u8> = (0..IMAGE_SNIFF_PREFIX_LENGTH * 3 + 7)
        .map(|index| (index % 251) as u8)
        .collect();

    let local =
        copy_picked_stream_into_cache(&content[..], dir.path(), PickedFileConsumer::Document, None)
            .unwrap();

    assert_eq!(std::fs::read(local.path()).unwrap(), content);
    assert!(local.path().ends_with(PICKED_DOCUMENT_COPY_FILE_NAME));
}

#[test]
fn two_copies_of_the_same_uri_do_not_collide() {
    let dir = tempdir().unwrap();
    let picked_files = PickedFileAllowlist::default();
    let pack_json = br#"{"manifest":{}}"#;

    let first = localize_from_bytes(
        DOWNLOADS_DOCUMENT_URI,
        pack_json,
        dir.path(),
        &picked_files,
        PickedFileConsumer::Document,
    )
    .unwrap();
    let second = localize_from_bytes(
        DOWNLOADS_DOCUMENT_URI,
        pack_json,
        dir.path(),
        &picked_files,
        PickedFileConsumer::Document,
    )
    .unwrap();

    assert_ne!(first.path(), second.path());
    drop(first);
    assert_eq!(std::fs::read(second.path()).unwrap(), pack_json);
}

#[test]
fn own_app_provider_uris_are_refused() {
    let picked_files = PickedFileAllowlist::default();
    let dir = tempdir().unwrap();
    for own_uri in [
        "content://com.example.syllepsis.fileprovider/my_cache_images/secret.txt",
        "content://com.example.syllepsis/anything",
        // Android drops a `<userId>@` prefix and decodes the authority before the lookup.
        "content://0@com.example.syllepsis.fileprovider/my_cache_images/secret.txt",
        "content://com.example.syllepsis%2Efileprovider/my_cache_images/secret.txt",
        "content://COM.EXAMPLE.SYLLEPSIS.fileprovider/my_cache_images/secret.txt",
    ] {
        let error = localize_from_bytes(
            own_uri,
            b"secret",
            dir.path(),
            &picked_files,
            PickedFileConsumer::Document,
        )
        .unwrap_err();
        assert!(error.contains("served by this app"), "{error}");
    }
    // A different app whose identifier merely starts with ours is not ours.
    refuse_own_app_content_uri(
        "content://com.example.syllepsisfans.provider/x",
        APP_IDENTIFIER,
    )
    .unwrap();
}

#[test]
fn open_failure_is_reported_with_the_uri() {
    let dir = tempdir().unwrap();
    let error = localize_picked_file_with(
        PHOTO_PICKER_URI,
        APP_IDENTIFIER,
        &PickedFileAllowlist::default(),
        PickedFileConsumer::Image,
        |_| -> io::Result<Cursor<Vec<u8>>> {
            Err(io::Error::new(io::ErrorKind::PermissionDenied, "no grant"))
        },
        |_| panic!("a URI that cannot be opened needs no name"),
        || Ok(dir.path().to_path_buf()),
    )
    .unwrap_err();

    assert!(
        error.contains(PHOTO_PICKER_URI) && error.contains("no grant"),
        "{error}"
    );
}

#[test]
fn sniffs_extensions_for_supported_image_formats() {
    assert_eq!(sniff_image_extension(PNG_BYTES), Some("png"));
    assert_eq!(
        sniff_image_extension(b"\xFF\xD8\xFF\xE0\0\x10JFIF"),
        Some("jpg")
    );
    assert_eq!(sniff_image_extension(b"GIF89a\x01\0"), Some("gif"));
    assert_eq!(sniff_image_extension(b"GIF87a\x01\0"), Some("gif"));
    assert_eq!(
        sniff_image_extension(b"RIFF\x24\0\0\0WEBPVP8 "),
        Some("webp")
    );
    assert_eq!(
        sniff_image_extension(
            b"<?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\"/>"
        ),
        Some("svg")
    );
    assert_eq!(sniff_image_extension(b"RIFF\x24\0\0\0WAVEfmt "), None);
    assert_eq!(sniff_image_extension(b"plain text"), None);
    assert_eq!(sniff_image_extension(b""), None);
}

#[test]
fn copy_names_depend_on_the_consumer() {
    assert_eq!(
        picked_copy_file_name(PickedFileConsumer::Image, PNG_BYTES, None),
        "Picked image.png"
    );
    assert_eq!(
        picked_copy_file_name(PickedFileConsumer::Image, b"not an image", None),
        PICKED_IMAGE_FALLBACK_FILE_STEM
    );
    // The sniffed extension wins over the provider's claimed one.
    assert_eq!(
        picked_copy_file_name(PickedFileConsumer::Image, PNG_BYTES, Some("scan.jpeg")),
        "scan.png"
    );
    assert_eq!(
        picked_copy_file_name(PickedFileConsumer::Document, PNG_BYTES, Some("pack.json")),
        PICKED_DOCUMENT_COPY_FILE_NAME
    );
}

#[test]
fn clearing_the_copies_folder_removes_leftovers_and_tolerates_absence() {
    let dir = tempdir().unwrap();
    let copies_root = dir.path().join(PICKED_FILE_COPIES_DIRECTORY_NAME);
    let leftover = copies_root.join("01leftover");
    std::fs::create_dir_all(&leftover).unwrap();
    std::fs::write(leftover.join(PICKED_DOCUMENT_COPY_FILE_NAME), b"stale").unwrap();

    remove_picked_file_copies_directory(&copies_root).unwrap();
    assert!(!copies_root.exists());
    remove_picked_file_copies_directory(&copies_root).unwrap();
}
