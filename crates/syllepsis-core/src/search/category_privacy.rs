//! Category-level privacy flags (`hide_tagged_notes`, `exclude_from_search`, and the
//! category-only `hidden`) resolved for notes and category names.
//!
//! The category flags live only on the category file; notes keep their own lifecycle flags
//! untouched. Every read path that hands note content to a view, search, the on-disk index, or the
//! localhost REST/MCP API must therefore combine the note's own flags with its categories' flags.
//! This module is that single combination, so views, search corpus, index pruning, and the query
//! API cannot drift apart. A flag is inherited by subcategories (a subsection is part of its
//! chapter), matching pack export and publish withholding.
//!
//! `hidden` hides only the category itself (sidebar, facets, API category names); its notes stay
//! visible. `hide_tagged_notes` is the flag that hides notes.
//!
//! Fail closed on unreadable category files: a `_categories/{name}.md` that exists but does not
//! parse has unknown flags, so `{name}` and every category below it count as hidden, hiding their
//! tagged notes, and excluded from search until the file reads again. Publish and git refuse
//! outright instead ([`crate::app::publish`]); search and the API stay usable for everything else.

use std::collections::{HashMap, HashSet};

use crate::error::CoreResult;
use crate::model::{Category, Note, NoteVisibility};
use crate::storage::{Book, NoteStore};

/// Category names flagged per capability, each including every descendant of a flagged one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CategoryPrivacyFlags {
    /// Categories hidden themselves (category lists, facets, API names); notes unaffected.
    self_hidden_category_names: HashSet<String>,
    /// Categories whose tagged notes are hidden (`hide_tagged_notes`).
    tagged_notes_hidden_category_names: HashSet<String>,
    search_excluded_category_names: HashSet<String>,
}

impl CategoryPrivacyFlags {
    /// The book's flags resolved through category ancestry, with every category file the scan
    /// could not parse withheld (with its descendants): its flags are unknown, and a corrupted
    /// note-hiding category must not turn its notes public.
    pub fn for_book(book: &Book) -> CoreResult<Self> {
        let categories = book.store.categories()?;
        Ok(Self::from_categories_and_unreadable_names(
            &categories,
            &unreadable_category_names_from_last_scan(book),
        ))
    }

    pub fn from_categories(categories: &[Category]) -> Self {
        Self::from_categories_and_unreadable_names(categories, &HashSet::new())
    }

    /// `unreadable_category_names`: names whose category file exists but could not be read. They
    /// and their descendants are withheld as if every flag were set.
    pub fn from_categories_and_unreadable_names(
        categories: &[Category],
        unreadable_category_names: &HashSet<String>,
    ) -> Self {
        let flagged_names = |is_flagged: fn(&Category) -> bool| {
            let mut names =
                names_flagged_through_ancestry(categories, unreadable_category_names, is_flagged);
            names.extend(unreadable_category_names.iter().cloned());
            names
        };
        Self {
            self_hidden_category_names: flagged_names(|category| category.hidden),
            tagged_notes_hidden_category_names: flagged_names(|category| {
                category.hide_tagged_notes
            }),
            search_excluded_category_names: flagged_names(|category| category.exclude_from_search),
        }
    }

    /// The note carries a category that hides its tagged notes (directly or through an ancestor).
    pub fn hides_note(&self, note: &Note) -> bool {
        note_has_any_category_in(note, &self.tagged_notes_hidden_category_names)
    }

    /// The note's own categories that hide it, in the note's order: the names behind the UI's
    /// "Hidden by category X" badge. Empty when no category hides the note.
    pub fn categories_hiding_note(&self, note: &Note) -> Vec<String> {
        note.categories
            .iter()
            .filter(|name| self.tagged_notes_hidden_category_names.contains(*name))
            .cloned()
            .collect()
    }

    /// The category itself is hidden from category lists and facets (directly, through an
    /// ancestor, or because its file is unreadable). Says nothing about its notes.
    pub fn hides_category(&self, category_name: &str) -> bool {
        self.self_hidden_category_names.contains(category_name)
    }

    /// The note carries a category that is excluded from search (directly or through an ancestor).
    pub fn excludes_note_from_search(&self, note: &Note) -> bool {
        note_has_any_category_in(note, &self.search_excluded_category_names)
    }

    /// Whether the note may have derived search artifacts (index rows, embedding sidecars) at
    /// all: its own flags allow it ([`super::note_may_have_search_artifacts`]) and no category
    /// excludes it from search or hides it. A category-hidden note is hidden everywhere, so it is
    /// not searchable even in the Hidden mode and keeps no plaintext-derived copies.
    pub fn note_may_have_search_artifacts(&self, note: &Note) -> bool {
        super::note_may_have_search_artifacts(note)
            && !self.excludes_note_from_search(note)
            && !self.hides_note(note)
    }

