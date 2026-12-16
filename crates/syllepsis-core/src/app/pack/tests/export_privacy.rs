//! Hidden notes, note-hiding or unreadable categories, and sealed commentary never leave the device; bundled
//! commentary keeps its id so re-import does not duplicate it.

use super::*;

fn book_key() -> crate::pinlock::BookKey {
    crate::pinlock::BookKey::new([11u8; 32], "test0001".to_string())
}

fn set_hidden(book: &Book, note_id: &str) {
    let id = NoteId::parse(note_id).unwrap();
    let mut note = book.store.read_note(&id).unwrap();
    note.metadata.lifecycle.hidden = true;
    book.save_note(&note).unwrap();
}

fn exported_titles(pack: &Pack) -> Vec<String> {
    pack.notes.iter().map(|n| n.title.clone()).collect()
}

#[test]
fn hidden_note_is_not_exported_even_when_named_or_export_all() {
    let (_d, book) = book();
    add(&book, "Public", "fine", &["garden"]);
    let hidden_id = add(&book, "Diary", "secret", &["garden"]);
    set_hidden(&book, &hidden_id);

    let mut named = spec();
    named.note_ids = vec![hidden_id.clone()];
    assert_eq!(
        exported_titles(&build_pack(&book, &named).unwrap()),
        vec!["Public"]
    );

    let mut everything = spec();
    everything.export_all = true;
    assert_eq!(
        exported_titles(&build_pack(&book, &everything).unwrap()),
        vec!["Public"]
    );
}

#[test]
fn notes_in_a_note_hiding_category_or_under_its_ancestor_are_not_exported() {
    let (_d, book) = book();
    let mut secret = Category::new("secret");
    secret.hide_tagged_notes = true;
    book.store.write_category(&secret).unwrap();
    let mut chapter = Category::new("chapter");
    chapter.parent = Some("secret".into());
    book.store.write_category(&chapter).unwrap();
    add(&book, "Public", "fine", &["garden"]);
    add(&book, "Tagged secret", "x", &["garden", "secret"]);
    add(&book, "In chapter", "y", &["garden", "chapter"]);

    let mut everything = spec();
    everything.export_all = true;
    let pack = build_pack(&book, &everything).unwrap();

    assert_eq!(exported_titles(&pack), vec!["Public"]);
    assert!(pack.categories.iter().all(|c| c.name == "garden"));
}

#[test]
fn notes_in_a_category_only_hidden_category_are_exported_with_it() {
    let (_d, book) = book();
    let mut drafts = Category::new("drafts");
    drafts.hidden = true;
    book.store.write_category(&drafts).unwrap();
    add(&book, "Draft", "x", &["drafts"]);

    let mut everything = spec();
    everything.export_all = true;
    let pack = build_pack(&book, &everything).unwrap();

    assert_eq!(exported_titles(&pack), vec!["Draft"]);
    assert!(pack
        .categories
        .iter()
        .any(|c| c.name == "drafts" && c.hidden));
}

#[test]
fn notes_in_an_unreadable_category_are_not_exported() {
    let (_d, book) = book();
    book.store.write_category(&Category::new("broken")).unwrap();
    add(&book, "Public", "fine", &["garden"]);
    add(&book, "Unknown", "x", &["broken"]);
    std::fs::write(
        crate::storage::layout::categories_dir(&book.root).join("broken.md"),
        "---\nhide_tagged_notes: [not a bool\n---\n",
    )
    .unwrap();

    let mut everything = spec();
    everything.export_all = true;
    assert_eq!(
        exported_titles(&build_pack(&book, &everything).unwrap()),
        vec!["Public"]
    );
}

/// A locked parent whose commentary child is sealed, as PIN lock leaves them.
fn locked_parent_with_sealed_commentary(book: &Book) -> String {
    let parent_id = add(book, "Secret", "hush", &["garden"]);
    let commentary = crate::app::commentary::create_commentary(
        book,
        &parent_id,
        CommentaryKind::Proposal,
        "private proposal",
    )
    .unwrap();
    let id = NoteId::parse(&parent_id).unwrap();
    let mut parent = book.store.read_note(&id).unwrap();
    crate::pinlock::encrypt_note(&mut parent, &book_key()).unwrap();
    book.save_note(&parent).unwrap();
    let mut sealed = book
        .read_commentary_note(&NoteId::parse(&commentary.id).unwrap())
        .unwrap();
    crate::pinlock::seal_commentary_note(&mut sealed, &book_key()).unwrap();
    book.save_commentary_note(&sealed).unwrap();
    parent_id
}

#[test]
fn sealed_commentary_is_never_exported_as_ciphertext() {
    let (_d, book) = book();
    locked_parent_with_sealed_commentary(&book);
    let mut with_commentary = spec();
    with_commentary.include_commentary = true;

    let (skipped_pack, skipped) = build_pack_with_key(&book, &with_commentary, None).unwrap();
    assert_eq!(skipped, 1);
    assert!(skipped_pack.commentary.is_empty());

    with_commentary.locked_note_handling = LockedNoteHandling::Decrypt;
    let (decrypted_pack, _) =
        build_pack_with_key(&book, &with_commentary, Some(&book_key())).unwrap();
    assert_eq!(decrypted_pack.notes[0].body, "hush");
    assert_eq!(decrypted_pack.commentary.len(), 1);
    assert_eq!(decrypted_pack.commentary[0].body, "private proposal");
}

