//! Resolving notes to image expectations, and the content-hash cache.

use super::*;
use crate::embeddings::test_images::{picture_note, replace_picture};
use crate::storage::Book;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Test").unwrap();
    (dir, book)
}

fn resolver(
    book: &Book,
    config: &ImageEmbeddingConfig,
    model_embeds_images: bool,
) -> ImageSourceResolver {
    ImageSourceResolver::new(
        &book.root,
        config,
        model_embeds_images,
        book.asset_content_hashes.clone(),
    )
}

#[test]
fn a_picture_note_resolves_to_its_content_hash() {
    let (_dir, book) = book();
    let (note, path) = picture_note(&book, [200, 10, 10], 8, 8);
    let config = ImageEmbeddingConfig::default();
    let NoteImageExpectation::Available(source) = resolver(&book, &config, true).resolve(&note)
    else {
        panic!("expected an available image");
    };
    let content: [u8; 32] = Sha256::digest(std::fs::read(&path).unwrap()).into();
    assert_eq!(source.source_hash, image_source_hash(&content, &config));
    assert_eq!(source.path, path);
}

#[test]
fn text_notes_disabled_images_and_text_only_models_expect_no_image() {
    let (_dir, book) = book();
    let (picture, _) = picture_note(&book, [0, 0, 0], 8, 8);
    let text = book.new_note(ObjectType::Note, "Text").unwrap();
    let enabled = ImageEmbeddingConfig::default();
    let disabled = ImageEmbeddingConfig {
        enabled: false,
        ..ImageEmbeddingConfig::default()
    };
    assert_eq!(
        resolver(&book, &enabled, true).resolve(&text),
        NoteImageExpectation::NotApplicable
    );
    assert_eq!(
        resolver(&book, &disabled, true).resolve(&picture),
        NoteImageExpectation::NotApplicable
    );
    assert_eq!(
        resolver(&book, &enabled, false).resolve(&picture),
        NoteImageExpectation::NotApplicable
    );
}

#[test]
fn an_asset_not_on_disk_is_unavailable() {
    let (_dir, book) = book();
    let (note, path) = picture_note(&book, [0, 0, 0], 8, 8);
    std::fs::remove_file(&path).unwrap();
    let uuid = note.asset.as_ref().unwrap().uuid.clone();
    assert_eq!(
        resolver(&book, &ImageEmbeddingConfig::default(), true).resolve(&note),
        NoteImageExpectation::Unavailable { asset_uuid: uuid }
    );
}

#[test]
fn the_source_hash_follows_content_and_budget_not_location() {
    let (_dir, book) = book();
    let (note, path) = picture_note(&book, [1, 2, 3], 8, 8);
    let copy = book.root.join("copy.png");
    std::fs::copy(&path, &copy).unwrap();
    let cache = AssetContentHashCache::default();
    let original = cache.content_sha256(&path).unwrap();
    assert_eq!(
        cache.content_sha256(&copy).unwrap(),
        original,
        "same bytes, same hash"
    );

    let config = ImageEmbeddingConfig::default();
    let larger_budget = ImageEmbeddingConfig {
        soft_token_budget: 560,
        ..config.clone()
    };
    assert_ne!(
        image_source_hash(&original, &config),
        image_source_hash(&original, &larger_budget)
    );

    replace_picture(&path, [9, 9, 9]);
    assert_ne!(
        cache.content_sha256(&path).unwrap(),
        original,
        "a rewrite is re-hashed"
    );
    let _ = note;
}

#[cfg(unix)]
#[test]
fn a_same_length_rewrite_with_its_old_mtime_is_rehashed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("picture.bin");
    std::fs::write(&path, b"first bytes").unwrap();
    let original_mtime = std::fs::metadata(&path).unwrap().modified().unwrap();
    let cache = AssetContentHashCache::default();
    let before = cache.content_sha256(&path).unwrap();

    // What `rsync -t` or `cp -p` does: new content, same length, mtime put back.
    std::fs::write(&path, b"other bytes").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(original_mtime)
        .unwrap();
    assert_ne!(cache.content_sha256(&path).unwrap(), before);
}

#[test]
fn changed_asset_paths_map_to_their_picture_notes() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Test").unwrap();
    let (red, red_path) = picture_note(&book, [200, 0, 0], 16, 16);
    let (_blue, _) = picture_note(&book, [0, 0, 200], 16, 16);
    let relative = |path: &std::path::Path| {
        path.strip_prefix(&book.root)
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/")
    };
    let changed = BTreeSet::from([relative(&red_path), "notes/unrelated.png".to_string()]);
    assert_eq!(
        image_note_ids_for_asset_paths(&book, &changed).unwrap(),
        vec![red.id]
    );
    assert!(image_note_ids_for_asset_paths(&book, &BTreeSet::new())
        .unwrap()
        .is_empty());
}

#[test]
fn a_resolver_scans_the_assets_once_per_pass() {
    let (_dir, book) = book();
    let (first, _) = picture_note(&book, [200, 0, 0], 16, 16);
    let resolver = ImageSourceResolver::new(
        &book.root,
        &ImageEmbeddingConfig::default(),
        true,
        book.asset_content_hashes.clone(),
    );
    assert!(matches!(
        resolver.resolve(&first),
        NoteImageExpectation::Available(_)
    ));
    // An asset added after the first scan is invisible to this pass: the registry was not walked
    // again (the next pass, with a new resolver, sees it).
    let (second, _) = picture_note(&book, [0, 0, 200], 16, 16);
    assert!(matches!(
        resolver.resolve(&second),
        NoteImageExpectation::Unavailable { .. }
    ));
    let next_pass = ImageSourceResolver::new(
        &book.root,
        &ImageEmbeddingConfig::default(),
        true,
        book.asset_content_hashes.clone(),
    );
    assert!(matches!(
        next_pass.resolve(&second),
        NoteImageExpectation::Available(_)
    ));
}
