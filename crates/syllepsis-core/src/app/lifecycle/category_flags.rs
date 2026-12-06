//! Per-category privacy toggles. A category carries four independent flags: `hidden` (the
//! category itself leaves category lists and facets; its notes stay visible), `hide_tagged_notes`
//! (its notes are hidden like a note-level `hidden`), `exclude_from_search`, and
//! `exclude_from_publish`. `private` is a preset that sets all four.

use std::collections::{HashMap, HashSet};

use crate::error::{CoreError, CoreResult};
use crate::model::{Category, ObjectType};
use crate::storage::{Book, NoteStore};

/// Toggle a category's `private` **preset**: turns every capability on (or off) at once — the
/// category and its notes are hidden, excluded from search/RAG, and gitignored + withheld from
/// the publish.
pub fn set_category_private(book: &Book, name: &str, private: bool) -> CoreResult<()> {
    edit_category(book, name, |category| {
        category.hidden = private;
        category.hide_tagged_notes = private;
        category.exclude_from_search = private;
        category.exclude_from_publish = private;
    })?;
    if private {
        crate::app::search::prune_unsearchable_index_rows(book)?;
    }
    Ok(())
}

/// Toggle a category's `hidden` flag: the category itself drops out of the sidebar and search
/// facets. Its notes are unaffected (see [`set_category_hide_tagged_notes`]).
pub fn set_category_hidden(book: &Book, name: &str, hidden: bool) -> CoreResult<()> {
    edit_category(book, name, |category| category.hidden = hidden)
}

/// Toggle a category's `hide_tagged_notes` flag: every note tagged with it or a subcategory drops
/// out of default views, exports, the graph, pack export, search (every mode) and the API. The UI
/// confirms first with
/// [`category_tagged_note_count`].
pub fn set_category_hide_tagged_notes(book: &Book, name: &str, hide: bool) -> CoreResult<()> {
    edit_category(book, name, |category| category.hide_tagged_notes = hide)?;
    if hide {
        // Hidden notes keep no search artifacts: drop their index rows and sidecars now.
        crate::app::search::prune_unsearchable_index_rows(book)?;
    }
    Ok(())
}

/// Toggle a category's `exclude_from_search` flag (its notes drop out of search + RAG).
pub fn set_category_exclude_from_search(book: &Book, name: &str, exclude: bool) -> CoreResult<()> {
    edit_category(book, name, |category| {
        category.exclude_from_search = exclude
    })?;
    if exclude {
        crate::app::search::prune_unsearchable_index_rows(book)?;
    }
    Ok(())
}

/// Toggle a category's `exclude_from_publish` flag (the category file + its notes are gitignored and
/// withheld from the publish).
pub fn set_category_exclude_from_publish(book: &Book, name: &str, exclude: bool) -> CoreResult<()> {
    edit_category(book, name, |category| {
        category.exclude_from_publish = exclude
    })
}

/// How many notes `hide_tagged_notes` on `name` would cover: non-commentary, non-trashed notes
/// tagged with `name` or any subcategory of it (the flag is inherited). Shown in the confirm
/// dialog before the user bulk-hides them.
pub fn category_tagged_note_count(book: &Book, name: &str) -> CoreResult<usize> {
    let covered_names = name_and_descendant_names(&book.store.categories()?, name);
    Ok(book
        .store
        .read_all_notes()?
        .iter()
        .filter(|note| note.object_type != ObjectType::Commentary)
        .filter(|note| note.metadata.lifecycle.marked_for_deletion_at.is_none())
        .filter(|note| note.categories.iter().any(|c| covered_names.contains(c)))
        .count())
}

/// How many notes tagged `name` (directly) a category currently hides: the count-only line on
/// the category page, which never lists them. Trashed notes are not counted.
pub fn category_hidden_note_count(book: &Book, name: &str) -> CoreResult<usize> {
    let category_privacy = crate::app::search::category_privacy_flags(book)?;
    Ok(book
        .store
        .read_all_notes()?
        .iter()
        .filter(|note| note.metadata.lifecycle.marked_for_deletion_at.is_none())
        .filter(|note| note.categories.iter().any(|c| c == name))
        .filter(|note| category_privacy.hides_note(note))
        .count())
}

/// `root` plus every category whose parent chain reaches it. Cycle-safe.
fn name_and_descendant_names(categories: &[Category], root: &str) -> HashSet<String> {
    let parent_by_name: HashMap<&str, Option<&str>> = categories
        .iter()
        .map(|category| (category.name.as_str(), category.parent.as_deref()))
        .collect();
    let mut covered: HashSet<String> = HashSet::from([root.to_string()]);
    for category in categories {
        let mut visited: HashSet<&str> = HashSet::new();
        let mut current = Some(category.name.as_str());
        while let Some(name) = current {
            if name == root {
                covered.insert(category.name.clone());
                break;
            }
            if !visited.insert(name) {
                break;
            }
            current = parent_by_name.get(name).copied().flatten();
        }
    }
    covered
}

/// Load a category (or synthesize a default one when none exists), apply `mutate`, and persist.
/// The category counterpart of `lifecycle::edit_note`.
fn edit_category(book: &Book, name: &str, mutate: impl FnOnce(&mut Category)) -> CoreResult<()> {
    // Only a missing file means "new category": any other read/parse error must surface, or the
    // write below would replace the user's parent/icon/long_name with a blank category.
    let mut category = match book.store.read_category(name) {
        Ok(category) => category,
        Err(CoreError::NotFound(_)) => Category::new(name.to_string()),
        Err(error) => return Err(error),
    };
    mutate(&mut category);
    book.store.write_category(&category)
}
