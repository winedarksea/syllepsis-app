//! Application command surface for retrieval (search, related notes, overlap candidates,
//! embedding diagnostics).
//!
//! Like the rest of [`crate::app`], these are framework-agnostic functions over a [`Book`] that
//! the Tauri shell wraps as commands. The default (`Active`) corpus comes from a
//! [`SearchCorpusCache`] the caller owns (one per app), so related notes and diagnostics reuse one
//! built engine; other visibilities build a fresh engine per call. Search persists the engine's
//! snapshot into `_derived` SQLite/FTS5 storage before querying.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::app::search_cache::SearchCorpusCache;
use crate::embeddings::{
    category_vector, load_embedding_corpus, load_embedding_corpus_on_device, try_select_embedder,
    Embedding, EmbeddingCoverage, EmbeddingDeviceCapability, NoteVectors,
};
use crate::error::CoreResult;
use crate::id::NoteId;
use crate::model::Note;
use crate::model::NoteVisibility;
use crate::search::{
    CategoryPrivacyFlags, EmbeddingDiagnostics, OverlapCandidate, RelatedNote, SearchEngine,
    SearchFilter, SearchResults, SqliteSearchIndex,
};
use crate::storage::layout;
use crate::storage::{Book, NoteStore};

/// Build an uncached search engine over the book's *searchable* notes for `visibility` (see
/// [`searchable_notes`]). The `Active` corpus is served by [`SearchCorpusCache`] instead.
fn engine_for(
    book: &Book,
    visibility: NoteVisibility,
) -> CoreResult<(SearchEngine, EmbeddingCoverage)> {
    let notes = searchable_notes(book, visibility, &category_privacy_flags(book)?)?;
    let loaded = load_embedding_corpus(book, &notes)?;
    Ok((
        SearchEngine::build_from_vectors(notes, loaded.vectors, &book.config),
        loaded.coverage,
    ))
}

/// The book's searchable notes for a given visibility, sorted by id. For the default `Active`
/// corpus this excludes hidden/archived/pending-deletion notes; every mode excludes PIN-locked and
/// `exclude_from_search` notes, by their own flags or their categories' (see
/// [`CategoryPrivacyFlags::note_is_searchable_in`]).
pub(crate) fn searchable_notes(
    book: &Book,
    visibility: NoteVisibility,
    category_privacy: &CategoryPrivacyFlags,
) -> CoreResult<Vec<Note>> {
    let mut notes: Vec<Note> = book
        .store
        .read_all_notes()?
        .into_iter()
        .filter(|note| category_privacy.note_is_searchable_in(note, visibility))
        .collect();
    notes.sort_by(|left, right| left.id.as_str().cmp(right.id.as_str()));
    Ok(notes)
}

/// The book's category privacy flags (see [`CategoryPrivacyFlags::for_book`]). Every view,
/// search, index and REST/MCP read path takes its note gate from this.
pub fn category_privacy_flags(book: &Book) -> CoreResult<CategoryPrivacyFlags> {
    CategoryPrivacyFlags::for_book(book)
}

pub(crate) use crate::search::category_privacy::unreadable_category_names_from_last_scan;

/// Full search: exact + FTS + vector fused with RRF, optionally narrowed by `filter`.
pub fn search(
    book: &Book,
    cache: &SearchCorpusCache,
    query: &str,
    filter: &SearchFilter,
) -> CoreResult<SearchResults> {
    let query_embedding = try_select_embedder(book.models_root(), &book.config.embedding)
        .and_then(|provider| provider.try_embed_query(query))
        .ok();
    search_with_query_embedding(book, cache, query, filter, query_embedding.as_ref())
}

pub fn search_with_query_embedding(
    book: &Book,
    cache: &SearchCorpusCache,
    query: &str,
    filter: &SearchFilter,
    query_embedding: Option<&Embedding>,
) -> CoreResult<SearchResults> {
    let started = std::time::Instant::now();
    let mut index = SqliteSearchIndex::open(&layout::derived_dir(&book.root))?;
    let mut results = if filter.visibility == NoteVisibility::Active {
        let cached = cache.engine(book)?;
        // The index is rewritten only when the cached engine's content changed.
        index.rebuild_from_engine_for_generation(cached.engine(), cached.generation())?;
        index.search(cached.engine(), query, filter, query_embedding)?
    } else {
        let (engine, _) = engine_for(book, filter.visibility)?;
        index.rebuild_from_engine(&engine)?;
        index.search(&engine, query, filter, query_embedding)?
    };
    // A hidden category is left out of the facet list (decision 8); its notes still match.
    let category_privacy = category_privacy_flags(book)?;
    results
        .facets
        .retain(|facet| !category_privacy.hides_category(&facet.category));
    // The query is user text (often lifted from a note), so only its size is logged.
    tracing::info!(
        query_chars = query.chars().count(),
        hits = results.hits.len(),
        elapsed_ms = started.elapsed().as_millis(),
        "search: query complete"
    );
    Ok(results)
}

