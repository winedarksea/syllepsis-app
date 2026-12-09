//! Category files: create/delete, declaring categories that notes reference, and removing bare
//! categories nothing references any more.
//!
//! Usage comes from a book scan, and that scan skips note, commentary and category files that do
//! not parse (a git conflict in the frontmatter, a hand-edit typo). Those files can still use a
//! category, so while any of them is outstanding a category is never deleted on the strength of
//! "no parsed file uses it". Unreadable world files do not block this: worlds never name a category.

use std::collections::{BTreeSet, HashSet};

use crate::error::{CoreError, CoreResult};
use crate::model::{Category, Note, PriorRef};
use crate::storage::{Book, NoteStore};

/// Create or overwrite a category.
///
/// Unknown category-file keys and the markdown body are backend-owned (the API never carries
/// them): an overwrite keeps the stored ones and a new category starts with none, so stray client
/// fields are never persisted.
pub fn create_category(book: &Book, mut category: Category) -> CoreResult<()> {
    (category.extra, category.body) = match book.store.read_category(&category.name) {
        Ok(stored) => (stored.extra, stored.body),
        Err(CoreError::NotFound(_)) => Default::default(),
        Err(error) => return Err(error),
    };
    book.store.write_category(&category)
}

/// Delete a category only when no notes or category hierarchy edges still depend on it, and only
/// when every note and category file parsed (an unparseable one might be the remaining user).
pub fn delete_category(book: &Book, name: &str) -> CoreResult<()> {
    book.store.read_category(name)?;
    let Some(referenced) = scan_referenced_category_names(book)? else {
        let unreadable_paths: Vec<String> = book
            .store
            .load_issues_excluding_worlds()
            .into_iter()
            .map(|issue| issue.path)
            .collect();
        return Err(CoreError::InvalidBook(format!(
            "category '{name}' cannot be deleted while some files cannot be read (they may still \
             use it): {}",
            unreadable_paths.join(", ")
        )));
    };
    if referenced.contains(name) {
        return Err(CoreError::InvalidBook(format!(
            "category '{name}' is still used by notes or category structure"
        )));
    }
    book.store.delete_category(name)
}

/// Remove bare categories (no user-set fields) that nothing references. One scan per call; skipped
/// entirely while any file failed to load, since its references are unknown.
///
/// Callers that defer this (the editor save path, book-open maintenance) must run it under the
/// same book lock as saves: the scan and the deletes then see every save that landed before it,
/// so a category a concurrent save just started using is never deleted.
pub fn cleanup_unused_default_categories(book: &Book) -> CoreResult<()> {
    for name in unused_default_category_names(book)? {
        book.store.delete_category(&name)?;
    }
    Ok(())
}

/// The bare categories [`cleanup_unused_default_categories`] would delete now, without deleting
/// them; empty while any file failed to load. Lets book-open maintenance scan on a private handle
/// and take the book lock only when there is something to delete.
pub fn unused_default_category_names(book: &Book) -> CoreResult<Vec<String>> {
    let Some(referenced) = scan_referenced_category_names(book)? else {
        return Ok(Vec::new());
    };
    Ok(book
        .store
        .categories()?
        .into_iter()
        .filter(|category| {
            !category_has_user_meaningful_fields(category) && !referenced.contains(&category.name)
        })
        .map(|category| category.name)
        .collect())
}

/// Every category name referenced by a note's categories, a note's prior target, or another
/// category's `parent`. `None` when the scan reported load issues, so the set is incomplete.
fn scan_referenced_category_names(book: &Book) -> CoreResult<Option<HashSet<String>>> {
    // Rescan first: a note file added outside the app since the last scan (git pull, a copy) is
    // not in the index, so neither its categories nor its parse failure would be seen.
    book.store.refresh()?;
    let mut referenced = HashSet::new();
    for note in book.store.read_all_notes()? {
        if let Some(PriorRef::Category(category)) = note.prior.map(|prior| prior.target) {
            referenced.insert(category);
        }
        referenced.extend(note.categories);
    }
    for category in book.store.categories()? {
        if let Some(parent) = category.parent {
            referenced.insert(parent);
        }
    }
    // Worlds never name categories, so a broken world file cannot hide a category user.
    if !book.store.load_issues_excluding_worlds().is_empty() {
        return Ok(None);
    }
    Ok(Some(referenced))
}

fn category_has_user_meaningful_fields(category: &Category) -> bool {
    let display_name = category.long_name.trim();
    (!display_name.is_empty() && display_name != category.name)
        || category.icon.is_some()
        || category.location.is_some()
        || category.region.is_some()
        || category.parent.is_some()
        || category.hidden
        || category.hide_tagged_notes
        || category.exclude_from_search
        || category.exclude_from_publish
        // A body is user-written text: deleting the file as "unused" would lose it.
        || !category.body.trim().is_empty()
}

/// Declare a category file for any category referenced by a note that does not yet have one.
/// Without this, a `#tag` added to a note only lives in the note's frontmatter and never appears
/// in the sidebar (which lists declared categories). Existing category files are left untouched so
/// user customizations (icon, long name, privacy) survive.
pub(super) fn ensure_categories_declared(book: &Book, categories: &[String]) -> CoreResult<()> {
    for name in categories {
        if name.trim().is_empty() {
            continue;
        }
        match book.store.read_category(name) {
            Ok(_) => {}
            Err(CoreError::NotFound(_)) => {
                book.store.write_category(&Category::new(name.clone()))?
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

pub(super) fn hydrate_categories_from_note_metadata(book: &Book) -> CoreResult<()> {
    hydrate_categories_from_notes(book, &book.store.read_all_notes()?)
}

/// [`hydrate_categories_from_note_metadata`] over notes the caller already read, so a command
/// that needs the notes anyway scans the book once.
pub(super) fn hydrate_categories_from_notes(book: &Book, notes: &[Note]) -> CoreResult<()> {
    let mut referenced_categories = BTreeSet::new();
    for note in notes {
        referenced_categories.extend(
            note.categories
                .iter()
                .filter(|category: &&String| !category.trim().is_empty())
                .cloned(),
        );
        if let Some(PriorRef::Category(category)) = note.prior.as_ref().map(|prior| &prior.target) {
            if !category.trim().is_empty() {
                referenced_categories.insert(category.clone());
            }
        }
    }
    let referenced_categories: Vec<String> = referenced_categories.into_iter().collect();
    ensure_categories_declared(book, &referenced_categories)
}
