//! Pack export selection, commentary bundling, import into existing or new books, category mapping.

use super::*;

#[test]
fn export_selects_by_category_and_bundles_used_categories() {
    let (_d, book) = book();
    add(&book, "Compost", "greens and browns", &["garden"]);
    add(&book, "Wiring", "breaker panel", &["electrical"]);
    book.store.write_category(&Category::new("garden")).unwrap();

    let pack = build_pack(&book, &spec()).unwrap();
    assert_eq!(pack.notes.len(), 1);
    assert_eq!(pack.notes[0].title, "Compost");
    assert!(pack.categories.iter().any(|c| c.name == "garden"));
}

#[test]
fn import_into_another_book_creates_notes_and_categories() {
    let (_d, source) = book();
    add(&source, "Compost", "greens and browns", &["garden"]);
    source
        .store
        .write_category(&Category::new("garden"))
        .unwrap();
    let pack = build_pack(&source, &spec()).unwrap();

    let (_d2, target) = book();
    let preview = preview_import(&target, &pack).unwrap();
    assert_eq!(preview.notes[0].status, ImportStatus::New);

    let options = ImportOptions {
        selected_note_ids: vec![pack.notes[0].id.clone()],
        category_map: BTreeMap::new(),
        resolutions: BTreeMap::new(),
    };
    let report = import_pack(&target, &pack, &options).unwrap();
    assert_eq!(report.imported.len(), 1);
    assert!(report.created_categories.contains(&"garden".to_string()));

    let imported = get_note(&target, &pack.notes[0].id).unwrap();
    assert_eq!(imported.body, "greens and browns");
    assert!(imported
        .metadata
        .packs
        .packs
        .contains(&"garden-pack".to_string()));
    assert_eq!(
        imported.metadata.packs.pack_version.as_deref(),
        Some("1.0.0")
    );
}

#[test]
fn export_keeps_in_pack_prior_drops_out_of_pack_prior() {
    use crate::app::commands::update_note_with_prior;
    use crate::model::prior::{PriorEdge, PriorKind, PriorRef};

    let (_d, book) = book();
    let a_id_str = add(&book, "NoteA", "body a", &["garden"]);
    let b_id_str = add(&book, "NoteB", "body b", &["garden"]);
    let outside_id_str = add(&book, "Outside", "body outside", &["electrical"]);

    // Set NoteB to follow NoteA (both in pack).
    let a_id = NoteId::parse(&a_id_str).unwrap();
    let mut note_b = get_note(&book, &b_id_str).unwrap();
    note_b.prior = Some(PriorEdge {
        target: PriorRef::Note(a_id.clone()),
        kind: PriorKind::NewParagraph,
    });
    update_note_with_prior(&book, note_b).unwrap();

    // Set NoteA to follow Outside (out-of-pack).
    let outside_id = NoteId::parse(&outside_id_str).unwrap();
    let mut note_a = get_note(&book, &a_id_str).unwrap();
    note_a.prior = Some(PriorEdge {
        target: PriorRef::Note(outside_id.clone()),
        kind: PriorKind::NewParagraph,
    });
    update_note_with_prior(&book, note_a).unwrap();

    book.store.write_category(&Category::new("garden")).unwrap();
    let pack = build_pack(&book, &spec()).unwrap();
    assert_eq!(pack.notes.len(), 2);

    // NoteB's prior (→ NoteA, in-pack) should be preserved.
    let pn_b = pack.notes.iter().find(|n| n.id == b_id_str).unwrap();
    assert!(pn_b.prior.is_some(), "in-pack prior should be kept");

    // NoteA's prior (→ Outside, not in pack) should be dropped.
    let pn_a = pack.notes.iter().find(|n| n.id == a_id_str).unwrap();
    assert!(pn_a.prior.is_none(), "out-of-pack prior should be dropped");
}

#[test]
fn include_commentary_round_trips() {
    let (_d, source) = book();
    let note_id = add(&source, "Compost", "body", &["garden"]);
    // Create a commentary child.
    crate::app::commentary::create_commentary(
        &source,
        &note_id,
        CommentaryKind::Proposal,
        "proposed edit",
    )
    .unwrap();
    source
        .store
        .write_category(&Category::new("garden"))
        .unwrap();

    let mut s = spec();
    s.include_commentary = true;
    let pack = build_pack(&source, &s).unwrap();
    assert_eq!(pack.commentary.len(), 1);
    assert_eq!(pack.commentary[0].body, "proposed edit");

    // A pack without include_commentary should omit it.
    let pack_no_comm = build_pack(&source, &spec()).unwrap();
    assert!(pack_no_comm.commentary.is_empty());
}

