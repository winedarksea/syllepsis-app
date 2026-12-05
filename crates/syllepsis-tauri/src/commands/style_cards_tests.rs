use super::*;

/// Sibling of the book root that a traversal id like `../x` would reach through `_style_cards`.
fn book_with_cards_dir() -> (tempfile::TempDir, std::path::PathBuf) {
    let temp_dir = tempfile::tempdir().unwrap();
    let book_root = temp_dir.path().join("book");
    std::fs::create_dir_all(cards_dir(&book_root)).unwrap();
    (temp_dir, book_root)
}

fn sample_card(id: &str) -> StyleCardEntry {
    StyleCardEntry {
        id: id.to_string(),
        version: 1,
        name: "Sample".into(),
        short_description: "A sample card.".into(),
        verbosity: "concise".into(),
        perspective: "first".into(),
        reading_level: "plain".into(),
        voice: "neutral".into(),
        patterns: Vec::new(),
        exemplars: Vec::new(),
        source_urls: Vec::new(),
    }
}

const HOSTILE_IDS: [&str; 5] = ["../x", "a/b", "..", ".", ""];

#[test]
fn save_accepts_a_plain_card_id_and_round_trips_through_read() {
    let (_temp_dir, book_root) = book_with_cards_dir();

    let saved = save_style_card_into_book(&book_root, sample_card("sc-plain")).unwrap();
    assert_eq!(saved.id, "sc-plain");

    let read_back = style_card_for_book(&book_root, "sc-plain")
        .unwrap()
        .unwrap();
    assert_eq!(read_back.name, "Sample");
}

#[test]
fn save_with_empty_id_generates_a_fresh_single_component_id() {
    let (_temp_dir, book_root) = book_with_cards_dir();

    let saved = save_style_card_into_book(&book_root, sample_card("")).unwrap();

    assert!(saved.id.starts_with("sc-"), "generated id: {}", saved.id);
    assert!(card_path(&book_root, &saved.id).unwrap().exists());
}

#[test]
fn save_rejects_hostile_ids_without_writing_outside_the_cards_dir() {
    for hostile_id in HOSTILE_IDS.iter().filter(|id| !id.is_empty()) {
        let (_temp_dir, book_root) = book_with_cards_dir();
        // Pre-create `a/` so that `a/b` would be writable if it were not rejected.
        std::fs::create_dir_all(cards_dir(&book_root).join("a")).unwrap();

        let result = save_style_card_into_book(&book_root, sample_card(hostile_id));

        assert!(result.is_err(), "save must reject id {hostile_id:?}");
        let escaped_file = book_root.join("x.json");
        assert!(
            !escaped_file.exists(),
            "no file outside _style_cards for {hostile_id:?}"
        );
        assert!(!cards_dir(&book_root).join("a").join("b.json").exists());
    }
}

#[test]
fn delete_rejects_traversal_and_leaves_the_file_outside_the_cards_dir() {
    let (_temp_dir, book_root) = book_with_cards_dir();
    let victim_path = book_root.join("victim.json");
    std::fs::write(&victim_path, "{}").unwrap();

    let result = delete_style_card_from_book(&book_root, "../victim");

    assert!(result.is_err());
    assert!(
        victim_path.exists(),
        "a file outside _style_cards must survive"
    );
}

#[test]
fn delete_rejects_every_hostile_id() {
    for hostile_id in HOSTILE_IDS {
        let (_temp_dir, book_root) = book_with_cards_dir();
        assert!(
            delete_style_card_from_book(&book_root, hostile_id).is_err(),
            "delete must reject id {hostile_id:?}"
        );
    }
}

#[test]
fn read_rejects_every_hostile_id_instead_of_touching_the_filesystem() {
    for hostile_id in HOSTILE_IDS {
        let (_temp_dir, book_root) = book_with_cards_dir();
        assert!(
            style_card_for_book(&book_root, hostile_id).is_err(),
            "read must reject id {hostile_id:?}"
        );
    }
}

#[test]
fn read_of_a_builtin_id_still_resolves_without_a_user_file() {
    let (_temp_dir, book_root) = book_with_cards_dir();

    let card = style_card_for_book(&book_root, "builtin:ted-talk")
        .unwrap()
        .expect("builtin card");
    assert_eq!(card.id, "builtin:ted-talk");
}
