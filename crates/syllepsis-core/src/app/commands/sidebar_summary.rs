//! The workspace sidebar's category list and Notebox badge count, from one scan of the notes.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::*;

/// What the sidebar shows. The workspace refreshes it on most view changes; it used to call
/// `all_categories` and `unsorted_notes` for this, which scanned every note file twice and
/// sent every unsorted note's body over IPC only to count them (5–8 s per view change on a
/// low-end phone with a 1.5k-note book).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SidebarSummary {
    /// Same list and order as [`category_listings`].
    pub categories: Vec<CategoryListing>,
    /// Same count as `unsorted_notes(book)?.len()`.
    pub unsorted_note_count: usize,
    /// Every declared category name → active notes tagged with it or with any category below it
    /// (via `parent`, as the sort tree nests them). A note counts once per category even when
    /// tagged in several of its descendants. Hidden, archived, trashed and category-hidden notes
    /// are left out (`NoteVisibility::Active`, category flags applied).
    pub category_note_counts: BTreeMap<String, usize>,
}

pub fn sidebar_summary(book: &Book) -> CoreResult<SidebarSummary> {
    let notes = book.store.read_all_notes()?;
    hydrate_categories_from_notes(book, &notes)?;
    let category_privacy = category_privacy_flags(book)?;
    let categories = category_listing::listings_for_declared_categories(book, &category_privacy)?;
    let unsorted_note_count = notes
        .iter()
        .filter(|note| is_active_unsorted_note(note, &category_privacy))
        .count();
    let category_note_counts =
        active_note_counts_by_category(&notes, &categories, &category_privacy);
    Ok(SidebarSummary {
        categories,
        unsorted_note_count,
        category_note_counts,
    })
}

/// See [`SidebarSummary::category_note_counts`].
fn active_note_counts_by_category(
    notes: &[Note],
    categories: &[CategoryListing],
    category_privacy: &crate::search::CategoryPrivacyFlags,
) -> BTreeMap<String, usize> {
    let parent_by_category_name: HashMap<&str, &str> = categories
        .iter()
        .filter_map(|listing| {
            let parent = listing.category.parent.as_deref()?;
            Some((listing.category.name.as_str(), parent))
        })
        .collect();
    let mut counts: BTreeMap<String, usize> = categories
        .iter()
        .map(|listing| (listing.category.name.clone(), 0))
        .collect();
    for note in notes {
        if !category_privacy.note_matches_visibility(note, NoteVisibility::Active) {
            continue;
        }
        let mut counted_for_this_note: HashSet<&str> = HashSet::new();
        for tag in &note.categories {
            // `insert` failing means this ancestor chain was already walked for this note; it
            // also ends a `parent` cycle.
            let mut current = Some(tag.as_str());
            while let Some(name) = current {
                if !counted_for_this_note.insert(name) {
                    break;
                }
                current = parent_by_category_name.get(name).copied();
            }
        }
        for name in counted_for_this_note {
            if let Some(count) = counts.get_mut(name) {
                *count += 1;
            }
        }
    }
    counts
}
