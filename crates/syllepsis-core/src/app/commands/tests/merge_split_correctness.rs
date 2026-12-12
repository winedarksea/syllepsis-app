//! Merge source de-duplication and privacy inheritance, split tail placement, packs and offsets.

use super::*;
use crate::app::lifecycle::{
    set_category_exclude_from_publish, set_category_hidden, set_category_hide_tagged_notes,
    set_note_exclude_from_search, set_note_hidden, set_note_lock,
};
use crate::model::{PriorKind, PriorRef};
use crate::sort::RenderItem;

fn note_with_body(book: &Book, title: &str, body: &str) -> NoteDto {
    let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
    note.body = body.into();
    update_note_with_prior(book, note).unwrap()
}

fn stored(book: &Book, id: &str) -> Note {
    book.store.read_note(&NoteId::parse(id).unwrap()).unwrap()
}

fn merge(book: &Book, target: &NoteDto, sources: &[&str]) -> CoreResult<MergeNotesResult> {
    merge_notes(
        book,
        MergeNotesRequest {
            target_note_id: target.id.clone(),
            source_note_ids: sources.iter().map(|id| id.to_string()).collect(),
        },
    )
}

fn split(book: &Book, note: &NoteDto, split_at: usize) -> SplitNoteOutcome {
    split_note(
        book,
        SplitNoteRequest {
            note_id: note.id.clone(),
            split_at,
            second_title: Some("tail".into()),
        },
    )
    .unwrap()
}

fn add_to_pack(book: &Book, id: &str) {
    let mut note = stored(book, id);
    note.metadata.packs.packs = vec!["starter".into()];
    book.save_note(&note).unwrap();
}

fn protections(result: &MergeNotesResult) -> Vec<(MergeInheritedProtection, Option<String>)> {
    result
        .privacy
        .warnings
        .iter()
        .map(|warning| (warning.protection, warning.via_category.clone()))
        .collect()
}

// ── merge: sources ────────────────────────────────────────────────────────

#[test]
fn merge_deduplicates_sources_by_ulid_and_skips_the_target_under_a_stale_slug() {
    let (_dir, book) = book();
    let target = note_with_body(&book, "target", "T");
    let source = note_with_body(&book, "source", "S");
    let parsed_target = NoteId::parse(&target.id).unwrap();
    let parsed_source = NoteId::parse(&source.id).unwrap();
    let stale_target = NoteId::with_ulid(parsed_target.type_prefix(), "old", parsed_target.ulid());
    let stale_source = NoteId::with_ulid(parsed_source.type_prefix(), "old", parsed_source.ulid());

    let merged = merge(
        &book,
        &target,
        &[
            &source.id,
            stale_source.as_str(),
            stale_target.as_str(),
            &source.id,
        ],
    )
    .unwrap();

    assert_eq!(merged.note.body, "T\n\n---\n\n**source**\n\nS");
}

#[test]
fn merge_refuses_a_lifecycle_locked_source_and_leaves_the_target_alone() {
    let (_dir, book) = book();
    let target = note_with_body(&book, "target", "target text");
    let source = note_with_body(&book, "source", "fact-gated text");
    set_note_lock(&book, &source.id, LockMode::FactCheckGate).unwrap();

    let error = merge(&book, &target, &[&source.id]).unwrap_err();

    assert!(matches!(error, CoreError::Locked(_)), "{error}");
    assert_eq!(stored(&book, &target.id).body, "target text");
}

#[test]
fn merge_into_a_pack_note_marks_it_locally_modified() {
    let (_dir, book) = book();
    let target = note_with_body(&book, "target", "pack text");
    let source = note_with_body(&book, "source", "my addition");
    add_to_pack(&book, &target.id);

    merge(&book, &target, &[&source.id]).unwrap();

    assert!(stored(&book, &target.id).metadata.packs.locally_modified);
}

// ── merge: privacy ────────────────────────────────────────────────────────

#[test]
fn merge_target_inherits_a_sources_own_privacy_flags_with_a_warning_each() {
    let (_dir, book) = book();
    let target = note_with_body(&book, "target", "public");
    let source = note_with_body(&book, "source", "private");
    set_note_hidden(&book, &source.id, true).unwrap();
    set_note_exclude_from_search(&book, &source.id, true).unwrap();

    let merged = merge(&book, &target, &[&source.id]).unwrap();

    let lifecycle = stored(&book, &target.id).metadata.lifecycle;
    assert!(lifecycle.hidden && lifecycle.exclude_from_search);
    assert!(!lifecycle.exclude_from_publish);
    assert_eq!(
        protections(&merged),
        vec![
            (MergeInheritedProtection::Hidden, None),
            (MergeInheritedProtection::ExcludeFromSearch, None),
        ]
    );
    assert_eq!(merged.privacy.warnings[0].source_note_id, source.id);
}

