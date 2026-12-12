//! New-note defaults, classifications, locked-note edits, queues, rendering, and neighbors.

use super::*;

#[test]
fn new_note_inherits_categories() {
    let (_dir, book) = book();
    let mut source = create_note(&book, ObjectType::Note, "source", None).unwrap();
    source.categories = vec!["energy".into(), "design".into()];
    let source = update_note_with_prior(&book, source).unwrap();

    let child = create_note(&book, ObjectType::Note, "child", Some(&source.id)).unwrap();
    assert_eq!(
        child.categories,
        vec!["energy".to_string(), "design".into()]
    );
}

#[test]
fn new_note_defaults_to_note_classification() {
    let (_dir, book) = book();
    let note = create_note(&book, ObjectType::Note, "plain", None).unwrap();
    assert_eq!(note.object_type, ObjectType::Note);
    assert_eq!(note.metadata.classification.kind, ClassificationKind::Note);
    assert!(note.body.is_empty());
}

#[test]
fn note_classification_shortcuts_seed_editable_templates() {
    let cases = [
        (ClassificationKind::Todo, "- [ ] "),
        (ClassificationKind::Qa, "question: \nanswer: \n"),
        (ClassificationKind::Quote, "> Quote text\n\nSource: \n"),
        (
            ClassificationKind::Reference,
            "Author. (Year). Title. Source. URL.\n",
        ),
        (ClassificationKind::Code, "```text\n\n```\n"),
    ];
    let (_dir, book) = book();

    for (classification, expected_body) in cases {
        let title = format!("{classification:?}");
        let note = create_note_with_options(
            &book,
            ObjectType::Note,
            &title,
            None,
            CreateNoteOptions {
                classification: Some(classification),
                ..CreateNoteOptions::default()
            },
        )
        .unwrap();
        assert_eq!(note.object_type, ObjectType::Note);
        assert_eq!(note.metadata.classification.kind, classification);
        assert_eq!(note.body, expected_body);
    }
}

#[test]
fn table_creation_still_creates_csv_sidecar() {
    let (_dir, book) = book();
    let table = create_note_with_options(
        &book,
        ObjectType::Table,
        "data",
        None,
        CreateNoteOptions {
            classification: Some(ClassificationKind::Todo),
            ..CreateNoteOptions::default()
        },
    )
    .unwrap();
    assert_eq!(table.object_type, ObjectType::Table);
    assert_eq!(table.metadata.classification.kind, ClassificationKind::Note);
    let table_id = NoteId::parse(&table.id).unwrap();
    assert!(layout::table_companion_csv_path(&book.root, &table_id).exists());
}

#[test]
fn create_note_options_can_make_note_vanish() {
    let (_dir, book) = book();
    let note = create_note_with_options(
        &book,
        ObjectType::Note,
        "temporary",
        None,
        CreateNoteOptions {
            vanishing: true,
            vanish_days: Some(7),
            classification: None,
        },
    )
    .unwrap();
    assert!(note.metadata.lifecycle.vanish_at.is_some());
}

#[test]
fn locked_note_direct_body_edit_becomes_commentary_proposal() {
    let (_dir, book) = book();
    let note = create_note(&book, ObjectType::Note, "protected", None).unwrap();
    crate::app::lifecycle::set_note_lock(&book, &note.id, LockMode::UnlockDelay).unwrap();

    let mut edit = get_note(&book, &note.id).unwrap();
    edit.body = "a direct overwrite that should be refused".into();
    let updated = update_note_with_prior(&book, edit).unwrap();
    assert_eq!(updated.body, "");
    let commentary = book.read_all_commentary_notes().unwrap();
    assert_eq!(commentary.len(), 1);
    assert_eq!(
        commentary[0].body,
        "a direct overwrite that should be refused"
    );
    assert_eq!(
        commentary[0].commentary.as_ref().unwrap().status,
        crate::model::CommentaryStatus::Locked
    );

    // Unlocking first (a request that applies after the confirmation delay), then editing, is
    // the supported path.
    crate::app::lifecycle::set_note_lock(&book, &note.id, LockMode::None).unwrap();
    let after_confirmation_delay = Utc::now()
        + chrono::Duration::hours(i64::from(book.config.privacy.confirmation_delay_hours) + 1);
    crate::app::lifecycle::finalize_due_unlock_requests(&book, after_confirmation_delay).unwrap();
    let mut edit = get_note(&book, &note.id).unwrap();
    edit.body = "now editable".into();
    assert_eq!(
        update_note_with_prior(&book, edit).unwrap().body,
        "now editable"
    );
}

