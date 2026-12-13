use super::*;

mod orphan_references;
mod orphan_sweep_sources;

fn book() -> (tempfile::TempDir, Book) {
    let directory = tempfile::tempdir().unwrap();
    let book = Book::create(directory.path().join("book"), "Images").unwrap();
    (directory, book)
}

#[test]
fn imports_safe_svg_as_drawing_without_modifying_source() {
    let (directory, book) = book();
    let source = directory.path().join("floor.anything");
    let original = br#"<svg viewBox="0 0 800 600"><g id="kitchen"><path d="M0 0"/></g></svg>"#;
    std::fs::write(&source, original).unwrap();

    let imported = import_image_object(&book, source.to_str().unwrap(), None).unwrap();
    assert_eq!(imported.object_type, ObjectType::Drawing);
    assert_eq!(imported.asset.unwrap().intrinsic_dimensions, (800, 600));
    assert_eq!(std::fs::read(source).unwrap(), original);
}

#[test]
fn imports_svg_with_xml_and_dtd_prolog_as_normalized_drawing() {
    let (directory, book) = book();
    let source = directory.path().join("map.svg");
    let original = r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">
<svg width="100%" height="100%" viewBox="0 0 13334 10000" xmlns="http://www.w3.org/2000/svg">
  <g id="coastline"><path d="M0 0L10 10"/></g>
</svg>"#;
    std::fs::write(&source, original).unwrap();

    let imported = import_image_object(&book, source.to_str().unwrap(), None).unwrap();
    let asset = imported.asset.unwrap();
    assert_eq!(imported.object_type, ObjectType::Drawing);
    assert_eq!(asset.intrinsic_dimensions, (13334, 10000));
    assert_eq!(std::fs::read_to_string(&source).unwrap(), original);

    let registry = crate::sync::AssetRegistry::scan(&book.root).unwrap();
    let relative_path = registry.resolve(&asset.uuid).unwrap();
    let stored = std::fs::read_to_string(book.root.join(relative_path)).unwrap();
    assert!(stored.starts_with("<svg"));
    assert!(!stored.contains("<!DOCTYPE"));
}

#[test]
fn rejects_svg_that_depends_on_dtd_entities() {
    let (directory, book) = book();
    let source = directory.path().join("entity.svg");
    std::fs::write(
        &source,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE svg [
  <!ENTITY label "Kitchen">
]>
<svg viewBox="0 0 10 10"><text>&label;</text></svg>"#,
    )
    .unwrap();

    assert!(import_image_object(&book, source.to_str().unwrap(), None).is_err());
    assert!(!book.root.join(ASSETS_DIRECTORY).exists());
}

#[test]
fn rejects_active_svg_and_leaves_no_assets() {
    let (directory, book) = book();
    let source = directory.path().join("unsafe.svg");
    std::fs::write(
        &source,
        r#"<svg viewBox="0 0 10 10"><script>alert(1)</script></svg>"#,
    )
    .unwrap();
    assert!(import_image_object(&book, source.to_str().unwrap(), None).is_err());
    assert!(!book.root.join(ASSETS_DIRECTORY).exists());
}

#[test]
fn detects_png_content_despite_spoofed_extension() {
    let (directory, book) = book();
    let source = directory.path().join("photo.txt");
    image::DynamicImage::new_rgb8(3, 2)
        .save_with_format(&source, image::ImageFormat::Png)
        .unwrap();
    let imported = import_tracked_asset(&book, source.to_str().unwrap()).unwrap();
    assert_eq!(imported.media_type, "image/png");
    assert_eq!(imported.intrinsic_dimensions, (3, 2));
    assert!(imported.relative_path.ends_with(".png"));
}

#[test]
fn corrupt_input_creates_nothing() {
    let (directory, book) = book();
    let source = directory.path().join("bad.png");
    std::fs::write(&source, b"not an image").unwrap();
    assert!(import_tracked_asset(&book, source.to_str().unwrap()).is_err());
    assert!(!book.root.join(ASSETS_DIRECTORY).exists());
}

#[test]
fn stale_import_temp_deleted_on_cleanup() {
    let (_dir, book) = book();
    let assets_dir = book.root.join(ASSETS_DIRECTORY);
    std::fs::create_dir_all(&assets_dir).unwrap();
    let temp_file = assets_dir.join(".foo.importing");
    std::fs::write(&temp_file, b"partial").unwrap();

    cleanup_stale_imports(&book).unwrap();
    assert!(!temp_file.exists());
}

