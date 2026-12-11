//! The workspace sidebar's category list and Notebox badge count, from one scan of the notes.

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
    Ok(SidebarSummary {
        categories,
        unsorted_note_count,
    })
}
