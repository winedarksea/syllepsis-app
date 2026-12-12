//! Merge redirects: `merged_into` chains, purge-time redirect files, the purge's persisted
//! bridging, the API gate on a redirected id, and publish links to merged notes.

use super::*;
use crate::app::commands::{create_note, merge_notes, update_note_with_prior, MergeNotesRequest};
use crate::app::lifecycle::{purge_all_trash, restore_note, set_note_hidden};
use crate::app::publish::publish_site;
use crate::app::query::served_note_by_id;
use crate::config::PageMode;
use crate::model::{Category, ObjectType, PriorEdge, PriorKind, PriorRef};
use crate::storage::NoteStore;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Test").unwrap();
    (dir, book)
}

fn note_with_body(book: &Book, title: &str, body: &str) -> String {
    let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
    note.body = body.into();
    update_note_with_prior(book, note).unwrap().id
}

fn merge(book: &Book, target: &str, sources: &[&str]) {
    let result = merge_notes(
        book,
        MergeNotesRequest {
            target_note_id: target.to_string(),
            source_note_ids: sources.iter().map(|id| id.to_string()).collect(),
        },
    )
    .unwrap();
    assert!(
        result.follow_through_warnings.is_empty(),
        "{:?}",
        result.follow_through_warnings
    );
}

fn resolved(book: &Book, id: &str) -> Option<String> {
    resolve_note_redirect(book, id)
        .unwrap()
        .map(|id| id.as_str().to_string())
}

fn stored(book: &Book, id: &str) -> Note {
    book.store.read_note(&NoteId::parse(id).unwrap()).unwrap()
}

fn set_merged_into(book: &Book, id: &str, merged_into: &str) {
    let mut note = stored(book, id);
    note.metadata.lifecycle.merged_into = Some(NoteId::parse(merged_into).unwrap());
    book.save_note(&note).unwrap();
}

#[test]
fn resolve_follows_merged_into_across_two_merges_and_stops_at_a_live_note() {
    let (_dir, book) = book();
    let first = note_with_body(&book, "first", "one");
    let second = note_with_body(&book, "second", "two");
    let third = note_with_body(&book, "third", "three");
    merge(&book, &second, &[&first]);
    merge(&book, &third, &[&second]);

    assert_eq!(resolved(&book, &first).as_deref(), Some(third.as_str()));
    assert_eq!(resolved(&book, &second).as_deref(), Some(third.as_str()));
    assert_eq!(resolved(&book, &third).as_deref(), Some(third.as_str()));
}

#[test]
fn resolve_answers_none_for_an_id_with_no_note_and_no_redirect() {
    let (_dir, book) = book();
    let unknown = NoteId::generate(ObjectType::Note.id_prefix(), "never existed");
    assert_eq!(resolved(&book, unknown.as_str()), None);
}

#[test]
fn restoring_a_merged_source_stops_its_redirect() {
    let (_dir, book) = book();
    let target = note_with_body(&book, "target", "T");
    let source = note_with_body(&book, "source", "S");
    merge(&book, &target, &[&source]);
    restore_note(&book, &source).unwrap();

    assert_eq!(stored(&book, &source).metadata.lifecycle.merged_into, None);
    assert_eq!(resolved(&book, &source).as_deref(), Some(source.as_str()));
}

#[test]
fn resolve_refuses_a_redirect_loop_and_a_chain_past_the_hop_limit() {
    let (_dir, mut book) = book();
    let a = note_with_body(&book, "a", "A");
    let b = note_with_body(&book, "b", "B");
    set_merged_into(&book, &a, &b);
    set_merged_into(&book, &b, &a);
    let loop_error = resolve_note_redirect(&book, &a).unwrap_err().to_string();
    assert!(loop_error.contains("loop"), "{loop_error}");

    let c = note_with_body(&book, "c", "C");
    let d = note_with_body(&book, "d", "D");
    let e = note_with_body(&book, "e", "E");
    set_merged_into(&book, &c, &d);
    set_merged_into(&book, &d, &e);
    book.config.merge.redirect_hop_limit = 1;
    let cap_error = resolve_note_redirect(&book, &c).unwrap_err().to_string();
    assert!(cap_error.contains("more than 1"), "{cap_error}");
    book.config.merge.redirect_hop_limit = 2;
    assert_eq!(resolved(&book, &c).as_deref(), Some(e.as_str()));
}