#[test]
fn real_asset_not_touched_by_import_cleanup() {
    let (directory, book) = book();
    let source = directory.path().join("photo.png");
    image::DynamicImage::new_rgb8(3, 2)
        .save_with_format(&source, image::ImageFormat::Png)
        .unwrap();
    let imported = import_tracked_asset(&book, source.to_str().unwrap()).unwrap();
    let asset_path = book.root.join(&imported.relative_path);
    assert!(asset_path.exists());

    cleanup_stale_imports(&book).unwrap();
    assert!(asset_path.exists());
}

#[test]
fn orphan_scan_removes_unreferenced_assets() {
    let (directory, book) = book();
    let source = directory.path().join("photo.png");
    image::DynamicImage::new_rgb8(3, 2)
        .save_with_format(&source, image::ImageFormat::Png)
        .unwrap();
    let imported = import_tracked_asset(&book, source.to_str().unwrap()).unwrap();
    let asset_path = book.root.join(&imported.relative_path);
    let sidecar_path = book.root.join(format!("{}.uuid", imported.relative_path));
    assert!(asset_path.exists());
    assert!(sidecar_path.exists());

    // Use a far-future "now" so the 5-minute grace window has long elapsed.
    let far_future = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
    delete_orphaned_assets_as_of(&book, far_future).unwrap();

    assert!(!asset_path.exists(), "orphaned asset removed");
    assert!(!sidecar_path.exists(), "orphaned sidecar removed");
}

#[test]
fn orphan_scan_keeps_referenced_assets() {
    let (directory, book) = book();
    let source = directory.path().join("photo.png");
    image::DynamicImage::new_rgb8(3, 2)
        .save_with_format(&source, image::ImageFormat::Png)
        .unwrap();
    let imported = import_image_object(&book, source.to_str().unwrap(), None).unwrap();
    let asset = imported.asset.as_ref().unwrap();
    let registry = crate::sync::AssetRegistry::scan(&book.root).unwrap();
    let relative_path = registry.resolve(&asset.uuid).unwrap().to_string();
    let asset_path = book.root.join(&relative_path);
    let sidecar_path = book.root.join(format!("{relative_path}.uuid"));
    assert!(asset_path.exists());
    assert!(sidecar_path.exists());

    let far_future = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
    delete_orphaned_assets_as_of(&book, far_future).unwrap();

    assert!(asset_path.exists(), "referenced asset kept");
    assert!(sidecar_path.exists(), "referenced sidecar kept");
}

// ── Drawing-specific tests ────────────────────────────────────────────────

#[test]
fn create_drawing_object_produces_drawing_note_with_svg_asset() {
    let (_dir, book) = book();
    let dto = create_drawing_object(&book, "My Canvas").unwrap();
    assert_eq!(dto.object_type, ObjectType::Drawing);
    assert_eq!(dto.title, "My Canvas");
    let asset = dto.asset.unwrap();
    assert_eq!(asset.media_type, "image/svg+xml");
    assert_eq!(asset.intrinsic_dimensions, (800, 600));
    let registry = crate::sync::AssetRegistry::scan(&book.root).unwrap();
    let rel = registry.resolve(&asset.uuid).unwrap();
    let stored_svg = std::fs::read_to_string(book.root.join(rel)).unwrap();
    assert!(stored_svg.contains("<svg"), "stored file is an SVG");
    assert!(
        stored_svg.contains("excalidraw"),
        "SVG contains embedded scene"
    );
}

#[test]
fn create_drawing_object_blank_title_defaults_to_drawing() {
    let (_dir, book) = book();
    let dto = create_drawing_object(&book, "  ").unwrap();
    assert_eq!(dto.title, "Drawing");
}

#[test]
fn save_drawing_svg_overwrites_asset_and_preserves_uuid() {
    let (_dir, book) = book();
    let dto = create_drawing_object(&book, "canvas").unwrap();
    let original_uuid = dto.asset.as_ref().unwrap().uuid.clone();

    let new_svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300" width="400" height="300"><rect width="10" height="10"/></svg>"#;
    let updated = save_drawing_svg(&book, &dto.id, new_svg).unwrap();

    assert_eq!(
        updated.asset.as_ref().unwrap().uuid,
        original_uuid,
        "uuid unchanged"
    );
    assert_eq!(
        updated.asset.as_ref().unwrap().intrinsic_dimensions,
        (400, 300)
    );
}

#[test]
fn save_drawing_svg_accepts_syllepsis_note_href() {
    let (_dir, book) = book();
    let dto = create_drawing_object(&book, "links").unwrap();
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 100 100" width="100" height="100"><a xlink:href="syllepsis://note/01ABCDEFGHJKLMNPQRST"><rect width="10" height="10"/></a></svg>"#;
    save_drawing_svg(&book, &dto.id, svg).unwrap();
}

