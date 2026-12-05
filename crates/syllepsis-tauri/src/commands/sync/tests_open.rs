use super::*;
use tempfile::tempdir;

#[test]
fn cloud_book_metadata_parses_human_readable_book_file() {
    let metadata = BookMetadata {
        book_id: "book-123".to_string(),
        name: "Field Notes".to_string(),
        ..BookMetadata::new("ignored")
    };
    let yaml = serde_yaml::to_string(&metadata).unwrap();
    let bytes = format!("---\n{yaml}---\n").into_bytes();

    let parsed = book_metadata_from_markdown_bytes(&bytes).unwrap();

    assert_eq!(parsed.book_id, "book-123");
    assert_eq!(parsed.name, "Field Notes");
}

#[test]
fn local_cloud_book_root_reuses_matching_book_and_avoids_unrelated_folder() {
    let temp = tempdir().unwrap();
    let preferred = temp.path().join("Field-Notes");
    let mut existing = Book::create(&preferred, "Field Notes").unwrap();
    existing.metadata.book_id = "existing-book".to_string();
    existing.save_metadata().unwrap();
    let matching = BookMetadata {
        book_id: "existing-book".to_string(),
        name: "Field Notes".to_string(),
        ..BookMetadata::new("ignored")
    };
    let unrelated = BookMetadata {
        book_id: "other-book".to_string(),
        name: "Field Notes".to_string(),
        ..BookMetadata::new("ignored")
    };

    assert_eq!(
        local_cloud_book_root(temp.path(), &matching).unwrap(),
        preferred
    );
    assert_eq!(
        local_cloud_book_root(temp.path(), &unrelated).unwrap(),
        temp.path().join("Field-Notes-2")
    );
}