#[test]
fn merge_target_inherits_flags_from_a_sources_categories() {
    let (_dir, book) = book();
    create_category(&book, Category::new("diary")).unwrap();
    set_category_hide_tagged_notes(&book, "diary", true).unwrap();
    set_category_exclude_from_publish(&book, "diary", true).unwrap();
    let target = note_with_body(&book, "target", "public");
    let mut source = note_with_body(&book, "source", "entry");
    source.categories = vec!["diary".into()];
    let source = update_note_with_prior(&book, source).unwrap();

    let merged = merge(&book, &target, &[&source.id]).unwrap();

    let lifecycle = stored(&book, &target.id).metadata.lifecycle;
    assert!(lifecycle.hidden && lifecycle.exclude_from_publish);
    assert_eq!(
        protections(&merged),
        vec![
            (MergeInheritedProtection::Hidden, Some("diary".into())),
            (
                MergeInheritedProtection::ExcludeFromPublish,
                Some("diary".into())
            ),
        ]
    );
}

#[test]
fn merge_target_does_not_inherit_a_category_only_hidden_flag() {
    let (_dir, book) = book();
    create_category(&book, Category::new("drafts")).unwrap();
    set_category_hidden(&book, "drafts", true).unwrap();
    let target = note_with_body(&book, "target", "public");
    let mut source = note_with_body(&book, "source", "entry");
    source.categories = vec!["drafts".into()];
    let source = update_note_with_prior(&book, source).unwrap();

    let merged = merge(&book, &target, &[&source.id]).unwrap();

    assert!(!stored(&book, &target.id).metadata.lifecycle.hidden);
    assert!(protections(&merged).is_empty());
}

#[test]
fn merge_target_inherits_publish_exclusion_from_the_section_a_source_sits_in() {
    let (_dir, book) = book();
    create_category(&book, Category::new("unpublished")).unwrap();
    set_category_exclude_from_publish(&book, "unpublished", true).unwrap();
    let target = note_with_body(&book, "target", "public");
    let mut opener = note_with_body(&book, "opener", "first");
    opener.prior = Some(PriorEdge::starts_category("unpublished"));
    let opener = update_note_with_prior(&book, opener).unwrap();
    let mut source = note_with_body(&book, "source", "second");
    source.prior = Some(PriorEdge::follows(
        NoteId::parse(&opener.id).unwrap(),
        PriorKind::NewParagraph,
    ));
    let source = update_note_with_prior(&book, source).unwrap();

    let merged = merge(&book, &target, &[&source.id]).unwrap();

    assert!(
        stored(&book, &target.id)
            .metadata
            .lifecycle
            .exclude_from_publish
    );
    assert_eq!(
        protections(&merged),
        vec![(
            MergeInheritedProtection::ExcludeFromPublish,
            Some("unpublished".into())
        )]
    );
}

fn corrupt_category_file(book: &Book, name: &str) {
    std::fs::write(
        crate::storage::layout::categories_dir(&book.root).join(format!("{name}.md")),
        "---\nhidden: [not a bool\n---\n",
    )
    .unwrap();
}

#[test]
fn merge_of_a_source_tagged_with_an_unreadable_category_is_refused() {
    let (_dir, book) = book();
    create_category(&book, Category::new("broken")).unwrap();
    let target = note_with_body(&book, "target", "public");
    let mut source = note_with_body(&book, "source", "unknown privacy");
    source.categories = vec!["broken".into()];
    let source = update_note_with_prior(&book, source).unwrap();
    corrupt_category_file(&book, "broken");

    assert!(merge(&book, &target, &[&source.id]).is_err());
    assert_eq!(stored(&book, &target.id).body, "public");
}