#[test]
fn bundled_commentary_respects_selected_parent_notes() {
    let (_d, source) = book();
    let selected_id = add(&source, "Compost", "body selected", &["garden"]);
    let unselected_id = add(&source, "Mulch", "body unselected", &["garden"]);
    crate::app::commentary::create_commentary(
        &source,
        &selected_id,
        CommentaryKind::Proposal,
        "selected commentary",
    )
    .unwrap();
    crate::app::commentary::create_commentary(
        &source,
        &unselected_id,
        CommentaryKind::Proposal,
        "unselected commentary",
    )
    .unwrap();
    source
        .store
        .write_category(&Category::new("garden"))
        .unwrap();

    let initial_pack = build_pack(&source, &spec()).unwrap();
    let mut commentary_spec = spec();
    commentary_spec.include_commentary = true;
    let commentary_pack = build_pack(&source, &commentary_spec).unwrap();

    let (_target_dir, target) = book();
    let initial_options = ImportOptions {
        selected_note_ids: vec![selected_id.clone(), unselected_id.clone()],
        category_map: BTreeMap::new(),
        resolutions: BTreeMap::new(),
    };
    import_pack(&target, &initial_pack, &initial_options).unwrap();

    let selected_only_options = selected_options(&selected_id);
    import_pack(&target, &commentary_pack, &selected_only_options).unwrap();

    let commentary = target.read_all_commentary_notes().unwrap();
    assert!(commentary
        .iter()
        .any(|note| note.body == "selected commentary"));
    assert!(!commentary
        .iter()
        .any(|note| note.body == "unselected commentary"));
}

#[test]
fn import_pack_as_new_book_creates_book_with_all_notes() {
    let (_d, source) = book();
    add(&source, "Compost", "greens and browns", &["garden"]);
    add(&source, "Wiring", "breaker panel", &["electrical"]);
    source
        .store
        .write_category(&Category::new("garden"))
        .unwrap();
    source
        .store
        .write_category(&Category::new("electrical"))
        .unwrap();
    let pack = build_pack(
        &source,
        &ExportSpec {
            id: "full".into(),
            name: "Full".into(),
            version: "1.0.0".into(),
            export_all: true,
            ..Default::default()
        },
    )
    .unwrap();

    let dest_dir = tempfile::tempdir().unwrap();
    let book_path = dest_dir.path().join("new-book");
    let new_book =
        crate::app::pack::import_pack_as_new_book(&book_path, "New Book", &pack).unwrap();
    let notes = new_book.store.read_all_notes().unwrap();
    assert_eq!(notes.len(), 2);
    assert!(notes.iter().any(|n| n.title == "Compost"));
    assert!(notes.iter().any(|n| n.title == "Wiring"));
    let cats: Vec<_> = new_book
        .store
        .categories()
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert!(cats.contains(&"garden".to_string()));
    assert!(cats.contains(&"electrical".to_string()));
}

#[test]
fn export_all_exports_every_non_deleted_note() {
    let (_d, book) = book();
    add(&book, "Compost", "greens and browns", &["garden"]);
    add(&book, "Wiring", "breaker panel", &["electrical"]);
    let deleted_id = add(&book, "Draft", "wip", &["scratch"]);
    let nid = NoteId::parse(&deleted_id).unwrap();
    let mut draft = book.store.read_note(&nid).unwrap();
    draft.metadata.lifecycle.marked_for_deletion_at = Some(chrono::Utc::now());
    book.save_note(&draft).unwrap();

    let all_spec = ExportSpec {
        id: "full-book".into(),
        name: "Full Book".into(),
        version: "1.0.0".into(),
        export_all: true,
        ..Default::default()
    };
    let pack = build_pack(&book, &all_spec).unwrap();
    assert_eq!(pack.notes.len(), 2, "deleted note must be excluded");
    assert!(pack.notes.iter().any(|n| n.title == "Compost"));
    assert!(pack.notes.iter().any(|n| n.title == "Wiring"));
    assert_eq!(pack.manifest.export_kind, ExportKind::Book);
}

#[test]
fn category_mapping_renames_incoming_onto_local() {
    let (_d, source) = book();
    let id = add(&source, "Compost", "greens", &["garden"]);
    let pack = build_pack(&source, &spec()).unwrap();

    let (_d2, target) = book();
    target
        .store
        .write_category(&Category::new("plants"))
        .unwrap();

    // Suggest nothing for "garden" (no case-insensitive local match), but the user maps it.
    let preview = preview_import(&target, &pack).unwrap();
    let garden = preview
        .category_suggestions
        .iter()
        .find(|m| m.incoming == "garden")
        .unwrap();
    assert_eq!(garden.suggested_local, None);

    let mut map = BTreeMap::new();
    map.insert("garden".to_string(), "plants".to_string());
    let options = ImportOptions {
        selected_note_ids: vec![id.clone()],
        category_map: map,
        resolutions: BTreeMap::new(),
    };
    import_pack(&target, &pack, &options).unwrap();

    let imported = get_note(&target, &id).unwrap();
    assert_eq!(imported.categories, vec!["plants".to_string()]);
}