/// Notes related to `id` for the related carousel (vector neighbors, category-upweighted).
pub fn related_notes(
    book: &Book,
    cache: &SearchCorpusCache,
    id: &str,
) -> CoreResult<Vec<RelatedNote>> {
    Ok(cache.engine(book)?.engine().related(id))
}

/// Embedding health report: near-duplicates, blind spots, notes with no text, and notes awaiting
/// embedding. The corpus is the searchable notes, so a note that may not have search artifacts
/// (locked, excluded, or withheld by a category) is never listed as awaiting.
pub fn embedding_diagnostics(
    book: &Book,
    cache: &SearchCorpusCache,
) -> CoreResult<EmbeddingDiagnostics> {
    cache.embedding_diagnostics(book)
}

/// Notes that repeat (part of) note `id` or that it repeats, with the matched passages and both
/// notes' book positions. Only notes of the cached `Active` corpus take part, so a gated note is
/// never a candidate and a gated `id` gets an empty list.
pub fn overlap_candidates(
    book: &Book,
    cache: &SearchCorpusCache,
    id: &str,
) -> CoreResult<Vec<OverlapCandidate>> {
    cache.overlap_candidates(book, id)
}

pub fn embedding_coverage(book: &Book) -> CoreResult<EmbeddingCoverage> {
    embedding_coverage_on_device(book, &EmbeddingDeviceCapability::default())
}

/// [`embedding_coverage`] split by what this device can complete (see
/// [`EmbeddingCoverage::awaiting_other_device_notes`]).
pub fn embedding_coverage_on_device(
    book: &Book,
    capability: &EmbeddingDeviceCapability,
) -> CoreResult<EmbeddingCoverage> {
    // Coverage only needs the loaded vector corpus, not a built engine.
    let notes = searchable_notes(book, NoteVisibility::Active, &category_privacy_flags(book)?)?;
    Ok(load_embedding_corpus_on_device(book, &notes, capability)?.coverage)
}

/// Embedding coverage for a single category.
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CategoryEmbeddingStats {
    pub total_notes: usize,
    pub embedded_notes: usize,
    pub has_vector: bool,
}

/// Counts only notes the default views show, so a note hidden by its category (not just by its
/// own flags) is left out, matching `book_view`.
pub fn category_embedding_stats(book: &Book, name: &str) -> CoreResult<CategoryEmbeddingStats> {
    let category_privacy = category_privacy_flags(book)?;
    let notes: Vec<Note> = book
        .store
        .read_all_notes()?
        .into_iter()
        .filter(|n| {
            n.object_type != crate::model::ObjectType::Commentary
                && category_privacy.note_matches_visibility(n, NoteVisibility::Active)
                && n.categories.iter().any(|c| c == name)
        })
        .collect();

    let corpus = load_embedding_corpus(book, &notes)?;

    let embedded_notes = corpus
        .vectors
        .iter()
        .filter(|v| v.has_semantic_signal())
        .count();

    let cat = book
        .store
        .categories()?
        .into_iter()
        .find(|c| c.name == name);
    let has_vector = if let Some(cat) = cat {
        let pairs: Vec<(&Note, &NoteVectors)> = notes.iter().zip(corpus.vectors.iter()).collect();
        category_vector(&cat, &pairs).is_some()
    } else {
        false
    };

    Ok(CategoryEmbeddingStats {
        total_notes: notes.len(),
        embedded_notes,
        has_vector,
    })
}

/// Remove one note's rows from `_derived/search.sqlite` right away (secure-deleted). Call after a
/// note is PIN-locked, excluded from search, or permanently purged, so its plaintext does not wait
/// for the next search to be rewritten. A missing index file is left uncreated.
pub fn purge_note_from_index(book: &Book, id: &NoteId) -> CoreResult<()> {
    if let Some(mut index) = SqliteSearchIndex::open_existing(&layout::derived_dir(&book.root))? {
        index.delete_note_rows(id.as_str())?;
    }
    Ok(())
}