/// The publish alias map applies the same cap as the resolver, counting the source's own hop,
/// for a trashed source and for a purged one.
#[test]
fn publish_aliases_stop_at_the_hop_limit_exactly_where_resolve_does() {
    let (_dir, mut book) = book();
    let c = note_with_body(&book, "c", "C");
    let d = note_with_body(&book, "d", "D");
    let e = note_with_body(&book, "e", "E");
    set_merged_into(&book, &c, &d);
    set_merged_into(&book, &d, &e);
    let c_ulid = NoteId::parse(&c).unwrap().ulid().to_string();
    let d_ulid = NoteId::parse(&d).unwrap().ulid().to_string();
    let e_ulid = NoteId::parse(&e).unwrap().ulid().to_string();
    let aliases = |book: &Book| {
        let notes = book.store.read_all_notes().unwrap();
        merge_redirect_aliases(book, &notes).unwrap()
    };

    book.config.merge.redirect_hop_limit = 1;
    assert!(resolve_note_redirect(&book, &c).is_err());
    let capped = aliases(&book);
    assert_eq!(capped.get(&c_ulid), None, "{capped:?}");
    assert_eq!(capped.get(&d_ulid), Some(&e_ulid));
    book.config.merge.redirect_hop_limit = 2;
    assert_eq!(aliases(&book).get(&c_ulid), Some(&e_ulid));

    // A purged source: its redirect file is its first hop.
    let c_id = NoteId::parse(&c).unwrap();
    write_purged_merge_redirect(
        &book,
        &stored(&book, &c),
        &CategoryPrivacyFlags::default(),
        Utc::now(),
    )
    .unwrap();
    book.delete_note(&c_id).unwrap();
    book.config.merge.redirect_hop_limit = 1;
    assert!(resolve_note_redirect(&book, &c).is_err());
    assert_eq!(aliases(&book).get(&c_ulid), None);
    book.config.merge.redirect_hop_limit = 2;
    assert_eq!(resolved(&book, &c).as_deref(), Some(e.as_str()));
    assert_eq!(aliases(&book).get(&c_ulid), Some(&e_ulid));
}

#[test]
fn purging_a_merged_source_writes_a_redirect_that_keeps_resolving() {
    let (_dir, book) = book();
    let target = note_with_body(&book, "target", "T");
    let source = note_with_body(&book, "source", "S");
    merge(&book, &target, &[&source]);

    let outcome = purge_all_trash(&book).unwrap();
    assert!(outcome.purged.contains(&source));
    let source_id = NoteId::parse(&source).unwrap();
    assert!(book
        .store
        .read_note_if_exists(&source_id)
        .unwrap()
        .is_none());
    assert!(layout::merge_redirect_path(&book.root, &source_id).is_file());
    assert_eq!(resolved(&book, &source).as_deref(), Some(target.as_str()));
}

#[test]
fn purging_a_merge_target_without_merging_it_leaves_the_trashed_source_as_the_answer() {
    let (_dir, book) = book();
    let target = note_with_body(&book, "target", "T");
    let source = note_with_body(&book, "source", "S");
    merge(&book, &target, &[&source]);
    crate::app::commands::delete_note(&book, &target).unwrap();

    // The target is gone outright; the source still holds its text in the trash.
    assert_eq!(resolved(&book, &source).as_deref(), Some(source.as_str()));
}

#[test]
fn purge_saves_the_bridged_prior_on_every_kept_successor_before_deleting() {
    let (_dir, book) = book();
    book.store
        .write_category(&Category::new("kitchen"))
        .unwrap();
    let head = note_with_body(&book, "head", "H");
    let mut head_note = stored(&book, &head);
    head_note.prior = Some(PriorEdge::starts_category("kitchen"));
    book.save_note(&head_note).unwrap();
    let doomed = note_with_body(&book, "doomed", "D");
    let mut doomed_note = stored(&book, &doomed);
    doomed_note.prior = Some(PriorEdge::follows(
        NoteId::parse(&head).unwrap(),
        PriorKind::NewParagraph,
    ));
    book.save_note(&doomed_note).unwrap();
    let follower = note_with_body(&book, "follower", "F");
    let mut follower_note = stored(&book, &follower);
    follower_note.prior = Some(PriorEdge::follows(
        NoteId::parse(&doomed).unwrap(),
        PriorKind::BulletPoint,
    ));
    book.save_note(&follower_note).unwrap();

    crate::app::lifecycle::request_deletion(&book, &doomed).unwrap();
    purge_all_trash(&book).unwrap();

    let edge = stored(&book, &follower).prior.unwrap();
    assert!(matches!(&edge.target, PriorRef::Note(id) if id.as_str() == head));
    assert_eq!(edge.kind, PriorKind::BulletPoint);
}

