//! Read helpers behind the localhost REST/MCP API (recent, core, by-category, by-id).
//!
//! Every helper here serves only notes that pass
//! [`CategoryPrivacyFlags::note_is_searchable_by_default`]: the same gate the default search corpus
//! applies. The API hands note content to external tools, so a note the user hid, archived,
//! trashed, excluded from search, or PIN-locked (itself or through one of its categories) must be
//! as invisible here as it is to search — including by id, where a gated note is
//! indistinguishable from a missing one.
//!
//! A served note's own references are filtered by the same rule: note ids embed a title slug, so
//! `prior`, a relative date's anchor, or `fork.forked_from` pointing at a gated note would name
//! it, and a `prior` category section could name a private category. Such references are dropped
//! before the DTO leaves (`sorted` stays as is: it says only that the note follows something).
//! A served note's category list drops withheld categories too (a category-only `hidden` one is
//! the only kind a served note can still carry), as do API search hits.

use std::collections::HashSet;

use crate::app::dto::NoteDto;
use crate::app::merge_redirects::{
    merged_note_is_private, resolve_note_redirect_admitting, MergeRedirectHop,
};
use crate::app::search::category_privacy_flags;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::{classification::Priority, Note, PriorRef};
use crate::search::{CategoryPrivacyFlags, SearchResults};
use crate::storage::{Book, NoteStore};

/// The served notes plus what is needed to filter the references inside them.
struct ServedNotes {
    notes: Vec<Note>,
    served_note_ids: HashSet<NoteId>,
    category_privacy: CategoryPrivacyFlags,
}

impl ServedNotes {
    fn load(book: &Book) -> CoreResult<Self> {
        let category_privacy = category_privacy_flags(book)?;
        let notes: Vec<Note> = book
            .store
            .read_all_notes()?
            .into_iter()
            .filter(|note| category_privacy.note_is_searchable_by_default(note))
            .collect();
        let served_note_ids = notes.iter().map(|note| note.id.clone()).collect();
        Ok(ServedNotes {
            notes,
            served_note_ids,
            category_privacy,
        })
    }

    fn to_dto(&self, note: &Note) -> NoteDto {
        dto_without_unserved_references(note, &self.category_privacy, &|id| {
            self.served_note_ids.contains(id)
        })
    }

    fn dtos<'a>(&self, notes: impl Iterator<Item = &'a Note>) -> Vec<NoteDto> {
        notes.map(|note| self.to_dto(note)).collect()
    }
}

/// [`NoteDto::from_note`] with every reference to an unserved note or withheld category removed.
fn dto_without_unserved_references(
    note: &Note,
    category_privacy: &CategoryPrivacyFlags,
    note_id_is_served: &dyn Fn(&NoteId) -> bool,
) -> NoteDto {
    let mut dto = NoteDto::from_note(note);
    dto.categories
        .retain(|name| !category_privacy.withholds_category_from_api(name));
    let prior_is_servable = dto.prior.as_ref().is_none_or(|prior| match &prior.target {
        PriorRef::Note(prior_id) => note_id_is_served(prior_id),
        PriorRef::Category(name) => !category_privacy.withholds_category_from_api(name),
    });
    if !prior_is_servable {
        dto.prior = None;
        // `sorted` mirrors `prior.is_some()` (dto.rs); left true it would hint a withheld prior.
        dto.sorted = false;
    }
    let fork_is_servable = dto
        .metadata
        .fork
        .as_ref()
        .is_none_or(|fork| note_id_is_served(&fork.forked_from));
    if !fork_is_servable {
        dto.metadata.fork = None;
    }
    let dates = &mut dto.metadata.dates;
    for flex_date in [
        &mut dates.scheduled,
        &mut dates.started,
        &mut dates.due,
        &mut dates.completed,
    ]
    .into_iter()
    .flatten()
    {
        let anchor_is_servable = flex_date.relative_to.as_ref().is_none_or(note_id_is_served);
        if !anchor_is_servable {
            // The offset is meaningless without its anchor; an absolute `date` stays.
            flex_date.relative_to = None;
            flex_date.relative_days = None;
        }
    }
    dto
}

