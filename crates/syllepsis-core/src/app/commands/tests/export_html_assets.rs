//! The single-file HTML export inlines `assets/...` images, so the saved file shows them offline.

use super::*;

fn write_png(path: &std::path::Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    image::RgbImage::new(2, 2).save(path).unwrap();
}

fn sorted_note_with_body(book: &Book, body: &str) {
    create_category(book, Category::new("pictures")).unwrap();
    let mut note = create_note(book, ObjectType::Note, "with image", None).unwrap();
    note.body = body.to_string();
    note.prior = Some(PriorEdge::starts_category("pictures"));
    note.sorted = true;
    update_note_with_prior(book, note).unwrap();
}

#[test]
fn export_html_inlines_asset_images_as_data_uris() {
    let (_dir, book) = book();
    write_png(&book.root.join("assets/pic.png"));
    sorted_note_with_body(&book, "![pic](assets/pic.png)");

    let html = export_html(&book, &|_, _| None).unwrap();

    assert!(html.contains("src=\"data:image/png;base64,"), "{html}");
    assert!(!html.contains("assets/pic.png"), "{html}");
}

#[cfg(unix)]
#[test]
fn export_html_never_inlines_a_file_outside_the_assets_folder() {
    let (dir, book) = book();
    let outside = dir.path().join("outside.png");
    write_png(&outside);
    std::fs::create_dir_all(book.root.join("assets")).unwrap();
    std::os::unix::fs::symlink(&outside, book.root.join("assets/link.png")).unwrap();
    sorted_note_with_body(&book, "![a](assets/link.png) ![b](assets/../outside.png)");

    let html = export_html(&book, &|_, _| None).unwrap();

    assert!(!html.contains("data:"), "{html}");
    assert!(html.contains("assets/link.png"), "{html}");
}
