//! Unknown YAML keys (from a newer build, a sync peer, or another editor) must survive every
//! rewrite of a note, category, `_book.md`, and `_config.yaml`.

use crate::markdown::frontmatter::{parse_note, serialize_note};
use crate::model::{Category, Note, ObjectType};
use crate::storage::{layout, Book, FsNoteStore, NoteStore};

fn yaml(text: &str) -> serde_yaml::Value {
    serde_yaml::from_str(text).unwrap()
}

/// A note file carrying unknown keys at the top level and inside `metadata:`, both scalar and
/// nested-map shaped.
fn note_file_with_unknown_keys() -> String {
    let note = Note::new(ObjectType::Note, "Aliased", "syllepsis_001");
    let serialized = serialize_note(&note).unwrap();
    let (frontmatter, _) = crate::markdown::frontmatter::split_frontmatter(&serialized).unwrap();
    let frontmatter = frontmatter.replace(
        "metadata:\n",
        "metadata:\n  review_score: 7\n  future_section:\n    nested: deep\n",
    );
    format!("---\n{frontmatter}aliases:\n- alt name\nsync_hint:\n  peer: b\n  depth: 2\n---\nbody text\n")
}

#[test]
fn note_unknown_top_level_and_metadata_keys_survive_save() {
    let parsed = parse_note(&note_file_with_unknown_keys()).unwrap();
    assert_eq!(parsed.extra["aliases"], yaml("[alt name]"));
    assert_eq!(parsed.extra["sync_hint"], yaml("{peer: b, depth: 2}"));
    assert_eq!(parsed.metadata.extra["review_score"], yaml("7"));
    assert_eq!(
        parsed.metadata.extra["future_section"],
        yaml("{nested: deep}")
    );
    // Known fields are consumed by their own level, never double-captured into `extra`.
    assert!(!parsed.extra.contains_key("metadata"));
    assert!(!parsed.extra.contains_key("id"));
    assert!(!parsed.metadata.extra.contains_key("dates"));
    assert!(!parsed.metadata.extra.contains_key("classification"));
    assert_eq!(parsed.extra.len(), 2);
    assert_eq!(parsed.metadata.extra.len(), 2);

    let reparsed = parse_note(&serialize_note(&parsed).unwrap()).unwrap();
    assert_eq!(reparsed, parsed);
    assert_eq!(reparsed.body, "body text");
}

#[test]
fn plain_note_serializes_no_extra_keys() {
    let note = Note::new(ObjectType::Note, "Plain", "syllepsis_001");
    let reparsed = parse_note(&serialize_note(&note).unwrap()).unwrap();
    assert!(reparsed.extra.is_empty());
    assert!(reparsed.metadata.extra.is_empty());
}

#[test]
fn category_unknown_keys_survive_store_rewrite() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let path = layout::categories_dir(dir.path()).join("kitchen.md");
    std::fs::write(
        &path,
        "---\nname: kitchen\nlong_name: Kitchen\nheading_level: 2\ncolor: teal\nlayout:\n  columns: 3\n---\n",
    )
    .unwrap();

    let store: &FsNoteStore = &book.store;
    let mut category = store.read_category("kitchen").unwrap();
    assert_eq!(category.extra["color"], yaml("teal"));
    assert_eq!(category.extra["layout"], yaml("{columns: 3}"));
    assert!(!category.extra.contains_key("name"));
    category.long_name = "Kitchen & Pantry".into();
    store.write_category(&category).unwrap();

    let reread: Category = store.read_category("kitchen").unwrap();
    assert_eq!(reread.long_name, "Kitchen & Pantry");
    assert_eq!(reread.extra, category.extra);
}