/// Self-heal derived search artifacts: drop index rows whose note no longer exists or may no
/// longer have search artifacts (locked, excluded, or hidden by a category), and delete those
/// notes' embedding sidecars. Returns how many notes' index rows were dropped. Suited to book open
/// and to bulk changes such as a category exclusion or hide-tagged-notes toggle.
pub fn prune_unsearchable_index_rows(book: &Book) -> CoreResult<usize> {
    let category_privacy = category_privacy_flags(book)?;
    let (indexable_notes, withheld_notes): (Vec<Note>, Vec<Note>) = book
        .store
        .read_all_notes()?
        .into_iter()
        .partition(|note| category_privacy.note_may_have_search_artifacts(note));
    // Sidecars are synced plaintext-derived vectors: a withheld note must not keep one.
    for note in &withheld_notes {
        crate::pinlock::sidecar_hygiene::purge_embedding_sidecar(book, &note.id)?;
    }
    let Some(mut index) = SqliteSearchIndex::open_existing(&layout::derived_dir(&book.root))?
    else {
        return Ok(0);
    };
    let indexable_note_ids: HashSet<String> = indexable_notes
        .into_iter()
        .map(|note| note.id.to_string())
        .collect();
    index.retain_note_rows(|note_id| indexable_note_ids.contains(note_id))
}