#[test]
fn save_drawing_svg_rejects_script_tags_and_leaves_prior_file_intact() {
    let (_dir, book) = book();
    let dto = create_drawing_object(&book, "secure").unwrap();
    let asset_uuid = dto.asset.as_ref().unwrap().uuid.clone();
    let registry = crate::sync::AssetRegistry::scan(&book.root).unwrap();
    let rel = registry.resolve(&asset_uuid).unwrap().to_string();
    let original_content = std::fs::read_to_string(book.root.join(&rel)).unwrap();

    let malicious = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><script>alert(1)</script></svg>"#;
    assert!(save_drawing_svg(&book, &dto.id, malicious).is_err());

    let after = std::fs::read_to_string(book.root.join(rel)).unwrap();
    assert_eq!(after, original_content, "prior file intact after rejection");
}

#[test]
fn save_drawing_svg_rejects_external_href() {
    let (_dir, book) = book();
    let dto = create_drawing_object(&book, "external").unwrap();
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 100 100" width="100" height="100"><a xlink:href="https://evil.example/x"><rect width="10" height="10"/></a></svg>"#;
    assert!(save_drawing_svg(&book, &dto.id, svg).is_err());
}

#[test]
fn save_drawing_svg_rejects_non_drawing_note() {
    let (_dir, book) = book();
    let text_note =
        crate::app::commands::create_note(&book, ObjectType::Note, "text note", None).unwrap();
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="100" height="100"></svg>"#;
    assert!(save_drawing_svg(&book, &text_note.id, svg).is_err());
}

#[test]
fn read_drawing_svg_returns_raw_svg_text() {
    let (_dir, book) = book();
    let dto = create_drawing_object(&book, "read test").unwrap();
    let new_svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 150" width="200" height="150"><circle cx="50" cy="50" r="10"/></svg>"#;
    save_drawing_svg(&book, &dto.id, new_svg).unwrap();
    let read_back = read_drawing_svg(&book, &dto.id).unwrap();
    assert!(read_back.contains("<svg"), "returns SVG text");
    assert!(read_back.contains("<circle"), "contains saved element");
}

#[test]
fn save_drawing_svg_preserves_pretty_printed_excalidraw_scene() {
    // Mirrors what the frontend save path emits: a leading `<!-- svg-source:excalidraw -->`
    // comment and a pretty-printed scene JSON in <metadata> (serializeAsJSON output).
    let (_dir, book) = book();
    let dto = create_drawing_object(&book, "round trip").unwrap();
    let saved_svg = "<svg version=\"1.1\" xmlns=\"http://www.w3.org/2000/svg\" \
            viewBox=\"0 0 220 140\" width=\"220\" height=\"140\">\
            <!-- svg-source:excalidraw -->\
            <metadata>{\n  \"type\": \"excalidraw\",\n  \"version\": 2,\n  \
            \"elements\": [],\n  \"appState\": {},\n  \"files\": {}\n}</metadata>\
            <rect x=\"10\" y=\"10\" width=\"200\" height=\"120\" fill=\"none\"/></svg>";
    save_drawing_svg(&book, &dto.id, saved_svg).unwrap();
    let read_back = read_drawing_svg(&book, &dto.id).unwrap();
    // The embedded scene must survive the validate/normalize/write round trip intact.
    assert!(
        read_back.contains("\"type\": \"excalidraw\""),
        "scene JSON preserved"
    );
    assert!(read_back.contains("<metadata>"), "metadata block preserved");
}

#[test]
fn syllepsis_href_rule_allows_valid_ids() {
    assert!(is_allowed_syllepsis_href(
        "syllepsis://note/01ABCDEFGHJKLMNPQRST"
    ));
    assert!(is_allowed_syllepsis_href("syllepsis://note/abc-def_123"));
}

#[test]
fn syllepsis_href_rule_rejects_malformed() {
    assert!(!is_allowed_syllepsis_href("syllepsis://note/"));
    assert!(!is_allowed_syllepsis_href("syllepsis://note/abc#part"));
    assert!(!is_allowed_syllepsis_href("syllepsis://note/abc#"));
    assert!(!is_allowed_syllepsis_href("syllepsis://note/../etc"));
    assert!(!is_allowed_syllepsis_href("https://example.com"));
    assert!(!is_allowed_syllepsis_href("javascript:alert(1)"));
}