#[test]
fn unsorted_queue_excludes_sorted_and_archived() {
    let (_dir, book) = book();
    let _unsorted = create_note(&book, ObjectType::Note, "capture", None).unwrap();

    let mut sorted = create_note(&book, ObjectType::Note, "placed", None).unwrap();
    sorted.prior = Some(PriorEdge::starts_category("c"));
    sorted.sorted = true;
    update_note_with_prior(&book, sorted).unwrap();

    let queue = unsorted_notes(&book).unwrap();
    assert_eq!(queue.len(), 1);
    assert_eq!(queue[0].title, "capture");
}

#[test]
fn renders_note_markdown_with_comments_removed_and_clozes_hidden() {
    let (_dir, book) = book();
    let html = render_note_markdown(
        &book,
        None,
        Some("Keep %%private%% **public** and ||c1::hidden|hint||."),
        &|_, _| None,
    )
    .unwrap();

    assert!(html.contains("<strong>public</strong>"));
    assert!(!html.contains("private"));
    assert!(html.contains("class=\"syl-cloze\""));
    assert!(html.contains("data-hidden=\"hidden\""));
    assert!(html.contains(">hint</button>"));
}

#[test]
fn renders_task_list_items_as_disabled_checkboxes() {
    let (_dir, book) = book();
    let html = render_note_markdown(
        &book,
        None,
        Some("- [ ] open task\n- [x] done task\n- plain item\n"),
        &|_, _| None,
    )
    .unwrap();

    assert_eq!(html.matches("type=\"checkbox\"").count(), 2, "{html}");
    assert_eq!(html.matches("disabled").count(), 2, "{html}");
    assert_eq!(html.matches("checked").count(), 1, "{html}");
    assert!(!html.contains("[ ]"), "{html}");
}

#[test]
fn note_neighbors_follow_book_order() {
    let (_dir, book) = book();
    create_category(&book, Category::new("chapter")).unwrap();
    let mut first = create_note(&book, ObjectType::Note, "first", None).unwrap();
    first.prior = Some(PriorEdge::starts_category("chapter"));
    first = update_note_with_prior(&book, first).unwrap();
    let mut second = create_note(&book, ObjectType::Note, "second", None).unwrap();
    second.prior = Some(PriorEdge::follows(
        NoteId::parse(&first.id).unwrap(),
        crate::model::PriorKind::NewParagraph,
    ));
    second = update_note_with_prior(&book, second).unwrap();

    let first_neighbors = note_neighbors(&book, &first.id).unwrap();
    assert!(first_neighbors.previous.is_none());
    assert_eq!(first_neighbors.next.unwrap().id, second.id);

    let second_neighbors = note_neighbors(&book, &second.id).unwrap();
    assert_eq!(second_neighbors.previous.unwrap().id, first.id);
    assert!(second_neighbors.next.is_none());
}

#[test]
fn shared_token_count_warns_above_the_document_token_budget() {
    let words = |count: usize| {
        (0..count)
            .map(|index| format!("word{index}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let over = note_token_count_from_shared_tokenizer(&words(2_049), 2_048);
    assert_eq!(over.count, 2_049);
    assert_eq!(over.method, NoteTokenCountMethod::SharedTokenizer);
    assert!(over.warning);
    assert!(!note_token_count_from_shared_tokenizer(&words(2_048), 2_048).warning);
}
