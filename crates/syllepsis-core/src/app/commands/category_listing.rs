//! The category list the UI shows: each declared category plus whether it is hidden from lists.

use super::*;

/// A declared category as the UI lists it. `hidden_in_lists` is resolved: the category is
/// self-hidden (`hidden: true`), sits under a hidden ancestor, or its file is unreadable.
/// Pickers leave such categories out; settings still list them so they can be un-hidden.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CategoryListing {
    #[serde(flatten)]
    #[cfg_attr(feature = "ts-bindings", ts(flatten))]
    pub category: Category,
    pub hidden_in_lists: bool,
}

/// All declared categories (sidebar order) with their resolved list visibility.
pub fn category_listings(book: &Book) -> CoreResult<Vec<CategoryListing>> {
    hydrate_categories_from_note_metadata(book)?;
    listings_for_declared_categories(book, &category_privacy_flags(book)?)
}

pub(super) fn listings_for_declared_categories(
    book: &Book,
    category_privacy: &crate::search::CategoryPrivacyFlags,
) -> CoreResult<Vec<CategoryListing>> {
    Ok(declared_categories_by_name(book)?
        .into_iter()
        .map(|category| CategoryListing {
            hidden_in_lists: category_privacy.hides_category(&category.name),
            category,
        })
        .collect())
}
