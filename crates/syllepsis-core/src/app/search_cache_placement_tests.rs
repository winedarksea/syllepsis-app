//! Placement suggestions through the cache: nearest sorted anchors with chapter paths, the
//! suggested category, descendants left out, and privacy gating (before and during a job).

use super::*;
use crate::app::commands::placement_suggestions;
use crate::app::lifecycle::{set_category_hide_tagged_notes, set_note_hidden};
use crate::app::search_cache::CacheScope;
use crate::embeddings::repository::write_test_sidecars;
use crate::model::{Note, ObjectType, PriorEdge, PriorKind};

const PLUMBING_TEXT: &str = "kitchen sink faucet drain plumbing leak washer valve pipe trap";
const PLUMBING_VARIANT_TEXT: &str =
    "kitchen sink faucet drain plumbing leak washer valve pipe cartridge";
const GARDEN_TEXT: &str = "garden roses compost soil watering mulch pruning tulips";

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Placement").unwrap();
    (dir, book)
}

fn write_category(book: &Book, name: &str, long_name: &str) {
    let mut category = Category::new(name);
    category.long_name = long_name.into();
    book.store.write_category(&category).unwrap();
}

/// Save a note (with `prior` and `categories`) and its sidecar, as the embedding worker would.
fn add_embedded(
    book: &Book,
    cache: &SearchCorpusCache,
    title: &str,
    body: &str,
    prior: Option<PriorEdge>,
    categories: &[&str],
) -> Note {
    let mut note = book.new_note(ObjectType::Note, title).unwrap();
    note.body = body.to_string();
    note.prior = prior;
    note.categories = categories.iter().map(|name| name.to_string()).collect();
    book.save_note(&note).unwrap();
    write_test_sidecars(book, std::slice::from_ref(&note));
    cache.invalidate(CacheScope::note(&note.id));
    note
}

fn suggestions_for(book: &Book, cache: &SearchCorpusCache, note: &Note) -> PlacementSuggestions {
    let mut all = placement_suggestions(cache, book, &[note.id.to_string()]).unwrap();
    assert_eq!(all.len(), 1);
    all.remove(0)
}

fn anchor_ids(suggestions: &PlacementSuggestions) -> Vec<String> {
    suggestions
        .anchors
        .iter()
        .map(|anchor| anchor.note_id.clone())
        .collect()
}

#[test]
fn nearest_sorted_notes_are_suggested_with_chapter_path_and_category() {
    let (_dir, book) = book();
    write_category(&book, "plumbing", "Plumbing");
    write_category(&book, "garden", "Garden");
    let cache = SearchCorpusCache::default();
    let sorted_plumbing = add_embedded(
        &book,
        &cache,
        "",
        PLUMBING_TEXT,
        Some(PriorEdge::starts_category("plumbing")),
        &["plumbing"],
    );
    add_embedded(
        &book,
        &cache,
        "Roses",
        GARDEN_TEXT,
        Some(PriorEdge::starts_category("garden")),
        &["garden"],
    );
    // As similar as the sorted note, but unsorted: never an anchor.
    let unsorted_twin = add_embedded(&book, &cache, "Twin", PLUMBING_TEXT, None, &[]);
    let capture = add_embedded(&book, &cache, "", PLUMBING_VARIANT_TEXT, None, &[]);

    let suggestions = suggestions_for(&book, &cache, &capture);
    assert_eq!(
        anchor_ids(&suggestions),
        vec![sorted_plumbing.id.to_string()]
    );
    assert!(!anchor_ids(&suggestions).contains(&unsorted_twin.id.to_string()));
    let anchor = &suggestions.anchors[0];
    assert_eq!(anchor.chapter_path, vec!["Plumbing"]);
    assert_eq!(
        anchor.body_first_line, PLUMBING_TEXT,
        "untitled anchors show their first line"
    );
    let category = suggestions
        .category
        .as_ref()
        .expect("a category is suggested");
    assert_eq!(category.name, "plumbing");
    assert_eq!(category.heading, "Plumbing");
}