#[test]
fn sealed_commentary_under_an_unlocked_parent_is_skipped_without_decrypt() {
    let (_d, book) = book();
    let parent_id = locked_parent_with_sealed_commentary(&book);
    // Parent unlocked again but its commentary child left sealed.
    let id = NoteId::parse(&parent_id).unwrap();
    let locked = book.store.read_note(&id).unwrap();
    let plain = crate::pinlock::decrypt_note(&locked, &book_key()).unwrap();
    book.save_note(&plain).unwrap();
    let mut with_commentary = spec();
    with_commentary.include_commentary = true;

    let pack = build_pack(&book, &with_commentary).unwrap();

    assert_eq!(pack.notes.len(), 1);
    assert!(pack.commentary.is_empty());
}

#[test]
fn reimporting_a_pack_does_not_duplicate_bundled_commentary() {
    let (_d, source) = book();
    let note_id = add(&source, "Compost", "body", &["garden"]);
    let commentary = crate::app::commentary::create_commentary(
        &source,
        &note_id,
        CommentaryKind::Proposal,
        "proposed edit",
    )
    .unwrap();
    let mut with_commentary = spec();
    with_commentary.include_commentary = true;
    let pack = build_pack(&source, &with_commentary).unwrap();

    let (_d2, target) = book();
    let options = selected_options(&note_id);
    import_pack(&target, &pack, &options).unwrap();
    let second = import_pack(&target, &pack, &options).unwrap();
    assert_eq!(
        second.imported,
        vec![note_id.clone()],
        "second import is an Update"
    );

    let imported = target.read_all_commentary_notes().unwrap();
    assert_eq!(imported.len(), 1);
    assert_eq!(imported[0].id.to_string(), commentary.id);
    assert_eq!(imported[0].body, "proposed edit");
}

#[test]
fn import_refuses_a_bundled_commentary_id_of_another_type_before_writing() {
    let (_d, source) = book();
    let note_id = add(&source, "Compost", "body", &["garden"]);
    crate::app::commentary::create_commentary(
        &source,
        &note_id,
        CommentaryKind::Proposal,
        "proposed edit",
    )
    .unwrap();
    let mut with_commentary = spec();
    with_commentary.include_commentary = true;
    let mut pack = build_pack(&source, &with_commentary).unwrap();
    pack.commentary[0].id = note_id.clone();

    let (_d2, target) = book();
    assert!(import_pack(&target, &pack, &selected_options(&note_id)).is_err());
    assert!(target
        .store
        .read_note_if_exists(&NoteId::parse(&note_id).unwrap())
        .unwrap()
        .is_none());
}

#[test]
fn export_preview_counts_exactly_what_the_pack_holds() {
    let (_d, book) = book();
    let shared = add(&book, "In both", "fine", &["garden", "soil"]);
    add(&book, "Soil only", "fine", &["soil"]);
    add(&book, "Elsewhere", "fine", &["kitchen"]);
    let diary = add(&book, "Diary", "private", &["garden"]);
    set_hidden(&book, &diary);
    let trashed = add(&book, "Trashed", "gone", &["garden"]);
    let mut trashed_note = book
        .store
        .read_note(&NoteId::parse(&trashed).unwrap())
        .unwrap();
    trashed_note.metadata.lifecycle.marked_for_deletion_at = Some(chrono::Utc::now());
    book.save_note(&trashed_note).unwrap();
    crate::app::commentary::create_commentary(&book, &shared, CommentaryKind::Proposal, "idea")
        .unwrap();
    locked_parent_with_sealed_commentary(&book);

    let mut chosen = spec();
    chosen.categories = vec!["garden".into(), "soil".into()];
    chosen.include_commentary = true;
    for (handling, notes, commentary) in [
        (LockedNoteHandling::Skip, 2, 1),
        (LockedNoteHandling::Decrypt, 3, 2),
    ] {
        chosen.locked_note_handling = handling;
        let preview = preview_export(&book, &chosen).unwrap();
        assert_eq!(
            preview,
            ExportPreview {
                notes,
                categories: 2,
                locked_notes: 1,
                hidden_notes: 1,
                commentary,
            }
        );
        let (pack, _) = build_pack_with_key(&book, &chosen, Some(&book_key())).unwrap();
        assert_eq!(pack.notes.len(), preview.notes);
        assert_eq!(pack.categories.len(), preview.categories);
        assert_eq!(pack.commentary.len(), preview.commentary);
    }

    chosen.export_all = true;
    chosen.include_commentary = false;
    let whole_book = preview_export(&book, &chosen).unwrap();
    assert_eq!((whole_book.notes, whole_book.commentary), (4, 0));
}