#[test]
fn book_metadata_and_config_unknown_keys_survive_save() {
    let dir = tempfile::tempdir().unwrap();
    Book::create(dir.path(), "Test").unwrap();

    let book_meta_path = layout::book_meta_path(dir.path());
    let book_meta = std::fs::read_to_string(&book_meta_path).unwrap();
    let book_meta = book_meta.replacen(
        "---\n",
        "---\ntheme: dark\nsharing:\n  mode: family\n  members: 3\n",
        1,
    );
    std::fs::write(&book_meta_path, book_meta).unwrap();

    let config_path = layout::config_path(dir.path());
    let config = std::fs::read_to_string(&config_path).unwrap();
    std::fs::write(
        &config_path,
        format!("{config}telemetry: off\nfuture_feature:\n  enabled: true\n  level: 4\n"),
    )
    .unwrap();

    let mut book = Book::open(dir.path()).unwrap();
    assert_eq!(book.metadata.extra["theme"], yaml("dark"));
    assert_eq!(book.config.extra["telemetry"], yaml("off"));
    assert!(!book.config.extra.contains_key("markdown"));
    book.metadata.name = "Renamed".into();
    book.save_metadata().unwrap();
    let revision = book.config_revision().to_string();
    book.update_config_if_unchanged(&revision, |config| config.summary.max_chars += 1)
        .unwrap();

    let reopened = Book::open(dir.path()).unwrap();
    assert_eq!(reopened.metadata.name, "Renamed");
    assert_eq!(reopened.metadata.extra, book.metadata.extra);
    assert_eq!(
        reopened.metadata.extra["sharing"],
        yaml("{mode: family, members: 3}")
    );
    assert_eq!(reopened.config.extra, book.config.extra);
    assert_eq!(
        reopened.config.extra["future_feature"],
        yaml("{enabled: true, level: 4}")
    );
}

/// A user-written body below the frontmatter, with a blank first line and trailing newlines,
/// so the round trip proves it is kept byte-for-byte.
const USER_BODY_BELOW_FRONTMATTER: &str = "\nIntro paragraph.\n\n- first point\n";

#[test]
fn category_body_survives_store_rewrite_byte_identical() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let path = layout::categories_dir(dir.path()).join("kitchen.md");
    let original = format!(
        "---\nname: kitchen\nlong_name: Kitchen\nheading_level: 2\n---\n{USER_BODY_BELOW_FRONTMATTER}"
    );
    std::fs::write(&path, &original).unwrap();

    let store: &FsNoteStore = &book.store;
    let mut category = store.read_category("kitchen").unwrap();
    assert_eq!(format!("{}\n", category.body), USER_BODY_BELOW_FRONTMATTER);
    store.write_category(&category).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);

    category.long_name = "Kitchen & Pantry".into();
    store.write_category(&category).unwrap();
    let reread = store.read_category("kitchen").unwrap();
    assert_eq!(reread.long_name, "Kitchen & Pantry");
    assert_eq!(reread.body, category.body);
}

#[test]
fn bodyless_category_writes_the_frontmatter_only_form() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    book.store.write_category(&Category::new("bare")).unwrap();
    let written =
        std::fs::read_to_string(layout::categories_dir(dir.path()).join("bare.md")).unwrap();
    let yaml = serde_yaml::to_string(&Category::new("bare")).unwrap();
    assert_eq!(written, format!("---\n{yaml}---\n"));
}

#[test]
fn book_metadata_body_survives_save_and_open_migration() {
    let dir = tempfile::tempdir().unwrap();
    Book::create(dir.path(), "Test").unwrap();
    let book_meta_path = layout::book_meta_path(dir.path());
    // No `book_id`: opening rewrites `_book.md` to add one, which must keep the body too.
    std::fs::write(
        &book_meta_path,
        format!("---\nname: Test\n---\n{USER_BODY_BELOW_FRONTMATTER}"),
    )
    .unwrap();

    let mut book = Book::open(dir.path()).unwrap();
    assert_eq!(
        format!("{}\n", book.metadata.body),
        USER_BODY_BELOW_FRONTMATTER
    );
    assert!(std::fs::read_to_string(&book_meta_path)
        .unwrap()
        .ends_with(&format!("---\n{USER_BODY_BELOW_FRONTMATTER}")));

    book.metadata.name = "Renamed".into();
    book.save_metadata().unwrap();
    let reopened = Book::open(dir.path()).unwrap();
    assert_eq!(reopened.metadata.name, "Renamed");
    assert_eq!(reopened.metadata.body, book.metadata.body);
}