#[test]
fn a_category_the_note_already_carries_is_not_suggested() {
    let (_dir, book) = book();
    write_category(&book, "plumbing", "Plumbing");
    let cache = SearchCorpusCache::default();
    add_embedded(
        &book,
        &cache,
        "Sink",
        PLUMBING_TEXT,
        Some(PriorEdge::starts_category("plumbing")),
        &["plumbing"],
    );
    let capture = add_embedded(
        &book,
        &cache,
        "",
        PLUMBING_VARIANT_TEXT,
        None,
        &["plumbing"],
    );
    assert_eq!(suggestions_for(&book, &cache, &capture).category, None);
}

#[test]
fn the_notes_own_descendants_are_never_anchors() {
    let (_dir, book) = book();
    write_category(&book, "plumbing", "Plumbing");
    let cache = SearchCorpusCache::default();
    let head = add_embedded(
        &book,
        &cache,
        "Head",
        PLUMBING_TEXT,
        Some(PriorEdge::starts_category("plumbing")),
        &[],
    );
    let child = add_embedded(
        &book,
        &cache,
        "Child",
        PLUMBING_VARIANT_TEXT,
        Some(PriorEdge::follows(head.id.clone(), PriorKind::NewParagraph)),
        &[],
    );
    // Reached only through a hidden middle note: still a descendant.
    let hidden_middle = add_embedded(
        &book,
        &cache,
        "Middle",
        GARDEN_TEXT,
        Some(PriorEdge::follows(
            child.id.clone(),
            PriorKind::NewParagraph,
        )),
        &[],
    );
    set_note_hidden(&book, hidden_middle.id.as_str(), true).unwrap();
    let grandchild = add_embedded(
        &book,
        &cache,
        "Grandchild",
        PLUMBING_TEXT,
        Some(PriorEdge::follows(
            hidden_middle.id.clone(),
            PriorKind::NewParagraph,
        )),
        &[],
    );
    let unrelated_sorted = add_embedded(
        &book,
        &cache,
        "Other",
        PLUMBING_TEXT,
        Some(PriorEdge::starts_category("plumbing")),
        &[],
    );

    let anchors = anchor_ids(&suggestions_for(&book, &cache, &head));
    assert_eq!(anchors, vec![unrelated_sorted.id.to_string()]);
    assert!(!anchors.contains(&grandchild.id.to_string()));
    // An ancestor is a fine anchor; the child's own descendant is not.
    let child_anchors = anchor_ids(&suggestions_for(&book, &cache, &child));
    assert!(child_anchors.contains(&head.id.to_string()));
    assert!(!child_anchors.contains(&grandchild.id.to_string()));
}

#[test]
fn gated_notes_are_never_suggested_or_queried_and_withheld_categories_are_not_suggested() {
    let (_dir, book) = book();
    write_category(&book, "plumbing", "Plumbing");
    write_category(&book, "secret", "Secret");
    let cache = SearchCorpusCache::default();
    let hidden_sorted = add_embedded(
        &book,
        &cache,
        "Hidden",
        PLUMBING_TEXT,
        Some(PriorEdge::starts_category("plumbing")),
        &[],
    );
    set_note_hidden(&book, hidden_sorted.id.as_str(), true).unwrap();
    // The only member of a category that hides its notes.
    add_embedded(
        &book,
        &cache,
        "Tagged",
        PLUMBING_TEXT,
        Some(PriorEdge::starts_category("plumbing")),
        &["secret"],
    );
    set_category_hide_tagged_notes(&book, "secret", true).unwrap();
    let capture = add_embedded(&book, &cache, "", PLUMBING_VARIANT_TEXT, None, &[]);

    let suggestions = suggestions_for(&book, &cache, &capture);
    assert!(suggestions.anchors.is_empty(), "{suggestions:?}");
    assert_eq!(suggestions.category, None);

    // A gated note gets nothing back, even though similar sorted notes exist.
    let visible_sorted = add_embedded(
        &book,
        &cache,
        "Visible",
        PLUMBING_TEXT,
        Some(PriorEdge::starts_category("plumbing")),
        &[],
    );
    set_note_hidden(&book, capture.id.as_str(), true).unwrap();
    let gated = suggestions_for(&book, &cache, &capture);
    assert!(gated.anchors.is_empty() && gated.category.is_none());
    let other = add_embedded(&book, &cache, "", PLUMBING_VARIANT_TEXT, None, &[]);
    assert_eq!(
        anchor_ids(&suggestions_for(&book, &cache, &other)),
        vec![visible_sorted.id.to_string()]
    );
}