/// `n` most recently updated served notes, newest first.
pub fn recent_notes(book: &Book, n: usize) -> CoreResult<Vec<NoteDto>> {
    let served = ServedNotes::load(book)?;
    let mut notes: Vec<&Note> = served.notes.iter().collect();
    notes.sort_by(|a, b| b.metadata.dates.updated.cmp(&a.metadata.dates.updated));
    notes.truncate(n);
    Ok(served.dtos(notes.into_iter()))
}

/// All served notes with `classification.priority == Core`.
pub fn core_notes(book: &Book) -> CoreResult<Vec<NoteDto>> {
    let served = ServedNotes::load(book)?;
    Ok(served.dtos(
        served
            .notes
            .iter()
            .filter(|note| note.metadata.classification.priority == Priority::Core),
    ))
}

/// All served notes in `category` (case-sensitive match against the note's category list). A
/// withheld category answers like an unknown one (empty), so the API cannot confirm it exists.
pub fn notes_by_category(book: &Book, category: &str) -> CoreResult<Vec<NoteDto>> {
    let served = ServedNotes::load(book)?;
    if served
        .category_privacy
        .withholds_category_from_api(category)
    {
        return Ok(Vec::new());
    }
    Ok(served.dtos(
        served
            .notes
            .iter()
            .filter(|note| note.categories.iter().any(|c| c == category)),
    ))
}

/// The note with `id` if it exists and is served. `Ok(None)` covers a malformed id, a missing
/// note, and a gated note alike, so callers cannot leak that a private note exists.
///
/// An id of a merged note answers with the note it was merged into (`merged_into`, then purged
/// redirects), and the privacy gate runs on that target. A chain that loops, or that passes
/// through a merged note that was private, answers `None` like any other unservable id.
pub fn served_note_by_id(book: &Book, id: &str) -> CoreResult<Option<NoteDto>> {
    let Some((note, category_privacy)) = resolve_served_note(book, id)? else {
        return Ok(None);
    };
    // Only a handful of references per note, so each is read on demand rather than loading the
    // whole book. An unreadable referenced note counts as unserved: withholding fails closed.
    let note_id_is_served = |referenced_id: &NoteId| {
        matches!(
            book.store.read_note_if_exists(referenced_id),
            Ok(Some(referenced)) if category_privacy.note_is_searchable_by_default(&referenced)
        )
    };
    Ok(Some(dto_without_unserved_references(
        &note,
        &category_privacy,
        &note_id_is_served,
    )))
}

/// The served note behind `id` (merge redirects followed, see [`served_note_by_id`]) with the
/// book's category flags, or `None` for any id the API must answer as not found. Every per-note
/// API tool starts here so all of them share one "not found" rule.
pub(crate) fn resolve_served_note(
    book: &Book,
    id: &str,
) -> CoreResult<Option<(Note, CategoryPrivacyFlags)>> {
    if NoteId::parse(id).is_err() {
        return Ok(None);
    }
    let category_privacy: CategoryPrivacyFlags = category_privacy_flags(book)?;
    // Every merged hop must have been public too: otherwise asking for a private source's id
    // would reveal where its text went once the target is public.
    let hop_is_public = |hop: MergeRedirectHop| match hop {
        MergeRedirectHop::TrashedNote(note) => !merged_note_is_private(&category_privacy, note),
        MergeRedirectHop::PurgedRedirect(redirect) => !redirect.source_was_private,
    };
    let note_id = match resolve_note_redirect_admitting(book, id, hop_is_public) {
        Ok(Some(resolved)) => resolved,
        Ok(None) => return Ok(None),
        Err(CoreError::InvalidBook(reason)) => {
            tracing::warn!(reason = %crate::log_redaction::loggable(&reason), "resolve_served_note: invalid redirect chain");
            return Ok(None);
        }
        Err(error) if is_unparseable_note_error(&error) => return Ok(None),
        Err(error) => return Err(error),
    };
    let note = match book.store.read_note_if_exists(&note_id) {
        Ok(Some(note)) => note,
        Ok(None) => return Ok(None),
        Err(error) if is_unparseable_note_error(&error) => return Ok(None),
        Err(error) => return Err(error),
    };
    if !category_privacy.note_is_searchable_by_default(&note) {
        return Ok(None);
    }
    Ok(Some((note, category_privacy)))
}