    /// [`crate::app::commands::note_matches_visibility`] with a category-hidden note treated like a
    /// note-level hidden one: out of `Active`/`Archived`/`Trash`, and in `Hidden` unless trashed.
    pub fn note_matches_visibility(&self, note: &Note, visibility: NoteVisibility) -> bool {
        use crate::app::commands::note_matches_visibility as note_level_visibility;
        if !self.hides_note(note) {
            return note_level_visibility(note, visibility);
        }
        visibility == NoteVisibility::Hidden
            && note.object_type != crate::model::ObjectType::Commentary
            && note.metadata.lifecycle.marked_for_deletion_at.is_none()
    }

    /// The note belongs in the search corpus for `visibility`: visible in that mode (category
    /// hiding included) and allowed search artifacts (category exclusion included).
    pub fn note_is_searchable_in(&self, note: &Note, visibility: NoteVisibility) -> bool {
        self.note_matches_visibility(note, visibility) && self.note_may_have_search_artifacts(note)
    }

    /// Notes tagged `category_name` are hidden by it (`hide_tagged_notes` directly, through an
    /// ancestor, or because its file is unreadable). The category-only `hidden` does not count.
    pub fn hides_notes_tagged(&self, category_name: &str) -> bool {
        self.tagged_notes_hidden_category_names
            .contains(category_name)
    }

    /// Notes tagged `category_name` are excluded from search by it (directly, through an ancestor,
    /// or because its file is unreadable).
    pub fn excludes_notes_tagged_from_search(&self, category_name: &str) -> bool {
        self.search_excluded_category_names.contains(category_name)
    }

    /// The category is hidden itself, hides its tagged notes, or is excluded from search
    /// (directly or through an ancestor), so the REST/MCP API must not name it, e.g. as a served
    /// note's `prior` section or in its category list.
    pub fn withholds_category_from_api(&self, category_name: &str) -> bool {
        self.self_hidden_category_names.contains(category_name)
            || self
                .tagged_notes_hidden_category_names
                .contains(category_name)
            || self.search_excluded_category_names.contains(category_name)
    }

    /// The default (`Active`) search corpus rule, which is also the gate for the REST/MCP API and
    /// cross-book search: visible by default, not excluded from search, not PIN-locked, not
    /// commentary, with category flags applied.
    pub fn note_is_searchable_by_default(&self, note: &Note) -> bool {
        self.note_is_searchable_in(note, NoteVisibility::Active)
    }
}

/// Names of the category files the most recent `book.store.categories()` scan could not parse.
/// Call it right after that scan, which refreshes the list. `{name}.md` is the exact filename
/// contract (`layout::category_filename`), so the stem is the category name.
pub(crate) fn unreadable_category_names_from_last_scan(book: &Book) -> HashSet<String> {
    book.store
        .category_scan_issue_paths()
        .iter()
        .filter_map(|path| {
            std::path::Path::new(path)
                .file_stem()
                .and_then(|stem| stem.to_str())
                .map(str::to_string)
        })
        .collect()
}

fn note_has_any_category_in(note: &Note, flagged_category_names: &HashSet<String>) -> bool {
    !flagged_category_names.is_empty()
        && note
            .categories
            .iter()
            .any(|name| flagged_category_names.contains(name))
}

/// Every category for which `is_flagged` holds on itself or on an ancestor via `parent`, or whose
/// own name or an ancestor's is unreadable (flags unknown). Cycle-safe: a parent loop ends the
/// walk without flagging.
fn names_flagged_through_ancestry(
    categories: &[Category],
    unreadable_category_names: &HashSet<String>,
    is_flagged: impl Fn(&Category) -> bool,
) -> HashSet<String> {
    let category_by_name: HashMap<&str, &Category> = categories
        .iter()
        .map(|category| (category.name.as_str(), category))
        .collect();
    categories
        .iter()
        .filter(|category| {
            let mut visited: HashSet<&str> = HashSet::new();
            let mut current = Some(*category);
            while let Some(category) = current {
                if is_flagged(category) || unreadable_category_names.contains(&category.name) {
                    return true;
                }
                if !visited.insert(category.name.as_str()) {
                    return false;
                }
                let parent_name = category.parent.as_deref();
                if parent_name.is_some_and(|parent| unreadable_category_names.contains(parent)) {
                    return true;
                }
                current = parent_name.and_then(|parent| category_by_name.get(parent).copied());
            }
            false
        })
        .map(|category| category.name.clone())
        .collect()
}

#[cfg(test)]
#[path = "category_privacy_tests.rs"]
mod tests;