#[test]
fn notes_gated_while_an_unlocked_job_ran_are_dropped_afterwards() {
    let (_dir, book) = book();
    write_category(&book, "plumbing", "Plumbing");
    let cache = SearchCorpusCache::default();
    let anchor = add_embedded(
        &book,
        &cache,
        "Sink",
        PLUMBING_TEXT,
        Some(PriorEdge::starts_category("plumbing")),
        &["plumbing"],
    );
    let capture = add_embedded(&book, &cache, "", PLUMBING_VARIANT_TEXT, None, &[]);
    let mut job = cache
        .prepare_placement_suggestions(&book, &[capture.id.to_string()])
        .unwrap();
    let suggestions = job.run();
    assert_eq!(anchor_ids(&suggestions[0]), vec![anchor.id.to_string()]);
    assert!(suggestions[0].category.is_some());

    set_note_hidden(&book, anchor.id.as_str(), true).unwrap();
    set_category_hide_tagged_notes(&book, "plumbing", true).unwrap();
    let membership = cache.current_corpus_membership(&book).unwrap();
    let category_privacy = CategoryPrivacyFlags::for_book(&book).unwrap();
    let kept = membership.retain_in_placement_suggestions(suggestions, &category_privacy);
    assert!(kept[0].anchors.is_empty());
    assert_eq!(kept[0].category, None);
}

fn cache_holds_positions(cache: &SearchCorpusCache) -> bool {
    cache
        .lock_state()
        .cached
        .as_ref()
        .is_some_and(|cached| cached.overlap.has_cached_positions())
}

#[test]
fn positions_built_off_lock_are_kept_only_for_the_corpus_they_describe() {
    let (_dir, book) = book();
    write_category(&book, "plumbing", "Plumbing");
    let cache = SearchCorpusCache::default();
    add_embedded(
        &book,
        &cache,
        "Sink",
        PLUMBING_TEXT,
        Some(PriorEdge::starts_category("plumbing")),
        &[],
    );
    let capture = add_embedded(&book, &cache, "", PLUMBING_VARIANT_TEXT, None, &[]);
    let ids = vec![capture.id.to_string()];

    let mut job = cache.prepare_placement_suggestions(&book, &ids).unwrap();
    job.run();
    // A note changed while the job ran: its positions describe an older corpus.
    add_embedded(&book, &cache, "Late", GARDEN_TEXT, None, &[]);
    cache.engine(&book).unwrap();
    cache.keep_placement_positions(&job);
    assert!(!cache_holds_positions(&cache));

    placement_suggestions(&cache, &book, &ids).unwrap();
    assert!(cache_holds_positions(&cache));
}

#[test]
fn a_batch_over_the_note_limit_is_refused() {
    let (_dir, mut book) = book();
    book.config.placement.suggestion_batch_note_limit = 2;
    let cache = SearchCorpusCache::default();
    let ids: Vec<String> = (0..3)
        .map(|index| {
            add_embedded(&book, &cache, &format!("N{index}"), GARDEN_TEXT, None, &[])
                .id
                .to_string()
        })
        .collect();
    assert!(placement_suggestions(&cache, &book, &ids).is_err());
    assert_eq!(
        placement_suggestions(&cache, &book, &ids[..2])
            .unwrap()
            .len(),
        2
    );
}