/// A note file that no longer parses answers like a missing note: it cannot be served, and a 500
/// would only tell the client the id exists. The message can quote the file, so it is not logged.
fn is_unparseable_note_error(error: &CoreError) -> bool {
    let unparseable = matches!(error, CoreError::Parse { .. } | CoreError::Yaml(_));
    if unparseable {
        tracing::warn!("resolve_served_note: a note file could not be parsed");
    }
    unparseable
}

/// The `n` newest served notes of the unsorted queue (no prior, not reference-only). Unlike the
/// in-app queue ([`crate::app::commands::unsorted_notes`]), search-excluded and PIN-locked
/// captures are left out too: the API serves only the default search corpus.
pub fn served_unsorted_notes(book: &Book, n: usize) -> CoreResult<Vec<NoteDto>> {
    let served = ServedNotes::load(book)?;
    let mut notes: Vec<&Note> = served
        .notes
        .iter()
        .filter(|note| note.awaits_placement())
        .collect();
    // ulid is time-ordered; descending gives newest-first.
    notes.sort_by(|a, b| b.id.ulid().cmp(a.id.ulid()));
    notes.truncate(n);
    Ok(served.dtos(notes.into_iter()))
}

/// Strip withheld category names from API search hits and facets. The hits themselves already
/// passed the default search gate; this only keeps a hidden category's name out of the payload.
pub fn withhold_categories_from_api_search(
    book: &Book,
    results: &mut SearchResults,
) -> CoreResult<()> {
    let category_privacy = category_privacy_flags(book)?;
    for hit in &mut results.hits {
        hit.categories
            .retain(|name| !category_privacy.withholds_category_from_api(name));
    }
    results
        .facets
        .retain(|facet| !category_privacy.withholds_category_from_api(&facet.category));
    Ok(())
}

#[cfg(test)]
#[path = "query_privacy_tests.rs"]
mod privacy_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::commands::{create_note, update_note};
    use crate::model::{classification::Priority, ObjectType};
    use crate::storage::Book;

    fn book() -> (tempfile::TempDir, Book) {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::create(dir.path(), "Test").unwrap();
        (dir, book)
    }

    #[test]
    fn recent_notes_returns_newest_first() {
        let (_dir, book) = book();
        let _a = create_note(&book, ObjectType::Note, "alpha", None).unwrap();
        let _b = create_note(&book, ObjectType::Note, "beta", None).unwrap();
        let recent = recent_notes(&book, 5).unwrap();
        // beta was created last, so it should appear first
        assert_eq!(recent[0].title, "beta");
        assert_eq!(recent[1].title, "alpha");
    }

    #[test]
    fn recent_notes_truncates_to_n() {
        let (_dir, book) = book();
        for i in 0..10 {
            create_note(&book, ObjectType::Note, &format!("note{i}"), None).unwrap();
        }
        let recent = recent_notes(&book, 3).unwrap();
        assert_eq!(recent.len(), 3);
    }

    #[test]
    fn core_notes_filters_by_priority() {
        let (_dir, book) = book();
        let mut core_note = create_note(&book, ObjectType::Note, "core", None).unwrap();
        core_note.metadata.classification.priority = Priority::Core;
        update_note(&book, core_note).unwrap();
        let _standard = create_note(&book, ObjectType::Note, "standard", None).unwrap();

        let cores = core_notes(&book).unwrap();
        assert_eq!(cores.len(), 1);
        assert_eq!(cores[0].title, "core");
    }

    #[test]
    fn notes_by_category_matches_category() {
        let (_dir, book) = book();
        let mut tagged = create_note(&book, ObjectType::Note, "tagged", None).unwrap();
        tagged.categories = vec!["science".into()];
        update_note(&book, tagged).unwrap();
        let _other = create_note(&book, ObjectType::Note, "other", None).unwrap();

        let results = notes_by_category(&book, "science").unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].title, "tagged");

        let none = notes_by_category(&book, "nonexistent").unwrap();
        assert!(none.is_empty());
    }
}
