//! Unknown frontmatter keys never travel through the API DTOs, so the command layer must carry
//! the stored ones over on every overwrite.

use super::*;

fn yaml(text: &str) -> serde_yaml::Value {
    serde_yaml::from_str(text).unwrap()
}

#[test]
fn update_note_keeps_unknown_keys_the_dto_never_carried() {
    let (_dir, book) = book();
    let created = create_note(&book, ObjectType::Note, "aliased", None).unwrap();
    let id = NoteId::parse(&created.id).unwrap();
    let mut stored = book.store.read_note(&id).unwrap();
    stored.extra.insert("aliases".into(), yaml("[alt]"));
    stored
        .metadata
        .extra
        .insert("review".into(), yaml("{score: 7}"));
    book.save_note(&stored).unwrap();

    let mut dto = get_note(&book, &created.id).unwrap();
    // The API shape never exposes unknown keys.
    assert!(dto.metadata.extra.is_empty());
    dto.body = "edited from the UI".into();
    // A client stuffing junk into `metadata` must not get it persisted.
    dto.metadata.extra.insert("ui_only".into(), yaml("true"));
    let saved = update_note(&book, dto).unwrap();

    let reread = book
        .store
        .read_note(&NoteId::parse(&saved.id).unwrap())
        .unwrap();
    assert_eq!(reread.body, "edited from the UI");
    assert_eq!(reread.extra["aliases"], yaml("[alt]"));
    assert_eq!(reread.metadata.extra["review"], yaml("{score: 7}"));
    assert!(!reread.metadata.extra.contains_key("ui_only"));
}

#[test]
fn create_category_overwrite_keeps_stored_unknown_keys() {
    let (_dir, book) = book();
    let mut stored = Category::new("garden");
    stored.extra.insert("color".into(), yaml("green"));
    book.store.write_category(&stored).unwrap();

    // The client resends the category without the unknown key (it never owned it).
    let mut edited = Category::new("garden");
    edited.long_name = "Garden Beds".into();
    create_category(&book, edited).unwrap();

    let reread = book.store.read_category("garden").unwrap();
    assert_eq!(reread.long_name, "Garden Beds");
    assert_eq!(reread.extra["color"], yaml("green"));

    // A brand-new category never persists client-supplied unknown keys.
    let mut fresh = Category::new("orchard");
    fresh.extra.insert("ui_only".into(), yaml("1"));
    create_category(&book, fresh).unwrap();
    assert!(book
        .store
        .read_category("orchard")
        .unwrap()
        .extra
        .is_empty());
}