#[test]
fn merge_treats_a_section_with_an_unreadable_category_file_as_withheld_from_publish() {
    let (_dir, book) = book();
    create_category(&book, Category::new("broken")).unwrap();
    let target = note_with_body(&book, "target", "public");
    let mut source = note_with_body(&book, "source", "unknown privacy");
    source.prior = Some(PriorEdge::starts_category("broken"));
    let source = update_note_with_prior(&book, source).unwrap();
    corrupt_category_file(&book, "broken");

    let merged = merge(&book, &target, &[&source.id]).unwrap();

    assert!(
        stored(&book, &target.id)
            .metadata
            .lifecycle
            .exclude_from_publish
    );
    assert_eq!(
        protections(&merged),
        vec![(
            MergeInheritedProtection::ExcludeFromPublish,
            Some("broken".into())
        )]
    );
}

#[test]
fn merge_target_takes_the_strictest_lock_of_its_sources() {
    let (_dir, mut book) = book();
    // A zero delay lets an unlock-delay source pass the merge gate at all.
    book.config.privacy.unlock_delay_hours = 0;
    let target = note_with_body(&book, "target", "open");
    let source = note_with_body(&book, "source", "delayed");
    set_note_lock(&book, &source.id, LockMode::UnlockDelay).unwrap();

    let merged = merge(&book, &target, &[&source.id]).unwrap();

    let lifecycle = stored(&book, &target.id).metadata.lifecycle;
    assert_eq!(lifecycle.lock, LockMode::UnlockDelay);
    assert!(lifecycle.lock_set_at.is_some());
    assert_eq!(merged.privacy.lock, LockMode::UnlockDelay);
    assert_eq!(
        protections(&merged),
        vec![(MergeInheritedProtection::Lock, None)]
    );
}

#[test]
fn merge_of_plain_notes_gives_no_privacy_warnings() {
    let (_dir, book) = book();
    let target = note_with_body(&book, "target", "a");
    let source = note_with_body(&book, "source", "b");

    let merged = merge(&book, &target, &[&source.id]).unwrap();

    assert!(merged.privacy.warnings.is_empty());
    assert_eq!(merged.privacy.flags, MergedPrivacyFlags::default());
}

// ── split ─────────────────────────────────────────────────────────────────

#[test]
fn split_tail_is_not_a_pack_member_and_the_pack_original_is_locally_modified() {
    let (_dir, book) = book();
    let note = note_with_body(&book, "whole", "head. tail.");
    add_to_pack(&book, &note.id);

    let outcome = split(&book, &note, "head.".len());

    assert!(stored(&book, &outcome.second.id)
        .metadata
        .packs
        .packs
        .is_empty());
    assert!(
        stored(&book, &outcome.first.id)
            .metadata
            .packs
            .locally_modified
    );
}

#[test]
fn split_of_a_list_item_joins_the_tail_as_the_same_list_kind() {
    let (_dir, book) = book();
    let parent = note_with_body(&book, "parent", "intro");
    let mut item = note_with_body(&book, "item", "one. two.");
    item.prior = Some(PriorEdge::follows(
        NoteId::parse(&parent.id).unwrap(),
        PriorKind::NumberedList,
    ));
    let item = update_note_with_prior(&book, item).unwrap();

    let outcome = split(&book, &item, "one.".len());

    let tail_prior = stored(&book, &outcome.second.id).prior.unwrap();
    assert_eq!(tail_prior.kind, PriorKind::NumberedList);
    assert!(matches!(tail_prior.target, PriorRef::Note(id) if id.as_str() == item.id));
}

#[test]
fn split_tail_lands_between_the_original_and_its_former_successor() {
    let (_dir, book) = book();
    create_category(&book, Category::new("chapter")).unwrap();
    let mut original = note_with_body(&book, "original", "head. tail.");
    original.prior = Some(PriorEdge::starts_category("chapter"));
    let original = update_note_with_prior(&book, original).unwrap();
    let mut successor = note_with_body(&book, "successor", "after");
    successor.prior = Some(PriorEdge::follows(
        NoteId::parse(&original.id).unwrap(),
        PriorKind::SameParagraph,
    ));
    let successor = update_note_with_prior(&book, successor).unwrap();

    let outcome = split(&book, &original, "head.".len());

    let successor_prior = stored(&book, &successor.id).prior.unwrap();
    assert_eq!(successor_prior.kind, PriorKind::SameParagraph);
    assert!(
        matches!(successor_prior.target, PriorRef::Note(id) if id.as_str() == outcome.second.id)
    );
    assert_eq!(
        outcome.repositioned_note_ids,
        vec![outcome.second.id.clone(), successor.id.clone()]
    );
    let order: Vec<String> = book_view(&book)
        .unwrap()
        .into_iter()
        .filter_map(|item| match item {
            RenderItem::Note(note) => Some(note.id.as_str().to_string()),
            RenderItem::Heading { .. } => None,
        })
        .collect();
    assert_eq!(order, vec![original.id, outcome.second.id, successor.id]);
}