/// Drop one note's index rows and embedding sidecar when its categories withhold it (excluded
/// from search or hiding it), e.g. right after a save tagged it into such a category.
pub(crate) fn purge_artifacts_if_withheld_by_category(
    book: &Book,
    note: &Note,
    category_privacy: &CategoryPrivacyFlags,
) -> CoreResult<()> {
    if category_privacy.hides_note(note) || category_privacy.excludes_note_from_search(note) {
        purge_note_from_index(book, &note.id)?;
        crate::pinlock::sidecar_hygiene::purge_embedding_sidecar(book, &note.id)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "search_tests_privacy.rs"]
mod privacy_tests;

#[cfg(test)]
#[path = "search_tests_category_privacy.rs"]
mod category_privacy_tests;

#[cfg(test)]
#[path = "search_tests_stale_vectors.rs"]
mod stale_vector_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::commands::{create_note, update_note};
    use crate::app::lifecycle::request_deletion;
    use crate::model::NoteVisibility;
    use crate::model::ObjectType;
    use crate::search::SearchFilter;
    use crate::storage::Book;

    fn book() -> (tempfile::TempDir, Book) {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::create(dir.path(), "Test").unwrap();
        (dir, book)
    }

    fn add(book: &Book, title: &str, body: &str, cats: &[&str]) {
        let mut n = create_note(book, ObjectType::Note, title, None).unwrap();
        n.body = body.to_string();
        n.categories = cats.iter().map(|c| c.to_string()).collect();
        update_note(book, n).unwrap();
    }

    #[test]
    fn search_finds_and_facets_notes() {
        let (_d, book) = book();
        add(
            &book,
            "Kitchen",
            "breaker panel and outlets",
            &["electrical"],
        );
        add(&book, "Garden", "roses and compost", &["garden"]);

        let results = search(
            &book,
            &SearchCorpusCache::default(),
            "breaker panel",
            &SearchFilter::default(),
        )
        .unwrap();
        assert_eq!(results.hits[0].title, "Kitchen");
        assert!(results.facets.iter().any(|f| f.category == "electrical"));
        assert!(layout::derived_dir(&book.root)
            .join("search.sqlite")
            .exists());
    }

    #[test]
    fn archived_notes_are_not_searchable() {
        let (_d, book) = book();
        let mut n = create_note(&book, ObjectType::Note, "Hidden", None).unwrap();
        n.body = "breaker panel secret".into();
        n.metadata.lifecycle.archived = true;
        update_note(&book, n).unwrap();

        assert!(search(
            &book,
            &SearchCorpusCache::default(),
            "breaker panel",
            &SearchFilter::default()
        )
        .unwrap()
        .hits
        .is_empty());
    }

    #[test]
    fn search_excluded_note_is_absent_but_stays_visible_in_lists() {
        let (_d, book) = book();
        let mut n = create_note(&book, ObjectType::Note, "Unsearchable", None).unwrap();
        n.body = "breaker panel hidden from search".into();
        n.metadata.lifecycle.exclude_from_search = true;
        let n = update_note(&book, n).unwrap();

        // Absent from search results...
        assert!(search(
            &book,
            &SearchCorpusCache::default(),
            "breaker panel",
            &SearchFilter::default()
        )
        .unwrap()
        .hits
        .is_empty());
        // ...but still listed in default views (not hidden).
        let listed = crate::app::commands::list_notes(&book).unwrap();
        assert!(listed.iter().any(|note| note.id == n.id));
    }

    #[test]
    fn archived_and_trash_visibility_are_explicit_search_modes() {
        let (_d, book) = book();
        let mut archived = create_note(&book, ObjectType::Note, "Archived", None).unwrap();
        archived.body = "breaker panel archived".into();
        archived.metadata.lifecycle.archived = true;
        update_note(&book, archived).unwrap();

        let mut trashed = create_note(&book, ObjectType::Note, "Trashed", None).unwrap();
        trashed.body = "breaker panel trashed".into();
        let trashed = update_note(&book, trashed).unwrap();
        request_deletion(&book, &trashed.id).unwrap();

        let active = search(
            &book,
            &SearchCorpusCache::default(),
            "breaker panel",
            &SearchFilter::default(),
        )
        .unwrap();
        assert!(active.hits.is_empty());

        let archived = search(
            &book,
            &SearchCorpusCache::default(),
            "breaker panel",
            &SearchFilter {
                visibility: NoteVisibility::Archived,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(archived.hits.len(), 1);
        assert!(archived.hits[0].archived);

        let trash = search(
            &book,
            &SearchCorpusCache::default(),
            "breaker panel",
            &SearchFilter {
                visibility: NoteVisibility::Trash,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(trash.hits.len(), 1);
        assert!(trash.hits[0].marked_for_deletion_at.is_some());
    }

    #[test]
    fn related_returns_neighbors() {
        let (_d, book) = book();
        add(
            &book,
            "Compost A",
            "compost soil greens browns garden",
            &["garden"],
        );
        add(
            &book,
            "Compost B",
            "garden compost pile soil watering",
            &["garden"],
        );
        add(&book, "Wiring", "electrical breaker panel", &["electrical"]);
        let notes = book.store.read_all_notes().unwrap();
        crate::embeddings::repository::write_test_sidecars(&book, &notes);

        // Resolve the id of Compost A.
        let hits = search(
            &book,
            &SearchCorpusCache::default(),
            "Compost A",
            &SearchFilter::default(),
        )
        .unwrap();
        let id = &hits.hits[0].note_id;
        let related = related_notes(&book, &SearchCorpusCache::default(), id).unwrap();
        assert!(related.iter().any(|r| r.title == "Compost B"));
    }

    #[test]
    fn coverage_only_path_matches_engine_coverage() {
        let (_d, book) = book();
        add(&book, "Embedded", "compost soil garden", &["garden"]);
        add(
            &book,
            "Also embedded",
            "garden compost watering",
            &["garden"],
        );
        add(
            &book,
            "Missing vector",
            "electrical breaker panel",
            &["electrical"],
        );
        // Only write sidecars for the first two notes, leaving the third "missing".
        let notes = book.store.read_all_notes().unwrap();
        let embedded: Vec<_> = notes
            .into_iter()
            .filter(|n| n.title != "Missing vector")
            .collect();
        crate::embeddings::repository::write_test_sidecars(&book, &embedded);

        let coverage_only = embedding_coverage(&book).unwrap();
        let engine_coverage = engine_for(&book, NoteVisibility::Active).unwrap().1;
        assert_eq!(coverage_only, engine_coverage);
        assert_eq!(coverage_only.total_notes, 3);
        assert_eq!(coverage_only.missing_notes, 1);
    }

    #[test]
    fn repeated_consumers_do_not_rewrite_or_recompute_note_embeddings() {
        let (_d, book) = book();
        add(&book, "Compost A", "compost soil garden", &["garden"]);
        add(&book, "Compost B", "garden compost watering", &["garden"]);
        let notes = book.store.read_all_notes().unwrap();
        crate::embeddings::repository::write_test_sidecars(&book, &notes);
        let paths = notes
            .iter()
            .map(|note| layout::embedding_sidecar_path(&book.root, &note.id))
            .collect::<Vec<_>>();
        let before = paths
            .iter()
            .map(std::fs::read)
            .collect::<Result<Vec<_>, _>>()
            .unwrap();

        let first = search(
            &book,
            &SearchCorpusCache::default(),
            "compost",
            &SearchFilter::default(),
        )
        .unwrap();
        let id = first.hits[0].note_id.clone();
        let _ = search(
            &book,
            &SearchCorpusCache::default(),
            "compost",
            &SearchFilter::default(),
        )
        .unwrap();
        let _ = related_notes(&book, &SearchCorpusCache::default(), &id).unwrap();
        let _ = embedding_diagnostics(&book, &SearchCorpusCache::default()).unwrap();

        let after = paths
            .iter()
            .map(std::fs::read)
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(before, after);
    }
}