#[test]
fn served_note_by_id_follows_the_redirect_then_applies_the_privacy_gate() {
    let (_dir, book) = book();
    let target = note_with_body(&book, "target", "T");
    let source = note_with_body(&book, "source", "S");
    merge(&book, &target, &[&source]);

    let served = served_note_by_id(&book, &source).unwrap().unwrap();
    assert_eq!(served.id, target);

    set_note_hidden(&book, &target, true).unwrap();
    assert!(served_note_by_id(&book, &source).unwrap().is_none());
}

#[test]
fn publish_links_to_a_merged_source_reach_the_target_page_and_only_when_it_is_published() {
    let dir = tempfile::tempdir().unwrap();
    let mut book = Book::create(dir.path().join("book"), "Test").unwrap();
    book.config.publish.page_mode = PageMode::PerNote;
    book.store
        .write_category(&Category::new("kitchen"))
        .unwrap();
    let sorted = |title: &str, body: &str| {
        let mut note = create_note(&book, ObjectType::Note, title, None).unwrap();
        note.body = body.into();
        note.categories = vec!["kitchen".into()];
        note.prior = Some(PriorEdge::starts_category("kitchen"));
        note.sorted = true;
        update_note_with_prior(&book, note).unwrap().id
    };
    let target = sorted("Stove", "the stove");
    let source = sorted("Range", "the range");
    sorted(
        "Oven",
        &format!("see [the range](syllepsis://note/{source})"),
    );
    merge(&book, &target, &[&source]);

    let out = dir.path().join("site");
    let report = publish_site(&book, &out, &|_, _| None).unwrap();
    let oven_page = report
        .pages_written
        .iter()
        .find(|page| page.contains("oven"))
        .unwrap();
    let html = std::fs::read_to_string(out.join(oven_page)).unwrap();
    assert!(html.contains(&format!("notes/{target}.html")), "{html}");

    crate::app::lifecycle::set_note_exclude_from_publish(&book, &target, true).unwrap();
    let report = publish_site(&book, &out, &|_, _| None).unwrap();
    let oven_page = report
        .pages_written
        .iter()
        .find(|page| page.contains("oven"))
        .unwrap();
    let html = std::fs::read_to_string(out.join(oven_page)).unwrap();
    assert!(!html.contains(&format!("notes/{target}.html")), "{html}");
    assert!(html.contains("the range"), "link text is kept: {html}");
}

#[test]
fn served_note_by_id_refuses_a_private_merged_source_even_once_the_target_is_public() {
    let (_dir, book) = book();
    let target = note_with_body(&book, "target", "T");
    let source = note_with_body(&book, "source", "S");
    set_note_hidden(&book, &source, true).unwrap();
    merge(&book, &target, &[&source]);
    // The merge hid the target; the user later unhides it.
    set_note_hidden(&book, &target, false).unwrap();
    assert!(served_note_by_id(&book, &target).unwrap().is_some());

    assert!(served_note_by_id(&book, &source).unwrap().is_none());
    purge_all_trash(&book).unwrap();
    let redirect: PurgedMergeRedirect = serde_json::from_slice(
        &std::fs::read(layout::merge_redirect_path(
            &book.root,
            &NoteId::parse(&source).unwrap(),
        ))
        .unwrap(),
    )
    .unwrap();
    assert!(redirect.source_was_private);
    assert!(served_note_by_id(&book, &source).unwrap().is_none());
    // Local link resolution is not an API: it still follows the redirect.
    assert_eq!(resolved(&book, &source).as_deref(), Some(target.as_str()));
}

#[test]
fn a_redirect_file_without_the_privacy_field_counts_as_private() {
    let redirect: PurgedMergeRedirect = serde_json::from_str(&format!(
        r#"{{"merged_into":"{}","purged_at":"2026-12-06T00:00:00Z"}}"#,
        NoteId::generate(ObjectType::Note.id_prefix(), "t").as_str()
    ))
    .unwrap();
    assert!(redirect.source_was_private);
}

#[test]
fn purge_reports_unreadable_note_files() {
    let (_dir, book) = book();
    std::fs::write(
        book.root.join(format!(
            "{}.md",
            NoteId::generate(ObjectType::Note.id_prefix(), "broken").as_str()
        )),
        "---\nid: [not an id\n---\n",
    )
    .unwrap();
    book.store.refresh().unwrap();
    let outcome = purge_all_trash(&book).unwrap();
    assert_eq!(outcome.unreadable_note_file_count, 1);
}