#[test]
fn split_takes_a_utf8_byte_offset_into_non_ascii_text() {
    let (_dir, book) = book();
    let note = note_with_body(&book, "whole", "café ☕ naïve tail");

    let outcome = split(&book, &note, "café ☕".len());

    assert_eq!(outcome.first.body, "café ☕");
    assert_eq!(outcome.second.body, "naïve tail");
}

// ── insert_note_after ─────────────────────────────────────────────────────

#[test]
fn insert_note_after_refuses_to_place_a_note_after_its_own_successor() {
    let (_dir, book) = book();
    let first = note_with_body(&book, "first", "a");
    let mut second = note_with_body(&book, "second", "b");
    let first_id = NoteId::parse(&first.id).unwrap();
    second.prior = Some(PriorEdge::follows(
        first_id.clone(),
        PriorKind::NewParagraph,
    ));
    let second = update_note_with_prior(&book, second).unwrap();
    let second_id = NoteId::parse(&second.id).unwrap();

    assert!(insert_note_after(&book, &first_id, &second_id, PriorKind::NewParagraph).is_err());
    assert!(insert_note_after(&book, &first_id, &first_id, PriorKind::NewParagraph).is_err());
    assert!(stored(&book, &first.id).prior.is_none());
}

// ── split: placement problems after both halves are saved ─────────────────

/// A chapter opener "head. tail." followed by one successor; returns (original, successor).
fn chapter_with_successor(book: &Book) -> (NoteDto, NoteDto) {
    create_category(book, Category::new("chapter")).unwrap();
    let mut original = note_with_body(book, "original", "head. tail.");
    original.prior = Some(PriorEdge::starts_category("chapter"));
    let original = update_note_with_prior(book, original).unwrap();
    let mut successor = note_with_body(book, "successor", "after");
    successor.prior = Some(PriorEdge::follows(
        NoteId::parse(&original.id).unwrap(),
        PriorKind::NewParagraph,
    ));
    let successor = update_note_with_prior(book, successor).unwrap();
    (original, successor)
}

#[test]
fn split_with_a_duplicated_successor_file_still_succeeds_with_a_warning() {
    let (_dir, book) = book();
    let (original, successor) = chapter_with_successor(&book);
    // A second copy of the successor's file makes it unreadable (duplicated id), so it is not
    // moved; the split must still report success, not invite a retry.
    let successor_path = book
        .store
        .indexed_note_file_path(&NoteId::parse(&successor.id).unwrap())
        .unwrap()
        .unwrap();
    std::fs::copy(
        &successor_path,
        successor_path.with_file_name("copy-of-successor.md"),
    )
    .unwrap();
    book.store.refresh().unwrap();

    let outcome = split(&book, &original, "head.".len());

    assert_eq!(stored(&book, &original.id).body, "head.");
    assert_eq!(stored(&book, &outcome.second.id).body, "tail.");
    assert_eq!(
        outcome.repositioned_note_ids,
        vec![outcome.second.id.clone()]
    );
    assert_eq!(
        outcome.placement_warnings.len(),
        1,
        "{:?}",
        outcome.placement_warnings
    );
    assert!(outcome.placement_warnings[0].contains("could not be read"));
}

#[test]
fn split_warns_when_unreadable_note_files_may_hide_a_successor() {
    let (_dir, book) = book();
    let (original, _successor) = chapter_with_successor(&book);
    let original_path = book
        .store
        .indexed_note_file_path(&NoteId::parse(&original.id).unwrap())
        .unwrap()
        .unwrap();
    let broken = NoteId::generate("note", "broken");
    std::fs::write(
        original_path.with_file_name(format!("{}.md", broken.as_str())),
        "---\nid: [not an id\n---\n",
    )
    .unwrap();
    book.store.refresh().unwrap();

    let outcome = split(&book, &original, "head.".len());

    assert_eq!(outcome.repositioned_note_ids.len(), 2);
    assert_eq!(
        outcome.placement_warnings.len(),
        1,
        "{:?}",
        outcome.placement_warnings
    );
    assert!(outcome.placement_warnings[0].contains("could not be read"));
}
